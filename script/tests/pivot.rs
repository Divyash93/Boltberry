//! Berries that turn around another point than their middle.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::Program;

fn first(text: &str) -> Option<[f32; 4]> {
    let p = Program::new(&[text]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
    let kind = &p.kinds[0];
    kind.pivot().map(|first| std::array::from_fn(|i| kind.columns[first + i].1))
}

#[test]
fn a_pivot_is_a_side_a_corner_or_a_place() {
    let berry = |lines: &str| first(&format!("berry A\n  size 40 10\n{lines}"));
    assert_eq!(berry(""), None);
    assert_eq!(berry("  pivot left\n"), Some([-20.0, 0.0, 0.0, 0.0]));
    assert_eq!(berry("  pivot bottom right\n  y = 7\n"), Some([20.0, -5.0, 0.0, 7.0]));
    assert_eq!(berry("  pivot top left\n"), Some([-20.0, 5.0, 0.0, 0.0]));
    assert_eq!(berry("  pivot center\n"), Some([0.0; 4]));
    assert_eq!(berry("  pivot -3 -4.5\n"), Some([-3.0, -4.5, 0.0, 0.0]));
    assert_eq!(berry("  pivoty = 6\n"), Some([0.0, 6.0, 0.0, 0.0]));
    assert_eq!(berry("  every frame\n    pivotx = 3\n"), Some([0.0; 4]));
    assert_eq!(first("game\n  start\n    make A at 1, 2\n      pivotx = 5\nberry A\n"), Some([0.0; 4]));
}

#[test]
fn a_side_waits_for_the_size_of_the_picture() {
    let mut p = Program::new(&["berry A\n  picture \"door.png\"\n  size 80\n  pivot top right\n"]).unwrap();
    p.kinds[0].fit([100.0, 50.0]);
    let at = p.kinds[0].pivot().unwrap();
    assert_eq!([p.kinds[0].columns[at].1, p.kinds[0].columns[at + 1].1], [40.0, 20.0]);
}

#[test]
fn mistakes_are_explained() {
    let wrong = |lines: &str| Program::new(&[format!("berry A\n{lines}")]).err().expect("a mistake").message;
    assert!(wrong("  pivot left right\n").contains("both sides"));
    assert!(wrong("  pivot 5\n").contains("pivot left"));
    assert!(wrong("  pivot middle\n").contains("pivot left"));
    assert!(wrong("  pivot left\n  pivotx = 5\n").contains("already given"));
    assert!(wrong("  text \"Hi\"\n  pivot left\n").contains("align left"));
}
