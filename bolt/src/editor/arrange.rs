//! Bringing order into many placed berries: lining them up, spreading them, locking, and taking them to other levels.

use super::cursor::{Board, Clipboard};
use super::panel::transform::{tidy, tidy_place};
use super::panel::{Flow, ROW};
use super::*;
use boltberry_script::KindInfo;

/// Stands before what was copied, so that other text is not taken for berries.
const COPIED: &str = "# Berries from Boltberry\n";

/// How near another berry has to be, in pixels, until a dragged one holds on to it.
pub(super) const NEAR: f32 = 6.0;

/// What the buttons do, and which way: 0 is sideways, 1 is up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Order {
    /// The side: -1 left or bottom, 0 the middle, 1 right or top.
    Line(usize, f32),
    /// The same room between all.
    Spread(usize),
}

const ORDERS: [(Order, &str); 8] = [
    (Order::Line(0, -1.0), "Line up the left sides"),
    (Order::Line(0, 0.0), "Line up the middles, one above the other"),
    (Order::Line(0, 1.0), "Line up the right sides"),
    (Order::Line(1, 1.0), "Line up the tops"),
    (Order::Line(1, 0.0), "Line up the middles, side by side"),
    (Order::Line(1, -1.0), "Line up the bottoms"),
    (Order::Spread(0), "The same room between them, sideways. For three or more"),
    (Order::Spread(1), "The same room between them, up and down. For three or more"),
];

/// How far each of these boxes, with their low and high corners, has to move.
fn moves(boxes: &[[Vec2; 2]], order: Order) -> Vec<Vec2> {
    let mut all = vec![Vec2::ZERO; boxes.len()];
    if boxes.len() < 2 {
        return all;
    }
    match order {
        Order::Line(way, side) => {
            let low = boxes.iter().map(|b| b[0][way]).fold(f32::MAX, f32::min);
            let high = boxes.iter().map(|b| b[1][way]).fold(f32::MIN, f32::max);
            let at = |low: f32, high: f32| (low + high) * 0.5 + (high - low) * 0.5 * side;
            for (by, b) in all.iter_mut().zip(boxes) {
                by[way] = at(low, high) - at(b[0][way], b[1][way]);
            }
        }
        Order::Spread(way) => {
            let mut row: Vec<usize> = (0..boxes.len()).collect();
            row.sort_by(|a, b| (boxes[*a][0][way] + boxes[*a][1][way]).total_cmp(&(boxes[*b][0][way] + boxes[*b][1][way])));
            let (first, last) = (row[0], row[row.len() - 1]);
            let wide: f32 = boxes.iter().map(|b| b[1][way] - b[0][way]).sum();
            let room = (boxes[last][1][way] - boxes[first][0][way] - wide) / (row.len() - 1) as f32;
            let mut at = boxes[first][0][way];
            for i in row {
                all[i][way] = at - boxes[i][0][way];
                at += boxes[i][1][way] - boxes[i][0][way] + room;
            }
        }
    }
    all
}

/// The smallest step, not more than `near`, that brings one of the three lines of a box onto one of others.
/// The answer is also where that line is.
fn nearest(mine: [f32; 3], others: impl Iterator<Item = [f32; 3]>, near: f32) -> Option<(f32, f32)> {
    let steps = others.flat_map(|o| o.into_iter().flat_map(move |to| mine.into_iter().map(move |m| (to - m, to))));
    steps.filter(|s| s.0.abs() <= near).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
}

