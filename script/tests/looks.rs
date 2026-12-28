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
