//! Plays a game, and changes it while it runs when its files change.

use crate::actors::Puppet;
use crate::cinema::{Cinema, paint};
use crate::files::{Album, Film, Files, Loaded, Rig, Stamp};
use crate::monitor::Monitor;
use crate::touch::Touch;
use crate::rewind::{Input, Tape};
use crate::show::Show;
use crate::why::Watch;
use crate::cursor::{Board, Clipboard};
use crate::world::widgets::disc;
use crate::world::{Pictures, Sheet, Typed, World};
use boltberry::*;
use boltberry_script::{Happens, KEYS, KindInfo, Program, Window};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use web_time::{Duration, Instant, SystemTime};

/// Seconds between looks at the files.
pub const LOOK_AGAIN: f32 = 0.2;

/// How long the editor may stand still to find out what comes after a change of the script.
const LOOK_AHEAD: Duration = Duration::from_millis(500);

/// How long the editor may stand still to find out why something happened.
const LOOK_BACK: Duration = Duration::from_millis(250);

/// A script and everything it needs. A game that is changed while it runs has several, one after
/// the other.
pub struct Version {
    pub program: Rc<Program>,
    pub paths: Vec<PathBuf>,
    clips: Vec<Clip>,
    songs: Vec<Song>,
    pictures: Vec<Arc<Frames>>,
    rigs: Vec<Arc<Rig>>,
    films: Vec<Arc<Film>>,
    shaders: Vec<String>,
    fonts: Vec<FontFile>,
}

impl From<Loaded> for Version {
    fn from(l: Loaded) -> Self {
        let Loaded { program, paths, clips, songs, pictures, rigs, films, shaders, fonts, icon: _ } = l;
        Self { program: program.into(), paths, clips, songs, pictures, rigs, films, shaders, fonts }
    }
}

/// Without any files.
#[cfg(test)]
pub fn version(program: Rc<Program>) -> Rc<Version> {
    let (clips, songs, pictures, rigs, films, shaders, fonts) = Default::default();
    Rc::new(Version { program, paths: Vec::new(), clips, songs, pictures, rigs, films, shaders, fonts })
}

/// A picture of at most 128 pixels, for small buttons.
pub fn smaller(p: &Picture) -> Picture {
    let step = p.width.max(p.height).div_ceil(128).max(1);
    let (width, height) = (p.width.div_ceil(step), p.height.div_ceil(step));
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 4];
            let mut count = 0;
            for py in y * step..((y + 1) * step).min(p.height) {
                for px in x * step..((x + 1) * step).min(p.width) {
                    let at = ((py * p.width + px) * 4) as usize;
                    let a = p.rgba[at + 3] as u32;
                    for c in 0..3 {
                        sum[c] += p.rgba[at + c] as u32 * a;
                    }
                    sum[3] += a;
                    count += 1;
                }
            }
            let a = sum[3].max(1);
            rgba.extend([(sum[0] / a) as u8, (sum[1] / a) as u8, (sum[2] / a) as u8, (sum[3] / count) as u8]);
        }
    }
    Picture { width, height, rgba }
}

/// The window that a game wants.
pub fn window_of(loaded: &Loaded) -> Config {
    let game = &loaded.program.game;
    Config {
        title: game.title.clone(),
        width: game.size[0] as u32,
        height: game.size[1] as u32,
        maximized: game.window == Window::Big,
        full: game.window == Window::Full,
        fixed: game.window == Window::Fixed,
        icon: loaded.icon.as_ref().map(|i| smaller(&i.picture)),
        ..Config::default()
    }
}

