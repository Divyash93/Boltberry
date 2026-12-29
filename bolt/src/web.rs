//! Games for the browser: one .html file that plays with a double click, and that can be uploaded
//! as it is.
//!
//! Everything is inside: the player, which is this program made for browsers, and the same
//! [`Pack`] of files that is behind a finished .exe. Each is made smaller and written as letters.

use crate::files::Files;
use crate::pack::{LICENCES, Pack, icon_of, safe_name};
use boltberry_script::{GameInfo, Window};
use flate2::{Compression, write::GzEncoder};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const PAGE: &str = include_str!("../web/page.html");
/// Near the start of every page that was made here.
const MARK: &str = "<!-- BOLTBERRY WEB GAME";
/// How many bytes are in one part of the page. It can be divided by 3, so each part can be read alone.
const PART: usize = 192 * 1024;

/// The player for browsers, made by `tools/make_web.py`. Empty if that did not happen.
struct Player<'a> {
    code: &'a [u8],
    /// Already made smaller.
    program: &'a [u8],
}

const PLAYER: Player = Player {
    code: include_bytes!(concat!(env!("OUT_DIR"), "/player.js")),
    program: include_bytes!(concat!(env!("OUT_DIR"), "/player.wasm.gz")),
};

/// A finished page.
#[derive(Debug)]
pub struct Made {
    pub file: PathBuf,
    /// How big it is, in bytes.
    pub size: usize,
    /// It has videos, and they can not be seen in a browser yet.
    pub videos: bool,
}

impl Made {
    pub fn size(&self) -> String {
        format!("{:.1} MB", self.size as f32 / 1_000_000.0)
    }
}

pub const NO_VIDEOS: &str = "Videos do not work in web pages and Android apps yet, so they stay black there";

/// Makes one .html out of a game. Without `to` it is put into the game's folder.
pub fn export(place: &Path, to: Option<PathBuf>) -> Result<Made, String> {
    export_with(&PLAYER, place, to)
}

fn export_with(player: &Player, place: &Path, to: Option<PathBuf>) -> Result<Made, String> {
    if player.code.is_empty() || player.program.is_empty() {
        return Err("This Boltberry was built without the web player: run \"python tools/make_web.py\" and build it again".into());
    }
    let (pack, program) = Pack::collect(place)?;
    let game = &program.game;
    let mut to = to.unwrap_or_else(|| Files::folder(place).join(safe_name(&game.title) + ".html"));
    if to.extension().is_none_or(|e| !e.eq_ignore_ascii_case("html") && !e.eq_ignore_ascii_case("htm")) {
        to.as_mut_os_string().push(".html");
    }
    if to.exists() && !is_ours(&to) {
        return Err(format!("{} is something else and not a Boltberry game, so I leave it alone. Choose another name", to.display()));
    }
    let icon = icon_of(place, game)?.map(|icon| crate::play::smaller(&icon).to_png()).transpose()?;
    let page = page(player, &pack, game, icon.as_deref());
    // First into another file, so a finished page is never half written.
    let new = to.with_extension("html.new");
    let done = std::fs::write(&new, &page).and_then(|_| std::fs::rename(&new, &to));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&new);
        return Err(format!("I can not write {}: {e}", to.display()));
    }
    Ok(Made { file: to, size: page.len(), videos: !program.videos.is_empty() })
}

/// True for a page that was made here, so it can be replaced.
fn is_ours(file: &Path) -> bool {
    let mut start = Vec::new();
    let read = std::fs::File::open(file).and_then(|f| f.take(200).read_to_end(&mut start));
    read.is_ok() && String::from_utf8_lossy(&start).contains(MARK)
}

/// The page alone, for an app. None if this program has no web player.
pub fn page_of(pack: &Pack, game: &GameInfo) -> Option<String> {
    (!PLAYER.code.is_empty() && !PLAYER.program.is_empty()).then(|| page(&PLAYER, pack, game, None))
}

