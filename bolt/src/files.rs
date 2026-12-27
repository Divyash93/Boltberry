//! Finds and reads the files of a game: scripts, pictures and sounds.

use boltberry::{Clip, FontFile, Frames, Picture, Song, Vec2, shaders::check};
use boltberry_bones::{Character, Skeleton};
use boltberry_video::{Frame, Kind, Settings, Video};
use boltberry_script::{Error, Program, Sound};
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// The script files of a game: one file, or all in a folder.
pub struct Files {
    place: PathBuf,
    pub paths: Vec<PathBuf>,
    pub texts: Vec<String>,
    /// The picture, sound and music files that the scripts use.
    pub used: Vec<PathBuf>,
}

/// Files that were read before, so that a change in a script does not read them all again.
#[derive(Default)]
pub struct Album {
    pictures: Shelf<(PathBuf, [u32; 2]), Arc<Frames>>,
    clips: Shelf<PathBuf, Clip>,
    songs: Shelf<PathBuf, Song>,
    shaders: Shelf<PathBuf, String>,
    fonts: Shelf<PathBuf, FontFile>,
    ready: HashMap<String, Clip>,
    /// With the time of every file that belongs to it.
    rigs: HashMap<PathBuf, (Stamp, Arc<Rig>)>,
    films: Shelf<PathBuf, Arc<Film>>,
    /// The files of a finished game. Then nothing is read from the disk.
    packed: Option<HashMap<PathBuf, Vec<u8>>>,
}

impl Album {
    /// For a game that has its files with it.
    pub fn packed(files: HashMap<PathBuf, Vec<u8>>) -> Self {
        Self { packed: Some(files), ..Self::default() }
    }
}

/// The ending was `.bolt` at first. Such games still work.
pub fn is_script(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "berry" || e == "bolt")
}

/// A character with bones, and the pictures it is made of.
pub struct Rig {
    pub skeleton: Arc<Skeleton>,
    /// Each with true if it may be made smooth.
    pub pages: Vec<(Picture, bool)>,
    /// How big it is when it stands still, and where the middle of that is.
    pub size: Vec2,
    pub middle: Vec2,
    files: Vec<PathBuf>,
}

/// Takes out points that say nothing, so that the same file always has the same name.
fn plain(path: &Path) -> PathBuf {
    path.components().filter(|c| *c != Component::CurDir).collect()
}

impl Rig {
    fn read(path: &Path, packed: &Option<HashMap<PathBuf, Vec<u8>>>) -> Result<Self, String> {
        let mut files = vec![path.to_path_buf()];
        let get = |path: &Path| match packed {
            Some(files) => Ok(files.get(&plain(path)).cloned()),
            None if path.is_file() => std::fs::read(path).map(Some).map_err(|e| e.to_string()),
            None => Ok(None),
        };
        let skeleton = Skeleton::load_with(path, get)?;
        let atlas = path.with_extension("atlas");
        if get(&atlas)?.is_some() {
            files.push(atlas);
        }
        let mut pages = Vec::new();
        for page in skeleton.pages() {
            let file = PathBuf::from(&page.file);
            let bytes = get(&file)?.ok_or_else(|| format!("the picture {} is missing", file.display()))?;
            pages.push((Picture::from_png(&bytes).map_err(|e| format!("{}: {e}", file.display()))?, page.smooth));
            files.push(plain(&file));
        }
        let skeleton = Arc::new(skeleton);
        let bounds = Character::new(skeleton.clone()).bounds().filter(|(low, high)| (*high - *low).min_element() > 0.1);
        let (low, high) = bounds.unwrap_or((Vec2::splat(-50.0), Vec2::splat(50.0)));
        Ok(Self { skeleton, pages, size: high - low, middle: (low + high) * 0.5, files })
    }
}

/// A video file.
pub struct Film {
    pub name: String,
    source: Result<PathBuf, Arc<[u8]>>,
    pub size: [u32; 2],
    /// Its first picture.
    pub first: Option<Frame>,
}

