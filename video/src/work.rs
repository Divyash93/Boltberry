//! The two threads that work ahead: one decodes pictures, one decodes sound.

use crate::media::{Media, Picture, Pictures, Sounds, Source};
use crate::{Order, RING, Settings, Shared, WAITING};
use std::sync::atomic::Ordering::*;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// Why a worker stopped with what it did.
struct Interrupted;

impl Shared {
    fn interrupted(&self, order: &Order) -> bool {
        self.stop.load(Acquire) || self.order.load(Acquire) != order.number
    }

    /// Sleeps until `ready`. The short sleeps are for the sound thread, which does not ring.
    fn wait(&self, order: &Order, ready: impl Fn(&crate::Queue) -> bool) -> Result<(), Interrupted> {
        let mut queue = self.queue();
        loop {
            if self.interrupted(order) {
                return Err(Interrupted);
            }
            if ready(&queue) {
                return Ok(());
            }
            let nap = Duration::from_millis(100);
            queue = self.bell.wait_timeout(queue, nap).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Waits for an order after this one. `None` when the video is dropped.
    fn next_order(&self, last: &Order) -> Option<Order> {
        let _ = self.wait(last, |_| false);
        if self.stop.load(Acquire) { None } else { Some(self.queue().order) }
    }

    fn known_length(&self, order: &Order) -> Result<i64, Interrupted> {
        self.wait(order, |_| self.length.load(Acquire) < i64::MAX)?;
        Ok(self.length.load(Acquire))
    }
}

type Opened = Result<((u32, u32), bool), String>;

pub fn pictures(shared: &Shared, source: &Source, settings: &Settings, say: Sender<Opened>) {
    let media = match Media::start() {
        Ok(media) => media,
        Err(e) => return drop(say.send(Err(e))),
    };
    // Whatever is wrong with the graphics card, the processor can still do it.
    let on_card = settings.graphics_card.then(|| Pictures::open(&media, source, true).ok()).flatten();
    let reader = match on_card.map_or_else(|| Pictures::open(&media, source, false), Ok) {
        Ok(reader) => reader,
        Err(e) => return drop(say.send(Err(e))),
    };
    if let Some(seconds) = reader.duration {
        shared.length.store(shared.ticks(seconds).max(1), Release);
    }
    let _ = say.send(Ok((reader.shape.shown(), reader.on_card)));
    let (now, two_seconds) = (Instant::now(), 2 * shared.ticks(1.0));
    let mut worker =
        PictureWorker { shared, media: &media, source, settings, reader, turned: Vec::new(), pushed: now, patience: two_seconds, no_jump: 0 };
    let mut order = Order::default();
    while let Some(next) = shared.next_order(&order) {
        order = next;
        let _ = worker.play(&order);
    }
}

struct PictureWorker<'a> {
    shared: &'a Shared,
    media: &'a Media,
    source: &'a Source,
    settings: &'a Settings,
    reader: Pictures,
    /// Memory for turning pictures.
    turned: Vec<u8>,
    /// When the last picture was handed over.
    pushed: Instant,
    /// Jumping ahead is not tried again before this tick, and how long to wait after it.
    no_jump: i64,
    patience: i64,
}

impl PictureWorker<'_> {
    /// Decodes round after round, until something else is wanted. The player decides where to
    /// stop, so the start of the next round is always ready.
    fn play(&mut self, order: &Order) -> Result<(), Interrupted> {
        let mut round = order.start - order.target;
        let mut from = order.target;
        loop {
            let mut any = false;
            let mut last = 0;
            let mut before = None;
            if let Err(e) = self.reader.seek(from as f64 / self.shared.rate) {
                self.shared.complain(e);
            }
            let jump = loop {
                if self.shared.interrupted(order) {
                    return Err(Interrupted);
                }
                let picture = match self.reader.next() {
                    Ok(Some(picture)) => picture,
                    Ok(None) => break None,
                    Err(_) if self.reader.on_card => match Pictures::open(self.media, self.source, false) {
                        // The graphics card can be gone, for example after the laptop slept. The
                        // processor goes on at the same place.
                        Ok(reader) => {
                            self.reader.replace(reader);
                            break Some(round + last.max(from));
                        }
                        Err(e) => {
                            self.shared.complain(e);
                            break None;
                        }
                    },
                    Err(e) => {
                        self.shared.complain(format!("the video is broken after {:.1} seconds: {e}", last as f64 / self.shared.rate));
                        break None;
                    }
                };
                any = true;
                last = self.shared.ticks(picture.time + picture.length);
                if last <= from {
                    // Decoding starts at a full picture, which can be long before the target.
                    before = Some(picture);
                    continue;
                }
                before = None;
                if self.shared.ticks(picture.time) >= self.shared.length.load(Relaxed) {
                    break None;
                }
                if let Some(jump) = self.hand_over(&picture, round, order)? {
                    break Some(jump);
                }
            };
            if let Some(jump) = jump {
                let length = self.shared.length.load(Relaxed);
                while jump - round >= length {
                    round += length;
                }
                from = jump - round;
                continue;
            }
            // The target was after the last picture, so that one is the right one.
            if let Some(picture) = before {
                self.hand_over(&picture, round, order)?;
            }
            if !any && from == 0 {
                self.shared.complain("there is no picture in this video".into());
                return Ok(());
            }
            let _ = self.shared.length.compare_exchange(i64::MAX, last.max(1), AcqRel, Relaxed);
            round += self.shared.length.load(Relaxed);
            from = 0;
        }
    }

