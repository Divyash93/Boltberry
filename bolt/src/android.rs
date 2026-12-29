//! Games for Android: one .apk that can be installed as it is.
//!
//! The app is made by `tools/make_android.py` and is the same for every game: a window that shows a
//! page. Here it gets the page of the game (the same as in [`web`]), its name, its icon and a
//! signature. So whoever makes a game needs nothing from Android.

use crate::editor::{import::Zip, own_folder};
use crate::files::Files;
use crate::pack::{Pack, icon_of, safe_name};
use crate::web::{self, Made};
use boltberry::Picture;
use boltberry_script::GameInfo;
use flate2::{Compression, Crc, write::DeflateEncoder};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const PLAYER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/player.apk"));
/// The first file in every app that was made here.
const PAGE: &str = "assets/game.html";
const KEY: &str = "android.key";

/// Makes one .apk out of a game. Without `to` it is put into the game's folder.
pub fn export(place: &Path, to: Option<PathBuf>) -> Result<Made, String> {
    if PLAYER.is_empty() {
        return Err("This Boltberry was built without the Android player: run \"python tools/make_android.py\" and build it again".into());
    }
    let (pack, program) = Pack::collect(place)?;
    let game = &program.game;
    let mut to = to.unwrap_or_else(|| Files::folder(place).join(safe_name(&game.title) + ".apk"));
    if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case("apk")) {
        to.as_mut_os_string().push(".apk");
    }
    if to.exists() && !is_ours(&to) {
        return Err(format!("{} is something else and not a Boltberry game, so I leave it alone. Choose another name", to.display()));
    }
    let page = web::page_of(&pack, game).ok_or("This Boltberry was built without the web player, which the app needs: run \"python tools/make_web.py\" and build it again")?;
    let key = key(&own_folder().ok_or("I do not know where to keep the key for your apps")?)?;
    let app = app(PLAYER, &page, game, icon_of(place, game)?, &key)?;
    // First into another file, so a finished app is never half written.
    let new = to.with_extension("apk.new");
    if let Err(e) = std::fs::write(&new, &app).and_then(|_| std::fs::rename(&new, &to)) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("I can not write {}: {e}", to.display()));
    }
    Ok(Made { file: to, size: app.len(), videos: !program.videos.is_empty() })
}

/// True for an app that was made here, so it can be replaced.
fn is_ours(file: &Path) -> bool {
    let mut start = Vec::new();
    let read = std::fs::File::open(file).and_then(|f| f.take(30 + PAGE.len() as u64).read_to_end(&mut start));
    read.is_ok() && start.ends_with(PAGE.as_bytes())
}

