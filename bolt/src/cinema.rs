//! Berries that show a video. All berries of one kind show the same picture.

use crate::files::Film;
use crate::world::World;
use boltberry::{Engine, Sounding, TextureId, VideoPicture};
use boltberry_script::Picture;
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
        Self { shows: world.program().kinds.iter().enumerate().filter_map(one).collect() }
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

    /// Call it after every step of the world. Gives back what went wrong.
    pub fn step(&mut self, engine: &mut Engine, world: &World, dt: f32) -> Option<String> {
        let mut problem = None;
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
            let (again, volume) = (table.column(again)[row] > 0.0, table.column(volume)[row]);
            match &mut show.state {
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
                        engine.berries.table_mut(world.kinds()[show.kind]).column_mut(ended).fill(1.0);
                    }
                }
                State::Broken => {
                    // Go on as if it was over, so a game does not wait forever.
                    engine.berries.table_mut(world.kinds()[show.kind]).column_mut(ended).fill(1.0);
                }
            }
        }
        problem
    }
}
