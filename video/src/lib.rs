//! Plays videos (MP4 with H.264 and AAC, and whatever else Windows can decode).
//!
//! Two threads work ahead, one for pictures and one for sound. The game asks [`Video::frame`]
//! in every frame, and its sound thread asks [`VideoSound::pull`]. Both never wait.
//!
//! Everything is placed on one line of time that only goes forward, counted in sound samples
//! ("ticks"). A seek or the next round of a loop just continues further down the line. So
//! picture and sound of one moment always have the same tick, and stay together.

mod media;
mod picture;
mod work;

pub use picture::{Colors, Frame, Kind, NV12_WGSL};

use media::Source;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How a video is opened.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Samples for each second that [`VideoSound::pull`] gives. 0 leaves the sound out.
    pub sound_rate: u32,
    /// How the bytes of a picture are ordered.
    pub kind: Kind,
    /// Decode with the graphics card where it can. Without one, the processor does it.
    pub graphics_card: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { sound_rate: 48_000, kind: Kind::Rgba, graphics_card: true }
    }
}

/// Decoded pictures that wait to be shown.
const WAITING: usize = 3;
/// Sound that waits, in samples: more than a second at 48000. A power of two.
const RING: usize = 1 << 16;
/// The clock is only moved at once when picture and sound are this far apart, in seconds.
const APART: f64 = 0.1;

/// From where to play.
#[derive(Clone, Copy, Default)]
struct Order {
    number: u32,
    /// The time in the video, in ticks.
    target: i64,
    /// Where on the line of time this is.
    start: i64,
}

#[derive(Default)]
struct Queue {
    order: Order,
    /// The number of the order goes with each picture.
    frames: VecDeque<(u32, Frame)>,
    /// Used frames, whose memory is used again.
    spare: Vec<Frame>,
}

/// So long the end of a video may stop the game, and so long opening one may take.
const PATIENCE: Duration = Duration::from_millis(100);
const OPENING: Duration = Duration::from_secs(20);

/// What the game, the sound thread and the two workers share.
struct Shared {
    rate: f64,
    stop: AtomicBool,
    queue: Mutex<Queue>,
    /// Rings when there is room, a new order, or the end.
    bell: Condvar,
    /// The number of the newest order.
    order: AtomicU32,
    /// Ticks of one round. `i64::MAX` when the file does not tell and the end was not seen yet.
    length: AtomicI64,
    /// What is shown now, in ticks.
    clock: AtomicI64,
    problem: Mutex<Option<String>>,
    dropped: AtomicU64,

    /// Two `f32` in each place. The tick modulo the size is the place.
    ring: Box<[AtomicU64]>,
    /// The ticks up to which sound is written and read. Reading may overtake writing.
    write: AtomicI64,
    read: AtomicI64,
    /// The order for which there is enough sound to begin.
    sound_ready: AtomicU32,
    playing: AtomicBool,
    /// Sound stops at this tick.
    limit: AtomicI64,
    /// How often sound was pulled, and the tick in the middle of the last pull.
    pulls: AtomicU32,
    heard: AtomicI64,
}

impl Shared {
    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn complain(&self, text: String) {
        self.problem.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(text);
    }

    fn ticks(&self, seconds: f64) -> i64 {
        (seconds * self.rate).round() as i64
    }
}

/// A video that plays.
pub struct Video {
    shared: Arc<Shared>,
    workers: Vec<JoinHandle<()>>,
    size: (u32, u32),
    on_card: bool,
    has_sound: bool,
    sound: Option<VideoSound>,
    sound_delay: f64,

    shown: Frame,
    any_shown: bool,
    looping: bool,
    paused: bool,
    ended: bool,
    /// The first picture of the newest order was shown.
    started: bool,
    /// A seek that waits until the one before is done.
    next_seek: Option<f64>,
    /// Now, and the start of this round, in ticks.
    clock: f64,
    round: i64,
    last_now: Option<f64>,
    last_pulls: u32,
    /// Seconds since sound was pulled.
    silent: f64,
}

