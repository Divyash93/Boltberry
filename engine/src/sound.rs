//! Plays sounds: ready made ones by name, or from .wav files.
//!
//! The computer's sound thread asks for the next few milliseconds again and again. It never
//! waits for the game: new sounds come to it through a channel. In a browser there is no such
//! thread for us, but the browser can mix by itself: see `web`.

use crate::music::{Reader, Song, Tune};
#[cfg(not(target_arch = "wasm32"))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(not(target_arch = "wasm32"))]
use cpal::{ErrorKind, FromSample, SizedSample};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
#[cfg(target_arch = "wasm32")]
use web::Line;

/// The most sounds at the same time. After that the oldest one stops.
const MOST_VOICES: usize = 32;

/// Names of the ready made sounds.
pub const SOUNDS: [&str; 9] =
    ["coin", "jump", "hit", "shoot", "explode", "pop", "click", "win", "lose"];

/// A recorded or made sound: one number for each moment, from -1 to 1.
#[derive(Clone, Debug)]
pub struct Clip {
    samples: Arc<[f32]>,
    /// Numbers for each second.
    rate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundId(u32);

#[derive(Clone, Copy)]
enum Wave {
    Square,
    Saw,
    Sine,
    Noise,
}

/// Part of a ready made sound: it glides from one pitch to another while it fades out.
struct Note(Wave, f32, f32, f32);

impl Clip {
    /// One of [`SOUNDS`].
    pub fn ready_made(name: &str) -> Option<Self> {
        use Wave::*;
        // Wave, first pitch, last pitch, seconds.
        let notes: &[Note] = match name {
            "coin" => &[Note(Square, 988.0, 988.0, 0.07), Note(Square, 1319.0, 1319.0, 0.3)],
            "jump" => &[Note(Square, 220.0, 700.0, 0.2)],
            "hit" => &[Note(Noise, 5000.0, 900.0, 0.06), Note(Saw, 260.0, 60.0, 0.16)],
            "shoot" => &[Note(Square, 1400.0, 180.0, 0.16)],
            "explode" => &[Note(Noise, 6000.0, 300.0, 0.7)],
            "pop" => &[Note(Sine, 300.0, 950.0, 0.09)],
            "click" => &[Note(Square, 1000.0, 800.0, 0.03)],
            "win" => &[
                Note(Square, 523.0, 523.0, 0.12),
                Note(Square, 659.0, 659.0, 0.12),
                Note(Square, 784.0, 784.0, 0.12),
                Note(Square, 1047.0, 1047.0, 0.45),
            ],
            "lose" => &[
                Note(Saw, 392.0, 380.0, 0.18),
                Note(Saw, 330.0, 318.0, 0.18),
                Note(Saw, 262.0, 160.0, 0.55),
            ],
            _ => return None,
        };
        let rate = 44_100.0;
        let mut samples = Vec::new();
        for Note(wave, first, last, seconds) in notes {
            let count = (seconds * rate) as usize;
            let (mut turn, mut random, mut noise) = (0.0f32, 0x9E37_79B9u32, 0.0);
            for i in 0..count {
                let part = i as f32 / count as f32;
                turn += (first * (last / first).powf(part)) / rate;
                if turn >= 1.0 {
                    turn -= 1.0;
                    random ^= random << 13;
                    random ^= random >> 17;
                    random ^= random << 5;
                    noise = random as f32 / u32::MAX as f32 * 2.0 - 1.0;
                }
                let value = match wave {
                    Square => if turn < 0.5 { 0.3 } else { -0.3 },
                    Saw => (turn * 2.0 - 1.0) * 0.45,
                    Sine => (turn * std::f32::consts::TAU).sin() * 0.7,
                    Noise => noise * 0.6,
                };
                // Starts within 2 milliseconds and ends in silence, so it never clicks.
                let start = (i as f32 / (0.002 * rate)).min(1.0);
                samples.push(value * start * (1.0 - part).powf(1.5));
            }
        }
        Some(Self { samples: samples.into(), rate })
    }

    /// Reads a .wav, .mp3 or .ogg file.
    pub fn from_file(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.starts_with(b"RIFF") {
            return Self::from_wav(&bytes);
        }
        let mut reader = Reader::open(&Song::new(bytes)?)?;
        let mut all = Vec::new();
        while reader.more(&mut all) {}
        Ok(Self { samples: all.iter().map(|s| (s[0] + s[1]) * 0.5).collect(), rate: reader.rate })
    }

