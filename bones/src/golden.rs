//! Compares poses with files made by Osteon's own C++ engine (tools/golden_dump.cpp in the Osteon repository).

use crate::machine::{StateMachine, StateRunner};
use crate::{Character, Skeleton};
use glam::Vec2;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)
}

/// The largest differences that were seen.
#[derive(Default, Debug)]
struct Seen {
    checks: usize,
    /// Bone directions and colours, which are around 1.
    small: f64,
    /// Positions, in units of the skeleton, and compared with their own size (at least 1).
    position: f64,
    relative: f64,
    failures: Vec<String>,
}

impl Seen {
    fn near(&mut self, want: f64, got: f32, position: bool, tolerance: (f64, f64), what: impl Fn() -> String) {
        let off = (want - f64::from(got)).abs();
        self.checks += 1;
        if position {
            self.position = self.position.max(off);
            self.relative = self.relative.max(off / want.abs().max(1.0));
        } else {
            self.small = self.small.max(off);
        }
        if off.is_nan() || off > tolerance.0 + tolerance.1 * want.abs() {
            self.failures.push(format!("{}: {got} instead of {want}", what()));
        }
    }

    fn same<T: PartialEq + std::fmt::Debug>(&mut self, want: T, got: T, what: impl Fn() -> String) {
        self.checks += 1;
        if want != got {
            self.failures.push(format!("{}: {got:?} instead of {want:?}", what()));
        }
    }

