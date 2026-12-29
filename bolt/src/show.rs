//! Brings what scripts say about particles, lights, screen effects and shaders to the engine.

use crate::shine::{self, Shine};
use crate::world::{LETTER_VALUES, Pictures, World, shaded_text};
use boltberry::{ANGLE, Burst, Effect, Engine, Sight, Light, Middle, Screen, Shade, ShaderId, Sun, Vec2, View, X, Y};
use boltberry_script::{Asked, EffectInfo, LENS, Picture, Program, SCREEN, Shading, control_place};

/// How strongly the camera shakes between `shake on` and `shake off`.
const SHAKING: f32 = 6.0;

/// A colour that covers the screen.
#[derive(Clone, Copy, Default)]
struct Cover {
    color: [u8; 3],
    now: f32,
    /// How much `now` changes each second.
    way: f32,
}

#[derive(Clone, Default)]
pub struct Show {
    /// The text of every shader of the program, and its name in the engine.
    shaders: Vec<(String, Option<ShaderId>)>,
    /// Cuts the corners off a camera's picture.
    round: Option<ShaderId>,
    /// Where the numbers of the screen effects are, in the order of [`SCREEN`].
    places: Vec<Option<usize>>,
    effects: Vec<EffectInfo>,
    shake: f32,
    /// What scripts drew in the last frame.
    lines: Vec<shine::Line>,
    shaking: bool,
    flash: Cover,
    fade: Cover,
    time: f32,
    chance: u32,
    /// How strongly the gamepad should shake now, and how long.
    pub rumble: Option<(f32, f32)>,
    shine: Shine,
}

/// A screen colour as amounts of light, by the official sRGB formula.
fn light(color: [u8; 3]) -> [f32; 3] {
    color.map(|c| match c as f32 / 255.0 {
        1.0 => 1.0,
        c if c <= 0.04045 => c / 12.92,
        c => ((c + 0.055) / 1.055).powf(2.4),
    })
}

/// The screen effects. `value` gives the numbers in the order of [`SCREEN`], or None for one
/// that no script talks about.
pub fn screen(value: impl Fn(usize) -> Option<f32>, time: f32) -> Screen {
    let number = |i: usize| {
        let c = &SCREEN[i];
        let given = value(i).filter(|v| !v.is_nan()).unwrap_or(c.first);
        given.clamp(c.range[0], c.range[1])
    };
    macro_rules! n {
        ($name:literal) => {
            number(const { control_place($name) })
        };
    }
    let color = |c: [f32; 3]| c.map(|c| c as u8);
    Screen {
        exposure: n!("exposure"),
        brightness: n!("brightness"),
        contrast: n!("contrast"),
        shadows: n!("shadows"),
        highlights: n!("highlights"),
        temperature: n!("temperature"),
        tint: n!("tint"),
        vibrance: n!("vibrance"),
        saturation: n!("saturation"),
        tones: [
            (color([n!("shadows.red"), n!("shadows.green"), n!("shadows.blue")]), n!("shadows.strength")),
            (color([n!("midtones.red"), n!("midtones.green"), n!("midtones.blue")]), n!("midtones.strength")),
            (color([n!("highlights.red"), n!("highlights.green"), n!("highlights.blue")]), n!("highlights.strength")),
        ],
        glow: n!("bloom"),
        glow_from: n!("bloom.threshold"),
        glow_soft: n!("bloom.softness"),
        glow_size: n!("bloom.size"),
        glow_color: color([n!("bloom.red"), n!("bloom.green"), n!("bloom.blue")]),
        sharpen: n!("sharpen"),
        sharpen_size: n!("sharpen.size"),
        noise: n!("noise"),
        noise_size: n!("noise.size"),
        // New dots 24 times in a second, like in a film.
        noise_seed: if n!("noise.still") > 0.0 { 0.0 } else { (time * 24.0).floor() % 997.0 },
        vignette: n!("vignette"),
        vignette_shape: Middle {
            size: n!("vignette.size"),
            softness: n!("vignette.softness"),
            roundness: n!("vignette.roundness"),
            middle: [n!("vignette.x"), n!("vignette.y")],
        },
        vignette_color: color([n!("vignette.red"), n!("vignette.green"), n!("vignette.blue")]),
        blur: n!("blur"),
        blur_shape: Middle {
            size: n!("blur.size"),
            softness: n!("blur.softness"),
            roundness: n!("blur.roundness"),
            middle: [n!("blur.x"), n!("blur.y")],
        },
        grey: n!("grey"),
        scanlines: n!("scanlines"),
        blocky: n!("blocky"),
        ..Default::default()
    }
}