pub struct Play {
    pub place: PathBuf,
    loaded: Option<Loaded>,
    pub album: Album,
    /// What the graphics card has for each picture file, to send only new ones.
    on_card: Vec<(TextureId, Arc<Frames>, Filter)>,
    /// The same for characters with bones and for videos.
    rigs_on_card: Vec<(Arc<Rig>, Vec<TextureId>, Filter)>,
    films_on_card: Vec<(Arc<Film>, TextureId)>,
    /// Reliefs that were made out of a picture. None is the ball.
    reliefs_on_card: Vec<(Option<Arc<Frames>>, TextureId, Filter)>,
    cinema: Cinema,
    used: Vec<PathBuf>,
    /// The engine's number for each sound of the program.
    sounds: Vec<SoundId>,
    songs: Vec<Song>,
    /// Particles, lights, screen effects and shaders.
    pub show: Show,
    monitor: Monitor,
    /// Buttons on the screen for fingers.
    pub touch: Touch,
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
    /// The script that is played now, and the newest one. They are not the same when the time went
    /// back to before a change.
    version: Option<Rc<Version>>,
    newest: Option<Rc<Version>>,
    /// What happened so far, if the time can go back.
    tape: Option<Tape>,
    /// What is on the screen was drawn once more, so the game is not exactly like it was.
    drawn: bool,
    /// The recorded frames are played again, and the time that is left of the last picture.
    watching: Option<f32>,
    /// How big the window was when a held game was drawn.
    shown_size: Vec2,
    /// Grows whenever all tables of the engine were made again.
    pub made: u32,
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
            reliefs_on_card: Vec::new(),
            cinema: Cinema::default(),
            title: loaded.program.game.title.clone(),
            title_end: "",
            place,
            loaded: Some(loaded),
            sounds: Vec::new(),
            songs: Vec::new(),
            show: Show::default(),
            monitor: Monitor::default(),
            touch: Touch::default(),
            world: None,
            pictures: Pictures::default(),
            keys: keys(),
            mistake: None,
            look_again: LOOK_AGAIN,
            kept: String::new(),
            keep_again: 1.0,
            finished: None,
            version: None,
            newest: None,
            tape: None,
            drawn: false,
            watching: None,
            shown_size: Vec2::ZERO,
            made: 0,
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
    pub fn begin(&mut self, engine: &mut Engine, loaded: Loaded) {
        let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let random = time.map_or(1, |t| t.subsec_nanos());
        let version = Rc::new(Version::from(loaded));
        self.use_files(engine, &version);
        self.monitor.forget();
        self.touch.begin();
        (self.monitor.held, self.monitor.quiet) = (false, false);
        (self.tape, self.watching, self.drawn) = (None, None, false);
        self.made += 1;
        engine.berries = Berries::default();
        let mut world = World::new(version.program.clone(), &mut engine.berries, &self.pictures, random);
        if !world.program().saved.is_empty() || !world.program().saved_lists.is_empty() || !world.program().actions.is_empty() {
            world.use_saved(&read_kept(&self.keep_file()));
        }
        self.kept = world.saved();
        self.cinema = Cinema::new(&world, &self.films_on_card);
        self.world = Some(world);
        self.mouse_waits = true;
        self.mistake = None;
        self.show.begin(engine);
        engine.gamepad.stop_rumble();
        self.use_version(engine, &version);
        self.newest = Some(version);
    }

