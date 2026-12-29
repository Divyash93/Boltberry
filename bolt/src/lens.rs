//! More cameras: berries that show what a camera of their own sees.

use super::{Chased, World, go_after, half_of};
use boltberry::{ANGLE, Berries, Camera, Inset, KindId, TextureId, Vec2, View, X, Y};

/// One berry with a camera, as it is in this picture.
#[derive(Clone, Copy, Debug)]
pub struct Glass {
    pub kind: usize,
    /// Its place, half of its size, and how it is turned.
    middle: Vec2,
    half: Vec2,
    angle: f32,
    fixed: bool,
    layer: f32,
    /// What its camera looks at, how close, and how it is turned.
    eye: Vec2,
    zoom: f32,
    turn: f32,
}

/// Which of the cameras side by side is meant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Half {
    First,
    Screen(Vec2),
    World(Vec2),
}

/// Cuts off the corners.
pub const ROUND: &str = "fn pixel(in: Pixel) -> vec4<f32> {
    let size = in.own.yz;
    let round = min(in.own.x, min(size.x, size.y) * 0.5);
    let out = abs(in.uv - 0.5) * size - size * 0.5 + round;
    let far = length(max(out, vec2<f32>(0.0))) + min(max(out.x, out.y), 0.0) - round;
    let c = picture(in.uv) * in.color;
    return vec4<f32>(c.rgb, c.a * clamp(0.5 - far / max(fwidth(far), 0.0001), 0.0, 1.0));
}";

impl Glass {
    fn turned(&self, way: Vec2) -> Vec2 {
        if self.turn == 0.0 { way } else { Vec2::from_angle(self.turn.to_radians()).rotate(way) }
    }

    /// What its camera sees, for a picture with so many pixels.
    fn view(&self, window: Vec2) -> View {
        View { center: self.eye, width: self.half.x * 2.0 / self.zoom, window, angle: self.turn }
    }
}

impl World {
    /// Moves the cameras of all berries that have one. Call it after everything has moved. Without `fill`, those
    /// that fill a part of the window stay small, as the editor shows them.
    pub fn look_through(&mut self, berries: &mut Berries, dt: f32, fill: bool) {
        self.glasses.clear();
        let again = std::mem::take(&mut self.jump_all);
        let program = self.program.clone();
        for (i, info) in program.kinds.iter().enumerate() {
            let (Some(lens), Some(first)) = (&info.lens, info.lens_values()) else { continue };
            let id = self.kinds[i];
            if let Some([left, top, right, bottom]) = lens.fills.filter(|_| fill) {
                let middle = (Vec2::new(left + right, 2.0 - top - bottom) * 0.5 - 0.5) * self.window;
                let size = Vec2::new(right - left, bottom - top) * self.window;
                let table = berries.table_mut(id);
                for (column, to) in [(X, middle.x), (Y, middle.y)] {
                    if table.column(column).iter().any(|c| *c != to) {
                        table.column_mut(column).fill(to);
                    }
                }
                if table.looks().iter().any(|l| l.size != size) {
                    table.looks_mut().iter_mut().for_each(|l| l.size = size);
                }
            }
            let table = berries.table(id);
            // All berries of one kind show the same picture.
            let Some(row) = (0..table.len()).find(|row| !table.is_leaving(*row)) else { continue };
            let half = lens.fills.map_or_else(|| half_of(info, table, row), |[l, t, r, b]| Vec2::new(r - l, b - t) * self.window * 0.5);
            let mut value: [f32; 13] = std::array::from_fn(|c| table.column(first + c)[row]);
            let good = |v: f32, usual: f32| if v.is_finite() { v } else { usual };
            let mut eye = Vec2::new(good(value[0], 0.0), good(value[1], 0.0));
            let mut chased = Chased { fit: value[4], lead: Vec2::new(value[5], value[6]), last: Vec2::new(value[7], value[8]) };
            let window = (half * 2.0).max(Vec2::ONE);
            let turn = good(value[3], 0.0);
            if let Some([low, high]) = self.corners_of(berries, &lens.follows, lens.follow.fit.is_some()) {
                go_after(&lens.follow, window, &mut eye, &mut chased, [low, high], again || value[9] == 0.0, dt);
                value[9] = 1.0;
            }
            let mut zoom = good(value[2], 1.0).clamp(0.001, 100.0) * chased.fit;
            if let Some(world) = program.game.world.map(Vec2::from) {
                if lens.whole {
                    zoom *= (window / world.max(Vec2::ONE)).min_element();
                }
                let shown = reach(window / zoom * 0.5, turn);
                let room = (world * 0.5 - shown).max(Vec2::ZERO);
                eye = eye.clamp(-room, room);
            }
            let zoom = zoom.max(0.0001);
            value = [
                eye.x, eye.y, value[2], value[3], chased.fit, chased.lead.x, chased.lead.y, chased.last.x, chased.last.y, value[9],
                info.round.unwrap_or(0.0), window.x, window.y,
            ];
            let table = berries.table_mut(id);
            for (c, value) in value.into_iter().enumerate() {
                table.column_mut(first + c)[row] = value;
            }
            let table = berries.table(id);
            self.glasses.push(Glass {
                kind: i,
                middle: Vec2::new(table.column(X)[row], table.column(Y)[row]),
                half,
                angle: table.column(ANGLE)[row],
                fixed: info.fixed,
                layer: info.layer,
                eye,
                zoom,
                turn,
            });
        }
    }