    fn pose(&mut self, label: &str, want: &Value, c: &Character, tolerance: (f64, f64)) {
        for (i, bone) in want["bones"].as_array().unwrap().iter().enumerate() {
            let m = &c.mats[i];
            for (k, got) in [m.a, m.b, m.c, m.d, m.x, m.y].into_iter().enumerate() {
                self.near(bone[k].as_f64().unwrap(), got, k > 3, tolerance, || format!("{label} bone {i} [{k}]"));
            }
        }
        let order: Vec<u32> = want["drawOrder"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect();
        self.same(&order, &c.pose.order, || format!("{label} draw order"));
        for s in want["slots"].as_array().unwrap() {
            let slot = s["i"].as_u64().unwrap() as usize;
            let at = c.skeleton().color_at(slot);
            for k in 0..4 {
                self.near(s["color"][k].as_f64().unwrap(), c.pose.values[at + k], false, tolerance, || format!("{label} slot {slot} colour {k}"));
            }
            let d = c.drawing();
            let mut points = Vec::new();
            if let Some(a) = d.attachment(slot) {
                d.picture_points(slot, a, |p| points.extend(p));
            }
            let want_points = s.get("verts").and_then(Value::as_array).cloned().unwrap_or_default();
            self.same(want_points.len(), points.len(), || format!("{label} slot {slot} number of points"));
            if !want_points.is_empty() {
                self.same(s["att"].as_str(), c.shown(slot), || format!("{label} slot {slot} attachment"));
            }
            for (k, (want, got)) in want_points.iter().zip(points).enumerate() {
                self.near(want.as_f64().unwrap(), got, true, tolerance, || format!("{label} slot {slot} point {k}"));
            }
        }
    }

    fn finish(self, what: &str) {
        println!("{what}: {} checks, largest difference: direction/colour {:.2e}, position {:.2e}, position/size {:.2e}", self.checks, self.small, self.position, self.relative);
        assert!(self.failures.is_empty(), "{what}: {} of {} differ\n{}", self.failures.len(), self.checks, self.failures[..self.failures.len().min(25)].join("\n"));
    }
}

fn check_samples(skeleton: &Arc<Skeleton>, golden: &Value, tolerance: (f64, f64), what: &str) {
    let mut seen = Seen::default();
    for sample in golden["samples"].as_array().unwrap().iter().filter(|s| s.get("script").is_none()) {
        let name = sample["name"].as_str().unwrap();
        let p: Vec<&str> = name.split(':').collect();
        let mut c = Character::new(skeleton.clone());
        let skin = if p[0] == "apply" { p.get(3) } else { p.get(5) };
        if let Some(skin) = skin {
            assert!(c.set_skin(skin));
        }
        if p[0] == "apply" {
            assert!(c.show(Some(p[1]), p[2].parse().unwrap()));
        } else {
            assert!(c.play(p[1], true));
            c.animate(p[3].parse().unwrap());
            assert!(c.play(p[2], true));
            c.animate(p[4].parse().unwrap());
            c.reset_physics();
            c.place_bones();
        }
        seen.pose(name, sample, &c, tolerance);
    }
    seen.finish(what);
}

pub(crate) fn read_json(path: PathBuf) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn check_file(rig: &str, golden: &str) {
    check_samples(&Arc::new(Skeleton::load(data(rig)).unwrap()), &read_json(data(golden)), (2e-3, 1e-4), &format!("{rig} / {golden}"));
}

#[test]
fn character_rig_is_like_osteon() {
    check_file("rigs/character_rig.osteon", "golden/golden_character_rig.json");
}

#[test]
fn rich_is_like_osteon() {
    check_file("rigs/rich.json", "golden/golden_rich.json");
}

#[test]
fn rich_in_the_4_3_form_is_like_osteon() {
    check_file("rigs/rich.json.43.json", "golden/golden_rich.json");
}

#[test]
fn picture_rig_is_like_osteon() {
    check_file("rigs/picture.json", "golden/golden_picture_rig.json");
}

/// Plays the scripts in a golden file step by step. Returns the number of compared frames.
fn check_scripts(skeleton: &Arc<Skeleton>, golden: &Value, tolerance: (f64, f64), seen: &mut Seen) -> usize {
    let mut frames = 0;
    for sample in golden["samples"].as_array().unwrap().iter().filter(|s| s.get("script").is_some()) {
        let name = sample["name"].as_str().unwrap();
        let script = &sample["script"];
        let mut c = Character::new(skeleton.clone());
        if let Some(skin) = script["skin"].as_str() {
            assert!(c.set_skin(skin));
        }
        if let Some(mix) = script["mix"].as_f64() {
            c.set_default_fade(mix as f32);
        }
        let mut runner = script.get("machine").map(|m| StateRunner::new(Arc::new(StateMachine::from_value(m, skeleton).unwrap())));
        let mut fired = Vec::new();
        let mut frame = 0;
        for s in script["steps"].as_array().unwrap() {
            let f = |i: usize| s[i].as_f64().unwrap() as f32;
            let track = s[1].as_u64().unwrap_or(0) as usize;
            let word = |i: usize| s[i].as_str().unwrap();
            let on = |i: usize| s[i].as_bool().unwrap();
            match word(0) {
                "play" if s[2].is_null() => {
                    c.player.play(track, crate::data::NONE, on(3));
                }
                "play" => assert!(c.play_on(track, word(2), on(3))),
                "queue" => assert!(c.queue(track, word(2), on(3), f(4))),
                "empty" => c.fade_out(track, f(2)),
                "speed" => c.set_track_speed(track, f(2)),
                "alpha" => c.set_strength(track, f(2)),
                "additive" => c.set_additive(track, on(2)),
                "mask" => {
                    let bones: Vec<&str> = s[2].as_array().unwrap().iter().map(|b| b.as_str().unwrap()).collect();
                    c.set_mask(track, &bones);
                }
                "blend" => {
                    let clips: Vec<(f32, &str)> = s[2].as_array().unwrap().iter().map(|c| (c[1].as_f64().unwrap() as f32, c[0].as_str().unwrap())).collect();
                    assert!(c.play_blend(track, &clips, f(3), on(4)));
                }
                "blendValue" => c.set_blend(track, f(2)),
                "bool" => assert!(runner.as_mut().unwrap().set(word(1), if on(2) { 1.0 } else { 0.0 })),
                "float" => assert!(runner.as_mut().unwrap().set(word(1), f(2))),
                "trigger" => assert!(runner.as_mut().unwrap().trigger(word(1))),
                "place" => {
                    c.set_position(Vec2::new(f(1), f(2)));
                    c.set_scale(Vec2::new(f(3), f(4)));
                }
                "update" => {
                    for _ in 0..s[2].as_u64().unwrap() {
                        match &mut runner {
                            Some(r) => r.update(&mut c, f(1)),
                            None => c.update(f(1)),
                        }
                        fired.extend(c.events().map(|e| format!("{}:{}", e.track, e.name)));
                    }
                }
                "sample" => {
                    let want = &sample["frames"][frame];
                    let label = format!("{name} frame {frame}");
                    let events: Vec<String> = want["events"].as_array().unwrap().iter().map(|e| e.as_str().unwrap().to_string()).collect();
                    seen.same(events, std::mem::take(&mut fired), || format!("{label} events"));
                    seen.same(want["state"].as_str().unwrap(), runner.as_ref().map_or("", |r| r.state()), || format!("{label} state"));
                    seen.pose(&label, &want["pose"], &c, tolerance);
                    frame += 1;
                    frames += 1;
                }
                other => panic!("unknown step {other}"),
            }
        }
    }
    frames
}

#[test]
fn motion_is_like_osteon() {
    let skeleton = Arc::new(Skeleton::load(data("rigs/motion.json")).unwrap());
    let mut seen = Seen::default();
    assert_eq!(check_scripts(&skeleton, &read_json(data("golden/golden_motion.json")), (5e-3, 2e-4), &mut seen), 661);
    seen.finish("motion");
}

/// A rig with everything: all inherit modes, IK of all kinds, transform, path, physics and slider constraints, weights,
/// linked meshes, deforms, two colours, draw order, skins, and characters that are moved, turned over and scaled.
#[test]
fn everything_is_like_osteon() {
    let skeleton = Arc::new(Skeleton::load(data("rigs/all.json")).unwrap());
    assert_eq!(skeleton.warnings(), [""; 0]);
    let golden = read_json(data("golden/golden_all.json"));
    let mut seen = Seen::default();
    let tolerance = (2.5e-2, 1e-4);
    // A leg that is almost straight is very sensitive: the last digit of the cosine turns it by 0.0005 radians. Even with
    // the same sine and cosine as Osteon the difference is 0.013 units there.
    assert_eq!(check_scripts(&skeleton, &golden, tolerance, &mut seen), 190);
    seen.finish("all, scripts");
    check_samples(&skeleton, &golden, tolerance, "all, samples");
}

#[test]
fn showcase_is_like_osteon() {
    check_file("rigs/showcase.json", "golden/golden_showcase.json");
    check_file("rigs/showcase.ost", "golden/golden_showcase.json");
}

/// Compares live with Osteon's own tool, for files that are not part of this library. The tool only prints.
/// `cargo test --release -- --ignored --nocapture owner`
#[test]
#[ignore = "needs files and a program on the owner's computer"]
fn files_of_the_owner_are_like_osteon() {
    let desktop = Path::new("C:/Users/Div/Desktop");
    let tool = desktop.join("Osteon2D-next/build/osteon_golden.exe");
    for file in ["ocean glow/stingray/stingray.osteon", "ocean glow/boat-with-lamp/boat-with-lamp.osteon", "Beyond the Beacon/Animations/protagonist.osteon"] {
        let path = desktop.join(file);
        if !path.is_file() || !tool.is_file() {
            println!("not found: {}", path.display());
            continue;
        }
        let skeleton = Arc::new(Skeleton::load(&path).unwrap());
        println!("{file}: {} bones, {} pages, first {:?}, warnings {:?}", skeleton.bones().len(), skeleton.pages().len(), skeleton.pages()[0].file, skeleton.warnings());
        let missing = skeleton.pages().iter().filter(|p| !Path::new(&p.file).is_file()).count();
        println!("  picture files that are not there: {missing}");
        let names: Vec<&str> = skeleton.animation_names().collect();
        let mut scenes: Vec<String> = Vec::new();
        for (i, name) in names.iter().enumerate() {
            let length = skeleton.duration(i);
            scenes.extend((0..7).map(|k| format!("apply:{name}:{}", length * k as f32 / 6.0)));
            scenes.push(format!("state:{name}:{}:{}:0.09", names[(i + 1) % names.len()], length * 0.4));
        }
        for part in scenes.chunks(20) {
            let out = std::process::Command::new(&tool).arg(&path).args(part).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            check_samples(&skeleton, &serde_json::from_slice(&out.stdout).unwrap(), (0.1, 1e-4), file);
        }
    }
}

/// Files that were changed and saved here must open in Osteon's engine and look the same there.
#[test]
#[ignore = "needs a program on the owner's computer"]
fn saved_files_open_in_osteon() {
    use crate::{Ease, Project, Row};
    let tool = Path::new("C:/Users/Div/Desktop/Osteon2D-next/build/osteon_golden.exe");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/tmp");
    std::fs::create_dir_all(&folder).unwrap();
    let compare = |p: &Project, name: &str| {
        let path = folder.join(name);
        p.save(&path).unwrap();
        let skeleton = Arc::new(Skeleton::load(&path).unwrap());
        let mut args = Vec::new();
        for (i, a) in skeleton.animation_names().enumerate() {
            args.extend((0..5).map(|k| format!("apply:{a}:{}", skeleton.duration(i) * k as f32 / 4.0)));
        }
        let out = std::process::Command::new(tool).arg(&path).args(args).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        check_samples(&skeleton, &serde_json::from_slice(&out.stdout).unwrap(), (2.5e-2, 1e-4), name);
    };
    let at = |x: f32, y: f32, rotation: f32| crate::Local { x, y, rotation, ..Default::default() };

    let mut p = Project::new();
    p.add_bone("upper", "root", &at(0.0, 10.0, 0.0), 50.0).unwrap();
    p.add_bone("lower", "upper", &at(50.0, 0.0, 20.0), 40.0).unwrap();
    p.add_bone("hand", "root", &at(40.0, 50.0, 0.0), 0.0).unwrap();
    p.add_picture("upper", "sleeve", glam::vec2(50.0, 12.0), &at(25.0, 0.0, 0.0)).unwrap();
    p.add_picture("lower", "fist", glam::vec2(40.0, 10.0), &at(20.0, 0.0, 0.0)).unwrap();
    p.add_picture_to("fist", "open", glam::vec2(40.0, 20.0), &at(20.0, 0.0, 90.0)).unwrap();
    p.add_ik("reach", &["upper", "lower"], "hand", false).unwrap();
    p.add_animation("wave").unwrap();
    for (i, (_, ease)) in Ease::ALL.into_iter().enumerate() {
        let t = i as f32 * 0.13;
        p.set_key("wave", Row::Move("hand"), t, &[(i * 37 % 50) as f32, (i * 23 % 40) as f32], ease).unwrap();
        p.set_key("wave", Row::Scale("lower"), t, &[1.0 + (i % 3) as f32 * 0.2, 1.0], ease).unwrap();
        p.set_key("wave", Row::Color("fist"), t, &[(i % 4) as f32 / 3.0, 1.0, 0.5, 1.0], ease).unwrap();
        p.set_picture_key("wave", "fist", t, [None, Some("open"), Some("fist")][i % 3]).unwrap();
    }
    p.set_order_key("wave", 0.5, &["fist", "sleeve"]).unwrap();
    p.set_event_key("wave", "hello", 0.5).unwrap();
    compare(&p, "arm.ost");

    let mut p = Project::load(data("rigs/all.json")).unwrap();
    compare(&p, "all.json");
    p.rename_bone("hip", "Hüfte \"1\"").unwrap();
    p.remove_bone("pA1").unwrap();
    p.remove_bone("in3").unwrap();
    p.set_parent("in1", "src", true).unwrap();
    p.move_slot("skin", 7).unwrap();
    p.remove_slot("flat").unwrap();
    p.stretch("go", 3.0).unwrap();
    compare(&p, "all_changed.json");
    let mut p = Project::load(data("rigs/showcase.ost")).unwrap();
    p.set_parent(&p.bone_names()[9].clone(), "root", true).unwrap();
    compare(&p, "showcase_changed.ost");
}
