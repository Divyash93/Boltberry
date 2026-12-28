//! Sliders, switches, bars, fields and longer texts, as they are written in scripts.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Picture, Program, Source, Tool, words_of};

fn wrong(berry: &str) -> String {
    let game = format!("game\n  volume = 1\n  name = \"\"\nberry A\n  own = 2\n  {berry}\n");
    Program::new(&[game]).err().unwrap_or_else(|| panic!("no mistake in {berry}")).message
}

#[test]
fn widgets_know_their_values() {
    let game = "berry A\n  health = 5\n  bar health 0 to most\n  round 3\nberry B\n  slider volume -1 to 2 step 0.5\n  size 300\nberry C\n  field name \"Your name\" most 12\nberry D\n  picture \"a.png\"\n  switch camera.zoom\nberry E\n  round 9\n  size 40 20\ngame\n  most = 9\n  volume = 1\n  name = \"\"\n";
    let p = Program::new(&[game]).unwrap_or_else(|e| panic!("{e:?}"));
    let widget = |i: usize| p.kinds[i].widget.clone().unwrap();
    let health = p.kinds[0].columns.iter().position(|c| c.0 == "health").unwrap();
    assert_eq!((widget(0).value, widget(0).ends), (Source::Own(health), [Source::Fixed(0.0), Source::Shared(p.find("most").unwrap())]));
    assert_eq!((widget(1).ends, widget(1).step, p.kinds[1].size), ([Source::Fixed(-1.0), Source::Fixed(2.0)], 0.5, [300.0, 24.0]));
    assert_eq!((widget(2).what, widget(2).most, &*words_of(widget(2).hint)), (Tool::Field, 12, "Your name"));
    assert_eq!(widget(3).value, Source::Shared(p.find("camera zoom").unwrap()));
    assert!(p.kinds[1].choice && !p.kinds[0].choice);
    assert_eq!([0, 3, 4].map(|i| p.kinds[i].drawn), [true, false, true]);
    assert!(matches!(p.kinds[3].picture, Picture::File(0)));
}

#[test]
fn mistakes_with_widgets_are_explained() {
    assert!(wrong("slider volume").contains("slider volume 0 to 1"));
    assert!(wrong("slider volum 0 to 1").contains("Did you mean \"volume\"?"));
    assert!(wrong("field volume").contains("value with words"));
    assert!(wrong("slider name 0 to 1").contains("must be a number"));
    assert!(wrong("switch dt").contains("value of this berry or of the game"));
    assert!(wrong("switch width").contains("can not be changed"));
    assert!(wrong("switch own\n  bar own 0 to 1").contains("only be one of these"));
    assert!(wrong("switch own\n  text \"a\"").contains("Make two berries"));
    assert!(wrong("switch own\n  label \"a\"").contains("has no label"));
    assert!(wrong("wide 100").contains("berry with words"));
    assert!(wrong("round 5\n  picture \"a.png\"").contains("without a picture"));
}
