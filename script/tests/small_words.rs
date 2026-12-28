//! Standing berries, own fonts, corners, keys with a name, and rumble.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Asked, Ctx, Happens, KEYS, Program};

fn read(script: &str) -> Program {
    Program::new(&[script]).unwrap_or_else(|e| panic!("line {}: {}\n{script}", e.at.line, e.message))
}

#[test]
fn settings_are_understood() {
    let p = read("berry Tree\n  size 20 60\n  stands\nberry Man\n  size 20\n  stands 4\nberry Box\n  picture square\n  corners 4 to 12\n  label \"Hi\"\nberry Word\n  text \"Hi\"\n  font \"thin.ttf\"\ngame\n  font \"round.ttf\"\n");
    assert_eq!([0, 1, 2].map(|i| p.kinds[i].foot()), [Some(30.0), Some(4.0), None]);
    assert_eq!(p.kinds[2].corners_stay, Some([4.0, 4.0, 12.0, 12.0]));
    let font = |i: usize| p.kinds[i].font.map(|f| p.fonts[f].1.as_str());
    assert_eq!([0, 2, 3].map(font), [None, Some("round.ttf"), Some("thin.ttf")]);
    let p = read("berry Box\n  corners 12 8\n");
    assert_eq!(p.kinds[0].corners_stay, Some([12.0, 8.0, 12.0, 8.0]));
}

#[test]
fn keys_have_names() {
    let script = "game\n  a = 0\n  keys jump space w padA\n  keys item 1\n  every frame\n    if key jump and not pressed item\n      a += 1\n    ask key jump\n    reset keys\n    rumble\n    rumble 0.9 for 0.5 seconds\nberry Help\n  text \"Jump: {key jump}, {a}\"\nlanguage German\n  \"Jump: {key jump}, {a}\" = \"{a} {key jump} zum Springen\"\n";
    let p = read(script);
    let keys = |i: usize| p.actions[i].keys.iter().map(|k| KEYS[*k]).collect::<Vec<_>>();
    assert_eq!((keys(0), keys(1)), (vec!["space", "w", "pada"], vec!["1"]));
    let mut ctx = Ctx::new(&p, 1);
    ctx.host.key_names = vec!["Space".into(), "1".into()];
    let run = |ctx: &mut Ctx, happens: Happens| {
        let block = p.blocks.iter().position(|b| b.happens == happens).unwrap();
        unsafe { p.run(block, ctx, &[], &[], 0, 1) };
    };
    run(&mut ctx, Happens::Frame);
    let place = |name: &str| p.find(name).unwrap();
    assert_eq!(ctx.host.shared[place("a")], 0.0);
    ctx.host.shared[place("key jump")] = 1.0;
    ctx.host.asked.clear();
    run(&mut ctx, Happens::Frame);
    assert_eq!(ctx.host.shared[place("a")], 1.0);
    let rumble = |strength, seconds| Asked::Rumble { strength, seconds };
    assert_eq!(ctx.host.asked, [Asked::Key(0), Asked::ResetKeys, rumble(0.6, 0.25), rumble(0.9, 0.5)]);
    run(&mut ctx, Happens::Text);
    assert_eq!(ctx.host.words, "Jump: Space, 1");
}

#[test]
fn mistakes_are_explained() {
    for (script, words) in [
        ("game\n  keys space jump\n", "already a key"),
        ("game\n  keys jump\n", "Write a name"),
        ("game\n  keys jump spce\n", "Did you mean \"space\""),
        ("game\n  keys jump w\n  keys jump x\n", "two lines"),
        ("game\n  a = 0\n  keys jump w\n  every frame\n    a = key jum\n", "Did you mean \"jump\""),
        ("game\n  start\n    ask key fly\n", "do not know the key \"fly\""),
        ("berry A\n  stands\n  fixed\n", "does not go together"),
        ("berry A\n  font \"a.ttf\"\n", "Only a berry with words"),
        ("berry A\n  text \"a\"\n  font round\n", "Write the file"),
        ("berry A\n  text \"a\"\n  corners 4\n", "only for a berry with a picture"),
        ("berry A\n  corners -4\n", "corners 12"),
    ] {
        let e = Program::new(&[script]).err().unwrap_or_else(|| panic!("no mistake in {script}"));
        assert!(e.message.contains(words), "{script}\n-> {}", e.message);
    }
}