    /// Puts a picture into the queue, or drops it when it is late. Gives a place to jump to when
    /// decoding is hopelessly behind.
    fn hand_over(&mut self, picture: &Picture, round: i64, order: &Order) -> Result<Option<i64>, Interrupted> {
        let shared = self.shared;
        shared.wait(order, |queue| queue.frames.len() < WAITING)?;
        let at = round + shared.ticks(picture.time);
        let clock = shared.clock.load(Relaxed);
        let late = clock - (at + shared.ticks(picture.length));
        if late > shared.ticks(1.0) && clock > self.no_jump {
            // A jump can land on the same full picture again. So wait longer after each try.
            self.no_jump = clock + self.patience;
            self.patience *= 2;
            return Ok(Some(clock));
        }
        if late <= 0 {
            self.patience = 2 * shared.ticks(1.0);
        } else if self.pushed.elapsed() < Duration::from_millis(100) {
            shared.dropped.fetch_add(1, Relaxed);
            return Ok(None);
        }
        let mut frame = shared.queue().spare.pop().unwrap_or_default();
        (frame.time, frame.at) = (picture.time, at as f64);
        let (shape, turned) = (&self.reader.shape, &mut self.turned);
        let written = self.reader.look(picture, |planes| planes.write(shape, self.settings.kind, &mut frame, turned));
        let mut queue = shared.queue();
        match written {
            Ok(()) if queue.order.number == order.number => queue.frames.push_back((order.number, frame)),
            _ => queue.spare.push(frame),
        }
        self.pushed = Instant::now();
        drop(queue);
        written.unwrap_or_else(|e| shared.complain(e));
        Ok(None)
    }
}

pub fn sound(shared: &Shared, source: &Source, rate: u32, say: Sender<Result<bool, String>>) {
    let opened = Media::start().and_then(|media| Ok((Sounds::open(&media, source, rate)?, media)));
    let (mut reader, _media) = match opened {
        Ok((Some(reader), media)) => (reader, media),
        Ok((None, _)) => return drop(say.send(Ok(false))),
        Err(e) => return drop(say.send(Err(e))),
    };
    let _ = say.send(Ok(true));
    let mut order = Order::default();
    while let Some(next) = shared.next_order(&order) {
        order = next;
        let _ = SoundWorker { shared, order: &order, at: order.start }.play(&mut reader);
    }
}

struct SoundWorker<'a> {
    shared: &'a Shared,
    order: &'a Order,
    /// The next tick to write.
    at: i64,
}

impl SoundWorker<'_> {
    fn play(&mut self, reader: &mut Sounds) -> Result<(), Interrupted> {
        let shared = self.shared;
        let mut round = self.order.start - self.order.target;
        let mut from = self.order.target;
        // A little more or less than the time that was told is only rounding.
        let near = shared.ticks(0.005);
        loop {
            let mut any = false;
            let mut first = true;
            if let Err(e) = reader.seek(from as f64 / shared.rate) {
                shared.complain(e);
            }
            let jump = loop {
                if shared.interrupted(self.order) {
                    return Err(Interrupted);
                }
                let (time, mut samples) = match reader.next() {
                    Ok(Some(sound)) => sound,
                    Ok(None) => break None,
                    Err(e) => {
                        shared.complain(format!("the sound is broken: {e}"));
                        break None;
                    }
                };
                any = true;
                let start = round + shared.ticks(time);
                if first || (start - self.at).abs() > near {
                    if start > self.at {
                        self.silence(start)?;
                    }
                    samples = &samples[(self.at - start).clamp(0, samples.len() as i64) as usize..];
                    first = samples.is_empty();
                }
                let end = round.saturating_add(shared.length.load(Relaxed));
                samples = &samples[..samples.len().min((end - self.at).max(0) as usize)];
                self.write(samples)?;
                if self.at >= end {
                    break None;
                }
                let read = shared.read.load(Relaxed);
                if read - self.at > shared.ticks(2.0) {
                    break Some(read);
                }
            };
            let length = shared.known_length(self.order)?;
            if let Some(jump) = jump {
                while jump - round >= length {
                    round += length;
                }
                (self.at, from) = (jump, jump - round);
                continue;
            }
            if !any && from == 0 {
                shared.complain("the sound of this video is empty".into());
                shared.sound_ready.store(u32::MAX, Release);
                return Ok(());
            }
            round += length;
            self.silence(round)?;
            from = 0;
        }
    }

    fn silence(&mut self, until: i64) -> Result<(), Interrupted> {
        while self.at < until {
            let count = (until - self.at).min(1024) as usize;
            self.write(&[[0.0; 2]; 1024][..count])?;
        }
        Ok(())
    }

    fn write(&mut self, samples: &[[f32; 2]]) -> Result<(), Interrupted> {
        let shared = self.shared;
        for samples in samples.chunks(1024) {
            // Before the start, `read` is still at the old place.
            let full = |at: i64| at + samples.len() as i64 - shared.read.load(Acquire).max(self.order.start) > RING as i64;
            if full(self.at) {
                shared.wait(self.order, |_| !full(self.at))?;
            }
            for (i, [left, right]) in samples.iter().enumerate() {
                let both = (left.to_bits() as u64) << 32 | right.to_bits() as u64;
                shared.ring[(self.at + i as i64) as usize % RING].store(both, Relaxed);
            }
            self.at += samples.len() as i64;
            shared.write.store(self.at, Release);
            if self.at >= self.order.start + shared.ticks(0.1) {
                shared.sound_ready.store(self.order.number, Release);
            }
        }
        Ok(())
    }
}