    /// Reads a .wav file.
    pub fn from_wav(bytes: &[u8]) -> Result<Self, String> {
        let number = |at: usize, count: usize| -> Option<u32> {
            let part = bytes.get(at..at + count)?;
            Some(part.iter().rev().fold(0, |n, b| n << 8 | *b as u32))
        };
        if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
            return Err("this is not a .wav file".into());
        }
        let broken = || "this .wav file is broken".to_string();
        let mut format = None;
        let mut at = 12;
        while let (Some(name), Some(size)) = (bytes.get(at..at + 4), number(at + 4, 4)) {
            let (start, size) = (at + 8, size as usize);
            if name == b"fmt " {
                let mut kind = number(start, 2).ok_or_else(broken)?;
                if kind == 0xFFFE {
                    kind = number(start + 24, 2).ok_or_else(broken)?;
                }
                let channels = number(start + 2, 2).ok_or_else(broken)?;
                let rate = number(start + 4, 4).ok_or_else(broken)?;
                let bits = number(start + 14, 2).ok_or_else(broken)?;
                format = Some((kind, channels as usize, rate, bits));
            } else if name == b"data" {
                let (kind, channels, rate, bits) = format.ok_or_else(broken)?;
                if channels == 0 || rate == 0 {
                    return Err(broken());
                }
                let read: fn(&[u8]) -> f32 = match (kind, bits) {
                    (1, 8) => |b| (b[0] as f32 - 128.0) / 128.0,
                    (1, 16) => |b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0,
                    (1, 24) => |b| i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / 2_147_483_648.0,
                    (1, 32) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
                    (3, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                    _ => return Err("this kind of .wav is not supported. Save it as 16 bit PCM".into()),
                };
                // Some programs write a wrong size, so never go past the end.
                let data = &bytes[start..start.saturating_add(size).min(bytes.len())];
                let step = bits as usize / 8;
                // Several channels are mixed into one.
                let samples = data
                    .chunks_exact(step * channels)
                    .map(|c| c.chunks_exact(step).map(read).sum::<f32>() / channels as f32)
                    .map(|s| if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 });
                return Ok(Self { samples: samples.collect(), rate: rate as f32 });
            }
            // Parts always start at an even place.
            at = start.saturating_add(size).saturating_add(size % 2);
        }
        Err(broken())
    }
}

/// A sound that is being played.
struct Voice {
    clip: Clip,
    at: f64,
    volume: f32,
    pitch: f32,
    /// How loud on the left and on the right, from 0 to 1.
    sides: [f32; 2],
}

/// Sound that is made while it plays, like that of a video.
pub trait Sounding: Send {
    /// Fills in the next moments, left and right. This runs in the sound thread, so it must never wait.
    fn pull(&mut self, out: &mut [[f32; 2]]);
    /// True when it will never be needed again.
    fn is_over(&self) -> bool;
}

/// What the game tells the sound thread.
enum News {
    Stream(Box<dyn Sounding>),
    Voice(Voice),
    Music(Option<Tune>),
    MusicVolume(f32),
    /// How much echo there is, and how muffled everything is, from 0 to 1.
    Room(f32, f32),
}

/// Many short echoes that get quieter, like in a cave.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Echo {
    much: f32,
    /// For each side four rings, and where each one stands.
    rings: [[(Vec<f32>, usize, f32); 4]; 2],
}

#[cfg(not(target_arch = "wasm32"))]
impl Echo {
    fn set(&mut self, much: f32, rate: f32) {
        self.much = much;
        if much > 0.0 && self.rings[0][0].0.is_empty() {
            for (side, rings) in self.rings.iter_mut().enumerate() {
                // Lengths without a common rhythm, and a bit different on both sides.
                for (ring, seconds) in rings.iter_mut().zip([0.0297, 0.0371, 0.0411, 0.0533]) {
                    ring.0 = vec![0.0; (((seconds * 1.7 + side as f32 * 0.0013) * rate) as usize).max(1)];
                }
            }
        }
    }

    fn next(&mut self, dry: [f32; 2]) -> [f32; 2] {
        if self.much <= 0.0 {
            return dry;
        }
        let mut out = dry;
        for ((rings, out), dry) in self.rings.iter_mut().zip(&mut out).zip(dry) {
            for (ring, at, soft) in rings {
                let old = ring[*at];
                // High sounds fade first.
                *soft += (old - *soft) * 0.6;
                ring[*at] = dry * 0.35 + *soft * 0.82;
                *at = (*at + 1) % ring.len();
                *out += old * self.much;
            }
        }
        out
    }
}

/// How high the highest sounds are that are still heard, in swings each second.
fn highest(muffle: f32) -> f32 {
    20_000.0 * (300.0f32 / 20_000.0).powf(muffle)
}

/// Adds all playing sounds together. Lives in the sound thread.
#[cfg(not(target_arch = "wasm32"))]
struct Mixer {
    new: mpsc::Receiver<News>,
    voices: Vec<Voice>,
    music: Option<Tune>,
    streams: Vec<Box<dyn Sounding>>,
    /// What the streams sound like together, for the moments that are asked for now.
    stream: Vec<[f32; 2]>,
    part: Vec<[f32; 2]>,
    rate: f32,
    echo: Echo,
    /// How much of a new moment gets through at once. 1 is not muffled.
    clear: f32,
    /// For each side, two of them after each other.
    soft: [[f32; 2]; 2],
}

