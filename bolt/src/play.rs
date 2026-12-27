//! Plays a game, and changes it while it runs when its files change.

use crate::actors::Puppet;
use crate::cinema::{Cinema, paint};
use crate::files::{Album, Film, Files, Loaded, Rig, Stamp};
use crate::monitor::Monitor;
use crate::show::Show;
use crate::world::{Pictures, Sheet, World};
use boltberry::*;
use boltberry_script::KEYS;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Seconds between looks at the files.
pub const LOOK_AGAIN: f32 = 0.2;

pub struct Play {
    pub place: PathBuf,
    loaded: Option<Loaded>,
    pub album: Album,
    /// What the graphics card has for each picture file, to send only new ones.
    on_card: Vec<(TextureId, Arc<Frames>, Filter)>,
    /// The same for characters with bones and for videos.
    rigs_on_card: Vec<(Arc<Rig>, Vec<TextureId>, Filter)>,
    films_on_card: Vec<(Arc<Film>, TextureId)>,
    cinema: Cinema,
    used: Vec<PathBuf>,
    /// The engine's number for each sound of the program.
    sounds: Vec<SoundId>,
    songs: Vec<Song>,
    /// Particles, lights, screen effects and shaders.
    pub show: Show,
    monitor: Monitor,
    pub world: Option<World>,
    pub pictures: Pictures,
    keys: Vec<Key>,
    title: String,
    /// Always at the end of the title.
    pub title_end: &'static str,
    /// The first line of a mistake, shown in the window title until it is fixed.
    mistake: Option<String>,
    pub stamp: Stamp,
    look_again: f32,
    /// What stands in the file with the saved values, and the seconds until the next look at them.
    kept: String,
    keep_again: f32,
    /// Only for finished games: the file for saved values, and where to put what went wrong.
    pub finished: Option<(Option<PathBuf>, Arc<Mutex<Option<String>>>)>,
    /// True until the mouse is let go. The click on "Play" is not a click in the game.
    mouse_waits: bool,
}

impl Play {
    pub fn new(place: PathBuf, files: Files, loaded: Loaded, album: Album) -> Self {
        Self {
            stamp: Files::stamp(&place, &files.used),
            used: files.used,
            album,
            on_card: Vec::new(),
            rigs_on_card: Vec::new(),
            films_on_card: Vec::new(),
            cinema: Cinema::default(),
            title: loaded.program.game.title.clone(),
            title_end: "",
            place,
            loaded: Some(loaded),
            sounds: Vec::new(),
            songs: Vec::new(),
            show: Show::default(),
            monitor: Monitor::default(),
            world: None,
            pictures: Pictures::default(),
            keys: keys(),
            mistake: None,
            look_again: LOOK_AGAIN,
            kept: String::new(),
            keep_again: 1.0,
            finished: None,
            mouse_waits: true,
        }
    }

    /// Without a game yet, for the editor.
    pub fn nothing(place: PathBuf) -> Self {
        let texts = [(PathBuf::from("game.berry"), "game\n".to_string())].into();
        let (mut files, mut album) = (Files::new(&place, &texts), Album::default());
        let loaded = files.load(&mut album).unwrap_or_else(|_| unreachable!("an empty game is fine"));
        Self::new(place, files, loaded, album)
    }

    /// Also looks for changes of these pictures and sounds from now on.
    pub fn watch(&mut self, used: &[PathBuf]) {
        if self.used != used {
            self.used = used.to_vec();
            self.stamp = Files::stamp(&self.place, &self.used);
        }
    }

    /// Starts a game from the beginning.
    pub fn begin(&mut self, engine: &mut Engine, mut loaded: Loaded) {
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let random = time.map_or(1, |t| t.subsec_nanos());
        self.use_files(engine, &mut loaded);
        self.monitor.forget();
        self.monitor.held = false;
        engine.berries = Berries::default();
        let mut world = World::new(loaded.program, &mut engine.berries, &self.pictures, random);
        if !world.program().saved.is_empty() {
            world.use_saved(&std::fs::read_to_string(self.keep_file()).unwrap_or_default());
        }
        self.kept = world.saved();
        self.cinema = Cinema::new(&world, &self.films_on_card);
        self.world = Some(world);
        self.mouse_waits = true;
        self.mistake = None;
        self.show.begin(engine);
        self.use_settings(engine);
        self.use_eye(engine, loaded.shaders);
    }