    /// From now on, the time of this game can go back. Call it after [`Play::begin`].
    pub fn record(&mut self) {
        let version = self.newest.as_ref().expect("a game was started");
        self.tape = Some(Tape::new(hero(&version.program)));
        self.monitor.quiet = true;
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
        if let Err(e) = write_kept(&self.keep_file(), &now, self.finished.is_some()) {
            println!("I can not save into {}: {e}", self.keep_file().display());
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
    fn use_files(&mut self, engine: &mut Engine, loaded: &Version) {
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
        while self.pictures.cameras.len() < loaded.program.kinds.iter().filter(|k| k.lens.is_some()).count() {
            self.pictures.cameras.push(engine.add_inset());
        }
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
        self.use_reliefs(engine, loaded, filter);
        engine.letters.set_own(&loaded.fonts);
        self.songs = loaded.songs.clone();
        engine.speaker.forget_all();
        self.sounds = loaded.clips.iter().map(|clip| engine.speaker.add(clip.clone())).collect();
    }

    fn use_reliefs(&mut self, engine: &mut Engine, loaded: &Version, filter: Filter) {
        let kinds = &loaded.program.kinds;
        let of = |kind: &KindInfo| match kind.picture {
            boltberry_script::Picture::File(i) => Some(Some(loaded.pictures[i].clone())),
            boltberry_script::Picture::Ball => Some(None),
            // There is nothing on it.
            _ => None,
        };
        let same = |a: &Option<Arc<Frames>>, b: &Option<Arc<Frames>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        let own = |kind: &KindInfo| kind.relief.filter(|r| r.file.is_none()).and_then(|_| of(kind));
        let needed: Vec<_> = kinds.iter().filter_map(own).collect();
        // Those that nobody needs any more are used for new ones.
        let (mut kept, mut free): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.reliefs_on_card).into_iter().partition(|c| c.2 == filter && needed.iter().any(|n| same(n, &c.0)));
        for new in needed {
            if kept.iter().any(|c| same(&c.0, &new)) {
                continue;
            }
            let id = free.pop().map_or_else(|| engine.add_texture(1, 1, &[128, 128, 255, 255], filter), |f| f.1);
            match &new {
                Some(frames) if frames.parts.len() > 1 => engine.replace_frames(id, &frames.relief(), filter),
                Some(frames) => {
                    let relief = frames.relief();
                    engine.replace_texture(id, relief.width, relief.height, &relief.rgba, filter);
                }
                None => {
                    let (size, rgba) = ball();
                    let relief = Picture { width: size, height: size, rgba }.relief(1, 1);
                    engine.replace_texture(id, size, size, &relief.rgba, Filter::Smooth);
                }
            }
            kept.push((new, id, filter));
        }
        kept.extend(free);
        self.reliefs_on_card = kept;
        self.pictures.reliefs = kinds.iter().map(|kind| match kind.relief?.file {
            Some(i) => Some(self.on_card[i].0),
            None => of(kind).and_then(|of| self.reliefs_on_card.iter().find(|c| c.2 == filter && same(&c.0, &of))).map(|c| c.1),
        }).collect();
    }

    /// After the world has another program.
    fn use_version(&mut self, engine: &mut Engine, version: &Rc<Version>) {
        self.version = Some(version.clone());
        self.use_settings(engine);
        if version.program.find("rumble used").is_some() {
            engine.gamepad.expect_rumble();
        }
        self.use_eye(engine, version.shaders.clone());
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
    /// Shows a kind, or without one the background, in another colour while it is being chosen.
    pub fn paint(&mut self, berries: &mut boltberry::Berries, kind: Option<&str>, color: [u8; 4]) {
        // These are for going back in time, which the editor does not do. The world must have the
        // program for itself to change it.
        if self.tape.is_none() {
            (self.version, self.newest) = (None, None);
            self.world.as_mut().unwrap().paint(berries, kind, color);
        }
    }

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
            Ok((_, loaded)) => {
                self.change(engine, loaded);
                println!("Changed.");
            }
            Err(e) => {
                println!("\n{e}\n\nThe game goes on with the old script until this is fixed.");
                self.mistake = e.lines().next().map(Into::into);
            }
        }
    }
}

/// The values that a game saved, or nothing.
#[cfg(not(target_arch = "wasm32"))]
fn read_kept(file: &std::path::Path) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn write_kept(file: &std::path::Path, text: &str, new_folder: bool) -> std::io::Result<()> {
    if new_folder {
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(file));
    }
    // First into another file, so the old values are safe if the computer stops right now.
    let new = file.with_extension("new");
    std::fs::write(&new, text).and_then(|_| std::fs::rename(&new, file))
}

#[cfg(target_arch = "wasm32")]
use crate::browser::{read_kept, write_kept};

/// The kind whose way is shown when the time goes back: what the camera follows, or what walks.
fn hero(program: &Program) -> Option<String> {
    let runs = |i: usize| program.blocks.iter().any(|b| b.kind == Some(i) && b.happens == Happens::Frame && !b.changes_me.is_empty());
    let walks = |i: &usize| program.kinds[*i].text.is_none() && !program.kinds[*i].fixed && runs(*i);
    let all = 0..program.kinds.len();
    let physics = |i: &usize| program.kinds[*i].body == boltberry_script::Body::Physics;
    let found = program.game.camera.first().copied().or_else(|| all.clone().filter(physics).find(walks)).or_else(|| all.clone().find(walks));
    found.map(|i| program.kinds[i].name.clone())
}

/// Going back in time.
impl Play {
    /// True while the game is held and its time can be moved.
    /// The game does not want to see the mouse. While its time stands still, the mouse is needed.
    pub fn hides_pointer(&self) -> bool {
        !self.monitor.held && self.world.as_ref().is_some_and(|w| w.program().game.no_pointer)
    }