impl Video {
    /// Opens a file and starts to decode. This takes up to half a second, so a game that must not
    /// stop does it on another thread and sends the video over.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::open_with(path, &Settings::default())
    }

    pub fn open_with(path: impl AsRef<Path>, settings: &Settings) -> Result<Self, String> {
        let path = path.as_ref();
        Self::start(Source::File(path.into()), settings).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Plays a video file that is already in memory.
    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>, settings: &Settings) -> Result<Self, String> {
        Self::start(Source::Memory(bytes.into()), settings)
    }

    fn start(source: Source, settings: &Settings) -> Result<Self, String> {
        let with_sound = settings.sound_rate > 0;
        // Without sound, the ticks can be anything that is fine enough.
        let rate = if with_sound { settings.sound_rate } else { 48_000 };
        if rate > 400_000 {
            return Err(format!("a sound rate of {rate} is too high"));
        }
        let shared = Arc::new(Shared {
            rate: rate as f64,
            stop: AtomicBool::new(false),
            queue: Mutex::default(),
            bell: Condvar::new(),
            order: AtomicU32::new(0),
            length: AtomicI64::new(i64::MAX),
            clock: AtomicI64::new(0),
            problem: Mutex::default(),
            dropped: AtomicU64::new(0),
            ring: (0..if with_sound { RING } else { 0 }).map(|_| AtomicU64::new(0)).collect(),
            write: AtomicI64::new(0),
            read: AtomicI64::new(0),
            sound_ready: AtomicU32::new(0),
            playing: AtomicBool::new(false),
            limit: AtomicI64::new(i64::MAX),
            pulls: AtomicU32::new(0),
            heard: AtomicI64::new(0),
        });
        let mut video = Self {
            shared,
            workers: Vec::new(),
            size: (0, 0),
            on_card: false,
            has_sound: false,
            sound: None,
            sound_delay: 0.0,
            shown: Frame::default(),
            any_shown: false,
            looping: false,
            paused: false,
            ended: false,
            started: true,
            next_seek: None,
            clock: 0.0,
            round: 0,
            last_now: None,
            last_pulls: 0,
            silent: 0.0,
        };
        // On an error, dropping the video stops the threads.
        let (say_picture, picture) = mpsc::channel();
        let (say_sound, sound) = mpsc::channel();
        let settings = settings.clone();
        let (shared, from) = (video.shared.clone(), source.clone());
        video.work("video pictures", move || work::pictures(&shared, &from, &settings, say_picture))?;
        if with_sound {
            let shared = video.shared.clone();
            video.work("video sound", move || work::sound(&shared, &source, rate, say_sound))?;
        }
        let stopped = |e| match e {
            mpsc::RecvTimeoutError::Timeout => "Windows does not answer".to_string(),
            mpsc::RecvTimeoutError::Disconnected => "the video thread stopped".to_string(),
        };
        (video.size, video.on_card) = picture.recv_timeout(OPENING).map_err(stopped)??;
        video.has_sound = with_sound
            && sound.recv_timeout(OPENING).map_err(stopped)?.unwrap_or_else(|e| {
                video.shared.complain(format!("the sound is missing: {e}"));
                false
            });
        if video.has_sound {
            video.sound = Some(VideoSound { shared: video.shared.clone(), level: 0.0 });
        }
        video.order(0.0);
        Ok(video)
    }

    fn work(&mut self, name: &str, job: impl FnOnce() + Send + 'static) -> Result<(), String> {
        let thread = std::thread::Builder::new().name(name.into());
        self.workers.push(thread.spawn(job).map_err(|e| format!("no thread for the video: {e}"))?);
        Ok(())
    }

    /// Width and height of the pictures.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The length in seconds. 0 when the file does not tell and the end was not reached yet.
    pub fn duration(&self) -> f64 {
        match self.shared.length.load(Relaxed) {
            i64::MAX => 0.0,
            ticks => ticks as f64 / self.shared.rate,
        }
    }

    pub fn has_sound(&self) -> bool {
        self.has_sound
    }

    /// Did the graphics card decode this video when it was opened? If it fails later, the processor
    /// goes on.
    pub fn on_graphics_card(&self) -> bool {
        self.on_card
    }

    /// The sound of the video, for the sound thread. Can be taken once. `None` without sound.
    pub fn take_sound(&mut self) -> Option<VideoSound> {
        self.sound.take()
    }

    /// Seconds from a pull until the sound is heard, when it is known. Makes the picture fit
    /// even better to the sound.
    pub fn set_sound_delay(&mut self, seconds: f64) {
        self.sound_delay = seconds.clamp(0.0, 1.0);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.tell();
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Starts again from the front at the end, without a gap.
    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
        self.ended &= !looping;
        self.tell();
    }

    /// Goes to this second. The old picture stays until the new one is ready.
    pub fn seek(&mut self, seconds: f64) {
        let seconds = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        if self.started {
            self.order(seconds);
        } else {
            // One after the other, so that a dragged slider shows pictures on its way.
            self.next_seek = Some(seconds);
        }
    }

    /// Where the video is, in seconds.
    pub fn position(&self) -> f64 {
        if let Some(seconds) = self.next_seek {
            return seconds;
        }
        ((self.clock - self.round as f64) / self.shared.rate).max(0.0)
    }

    /// The end was reached (never when looping). Seek to play again.
    pub fn is_over(&self) -> bool {
        self.ended
    }

    /// What went wrong after opening, for example sound that Windows cannot decode.
    pub fn problem(&self) -> Option<String> {
        self.shared.problem.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// How many pictures were left out because they came too late or the game was too slow.
    pub fn dropped(&self) -> u64 {
        self.shared.dropped.load(Relaxed)
    }

    /// The picture that is shown now, new or not.
    pub fn last_frame(&self) -> Option<&Frame> {
        self.any_shown.then_some(&self.shown)
    }

    /// Gives a picture when there is a new one to show. `now_seconds` is any clock that runs
    /// forward, for example the time since the game started. Call it once in every frame.
    /// The video starts with the first picture, not before.
    pub fn frame(&mut self, now_seconds: f64) -> Option<&Frame> {
        let passed = self.last_now.map_or(0.0, |last| now_seconds - last);
        self.last_now = Some(now_seconds);
        // Only a clock that is not a number or runs backwards gives something else.
        let passed = if passed > 0.0 && passed.is_finite() { passed } else { 0.0 };
        let new = if self.started { self.go_on(passed) } else { self.begin() };
        match self.next_seek.take() {
            Some(seconds) if new => self.order(seconds),
            waiting => self.next_seek = waiting,
        }
        self.tell();
        if new {
            self.shared.bell.notify_all();
        }
        new.then_some(&self.shown)
    }

    /// Shows the first picture of an order, when it and its sound are ready.
    fn begin(&mut self) -> bool {
        let shared = &self.shared;
        let mut queue = shared.queue();
        let order = queue.order;
        if self.has_sound && ![order.number, u32::MAX].contains(&shared.sound_ready.load(Acquire)) {
            return false;
        }
        while queue.frames.front().is_some_and(|(number, _)| *number != order.number) {
            let old = queue.frames.pop_front();
            queue.spare.extend(old.map(|(_, frame)| frame));
        }
        let Some((_, frame)) = queue.frames.pop_front() else { return false };
        queue.spare.push(std::mem::replace(&mut self.shown, frame));
        drop(queue);
        self.clock = order.start as f64;
        self.round = order.start - order.target;
        shared.read.store(order.start, Release);
        shared.heard.store(order.start, Relaxed);
        (self.started, self.any_shown, self.silent) = (true, true, 0.0);
        true
    }

    /// Moves the clock and takes the newest picture that is due.
    fn go_on(&mut self, passed: f64) -> bool {
        if self.paused || self.ended {
            return false;
        }
        let shared = &self.shared;
        self.clock += passed * shared.rate;
        // The sound card has a clock of its own. The ear hears jumps, the eye does not see small
        // corrections, so the picture follows the sound.
        let pulls = shared.pulls.load(Acquire);
        if pulls != self.last_pulls {
            (self.last_pulls, self.silent) = (pulls, 0.0);
            let heard = shared.heard.load(Relaxed) as f64 - self.sound_delay * shared.rate;
            let off = heard - self.clock;
            self.clock += if off.abs() > APART * shared.rate { off } else { off * 0.1 };
        } else {
            self.silent += passed;
            if self.silent > 0.25 {
                // Nobody listens. Old sound is thrown away, so listening can start at any time.
                shared.read.fetch_max(self.clock as i64, AcqRel);
            }
        }
        let length = shared.length.load(Relaxed);
        while length < i64::MAX && self.clock >= (self.round + length) as f64 {
            if !self.looping {
                self.clock = (self.round + length) as f64;
                self.ended = true;
                break;
            }
            self.round += length;
        }
        let end = if self.looping { f64::INFINITY } else { self.round.saturating_add(length) as f64 };
        let mut queue = shared.queue();
        let mut new = false;
        while queue.frames.front().is_some_and(|(_, f)| f.at <= self.clock + 0.5 && f.at < end) {
            let Some((_, frame)) = queue.frames.pop_front() else { break };
            queue.spare.push(std::mem::replace(&mut self.shown, frame));
            shared.dropped.fetch_add(new as u64, Relaxed);
            new = true;
        }
        new
    }

    /// Tells the other threads how things are.
    fn tell(&self) {
        let shared = &self.shared;
        let length = shared.length.load(Relaxed);
        let limit = if self.looping { i64::MAX } else { self.round.saturating_add(length) };
        shared.limit.store(limit, Relaxed);
        // Before the start nothing is late.
        shared.clock.store(if self.started { self.clock as i64 } else { 0 }, Relaxed);
        shared.playing.store(self.started && !self.paused && !self.ended, Release);
    }

    fn order(&mut self, seconds: f64) {
        let shared = &self.shared;
        shared.playing.store(false, Release);
        let length = shared.length.load(Relaxed);
        let target = shared.ticks(seconds).min(length - 1);
        // Further down the line than anything before, so old and new cannot be mixed up.
        let start = shared.read.load(Acquire).max(self.clock as i64) + target + 2 * RING as i64;
        let mut queue = shared.queue();
        queue.order = Order { number: queue.order.number + 1, target, start };
        while let Some((_, frame)) = queue.frames.pop_front() {
            queue.spare.push(frame);
        }
        shared.order.store(queue.order.number, Release);
        drop(queue);
        shared.bell.notify_all();
        self.clock = start as f64;
        self.round = start - target;
        (self.started, self.ended) = (false, false);
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.shared.playing.store(false, Release);
        self.shared.stop.store(true, Release);
        // With the lock held, no worker is between looking at `stop` and going to sleep.
        drop(self.shared.queue());
        self.shared.bell.notify_all();
        // Most of the time they are done at once. A decoder that is busy or stuck in Windows must not stop the game:
        // then the worker goes on alone. All that it uses belongs to it, and it ends by itself.
        let start = Instant::now();
        while self.workers.iter().any(|w| !w.is_finished()) && start.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The sound of a video. It belongs to the sound thread and never waits.
pub struct VideoSound {
    shared: Arc<Shared>,
    /// Goes softly between 0 and 1 at a pause, so nothing clicks.
    level: f32,
}

impl VideoSound {
    /// Fills `out` with left and right numbers from -1 to 1. Silence when nothing plays.
    pub fn pull(&mut self, out: &mut [[f32; 2]]) {
        let shared = &*self.shared;
        let playing = shared.playing.load(Acquire);
        let (read, write) = (shared.read.load(Acquire), shared.write.load(Acquire));
        let limit = shared.limit.load(Relaxed);
        let mut at = read;
        for sample in out.iter_mut() {
            let step = if playing { 1.0 } else { -1.0 } / 128.0;
            self.level = (self.level + step).clamp(0.0, 1.0);
            *sample = [0.0; 2];
            if self.level > 0.0 && at < limit {
                // Where the decoder is late there is silence, and the time goes on.
                if at < write {
                    let both = shared.ring[at as usize % RING].load(Relaxed);
                    let (left, right) = ((both >> 32) as u32, both as u32);
                    *sample = [left, right].map(|side| f32::from_bits(side) * self.level);
                }
                at += 1;
            }
        }
        // When a seek moved the place in the meantime, that wins.
        if at > read && shared.read.compare_exchange(read, at, AcqRel, Relaxed).is_ok() {
            shared.heard.store((read + at) / 2, Relaxed);
            shared.pulls.fetch_add(1, Release);
        }
    }

    /// The video is gone, so this can go too.
    pub fn is_gone(&self) -> bool {
        self.shared.stop.load(Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[path = "../../tests/maker/mod.rs"]
    mod maker;

    #[test]
    fn goes_on_without_the_graphics_card() {
        let path = maker::make("lost.mp4", &maker::Make { pictures: 90, ..Default::default() });
        let mut video = Video::open(path).unwrap();
        if !video.on_graphics_card() {
            return println!("no graphics card that decodes, nothing to test");
        }
        let mut numbers = Vec::new();
        for i in 0..200 {
            if i == 60 {
                media::LOSE_CARD.store(true, Relaxed);
            }
            std::thread::sleep(Duration::from_millis(16));
            if let Some(f) = video.frame(i as f64 / 60.0) {
                numbers.push(maker::number(f.width, f.height, |x, y| f.pixels[((y * f.width + x) * 4) as usize]));
            }
        }
        assert!(!media::LOSE_CARD.load(Relaxed), "the card was lost");
        assert!(numbers.windows(2).all(|n| n[1] > n[0]), "{numbers:?}");
        assert!(numbers.len() > 80 && numbers.last() == Some(&89), "{numbers:?}");
        assert_eq!(video.problem(), None);
    }
}