fn effect(e: &EffectInfo, gravity: f32, pictures: &Pictures) -> Effect {
    Effect {
        life: e.life,
        speed: e.speed,
        direction: e.direction,
        spread: e.spread,
        size: e.size,
        color: e.color,
        gravity: e.gravity * gravity,
        slow: e.slow,
        spin: e.spin,
        texture: e.picture.map(|p| match p {
            Picture::Ball => pictures.ball,
            Picture::Square => pictures.square,
            Picture::File(i) => pictures.files[i].texture,
            Picture::Bones(_) | Picture::Video(_) | Picture::Camera(_) => pictures.ball,
        }),
        glow: e.glow,
        layer: e.layer,
        fixed: e.fixed,
    }
}

/// A colour that a script gave. None if it did not.
fn tone(color: [f32; 3]) -> Option<[u8; 3]> {
    color.iter().all(|c| c.is_finite()).then(|| color.map(|c| c as u8))
}

impl Cover {
    fn step(&mut self, dt: f32) -> ([u8; 3], f32) {
        self.now = (self.now + self.way * dt).clamp(0.0, 1.0);
        (self.color, self.now)
    }
}

/// How much something changes each second to be done after so many seconds.
fn way(seconds: f32) -> f32 {
    1.0 / seconds.max(0.001)
}

impl Show {
    /// For a game that begins.
    pub fn begin(&mut self, engine: &mut Engine) {
        engine.eye = Sight::default();
        let shaders = std::mem::take(&mut self.shaders);
        *self = Self { shaders, round: self.round, chance: 1, ..Self::default() };
    }

    /// Takes over what a new or changed program needs. Gives back what is wrong with a shader.
    pub fn use_program(&mut self, engine: &mut Engine, program: &Program, pictures: &Pictures, sources: Vec<String>) -> Option<String> {
        self.places = SCREEN.iter().map(|s| program.find(&format!("effect {}", s.name))).collect();
        self.effects = program.effects.clone();
        engine.eye.effects.set(self.effects.iter().map(|e| effect(e, program.game.gravity, pictures)).collect());
        let lights = program.kinds.iter().any(|k| k.light.is_some()) || self.places[0].is_some() || self.places[control_place("sun")].is_some();
        engine.eye.expect = [lights, self.places[1..control_place("sun")].iter().any(Option::is_some)];
        self.shine = Shine::new(program, &pictures.reliefs);
        if self.round.is_none() && program.kinds.iter().any(|k| k.lens.is_some() && k.round.is_some()) {
            self.round = engine.add_shader(crate::world::lens::ROUND).ok();
        }
        let mut wrong = None;
        for (i, source) in sources.into_iter().enumerate() {
            if self.shaders.get(i).is_some_and(|s| s.0 == source && s.1.is_some()) {
                continue;
            }
            let old = self.shaders.get(i).and_then(|s| s.1);
            let new = match old {
                Some(id) => engine.replace_shader(id, &source).map(|_| id),
                None => engine.add_shader(&source),
            };
            let id = new.map_err(|e| wrong = Some(format!("{}: {e}", program.shaders[i].1))).ok().or(old);
            if i < self.shaders.len() { self.shaders[i] = (source, id) } else { self.shaders.push((source, id)) }
        }
        wrong
    }

    fn shader(&self, shading: &Shading) -> Option<ShaderId> {
        self.shaders.get(shading.file)?.1
    }

