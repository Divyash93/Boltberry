//! The editor: make and change games with the mouse, and play them in the same window.
//!
//! Everything it changes is written into the game's own scripts. There is no other file, so the
//! editor and the scripts always agree, and scripts can be written by hand at the same time.

mod blocks;
mod body;
mod book;
mod canvas;
mod code;
mod cover;
mod desk;
mod draft;
mod draw_page;
mod drawer;
mod export;
mod held;
mod hints;
mod finder;
mod home;
pub mod import;
mod kept;
mod arrange;
mod keys_part;
mod many;
mod list;
mod lists_part;
mod machine;
mod panel;
mod pieces;
mod ready;
mod rig;
mod rig_page;
mod ruler;
mod docks;
mod scene;
mod settings;
mod shortcuts;
mod shader_page;
mod signs;
mod starters;
mod tiles;
mod timeline;
mod tools;
mod ui;
mod why_part;

use crate::files::{Files, Loaded};
use crate::pack;
use crate::play::{LOOK_AGAIN, Play};
use book::Book;
use boltberry::*;
use boltberry_script::{Part, Program, Scene, parts};
use code::Code;
use draft::Draft;
use crate::cursor;
pub use home::{own_folder, show_folder};
use home::{Home, Media};
use signs::Sign;
use scene::{Hold, Shown, Stage};
use shortcuts::{Does, Shortcuts};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tiles::Painter;
use ui::*;

// Sizes in points, before Windows makes them bigger.
const TOP: f32 = 32.0;
const BAR: f32 = 21.0;
const GAP: f32 = 10.0;

/// Seconds without typing before a script is tried.
const TRY: f32 = 0.35;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    /// All games, and making new ones.
    Home,
    Scene,
    Script,
    /// A character with bones.
    Bones,
    /// Drawing the picture of a berry, and its clips.
    Draw,
    /// Making a shader out of blocks.
    Shader,
}

/// The scripts have a mistake. The scene shows the last game that worked.
struct Broken {
    message: String,
    /// File and line, counted from 0.
    place: Option<(PathBuf, usize)>,
}

/// How much space the box with the mistake needs.
fn broken_high(broken: &Broken) -> f32 {
    broken.message.lines().filter(|l| !l.trim().is_empty()).count() as f32 * 16.0 + 29.0
}

/// A small picture of a file in the game's folder. None if it can not be used.
struct Thumb {
    time: Option<SystemTime>,
    icon: Option<Icon>,
    texture: TextureId,
}

/// Something to do after all buttons were asked.
type Act = Box<dyn FnOnce(&mut Editor, &mut Engine)>;

pub struct Editor {
    play: Play,
    playing: bool,
    /// What is over a game whose time stands still.
    held: held::Held,
    page: Page,
    /// The folder with all games.
    base: PathBuf,
    home: Home,
    new_game: String,
    book: Book,
    ui: Ui,
    /// A colour that is being dragged: whose it is, and how it looks now.
    painting: Option<(Option<String>, [u8; 4])>,
    /// A screen effect that is being dragged.
    dialing: Option<panel::effects_part::Dialing>,
    tables: Option<Tables>,
    /// The picture for all boxes of the editor.
    boxes: TextureId,
    stage: Option<Stage>,
    acts: Vec<Act>,
    /// What stands in the scripts now.
    scene: Scene,
    /// The scripts and the level that `scene` was read from, and its file.
    scene_from: Option<(book::Texts, Option<String>, PathBuf)>,
    outline: Vec<(PathBuf, Part)>,
    /// What is open among the effects on the right side, and the shader files.
    open: panel::effects_part::Open,
    shown: Vec<Shown>,
    /// The level that is worked on, and which one of all it is. None is the game's `start`.
    level: Option<String>,
    level_at: usize,
    /// On the page of a level: what the game's `start` places. It can only be seen.
    always: Vec<Shown>,
    /// What is looked for on the left side, how high that is, and berries that the scene hides.
    find: String,
    list_high: f32,
    list_over: Option<finder::About>,
    /// Where a berry was taken in the list, and the group whose name is being written.
    carried_from: Vec2,
    naming: Option<String>,
    /// The next click chooses what the chosen berries stick to.
    picking: bool,
    /// Placed berries whose children are not shown in the list.
    folded: HashSet<usize>,
    limbs: list::Limbs,
    /// Grows whenever the scripts are read again and `shown` is new.
    read: u32,
    /// Both sides of the scale change alone.
    scale_free: bool,
    hidden: HashSet<String>,
    /// The same for those that can not be clicked in the scene.
    locked: HashSet<String>,
    /// Lines that a dragged berry holds on to: one at an x, one at a y.
    guides: [Option<f32>; 2],
    /// What is chosen in the list with Ctrl and Shift.
    many: many::Many,
    selected: Vec<usize>,
    /// The berry that the right side shows. None is the game itself.
    about: Option<String>,
    /// The berry that the next click places.
    brush: Option<String>,
    hold: Hold,
    /// What the mouse does with chosen berries.
    tool: tools::Tool,
    /// Seconds since the game was started, if its small buttons are shown, and if one stops it.
    run_time: f32,
    pill: bool,
    stops: bool,
    /// Painting tile maps.
    painter: Painter,
    /// The character on the page for bones.
    rig: Option<rig_page::RigPage>,
    rig_kit: rig_page::RigKit,
    /// The picture that is drawn on.
    draw: draw_page::Easel,
    /// How every piece would be as a berry.
    pieces: Vec<boltberry_script::KindInfo>,
    mouse_before: Vec2,
    /// The place of the world in the middle of the work area, and how much closer than normal.
    look: Vec2,
    closer: f32,
    code: Code,
    creator: shader_page::Creator,
    /// Pictures, sounds and songs in the game's folder.
    media: Vec<String>,
    thumbs: HashMap<String, Thumb>,
    /// How high the right side was in the last frame.
    panel_high: f32,
    /// The ready made thing that needs another berry, by its place in the list.
    asking: Option<usize>,
    new_value: String,
    /// The list with everything that can be added is open.
    adding: bool,
    /// Whose settings the right side showed last.
    panel_of: Option<String>,
    /// Lines on the right side that were added and that the script does not say yet.
    wanted: Vec<&'static str>,
    desk: desk::Desk,
    /// A tab that is being pulled out or put back.
    pull: Option<docks::Pull>,
    /// Only the middle is shown.
    alone: bool,
    unsaved_desk: bool,
    /// The search for everything, the menu of the right button, and if one of them is in front.
    finder: finder::Finder,
    finder_mouse: Vec2,
    menu: Option<finder::Menu>,
    /// The window that makes finished games.
    build: export::Build,
    /// The settings of the editor are open.
    settings: Option<settings::Tab>,
    /// What gets a new key with the next press, and why the last one could not be taken.
    asking_key: Option<Does>,
    no_key: String,
    /// The window with older versions is open.
    versions: Option<Vec<kept::Line>>,
    /// The last thing that was said, for a crash report.
    said: String,
    covered: bool,
    /// Where the right button was pressed.
    right_from: Vec2,
    picker: desk::Picker,
    pointer: Pointer,
    listens: bool,
    /// The last sound that was listened to.
    heard: String,
    /// The states of the chosen berry.
    machine: machine::Machine,
    /// What is looked for in the files, a file that the mouse holds, and files that are being
    /// chosen in a window.
    find_file: String,
    carry: Option<drawer::Carry>,
    /// The timeline with keys, for the berry on the right side.
    keys: keys_part::Keys,
    picks: Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
    /// Why the game stopped, the newest first, and if the mistake in the script was put away.
    problems: Vec<String>,
    mistake_seen: bool,
    clock: f32,
    /// Seconds since the last frame.
    passed: f32,
    message: String,
    /// About what the mouse is over, only in this frame.
    hint: String,
    broken: Option<Broken>,
    look_again: f32,
    try_in: Option<f32>,
}

