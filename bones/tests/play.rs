use boltberry_bones::*;
use glam::vec2;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

/// Counts how often this thread asks for memory.
struct Counter;
thread_local!(static ASKED: Cell<usize> = const { Cell::new(0) });
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let _ = ASKED.try_with(|n| n.set(n.get() + 1));
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let _ = ASKED.try_with(|c| c.set(c.get() + 1));
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static COUNTER: Counter = Counter;

fn load(name: &str) -> Arc<Skeleton> {
    Arc::new(Skeleton::load(format!("{}/tests/data/rigs/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap())
}

#[test]
fn playing_asks_for_no_memory() {
    for name in ["showcase.json", "all.json", "motion.json", "clip.json"] {
        let sk = load(name);
        let names: Vec<String> = sk.animation_names().map(String::from).collect();
        let mut c = Character::new(sk);
        c.set_default_fade(0.2);
        let mut out = Triangles::new();
        let mut points = Vec::new();
        let mut asked = 0;
        for frame in 0..2400 {
            if frame == 1200 {
                // Everything has been played once, all memory has its size.
                asked = ASKED.get();
            }
            if frame % 15 == 0 {
                c.play(&names[frame / 15 % names.len()], frame % 2 == 0);
            }
            c.update(1.0 / 60.0);
            out.clear();
            c.draw(&mut out);
            c.boxes(&mut points, |_, _, _| {});
            c.bounds();
            c.events().for_each(drop);
        }
        assert_eq!(ASKED.get() - asked, 0, "{name}");
    }
}

#[test]
fn boxes_like_in_osteon() {
    let mut c = Character::new(load("boxes.json"));
    let boxes = |c: &Character, kind: Option<BoxKind>| {
        let (mut points, mut found) = (Vec::new(), Vec::new());
        c.boxes(&mut points, |k, _, p| {
            if kind.is_none_or(|w| w == k) {
                found.push(p.to_vec());
            }
        });
        found
    };
    assert_eq!(boxes(&c, None).len(), 3);
    assert_eq!(boxes(&c, Some(BoxKind::Hurt)).len(), 1);
    let hit = boxes(&c, Some(BoxKind::Hit));
    assert_eq!(hit.len(), 1);
    assert!(hit[0][0].distance(vec2(105.0, 40.0)) < 1e-3 && hit[0][2].distance(vec2(95.0, 60.0)) < 1e-3);
    let on: Vec<usize> = (1..=4)
        .map(|f| {
            assert!(c.show(Some("punch"), f as f32 / 30.0));
            boxes(&c, Some(BoxKind::Hit)).len()
        })
        .collect();
    assert_eq!(on, [0, 1, 1, 0]);
}

#[test]
fn place_size_colour_and_bounds() {
    let mut c = Character::new(load("showcase.json"));
    let (low, high) = c.bounds().unwrap();
    let head = c.bone_position("head").unwrap();
    assert!(c.bone_position("nobody").is_none());
    assert!(low.x < head.x && head.x < high.x && low.y < head.y && head.y < high.y);
    let mut out = Triangles::new();
    c.draw(&mut out);
    for v in &out.vertices {
        let p: glam::Vec2 = v.position.into();
        assert!(p.cmpge(low - 1e-3).all() && p.cmple(high + 1e-3).all());
    }
    c.set_position(vec2(100.0, 50.0));
    c.set_scale(vec2(-2.0, 2.0));
    c.color = [1.0, 0.5, 1.0, 0.5];
    c.update(0.0);
    let (low2, high2) = c.bounds().unwrap();
    assert!(low2.distance(vec2(100.0 - 2.0 * high.x, 50.0 + 2.0 * low.y)) < 0.01);
    assert!(high2.distance(vec2(100.0 - 2.0 * low.x, 50.0 + 2.0 * high.y)) < 0.01);
    out.clear();
    c.draw(&mut out);
    assert_eq!(out.vertices[0].color, [255, 128, 255, 128]);
    // The editor finds what is under the mouse, and where a bone goes when it is dragged.
    let bone = c.skeleton().bone("head").unwrap();
    let slot = c.slot_at(c.bone_position("head").unwrap()).unwrap();
    assert!(slot < c.skeleton().slots().len());
    assert_eq!(c.slot_at(vec2(1e6, 0.0)), None);
    let to = c.bone_position("head").unwrap() + vec2(13.0, 7.0);
    let p = c.seen_from_parent(bone, to);
    let mut l = c.local(bone).unwrap();
    (l.x, l.y) = (p.x, p.y);
    c.set_local(bone, l);
    c.place_bones();
    assert!(c.bone_position("head").unwrap().distance(to) < 0.01);
}

#[test]
fn skins_and_wrong_names() {
    let mut c = Character::new(load("all.json"));
    assert_eq!(c.skeleton().skin_names().collect::<Vec<_>>(), ["default", "armour"]);
    let mut without = Triangles::new();
    c.draw(&mut without);
    assert!(c.set_skin("armour"));
    assert_eq!(c.skin(), "armour");
    c.update(0.0);
    let mut with = Triangles::new();
    c.draw(&mut with);
    assert_ne!(with.vertices.len(), without.vertices.len());
    assert!(!c.set_skin("nothing") && !c.play("nothing", true) && !c.queue(0, "nothing", true, 0.0) && !c.set_fade("go", "nothing", 1.0));
    assert!(!c.show(Some("nothing"), 0.0));
    assert_eq!(c.playing(0), None);
    assert_eq!(c.playing(9999), None);
    c.set_mask(0, &["nobody"]);
    c.set_local(9999, Local::default());
    assert_eq!(c.local(9999), None);
    assert_eq!(c.shown(9999), None);
    assert_eq!(c.point(9999), None);
    c.update(0.1);
}

#[test]
fn strange_times_do_not_break_anything() {
    for name in ["all.json", "motion.json", "showcase.json"] {
        let sk = load(name);
        let mut c = Character::new(sk.clone());
        let names: Vec<String> = sk.animation_names().map(String::from).collect();
        let mut out = Triangles::new();
        for (i, delta) in [0.0, f32::NAN, 1e-30, 1e9, f32::INFINITY, -1.0, f32::NEG_INFINITY, 0.016, 1e30, 0.016].into_iter().cycle().take(60).enumerate() {
            c.play(&names[i % names.len()], i % 3 != 0);
            c.set_speed([1.0, 0.0, -1.0, f32::NAN, 1e20][i % 5]);
            c.set_track_speed(0, [1.0, f32::INFINITY, -3.0][i % 3]);
            c.set_strength(0, [1.0, f32::NAN, 5.0, -1.0][i % 4]);
            c.queue(0, &names[(i + 1) % names.len()], true, [0.0, f32::NAN, -5.0, 1e30][i % 4]);
            c.play_blend(1, &[(0.0, &names[0]), (f32::NAN, &names[i % names.len()])], f32::NAN, true);
            c.set_track_time(0, [f32::NAN, 1e30, -4.0][i % 3]);
            c.set_position(vec2([0.0, f32::NAN, 1e30][i % 3], 0.0));
            c.update(delta);
            out.clear();
            c.draw(&mut out);
            c.bounds();
        }
        // Healthy again after normal values.
        c.set_speed(1.0);
        c.stop(0);
        c.stop(1);
        c.teleport(vec2(1.0, 2.0));
        c.play(&names[0], true);
        c.set_track_speed(0, 1.0);
        c.set_strength(0, 1.0);
        c.reset_physics();
        for _ in 0..30 {
            c.update(0.016);
        }
        out.clear();
        c.draw(&mut out);
        assert!(out.vertices.iter().all(|v| v.position[0].is_finite() && v.position[1].is_finite()), "{name}");
    }
}