    /// Gives berries their own shaders, and corners that keep their size.
    pub fn shade(&self, engine: &mut Engine, world: &World, time: f32) {
        engine.eye.time = time;
        engine.eye.shaded.clear();
        for (i, ((kind, id), letters)) in world.program().kinds.iter().zip(world.kinds()).zip(world.letters()).enumerate() {
            if let Some(water) = kind.water {
                let own = ["waves", "reflect", "flow"].map(|name| kind.columns.iter().position(|c| c.0 == name));
                let own = [own[0], own[1], own[2], None];
                engine.eye.shaded.push(Shade { kind: *id, shader: None, own, corners: [0.0; 4], relief: None, water: Some(water) });
                continue;
            }
            if let (Some(shader), Some(first)) = (self.round.filter(|_| kind.round.is_some()), kind.lens_values()) {
                // The last three values of a camera: how round, how wide and how high.
                let own = std::array::from_fn(|i| (i < 3).then_some(first + LENS.len() - 3 + i));
                engine.eye.shaded.push(Shade { kind: *id, shader: Some(shader), own, corners: [0.0; 4], relief: None, water: None });
                continue;
            }
            let shader = kind.shader.as_ref().and_then(|s| self.shader(s));
            let relief = self.shine.relief(i);
            if shader.is_none() && kind.corners_stay.is_none() && relief.is_none() {
                continue;
            }
            let own = |i: usize| kind.shader.as_ref()?.own.get(i).copied();
            engine.eye.shaded.push(match letters {
                Some(letters) if shaded_text(kind) => {
                    Shade { kind: *letters, shader, own: std::array::from_fn(|i| own(i).map(|_| LETTER_VALUES + i)), corners: [0.0; 4], relief: None, water: None }
                }
                _ => Shade { kind: *id, shader, own: std::array::from_fn(own), corners: kind.corners_stay.unwrap_or_default(), relief, water: None },
            });
        }
    }

    /// Does what the script asked for in this frame. `views` is what the camera sees, and
    /// comes back shaken. Call it after [`World::step`].
    pub fn frame(&mut self, engine: &mut Engine, world: &mut World, mut views: [View; 2], dt: f32) -> [View; 2] {
        let time = world.ctx.time;
        if time < self.time {
            // The whole game began again.
            engine.eye.effects.clear();
            engine.eye.trails.clear();
            engine.eye.ripples.clear();
            (self.shake, self.shaking, self.flash, self.fade) = Default::default();
        }
        if time != self.time {
            // In a pause they stay.
            self.lines.clear();
        }
        self.time = time;
        engine.eye.effects.step(dt);
        for asked in world.ctx.host.asked.drain(..) {
            match asked {
                Asked::Burst { effect, at, count, direction, color } => {
                    let count = if count.is_nan() { self.effects[effect].amount } else { count };
                    let direction = (!direction.is_nan()).then_some(direction);
                    engine.eye.effects.burst(effect, Burst { at: at.into(), count: count.round() as usize, direction, color: tone(color), over: 0.0 });
                }
                Asked::Line { kind, from, to, color, thick } => {
                    let [r, g, b] = tone(color).unwrap_or([255; 3]);
                    self.lines.push((kind, from.into(), to.into(), [r, g, b, 255], if thick.is_nan() { 3.0 } else { thick }));
                }
                Asked::Shake(n) if n.is_finite() => self.shake = self.shake.max(n.min(1000.0)),
                Asked::Shake(_) => {}
                Asked::Rumble { strength, seconds } => self.rumble = Some((strength, seconds)),
                // The world itself takes care of keys.
                Asked::Key(_) | Asked::ResetKeys => {}
                Asked::Shaking(on) => self.shaking = on,
                Asked::Flash { seconds, color } => {
                    self.flash = Cover { color: tone(color).unwrap_or([255; 3]), now: 0.8, way: -0.8 * way(seconds) };
                }
                Asked::Fade { out: true, seconds, color } => {
                    self.fade = Cover { color: tone(color).unwrap_or_default(), now: self.fade.now, way: way(seconds) };
                }
                Asked::Fade { out: false, seconds, color } => {
                    self.fade = Cover { color: tone(color).unwrap_or(self.fade.color), now: 1.0, way: -way(seconds) };
                }
            }
        }
        engine.eye.over = world.clear().collect();
        self.stream(engine, world, views[0].center, dt);
        self.lights(engine, world, &views[0]);
        shine::trails(engine, world, &self.lines, dt);
        shine::ripples(&engine.berries, world, &mut engine.eye.ripples, dt);
        self.shade(engine, world, time);

        let shared = &world.ctx.host.shared;
        let own = world.program().game.shader.as_ref();
        let shader = own.and_then(|s| {
            Some((self.shader(s)?, std::array::from_fn(|i| s.own.get(i).map_or(0.0, |p| shared[*p]))))
        });
        let view = views[1];
        engine.eye.size = (view.window * view.width / view.window.x).into();
        engine.eye.screen = Screen {
            fade: self.fade.step(dt),
            flash: self.flash.step(dt),
            unit: view.window.x / view.width,
            shader,
            ..screen(|i| self.places.get(i)?.map(|p| shared[p]), time)
        };

        let strong = if self.shaking { self.shake.max(SHAKING) } else { self.shake };
        if strong > 0.05 {
            // Waves that do not fit together look like chance, but without jumps.
            let wave = |a: f32, b: f32| ((time * a).sin() + (time * b).sin()) * 0.5;
            views[0].center += Vec2::new(wave(71.0, 113.0), wave(83.0, 97.0)) * strong;
        }
        self.shake *= (-6.0 * dt).exp();
        views
    }