#[cfg(not(target_arch = "wasm32"))]
impl Mixer {
    fn receive(&mut self) {
        for news in self.new.try_iter() {
            match news {
                News::Voice(voice) => {
                    if self.voices.len() == MOST_VOICES {
                        self.voices.remove(0);
                    }
                    self.voices.push(voice);
                }
                News::Stream(stream) => self.streams.push(stream),
                News::Music(tune) => self.music = tune,
                News::Room(echo, muffle) => {
                    self.echo.set(echo, self.rate);
                    self.clear = if muffle > 0.0 { 1.0 - (-std::f32::consts::TAU * highest(muffle) / self.rate).exp() } else { 1.0 };
                }
                News::MusicVolume(volume) => {
                    if let Some(tune) = &mut self.music {
                        tune.volume = volume;
                    }
                }
            }
        }
        if let Some(tune) = &mut self.music {
            tune.try_again();
        }
    }

    /// Left and right.
    fn next(&mut self, more: [f32; 2]) -> [f32; 2] {
        let mut sum = more;
        for v in &mut self.voices {
            let i = v.at as usize;
            let Some(&a) = v.clip.samples.get(i) else { continue };
            let b = v.clip.samples.get(i + 1).copied().unwrap_or(0.0);
            let s = (a + (b - a) * v.at.fract() as f32) * v.volume;
            sum = [sum[0] + s * v.sides[0], sum[1] + s * v.sides[1]];
            v.at += (v.clip.rate / self.rate * v.pitch) as f64;
        }
        // Bends loud sums softly instead of cutting them off, which would crackle.
        let music = self.music.as_mut().map_or([0.0; 2], |tune| tune.next(self.rate));
        let sum = self.echo.next(sum);
        let mut both = [music[0] + sum[0], music[1] + sum[1]];
        if self.clear < 1.0 {
            for (s, soft) in both.iter_mut().zip(&mut self.soft) {
                soft[0] += (*s - soft[0]) * self.clear;
                soft[1] += (soft[0] - soft[1]) * self.clear;
                *s = soft[1];
            }
        }
        both.map(|side| {
            let s = side.clamp(-1.5, 1.5);
            s - s * s * s * (4.0 / 27.0)
        })
    }

    fn fill<T: SizedSample + FromSample<f32>>(&mut self, out: &mut [T], channels: usize) {
        self.receive();
        let moments = out.len().div_ceil(channels);
        self.stream.clear();
        self.stream.resize(moments, [0.0; 2]);
        for stream in &mut self.streams {
            self.part.resize(moments, [0.0; 2]);
            stream.pull(&mut self.part);
            for (sum, part) in self.stream.iter_mut().zip(&self.part) {
                *sum = [sum[0] + part[0], sum[1] + part[1]];
            }
        }
        self.streams.retain(|s| !s.is_over());
        for (i, moment) in out.chunks_mut(channels).enumerate() {
            let [left, right] = self.next(self.stream[i]);
            moment.fill(T::from_sample((left + right) * 0.5));
            if let [l, r, ..] = moment {
                (*l, *r) = (T::from_sample(left), T::from_sample(right));
            }
        }
        self.voices.retain(|v| (v.at as usize) < v.clip.samples.len());
    }
}

/// An open loudspeaker. It closes when this is dropped.
#[cfg(not(target_arch = "wasm32"))]
struct Line {
    _stream: cpal::Stream,
    news: mpsc::Sender<News>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Line {
    fn send(&self, news: News) {
        let _ = self.news.send(news);
    }
}

/// The way to the loudspeaker. Without one, everything works but stays silent.
#[derive(Default)]
pub struct Speaker {
    clips: Vec<Clip>,
    /// What was asked for in this frame.
    asked: Vec<(SoundId, f32, f32, f32)>,
    /// The song that plays now, and how loud.
    music: Option<(Song, f32)>,
    /// How much quieter than normal all music and all sounds are.
    less: [f32; 2],
    /// Echo, and how muffled it is.
    room: [f32; 2],
    line: Option<Line>,
    /// How many numbers the loudspeaker takes in a second.
    rate: u32,
    /// Set by the sound thread when the device is gone.
    lost: Arc<AtomicBool>,
}

impl Speaker {
    /// Adds a sound. The first one opens the loudspeaker, so playing starts without a delay.
    pub fn add(&mut self, clip: Clip) -> SoundId {
        if self.clips.is_empty() && self.line.is_none() {
            self.open();
        }
        self.clips.push(clip);
        SoundId(self.clips.len() as u32 - 1)
    }

    /// Forgets all sounds. Those that are playing play to their end.
    pub fn forget_all(&mut self) {
        self.clips.clear();
        self.asked.clear();
    }

    /// Volume 1 and pitch 1 play it as it is. Pitch 2 is twice as high and fast.
    /// The same sound asked for many times in one frame is played once, as loud as the loudest.
    pub fn play(&mut self, sound: SoundId, volume: f32, pitch: f32) {
        self.play_from(sound, volume, pitch, 0.0);
    }

