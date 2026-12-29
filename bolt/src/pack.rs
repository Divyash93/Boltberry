//! Finished games: one .exe that friends can start without anything else.
//!
//! It is a copy of this program with the game's files behind its end, where Windows does not
//! care about them. When the program starts, it looks there first.
//!
//! Behind the program comes: all files, how long that is, a number that proves that nothing was
//! changed, and [`MARK`].

use crate::files::{Album, Files, ICON};
use crate::play::Play;
use boltberry::{Picture, run};
use boltberry_script::{GameInfo, Program};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

const MARK: &[u8; 16] = b"BOLTBERRY GAME 1";
/// Stands at the end of the editor that people download. It has no black window, like a finished
/// game, but no game is missing in it.
const EDITOR: &[u8; 16] = b"BOLTBERRY EDITOR";
/// Length, check number and mark.
const END: usize = 32;

/// All files of a game.
#[derive(Debug, Default, PartialEq)]
pub struct Pack {
    pub scripts: BTreeMap<PathBuf, String>,
    /// Pictures, sounds, songs and shaders, by the names that the scripts use.
    pub media: HashMap<PathBuf, Vec<u8>>,
}

/// Changes when any byte changes. Not a secret: it finds broken downloads, not bad people.
fn check_number(bytes: &[u8]) -> u64 {
    let step = |sum: u64, part: u64| (sum ^ part).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
    let (parts, rest) = bytes.as_chunks::<8>();
    let sum = parts.iter().fold(bytes.len() as u64, |sum, p| step(sum, u64::from_le_bytes(*p)));
    rest.iter().fold(sum, |sum, b| step(sum, *b as u64 + 1))
}

impl Pack {
    /// Everything that goes behind the program, or into a web page.
    pub fn bytes(&self) -> Vec<u8> {
        let mut all = Vec::new();
        let mut put = |kind: u8, path: &Path, data: &[u8]| {
            // Browsers and phones know only this kind of line between folders.
            let name = path.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
            all.push(kind);
            all.extend((name.len() as u32).to_le_bytes());
            all.extend(name.as_bytes());
            all.extend((data.len() as u64).to_le_bytes());
            all.extend(data);
        };
        self.scripts.iter().for_each(|(path, text)| put(0, path, text.as_bytes()));
        self.media.iter().for_each(|(path, data)| put(1, path, data));
        let (length, check) = (all.len() as u64, check_number(&all));
        all.extend(length.to_le_bytes());
        all.extend(check.to_le_bytes());
        all.extend(MARK);
        all
    }

    /// The files again. None if they make no sense.
    fn from_bytes(mut bytes: &[u8]) -> Option<Self> {
        let mut pack = Self::default();
        while let Some(kind) = bytes.split_off_first() {
            let length = u32::from_le_bytes(*bytes.split_off(..4)?.as_array()?) as usize;
            let name = PathBuf::from(str::from_utf8(bytes.split_off(..length)?).ok()?);
            let length = u64::from_le_bytes(*bytes.split_off(..8)?.as_array()?);
            let data = bytes.split_off(..usize::try_from(length).ok()?)?.to_vec();
            match kind {
                0 => drop(pack.scripts.insert(name, String::from_utf8(data).ok()?)),
                1 => drop(pack.media.insert(name, data)),
                _ => return None,
            }
        }
        Some(pack)
    }

    /// Looks for a game at the end of a program. None if there never was one.
    pub fn find(file: &mut (impl Read + Seek)) -> Option<Result<Self, String>> {
        let damaged = || Some(Err("This file is damaged. Please copy or download it again.".to_string()));
        let size = file.seek(SeekFrom::End(0)).ok()?;
        let mut end = [0; END];
        let start = size.checked_sub(END as u64)?;
        file.seek(SeekFrom::Start(start)).ok()?;
        file.read_exact(&mut end).ok()?;
        if end[16..] != *MARK {
            if is_editor(file) {
                return None;
            }
            // Only finished games and that editor have no black window. So the end was cut off.
            let mut head = vec![0; 4096.min(size as usize)];
            file.seek(SeekFrom::Start(0)).ok()?;
            file.read_exact(&mut head).ok()?;
            return if window_place(&head).is_some_and(|at| head[at] == WINDOW) { damaged() } else { None };
        }
        let number = |at: usize| u64::from_le_bytes(*end[at..at + 8].as_array().unwrap());
        let (length, check) = (number(0), number(8));
        let Some(begin) = start.checked_sub(length) else { return damaged() };
        let mut bytes = Vec::new();
        let read = file.seek(SeekFrom::Start(begin)).and_then(|_| file.take(length).read_to_end(&mut bytes));
        if read.is_err() || check_number(&bytes) != check {
            return damaged();
        }
        Self::from_bytes(&bytes).map(Ok).or_else(damaged)
    }

