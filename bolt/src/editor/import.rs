//! Taking whole projects into the games folder: out of a .zip file, or from a folder anywhere.
//!
//! The project that it comes from is only read. A project in the games folder is never written over.

use super::home::{find_games, is_script};
use super::*;
use flate2::{Crc, read::DeflateDecoder};
use std::io::Read;
use std::sync::mpsc::{Receiver, channel};

/// More than this is not a game, but a whole disk that was chosen by mistake.
const MOST_FILES: usize = 50_000;
const MOST_BYTES: u64 = 4 << 30;

/// Where the bytes of a file are.
enum From {
    Disk(PathBuf),
    /// The file in the .zip with this number.
    Zip(usize),
}

/// A file of a project: its folders and its name, and where to get it.
struct Item {
    name: Vec<String>,
    from: From,
}

/// A project that is being copied on the side.
pub struct Importing {
    pub name: String,
    done: Receiver<Result<Vec<PathBuf>, String>>,
}

impl Importing {
    pub fn start(from: PathBuf, base: PathBuf) -> Self {
        let (give, done) = channel();
        let name = from.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
        std::thread::spawn(move || give.send(import(&from, &base)));
        Self { name, done }
    }

    /// The new projects, when they are all there.
    pub fn ready(&self) -> Option<Result<Vec<PathBuf>, String>> {
        self.done.try_recv().ok()
    }
}

