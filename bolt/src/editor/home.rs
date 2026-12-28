//! The home page: new games, recent projects, and files that games use.

use super::starters::STARTERS;
use super::*;
use crate::tiled::Tiled;
use std::io::Read;
use std::path::Component;
use std::sync::mpsc::{Receiver, channel};

const MENU: f32 = 176.0;
/// How many projects are remembered.
const MOST: usize = 40;

pub use crate::files::is_script;

/// Folders with scripts in them, and games in a single file.
pub fn find_games(base: &Path) -> Vec<PathBuf> {
    let inside = |p: &Path| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    let is_game = |p: &PathBuf| if p.is_dir() { inside(p).iter().any(|f| is_script(f)) } else { is_script(p) };
    let mut found: Vec<PathBuf> = inside(base).into_iter().filter(is_game).collect();
    found.sort();
    found
}

/// Where the editor keeps what belongs to no game.
pub fn own_folder() -> Option<PathBuf> {
    match std::env::var_os("APPDATA") {
        Some(data) => Some(PathBuf::from(data).join("Boltberry")),
        None => Some(PathBuf::from(std::env::var_os("HOME")?).join(".boltberry")),
    }
}

/// The file with all projects that were opened, the newest first.
fn recent_file() -> Option<PathBuf> {
    Some(own_folder()?.join("recent.txt"))
}

fn recent() -> Vec<PathBuf> {
    let text = recent_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    text.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()
}

/// The game that was opened last, if it is still there.
pub fn last_game() -> Option<PathBuf> {
    recent().into_iter().next().filter(|p| p.exists())
}

fn write_recent(all: &[PathBuf]) {
    let Some(file) = recent_file() else { return };
    let text: String = all.iter().take(MOST).map(|p| format!("{}\n", p.display())).collect();
    // Only a list for the home page. Without it, everything else still works.
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, text);
}

fn whole(place: &Path) -> PathBuf {
    std::path::absolute(place).unwrap_or(place.into())
}

/// Puts a project at the top of the list.
pub fn remember(place: &Path) {
    let place = whole(place);
    let mut all = recent();
    all.retain(|p| *p != place);
    all.insert(0, place);
    write_recent(&all);
}

fn forget(place: &Path) {
    let mut all = recent();
    all.retain(|p| p != place);
    write_recent(&all);
}

/// One game on the home page.
#[derive(Clone)]
struct Project {
    place: PathBuf,
    name: String,
    /// When a script was changed last.
    changed: Option<SystemTime>,
    /// It is not in the usual folder, so it can be taken off the list.
    elsewhere: bool,
}

/// The small picture of a game, and how old it is.
struct Cover {
    time: Option<SystemTime>,
    icon: Option<Icon>,
}

type Painted = (PathBuf, Option<SystemTime>, Option<Picture>);

/// What happens with the folder or file that is chosen in a window.
#[derive(Clone, Copy)]
enum Chosen {
    Open,
    Import,
    /// It is where games are kept from now on.
    Games,
}

#[derive(Default)]
pub struct Home {
    projects: Vec<Project>,
    covers: HashMap<PathBuf, Cover>,
    painting: Option<Receiver<Painted>>,
    /// The window for choosing a folder is open.
    choosing: Option<(Receiver<Option<PathBuf>>, Chosen)>,
    /// The two ways to import are shown.
    ways: bool,
    importing: Option<import::Importing>,
    search: String,
    starter: usize,
}