    /// Everything that the scripts in this place use. A game with a mistake is not packed.
    pub fn collect(place: &Path) -> Result<(Self, Program), String> {
        let mut files = Files::read(place)?;
        let program = files.load(&mut Album::default()).map_err(|e| files.explain(&e))?.program;
        let folder = Files::folder(place);
        let mut pack = Self::default();
        let names = files.used.iter().map(|path| path.strip_prefix(folder).unwrap_or(path).to_path_buf());
        for name in names.collect::<BTreeSet<_>>() {
            let shown = name.display();
            if !stays_inside(&name) {
                return Err(format!("\"{shown}\" is not in the game's folder. Copy it into the folder and use it from there"));
            }
            let bytes = std::fs::read(folder.join(&name)).map_err(|e| format!("I can not read {shown}: {e}"))?;
            pack.media.insert(name.components().filter(|c| *c != Component::CurDir).collect(), bytes);
        }
        for (path, text) in files.paths.iter().zip(files.texts) {
            pack.scripts.insert(path.strip_prefix(folder).unwrap_or(path).into(), text);
        }
        Ok((pack, program))
    }
}

/// True for names that can not lead out of a folder.
fn stays_inside(name: &Path) -> bool {
    name.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Turns a title into a name that Windows allows for files and folders.
pub fn safe_name(title: &str) -> String {
    let allowed = |c: char| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c };
    let name: String = title.chars().map(allowed).take(60).collect();
    let name = name.trim().trim_end_matches(['.', ' ']);
    let first = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let numbered = |word: &str| first.strip_prefix(word).is_some_and(|n| n.chars().count() == 1 && n.chars().all(char::is_numeric));
    match name {
        "" => "Boltberry game".into(),
        _ if ["CON", "PRN", "AUX", "NUL"].contains(&first.as_str()) || numbered("COM") || numbered("LPT") => format!("{name}_"),
        _ => name.into(),
    }
}

/// What stands in a program that opens its own window, and no black one.
const WINDOW: u8 = 2;

/// Where a Windows program says if it needs a black window.
fn window_place(program: &[u8]) -> Option<usize> {
    let head = u32::from_le_bytes(*program.get(0x3C..0x40)?.as_array()?) as usize;
    let place = head.checked_add(0x5C)?;
    (program.get(head..head + 4)? == b"PE\0\0" && program.len() > place + 1).then_some(place)
}

#[cfg(not(target_arch = "wasm32"))]
/// The picture of a game. None if it has no icon.
pub fn icon_of(place: &Path, game: &GameInfo) -> Result<Option<Picture>, String> {
    let icon = game.icon.as_ref().map_or(ICON, |i| &i.1);
    let bytes = std::fs::read(Files::folder(place).join(icon)).ok();
    bytes.map(|bytes| Picture::from_file(&bytes).map_err(|e| format!("I can not use {icon}: {e}"))).transpose()
}

