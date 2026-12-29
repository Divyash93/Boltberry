//! Checks that compiled scripts give the right numbers, and that mistakes are explained.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Clip, Ctx, Drawing, KEYS, Land, Outside, Program, Sound};
use std::sync::Arc;

/// Runs the first block of the first berry on the given columns.
fn run_on(script: &str, columns: &mut [Vec<f32>], down: &[&str]) -> (Program, Box<Ctx>) {
    let program = Program::new(&[script]).unwrap_or_else(|e| panic!("{} (line {})", e.message, e.at.line));
    let mut ctx = Ctx::new(&program, 1);
    (ctx.dt, ctx.time) = (0.5, 3.0);
    for key in down {
        ctx.host.keys[KEYS.iter().position(|k| k == key).unwrap()] = 1;
    }
    let block = program.blocks.iter().position(|b| b.kind == Some(0)).unwrap();
    let rows = columns[0].len();
    assert_eq!(columns.len(), program.kinds[0].columns.len());
    let me: Vec<*mut f32> = columns.iter_mut().map(|c| c.as_mut_ptr()).collect();
    unsafe { program.run(block, &mut ctx, &me, &[], 0, rows) };
    (program, ctx)
}

/// Runs `lines` on 11 berries with x = -5..5 (so both the "4 at once" and the "one at a time"
/// code is used) and gives back their `v`. Then does the same in the slow way and compares.
fn results(lines: &str) -> Vec<f32> {
    let body = lines.replace('\n', "\n    ");
    let mut found = Vec::new();
    // A shared value can only be changed one berry at a time, so this line forces the slow way.
    for slow in ["", "\n    m += 1"] {
        let script = format!("game\n  n = 7\n  m = 0\nberry A\n  v = 0\n  every frame\n    {body}{slow}\n");
        let mut columns = vec![vec![0.0; 11]; 5];
        columns[0] = (-5..=5).map(|i| i as f32).collect();
        let (program, ctx) = run_on(&script, &mut columns, &["left"]);
        assert_eq!(program.blocks[0].wide, slow.is_empty());
        assert_eq!(ctx.host.shared, [7.0, if slow.is_empty() { 0.0 } else { 11.0 }]);
        found.push(columns[4].clone());
    }
    let bits = |v: &[f32]| v.iter().map(|n| n.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&found[0]), bits(&found[1]), "4 at once must equal one at a time: {lines}");
    found.remove(0)
}

fn expect(lines: &str, right: impl Fn(f32) -> f32) {
    let found = results(lines);
    let right: Vec<f32> = (-5..=5).map(|i| right(i as f32)).collect();
    for (f, r) in found.iter().zip(&right) {
        assert!((f - r).abs() < 2e-6, "{lines}\n found {found:?}\n right {right:?}");
    }
}

#[test]
fn sums_and_functions() {
    expect("v = 1 + x * 2 - 6 / 4", |x| 1.0 + x * 2.0 - 1.5);
    expect("v = -(x - 1) * -2", |x| (x - 1.0) * 2.0);
    expect("v = x % 3", |x| x.rem_euclid(3.0));
    expect("v = min(x, 2) + max(x, -1)", |x| x.min(2.0) + x.max(-1.0));
    expect("v = clamp(x, -2, 3)", |x| x.clamp(-2.0, 3.0));
    expect("v = abs(x) + sign(x)", |x| x.abs() + if x == 0.0 { 0.0 } else { x.signum() });
    expect("v = floor(x / 2) + ceil(x / 3) * 10", |x| (x / 2.0).floor() + (x / 3.0).ceil() * 10.0);
    expect("v = round(x / 4)", |x| (x / 4.0 + 0.5).floor());
    expect("v = sqrt(abs(x)) + distance(0, 0, 3, 4)", |x| x.abs().sqrt() + 5.0);
    expect("v = dt + time + n + width / height", |_| 0.5 + 3.0 + 7.0 + 1.5);
    expect("v = sin(x * 77)", |x| ((x as f64 * 77.0).to_radians().sin()) as f32);
    expect("v = cos(x * 77)", |x| ((x as f64 * 77.0).to_radians().cos()) as f32);
}

#[test]
fn quarter_turns_are_exact() {
    assert_eq!(results("v = abs(sin(x * 180)) + abs(cos(x * 180 + 90))"), [0.0; 11]);
    assert_eq!(results("v = cos(x * 360)"), [1.0; 11]);
}

