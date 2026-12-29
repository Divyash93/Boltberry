//! The small row of tools over the scene, and moving, turning and sizing berries with handles.

use super::panel::transform::MOST_SHEAR;
use super::scene::Area;
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tool {
    #[default]
    Choose,
    Move,
    Turn,
    Size,
    Slant,
}

const TOOLS: [(Tool, Sign, Does, &str); 5] = [
    (Tool::Choose, Sign::Pointer, Does::Choose, "Choose (Q): click a berry or drag a box. Berries can be dragged too"),
    (Tool::Move, Sign::Move, Does::Move, "Move (W): drag the red arrow to move sideways, the green one to move up and down"),
    (Tool::Turn, Sign::Turn, Does::Turn, "Turn (E): drag the ring. Shift turns in steps of 15 degrees. Drag the dot in the middle to turn around another point"),
    (Tool::Size, Sign::Size, Does::Size, "Scale (R): drag a corner for both sides, red for wider, green for higher. Shift goes in steps"),
    (Tool::Slant, Sign::Slant, Does::Slant, "Shear (Y): drag the red arrows over or under it, so it leans. Shift goes in steps of 15 degrees"),
];

/// How long the arrows are, and from how far away the mouse finds a handle. In points.
const ARROW: f32 = 66.0;
const NEAR: f32 = 10.0;
/// How thick the lines of the handles are, and how far the arrows for shear stand away from the berry.
const THICK: f32 = 3.5;
const AWAY: f32 = 20.0;
/// The colour of turning. Sideways is red and up is green, like the axes.
const AROUND: Color = [64, 156, 255, 255];
/// Brighter than the axes, so that they stand out on every picture.
const RED: Color = [255, 64, 76, 255];
const GREEN: Color = [54, 220, 92, 255];
/// Around every handle: first white, then dark. So it stands out on every colour.
const EDGE: Color = [12, 13, 15, 255];
const RIM: Color = [255, 255, 255, 255];
const CORNERS: [Vec2; 4] = [Vec2::new(-1.0, -1.0), Vec2::new(1.0, -1.0), Vec2::new(1.0, 1.0), Vec2::new(-1.0, 1.0)];

/// A handle that the mouse holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Grip {
    /// The middle of the ring, where the mouse was as an angle, and the first angles of all chosen.
    Turn { middle: Vec2, from: f32, angles: Vec<(usize, f32)> },
    /// The berry as it was, where it was taken, which sides change, and how big all chosen were.
    Size { area: Area, from: Vec2, way: Vec2, all: Vec<(usize, [f32; 4])> },
    /// The same for leaning.
    Slant { area: Area, from: Vec2, all: Vec<(usize, [f32; 4])> },
    /// The point that this berry turns around, how it was, and how far the mouse is away from it.
    Pivot { berry: usize, was: Vec2, off: Vec2 },
}

/// What the mouse is over.
#[derive(Clone, Copy, PartialEq)]
enum Handle {
    /// Only along this way.
    Arrow(Vec2),
    Ring,
    /// Makes it wider, higher, or both.
    Side(Vec2),
    /// The edge at the top, or -1 at the bottom.
    Edge(f32),
    /// The point that it turns around.
    Pivot,
}

/// The mouse for a handle that goes this way in the window.
fn pointer_of(way: Vec2) -> Pointer {
    match (way.to_angle().to_degrees().rem_euclid(180.0) / 45.0).round() as i32 {
        1 => Pointer::NwseResize,
        2 => Pointer::NsResize,
        3 => Pointer::NeswResize,
        _ => Pointer::EwResize,
    }
}

/// How the scale changes when a handle is dragged from one place to another, both seen from the
/// middle. `way` is 0 for a side that stays.
fn scaled(from: Vec2, to: Vec2, way: Vec2) -> Vec2 {
    let safe = |n: f32| if n.abs() < 0.01 { 0.01f32.copysign(n) } else { n };
    if way == Vec2::ONE {
        // Both sides together, as far as the mouse went away from the middle.
        return Vec2::splat((from.dot(to) / from.length_squared().max(1e-6)).max(0.01));
    }
    Vec2::new(if way.x != 0.0 { safe(to.x / safe(from.x)) } else { 1.0 }, if way.y != 0.0 { safe(to.y / safe(from.y)) } else { 1.0 })
}