#[cfg(not(target_arch = "wasm32"))]
/// Makes one .exe out of a game. Without `to` it is put into the game's folder. Gives back where
/// it is.
pub fn export(place: &Path, to: Option<PathBuf>) -> Result<PathBuf, String> {
    let (pack, Program { game, .. }) = Pack::collect(place)?;
    let mut to = to.unwrap_or_else(|| Files::folder(place).join(safe_name(&game.title) + ".exe"));
    if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case("exe")) {
        to.as_mut_os_string().push(".exe");
    }
    if to.exists() && !std::fs::File::open(&to).is_ok_and(|mut f| Pack::find(&mut f).is_some()) {
        return Err(format!("{} is something else and not a Boltberry game, so I leave it alone. Choose another name", to.display()));
    }
    let mut own = std::env::current_exe().and_then(std::fs::read).map_err(|e| format!("I can not read myself: {e}"))?;
    if own.ends_with(EDITOR) {
        own.truncate(own.len() - EDITOR.len());
    }
    let icon = icon_of(place, &game)?;
    let about = About { title: &game.title, version: &game.version, author: &game.author };
    // First into another file, so a finished game is never half written.
    let new = to.with_extension("exe.new");
    let done = write_game(own, &pack, icon.as_ref(), &about, &new).and_then(|_| {
        std::fs::rename(&new, &to).map_err(|e| format!("I can not write {}. Is the game still running? ({e})", to.display()))
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done.map(|_| to)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_game(program: Vec<u8>, pack: &Pack, icon: Option<&Picture>, about: &About, to: &Path) -> Result<(), String> {
    let mut program = with_window(program, icon, about, to)?;
    program.extend(pack.bytes());
    std::fs::write(to, program).map_err(|e| format!("I can not write {}: {e}", to.display()))
}

#[cfg(not(target_arch = "wasm32"))]
/// The same program without a black window, and with this icon and these words in its properties. Uses the file `to` on the way.
fn with_window(mut program: Vec<u8>, icon: Option<&Picture>, about: &About, to: &Path) -> Result<Vec<u8>, String> {
    let wrong = |e: std::io::Error| format!("I can not write {}: {e}", to.display());
    let window = window_place(&program).ok_or("This is not a Windows program")?;
    program[window] = WINDOW;
    // Windows puts them in, and it only works with files.
    std::fs::write(to, &program).map_err(wrong)?;
    icon::put_into(to, icon, about).map_err(wrong)?;
    std::fs::read(to).map_err(wrong)
}

/// The licence texts of everything in this program. They must be in every copy of it, so they are
/// also in every finished game.
pub const LICENCES: &str = include_str!("../../LICENCES.txt");

#[cfg(not(target_arch = "wasm32"))]
/// Opens the licence texts, in the program that Windows uses for texts.
pub fn show_licences() -> Result<(), String> {
    let file = std::env::temp_dir().join("Boltberry licences.txt");
    std::fs::write(&file, LICENCES).map_err(|e| format!("I can not write {}: {e}", file.display()))?;
    crate::editor::show_folder(&file);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
/// Makes the program for people who only want to download it: without a black window, and with an
/// icon. A double click on it opens the editor.
pub fn release(to: &Path, icon: &Path) -> Result<(), String> {
    let own = std::env::current_exe().and_then(std::fs::read).map_err(|e| format!("I can not read myself: {e}"))?;
    let icon = std::fs::read(icon).map_err(|e| format!("I can not read {}: {e}", icon.display()))?;
    let icon = Picture::from_png(&icon).map_err(|e| e.to_string())?;
    let about = About { title: "Boltberry", version: env!("CARGO_PKG_VERSION"), author: "" };
    let mut program = with_window(own, Some(&icon), &about, to)?;
    program.extend(EDITOR);
    std::fs::write(to, program).map_err(|e| format!("I can not write {}: {e}", to.display()))
}

fn is_editor(file: &mut (impl Read + Seek)) -> bool {
    let mut end = [0; EDITOR.len()];
    file.seek(SeekFrom::End(-(EDITOR.len() as i64))).and_then(|_| file.read_exact(&mut end)).is_ok() && end == *EDITOR
}

/// The folder of this program, if it is one that was made by [`release`].
pub fn released() -> Option<PathBuf> {
    let place = std::env::current_exe().ok()?;
    is_editor(&mut std::fs::File::open(&place).ok()?).then(|| place.parent().map(Path::to_path_buf))?
}

#[cfg(not(target_arch = "wasm32"))]
/// Shows a message in a small window, for programs that have no black one.
pub fn say(title: &str, message: &str) {
    rfd::MessageDialog::new().set_title(title).set_description(message).set_level(rfd::MessageLevel::Error).show();
}

#[cfg(not(target_arch = "wasm32"))]
/// Plays the game that stands behind this program. False if there is none.
pub fn play_own() -> bool {
    let file = std::env::current_exe().and_then(std::fs::File::open);
    let Some(found) = file.ok().and_then(|mut f| Pack::find(&mut f)) else { return false };
    if std::env::args().nth(1).is_some_and(|word| word == "licences") {
        if let Err(e) = show_licences() {
            say("Licences", &e);
        }
        return true;
    }
    std::panic::set_hook(Box::new(|e| say("The game stopped", &format!("Something went wrong in the engine.\n\n{e}"))));
    if let Err(e) = found.and_then(play) {
        say("The game can not go on", &e);
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
/// Where a finished game keeps its saved values. The place of the .exe may be write protected.
fn keep_file(title: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(safe_name(title)).join("saved.txt"))
}

#[cfg(not(target_arch = "wasm32"))]
fn play(pack: Pack) -> Result<(), String> {
    let mut files = Files::new(Path::new(""), &pack.scripts);
    let mut album = Album::packed(pack.media);
    let loaded = files.load(&mut album).map_err(|e| files.explain(&e))?;
    let game = loaded.program.game.clone();
    let config = crate::play::window_of(&loaded);
    let problem = Arc::new(Mutex::new(None));
    let mut play = Play::new(PathBuf::new(), files, loaded, album);
    play.finished = Some((keep_file(&game.title), problem.clone()));
    run(config, play)?;
    let problem = problem.lock().unwrap().take();
    problem.map_or(Ok(()), Err)
}

#[cfg(not(target_arch = "wasm32"))]
/// What Windows shows in the properties of a program.
struct About<'a> {
    title: &'a str,
    version: &'a str,
    author: &'a str,
}

#[cfg(not(target_arch = "wasm32"))]
impl About<'_> {
    /// The way Windows wants it: parts in parts, each with its length in front.
    fn bytes(&self) -> Vec<u8> {
        let wide = |text: &str| -> Vec<u8> { text.encode_utf16().take(250).chain([0]).flat_map(u16::to_le_bytes).collect() };
        let even = |all: &mut Vec<u8>| all.resize(all.len().next_multiple_of(4), 0);
        let part = |name: &str, words: bool, value: &[u8], inside: &[Vec<u8>]| {
            let mut all = vec![0; 6];
            all.extend(wide(name));
            even(&mut all);
            all.extend(value);
            for one in inside {
                even(&mut all);
                all.extend(one);
            }
            let long = if words { value.len() / 2 } else { value.len() };
            for (i, n) in [all.len(), long, words as usize].into_iter().enumerate() {
                all[i * 2..i * 2 + 2].copy_from_slice(&(n as u16).to_le_bytes());
            }
            all
        };
        // 1.2.3 is written as four numbers.
        let mut numbers = self.version.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<u16>().ok());
        let [a, b, c, d] = std::array::from_fn(|_| numbers.next().unwrap_or(0) as u32);
        let number = [a << 16 | b, c << 16 | d];
        let head = [0xFEEF_04BD, 0x1_0000, number[0], number[1], number[0], number[1], 0x3F, 0, 0x4_0004, 1, 0, 0, 0];
        let head: Vec<u8> = head.into_iter().flat_map(u32::to_le_bytes).collect();
        let lines = [("FileDescription", self.title), ("ProductName", self.title), ("CompanyName", self.author), ("FileVersion", self.version), ("ProductVersion", self.version)];
        let lines: Vec<Vec<u8>> = lines.into_iter().filter(|l| !l.1.is_empty()).map(|(name, text)| part(name, true, &wide(text), &[])).collect();
        let lines = part("StringFileInfo", true, &[], &[part("040904B0", true, &[], &lines)]);
        let language = part("VarFileInfo", true, &[], &[part("Translation", false, &[9, 4, 0xB0, 4], &[])]);
        part("VS_VERSION_INFO", false, &head, &[lines, language])
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The picture that Windows shows for a program, and its properties.
mod icon {
    use super::*;
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;

    const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];
    /// Numbers for what is put in: one picture, and the list of all.
    const ICON: usize = 3;
    const LIST: usize = 14;
    const ABOUT: usize = 16;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn BeginUpdateResourceW(file: *const u16, delete_old: i32) -> *mut c_void;
        fn UpdateResourceW(at: *mut c_void, kind: usize, name: usize, language: u16, data: *const c_void, size: u32) -> i32;
        fn EndUpdateResourceW(at: *mut c_void, forget: i32) -> i32;
    }

    /// The picture as a square of this size, the way icons are stored: blue first, from the
    /// bottom up, and then one bit for each point that nobody needs any more.
    pub fn square(p: &Picture, size: u32) -> Vec<u8> {
        let mut all = Vec::new();
        for number in [40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            all.extend(number.to_le_bytes());
        }
        let (w, h) = (p.width as f32, p.height as f32);
        let step = w.max(h) / size as f32;
        // Pictures that are not square are put into the middle.
        let (left, top) = ((w - size as f32 * step) * 0.5, (h - size as f32 * step) * 0.5);
        for y in (0..size).rev() {
            for x in 0..size {
                let range = |at: u32, first: f32| {
                    let from = (first + at as f32 * step).floor() as i32;
                    from..((first + (at + 1) as f32 * step).floor() as i32).max(from + 1)
                };
                let (mut sum, mut count) = ([0u32; 4], 0);
                for py in range(y, top) {
                    for px in range(x, left) {
                        count += 1;
                        if px < 0 || py < 0 || px >= p.width as i32 || py >= p.height as i32 {
                            continue;
                        }
                        let c = &p.rgba[((py as u32 * p.width + px as u32) * 4) as usize..][..4];
                        (0..3).for_each(|i| sum[i] += c[i] as u32 * c[3] as u32 / 255);
                        sum[3] += c[3] as u32;
                    }
                }
                let color = |i: usize| (sum[i] * 255 / sum[3].max(1)).min(255) as u8;
                all.extend([color(2), color(1), color(0), (sum[3] / count) as u8]);
            }
        }
        all.resize(all.len() + (size.div_ceil(32) * 4 * size) as usize, 0);
        all
    }

    pub fn put_into(program: &Path, picture: Option<&Picture>, about: &About) -> std::io::Result<()> {
        let mut parts = vec![(ABOUT, 1, about.bytes())];
        let mut list: Vec<u8> = [0u16, 1, SIZES.len() as u16].iter().flat_map(|n| n.to_le_bytes()).collect();
        for (i, (size, picture)) in SIZES.into_iter().zip(picture.into_iter().cycle()).enumerate() {
            let data = square(picture, size);
            // 0 means 256.
            list.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
            list.extend((data.len() as u32).to_le_bytes());
            list.extend((i as u16 + 1).to_le_bytes());
            parts.push((ICON, i + 1, data));
        }
        if picture.is_some() {
            parts.push((LIST, 1, list));
        }
        let path: Vec<u16> = OsStr::new(program).encode_wide().chain([0]).collect();
        let checked = |ok: bool| if ok { Ok(()) } else { Err(std::io::Error::last_os_error()) };
        // Safe: the name ends with 0, and all data lives until the end of this function.
        unsafe {
            let at = BeginUpdateResourceW(path.as_ptr(), 0);
            checked(!at.is_null())?;
            for (kind, name, data) in &parts {
                let done = checked(UpdateResourceW(at, *kind, *name, 0, data.as_ptr().cast(), data.len() as u32) != 0);
                if let Err(e) = done {
                    EndUpdateResourceW(at, 1);
                    return Err(e);
                }
            }
            checked(EndUpdateResourceW(at, 0) != 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn game() -> Pack {
        let mut pack = Pack::default();
        pack.scripts.insert("game.berry".into(), "game\n  title \"Grüße\"\n".into());
        pack.scripts.insert("parts/ä ö.berry".into(), String::new());
        pack.media.insert("bilder/日本 🍓.png".into(), (0..=255).collect());
        pack.media.insert("empty.wav".into(), Vec::new());
        // Bigger than any buffer on the way.
        pack.media.insert("song.mp3".into(), (0..5_000_003u32).map(|i| (i.wrapping_mul(i) >> 7) as u8).collect());
        pack
    }

    #[test]
    fn folders_have_names_that_every_system_knows() {
        let mut pack = Pack::default();
        pack.media.insert(["hero", "arms", "a.png"].iter().collect(), vec![1]);
        let bytes = pack.bytes();
        assert!(bytes.windows(15).any(|w| w == b"hero/arms/a.png"));
        assert_eq!(Pack::find(&mut Cursor::new(bytes)).unwrap().unwrap(), pack);
    }

    /// The smallest thing that looks like a Windows program.
    fn program(kind: u8) -> Vec<u8> {
        let mut all = vec![7; 600];
        all[0x3C..0x40].copy_from_slice(&128u32.to_le_bytes());
        all[128..132].copy_from_slice(b"PE\0\0");
        all[128 + 0x5C] = kind;
        all
    }

    fn find(bytes: &[u8]) -> Option<Result<Pack, String>> {
        Pack::find(&mut Cursor::new(bytes))
    }

    #[test]
    fn files_come_back_as_they_were() {
        let all = [program(WINDOW), game().bytes()].concat();
        assert_eq!(find(&all).unwrap().unwrap(), game());
        let nothing = [program(WINDOW), Pack::default().bytes()].concat();
        assert_eq!(find(&nothing).unwrap().unwrap(), Pack::default());
    }

    #[test]
    fn changed_and_cut_files_are_noticed() {
        let mut small = game();
        small.media.remove(Path::new("song.mp3"));
        let start = program(WINDOW).len();
        let all = [program(WINDOW), small.bytes()].concat();
        for at in start..all.len() {
            let mut bad = all.clone();
            bad[at] ^= 1;
            assert!(find(&bad).unwrap().is_err(), "a change at {at} was not noticed");
        }
        for end in 300..all.len() {
            assert!(find(&all[..end]).unwrap().is_err(), "{end} bytes were enough");
        }
        // Something in the middle is missing.
        assert!(find(&[&all[..start + 9], &all[start + 20..]].concat()).unwrap().is_err());
    }

    #[test]
    fn normal_programs_have_no_game() {
        assert!(find(&program(3)).is_none());
        assert!(find(b"").is_none() && find(&[0; 40]).is_none());
        // The editor that people download has no black window too, but it is not a broken game.
        let editor = [&program(WINDOW)[..], EDITOR].concat();
        assert!(find(&editor).is_none() && is_editor(&mut Cursor::new(&editor)));
        assert!(find(&editor[..editor.len() - 1]).unwrap().is_err());
        assert!(!is_editor(&mut Cursor::new(program(3))) && !is_editor(&mut Cursor::new([0; 3])));
        // Its place for the kind of window lies outside.
        let mut strange = program(3);
        strange[0x3C..0x40].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(find(&strange).is_none());
        assert!(!std::env::current_exe().map(std::fs::File::open).unwrap().is_ok_and(|mut f| Pack::find(&mut f).is_some()));
    }

    #[test]
    fn strange_lists_are_no_game() {
        for bad in [&[0u8][..], &[0, 255, 255, 255, 255], &[1, 1, 0, 0, 0, b'a', 255, 255, 255, 255, 255, 255, 255, 255], &[9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]] {
            assert!(Pack::from_bytes(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn names_stay_in_their_folder() {
        for good in ["a.png", "b/c.png", "b\\c.png", "./a.png", "..a.png"] {
            assert!(stays_inside(Path::new(good)), "{good}");
        }
        for bad in ["../a.png", "b/../../a.png", "/a.png", "C:\\a.png", "C:a.png", "\\\\pc\\a.png"] {
            assert!(!stays_inside(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn titles_become_names_for_files() {
        for (title, name) in [
            ("Catch", "Catch"),
            ("What? A \"game\": 1/2", "What_ A _game__ 1_2"),
            ("Grüße 日本", "Grüße 日本"),
            (" .. ", "Boltberry game"),
            ("..", "Boltberry game"),
            ("", "Boltberry game"),
            ("End...", "End"),
            ("con", "con_"),
            ("Com1.x", "Com1.x_"),
            ("Comet", "Comet"),
        ] {
            assert_eq!(safe_name(title), name);
        }
        assert_eq!(safe_name(&"ä".repeat(300)).chars().count(), 60);
    }

    #[test]
    fn only_used_files_are_packed_and_old_games_can_be_replaced() {
        let folder = std::env::temp_dir().join(format!("boltberry-pack-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("more")).unwrap();
        let write = |name: &str, bytes: &[u8]| std::fs::write(folder.join(name), bytes).unwrap();
        // A picture with one white point.
        let png: &[u8] = &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 58, 126, 155, 85, 0,
            0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 248, 15, 0, 1, 1, 1, 0, 177, 56, 246, 20, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];
        write("game.berry", b"game\n  title \"A: B\"\n  start\n    make Coin\n");
        write("more/coin.berry", b"berry Coin\n  picture \"more/c.png\"\n  shader \"wave.wgsl\"\n");
        write("wave.wgsl", b"fn pixel(in: Pixel) -> vec4<f32> { return picture(in.uv); }");
        write("more/c.png", png);
        write("secret.txt", b"not for friends");
        write("icon.png", png);
        let (pack, program) = Pack::collect(&folder).unwrap();
        assert_eq!(program.game.title, "A: B");
        assert_eq!(pack.scripts.len(), 2);
        let mut names: Vec<_> = pack.media.keys().collect();
        names.sort();
        assert_eq!(names, [Path::new("icon.png"), Path::new("more/c.png"), Path::new("wave.wgsl")]);
        // It can be played without the folder.
        let mut files = Files::new(Path::new(""), &pack.scripts);
        let loaded = files.load(&mut Album::packed(pack.media)).unwrap_or_else(|e| panic!("{}", files.explain(&e)));
        assert_eq!((loaded.pictures.len(), loaded.shaders.len()), (1, 1));
        // The test program itself is a program too, so it can be the start of a game.
        let made = export(&folder, None).unwrap();
        assert_eq!(made, folder.join("A_ B.exe"));
        let open = |path: &Path| Pack::find(&mut std::fs::File::open(path).unwrap());
        assert_eq!(open(&made).unwrap().unwrap().scripts, pack.scripts);
        assert_eq!(export(&folder, None).unwrap(), made, "an older one is replaced");
        // Something else is left alone.
        write("mine.exe", b"important");
        assert!(export(&folder, Some(folder.join("mine"))).unwrap_err().contains("leave it alone"));
        assert_eq!(std::fs::read(folder.join("mine.exe")).unwrap(), b"important");
        for (script, words) in [("berry Coin\n  colr 1 2 3\n", "colr"), ("berry Coin\n  picture \"../x.png\"\n", "x.png")] {
            write("more/coin.berry", script.as_bytes());
            assert!(export(&folder, None).unwrap_err().contains(words));
        }
        let outside = folder.with_extension("png");
        std::fs::write(&outside, png).unwrap();
        let name = outside.file_name().unwrap().to_string_lossy();
        write("more/coin.berry", format!("berry Coin\n  picture \"../{name}\"\n").as_bytes());
        let answer = export(&folder, None);
        std::fs::remove_file(&outside).unwrap();
        assert!(answer.unwrap_err().contains("not in the game's folder"));
        assert!(!folder.join("A_ B.exe.new").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn windows_gets_the_words_about_a_game() {
        let bytes = About { title: "Höhle 🍓", version: "1.2 beta 3", author: "" }.bytes();
        let has = |text: &str| {
            let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            bytes.windows(wide.len()).any(|w| w == wide)
        };
        assert!(has("FileDescription") && has("Höhle 🍓") && has("1.2 beta 3") && !has("CompanyName"));
        assert_eq!(u16::from_le_bytes([bytes[0], bytes[1]]) as usize, bytes.len());
        // The fixed part comes after the name, and has the version as numbers.
        assert_eq!(bytes[40..44], 0xFEEF_04BDu32.to_le_bytes());
        assert_eq!(bytes[48..56], [2, 0, 1, 0, 0, 0, 3, 0]);
        // A very long title is cut, and does not break it.
        let long = "x".repeat(100_000);
        assert!(About { title: &long, version: "", author: &long }.bytes().len() < 3000);
    }

    #[test]
    fn icons_have_the_picture_in_the_middle() {
        // Twice as wide as high: red on the left, green on the right.
        let rgba = [[255, 0, 0, 255], [0, 255, 0, 255]].concat();
        let data = icon::square(&Picture { width: 2, height: 1, rgba }, 16);
        assert_eq!(data.len(), 40 + 16 * 16 * 4 + 4 * 16);
        let at = |x: usize, y: usize| data[40 + ((15 - y) * 16 + x) * 4..][..4].to_vec();
        assert_eq!((at(0, 8), at(15, 8)), (vec![0, 0, 255, 255], vec![0, 255, 0, 255]));
        assert_eq!((at(0, 0)[3], at(8, 15)[3]), (0, 0));
    }
}