#[test]
fn choices() {
    expect("if x > 2\n  v = 1\nelse if x < -2\n  v = 2\nelse\n  v = 3", |x| {
        if x > 2.0 { 1.0 } else if x < -2.0 { 2.0 } else { 3.0 }
    });
    // Every branch must see what the lines before it did, and nothing from other branches.
    expect(
        "let a = x\nif x > 0\n  a = a * 2\n  if a > 5\n    a = 100\n    v = 1\n  else\n    a += 1\nelse\n  a -= 1\nv += a",
        |x| {
            let a = x * 2.0;
            if x > 0.0 { if a > 5.0 { 101.0 } else { a + 1.0 } } else { x - 1.0 }
        },
    );
    expect("v = (x > 1 and x < 4) + (x == 0 or not x < 3) * 10", |x| {
        (x > 1.0 && x < 4.0) as i32 as f32 + (x == 0.0 || x >= 3.0) as i32 as f32 * 10.0
    });
    expect("if key left and not key right\n  v = x", |x| x);
    expect("if key right or pressed left\n  v = x", |_| 0.0);
    expect("if x\n  v = 1", |x| (x != 0.0) as i32 as f32);
}

#[test]
fn removes_exactly_the_right_rows() {
    let script = "berry A\n  every frame\n    if x > 1\n      if x != 3\n        remove me\n";
    for rows in 0..20 {
        let mut columns = vec![vec![0.0; rows]; 4];
        columns[0] = (0..rows).map(|i| (i * 7 % 5) as f32).collect();
        let (program, ctx) = run_on(script, &mut columns, &[]);
        assert!(program.blocks[0].wide);
        let right: Vec<(bool, u32)> = (0..rows as u32)
            .filter(|i| ![0.0, 1.0, 3.0].contains(&columns[0][*i as usize]))
            .map(|i| (false, i))
            .collect();
        assert_eq!(ctx.host.removed, right);
    }
}

#[test]
fn never_touches_rows_outside_its_range() {
    let program = Program::new(&["berry A\n  every frame\n    x = 1\n"]).unwrap();
    let mut ctx = Ctx::new(&program, 1);
    for start in 0..9 {
        for end in start..14 {
            let mut x = vec![0.0f32; 16];
            let me = [x.as_mut_ptr()];
            unsafe { program.run(0, &mut ctx, &me, &[], start, end) };
            let right: Vec<f32> = (0..16).map(|i| (start..end).contains(&i) as i32 as f32).collect();
            assert_eq!(x, right);
        }
    }
}

#[test]
fn show_writes_numbers_nicely() {
    let script = "game\n  a = 3\n  start\n    show \"{a}, {a / 7} and {-0.001 * a}!\"\n";
    let program = Program::new(&[script]).unwrap();
    let mut ctx = Ctx::new(&program, 1);
    unsafe { program.run(0, &mut ctx, &[], &[], 0, 0) };
    assert_eq!(ctx.host.shown.as_deref(), Some("3, 0.43 and 0!"));
}

#[test]
fn play_passes_on_sound_volume_and_pitch() {
    let script = "berry A\n  loud = 0.5\n  every frame\n    if x > 1\n      play pop\n      play \"a b.wav\" pitch 1 + x volume loud\n      play pop volume 2\n";
    let mut columns = vec![vec![0.0, 3.0], vec![0.0; 2], vec![0.0; 2], vec![0.0; 2], vec![0.5; 2]];
    let (program, ctx) = run_on(script, &mut columns, &[]);
    let sounds: Vec<Sound> = program.sounds.iter().map(|s| s.1.clone()).collect();
    assert_eq!(sounds, [Sound::Ready("pop".into()), Sound::File("a b.wav".into())]);
    let played: Vec<_> = ctx.host.played.iter().map(|p| (p.0, p.1, p.2)).collect();
    assert_eq!(played, [(0, 1.0, 1.0), (1, 0.5, 4.0), (0, 2.0, 1.0)]);
}

#[test]
fn pictures_get_a_fitting_size() {
    let script = "berry A\n  picture \"a.png\"\nberry B\n  picture \"b.png\"\n  size 50\nberry C\n  picture \"a.png\"\n  size 9 7\n  reach 2\n";
    let mut p = Program::new(&[script]).unwrap();
    assert_eq!(p.pictures.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["a.png", "b.png"]);
    p.kinds.iter_mut().for_each(|k| k.fit([200.0, 100.0]));
    let sizes: Vec<_> = p.kinds.iter().map(|k| (k.size, k.reach)).collect();
    assert_eq!(sizes, [([200.0, 100.0], 45.0), ([50.0, 25.0], 11.25), ([9.0, 7.0], 2.0)]);
}