impl Home {
    pub fn find(&mut self, base: &Path) {
        let own: Vec<PathBuf> = find_games(base).iter().map(|p| whole(p)).collect();
        let mut all: Vec<(PathBuf, bool)> = own.iter().map(|p| (p.clone(), false)).collect();
        all.extend(recent().into_iter().filter(|p| p.exists() && !own.contains(p)).map(|p| (p, true)));
        let project = |(place, elsewhere): (PathBuf, bool)| Project {
            name: place.file_stem().map_or(String::new(), |n| n.to_string_lossy().to_string()),
            changed: Files::stamp(&place, &[]).into_iter().filter_map(|s| s.1).max(),
            place,
            elsewhere,
        };
        self.projects = all.into_iter().map(project).collect();
        self.projects.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.name.cmp(&b.name)));

        // Covers are painted on the side. Games that did not change keep theirs.
        let old = |p: &&Project| self.covers.get(&p.place).is_none_or(|c| c.time != p.changed);
        let wanted: Vec<_> = self.projects.iter().filter(old).map(|p| (p.place.clone(), p.changed)).collect();
        let (give, take) = channel();
        self.painting = Some(take);
        std::thread::spawn(move || {
            for (place, time) in wanted {
                let cover = cover::cover(&place);
                if give.send((place, time, cover)).is_err() {
                    return;
                }
            }
        });
    }

    /// Opens the window of the system for a folder, or for a .zip file.
    fn choose(&mut self, base: &Path, title: &'static str, zip: bool, then: Chosen) {
        if self.choosing.is_some() || self.importing.is_some() {
            return;
        }
        let (give, take) = channel();
        // Other projects are hardly ever where the own ones are, so Windows shows the last place then.
        let from = (!matches!(then, Chosen::Import)).then(|| whole(base));
        self.choosing = Some((take, then));
        // On the side, so the editor goes on while the window is open.
        std::thread::spawn(move || {
            let mut window = rfd::FileDialog::new().set_title(title);
            if let Some(from) = from {
                window = window.set_directory(from);
            }
            let _ = give.send(if zip { window.add_filter("Zip file", &["zip"]).pick_file() } else { window.pick_folder() });
        });
    }

    pub fn choose_games(&mut self, base: &Path) {
        self.choose(base, "Choose the folder for your games", false, Chosen::Games);
    }

    /// A window of the system is open.
    pub fn is_choosing(&self) -> bool {
        self.choosing.is_some()
    }

    /// Shows the two ways to import.
    pub fn show_ways(&mut self) {
        self.ways = true;
    }

    pub fn import(&mut self, from: PathBuf, base: &Path) {
        if self.importing.is_none() {
            self.importing = Some(import::Importing::start(from, base.into()));
        }
    }

    /// Gives covers that are ready to the graphics card.
    pub fn take_covers(&mut self, engine: &mut Engine) {
        for (place, time, picture) in self.painting.iter().flat_map(|p| p.try_iter()) {
            let known = self.covers.get(&place).and_then(|c| c.icon);
            let icon = picture.map(|p| {
                let texture = known.map_or_else(|| engine.add_texture(1, 1, &[0; 4], Filter::Smooth), |i| i.texture);
                engine.replace_texture(texture, p.width, p.height, &p.rgba, Filter::Smooth);
                Icon { texture, uv: [0, 0, u16::MAX, u16::MAX], size: Vec2::new(p.width as f32, p.height as f32) }
            });
            self.covers.insert(place, Cover { time, icon: icon.or(known) });
        }
    }
}

/// The name of a new game, if a folder can be called like that.
fn game_name(typed: &str) -> Result<&str, String> {
    let name = typed.trim();
    let name = name.strip_suffix(".berry").or(name.strip_suffix(".bolt")).unwrap_or(name).trim_end();
    let bad = |c: char| c.is_control() || "\\/:*?\"<>|".contains(c);
    if name.is_empty() || name.starts_with('.') || name.ends_with('.') || name.contains(bad) {
        return Err("Give your game a name without \\ / : * ? \" < > |".into());
    }
    if name.chars().count() > 80 {
        return Err("This name is too long".into());
    }
    // Windows keeps these names for itself, also with an ending.
    let first = name.split('.').next().unwrap_or("").trim_end().to_lowercase();
    let numbered = |word: &str| first.strip_prefix(word).is_some_and(|n| n.len() == 1 && n != "0" && n.parse::<u8>().is_ok());
    if ["con", "prn", "aux", "nul"].contains(&first.as_str()) || numbered("com") || numbered("lpt") {
        return Err(format!("Windows does not allow the name {name}. Choose another one"));
    }
    Ok(name)
}

