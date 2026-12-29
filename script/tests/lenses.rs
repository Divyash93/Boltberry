//! Berries that show what a camera of their own sees.

use boltberry_script::{LENS, Program};

fn wrong(text: &str) -> String {
    Program::new(&[text]).err().unwrap_or_else(|| panic!("no mistake in {text}")).message
}

fn program(text: &str) -> Program {
    Program::new(&[text]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message))
}

#[test]
fn a_berry_can_have_a_camera() {
    let p = program(
        "game\n  world 3000 600\nberry A\nberry B\n  seen Map\nberry Left\n  camera A B\n  fills left\n  camera.speed 4\n  camera.zoom 2\n\
         berry Map\n  camera world\n  fixed\n  camera.hides A\n  every frame\n    camera.zoom = 3\n    x = camera.x\n",
    );
    let left = p.kinds[2].lens.as_ref().unwrap();
    assert_eq!((left.follows.clone(), left.follow.speed, left.whole, left.fills), (vec![0, 1], 4.0, false, Some([0.0, 0.0, 0.5, 1.0])));
    assert!(p.kinds[2].fixed && p.kinds[2].color == [255; 4]);
    let first = p.kinds[2].lens_values().unwrap();
    assert_eq!(p.kinds[2].columns[first + 2], ("camera zoom".into(), 2.0));
    assert_eq!(p.kinds[2].columns[first + LENS.len() - 1].0, "camera high");
    let map = p.kinds[3].lens.as_ref().unwrap();
    assert!(map.whole && map.hides == [0] && map.place == 1 && p.kinds[1].seen_by == [3]);
    // The map is in front of the half of the window, and that is in front of the world.
    assert!(p.kinds[3].layer > p.kinds[2].layer && p.kinds[2].layer > p.kinds[0].layer);
    // Its own camera, so the one of the game does not move.
    assert!(!p.shared.iter().any(|s| s.0.starts_with("camera")));
}

#[test]
fn mistakes_say_what_to_write() {
    for (text, words) in [
        ("berry A\n  camera\n", "camera Player"),
        ("berry A\n  camera Nobody\n", "Nobody"),
        ("berry A\n  camera world\n", "world 3000 640"),
        ("berry A\n  fills left\n", "camera Player"),
        ("berry A\n  camera 0 0\n  fills middle\n", "topleft"),
        ("berry A\n  camera 0 0\n  picture square\n", "Make two berries"),
        ("berry A\n  camera 0 0\n  camera.zoom 0\n", "more than 0"),
        ("berry A\nberry B\n  seen A\n", "has no camera"),
        ("berry A\n  camera.hides A\n", "one more line"),
    ] {
        let message = wrong(text);
        assert!(message.contains(words), "{text}\n gave: {message}");
    }
    // These words are still free for own values.
    program("berry A\n  seen = 1\n  fills = 2\n  every frame\n    seen += fills\n");
}