    /// What berries leave behind.
    fn stream(&mut self, engine: &mut Engine, world: &World, eye: Vec2, dt: f32) {
        for (kind, id) in world.program().kinds.iter().zip(world.kinds()) {
            let Some(effect) = kind.stream else { continue };
            let table = engine.berries.table(*id);
            let strong = kind.columns.iter().position(|c| c.0 == "stream").expect("always there");
            let info = &self.effects[effect];
            for row in 0..table.len() {
                let wanted = info.amount * table.column(strong)[row] * dt;
                if table.is_leaving(row) || !(wanted > 0.0 && wanted.is_finite()) {
                    continue;
                }
                self.chance = self.chance.wrapping_mul(0x915F_77F5).wrapping_add(12345);
                // Half a particle is one in every second frame.
                let count = (wanted + (self.chance >> 8) as f32 / (1 << 24) as f32) as usize;
                if count > 0 {
                    let at = Vec2::new(table.column(X)[row], table.column(Y)[row]) + Vec2::from(kind.drift(eye.into()));
                    // It turns with the berry, like the fire of a rocket.
                    let direction = Some(info.direction + table.column(ANGLE)[row]);
                    engine.eye.effects.burst(effect, Burst { at, count, direction, color: None, over: dt });
                }
            }
        }
    }