    /// Where the values stand that the game saves.
    fn keep_file(&self) -> PathBuf {
        if let Some((Some(file), _)) = &self.finished {
            return file.clone();
        }
        if crate::files::is_script(&self.place) {
            self.place.with_extension("saved.txt")
        } else {
            self.place.join("saved.txt")
        }
    }

    /// Writes down the values that the game saves, if they changed.
    pub fn keep_values(&mut self) {
        self.keep_again = 1.0;
        let Some(now) = self.world.as_ref().map(World::saved).filter(|now| *now != self.kept) else { return };
        // First into another file, so the old values are safe if the computer stops right now.
        let (file, new) = (self.keep_file(), self.keep_file().with_extension("new"));
        if self.finished.is_some() {
            let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
        }
        match std::fs::write(&new, &now).and_then(|_| std::fs::rename(&new, &file)) {
            Ok(()) => {}
            Err(e) => println!("I can not save into {}: {e}", file.display()),
        }
        self.kept = now;
    }

    /// True after a file was changed, once.
    pub fn files_changed(&mut self) -> bool {
        let stamp = Files::stamp(&self.place, &self.used);
        let changed = stamp != self.stamp;
        self.stamp = stamp;
        changed
    }

    /// Reads all files again.
    pub fn read_files(&mut self) -> Result<(Files, Loaded), String> {
        let read = Files::read(&self.place).and_then(|mut files| {
            let loaded = files.load(&mut self.album);
            if !files.used.is_empty() {
                // Also watch files that are still missing, so adding them is noticed.
                self.used = files.used.clone();
            }
            let loaded = loaded.map_err(|e| files.explain(&e))?;
            Ok((files, loaded))
        });
        self.stamp = Files::stamp(&self.place, &self.used);
        read
    }

    /// Gives the engine all pictures and sounds of the game.
    fn use_files(&mut self, engine: &mut Engine, loaded: &mut Loaded) {
        let filter = if loaded.program.game.sharp { Filter::Sharp } else { Filter::Smooth };
        for (i, new) in loaded.pictures.iter().enumerate() {
            let known = self.on_card.get(i);
            if known.is_some_and(|(_, old, f)| Arc::ptr_eq(old, new) && *f == filter) {
                continue;
            }
            let id = known.map(|k| k.0).unwrap_or_else(|| engine.add_texture(1, 1, &[0; 4], filter));
            let Picture { width, height, rgba } = &new.picture;
            if new.parts.len() > 1 {
                engine.replace_frames(id, &new.picture, filter);
            } else {
                engine.replace_texture(id, *width, *height, rgba, filter);
            }
            let card = (id, new.clone(), filter);
            if i < self.on_card.len() { self.on_card[i] = card } else { self.on_card.push(card) }
        }
        let sheet = |c: &(TextureId, Arc<Frames>, Filter)| Sheet { texture: c.0, frames: c.1.clone() };
        self.pictures.files = self.on_card.iter().map(sheet).collect();
        for (i, rig) in loaded.rigs.iter().enumerate() {
            let known = self.rigs_on_card.get(i);
            if known.is_some_and(|(old, _, f)| Arc::ptr_eq(old, rig) && *f == filter) {
                continue;
            }
            let mut ids = known.map_or(Vec::new(), |k| k.1.clone());
            for (page, (picture, smooth)) in rig.pages.iter().enumerate() {
                if page == ids.len() {
                    ids.push(engine.add_texture(1, 1, &[0; 4], filter));
                }
                let filter = if *smooth { filter } else { Filter::Sharp };
                // Many small pictures lie side by side in a page, so it is only made a bit smaller.
                engine.replace_frames(ids[page], picture, filter);
            }
            let card = (rig.clone(), ids, filter);
            if i < self.rigs_on_card.len() { self.rigs_on_card[i] = card } else { self.rigs_on_card.push(card) }
        }
        let puppet = |c: &(Arc<Rig>, Vec<TextureId>, Filter)| Puppet { rig: c.0.clone(), textures: c.1.clone() };
        self.pictures.puppets = self.rigs_on_card.iter().map(puppet).collect();
        for (i, film) in loaded.films.iter().enumerate() {
            let known = self.films_on_card.get(i);
            if known.is_some_and(|(old, _)| Arc::ptr_eq(old, film)) {
                continue;
            }
            let id = known.map(|k| k.1).unwrap_or_else(|| engine.add_texture(1, 1, &[0, 0, 0, 255], Filter::Smooth));
            if let Some(first) = &film.first {
                paint(engine, id, first);
            }
            if i < self.films_on_card.len() { self.films_on_card[i] = (film.clone(), id) } else { self.films_on_card.push((film.clone(), id)) }
        }
        self.pictures.videos = self.films_on_card.iter().map(|f| f.1).collect();
        self.songs = std::mem::take(&mut loaded.songs);
        let clips = std::mem::take(&mut loaded.clips);
        engine.speaker.forget_all();
        self.sounds = clips.into_iter().map(|clip| engine.speaker.add(clip)).collect();
    }

