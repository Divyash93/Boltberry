//! Berries that show a video. All berries of one kind show the same picture.

use crate::files::Film;
use crate::world::World;
use boltberry::{Engine, Sounding, TextureId, VideoPicture};
use boltberry_script::Picture;
#[cfg(target_arch = "wasm32")]
use crate::boltberry_video::{Frame, Kind, Settings, Video, VideoSound};
#[cfg(not(target_arch = "wasm32"))]
use boltberry_video::{Frame, Kind, Settings, Video, VideoSound};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

enum State {
    /// No berry shows it.
    Waiting,
    Opening(mpsc::Receiver<Result<Video, String>>),
    Playing(Box<Video>, Arc<AtomicU32>),
    Broken,
}

struct Show {
    kind: usize,
    film: Arc<Film>,
    texture: TextureId,
    state: State,
    /// Seconds that were played.
    now: f64,
}

/// Everything that shows a video in this game.
#[derive(Default)]
pub struct Cinema {
    shows: Vec<Show>,
    /// Kinds whose video was over in the last step.
    pub ended: Vec<usize>,
}

/// The sound of a video, as loud as the script wants it.
struct Loud(VideoSound, Arc<AtomicU32>);

impl Sounding for Loud {
    fn pull(&mut self, out: &mut [[f32; 2]]) {
        self.0.pull(out);
        let volume = f32::from_bits(self.1.load(Relaxed));
        out.iter_mut().flatten().for_each(|s| *s *= volume);
    }

    fn is_over(&self) -> bool {
        self.0.is_gone()
    }
}

/// Gives a picture to the graphics card.
pub fn paint(engine: &mut Engine, id: TextureId, f: &Frame) {
    let (bright, tint) = f.planes();
    engine.update_video(id, &VideoPicture { width: f.width, height: f.height, bright, tint, colors: f.colors });
}

impl Cinema {
    pub fn new(world: &World, films: &[(Arc<Film>, TextureId)]) -> Self {
        let one = |(kind, info): (usize, &boltberry_script::KindInfo)| {
            let Picture::Video(i) = info.picture else { return None };
            let (film, texture) = films[i].clone();
            Some(Show { kind, film, texture, state: State::Waiting, now: 0.0 })
        };
        Self { shows: world.program().kinds.iter().enumerate().filter_map(one).collect(), ended: Vec::new() }
    }

    /// Keeps videos going that are still there after a change of the script.
    pub fn go_on_from(&mut self, old: Self) {
        for show in old.shows {
            let same = |s: &&mut Show| Arc::ptr_eq(&s.film, &show.film) && matches!(s.state, State::Waiting);
            if let Some(new) = self.shows.iter_mut().find(same) {
                (new.state, new.now) = (show.state, show.now);
            }
        }
    }

    /// How far each video is, in seconds.
    pub fn times(&self) -> Vec<f64> {
        let one = |s: &Show| if let State::Playing(video, _) = &s.state { video.position() } else { s.now };
        self.shows.iter().map(one).collect()
    }

    /// Puts back what [`Cinema::times`] gave. The videos only go there with [`Cinema::jump`].
    pub fn set_times(&mut self, times: &[f64]) {
        self.shows.iter_mut().zip(times).for_each(|(show, now)| show.now = *now);
    }

    /// Instead of [`Cinema::step`], while old frames are played again without showing them.
    pub fn follow(&mut self, engine: &Engine, world: &World, dt: f32) {
        for show in &mut self.shows {
            let info = &world.program().kinds[show.kind];
            let playing = info.columns.iter().position(|c| c.0 == "playing").expect("always there");
            let table = engine.berries.table(world.kinds()[show.kind]);
            match (0..table.len()).find(|row| !table.is_leaving(*row)) {
                None => show.now = 0.0,
                Some(row) if table.column(playing)[row] > 0.0 && (info.always || !world.paused()) => show.now += dt as f64,
                Some(_) => {}
            }
        }
    }