fn page(player: &Player, pack: &Pack, game: &GameInfo, icon: Option<&[u8]>) -> String {
    let mut data = String::new();
    let mut parts = 0;
    let mut put = |kind: &str, bytes: &[u8]| {
        for part in bytes.chunks(PART) {
            data += &format!("<script type=\"text/plain\" class=\"part {kind}\">{}</script>\n", base64(part));
            parts += 1;
        }
    };
    put("texts", &smaller(LICENCES.as_bytes()));
    put("code", &smaller(player.code));
    put("program", player.program);
    put("files", &smaller(&pack.bytes()));
    let [r, g, b, _] = game.background;
    let about: Vec<&str> = [&*game.version, &*game.author].into_iter().filter(|t| !t.is_empty()).collect();
    // Without any icon, the browser would ask the web space for one.
    let icon = icon.map_or("data:,".into(), |png| format!("data:image/png;base64,{}", base64(png)));
    fill(PAGE, &[
        ("title", &escape(&game.title)),
        ("author", &escape(&game.author)),
        ("version", &escape(&game.version)),
        ("about", &escape(&about.join(" · "))),
        ("boltberry", env!("CARGO_PKG_VERSION")),
        ("background", &format!("#{r:02x}{g:02x}{b:02x}")),
        ("icon", &icon),
        ("full", if game.window == Window::Full { "yes" } else { "no" }),
        ("parts", &parts.to_string()),
        ("data", &data),
    ])
}

/// Puts words into the places like `{{title}}`. What was put in is not looked at again.
fn fill(page: &str, words: &[(&str, &str)]) -> String {
    let mut parts = page.split("{{");
    let mut all = parts.next().unwrap_or("").to_string();
    for part in parts {
        let (name, rest) = part.split_once("}}").expect("a place in the page has no end");
        all += words.iter().find(|w| w.0 == name).expect("nobody knows a place in the page").1;
        all += rest;
    }
    all
}

/// Text that means nothing to a browser, also between quotes.
fn escape(text: &str) -> String {
    let mut all = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => all += "&amp;",
            '<' => all += "&lt;",
            '>' => all += "&gt;",
            '"' => all += "&quot;",
            '\'' => all += "&#39;",
            _ => all.push(c),
        }
    }
    all
}

fn smaller(bytes: &[u8]) -> Vec<u8> {
    let mut to = GzEncoder::new(Vec::new(), Compression::best());
    to.write_all(bytes).and_then(|_| to.finish()).expect("memory can always be written")
}