    pub fn holds(&self) -> bool {
        self.monitor.held && self.tape.is_some()
    }

    pub fn tape(&self) -> Option<&Tape> {
        self.tape.as_ref()
    }

    /// Holds the game, like F6.
    pub fn stop_time(&mut self) {
        self.monitor.held = true;
    }

    /// Are the old frames played again right now?
    pub fn watches(&self) -> bool {
        self.watching.is_some()
    }

    /// The player goes on playing from the moment that is shown.
    pub fn go_on(&mut self) {
        (self.monitor.held, self.watching) = (false, None);
        self.mouse_waits = true;
    }

    /// Stops the old frames.
    pub fn stop_watching(&mut self) {
        self.watching = None;
    }

    /// Plays the same frames with the same keys once more, from the moment that is shown. The
    /// newest script counts.
    pub fn watch_again(&mut self, engine: &mut Engine) {
        let Some(tape) = &self.tape else { return };
        if tape.at >= tape.end() {
            let mut from = tape.end();
            while from > tape.first() && tape.seconds(from, tape.end()) < 3.0 {
                from -= 1;
            }
            self.show_moment(engine, from);
        }
        self.use_newest(engine, true);
        self.watching = Some(0.0);
    }

    /// Shows the game as it was after the frame before this one.
    pub fn show_moment(&mut self, engine: &mut Engine, at: u64) {
        let Some(tape) = &self.tape else { return };
        self.watching = None;
        // Before the first frame there is nothing to see.
        let first = (tape.first() + 1).min(tape.end());
        self.travel(engine, at.clamp(first, tape.end()), true);
    }

    /// Finds out why this berry is as it is now, or without one, who removed the others that were
    /// here a moment ago. It looks back over at most so many `seconds`. Gives back also how far it looked.
    pub fn why(&mut self, engine: &mut Engine, berry: Option<Berry>, seconds: f32) -> Option<(Watch, f32)> {
        let (tape, version) = (self.tape.as_ref()?, self.version.clone()?);
        let at = tape.at;
        let mut place = tape.copy_before(at.checked_sub(1)?)?;
        if !version.program.can_tell() {
            return None;
        }
        let kinds = self.world.as_ref()?.kinds();
        let info = berry.and_then(|b| kinds.iter().position(|k| *k == b.kind())).map(|i| &version.program.kinds[i]);
        let begun = Instant::now();
        let (mut all, mut end) = (Watch::new(berry), at);
        loop {
            let copy = self.tape.as_ref().unwrap().copy(place);
            let (from, changed) = (copy.at, copy.changed);
            if !Rc::ptr_eq(&copy.version, &version) {
                break;
            }
            self.put_back(engine, place);
            engine.berries.tidy();
            let mut watch = Watch::new(berry);
            watch.begin(&engine.berries);
            self.world.as_mut().unwrap().watch(Some(watch));
            for n in from..end {
                engine.berries.tidy();
                let input = self.tape.as_ref().unwrap().input(n).cloned();
                self.world.as_mut().unwrap().next_watched(n);
                self.run(engine, &input?, false);
            }
            all.add_older(self.world.as_mut().unwrap().watch(None).unwrap_or_default());
            end = from;
            let far = self.tape.as_ref().unwrap().seconds(end, at);
            if place == 0 || changed || far > seconds || begun.elapsed() > LOOK_BACK || info.is_some_and(|i| all.is_done(i)) {
                break;
            }
            place -= 1;
        }
        if let Some(info) = info {
            all.find_glides(info);
        }
        // Back to where it was. What is in the tables now does not count any more.
        self.drawn = true;
        self.show_moment(engine, at);
        Some((all, self.tape.as_ref().unwrap().seconds(end, at)))
    }

    /// The script that is shown now.
    pub fn version(&self) -> Option<&Rc<Version>> {
        self.version.as_ref()
    }

    /// Takes over a changed script. A held game shows at once what it changes.
    pub fn change(&mut self, engine: &mut Engine, loaded: Loaded) {
        let version = Rc::new(Version::from(loaded));
        self.newest = Some(version.clone());
        if self.holds() {
            self.watching = None;
            return self.use_newest(engine, true);
        }
        if let Some(tape) = self.tape.as_mut().filter(|t| t.at < t.end()) {
            tape.cut();
        }
        self.take_over(engine, &version, true);
        self.add_copy(engine, true);
    }

