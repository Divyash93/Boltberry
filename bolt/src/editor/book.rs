//! All scripts of a game, with one undo for everything and saving that never loses work.

use crate::files::Files;
use std::collections::{BTreeMap, BTreeSet};
use super::kept::{self, Versions};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

pub type Texts = BTreeMap<PathBuf, String>;

/// Seconds between a change and saving it, so typing does not save every letter.
const WAIT: f32 = 0.4;
/// Changes of the same thing that follow each other this fast are undone together.
const TOGETHER: f32 = 1.0;
const MOST_UNDO: usize = 2000;

/// For every changed file the text before and after. None when there is no such file.
pub struct Change(pub Vec<(PathBuf, Option<String>, Option<String>)>);

#[derive(Default)]
pub struct Book {
    place: PathBuf,
    pub texts: Texts,
    /// What the files on the disk had in them when we last looked.
    disk: Texts,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// What was changed last, and how long the next change still belongs to it.
    group: Option<(String, f32)>,
    wait: Option<f32>,
    /// Where older versions are kept, if they are.
    pub versions: Option<Versions>,
    /// A save that runs next to everything else, and the texts it writes.
    saving: Option<(JoinHandle<Stored>, Texts)>,
    /// Why such a save did not work, if nobody was told yet.
    untold: Option<String>,
}

/// What became of a save.
struct Stored {
    /// What the files have in them now.
    disk: Texts,
    /// Nothing was written, because another program changed something.
    outside: bool,
    /// All files are written.
    done: bool,
    error: Option<String>,
}

impl Stored {
    /// Writes what is different.
    fn write(mut disk: Texts, texts: &Texts, versions: Option<&Versions>) -> Self {
        // Saving goes on without it, but the reason is told at the end.
        let kept = versions.and_then(|v| v.keep(&disk, kept::now(), false).err());
        for (name, _, new) in difference(&disk, texts).0 {
            let done = match &new {
                Some(text) => kept::write(&name, text.as_bytes()),
                None => std::fs::remove_file(&name),
            };
            if let Err(e) = done {
                let error = Some(format!("I can not save {}: {e}", name.display()));
                return Self { disk, outside: false, done: false, error };
            }
            match new {
                Some(text) => disk.insert(name, text),
                None => disk.remove(&name),
            };
        }
        Self { disk, outside: false, done: true, error: kept }
    }

    /// The same, but only if no other program changed anything.
    fn write_if_same(place: &Path, disk: Texts, texts: &Texts, versions: Option<&Versions>) -> Self {
        match Files::texts(place) {
            Ok(found) if found == disk => Self::write(disk, texts, versions),
            Ok(_) => Self { disk, outside: true, done: false, error: None },
            Err(e) => Self { disk, outside: false, done: false, error: Some(e) },
        }
    }
}

pub fn difference(old: &Texts, new: &Texts) -> Change {
    let names: BTreeSet<_> = old.keys().chain(new.keys()).collect();
    let changed = names.into_iter().filter(|n| old.get(*n) != new.get(*n));
    Change(changed.map(|n| (n.clone(), old.get(n).cloned(), new.get(n).cloned())).collect())
}

impl Book {
    pub fn read(place: &Path) -> Result<Self, String> {
        let texts = Files::texts(place)?;
        Ok(Self { place: place.into(), disk: texts.clone(), texts, ..Default::default() })
    }

    /// Takes these texts as the new ones. Changes with the same group become one step for undo.
    pub fn change(&mut self, new: Texts, group: &str) {
        let Change(files) = difference(&self.texts, &new);
        if files.is_empty() {
            return;
        }
        let same = self.group.as_ref().is_some_and(|g| g.0 == group);
        match self.undo.last_mut() {
            Some(last) if same && last.0.iter().map(|f| &f.0).eq(files.iter().map(|f| &f.0)) => {
                for (old, new) in last.0.iter_mut().zip(files) {
                    old.2 = new.2;
                }
            }
            _ => self.undo.push(Change(files)),
        }
        if self.undo.len() > MOST_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.texts = new;
        self.group = (!group.is_empty()).then(|| (group.into(), TOGETHER));
        self.wait = Some(WAIT);
    }