#[test]
fn animated_berries_have_their_own_values() {
    let script = "berry A\n  picture \"a.png\"\n  frames 6 4\n  animate = 5\n  v = 1\n  every frame\n    flip = x < 0\n    row = 2\nberry B\n  picture \"a.png\"\n";
    let p = Program::new(&[script]).unwrap();
    let columns: Vec<_> = p.kinds[0].columns[4..].iter().map(|c| (c.0.as_str(), c.1)).collect();
    assert_eq!(columns, [("frame", 0.0), ("row", 0.0), ("flip", 0.0), ("animate", 5.0), ("v", 1.0)]);
    let frames: Vec<_> = p.pictures.iter().map(|p| p.frames).collect();
    assert_eq!(frames, [[6, 4], [1, 1]], "the same file can be used in two ways");
}

#[test]
fn music_can_start_change_and_stop() {
    let script = "berry A\n  every frame\n    if x == 1\n      play music \"a b.mp3\"\n    if x == 2\n      play music \"c.ogg\" volume x / 4\n    if x == 3\n      stop music\n";
    let play = |x: f32| {
        let mut columns = vec![vec![0.0]; 4];
        columns[0][0] = x;
        run_on(script, &mut columns, &[]).1.host.music
    };
    assert_eq!([0.0, 1.0, 2.0, 3.0].map(play), [None, Some(Some((0, 1.0))), Some(Some((1, 0.5))), Some(None)]);
    assert_eq!(Program::new(&[script]).unwrap().songs[1].1, "c.ogg");
}

#[test]
fn text_berries_write_their_words() {
    let script = "game\n  best = 2.5\nberry A\n  text \"{x} of {best}!\"\n";
    let mut columns = vec![vec![0.0; 3]; 4];
    columns[0] = vec![1.0, 2.0, 3.0];
    let (program, ctx) = run_on(script, &mut columns, &[]);
    assert_eq!(program.kinds[0].reach, 0.0);
    let words: Vec<_> = ctx.host.written.iter().map(|(row, at)| (*row, &ctx.host.words[at.clone()])).collect();
    assert_eq!(words, [(0, "1 of 2.5!"), (1, "2 of 2.5!"), (2, "3 of 2.5!")]);
}

#[test]
fn random_stays_in_range_and_moves_around() {
    let mut columns = vec![vec![0.0; 1000]; 4];
    run_on("berry A\n  every frame\n    x = random(-3, 5)\n", &mut columns, &[]);
    assert!(columns[0].iter().all(|x| (-3.0..5.0).contains(x)));
    let average = columns[0].iter().sum::<f32>() / 1000.0;
    assert!((average - 1.0).abs() < 0.4, "{average}");
}