    /// Brings another script into the game as it is now.
    fn take_over(&mut self, engine: &mut Engine, version: &Rc<Version>, again: bool) {
        self.use_files(engine, version);
        self.monitor.forget();
        self.touch.forget();
        self.made += 1;
        let world = self.world.as_mut().unwrap();
        world.replace(version.program.clone(), &mut engine.berries, &self.pictures, again);
        self.new_cinema();
        self.mistake = None;
        self.use_version(engine, version);
    }

    fn new_cinema(&mut self) {
        let world = self.world.as_ref().unwrap();
        let old = std::mem::replace(&mut self.cinema, Cinema::new(world, &self.films_on_card));
        self.cinema.go_on_from(old);
    }

    /// From the moment that is shown, the newest script counts. With `ahead` it also finds out what
    /// happens then.
    fn use_newest(&mut self, engine: &mut Engine, ahead: bool) {
        let (Some(tape), Some(newest)) = (&self.tape, self.newest.clone()) else { return };
        let mut at = tape.at;
        if self.version.as_ref().is_some_and(|v| Rc::ptr_eq(v, &newest)) {
            return;
        }
        // The very first picture comes from the game's `start`, so that must run again.
        if at == tape.first() + 1 && !tape.copy(0).world.started() {
            at -= 1;
        }
        self.travel(engine, at, false);
        engine.berries.tidy();
        self.take_over(engine, &newest, false);
        let tape = self.tape.as_mut().unwrap();
        tape.forget_copies(at);
        tape.forget_path(at);
        tape.hero = hero(&newest.program);
        self.add_copy(engine, true);
        if ahead {
            let begun = Instant::now();
            while self.tape.as_ref().is_some_and(|t| t.at < t.end()) && begun.elapsed() < LOOK_AHEAD {
                self.play_old(engine, false);
            }
        }
        self.show_moment(engine, at);
    }

    /// Writes down the whole game as it is now.
    fn add_copy(&mut self, engine: &Engine, changed: bool) {
        let (Some(tape), Some(world), Some(version)) = (&mut self.tape, &self.world, &self.version) else { return };
        tape.add_copy(version, changed, &engine.berries, world, &self.show, &engine.eye.effects, self.cinema.times());
    }

    /// Puts back a whole copy of the game.
    fn put_back(&mut self, engine: &mut Engine, place: usize) {
        let mut tape = self.tape.take().unwrap();
        let copy = tape.copy(place);
        let other = !self.version.as_ref().is_some_and(|v| Rc::ptr_eq(v, &copy.version));
        if other {
            self.use_files(engine, &copy.version);
            self.monitor.forget();
            self.touch.forget();
            self.made += 1;
            engine.berries = Berries::default();
            copy.world.add_tables(&mut engine.berries, &self.pictures);
        }
        engine.berries.go_back(&copy.berries);
        self.world = Some(copy.world.clone());
        self.show = copy.show.clone();
        engine.eye.effects.go_back(&copy.effects);
        if other {
            self.new_cinema();
            self.use_version(engine, &copy.version);
        }
        self.cinema.set_times(&copy.videos);
        self.drawn = false;
        tape.at = copy.at;
        self.tape = Some(tape);
    }

    /// Goes to a moment. Without `picture` nothing may be drawn there yet.
    fn travel(&mut self, engine: &mut Engine, to: u64, picture: bool) {
        let Some(tape) = &self.tape else { return };
        let Some(mut place) = tape.copy_before(to) else { return };
        // Only a frame that is played draws a picture, so begin a bit earlier.
        if picture && place > 0 && tape.copy(place).at == to && !tape.copy(place).changed {
            place -= 1;
        }
        let from = tape.copy(place).at;
        let near = !self.drawn && tape.at >= from && (tape.at < to || !picture && tape.at == to);
        if !near {
            self.put_back(engine, place);
        }
        while self.tape.as_ref().is_some_and(|t| t.at < to) {
            self.play_old(engine, false);
        }
        if picture {
            if from == to {
                self.draw_again(engine);
            }
            self.cinema.jump();
            self.shown_size = engine.size();
        }
    }

