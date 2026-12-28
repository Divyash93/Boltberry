//! Buttons and a stick on the screen, for phones: `phone stick jump` in the game, or a berry with
//! `press jump`. They do the same as keys and a gamepad, so a game needs nothing else for them.

use crate::world::widgets::Brush;
use crate::world::{Pictures, World, half_of};
use boltberry::{Align, Berries, Blend, Engine, Finger, Font, Kind, KindId, Look, Vec2, View, Writing, X, Y, Zone};
use boltberry_script::{Align as Side, KEYS, Press};

// Sizes in points, like a thumb needs them. A small window makes all of them smaller.
const STICK: f32 = 64.0;
const BUTTON: f32 = 34.0;
const EDGE: f32 = 24.0;
/// A finger can be a bit next to a button, or far outside of the stick.
const ROOM: f32 = 1.15;
const STICK_ROOM: f32 = 1.5;
/// So near to its middle, the stick is not used.
const DEAD: f32 = 0.15;
/// The stick counts as an arrow from here on, and stops doing so a bit later.
const ARROW: [f32; 2] = [0.45, 0.35];

/// Where the buttons are, counted in steps from the corner at the lower right.
const PLACES: [[f32; 2]; 6] = [[0.0, 0.25], [1.0, 0.0], [0.0, 1.35], [1.0, 1.1], [0.0, 2.45], [1.0, 2.2]];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    Stick,
    /// Place in [`KEYS`].
    Key(usize),
    /// A berry of the game: this kind and row, and its key.
    Berry(usize, usize, usize),
}

/// What fingers do in one frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touched {
    /// The player uses a touch screen.
    pub phone: bool,
    /// Places in [`KEYS`] that are down, and those that went down just now.
    pub down: Vec<usize>,
    pub pressed: Vec<usize>,
    /// Up is 1.
    pub stick: Vec2,
    /// Kind and row of every berry with a finger on it.
    pub held: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct Touch {
    /// Also shows it without a touch screen, to try it with the mouse.
    pub always: bool,
    now: Touched,
    /// The engine's tables for the shapes and for the letters.
    tables: Option<[KindId; 2]>,
}

fn key(name: &str) -> usize {
    KEYS.iter().position(|k| *k == name).expect("there is such a key")
}

/// The key that this stands for now. The player may have chosen another one.
fn key_of(world: &World, press: Press) -> usize {
    match press {
        Press::Key(key) => key,
        Press::Action(action) => world.key_of(action),
        Press::Stick | Press::Arrows => unreachable!("these are more than one key"),
    }
}

/// Round places in the corners of the window, with what they do.
fn round_ones(world: &World, window: Vec2, scale: f32) -> Vec<(Zone, Does, String)> {
    let parts = &world.program().game.phone;
    // All of it must fit next to each other.
    let one = scale.min(window.x / 360.0).min(window.y / 300.0);
    let zone = |middle: Vec2, radius: f32| Zone { middle, half: Vec2::splat(radius * one), round: true };
    let mut all = Vec::new();
    let mut count = 0;
    for part in parts {
        match part {
            Press::Stick => {
                let middle = Vec2::new(EDGE + STICK, -EDGE - STICK) * one + Vec2::new(0.0, window.y);
                all.push((zone(middle, STICK), Does::Stick, String::new()));
            }
            Press::Arrows => {
                for (i, (name, sign)) in [("left", "◀"), ("right", "▶")].into_iter().enumerate() {
                    let x = EDGE + BUTTON + i as f32 * BUTTON * 2.5;
                    let middle = Vec2::new(x, -EDGE - BUTTON) * one + Vec2::new(0.0, window.y);
                    all.push((zone(middle, BUTTON), Does::Key(key(name)), sign.into()));
                }
            }
            Press::Key(_) | Press::Action(_) => {
                let [x, y] = PLACES[count.min(PLACES.len() - 1)];
                count += 1;
                let step = BUTTON * 2.2;
                let middle = window - Vec2::new(EDGE + BUTTON + x * step, EDGE + BUTTON + y * step) * one;
                let key = key_of(world, *part);
                let name = match part {
                    Press::Action(i) => crate::bindings::big(&world.program().actions[*i].name),
                    _ => match KEYS[key] {
                        "left" => "◀".into(),
                        "right" => "▶".into(),
                        "up" => "▲".into(),
                        "down" => "▼".into(),
                        _ => crate::bindings::title(key),
                    },
                };
                all.push((zone(middle, BUTTON), Does::Key(key), name));
            }
        }
    }
    all
}