/// How long ago something was, in words.
fn ago(time: SystemTime) -> String {
    let minutes = time.elapsed().map_or(0, |t| t.as_secs() / 60);
    let some = |n: u64, what: &str| format!("{n} {what}{} ago", if n == 1 { "" } else { "s" });
    match minutes {
        0 => "Just now".into(),
        1..60 => some(minutes, "minute"),
        60..1440 => some(minutes / 60, "hour"),
        1440..2880 => "Yesterday".into(),
        2880..20160 => some(minutes / 1440, "day"),
        20160..86400 => some(minutes / 10080, "week"),
        86400..525600 => some(minutes / 43200, "month"),
        _ => some(minutes / 525600, "year"),
    }
}

/// Shows a folder in the file window of the system.
pub fn show_folder(folder: &Path) {
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(program).arg(whole(folder)).spawn();
}

/// What a file is good for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Picture,
    Sound,
    Bones,
    Video,
    Font,
    /// A map from Tiled.
    Map,
}

pub fn kind_of(name: &str) -> Media {
    match ending(name).as_str() {
        "png" | "ase" | "aseprite" => Media::Picture,
        "tmx" => Media::Map,
        "wav" | "mp3" | "ogg" => Media::Sound,
        "ost" | "osteon" | "json" => Media::Bones,
        "ttf" | "otf" => Media::Font,
        _ => Media::Video,
    }
}

fn ending(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |n| n.1.to_lowercase())
}

/// A file that a game can use.
fn is_media(path: &Path) -> bool {
    match ending(&path.to_string_lossy()).as_str() {
        "png" | "ase" | "aseprite" | "tmx" | "wav" | "mp3" | "ogg" | "wgsl" | "ttf" | "otf" | "ost" | "osteon" | "mp4" | "m4v" | "mov" | "wmv" | "avi" => true,
        // Many programs write such files. Those with bones begin like this.
        "json" => {
            let mut start = Vec::new();
            let read = std::fs::File::open(path).and_then(|f| f.take(2000).read_to_end(&mut start));
            read.is_ok() && String::from_utf8_lossy(&start).contains("\"skeleton\"")
        }
        _ => false,
    }
}

/// Names of all pictures, characters, videos, sounds and songs that a game can use.
pub fn find_media(folder: &Path, deep: bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![(folder.to_path_buf(), String::new())];
    while let Some((folder, before)) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = before.clone() + &entry.file_name().to_string_lossy();
            if deep && entry.path().is_dir() {
                folders.push((entry.path(), name + "/"));
            } else if is_media(&entry.path()) {
                found.push(name);
            }
        }
    }
    found.sort();
    found
}

/// Copies a file into the game's folder. Never over another file. Gives back its name there.
pub fn copy_file(from: &Path, folder: &Path) -> Result<String, String> {
    let name = from.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
    let (stem, ending) = name.rsplit_once('.').unwrap_or((&name, ""));
    if !from.is_file() || !is_media(from) {
        return Err(format!("I can only use .png and .aseprite pictures, .tmx maps, .wav, .mp3 or .ogg sounds, .mp4 videos, .ost characters, .ttf fonts and .wgsl shaders, not {name}"));
    }
    if kind_of(&name) == Media::Bones {
        return copy_character(from, folder, stem, &name);
    }
    if kind_of(&name) == Media::Map {
        return copy_map(from, folder, stem);
    }
    let bytes = std::fs::read(from).map_err(|e| format!("I can not read {name}: {e}"))?;
    let mut to = name.clone();
    for n in 2.. {
        match std::fs::read(folder.join(&to)) {
            Ok(same) if same == bytes => return Ok(to),
            Ok(_) => to = format!("{stem}{n}.{ending}"),
            Err(_) => break,
        }
    }
    std::fs::write(folder.join(&to), bytes).map_err(|e| format!("I can not copy {name}: {e}"))?;
    Ok(to)
}