    /// Tells the engine about effects and shaders.
    fn use_eye(&mut self, engine: &mut Engine, shaders: Vec<String>) {
        let program = self.world.as_ref().unwrap().program();
        if let Some(wrong) = self.show.use_program(engine, program, &self.pictures, shaders) {
            println!("\n{wrong}\n");
            self.mistake = wrong.lines().next().map(Into::into);
        }
    }

    /// Berries have their shaders in the editor too. Without `visible`, nothing has one.
    pub fn show_shaders(&self, engine: &mut Engine, visible: bool, time: f32) {
        engine.eye.shaded.clear();
        if let (true, Some(world)) = (visible, &self.world) {
            self.show.shade(engine, world, time);
        }
    }

    fn use_settings(&self, engine: &mut Engine) {
        let game = &self.world.as_ref().unwrap().program().game;
        // Screen colours to amounts of light, by the official sRGB formula.
        let light = |c: u8| match c as f64 / 255.0 {
            c if c <= 0.04045 => c / 12.92,
            c => ((c + 0.055) / 1.055).powf(2.4),
        };
        engine.background = [light(game.background[0]), light(game.background[1]), light(game.background[2])];
    }

    fn look_for_changes(&mut self, engine: &mut Engine) {
        if !self.files_changed() {
            return;
        }
        match self.read_files() {
            Ok((_, mut loaded)) => {
                self.use_files(engine, &mut loaded);
                let world = self.world.as_mut().unwrap();
                self.monitor.forget();
                world.replace(loaded.program, &mut engine.berries, &self.pictures);
                let old = std::mem::replace(&mut self.cinema, Cinema::new(world, &self.films_on_card));
                self.cinema.go_on_from(old);
                self.use_settings(engine);
                self.mistake = None;
                self.use_eye(engine, loaded.shaders);
                println!("Changed.");
            }
            Err(e) => {
                println!("\n{e}\n\nThe game goes on with the old script until this is fixed.");
                self.mistake = e.lines().next().map(Into::into);
            }
        }
    }
}

impl Game for Play {
    fn start(&mut self, engine: &mut Engine) {
        let (size, pixels) = ball();
        self.pictures = Pictures {
            ball: engine.add_texture(size, size, &pixels, Filter::Smooth),
            square: engine.add_texture(1, 1, &[255; 4], Filter::Sharp),
            letters: engine.letters.texture(),
            ..Pictures::default()
        };
        engine.auto_camera = false;
        let loaded = self.loaded.take().unwrap();
        self.begin(engine, loaded);
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        if let Some(problem) = self.frame(engine, dt) {
            match &self.finished {
                Some((_, place)) => *place.lock().unwrap() = Some(problem),
                None => println!("\n{problem}\n"),
            }
            self.keep_values();
            engine.quit();
        }
    }

    fn end(&mut self, _: &mut Engine) {
        self.keep_values();
    }
}