pub fn is_zip(path: &Path) -> bool {
    path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Copies all projects in a .zip or a folder into `base`. Gives back where they are now.
pub fn import(from: &Path, base: &Path) -> Result<Vec<PathBuf>, String> {
    let from = &std::path::absolute(from).unwrap_or(from.into());
    let base = &std::path::absolute(base).unwrap_or(base.into());
    let name = if from.is_dir() { from.file_name() } else { from.file_stem() };
    let name = name.map_or("Game".into(), |n| n.to_string_lossy().to_string());
    if !from.is_dir() && !is_zip(from) {
        return Err(format!("I can import a folder or a .zip file, not {name}"));
    }
    let same = |a: &Path, b: &Path| a.canonicalize().ok().is_some_and(|a| b.canonicalize().is_ok_and(|b| a == b));
    if from.is_dir() && (same(from, base) || from.parent().is_some_and(|p| same(p, base)) && !find_games(base).iter().all(|g| !same(g, from))) {
        return Err(format!("{name} is in your games folder already"));
    }
    let mut zip = None;
    let items = if from.is_dir() {
        let mut items = Vec::new();
        let mut bytes = 0;
        collect(from, &mut Vec::new(), &mut items, &mut bytes)?;
        items
    } else {
        let zip = zip.insert(Zip::open(from)?);
        let wanted = |(i, file): (usize, &Packed)| Some(Item { name: names(&file.name)?, from: From::Zip(i) });
        zip.files.iter().enumerate().filter_map(wanted).collect()
    };

    let projects = projects(&items);
    if projects.is_empty() {
        return Err(match other_engine(&items) {
            Some(engine) => format!("{name} is a {engine} project. Boltberry can not read its scripts, but you can drop its pictures and sounds into a game here"),
            None => format!("There is no Boltberry game in {name}. A game has at least one .berry file"),
        });
    }
    std::fs::create_dir_all(base).map_err(|e| format!("I can not write into {}: {e}", base.display()))?;
    let mut made = Vec::new();
    for top in projects {
        let title = pack::safe_name(top.last().unwrap_or(&name));
        let inside = items.iter().filter(|i| i.name.starts_with(&top)).map(|i| (&i.name[top.len()..], &i.from));
        // First under another name, so there is never half a project in the list.
        let half = base.join(format!(".importing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&half);
        let done = inside.map(|(name, from)| write(from, zip.as_ref(), &half.join(name.iter().collect::<PathBuf>()))).collect::<Result<(), String>>();
        let done = done.and_then(|_| {
            let mut to = base.join(&title);
            for n in 2.. {
                if !to.exists() {
                    break;
                }
                to = base.join(format!("{title} {n}"));
            }
            std::fs::rename(&half, &to).map_err(|e| format!("I can not write {}: {e}", to.display()))?;
            Ok(to)
        });
        match done {
            Ok(to) => made.push(to),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&half);
                return Err(e);
            }
        }
    }
    Ok(made)
}

fn write(from: &From, zip: Option<&Zip>, to: &Path) -> Result<(), String> {
    let wrong = |e: std::io::Error| format!("I can not copy {}: {e}", to.file_name().unwrap_or_default().display());
    to.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(wrong)?;
    match from {
        From::Disk(file) => std::fs::copy(file, to).map(drop).map_err(wrong),
        From::Zip(i) => std::fs::write(to, zip.ok_or("There is no .zip")?.read(*i)?).map_err(wrong),
    }
}

/// Files that belong to the computer or to other tools, and programs: a game does not need them,
/// and nobody should get a program with a game without knowing it.
fn left_out(name: &str) -> bool {
    let low = name.to_lowercase();
    let ending = low.rsplit_once('.').map_or("", |n| n.1);
    low.starts_with('.')
        || ["__macosx", "thumbs.db", "desktop.ini"].contains(&low.as_str())
        || ["exe", "dll", "com", "scr", "msi", "bat", "cmd", "ps1", "vbs", "js", "lnk", "url", "reg", "hta"].contains(&ending)
}

fn collect(folder: &Path, before: &mut Vec<String>, items: &mut Vec<Item>, bytes: &mut u64) -> Result<(), String> {
    let wrong = |e| format!("I can not read {}: {e}", folder.display());
    for entry in std::fs::read_dir(folder).map_err(wrong)? {
        let entry = entry.map_err(wrong)?;
        let name = entry.file_name().to_string_lossy().to_string();
        // Links are not followed: they can lead anywhere, also in a circle.
        let kind = entry.file_type().map_err(wrong)?;
        if left_out(&name) || kind.is_symlink() {
            continue;
        }
        before.push(name);
        if kind.is_dir() {
            collect(&entry.path(), before, items, bytes)?;
        } else {
            *bytes += entry.metadata().map_or(0, |m| m.len());
            items.push(Item { name: before.clone(), from: From::Disk(entry.path()) });
            if items.len() > MOST_FILES || *bytes > MOST_BYTES {
                return Err("This folder is too big for one game. Choose the folder of the game itself".into());
            }
        }
        before.pop();
    }
    Ok(())
}

/// The folders and the name of a file in a .zip. None if it is not wanted, or if it could lead out
/// of the folder.
fn names(name: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = name.split(['/', '\\']).filter(|p| !matches!(*p, "" | ".")).collect();
    let fine = |p: &&str| !left_out(p) && allowed(p);
    let folder = name.ends_with(['/', '\\']);
    (!folder && !name.starts_with(['/', '\\']) && !parts.is_empty() && parts.iter().all(fine)).then(|| parts.iter().map(|p| p.to_string()).collect())
}

/// If Windows can have a file with this name.
fn allowed(name: &str) -> bool {
    let end = |c| c == '.' || c == ' ';
    // Longer names are cut there.
    let start: String = name.chars().take(60).collect();
    let start = start.trim_end_matches(end);
    !name.ends_with(end) && !name.contains([':', '*', '?', '"', '<', '>', '|']) && pack::safe_name(start) == start
}

/// The folders that are games: those with a script that are not inside of another one.
fn projects(items: &[Item]) -> Vec<Vec<String>> {
    let scripts = items.iter().filter(|i| i.name.last().is_some_and(|n| is_script(Path::new(n))));
    let mut folders: Vec<&[String]> = scripts.map(|i| &i.name[..i.name.len() - 1]).collect();
    folders.sort_by_key(|f| f.len());
    let mut found: Vec<Vec<String>> = Vec::new();
    for folder in folders {
        if !found.iter().any(|f| folder.starts_with(f)) {
            found.push(folder.to_vec());
        }
    }
    // A game can have its scripts in a folder of their own, next to its pictures. Then the folder
    // around both is the game. With one game alone that is easy to see.
    if let [only] = &mut found[..]
        && only.last().is_some_and(|n| ["scripts", "script", "src", "code"].contains(&n.to_lowercase().as_str()))
    {
        only.pop();
    }
    found.sort();
    found
}

/// The name of the engine that a project was made with, if it can be seen.
fn other_engine(items: &[Item]) -> Option<&'static str> {
    items.iter().find_map(|item| {
        let name = item.name.last()?.to_lowercase();
        let ending = name.rsplit_once('.').map_or("", |n| n.1);
        Some(match ending {
            "godot" | "gd" | "tscn" => "Godot",
            "unity" => "Unity",
            "yyp" | "gmx" => "GameMaker",
            "uproject" => "Unreal",
            "c3proj" => "Construct",
            _ if name == "main.lua" => "LÖVE",
            _ => return None,
        })
    })
}

