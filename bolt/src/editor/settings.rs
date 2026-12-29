//! The settings of the editor itself. They are the same for every game, and are kept in the
//! `editor.txt` of [`desk::Desk`]. What belongs to one game is in its project settings.

use super::desk::Desk;
use super::shortcuts::ALL_KEYS;
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tab {
    #[default]
    General,
    Scene,
    Script,
    Keys,
    About,
}

const TABS: [(Tab, Sign, &str); 5] = [
    (Tab::General, Sign::Gear, "General"),
    (Tab::Scene, Sign::Scene, "Scene"),
    (Tab::Script, Sign::Code, "Script"),
    (Tab::Keys, Sign::Keys, "Keys"),
    (Tab::About, Sign::Book, "About"),
];

/// How big everything in the editor can be, in percent of what Windows wants.
pub const SIZES: [u32; 6] = [80, 90, 100, 110, 125, 150];
/// How big the letters of the scripts can be.
pub const LETTERS: [u32; 6] = [10, 11, 12, 14, 16, 18];
/// Steps that berries can line up with. 0 is none.
pub const SNAPS: [u32; 6] = [0, 5, 10, 20, 50, 100];

/// All settings, and more words that find them.
pub const ALL: [(&str, Tab, &str); 11] = [
    ("Size of the editor", Tab::General, "ui scale zoom bigger smaller font interface preferences"),
    ("When it starts", Tab::General, "open last project start page home"),
    ("Games folder", Tab::General, "where projects are kept path location"),
    ("Sides and parts", Tab::General, "reset layout panels windows"),
    ("Pull out tabs", Tab::General, "dock undock float detach panels own window two second screens monitor"),
    ("Grid", Tab::Scene, "lines hide show viewport"),
    ("Line up", Tab::Scene, "snap grid step magnet"),
    ("Rulers", Tab::Scene, "hide show viewport"),
    ("Letters", Tab::Script, "code font size text bigger"),
    ("Crash reports", Tab::About, "error log stopped problem report bug"),
    ("All keys", Tab::Keys, "shortcuts hotkeys keyboard help change own keybindings rebind"),
];

/// Keys that are always the same.
const KEYS: [(&str, &[(&str, &str)]); 5] = [
    ("Always the same", &[
        ("Esc", "Back"),
        ("Del", "Remove"),
        ("Home", "See everything"),
        ("Arrow keys", "Move by 1, with Shift by 10"),
        ("Wheel", "Closer or farther away"),
        ("Right drag", "Look around"),
        ("Ctrl+Shift+Z", "Also do it again"),
    ]),
    ("Script", &[
        ("Ctrl+Space", "What can stand here"),
        ("Tab", "Write the chosen word"),
    ]),
    ("While you play", &[
        ("F3", "Speed, what takes the time, and all values live"),
        ("F6", "Stop the time, and go back"),
        ("F7", "One picture further"),
    ]),
    ("Tiles", &[
        ("B  E  R  F  P", "Brush, eraser, rectangle, fill, pick"),
        ("Shift", "Erases"),
    ]),
    ("Picture", &[
        ("Ctrl+C   Ctrl+V", "Copy, put in"),
        ("Space", "Play the clip"),
    ]),
];

/// Something that should be looked at, but is no mistake.
pub const WARN: Color = [236, 164, 92, 255];
const WIDE: f32 = 580.0;
const HIGH: f32 = 372.0;
const LEFT: f32 = 128.0;
/// How wide what can be changed is.
const RIGHT: f32 = 214.0;

impl Editor {
    pub(super) fn open_settings(&mut self, tab: Tab) {
        self.ui.leave_field();
        self.menu = None;
        self.finder.open = false;
        self.settings = Some(tab);
    }

    /// Makes everything as big as Windows and the settings want it.
    pub(super) fn fit_size(&mut self, engine: &mut Engine) {
        self.ui.bigger = self.desk.size as f32 / 100.0;
        self.ui.code_size = self.desk.letters as f32;
        let new = engine.scale() * self.ui.bigger;
        if std::mem::replace(&mut self.ui.scale, new) != new {
            repaint(engine, self.boxes, new);
        }
    }

    /// One setting: what it is, and what it does. The answer is the place for changing it.
    fn setting(&mut self, r: Rect, y: &mut f32, name: &str, help: &str) -> Rect {
        let line = Rect::new(r.at.x, *y, r.size.x, 40.0);
        *y += 44.0;
        if self.ui.flashes(name, line) {
            self.ui.round(line.shrink(-4.0), LEMON_DEEP, ROUND);
        }
        self.ui.text(name, line.at.x, line.at.y + 13.0, SMALL, TEXT, Align::Left);
        let help = self.ui.fit(help, TINY, r.size.x - RIGHT - 10.0);
        self.ui.text(&help, line.at.x, line.at.y + 28.0, TINY, FAINT, Align::Left);
        Rect::new(line.end().x - RIGHT, line.at.y + 9.0, RIGHT, 22.0)
    }