impl Film {
    fn read(path: &Path, packed: &Option<HashMap<PathBuf, Vec<u8>>>) -> Result<Self, String> {
        let source = match packed {
            Some(files) => Err(files.get(&plain(path)).ok_or("the file is missing")?.as_slice().into()),
            None => Ok(path.to_path_buf()),
        };
        let mut film = Self { name: path.display().to_string(), source, size: [0; 2], first: None };
        let mut video = film.open(&Settings { sound_rate: 0, kind: Kind::Nv12, graphics_card: false })?;
        film.size = video.size().into();
        for _ in 0..200 {
            if let Some(frame) = video.frame(0.0) {
                film.first = Some(frame.clone());
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        Ok(film)
    }

    pub fn open(&self, settings: &Settings) -> Result<Video, String> {
        match &self.source {
            Ok(path) => Video::open_with(path, settings),
            Err(bytes) => Video::from_bytes(bytes.clone(), settings),
        }
    }
}

/// " There are: walk, run" for a mistake in a name.
fn there_are<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<_> = names.collect();
    if names.is_empty() { "It has none".into() } else { format!("There are: {}", names.join(", ")) }
}

/// Things made from files, and when the file was saved then.
type Shelf<K, V> = HashMap<K, (SystemTime, V)>;

/// Takes it from the shelf, or makes it if the file is new or was changed.
fn take<K: Eq + std::hash::Hash, V: Clone>(
    shelf: &mut Shelf<K, V>,
    packed: &Option<HashMap<PathBuf, Vec<u8>>>,
    key: K,
    path: &Path,
    make: impl FnOnce(Vec<u8>) -> Result<V, String>,
) -> Result<V, String> {
    if let Some(files) = packed {
        return make(files.get(path).ok_or_else(|| format!("there is no file {}", path.display()))?.clone());
    }
    let time = saved(path).ok_or_else(|| format!("there is no file {}", path.display()))?;
    if let Some((_, known)) = shelf.get(&key).filter(|(t, _)| *t == time) {
        return Ok(known.clone());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("I can not read {}: {e}", path.display()))?;
    let new = make(bytes)?;
    shelf.insert(key, (time, new.clone()));
    Ok(new)
}

/// All files of a game, and when each was saved.
pub type Stamp = Vec<(PathBuf, Option<SystemTime>)>;

/// A game that is ready to be played.
pub struct Loaded {
    pub program: Program,
    /// The script files, in the order that the program knows them.
    pub paths: Vec<PathBuf>,
    pub clips: Vec<Clip>,
    pub songs: Vec<Song>,
    pub pictures: Vec<Arc<Frames>>,
    pub rigs: Vec<Arc<Rig>>,
    pub films: Vec<Arc<Film>>,
    /// The text of every shader.
    pub shaders: Vec<String>,
    pub fonts: Vec<FontFile>,
}

fn saved(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Files {
    fn find(place: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut folders = vec![place.to_path_buf()];
        if place.is_file() {
            return folders;
        }
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if is_script(&path) {
                    found.push(path);
                }
            }
        }
        // Always the same order, whatever order the disk gives.
        found.sort();
        found
    }

    /// All scripts of a game. None at all is fine too.
    pub fn texts(place: &Path) -> Result<BTreeMap<PathBuf, String>, String> {
        let read = |p: PathBuf| match std::fs::read_to_string(&p) {
            Ok(text) => Ok((p, text)),
            Err(e) => Err(format!("I can not read {}: {e}", p.display())),
        };
        Self::find(place).into_iter().map(read).collect()
    }

    pub fn new(place: &Path, texts: &BTreeMap<PathBuf, String>) -> Self {
        Self {
            place: place.into(),
            paths: texts.keys().cloned().collect(),
            texts: texts.values().cloned().collect(),
            used: Vec::new(),
        }
    }