    fn lights(&self, engine: &mut Engine, world: &World, view: &View) {
        let eye = view.center;
        let more = world.far_eyes();
        let lights = &mut engine.eye.lights;
        lights.shining.iter_mut().for_each(Vec::clear);
        let dark = self.places.first().copied().flatten().map_or(0.0, |p| world.ctx.host.shared[p]);
        let [r, g, b, _] = world.program().game.tint;
        // Half as much light looks much brighter than half, so the number is bent.
        let left = if dark > 0.0 { (1.0 - dark.min(1.0)).powf(2.2) } else { 1.0 };
        lights.everywhere = light([r, g, b]).map(|c| c * left);
        for (kind, id) in world.program().kinds.iter().zip(world.kinds()) {
            let Some(color) = kind.light else { continue };
            let color = light(color);
            let table = engine.berries.table(*id);
            let column = |name: &str| table.column(kind.columns.iter().position(|c| c.0 == name).expect("always there"));
            let (reach, bright) = (column("light"), column("bright"));
            let beam = kind.cone.then(|| [column("cone"), column("aim")]);
            for row in 0..table.len() {
                let at = Vec2::new(table.column(X)[row], table.column(Y)[row]) + Vec2::from(kind.drift(eye.into()));
                if reach[row] > 0.0 && bright[row] > 0.0 && at.is_finite() && !table.is_leaving(row) && (kind.fixed || shine::sees(view, at, reach[row]) || more.iter().any(|(eye, far)| eye.distance(at) < far + 50.0 + reach[row])) {
                    let color = color.map(|c| c * bright[row].min(100.0));
                    let beam = beam.map_or(Light::AROUND, |[wide, aim]| {
                        // Nonsense is no light, and not light everywhere.
                        let half = if wide[row] >= 360.0 { 4.0 } else { (wide[row] * 0.5).to_radians().max(0.0) };
                        [((aim[row] + table.column(ANGLE)[row]) % 360.0).to_radians(), half]
                    });
                    if beam[1] > 0.0 {
                        lights.shining[kind.fixed as usize].push(Light { at, reach: reach[row].min(1e6), color, beam });
                    }
                }
            }
        }
        let control = |name: &str| {
            let place = control_place(name);
            let given = self.places.get(place).copied().flatten().map_or(SCREEN[place].first, |p| world.ctx.host.shared[p]);
            if given.is_nan() { SCREEN[place].first } else { given }
        };
        let (dark, long) = (control("sun").min(1.0), control("sun.length"));
        lights.sun = (dark > 0.0 && long > 0.0).then(|| {
            let half = Vec2::new(view.width, view.width * view.window.y / view.window.x.max(1.0)) * 0.5;
            let way = -Vec2::from_angle((control("sun.angle") % 360.0).to_radians()) * long.min(100_000.0);
            // Bent like the number for `dark`.
            Sun { way, strong: 1.0 - (1.0 - dark).powf(2.2), seen: (view.center, half.length() + 50.0) }
        });
        if lights.shining[0].is_empty() && lights.sun.is_none() {
            lights.blocks.clear();
        } else {
            self.shine.blocks(&engine.berries, world, &mut lights.blocks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_reaches_the_screen() {
        assert!(!screen(|_| None, 1.0).needed());
        let usual = screen(|i| Some(SCREEN[i].usual), 1.0);
        assert_eq!((usual.exposure, usual.blur, usual.vignette_shape.size, usual.noise_seed), (0.5, 6.0, 0.6, 0.0));
        // Each one changes something, and nonsense is no harm.
        let plain = format!("{:?}", screen(|_| None, 1.0));
        // The dark and the sun are lights, and the last two are for the ear.
        for (i, c) in SCREEN.iter().enumerate().skip(1).filter(|s| !s.1.name.starts_with("sun") && !["echo", "muffle"].contains(&s.1.name)) {
            let other = if c.first == c.range[1] { c.range[0] } else { c.range[1] };
            assert_ne!(format!("{:?}", screen(|k| (k == i).then_some(other), 1.0)), plain, "{}", c.name);
            assert_eq!(format!("{:?}", screen(|k| (k == i).then_some(f32::NAN), 1.0)), plain, "{}", c.name);
        }
    }

    #[test]
    fn a_cover_comes_and_goes() {
        let mut fade = Cover { color: [1, 2, 3], now: 0.0, way: way(0.5) };
        assert_eq!(fade.step(0.25), ([1, 2, 3], 0.5));
        assert_eq!(fade.step(9.0).1, 1.0);
        fade.way = -way(0.0);
        assert_eq!(fade.step(0.1).1, 0.0);
    }

    #[test]
    fn colours_that_were_not_given_are_none() {
        assert_eq!(tone([f32::NAN; 3]), None);
        assert_eq!(tone([300.0, -5.0, 60.0]), Some([255, 0, 60]));
        assert_eq!(light([255; 3]), [1.0; 3]);
    }
}