    /// All keys. A click on one, and then the next press is the new one.
    fn keys_settings(&mut self, r: Rect) {
        if let Some(what) = self.asking_key {
            for press in std::mem::take(&mut self.ui.presses) {
                match Shortcuts::choose(what, &press, self.ui.held) {
                    Some(Ok(key)) => {
                        self.desk.keys.set(what, Some(key));
                        (self.asking_key, self.no_key) = (None, String::new());
                    }
                    Some(Err(why)) => self.no_key = why,
                    None => continue,
                }
                break;
            }
        }
        // The line at the top stays.
        let top = Rect::new(r.at.x, r.at.y, r.size.x, 22.0);
        let doubles = ALL_KEYS.iter().filter(|k| self.desk.keys.same(k.0).is_some()).count();
        let (words, color) = match self.asking_key {
            _ if !self.no_key.is_empty() => (self.no_key.clone(), WARN),
            Some(_) => ("Press the new key now. Esc leaves it as it was".into(), LEMON),
            None if doubles > 0 => (format!("{doubles} have the same key as another one"), WARN),
            None => ("Click a key to choose another one".into(), DIM),
        };
        let room = if self.desk.keys.any_own() { 96.0 } else { 0.0 };
        let words = self.ui.fit(&words, SMALL, r.size.x - room);
        self.ui.text(&words, top.at.x, top.middle().y, SMALL, color, Align::Left);
        if room > 0.0 && self.ui.button(Rect::new(r.end().x - 90.0, top.at.y, 90.0, 20.0), "All as usual", Style::Plain) {
            self.desk.keys.all_usual();
            (self.asking_key, self.no_key) = (None, String::new());
        }
        let r = Rect::new(r.at.x, r.at.y + 28.0, r.size.x, r.size.y - 28.0);
        let mine = ALL_KEYS.len() as f32 * 23.0 + 60.0;
        let high = mine + KEYS.iter().map(|k| 30.0 + k.1.len() as f32 * 18.0).sum::<f32>();
        let mut y = r.at.y - self.ui.scroll("all keys", r, high);
        self.ui.only_in(r);
        let inside = r.has(self.ui.mouse);
        for everywhere in [true, false] {
            self.ui.strong(if everywhere { "Everywhere" } else { "Scene" }, r.at.x, y + 9.0, SMALL, LEMON, Align::Left);
            y += 20.0;
            for (what, _, _, name, _) in ALL_KEYS.into_iter().filter(|k| k.4 == everywhere) {
                self.ui.text(name, r.at.x, y + 10.0, SMALL, TEXT, Align::Left);
                let key = Rect::new(r.end().x - 104.0, y, 92.0, 20.0);
                let asks = self.asking_key == Some(what);
                let word = if asks { "Press a key".into() } else { self.desk.keys.word(what).to_string() };
                if let Some(other) = self.desk.keys.same(what) {
                    let other = self.ui.fit(&format!("Also: {other}"), TINY, 150.0);
                    self.ui.text(&other, key.at.x - 8.0, y + 10.0, TINY, WARN, Align::Right);
                } else if self.desk.keys.is_own(what) && !asks {
                    let back = Rect::new(key.at.x - 24.0, y, 20.0, 20.0);
                    if self.ui.sign_button(back, Some(Sign::Undo), "", Style::Ghost) && inside {
                        self.desk.keys.set(what, None);
                    }
                }
                if self.ui.button(key, &word, if asks { Style::On } else { Style::Plain }) && inside {
                    self.asking_key = (!asks).then_some(what);
                    self.no_key.clear();
                }
                y += 23.0;
            }
            y += 10.0;
        }
        for (part, keys) in KEYS {
            self.ui.strong(part, r.at.x, y + 9.0, SMALL, LEMON, Align::Left);
            y += 20.0;
            for (key, what) in keys {
                self.ui.text(what, r.at.x, y + 9.0, SMALL, TEXT, Align::Left);
                self.ui.text(key, r.end().x - 12.0, y + 9.0, SMALL, DIM, Align::Right);
                y += 18.0;
            }
            y += 10.0;
        }
        self.ui.free();
    }

    /// One out of a few numbers.
    fn number_choice(&mut self, r: Rect, all: &[u32], now: u32, word: impl Fn(u32) -> String) -> Option<u32> {
        let words: Vec<String> = all.iter().map(|n| word(*n)).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        self.ui.choices(r, &words, all.iter().position(|n| *n == now), |_| {}).map(|i| all[i])
    }