    pub fn read(place: &Path) -> Result<Self, String> {
        let texts = Self::texts(place)?;
        if texts.is_empty() {
            return Err(format!("There are no .berry files in {}", place.display()));
        }
        Ok(Self::new(place, &texts))
    }

    /// Changes whenever a file is saved, added or deleted.
    pub fn stamp(place: &Path, used: &[PathBuf]) -> Stamp {
        Self::find(place).into_iter().chain(used.iter().cloned()).map(|p| (p.clone(), saved(&p))).collect()
    }

    /// The folder that pictures and sounds are looked for in.
    pub fn folder(place: &Path) -> &Path {
        if is_script(place) { place.parent().unwrap_or(place) } else { place }
    }

    /// Compiles the scripts and gets all pictures, sounds and songs they use.
    pub fn load(&mut self, album: &mut Album) -> Result<Loaded, Error> {
        let mut program = Program::new(&self.texts)?;
        let folder = Self::folder(&self.place).to_path_buf();
        let sounds = program.sounds.iter().filter_map(|(_, s)| match s {
            Sound::File(name) => Some(name),
            _ => None,
        });
        let names = sounds.chain(program.pictures.iter().map(|p| &p.name)).chain(program.songs.iter().chain(&program.shaders).chain(&program.fonts).map(|s| &s.1));
        self.used = names.map(|n| folder.join(n)).collect();

        let mut pictures = Vec::new();
        for p in &program.pictures {
            let path = folder.join(&p.name);
            let made = take(&mut album.pictures, &album.packed, (path.clone(), p.frames), &path, |bytes| {
                let picture = Picture::from_png(&bytes)?;
                if p.frames == [1, 1] {
                    let size = [picture.width, picture.height];
                    return Ok(Arc::new(Frames { picture, parts: vec![[0, 0, u16::MAX, u16::MAX]], size }));
                }
                picture.frames(p.frames[0], p.frames[1]).map(Arc::new)
            });
            pictures.push(made.map_err(|e| Error { at: p.at, message: format!("I can not use this picture: {e}") })?);
        }

        let mut rigs = Vec::new();
        for b in &program.bones {
            let path = folder.join(&b.name);
            let times = |files: &[PathBuf]| -> Stamp { files.iter().map(|p| (p.clone(), saved(p))).collect() };
            let known = album.rigs.get(&path).filter(|(stamp, rig)| album.packed.is_none() && *stamp == times(&rig.files));
            let rig = match known {
                Some((_, rig)) => rig.clone(),
                None => {
                    let rig = Rig::read(&path, &album.packed);
                    self.used.push(path.clone());
                    let rig = Arc::new(rig.map_err(|e| Error { at: b.at, message: format!("I can not use this character: {e}") })?);
                    album.rigs.insert(path, (times(&rig.files), rig.clone()));
                    rig
                }
            };
            self.used.extend(rig.files.iter().cloned());
            rigs.push(rig);
        }
        for a in &program.animations {
            let boltberry_script::Picture::Bones(i) = program.kinds[a.kind].picture else { continue };
            if rigs[i].skeleton.animation(&a.name).is_none() {
                let known = there_are(rigs[i].skeleton.animation_names());
                return Err(Error { at: a.at, message: format!("{} has no animation \"{}\". {known}", program.bones[i].name, a.name) });
            }
        }
        let mut films = Vec::new();
        for v in &program.videos {
            let path = folder.join(&v.name);
            self.used.push(path.clone());
            let known = album.films.get(&path).filter(|(time, _)| album.packed.is_none() && Some(*time) == saved(&path));
            let film = match known {
                Some((_, film)) => film.clone(),
                None => {
                    let wrong = |e| Error { at: v.at, message: format!("I can not play this video: {e}") };
                    if album.packed.is_none() && !path.is_file() {
                        return Err(wrong(format!("there is no file {}", path.display())));
                    }
                    let film = Arc::new(Film::read(&path, &album.packed).map_err(wrong)?);
                    album.films.insert(path.clone(), (saved(&path).unwrap_or(SystemTime::UNIX_EPOCH), film.clone()));
                    film
                }
            };
            films.push(film);
        }
        for kind in &mut program.kinds {
            match kind.picture {
                boltberry_script::Picture::File(i) => kind.fit(pictures[i].size.map(|s| s as f32)),
                boltberry_script::Picture::Bones(i) => {
                    if let Some(skin) = &kind.skin
                        && rigs[i].skeleton.skin(skin).is_none()
                    {
                        let known = there_are(rigs[i].skeleton.skin_names());
                        return Err(Error { at: program.bones[i].at, message: format!("This character has no skin \"{skin}\". {known}") });
                    }
                    kind.fit(rigs[i].size.into());
                }
                boltberry_script::Picture::Video(i) => kind.fit(films[i].size.map(|s| s as f32)),
                _ => {}
            }
        }

        for kind in &program.kinds {
            if let (Some(relief), boltberry_script::Picture::File(i)) = (kind.relief.and_then(|r| r.file), kind.picture)
                && pictures[relief].size != pictures[i].size
            {
                let [[a, b], [c, d]] = [&pictures[relief], &pictures[i]].map(|p| p.size);
                let (relief, picture) = (&program.pictures[relief], &program.pictures[i].name);
                return Err(Error { at: relief.at, message: format!("The relief {} must be as big as {picture}, but it is {a} x {b} and not {c} x {d}", relief.name) });
            }
        }

        let explain = |at| move |e| Error { at, message: format!("I can not play this: {e}") };
        let mut clips = Vec::new();
        for (at, sound) in &program.sounds {
            let clip = match sound {
                Sound::Ready(name) => {
                    let make = || Clip::ready_made(name).expect("the script was checked for this");
                    Ok(album.ready.entry(name.clone()).or_insert_with(make).clone())
                }
                Sound::File(name) => {
                    let path = folder.join(name);
                    take(&mut album.clips, &album.packed, path.clone(), &path, Clip::from_file)
                }
            };
            clips.push(clip.map_err(explain(*at))?);
        }
        let mut songs = Vec::new();
        for (at, name) in &program.songs {
            let path = folder.join(name);
            songs.push(take(&mut album.songs, &album.packed, path.clone(), &path, Song::new).map_err(explain(*at))?);
        }
        let mut shaders = Vec::new();
        for (at, name) in &program.shaders {
            let path = folder.join(name);
            let made = take(&mut album.shaders, &album.packed, path.clone(), &path, |bytes| {
                let text = String::from_utf8(bytes).map_err(|_| "it is not a text".to_string())?;
                check(&text).map(|_| text)
            });
            shaders.push(made.map_err(|e| Error { at: *at, message: format!("I can not use the shader {name}: {e}") })?);
        }
        let mut fonts = Vec::new();
        for (at, name) in &program.fonts {
            let path = folder.join(name);
            let made = take(&mut album.fonts, &album.packed, path.clone(), &path, |bytes| FontFile::new(&bytes));
            fonts.push(made.map_err(|e| Error { at: *at, message: format!("I can not use the font {name}: {e}") })?);
        }
        Ok(Loaded { program, paths: self.paths.clone(), clips, songs, pictures, rigs, films, shaders, fonts })
    }

    pub fn explain(&self, e: &Error) -> String {
        if e.at.line == 0 {
            return e.message.clone();
        }
        let path = &self.paths[e.at.file];
        let name = path.strip_prefix(&self.place).ok().filter(|p| !p.as_os_str().is_empty()).unwrap_or(path);
        let line = self.texts[e.at.file].lines().nth(e.at.line - 1).unwrap_or("").trim();
        format!("{}, line {}:\n\n    {line}\n\n{}", name.display(), e.at.line, e.message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_with_the_old_ending_still_work() {
        assert!(is_script(Path::new("a/b.berry")) && is_script(Path::new("a/b.bolt")));
        assert!(!is_script(Path::new("a/berry")) && !is_script(Path::new("a/b.txt")));
    }
}
