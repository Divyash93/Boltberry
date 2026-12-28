//! Values that are words, like `name = "Anna"`.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Ctx, Happens, Program, words_of};

fn program(text: &str) -> Program {
    Program::new(&[text]).unwrap_or_else(|e| panic!("line {}: {}\n{text}", e.at.line, e.message))
}

/// Runs the `start` of the game.
fn started(text: &str) -> (Program, Box<Ctx>) {
    let p = program(text);
    let mut ctx = Ctx::new(&p, 1);
    for i in 0..p.blocks.len() {
        if p.blocks[i].happens == Happens::Start && p.blocks[i].kind.is_none() {
            unsafe { p.run(i, &mut ctx, &[], &[], 0, 0) };
        }
    }
    (p, ctx)
}

fn shown(text: &str) -> String {
    started(text).1.host.shown.take().unwrap_or_default()
}

#[test]
fn words_are_kept_compared_and_shown() {
    assert_eq!(shown("game\n  name = \"Anna\"\n  start\n    show \"Hello {name}!\""), "Hello Anna!");
    let game = "game\n  name = \"\"\n  right = 0\n  start\n    if name\n      right = 100\n    name = \"Bo\"\n    if name == \"Bo\" and name != \"bo\"\n      right += 1\n    name += \" the \" + 2 + \"nd\"\n    let long = \"<{name}>\"\n    show long\n    right += length(long)";
    assert!(Program::new(&[game]).is_err(), "show needs a text in quotes");
    let (p, ctx) = started(&game.replace("show long", "show \"{long} {right}\""));
    assert_eq!(ctx.host.shown.as_deref(), Some("<Bo the 2nd> 1"));
    assert_eq!(ctx.host.shared[p.find("right").unwrap()], 13.0);
}

#[test]
fn berries_have_words_too() {
    let p = program("berry Sign\n  words = \"Hi\"\n  every frame\n    words = \"Bye\"\nberry B\n  text \"{Sign.words}\"\n  touch Sign\n    other.words = \"B{x}\"\ngame\n  start\n    make Sign\n      words = \"New\"");
    let column = p.kinds[0].columns.iter().position(|c| c.0 == "words").unwrap();
    assert_eq!(p.kinds[0].texts, [column]);
    assert_eq!(&*words_of(p.kinds[0].columns[column].1), "Hi");
    assert!(p.blocks.iter().any(|b| b.kind == Some(0) && b.wide), "plain words are as fast as numbers");
    let mut ctx = Ctx::new(&p, 1);
    let start = p.blocks.iter().position(|b| b.happens == Happens::Start).unwrap();
    unsafe { p.run(start, &mut ctx, &[], &[], 0, 0) };
    assert_eq!(&*words_of(ctx.host.made_values[column]), "New");
}

#[test]
fn words_change_with_the_language() {
    let game = "game\n  item = \"Sword\"\n  start\n    language = German\n    show \"You have: {item}\"\nlanguage German\n  \"Sword\" = \"Schwert\"\n  \"You have: {item}\" = \"Du hast: {item}\"";
    assert_eq!(shown(game), "Du hast: Schwert");
}

#[test]
fn words_and_numbers_do_not_mix() {
    let wrong = |lines: &str, part: &str| {
        let game = format!("game\n  name = \"A\"\n  score = 0\n  start\n    {lines}\nberry B\n  who = \"x\"\n");
        let e = Program::new(&[&game]).err().unwrap_or_else(|| panic!("no mistake in {lines}"));
        assert!(e.message.contains(part), "{lines}: {}", e.message);
        assert_eq!(e.at.line, 5, "{lines}");
    };
    wrong("score = name", "is a number, but this is words");
    wrong("name = 5", "is words, but this is a number");
    wrong("name = name * 2", "calculate with words");
    wrong("name -= \"A\"", "calculate");
    wrong("if name == 5\n      score = 1", "never the same");
    wrong("if name < \"B\"\n      score = 1", "the same or not");
    wrong("score = abs(name)", "must be a number");
    wrong("score = length(5)", "Only words have a length");
    wrong("make B at name, 0", "must be a number");
    let first = Program::new(&["game\n  name = \"{score}\"\n"]).err().unwrap();
    assert!(first.message.contains("start"), "{}", first.message);
    let twice = Program::new(&["berry A\n  x = \"a\"\n"]).err().unwrap();
    assert!(twice.message.contains("is a number"), "{}", twice.message);
}