    /// The window with all settings, in front of the page.
    pub(super) fn show_settings(&mut self) {
        let Some(tab) = self.settings else { return };
        let size = self.ui.size;
        let (wide, high) = (WIDE.min(size.x - 16.0), HIGH.min(size.y - 16.0));
        let all = Rect::new(((size.x - wide) * 0.5).round(), ((size.y - high) * 0.42).round(), wide, high);
        self.ui.darken_texts();
        self.ui.cover_texts(all);
        self.ui.rect(Rect { at: Vec2::ZERO, size }, [10, 11, 10, 190]);
        self.ui.framed(all, PANEL, LIT);
        let left = Rect::new(all.at.x + 1.0, all.at.y + 1.0, LEFT, high - 2.0);
        self.ui.round(left, DEEP, ROUND);
        self.ui.strong("Settings", left.at.x + 14.0, left.at.y + 19.0, 13.0, TEXT, Align::Left);
        for (i, (which, sign, name)) in TABS.into_iter().enumerate() {
            let r = Rect::new(left.at.x + 6.0, left.at.y + 36.0 + i as f32 * 25.0, LEFT - 12.0, 22.0);
            if self.ui.row(r, Some(sign), name, tab == which) {
                (self.asking_key, self.no_key) = (None, String::new());
                self.settings = Some(which);
            }
        }
        let end = left.end().y;
        if self.page == Page::Home {
            self.ui.lines("They count for every game.", left.at.x + 14.0, end - 34.0, TINY, LEFT - 24.0, FAINT);
        } else {
            self.ui.lines("They count for every game. For this one:", left.at.x + 14.0, end - 62.0, TINY, LEFT - 24.0, FAINT);
            if self.ui.row(Rect::new(left.at.x + 6.0, end - 30.0, LEFT - 12.0, 22.0), Some(Sign::Settings), "Project settings", false) {
                self.settings = None;
                self.open_project();
                return;
            }
        }
        let r = Rect::new(left.end().x + 20.0, all.at.y + 34.0, all.end().x - left.end().x - 36.0, high - 46.0);
        let name = TABS.iter().find(|t| t.0 == tab).map_or("", |t| t.2);
        self.ui.strong(name, r.at.x, all.at.y + 20.0, 13.0, TEXT, Align::Left);
        let before = self.desk.text();
        let mut y = r.at.y + 2.0;
        match tab {
            Tab::General => self.general_settings(r, &mut y),
            Tab::Scene => {
                let on = self.desk.lines;
                let place = self.setting(r, &mut y, "Grid", "The thin lines (G). The two axes always stay");
                if self.ui.switch(Rect::new(place.end().x - 20.0, place.at.y, 20.0, 22.0), None, "", on) {
                    self.desk.lines = !on;
                }
                let place = self.setting(r, &mut y, "Line up", "Berries move in steps of this (Shift+G)");
                if let Some(new) = self.number_choice(place, &SNAPS, self.desk.snap, |n| if n == 0 { "Off".into() } else { n.to_string() }) {
                    self.desk.snap = new;
                }
                let on = self.desk.rulers;
                let place = self.setting(r, &mut y, "Rulers", "The numbers at the edges of the scene");
                if self.ui.switch(Rect::new(place.end().x - 20.0, place.at.y, 20.0, 22.0), None, "", on) {
                    self.desk.rulers = !on;
                }
            }
            Tab::Script => {
                let place = self.setting(r, &mut y, "Letters", "How big the scripts are written");
                if let Some(new) = self.number_choice(place, &LETTERS, self.desk.letters, |n| n.to_string()) {
                    self.desk.letters = new;
                }
                let line = self.desk.letters as f32;
                let bed = Rect::new(r.at.x, y + 4.0, r.size.x, line * 1.4 * 3.0 + 16.0);
                self.ui.round(bed, DEEP, ROUND);
                for (i, (word, rest)) in [("berry", " Coin"), ("  every", " frame"), ("    turn", " by 90")].into_iter().enumerate() {
                    let y = bed.at.y + 8.0 + (i as f32 + 0.5) * line * 1.4;
                    self.ui.code(word, bed.at.x + 12.0, y, line, LEMON);
                    let x = bed.at.x + 12.0 + word.len() as f32 * self.ui.step(line);
                    self.ui.code(rest, x, y, line, TEXT);
                }
            }
            Tab::Keys => self.keys_settings(r),
            Tab::About => {
                let first = self.ui.width("Bolt", 17.0) * 1.07;
                self.ui.strong("Bolt", r.at.x, y + 12.0, 17.0, LEMON, Align::Left);
                self.ui.strong("berry", r.at.x + first, y + 12.0, 17.0, TEXT, Align::Left);
                self.ui.text(concat!("Version ", env!("CARGO_PKG_VERSION")), r.at.x, y + 36.0, SMALL, DIM, Align::Left);
                y += 56.0;
                for (i, (sign, name)) in [(Sign::Book, "User guide"), (Sign::World, "GitHub page"), (Sign::File, "Licences"), (Sign::Folder, "Folder with these settings"), (Sign::Folder, "Crash reports")].into_iter().enumerate() {
                    if !self.ui.sign_button(Rect::new(r.at.x, y + i as f32 * 27.0, 190.0, 23.0), Some(sign), name, Style::Plain) {
                        continue;
                    }
                    match i {
                        0 => home::show_page("https://divyash93.github.io/Boltberry/guide.html"),
                        1 => home::show_page("https://github.com/Divyash93/Boltberry"),
                        4 => match crate::crash::folder().filter(|f| f.is_dir()) {
                            Some(folder) => show_folder(&folder),
                            None => (self.settings, self.message) = (None, "The editor never stopped by itself. There are no reports".into()),
                        },
                        2 => drop(pack::show_licences().map_err(|e| self.message = e)),
                        _ => {
                            self.desk.save();
                            home::own_folder().iter().for_each(|f| show_folder(f));
                        }
                    }
                }
            }
        }
        if self.desk.text() != before {
            self.desk.save();
        }
        let cross = Rect::new(all.end().x - 28.0, all.at.y + 8.0, 20.0, 20.0);
        let away = self.ui.press.is_some() && !all.has(self.ui.mouse) && !self.home.is_choosing();
        if self.ui.sign_button(cross, Some(Sign::Cross), "", Style::Ghost) || away {
            self.settings = None;
        }
    }