/// Rounded, but never to nothing.
fn tidy_scale(n: f32, steps: bool) -> f32 {
    let step = if steps { 0.25 } else { 0.01 };
    let new = (n / step).round() * step;
    if new == 0.0 { step.copysign(n) } else { new }
}

/// An angle from 0 to 360 that is easy to read.
fn tidy_angle(angle: f32, steps: bool) -> f32 {
    let step = if steps { 15.0 } else { 1.0 };
    ((angle / step).round() * step).rem_euclid(360.0)
}

impl Editor {
    /// The tools, at the top left of the scene.
    pub(super) fn tool_row(&mut self) {
        const WIDE: f32 = 21.0;
        const HIGH: f32 = 19.0;
        if self.broken.is_some() {
            return;
        }
        let at = self.work_area().at + 7.0;
        let snap = if self.snap() > 0.0 { WIDE + 16.0 } else { WIDE };
        let bed = Rect::new(at.x, at.y, WIDE * 7.0 + snap + 18.0, HIGH + 4.0);
        self.ui.framed(bed, PANEL, LINE);
        let mut x = at.x + 2.0;
        let mut next = |wide: f32| {
            x += wide;
            Rect::new(x - wide, at.y + 2.0, wide, HIGH)
        };
        for (tool, sign, _, help) in TOOLS {
            let r = next(WIDE);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            let on = self.tool == tool && !self.painter.on;
            if self.ui.sign_button(r, Some(sign), "", if on { Style::On } else { Style::Ghost }) {
                self.later(move |e, _| e.choose_tool_of_scene(tool));
            }
        }
        let line = next(7.0);
        self.ui.rect(Rect::new(line.middle().x, line.at.y + 3.0, 1.0, HIGH - 6.0), LIT);
        let r = next(WIDE);
        if self.ui.over(r) {
            self.hint = "Tiles (T): paint a level out of tiles".into();
        }
        let on = self.painter.on;
        if self.ui.sign_button(r, Some(Sign::Tiles), "", if on { Style::On } else { Style::Ghost }) {
            self.later(move |e, _| e.show_painter(!on));
        }
        let line = next(7.0);
        self.ui.rect(Rect::new(line.middle().x, line.at.y + 3.0, 1.0, HIGH - 6.0), LIT);
        let r = next(WIDE);
        let lines = self.desk.lines;
        if self.ui.over(r) {
            self.hint = if lines { "Hide the grid (G). The two axes stay" } else { "Show the grid (G)" }.into();
        }
        if self.ui.sign_button(r, Some(Sign::Grid), "", if lines { Style::On } else { Style::Ghost }) {
            self.toggle_grid();
        }
        let r = next(snap);
        if self.ui.over(r) {
            self.hint = "Line up (Shift+G): off, or in steps of 10, 20 or 50".into();
        }
        let name = if self.snap() > 0.0 { self.snap().to_string() } else { String::new() };
        if self.ui.sign_button(r, Some(Sign::Magnet), &name, if self.snap() > 0.0 { Style::On } else { Style::Ghost }) {
            self.next_snap();
        }
        // Nothing of the scene is pressed through it.
        self.ui.take_pressed(bed);
        self.zoom_row(Vec2::new(bed.end().x + 6.0, bed.at.y));
    }

    pub(super) fn choose_tool_of_scene(&mut self, tool: Tool) {
        self.tool = tool;
        self.brush = None;
        if self.painter.on {
            self.show_painter(false);
        }
    }

    /// Shows or hides the thin lines. The two axes always stay.
    pub(super) fn toggle_grid(&mut self) {
        self.desk.lines = !self.desk.lines;
        self.desk.save();
        self.message = if self.desk.lines { "The grid is on" } else { "The grid is off. G shows it again" }.into();
    }

    pub(super) fn next_snap(&mut self) {
        self.desk.snap = match self.desk.snap {
            0..10 => 10,
            10..20 => 20,
            20..50 => 50,
            _ => 0,
        };
        self.desk.save();
        self.message = if self.snap() > 0.0 { format!("Berries line up in steps of {}", self.snap()) } else { "Berries go anywhere, without steps".into() };
    }

