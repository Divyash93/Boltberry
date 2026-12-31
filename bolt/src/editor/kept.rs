//! Saving that a power cut can not break, and older versions of every game.
//!
//! The versions are in the folder of the editor and not in the game, so they are still there when the
//! game's folder is lost. They hold the scripts: everything the editor does is written there.

use super::book::{Texts, difference};
use super::home::own_folder;
use super::*;
use std::io::Write;
use std::time::UNIX_EPOCH;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// So long after a version the next one is made.
const EVERY: u64 = 5 * MINUTE;
/// First words of a file with a version.
const HEAD: &str = "Boltberry version 1";

/// Writes a file so that the old one stays whole until the new one is on the disk.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Behind a link, the real file is changed and the link stays.
    let path = &path.canonicalize().unwrap_or(path.into());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".new");
    let new = path.with_file_name(name);
    let done = (|| {
        let mut file = std::fs::File::create(&new)?;
        file.write_all(bytes)?;
        file.sync_data()?;
        drop(file);
        std::fs::rename(&new, path)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

/// How long ago, in words.
pub fn ago(seconds: u64) -> String {
    let (n, word) = match seconds {
        0..MINUTE => return "just now".into(),
        MINUTE..HOUR => (seconds / MINUTE, "minute"),
        HOUR..DAY => (seconds / HOUR, "hour"),
        _ => (seconds / DAY, "day"),
    };
    format!("{n} {word}{} ago", if n == 1 { "" } else { "s" })
}

/// Which of these times stay, seen from now: all of the last two hours, then one for each hour of a
/// day, one for each day of a month, and one for each month. The oldest one of each always stays.
fn worth_keeping(times: &[u64], now: u64) -> Vec<bool> {
    let slot = |t: u64| match now.saturating_sub(t) {
        age if age < 2 * HOUR => (0, t),
        age if age < DAY => (1, t / HOUR),
        age if age < 30 * DAY => (2, t / DAY),
        _ => (3, t / (30 * DAY)),
    };
    times.iter().enumerate().map(|(i, t)| i == 0 || slot(times[i - 1]) != slot(*t)).collect()
}

/// The folder of a game that can also be only one script.
fn base_of(place: &Path) -> &Path {
    if place.is_dir() { place } else { place.parent().unwrap_or(place) }
}

/// The older versions of one game.
#[derive(Clone)]
pub struct Versions {
    folder: PathBuf,
    /// The game's folder, or its only script.
    place: PathBuf,
}

impl Versions {
    pub fn of(place: &Path) -> Option<Self> {
        Some(Self::inside(&own_folder()?.join("versions"), place))
    }

    fn inside(all: &Path, place: &Path) -> Self {
        let whole = place.canonicalize().unwrap_or(place.into());
        // Two games can have the same name in different folders.
        let mark = whole.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        let name: String = whole.file_stem().unwrap_or_default().to_string_lossy().chars().filter(|c| c.is_alphanumeric()).take(30).collect();
        Self { folder: all.join(format!("{name}-{mark:016x}")), place: place.into() }
    }

    /// When the versions were made, the oldest first.
    pub fn times(&self) -> Vec<u64> {
        let files = std::fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let mut all: Vec<u64> = files.filter_map(|f| f.file_name().to_str()?.strip_suffix(".txt")?.parse().ok()).collect();
        all.sort();
        all
    }

    fn file(&self, time: u64) -> PathBuf {
        self.folder.join(format!("{time}.txt"))
    }

    /// Paths of a version are seen from the game, so it still fits when the game is moved.
    fn short(&self, path: &Path) -> String {
        path.strip_prefix(base_of(&self.place)).unwrap_or(path).to_string_lossy().replace('\\', "/")
    }

    pub fn read(&self, time: u64, place: &Path) -> Result<Texts, String> {
        let wrong = || "This version can not be read".to_string();
        let all = std::fs::read_to_string(self.file(time)).map_err(|e| format!("I can not read this version: {e}"))?;
        let mut rest = all.strip_prefix(HEAD).and_then(|r| r.strip_prefix('\n')).ok_or_else(wrong)?;
        let base = base_of(place);
        let mut texts = Texts::new();
        while !rest.is_empty() {
            let (head, after) = rest.split_once('\n').ok_or_else(wrong)?;
            let (long, name) = head.split_once(' ').ok_or_else(wrong)?;
            let long: usize = long.parse().map_err(|_| wrong())?;
            let text = after.get(..long).ok_or_else(wrong)?;
            // Nothing outside of the game is ever written.
            if Path::new(name).components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
                return Err(wrong());
            }
            texts.insert(name.split('/').fold(base.to_path_buf(), |p, n| p.join(n)), text.into());
            rest = after[long..].strip_prefix('\n').ok_or_else(wrong)?;
        }
        if texts.is_empty() { Err(wrong()) } else { Ok(texts) }
    }

    /// Keeps these scripts, if the newest version is old enough and different.
    pub fn keep(&self, texts: &Texts, now: u64, at_once: bool) -> Result<(), String> {
        let times = self.times();
        let last = times.last().copied();
        if texts.is_empty() || !at_once && last.is_some_and(|l| now < l + EVERY) {
            return Ok(());
        }
        let mut all = format!("{HEAD}\n");
        for (path, text) in texts {
            all += &format!("{} {}\n{text}\n", text.len(), self.short(path));
        }
        if last.is_some_and(|l| std::fs::read_to_string(self.file(l)).is_ok_and(|t| t == all)) {
            return Ok(());
        }
        // The numbers go up, also when the clock of the computer goes back.
        let time = last.map_or(now, |l| now.max(l + 1));
        let done = std::fs::create_dir_all(&self.folder).and_then(|_| write(&self.file(time), all.as_bytes()));
        done.map_err(|e| format!("I can not keep an older version: {e}"))?;
        for (time, _) in times.iter().zip(worth_keeping(&times, now)).filter(|t| !t.1) {
            let _ = std::fs::remove_file(self.file(*time));
        }
        Ok(())
    }
}

/// How many lines are new and how many are gone, from the first scripts to the second ones.
pub fn lines_changed(from: &Texts, to: &Texts) -> (usize, usize) {
    let mut sum = (0, 0);
    for (_, old, new) in difference(from, to).0 {
        let mut count = std::collections::HashMap::<&str, isize>::new();
        let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
        new.lines().filter(|l| !l.trim().is_empty()).for_each(|l| *count.entry(l).or_default() += 1);
        old.lines().filter(|l| !l.trim().is_empty()).for_each(|l| *count.entry(l).or_default() -= 1);
        sum.0 += count.values().filter(|n| **n > 0).sum::<isize>() as usize;
        sum.1 += -count.values().filter(|n| **n < 0).sum::<isize>() as usize;
    }
    sum
}

/// One line in the window: when, and what is different now.
pub struct Line {
    time: u64,
    changed: Option<(usize, usize)>,
}

impl Editor {
    pub(super) fn open_versions(&mut self) {
        self.ui.leave_field();
        (self.menu, self.finder.open, self.settings) = (None, false, None);
        let (place, texts) = (&self.play.place, &self.book.texts);
        let line = |v: &Versions, time: u64| Line { time, changed: v.read(time, place).ok().map(|old| lines_changed(&old, texts)) };
        let all = self.book.versions.as_ref().map_or(Vec::new(), |v| v.times().into_iter().rev().map(|t| line(v, t)).collect());
        self.versions = Some(all);
    }

    /// The window with all older versions, in front of the page.
    pub(super) fn show_versions(&mut self) {
        let Some(all) = self.versions.take() else { return };
        let size = self.ui.size;
        let (wide, high) = (440.0f32.min(size.x - 16.0), 372.0f32.min(size.y - 16.0));
        let r = Rect::new(((size.x - wide) * 0.5).round(), ((size.y - high) * 0.42).round(), wide, high);
        self.ui.darken_texts();
        self.ui.cover_texts(r);
        self.ui.rect(Rect { at: Vec2::ZERO, size }, [10, 11, 10, 190]);
        self.ui.framed(r, PANEL, LIT);
        self.ui.strong("Older versions", r.at.x + 16.0, r.at.y + 20.0, 13.0, TEXT, Align::Left);
        let help = "Boltberry keeps the scripts of this game while you work: placed berries, levels, settings and code. Pictures and sounds are not in here. Going back can be undone with Ctrl+Z.";
        let down = self.ui.lines(help, r.at.x + 16.0, r.at.y + 42.0, TINY, wide - 32.0, DIM);
        let top = r.at.y + 42.0 + down + 6.0;
        let list = Rect::new(r.at.x + 16.0, top, wide - 32.0, r.end().y - top - 12.0);
        if all.is_empty() {
            self.ui.text("Nothing yet. The first one is kept with your next change", list.at.x, list.at.y + 14.0, SMALL, DIM, Align::Left);
        }
        let (now, mut chosen) = (now(), None);
        let down = self.ui.scroll("older versions", list, all.len() as f32 * 28.0);
        self.ui.only_in(list);
        for (i, line) in all.iter().enumerate() {
            let row = Rect::new(list.at.x, list.at.y + i as f32 * 28.0 - down, list.size.x, 26.0);
            if row.end().y < list.at.y || row.at.y > list.end().y {
                continue;
            }
            let (y, count) = (row.middle().y, |n: usize| if n == 1 { "1 line".to_string() } else { format!("{n} lines") });
            self.ui.text(&ago(now.saturating_sub(line.time)), row.at.x, y, SMALL, TEXT, Align::Left);
            let (what, can) = match line.changed {
                None => ("It can not be read".into(), false),
                Some((0, 0)) => ("The same as now".into(), false),
                Some((new, gone)) => (format!("since then {} new, {} gone", count(new), count(gone)), true),
            };
            self.ui.text(&what, row.at.x + 112.0, y, TINY, DIM, Align::Left);
            let button = Rect::new(row.end().x - 82.0, row.at.y + 2.0, 72.0, 21.0);
            if can && self.ui.sign_button(button, Some(Sign::Undo), "Go back", Style::Plain) && list.has(self.ui.mouse) {
                chosen = Some(line.time);
            }
        }
        self.ui.free();
        if let Some(time) = chosen {
            return self.later(move |e, g| e.back_to(g, time));
        }
        let cross = Rect::new(r.end().x - 28.0, r.at.y + 8.0, 20.0, 20.0);
        let away = self.ui.press.is_some() && !r.has(self.ui.mouse);
        if !self.ui.sign_button(cross, Some(Sign::Cross), "", Style::Ghost) && !away {
            self.versions = Some(all);
        }
    }

    fn back_to(&mut self, engine: &mut Engine, time: u64) {
        let Some(versions) = &self.book.versions else { return };
        // What is there now is kept too, so nothing is ever lost.
        let done = versions.keep(&self.book.texts, now(), true).and_then(|_| versions.read(time, &self.play.place));
        match done {
            Ok(texts) => {
                self.selected.clear();
                self.about = None;
                self.book.change(texts, "");
                if let Some(level) = self.level.clone() && !self.book.texts.values().any(|t| t.contains(&format!("level {level}"))) {
                    (self.level, self.level_at) = (None, 0);
                }
                self.load(engine);
                self.code = Code::default();
                self.message = format!("This is the game from {}. Ctrl+Z goes back to yours", ago(now().saturating_sub(time)));
            }
            Err(e) => self.message = e,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn folder(name: &str) -> Folder {
        let folder = std::env::temp_dir().join(format!("boltberry-kept-{}-{name}", std::process::id()));
        std::fs::create_dir_all(folder.join("game/more")).unwrap();
        Folder(folder)
    }

    #[test]
    fn a_file_is_replaced_whole_or_not_at_all() {
        let f = folder("write");
        let file = f.0.join("a.berry");
        write(&file, b"one").unwrap();
        write(&file, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "two");
        assert!(write(&f.0.join("game"), b"x").is_err(), "a folder is in the way");
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 2, "nothing is left over");
    }

    #[test]
    fn versions_come_back_as_they_were() {
        let f = folder("versions");
        let game = f.0.join("game");
        let v = Versions::inside(&f.0.join("all"), &game);
        let texts = |a: &str| Texts::from([(game.join("a.berry"), a.to_string()), (game.join("more").join("b.berry"), "ä\r\nzwei\n".into())]);
        v.keep(&texts("one"), 1000, false).unwrap();
        v.keep(&texts("two"), 1100, false).unwrap();
        assert_eq!(v.times(), [1000], "too soon");
        v.keep(&texts("one"), 2000, false).unwrap();
        assert_eq!(v.times(), [1000], "nothing changed");
        v.keep(&texts("two"), 2000, false).unwrap();
        v.keep(&texts("three"), 1500, true).unwrap();
        assert_eq!(v.times(), [1000, 2000, 2001]);
        assert_eq!(v.read(1000, &game).unwrap(), texts("one"));
        assert_eq!(v.read(2001, &game).unwrap(), texts("three"));
        std::fs::write(v.file(5), format!("{HEAD}\n3 ../x.berry\none\n")).unwrap();
        assert!(v.read(5, &game).is_err() && v.read(77, &game).is_err());
        assert_ne!(v.folder, Versions::inside(&f.0.join("all"), &f.0).folder);
    }

    #[test]
    fn old_versions_get_fewer() {
        let now = 1000 * DAY;
        let times: Vec<u64> = (0..100 * 24 * 12).rev().map(|n| now - n * EVERY).collect();
        let keep = worth_keeping(&times, now);
        let of = |from: u64, to: u64| times.iter().zip(&keep).filter(|(t, k)| **k && (from..to).contains(&(now - **t))).count();
        assert_eq!(of(0, 2 * HOUR), 24);
        assert!((22..=23).contains(&of(2 * HOUR, DAY)));
        assert!((29..=30).contains(&of(DAY, 30 * DAY)));
        assert!((2..=4).contains(&of(30 * DAY, 200 * DAY)));
        assert!(keep[0]);
        assert_eq!((ago(5), ago(60), ago(7300), ago(3 * DAY)), ("just now".into(), "1 minute ago".into(), "2 hours ago".into(), "3 days ago".into()));
    }

    #[test]
    fn counts_changed_lines() {
        let t = |s: &str| Texts::from([(PathBuf::from("a"), s.to_string())]);
        assert_eq!(lines_changed(&t("a\nb\n\nc"), &t("a\nc\nd\ne")), (2, 1));
        assert_eq!(lines_changed(&t("a"), &t("a")), (0, 0));
    }
}