/// The key that all apps from this computer are signed with. Android only takes a newer version of
/// an app if it has the same key, so it is made once and then never changed.
fn key(folder: &Path) -> Result<SigningKey, String> {
    let file = folder.join(KEY);
    let shown = file.display();
    match std::fs::read_to_string(&file) {
        Ok(text) => {
            let text = text.lines().last().unwrap_or("").trim().as_bytes();
            let bytes: Option<Vec<u8>> = text.chunks(2).map(|two| u8::from_str_radix(str::from_utf8(two).ok()?, 16).ok()).collect();
            bytes.and_then(|b| SigningKey::from_slice(&b).ok()).ok_or(format!("The key for your apps is damaged: {shown}. Bring back a copy of it. Without the old key, phones do not take newer versions of your games. If you never gave away an app, you can delete it"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let key = loop {
                let mut bytes = [0; 32];
                getrandom::fill(&mut bytes).map_err(|e| format!("This computer gives me no random numbers: {e}"))?;
                // Almost every number is a key.
                if let Ok(key) = SigningKey::from_slice(&bytes) {
                    break key;
                }
            };
            let hex: String = key.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
            let text = format!("This is the key for your Android games. Keep a copy, and give it to nobody.\n{hex}\n");
            let made = std::fs::create_dir_all(folder).and_then(|_| std::fs::File::create_new(&file)?.write_all(text.as_bytes()));
            made.map_err(|e| format!("I can not write the key for your apps, {shown}: {e}"))?;
            Ok(key)
        }
        Err(e) => Err(format!("I can not read the key for your apps, {shown}: {e}")),
    }
}

fn app(player: &[u8], page: &str, game: &GameInfo, icon: Option<Picture>, key: &SigningKey) -> Result<Vec<u8>, String> {
    let old = Zip::new(player.to_vec())?;
    let mut new = Packed::default();
    new.put(PAGE, page.as_bytes(), true);
    for (i, name) in old.names().enumerate() {
        let mut bytes = old.read(i)?;
        if name == "AndroidManifest.xml" {
            bytes = manifest(&bytes, game).ok_or("The Android player in this Boltberry is damaged")?;
        } else if name.ends_with("/back.png") {
            let [r, g, b, _] = game.background;
            bytes = Picture { width: 8, height: 8, rgba: [r, g, b, 255].repeat(64) }.to_png()?;
        } else if name.ends_with("/icon.png") && let Some(icon) = &icon {
            bytes = bigger(icon).to_png()?;
        }
        // Android wants to read this list without unpacking it.
        new.put(name, &bytes, name != "resources.arsc" && !name.ends_with(".png"));
    }
    Ok(sign(new, key))
}

/// Phones make small pictures soft. Small icons become bigger here, with sharp pixels. They are
/// also made square, or they would be pulled wide.
fn bigger(p: &Picture) -> Picture {
    let side = p.width.max(p.height).max(1);
    let by = (384 / side).max(1);
    let size = side * by;
    let [left, top] = [(size - p.width * by) / 2, (size - p.height * by) / 2];
    let mut rgba = vec![0; (size * size * 4) as usize];
    for y in 0..p.height * by {
        for x in 0..p.width * by {
            let from = ((y / by * p.width + x / by) * 4) as usize;
            let to = (((y + top) * size + x + left) * 4) as usize;
            rgba[to..to + 4].copy_from_slice(&p.rgba[from..from + 4]);
        }
    }
    Picture { width: size, height: size, rgba }
}

/// The name that Android knows the game by. The same title and author always give the same one, so a
/// newer version takes the place of the old one.
fn id(game: &GameInfo) -> String {
    let word = |text: &str| -> String {
        let word: String = text.chars().filter(char::is_ascii_alphanumeric).take(40).collect::<String>().to_ascii_lowercase();
        // Other letters are not allowed, and a word can not begin with a number.
        let lost = text.chars().any(|c| c.is_alphanumeric() && !c.is_ascii());
        let sum = Sha256::digest(text.as_bytes());
        let more = if lost || word.is_empty() { format!("{:02x}{:02x}{:02x}", sum[0], sum[1], sum[2]) } else { String::new() };
        format!("g{word}{more}")
    };
    if game.author.trim().is_empty() { format!("boltberry.{}", word(&game.title)) } else { format!("boltberry.{}.{}", word(&game.author), word(&game.title)) }
}

/// A version like 1.2.3 as one number that grows with it.
fn number(version: &str) -> u32 {
    let mut parts = version.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse::<u32>().unwrap_or(999));
    let mut next = |most: u32| parts.next().unwrap_or(0).min(most);
    (next(2000) * 1_000_000 + next(999) * 1000 + next(999)).max(1)
}

/// The text that tells Android about the app, in its own packed form. It has a list of all words, and
/// then the elements, which only say the numbers of the words. None if it is not like that.
fn manifest(xml: &[u8], game: &GameInfo) -> Option<Vec<u8>> {
    let short = |at: usize| Some(u16::from_le_bytes(*xml.get(at..at + 2)?.as_array()?) as usize);
    let long = |at: usize| Some(u32::from_le_bytes(*xml.get(at..at + 4)?.as_array()?) as usize);
    const POOL: usize = 8;
    let (length, count, flags, start) = (long(POOL + 4)?, long(POOL + 8)?, long(POOL + 16)?, long(POOL + 20)?);
    // Words with 2 bytes for each letter, and without colours.
    if short(0)? != 3 || short(POOL)? != 1 || flags & 0x100 != 0 || long(POOL + 12)? != 0 {
        return None;
    }
    let mut words = Vec::new();
    for i in 0..count {
        let at = POOL + start + long(POOL + 28 + i * 4)?;
        let letters: Option<Vec<u16>> = (0..short(at)?).map(|l| short(at + 2 + l * 2).map(|l| l as u16)).collect();
        words.push(String::from_utf16(&letters?).ok()?);
    }
    let version = if game.version.trim().is_empty() { "1.0" } else { game.version.trim() };
    let title = if game.title.trim().is_empty() { "Boltberry game" } else { game.title.trim() };
    let mut pool = (Vec::new(), Vec::new());
    for word in &words {
        let word: String = match word.as_str() {
            "@@label" => title.chars().take(100).collect(),
            "@@version" => version.chars().take(100).collect(),
            "boltberry.player" => id(game),
            _ => word.clone(),
        };
        let letters: Vec<u16> = word.encode_utf16().collect();
        pool.0.extend((pool.1.len() as u32).to_le_bytes());
        for l in [letters.len() as u16].into_iter().chain(letters).chain([0]) {
            pool.1.extend(l.to_le_bytes());
        }
    }
    pool.1.resize(pool.1.len().next_multiple_of(4), 0);

    let mut rest = xml.get(POOL + length..)?.to_vec();
    let mut at = 0;
    while at < rest.len() {
        let half = |at: usize| Some(u16::from_le_bytes(*rest.get(at..at + 2)?.as_array()?) as usize);
        let whole = |at: usize| Some(u32::from_le_bytes(*rest.get(at..at + 4)?.as_array()?) as usize);
        let size = whole(at + 4)?;
        if size < 8 {
            return None;
        }
        let mut new = Vec::new();
        // The start of an element.
        if half(at)? == 0x102 {
            let first = at + 16 + half(at + 24)?;
            for i in 0..half(at + 28)? {
                let one = first + i * half(at + 26)?;
                match words.get(whole(one + 4)?).map(String::as_str) {
                    Some("versionCode") => new.push((one + 16, number(version))),
                    // Wide or high, and both ways round.
                    Some("screenOrientation") => new.push((one + 16, if game.size[0] < game.size[1] { 7 } else { 6 })),
                    _ => {}
                }
            }
        }
        for (at, value) in new {
            rest.get_mut(at..at + 4)?.copy_from_slice(&u32::to_le_bytes(value));
        }
        at += size;
    }

    let start = 28 + pool.0.len();
    let length = start + pool.1.len();
    let mut all = Vec::new();
    all.extend(xml.get(..4)?);
    all.extend(((POOL + length + rest.len()) as u32).to_le_bytes());
    all.extend(xml.get(POOL..POOL + 4)?);
    for n in [length, count, 0, flags & !1, start, 0] {
        // The list is not sorted any more.
        all.extend((n as u32).to_le_bytes());
    }
    all.extend(pool.0);
    all.extend(pool.1);
    all.extend(rest);
    Some(all)
}

/// A .zip file that is being made: its files, and the list of them for its end.
#[derive(Default)]
struct Packed {
    files: Vec<u8>,
    list: Vec<u8>,
    count: u16,
}

impl Packed {
    fn put(&mut self, name: &str, bytes: &[u8], smaller: bool) {
        let mut check = Crc::new();
        check.update(bytes);
        let packed = smaller.then(|| {
            let mut to = DeflateEncoder::new(Vec::new(), Compression::default());
            to.write_all(bytes).and_then(|_| to.finish()).expect("memory can always be written")
        });
        let data = packed.as_deref().unwrap_or(bytes);
        let at = self.files.len();
        // What is not packed must begin at a number that can be divided by 4.
        let more = if smaller { 0 } else { (at + 30 + name.len()).next_multiple_of(4) - at - 30 - name.len() };
        let mut middle = Vec::new();
        middle.extend([20, 0, 0, 8]);
        middle.extend(if smaller { [8, 0] } else { [0, 0] });
        // The first of January 1980, always.
        middle.extend([0, 0, 0x21, 0]);
        for n in [check.sum(), data.len() as u32, bytes.len() as u32] {
            middle.extend(n.to_le_bytes());
        }
        middle.extend((name.len() as u16).to_le_bytes());
        self.list.extend(b"PK\x01\x02\x14\x00");
        self.list.extend(&middle);
        self.list.extend([0; 12]);
        self.list.extend((at as u32).to_le_bytes());
        self.list.extend(name.as_bytes());
        self.files.extend(b"PK\x03\x04");
        self.files.extend(&middle);
        self.files.extend((more as u16).to_le_bytes());
        self.files.extend(name.as_bytes());
        self.files.extend(vec![0; more]);
        self.files.extend(data);
        self.count += 1;
    }

    /// The last part, which says where the list begins.
    fn end(&self, list_at: usize) -> Vec<u8> {
        let mut end = b"PK\x05\x06\0\0\0\0".to_vec();
        end.extend([self.count, self.count].map(u16::to_le_bytes).concat());
        end.extend((self.list.len() as u32).to_le_bytes());
        end.extend((list_at as u32).to_le_bytes());
        end.extend([0; 2]);
        end
    }
}

/// How long it is, and then the bytes.
fn sized(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_le_bytes(), bytes].concat()
}

