//! What people see of their game with F3: how fast it is, and all its values while it runs.
//! F6 holds the game, and F7 lets it go on by one picture.

use boltberry::{Align, Blend, Engine, Font, Key, Kind, KindId, Look, Vec2, View, Writing, X, Y};

use crate::costs::{Cost, Costs};
use crate::world::{Pictures, World, half_of};

const WHITE: [u8; 4] = [222, 222, 222, 255];
const DIM: [u8; 4] = [150, 150, 150, 255];
const LEMON: [u8; 4] = [198, 240, 60, 255];
/// The most lines with values.
const MOST: usize = 28;
/// So many of the slowest parts are shown.
const SLOWEST: usize = 7;
/// Seconds between two new numbers for the speed. Faster is hard to read.
const EVERY: f32 = 0.4;
const SIZE: f32 = 13.0;

#[derive(Default)]
pub struct Monitor {
    pub shown: bool,
    pub held: bool,
    /// Somebody else shows that the game is held.
    pub quiet: bool,
    /// The engine's tables for the box and for the letters.
    tables: Option<[KindId; 2]>,
    /// Times of all pictures since the last new numbers: count, total, script, drawing, slowest.
    sums: [f32; 5],
    speed: [String; 2],
    /// What took the most time, slowest first.
    costs: Vec<Cost>,
}

fn number(n: f32) -> String {
    let n = (n as f64 * 100.0).round() / 100.0 + 0.0;
    format!("{n}")
}

/// The names and values of the berry under the mouse.
fn under(world: &World, engine: &Engine, views: [View; 2]) -> Option<(String, Vec<(String, String)>)> {
    let window = engine.size().max(Vec2::ONE);
    for (info, kind) in world.program().kinds.iter().zip(world.kinds()).rev() {
        let view = views[info.fixed as usize];
        let way = (engine.mouse() - window * 0.5) * Vec2::new(1.0, -1.0) * view.width / window.x;
        let mouse = view.center + Vec2::from_angle(view.angle.to_radians()).rotate(way) - Vec2::from(info.drift(view.center.into()));
        let table = engine.berries.table(*kind);
        let (xs, ys) = (table.column(X), table.column(Y));
        let hit = (0..table.len()).rev().find(|&i| (Vec2::new(xs[i], ys[i]) - mouse).abs().cmple(half_of(info, table, i)).all());
        if let Some(row) = hit {
            let own = |(i, c): (usize, &(String, f32))| (!c.0.contains(' ')).then(|| {
                let value = table.column(i)[row];
                (c.0.clone(), if info.is_text(i) { world.ctx.host.words(value).to_string() } else { number(value) })
            });
            return Some((info.name.clone(), info.columns.iter().enumerate().filter_map(own).collect()));
        }
    }
    None
}

impl Monitor {
    /// After the engine's tables were made again.
    pub fn forget(&mut self) {
        self.tables = None;
    }

    /// How long the game goes on now. 0 while it is held.
    pub fn time(&mut self, engine: &Engine, dt: f32) -> f32 {
        if engine.key_pressed(Key::F3) {
            self.shown = !self.shown;
        }
        if engine.key_pressed(Key::F6) {
            self.held = !self.held;
        }
        if engine.key_pressed(Key::F7) {
            self.held = true;
            return 1.0 / 60.0;
        }
        if self.held { 0.0 } else { dt }
    }

    fn measure(&mut self, engine: &Engine, world: &World) {
        let mut costs = world.costs.borrow_mut();
        let costs = costs.get_or_insert_with(|| Costs::new(world.program()));
        let t = engine.times();
        let new = [1.0, t.total, t.update, t.draw];
        self.sums.iter_mut().zip(new).for_each(|(sum, new)| *sum += new);
        self.sums[4] = self.sums[4].max(t.total);
        let [count, total, script, draw, slowest] = self.sums;
        if total >= EVERY {
            let ms = |sum: f32| sum / count * 1000.0;
            self.speed = [
                format!("{:.0} pictures each second, slowest {:.1} ms", count / total, slowest * 1000.0),
                format!("game {:.2} ms   drawing {:.2} ms", ms(script), ms(draw)),
            ];
            self.sums = [0.0; 5];
            self.costs = costs.take(world.program(), SLOWEST);
        }
    }