    /// How many steps can be undone.
    pub fn steps(&self) -> usize {
        self.undo.len()
    }

    /// The next change is a new step for undo.
    pub fn end_group(&mut self) {
        self.group = None;
    }

    /// Goes back one step, or forward again. Gives back the file that changed, and where.
    pub fn go(&mut self, back: bool) -> Option<(PathBuf, usize)> {
        let change = if back { &mut self.undo } else { &mut self.redo }.pop()?;
        for (name, old, new) in &change.0 {
            match if back { old } else { new } {
                Some(text) => self.texts.insert(name.clone(), text.clone()),
                None => self.texts.remove(name),
            };
        }
        let (name, old, new) = &change.0[0];
        let (from, to) = if back { (new, old) } else { (old, new) };
        let place = end_of_change(from.as_deref().unwrap_or(""), to.as_deref().unwrap_or(""));
        let found = (name.clone(), place);
        if back { &mut self.redo } else { &mut self.undo }.push(change);
        self.group = None;
        self.wait = Some(WAIT);
        Some(found)
    }

    /// Lets time pass. True when it is time to save.
    pub fn tick(&mut self, dt: f32) -> bool {
        if let Some((_, left)) = &mut self.group {
            *left -= dt;
            if *left <= 0.0 {
                self.group = None;
            }
        }
        if let Some(wait) = &mut self.wait {
            *wait -= dt;
        }
        self.wait.is_some_and(|w| w <= 0.0)
    }

    /// Takes over what another program changed. Undo brings the text from before back.
    pub fn look(&mut self) -> Result<bool, String> {
        self.finish();
        let found = Files::texts(&self.place)?;
        let Change(other) = difference(&self.disk, &found);
        if other.is_empty() {
            return Ok(false);
        }
        let mut new = self.texts.clone();
        for (name, _, text) in other {
            match text {
                Some(text) => new.insert(name, text),
                None => new.remove(&name),
            };
        }
        let wait = self.wait;
        self.change(new, "outside");
        // Only our own changes must be saved.
        self.wait = wait;
        self.disk = found;
        Ok(true)
    }

    /// Writes all changed files. What another program wrote in the meantime is never lost:
    /// it is taken over instead, and then the result is true.
    pub fn save(&mut self) -> Result<bool, String> {
        self.finish();
        if self.wait.is_none() {
            return Ok(false);
        }
        self.wait = Some(1.0); // If it does not work, it is tried again after this.
        let other = self.look()?;
        let stored = Stored::write(std::mem::take(&mut self.disk), &self.texts, self.versions.as_ref());
        self.disk = stored.disk;
        if stored.done {
            self.wait = None;
        }
        stored.error.map_or(Ok(other), Err)
    }

    /// Like `save`, but nobody has to wait for the disk. `saved` tells when it is done.
    pub fn save_soon(&mut self) {
        if self.wait.is_none() || self.saving.is_some() {
            return;
        }
        self.wait = Some(1.0);
        let (place, disk, texts, versions) = (self.place.clone(), self.disk.clone(), self.texts.clone(), self.versions.clone());
        let thread = std::thread::spawn(move || Stored::write_if_same(&place, disk, &texts, versions.as_ref()));
        self.saving = Some((thread, self.texts.clone()));
    }

    /// While this is true, the files on the disk may be newer than we know.
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// What `save` would have said, once after each `save_soon`.
    pub fn saved(&mut self) -> Option<Result<bool, String>> {
        if let Some(why) = self.untold.take() {
            return Some(Err(why));
        }
        if !self.saving.as_ref()?.0.is_finished() {
            return None;
        }
        let outside = self.finish();
        // `save` knows what to do about other programs.
        Some(if outside { self.save() } else { self.untold.take().map_or(Ok(false), Err) })
    }