/// The berries that are buttons.
fn own_ones(world: &World, berries: &Berries, window: Vec2) -> Vec<(Zone, Does)> {
    let views = world.views(window);
    let mut all = Vec::new();
    for (i, (info, kind)) in world.program().kinds.iter().zip(world.kinds()).enumerate() {
        let Some(press) = info.press else { continue };
        if world.paused() && !info.always {
            continue;
        }
        let view = views[info.fixed as usize];
        let more = window.x / view.width;
        let drift = Vec2::from(info.drift(view.center.into()));
        let table = berries.table(*kind);
        let wide = info.columns.iter().position(|c| c.0 == "text wide");
        for row in (0..table.len()).filter(|row| !table.is_leaving(*row)) {
            let mut half = half_of(info, table, row);
            let mut to_middle = 0.0;
            if let (Some(align), Some(wide)) = (info.text, wide) {
                half = Vec2::new(table.column(wide)[row], half.y * 1.2);
                to_middle = match align {
                    Side::Left => half.x,
                    Side::Center => 0.0,
                    Side::Right => -half.x,
                };
            }
            let far = Vec2::new(table.column(X)[row] + to_middle, table.column(Y)[row]) + drift - view.center;
            let far = Vec2::from_angle(-view.angle.to_radians()).rotate(far) * more;
            let middle = window * 0.5 + far * Vec2::new(1.0, -1.0);
            let half = half * more;
            all.push((Zone { middle, half, round: false }, Does::Berry(i, row, key_of(world, press))));
        }
    }
    all
}

fn bigger(zone: &Zone, does: Does) -> Zone {
    let more = match does {
        Does::Stick => STICK_ROOM,
        Does::Key(_) => ROOM,
        Does::Berry(..) => 1.0,
    };
    Zone { half: zone.half * more, ..*zone }
}

/// What these fingers do, if `old` was the frame before.
fn look(zones: &[(Zone, Does)], fingers: &[Finger], old: &Touched, phone: bool) -> Touched {
    let mut new = Touched { phone, ..Touched::default() };
    for finger in fingers {
        let begins = zones.iter().find(|z| bigger(&z.0, z.1).has(finger.began));
        if let Some((zone, Does::Stick)) = begins {
            let way = (finger.at - zone.middle) / zone.half * Vec2::new(1.0, -1.0);
            let way = way.clamp_length_max(1.0);
            if way.length() > DEAD {
                new.stick = way;
            }
            continue;
        }
        // A thumb can slide from one button to the next one.
        for (zone, does) in zones {
            match does {
                _ if !bigger(zone, *does).has(finger.at) => {}
                Does::Stick => {}
                Does::Key(key) => new.down.push(*key),
                Does::Berry(kind, row, key) => {
                    new.down.push(*key);
                    new.held.push((*kind, *row));
                }
            }
        }
    }
    let far = [-new.stick.x, new.stick.x, new.stick.y, -new.stick.y];
    for (name, far) in ["left", "right", "up", "down"].into_iter().zip(far) {
        let key = key(name);
        if far > ARROW[old.down.contains(&key) as usize] {
            new.down.push(key);
        }
    }
    new.down.sort();
    new.down.dedup();
    new.pressed = new.down.iter().filter(|k| !old.down.contains(k)).copied().collect();
    new
}

impl Touch {
    /// After the engine's tables were made again.
    pub fn forget(&mut self) {
        self.tables = None;
    }

    /// After a game was started.
    pub fn begin(&mut self) {
        self.now = Touched::default();
        self.tables = None;
    }

    fn shown(&self, engine: &Engine, world: &World) -> bool {
        (self.always || engine.touches()) && !world.paused() && !world.is_talking() && !world.is_typing(&engine.berries)
    }

    fn zones(&self, engine: &Engine, world: &World) -> Vec<(Zone, Does)> {
        let window = engine.size().max(Vec2::ONE);
        let mut all = Vec::new();
        if self.shown(engine, world) {
            all.extend(round_ones(world, window, engine.scale()).into_iter().map(|z| (z.0, z.1)));
        }
        if !world.is_talking() {
            all.extend(own_ones(world, &engine.berries, window));
        }
        all
    }

