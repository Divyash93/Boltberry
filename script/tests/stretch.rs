//! Berries that are bigger, wider or more slanted than others of their kind.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Program, Scene};

fn program(text: &str) -> Program {
    Program::new(&[text]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message))
}

/// Which of the berries can be stretched.
fn who(text: &str) -> Vec<bool> {
    program(text).kinds.iter().map(|k| k.stretch().is_some()).collect()
}

#[test]
fn only_kinds_that_use_it_can_be_stretched() {
    let game = |lines: &str| format!("game\n  start\n    make A at 1, 2\n{lines}berry C\nberry B\n  size 9\n");
    assert_eq!(who(&game("berry A\n")), [false; 3]);
    assert_eq!(who(&game("      scale = 2\nberry A\n")), [true, false, false]);
    assert_eq!(who(&game("berry A\n  shear = 10\n")), [true, false, false]);
    assert_eq!(who(&game("berry A\n  every frame\n    scalex += dt\n")), [true, false, false]);
    assert_eq!(who(&game("berry A\n  start\n    glide scale to 2 in 1\n")), [true, false, false]);
    assert_eq!(who(&game("berry A\n  touch B\n    other.scale = 2\n    if clicked\n      scaley = 3\n")), [true, false, true]);
    // A piece gives it to those who use it.
    assert_eq!(who(&game("piece P\n  every frame\n    scale = 1 + time\nberry A\n  use P\n")), [true, false, false]);
    // The own values of a kind are the first ones, and more follow.
    let p = program(&game("berry A\n  scale = 3\n  scaley = 0.5\n  v = 7\n"));
    let first = p.kinds[0].stretch().unwrap();
    let values: Vec<f32> = p.kinds[0].columns[first..].iter().map(|c| c.1).collect();
    assert_eq!(values, [3.0, 1.0, 0.5, 0.0, 7.0]);
}

#[test]
fn games_with_a_value_called_scale_stay_as_they_are() {
    // It belongs to the game here, and no berry gets it.
    let game = "game\n  scale = 5\nberry A\n  size 10\n  every frame\n    x = scale\n    let shear = 2\n    y = shear\n";
    assert_eq!(who(game), [false]);
    let wrong = |text: &str| Program::new(&[text]).err().expect("a mistake").message;
    assert!(wrong("game\n  every frame\n    shear = 2\n").contains("I do not know \"shear\""));
    assert!(wrong("berry A\n  scale = \"big\"\n").contains("is a number"));
    assert!(wrong("berry A\n  every frame\n    scale = 2\n    spede = 2\n").contains("spede"));
}

#[test]
fn one_placed_berry_gets_its_own_scale() {
    let text = "game\n  start\n    make A at 1, 2 # first\n    make A\nberry A\n";
    let scene = Scene::read(text).unwrap().unwrap();
    let new = scene.set(text, 0, "scale", Some(1.5));
    assert!(new.contains("make A at 1, 2 # first\n      scale = 1.5\n    make A\n"), "{new}");
    assert!(who(&new)[0]);
    assert_eq!(Scene::read(&new).unwrap().unwrap().set(&new, 0, "scale", None), text);
}

#[test]
fn berries_can_be_in_a_group_of_the_editor() {
    let p = program("berry A\n  group \"Bad ones\"\n  size 10\n");
    assert_eq!((p.kinds[0].size, p.kinds.len()), ([10.0; 2], 1));
    let wrong = Program::new(&["berry A\n  group Bad\n"]).err().expect("a mistake").message;
    assert!(wrong.contains("in quotes"), "{wrong}");
}