    /// The keys of the scene.
    pub(super) fn tool_key(&mut self, what: Does) {
        if let Some(tool) = TOOLS.iter().find(|t| t.2 == what) {
            return self.choose_tool_of_scene(tool.0);
        }
        match what {
            Does::Paint => self.show_painter(!self.painter.on),
            Does::Snap => self.next_snap(),
            Does::Grid => self.toggle_grid(),
            Does::Look => self.look_at_chosen(),
            Does::Group => self.group_of_chosen(),
            _ => {}
        }
    }

    /// Moves the view to what is chosen, and close enough to see it well.
    pub(super) fn look_at_chosen(&mut self) {
        let areas: Vec<_> = self.selected.iter().map(|i| self.area(*i)).collect();
        let Some(first) = areas.first() else { return (self.look, self.closer) = (Vec2::ZERO, 1.0) };
        let start = (first.middle, first.middle);
        let (low, high) = areas.iter().fold(start, |(low, high), a| {
            let far = Vec2::splat(a.half.length());
            (low.min(a.middle - far), high.max(a.middle + far))
        });
        let game = Vec2::from(self.program().game.size);
        self.look = (low + high) * 0.5;
        // At most a third of the scene.
        self.closer = (game / ((high - low).max(Vec2::splat(20.0)) * 3.0)).min_element().clamp(0.1, 6.0);
    }

    /// Where a place of the world is in the window, in points.
    fn on_window(&self, p: Vec2) -> Vec2 {
        self.eye().pixel(p) / self.ui.scale
    }

    /// How far the ring is from the middle, in points.
    fn ring_size(&self, i: usize) -> f32 {
        let area = self.area(i);
        (area.half.length() * self.eye().zoom / self.ui.scale + 10.0).clamp(30.0, 160.0)
    }

    /// Where a handle is, in the window. The middle of the berry is 0, 0 and its corners are 1.
    /// Handles of small berries stand farther out, so that they can be told apart.
    fn on_berry(&self, i: usize, p: Vec2) -> Vec2 {
        let area = self.area(i);
        let half = area.half.max(Vec2::splat(18.0 * self.ui.scale / self.eye().zoom));
        self.on_window(area.outside(half * p))
    }

    /// Both ends of the arrows for shear. They stand outside, so nothing of the berry is under them.
    fn slant_line(&self, i: usize, side: f32) -> [Vec2; 2] {
        let [a, b] = [-1.0, 1.0].map(|x| self.on_berry(i, Vec2::new(x, side)));
        let way = (b - a).normalize_or_zero();
        let mut out = way.perp();
        if out.dot((a + b) * 0.5 - self.on_window(self.area(i).middle)) < 0.0 {
            out = -out;
        }
        let (middle, half) = ((a + b) * 0.5 + out * AWAY, (a.distance(b) * 0.5).clamp(34.0, 60.0));
        [middle - way * half, middle + way * half]
    }

    /// The pivot at this point of the world. It jumps to the middle, a side or a corner that is near. With Shift it goes
    /// anywhere.
    fn near_side(&self, i: usize, point: Vec2, free: bool) -> Vec2 {
        let area = self.area(i);
        let near = |p: &Vec2| self.on_window(*p).distance(self.on_window(point));
        let all = (0..9).map(|n| area.outside(area.half * Vec2::new((n % 3) as f32 - 1.0, (n / 3) as f32 - 1.0)));
        let best = all.min_by(|a, b| near(a).total_cmp(&near(b))).filter(|p| !free && near(p) < NEAR);
        let new = self.shown[i].on_me(best.unwrap_or(point));
        if best.is_some() { panel::transform::tidy_place(new) } else { new.round() + 0.0 }
    }