    /// What the fingers do right now.
    pub fn look(&mut self, engine: &Engine, world: &World) -> Touched {
        let zones = self.zones(engine, world);
        self.now = look(&zones, engine.fingers(), &self.now, self.always || engine.touches());
        self.now.clone()
    }

    /// Takes it away, because the game stands still.
    pub fn hide(&mut self, engine: &mut Engine) {
        if let Some(tables) = self.tables {
            tables.iter().for_each(|t| engine.berries.table_mut(*t).clear());
        }
    }

    /// Draws it over the game, and says where fingers belong to it. Call it after each frame.
    pub fn draw(&mut self, engine: &mut Engine, world: &World, pictures: &Pictures, view: View) {
        self.hide(engine);
        engine.zones = self.zones(engine, world).iter().map(|z| bigger(&z.0, z.1)).collect();
        if world.program().game.phone.is_empty() || !self.shown(engine, world) {
            return;
        }
        let tables = *self.tables.get_or_insert_with(|| {
            [(pictures.disc, 990.0), (pictures.letters, 991.0)].map(|(texture, layer)| {
                engine.berries.add_kind(Kind {
                    texture,
                    blend: Blend::Soft,
                    layer,
                    look: Look::new(Vec2::ONE),
                    reach: 0.0,
                    fields: Vec::new(),
                    half: None,
                    visible: true,
                    fixed: true,
                })
            })
        });
        // The screen effects do not change it, so it is there in a dark cave too.
        engine.eye.over.extend(tables);
        let window = engine.size().max(Vec2::ONE);
        let one = view.width / window.x;
        for (zone, does, name) in round_ones(world, window, engine.scale()) {
            let place = (zone.middle - window * 0.5) * Vec2::new(one, -one);
            let size = zone.half.x * 2.0 * one;
            let down = matches!(does, Does::Key(k) if self.now.down.contains(&k));
            let mut brush = Brush { table: engine.berries.table_mut(tables[0]), place, angle: 0.0 };
            let mut disc = |at: Vec2, size: f32, color: [u8; 4]| brush.round(at, Vec2::splat(size), f32::MAX, color);
            // Dark around it, so it can also be seen on snow.
            disc(Vec2::ZERO, size + size * 0.04, [0, 0, 0, 70]);
            disc(Vec2::ZERO, size, [255, 255, 255, if down { 130 } else { 48 }]);
            if does == Does::Stick {
                let knob = size * 0.45;
                disc(self.now.stick * (size - knob) * 0.5, knob, [255, 255, 255, 150]);
                continue;
            }
            let mut high = size * 0.34;
            let wide = engine.letters.seen_width(view, &name, high, Font::Bold);
            // Long names get smaller letters.
            high *= (size * 0.82 / wide.max(0.001)).min(1.0);
            let writing = Writing { text: &name, place, angle: 0.0, size: high, color: [255, 255, 255, 230], align: Align::Center, font: Font::Bold, room: false };
            engine.letters.write(engine.berries.table_mut(tables[1]), view, writing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boltberry_script::Program;

    fn finger(id: u64, began: Vec2, at: Vec2) -> Finger {
        Finger { id, began, at, up: false }
    }

    fn world(script: &str) -> (World, Berries) {
        let mut berries = Berries::default();
        let program = Program::new(&[script]).unwrap_or_else(|e| panic!("{e:?}"));
        let world = World::new(program, &mut berries, &Default::default(), 1);
        (world, berries)
    }

    #[test]
    fn stick_and_buttons_work_at_the_same_time() {
        let (world, _) = world("game\n  keys jump w padA\n  phone stick jump x\n");
        let window = Vec2::new(800.0, 400.0);
        let zones: Vec<_> = round_ones(&world, window, 1.0).into_iter().map(|z| (z.0, z.1)).collect();
        assert_eq!(zones.len(), 3);
        for (zone, _) in &zones {
            let [low, high] = [zone.middle - zone.half, zone.middle + zone.half];
            assert!(low.min_element() >= 0.0 && high.cmple(window).all(), "{zone:?}");
        }
        let (stick, jump) = (zones[0].0.middle, zones[1].0.middle);
        let fingers = [finger(1, stick, stick + Vec2::new(900.0, 0.0)), finger(2, jump, jump)];
        let first = look(&zones, &fingers, &Touched::default(), true);
        assert_eq!(first.stick, Vec2::X);
        assert_eq!(first.down, [key("right"), key("w")]);
        assert_eq!(first.pressed, first.down);
        // Held down is not pressed again. And a thumb slides to the next button.
        let fingers = [finger(1, stick, stick), finger(2, jump, zones[2].0.middle)];
        let second = look(&zones, &fingers, &first, true);
        assert_eq!((second.stick, &second.down[..], &second.pressed[..]), (Vec2::ZERO, &[key("x")][..], &[key("x")][..]));
        assert!(look(&zones, &fingers, &second, true).pressed.is_empty());
    }

    #[test]
    fn everything_fits_on_a_small_phone() {
        let worlds = ["stick", "arrows"].map(|side| world(&format!("game\n  phone {side} a b c d e f\n")).0);
        let windows = [Vec2::new(320.0, 568.0), Vec2::new(568.0, 320.0), Vec2::new(1170.0, 2532.0)];
        for (world, window) in worlds.iter().flat_map(|w| windows.map(|size| (w, size))) {
            let zones = round_ones(world, window, if window.x > 1000.0 { 3.0 } else { 1.0 });
            for (i, (a, ..)) in zones.iter().enumerate() {
                assert!((a.middle - a.half).min_element() >= 0.0 && (a.middle + a.half).cmple(window).all(), "{window} {a:?}");
                for (b, ..) in &zones[i + 1..] {
                    assert!((a.middle - b.middle).length() >= a.half.x + b.half.x, "{window} {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_berry_can_be_a_button() {
        let script = "game\n  jumps = 0\n  start\n    make Up at 100, 50\n  every frame\n    if pressed space\n      jumps += 1\n\
            berry Up\n  picture square\n  size 40 20\n  fixed\n  press space\n  down = 0\n  every frame\n    down = held\n";
        let (mut world, mut berries) = world(script);
        world.point(Vec2::new(960.0, 640.0), Vec2::ZERO, 0.0);
        world.step(&mut berries, 0.1);
        berries.tidy();
        let zones = own_ones(&world, &berries, Vec2::new(960.0, 640.0));
        assert_eq!((zones[0].0.middle, zones[0].0.half), (Vec2::new(580.0, 270.0), Vec2::new(20.0, 10.0)));
        let on = Vec2::new(595.0, 275.0);
        let now = look(&zones, &[finger(1, on, on)], &Touched::default(), false);
        assert_eq!((&now.down[..], &now.held[..]), (&[key("space")][..], &[(0, 0)][..]));
        world.use_fingers(&mut berries, &now);
        let info = &world.program().kinds[0];
        let held = info.columns.iter().position(|c| c.0 == "held").unwrap();
        assert_eq!(berries.table(world.kinds()[0]).column(held), [1.0]);
        world.use_fingers(&mut berries, &Touched::default());
        assert_eq!(berries.table(world.kinds()[0]).column(held), [0.0]);
    }

    #[test]
    fn a_script_knows_that_it_is_on_a_phone() {
        let (mut world, mut berries) = world("game\n  on = 0\n  start\n    on = phone + 1\n");
        world.use_fingers(&mut berries, &Touched { phone: true, ..Touched::default() });
        world.step(&mut berries, 0.1);
        assert_eq!(world.ctx.host.shared[world.program().find("on").unwrap()], 2.0);
    }

    #[test]
    fn mistakes_are_explained() {
        for (line, words) in [
            ("phone jumpp", "I do not know the key \"jumpp\""),
            ("phone stick arrows", "only room for one"),
            ("phone mouse", "already is the mouse"),
            ("phone a a", "two times"),
            ("phone a b c d e f g", "room for 6"),
            ("held = 1\nberry A\n  press x\n  held = 2", "held"),
            ("phone 5 5", "Write what is on the screen"),
        ] {
            let error = Program::new(&[&format!("game\n  keys jump w\n  {line}\n")]).err().unwrap();
            assert!(error.message.contains(words), "{line}: {}", error.message);
        }
    }
}
