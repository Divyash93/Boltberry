use boltberry_bones::*;
use glam::{Vec2, vec2};
use std::sync::Arc;

fn rig(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/rigs/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn at(x: f32, y: f32, rotation: f32) -> Local {
    Local { x, y, rotation, ..Local::default() }
}
/// All corners, colours and pages of a character at some moments of all animations.
fn look(sk: Skeleton) -> Vec<(Vec<Vertex>, Vec<u32>)> {
    let sk = Arc::new(sk);
    let names: Vec<String> = sk.animation_names().map(String::from).collect();
    let mut c = Character::new(sk);
    let mut all = Vec::new();
    for name in std::iter::once(None).chain(names.iter().map(|n| Some(n.as_str()))) {
        for t in [0.0, 0.21, 0.5, 0.97, 1.3] {
            assert!(c.show(name, t));
            let mut out = Triangles::new();
            c.draw(&mut out);
            all.push((out.vertices.clone(), out.indices.clone()));
        }
    }
    all
}
fn assert_same(a: &[(Vec<Vertex>, Vec<u32>)], b: &[(Vec<Vertex>, Vec<u32>)], tolerance: f32) {
    assert_eq!(a.len(), b.len());
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        assert_eq!(a.1, b.1, "look {i}");
        assert_eq!(a.0.len(), b.0.len(), "look {i}");
        for (n, (v, w)) in a.0.iter().zip(&b.0).enumerate() {
            let far = Vec2::from(v.position).distance(w.position.into());
            assert!(far <= tolerance && v.uv == w.uv && v.color == w.color, "look {i}, corner {n}: {v:?} instead of {w:?}");
        }
    }
}

/// A small arm that waves, made only with the functions of the library.
fn arm() -> Project {
    let mut p = Project::new();
    p.add_bone("upper", "root", &at(0.0, 10.0, 0.0), 50.0).unwrap();
    p.add_bone("lower", "upper", &at(50.0, 0.0, 0.0), 40.0).unwrap();
    p.add_bone("hand", "root", &at(40.0, 50.0, 0.0), 0.0).unwrap();
    assert_eq!(p.add_picture("upper", "parts/sleeve", vec2(50.0, 12.0), &at(25.0, 0.0, 0.0)).unwrap(), "sleeve");
    assert_eq!(p.add_picture("lower", "fist", vec2(40.0, 10.0), &at(20.0, 0.0, 0.0)).unwrap(), "fist");
    p.add_picture_to("fist", "open", vec2(40.0, 20.0), &at(20.0, 0.0, 90.0)).unwrap();
    p.add_animation("wave").unwrap();
    p
}

#[test]
fn an_arm_made_here_plays() {
    let mut p = arm();
    p.set_key("wave", Row::Rotate("upper"), 0.0, &[0.0], Ease::SMOOTH).unwrap();
    p.set_key("wave", Row::Rotate("upper"), 1.0, &[90.0], Ease::SMOOTH).unwrap();
    p.set_picture_key("wave", "fist", 0.5, Some("open")).unwrap();
    p.set_event_key("wave", "hello", 0.5).unwrap();
    p.set_key("wave", Row::Color("sleeve"), 0.0, &[1.0, 1.0, 1.0, 1.0], Ease::Linear).unwrap();
    p.set_key("wave", Row::Color("sleeve"), 1.0, &[0.0, 1.0, 1.0, 1.0], Ease::Linear).unwrap();
    p.set_order_key("wave", 0.5, &["fist", "sleeve"]).unwrap();
    assert_eq!(p.duration("wave"), Some(1.0));

    let mut c = Character::new(Arc::new(p.build(None).unwrap()));
    c.play("wave", false);
    assert!(c.bone_position("lower").unwrap().distance(vec2(50.0, 10.0)) < 1e-3);
    c.update(0.25);
    assert!(c.events().next().is_none());
    let turned = (c.bone_position("lower").unwrap() - vec2(0.0, 10.0)).to_angle().to_degrees();
    assert!((turned - 90.0 * Ease::SMOOTH.at(0.25)).abs() < 1e-2, "{turned}");
    assert!(turned < 20.0);
    c.update(0.75);
    assert!(c.bone_position("lower").unwrap().distance(vec2(0.0, 60.0)) < 1e-3);
    assert_eq!(c.events().map(|e| e.name.to_string()).collect::<Vec<_>>(), ["hello"]);
    let mut out = Triangles::new();
    c.draw(&mut out);
    // The fist is behind now, and the sleeve lost its red.
    assert_eq!(c.skeleton().pages()[out.batches[0].page as usize].file, "./images/open.png");
    assert_eq!(out.vertices[0].color, [255; 4]);
    assert_eq!(out.vertices[4].color, [0, 255, 255, 255]);
}