    fn handle_under(&self, mouse: Vec2) -> Option<Handle> {
        let i = *self.selected.last()?;
        let middle = self.on_window(self.shown[i].place());
        let way = mouse - middle;
        let near = |p: Vec2| self.on_berry(i, p).distance(mouse) < NEAR;
        match self.tool {
            Tool::Choose => None,
            Tool::Move if way.abs().max_element() < NEAR => Some(Handle::Arrow(Vec2::ONE)),
            Tool::Move if (0.0..ARROW + 10.0).contains(&way.x) && way.y.abs() < NEAR => Some(Handle::Arrow(Vec2::X)),
            Tool::Move if (0.0..ARROW + 10.0).contains(&-way.y) && way.x.abs() < NEAR => Some(Handle::Arrow(Vec2::Y)),
            Tool::Turn | Tool::Size | Tool::Slant if way.length() < NEAR => Some(Handle::Pivot),
            Tool::Turn if (way.length() - self.ring_size(i)).abs() < NEAR => Some(Handle::Ring),
            Tool::Size if CORNERS.into_iter().any(near) => Some(Handle::Side(Vec2::ONE)),
            Tool::Size if near(Vec2::X) || near(-Vec2::X) => Some(Handle::Side(Vec2::X)),
            Tool::Size if near(Vec2::Y) || near(-Vec2::Y) => Some(Handle::Side(Vec2::Y)),
            Tool::Slant => [1.0, -1.0].into_iter().find(|side| {
                let [a, b] = self.slant_line(i, *side);
                let on = ((mouse - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
                a.lerp(b, on).distance(mouse) < NEAR
            }).map(Handle::Edge),
            _ => None,
        }
    }

    /// Takes a handle under the mouse. The answer is false if there is none.
    pub(super) fn take_handle(&mut self, point: Vec2) -> bool {
        let Some(handle) = self.handle_under(self.ui.mouse) else { return false };
        let i = *self.selected.last().unwrap();
        let start = self.shown[i].place();
        let area = self.area(i);
        let all = || self.tops().iter().map(|i| (*i, self.shown[*i].stretch)).collect();
        self.hold = match handle {
            Handle::Arrow(only) => Hold::Berries { main: i, grip: start - point, from: self.ui.mouse, start, moved: false, only },
            Handle::Ring => {
                let middle = start;
                let angles = self.tops().iter().map(|i| (*i, self.shown[*i].values[ANGLE])).collect();
                Hold::Grip(Grip::Turn { middle, from: (point - middle).to_angle().to_degrees(), angles })
            }
            Handle::Side(way) => {
                // A text that begins at its place grows from there.
                let fixed = Area { middle: start, ..area };
                let far = fixed.inside(point).x.abs() > area.half.x * 0.1;
                let area = if way == Vec2::X && !far { area } else { fixed };
                Hold::Grip(Grip::Size { area, from: area.inside(point), way, all: all() })
            }
            Handle::Edge(_) => {
                let area = Area { middle: start, ..area };
                Hold::Grip(Grip::Slant { area, from: area.inside(point), all: all() })
            }
            Handle::Pivot => Hold::Grip(Grip::Pivot { berry: i, was: self.shown[i].pivot, off: start - point }),
        };
        true
    }

    /// While a handle is held: shows what it does.
    pub(super) fn drag_handle(&mut self, point: Vec2) {
        let shift = self.ui.held.shift;
        let mut hold = std::mem::replace(&mut self.hold, Hold::Nothing);
        if let Hold::Grip(Grip::Pivot { berry, off, .. }) = hold {
            if berry < self.shown.len() {
                let new = self.near_side(berry, point + off, shift);
                self.show_pivots(&[(berry, new)]);
            }
            self.hold = hold;
            return;
        }
        if let Hold::Grip(grip) = &mut hold {
            match grip {
                Grip::Turn { middle, from, angles } => {
                    let by = (point - *middle).to_angle().to_degrees() - *from;
                    for (i, first) in angles.iter() {
                        if let Some(berry) = self.shown.get_mut(*i) {
                            berry.turn(tidy_angle(first + by, shift));
                        }
                    }
                }
                Grip::Pivot { .. } => {}
                Grip::Size { area, from, way, all } => {
                    let by = scaled(*from, area.inside(point), *way);
                    for (i, [whole, wide, high, shear]) in all.iter() {
                        let old = Vec2::new(whole * wide, whole * high);
                        let mut new = old * by;
                        if *way == Vec2::ONE && old.x.abs() == old.y.abs() {
                            // Rounded alike, so that one line in the script is enough.
                            let n = tidy_scale(new.x.abs(), shift);
                            new = Vec2::splat(n) * old.signum();
                        } else {
                            new = Vec2::new(if way.x != 0.0 { tidy_scale(new.x, shift) } else { old.x }, if way.y != 0.0 { tidy_scale(new.y, shift) } else { old.y });
                        }
                        if let Some(berry) = self.shown.get_mut(*i).filter(|_| by != Vec2::ONE) {
                            berry.put_stretch([1.0, new.x, new.y, *shear]);
                        }
                    }
                }
                Grip::Slant { area, from, all } => {
                    let high = if from.y.abs() < 0.01 { 0.01f32.copysign(from.y) } else { from.y };
                    // Along the edge that is held, whatever the mouse does up and down.
                    let p = Vec2::from_angle(-area.angle.to_radians()).rotate(point - area.middle);
                    let by = (p.x - from.x) / high - area.shear;
                    for (i, [whole, wide, high, shear]) in all.iter() {
                        let new = (shear.to_radians().tan() + by).atan().to_degrees();
                        let step = if shift { 15.0 } else { 1.0 };
                        let new = ((new / step).round() * step).clamp(-MOST_SHEAR, MOST_SHEAR) + 0.0;
                        if let Some(berry) = self.shown.get_mut(*i).filter(|_| by.abs() > 1e-4) {
                            berry.put_stretch([*whole, *wide, *high, new]);
                        }
                    }
                }
            }
        }
        self.hold = hold;
        if matches!(self.hold, Hold::Grip(_)) {
            self.show_children();
        }
    }

    /// Writes down what a handle did when it is let go.
    pub(super) fn drop_handle(&mut self, engine: &mut Engine, grip: Grip) {
        match grip {
            Grip::Pivot { berry, was, .. } => {
                if self.shown.get(berry).is_some_and(|b| b.pivot != was) {
                    self.write_pivots(engine, "", &[(berry, self.shown[berry].pivot)]);
                }
            }
            Grip::Turn { angles, .. } => {
                let new: Vec<(usize, f32, f32)> = angles.iter().filter_map(|(i, first)| Some((*i, *first, self.shown.get(*i)?.values[ANGLE]))).collect();
                if new.iter().all(|(_, a, b)| a == b) {
                    return;
                }
                if self.records() {
                    return self.record("");
                }
                // What the script says is seen from the parent.
                let new: Vec<_> = new.iter().map(|(i, a, _)| (*i, *a, panel::transform::tidy(self.shown[*i].local.angle))).collect();
                if new.iter().any(|(i, ..)| self.shown[*i].parent.is_some()) {
                    // A flat parent also changes how they lean.
                    let all: Vec<_> = new.iter().map(|(i, ..)| (*i, self.shown[*i].local.stretch)).collect();
                    let angles: Vec<_> = new.iter().map(|(i, _, angle)| (*i, *angle)).collect();
                    let message = if let [(_, angle)] = angles[..] { format!("angle = {}", number_text(angle)) } else { format!("Turned {} berries", new.len()) };
                    return self.write_stretch(engine, "", &message, &all, &angles);
                }
                let message = match new[..] {
                    [(.., angle)] => format!("angle = {}", number_text(angle)),
                    _ => format!("Turned {} berries", new.len()),
                };
                self.apply(engine, "", &message, false, |d| new.iter().try_for_each(|(i, _, to)| d.own_value(*i, "angle", Some(*to))));
                self.refresh();
            }
            Grip::Size { ref all, .. } | Grip::Slant { ref all, .. } => {
                let new: Vec<(usize, [f32; 4])> = all.iter().filter_map(|(i, _)| Some((*i, self.shown.get(*i)?.stretch))).collect();
                if new == *all {
                    return;
                }
                let new: Vec<_> = new.iter().map(|(i, _)| (*i, self.shown[*i].local.stretch)).collect();
                let turned = |i: &usize| self.shown[*i].parent.is_some() && {
                    let now = self.scene.placed[*i].values.iter().find(|v| v.0 == "angle").map_or(0.0, |v| v.1);
                    (now - self.shown[*i].local.angle).abs() > 0.02
                };
                let angles: Vec<(usize, f32)> = new.iter().map(|n| n.0).filter(turned).map(|i| (i, self.shown[i].local.angle)).collect();
                let message = match (&new[..], &grip) {
                    ([(_, [.., shear])], Grip::Slant { .. }) => format!("shear = {}", number_text(*shear)),
                    ([(_, [all, wide, high, _])], _) if wide == high => format!("scale = {}", number_text(all * wide)),
                    ([(_, [all, wide, high, _])], _) => format!("scalex = {}, scaley = {}", number_text(all * wide), number_text(all * high)),
                    (_, Grip::Slant { .. }) => format!("{} berries lean", new.len()),
                    _ => format!("Changed how big {} berries are", new.len()),
                };
                self.write_stretch(engine, "", &message, &new, &angles);
            }
        }
    }

    /// A line with a full head at its end.
    fn arrow(&mut self, from: Vec2, end: Vec2, color: Color) {
        const LONG: f32 = 15.0;
        let way = (end - from).normalize_or_zero();
        for (more, color) in [(2.5, EDGE), (1.25, RIM), (0.0, color)] {
            self.ui.line(from - way * more, end - way * LONG, THICK + more * 2.0, color);
            let (tip, long) = (end + way * more * 1.6, LONG + more * 2.6);
            for n in 1..=long as usize {
                let far = n as f32;
                let side = way.perp() * far * 0.48;
                self.ui.line(tip - way * far - side, tip - way * far + side, 2.0, color);
            }
        }
    }

    /// A line of a handle, with a dark edge.
    fn bold(&mut self, a: Vec2, b: Vec2, thick: f32, color: Color) {
        let way = (b - a).normalize_or_zero();
        for (more, color) in [(2.0, EDGE), (1.0, RIM), (0.0, color)] {
            self.ui.line(a - way * more, b + way * more, thick + more * 2.0, color);
        }
    }

    /// A small square to hold, with a dark line around it.
    fn knob(&mut self, at: Vec2, color: Color) {
        self.ui.round(Rect { at: at - 8.5, size: Vec2::splat(17.0) }, EDGE, 4.0);
        self.ui.round(Rect { at: at - 7.25, size: Vec2::splat(14.5) }, RIM, 3.0);
        self.ui.round(Rect { at: at - 5.75, size: Vec2::splat(11.5) }, color, 2.0);
    }

    /// The point that a berry turns around: a dot in a ring.
    fn target(&mut self, at: Vec2, color: Color) {
        for (size, color) in [(17.0, EDGE), (14.5, RIM), (11.0, EDGE), (6.5, color)] {
            self.ui.round(Rect { at: at - size * 0.5, size: Vec2::splat(size) }, color, size * 0.5);
        }
    }

    /// What a handle does, in numbers over the berry.
    fn handle_text(&mut self, text: &str, middle: Vec2, up: f32) {
        let size = Vec2::new(self.ui.width(text, SMALL) + 12.0, 17.0);
        let r = Rect { at: Vec2::new(middle.x - size.x * 0.5, middle.y - up - size.y), size };
        self.ui.framed(r, PANEL, LINE);
        self.ui.text(text, r.middle().x, r.middle().y, SMALL, TEXT, Align::Center);
    }

    /// Thin lines to the parent of a berry and to its children.
    fn draw_family(&mut self, i: usize) {
        if self.painter.on || self.broken.is_some() {
            return;
        }
        let up = self.shown[i].parent.map(|p| (i, p));
        let down = (0..self.shown.len()).filter(|c| self.shown[*c].parent == Some(i)).map(|c| (c, i));
        let ends: Vec<[Vec2; 2]> = up.into_iter().chain(down).map(|(a, b)| [a, b].map(|n| self.on_window(self.area(n).middle))).collect();
        self.ui.only_in(self.work_area());
        for [child, parent] in ends {
            self.ui.line(child, parent, 4.0, EDGE);
            self.ui.line(child, parent, 2.0, LEMON);
            self.ui.round(Rect { at: child - 3.0, size: Vec2::splat(6.0) }, LEMON, 3.0);
        }
        self.ui.free();
    }

    /// The handles of the tool, over the berry that was chosen last.
    pub(super) fn draw_handles(&mut self) {
        let Some(i) = self.selected.last().copied().filter(|i| *i < self.shown.len()) else { return };
        self.draw_family(i);
        if self.painter.on || self.broken.is_some() {
            return;
        }
        let area = self.work_area();
        let middle = self.on_window(self.shown[i].place());
        if self.tool == Tool::Choose {
            if self.shown[i].pivot != Vec2::ZERO {
                self.ui.only_in(area);
                self.target(middle, LEMON);
                self.ui.free();
            }
            return;
        }
        let over = if matches!(self.hold, Hold::Nothing) && area.has(self.ui.mouse) { self.handle_under(self.ui.mouse) } else { None };
        self.ui.only_in(area);
        match self.tool {
            Tool::Choose => {}
            Tool::Move => {
                let held = if let Hold::Berries { only, .. } = self.hold { Some(only) } else { None };
                let lit = |only: Vec2| over == Some(Handle::Arrow(only)) || held == Some(only);
                for (way, color) in [(Vec2::X, RED), (-Vec2::Y, GREEN)] {
                    self.arrow(middle + way * 9.0, middle + way * (ARROW + 8.0), if lit(way.abs()) { LEMON } else { color });
                }
                self.knob(middle, if lit(Vec2::ONE) { LEMON } else { TEXT });
                if let Some(only) = held {
                    let at = self.shown[i].place();
                    if only != Vec2::ONE {
                        // The line that it stays on.
                        let (way, color) = if only.x != 0.0 { (Vec2::X, RED) } else { (Vec2::Y, GREEN) };
                        let far = way * area.size.max_element();
                        self.ui.line(middle - far, middle + far, 1.0, [color[0], color[1], color[2], 110]);
                    }
                    self.handle_text(&format!("{}, {}", number_text(at.x), number_text(at.y)), middle, ARROW + 16.0);
                }
                if let Some(Handle::Arrow(only)) = over {
                    self.ui.pointer = if only == Vec2::ONE { Pointer::Move } else if only == Vec2::X { Pointer::EwResize } else { Pointer::NsResize };
                }
            }
            Tool::Turn => {
                let far = self.ring_size(i);
                let held = if let Hold::Grip(Grip::Turn { angles, .. }) = &self.hold { angles.iter().find(|a| a.0 == i).map(|a| a.1) } else { None };
                let color = if held.is_some() || over == Some(Handle::Ring) { LEMON } else { AROUND };
                let at = |n: usize| middle + Vec2::from_angle(n as f32 / 64.0 * std::f32::consts::TAU) * far;
                for (thick, color) in [(THICK + 5.0, EDGE), (THICK + 2.5, RIM), (THICK, color)] {
                    for n in 0..64 {
                        // A bit longer, so that there are no gaps.
                        let more = (at(n + 1) - at(n)).normalize_or_zero() * 0.6;
                        self.ui.line(at(n) - more, at(n + 1) + more, thick, color);
                    }
                }
                let angle = self.shown[i].values[ANGLE];
                // Down is up in the window.
                let on = |angle: f32| middle + Vec2::from_angle(-angle.to_radians()) * far;
                if let Some(first) = held {
                    // From where it was to where it is, on the short way.
                    let by = (angle - first + 180.0).rem_euclid(360.0) - 180.0;
                    let count = (by.abs() * far / 90.0).ceil() as usize;
                    for n in 0..=count {
                        self.ui.line(middle, on(first + by * n as f32 / count.max(1) as f32), 2.0, [AROUND[0], AROUND[1], AROUND[2], 60]);
                    }
                    self.ui.line(middle, on(first), 1.0, DIM);
                }
                self.bold(middle, on(angle), 2.5, color);
                self.knob(on(angle), color);
                if held.is_some() {
                    self.handle_text(&format!("{}°", number_text(angle)), middle, far + 10.0);
                }
                if over == Some(Handle::Ring) || held.is_some() {
                    self.ui.pointer = Pointer::Grab;
                }
            }
            Tool::Size => {
                let held = if let Hold::Grip(Grip::Size { way, .. }) = &self.hold { Some(*way) } else { None };
                let lit = |way: Vec2| over == Some(Handle::Side(way)) || held == Some(way);
                for (way, color) in [(Vec2::X, RED), (Vec2::Y, GREEN)] {
                    let color = if lit(way) { LEMON } else { color };
                    let [a, b] = [-way, way].map(|p| self.on_berry(i, p));
                    self.bold(a, b, 2.5, color);
                    self.knob(a, color);
                    self.knob(b, color);
                }
                let color = if lit(Vec2::ONE) { LEMON } else { TEXT };
                CORNERS.into_iter().for_each(|c| self.knob(self.on_berry(i, c), color));
                if held.is_some() {
                    let [x, y] = self.shown[i].scale().map(number_text);
                    let top = CORNERS.map(|c| self.on_berry(i, c).y).into_iter().fold(f32::MAX, f32::min);
                    self.handle_text(&if x == y { x } else { format!("{x} x {y}") }, middle, middle.y - top + 10.0);
                }
                match over {
                    Some(Handle::Side(way)) => {
                        // The mouse shows the way that the handle goes, also when the berry is turned.
                        let p = if way == Vec2::ONE { self.ui.mouse - middle } else { self.on_berry(i, way) - self.on_berry(i, Vec2::ZERO) };
                        self.ui.pointer = pointer_of(p);
                    }
                    _ => {}
                }
            }
            Tool::Slant => {
                let held = matches!(self.hold, Hold::Grip(Grip::Slant { .. }));
                let corners = CORNERS.map(|c| self.on_berry(i, c));
                for n in 0..4 {
                    let (a, b) = (corners[n], corners[(n + 1) % 4]);
                    self.ui.line(a, b, 3.5, EDGE);
                    self.ui.line(a, b, 1.5, TEXT);
                }
                for side in [1.0, -1.0] {
                    let color = if over == Some(Handle::Edge(side)) || held { LEMON } else { RED };
                    let [a, b] = self.slant_line(i, side);
                    let middle = (a + b) * 0.5;
                    self.arrow(middle, b, color);
                    self.arrow(middle, a, color);
                    // The dark edge of the second one does not cut the first one.
                    self.ui.line(a.lerp(b, 0.4), a.lerp(b, 0.6), THICK, color);
                }
                if held {
                    let top = corners.iter().map(|c| c.y).fold(f32::MAX, f32::min);
                    self.handle_text(&format!("{}°", number_text(self.shown[i].stretch[3])), middle, middle.y - top + AWAY + 16.0);
                }
                if matches!(over, Some(Handle::Edge(_))) || held {
                    self.ui.pointer = pointer_of(self.on_berry(i, Vec2::X) - self.on_berry(i, Vec2::ZERO));
                }
            }
        }
        if self.tool != Tool::Move {
            let held = matches!(self.hold, Hold::Grip(Grip::Pivot { .. }));
            let on = held || over == Some(Handle::Pivot);
            self.target(middle, if on || self.shown[i].pivot != Vec2::ZERO { LEMON } else { RIM });
            if on {
                self.ui.pointer = Pointer::Move;
                self.hint = "It turns and grows around this point. Drag it to a side or a corner, or with Shift anywhere".into();
            }
            if held {
                let [x, y] = self.shown[i].pivot.to_array().map(|n| number_text(panel::transform::tidy(n)));
                self.handle_text(&format!("pivot {x}, {y}"), middle, 16.0);
            }
        }
        self.ui.free();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_make_it_bigger_and_smaller() {
        let from = Vec2::new(20.0, 10.0);
        assert_eq!(scaled(from, Vec2::new(40.0, -30.0), Vec2::X), Vec2::new(2.0, 1.0));
        assert_eq!(scaled(from, Vec2::new(40.0, -30.0), Vec2::Y), Vec2::new(1.0, -3.0));
        assert!(scaled(from, from * 1.5, Vec2::ONE).distance(Vec2::splat(1.5)) < 1e-5);
        assert_eq!(scaled(from, -from, Vec2::ONE), Vec2::splat(0.01));
        assert!(scaled(Vec2::ZERO, Vec2::ONE, Vec2::X).is_finite());
        assert_eq!([(1.234, false), (1.3, true), (0.001, false), (-0.1, true)].map(|(n, s)| tidy_scale(n, s)), [1.23, 1.25, 0.01, -0.25]);
    }

    #[test]
    fn angles_are_easy_to_read() {
        assert_eq!(tidy_angle(-90.2, false), 270.0);
        assert_eq!(tidy_angle(22.0, true), 15.0);
        assert_eq!(tidy_angle(359.8, false), 0.0);
    }
}