/// Signs the app the way that Android calls "APK Signature Scheme v2":
/// https://source.android.com/docs/security/features/apksigning/v2
fn sign(app: Packed, key: &SigningKey) -> Vec<u8> {
    /// ECDSA with SHA-256.
    const WAY: [u8; 4] = 0x0201u32.to_le_bytes();
    // Every million bytes get a check number, and all of those together get one.
    let (mut count, mut sums) = (0u32, Vec::new());
    for part in [&app.files, &app.list, &app.end(app.files.len())] {
        for chunk in part.chunks(1 << 20) {
            sums.extend(Sha256::new().chain_update([0xA5]).chain_update((chunk.len() as u32).to_le_bytes()).chain_update(chunk).finalize());
            count += 1;
        }
    }
    let sum = Sha256::new().chain_update([0x5A]).chain_update(count.to_le_bytes()).chain_update(&sums).finalize();

    let public = public(key);
    let digest = sized(&[&WAY[..], &sized(&sum)].concat());
    let signed = [sized(&digest), sized(&sized(&certificate(key, &public))), sized(&[])].concat();
    let signature: Signature = key.sign(&signed);
    let signature = sized(&[&WAY[..], &sized(signature.to_der().as_bytes())].concat());
    let signer = [sized(&signed), sized(&signature), sized(&public)].concat();
    let value = sized(&sized(&signer));

    let mut block = ((value.len() + 4) as u64).to_le_bytes().to_vec();
    block.extend(0x7109_871A_u32.to_le_bytes());
    block.extend(value);
    let size = ((block.len() + 24) as u64).to_le_bytes();
    let block = [&size, &block[..], &size, b"APK Sig Block 42"].concat();
    let end = app.end(app.files.len() + block.len());
    [app.files, block, app.list, end].concat()
}

