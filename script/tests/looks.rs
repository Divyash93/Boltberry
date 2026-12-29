//! Shadows, reliefs, water and trails.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Picture, Program};

fn read(script: &str) -> Program {
    Program::new(&[script]).unwrap_or_else(|e| panic!("line {}: {}\n{script}", e.at.line, e.message))
}

#[test]
fn looks_are_understood() {
    let p = read(
        "berry Wall\n  picture \"wall.png\"\n  frames 2\n  shadow\n  relief \"wall-n.png\"\nberry Glass\n  picture square\n  shadow 0.4\n  relief 0.5\n  every frame\n    shadow = 0\nberry Lake\n  size 400 90\n  water\n  waves 9\nberry Pond\n  water from above\n  color 0 200 90\n  flow = 40\nberry Star\n  trail 0.4\nberry Sword\n  trail 0.2 255 0 9\n  thick 14\n  every frame\n    trail = 0\n",
    );
    let first = |kind: usize, name: &str| p.kinds[kind].columns.iter().find(|c| c.0 == name).map(|c| c.1);
    assert_eq!([0, 1, 2].map(|i| first(i, "shadow")), [Some(1.0), Some(0.4), None]);
    let relief = |i: usize| p.kinds[i].relief.map(|r| (r.file.map(|f| (p.pictures[f].name.as_str(), p.pictures[f].frames)), r.strong));
    assert_eq!([0, 1, 2].map(relief), [Some((Some(("wall-n.png", [2, 1])), 1.0)), Some((None, 0.5)), None]);
    assert_eq!([1, 2, 3].map(|i| p.kinds[i].water), [None, Some(false), Some(true)]);
    assert_eq!((first(2, "waves"), first(2, "reflect"), first(3, "flow")), (Some(9.0), Some(0.5), Some(40.0)));
    assert_eq!((p.kinds[2].picture, p.kinds[2].color[3], p.kinds[3].color), (Picture::Square, 130, [0, 200, 90, 255]));
    assert_eq!([3, 4, 5].map(|i| p.kinds[i].trail), [None, Some(None), Some(Some([255, 0, 9, 255]))]);
    assert_eq!((first(4, "thick"), first(5, "thick"), first(5, "trail")), (Some(0.0), Some(14.0), Some(0.2)));
}

#[test]
fn what_does_not_fit_is_said() {
    for (script, words) in [
        ("berry A\n  text \"Hi\"\n  relief\n", "only for a berry with a picture"),
        ("berry A\n  text \"Hi\"\n  shadow\n", "needs a box"),
        ("berry A\n  fixed\n  shadow\n", "Lamps do not shine"),
        ("berry A\n  parallax 0.5\n  trail 1\n", "can not have a shadow or a trail"),
        ("berry A\n  water\n  picture ball\n", "Water is a box of its own"),
        ("berry A\n  waves 3\n", "needs one more line: water"),
        ("berry A\n  thick 3\n", "needs one more line: trail"),
        ("berry A\n  water deep\n", "water from above"),
        ("berry A\n  trail long\n", "how many seconds"),
        ("berry A\n  shadow dark\n", "shadow 0.5"),
        ("berry A\n  shado 1\n", "Did you mean \"shadow\""),
    ] {
        let e = Program::new(&[script]).err().unwrap_or_else(|| panic!("no mistake in\n{script}"));
        assert!(e.message.contains(words), "{script}-> {}", e.message);
    }
}

#[test]
fn lamps_and_the_sun_have_a_direction() {
    let p = read("game\n  sun\n  sun.length 200\n  start\n    sun.angle += 5\nberry Torch\n  light 300\n  cone 50\n  aim -90\n  every frame\n    aim += 90 * dt\n    cone = 20\nberry Lamp\n  light 90\nberry Spot\n  light 90\n  cone 400\n");
    let first = |kind: usize, name: &str| p.kinds[kind].columns.iter().find(|c| c.0 == name).map(|c| c.1);
    assert_eq!((p.kinds[0].cone, first(0, "cone"), first(0, "aim")), (true, Some(50.0), Some(-90.0)));
    assert_eq!((p.kinds[1].cone, first(1, "cone"), first(1, "aim")), (false, None, None));
    assert_eq!((first(2, "cone"), first(2, "aim")), (Some(360.0), Some(0.0)));
    let shared = |name: &str| p.shared.iter().find(|s| s.0 == name).map(|s| s.1);
    assert_eq!([shared("effect sun"), shared("effect sun.length"), shared("effect sun.angle")], [Some(0.5), Some(200.0), Some(120.0)]);
}

#[test]
fn swimmers_motors_and_ropes_are_understood() {
    let p = read(
        "game\n  start\n    make Boat\n    make Wheel\nberry Boat\n  physics\n  swims\n  start\n    tie to Hook rope 80 color 160 120 80 thick 5 breaks 4\n  every frame\n    if wet > 0.5\n      vy += 3\nberry Hook\nberry Wheel\n  physics\n  turns\n  motor\n  power 3\n  start\n    tie to Boat hinge at x, y breaks 9\n    tie to Hook spring color 1 2 3 strength 2\n  every frame\n    motor = -90\nberry Stone\n  physics\n  swims 0.5\n",
    );
    let first = |kind: usize, name: &str| p.kinds[kind].columns.iter().find(|c| c.0 == name).map(|c| c.1);
    assert_eq!((first(0, "swims"), first(0, "wet"), first(1, "wet"), first(3, "swims")), (Some(2.0), Some(0.0), None, Some(0.5)));
    assert_eq!((first(2, "motor"), first(2, "power")), (Some(360.0), Some(3.0)));
    // Who has such words for values of their own keeps them.
    let own = read("game\n  sun = 5\n  start\n    sun += 1\nberry A\n  power = 7\n  aim = 1\n  wet = 2\n  motor = 3\n  cone = 4\n  swims = 6\n  every frame\n    power += aim + wet + motor + cone + swims + sun\n");
    assert!(own.kinds[0].motor.is_none() && own.kinds[0].swims.is_none() && !own.kinds[0].cone);
    assert!(own.shared.iter().any(|s| s.0 == "sun" && s.1 == 5.0) && !own.shared.iter().any(|s| s.0 == "effect sun"));
}

#[test]
fn what_is_missing_for_them_is_said() {
    let tie = |rest: &str| format!("berry A\n  physics\n  start\n    tie to B {rest}\nberry B\n");
    for (script, words) in [
        ("berry A\n  cone 40\n".into(), "light 200"),
        ("berry A\n  light 90\n  aim 40\n".into(), "cone 60"),
        ("berry A\n  swims\n".into(), "physics"),
        ("berry A\n  solid\n  swims\n".into(), "only for berries with physics"),
        ("berry A\n  physics\n  motor 90\n".into(), "turns"),
        ("berry A\n  physics\n  turns\n  power 2\n".into(), "motor 360"),
        ("game\n  sun 4\n".into(), "from 0 to 1"),
        (tie("rope 80 thick 4"), "color 160 120 80"),
        (tie("hinge color 1 2 3"), "no colour"),
        (tie("rope 80 strength 4"), "Only a spring"),
        (tie("rope 80 red"), "breaks 5"),
    ] {
        let e = Program::new(&[&script]).err().unwrap_or_else(|| panic!("no mistake in\n{script}"));
        assert!(e.message.contains(words), "{script}-> {}", e.message);
    }
}