    /// Every video goes to where the game is now.
    pub fn jump(&mut self) {
        for show in &mut self.shows {
            if let State::Playing(video, _) = &mut show.state {
                let long = video.duration();
                video.seek(if long > 0.0 { show.now % long } else { show.now });
            }
        }
    }

    /// While the game is held: no video goes on, but one that was sent somewhere shows its picture.
    pub fn rest(&mut self, engine: &mut Engine) {
        for show in &mut self.shows {
            if let State::Playing(video, _) = &mut show.state {
                video.set_paused(true);
                if let Some(frame) = video.frame(show.now) {
                    paint(engine, show.texture, frame);
                }
            }
        }
    }

    /// Call it after every step of the world. Gives back what went wrong.
    pub fn step(&mut self, engine: &mut Engine, world: &World, dt: f32) -> Option<String> {
        let mut problem = None;
        self.ended.clear();
        for show in &mut self.shows {
            let info = &world.program().kinds[show.kind];
            let column = |name: &str| info.columns.iter().position(|c| c.0 == name).expect("always there");
            let [playing, again, volume, ended] = ["playing", "loop", "volume", "ended"].map(column);
            let table = engine.berries.table(world.kinds()[show.kind]);
            let Some(row) = (0..table.len()).find(|row| !table.is_leaving(*row)) else {
                if let State::Playing(video, _) = std::mem::replace(&mut show.state, State::Waiting) {
                    // Closing waits for its threads, so the game does not do it.
                    std::thread::spawn(move || drop(video));
                    // The next time it begins with its first picture.
                    if let Some(first) = &show.film.first {
                        paint(engine, show.texture, first);
                    }
                }
                continue;
            };
            let playing = table.column(playing)[row] > 0.0 && (info.always || !world.paused());
            let (again, volume) = (table.column(again)[row] > 0.0, table.column(volume)[row] * world.volumes()[1]);
            match &mut show.state {
                // Videos can not be shown there yet.
                State::Waiting if cfg!(target_arch = "wasm32") => show.state = State::Broken,
                State::Waiting => {
                    let (send, answer) = mpsc::channel();
                    let film = show.film.clone();
                    let sound_rate = engine.speaker.rate();
                    std::thread::spawn(move || {
                        let settings = Settings { sound_rate, kind: Kind::Nv12, graphics_card: true };
                        let _ = send.send(film.open(&settings));
                    });
                    (show.state, show.now) = (State::Opening(answer), 0.0);
                }
                State::Opening(answer) => match answer.try_recv() {
                    Ok(Ok(mut video)) => {
                        let loud = Arc::new(AtomicU32::new(0));
                        if let Some(sound) = video.take_sound() {
                            engine.speaker.play_stream(Box::new(Loud(sound, loud.clone())));
                        }
                        show.state = State::Playing(Box::new(video), loud);
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Ok(Err(e)) => {
                        problem = Some(format!("I can not play {}: {e}", show.film.name));
                        show.state = State::Broken;
                    }
                    Err(_) => show.state = State::Broken,
                },
                State::Playing(video, loud) => {
                    loud.store(volume.max(0.0).min(4.0).to_bits(), Relaxed);
                    video.set_paused(!playing);
                    video.set_looping(again);
                    show.now += dt as f64;
                    if let Some(frame) = video.frame(show.now) {
                        paint(engine, show.texture, frame);
                    }
                    if video.is_over() {
                        self.ended.push(show.kind);
                        engine.berries.table_mut(world.kinds()[show.kind]).column_mut(ended).fill(1.0);
                    }
                }
                State::Broken => {
                    // Go on as if it was over, so a game does not wait forever.
                    self.ended.push(show.kind);
                    engine.berries.table_mut(world.kinds()[show.kind]).column_mut(ended).fill(1.0);
                }
            }
        }
        problem
    }
}