/// A character comes with its pictures. If other files have the same names already, it gets a folder of its own.
fn copy_character(from: &Path, folder: &Path, stem: &str, name: &str) -> Result<String, String> {
    let home = from.parent().unwrap_or(Path::new(""));
    let skeleton = boltberry_bones::Skeleton::load(from)?;
    let mut files = vec![PathBuf::from(name)];
    if from.with_extension("atlas").is_file() {
        files.push(Path::new(name).with_extension("atlas"));
    }
    for page in skeleton.pages() {
        let inside = Path::new(&page.file).strip_prefix(home).ok().filter(|p| !p.components().any(|c| c == Component::ParentDir));
        files.push(inside.ok_or_else(|| format!("The picture {} must be next to {name}, or in a folder there", page.file))?.to_path_buf());
    }
    copy_together(home, folder, stem, &files)
}

/// A map comes with its tilesets and pictures. They can be in folders next to the one of the map.
fn copy_map(from: &Path, folder: &Path, stem: &str) -> Result<String, String> {
    let read = |file: &Path| std::fs::read(file).map_err(|_| format!("there is no file {}", file.display()));
    for home in from.ancestors().skip(1).take(4) {
        let Ok(name) = from.strip_prefix(home) else { break };
        let map = Tiled::read(name, &|file| read(&home.join(file))).map_err(|e| format!("I can not use this map: {e}"))?;
        if map.files.iter().all(|f| f.components().all(|c| matches!(c, Component::Normal(_)))) {
            return copy_together(home, folder, stem, &map.files);
        }
    }
    Err("The pictures of this map are too far away from it. Put them next to it, or into a folder there".into())
}

/// Copies files that need each other. The first one is what the game uses. Gives back its name.
fn copy_together(home: &Path, folder: &Path, stem: &str, files: &[PathBuf]) -> Result<String, String> {
    let name = files[0].to_string_lossy().replace('\\', "/");
    let mut bytes = Vec::new();
    for file in files {
        bytes.push(std::fs::read(home.join(file)).map_err(|e| format!("I can not read {}: {e}", file.display()))?);
    }
    for n in 0.. {
        let own = match n {
            0 => String::new(),
            1 => format!("{stem}/"),
            _ => format!("{stem}{n}/"),
        };
        let to = folder.join(&own);
        let free = |(file, bytes): (&PathBuf, &Vec<u8>)| match std::fs::read(to.join(file)) {
            Ok(old) => old == *bytes,
            Err(_) => !to.join(file).exists(),
        };
        if !files.iter().zip(&bytes).all(free) {
            continue;
        }
        for (file, bytes) in files.iter().zip(&bytes) {
            let to = to.join(file);
            let made = to.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&to, bytes));
            made.map_err(|e| format!("I can not copy {}: {e}", file.display()))?;
        }
        return Ok(own + &name);
    }
    unreachable!("some folder is always free")
}