#[test]
fn ik_reaches_the_target() {
    let mut p = arm();
    assert_eq!(p.add_ik("reach", &["upper", "lower"], "hand", true).unwrap(), "reach");
    assert_eq!(p.add_ik("reach", &["hand"], "root", true).unwrap(), "reach2");
    p.remove_ik("reach2").unwrap();
    let c = Character::new(Arc::new(p.build(None).unwrap()));
    let lower = c.skeleton().bone("lower").unwrap();
    assert!(c.bone_transform(lower).transform_point2(vec2(40.0, 0.0)).distance(vec2(40.0, 50.0)) < 1e-2);
    assert_eq!(p.ik_names(), ["reach"]);
    p.remove_ik("reach").unwrap();
    assert!(p.remove_ik("reach").is_err());
    let c = Character::new(Arc::new(p.build(None).unwrap()));
    assert!(c.bone_transform(lower).transform_point2(vec2(40.0, 0.0)).distance(vec2(90.0, 10.0)) < 1e-2);
    assert!(p.add_ik("x", &["lower", "upper"], "hand", true).is_err());
    assert!(p.add_ik("x", &["upper"], "lower", true).is_err());
}

#[test]
fn nothing_is_lost_when_saving() {
    for name in ["all.json", "rich.json", "rich.json.43.json", "motion.json", "picture.json", "showcase.ost", "character_rig.osteon", "boxes.json"] {
        let text = rig(name);
        let p = Project::from_json(&text).unwrap();
        let before: serde_json::Value = serde_json::from_str(&text).unwrap();
        let after: serde_json::Value = serde_json::from_str(&p.to_json()).unwrap();
        assert!(before == after, "{name} changed");
    }
    let mut p = Project::from_json(r#"{"skeleton":{"spine":"4.2.00","mine":[1,2]},"bones":[{"name":"root","icon":"star"},{"name":"b","parent":"root","strange":{"a":0.1}}],"animations":{"a":{"new thing":{"x":1}}}}"#).unwrap();
    p.set_bone("b", &at(0.1, 0.0, 0.0)).unwrap();
    p.set_key("a", Row::Move("b"), 0.1, &[0.3, 0.0], Ease::Linear).unwrap();
    assert_eq!(
        p.to_json(),
        r#"{"skeleton":{"spine":"4.2.00","mine":[1,2]},"bones":[{"name":"root","icon":"star"},{"name":"b","parent":"root","strange":{"a":0.1},"x":0.1}],"animations":{"a":{"new thing":{"x":1},"bones":{"b":{"translate":[{"time":0.1,"x":0.3}]}}}}}"#
    );
}

#[test]
fn new_names_change_nothing_else() {
    for name in ["all.json", "rich.json.43.json", "showcase.ost"] {
        let mut p = Project::from_json(&rig(name)).unwrap();
        let before = look(p.build(None).unwrap());
        for b in p.bone_names() {
            p.rename_bone(&b, &format!("Bone {b}!")).unwrap();
        }
        for s in p.slot_names() {
            p.rename_slot(&s, &format!("Slot {s}!")).unwrap();
        }
        for a in p.animation_names() {
            p.rename_animation(&a, &format!("Anim {a}!")).unwrap();
        }
        let sk = p.build(None).unwrap();
        assert_eq!(sk.warnings(), [""; 0], "{name}");
        assert_same(&look(sk), &before, 0.0);
    }
    let mut p = arm();
    assert!(p.rename_bone("upper", "lower").is_err());
    assert!(p.rename_bone("upper", " ").is_err());
    assert!(p.rename_bone("nobody", "x").is_err());
    assert!(p.rename_slot("fist", "sleeve").is_err());
    p.rename_bone("upper", "upper").unwrap();
    assert_eq!(p.bone_names(), ["root", "upper", "lower", "hand"]);
}

#[test]
fn removing_a_bone_takes_everything_with_it() {
    let mut p = Project::from_json(&rig("all.json")).unwrap();
    let slots = p.slot_names().len();
    p.remove_bone("up").unwrap();
    assert!(p.bone("up").is_none() && p.bone("low").is_none() && p.bone("foot").is_none());
    assert!(p.bone("upU").is_some());
    assert_eq!(p.slot_names().len(), slots - 3);
    assert_eq!(p.ik_names(), ["legU", "look", "lookB"]);
    let sk = p.build(None).unwrap();
    assert_eq!(sk.warnings(), [""; 0]);
    look(sk);
    assert!(p.remove_bone("root").is_err());
    assert!(p.remove_bone("up").is_err());
    // One after the other until only the first is left.
    while p.bone_names().len() > 1 {
        let last = p.bone_names().len() / 2;
        p.remove_bone(&p.bone_names()[last.max(1)].clone()).unwrap();
        let sk = p.build(None).unwrap();
        assert_eq!(sk.warnings(), [""; 0]);
    }
    assert!(p.slot_names().iter().all(|s| p.slot_bone(s) == Some("root")));
}

/// A mesh on three bones, not in a straight row.
fn mesh() -> Project {
    Project::from_json(
        r#"{"skeleton":{"spine":"4.2.00"},"bones":[{"name":"root","rotation":10},{"name":"a","parent":"root","x":10,"rotation":30,"scaleX":2},{"name":"b","parent":"a","x":20,"rotation":-50,"shearY":10},
        {"name":"c","parent":"root","y":20,"rotation":70}],
        "slots":[{"name":"s","bone":"root","attachment":"m"}],
        "skins":[{"name":"default","attachments":{"s":{"m":{"type":"mesh","uvs":[0,0,1,0,1,1],"triangles":[0,1,2],"hull":3,
        "vertices":[1,2,5,6,1, 2,1,3,4,0.5,3,7,8,0.5, 3,1,1,1,0.25,2,2,3,0.25,3,9,1,0.5]}}}}],"animations":{"t":{"bones":{"c":{"rotate":[{},{"time":1,"value":40}]}}}}}"#,
    )
    .unwrap()
}

