//! A finished game on a web page. The page is made in `web.rs`.

use crate::files::{Album, Files};
use crate::pack::Pack;
use crate::play::{Play, window_of};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
unsafe extern "C" {
    /// The page shows it in a box.
    fn boltberry_problem(text: &str);
}

/// Plays what [`Pack::bytes`] made. It comes back at once, and the game goes on by itself.
#[wasm_bindgen]
pub fn play_pack(bytes: &[u8]) -> Result<(), JsValue> {
    begin(bytes).map_err(|e| e.into())
}

fn begin(bytes: &[u8]) -> Result<(), String> {
    let pack = Pack::find(&mut std::io::Cursor::new(bytes)).ok_or("There is no game in this page.")??;
    let mut files = Files::new(Path::new(""), &pack.scripts);
    let mut album = Album::packed(pack.media);
    let loaded = files.load(&mut album).map_err(|e| files.explain(&e))?;
    let config = window_of(&loaded);
    let keep = PathBuf::from(format!("Boltberry: {}", loaded.program.game.title));
    let mut play = Play::new(PathBuf::new(), files, loaded, album);
    play.finished = Some((Some(keep), Arc::new(Mutex::new(None))));
    boltberry::run(config, play)
}

/// What went wrong while the game was running.
pub fn say(problem: &str) {
    boltberry_problem(problem);
}

/// A small place that the browser keeps for each web site. It may be switched off.
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn read_kept(name: &Path) -> String {
    storage().and_then(|s| s.get_item(&name.to_string_lossy()).ok()?).unwrap_or_default()
}

pub fn write_kept(name: &Path, text: &str, _: bool) -> Result<(), String> {
    let wrong = || "the browser does not allow it".to_string();
    storage().ok_or_else(wrong)?.set_item(&name.to_string_lossy(), text).map_err(|_| wrong())
}