    /// `side` is -1 for left, 0 for the middle and 1 for right.
    pub fn play_from(&mut self, sound: SoundId, volume: f32, pitch: f32, side: f32) {
        let side = side.max(-1.0).min(1.0);
        // These also turn "not a number" into something harmless.
        let (volume, pitch) = ((volume * (1.0 - self.less[1])).max(0.0).min(4.0), pitch.max(0.05).min(20.0));
        match self.asked.iter_mut().find(|(id, ..)| *id == sound) {
            Some(asked) if asked.1 < volume => *asked = (sound, volume, pitch, side),
            Some(_) => {}
            None => self.asked.push((sound, volume, pitch, side)),
        }
    }

    /// Plays a song again and again, in place of the one before. A song that plays already goes on.
    pub fn play_music(&mut self, song: &Song, volume: f32) {
        let volume = volume.max(0.0).min(4.0);
        let less = self.less[0];
        let news = match &mut self.music {
            Some((now, loud)) if now.same(song) => {
                if *loud == volume {
                    return;
                }
                *loud = volume;
                News::MusicVolume(volume * (1.0 - less))
            }
            _ => {
                self.music = Some((song.clone(), volume));
                if self.line.is_none() {
                    // This starts the music too.
                    return self.open();
                }
                News::Music(Some(Tune::start(song.clone(), volume * (1.0 - less))))
            }
        };
        if let Some(line) = &self.line {
            line.send(news);
        }
    }

    /// How loud all music and all sounds are: 1 is normal. Music that plays already changes at once, and
    /// sounds from the next one on. A [`Sounding`] has to do it by itself.
    pub fn set_volumes(&mut self, music: f32, sounds: f32) {
        let less = [music, sounds].map(|v| 1.0 - v.max(0.0).min(4.0));
        let new = less[0] != self.less[0];
        self.less = less;
        if let (true, Some((_, volume)), Some(line)) = (new, &self.music, &self.line) {
            line.send(News::MusicVolume(volume * (1.0 - less[0])));
        }
    }

    /// How much sounds echo, like in a cave, and how muffled sounds and music are, like under water. Both from 0 to 1.
    pub fn set_room(&mut self, echo: f32, muffle: f32) {
        let room = [echo, muffle].map(|n| n.max(0.0).min(1.0));
        if room != self.room {
            self.room = room;
            if let Some(line) = &self.line {
                line.send(News::Room(room[0], room[1]));
            }
        }
    }

    /// How many numbers for each side a [`Sounding`] must give for one second. 0 without a loudspeaker.
    pub fn rate(&mut self) -> u32 {
        if self.line.is_none() {
            self.open();
        }
        if self.line.is_some() { self.rate } else { 0 }
    }

    /// Plays it until it is over.
    pub fn play_stream(&mut self, stream: Box<dyn Sounding>) {
        if let Some(line) = &self.line {
            line.send(News::Stream(stream));
        }
    }

    pub fn stop_music(&mut self) {
        if let (Some(_), Some(line)) = (self.music.take(), &self.line) {
            line.send(News::Music(None));
        }
    }