#[test]
fn meshes_stay_when_bones_change() {
    let first = &look(mesh().build(None).unwrap())[..1];
    let mut p = mesh();
    p.remove_bone("b").unwrap();
    assert_same(&look(p.build(None).unwrap())[..1], first, 1e-3);
    let mut p = mesh();
    p.remove_bone("a").unwrap();
    assert_same(&look(p.build(None).unwrap())[..1], first, 1e-3);

    // "a" comes behind "c" in the file now, so the numbers in the mesh change.
    let mut p = mesh();
    p.set_parent("a", "c", true).unwrap();
    assert_eq!(p.bone_names(), ["root", "c", "a", "b"]);
    assert_eq!(p.parent("a"), Some("c"));
    assert_same(&look(p.build(None).unwrap())[..1], first, 1e-3);
    p.set_parent("a", "root", true).unwrap();
    assert_same(&look(p.build(None).unwrap()), &look(mesh().build(None).unwrap()), 1e-3);
    let mut p = mesh();
    p.set_parent("b", "c", true).unwrap();
    assert_same(&look(p.build(None).unwrap())[..1], first, 1e-3);
    let mut p = mesh();
    p.set_parent("b", "c", false).unwrap();
    assert_eq!(p.bone("b"), mesh().bone("b"));
    assert!(p.set_parent("c", "b", true).is_err());
    assert!(p.set_parent("c", "c", true).is_err());
    assert!(p.set_parent("root", "c", true).is_err());
}