    /// Plays one recorded frame again. Only with `live` it can be heard.
    fn play_old(&mut self, engine: &mut Engine, live: bool) {
        let tape = self.tape.as_ref().unwrap();
        let at = tape.at;
        let Some(input) = tape.input(at).cloned() else { return };
        engine.berries.tidy();
        let place = tape.copy_before(at).filter(|i| tape.copy(*i).at == at && tape.copy(*i).changed);
        if place.is_some_and(|i| !self.version.as_ref().is_some_and(|v| Rc::ptr_eq(v, &tape.copy(i).version))) {
            self.put_back(engine, place.unwrap());
        } else if tape.wants_copy() {
            self.add_copy(engine, false);
        }
        self.run(engine, &input, live);
        let hero = self.hero_place(engine);
        let tape = self.tape.as_mut().unwrap();
        tape.set_place(at, hero);
        tape.at = at + 1;
    }

    /// Where the followed berry is.
    fn hero_place(&self, engine: &Engine) -> Vec2 {
        let place = || {
            let (name, world) = (self.tape.as_ref()?.hero.as_ref()?, self.world.as_ref()?);
            let kind = world.program().kinds.iter().position(|k| k.name == *name)?;
            let table = engine.berries.table(world.kinds()[kind]);
            let row = (0..table.len()).find(|row| !table.is_leaving(*row))?;
            Some(Vec2::new(table.column(X)[row], table.column(Y)[row]))
        };
        place().unwrap_or(Vec2::NAN)
    }

    /// Draws a game that was just put back. This can change it a little, for example when a text
    /// has something random in it.
    fn draw_again(&mut self, engine: &mut Engine) {
        self.drawn = true;
        let window = engine.size().max(Vec2::ONE);
        let world = self.world.as_mut().unwrap();
        let views = world.views(window);
        world.pose(&mut engine.berries, 0.0, views, false);
        self.show_views(engine, views, window, 0.0);
    }

    /// Particles, lights, the camera and all texts.
    fn show_views(&mut self, engine: &mut Engine, views: [View; 2], window: Vec2, dt: f32) -> [View; 2] {
        let world = self.world.as_mut().unwrap();
        let still = views[0].center;
        let views = self.show.frame(engine, world, views, dt);
        [engine.camera, engine.screen] = views.map(|v| Camera::turned(v.center, v.width * window / window.x, v.angle));
        world.write(&mut engine.berries, &mut engine.letters, views);
        engine.insets = world.insets(window, views[0].center - still, |i| self.pictures.cameras.get(i).copied());
        engine.hidden = world.unseen();
        views
    }

    /// One frame of a game whose time can go back.
    fn frame_with_tape(&mut self, engine: &mut Engine, real: f32, dt: f32) -> Option<String> {
        self.look_again -= real;
        if self.look_again <= 0.0 {
            self.look_again = LOOK_AGAIN;
            self.look_for_changes(engine);
        }
        let one_more = self.monitor.held && dt > 0.0;
        let tape = self.tape.as_ref().unwrap();
        if one_more && tape.at < tape.end() {
            self.show_moment(engine, tape.at + 1);
            return None;
        }
        if self.monitor.held && !one_more {
            self.touch.hide(engine);
            engine.gamepad.stop_rumble();
            self.hold(engine, real);
            return None;
        }
        self.watching = None;
        self.travel(engine, tape.at, false);
        self.use_newest(engine, false);
        if self.drawn {
            let at = self.tape.as_ref().unwrap().at;
            self.travel(engine, at, false);
        }
        engine.berries.tidy();
        let tape = self.tape.as_mut().unwrap();
        if tape.at < tape.end() {
            tape.cut();
        }
        if tape.wants_copy() {
            self.add_copy(engine, false);
        }
        let mut input = self.input(engine, dt);
        let problem = self.run(engine, &input, true);
        input.ended = std::mem::take(&mut self.cinema.ended);
        let hero = self.hero_place(engine);
        self.tape.as_mut().unwrap().push(input, hero);
        self.keep_sometimes(dt);
        problem
    }

