//! Berries that stick to another one.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Program, To, Tying};

fn wrong(text: &str) -> (usize, String) {
    Program::new(&[text]).err().map(|e| (e.at.line, e.message)).expect("a mistake")
}

fn program(text: &str) -> Program {
    Program::new(&[text]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message))
}

#[test]
fn a_make_inside_of_a_make_is_a_child() {
    let p = program("game\n  start\n    make A at 1, 1\n      make B at 5, 0\n        make C\n      make B at 6, 0\nberry A\nberry B\nberry C\n");
    let backs: Vec<_> = p.ties.iter().map(|t| (t.new, t.to.clone(), t.how)).collect();
    let child = |new, back| (Some(new), Some(To::Back(back)), Tying::Child(back));
    assert_eq!(backs, [child(1, 1), child(2, 1), child(1, 3)]);
}

#[test]
fn children_can_be_as_big_as_their_parents() {
    let p = program("game\n  start\n    make A\n      make B\n        make C\nberry A\n  scale = 2\nberry B\nberry C\nberry D\n");
    let who: Vec<bool> = p.kinds.iter().map(|k| k.stretch().is_some()).collect();
    assert_eq!(who, [true, true, true, false]);
}

#[test]
fn a_child_knows_its_parent() {
    let game = |lines: &str| format!("game\n  start\n    make A\n      make Bar\nberry A\n  health = 5\n  name = \"Bo\"\nberry Bar\n  text \"{{parent.name}}\"\n  long = 0\n{lines}");
    let p = program(&game("  every frame\n    long = parent.health * 2\n    if parent and parent.health < 3\n      unstick\n"));
    let bar = &p.kinds[1];
    let mut heirs: Vec<_> = bar.heirs.iter().map(|(c, name)| (name.as_deref(), bar.is_text(*c))).collect();
    heirs.sort();
    assert_eq!(heirs, [(None, false), (Some("health"), false), (Some("name"), true)]);
    assert!(wrong(&game("  every frame\n    parent.health -= 1\n")).1.contains("not change"));
    assert!(wrong(&game("  every frame\n    long = parent.helth\n")).1.contains("has no value called \"helth\""));
    assert!(wrong("game\n  start\n    make B\nberry B\n  every frame\n    x = parent.x\n").1.contains("has no parent"));
    // A game with its own value of this name goes on as before.
    assert!(program("game\n  parent = 3\nberry B\n  every frame\n    x = parent\n").kinds[0].heirs.is_empty());
}

#[test]
fn mistakes_are_explained() {
    let berry = |lines: &str| format!("game\n  start\n    make A\nberry A\n{lines}berry B\n");
    assert!(wrong(&berry("  start\n    stick to me\n")).1.contains("itself"));
    assert!(wrong(&berry("  start\n    stick to other\n")).1.contains("touch"));
    assert!(wrong(&berry("  start\n    stick to Bb\n")).1.contains("Bb"));
    assert!(wrong("game\n  start\n    stick to A\nberry A\n").1.contains("make"));
    assert!(wrong("game\n  start\n    make A\n      stick to last\nberry A\n").1.contains("inside"));
    assert!(wrong("game\n  start\n    make A at 1, 1\n      make B at 1\nberry A\nberry B\n").0 == 4);
    assert!(wrong("game\n  start\n    make A at 1, 1\n      make Bb at 1, 2\nberry A\nberry B\n").1.contains("Bb"));
    program(&berry("  touch B\n    stick to other\n  every frame\n    if x > 5\n      unstick me\n  start\n    make B at 5, 5\n      stick to me\n"));
}
