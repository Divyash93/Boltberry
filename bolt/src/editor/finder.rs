//! What comes in front of every page: the search for everything (Ctrl+K), and the menu of the
//! right mouse button.

use super::list::fits;
use super::tools::Tool;
use super::export::Target;
use super::*;

#[derive(Default)]
pub struct Finder {
    pub open: bool,
    text: String,
    chosen: usize,
}

/// The menu of the right mouse button.
pub struct Menu {
    at: Vec2,
    about: About,
}

#[derive(Clone)]
pub enum About {
    /// Berries that are chosen in the scene.
    Placed,
    /// A kind of berry in the list.
    Kind(String),
    /// A group of berries in the list.
    Group(String),
    /// An empty place of the scene.
    Place(Vec2),
}

/// What mouse and keys did, while something in front of the page needs them.
pub struct Kept {
    mouse: Vec2,
    press: Option<Vec2>,
    wheel: f32,
    presses: Vec<boltberry::Press>,
}

type Act = Box<dyn FnOnce(&mut Editor, &mut Engine)>;

struct Entry {
    sign: Sign,
    name: String,
    /// Where it is, or what it does. Shown on the right.
    what: String,
    /// More words that find it.
    words: &'static str,
    act: Act,
}

const ROW: f32 = 22.0;
/// The most lines that are shown.
const LINES: usize = 12;
const WIDE: f32 = 460.0;

/// Settings of the game: their name, their part of the right side, and words that find them.
const GAME: [(&str, &str, &str); 26] = [
    ("Begins as", "Window and game file", "window full screen fullscreen maximized resizable size"),
    ("Mouse", "Window and game file", "pointer cursor hide show"),
    ("Pictures a second", "Window and game file", "fps frame rate limit framerate cap battery vsync pace"),
    ("Icon", "Window and game file", "logo picture exe program"),
    ("Version", "Window and game file", "number release"),
    ("Author", "Window and game file", "name company studio publisher"),
    ("List", "Values for everyone", "array table inventory bag items high scores many collection"),
    ("Title", "", "name of the game"),
    ("Screen", "", "size window resolution width height"),
    ("Pictures", "", "smooth sharp pixel art filter"),
    ("Back color", "", "background colour sky"),
    ("Font", "", "letters text ttf otf"),
    ("Keys", "Keys", "controls input binding remap keyboard gamepad buttons"),
    ("On a phone", "On a phone", "touch screen mobile joystick stick buttons fingers tablet android iphone"),
    ("Gravity", "World and camera", "fall physics"),
    ("Camera", "World and camera", "follow player view"),
    ("Speed", "World and camera", "camera follow"),
    ("Ahead", "World and camera", "camera look ahead"),
    ("Offset", "World and camera", "camera"),
    ("Free room", "World and camera", "camera dead zone"),
    ("Fit all", "World and camera", "camera more zoom"),
    ("Size", "World and camera", "world end border level"),
    ("Values for everyone", "Values for everyone", "global variables score lives save"),
    ("Volume", "Volume", "sound loud quiet mute audio mixer bus master sfx effects"),
    ("Own group", "Volume", "sound group audio bus mixer voices"),
    ("Own particles", "Own particles", "effect explosion fire smoke"),
];

/// Settings of a berry: name, part, words, and the word in the script if not every berry has it.
const BERRY: [(&str, &str, &str, &str); 39] = [
    ("Camera", "Camera", "second camera split screen minimap map monitor television mirror viewport picture in picture render texture", "camera"),
    ("Seen by one camera", "On the screen", "culling mask layer visible minimap marker", "seen"),
    ("States", "States", "state machine animator fsm transition behaviour ai idle run jump nested hierarchical sub inside", "states"),
    ("Blend", "Looks", "bones animation crossfade transition fade mix soft time", "bones"),
    ("Slider", "Menu", "menu settings volume range drag control ui", "slider"),
    ("Switch", "Menu", "menu settings toggle checkbox on off ui", "switch"),
    ("Options", "Menu", "dropdown select list choose one of difficulty quality ui", "options"),
    ("Wind", "Physics", "fan air area effector force zone jump pad", "wind"),
    ("Magnet", "Physics", "attract pull push point effector force field planet", "magnet"),
    ("Seen inside", "On the screen", "mask scroll view clip crop window", "inside"),
    ("Bar", "Menu", "health progress loading ui hud", "bar"),
    ("Text field", "Menu", "input write type name textbox ui", "field"),
    ("Round corners", "Menu", "panel button rounded box radius ui", "round"),
    ("Line length", "Menu", "wrap long text paragraph lines", "wide"),
    ("Letter by letter", "Menu", "typewriter text speed", "letters"),
    ("Size", "Looks", "big small scale width height", ""),
    ("Color", "Looks", "colour tint paint see-through", ""),
    ("Layer", "Looks", "front back behind order depth", ""),
    ("Physics", "Physics", "body solid platform falls collision collider bounce friction weight gravity box circle swim float buoyancy water motor wheel engine joint power", ""),
    ("Stands", "Looks", "y-sort order in front behind above top-down draw", "stands"),
    ("Corners", "Looks", "9-slice nine patch stretch box button", "corners"),
    ("Label", "Looks", "words text button", "label"),
    ("Animation", "Looks", "frames clip sprite sheet aseprite ase", "frames"),
    ("Light", "Light and effects", "shine glow lamp spot spotlight beam cone torch flashlight direction aim", "light"),
    ("Shadow", "Light and effects", "dark occluder blocks light wall", "shadow"),
    ("Relief", "Light and effects", "normal map bump 3d depth lamp", "relief"),
    ("Trail", "Light and effects", "ribbon line behind sword motion", "trail"),
    ("Particles", "Light and effects", "smoke fire stream trail behind", "stream"),
    ("Water", "Water", "lake sea river reflection mirror waves pond", "water"),
    ("Shader", "Light and effects", "wgsl", "shader"),
    ("Fixed on screen", "On the screen", "ui score hud", "fixed"),
    ("Parallax", "On the screen", "background far slower", "parallax"),
    ("Without an end", "On the screen", "endless repeat background", "endless"),
    ("Always clear", "On the screen", "no effects", "clear"),
    ("In a menu", "On the screen", "button choice", "choice"),
    ("Button for fingers", "On the screen", "touch phone mobile press tap", "press"),
    ("In a pause", "On the screen", "always paused", "always"),
    ("Value", "Values", "variable number", ""),
    ("Piece", "Pieces", "share component", "use"),
];