/// A file inside of a .zip.
struct Packed {
    name: String,
    /// How it is packed: 0 is not at all, 8 is the usual way.
    way: u16,
    secret: bool,
    check: u32,
    small: usize,
    size: usize,
    /// Where its own head begins.
    at: usize,
}

pub struct Zip {
    bytes: Vec<u8>,
    files: Vec<Packed>,
}

impl Zip {
    fn open(path: &Path) -> Result<Self, String> {
        let wrong = |e| format!("I can not read {}: {e}", path.display());
        if std::fs::metadata(path).map_err(wrong)?.len() > MOST_BYTES {
            return Err("This .zip file is too big for one game".into());
        }
        Self::new(std::fs::read(path).map_err(wrong)?)
    }

    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        let files = Self::list(&bytes).ok_or("This .zip file is damaged, or it is of a kind that I do not know. Unpack it, and import the folder")?;
        if files.len() > MOST_FILES || files.iter().map(|f| f.size as u64).sum::<u64>() > MOST_BYTES {
            return Err("This .zip file is too big for one game".into());
        }
        Ok(Self { bytes, files })
    }

    /// The list of all files, which stands at the end.
    fn list(bytes: &[u8]) -> Option<Vec<Packed>> {
        // Behind the end there can be a remark of up to 65535 letters.
        let last = bytes.len().checked_sub(22)?;
        let end = (last.saturating_sub(65535)..=last).rev().find(|at| bytes[*at..].starts_with(b"PK\x05\x06"))?;
        let count = short(bytes, end + 10)?;
        let mut at = long(bytes, end + 16)?;
        let mut files = Vec::new();
        for _ in 0..count {
            if !bytes.get(at..)?.starts_with(b"PK\x01\x02") {
                return None;
            }
            let [name, extra, remark] = [28, 30, 32].map(|n| short(bytes, at + n));
            let (name, more) = (name? as usize, extra? as usize + remark? as usize);
            files.push(Packed {
                name: String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name)?).to_string(),
                secret: short(bytes, at + 8)? & 1 == 1,
                way: short(bytes, at + 10)?,
                check: long(bytes, at + 16)? as u32,
                small: long(bytes, at + 20)?,
                size: long(bytes, at + 24)?,
                at: long(bytes, at + 42)?,
            });
            at += 46 + name + more;
        }
        Some(files)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|f| &*f.name)
    }

    pub fn read(&self, i: usize) -> Result<Vec<u8>, String> {
        let file = &self.files[i];
        if file.secret {
            return Err("This .zip file has a password. Unpack it, and import the folder".into());
        }
        let damaged = || format!("{} is damaged in this .zip file", file.name);
        let packed = || {
            let head = self.bytes.get(file.at..).filter(|h| h.starts_with(b"PK\x03\x04"))?;
            let from = 30 + short(head, 26)? as usize + short(head, 28)? as usize;
            head.get(from..from.checked_add(file.small)?)
        };
        let packed = packed().ok_or_else(damaged)?;
        let mut out = Vec::new();
        match file.way {
            0 => out.extend(packed),
            // Not more than it says, or a small file could fill the whole memory.
            8 => drop(DeflateDecoder::new(packed).take(file.size as u64 + 1).read_to_end(&mut out).map_err(|_| damaged())?),
            _ => return Err("This .zip file is packed in a way that I do not know. Unpack it, and import the folder".into()),
        }
        let mut check = Crc::new();
        check.update(&out);
        if out.len() != file.size || check.sum() != file.check { Err(damaged()) } else { Ok(out) }
    }
}