    fn general_settings(&mut self, r: Rect, y: &mut f32) {
        let place = self.setting(r, y, "Size of the editor", "Letters, buttons and signs");
        if let Some(new) = self.number_choice(place, &SIZES, self.desk.size, |n| n.to_string()) {
            self.desk.size = new;
        }
        let place = self.setting(r, y, "When it starts", "What you see first");
        if let Some(i) = self.ui.choices(place, &["Home page", "Last game"], Some(self.desk.last as usize), |_| {}) {
            self.desk.last = i == 1;
        }
        let folder = self.base.canonicalize().unwrap_or(self.base.clone());
        let folder = folder.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        // The end of a path says more than its beginning.
        let mut short = folder.clone();
        while self.ui.width(&short, TINY) > r.size.x - RIGHT - 22.0 && !short.is_empty() {
            short.remove(0);
        }
        let shown = if short == folder { folder } else { format!("...{short}") };
        let place = self.setting(r, y, "Games folder", &shown);
        let own = self.desk.games.is_some();
        if self.ui.sign_button(place.column(0, 2), Some(Sign::Folder), "Change", Style::Plain) {
            self.home.choose_games(&self.base);
        }
        if self.ui.sign_button(place.column(1, 2), Some(Sign::Undo), "As usual", if own { Style::Plain } else { Style::Ghost }) && own {
            self.desk.games = None;
            self.move_base(usual_games());
        }
        let place = self.setting(r, y, "Sides and parts", "How wide they are, and what is folded");
        if self.ui.sign_button(place.column(1, 2), Some(Sign::Undo), "Put back", Style::Plain) {
            let usual = Desk::default();
            (self.desk.side, self.desk.wide, self.desk.low) = (usual.side, usual.wide, usual.low);
            (self.desk.tab, self.desk.folds) = (usual.tab, usual.folds);
            self.all_back();
            self.alone = false;
            self.ui.light_up("Sides and parts");
        }
        let place = self.setting(r, y, "Pull out tabs", "Drag a tab out into its own window");
        if self.ui.switch(Rect::new(place.end().x - 20.0, place.at.y, 20.0, 22.0), None, "", self.desk.pull) {
            self.switch_pull();
        }
        *y += 8.0;
        if self.ui.sign_button(Rect::new(r.end().x - 160.0, *y, 160.0, 22.0), Some(Sign::Undo), "All settings as usual", Style::Ghost) {
            self.desk = Desk::default();
            self.move_base(usual_games());
        }
    }

    /// Another folder for games. The games in the old one stay there.
    pub(super) fn move_base(&mut self, to: PathBuf) {
        self.base = to;
        if self.page == Page::Home {
            self.home.find(&self.base);
        }
    }
}
