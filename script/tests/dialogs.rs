//! Talking characters, as they are written in scripts.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Happens, Program};

fn wrong(text: &str) -> String {
    Program::new(&[text]).err().unwrap_or_else(|| panic!("no mistake in {text}")).message
}

#[test]
fn a_dialog_becomes_steps() {
    let p = Program::new(&["dialog A\n  say \"a\"\n  say \"b\" by \"B\"\n  choose\n    \"1\"\n    \"2\"\n      shake 5\n  stop talking\n"]).unwrap_or_else(|e| panic!("{e:?}"));
    let steps: Vec<_> = p.blocks.iter().filter_map(|b| if let Happens::Talk(i) = b.happens { Some((i, b.at.line)) } else { None }).collect();
    assert_eq!(steps, [(1, 1), (2, 2), (3, 3), (4, 4), (5, 6)]);
    assert!(p.kinds.iter().any(|k| k.name == "TalkBox" && k.round.is_some()));
    let own = Program::new(&["dialog A\n  say \"a\"\nberry TalkBox\n  size 5\n"]).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(own.kinds.iter().filter(|k| k.name == "TalkBox").map(|k| k.size).collect::<Vec<_>>(), [[5.0; 2]]);
    assert!(Program::new(&["berry A\n  every frame\n    x += 1\n"]).unwrap_or_else(|e| panic!("{e:?}")).kinds.len() == 1, "games without dialogs have no box");
}

#[test]
fn dialogs_speak_other_languages() {
    let game = "game\n  start\n    language = German\ndialog A\n  say \"Hello\"\nlanguage German\n  \"Hello\" = \"Hallo\"\n";
    let p = Program::new(&[game]).unwrap_or_else(|e| panic!("{e:?}"));
    let mut ctx = boltberry_script::Ctx::new(&p, 1);
    ctx.host.shared[p.find("language now").unwrap_or_else(|| panic!("the language is known"))] = 1.0;
    let hello = boltberry_script::number_of("Hello");
    assert_eq!(&*ctx.host.words(hello), "Hallo");
}

#[test]
fn mistakes_in_dialogs_are_explained() {
    assert!(wrong("dialog A\n  sy \"a\"").contains("sy"));
    assert!(wrong("dialog A").contains("Nobody says anything"));
    assert!(wrong("dialog A\n  say 5").contains("must be words"));
    assert!(wrong("dialog A\n  choose \"a\"\n    yes").contains("answer in quotes"));
    assert!(wrong("dialog A\n  let a = 5\n  say \"a\"").contains("forgotten"));
    assert!(wrong("dialog A\n  say \"a\"\ndialog A\n  say \"b\"").contains("two dialogs"));
    assert!(wrong("dialog Meeting\n  say \"a\"\ngame\n  start\n    talk Meting").contains("Did you mean \"Meeting\"?"));
    assert!(wrong("game\n  start\n    say \"a\"").contains("Only somebody in a dialog"));
    assert!(wrong("game\n  start\n    stop talking").contains("no dialog"));
    assert!(wrong("berry A\n  text \"{talk.words}\"").contains("no dialog"));
}
