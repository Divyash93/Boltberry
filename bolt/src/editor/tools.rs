//! The small row of tools over the scene, and moving, turning and sizing berries with handles.

use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tool {
    #[default]
    Choose,
    Move,
    Turn,
    Size,
}

const TOOLS: [(Tool, Sign, char, &str); 4] = [
    (Tool::Choose, Sign::Pointer, 'q', "Choose (Q): click a berry or drag a box. Berries can be dragged too"),
    (Tool::Move, Sign::Move, 'w', "Move (W): drag an arrow to move only sideways or only up and down"),
    (Tool::Turn, Sign::Turn, 'e', "Turn (E): drag the ring. Shift turns in steps of 15 degrees"),
    (Tool::Size, Sign::Size, 'r', "Size (R): drag a corner. It counts for every berry of this kind. Shift keeps the shape"),
];

/// How long the arrows are, and from how far away the mouse finds a handle. In points.
const ARROW: f32 = 48.0;
const NEAR: f32 = 7.0;

/// A handle that the mouse holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Grip {
    /// The middle of the ring, where the mouse was as an angle, and the first angles of all chosen.
    Turn { middle: Vec2, from: f32, angles: Vec<(usize, f32)> },
    /// The kind of berry, its first size, its new size, and if both sides stay in proportion.
    Size { berry: usize, kind: usize, first: Vec2, now: Vec2, one: bool },
}

/// What the mouse is over.
#[derive(Clone, Copy, PartialEq)]
enum Handle {
    /// Only along this way.
    Arrow(Vec2),
    Ring,
    Corner,
}