impl Editor {
    /// The low and the high corner of a placed berry, also when it is turned.
    fn bounds(&self, i: usize) -> [Vec2; 2] {
        let area = self.area(i);
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| area.outside(area.half * Vec2::new(x, y)));
        [corners.into_iter().fold(Vec2::MAX, Vec2::min), corners.into_iter().fold(Vec2::MIN, Vec2::max)]
    }

    pub(super) fn is_locked(&self, i: usize) -> bool {
        !self.locked.is_empty() && self.locked.contains(&self.program().kinds[self.shown[i].kind].name)
    }

    /// Locks a kind of berry in the scene, or lets it go again.
    pub(super) fn lock(&mut self, name: String) {
        if self.locked.remove(&name) {
            self.message = format!("{name} can be clicked in the scene again");
            return;
        }
        let kinds: Vec<bool> = self.program().kinds.iter().map(|k| k.name == name).collect();
        self.selected.retain(|i| !kinds[self.shown[*i].kind]);
        self.message = format!("{name} is locked: clicks in the scene go through it. The lock in the list opens it");
        self.locked.insert(name);
    }

    pub(super) fn arrange(&mut self, engine: &mut Engine, order: Order) {
        self.end_record();
        let all = self.tops();
        if all.len() < if matches!(order, Order::Spread(_)) { 3 } else { 2 } {
            self.message = "Choose more berries first: Ctrl+click, or drag a box around them".into();
            return;
        }
        let boxes: Vec<_> = all.iter().map(|i| self.bounds(*i)).collect();
        for (i, by) in all.iter().zip(moves(&boxes, order)) {
            let place = self.shown[*i].place() + by;
            self.shown[*i].move_to(tidy_place(place));
        }
        self.write_places(engine, "");
        self.message = ORDERS.iter().find(|o| o.0 == order).map_or("", |o| o.1).split(". ").next().unwrap_or("").into();
    }

    /// Buttons for the order of many berries.
    pub(super) fn order_part(&mut self, f: &mut Flow) {
        let r = f.named(&mut self.ui, "Line up");
        let step = r.size.x / ORDERS.len() as f32;
        for (n, (order, help)) in ORDERS.into_iter().enumerate() {
            let place = Rect::new(r.at.x + n as f32 * step, r.at.y, step - 1.0, r.size.y);
            let can = self.selected.len() > 2 || !matches!(order, Order::Spread(_));
            if self.ui.over(place) {
                self.hint = help.into();
            }
            if self.ui.button(place, "", Style::Ghost) && can {
                self.later(move |e, g| e.arrange(g, order));
            }
            self.draw_order(place.middle().round(), order, if can { TEXT } else { FAINT });
        }
    }

    /// Two bars at a line, or a bar between two lines.
    fn draw_order(&mut self, m: Vec2, order: Order, color: Color) {
        // `along` is the way that they move, `across` the other one. Up is less here.
        let mut bar = |way: usize, along: f32, across: f32, long: f32, thick: f32, color: Color| {
            let (at, size) = if way == 0 { (Vec2::new(along, across), Vec2::new(long, thick)) } else { (Vec2::new(across, along), Vec2::new(thick, long)) };
            self.ui.rect(Rect { at: m + at, size }, color);
        };
        match order {
            Order::Line(way, side) => {
                let side = if way == 1 { -side } else { side };
                for (across, long) in [(-4.0, 9.0), (1.0, 5.0)] {
                    bar(way, if side < 0.0 { -4.0 } else if side > 0.0 { 5.0 - long } else { -long * 0.5 + 0.5 }, across, long, 3.0, color);
                }
                bar(way, if side < 0.0 { -6.0 } else if side > 0.0 { 6.0 } else { 0.0 }, -6.0, 1.0, 12.0, if color == TEXT { LEMON } else { color });
            }
            Order::Spread(way) => {
                for along in [-6.0, 6.0] {
                    bar(way, along, -6.0, 1.0, 12.0, if color == TEXT { LEMON } else { color });
                }
                bar(way, -1.0, -4.0, 3.0, 8.0, color);
            }
        }
    }

    /// While berries are dragged without steps: they hold on to the sides and middles of others. The answer is the place for the main one.
    pub(super) fn hold_on(&mut self, main: usize, to: Vec2, only: Vec2, near: f32) -> Vec2 {
        self.guides = [None; 2];
        let by = to - self.shown[main].place();
        let mine = self.bounds(main).map(|p| p + by);
        let tops = self.tops();
        // Those that move with it, and those that nobody sees, do not count.
        let other = |i: &usize| !self.is_hidden(*i) && !tops.iter().any(|t| self.scene.placed.len() == self.shown.len() && self.scene.belongs_to(*i, *t));
        let others: Vec<[Vec2; 2]> = (0..self.shown.len()).filter(other).map(|i| self.bounds(i)).collect();
        let mut new = to;
        for way in 0..2 {
            let three = |b: &[Vec2; 2]| [b[0][way], (b[0][way] + b[1][way]) * 0.5, b[1][way]];
            if only[way] != 0.0 && let Some((step, line)) = nearest(three(&mine), others.iter().map(three), near) {
                new[way] += step;
                self.guides[way] = Some(line);
            }
        }
        new
    }

    /// The lines that a dragged berry holds on to.
    pub(super) fn draw_guides(&mut self) {
        let Some(guides) = Some(self.guides).filter(|_| matches!(self.hold, scene::Hold::Berries { moved: true, .. })) else { return };
        let (area, eye, s) = (self.work_area(), self.eye(), self.ui.scale);
        self.ui.only_in(area);
        if let Some(x) = guides[0] {
            let x = (eye.pixel(Vec2::new(x, 0.0)) / s).x.round();
            self.ui.rect(Rect::new(x, area.at.y, 1.0, area.size.y), LEMON);
        }
        if let Some(y) = guides[1] {
            let y = (eye.pixel(Vec2::new(0.0, y)) / s).y.round();
            self.ui.rect(Rect::new(area.at.x, y, area.size.x, 1.0), LEMON);
        }
        self.ui.free();
    }

    /// Remembers the chosen berries, also for another level or another game.
    pub(super) fn keep_chosen(&mut self) -> bool {
        let all: Vec<_> = self.tops().iter().map(|i| (*i, self.shown[*i].place().x, self.shown[*i].place().y)).collect();
        if all.is_empty() {
            self.message = "Choose a berry first".into();
            return false;
        }
        let draft = Draft { place: self.play.place.clone(), texts: self.book.texts.clone(), level: self.level.clone() };
        let Some((path, scene)) = draft.scene() else { return false };
        Clipboard.set(COPIED.to_string() + &scene.take(&draft.texts[&path], &all));
        self.message = format!("{} copied. Ctrl+V puts {} where the mouse is, also in another level", if all.len() == 1 { "One berry".into() } else { format!("{} berries", all.len()) }, if all.len() == 1 { "it" } else { "them" });
        true
    }

    /// Puts what was copied here.
    pub(super) fn put_kept(&mut self, engine: &mut Engine, at: Vec2) {
        self.end_record();
        let text = Clipboard.get().map(|t| t.replace("\r\n", "\n")).unwrap_or_default();
        let Some(block) = text.strip_prefix(COPIED) else {
            self.message = "Nothing is copied. Choose berries in the scene and press Ctrl+C first".into();
            return;
        };
        let mut new = Vec::new();
        if self.apply(engine, "", "Here they are", true, |d| {
            d.change_scene(|scene, text| {
                let (text, numbers) = scene.put(text, block, [at.x, at.y]);
                new = numbers;
                text
            })
        }) {
            self.refresh();
            new.retain(|i| *i < self.shown.len());
            self.choose(new);
        }
    }

    /// How see-through the chosen ones are, and their colour.
    pub(super) fn tint_part(&mut self, f: &mut Flow, kind: &KindInfo, what: &str) {
        let all = self.selected.clone();
        let Some(last) = all.last().copied() else { return };
        let kind_of = |e: &Self, i: usize| e.program().kinds[e.shown[i].kind].clone();
        let value = |e: &Self, name: &str| e.scene.placed[last].values.iter().find(|v| v.0 == name).map(|v| v.1);
        let given = |e: &Self, names: &[&str]| all.iter().any(|i| e.scene.placed[*i].values.iter().any(|v| names.contains(&v.0.as_str())));

        let own = given(self, &["opacity"]);
        let (r, back) = f.with_cross(&mut self.ui, "Opacity", own);
        if self.ui.over(r) {
            self.hint = "0 can not be seen, 1 is fully there. In the script: opacity".into();
        }
        let column = |name: &str| kind.columns.iter().find(|c| c.0 == name).map(|c| c.1);
        let now = self.recorded("opacity").or(value(self, "opacity")).or(column("opacity")).unwrap_or(1.0);
        let to = self.ui.number("this opacity", r, tidy(now), 0.1, !own);
        if back || to.is_some() {
            let to = to.map(|t| t.clamp(0.0, 1.0));
            let message = to.map_or(format!("{what}: opacity is like in all others again"), |t| format!("{what}: opacity = {}", number_text(t)));
            let all = all.clone();
            self.later(move |e, g| {
                if let (true, Some(to)) = (e.records(), to) {
                    return e.record_values("this opacity", &[("opacity", to)]);
                }
                e.apply(g, "this opacity", &message, true, |d| all.iter().try_for_each(|i| d.own_value(*i, "opacity", to)));
            });
        }

        const PARTS: [&str; 3] = ["red", "green", "blue"];
        let part = |e: &Self, n: usize| e.recorded(PARTS[n]).or(value(e, PARTS[n])).or(column(PARTS[n])).unwrap_or(kind.color[n] as f32).clamp(0.0, 255.0) as u8;
        let now = [part(self, 0), part(self, 1), part(self, 2), 255];
        let new = self.color_box(f, "Color", "this color", now, false, false);
        if let Some(([red, green, blue, _], _)) = new {
            let all = all.clone();
            let kinds: Vec<_> = all.iter().map(|i| kind_of(self, *i).color).collect();
            let message = format!("{what}: another color");
            self.later(move |e, g| {
                if e.records() {
                    return e.record_values("this color", &[(PARTS[0], red as f32), (PARTS[1], green as f32), (PARTS[2], blue as f32)]);
                }
                e.apply(g, "this color", &message, true, |d| {
                    // The usual colour needs no lines.
                    all.iter().zip(&kinds).try_for_each(|(i, usual)| {
                        let same = [red, green, blue] == usual[..3];
                        PARTS.iter().zip([red, green, blue]).try_for_each(|(name, to)| d.own_value(*i, name, (!same).then_some(to as f32)))
                    })
                });
            });
        }
    }

    /// Two small buttons in the list, for locking and for hiding.
    pub(super) fn lock_button(&mut self, r: Rect, name: &str) {
        let on = self.locked.contains(name);
        if self.ui.over(r) {
            self.hint = if on { "Clicks in the scene can choose it again" } else { "Locks it: clicks in the scene go through it. Good for a background" }.into();
        }
        if self.ui.sign_button(r, Some(if on { Sign::Locked } else { Sign::Unlocked }), "", Style::Ghost) {
            let name = name.to_string();
            self.later(move |e, _| e.lock(name));
        }
    }

    /// Buttons under everything about the chosen ones.
    pub(super) fn chosen_buttons(&mut self, f: &mut Flow) {
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = "Ctrl+D makes a second one, Ctrl+C and Ctrl+V take it to another level, Del removes it".into();
        }
        if self.ui.sign_button(r.column(0, 2), Some(Sign::Copy), "Copy", Style::Plain) {
            self.later(|e, g| e.copy_selected(g));
        }
        if self.ui.sign_button(r.column(1, 2), Some(Sign::Trash), "Remove", Style::Plain) {
            self.later(|e, g| e.remove_selected(g));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxes() -> [[Vec2; 2]; 3] {
        [[0.0, 10.0], [50.0, 70.0], [12.0, 20.0]].map(|[a, b]| [Vec2::new(a, 0.0), Vec2::new(b, b - a)])
    }

    #[test]
    fn many_line_up_and_spread() {
        let x = |order| moves(&boxes(), order).iter().map(|m| m.x).collect::<Vec<_>>();
        assert_eq!(x(Order::Line(0, -1.0)), [0.0, -50.0, -12.0]);
        assert_eq!(x(Order::Line(0, 1.0)), [60.0, 0.0, 50.0]);
        assert_eq!(x(Order::Line(0, 0.0)), [30.0, -25.0, 19.0]);
        // 70 long, 38 are berries, so 16 between two.
        assert_eq!(x(Order::Spread(0)), [0.0, 0.0, 14.0]);
        assert_eq!(moves(&boxes(), Order::Line(1, 1.0)).iter().map(|m| m.y).collect::<Vec<_>>(), [10.0, 0.0, 12.0]);
        assert_eq!(moves(&boxes()[..1], Order::Spread(0)), [Vec2::ZERO]);
    }

    #[test]
    fn a_dragged_berry_holds_on_to_the_nearest_line() {
        let others = || [[0.0, 5.0, 10.0], [30.0, 40.0, 50.0]].into_iter();
        assert_eq!(nearest([12.0, 22.0, 32.0], others(), 6.0), Some((-2.0, 10.0)));
        assert_eq!(nearest([13.0, 22.0, 31.0], others(), 6.0), Some((-1.0, 30.0)));
        assert_eq!(nearest([100.0, 110.0, 120.0], others(), 6.0), None);
    }
}