    pub fn draw(&mut self, engine: &mut Engine, world: &World, pictures: &Pictures, views: [View; 2]) {
        if self.shown {
            self.measure(engine, world);
        } else {
            world.costs.replace(None);
        }
        let held = self.held && !self.quiet;
        if !self.shown && !held {
            if let Some(tables) = self.tables {
                tables.iter().for_each(|t| engine.berries.table_mut(*t).clear());
            }
            return;
        }
        let [boxes, letters] = *self.tables.get_or_insert_with(|| {
            [(pictures.square, 998.0), (pictures.letters, 999.0)].map(|(texture, layer)| {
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
        let mut lines: Vec<(String, [u8; 4])> = Vec::new();
        if held {
            lines.push(("Held.  F7: next picture   F6: go on".into(), LEMON));
        }
        if self.shown {
            lines.extend(self.speed.iter().map(|s| (s.clone(), WHITE)));
            if !self.costs.is_empty() {
                lines.push(("What takes the time".into(), LEMON));
                lines.extend(self.costs.iter().map(|c| (c.line(), DIM)));
            }
            let program = world.program();
            let counts = program.kinds.iter().zip(world.kinds());
            let counts: Vec<_> = counts.map(|(k, id)| (&k.name, engine.berries.table(*id).staying())).collect();
            lines.push((format!("{} berries", counts.iter().map(|c| c.1).sum::<usize>()), WHITE));
            let mut values = vec![("Berries".to_string(), counts.into_iter().map(|(n, c)| (n.clone(), c.to_string())).collect::<Vec<_>>())];
            let shared = program.shared.iter().zip(&world.ctx.host.shared).enumerate().filter(|(_, (s, _))| !s.0.contains(' '));
            let show = |i: usize, v: f32| if program.shared_texts.contains(&i) { world.ctx.host.words(v).to_string() } else { number(v) };
            let lists = program.lists.iter().zip(&world.ctx.host.lists).map(|(info, list)| {
                let show = |v: &f32| if info.texts { world.ctx.host.words(*v).to_string() } else { number(*v) };
                let some: Vec<String> = list.iter().take(8).map(show).collect();
                let more = if list.len() > some.len() { format!(" and {} more", list.len() - some.len()) } else { String::new() };
                (info.name.clone(), if list.is_empty() { "empty".into() } else { some.join(", ") + &more })
            });
            values.push(("Game".into(), shared.map(|(i, (s, v))| (s.0.clone(), show(i, *v))).chain(lists).collect()));
            values.extend(under(world, engine, views));
            for (name, values) in values.into_iter().filter(|v| !v.1.is_empty()) {
                lines.push((name, LEMON));
                let more = values.len().saturating_sub(MOST);
                lines.extend(values.into_iter().take(MOST).map(|(n, v)| (format!("{n}  {v}"), DIM)));
                if more > 0 {
                    lines.push((format!("and {more} more"), DIM));
                }
            }
        }
        // Some texts of a game are drawn over everything. This is in front of them too.
        for table in [boxes, letters] {
            if !engine.eye.over.contains(&table) {
                engine.eye.over.push(table);
            }
        }
        // Everything is as big as in the editor, whatever size the game has.
        let window = engine.size().max(Vec2::ONE);
        let one = views[1].width / window.x * engine.scale();
        let corner = Vec2::new(-window.x, window.y) * 0.5 * views[1].width / window.x + Vec2::new(8.0, -8.0) * one;
        let high = SIZE * 1.35;
        let table = engine.berries.table_mut(letters);
        table.clear();
        let mut wide: f32 = 0.0;
        for (i, (text, color)) in lines.iter().enumerate() {
            let place = corner + Vec2::new(8.0, -(6.0 + high * (i as f32 + 0.5))) * one;
            let writing =
                Writing { text, place, angle: 0.0, size: SIZE * one, color: *color, align: Align::Left, font: Font::Plain, room: false };
            wide = wide.max(engine.letters.write(table, views[1], writing));
        }
        let size = Vec2::new(wide + 16.0 * one, (high * lines.len() as f32 + 12.0) * one);
        let table = engine.berries.table_mut(boxes);
        table.clear();
        table.add_values(&[corner.x + size.x * 0.5, corner.y - size.y * 0.5, 998.0, 0.0]);
        table.set_color([24, 24, 24, 225]);
        table.looks_mut()[0].size = size;
    }
}