#[test]
fn mistakes_are_explained() {
    let a = "berry A\n  speed = 5\n  every frame\n";
    for (script, line, words) in [
        (format!("{a}    x += speeed"), 4, "Did you mean \"speed\"?"),
        (format!("{a}    x = 1 +"), 4, "the line ended"),
        (format!("{a}    if x = 1\n      x = 2"), 4, "=="),
        (format!("{a}    if x > 1\n    x = 2"), 4, "further to the right"),
        (format!("{a}    x = 1\n      y = 2"), 5, "too far to the right"),
        (format!("{a}    else\n      y = 2"), 4, "no if"),
        (format!("{a}    remove other"), 4, "touch"),
        (format!("{a}    B.x = 1\nberry B"), 4, "only change itself"),
        (format!("{a}    x = flor(4)"), 4, "Did you mean \"floor\"?"),
        (format!("{a}    x = min(4)"), 4, "needs 2 values"),
        (format!("{a}    if 0 < x < 5\n      x = 1"), 4, "two things at a time"),
        (format!("{a}    if key banana\n      x = 1"), 4, "I do not know the key"),
        (format!("{a}    x ="), 4, "a number or a name"),
        (format!("{a}    speed"), 4, "speed = 5"),
        (format!("{a}    let x2 = 5\n    x = 1 $ 2"), 5, "sign \"$\""),
        (format!("{a}    if x > 1\n      let q = 1\n    x = q"), 6, "do not know \"q\""),
        ("bery A".into(), 1, "like: berry Coin"),
        ("berry A\n  colour 1 2 3".into(), 2, "Did you mean \"color\"?"),
        ("berry A\n  color 1 2".into(), 2, "color like this"),
        ("berry A\n  touch Cion\n    x = 1\nberry Coin".into(), 2, "Did you mean \"Coin\"?"),
        ("berry A\nberry A".into(), 2, "two berries called"),
        ("berry A\n  size = 5\n  every frame\n    size = 3\n  if = 3".into(), 5, "word of the language"),
        ("game\n  start\n    show \"{score\"".into(), 3, "without a }"),
        (format!("{a}    play cion"), 4, "Did you mean \"coin\"?"),
        (format!("{a}    play"), 4, "Which sound?"),
        (format!("{a}    play coin loud"), 4, "found \"loud\""),
        ("berry A\n  text \"{scor}\"\ngame\n  score = 1".into(), 2, "Did you mean \"score\"?"),
        ("berry A\n  picture coin".into(), 2, "picture \"coin.png\""),
        (format!("{a}    make A at 5"), 4, "make A at 100, -50"),
        (format!("{a}    make A at 5, 6\n      y = 2"), 5, "already given"),
        ("berry A\n  frames 4".into(), 2, "needs a picture file"),
        ("berry A\n  picture \"a.png\"\n  frames 2.5".into(), 3, "whole number"),
        (format!("{a}    play music"), 4, "Which song?"),
        (format!("{a}    stop music now"), 4, "found \"now\""),
        ("game\n  pixels big".into(), 2, "pixels sharp"),
        ("game\n  window huge".into(), 2, "window full"),
        ("game\n  pointer away".into(), 2, "pointer off"),
        ("game\n  pace 0".into(), 2, "from 10 to 1000"),
        ("game\n  icon logo".into(), 2, "icon \"icon.png\""),
        ("game\n  version 1".into(), 2, "version \"1.0\""),
        ("game\n  author Me".into(), 2, "author \"My name\""),
        ("berry A\n  text hello".into(), 2, "Write text like this"),
        ("berry A\n  text \"a\"\n  align top".into(), 3, "align left"),
        ("berry A\n  align left".into(), 1, "only for berries with text"),
        ("berry A\n  text \"a\"\n  picture ball".into(), 3, "not both"),
    ] {
        let e = Program::new(&[&script]).err().unwrap_or_else(|| panic!("no mistake found in:\n{script}"));
        assert!(e.message.contains(words), "{script}\n gave: {}", e.message);
        assert_eq!(e.at.line, line, "{script}\n gave: {}", e.message);
    }
}

#[test]
fn strange_text_never_crashes_the_reader() {
    // Cuts and mixes a real script in many ways. Every result must be a program or an error.
    let good = "game\n  n = 1\n  every 2 seconds\n    make A\n      x = random(1, 2)\nberry A\n  v = 2\n  start\n    if x > 1 and not key a\n      v = -sin(x) % 3\n    else\n      remove me\n  touch A\n    other.v += (x + 1) * 2\n    show \"a {v} b\"\n    play hit volume x\nberry B\n  text \"{x}\"\n  align left\n";
    let letters: Vec<char> = good.chars().collect();
    let mut random = 77u32;
    for _ in 0..3000 {
        let mut text = letters.clone();
        for _ in 0..3 {
            if text.is_empty() {
                break;
            }
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            let (a, b) = (random as usize / 7 % text.len(), random as usize / 131 % text.len());
            match random >> 30 {
                0 => text.swap(a, b),
                1 => drop(text.remove(a)),
                2 => text.insert(a, letters[b % letters.len()]),
                _ => text.truncate(a.max(1)),
            }
        }
        let _ = Program::new(&[text.into_iter().collect::<String>()]);
    }
}

fn mistake(script: &str) -> String {
    match Program::new(&[script]) {
        Ok(_) => panic!("this must be a mistake:\n{script}"),
        Err(e) => e.message,
    }
}

