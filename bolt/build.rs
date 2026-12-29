//! Puts Microsoft's small C library into the program. Without this, a finished game would only
//! start on computers where somebody installed it ("VCRUNTIME140.dll was not found").
//!
//! It also takes the players for web pages and Android, if `tools/make_web.py` and
//! `tools/make_android.py` made them.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// Copies the players to where the program finds them. Without one the files are empty, and
/// everything else still works.
fn players() {
    let folder = |name: &str| PathBuf::from(std::env::var_os(name).unwrap());
    let (from, out) = (folder("CARGO_MANIFEST_DIR").join("../target"), folder("OUT_DIR"));
    for (kind, name) in [("web", "player.js"), ("web", "player.wasm.gz"), ("android", "player.apk"), ("android", "player.aab")] {
        let from = from.join(kind);
        let file = from.join(name);
        // Cargo builds again and again while a file that it should watch is missing, so there is
        // an empty one. It is very old, or Cargo would think that it was changed just now.
        if !file.exists() && std::fs::create_dir_all(&from).is_ok() {
            let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
            let _ = std::fs::File::create(&file).and_then(|f| f.set_modified(old));
        }
        println!("cargo:rerun-if-changed={}", file.display());
        std::fs::write(out.join(name), std::fs::read(&file).unwrap_or_default()).unwrap();
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The player does not make web pages, and it can not have itself inside.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        players();
    }
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    // The rest of it ("ucrt") is a part of Windows since Windows 10, so it stays outside.
    for not in ["libvcruntimed", "vcruntime", "vcruntimed", "libcmtd", "msvcrt", "msvcrtd", "libucrt", "libucrtd"] {
        println!("cargo:rustc-link-arg=/NODEFAULTLIB:{not}.lib");
    }
    for lib in ["libcmt", "libvcruntime", "ucrt"] {
        println!("cargo:rustc-link-arg=/DEFAULTLIB:{lib}.lib");
    }
}