/// How well this answers the search. Less is better.
fn rank(name: &str, more: &str, wanted: &str) -> Option<usize> {
    let (low, wanted) = (name.to_lowercase(), wanted.trim().to_lowercase());
    match () {
        _ if low == wanted => Some(0),
        _ if low.starts_with(&wanted) => Some(1),
        _ if low.split(' ').any(|w| w.starts_with(&wanted)) => Some(2),
        _ if fits(name, &wanted) => Some(3),
        _ if fits(&format!("{name} {more}"), &wanted) => Some(4),
        _ => None,
    }
}

impl Editor {
    pub(super) fn open_finder(&mut self) {
        self.menu = None;
        self.finder = Finder { open: true, ..Finder::default() };
        self.ui.enter_field("find everything", "");
    }

    /// Takes mouse and keys away from the page, if something is in front of it.
    pub(super) fn keep_input(&mut self, engine: &Engine) -> Option<Kept> {
        if self.settings != Some(settings::Tab::Keys) {
            (self.asking_key, self.no_key) = (None, String::new());
        }
        if self.asking_key.is_some() {
            // The next key is the new one, whatever it does now.
        } else if self.page != Page::Home && self.desk.keys.asked(engine, self.ui.held, Does::Find) {
            if self.finder.open { self.finder.open = false } else { self.open_finder() }
            self.ui.presses.clear();
        }
        self.covered = self.finder.open || self.menu.is_some() || self.settings.is_some() || self.versions.is_some() || self.build.open;
        if self.asking_key.is_none() && self.desk.keys.asked(engine, self.ui.held, Does::Settings) {
            if self.settings.is_some() { self.settings = None } else { self.open_settings(Default::default()) }
            self.ui.presses.clear();
            self.covered = self.settings.is_some();
        }
        if self.asking_key.is_none() && self.page != Page::Home && self.desk.keys.asked(engine, self.ui.held, Does::Build) {
            if self.build.open { self.build.closing = true } else { self.open_build(None) }
            self.ui.presses.clear();
            self.covered = true;
        }
        self.covered.then(|| Kept {
            mouse: std::mem::replace(&mut self.ui.mouse, Vec2::splat(-9999.0)),
            press: self.ui.press.take(),
            wheel: std::mem::take(&mut self.ui.wheel),
            presses: std::mem::take(&mut self.ui.presses),
        })
    }

    /// Shows what is in front of the page.
    pub(super) fn show_front(&mut self, engine: &Engine, kept: Kept) {
        (self.ui.mouse, self.ui.press, self.ui.wheel, self.ui.presses) = (kept.mouse, kept.press, kept.wheel, kept.presses);
        self.ui.pointer = Pointer::Default;
        if engine.key_pressed(Key::Escape) && self.asking_key.take().is_none() {
            (self.finder.open, self.menu, self.settings, self.versions, self.build.open) = (false, None, None, None, false);
            self.ui.leave_field();
        }
        self.ui.on_top = true;
        if self.finder.open {
            self.show_finder();
        } else if self.menu.is_some() {
            self.show_menu();
        } else if self.settings.is_some() {
            self.show_settings();
        } else if self.versions.is_some() {
            self.show_versions();
        } else if self.build.open {
            self.show_build();
        }
        self.ui.on_top = false;
        // The page gets nothing of it, also not in the scene.
        self.ui.press = None;
        self.ui.wheel = 0.0;
        self.ui.presses.clear();
    }

