//! State machines, as they are written in scripts.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Happens, Program, Rule};

fn wrong(lines: &str) -> String {
    let game = format!("berry A\n{lines}");
    Program::new(&[game]).err().unwrap_or_else(|| panic!("no mistake in {lines}")).message
}

#[test]
fn states_become_one_block_and_know_their_ways() {
    let game = "berry A\n  health = 3\n  state idle\n    go to run if key right\n  state run\n    health -= 1\n    every frame\n      x += 1\n    go to idle after 0.5 if not key right\n    end\n      y = 5\n\
                  \x20 any state\n    go to dead if health < 1\n  state dead\n    remove me\n";
    let p = Program::new(&[game]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.kinds[0].states, ["idle", "run", "dead"]);
    let ways: Vec<_> = p.kinds[0].rules.iter().map(|r: &Rule| (r.at.line, r.from, r.to)).collect();
    assert_eq!(ways, [(13, None, 2), (4, Some(0), 1), (9, Some(1), 0)]);
    assert_eq!(p.blocks.iter().filter(|b| b.happens == Happens::Frame).count(), 1);
    assert!(p.kinds[0].machine);
    let old = Program::new(&["berry A\n  states idle run\n  every frame\n    state = run\n"]).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!old.kinds[0].machine && !old.kinds[0].columns.iter().any(|c| c.0 == "state in"), "it costs nothing if it is not used");
}

#[test]
fn a_berry_adds_to_the_states_of_its_piece() {
    let game = "piece Walks\n  state idle\n    go to run if key right\n  state run\n    go to idle if not key right\nberry A\n  use Walks\n  state run\n    go to jump if key up\n  state jump\n    go to idle after 1\n";
    let p = Program::new(&[game]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(p.kinds[0].states, ["idle", "run", "jump"]);
    let ways: Vec<_> = p.kinds[0].rules.iter().map(|r| (r.from, r.to)).collect();
    assert_eq!(ways, [(Some(0), 1), (Some(1), 2), (Some(1), 0), (Some(2), 0)], "what the berry says counts first");
}

#[test]
fn mistakes_in_states_are_explained() {
    let way = |way: &str| wrong(&format!("  state idle\n    {way}\n  state run\n    x = 1\n"));
    assert!(way("go to rn if key right").contains("Did you mean \"run\"?"));
    assert!(way("go to run").contains("Say when"));
    assert!(way("every 2 seconds\n      x = 1").contains("go to idle after 2"));
    assert!(way("every frame\n      go to jump").contains("no state called \"jump\""));
    assert!(wrong("  any state\n    x = 1\n").contains("only ways to other states"));
    assert!(wrong("  state\n").contains("needs a value"));
    let game = Program::new(&["game\n  state idle\n    x = 1\n"]).err().unwrap();
    assert!(game.message.contains("belong to a berry"));
}

#[test]
fn states_inside_states_belong_together() {
    // A berry can put the states of its piece into one of its own.
    let game = "piece Walks\n  state idle\n    go to run if key right\n  state run\n    go to idle if not key right\nberry A\n  use Walks\n  state move\n    go to fall if key down\n    state idle\n    state run\n  state fall\n    go to move after 1\n";
    let p = Program::new(&[game]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((p.kinds[0].states.join(" "), p.kinds[0].outer.clone()), ("idle run move fall".into(), vec![Some(2), Some(2), None, None]));
    let ways: Vec<_> = p.kinds[0].rules.iter().map(|r| (r.from, r.to)).collect();
    assert_eq!(ways, [(Some(0), 1), (Some(1), 0), (Some(2), 3), (Some(3), 2)]);
    let deep = "  state a\n    state b\n      state c\n        x = 1\n      state d\n        go to a after 1\n    state e\n  state f\n  every frame\n    if a == state or not state == b\n      state = b\n";
    let p = Program::new(&[format!("berry A\n{deep}")]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!((p.kinds[0].states.join(" "), p.kinds[0].first_in(4)), ("c d b e a f".into(), 0));

    assert!(wrong("  state a\n    state x\n  state b\n    state x\n").contains("another name"));
    assert!(wrong("  state a\n    state b\n      state a\n").contains("inside itself"));
    assert!(wrong("  state a\n    any state\n      go to a after 1\n").contains("right under the outer state"));
}

#[test]
fn blending_is_for_bones() {
    assert!(wrong("  clip \"run\" 0 to 3 speed 5\n  picture \"a.png\"\n  frames 4\n  start\n    animate \"run\" in 0.5\n").contains("bones"));
    assert!(wrong("  size 5\n  blend 0.5\n").contains("bones"));
    assert!(wrong("  bones \"a.json\"\n  blend -1\n").contains("less than 0"));
}
