//! Plays games written in Boltberry's own script language.
//!
//!   cargo run --release -p bolt -- games/catch
//!
//! Change a script and save it while the game runs: the game changes at once.
//! Add the word `edit` to open the editor. Without a game, it shows all games and makes new ones.
//! Without any word, the editor opens too, so a double click is enough.
//! Add the word `export` to make one .exe for friends. A name for it can follow.
//! Add the word `web` to make one .html that plays in a browser. A name for it can follow too.
//! Add the word `check` to look for mistakes without playing, and to see how each part runs.
//! The word `licences` shows the licences of everything in the program. Finished games know it too.
//! `release Boltberry.exe icon.png` makes the program that people download.

// Much of it is only for the editor, and that is not on a web page.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

mod actors;
#[cfg(not(target_arch = "wasm32"))]
mod android;
#[cfg(target_arch = "wasm32")]
#[path = "no_video.rs"]
mod boltberry_video;
#[cfg(target_arch = "wasm32")]
mod browser;
mod cursor;
mod chase;
mod costs;
#[cfg(not(target_arch = "wasm32"))]
mod crash;
mod cinema;
#[cfg(not(target_arch = "wasm32"))]
mod editor;
mod files;
mod areas;
mod bindings;
mod glide;
mod keys;
mod menu;
mod monitor;
mod knots;
#[cfg_attr(target_arch = "wasm32", allow(unused_imports))]
mod pack;
mod play;
mod rewind;
mod shine;
mod swim;
mod tiled;
mod show;
mod touch;
#[cfg(not(target_arch = "wasm32"))]
mod web;
mod why;
mod world;
mod zones;

#[cfg(not(target_arch = "wasm32"))]
use boltberry::{Config, run};
#[cfg(not(target_arch = "wasm32"))]
use boltberry_script::{Happens, Program};
#[cfg(not(target_arch = "wasm32"))]
use editor::Editor;
#[cfg(not(target_arch = "wasm32"))]
use files::{Album, Files};
#[cfg(not(target_arch = "wasm32"))]
use play::Play;
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[cfg(not(target_arch = "wasm32"))]
/// Says how each part of the game runs.
fn report(program: &Program, files: &Files) {
    println!("No mistakes found.\n");
    for block in &program.blocks {
        let who = block.kind.map_or("game", |k| &program.kinds[k].name);
        // The box of a dialog is not in any file.
        if files.texts.len() <= block.at.file {
            continue;
        }
        let line = files.texts[block.at.file].lines().nth(block.at.line - 1).unwrap_or("").trim();
        let how = match (block.kind, block.happens, block.wide) {
            (None, ..) => "once",
            (_, Happens::Touch(_), _) => "for each touch",
            (_, Happens::Text, _) => "for each text",
            (_, Happens::Talk(_), _) => "for each answer",
            (_, _, true) => "4 berries at a time",
            _ => "1 berry at a time",
        };
        println!("{who:>12}  {line:<24} {how}");
    }
}

#[cfg(target_arch = "wasm32")]
/// A page begins with [`browser::play_pack`].
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    // A finished game has its files behind its end.
    if pack::play_own() {
        return;
    }
    let mut words: Vec<String> = std::env::args().skip(1).collect();
    let mut said = |word: &str| words.iter().position(|w| w == word).map(|i| words.remove(i)).is_some();
    let (only_check, edit, export, web, phone) = (said("check"), said("edit"), said("export"), said("web"), said("phone"));
    let google = said("google");
    let android = said("android") || google;
    if edit || words.is_empty() && !only_check && !export && !web && !android {
        let released = pack::released().is_some();
        if released {
            std::panic::set_hook(Box::new(|e| pack::say("The editor stopped", &format!("Something went wrong. Your work is saved.\nThere is a report in Settings, About, Crash reports.\n\n{e}"))));
        }
        crash::watch();
        let title = "Boltberry editor".into();
        let config = Config { title, width: 1280, height: 800, maximized: true, dark: true, ..Default::default() };
        if let Err(e) = run(config, Editor::new(words.first().map(PathBuf::from))) {
            println!("\n{e}\n");
            if released {
                pack::say("The editor can not start", &e);
            }
            std::process::exit(1);
        }
        return;
    }
    let made = match &words[..] {
        [word] if word == "licences" => Some(pack::show_licences()),
        [word, to, icon] if word == "release" => Some(pack::release(to.as_ref(), icon.as_ref())),
        _ => None,
    };
    if let Some(done) = made {
        if let Err(e) = done {
            println!("\n{e}\n");
            std::process::exit(1);
        }
        return;
    }
    if export && let [place, to @ ..] = &words[..] {
        match pack::export(&PathBuf::from(place), to.first().map(PathBuf::from)) {
            Ok(file) => println!("{} is ready. Give it to your friends: they need nothing else.", file.display()),
            Err(e) => {
                println!("\n{e}\n");
                std::process::exit(1);
            }
        }
        if cfg!(debug_assertions) {
            println!("Make it again with \"cargo run --release\", or the game will be slow.");
        }
        return;
    }
    if web && let [place, to @ ..] = &words[..] {
        match web::export(&PathBuf::from(place), to.first().map(PathBuf::from)) {
            Ok(made) => {
                println!("{} is ready ({}).", made.file.display(), made.size());
                println!("A double click plays it. You can upload it as it is, for example to itch.io or GitHub Pages.");
                if made.videos {
                    println!("{}.", web::NO_VIDEOS);
                }
            }
            Err(e) => {
                println!("\n{e}\n");
                std::process::exit(1);
            }
        }
        return;
    }
    if android && let [place, to @ ..] = &words[..] {
        let (kind, next) = if google { (android::Kind::Aab, "Upload it to Google Play") } else { (android::Kind::Apk, "Send it to an Android phone and open it there") };
        match android::export(kind, &PathBuf::from(place), to.first().map(PathBuf::from)) {
            Ok(made) => {
                println!("{} is ready ({}). {next}.", made.file.display(), made.size());
                if made.videos {
                    println!("{}.", web::NO_VIDEOS);
                }
            }
            Err(e) => {
                println!("\n{e}\n");
                std::process::exit(1);
            }
        }
        return;
    }
    let [place] = &words[..] else {
        println!("Which game? Try: cargo run --release -p bolt -- games/catch");
        std::process::exit(1);
    };
    let place = PathBuf::from(place);
    let done = Files::read(&place).and_then(|mut files| {
        let mut album = Album::default();
        let loaded = files.load(&mut album).map_err(|e| files.explain(&e))?;
        let program = &loaded.program;
        if only_check {
            report(program, &files);
            return Ok(());
        }
        let config = play::window_of(&loaded);
        let mut play = Play::new(place.clone(), files, loaded, album);
        play.touch.always = phone;
        run(config, play)
    });
    if let Err(e) = done {
        println!("\n{e}\n");
        std::process::exit(1);
    }
}