#[test]
fn slots_move_and_draw_order_keys_follow() {
    let order = |p: &Project, t: f32| -> Vec<String> {
        let mut c = Character::new(Arc::new(p.build(None).unwrap()));
        c.show(Some("a"), t);
        c.draw_order().map(|s| c.skeleton().slots()[s].name.clone()).collect()
    };
    let mut p = Project::new();
    p.add_animation("a").unwrap();
    for s in ["1", "2", "3", "4", "5"] {
        p.add_picture("root", s, vec2(1.0, 1.0), &Local::default()).unwrap();
    }
    p.set_order_key("a", 0.0, &["4", "2", "5", "1", "3"]).unwrap();
    p.set_order_key("a", 1.0, &["1", "2", "3", "4", "5"]).unwrap();
    assert_eq!(order(&p, 0.5), ["4", "2", "5", "1", "3"]);
    assert_eq!(order(&p, 1.0), ["1", "2", "3", "4", "5"]);
    p.move_slot("5", 0).unwrap();
    assert_eq!(p.slot_names(), ["5", "1", "2", "3", "4"]);
    assert_eq!(order(&p, 0.5), ["4", "2", "5", "1", "3"]);
    p.remove_slot("2").unwrap();
    assert_eq!(order(&p, 0.5), ["4", "5", "1", "3"]);
    p.add_picture("root", "6", vec2(1.0, 1.0), &Local::default()).unwrap();
    assert_eq!(order(&p, 0.5), ["4", "5", "1", "3", "6"]);
    assert!(p.set_order_key("a", 0.0, &["1", "1", "3", "4", "5"]).is_err());
    assert_eq!(p.key_times("a", Row::Order), [0.0, 1.0]);
    p.remove_key("a", Row::Order, 0.0).unwrap();
    assert_eq!(p.key_times("a", Row::Order), [1.0]);
}