impl Play {
    /// Plays one frame. Gives back what went wrong, if the game can not go on.
    pub fn frame(&mut self, engine: &mut Engine, dt: f32) -> Option<String> {
        // A finished game keeps its numbers for itself.
        let dt = if self.finished.is_some() { dt } else { self.monitor.time(engine, dt) };
        let held = self.monitor.held && dt == 0.0;
        self.look_again -= dt;
        if self.look_again <= 0.0 && self.finished.is_none() {
            self.look_again = LOOK_AGAIN;
            self.look_for_changes(engine);
        }
        let world = self.world.as_mut().unwrap();

        let window = engine.size().max(Vec2::ONE);
        world.point(window, engine.mouse(), engine.wheel());
        let buttons = [Mouse::Left, Mouse::Right];
        self.mouse_waits &= buttons.iter().any(|b| engine.mouse_down(*b) || engine.mouse_pressed(*b).is_some());
        for (i, button) in buttons.into_iter().enumerate() {
            let i = self.keys.len() + i;
            world.ctx.host.keys[i] = (engine.mouse_down(button) && !self.mouse_waits) as u8;
            world.ctx.host.keys[i + KEYS.len()] = (engine.mouse_pressed(button).is_some() && !self.mouse_waits) as u8;
        }
        for (i, key) in self.keys.iter().enumerate() {
            world.ctx.host.keys[i] = engine.key(*key) as u8;
            world.ctx.host.keys[i + KEYS.len()] = engine.key_pressed(*key) as u8;
        }
        // A gamepad works like the keys, so games made for the keyboard need nothing new.
        let pad = &engine.gamepad;
        let (down, pressed) = world.ctx.host.keys.split_at_mut(KEYS.len());
        add_pad(down, |button| pad.down(button));
        add_pad(pressed, |button| pad.pressed(button));
        let values = [pad.left.x, pad.left.y, pad.right.x, pad.right.y, pad.triggers[0], pad.triggers[1]];
        for (name, value) in PAD_VALUES.iter().zip(values) {
            if let Some(place) = world.program().find(name) {
                world.ctx.host.shared[place] = value;
            }
        }
        if !held {
            world.step(&mut engine.berries, dt);
        }
        let views = world.views(window);
        let views = self.show.frame(engine, world, views, dt);
        [engine.camera, engine.screen] = views.map(|v| Camera::flat(v.center, v.width * window / window.x));
        world.write(&mut engine.berries, &mut engine.letters, views);
        self.monitor.draw(engine, world, &self.pictures, views);
        let view = world.views(window)[0];
        for (sound, volume, pitch, from) in world.ctx.host.played.drain(..) {
            let (loud, side) = heard(from.into(), view);
            engine.speaker.play_from(self.sounds[sound as usize], volume * loud, pitch, side);
        }
        match world.ctx.host.music.take() {
            Some(Some((song, volume))) => engine.speaker.play_music(&self.songs[song as usize], volume),
            Some(None) => engine.speaker.stop_music(),
            None => {}
        }

        let mut problem = world.problem.take();
        if let Some(video) = self.cinema.step(engine, world, dt) {
            problem.get_or_insert(video);
        }
        let title = match (&self.mistake, &world.ctx.host.shown) {
            (Some(mistake), _) => format!("Mistake in {mistake}"),
            (None, Some(shown)) => shown.clone(),
            _ => world.program().game.title.clone(),
        };
        self.set_title(engine, title + self.title_end);
        self.keep_again -= dt;
        if self.keep_again <= 0.0 {
            self.keep_values();
        }
        problem
    }

    pub fn set_title(&mut self, engine: &Engine, title: String) {
        if title != self.title {
            engine.set_title(&title);
            self.title = title;
        }
    }
}

/// How loud a sound from this place is, from 0 to 1, and from which side it comes. In the picture everything is
/// loud. Outside it gets quieter, down to nothing at three times the way to the edge.
fn heard(from: Vec2, view: View) -> (f32, f32) {
    let far = (from - view.center) / (view.width * 0.5).max(1.0);
    if !far.is_finite() {
        return (1.0, 0.0);
    }
    let loud = ((3.0 - far.length()) * 0.5).clamp(0.0, 1.0);
    (loud * loud, (far.x * 0.8).clamp(-0.8, 0.8))
}

/// The engine's key for every name in [`KEYS`]. The mouse buttons are not in it.
fn keys() -> Vec<Key> {
    use Key::*;
    vec![
        ArrowLeft, ArrowRight, ArrowUp, ArrowDown, Space, Enter, ShiftLeft, Escape, KeyA, KeyB, KeyC,
        KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS,
        KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ, Digit0, Digit1, Digit2, Digit3, Digit4, Digit5,
        Digit6, Digit7, Digit8, Digit9,
    ]
}

/// The gamepad buttons with an own name, in the order they have at the end of [`KEYS`].
const PAD: [Pad; 10] = [Pad::A, Pad::B, Pad::X, Pad::Y, Pad::L1, Pad::R1, Pad::L2, Pad::R2, Pad::Start, Pad::Back];