    fn hold(&mut self, engine: &mut Engine, real: f32) {
        let Some(mut left) = self.watching else {
            let at = self.tape.as_ref().unwrap().at;
            if self.shown_size != engine.size() && at > 0 {
                self.show_moment(engine, at);
            }
            let world = self.world.as_ref().unwrap();
            let views = world.views(engine.size().max(Vec2::ONE));
            self.monitor.draw(engine, world, &self.pictures, views);
            return self.cinema.rest(engine);
        };
        left += real;
        for _ in 0..8 {
            let tape = self.tape.as_ref().unwrap();
            let Some(input) = tape.input(tape.at) else { break };
            if left < input.dt - 0.002 {
                break;
            }
            left = (left - input.dt).min(0.1);
            self.play_old(engine, true);
        }
        let over = self.tape.as_ref().is_some_and(|t| t.at >= t.end());
        self.watching = (!over).then_some(left);
    }
}

impl Game for Play {
    fn start(&mut self, engine: &mut Engine) {
        let (size, pixels) = ball();
        self.pictures = Pictures {
            ball: engine.add_texture(size, size, &pixels, Filter::Smooth),
            square: engine.add_texture(1, 1, &[255; 4], Filter::Sharp),
            letters: engine.letters.texture(),
            disc: { let (size, pixels) = disc(); engine.add_texture(size, size, &pixels, Filter::Smooth) },
            ..Pictures::default()
        };
        engine.auto_camera = false;
        let loaded = self.loaded.take().unwrap();
        self.begin(engine, loaded);
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        if engine.key_pressed(Key::F11) {
            engine.set_full(!engine.is_full());
        }
        engine.show_pointer(!self.hides_pointer());
        if let Some(problem) = self.frame(engine, dt) {
            match &self.finished {
                #[cfg(target_arch = "wasm32")]
                Some(_) => crate::browser::say(&problem),
                #[cfg(not(target_arch = "wasm32"))]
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
        engine.most = self.world.as_ref().and_then(|w| w.program().game.pace);
        // A finished game keeps its numbers for itself.
        let real = dt;
        let dt = if self.finished.is_some() { dt } else { self.monitor.time(engine, dt) };
        if self.tape.is_some() {
            return self.frame_with_tape(engine, real, dt);
        }
        self.look_again -= dt;
        if self.look_again <= 0.0 && self.finished.is_none() {
            self.look_again = LOOK_AGAIN;
            self.look_for_changes(engine);
        }
        let input = self.input(engine, dt);
        let problem = self.run(engine, &input, true);
        self.keep_sometimes(dt);
        problem
    }

    /// What the player does right now.
    fn input(&mut self, engine: &Engine, dt: f32) -> Input {
        let mut all = [0; KEYS.len() * 2];
        let buttons = [Mouse::Left, Mouse::Right];
        self.mouse_waits &= buttons.iter().any(|b| engine.mouse_down(*b) || engine.mouse_pressed(*b).is_some());
        for (i, button) in buttons.into_iter().enumerate() {
            let i = self.keys.len() + i;
            all[i] = (engine.mouse_down(button) && !self.mouse_waits) as u8;
            all[i + KEYS.len()] = (engine.mouse_pressed(button).is_some() && !self.mouse_waits) as u8;
        }
        for (i, key) in self.keys.iter().enumerate() {
            all[i] = engine.key(*key) as u8;
            all[i + KEYS.len()] = engine.key_pressed(*key) as u8;
        }
        // A gamepad works like the keys, so games made for the keyboard need nothing new.
        let pad = &engine.gamepad;
        let (down, pressed) = all.split_at_mut(KEYS.len());
        add_pad(down, |button| pad.down(button));
        add_pad(pressed, |button| pad.pressed(button));
        let touched = self.world.as_ref().map(|world| self.touch.look(engine, world)).unwrap_or_default();
        for key in &touched.pressed {
            pressed[*key] |= 1 - down[*key];
        }
        touched.down.iter().for_each(|key| down[*key] = 1);
        // Whoever is pushed further, stick or gamepad.
        let left = if touched.stick.length_squared() > pad.left.length_squared() { touched.stick } else { pad.left };
        Input {
            dt,
            keys: all,
            pad: [left.x, left.y, pad.right.x, pad.right.y, pad.triggers[0], pad.triggers[1]],
            window: engine.size().max(Vec2::ONE),
            mouse: engine.mouse(),
            touched,
            wheel: engine.wheel(),
            ended: Vec::new(),
            typed: self.typed(engine),
        }
    }

    /// What was written, if somebody writes into a field of the game.
    fn typed(&self, engine: &Engine) -> Vec<Typed> {
        if !self.world.as_ref().is_some_and(|w| w.is_typing(&engine.berries)) {
            return Vec::new();
        }
        let ctrl = engine.key(Key::ControlLeft) || engine.key(Key::ControlRight);
        let one = |p: &Press| match p.key {
            _ if ctrl && p.letter == Some('v') => Clipboard.get().map(|text| Typed::Letters(text.replace(['\n', '\r', '\t'], " "))),
            Some(Key::Backspace) => Some(Typed::Back),
            Some(Key::Delete) => Some(Typed::Delete),
            Some(Key::ArrowLeft) => Some(Typed::Left),
            Some(Key::ArrowRight) => Some(Typed::Right),
            Some(Key::Home) => Some(Typed::Home),
            Some(Key::End) => Some(Typed::End),
            Some(Key::Enter | Key::NumpadEnter) => Some(Typed::Done(true)),
            Some(Key::Escape) => Some(Typed::Done(false)),
            Some(Key::Tab) => Some(Typed::Next),
            _ => (!p.text.is_empty()).then(|| Typed::Letters(p.text.clone())),
        };
        engine.presses().iter().filter_map(one).collect()
    }

    /// One frame with these keys. A frame that is not `live` was played before, so nothing is
    /// heard and nothing can go wrong. Gives back what went wrong.
    fn run(&mut self, engine: &mut Engine, input: &Input, live: bool) -> Option<String> {
        let dt = input.dt;
        // With a tape, only frames that really happened come here.
        let held = self.monitor.held && dt == 0.0 && self.tape.is_none();
        let world = self.world.as_mut().unwrap();
        // Slow motion: everything in the game gets less time.
        let dt = dt * world.speed();
        world.point(input.window, input.mouse, input.wheel);
        world.ctx.host.keys = input.keys;
        world.typed.clone_from(&input.typed);
        world.use_fingers(&mut engine.berries, &input.touched);
        for (name, value) in PAD_VALUES.iter().zip(input.pad) {
            if let Some(place) = world.program().find(name) {
                world.ctx.host.shared[place] = value;
            }
        }
        if !held {
            world.step(&mut engine.berries, dt);
        }
        let views = world.views(input.window);
        let views = self.show_views(engine, views, input.window, dt);
        let rumble = self.show.rumble.take();
        let world = self.world.as_mut().unwrap();
        if !live {
            world.ctx.host.played.clear();
            world.ctx.host.music = None;
            world.problem = None;
            for kind in &input.ended {
                let program = world.program();
                let column = program.kinds.get(*kind).and_then(|k| k.columns.iter().position(|c| c.0 == "ended"));
                if let Some(column) = column {
                    engine.berries.table_mut(world.kinds()[*kind]).column_mut(column).fill(1.0);
                }
            }
            self.cinema.follow(engine, world, dt);
            return None;
        }
        if let Some((strength, seconds)) = rumble {
            engine.gamepad.rumble(strength, seconds);
        }
        self.monitor.draw(engine, world, &self.pictures, views);
        self.touch.draw(engine, world, &self.pictures, views[1]);
        let ears = world.ears(input.window);
        let [music, sounds] = world.volumes();
        engine.speaker.set_volumes(music, sounds);
        let [echo, muffle] = ["echo", "muffle"].map(|name| world.program().find(&format!("effect {name}")).map_or(0.0, |place| world.ctx.host.shared[place]));
        engine.speaker.set_room(echo, muffle);
        for (sound, volume, pitch, from) in world.ctx.host.played.drain(..) {
            // With a camera for each player, the nearest one counts.
            let (loud, side) = ears.iter().map(|view| heard(from.into(), *view)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((1.0, 0.0));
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
        problem
    }

    fn keep_sometimes(&mut self, dt: f32) {
        self.keep_again -= dt;
        if self.keep_again <= 0.0 {
            self.keep_values();
        }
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
        let view = View { center: Vec2::new(100.0, 0.0), width: 1000.0, window: Vec2::ONE, angle: 0.0 };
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