    /// The camera berry in front at this place of the screen, and which place of the world it shows there.
    pub(super) fn seen_through(&self, screen: Vec2) -> Option<Vec2> {
        let there = |g: &&Glass| g.fixed && g.angle == 0.0 && (screen - g.middle).abs().cmple(g.half).all();
        let glass = self.glasses.iter().filter(there).reduce(|a, b| if b.layer >= a.layer { b } else { a })?;
        Some(glass.eye + glass.turned((screen - glass.middle) / glass.zoom))
    }

    /// In a game for two on one screen: how the camera at this place of the screen shows the world, or the one that
    /// shows this place of the world, or else the first one. Its middle on the screen, what it looks at, how close,
    /// and how it is turned.
    pub fn half_at(&self, from: Half) -> Option<(Vec2, Vec2, f32, f32)> {
        if !self.is_covered() {
            return None;
        }
        let mut all = self.glasses.iter().filter(|g| g.fixed && g.angle == 0.0);
        let first = all.clone().next();
        let shows = |g: &&Glass| match from {
            Half::First => false,
            Half::Screen(at) => (at - g.middle).abs().cmple(g.half).all(),
            Half::World(at) => (Vec2::from_angle(-g.turn.to_radians()).rotate(at - g.eye) * g.zoom).abs().cmple(g.half).all(),
        };
        let glass = all.rfind(shows).or(first)?;
        Some((glass.middle, glass.eye, glass.zoom, glass.turn))
    }

    /// Where all other cameras are, and how far they see.
    pub fn far_eyes(&self) -> Vec<(Vec2, f32)> {
        self.glasses.iter().map(|g| (g.eye, g.half.length() / g.zoom)).collect()
    }

    /// The places around which an endless world must be there. A small map does not make all of it.
    pub(super) fn near_eyes(&self) -> Vec<(Vec2, Vec2)> {
        let own = [(self.eye, self.half())].into_iter().filter(|_| !self.is_covered());
        let most = self.window * 0.75;
        own.chain(self.glasses.iter().map(|g| (g.eye, reach(g.half / g.zoom, g.turn).min(most)))).collect()
    }

    /// True if cameras on the screen leave nothing of the picture behind them, like in a game for two on one screen.
    pub fn is_covered(&self) -> bool {
        let all: Vec<[Vec2; 2]> = self.glasses.iter().filter(|g| {
            let info = &self.program.kinds[g.kind];
            g.fixed && g.angle == 0.0 && info.round.unwrap_or(0.0) == 0.0 && info.color[3] == 255 && info.tint().is_none() && info.stretch().is_none()
        }).map(|g| [g.middle - g.half, g.middle + g.half]).collect();
        covers(&all, self.window * 0.5 - 0.5)
    }