/// The new size when a corner is dragged here. `at` is how far the mouse is from the middle, along
/// the sides of the berry.
fn sized(first: Vec2, at: Vec2, same_shape: bool) -> Vec2 {
    let at = at.abs() * 2.0;
    let new = if same_shape {
        // As big as the farther side wants it.
        first * (at / first.max(Vec2::splat(0.01))).max_element()
    } else {
        at
    };
    let tidy = |n: f32| if n < 10.0 { (n * 10.0).round() / 10.0 } else { n.round() };
    Vec2::new(tidy(new.x), tidy(new.y)).max(Vec2::ONE)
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
        let bed = Rect::new(at.x, at.y, WIDE * 6.0 + snap + 18.0, HIGH + 4.0);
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

    /// The keys of the tools. True if it was one of them.
    pub(super) fn tool_key(&mut self, letter: Option<char>) -> bool {
        if let Some(tool) = TOOLS.iter().find(|t| Some(t.2) == letter) {
            self.choose_tool_of_scene(tool.0);
            return true;
        }
        match letter {
            Some('t') => self.show_painter(!self.painter.on),
            Some('g') if self.ui.held.shift => self.next_snap(),
            Some('g') => self.toggle_grid(),
            Some('f') => self.look_at_chosen(),
            _ => return false,
        }
        true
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

    fn corners_of(&self, i: usize) -> [Vec2; 4] {
        let area = self.area(i);
        let turn = Vec2::from_angle(area.angle.to_radians());
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| self.on_window(area.middle + turn.rotate(area.half * Vec2::new(x, y))))
    }

    fn handle_under(&self, mouse: Vec2) -> Option<Handle> {
        let i = *self.selected.last()?;
        let middle = self.on_window(self.area(i).middle);
        let way = mouse - middle;
        match self.tool {
            Tool::Choose => None,
            Tool::Move if (8.0..ARROW + 8.0).contains(&way.x) && way.y.abs() < NEAR => Some(Handle::Arrow(Vec2::X)),
            Tool::Move if (8.0..ARROW + 8.0).contains(&-way.y) && way.x.abs() < NEAR => Some(Handle::Arrow(Vec2::Y)),
            Tool::Turn if (way.length() - self.ring_size(i)).abs() < NEAR => Some(Handle::Ring),
            Tool::Size if self.corners_of(i).iter().any(|c| c.distance(mouse) < NEAR) => Some(Handle::Corner),
            _ => None,
        }
    }

    /// Takes a handle under the mouse. The answer is false if there is none.
    pub(super) fn take_handle(&mut self, point: Vec2) -> bool {
        let Some(handle) = self.handle_under(self.ui.mouse) else { return false };
        let i = *self.selected.last().unwrap();
        let start = self.shown[i].place();
        self.hold = match handle {
            Handle::Arrow(only) => Hold::Berries { main: i, grip: start - point, from: self.ui.mouse, start, moved: false, only },
            Handle::Ring => {
                let middle = self.area(i).middle;
                let angles = self.selected.iter().map(|i| (*i, self.shown[*i].values[ANGLE])).collect();
                Hold::Grip(Grip::Turn { middle, from: (point - middle).to_angle().to_degrees(), angles })
            }
            Handle::Corner => {
                let kind = self.shown[i].kind;
                let first = Vec2::from(self.program().kinds[kind].size).abs();
                let part = self.outline.iter().find(|p| p.1.name.as_ref() == Some(&self.program().kinds[kind].name));
                let two = part.and_then(|p| p.1.setting("size")).is_some_and(|s| s.split_whitespace().count() == 2);
                Hold::Grip(Grip::Size { berry: i, kind, first, now: first, one: !two })
            }
        };
        true
    }

    /// While a handle is held: shows what it does.
    pub(super) fn drag_handle(&mut self, point: Vec2) {
        let shift = self.ui.held.shift;
        let mut hold = std::mem::replace(&mut self.hold, Hold::Nothing);
        if let Hold::Grip(grip) = &mut hold {
            match grip {
                Grip::Turn { middle, from, angles } => {
                    let by = (point - *middle).to_angle().to_degrees() - *from;
                    for (i, first) in angles.iter() {
                        if let Some(berry) = self.shown.get_mut(*i) {
                            berry.values[ANGLE] = tidy_angle(first + by, shift);
                        }
                    }
                }
                Grip::Size { berry, first, now, one, .. } if *berry < self.shown.len() => {
                    let area = self.area(*berry);
                    let at = Vec2::from_angle(-area.angle.to_radians()).rotate(point - area.middle);
                    *now = sized(*first, at, *one || shift);
                }
                _ => {}
            }
        }
        self.hold = hold;
    }

    /// Writes down what a handle did when it is let go.
    pub(super) fn drop_handle(&mut self, engine: &mut Engine, grip: Grip) {
        match grip {
            Grip::Turn { angles, .. } => {
                let new: Vec<(usize, f32, f32)> = angles.iter().filter_map(|(i, first)| Some((*i, *first, self.shown.get(*i)?.values[ANGLE]))).collect();
                if new.iter().all(|(_, a, b)| a == b) {
                    return;
                }
                let message = match new[..] {
                    [(.., angle)] => format!("angle = {}", number_text(angle)),
                    _ => format!("Turned {} berries", new.len()),
                };
                self.apply(engine, "", &message, false, |d| new.iter().try_for_each(|(i, _, to)| d.own_value(*i, "angle", Some(*to))));
                self.refresh();
            }
            Grip::Size { kind, first, now, one, .. } if now != first => {
                let name = self.program().kinds[kind].name.clone();
                let text = if one { number_text(now.max_element()) } else { format!("{} {}", number_text(now.x), number_text(now.y)) };
                let message = format!("Every {name} has the size {text} now");
                self.apply(engine, "", &message, true, |d| d.put(Some(&name), "size", Some(&text)));
            }
            Grip::Size { .. } => {}
        }
    }

    /// The handles of the tool, over the berry that was chosen last.
    pub(super) fn draw_handles(&mut self) {
        let Some(i) = self.selected.last().copied().filter(|i| *i < self.shown.len()) else { return };
        if self.painter.on || self.broken.is_some() || self.tool == Tool::Choose {
            return;
        }
        let area = self.work_area();
        let middle = self.on_window(self.area(i).middle);
        let over = if matches!(self.hold, Hold::Nothing) && area.has(self.ui.mouse) { self.handle_under(self.ui.mouse) } else { None };
        self.ui.only_in(area);
        match self.tool {
            Tool::Choose => {}
            Tool::Move => {
                let held = if let Hold::Berries { only, .. } = self.hold { Some(only) } else { None };
                for (way, side, color) in [(Vec2::X, Vec2::Y, ruler::ACROSS), (-Vec2::Y, Vec2::X, ruler::UPWARDS)] {
                    let only = way.abs();
                    let color = if over == Some(Handle::Arrow(only)) || held == Some(only) { LEMON } else { color };
                    let end = middle + way * ARROW;
                    self.ui.line(middle + way * 6.0, end, 2.0, color);
                    self.ui.line(end + way * 6.0, end - way * 1.0 + side * 4.0, 2.0, color);
                    self.ui.line(end + way * 6.0, end - way * 1.0 - side * 4.0, 2.0, color);
                }
                self.ui.round(Rect { at: middle - 3.5, size: Vec2::splat(7.0) }, TEXT, 2.0);
                if let Some(Handle::Arrow(only)) = over {
                    self.ui.pointer = if only == Vec2::X { Pointer::EwResize } else { Pointer::NsResize };
                }
            }
            Tool::Turn => {
                let far = self.ring_size(i);
                let held = matches!(self.hold, Hold::Grip(_));
                let color = if held || over.is_some() { LEMON } else { DIM };
                let at = |n: usize| middle + Vec2::from_angle(n as f32 / 48.0 * std::f32::consts::TAU) * far;
                for n in 0..48 {
                    self.ui.line(at(n), at(n + 1), 1.5, color);
                }
                let angle = self.shown[i].values[ANGLE];
                // Down is up in the window.
                let dot = middle + Vec2::from_angle(-angle.to_radians()) * far;
                self.ui.round(Rect { at: dot - 4.0, size: Vec2::splat(8.0) }, if held { LEMON } else { TEXT }, 4.0);
                if held {
                    self.ui.line(middle, dot, 1.0, LEMON);
                    self.ui.text(&format!("{}°", number_text(angle)), middle.x, middle.y - far - 12.0, SMALL, TEXT, Align::Center);
                }
                if over.is_some() || held {
                    self.ui.pointer = Pointer::Grab;
                }
            }
            Tool::Size => {
                for c in self.corners_of(i) {
                    self.ui.round(Rect { at: c - 4.0, size: Vec2::splat(8.0) }, INK, 2.0);
                    self.ui.round(Rect { at: c - 3.0, size: Vec2::splat(6.0) }, if over.is_some() { LEMON } else { TEXT }, 1.5);
                }
                if let Hold::Grip(Grip::Size { now, .. }) = &self.hold {
                    let text = format!("{} x {}", number_text(now.x), number_text(now.y));
                    self.ui.text(&text, middle.x, middle.y, SMALL, TEXT, Align::Center);
                }
                if over.is_some() {
                    self.ui.pointer = Pointer::NwseResize;
                }
            }
        }
        self.ui.free();
    }

    /// How much bigger berries of this kind are shown while a corner is dragged.
    pub(super) fn size_now(&self, kind: usize) -> Vec2 {
        match &self.hold {
            Hold::Grip(Grip::Size { kind: k, first, now, .. }) if *k == kind => *now / first.max(Vec2::splat(0.01)),
            _ => Vec2::ONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corner_makes_it_as_big_as_the_mouse_is_far() {
        let first = Vec2::new(40.0, 20.0);
        assert_eq!(sized(first, Vec2::new(-30.0, 25.2), false), Vec2::new(60.0, 50.0));
        // The shape stays, and it reaches the mouse.
        assert_eq!(sized(first, Vec2::new(30.0, 10.0), true), Vec2::new(60.0, 30.0));
        assert_eq!(sized(first, Vec2::new(5.0, 20.0), true), Vec2::new(80.0, 40.0));
        assert_eq!(sized(first, Vec2::ZERO, false), Vec2::ONE);
        assert!(sized(Vec2::ZERO, Vec2::ONE, true).is_finite());
    }

    #[test]
    fn angles_are_easy_to_read() {
        assert_eq!(tidy_angle(-90.2, false), 270.0);
        assert_eq!(tidy_angle(22.0, true), 15.0);
        assert_eq!(tidy_angle(359.8, false), 0.0);
    }
}