/// Bytes as letters that are safe everywhere: 3 bytes become 4 letters.
pub fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut all = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let bits = three.iter().enumerate().fold(0, |bits, (i, b)| bits | (*b as usize) << (16 - i * 8));
        for i in 0..4 {
            all.push(if i <= three.len() { LETTERS[bits >> (18 - i * 6) & 63] as char } else { '=' });
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const STUB: Player = Player { code: b"let wasm_bindgen = '</script><!--';", program: b"\x1f\x8bprogram" };

    /// The other direction, for tests.
    fn bytes_of(text: &str) -> Vec<u8> {
        let value = |c: u8| match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => panic!("{c} is no letter of base64"),
        };
        let mut all = Vec::new();
        for four in text.trim_end_matches('=').as_bytes().chunks(4) {
            let bits = four.iter().enumerate().fold(0, |bits, (i, c)| bits | (value(*c) as u32) << (18 - i * 6));
            all.extend((0..four.len() - 1).map(|i| (bits >> (16 - i * 8)) as u8));
        }
        all
    }

    /// One of the files in a page, still small.
    fn part_of(page: &str, kind: &str) -> Vec<u8> {
        let start = format!("<script type=\"text/plain\" class=\"part {kind}\">");
        page.split(&start).skip(1).flat_map(|p| bytes_of(p.split_once("</script>").unwrap().0)).collect()
    }

    fn unpacked(bytes: &[u8]) -> Vec<u8> {
        let mut all = Vec::new();
        flate2::read::GzDecoder::new(bytes).read_to_end(&mut all).unwrap();
        all
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("boltberry-web-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn bytes_become_letters() {
        for (bytes, letters) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(bytes.as_bytes()), letters);
        }
        assert_eq!(base64(&[0xFB, 0xFF, 0xFE]), "+//+");
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(bytes_of(&base64(&all)), all);
        assert_eq!(PART % 3, 0);
    }

    #[test]
    fn words_can_not_break_the_page() {
        assert_eq!(escape("</title><script>\"a\" & 'b'"), "&lt;/title&gt;&lt;script&gt;&quot;a&quot; &amp; &#39;b&#39;");
        assert_eq!(escape("Grüße 日本 🍓"), "Grüße 日本 🍓");
        // Something that looks like a place is not filled again.
        assert_eq!(fill("<{{a}}-{{b}}-{{a}}>", &[("a", "{{b}}"), ("b", "2")]), "<{{b}}-2-{{b}}>");
    }

    #[test]
    fn a_page_has_everything_inside() {
        let folder = folder("page");
        let noise: Vec<u8> = (0..600_000u32).map(|i| (i.wrapping_mul(i).wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let mut wave = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x44\xac\0\0\x44\xac\0\0\x01\0\x08\0data".to_vec();
        wave.extend((noise.len() as u32).to_le_bytes());
        wave.extend(&noise);
        std::fs::write(folder.join("noise.wav"), &wave).unwrap();
        let script = "game\n  title \"A </script> {{data}}\"\n  author \"Me & <you>\"\n  version \"1.2\"\n  background 1 32 255\n  window full\n  start\n    play \"noise.wav\"\n";
        std::fs::write(folder.join("game.berry"), script).unwrap();
        let made = export_with(&STUB, &folder, None).unwrap();
        assert_eq!(made.file, folder.join("A __script_ {{data}}.html"));
        let page = std::fs::read_to_string(&made.file).unwrap();
        assert_eq!((page.len(), made.videos), (made.size, false));
        for words in ["<title>A &lt;/script&gt; {{data}}</title>", "1.2 · Me &amp; &lt;you&gt;", "#0120ff", "data-full=\"yes\"", "href=\"data:,\""] {
            assert!(page.contains(words), "{words}");
        }
        // Nothing inside may end a script too early.
        assert_eq!(page.matches("<script").count(), page.matches("</script").count());
        let parts = page.matches("class=\"part ").count();
        assert!(parts > 5 && page.contains(&format!("data-parts=\"{parts}\"")));
        assert_eq!(unpacked(&part_of(&page, "code")), STUB.code);
        assert_eq!(part_of(&page, "program"), STUB.program);
        assert_eq!(unpacked(&part_of(&page, "texts")), LICENCES.as_bytes());
        // The player finds the same files.
        let files = unpacked(&part_of(&page, "files"));
        let pack = Pack::find(&mut std::io::Cursor::new(files)).unwrap().unwrap();
        assert_eq!(pack, Pack::collect(&folder).unwrap().0);
        assert_eq!(pack.media[Path::new("noise.wav")], wave);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_old_pages_are_replaced() {
        let folder = folder("old");
        std::fs::write(folder.join("game.berry"), "game\n  title \"Old\"\n").unwrap();
        let made = export_with(&STUB, &folder, None).unwrap().file;
        assert_eq!(export_with(&STUB, &folder, None).unwrap().file, made);
        std::fs::write(folder.join("mine.html"), "<!doctype html><p>important").unwrap();
        assert!(export_with(&STUB, &folder, Some(folder.join("mine"))).unwrap_err().contains("leave it alone"));
        assert_eq!(std::fs::read(folder.join("mine.html")).unwrap(), b"<!doctype html><p>important");
        assert_eq!(export_with(&STUB, &folder, Some(folder.join("b.HTM"))).unwrap().file, folder.join("b.HTM"));
        let without = Player { code: b"", program: b"" };
        assert!(export_with(&without, &folder, None).unwrap_err().contains("make_web.py"));
        // A mistake in the script leaves the finished page as it was.
        std::fs::write(folder.join("game.berry"), "game\n  titel \"Old\"\n").unwrap();
        assert!(export_with(&STUB, &folder, None).unwrap_err().contains("titel"));
        assert!(is_ours(&made) && !folder.join("Old.html.new").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
