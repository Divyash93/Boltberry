//! Pictures from Aseprite and maps from Tiled, as the scripts see them.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::*;
use std::sync::Arc;

fn drawing(clips: &[&str], named: bool) -> Drawing {
    let clip = |name: &&str| Clip { name: name.to_string(), frames: vec![0, 1], speed: 5.0 };
    Drawing { frames: [6, 1], clips: clips.iter().map(clip).collect(), named }
}

fn spot(x: f32, frame: f32, class: &str) -> Spot {
    Spot { at: [x, -8.0], square: [x, -9.0], frame: [frame, 0.0], class: class.into() }
}

fn thing(name: &str, class: &str, values: Vec<(String, Given)>) -> Thing {
    Thing { name: name.into(), class: class.into(), at: [8.0, -8.0], angle: 0.0, values, frame: None }
}

fn outside() -> Arc<Outside> {
    let sheet = |n: u32| Some(LandSheet { picture: format!("a.tmx|{n}"), frames: [2, 1], size: [16.0, 16.0] });
    let ground = LandLayer { name: "ground".into(), order: -1.0, sheet: sheet(0), spots: vec![spot(8.0, 0.0, ""), spot(24.0, 1.0, "Coin"), spot(40.0, 1.0, "Unknown")], ..Default::default() };
    let hp = vec![("hp".to_string(), Given::Number(7.0)), ("says".into(), Given::Words("hi".into()))];
    let mut chest = thing("", "", Vec::new());
    chest.frame = Some([1.0, 0.0]);
    let things = LandLayer { name: "far things".into(), sheet: sheet(1), things: vec![thing("Player", "", hp), thing("a note", "", Vec::new()), chest], ..Default::default() };
    let mut outside = Outside::default();
    outside.lands.insert("a.tmx".into(), Arc::new(Land { tile: 16.0, layers: vec![ground, things], mark: 5 }));
    outside.drawings.insert("hero.aseprite".into(), Arc::new(drawing(&["walk", "jump"], true)));
    outside.drawings.insert("fire.ase".into(), Arc::new(drawing(&["all"], false)));
    Arc::new(outside)
}

fn game(text: &str) -> Program {
    Program::with(&[text], outside()).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message))
}

fn wrong(text: &str) -> String {
    Program::with(&[text], outside()).err().unwrap_or_else(|| panic!("this should be a mistake:\n{text}")).message
}

fn kind<'a>(p: &'a Program, name: &str) -> &'a KindInfo {
    p.kinds.iter().find(|k| k.name == name).unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn a_drawing_brings_its_frames_and_clips() {
    let p = game("berry Hero\n  picture \"hero.aseprite\"\n  clip \"jump\" 3\n  every frame\n    if pressed up\n      animate \"walk\"\nberry Fire\n  picture \"fire.ase\"\n");
    let hero = kind(&p, "Hero");
    let clips: Vec<_> = hero.clips.iter().map(|c| (c.name.as_str(), c.frames.len())).collect();
    // What the script says itself counts more.
    assert_eq!((hero.frames, clips), (Some([6, 1]), vec![("jump", 1), ("walk", 2)]));
    assert_eq!(kind(&p, "Fire").clips[0].name, "all");
    assert_eq!(asks(&["berry A\n  picture \"x.ASE\"\n  picture \"y.png\"\nlevel B\n  map \"m.tmx\" 8 at 1, 2\n"]).iter().map(|a| a.1.as_str()).collect::<Vec<_>>(), ["x.ASE", "m.tmx"]);
}

const TILED: &str = "game\nlevel One\n  map \"a.tmx\" 32 at 100, 50\nberry Player\n  hp = 1\n  says = \"\"\n";

#[test]
fn a_map_makes_berries() {
    let p = game(TILED);
    let ground = kind(&p, "Ground");
    assert!(ground.built_in && ground.layer == -1.0 && ground.size == [32.0, 32.0]);
    assert_eq!(p.maps[0].groups.len(), 1);
    assert_eq!(p.maps[0].groups[0].places, [[16.0, -16.0, 0.0, 0.0], [48.0, -16.0, 1.0, 0.0], [80.0, -16.0, 1.0, 0.0]]);
    assert_eq!((p.shown[0].file.as_str(), p.shown[0].things.len()), ("a.tmx", 2));
    assert!(kind(&p, "FarThings").built_in);
    // It can be asked for like any other berry.
    let p = game(&format!("{TILED}  touch Ground\n    hp = 0\n"));
    assert!(p.blocks.iter().any(|b| matches!(b.happens, Happens::Touch(_))));
}

#[test]
fn own_berries_take_the_place_of_layers_and_tiles() {
    let p = game(&format!("{TILED}piece Hard\n  solid\nberry ground\n  use Hard\nberry Coin\n  picture ball\n  size 9\n"));
    let ground = kind(&p, "ground");
    assert!(!ground.built_in && ground.body == Body::Solid && ground.frames == Some([2, 1]) && ground.size == [32.0, 32.0]);
    assert!(p.kinds.iter().all(|k| k.name != "Ground"));
    let coin = &p.maps[0].groups.iter().find(|g| p.kinds[g.kind].name == "Coin").unwrap();
    // It has its own look, so it is in the middle of its square.
    assert_eq!((coin.look, &coin.places[..]), (None, &[[48.0, -18.0, 1.0, 0.0]][..]));
    assert_eq!(kind(&p, "Coin").size, [9.0, 9.0]);
}

#[test]
fn mistakes_are_told() {
    assert!(wrong("game\nlevel One\n  map \"a.tmx\"\nberry Player\n").contains("hp"));
    assert!(wrong("game\nlevel One\n  map \"b.tmx\"\n").contains("b.tmx"));
    assert!(wrong("game\nlevel One\n  map \"b.png\"\n").contains(".tmx"));
    assert!(wrong("game\nlevel One\n  map \"a.tmx\" 0\n").contains("4096"));
    let mut other = Outside::default();
    let layer = LandLayer { name: "x".into(), things: vec![thing("", "Playr", Vec::new())], ..Default::default() };
    other.lands.insert("a.tmx".into(), Arc::new(Land { tile: 16.0, layers: vec![layer], mark: 1 }));
    let e = Program::with(&[TILED], Arc::new(other)).err().unwrap().message;
    assert!(e.contains("Playr") && e.contains("Did you mean"), "{e}");
}

#[test]
fn a_changed_map_begins_the_level_again() {
    let (a, mut new) = (game(TILED), (*outside()).clone());
    let mut land = (*new.lands["a.tmx"]).clone();
    land.mark = 6;
    new.lands.insert("a.tmx".into(), Arc::new(land));
    assert_ne!(a.start, Program::with(&[TILED], Arc::new(new)).unwrap().start);
}