/// One part of a certificate: its kind, how long it is, and what is inside.
fn der(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let inside = parts.concat();
    let mut all = vec![kind];
    match inside.len() {
        n @ 0..128 => all.push(n as u8),
        n @ 128..256 => all.extend([0x81, n as u8]),
        n => all.extend([0x82, (n >> 8) as u8, n as u8]),
    }
    all.extend(inside);
    all
}

const SEQUENCE: u8 = 0x30;

fn public(key: &SigningKey) -> Vec<u8> {
    // "A key on an elliptic curve", and "the curve P-256".
    const KIND: &[u8] = &[0x06, 7, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 2, 1, 0x06, 8, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 3, 1, 7];
    let point = key.verifying_key().to_sec1_point(false);
    der(SEQUENCE, &[&der(SEQUENCE, &[KIND]), &der(0x03, &[&[0], point.as_bytes()])])
}

/// Android wants the key in a certificate. It says nothing about who made the game.
fn certificate(key: &SigningKey, public: &[u8]) -> Vec<u8> {
    // "ECDSA with SHA-256", and "the name is".
    let way = der(SEQUENCE, &[&[0x06, 8, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 4, 3, 2]]);
    let name = der(SEQUENCE, &[&der(0x31, &[&der(SEQUENCE, &[&[0x06, 3, 0x55, 4, 3], &der(0x0C, &[b"Boltberry game"])])])]);
    let time = der(SEQUENCE, &[&der(0x17, &[b"200101000000Z"]), &der(0x18, &[b"20991231235959Z"])]);
    let inside = der(SEQUENCE, &[&der(0x02, &[&[1]]), &way, &name, &time, &name, public]);
    let signature: Signature = key.sign(&inside);
    der(SEQUENCE, &[&inside, &way, &der(0x03, &[&[0], signature.to_der().as_bytes()])])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(title: &str, author: &str) -> GameInfo {
        GameInfo { title: title.into(), author: author.into(), version: "1.2.3".into(), size: [400.0, 800.0], ..Default::default() }
    }

    #[test]
    fn every_game_has_its_own_name() {
        assert_eq!(id(&game("Catch it!", "")), "boltberry.gcatchit");
        assert_eq!(id(&game("2048", "Ada L.")), "boltberry.gadal.g2048");
        let two = ["日本", "東京"].map(|t| id(&game(t, "")));
        assert!(two[0] != two[1] && two.iter().all(|t| t.is_ascii()));
        assert_eq!(["", "1.0", "1.2.3", "2", "v1.10"].map(number), [1, 1_000_000, 1_002_003, 2_000_000, 1_010_000]);
        assert!(number("9999999999.5") < 2_100_000_000, "Android allows no more");
    }

    #[test]
    fn the_key_stays_the_same() {
        let folder = std::env::temp_dir().join(format!("boltberry-key-{}", std::process::id()));
        let first = key(&folder).unwrap();
        assert_eq!(key(&folder).unwrap().to_bytes(), first.to_bytes());
        // A damaged one is never replaced by a new one.
        std::fs::write(folder.join(KEY), "nonsense").unwrap();
        assert!(key(&folder).unwrap_err().contains("damaged"));
        assert_eq!(std::fs::read(folder.join(KEY)).unwrap(), b"nonsense");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn icons_become_big_and_square() {
        let small = Picture { width: 2, height: 1, rgba: vec![1, 2, 3, 255, 4, 5, 6, 255] };
        let big = bigger(&small);
        let at = |x: u32, y: u32| big.rgba[((y * big.width + x) * 4) as usize];
        assert_eq!((big.width, big.height), (384, 384));
        assert_eq!((at(0, 192), at(191, 192), at(192, 192), at(0, 0)), (1, 1, 4, 0));
    }

    #[test]
    fn an_app_has_everything_inside() {
        if PLAYER.is_empty() {
            return;
        }
        let key = SigningKey::from_slice(&[7; 32]).unwrap();
        let app = app(PLAYER, "<p>page", &game("Grüße 🍓", "Me"), None, &key).unwrap();
        let zip = Zip::new(app.clone()).unwrap();
        let file = |name: &str| zip.read(zip.names().position(|n| n == name).unwrap()).unwrap();
        assert_eq!((zip.names().next(), file(PAGE)), (Some(PAGE), b"<p>page".to_vec()));
        let manifest = file("AndroidManifest.xml");
        let has = |word: &str| {
            let bytes: Vec<u8> = word.encode_utf16().flat_map(u16::to_le_bytes).collect();
            manifest.windows(bytes.len()).any(|w| w == bytes)
        };
        assert!(has("Grüße 🍓") && has("1.2.3") && has("boltberry.player.Game") && !has("@@"));
        assert_eq!(manifest.len(), u32::from_le_bytes(*manifest[4..8].as_array().unwrap()) as usize);
        let list = app.windows(14).position(|w| w == b"resources.arsc").unwrap();
        let more = u16::from_le_bytes([app[list - 2], app[list - 1]]) as usize;
        assert_eq!((list + 14 + more) % 4, 0);
    }
}