/// Opens a page in the browser of the system.
pub fn show_page(address: &str) {
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(program).arg(address).spawn();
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

impl Editor {
    pub(super) fn home_page(&mut self, engine: &Engine) {
        let size = self.ui.size;
        self.ui.rect(Rect { at: Vec2::ZERO, size }, DEEP);
        self.home_menu(engine);
        let x = MENU + 28.0;
        let wide = (size.x - x - 28.0).max(200.0);
        let y = self.new_game_area(x, 24.0, wide);
        self.projects_area(x, y, wide);
    }

    /// What was chosen in a window of the system, and projects that were copied on the side.
    pub(super) fn take_answers(&mut self) {
        // A folder was chosen, or the window for it was closed.
        if let Some((chosen, then)) = self.home.choosing.as_ref().and_then(|c| Some((c.0.try_recv().ok()?, c.1))) {
            self.home.choosing = None;
            match (chosen, then) {
                (Some(place), Chosen::Open) => self.later(move |e, g| e.open(g, place)),
                (Some(place), Chosen::Import) => self.home.import(place, &self.base),
                (Some(place), Chosen::Games) => {
                    self.desk.games = Some(place.clone());
                    self.desk.save();
                    self.move_base(place);
                }
                (None, _) => {}
            }
        }
        if let Some(importing) = &self.home.importing {
            self.message = format!("Importing {}...", importing.name);
            if let Some(done) = importing.ready() {
                self.home.importing = None;
                self.home.ways = false;
                self.later(move |e, g| e.imported(g, done));
            }
        }
    }

    /// Shows what was imported: one project is opened, more of them are in the list now.
    fn imported(&mut self, engine: &mut Engine, done: Result<Vec<PathBuf>, String>) {
        match done {
            Ok(places) => {
                if let [place] = &places[..] {
                    let name = place.file_name().unwrap_or_default().display();
                    let message = format!("{name} is a copy in your games folder now. The project it comes from stays as it is");
                    self.open(engine, place.clone());
                    if self.message.is_empty() {
                        self.message = message;
                    }
                } else {
                    self.home.find(&self.base);
                    self.message = format!("{} games are in your games folder now", places.len());
                }
            }
            Err(e) => self.message = e,
        }
    }

    fn home_menu(&mut self, engine: &Engine) {
        let size = self.ui.size;
        self.ui.rect(Rect::new(0.0, 0.0, MENU, size.y), PANEL);
        self.ui.rect(Rect::new(MENU - 1.0, 0.0, 1.0, size.y), LINE);
        let first = engine.letters.width("Bolt", 17.0, Font::Strong);
        self.ui.strong("Bolt", 16.0, 27.0, 17.0, LEMON, Align::Left);
        self.ui.strong("berry", 16.0 + first, 27.0, 17.0, TEXT, Align::Left);
        let row = |i: f32| Rect::new(12.0, 52.0 + i * 28.0, MENU - 25.0, 24.0);
        if self.ui.sign_button(row(0.0), Some(Sign::Plus), "New game", Style::Main) {
            let name = self.new_game.clone();
            self.ui.enter_field("new game", &name);
        }
        if self.ui.sign_button(row(1.0), Some(Sign::Folder), "Open folder", Style::Plain) {
            self.home.choose(&self.base, "Open a Boltberry game", false, Chosen::Open);
        }
        if self.ui.over(row(1.0)) {
            self.hint = "Works on a game where it is now".into();
        }
        let ways = self.home.ways;
        if self.ui.sign_button(row(2.0), Some(Sign::Import), "Import project", if ways { Style::On } else { Style::Plain }) {
            self.home.ways = !ways;
        }
        if self.ui.over(row(2.0)) {
            self.hint = "Copies a game from somewhere else into your games folder".into();
        }
        let mut top = 152.0;
        if ways {
            for (sign, text, title, help, zip) in [
                (Sign::File, "From a .zip file", "Import a Boltberry game from a .zip file", "For games that you downloaded or got from a friend", true),
                (Sign::Folder, "From a folder", "Import the folder of a Boltberry game", "Copies the folder. The one it comes from stays as it is", false),
            ] {
                let r = Rect::new(20.0, top - 14.0, MENU - 33.0, 22.0);
                if self.ui.over(r) {
                    self.hint = help.into();
                }
                if self.ui.row(r, Some(sign), text, false) {
                    self.home.choose(&self.base, title, zip, Chosen::Import);
                }
                top += 23.0;
            }
        }
        self.ui.row(Rect::new(8.0, top, MENU - 17.0, 22.0), Some(Sign::Home), "Home", true);
        if self.ui.row(Rect::new(8.0, top + 25.0, MENU - 17.0, 22.0), Some(Sign::Folder), "Games folder", false) {
            show_folder(&self.base);
        }
        if self.ui.row(Rect::new(8.0, top + 50.0, MENU - 17.0, 22.0), Some(Sign::File), "Licences", false)
            && let Err(e) = crate::pack::show_licences()
        {
            self.message = e;
        }
        if self.ui.row(Rect::new(8.0, top + 75.0, MENU - 17.0, 22.0), Some(Sign::Gear), "Settings", false) {
            self.open_settings(Default::default());
        }
        let end = size.y - 28.0;
        self.ui.lines("You can also drop the folder or the .zip of a game into this window.", 16.0, end - 26.0, TINY, MENU - 32.0, FAINT);
    }

    /// The starters and the name of a new game. Gives back where the rest begins.
    fn new_game_area(&mut self, x: f32, y: f32, wide: f32) -> f32 {
        self.ui.strong("New game", x, y + 8.0, 15.0, TEXT, Align::Left);
        let gap = 8.0;
        // A bit narrower if all of them fit next to each other then.
        let one_row = ((wide + gap) / STARTERS.len() as f32 - gap).floor();
        let card = Vec2::new(if one_row >= 96.0 { one_row.min(116.0) } else { 116.0 }, 74.0);
        let across = (((wide + gap) / (card.x + gap)) as usize).max(1);
        let top = y + 26.0;
        for (i, starter) in STARTERS.iter().enumerate() {
            let place = Vec2::new((i % across) as f32, (i / across) as f32) * (card + gap);
            let r = Rect { at: Vec2::new(x, top) + place, size: card };
            let on = self.home.starter == i;
            let over = self.ui.over(r);
            self.ui.framed(r, if on { LEMON_DEEP } else if over { BUTTON } else { PANEL }, if on { LEMON } else { LINE });
            let color = if on { LEMON } else { DIM };
            self.ui.sign(starter.sign, r.middle().x, r.at.y + 27.0, false, color);
            self.ui.text(starter.name, r.middle().x, r.end().y - 19.0, SMALL, if on { LEMON } else { TEXT }, Align::Center);
            if over {
                self.hint = starter.help.into();
            }
            if self.ui.pressed(r) {
                self.home.starter = i;
            }
        }
        let y = top + STARTERS.len().div_ceil(across) as f32 * (card.y + gap) + 4.0;
        let value = self.new_game.clone();
        let mut make = false;
        self.ui.text("Name", x, y + 11.0, SMALL, DIM, Align::Left);
        if let Some(typed) = self.ui.field("new game", Rect::new(x + 40.0, y, 200.0, 22.0), &value, false) {
            make = typed.enter;
            self.new_game = typed.text;
        }
        make |= self.ui.sign_button(Rect::new(x + 246.0, y, 70.0, 22.0), Some(Sign::Plus), "Create", Style::Main);
        if make {
            self.later(|e, g| e.make_game(g));
        }
        let (message, color) = match (self.message.is_empty(), self.hint.is_empty()) {
            (false, _) => (self.message.clone(), LEMON),
            (_, false) => (std::mem::take(&mut self.hint), DIM),
            _ => (STARTERS[self.home.starter].help.into(), DIM),
        };
        // Next to the button, or under it in a narrow window.
        let under = wide < 640.0;
        let (left, down) = if under { (0.0, 25.0) } else { (328.0, 0.0) };
        let message = self.ui.fit(&message, SMALL, wide - left);
        self.ui.text(&message, x + left, y + 11.0 + down, SMALL, color, Align::Left);
        y + 46.0 + down
    }

    fn projects_area(&mut self, x: f32, y: f32, wide: f32) {
        self.ui.strong("Recent projects", x, y + 11.0, 15.0, TEXT, Align::Left);
        let search = self.home.search.clone();
        let field = Rect::new(x + wide - 180.0, y, 180.0, 22.0);
        if let Some(typed) = self.ui.field("search", field, &search, false) {
            self.home.search = typed.text;
        }
        if search.is_empty() && self.ui.focus.as_deref() != Some("search") {
            self.ui.sign(Sign::Search, field.at.x + 13.0, field.middle().y, false, FAINT);
            self.ui.text("Search", field.at.x + 25.0, field.middle().y, SMALL, FAINT, Align::Left);
        }
        let wanted = self.home.search.to_lowercase();
        let projects: Vec<Project> =
            self.home.projects.iter().filter(|p| p.name.to_lowercase().contains(&wanted)).cloned().collect();
        let list = Rect::new(x, y + 34.0, wide + 12.0, (self.ui.size.y - y - 46.0).max(80.0));
        if projects.is_empty() {
            let text = if wanted.is_empty() { "Your games will be here." } else { "No project has this name." };
            self.ui.text(text, x, list.at.y + 14.0, SMALL, DIM, Align::Left);
            return;
        }
        // As many cards side by side as fit, and all of the width is used.
        let gap = 12.0;
        let across = (((wide + gap) / (190.0 + gap)) as usize).max(1);
        let card_wide = ((wide + gap) / across as f32 - gap).min(230.0).floor();
        let picture_high = ((card_wide - 2.0) * cover::HIGH as f32 / cover::WIDE as f32).floor();
        let card = Vec2::new(card_wide, picture_high + 46.0);
        let high = projects.len().div_ceil(across) as f32 * (card.y + gap);
        let down = self.ui.scroll("games", list, high);
        self.ui.only_in(list);
        for (i, project) in projects.into_iter().enumerate() {
            let place = Vec2::new((i % across) as f32, (i / across) as f32) * (card + gap);
            let r = Rect { at: list.at + place - Vec2::new(0.0, down), size: card };
            if r.end().y < list.at.y || r.at.y > list.end().y {
                continue;
            }
            let over = self.ui.over(r);
            self.ui.framed(r, if over { BUTTON } else { PANEL }, if over { LEMON } else { LINE });
            let picture = Rect::new(r.at.x + 1.0, r.at.y + 1.0, card.x - 2.0, picture_high);
            match self.home.covers.get(&project.place).map(|c| c.icon) {
                Some(Some(icon)) => self.ui.icon(picture, icon, [255; 4]),
                painted => {
                    self.ui.rect(picture, BUTTON);
                    let text = if painted.is_some() { "It has a mistake" } else { "" };
                    self.ui.text(text, picture.middle().x, picture.middle().y, SMALL, FAINT, Align::Center);
                }
            }
            let name = self.ui.fit(&project.name, SMALL + 1.0, card.x - 60.0);
            self.ui.strong(&name, r.at.x + 10.0, r.end().y - 30.0, SMALL + 1.0, if over { LEMON } else { TEXT }, Align::Left);
            let time = project.changed.map_or("No scripts yet".into(), ago);
            self.ui.text(&time, r.at.x + 10.0, r.end().y - 14.0, TINY, DIM, Align::Left);
            if over {
                let button = |i: f32| Rect::new(r.end().x - 25.0 - i * 21.0, r.end().y - 33.0, 19.0, 19.0);
                if self.ui.sign_button(button(0.0), Some(Sign::Folder), "", Style::Ghost) {
                    show_folder(Files::folder(&project.place));
                }
                // Only the line in the list goes away. The game itself is never deleted here.
                if project.elsewhere && self.ui.sign_button(button(1.0), Some(Sign::Cross), "", Style::Ghost) {
                    forget(&project.place);
                    self.later(|e, _| e.home.find(&e.base));
                }
            }
            if self.ui.pressed(r) {
                let place = project.place.clone();
                self.later(move |e, g| e.open(g, place));
                self.ui.press = None;
            }
        }
        self.ui.free();
    }

    pub(super) fn make_game(&mut self, engine: &mut Engine) {
        let place = match game_name(&self.new_game) {
            Ok(name) => self.base.join(name),
            Err(e) => return self.message = e,
        };
        let starter = &STARTERS[self.home.starter];
        match draft::new_game(&place, starter) {
            Ok(()) => {
                self.open(engine, place);
                self.message = starter.ready.into();
            }
            Err(e) => self.message = e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_copied_but_never_over_others() {
        let all = std::env::temp_dir().join(format!("boltberry-media-{}", std::process::id()));
        let (from, game) = (all.join("from"), all.join("game"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(game.join("deep")).unwrap();
        std::fs::write(from.join("a.png"), "1").unwrap();
        std::fs::write(from.join("a.txt"), "1").unwrap();
        assert_eq!(copy_file(&from.join("a.png"), &game).unwrap(), "a.png");
        assert_eq!(copy_file(&from.join("a.png"), &game).unwrap(), "a.png");
        // A map brings its tileset and picture, also from another folder.
        for folder in ["maps", "sets"] {
            std::fs::create_dir_all(from.join(folder)).unwrap();
        }
        let picture = Picture { width: 2, height: 2, rgba: vec![255; 16] }.to_png().unwrap();
        std::fs::write(from.join("sets/t.png"), picture).unwrap();
        std::fs::write(from.join("sets/t.tsx"), "<tileset tilewidth=\"2\" tileheight=\"2\" columns=\"1\"><image source=\"t.png\"/></tileset>").unwrap();
        let map = "<map tilewidth=\"2\" tileheight=\"2\"><tileset firstgid=\"1\" source=\"../sets/t.tsx\"/><layer name=\"a\" width=\"1\" height=\"1\"><data encoding=\"csv\">1</data></layer></map>";
        std::fs::write(from.join("maps/m.tmx"), map).unwrap();
        let maps = game.join("two");
        std::fs::create_dir_all(&maps).unwrap();
        assert_eq!(copy_file(&from.join("maps/m.tmx"), &maps).unwrap(), "maps/m.tmx");
        assert_eq!(find_media(&maps, true), ["maps/m.tmx", "sets/t.png"]);
        assert!(maps.join("sets/t.tsx").is_file());
        std::fs::remove_dir_all(&maps).unwrap();
        std::fs::write(from.join("a.png"), "2").unwrap();
        assert_eq!(copy_file(&from.join("a.png"), &game).unwrap(), "a2.png");
        assert!(copy_file(&from.join("a.txt"), &game).is_err() && copy_file(&from, &game).is_err());
        std::fs::write(game.join("deep/b.OGG"), "1").unwrap();
        std::fs::write(game.join("x.berry"), "game").unwrap();
        assert_eq!(find_media(&game, true), ["a.png", "a2.png", "deep/b.OGG"]);
        assert_eq!(find_media(&game, false), ["a.png", "a2.png"]);

        let rig = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bones/tests/data/rigs");
        std::fs::write(from.join("data.json"), "{}").unwrap();
        assert!(copy_file(&from.join("data.json"), &game).is_err());
        assert_eq!(copy_file(&rig.join("showcase.json"), &game).unwrap(), "showcase.json");
        assert_eq!(copy_file(&rig.join("showcase.json"), &game).unwrap(), "showcase.json");
        assert!(boltberry_bones::Skeleton::load(game.join("showcase.json")).is_ok_and(|s| s.pages().iter().all(|p| Path::new(&p.file).is_file())));
        std::fs::write(game.join("showcase.json"), "mine").unwrap();
        assert_eq!(copy_file(&rig.join("showcase.json"), &game).unwrap(), "showcase/showcase.json");
        assert_eq!(std::fs::read(game.join("showcase.json")).unwrap(), b"mine");
        assert!(find_media(&game, true).contains(&"showcase/showcase.json".into()));
        assert_eq!(find_games(&all), [game.clone()]);
        std::fs::remove_dir_all(all).unwrap();
    }

    #[test]
    fn strange_names_are_not_used() {
        assert_eq!(game_name("  My game 2 "), Ok("My game 2"));
        assert_eq!((game_name("Müller.v2"), game_name("Catch.berry")), (Ok("Müller.v2"), Ok("Catch")));
        assert_eq!((game_name("Console"), game_name("com10")), (Ok("Console"), Ok("com10")));
        let long = "a".repeat(81);
        for bad in ["", "  ", ".", "..", "a.", ".a", "a/b", "a\\b", "../a", "a:b", "what?", "CON", "nul.txt", "Com1", ".berry", &long] {
            assert!(game_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn times_are_said_in_words() {
        let past = |minutes: u64| ago(SystemTime::now() - std::time::Duration::from_secs(minutes * 60 + 5));
        assert_eq!([past(0), past(1), past(59)], ["Just now", "1 minute ago", "59 minutes ago"]);
        assert_eq!([past(60), past(1500), past(2880)], ["1 hour ago", "Yesterday", "2 days ago"]);
        assert_eq!([past(20160), past(86400), past(525600)], ["2 weeks ago", "2 months ago", "1 year ago"]);
    }

    #[test]
    fn small_pictures_keep_their_colour() {
        let rgba = (0..300 * 200).flat_map(|i| if i % 2 == 0 { [200, 10, 0, 255] } else { [0, 0, 0, 0] }).collect();
        let small = smaller(&Picture { width: 300, height: 200, rgba });
        assert_eq!((small.width, small.height), (100, 67));
        assert_eq!((small.rgba[0], small.rgba[1]), (200, 10));
        // Two of the three columns in the first field are solid.
        assert_eq!(small.rgba[3], 170);
    }
}