/// Buttons that also count as a key, by its place in [`KEYS`].
const ALSO: [(Pad, usize); 7] =
    [(Pad::Left, 0), (Pad::Right, 1), (Pad::Up, 2), (Pad::Down, 3), (Pad::A, 4), (Pad::Start, 5), (Pad::Back, 7)];

/// How sticks and triggers are called among the shared values.
const PAD_VALUES: [&str; 6] = ["stick x", "stick y", "stick2 x", "stick2 y", "trigger left", "trigger right"];

/// Adds what a gamepad does to what the keys do.
fn add_pad(keys: &mut [u8], on: impl Fn(Pad) -> bool) {
    let first = keys.len() - PAD.len();
    for (key, button) in keys[first..].iter_mut().zip(PAD) {
        *key = on(button) as u8;
    }
    for (button, key) in ALSO {
        keys[key] |= on(button) as u8;
    }
}

/// A white round ball with a shine. Every berry gives it its own colour.
pub fn ball() -> (u32, Vec<u8>) {
    let n = 64u32;
    let mut pixels = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let p = (Vec2::new(x as f32, y as f32) + 0.5) / n as f32 * 2.0 - 1.0;
            let edge = ((0.97 - p.length()) * 20.0).clamp(0.0, 1.0);
            let shine = (1.0 - (p - Vec2::new(-0.35, -0.35)).length() * 1.1).clamp(0.0, 1.0);
            let c = (170.0 + 85.0 * shine) as u8;
            pixels.extend([c, c, c, (edge * 255.0) as u8]);
        }
    }
    (n, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_come_from_their_place() {
        let view = View { center: Vec2::new(100.0, 0.0), width: 1000.0, window: Vec2::ONE };
        assert_eq!(heard(Vec2::NAN, view), (1.0, 0.0));
        assert_eq!(heard(view.center, view), (1.0, 0.0));
        let (left, right) = (heard(Vec2::new(-200.0, 0.0), view), heard(Vec2::new(900.0, 0.0), view));
        assert!(left.0 == 1.0 && left.1 < -0.4 && right.0 < 0.8 && right.0 > 0.3 && right.1 == 0.8);
        assert_eq!(heard(Vec2::new(5000.0, 0.0), view).0, 0.0);
    }

    #[test]
    fn every_key_and_button_has_its_place() {
        let own = KEYS.len() - PAD.len();
        assert_eq!(keys().len() + 2, own);
        assert_eq!(KEYS[own - 2..own], ["mouse", "rightmouse"]);
        let name = |b: &Pad| format!("pad{b:?}").to_lowercase();
        assert_eq!(PAD.map(|b| name(&b)), KEYS[own..].iter().map(|k| k.to_string()).collect::<Vec<_>>()[..]);
        assert_eq!(ALSO.map(|a| KEYS[a.1]), ["left", "right", "up", "down", "space", "enter", "escape"]);
    }

    #[test]
    fn a_gamepad_works_in_games_for_the_keyboard() {
        let mut down = [0; KEYS.len()];
        let at = |name: &str| KEYS.iter().position(|k| *k == name).unwrap();
        down[at("left")] = 1;
        add_pad(&mut down, |b| b == Pad::A || b == Pad::Right);
        let on: Vec<_> = KEYS.iter().zip(down).filter(|k| k.1 == 1).map(|k| *k.0).collect();
        assert_eq!(on, ["left", "right", "space", "pada"]);
        // Its own names go off again by themselves.
        add_pad(&mut down, |_| false);
        assert_eq!(down[at("pada")], 0);
    }

    #[test]
    fn scripts_can_ask_the_gamepad() {
        let script = "game\n  a = 0\n  every frame\n    if key padA and not pressed padStart\n      a = stick.x + stick2.y + trigger.left\n";
        let program = boltberry_script::Program::new(&[script]).unwrap_or_else(|e| panic!("{}", e.message));
        assert_eq!(PAD_VALUES.map(|n| program.find(n).is_some()), [true, false, false, true, true, false]);
        for (line, words) in [("stick.x = 1", "can not be moved"), ("a = stick.z", "has only: x, y"), ("a = trigger.x", "left, right")] {
            let e = boltberry_script::Program::new(&[format!("game\n  a = 0\n  every frame\n    {line}\n")]).err().unwrap();
            assert!(e.message.contains(words), "{line}: {}", e.message);
        }
    }
}