#[test]
fn bodies_get_the_shape_that_fits_them() {
    use boltberry_script::Body;
    let kind = |lines: &str| {
        let script = format!("berry A\n  {}\n", lines.replace('\n', "\n  "));
        Program::new(&[script]).unwrap_or_else(|e| panic!("{lines}: {}", e.message)).kinds.remove(0)
    };
    let plain = kind("size 40 20");
    assert_eq!((plain.body, plain.half, plain.reach), (Body::None, None, 9.0));
    assert_eq!(kind("picture square\nsize 40 20\nsolid").half, Some([20.0, 10.0]));
    let ball = kind("picture ball\nsize 100\nphysics\nbounce 0.5\nweight 3");
    assert_eq!((ball.body, ball.half, ball.reach, ball.bounce, ball.weight), (Body::Physics, None, 48.0, 0.5, 3.0));
    assert_eq!(kind("size 100\nbox 40 60\nphysics").half, Some([20.0, 30.0]));
    assert_eq!(kind("size 100\nbox 40 60").half, Some([20.0, 30.0]));
    let capsule = kind("size 100\ncapsule 30 60\nphysics");
    assert_eq!((capsule.half, capsule.capsule), (Some([15.0, 30.0]), true));
    // A picture file is as big as it says, which is only known later.
    let mut file = kind("picture \"a.png\"\nplatform");
    file.fit([64.0, 16.0]);
    assert_eq!(file.half, Some([32.0, 8.0]));
    let names: Vec<_> = kind("physics\nvx = 5\nspeed = 1").columns.into_iter().skip(4).collect();
    let wanted = [("vx", 5.0), ("vy", 0.0), ("ground", 0.0), ("speed", 1.0)];
    assert_eq!(names, wanted.map(|(n, v)| (n.to_string(), v)));
}

#[test]
fn the_new_words_explain_mistakes() {
    for (script, wanted) in [
        ("berry A\n  bounce 0.5", "needs one more line: physics, or: solid"),
        ("berry A\n  solid\n  weight 2", "only for berries with physics"),
        ("berry A\n  solid\n  physics", "only be one of these"),
        ("berry A\n  solid 5", "Write only: solid"),
        ("berry A\n  bounce 2\n  physics", "from 0"),
        ("berry A\n  text \"x\"\n  solid", "needs a box"),
        ("berry A\n  reach 5\n  box 4 4", "Take out the line with reach"),
        ("game\n  camera Playr\nberry Player", "Did you mean \"Player\""),
        ("game\n  best = 0\n  save bestt", "Did you mean \"best\""),
        ("game\n  start\n    next level", "no levels yet"),
        ("game\n  start\n    go to Cav\nlevel Cave", "Did you mean \"Cave\""),
        ("level A\nlevel A", "two levels"),
        ("level A\nberry A", "already a berry"),
        ("game\n  every frame\n    mouse.x = 1", "can not be moved"),
        ("game\n  every frame\n    camera.z = 1", "has only: x, y, zoom"),
        ("game\n  every frame\n    show \"{clicked}\"", "I do not know \"clicked\""),
        ("berry A\n  phisics", "needs a value"),
        ("berry A\n  box 4 4\n  capsule 4 8", "only have one shape"),
        ("berry A\n  capsule 4 8\n  platform", "always a box"),
    ] {
        let found = mistake(script);
        assert!(found.contains(wanted), "{script}\n gives: {found}");
    }
}