    /// Sends this frame's sounds to the loudspeaker.
    pub(crate) fn send(&mut self) {
        if self.asked.is_empty() && self.music.is_none() {
            return;
        }
        if self.lost.swap(false, Ordering::Relaxed) {
            // For example headphones that were pulled out: go on with the new device.
            self.open();
        }
        for (id, volume, pitch, side) in self.asked.drain(..) {
            if let (Some(line), Some(clip)) = (&self.line, self.clips.get(id.0 as usize)) {
                line.send(News::Voice(Voice { clip: clip.clone(), at: 0.0, volume, pitch, sides: [(1.0 - side).min(1.0), (1.0 + side).min(1.0)] }));
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(line) = &self.line {
            line.go_on();
        }
    }

    fn open(&mut self) {
        self.line = None;
        self.line = self.try_open();
        if let Some(line) = self.line.as_ref().filter(|_| self.room != [0.0; 2]) {
            line.send(News::Room(self.room[0], self.room[1]));
        }
        if let (Some((song, volume)), Some(line)) = (&self.music, &self.line) {
            line.send(News::Music(Some(Tune::start(song.clone(), *volume * (1.0 - self.less[0])))));
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn try_open(&mut self) -> Option<Line> {
        let line = Line::open()?;
        self.rate = line.rate();
        Some(line)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn try_open(&mut self) -> Option<Line> {
        use cpal::SampleFormat::*;
        let device = cpal::default_host().default_output_device()?;
        let found = device.default_output_config().ok()?;
        let format = found.sample_format();
        let config: cpal::StreamConfig = found.into();
        let (sender, new) = mpsc::channel();
        let voices = Vec::with_capacity(MOST_VOICES);
        self.rate = config.sample_rate;
        let (streams, stream, part) = (Vec::new(), Vec::new(), Vec::new());
        let mixer = Mixer { new, voices, music: None, streams, stream, part, rate: config.sample_rate as f32, echo: Echo::default(), clear: 1.0, soft: Default::default() };
        let lost = self.lost.clone();
        let stream = match format {
            F32 => start::<f32>(&device, config, mixer, lost),
            F64 => start::<f64>(&device, config, mixer, lost),
            I16 => start::<i16>(&device, config, mixer, lost),
            U16 => start::<u16>(&device, config, mixer, lost),
            I32 => start::<i32>(&device, config, mixer, lost),
            _ => None,
        }?;
        Some(Line { _stream: stream, news: sender })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn start<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut mixer: Mixer,
    lost: Arc<AtomicBool>,
) -> Option<cpal::Stream> {
    let channels = config.channels as usize;
    let stream = device
        .build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| mixer.fill(out, channels),
            move |e: cpal::Error| {
                // Short hiccups are fine, and new headphones are followed by themselves.
                if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged) {
                    lost.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

/// Sound in a browser. The browser has a sound thread of its own, which can play and mix recorded
/// sounds. So every sound is handed over as a whole and starts at once, and music is handed over
/// in pieces, one second ahead. A slow picture of the game can not make either of them crackle.
#[cfg(target_arch = "wasm32")]
mod web {
    use super::{Clip, MOST_VOICES, News, Voice};
    use crate::music::Tune;
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};
    use std::sync::Arc;
    use std::time::Duration;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{BiquadFilterNode, ConvolverNode, AudioBuffer, AudioBufferOptions, AudioBufferSourceNode, AudioContext, AudioContextState, AudioNode, ChannelMergerNode, GainNode};
    use web_time::Instant;

    /// How far ahead music is handed over, in seconds.
    const AHEAD: f64 = 1.0;
    /// With less than this left, more than one piece is made at once.
    const HURRY: f64 = 0.15;
    /// Moments in a piece of music.
    const PIECE: usize = 2048;
    /// The browser needs a moment to begin after the first touch. Sounds from this time are kept.
    const WAKING: Duration = Duration::from_millis(300);
    /// All that a browser may take as a sign that somebody is there.
    const TOUCHES: [&str; 6] = ["pointerdown", "pointerup", "mousedown", "touchend", "click", "keydown"];

    pub struct Line(Rc<RefCell<Out>>);

    struct Out {
        context: AudioContext,
        /// Everything goes through this one.
        all: GainNode,
        /// Puts a left and a right side together, which then go to `all`.
        sides: ChannelMergerNode,
        /// Takes the high sounds away from everything.
        muffle: BiquadFilterNode,
        /// Made when it is needed first, with its volume.
        echo: Option<(ConvolverNode, GainNode)>,
        /// Sounds that the browser has already.
        known: Vec<(Clip, AudioBuffer)>,
        /// What is being played, and when it will be over.
        voices: Vec<(AudioBufferSourceNode, f64)>,
        music: Option<Music>,
        /// Called when a piece of music was played.
        played: js_sys::Function,
        /// The last time when the browser was asked to begin.
        asked: Instant,
    }

    struct Music {
        tune: Tune,
        volume: GainNode,
        /// Everything before this moment was handed over. Counted in moments, so pieces fit exactly.
        until: f64,
    }

    impl Line {
        pub fn open() -> Option<Self> {
            let context = AudioContext::new().ok()?;
            let out = Self::connect(&context);
            if out.is_err() {
                let _ = context.close();
            }
            out.ok()
        }

        fn connect(context: &AudioContext) -> Result<Self, JsValue> {
            // The same soft bend for loud sums as in `Mixer::next`. It takes in -1 to 1 only.
            let bend = context.create_wave_shaper()?;
            let mut curve: Vec<f32> = (-1024..=1024).map(|i| i as f32 / 1024.0 * 1.5).map(|s| s - s * s * s * (4.0 / 27.0)).collect();
            bend.set_curve_opt_f32_slice(Some(&mut curve));
            bend.connect_with_audio_node(&context.destination())?;
            let all = context.create_gain()?;
            all.gain().set_value(1.0 / 1.5);
            let muffle = context.create_biquad_filter()?;
            muffle.frequency().set_value(super::highest(0.0));
            all.connect_with_audio_node(&muffle)?;
            muffle.connect_with_audio_node(&bend)?;
            let sides = context.create_channel_merger_with_number_of_inputs(2)?;
            sides.connect_with_audio_node(&all)?;

            let out = Rc::new_cyclic(|me: &Weak<RefCell<Out>>| {
                let me = me.clone();
                // Goes on in a tab that nobody looks at, where no pictures are drawn.
                let played = Closure::<dyn FnMut()>::new(move || {
                    if let Some(out) = me.upgrade() {
                        out.borrow_mut().go_on();
                    }
                });
                RefCell::new(Out {
                    context: context.clone(),
                    all,
                    sides,
                    muffle,
                    echo: None,
                    known: Vec::new(),
                    voices: Vec::new(),
                    music: None,
                    played: played.into_js_value().unchecked_into(),
                    asked: Instant::now(),
                })
            });

            // Stays for good: a phone call or a locked screen can stop the sound again.
            let me = Rc::downgrade(&out);
            let touched = Closure::<dyn FnMut()>::new(move || {
                if let Some(out) = me.upgrade() {
                    out.borrow_mut().wake();
                }
            });
            let touched: js_sys::Function = touched.into_js_value().unchecked_into();
            let window = web_sys::window().ok_or(JsValue::NULL)?;
            for name in TOUCHES {
                // "true" is: before the game gets it, and could keep it for itself.
                window.add_event_listener_with_callback_and_bool(name, &touched, true)?;
            }
            Ok(Self(out))
        }

        pub fn rate(&self) -> u32 {
            self.0.borrow().context.sample_rate() as u32
        }

        pub fn send(&self, news: News) {
            let mut out = self.0.borrow_mut();
            match news {
                // Sound without its game is no reason to stop the game.
                News::Voice(voice) => drop(out.play(voice)),
                News::Music(tune) => {
                    if let Some(old) = out.music.take() {
                        let _ = old.volume.disconnect();
                    }
                    out.music = tune.and_then(|tune| out.begin(tune).ok());
                }
                News::MusicVolume(volume) => {
                    if let Some(music) = &out.music {
                        music.volume.gain().set_value(volume);
                    }
                }
                News::Room(echo, muffle) => {
                    out.muffle.frequency().set_value(super::highest(muffle).min(out.context.sample_rate() * 0.5));
                    drop(out.set_echo(echo));
                }
                // Videos do not play in a browser yet.
                News::Stream(stream) => drop(stream),
            }
        }

        /// Called in every frame.
        pub fn go_on(&self) {
            self.0.borrow_mut().go_on();
        }
    }

    impl Drop for Line {
        fn drop(&mut self) {
            let _ = self.0.borrow().context.close();
        }
    }

    impl Out {
        fn is_running(&self) -> bool {
            self.context.state() == AudioContextState::Running
        }

        /// False while the browser waits for a touch. Everything handed over then would pile up.
        fn is_awake(&self) -> bool {
            self.is_running() || self.asked.elapsed() < WAKING
        }

        fn set_echo(&mut self, much: f32) -> Result<(), JsValue> {
            if much > 0.0 && self.echo.is_none() {
                // What a clap sounds like in a cave: noise that fades out.
                let rate = self.context.sample_rate();
                let mut chance = 0x9E37_79B9u32;
                let sides: [Vec<f32>; 2] = std::array::from_fn(|_| {
                    let one = |i: usize| {
                        chance ^= chance << 13;
                        chance ^= chance >> 17;
                        chance ^= chance << 5;
                        (chance as f32 / u32::MAX as f32 * 2.0 - 1.0) * (-5.0 * i as f32 / rate).exp()
                    };
                    (0..(rate * 1.2) as usize).map(one).collect()
                });
                let (room, volume) = (self.context.create_convolver()?, self.context.create_gain()?);
                room.set_buffer(Some(&buffer(&[&sides[0], &sides[1]], rate)?));
                self.sides.connect_with_audio_node(&room)?;
                room.connect_with_audio_node(&volume)?;
                volume.connect_with_audio_node(&self.all)?;
                self.echo = Some((room, volume));
            }
            if let Some((_, volume)) = &self.echo {
                volume.gain().set_value(much);
            }
            Ok(())
        }

        /// Browsers stay silent until the first click, key or touch.
        fn wake(&mut self) {
            if self.is_running() {
                return;
            }
            if !self.is_awake() {
                // These wait since the last try. Nobody wants to hear them now.
                for (old, _) in self.voices.drain(..) {
                    let _ = old.disconnect();
                }
            }
            self.asked = Instant::now();
            if let Ok(done) = self.context.resume() {
                // The browser may say no. Then the next touch tries again.
                spawn_local(async { drop(JsFuture::from(done).await) });
            }
        }

        fn play(&mut self, voice: Voice) -> Result<(), JsValue> {
            if !self.is_awake() {
                return Ok(());
            }
            let now = self.context.current_time();
            self.voices.retain(|v| v.1 > now);
            if self.voices.len() == MOST_VOICES {
                self.voices.remove(0).0.disconnect()?;
            }
            let sound = self.known(&voice.clip)?;
            let source = self.context.create_buffer_source()?;
            source.set_buffer(Some(&sound));
            let speed = voice.pitch * voice.clip.rate / sound.sample_rate();
            source.playback_rate().set_value(speed);
            for (side, loud) in voice.sides.into_iter().enumerate() {
                let gain = self.context.create_gain()?;
                gain.gain().set_value(voice.volume * loud);
                source.connect_with_audio_node(&gain)?;
                gain.connect_with_audio_node_and_output_and_input(&self.sides, 0, side as u32)?;
            }
            source.start_with_when_and_grain_offset(0.0, voice.at / sound.sample_rate() as f64)?;
            self.voices.push((source, now + sound.duration() / speed as f64));
            Ok(())
        }

        /// This sound in the hands of the browser.
        fn known(&mut self, clip: &Clip) -> Result<AudioBuffer, JsValue> {
            if let Some((_, sound)) = self.known.iter().find(|k| Arc::ptr_eq(&k.0.samples, &clip.samples)) {
                return Ok(sound.clone());
            }
            // Sounds that only this list still has were forgotten by the game.
            self.known.retain(|k| Arc::strong_count(&k.0.samples) > 1);
            // Browsers know only these rates. For others, `play` changes the speed.
            let sound = buffer(&[&clip.samples], clip.rate.clamp(8000.0, 96_000.0))?;
            self.known.push((clip.clone(), sound.clone()));
            Ok(sound)
        }

        fn begin(&self, mut tune: Tune) -> Result<Music, JsValue> {
            let volume = self.context.create_gain()?;
            // The browser does this part, so a new volume is heard at once and not a second later.
            volume.gain().set_value(std::mem::replace(&mut tune.volume, 1.0));
            volume.connect_with_audio_node(&self.all)?;
            Ok(Music { tune, volume, until: 0.0 })
        }

        /// Hands over the next piece of music, if it is time for it.
        fn go_on(&mut self) {
            if !self.is_awake() {
                return;
            }
            let Some(music) = &mut self.music else { return };
            let rate = self.context.sample_rate();
            let now = (self.context.current_time() * rate as f64).ceil();
            if music.until < now {
                // The beginning, or the game was stuck for more than a second.
                music.until = now + (rate * 0.02).round() as f64;
            }
            let ahead = |seconds| now + seconds * rate as f64;
            // Mostly one piece for each call, so that no frame gets slow.
            let mut first = true;
            while music.until < ahead(if first { AHEAD } else { HURRY }) {
                first = false;
                if hand_over(&self.context, music, rate, &self.played).is_err() {
                    return;
                }
            }
        }
    }

    fn hand_over(context: &AudioContext, music: &mut Music, rate: f32, played: &js_sys::Function) -> Result<(), JsValue> {
        let mut sides = [[0.0; PIECE]; 2];
        for i in 0..PIECE {
            [sides[0][i], sides[1][i]] = music.tune.next(rate);
        }
        let source = context.create_buffer_source()?;
        source.set_buffer(Some(&buffer(&[&sides[0], &sides[1]], rate)?));
        source.connect_with_audio_node(&music.volume)?;
        let node: &AudioNode = &source;
        node.add_event_listener_with_callback("ended", played)?;
        source.start_with_when(music.until / rate as f64)?;
        music.until += PIECE as f64;
        Ok(())
    }

    /// One list of samples for each side.
    fn buffer(sides: &[&[f32]], rate: f32) -> Result<AudioBuffer, JsValue> {
        let options = AudioBufferOptions::new(sides[0].len() as u32, rate);
        options.set_number_of_channels(sides.len() as u32);
        let buffer = AudioBuffer::new(&options)?;
        for (i, side) in sides.iter().enumerate() {
            buffer.copy_to_channel(side, i as i32)?;
        }
        Ok(buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_made_sounds_are_loud_enough_and_end_in_silence() {
        for name in SOUNDS {
            let clip = Clip::ready_made(name).unwrap_or_else(|| panic!("{name} is missing"));
            let loudest = clip.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!((0.15..=0.8).contains(&loudest), "{name}: {loudest}");
            assert!(clip.samples[0].abs() < 0.05 && clip.samples.last().unwrap().abs() < 0.01, "{name}");
            let seconds = clip.samples.len() as f32 / clip.rate;
            assert!((0.02..1.2).contains(&seconds), "{name}: {seconds}");
        }
        assert!(Clip::ready_made("banana").is_none());
    }

    fn wav(kind: u16, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut f = b"RIFF\0\0\0\0WAVELIST\x03\0\0\0abc\0fmt \x10\0\0\0".to_vec();
        f.extend(kind.to_le_bytes());
        f.extend(channels.to_le_bytes());
        f.extend(8000u32.to_le_bytes());
        f.extend([0; 6]);
        f.extend(bits.to_le_bytes());
        f.extend(b"data");
        f.extend((data.len() as u32).to_le_bytes());
        f.extend(data);
        f
    }

    #[test]
    fn reads_wav_files() {
        let read = |f: Vec<u8>| Clip::from_wav(&f).unwrap().samples.to_vec();
        assert_eq!(read(wav(1, 1, 8, &[128, 192, 0])), [0.0, 0.5, -1.0]);
        assert_eq!(read(wav(1, 1, 16, &[0, 0, 0, 64])), [0.0, 0.5]);
        assert_eq!(read(wav(1, 2, 16, &[0, 64, 0, 0])), [0.25], "two channels become one");
        assert_eq!(read(wav(1, 1, 24, &[0, 0, 192])), [-0.5]);
        assert_eq!(read(wav(3, 1, 32, &0.75f32.to_le_bytes())), [0.75]);
        assert_eq!(read(wav(3, 1, 32, &f32::NAN.to_le_bytes())), [0.0]);
        let good = wav(1, 2, 16, &[1; 40]);
        for end in 0..good.len() {
            let _ = Clip::from_wav(&good[..end]); // a cut off file must not crash
        }
        assert!(Clip::from_wav(b"hello").is_err());
        assert!(Clip::from_wav(&wav(85, 1, 16, &[0; 4])).unwrap_err().contains("16 bit"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn mixes_ends_and_limits_sounds() {
        let (sender, new) = mpsc::channel();
        let (streams, stream, part) = (Vec::new(), Vec::new(), Vec::new());
        let mut mixer = Mixer { new, voices: Vec::new(), music: None, streams, stream, part, rate: 100.0, echo: Echo::default(), clear: 1.0, soft: Default::default() };
        let clip = Clip { samples: vec![0.1; 50].into(), rate: 50.0 };
        let voice = |pitch| News::Voice(Voice { clip: clip.clone(), at: 0.0, volume: 1.0, pitch, sides: [1.0; 2] });
        sender.send(voice(1.0)).unwrap();
        sender.send(voice(2.0)).unwrap();
        let mut out = [0.0f32; 240];
        mixer.fill(&mut out, 2);
        assert!((out[0] - 0.2).abs() < 0.01 && out[0] == out[1], "both sounds, on both sides");
        assert!((out[2 * 60] - 0.1).abs() < 0.01, "the high one ended after half the time");
        assert_eq!(out[2 * 110], 0.0);
        assert!(mixer.voices.is_empty());

        for _ in 0..500 {
            sender.send(voice(1.0)).unwrap();
        }
        mixer.fill(&mut out[..20], 2);
        assert_eq!(mixer.voices.len(), MOST_VOICES);
        assert!(out[..20].iter().all(|s| (0.9..=1.0).contains(s)), "loud, but not cut off");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_cave_echoes_and_water_muffles() {
        let mut echo = Echo::default();
        assert_eq!(echo.next([0.5, 0.2]), [0.5, 0.2]);
        echo.set(0.5, 1000.0);
        let mut heard = vec![echo.next([1.0, 0.0])];
        heard.extend((0..4000).map(|_| echo.next([0.0; 2])));
        let loud = |part: std::ops::Range<usize>| heard[part].iter().map(|s| s[0].abs()).fold(0.0, f32::max);
        assert!(heard[0] == [1.0, 0.0] && loud(1..400) > 0.1 && loud(3500..4000) < 0.001, "{} {}", loud(1..400), loud(3500..4000));

        let (sender, new) = mpsc::channel();
        let mut mixer = Mixer { new, voices: Vec::new(), music: None, streams: Vec::new(), stream: Vec::new(), part: Vec::new(), rate: 40_000.0, echo: Echo::default(), clear: 1.0, soft: Default::default() };
        let mut loudest = |swing: usize, muffle: f32| {
            let clip = Clip { samples: (0..4000).map(|i| if i / swing % 2 == 0 { 0.3 } else { -0.3 }).collect(), rate: 40_000.0 };
            sender.send(News::Room(0.0, muffle)).unwrap();
            sender.send(News::Voice(Voice { clip, at: 0.0, volume: 1.0, pitch: 1.0, sides: [1.0; 2] })).unwrap();
            let mut out = [0.0f32; 8000];
            mixer.fill(&mut out, 2);
            out[4000..].iter().fold(0.0f32, |m, s| m.max(s.abs()))
        };
        // A very high and a very low sound.
        assert!(loudest(2, 0.0) > 0.25 && loudest(2, 1.0) < 0.05 && loudest(1000, 1.0) > 0.25);
    }

    #[test]
    fn short_sounds_can_be_mp3_or_ogg_too() {
        for file in [&include_bytes!("../tests/sounds/beep.mp3")[..], include_bytes!("../tests/sounds/beep.ogg")] {
            let clip = Clip::from_file(file.to_vec()).unwrap();
            assert!((0.45..0.6).contains(&(clip.samples.len() as f32 / clip.rate)));
        }
        assert!(Clip::from_file(b"hello".to_vec()).is_err());
    }

    #[test]
    fn the_same_sound_plays_once_each_frame() {
        let mut s = Speaker::default();
        s.play(SoundId(0), 0.2, 1.0);
        s.play(SoundId(0), 0.9, 1.5);
        s.play(SoundId(0), 0.5, 1.0);
        s.play(SoundId(1), f32::NAN, f32::NAN);
        assert_eq!(s.asked.len(), 2);
        assert_eq!(s.asked[0], (SoundId(0), 0.9, 1.5, 0.0));
        assert!(s.asked[1].1.is_finite() && s.asked[1].2 > 0.0);
        s.send(); // without a loudspeaker nothing bad happens
    }
}