    /// What every other camera must draw. `picture` gives the picture of each, and with `shake` they shake too.
    pub fn insets(&self, window: Vec2, shake: Vec2, picture: impl Fn(usize) -> Option<TextureId>) -> Vec<Inset> {
        let shake = if self.is_covered() { shake } else { Vec2::ZERO };
        let one = |g: &Glass| {
            let lens = self.program.kinds[g.kind].lens.as_ref()?;
            // As many pixels as it has on the screen.
            let unit = window.x / self.window.x * if g.fixed { 1.0 } else { self.zoom };
            let size = (g.half * 2.0 * unit).min(window * 1.5).round().max(Vec2::ONE);
            let view = g.view(size);
            let shown = g.half * 2.0 / g.zoom;
            let hides = |k: &usize| {
                let info = &self.program.kinds[*k];
                lens.hides.contains(k) || !lens.shows.is_empty() && !lens.shows.contains(k) || !info.seen_by.is_empty() && !info.seen_by.contains(&g.kind)
            };
            Some(Inset {
                picture: picture(lens.place)?,
                size: [size.x as u32, size.y as u32],
                camera: Camera::turned(view.center + shake, shown, view.angle),
                hidden: (0..self.kinds.len()).filter(hides).flat_map(|k| self.tables_of(k)).collect(),
            })
        };
        self.glasses.iter().filter_map(one).collect()
    }

    /// The tables that the camera of the game does not show.
    pub fn unseen(&self) -> Vec<KindId> {
        if self.program.kinds.iter().all(|k| k.lens.is_none()) {
            return Vec::new();
        }
        let covered = self.is_covered();
        let hides = |k: &usize| !self.program.kinds[*k].seen_by.is_empty() || covered && !self.program.kinds[*k].fixed;
        (0..self.kinds.len()).filter(hides).flat_map(|k| self.tables_of(k)).collect()
    }

    /// What is seen by the ear: the cameras that show the world to the players.
    pub fn ears(&self, window: Vec2) -> Vec<View> {
        if !self.is_covered() {
            return vec![self.views(window)[0]];
        }
        self.glasses.iter().filter(|g| g.fixed).map(|g| g.view(g.half * 2.0)).collect()
    }

    fn tables_of(&self, kind: usize) -> impl Iterator<Item = KindId> {
        [Some(self.kinds[kind]), self.letters[kind], self.shapes[kind]].into_iter().flatten()
    }
}

/// How far a turned picture reaches to each side.
fn reach(half: Vec2, turn: f32) -> Vec2 {
    if turn == 0.0 {
        return half;
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    Vec2::new(half.x * cos.abs() + half.y * sin.abs(), half.x * sin.abs() + half.y * cos.abs())
}

/// Do these boxes leave nothing free between -half and half?
fn covers(all: &[[Vec2; 2]], half: Vec2) -> bool {
    if all.is_empty() {
        return false;
    }
    // Between two edges it is the same everywhere, so one place of each part is enough.
    let edges = |i: usize| {
        let mut edges: Vec<f32> = all.iter().flat_map(|b| [b[0][i], b[1][i]]).filter(|e| e.abs() < half[i]).chain([-half[i], half[i]]).collect();
        edges.sort_by(f32::total_cmp);
        edges
    };
    let (across, up) = (edges(0), edges(1));
    // Less than half a pixel is no gap.
    let parts = |e: &[f32]| e.windows(2).filter(|w| w[1] - w[0] > 0.25).map(|w| (w[0] + w[1]) * 0.5).collect::<Vec<_>>();
    let up = parts(&up);
    parts(&across).into_iter().all(|x| up.iter().all(|y| all.iter().any(|b| Vec2::new(x, *y).cmpge(b[0]).all() && Vec2::new(x, *y).cmple(b[1]).all())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_is_found() {
        let half = Vec2::new(480.0, 320.0);
        let part = |l: f32, b: f32, r: f32, t: f32| [Vec2::new(l, b), Vec2::new(r, t)];
        let (left, right) = (part(-480.0, -320.0, 0.0, 320.0), part(0.0, -320.0, 480.0, 320.0));
        assert!(covers(&[left, right], half) && !covers(&[left], half) && !covers(&[], half));
        assert!(!covers(&[left, part(10.0, -320.0, 480.0, 320.0)], half));
        let corners = [part(-480.0, -320.0, 0.0, 0.0), part(0.0, 0.0, 480.0, 320.0), part(-480.0, 0.0, 0.0, 320.0)];
        assert!(!covers(&corners, half));
        assert!(covers(&[corners[0], corners[1], corners[2], part(0.0, -320.0, 480.0, 0.0)], half));
        assert!(boltberry::shaders::check(ROUND).is_ok());
    }
}