#[test]
fn levels_and_going_there_are_read() {
    use boltberry_script::{Go, Happens};
    let script = "game\n  start\n    go to 2\nlevel Cave\n  make A at 1, 2\nlevel 2\nberry A\n  every frame\n    if x > 5\n      next level\n    show \"{level}\"\n";
    let program = Program::new(&[script]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
    assert_eq!(program.levels, ["Cave", "2"]);
    let found: Vec<_> = program.blocks.iter().map(|b| b.happens).collect();
    assert_eq!(found, [Happens::Start, Happens::Level(0), Happens::Level(1), Happens::Frame]);
    let mut ctx = Ctx::new(&program, 1);
    unsafe { program.run(0, &mut ctx, &[], &[], 0, 0) };
    assert_eq!(ctx.host.go, Some(Go::Level(1)));
    // Own values with these names still win, so older games go on working.
    assert!(Program::new(&["game\n  level = 3\n  over = 1\n  go = 2\n  every frame\n    level += over\n    go = 5"]).is_ok());
}

#[test]
fn the_mouse_is_found_over_berries() {
    let script = "berry A\n  hit = 0\n  every frame\n    if over\n      hit = 1\n    if clicked\n      hit = 2\n";
    for (down, wanted) in [(false, 1.0), (true, 2.0)] {
        let program = Program::new(&[script]).unwrap_or_else(|e| panic!("{}", e.message));
        assert!(program.blocks[0].wide);
        let mut ctx = Ctx::new(&program, 1);
        for (name, value) in [("wide A", 10.0), ("high A", 5.0), ("mouse x", 100.0), ("mouse y", 50.0)] {
            ctx.host.shared[program.find(name).unwrap()] = value;
        }
        ctx.host.keys[KEYS.iter().position(|k| *k == "mouse").unwrap() + KEYS.len()] = down as u8;
        let mut columns = vec![vec![0.0; 5]; 5];
        columns[0] = vec![91.0, 109.0, 111.0, 100.0, 100.0];
        columns[1] = vec![50.0, 54.0, 50.0, 56.0, 46.0];
        let me: Vec<*mut f32> = columns.iter_mut().map(|c| c.as_mut_ptr()).collect();
        unsafe { program.run(0, &mut ctx, &me, &[], 0, 5) };
        assert_eq!(columns[4], [wanted, wanted, 0.0, 0.0, wanted]);
    }
}

#[test]
fn every_example_in_the_readme_works() {
    let readme = include_str!("../../README.md").replace("\r\n", "\n");
    let mut examples = vec![String::new()];
    for line in readme.lines() {
        match line.strip_prefix("    ") {
            Some(code) => *examples.last_mut().unwrap() += &format!("{code}\n"),
            // Empty lines can be inside of an example.
            None if line.is_empty() => *examples.last_mut().unwrap() += "\n",
            None => examples.push(String::new()),
        }
    }
    let scripts: Vec<_> = examples.iter().map(|e| e.trim_start_matches('\n')).filter(|e| e.starts_with("game\n") || e.starts_with("berry ")).collect();
    assert!(scripts.len() >= 4, "found only {}", scripts.len());
    // The files that the examples about Aseprite and Tiled use.
    let clip = |name: &str| Clip { name: name.into(), frames: vec![0], speed: 10.0 };
    let mut outside = Outside::default();
    outside.drawings.insert("hero.aseprite".into(), Arc::new(Drawing { frames: [2, 1], clips: vec![clip("idle"), clip("run")], named: true }));
    outside.lands.insert("cave.tmx".into(), Arc::new(Land { tile: 16.0, layers: Vec::new(), mark: 0 }));
    let outside = Arc::new(outside);
    for script in scripts {
        // Small examples use a score that the game around them has.
        let script = if script.contains("game\n") { script.to_string() } else { format!("game\n  score = 0\n{script}") };
        if let Err(e) = Program::with(&[&script], outside.clone()) {
            panic!("{} (line {})\n{script}", e.message, e.at.line);
        }
    }
}

#[test]
fn bones_and_videos() {
    let script = "berry Hero\n  bones \"hero.ost\"\n  animate = 2\n  every frame\n    if vx > 0\n      animate \"walk\"\n    else\n      animate \"idle\"\n  every 1 seconds\n    animate \"jump\" once\n    animate \"walk\"\n  vx = 0\n\
        berry Intro\n  video \"a.mp4\"\n  loop = 1\n  every frame\n    if ended\n      remove me\n";
    let p = Program::new(&[script]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
    let names: Vec<_> = p.animations.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["walk", "idle", "jump"]);
    assert_eq!((p.bones[0].name.as_str(), p.videos[0].name.as_str()), ("hero.ost", "a.mp4"));
    assert!(p.blocks[0].wide, "choosing an animation works for 4 berries at once");
    assert!(p.kinds[0].columns.contains(&("animate".into(), 2.0)));
    for (script, words) in [
        ("berry A\n  every frame\n    animate \"walk\"\n", "Only a berry with bones"),
        ("berry A\n  bones \"a.ost\"\n  video \"b.mp4\"\n", "only show one thing"),
        ("berry A\n  bones \"a.ost\"\n  picture ball\n", "only show one thing"),
        ("berry A\n  bones hero\n", "bones \"hero.ost\""),
    ] {
        let e = Program::new(&[script]).err().expect(script);
        assert!(e.message.contains(words), "{}", e.message);
    }
}

#[test]
fn a_berry_can_show_something_else_than_its_piece() {
    let piece = "piece Person\n  bones \"a.ost\"\n  skin \"red\"\n  every frame\n    x += 1\nberry B\n  use Person\n";
    for own in ["", "  bones \"b.ost\"\n", "  picture ball\n", "  text \"hi\"\n", "  video \"a.mp4\"\n"] {
        let script = format!("{piece}{own}");
        Program::new(&[script]).unwrap_or_else(|e| panic!("{own}: {}", e.message));
    }
    let script = "piece P\n  picture \"a.png\"\n  frames 4\nberry B\n  use P\n  bones \"b.ost\"\n";
    assert!(Program::new(&[script]).is_ok());
}

#[test]
fn glides_places_and_corners() {
    let good = "berry A\n  fixed bottom left\n  always\n  every frame\n    glide x to 100 in 0.5 spring\n    glide x to -100 in 2 seconds\n  every 1 seconds\n    play coin here volume 0.5\n";
    let p = Program::new(&[good]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
    assert_eq!((p.kinds[0].corner, p.kinds[0].always, p.kinds[0].glides.len()), (Some([-1.0, -1.0]), true, 1));
    assert!(p.blocks[0].wide);
    for (script, words) in [
        ("berry A\n  every frame\n    glide x to 5\n", "glide x to 100 in 0.5"),
        ("berry A\n  every frame\n    glide speed to 5 in 1\n", "no value called"),
        ("game\n  start\n    play coin here\n", "has no place"),
        ("berry A\n  fixed middle\n", "fixed top left"),
    ] {
        let e = Program::new(&[script]).err().expect(script);
        assert!(e.message.contains(words), "{}", e.message);
    }
    assert!(Program::new(&["berry A\n  glide = 3\n  every frame\n    glide += 1\n"]).is_ok());
}

#[test]
fn a_game_can_speak_other_languages() {
    let game = "game\n  a = 1\n  b = 2\n  save language\n  every frame\n    if a > 1\n      language = German\n    show \"{a} of {b}\"\n    a += 1\n";
    let words = "language French\nlanguage German\n  \"{a} of {b}\" = \"Von {b} sind es {a}\"\n  \"Bye\" = \"Ciao\"\n";
    let p = Program::new(&[game, words]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
    let mut ctx = Ctx::new(&p, 1);
    let mut seen = Vec::new();
    for _ in 0..2 {
        unsafe { p.run(0, &mut ctx, &[], &[], 0, 0) };
        seen.push(ctx.host.shown.clone().unwrap());
    }
    assert_eq!(seen, ["1 of 2", "Von 2 sind es 2"]);
    let e = Program::new(&[game, "language German\n  \"{a} of {b}\" = \"Von {c}\"\n"]).err().unwrap();
    assert!(e.message.contains("same values"), "{}", e.message);
    assert!(Program::new(&["language German\n  \"a\"\n"]).err().unwrap().message.contains("Punkte"));
    let found = boltberry_script::parts(&format!("{words}berry A\n  size 5\n")).unwrap();
    assert_eq!((found.len(), found[0].name.as_deref()), (1, Some("A")));
}

#[test]
fn clips_choices_and_areas_explain_mistakes() {
    let good = "berry A\n  picture \"a.png\"\n  frames 8\n  clip \"run\" 3 to 1 5 speed 12\n  states idle run\n  choice\n  label \"Go {x}\"\n  every frame\n    state = run\n    if clicked\n      animate \"run\" once\n";
    let p = Program::new(&[good]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
    assert_eq!(p.kinds[0].clips[0].frames, [3, 2, 1, 5]);
    for (script, words) in [
        ("berry A\n  clip \"run\" 1 to 3\n", "needs a picture with frames"),
        ("berry A\n  clip \"run\" speed 3\n", "how many each second"),
        ("berry A\n  text \"a\"\n  label \"b\"\n", "is a text already"),
        ("berry A\n  every area 800\n    x = 1\n", "belongs to the game"),
        ("game\n  every area 8\n    x = 1\n", "at least 64"),
        ("berry A\n  picture \"a.png\"\n  frames 8\n  clip \"run\" 1\n  every frame\n    animate \"rum\"\n", "\"run\""),
    ] {
        let e = Program::new(&[script]).err().expect(script);
        assert!(e.message.contains(words), "{}", e.message);
    }
}

#[test]
fn mistakes_with_shapes_ties_and_rays_are_explained() {
    for (script, words) in [
        ("berry A\n  physics\n  turns 5\n", "Write only: turns"),
        ("berry A\n  shape 0 0, 10 0\n", "at least 3 corners"),
        ("berry A\n  shape big\n", "Write the corners"),
        ("berry A\n  box 5 5\n  shape 0 0, 10 0, 0 10\n", "only have one shape"),
        ("berry A\n  shape 0 0, 10 10, 10 0, 0 10\n", "cross each other"),
        ("berry A\n  ignore B\nberry B\n", "needs one more line"),
        ("berry A\n  physics\n  ignore Bee\nberry Bea\n", "Did you mean \"Bea\"?"),
        ("berry A\n  every frame\n    x = ray(x, y, A)\n", "ray(x, y, x + 100, y, Wall)"),
        ("berry A\n  every frame\n    x = ray(x, y, 5, 5, Bee)\nberry Bea\n", "Did you mean"),
        ("berry A\n  start\n    tie to B rope\nberry B\n", "Give A one more line: physics"),
        ("berry A\n  physics\n  start\n    tie to B\nberry B\n", "rope, rod, spring, hinge, slide and weld"),
        ("berry A\n  physics\n  start\n    tie to B hinge 50\nberry B\n", "no length"),
        ("berry A\n  physics\n  start\n    tie to B weld 5\nberry B\n", "breaks 5"),
        ("berry A\n  physics\n  start\n    tie to B slide 90 from 5\nberry B\n", "from 0 to 200"),
        ("berry A\n  physics\n  start\n    tie to B slide 90 color 1 2 3\nberry B\n", "slide 90 from"),
        ("berry A\n  wind up\n", "wind 600 90"),
        ("berry A\n  magnet 5\n", "magnet 1500 200"),
        ("berry A\n  inside A\n", "inside of itself"),
        ("berry A\n  clear\n  inside B\nberry B\n", "does not go together"),
        ("game\n  a = 1\nberry A\n  options a \"One\"\n", "options difficulty"),
        ("berry A\n  every frame\n    line 5, 5\n    x = time.slow\n", "line"),
        ("game\n  start\n    line to 5, 5\n", "line from 0, 0"),
        ("game\n  start\n    time.slow = 2\n", "only: speed"),
        ("berry A\n  every frame\n    x = toward(x, y)\n", "needs 4 values"),
        ("berry A\n  physics\n  start\n    tie to B rope 50 strength 2\nberry B\n", "Only a spring"),
        ("berry A\n  physics\n  start\n    tie to other rope 50\n", "only works under \"touch\""),
        ("berry A\n  physics\n  start\n    tie to last rope 50\n", "only works under \"make\""),
        ("berry A\n  physics\n  start\n    tie to me rope 50\n", "tied to itself"),
        ("game\n  start\n    tie to A rope 50\nberry A\n  physics\n", "under a \"make\""),
        ("berry A\n  physics\n  start\n    untie all\n", "untie me"),
        ("game\n  start\n    untie\nberry A\n", "inside a berry"),
    ] {
        let message = mistake(script);
        assert!(message.contains(words), "{script}\n gave: {message}");
    }
    // These words are still free for own values.
    ok("berry A\n  spin = 5\n  shape = 2\n  tie = 1\n  turns = 3\n  rope = 4\n  every frame\n    spin += tie + rope\n    tie = 2\n");
}

fn ok(script: &str) {
    Program::new(&[script]).unwrap_or_else(|e| panic!("{} (line {})", e.message, e.at.line));
}

#[test]
fn a_game_says_how_its_window_and_its_file_are() {
    let game = |lines: &str| Program::new(&[format!("game\n{lines}")]).unwrap().game;
    let usual = game("  title \"A\"\n");
    assert_eq!((usual.window, usual.no_pointer, usual.icon, usual.version.as_str()), (boltberry_script::Window::Normal, false, None, ""));
    for (word, window) in boltberry_script::WINDOWS {
        assert_eq!(game(&format!("  window {word}\n")).window, window);
    }
    let all = game("  pointer off\n  pace 60\n  icon \"a/logo.png\"\n  version \"1.2\"\n  author \"Ada\"\n");
    assert!(all.no_pointer && all.pace == Some(60.0) && all.icon.is_some_and(|i| i.1 == "a/logo.png" && i.0.line == 4));
    assert_eq!((all.version.as_str(), all.author.as_str()), ("1.2", "Ada"));
    // They can still be the names of values.
    let program = Program::new(&["game\n  window = 3\n  version = 2\n  start\n    version = window\n".to_string()]).unwrap();
    assert_eq!(program.shared.len(), 2);
}
