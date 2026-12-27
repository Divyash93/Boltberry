//! Broken files give an error in plain words or play as far as they can. They never crash.

use boltberry_bones::*;
use serde_json::{Value, json};
use std::sync::Arc;

fn rig(name: &str) -> String {
    std::fs::read_to_string(format!("{}/tests/data/rigs/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn error(json: &str) -> String {
    match Skeleton::from_json(json, None) {
        Ok(_) => panic!("this should be refused: {json}"),
        Err(e) => e,
    }
}
/// Uses everything that a skeleton has.
fn play(sk: Skeleton) {
    let sk = Arc::new(sk);
    let names: Vec<String> = sk.animation_names().map(String::from).collect();
    let skins: Vec<String> = sk.skin_names().map(String::from).collect();
    let mut c = Character::new(sk);
    let mut out = Triangles::new();
    for name in names.iter().take(4) {
        c.play(name, true);
        c.set_skin(&skins[out.vertices.len() % skins.len()]);
        for _ in 0..3 {
            c.update(0.11);
            out.clear();
            c.draw(&mut out);
        }
    }
    out.clear();
    c.draw(&mut out);
    assert!(out.indices.iter().all(|i| (*i as usize) < out.vertices.len()));
    c.bounds();
    c.boxes(&mut Vec::new(), |_, _, _| {});
}

/// The same steps on every run.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }
}

#[test]
fn messages_in_plain_words() {
    assert_eq!(error(""), "The file is empty");
    assert!(error("hello").starts_with("This is not a skeleton"));
    assert!(error("{\"bones\": [").starts_with("The file is damaged or cut off (line 1"));
    assert!(error(r#"{"skeleton":{"spine":"3.8.99"}}"#).contains("old version 3.8.99"));
    assert!(error(r#"{"bones":5}"#).contains("\"bones\" should be a list"));
    assert!(error(r#"{"bones":[{"name":"root"},{"name":"b"}]}"#).contains("has no parent"));
    assert!(error(r#"{"bones":[{"name":"root"},{"name":"b","parent":"c"},{"name":"c","parent":"b"}]}"#).contains("hangs on \"c\""));
    assert!(error(r#"{"bones":[{"name":"root"}],"slots":[{"name":"s","bone":"x"}]}"#).contains("which is not in the file"));
    let e = Skeleton::load("no such file.json").err().unwrap();
    assert!(e.starts_with("Cannot read no such file.json"), "{e}");
    let folder = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(folder.join("binary.skel"), [1, 2, 3]).unwrap();
    assert!(Skeleton::load(folder.join("binary.skel")).err().unwrap().contains("File > Export > JSON"));
    std::fs::write(folder.join("picture.json"), [0xff, 0xfe, 0x00]).unwrap();
    assert!(Skeleton::load(folder.join("picture.json")).err().unwrap().contains("not a text file"));
}

#[test]
fn empty_and_tiny_files_play() {
    for json in ["{}", r#"{"bones":[]}"#, r#"{"bones":[{"name":"root"}],"animations":{"a":{}}}"#, r#"{"bones":null,"slots":null,"skins":null}"#] {
        play(Skeleton::from_json(json, None).unwrap());
        Project::from_json(json).unwrap().add_bone("b", "root", &Local::default(), 1.0).unwrap();
    }
}

#[test]
fn deep_and_long() {
    // Very deep JSON, a chain of 20,000 bones, and few letters that ask for a lot of memory.
    let deep = "[".repeat(200_000);
    error(&format!(r#"{{"bones":{deep}"#));
    let mut bones = vec![json!({"name": "b0"})];
    bones.extend((1..20_000).map(|i| json!({"name": format!("b{i}"), "parent": format!("b{}", i - 1), "x": 1})));
    let sk = Skeleton::from_json(&json!({ "bones": bones }).to_string(), None).unwrap();
    let c = Character::new(Arc::new(sk));
    assert_eq!(c.bone_position("b19999").unwrap().x, 19999.0);
    for (key, value) in [("count", 2_000_000_000), ("vertexCount", 2_000_000_000), ("digits", 2_000_000_000), ("start", i32::MAX)] {
        for kind in ["region", "path", "mesh", "clipping", "boundingbox"] {
            let mut a = json!({"type": kind, "width": 1, "height": 1, "vertices": [], "uvs": [], "triangles": [], "sequence": {"count": 3}});
            a[key] = value.into();
            a["sequence"][key] = value.into();
            let file = json!({"bones": [{"name": "root"}], "slots": [{"name": "s", "bone": "root", "attachment": "a"}], "skins": [{"name": "default", "attachments": {"s": {"a": a}}}]});
            if let Ok(sk) = Skeleton::from_json(&file.to_string(), None) {
                play(sk);
            }
        }
    }
}

#[test]
fn cut_off_files() {
    for name in ["clip.json", "rich.json", "boxes.json"] {
        let text = rig(name);
        for end in (0..text.len()).step_by(text.len() / 150 + 1) {
            if let Some(part) = text.get(..end) {
                assert!(Skeleton::from_json(part, None).is_err());
            }
        }
    }
}

/// All places in the file, as a path of numbers.
fn places(v: &Value, path: &mut Vec<usize>, all: &mut Vec<Vec<usize>>) {
    all.push(path.clone());
    let inner: Vec<&Value> = match v {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => o.values().collect(),
        _ => return,
    };
    for (i, v) in inner.into_iter().enumerate() {
        path.push(i);
        places(v, path, all);
        path.pop();
    }
}
fn at<'a>(mut v: &'a mut Value, path: &[usize]) -> &'a mut Value {
    for &i in path {
        v = match v {
            Value::Array(a) => &mut a[i],
            Value::Object(o) => o.values_mut().nth(i).unwrap(),
            _ => unreachable!(),
        };
    }
    v
}

/// Puts wrong things at random places of good files.
#[test]
fn random_damage() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(250);
    let mut dice = Dice(std::env::var("SEED").ok().and_then(|r| r.parse().ok()).unwrap_or(77));
    let (mut good, mut refused) = (0, 0);
    for name in ["all.json", "rich.json", "rich.json.43.json", "clip.json", "boxes.json", "motion.json"] {
        let whole: Value = serde_json::from_str(&rig(name)).unwrap();
        let mut all = Vec::new();
        places(&whole, &mut Vec::new(), &mut all);
        let parts: Vec<Value> = all.iter().step_by(all.len() / 60 + 1).map(|p| at(&mut whole.clone(), p).clone()).collect();
        for _ in 0..rounds {
            let mut file = whole.clone();
            for _ in 0..1 + dice.roll(3) {
                let mut now = Vec::new();
                places(&file, &mut Vec::new(), &mut now);
                let place = at(&mut file, &now[1 + dice.roll(now.len() - 1)]);
                let new = match dice.roll(14) {
                    0 => Value::Null,
                    1 => json!(-1),
                    2 => json!(0),
                    3 => json!(1e300),
                    4 => json!(-3e9),
                    5 => json!(0.3),
                    6 => json!(4_000_000_000u64),
                    7 => json!("root"),
                    8 => json!(""),
                    9 => json!([]),
                    10 => json!({}),
                    11 => json!([1, 2, 3, "x"]),
                    12 => json!(1000 + dice.roll(100_000)),
                    _ => parts[dice.roll(parts.len())].clone(),
                };
                *place = new;
            }
            let text = file.to_string();
            let done = std::panic::catch_unwind(|| match Skeleton::from_json(&text, None) {
                Ok(sk) => {
                    play(sk);
                    let mut p = Project::from_json(&text).unwrap();
                    let names = p.bone_names();
                    let _ = p.set_parent(&names[names.len() / 2], &names[0], true);
                    let _ = p.remove_bone(&names[names.len() / 3]);
                    if let Some(a) = p.animation_names().first() {
                        let _ = p.set_key(a, Row::Rotate(&names[0]), 0.35, &[3.0], Ease::SMOOTH);
                        let _ = p.stretch(a, 2.0);
                    }
                    if let Some(s) = p.slot_names().first() {
                        let _ = p.move_slot(s, 3);
                        let _ = p.remove_slot(s);
                    }
                    if let Ok(sk) = p.build(None) {
                        play(sk);
                    }
                    true
                }
                Err(e) => {
                    assert!(!e.is_empty());
                    false
                }
            });
            match done {
                Ok(true) => good += 1,
                Ok(false) => refused += 1,
                Err(_) => {
                    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("crash.json");
                    std::fs::write(&path, &text).unwrap();
                    panic!("{name} crashed, see {}", path.display());
                }
            }
        }
    }
    println!("{good} played, {refused} refused");
    assert!(good > 100 && refused > 20);
}

#[test]
fn random_atlas_damage() {
    let text = rig("clip.atlas");
    let mut dice = Dice(5);
    for _ in 0..3000 {
        let mut bytes = text.clone().into_bytes();
        for _ in 0..1 + dice.roll(4) {
            let i = dice.roll(bytes.len());
            match dice.roll(3) {
                0 => bytes[i] = b"0123456789,:-\n x"[dice.roll(16)],
                1 => drop(bytes.remove(i)),
                _ => bytes.insert(i, b"0123456789,:-\n x"[dice.roll(16)]),
            }
        }
        if let Ok(atlas) = Atlas::parse(&String::from_utf8(bytes).unwrap())
            && let Ok(sk) = Skeleton::from_json(&rig("clip.json"), Some(&atlas)) {
                play(sk);
            }
    }
}