fn nothing(play: &mut Play) -> Loaded {
    let texts = [(PathBuf::from("game.berry"), "game\n".to_string())].into();
    let mut files = Files::new(Path::new("."), &texts);
    files.load(&mut play.album).unwrap_or_else(|_| unreachable!("an empty game is fine"))
}

/// Where games are kept if nothing else was chosen. The program that people download keeps them next
/// to itself, wherever it is started from.
fn usual_games() -> PathBuf {
    let usual = pack::released().map_or("games".into(), |folder| folder.join("games"));
    let ready = usual.is_dir() || usual.is_absolute() && std::fs::create_dir_all(&usual).is_ok();
    if ready { usual } else { ".".into() }
}

impl Editor {
    /// Opens this game, or the list of all games.
    pub fn new(place: Option<PathBuf>) -> Self {
        let mut play = Play::nothing(place.clone().unwrap_or_default());
        play.title_end = " - playing. F6 stops the time, Esc goes back to the editor";
        let parent = place.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf);
        let desk = desk::Desk::load();
        let base = parent.filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| match &desk.games {
            _ if place.is_some() => PathBuf::from("."),
            Some(own) if own.is_dir() => own.clone(),
            _ => usual_games(),
        });
        Self {
            play,
            playing: false,
            held: Default::default(),
            page: Page::Home,
            base,
            home: Home::default(),
            new_game: "My game".into(),
            book: Book::default(),
            ui: Ui::default(),
            painting: None,
            dialing: None,
            tables: None,
            boxes: TextureId::default(),
            stage: None,
            acts: Vec::new(),
            scene: Scene::default(),
            scene_from: None,
            outline: Vec::new(),
            open: Default::default(),
            shown: Vec::new(),
            level: None,
            level_at: 0,
            always: Vec::new(),
            find: String::new(),
            list_high: 0.0,
            list_over: None,
            carried_from: Vec2::ZERO,
            naming: None,
            picking: false,
            folded: HashSet::new(),
            limbs: list::Limbs::default(),
            read: 0,
            scale_free: false,
            hidden: HashSet::new(),
            locked: HashSet::new(),
            guides: [None; 2],
            many: Default::default(),
            selected: Vec::new(),
            about: None,
            brush: None,
            hold: Hold::Nothing,
            tool: Default::default(),
            run_time: 0.0,
            pill: false,
            stops: false,
            painter: Painter::default(),
            rig: None,
            rig_kit: Default::default(),
            draw: Default::default(),
            pieces: Vec::new(),
            mouse_before: Vec2::ZERO,
            look: Vec2::ZERO,
            closer: 1.0,
            code: Code::default(),
            creator: Default::default(),
            media: Vec::new(),
            thumbs: HashMap::new(),
            panel_high: 0.0,
            asking: None,
            new_value: String::new(),
            adding: false,
            panel_of: None,
            wanted: Vec::new(),
            desk,
            pull: None,
            alone: false,
            unsaved_desk: false,
            finder: Default::default(),
            finder_mouse: Vec2::ZERO,
            menu: None,
            build: Default::default(),
            settings: None,
            asking_key: None,
            no_key: String::new(),
            versions: None,
            said: String::new(),
            covered: false,
            right_from: Vec2::ZERO,
            picker: Default::default(),
            pointer: Pointer::Default,
            listens: false,
            heard: String::new(),
            machine: machine::Machine::default(),
            find_file: String::new(),
            carry: None,
            keys: Default::default(),
            picks: None,
            problems: Vec::new(),
            mistake_seen: false,
            clock: 0.0,
            passed: 0.0,
            message: String::new(),
            hint: String::new(),
            broken: None,
            look_again: 0.0,
            try_in: None,
        }
    }

    fn program(&self) -> &Program {
        self.play.world.as_ref().unwrap().program()
    }

    fn later(&mut self, act: impl FnOnce(&mut Editor, &mut Engine) + 'static) {
        self.acts.push(Box::new(act));
    }

    fn folder(&self) -> PathBuf {
        Files::folder(&self.play.place).to_path_buf()
    }

    /// A short name for a file of this game.
    fn name_of(&self, path: &Path) -> String {
        path.strip_prefix(self.folder()).unwrap_or(path).to_string_lossy().replace('\\', "/")
    }

    fn open(&mut self, engine: &mut Engine, place: PathBuf) {
        self.save();
        let book = match Book::read(&place) {
            Ok(book) if !book.texts.is_empty() => book,
            Ok(_) => {
                let name = place.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
                self.new_game = name.trim_end_matches(".berry").trim_end_matches(".bolt").into();
                self.message = format!("There is no game in {} yet. You can make it here", place.display());
                return self.go_home(engine);
            }
            Err(e) => {
                self.message = e;
                return self.go_home(engine);
            }
        };
        self.quiet(engine);
        self.book = book;
        self.book.versions = kept::Versions::of(&place);
        home::remember(&place);
        self.play.place = place;
        (self.selected, self.about, self.brush) = (Vec::new(), None, None);
        (self.look, self.closer) = (Vec2::ZERO, 1.0);
        self.find.clear();
        self.find_file.clear();
        self.problems.clear();
        self.hidden.clear();
        self.locked.clear();
        (self.code, self.thumbs) = (Code::default(), HashMap::new());
        self.painter = Painter::default();
        self.message.clear();
        (self.level, self.level_at) = (None, 0);
        let empty = nothing(&mut self.play);
        self.show(engine, empty);
        self.load(engine);
        // Most berries are in the levels, if there are any.
        self.choose_level(self.program().levels.first().cloned());
        self.find_media();
        self.page = Page::Scene;
        if let Some(Broken { place: Some((path, line)), .. }) = &self.broken {
            self.open_script(path.clone(), *line);
        }
    }

    fn go_home(&mut self, engine: &mut Engine) {
        self.close_rig();
        self.save();
        self.quiet(engine);
        self.home.find(&self.base);
        self.page = Page::Home;
        self.ui.leave_field();
    }

    fn quiet(&mut self, engine: &mut Engine) {
        if std::mem::take(&mut self.listens) {
            engine.speaker.stop_music();
        }
    }

    fn open_script(&mut self, path: PathBuf, line: usize) {
        if let Some(text) = self.book.texts.get(&path) {
            self.code.open(path, text, line);
            self.page = Page::Script;
            self.brush = None;
        }
    }

    /// Tries the scripts, and shows them if they have no mistake.
    fn load(&mut self, engine: &mut Engine) {
        match self.read_scripts() {
            Some(loaded) => self.show(engine, loaded),
            // Coming back from playing: the game that ran last still knows all berries.
            None if self.tables.is_none() && !self.book.texts.is_empty() => self.make_tables(engine),
            None => {}
        }
    }

    /// Makes a game out of the scripts. If there is a mistake, `broken` says what it is.
    fn read_scripts(&mut self) -> Option<Loaded> {
        self.try_in = None;
        if self.book.texts.is_empty() {
            let message = "This game has no scripts any more. Ctrl+Z brings them back".into();
            self.broken = Some(Broken { message, place: None });
            return None;
        }
        let mut files = Files::new(&self.play.place, &self.book.texts);
        let loaded = files.load(&mut self.play.album);
        self.play.watch(&files.used);
        match loaded {
            Ok(loaded) => Some(loaded),
            Err(e) => {
                let place = files.paths.get(e.at.file).filter(|_| e.at.line > 0);
                let place = place.map(|p| (p.clone(), e.at.line - 1));
                self.broken = Some(Broken { message: files.explain(&e), place });
                None
            }
        }
    }

    fn show(&mut self, engine: &mut Engine, loaded: Loaded) {
        self.broken = None;
        self.play.begin(engine, loaded);
        self.make_tables(engine);
        self.refresh();
    }

    fn make_tables(&mut self, engine: &mut Engine) {
        self.tables = Some(Tables::new(engine, self.boxes));
        self.rig_kit.forget();
        self.stage = Some(Stage::new(engine, &self.play));
        self.forget_creator_table();
    }

    /// Reads again what stands in the scripts.
    fn refresh(&mut self) {
        self.read += 1;
        let levels = self.program().levels.clone();
        if let Some(name) = &self.level {
            match levels.iter().position(|l| l == name) {
                Some(i) => self.level_at = i,
                // It is gone or has another name. Then the one in its place.
                None => {
                    self.level_at = self.level_at.min(levels.len().saturating_sub(1));
                    self.level = levels.get(self.level_at).cloned();
                    self.selected.clear();
                    self.hold = Hold::Nothing;
                }
            }
        }
        let level = self.level.clone();
        let draft = Draft { place: self.play.place.clone(), texts: std::mem::take(&mut self.book.texts), level };
        // In a big scene each of these takes long, so they are read at the same time.
        let (always, found) = std::thread::scope(|s| {
            let always = draft.level.is_some().then(|| s.spawn(|| draft.scene_of(None)));
            let found = s.spawn(|| draft.scene());
            self.outline.clear();
            for (path, text) in &draft.texts {
                self.outline.extend(parts(text).into_iter().flatten().map(|p| (path.clone(), p)));
            }
            (always.and_then(|a| a.join().unwrap()), found.join().unwrap())
        });
        self.scene_from = found.as_ref().map(|f| (draft.texts.clone(), draft.level.clone(), f.0.clone()));
        self.scene = found.map(|f| f.1).unwrap_or_default();
        self.book.texts = draft.texts;
        let always = always.unwrap_or_default().1;
        self.always = scene::shown(&always.placed, self.program(), &[]);
        let before = self.shown.len();
        self.shown = scene::shown(&self.scene.placed, self.program(), &self.always);
        if self.shown.len() != before {
            // The numbers mean other berries now.
            self.folded.clear();
        }
        let count = self.shown.len();
        self.selected.retain(|i| *i < count);
        self.refresh_tiles(&always.maps, &always.lands);
        self.refresh_pieces();
        let there = |name: &Option<String>| name.as_ref().is_none_or(|n| self.program().kinds.iter().any(|k| k.name == *n));
        let piece = self.about.as_ref().is_some_and(|n| self.piece(n).is_some());
        let (about, brush) = (there(&self.about) || piece, there(&self.brush));
        if !about {
            self.about = None;
        }
        if !brush {
            self.brush = None;
        }
        self.check_many();
        self.show_pose();
    }

    /// Changes the scripts. A change that would break the game is not made, and the message
    /// says why. `check` is false for changes that can never break it.
    fn apply(
        &mut self,
        engine: &mut Engine,
        group: &str,
        message: &str,
        check: bool,
        make: impl FnOnce(&mut Draft) -> Result<(), String>,
    ) -> bool {
        if self.broken.is_some() {
            self.message = "First correct the mistake in the script".into();
            return false;
        }
        let mut draft = Draft { place: self.play.place.clone(), texts: self.book.texts.clone(), level: self.level.clone() };
        if let Err(e) = make(&mut draft) {
            self.message = e;
            return false;
        }
        if draft.texts == self.book.texts {
            return true;
        }
        if check {
            let mut files = Files::new(&draft.place, &draft.texts);
            match files.load(&mut self.play.album) {
                Ok(loaded) => {
                    self.book.change(draft.texts, group);
                    self.play.watch(&files.used);
                    self.show(engine, loaded);
                }
                Err(e) => {
                    let why = files.explain(&e);
                    let why: Vec<_> = why.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                    self.message = format!("Not changed. {}", why.join("  "));
                    return false;
                }
            }
        } else {
            self.book.change(draft.texts, group);
            self.refresh();
        }
        self.message = message.into();
        true
    }

    /// Like `apply`, but after all buttons were asked.
    fn change(&mut self, group: &str, message: String, make: impl FnOnce(&mut Draft) -> Result<(), String> + 'static) {
        let group = group.to_string();
        self.later(move |e, g| {
            e.apply(g, &group, &message, true, make);
        });
    }

    fn save(&mut self) {
        self.save_picture();
        self.save_shader();
        let done = self.book.save();
        self.tell_saved(done);
    }

    /// Saves a moment after each change. The window does not wait for the disk.
    fn save_sometimes(&mut self, dt: f32) {
        if self.book.tick(dt) && !self.book.is_saving() {
            self.save_picture();
            self.save_shader();
            self.book.save_soon();
        }
        if let Some(done) = self.book.saved() {
            self.tell_saved(done);
        }
    }

    fn tell_saved(&mut self, done: Result<bool, String>) {
        match done {
            Ok(other) => {
                // Our own change must not look like somebody else's.
                self.play.files_changed();
                if other {
                    self.look_again = 0.0;
                    self.try_in = Some(0.0);
                    self.message = "Another program changed this script too, so I took its version. Ctrl+Z brings yours back".into();
                }
            }
            Err(e) => self.message = e,
        }
    }

    /// Undo for the scripts alone. `undo` in draw_page.rs is for every page.
    fn undo_script(&mut self, engine: &mut Engine, back: bool) {
        self.ui.leave_field();
        let before = Draft { place: self.play.place.clone(), texts: self.book.texts.clone(), level: None };
        let Some((path, at)) = self.book.go(back) else {
            self.message = "There is nothing more".into();
            return;
        };
        self.message = if back { "Undone" } else { "Done again" }.into();
        self.load(engine);
        self.show_changed(before);
        if let (Page::Script, Some(text)) = (self.page, self.book.texts.get(&path)) {
            if self.code.path.as_ref() != Some(&path) {
                self.code.open(path.clone(), text, 0);
            }
            self.code.go_to(text, at);
        }
    }

    /// Goes to the level that is not the same as before, or an undo could not be seen.
    fn show_changed(&mut self, before: Draft) {
        if self.broken.is_some() {
            return;
        }
        let now = Draft { place: before.place.clone(), texts: self.book.texts.clone(), level: None };
        let placed = |d: &Draft, level: Option<&str>| {
            let Scene { placed, maps, lands, .. } = d.scene_of(level)?.1;
            let lands: Vec<_> = lands.into_iter().map(|l| (l.file, l.size, l.at)).collect();
            Some((placed.into_iter().map(|p| (p.kind, p.values)).collect::<Vec<_>>(), maps, lands))
        };
        let changed = |level: Option<&str>| match (placed(&before, level), placed(&now, level)) {
            (Some(a), Some(b)) => a.0 != b.0 || a.2 != b.2 || !tiles::same_maps(&a.1, &b.1),
            (a, b) => a.is_some() != b.is_some(),
        };
        if changed(self.level.as_deref()) {
            return;
        }
        let all = [None].into_iter().chain(self.program().levels.iter().cloned().map(Some));
        if let Some(level) = all.into_iter().find(|l| changed(l.as_deref())) {
            let message = self.message.clone();
            self.choose_level(level);
            self.message = message;
        }
    }

    fn start_playing(&mut self, engine: &mut Engine) {
        // The game starts with the character as it is now.
        self.save_rig();
        self.ui.leave_field();
        // The list of what is placed is only read again if the scripts are newer than it.
        let outside = self.look_outside();
        self.save();
        let newer = outside || self.try_in.is_some() || self.broken.is_some();
        let loaded = self.read_scripts();
        self.start_with(engine, loaded, newer);
    }

    fn start_with(&mut self, engine: &mut Engine, loaded: Option<Loaded>, newer: bool) {
        let Some(loaded) = loaded else {
            if let Some((path, line)) = self.broken.as_ref().and_then(|b| b.place.clone()) {
                self.open_script(path, line);
            }
            return;
        };
        self.broken = None;
        self.quiet(engine);
        (self.tables, self.stage) = (None, None);
        (self.brush, self.hold) = (None, Hold::Nothing);
        self.play.begin(engine, loaded);
        if newer {
            self.refresh();
        }
        self.play.record();
        let world = self.play.world.as_mut().unwrap();
        let level = world.program().levels.iter().position(|l| Some(l) == self.level.as_ref());
        if let Some(level) = level {
            world.start_at(level);
        }
        (self.playing, self.run_time) = (true, 0.0);
    }

    fn stop_playing(&mut self, engine: &mut Engine) {
        self.playing = false;
        engine.show_pointer(true);
        self.tables = None;
        engine.eye.over.clear();
        self.play.keep_values();
        self.message.clear();
        engine.speaker.stop_music();
        engine.speaker.set_volumes(1.0, 1.0);
        self.look_outside();
        self.load(engine);
    }

    /// Takes over what other programs changed.
    fn look_outside(&mut self) -> bool {
        match self.book.look() {
            Ok(changed) => changed,
            Err(e) => {
                self.message = e;
                false
            }
        }
    }

    /// Looks for pictures, sounds and songs in the game's folder.
    fn find_media(&mut self) {
        self.media = home::find_media(&self.folder(), self.play.place.is_dir());
        let all = std::mem::take(&mut self.media);
        (self.open.shaders, self.media) = all.into_iter().partition(|m| m.to_lowercase().ends_with(".wgsl"));
    }

    /// Makes the small picture of one file that is new. Only one in each frame, so it never stops.
    fn load_thumb(&mut self, engine: &mut Engine) {
        let folder = self.folder();
        for name in self.media.iter().filter(|n| home::kind_of(n) == Media::Picture) {
            let time = std::fs::metadata(folder.join(name)).and_then(|m| m.modified()).ok();
            let old = self.thumbs.get(name);
            if old.is_some_and(|t| t.time == time) {
                continue;
            }
            let texture = old.map(|t| t.texture);
            let picture = std::fs::read(folder.join(name)).ok().and_then(|b| Picture::from_file(&b).ok());
            let texture = texture.unwrap_or_else(|| engine.add_texture(1, 1, &[0; 4], Filter::Smooth));
            let icon = picture.map(|p| {
                let small = crate::play::smaller(&p);
                engine.replace_texture(texture, small.width, small.height, &small.rgba, Filter::Smooth);
                Icon { texture, uv: [0, 0, u16::MAX, u16::MAX], size: Vec2::new(p.width as f32, p.height as f32) }
            });
            self.thumbs.insert(name.clone(), Thumb { time, icon, texture });
            return;
        }
    }

    /// Takes files that were dropped into the window into the game.
    fn take_file(&mut self, engine: &mut Engine, from: &Path) {
        if self.page == Page::Home {
            if import::is_zip(from) {
                return self.home.import(from.to_path_buf(), &self.base);
            }
            // A folder, or a script of the game.
            let place = if from.is_dir() { Some(from) } else { from.parent().filter(|_| home::is_script(from)) };
            if let Some(place) = place.map(Path::to_path_buf) {
                self.open(engine, place);
            }
            return;
        }
        match home::copy_file(from, &self.folder()) {
            Ok(name) => {
                self.find_media();
                self.message = format!("{name} is in your game now");
                let setting = match home::kind_of(&name) {
                    Media::Picture => "picture",
                    Media::Bones => "bones",
                    Media::Video => "video",
                    Media::Sound | Media::Font => return,
                    Media::Map => {
                        // It fills the screen from its left upper corner on.
                        let [w, h] = self.program().game.size;
                        self.painter.on = false;
                        self.drop_land(engine, &name, Vec2::new(w * -0.5, h * 0.5));
                        return;
                    }
                };
                let short = name.rsplit_once('.').unwrap().0;
                let short = short.rsplit('/').next().unwrap_or(short);
                self.add_berry(engine, short, &format!("  {setting} \"{name}\"\n"));
            }
            Err(e) => self.message = e,
        }
    }

    /// A new berry that the next click places.
    fn add_berry(&mut self, engine: &mut Engine, wanted: &str, settings: &str) {
        let mut name = String::new();
        let done = self.apply(engine, "", "", true, |d| {
            name = d.free_name(wanted);
            d.new_berry(&name, settings)
        });
        if done {
            self.message = format!("{name} is new. Click where it should be");
            (self.about, self.brush, self.selected) = (Some(name.clone()), Some(name), Vec::new());
            self.painter.on = false;
            self.page = Page::Scene;
        }
    }

    /// The picture of a berry kind. None for texts.
    fn icon(&self, kind: usize) -> Option<Icon> {
        let info = &self.program().kinds[kind];
        if info.text.is_some() {
            return None;
        }
        let all = [0, 0, u16::MAX, u16::MAX];
        let (texture, uv) = match info.picture {
            boltberry_script::Picture::Ball => (self.play.pictures.ball, all),
            boltberry_script::Picture::Square => (self.play.pictures.square, all),
            boltberry_script::Picture::File(i) => {
                let sheet = self.play.pictures.files.get(i)?;
                (sheet.texture, sheet.frames.parts[0])
            }
            // The first picture that a character is made of is hardly ever all of it.
            boltberry_script::Picture::Bones(_) | boltberry_script::Picture::Camera(_) => return None,
            boltberry_script::Picture::Video(i) => (*self.play.pictures.videos.get(i)?, all),
        };
        Some(Icon { texture, uv, size: info.size.into() })
    }

    /// Shows another page. All of them are always at the same place in the top bar.
    fn go_to(&mut self, engine: &mut Engine, to: Page) {
        self.message.clear();
        match to {
            Page::Draw => {
                let about = self.about.clone().filter(|n| self.can_be_drawn(n));
                let first = || self.program().kinds.iter().map(|k| k.name.clone()).find(|n| self.can_be_drawn(n));
                match about.or_else(first) {
                    Some(berry) => {
                        self.close_rig();
                        self.about = Some(berry.clone());
                        self.open_drawing(berry);
                    }
                    None => self.message = "There is no berry with a picture yet".into(),
                }
            }
            Page::Bones => {
                let file = |k: &boltberry_script::KindInfo| {
                    let part = self.outline.iter().find(|p| p.1.name.as_ref() == Some(&k.name))?;
                    Some((k.name.clone(), part.1.setting("bones")?.trim_matches('"').to_string()))
                };
                let kinds = &self.program().kinds;
                let about = kinds.iter().find(|k| Some(&k.name) == self.about.as_ref());
                match about.and_then(file).or_else(|| kinds.iter().find_map(file)) {
                    Some((berry, file)) => {
                        self.about = Some(berry);
                        self.open_rig(&file);
                    }
                    None => {
                        // Everything else is animated where it stands.
                        self.open_keys();
                        self.message = "Animate the chosen berry here: move, turn, scale, fade and color it over time".into();
                    }
                }
            }
            _ => {
                self.close_rig();
                self.page = to;
                if self.try_in.is_some() {
                    self.load(engine);
                }
                if to != Page::Script {
                    return;
                }
                let about = self.about.clone();
                let part = self.outline.iter().find(|p| p.1.name == about && !p.1.effect);
                // Back to where the cursor was, if that is about the same berry.
                let here = self.code.path.clone().zip(Some(self.code.line()));
                if let (Some((path, line)), Some(p)) = (here, part)
                    && path == p.0
                    && (p.1.lines[0]..=p.1.lines[1]).contains(&line)
                {
                    self.brush = None;
                    return;
                }
                let part = part.map(|p| (p.0.clone(), p.1.lines[0]));
                let first = self.book.texts.keys().next().map(|p| (p.clone(), 0));
                if let Some((path, line)) = part.or(first) {
                    self.open_script(path, line);
                }
            }
        }
    }

    /// Has this berry a picture that can be drawn?
    fn can_be_drawn(&self, berry: &str) -> bool {
        self.program().kinds.iter().any(|k| {
            let moves = matches!(k.picture, boltberry_script::Picture::Bones(_) | boltberry_script::Picture::Video(_));
            k.name == berry && k.text.is_none() && !moves
        })
    }

    fn top_bar(&mut self) {
        let wide = self.ui.size.x;
        self.ui.rect(Rect::new(0.0, 0.0, wide, TOP), PANEL);
        self.ui.rect(Rect::new(0.0, TOP - 1.0, wide, 1.0), LINE);
        const Y: f32 = 6.0;
        const HIGH: f32 = 19.0;
        // The most important button, in the middle.
        let play = Rect::new((wide * 0.5 - 34.0).round(), Y - 1.0, 68.0, HIGH + 2.0);
        if self.ui.over(play) {
            self.hint = "Play the game (F5). There you can pause it and go back in time".into();
        }
        if self.ui.sign_button(play, Some(Sign::Play), "Play", Style::Main) {
            self.later(|e, g| e.start_playing(g));
        }
        let long = if wide < 1150.0 { 24.0 } else { 56.0 };
        let build = Rect::new(wide - 60.0 - long, Y, long, HIGH);
        if self.ui.over(build) {
            self.hint = "Build the finished game: for Windows, browsers and Android (Ctrl+B)".into();
        }
        if self.ui.sign_button(build, Some(Sign::Package), if wide < 1150.0 { "" } else { "Build" }, Style::Ghost) {
            self.open_build(None);
        }

        let mut x = 7.0;
        let mut next = |w: f32| {
            let r = Rect::new(x, Y, w, HIGH);
            x += w + 2.0;
            r
        };
        let home = next(24.0);
        if self.ui.over(home) {
            self.hint = "All your games".into();
        }
        if self.ui.sign_button(home, Some(Sign::Home), "", Style::Ghost) {
            self.later(|e, g| e.go_home(g));
        }
        let title = self.program().game.title.clone();
        let small = wide < 1150.0;
        if !small {
            let title = self.ui.fit(&title, SMALL, 130.0);
            let room = next(self.ui.width(&title, SMALL) + 12.0);
            self.ui.strong(&title, room.at.x + 2.0, room.middle().y, SMALL, TEXT, Align::Left);
        }

        // The pages.
        let mut pages = vec![
            (Page::Scene, Sign::Scene, "Scene", "Place and change your berries"),
            (Page::Script, Sign::Code, "Script", "Write what berries do"),
            (Page::Draw, Sign::Brush, "Draw", "Draw the picture of the chosen berry, and its frames"),
            (Page::Bones, Sign::Bones, "Animate", "Move, turn, scale, fade and color a berry over time, or move a character with bones"),
        ];
        if self.page == Page::Shader {
            pages.push((Page::Shader, Sign::Piece, "Shader", "Make a shader out of blocks"));
        }
        let places: Vec<Rect> = pages.iter().map(|p| next(if small { 26.0 } else { self.ui.width(p.2, SMALL) + signs::BIG + 18.0 })).collect();
        let (from, to) = (places[0], places[places.len() - 1]);
        self.ui.round(Rect::new(from.at.x - 2.0, Y - 2.0, to.end().x - from.at.x + 4.0, HIGH + 4.0), DEEP, ROUND + 1.0);
        for (r, (page, sign, name, help)) in places.into_iter().zip(pages) {
            if self.ui.over(r) {
                self.hint = help.into();
            }
            let on = self.page == page;
            if self.ui.sign_button(r, Some(sign), if small { "" } else { name }, if on { Style::On } else { Style::Ghost }) && !on {
                self.later(move |e, g| e.go_to(g, page));
            }
        }
        next(4.0);
        for (sign, hint, back) in [(Sign::Undo, "Undo (Ctrl+Z)", true), (Sign::Redo, "Do it again (Ctrl+Y)", false)] {
            let r = next(24.0);
            if self.ui.over(r) {
                self.hint = hint.into();
            }
            if self.ui.sign_button(r, Some(sign), "", Style::Ghost) {
                self.later(move |e, g| e.undo(g, back));
            }
        }
        if wide > 820.0 {
            let r = Rect::new(build.at.x - 156.0, Y, 150.0, HIGH);
            let over = self.ui.over(r);
            if over {
                self.hint = "Finds berries, settings, scripts, files and commands".into();
            }
            self.ui.framed(r, DEEP, if over { LIT } else { LINE });
            self.ui.sign(Sign::Search, r.at.x + 11.0, r.middle().y, true, DIM);
            self.ui.text("Search", r.at.x + 20.0, r.middle().y, SMALL, DIM, Align::Left);
            self.ui.text(&self.desk.keys.word(Does::Find).replace('+', " "), r.end().x - 7.0, r.middle().y, SMALL, FAINT, Align::Right);
            if self.ui.take_pressed(r) {
                self.later(|e, _| e.open_finder());
            }
        }
        let r = Rect::new(wide - 57.0, Y, 24.0, HIGH);
        if self.ui.over(r) {
            self.hint = "Settings of the editor (Ctrl+,)".into();
        }
        if self.ui.sign_button(r, Some(Sign::Gear), "", Style::Ghost) {
            self.open_settings(Default::default());
        }
        let r = Rect::new(wide - 31.0, Y, 24.0, HIGH);
        if self.ui.over(r) {
            self.hint = if self.alone { "Show the sides again (Tab)" } else { "Hide both sides, for more room (Tab)" }.into();
        }
        if self.ui.sign_button(r, Some(Sign::Sides), "", if self.alone { Style::On } else { Style::Ghost }) {
            self.alone = !self.alone;
        }
    }

    /// The line at the bottom: what just happened, or what can be done now.
    fn bottom_bar(&mut self) {
        let size = self.ui.size;
        self.ui.rect(Rect::new(0.0, size.y - BAR, size.x, BAR), PANEL);
        self.ui.rect(Rect::new(0.0, size.y - BAR, size.x, 1.0), LINE);
        let y = size.y - BAR * 0.5;
        let from = if self.page == Page::Scene { self.low_tabs() + 8.0 } else { GAP };
        let code = self.scene.by_code;
        let many = self.selected.len();
        let hint = match (self.page, &self.brush) {
            _ if !self.hint.is_empty() => std::mem::take(&mut self.hint),
            _ if self.ui.tip.is_some() && self.message.is_empty() => self.ui.tip.unwrap_or_default().into(),
            _ if !self.message.is_empty() => self.message.clone(),
            (Page::Bones, _) => "Drag a bone to turn it, its start to move it, and its end to pull it".into(),
            (Page::Draw, _) => "The picture is saved by itself. Ctrl+C and Ctrl+V copy, Del makes empty, arrow keys go to other frames".into(),
            (Page::Shader, _) => "Drag from dot to dot to connect. Everything is saved by itself".into(),
            (Page::Script, _) => "Everything is saved by itself. The game is tried while you write".into(),
            _ if self.painter.on => "Drag to paint. Shift erases. Esc closes the painter".into(),
            (_, Some(name)) => format!("Click to place {name}. Esc stops placing"),
            _ if many > 0 => "Drag to move, arrow keys move by 1, Del removes, Ctrl+D copies".into(),
            _ if code == 1 => "1 more line of code makes berries. They only show when you play".into(),
            _ if code > 1 => format!("{code} more lines of code make berries. They only show when you play"),
            _ => "Click a berry on the left, then click where it should be".into(),
        };
        let help = match self.page {
            Page::Bones => "Space: play     Del: remove     Shift: steps of 15 degrees     Wheel: zoom     Right drag: look around     Esc: back",
            Page::Draw => "Wheel: zoom     Right drag: move     Space: play the clip     Esc: back to the scene",
            Page::Script => "Ctrl+Z: undo     F5: play     Esc: back to the scene",
            Page::Shader => "Del: remove     Wheel: zoom     Right drag: look around     Ctrl+Z: undo     Esc: back",
            _ if self.painter.on => "B brush     E eraser     R rectangle     F fill     P pick     Wheel: zoom     Right drag: look around",
            _ => "Ctrl+click or drag a box: choose many     Wheel: zoom     Right drag: look around     F5: play, then F6: go back in time",
        };
        // The painter has letters of its own.
        let letters = self.page == Page::Scene && (!self.painter.on || hint.contains("grid") || hint.starts_with("Tiles"));
        let hint = self.desk.keys.tell(&hint, letters);
        let help = &*self.desk.keys.tell(help, false);
        let help_wide = self.ui.width(help, SMALL);
        let room = size.x - GAP - from;
        let hint = self.ui.fit(&hint, SMALL, room);
        self.ui.text(&hint, from, y, SMALL, TEXT, Align::Left);
        if self.ui.width(&hint, SMALL) + help_wide + 40.0 < room {
            self.ui.text(help, size.x - GAP, y, SMALL, FAINT, Align::Right);
        }
    }

    /// The mistake, over the script.
    fn mistake_box(&mut self, area: Rect) {
        let Some(broken) = &self.broken else { return };
        let lines: Vec<String> = broken.message.lines().filter(|l| !l.trim().is_empty()).map(Into::into).collect();
        let r = Rect::new(area.at.x + 8.0, area.at.y + 8.0, area.size.x - 16.0, broken_high(broken) - 12.0);
        self.ui.round(r, RED, ROUND + 1.0);
        for (i, line) in lines.iter().enumerate() {
            let line = self.ui.fit(line, SMALL, r.size.x - 24.0);
            self.ui.text(&line, r.at.x + 12.0, r.at.y + 17.0 + i as f32 * 16.0, SMALL, TEXT, Align::Left);
        }
    }

    fn script_page(&mut self) {
        let size = self.ui.size;
        let high = size.y - TOP - BAR;
        if self.alone {
            return self.code_area(Rect::new(0.0, TOP, size.x, high));
        }
        // The files.
        let side = Rect::new(0.0, TOP, self.side(), high);
        self.ui.rect(side, PANEL);
        self.ui.rect(Rect::new(self.side() - 1.0, TOP, 1.0, high), LINE);
        let files: Vec<PathBuf> = self.book.texts.keys().cloned().collect();
        let down = self.ui.scroll("files", side, files.len() as f32 * 23.0 + 14.0);
        self.ui.only_in(side);
        for (i, path) in files.iter().enumerate() {
            let r = Rect::new(7.0, TOP + 7.0 + i as f32 * 23.0 - down, self.side() - 15.0, 21.0);
            let bad = self.broken.as_ref().and_then(|b| b.place.as_ref()).is_some_and(|p| p.0 == *path);
            let on = self.code.path.as_ref() == Some(path);
            let name = self.name_of(path);
            if self.ui.row(r, Some(Sign::File), &if bad { format!("! {name}") } else { name }, on) {
                let path = path.clone();
                self.later(move |e, _| e.open_script(path, 0));
            }
        }
        self.ui.free();

        // Lines to put in.
        let wide = self.side();
        let right = Rect::new(size.x - wide, TOP, wide, high);
        self.ui.rect(right, PANEL);
        self.ui.rect(Rect::new(right.at.x, TOP, 1.0, high), LINE);
        let count = ready::LINES.len() as f32;
        let down = self.ui.scroll("lines", right, count * 22.0 + 40.0);
        self.ui.only_in(right);
        self.ui.strong("Click to add", right.at.x + 15.0, TOP + 17.0 - down, SMALL, DIM, Align::Left);
        for (i, (name, lines)) in ready::LINES.iter().enumerate() {
            let r = Rect::new(right.at.x + 7.0, TOP + 30.0 + i as f32 * 22.0 - down, wide - 15.0, 20.0);
            if self.ui.row(r, None, name, false) {
                self.later(move |e, _| {
                    e.code.add_lines(lines);
                    e.typed("");
                });
            }
        }
        self.ui.free();

        self.code_area(Rect::new(self.side(), TOP, size.x - self.side() - wide, high));
    }

    /// The open script, to write in it.
    fn code_area(&mut self, area: Rect) {
        let path = self.code.path.clone().filter(|p| self.book.texts.contains_key(p));
        let Some(path) = path else {
            // The file is gone, for example after an undo.
            self.code.path = None;
            if let Some(first) = self.book.texts.keys().next().cloned() {
                self.later(move |e, _| {
                    if let Some(text) = e.book.texts.get(&first) {
                        e.code.open(first, text, 0);
                    }
                });
            }
            return;
        };
        let broken = self.broken.as_ref();
        let mistake = broken.and_then(|b| b.place.as_ref()).filter(|p| p.0 == path).map(|p| p.1);
        let box_high = broken.map_or(0.0, broken_high);
        let names: Vec<String> = self.program().kinds.iter().chain(&self.pieces).map(|k| k.name.clone()).collect();
        let under = Rect::new(area.at.x, area.at.y + box_high, area.size.x, area.size.y - box_high);
        let lines = self.code.edit.text.matches('\n').count();
        let (world, media, pieces) = (&self.play.world, &self.media, &self.pieces);
        let of_game = || {
            let file = |ends: &'static [&'static str]| media.iter().filter(move |f| ends.iter().any(|e| f.to_lowercase().ends_with(e))).cloned().collect();
            hints::Names {
                pictures: file(&[".png", ".aseprite", ".ase"]),
                sounds: file(&[".wav", ".mp3", ".ogg"]),
                pieces: pieces.iter().map(|p| p.name.clone()).collect(),
                ..world.as_ref().map_or_else(hints::Names::default, |w| hints::Names::of(w.program()))
            }
        };
        if self.code.show(&mut self.ui, under, &self.book.texts[&path], &names, mistake, of_game).is_some() {
            // Undo goes line by line.
            let same = self.code.edit.text.matches('\n').count() == lines;
            self.typed(if same { "typing" } else { "" });
        }
        self.mistake_box(area);
    }

    /// Takes over what was written on the script page.
    fn typed(&mut self, group: &str) {
        let Some(path) = self.code.path.clone() else { return };
        let Some(old) = self.book.texts.get(&path) else { return };
        let mut texts = self.book.texts.clone();
        texts.insert(path, self.code.text(old.contains("\r\n")));
        self.book.change(texts, group);
        self.message.clear();
        self.try_in = Some(TRY);
    }

    /// Undo, or do it again? With Shift it is the other way round.
    fn asks_undo(&self, engine: &Engine) -> (bool, bool) {
        let keys = &self.desk.keys;
        let asked = |held, what| keys.asked(engine, held, what);
        let held = self.ui.held;
        let other = held.shift && keys.of_none(engine, held) && asked(cursor::Held { shift: false, ..held }, Does::Undo);
        (asked(held, Does::Undo), other || asked(held, Does::Redo))
    }

    /// Nothing moves and nobody does anything, so a few pictures in each second are enough.
    fn is_calm(&self, engine: &Engine) -> bool {
        if !engine.is_in_front() {
            return true;
        }
        if self.ui.down || self.brush.is_some() || self.ui.is_lit() || self.keys.playing {
            return false;
        }
        let Some(program) = self.play.world.as_ref().map(|w| w.program()) else { return true };
        let moving = |kind: usize| {
            let kind = &program.kinds[kind];
            !kind.clips.is_empty() || kind.shader.is_some() || kind.water.is_some() || matches!(kind.picture, boltberry_script::Picture::Bones(_))
        };
        let screen = &engine.eye.screen;
        match self.page {
            Page::Home | Page::Script => true,
            Page::Scene => {
                screen.shader.is_none() && (screen.noise == 0.0 || screen.noise_seed == 0.0)
                    && !self.shown.iter().chain(&self.always).any(|b| moving(b.kind))
                    && !(self.sees_tab(drawer::Tab::Files) && program.kinds.iter().any(|k| !k.clips.is_empty()))
            }
            _ => false,
        }
    }

    /// Keys that work on every page.
    fn use_keys(&mut self, engine: &mut Engine) {
        if self.covered {
            return;
        }
        let held = self.ui.held;
        // While something is being moved, the script must stay as it is.
        if self.page != Page::Home && !self.hold.moves() {
            let (z, y) = self.asks_undo(engine);
            if z || y {
                self.ui.presses.clear();
                self.undo(engine, z);
            }
            // Tab shows only the middle.
            let tab = self.desk.keys.asked(engine, held, Does::Sides) && self.ui.focus.is_none();
            if tab && self.page != Page::Script {
                self.alone = !self.alone;
            }
            if self.desk.keys.asked(engine, held, Does::Save) {
                self.save_rig();
                self.save();
                self.message = "Saved. The editor also saves by itself".into();
            }
        }
        if engine.key_pressed(Key::Escape) && self.page == Page::Script && self.ui.focus.is_none() && !self.code.has_hints() {
            self.page = Page::Scene;
            if self.try_in.is_some() {
                self.load(engine);
            }
        } else if engine.key_pressed(Key::Escape) && self.page == Page::Bones && self.ui.focus.is_none() {
            self.rig_escape();
        }
    }
}