    fn show_finder(&mut self) {
        let wide = WIDE.min(self.ui.size.x - 20.0);
        let at = Vec2::new(((self.ui.size.x - wide) * 0.5).round(), TOP + 40.0);
        for press in &self.ui.presses {
            match press.key {
                Some(Key::ArrowDown) => self.finder.chosen += 1,
                Some(Key::ArrowUp) => self.finder.chosen = self.finder.chosen.saturating_sub(1),
                _ => {}
            }
        }
        // The field shows what was found last time, so its letters come first.
        let field = Rect::new(at.x + 7.0, at.y + 7.0, wide - 14.0, 24.0);
        let text = self.finder.text.clone();
        let mut entries = self.entries(&text);
        let count = entries.len().min(LINES);
        self.finder.chosen = self.finder.chosen.min(count.saturating_sub(1));
        let r = Rect::new(at.x, at.y, wide, 38.0 + count.max(1) as f32 * ROW + 6.0);
        self.ui.cover_texts(r);
        self.ui.framed(r, PANEL, LIT);
        let mut go = false;
        if let Some(typed) = self.ui.field("find everything", field, &text, false) {
            go = typed.enter;
            if typed.text != text {
                self.finder.chosen = 0;
            }
            self.finder.text = typed.text;
        }
        if text.is_empty() {
            self.ui.text("Search berries, settings, scripts and commands", field.at.x + 14.0, field.middle().y, SMALL, FAINT, Align::Left);
        }
        let mut pressed = None;
        for (i, entry) in entries.iter().take(LINES).enumerate() {
            let line = Rect::new(at.x + 7.0, at.y + 37.0 + i as f32 * ROW, wide - 14.0, ROW - 1.0);
            if self.ui.over(line) && self.ui.mouse != self.finder_mouse {
                self.finder.chosen = i;
            }
            let on = self.finder.chosen == i;
            if on {
                self.ui.round(line, LEMON_DEEP, ROUND);
            }
            let y = line.middle().y;
            self.ui.sign(entry.sign, line.at.x + 13.0, y, false, if on { LEMON } else { DIM });
            let name = self.ui.fit(&entry.name, SMALL, wide * 0.55);
            self.ui.text(&name, line.at.x + 28.0, y, SMALL, if on { LEMON } else { TEXT }, Align::Left);
            let what = self.ui.fit(&self.desk.keys.tell(&entry.what, true), SMALL, wide * 0.36);
            self.ui.text(&what, line.end().x - 8.0, y, SMALL, FAINT, Align::Right);
            if self.ui.take_pressed(line) {
                pressed = Some(i);
            }
        }
        self.finder_mouse = self.ui.mouse;
        if count == 0 {
            self.ui.text("Nothing found", r.middle().x, at.y + 37.0 + ROW * 0.5, SMALL, DIM, Align::Center);
        }
        // Enter counts for what was shown.
        let act = pressed.or(go.then_some(self.finder.chosen)).filter(|i| *i < count);
        if let Some(i) = act {
            self.finder.open = false;
            self.ui.leave_field();
            self.acts.push(entries.swap_remove(i).act);
        } else if go || self.ui.press.is_some() && !r.has(self.ui.mouse) {
            self.finder.open = false;
            self.ui.leave_field();
        } else if self.ui.focus.is_none() {
            let text = self.finder.text.clone();
            self.ui.enter_field("find everything", &text);
        }
    }

