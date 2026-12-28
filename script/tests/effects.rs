//! Particles, lights, screen effects and shaders, as they are written in scripts.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;
use boltberry_script::{Asked, Ctx, Happens, Program};

fn program(text: &str) -> Program {
    Program::new(&[text]).unwrap_or_else(|e| panic!("line {}: {}\n{text}", e.at.line, e.message))
}

/// What the `start` of the game asks for.
fn asked(lines: &str) -> (Program, Vec<Asked>) {
    let lines: String = lines.lines().map(|l| format!("    {l}\n")).collect();
    let p = program(&format!("game\n  start\n{lines}effect Boom\n  amount 7\n"));
    let mut ctx = Ctx::new(&p, 1);
    for i in 0..p.blocks.len() {
        if p.blocks[i].happens == Happens::Start {
            unsafe { p.run(i, &mut ctx, &[], &[], 0, 0) };
        }
    }
    let all = std::mem::take(&mut ctx.host.asked);
    (p, all)
}

#[test]
fn one_line_starts_particles() {
    let (p, all) = asked("burst sparks\nburst Boom 30 at 1 + 1, -5 color 255 0 9\nburst sparks direction 45");
    assert_eq!(p.effects.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Boom", "sparks"]);
    assert_eq!(p.effects[0].amount, 7.0);
    let [Asked::Burst { effect: 1, at: [0.0, 0.0], count, color, .. }, second, third] = all[..] else { panic!("{all:?}") };
    assert!(count.is_nan() && color[0].is_nan());
    assert!(matches!(second, Asked::Burst { effect: 0, at: [2.0, -5.0], count: 30.0, color: [255.0, 0.0, 9.0], .. }), "{second:?}");
    assert!(matches!(third, Asked::Burst { effect: 1, direction: 45.0, .. }), "{third:?}");
}

#[test]
fn a_berry_bursts_where_it_is() {
    let p = program("berry A\n  every frame\n    burst fire\n");
    let mut ctx = Ctx::new(&p, 1);
    let mut columns = [vec![3.0, 5.0], vec![4.0, 6.0], vec![0.0; 2], vec![0.0; 2]];
    let me: Vec<*mut f32> = columns.iter_mut().map(|c| c.as_mut_ptr()).collect();
    unsafe { p.run(0, &mut ctx, &me, &[], 0, 2) };
    let at: Vec<_> = ctx.host.asked.iter().map(|a| if let Asked::Burst { at, .. } = a { *at } else { panic!() }).collect();
    assert_eq!(at, [[3.0, 4.0], [5.0, 6.0]]);
}

#[test]
fn the_screen_shakes_flashes_and_fades() {
    let (_, all) = asked("shake\nshake 25\nshake on\nshake off\nflash 0.5 seconds color 255 0 0\nflash color 1 2 3\nfade out 2 seconds\nfade in");
    assert_eq!(all[..5], [
        Asked::Shake(10.0),
        Asked::Shake(25.0),
        Asked::Shaking(true),
        Asked::Shaking(false),
        Asked::Flash { seconds: 0.5, color: [255.0, 0.0, 0.0] },
    ]);
    assert_eq!(all[5], Asked::Flash { seconds: 0.25, color: [1.0, 2.0, 3.0] });
    assert!(matches!(all[6], Asked::Fade { out: true, seconds: 2.0, .. }));
    assert!(matches!(all[7], Asked::Fade { out: false, seconds: 1.0, .. }));
}

#[test]
fn settings_become_numbers() {
    let p = program(
        "game\n  power = 2\n  dark 0.7\n  glow\n  shader \"screen.wgsl\" power\n  every frame\n    dark = 0.1\n    grey += 0.5 * dt\n\
         effect Boom\n  life 1 to 2\n  size 10 to 0\n  color 255 0 0 to 0 0 255\n  picture \"star.png\"\n  glow\n\
         effect fire\n  gravity 1\n\
         berry Lamp\n  light 200 255 180 80\n  bright = 2\n  stream Boom\n  wobble = 3\n  shader \"wave.wgsl\" wobble light\n  every frame\n    light = 100\n    stream = 0\n",
    );
    let first = |name: &str| p.shared[p.find(name).unwrap()].1;
    assert_eq!((first("effect dark"), first("effect bloom"), first("effect grey")), (0.7, 0.6, 0.0));
    let (boom, fire, lamp) = (&p.effects[0], &p.effects[1], &p.kinds[0]);
    assert_eq!((boom.life, boom.size, boom.color[1]), ([1.0, 2.0], [10.0, 0.0], [0, 0, 255, 0]));
    // The rest of an effect with a ready made name stays as it was.
    assert!(fire.glow && fire.gravity == 1.0);
    let column = |name: &str| lamp.columns.iter().position(|c| c.0 == name).unwrap();
    assert_eq!((lamp.light, lamp.columns[column("light")].1, lamp.columns[column("bright")].1), (Some([255, 180, 80]), 200.0, 2.0));
    assert_eq!(lamp.shader.as_ref().unwrap().own, [column("wobble"), column("light")]);
    assert_eq!((lamp.stream, p.game.shader.as_ref().unwrap().file), (Some(0), 0));
    assert_eq!(p.shaders.iter().map(|s| s.1.as_str()).collect::<Vec<_>>(), ["screen.wgsl", "wave.wgsl"]);
}

#[test]
fn screen_effects_have_many_numbers() {
    let p = program(
        "game\n  exposure -0.5\n  bloom 1\n  bloom.size 0.8\n  glow.color 10 20 30\n  shadows.color 1 2 3\n  tint 0.4\n  noise\n  noise.still\n  vignette.x -200\n  shadows = 7\n\
         berry Eye\n  every frame\n    blur.x = x\n    blur = 5\n    highlights.strength += dt\n    shadows += 1\n",
    );
    let first = |name: &str| p.shared[p.find(name).unwrap_or_else(|| panic!("{name}"))].1;
    let all = ["exposure", "bloom", "bloom.size", "bloom.green", "shadows.blue", "shadows.strength", "tint", "noise.still", "vignette.x", "blur.x"];
    assert_eq!(all.map(|n| first(&format!("effect {n}"))), [-0.5, 1.0, 0.8, 20.0, 3.0, 0.3, 0.4, 1.0, -200.0, 0.0]);
    // Own values with the same name stay what they were.
    assert_eq!(first("shadows"), 7.0);
    assert!(p.find("effect shadows").is_none());
    // Three numbers are still the colour of the daylight.
    let p = program("game\n  tint 160 170 255\n");
    assert_eq!((p.game.tint, p.find("effect tint")), ([160, 170, 255, 255], None));
}

#[test]
fn old_scripts_may_use_the_words_as_names() {
    program("game\n  flash = 1\n  dark = 5\n  every frame\n    flash = 2\n    dark += 1\nberry A\n  light = 3\n  shake = 1\n  every frame\n    shake = light\n");
}

#[test]
fn mistakes_say_how_to_write_it() {
    for (text, words) in [
        ("berry A\n  start\n    burst sparcs\n", "Did you mean \"sparks\"?"),
        ("berry A\n  start\n    burst sparks at 5\n", "burst sparks at 100, -50"),
        ("berry A\n  stream\n", "stream"),
        ("berry A\n  light\n", "light"),
        ("berry A\n  light 1 2\n", "light 200"),
        ("berry A\n  bright 2\n", "light 200"),
        ("berry A\n  shader \"a.wgsl\" nope\n", "nope = 1"),
        ("game\n  dark 5\n", "from 0 to 1"),
        ("game\n  vignete 1\n", "vignette"),
        ("game\n  exposure 9\n", "from -4 to 4"),
        ("game\n  vignette.sise 1\n", "vignette.size"),
        ("game\n  vignette.size = 1\n", "vignette.size 0.5"),
        ("game\n  bloom.color 5\n", "bloom.color"),
        ("berry A\n  every frame\n    blur.wide = 1\n", "size, softness"),
        ("effect Boom\n  live 1\n", "Did you mean \"life\"?"),
        ("effect Boom\n  speed = 1\n", "speed 5"),
        ("effect Boom\n  life 0\n", "0.01"),
        ("effect Boom\neffect Boom\n", "two effects"),
        ("game\n  start\n    flash 3\n", "0.5 seconds"),
    ] {
        let e = Program::new(&[text]).err().unwrap_or_else(|| panic!("no mistake in {text}"));
        assert!(e.message.contains(words), "{text}\n-> {}", e.message);
    }
}