/// What is held right now, also before the editor looked at the keys.
fn held_now(engine: &Engine) -> cursor::Held {
    let key = |a, b| engine.key(a) || engine.key(b);
    cursor::Held {
        ctrl: key(Key::ControlLeft, Key::ControlRight),
        shift: key(Key::ShiftLeft, Key::ShiftRight),
        alt: key(Key::AltLeft, Key::AltRight),
    }
}

/// How long one picture stays when nothing moves. Longer than this counts as a stall.
const CALM: f32 = 0.1;

impl Game for Editor {
    fn start(&mut self, engine: &mut Engine) {
        self.play.start(engine);
        self.boxes = prepare(engine);
        self.make_tables(engine);
        let place = std::mem::take(&mut self.play.place);
        let last = home::last_game().filter(|_| self.desk.last && place.as_os_str().is_empty());
        if let Some(last) = last {
            self.open(engine, last);
        } else if place.as_os_str().is_empty() {
            self.go_home(engine);
        } else {
            self.open(engine, place);
        }
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        if self.asking_key.is_none() && self.desk.keys.asked(engine, held_now(engine), Does::Full) {
            engine.set_full(!engine.is_full());
        }
        if self.playing {
            engine.show_pointer(self.pill || !self.play.hides_pointer());
            let writes = self.play.holds() && self.held.writes;
            if engine.key_pressed(Key::Escape) && !writes || self.desk.keys.asked(engine, held_now(engine), Does::Play) {
                self.stop_playing(engine);
            } else if let Some(problem) = self.play.frame(engine, dt) {
                self.stop_playing(engine);
                self.message = problem.lines().next().unwrap_or("").into();
                self.add_problem(&problem);
            } else {
                if self.play.holds() {
                    self.held_page(engine, dt);
                } else {
                    self.clear_held(engine);
                    self.run_pill(engine, dt);
                }
                if std::mem::take(&mut self.stops) {
                    self.stop_playing(engine);
                }
                return;
            }
        } else if self.asking_key.is_none() && self.desk.keys.asked(engine, held_now(engine), Does::Play) && self.page != Page::Home {
            self.start_playing(engine);
        }

        // Things that happen by themselves.
        if self.clock == 0.0 && crate::crash::stopped_before() {
            self.message = "The editor stopped by itself last time. The report is in Settings, About, Crash reports".into();
        }
        self.clock += dt;
        self.passed = dt;
        if self.message != self.said {
            self.said = self.message.clone();
            crate::crash::step(&self.said);
        }
        if !self.playing && self.page != Page::Home {
            self.save_sometimes(dt);
            self.tick_shader(dt);
            self.look_again -= dt;
            // Not while something is held: loading would drop it.
            if self.look_again <= 0.0 && matches!(self.hold, Hold::Nothing) && !self.book.is_saving() {
                self.look_again = LOOK_AGAIN;
                if self.play.files_changed() {
                    self.look_outside();
                    self.load(engine);
                    self.find_media();
                }
            }
            if let Some(left) = &mut self.try_in {
                *left -= dt;
                if *left <= 0.0 {
                    self.load(engine);
                }
            }
            if self.clock % 1.0 < dt {
                self.find_media();
            }
            // Reading a big picture again after every stroke would make drawing slow.
            if self.page != Page::Draw {
                self.load_thumb(engine);
            }
        }

        if !self.playing {
            self.fit_size(engine);
            self.tend_docks(engine);
            self.ui.begin(engine, dt);
            if !self.ui.down
                && let Some((berry, color)) = self.painting.take()
            {
                self.set_color(berry.as_deref(), color);
            }
            if !self.ui.down
                && let Some(dialing) = self.dialing.take()
            {
                self.set(None, &dialing.name, Some(dialing.text));
            }
            let kept = self.keep_input(engine);
            self.use_keys(engine);
            for file in engine.dropped().to_vec() {
                self.take_file(engine, &file);
            }
            self.take_answers();
            let page = self.page;
            self.edges();
            // Before everything else, like the right side.
            self.show_docks(engine);
            match page {
                Page::Home => {
                    self.home.take_covers(engine);
                    self.home_page(engine);
                }
                Page::Scene => {
                    // The right side first: clicking anywhere else finishes its fields.
                    if !self.is_out(docks::Part::Side) {
                        self.panel();
                    }
                    if !self.is_out(docks::Part::List) {
                        self.list_part(engine);
                    }
                    self.drawer(engine);
                    self.rulers();
                    self.tool_row();
                }
                Page::Script => self.script_page(),
                Page::Bones => self.rig_page(),
                Page::Draw => self.draw_page(engine),
                Page::Shader => self.shader_page(engine),
            }
            if page != Page::Home {
                self.show_pull();
                self.top_bar();
                self.bottom_bar();
            }
            if let Some(kept) = kept {
                self.show_front(engine, kept);
            }
            for act in std::mem::take(&mut self.acts) {
                act(self, engine);
            }
            self.leave_drawing(engine);
            if self.page == Page::Draw {
                self.send_picture(engine);
            }
            if page == Page::Scene && self.page == page && !self.playing {
                self.use_scene(engine);
            }
            if page == Page::Bones && self.page == page && !self.playing {
                self.use_rig(engine);
            }
            if self.ui.released {
                self.book.end_group();
            }
            if !self.playing {
                self.draw_scene(engine, page == Page::Scene);
                self.rig_kit.clear(engine);
                if self.page == Page::Bones {
                    self.draw_rig(engine);
                }
                let creator = self.show_creator(engine, page);
                let eye = self.rig_eye().unwrap_or(creator);
                self.picker.paint(engine);
                if self.pointer != self.ui.pointer {
                    self.pointer = self.ui.pointer;
                    engine.set_pointer(self.pointer);
                }
                self.ui.draw(engine, self.tables.as_mut().unwrap(), eye);
                self.send_docks(engine, eye);
                self.scene_effects(engine, page == Page::Scene && self.page == page);
                engine.most = None;
                if self.is_calm(engine) {
                    engine.rest(CALM);
                }
                let title = match page {
                    Page::Home => "Boltberry editor".into(),
                    _ => format!("{} - Boltberry editor", self.program().game.title),
                };
                self.play.set_title(engine, title);
            }
        }
        if self.playing {
            // The first frame of the game.
            self.play.frame(engine, 0.0);
        }
    }

    fn end(&mut self, _: &mut Engine) {
        if self.playing {
            self.play.keep_values();
        }
        self.save_rig();
        self.save();
        if self.desk.pull {
            // Where the windows of the tabs were.
            self.desk.save();
        }
    }
}