    /// Everything that can be found with these words, the best first.
    fn entries(&self, wanted: &str) -> Vec<Entry> {
        let mut all: Vec<Entry> = Vec::new();
        let mut add = |sign, name: &str, what: &str, words, act: Act| all.push(Entry { sign, name: name.into(), what: what.into(), words, act });
        for kind in self.program().kinds.iter().filter(|k| !k.built_in) {
            let name = kind.name.clone();
            add(Sign::Drop, &kind.name, "Berry", "", Box::new(move |e, _| e.show_kind(name)));
        }
        for piece in &self.pieces {
            let name = piece.name.clone();
            add(Sign::Piece, &piece.name, "Piece", "", Box::new(move |e, _| {
                (e.page, e.brush) = (Page::Scene, None);
                e.show_piece(name);
            }));
        }
        for dialog in &self.program().dialogs {
            let name = dialog.clone();
            add(Sign::Book, dialog, "Dialog", "talk say", Box::new(move |e, _| e.show_dialog(&name)));
        }
        for level in &self.program().levels {
            let name = level.clone();
            add(Sign::Flag, level, "Level", "", Box::new(move |e, _| {
                e.page = Page::Scene;
                e.choose_level(Some(name));
                e.show_game();
            }));
        }
        let kind = self.program().kinds.iter().find(|k| Some(&k.name) == self.about.as_ref()).map(|k| k.name.clone());
        if let Some(berry) = &kind {
            let part = self.outline.iter().map(|p| &p.1).find(|p| p.name.as_ref() == Some(berry) && !p.effect && !p.level);
            for (label, section, words, setting) in BERRY {
                let machine = self.program().kinds.iter().any(|k| k.name == *berry && k.machine);
                let has = setting == "states" && machine || setting.is_empty() && label != "Value" || part.is_some_and(|p| p.setting(setting).is_some());
                let what = if has { format!("Setting of {berry}") } else { format!("Add to {berry}") };
                add(if has { Sign::Settings } else { Sign::Plus }, label, &what, words, Box::new(move |e, _| e.jump_to(section, label, !has)));
            }
            for (_, ready) in ready::all(!self.program().levels.is_empty()) {
                add(ready.sign, ready.name, &format!("Add to {berry}"), ready.help, Box::new(move |e, _| e.jump_to("", ready.name, true)));
            }
        }
        if kind.is_none() {
            // They need a berry, so they say what to do first.
            let first = |name: &'static str| -> Act {
                Box::new(move |e, _| {
                    e.page = Page::Scene;
                    e.message = format!("Click the berry that should get \"{name}\", then search for it again");
                })
            };
            for (_, ready) in ready::all(!self.program().levels.is_empty()) {
                add(ready.sign, ready.name, "Choose a berry first", ready.help, first(ready.name));
            }
            for (label, _, words, _) in BERRY {
                add(Sign::Settings, label, "Choose a berry first", words, first(label));
            }
        }
        for (label, section, words) in GAME {
            add(Sign::Settings, label, "Setting of the project", words, Box::new(move |e, _| {
                e.show_game();
                if matches!(label, "Ahead" | "Offset" | "Free room" | "Fit all" | "Speed") {
                    e.panel_of = None;
                    e.wanted.push("camera");
                }
                e.jump_to(section, label, false);
            }));
        }
        let music = if self.level.is_some() { "Music of this level" } else { "Music at the start" };
        add(Sign::Music, music, "Setting of the project", "sound song", Box::new(move |e, _| {
            e.show_game();
            e.jump_to(music, music, false);
        }));
        for (group, label, help) in panel::effects_part::screen_words() {
            add(Sign::Eye, &format!("{group}: {label}"), "Screen effect", help, Box::new(move |e, _| {
                e.show_game();
                e.open_screen_group(group);
                e.jump_to("Screen effects", if label == group { "Screen effects" } else { label }, false);
            }));
        }
        for (page, sign, name) in [
            (Page::Scene, Sign::Scene, "Scene"),
            (Page::Script, Sign::Code, "Script"),
            (Page::Draw, Sign::Brush, "Draw"),
            (Page::Bones, Sign::Bones, "Animate"),
        ] {
            add(sign, name, "Page", "", Box::new(move |e, g| e.go_to(g, page)));
        }
        for (sign, name, key, words, act) in [
            (Sign::Play, "Play", "F5", "run start test", Box::new(|e: &mut Editor, g: &mut Engine| e.start_playing(g)) as Act),
            (Sign::Pointer, "Choose", "Q", "select tool", Box::new(|e, _| e.take_tool(Tool::Choose))),
            (Sign::Move, "Move", "W", "position tool gizmo", Box::new(|e, _| e.take_tool(Tool::Move))),
            (Sign::Turn, "Turn", "E", "rotate rotation angle tool gizmo", Box::new(|e, _| e.take_tool(Tool::Turn))),
            (Sign::Size, "Scale", "R", "change the size bigger smaller wider stretch tool gizmo", Box::new(|e, _| e.take_tool(Tool::Size))),
            (Sign::Turn, "Pivot", "", "pivot hinge anchor origin center point turn around door", Box::new(|e, _| {
                e.take_tool(Tool::Turn);
                e.jump_to("Transform", "Pivot", false);
            })),
            (Sign::Slant, "Shear", "Y", "slant skew lean tool gizmo", Box::new(|e, _| e.take_tool(Tool::Slant))),
            (Sign::Chain, "Stick to another berry", "", "parent child attach hang follow hold carry", Box::new(|e, _| e.pick_parent())),
            (Sign::Move, "Transform", "", "position place rotation scale shear skew size pivot", Box::new(|e, _| e.jump_to("Transform", "Transform", false))),
            (Sign::Folder, "Put the chosen berries into a group", "Ctrl+G", "folder sort organize berries outliner", Box::new(|e, _| e.group_of_chosen())),
            (Sign::Tiles, "Paint tiles", "T", "map level brush tilemap tiled tmx", Box::new(|e, _| {
                e.page = Page::Scene;
                e.show_painter(true);
            })),
            (Sign::Grid, "Show or hide the grid", "G", "lines viewport axis toggle on off", Box::new(|e, _| {
                e.page = Page::Scene;
                e.toggle_grid();
            })),
            (Sign::Magnet, "Line up", "Shift+G", "snap grid step", Box::new(|e, _| e.next_snap())),
            (Sign::Settings, "Project settings", "Command", "game settings options", Box::new(|e, _| e.open_project())),
            (Sign::Gear, "Settings of the editor", "Ctrl+,", "preferences options", Box::new(|e, _| e.open_settings(Default::default()))),
            (Sign::Undo, "Undo", "Ctrl+Z", "back", Box::new(|e, g| e.undo(g, true))),
            (Sign::Redo, "Do it again", "Ctrl+Y", "redo", Box::new(|e, g| e.undo(g, false))),
            (Sign::Plus, "New berry", "Command", "add object sprite", Box::new(|e, g| e.add_plain_berry(g))),
            (Sign::Camera, "New: two players on one screen", "Command", "split screen splitscreen cameras viewport coop multiplayer local", Box::new(|e, _| e.new_cameras(false))),
            (Sign::Camera, "New: small map", "Command", "minimap camera radar overview", Box::new(|e, _| e.new_cameras(true))),
            (Sign::Plus, "New level", "Command", "add scene", Box::new(|e, _| e.new_level())),
            (Sign::Plus, "New dialog", "Command", "talk say conversation characters story npc choose answers", Box::new(|e, _| e.new_dialog())),
            (Sign::Plus, "New piece", "Command", "add component share", Box::new(|e, g| {
                e.page = Page::Scene;
                e.new_piece(g);
            })),
            (Sign::Sides, "Hide or show the sides", "Tab", "panels full", Box::new(|e, _| e.alone = !e.alone)),
            (Sign::Screen, "Pull out tabs, or keep them in place", "Command", "dock undock float detach tabs panels own window two second screens monitor", Box::new(|e, _| e.switch_pull())),
            (Sign::Undo, "Put all tabs back", "Command", "dock float windows reset", Box::new(|e, _| e.all_back())),
            (Sign::Clock, "Timeline: animate over time", "Command", "animation keys keyframes track record move position rotation scale shear opacity fade color tween easing dopesheet", Box::new(|e, _| e.open_keys())),
            (Sign::Plus, "New animation", "Command", "keyframes timeline track clip add", Box::new(|e, _| {
                e.open_keys();
                e.new_animation();
            })),
            (Sign::Magnet, "Line up the left sides", "Command", "align arrange chosen berries", Box::new(|e, g| e.arrange(g, arrange::Order::Line(0, -1.0)))),
            (Sign::Magnet, "Line up the right sides", "Command", "align arrange chosen berries", Box::new(|e, g| e.arrange(g, arrange::Order::Line(0, 1.0)))),
            (Sign::Magnet, "Line up the tops", "Command", "align arrange chosen berries", Box::new(|e, g| e.arrange(g, arrange::Order::Line(1, 1.0)))),
            (Sign::Magnet, "Line up the bottoms", "Command", "align arrange chosen berries", Box::new(|e, g| e.arrange(g, arrange::Order::Line(1, -1.0)))),
            (Sign::Magnet, "The same room between them, sideways", "Command", "distribute spread space evenly align arrange", Box::new(|e, g| e.arrange(g, arrange::Order::Spread(0)))),
            (Sign::Magnet, "The same room between them, up and down", "Command", "distribute spread space evenly align arrange", Box::new(|e, g| e.arrange(g, arrange::Order::Spread(1)))),
            (Sign::Unlocked, "Unlock all berries", "Command", "lock click choose scene", Box::new(|e, _| e.locked.clear())),
            (Sign::Package, "Build the game", "Ctrl+B", "export finish share friends", Box::new(|e, _| e.open_build(None))),
            (Sign::Package, "Build for Windows (.exe)", "Command", "export finish share friends program make a game file", Box::new(|e, _| e.open_build(Some(Target::Windows)))),
            (Sign::Package, "Build a web page (.html)", "Command", "export browser online link share friends upload itch html5 internet make", Box::new(|e, _| e.open_build(Some(Target::Web)))),
            (Sign::Package, "Build an Android app (.apk)", "Command", "export phone tablet mobile install make", Box::new(|e, _| e.open_build(Some(Target::Android)))),
            (Sign::Package, "Build for Google Play (.aab)", "Command", "export android phone app bundle store upload publish make", Box::new(|e, _| e.open_build(Some(Target::Play)))),
            (Sign::Folder, "Open folder", "Command", "files explorer", Box::new(|e, _| e.open_folder())),
            (Sign::Undo, "Older versions", "Command", "backup history restore recover back lost save", Box::new(|e, _| e.open_versions())),
            (Sign::Import, "Import project", "Command", "zip folder game copy bring in", Box::new(|e, g| {
                e.go_home(g);
                e.home.show_ways();
            })),
            (Sign::Home, "All games", "Command", "home projects close", Box::new(|e, g| e.go_home(g))),
        ] {
            add(sign, name, key, words, act);
        }
        for (name, tab, words) in settings::ALL {
            add(Sign::Gear, name, "Setting of the editor", words, Box::new(move |e, _| {
                e.open_settings(tab);
                e.ui.light_up(name);
            }));
        }
        for file in &self.media {
            add(Sign::File, file, "File", "", Box::new(|e, _| {
                (e.page, e.alone, e.mistake_seen, e.desk.tab) = (Page::Scene, false, true, Some(drawer::Tab::Files));
            }));
        }
        if wanted.trim().is_empty() {
            // Before anything is written: what is needed most.
            all.retain(|e| matches!(e.what.as_str(), "Berry" | "Page" | "F5"));
            return all;
        }
        let mut found: Vec<(usize, Entry)> = all.into_iter().filter_map(|e| Some((rank(&e.name, e.words, wanted)?, e))).collect();
        found.sort_by_key(|f| f.0);
        let mut found: Vec<Entry> = found.into_iter().map(|f| f.1).collect();
        // Lines of the scripts at the end.
        if wanted.trim().len() > 1 {
            found.truncate(LINES);
            let lines = self.book.texts.iter().flat_map(|(path, text)| text.lines().enumerate().map(move |(i, l)| (path, i, l)));
            for (path, i, line) in lines.filter(|l| fits(l.2, wanted)).take(LINES) {
                let (to, what) = (path.clone(), format!("{}, line {}", self.name_of(path), i + 1));
                found.push(Entry { sign: Sign::Code, name: line.trim().into(), what, words: "", act: Box::new(move |e, _| e.open_script(to, i)) });
            }
        }
        found
    }

    fn show_kind(&mut self, name: String) {
        self.show_game();
        self.close_rig();
        (self.page, self.about) = (Page::Scene, Some(name));
        self.alone = false;
    }

    fn take_tool(&mut self, tool: Tool) {
        self.page = Page::Scene;
        self.choose_tool_of_scene(tool);
    }

    pub(super) fn add_plain_berry(&mut self, engine: &mut Engine) {
        self.add_berry(engine, "Berry", "  picture ball\n  color 120 200 255\n  size 40\n");
    }

    /// Shows everything about the game on the right side, wherever one is.
    pub(super) fn open_project(&mut self) {
        self.show_game();
        self.close_rig();
        (self.page, self.alone) = (Page::Scene, false);
        self.ui.light_up("Project settings");
    }

    /// Shows a setting on the right side and lights it up. `adds` is for something that the berry
    /// does not have yet.
    fn jump_to(&mut self, section: &str, label: &str, adds: bool) {
        self.close_rig();
        (self.page, self.alone, self.brush) = (Page::Scene, false, None);
        self.painter.on = false;
        // Otherwise the right side starts from the beginning.
        self.panel_of = self.about.clone();
        (self.adding, self.asking) = (adds, None);
        if !section.is_empty() {
            self.desk.folds.insert(section.into(), true);
        }
        self.ui.light_up(label);
    }

    // ---- the right mouse button

    /// Opens the menu, if the right button was clicked and not dragged.
    pub(super) fn right_click(&mut self, engine: &Engine, about: impl FnOnce(&mut Self) -> Option<About>) {
        let s = self.ui.scale;
        if let Some(p) = engine.mouse_pressed(Mouse::Right) {
            self.right_from = p / s;
        }
        if let Some(p) = engine.mouse_released(Mouse::Right)
            && self.right_from.distance(p / s) < 4.0
            && !self.covered
        {
            let at = p / s;
            if let Some(about) = about(self) {
                self.ui.leave_field();
                self.menu = Some(Menu { at, about });
            }
        }
    }

    fn show_menu(&mut self) {
        let Some(menu) = &self.menu else { return };
        let (at, about) = (menu.at, menu.about.clone());
        // None is a line between two parts.
        let mut all: Vec<Option<(Sign, std::borrow::Cow<str>, &str, Act)>> = Vec::new();
        let kind = match &about {
            About::Placed => self.selected.last().map(|i| self.program().kinds[self.shown[*i].kind].name.clone()),
            About::Kind(name) => Some(name.clone()),
            About::Group(_) | About::Place(_) => None,
        };
        let many = self.many().to_vec();
        if let About::Kind(name) = &about && many.contains(name) {
            let (hidden, locked) = (many.iter().all(|k| self.hidden.contains(k)), many.iter().all(|k| self.locked.contains(k)));
            let n = || many.clone();
            let (a, b, c, d, l) = (n(), n(), n(), n(), n());
            all.push(Some((Sign::Folder, "Group them".into(), "Ctrl+G", Box::new(move |e, _| e.new_group(a)))));
            for group in self.group_names().into_iter().filter(|g| many.iter().any(|k| self.group_name(k).as_ref() != Some(g))).take(8) {
                let kinds = n();
                all.push(Some((Sign::Drop, format!("Put into {group}").into(), "", Box::new(move |e, _| e.put_into(kinds, Some(group))))));
            }
            if many.iter().any(|k| self.group_name(k).is_some()) {
                all.push(Some((Sign::Cross, "Out of their group".into(), "", Box::new(move |e, _| e.put_into(b, None)))));
            }
            all.push(None);
            all.push(Some((if hidden { Sign::Eye } else { Sign::Hidden }, if hidden { "Show them" } else { "Hide them here" }.into(), "", Box::new(move |e, _| e.hide_all(&c, !hidden)))));
            all.push(Some((if locked { Sign::Unlocked } else { Sign::Locked }, if locked { "Unlock them" } else { "Lock them" }.into(), "", Box::new(move |e, _| e.lock_all(&l, !locked)))));
            all.push(None);
            all.push(Some((Sign::Trash, "Delete these kinds".into(), "", Box::new(move |e, g| e.delete_kinds(g, &d)))));
        } else if let Some(name) = kind {
            let hidden = self.hidden.contains(&name);
            let n = || name.clone();
            let (a, b, c, d, h, l) = (n(), n(), n(), n(), n(), n());
            let locked = self.locked.contains(&name);
            all.push(Some((Sign::Code, "Open its script".into(), "", Box::new(move |e, _| e.open_part(&a)))));
            if self.can_be_drawn(&name) {
                all.push(Some((Sign::Brush, "Draw its picture".into(), "", Box::new(move |e, _| e.open_drawing(b)))));
            }
            all.push(None);
            all.push(Some((Sign::Front, "Bring to front".into(), "", Box::new(move |e, _| e.to_front(&c, true)))));
            all.push(Some((Sign::Down, "Send to back".into(), "", Box::new(move |e, _| e.to_front(&d, false)))));
            all.push(Some((if hidden { Sign::Eye } else { Sign::Hidden }, if hidden { "Show it" } else { "Hide it here" }.into(), "", Box::new(move |e, _| e.hide(h)))));
            all.push(Some((if locked { Sign::Unlocked } else { Sign::Locked }, if locked { "Unlock it" } else { "Lock it" }.into(), "", Box::new(move |e, _| e.lock(l)))));
            if let About::Placed = about {
                all.push(Some((Sign::Search, "Look at it".into(), "F", Box::new(|e, _| e.look_at_chosen()))));
            }
            all.push(None);
            if let About::Placed = about {
                all.push(Some((Sign::Chain, "Stick to...".into(), "", Box::new(|e, _| {
                    e.picking = false;
                    e.pick_parent();
                }))));
                if self.selected.iter().any(|i| self.shown[*i].parent.is_some()) {
                    all.push(Some((Sign::Cross, "Let it go".into(), "", Box::new(|e, g| e.stick_chosen(g, None)))));
                }
                all.push(Some((Sign::Copy, "Make a second one".into(), "Ctrl+D", Box::new(|e, g| e.copy_selected(g)))));
                all.push(Some((Sign::Copy, "Copy".into(), "Ctrl+C", Box::new(|e, _| { e.keep_chosen(); }))));
                all.push(Some((Sign::Trash, "Remove".into(), "Del", Box::new(|e, g| e.remove_selected(g)))));
            } else {
                let mine = self.group_name(&name);
                let (c, d, a, b) = (n(), n(), n(), n());
                all.push(Some((Sign::Folder, "New group with it".into(), "", Box::new(move |e, _| e.new_group(vec![a])))));
                for group in self.group_names().into_iter().filter(|g| Some(g) != mine.as_ref()).take(8) {
                    let kind = n();
                    all.push(Some((Sign::Drop, format!("Put into {group}").into(), "", Box::new(move |e, _| e.put_into(vec![kind], Some(group))))));
                }
                if mine.is_some() {
                    all.push(Some((Sign::Cross, "Out of its group".into(), "", Box::new(move |e, _| e.put_into(vec![b], None)))));
                }
                all.push(None);
                all.push(Some((Sign::Copy, "Copy this kind".into(), "", Box::new(move |e, g| e.copy_kind(g, &c)))));
                all.push(Some((Sign::Trash, "Delete this kind".into(), "", Box::new(move |e, g| e.delete_kind(g, &d, false)))));
            }
        } else if let About::Group(name) = about {
            let kinds = self.kinds_in(&name);
            let hidden = kinds.iter().all(|k| self.hidden.contains(k));
            let (a, b, c) = (name.clone(), kinds.clone(), kinds);
            all.push(Some((Sign::Brush, "Rename".into(), "", Box::new(move |e, _| e.name_group(a)))));
            all.push(Some((if hidden { Sign::Eye } else { Sign::Hidden }, if hidden { "Show all of it" } else { "Hide all of it here" }.into(), "", Box::new(move |e, _| e.hide_all(&b, !hidden)))));
            all.push(None);
            all.push(Some((Sign::Cross, "Remove the group only".into(), "", Box::new(move |e, _| {
                e.change("", format!("The group {name} is gone. Its berries are still there"), move |d| d.group(&c, None));
            }))));
        } else if let About::Place(p) = about {
            all.push(Some((Sign::Plus, "New berry here".into(), "", Box::new(move |e, g| {
                e.add_plain_berry(g);
                if let Some(name) = e.brush.take() {
                    e.place_new(g, &name, p.round());
                }
            }))));
            if let Some(name) = self.about.clone().filter(|n| self.program().kinds.iter().any(|k| k.name == *n)) {
                all.push(Some((Sign::Drop, "Place the chosen one here".into(), "", Box::new(move |e, g| e.place_new(g, &name, p.round())))));
            }
            all.push(None);
            all.push(Some((Sign::Drop, "Paste here".into(), "Ctrl+V", Box::new(move |e, g| e.put_kept(g, p)))));
            all.push(Some((Sign::Area, "Choose all".into(), "Ctrl+A", Box::new(|e, _| e.choose_all()))));
            if !self.hidden.is_empty() {
                all.push(Some((Sign::Eye, "Show all hidden".into(), "", Box::new(|e, _| e.hidden.clear()))));
            }
            all.push(Some((Sign::Scene, "See everything".into(), "Home", Box::new(|e, _| e.see_everything()))));
            all.push(Some((Sign::Settings, "Project settings".into(), "", Box::new(|e, _| e.show_game()))));
        }
        const HIGH: f32 = 21.0;
        const GAP: f32 = 7.0;
        let high = all.iter().map(|a| if a.is_some() { HIGH } else { GAP }).sum::<f32>() + 8.0;
        let size = Vec2::new(190.0, high);
        let at = self.ui.fits_at(at, size);
        let r = Rect { at, size };
        // It can be in the window of a tab.
        self.ui.home = self.ui.other_at(at);
        self.ui.cover_texts(r);
        self.ui.framed(r, PANEL, LIT);
        let mut y = at.y + 4.0;
        for entry in all {
            let Some((sign, name, key, act)) = entry else {
                self.ui.rect(Rect::new(at.x + 8.0, y + GAP * 0.5 - 0.5, size.x - 16.0, 1.0), LINE);
                y += GAP;
                continue;
            };
            let line = Rect::new(at.x + 4.0, y, size.x - 8.0, HIGH);
            y += HIGH;
            let over = self.ui.over(line);
            if over {
                self.ui.round(line, LIT, ROUND);
            }
            self.ui.sign(sign, line.at.x + 13.0, line.middle().y, false, if over { TEXT } else { DIM });
            let name = self.ui.fit(&name, SMALL, line.size.x - 40.0);
            self.ui.text(&name, line.at.x + 28.0, line.middle().y, SMALL, TEXT, Align::Left);
            self.ui.text(&self.desk.keys.tell(key, true), line.end().x - 8.0, line.middle().y, SMALL, FAINT, Align::Right);
            if self.ui.take_pressed(line) {
                self.acts.push(act);
                self.menu = None;
            }
        }
        self.ui.home = None;
        if self.ui.press.is_some() && !r.has(self.ui.mouse) {
            self.menu = None;
        }
    }

    /// The script, where this berry begins.
    fn open_part(&mut self, name: &str) {
        let part = self.outline.iter().find(|p| p.1.name.as_deref() == Some(name) && !p.1.effect && !p.1.level);
        if let Some((path, line)) = part.map(|p| (p.0.clone(), p.1.lines[0])) {
            self.open_script(path, line);
        }
    }

    /// Puts all berries of this kind in front of all others, or behind them.
    fn to_front(&mut self, name: &str, front: bool) {
        let kinds = &self.program().kinds;
        let Some(mine) = kinds.iter().find(|k| k.name == name) else { return };
        // What stays on the screen is a world of its own.
        let others = kinds.iter().filter(|k| k.name != name && k.fixed == mine.fixed).map(|k| k.layer);
        let edge = if front { others.reduce(f32::max) } else { others.reduce(f32::min) };
        let Some(edge) = edge else { return };
        if if front { mine.layer > edge } else { mine.layer < edge } {
            self.message = format!("{name} is already {}", if front { "in front of all others" } else { "behind all others" });
            return;
        }
        let to = number_text(if front { edge.floor() + 1.0 } else { edge.ceil() - 1.0 });
        let berry = name.to_string();
        let message = format!("Every {name} is {} now: layer {to}", if front { "in front" } else { "behind the others" });
        self.change("", message, move |d| d.put(Some(&berry), "layer", Some(&to)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_answer_comes_first() {
        assert_eq!(rank("Coin", "", "coin"), Some(0));
        assert_eq!(rank("Coins", "", " Coin "), Some(1));
        assert_eq!(rank("Big Coin", "", "coin"), Some(2));
        assert_eq!(rank("Unicoin", "", "coin"), Some(3));
        assert_eq!(rank("Physics", "falls gravity", "grav"), Some(4));
        assert_eq!(rank("Physics", "falls gravity", "coin"), None);
    }

    #[test]
    fn the_names_of_parts_are_right() {
        // A search for a part that is called differently would open nothing.
        let code = [include_str!("panel.rs"), include_str!("effects_part.rs"), include_str!("screen_part.rs"), include_str!("pieces.rs")].concat();
        for part in GAME.iter().map(|g| g.1).chain(BERRY.iter().map(|b| b.1)).filter(|p| !p.is_empty()) {
            assert!(code.contains(&format!("\"{part}\"")), "{part}");
        }
        for name in GAME.iter().map(|g| g.0).chain(BERRY.iter().map(|b| b.0)) {
            assert!(code.contains(&format!("\"{name}\"")), "{name}");
        }
    }
}