fn short(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(*bytes.get(at..at + 2)?.as_array()?))
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(*bytes.get(at..at + 4)?.as_array()?) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A .zip like other programs write it.
    fn zip(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut all, mut list) = (Vec::new(), Vec::new());
        for (i, (name, text)) in files.iter().enumerate() {
            let mut check = Crc::new();
            check.update(text.as_bytes());
            let mut pack = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            pack.write_all(text.as_bytes()).unwrap();
            let (way, data) = if i % 2 == 0 { (8u16, pack.finish().unwrap()) } else { (0, text.as_bytes().to_vec()) };
            let mut middle = Vec::new();
            middle.extend([20, 0, 0, 0]);
            middle.extend(way.to_le_bytes());
            middle.extend([0; 4]);
            middle.extend(check.sum().to_le_bytes());
            middle.extend((data.len() as u32).to_le_bytes());
            middle.extend((text.len() as u32).to_le_bytes());
            middle.extend((name.len() as u16).to_le_bytes());
            middle.extend([0; 2]);
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&middle);
            list.extend([0; 10]);
            list.extend((all.len() as u32).to_le_bytes());
            list.extend(name.as_bytes());
            all.extend(b"PK\x03\x04");
            all.extend(&middle);
            all.extend(name.as_bytes());
            all.extend(data);
        }
        let (count, at) = (files.len() as u16, all.len() as u32);
        all.extend(&list);
        all.extend(b"PK\x05\x06\0\0\0\0");
        all.extend([count, count].map(u16::to_le_bytes).concat());
        all.extend((list.len() as u32).to_le_bytes());
        all.extend(at.to_le_bytes());
        all.extend([0; 2]);
        all
    }

    fn there(folder: &Path) -> Vec<String> {
        let mut items = Vec::new();
        collect(folder, &mut Vec::new(), &mut items, &mut 0).unwrap();
        let mut names: Vec<String> = items.iter().map(|i| i.name.join("/")).collect();
        names.sort();
        names
    }

    fn place(name: &str) -> PathBuf {
        let all = std::env::temp_dir().join(format!("boltberry-import-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        std::fs::create_dir_all(all.join("games")).unwrap();
        all
    }

    #[test]
    fn a_zip_becomes_a_project() {
        let all = place("zip");
        let (file, games) = (all.join("Space.zip"), all.join("games"));
        let bytes = zip(&[
            ("Space/", ""),
            ("Space/game.berry", "game\n"),
            ("Space/deep/level.berry", "berry A\n"),
            ("Space\\art\\a.png", "picture"),
            ("Space/virus.exe", "no"),
            ("Space/.git/config", "no"),
            ("Space/../../bad.berry", "no"),
            ("/bad.berry", "no"),
            ("C:/bad.berry", "no"),
            ("Space/con.berry", "no"),
            ("Space/a.berry:b", "no"),
            (&("Space/".to_string() + &"x".repeat(70) + ".exe"), "no"),
        ]);
        std::fs::write(&file, &bytes).unwrap();
        assert_eq!(import(&file, &games).unwrap(), [games.join("Space")]);
        assert_eq!(there(&games), ["Space/art/a.png", "Space/deep/level.berry", "Space/game.berry"]);
        assert_eq!(std::fs::read_to_string(games.join("Space/deep/level.berry")).unwrap(), "berry A\n");
        // A second time it is a second project, and the first one stays as it is.
        std::fs::write(games.join("Space/game.berry"), "game\n  title \"Mine\"\n").unwrap();
        assert_eq!(import(&file, &games).unwrap(), [games.join("Space 2")]);
        assert!(std::fs::read_to_string(games.join("Space/game.berry")).unwrap().contains("Mine"));

        // Files without a folder get the name of the .zip.
        std::fs::write(all.join("Flat one.zip"), zip(&[("main.berry", "game\n")])).unwrap();
        assert_eq!(import(&all.join("Flat one.zip"), &games).unwrap(), [games.join("Flat one")]);

        // Damaged ones say so and leave nothing.
        let before = there(&games);
        let mut bad = bytes.clone();
        let at = bad.windows(5).position(|w| w == b"berry").unwrap() + 7;
        bad[at] ^= 0x55;
        for bad in [bad, bytes[..bytes.len() - 30].to_vec(), bytes[..200].to_vec(), Vec::new(), b"PK\x05\x06".to_vec()] {
            std::fs::write(&file, bad).unwrap();
            assert!(import(&file, &games).unwrap_err().contains("damaged"));
        }
        assert_eq!(there(&games), before);
        std::fs::remove_dir_all(all).unwrap();
    }

    #[test]
    fn strange_zips_never_stop_the_program() {
        let good = zip(&[("a/game.berry", "game\n  size 10 10\n"), ("a/b.png", "1234567890")]);
        for at in 0..good.len() {
            for new in [0, 1, 0x7F, 0xFF] {
                let mut bytes = good.clone();
                bytes[at] = new;
                if let Ok(zip) = Zip::new(bytes) {
                    (0..zip.files.len()).for_each(|i| drop(zip.read(i)));
                }
            }
        }
    }

    #[test]
    fn a_folder_becomes_a_project() {
        let all = place("folder");
        let games = all.join("games");
        let write = |name: &str| {
            let file = all.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, name).unwrap();
        };
        ["from/One/game.berry", "from/One/a.png", "from/One/One.exe", "from/Two/game.bolt", "from/readme.txt"].into_iter().for_each(write);
        assert_eq!(import(&all.join("from/One"), &games).unwrap(), [games.join("One")]);
        assert_eq!(there(&games.join("One")), ["a.png", "game.berry"]);
        // The one it comes from stays.
        assert!(all.join("from/One/One.exe").is_file() && all.join("from/One/a.png").is_file());
        // A folder with many games.
        assert_eq!(import(&all.join("from"), &games).unwrap(), [games.join("One 2"), games.join("Two")]);
        // Scripts in a folder of their own.
        ["Cave/scripts/game.berry", "Cave/art/a.png"].into_iter().for_each(write);
        assert_eq!(import(&all.join("Cave"), &games).unwrap(), [games.join("Cave")]);
        assert_eq!(there(&games.join("Cave")), ["art/a.png", "scripts/game.berry"]);

        for inside in [&games, &games.join("One")] {
            assert!(import(inside, &games).unwrap_err().contains("already"));
        }
        write("else/project.godot");
        assert!(import(&all.join("else"), &games).unwrap_err().contains("Godot project"));
        write("empty/a.txt");
        assert!(import(&all.join("empty"), &games).unwrap_err().contains("no Boltberry game"));
        assert!(import(&all.join("empty/a.txt"), &games).is_err() && import(&all.join("nothing"), &games).is_err());
        std::fs::remove_dir_all(all).unwrap();
    }
}