    /// Waits for a save that still runs. True if it did nothing because of another program.
    fn finish(&mut self) -> bool {
        let Some((thread, texts)) = self.saving.take() else { return false };
        let Ok(stored) = thread.join() else {
            self.untold = Some("Saving stopped by itself. I try it again".into());
            return false;
        };
        self.disk = stored.disk;
        // What was changed in the meantime still has to be saved.
        if stored.done && self.texts == texts {
            self.wait = None;
        }
        self.untold = stored.error;
        stored.outside
    }
}

/// Where the changed part ends in the new text.
fn end_of_change(old: &str, new: &str) -> usize {
    let same_start = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - same_start;
    let same_end = old.bytes().rev().zip(new.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
    let mut end = new.len() - same_end;
    while !new.is_char_boundary(end) {
        end += 1;
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder for one test that is gone afterwards.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("boltberry-test-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn has(&self, name: &str) -> Option<String> {
            std::fs::read_to_string(self.0.join(name)).ok()
        }

        fn write(&self, name: &str, text: &str) {
            std::fs::write(self.0.join(name), text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn with(book: &Book, folder: &Folder, name: &str, text: Option<&str>) -> Texts {
        let mut texts = book.texts.clone();
        match text {
            Some(text) => texts.insert(folder.0.join(name), text.into()),
            None => texts.remove(&folder.0.join(name)),
        };
        texts
    }

    #[test]
    fn saves_changes_new_files_and_removed_files_and_undoes_them() {
        let f = Folder::new("book");
        f.write("a.berry", "one");
        f.write("b.berry", "two");
        let mut b = Book::read(&f.0).unwrap();
        b.change(with(&b, &f, "a.berry", Some("one more")), "");
        assert_eq!(f.has("a.berry").unwrap(), "one", "saving waits a moment");
        assert!(!b.tick(0.1) && b.tick(0.4));
        let mut both = with(&b, &f, "c.berry", Some("new"));
        both.remove(&f.0.join("b.berry"));
        b.change(both, "");
        assert_eq!(b.save(), Ok(false));
        assert_eq!(["a.berry", "b.berry", "c.berry"].map(|n| f.has(n)), [Some("one more".into()), None, Some("new".into())]);
        assert!(!b.tick(9.0));
        b.go(true);
        b.save().unwrap();
        assert_eq!(["a.berry", "b.berry", "c.berry"].map(|n| f.has(n)), [Some("one more".into()), Some("two".into()), None]);
        assert_eq!(b.go(true), Some((f.0.join("a.berry"), 3)));
        assert!(b.go(true).is_none());
        assert!(b.go(false).is_some() && b.go(false).is_some() && b.go(false).is_none());
        b.save().unwrap();
        assert_eq!(f.has("c.berry").unwrap(), "new");
    }

    /// Waits for `save_soon`.
    fn end(b: &mut Book) -> Result<bool, String> {
        loop {
            if let Some(done) = b.saved() {
                return done;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    #[test]
    fn saving_can_run_next_to_new_changes() {
        let f = Folder::new("soon");
        f.write("a.berry", "one");
        let mut b = Book::read(&f.0).unwrap();
        b.save_soon();
        assert!(!b.is_saving() && b.saved().is_none(), "there is nothing to save");
        b.change(with(&b, &f, "a.berry", Some("two")), "");
        b.save_soon();
        // This one comes too late for it, so it is still to be saved.
        b.change(with(&b, &f, "a.berry", Some("three")), "");
        assert_eq!(end(&mut b), Ok(false));
        assert_eq!(f.has("a.berry").unwrap(), "two");
        assert!(b.tick(0.5));
        b.save_soon();
        assert_eq!(end(&mut b), Ok(false));
        assert_eq!(f.has("a.berry").unwrap(), "three");
        assert!(!b.tick(9.0) && !b.is_saving());
        // Our own save never looks like another program.
        b.change(with(&b, &f, "a.berry", Some("four")), "");
        b.save_soon();
        assert_eq!(b.look(), Ok(false));
        assert_eq!((f.has("a.berry").unwrap().as_str(), b.steps()), ("four", 3));
        // The last save waits for the one before it.
        b.change(with(&b, &f, "a.berry", Some("five")), "");
        b.save_soon();
        b.change(with(&b, &f, "a.berry", Some("six")), "");
        assert_eq!(b.save(), Ok(false));
        assert_eq!(f.has("a.berry").unwrap(), "six");
    }

    #[test]
    fn saving_next_to_everything_keeps_what_another_program_wrote() {
        let f = Folder::new("soon-outside");
        f.write("a.berry", "old");
        let mut b = Book::read(&f.0).unwrap();
        b.change(with(&b, &f, "a.berry", Some("mine")), "");
        f.write("a.berry", "theirs");
        b.save_soon();
        assert_eq!(end(&mut b), Ok(true));
        assert_eq!((f.has("a.berry").unwrap().as_str(), b.texts[&f.0.join("a.berry")].as_str()), ("theirs", "theirs"));
        b.go(true);
        b.save_soon();
        assert_eq!(end(&mut b), Ok(false));
        assert_eq!(f.has("a.berry").unwrap(), "mine");
        // A folder in the place of the file: it can not be written, and the reason is told.
        b.change(with(&b, &f, "b.berry", Some("new")), "");
        std::fs::create_dir_all(f.0.join("b.berry.new")).unwrap();
        b.save_soon();
        assert!(end(&mut b).unwrap_err().contains("I can not save"));
        std::fs::remove_dir_all(f.0.join("b.berry.new")).unwrap();
        assert!(b.tick(1.1), "it is tried again");
        b.save_soon();
        assert_eq!((end(&mut b), f.has("b.berry").unwrap().as_str()), (Ok(false), "new"));
    }

    #[test]
    fn quick_changes_of_one_thing_are_one_step() {
        let f = Folder::new("group");
        f.write("a.berry", "0");
        let mut b = Book::read(&f.0).unwrap();
        for i in 1..5 {
            b.change(with(&b, &f, "a.berry", Some(&i.to_string())), "size");
            b.tick(0.5);
        }
        b.tick(1.0);
        b.change(with(&b, &f, "a.berry", Some("5")), "size");
        b.change(with(&b, &f, "a.berry", Some("6")), "color");
        let text = |b: &Book| b.texts[&f.0.join("a.berry")].clone();
        let mut seen = Vec::new();
        while b.go(true).is_some() {
            seen.push(text(&b));
        }
        assert_eq!(seen, ["5", "4", "0"]);
    }

    #[test]
    fn what_another_program_wrote_is_never_lost() {
        let f = Folder::new("outside");
        f.write("a.berry", "old");
        f.write("b.berry", "b");
        let mut b = Book::read(&f.0).unwrap();
        assert_eq!(b.look(), Ok(false));
        b.change(with(&b, &f, "a.berry", Some("mine")), "");
        b.change(with(&b, &f, "b.berry", Some("mine too")), "");
        f.write("a.berry", "theirs");
        assert_eq!(b.save(), Ok(true));
        assert_eq!((f.has("a.berry").unwrap().as_str(), f.has("b.berry").unwrap().as_str()), ("theirs", "mine too"));
        // Ours can still be brought back.
        b.go(true);
        b.save().unwrap();
        assert_eq!(f.has("a.berry").unwrap(), "mine");
    }

    #[test]
    fn finds_the_end_of_a_change() {
        assert_eq!(end_of_change("abc", "abXYc"), 4);
        assert_eq!(end_of_change("abXYc", "abc"), 2);
        assert_eq!(end_of_change("aaa", "aa"), 2);
        assert_eq!(end_of_change("ü", "ä"), 2);
        assert_eq!(end_of_change("", ""), 0);
    }
}