#[test]
fn keys_keep_the_form_of_their_curves() {
    let row = Row::Rotate("upper");
    let close = |a: Option<Ease>, b: [f32; 4]| matches!(a, Some(Ease::Curve(h)) if h.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4));
    let bend = [0.2, 0.7, 0.4, 1.5];
    let mut p = arm();
    p.set_key("wave", row, 0.0, &[0.0], Ease::Linear).unwrap();
    p.set_key("wave", row, 2.0, &[10.0], Ease::Curve(bend)).unwrap();
    assert!(close(p.ease("wave", row, 0.0), bend), "the last key gives its curve to the way to it");
    assert_eq!(p.ease("wave", row, 2.0), Some(Ease::Linear));
    // Another value, another time, another key in between.
    p.set_key("wave", row, 2.0, &[-30.0], Ease::Hold).unwrap();
    assert!(close(p.ease("wave", row, 0.0), bend));
    p.move_key("wave", row, 2.0, 3.0).unwrap();
    assert!(close(p.ease("wave", row, 0.0), bend));
    p.set_key("wave", row, 1.0, &[5.0], Ease::Hold).unwrap();
    assert!(close(p.ease("wave", row, 0.0), bend));
    assert_eq!(p.ease("wave", row, 1.0), Some(Ease::Hold));
    p.remove_key("wave", row, 1.0).unwrap();
    assert!(close(p.ease("wave", row, 0.0), bend));
    p.stretch("wave", 0.5).unwrap();
    assert!(close(p.ease("wave", row, 0.0), bend));
    assert_eq!(p.key_times("wave", row), [0.0, 0.5]);
    assert_eq!(p.key("wave", row, 0.5), Some(vec![-30.0]));
    // The value half way is what the curve says.
    let mut c = Character::new(Arc::new(p.build(None).unwrap()));
    c.show(Some("wave"), 0.25);
    let turned = c.bone_transform(1).matrix2.x_axis.to_angle().to_degrees();
    assert!((turned + 30.0 * Ease::Curve(bend).at(0.5)).abs() < 1e-2, "{turned}");
    // Move the first key behind the last one, and onto it.
    p.move_key("wave", row, 0.0, 1.0).unwrap();
    assert_eq!(p.key_times("wave", row), [0.5, 1.0]);
    p.move_key("wave", row, 1.0, 0.5).unwrap();
    assert_eq!(p.key("wave", row, 0.5), Some(vec![0.0]));
    p.remove_key("wave", row, 0.5).unwrap();
    assert!(p.remove_key("wave", row, 0.5).is_err());
    assert!(p.to_json().contains(r#""animations":{"wave":{}}"#));
    p.set_ease("wave", row, 0.0, Ease::Hold).unwrap_err();
}

#[test]
fn all_eases_begin_at_0_and_end_at_1() {
    for (name, ease) in Ease::ALL {
        assert_eq!((ease.at(0.0), ease.at(1.0)), (0.0, 1.0), "{name}");
        let mut p = arm();
        let row = Row::Move("upper");
        p.set_key("wave", row, 0.5, &[0.0, 5.0], Ease::Linear).unwrap();
        p.set_key("wave", row, 1.5, &[100.0, 5.0], Ease::Linear).unwrap();
        p.set_ease("wave", row, 0.5, ease).unwrap();
        let mut c = Character::new(Arc::new(p.build(None).unwrap()));
        for t in [0.1, 0.5, 0.8] {
            c.show(Some("wave"), 0.5 + t);
            let got = c.bone_position("upper").unwrap();
            assert!((got.x - 100.0 * ease.at(t)).abs() < 0.02 && (got.y - 15.0).abs() < 1e-3, "{name} at {t}: {got}");
        }
    }
}

#[test]
fn a_dragged_bone_gets_the_right_keys() {
    let mut p = arm();
    p.set_bone("upper", &Local { rotation: 170.0, scale_x: 2.0, ..at(3.0, 4.0, 0.0) }).unwrap();
    let first = Local { rotation: 175.0, scale_x: 2.0, ..at(3.0, 4.0, 0.0) };
    p.set_pose_key("wave", "upper", 0.0, &first, Ease::Linear).unwrap();
    assert!(p.key_times("wave", Row::Move("upper")).is_empty(), "nothing moved");
    let second = Local { rotation: -175.0, scale_x: 3.0, shear_y: 7.0, ..at(1.0, 1.0, 0.0) };
    p.set_pose_key("wave", "upper", 1.0, &second, Ease::Linear).unwrap();
    assert_eq!(p.key("wave", Row::Rotate("upper"), 1.0), Some(vec![15.0]), "the short way");
    let mut c = Character::new(Arc::new(p.build(None).unwrap()));
    c.show(Some("wave"), 1.0);
    let got = c.local(1).unwrap();
    assert!((got.rotation - 185.0).abs() < 1e-3 && got.scale_x == 3.0 && got.shear_y == 7.0 && (got.x, got.y) == (1.0, 1.0), "{got:?}");
}

#[test]
fn x_and_y_in_rows_of_their_own() {
    let mut p = Project::from_json(&rig("all.json")).unwrap();
    let row = Row::Move("t1");
    p.set_key("go", row, 0.7, &[1.0, 2.0], Ease::Linear).unwrap();
    assert_eq!(p.key("go", row, 0.7), Some(vec![1.0, 2.0]));
    assert!(p.to_json().contains("translatex") && !p.to_json().contains(r#""t1":{"translate":"#));
    assert_eq!(p.key_times("go", row), [0.0, 0.7, 1.5]);
    assert!(p.set_key("go", Row::Color("skin"), 0.0, &[1.0; 4], Ease::Linear).unwrap_err().contains("two colours"));
}

#[test]
fn events_can_share_a_moment() {
    let mut p = arm();
    for (name, t) in [("step", 0.5), ("shout", 0.5), ("step", 1.0), ("step", 1.0)] {
        p.set_event_key("wave", name, t).unwrap();
    }
    assert_eq!(p.key_times("wave", Row::Event("step")), [0.5, 1.0]);
    p.move_key("wave", Row::Event("step"), 1.0, 0.5).unwrap();
    assert_eq!(p.key_times("wave", Row::Event("step")), [0.5]);
    assert_eq!(p.key_times("wave", Row::Event("shout")), [0.5]);
    p.remove_key("wave", Row::Event("step"), 0.5).unwrap();
    assert_eq!(p.key_times("wave", Row::Event("shout")), [0.5]);
}

#[test]
fn animations_and_pictures() {
    let mut p = arm();
    assert_eq!(p.add_animation("wave").unwrap(), "wave2");
    p.set_key("wave", Row::Scale("upper"), 1.0, &[2.0, 2.0], Ease::Linear).unwrap();
    assert_eq!(p.copy_animation("wave").unwrap(), "wave3");
    assert_eq!(p.duration("wave3"), Some(1.0));
    p.remove_animation("wave").unwrap();
    assert!(p.rename_animation("wave2", "wave3").is_err());
    assert_eq!(p.animation_names(), ["wave2", "wave3"]);

    assert_eq!(p.pictures("fist"), ["fist", "open"]);
    assert_eq!(p.picture("fist", "open").unwrap(), (at(20.0, 0.0, 90.0), vec2(40.0, 20.0)));
    p.set_picture("fist", "open", &at(1.0, 2.0, 3.0)).unwrap();
    assert_eq!(p.picture("fist", "open").unwrap().0, at(1.0, 2.0, 3.0));
    p.show_picture("fist", None).unwrap();
    p.set_slot_color("sleeve", [1.0, 0.0, 0.0, 0.5]).unwrap();
    p.set_slot_bone("sleeve", "hand").unwrap();
    let c = Character::new(Arc::new(p.build(None).unwrap()));
    assert_eq!(c.shown(1), None);
    let mut out = Triangles::new();
    c.draw(&mut out);
    assert_eq!((out.vertices.len(), out.vertices[0].color), (4, [255, 0, 0, 128]));
    assert!(p.show_picture("fist", Some("nothing")).is_err());
    assert!(p.set_picture_key("wave2", "fist", 0.0, Some("nothing")).is_err());
    p.set_picture_key("wave2", "fist", 0.0, None).unwrap();
    assert_eq!(p.picture_key("wave2", "fist", 0.0), Some(None));
    // Wrong numbers never get into the file.
    assert!(p.set_bone("upper", &at(f32::NAN, 0.0, 0.0)).is_err());
    assert!(p.set_key("wave2", Row::Rotate("upper"), -1.0, &[0.0], Ease::Linear).is_err());
    assert!(p.set_key("wave2", Row::Rotate("upper"), 0.0, &[0.0, 1.0], Ease::Linear).is_err());
    assert!(p.set_key("wave2", Row::Rotate("upper"), 0.0, &[f32::INFINITY], Ease::Linear).is_err());
}

#[test]
fn saves_and_opens() {
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let path = folder.join("arm.ost");
    let p = arm();
    p.save(&path).unwrap();
    p.save(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), p);
    assert_eq!(std::fs::read_dir(folder).unwrap().filter(|f| f.as_ref().unwrap().path().extension().is_some_and(|e| e == "new")).count(), 0);
    let sk = Skeleton::load(&path).unwrap();
    assert!(std::path::Path::new(&sk.pages()[0].file).ends_with("images/parts/sleeve.png"));
    assert!(p.save(folder.join("not there/arm.ost")).unwrap_err().starts_with("Cannot save"));
}
