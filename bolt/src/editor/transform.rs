//! Where the chosen berries are, how they are turned, how big they are and how much they lean.

use super::*;
use boltberry::Spot;
use boltberry_script::{PIVOT, Placed};

/// How much a berry can lean, in degrees.
pub(in crate::editor) const MOST_SHEAR: f32 = 80.0;

/// Easy to read.
pub(in crate::editor) fn tidy(n: f32) -> f32 {
    (n * 100.0).round() / 100.0 + 0.0
}

pub(in crate::editor) fn tidy_place(p: Vec2) -> Vec2 {
    Vec2::new(tidy(p.x), tidy(p.y))
}

/// What has to be written so that a berry gets this stretch, when `usual` is what all others of
/// its kind have. None is a line that is not needed.
fn lines(usual: [f32; 4], [all, wide, high, shear]: [f32; 4]) -> [Option<f32>; 4] {
    let (x, y) = (tidy(all * wide), tidy(all * high));
    let wanted = if [x, y] == [tidy(usual[0] * usual[1]), tidy(usual[0] * usual[2])] {
        [usual[0], usual[1], usual[2], tidy(shear)]
    } else if x == y {
        // One line is enough.
        [x, 1.0, 1.0, tidy(shear)]
    } else {
        [1.0, x, y, tidy(shear)]
    };
    std::array::from_fn(|i| (wanted[i] != usual[i]).then_some(wanted[i]))
}

/// What has to change in the script so that a placed berry is turned and stretched like this.
pub(in crate::editor) fn lines_for(placed: &Placed, usual: [f32; 4], to: &Spot) -> Vec<(&'static str, Option<f32>)> {
    let now = |name: &str| placed.values.iter().find(|v| v.0 == name).map(|v| v.1);
    let mut all: Vec<_> = STRETCH.iter().zip(lines(usual, to.stretch)).map(|(s, to)| (s.0, to)).filter(|(name, to)| now(name) != *to).collect();
    let angle = tidy(to.angle);
    if tidy(now("angle").unwrap_or(0.0)) != angle {
        all.push(("angle", Some(angle)));
    }
    all
}

impl Editor {
    pub(in crate::editor) fn usual_stretch(&self, i: usize) -> [f32; 4] {
        let kind = &self.program().kinds[self.shown[i].kind];
        std::array::from_fn(|n| kind.stretch().map_or(STRETCH[n].1, |first| kind.columns[first + n].1))
    }

    /// Writes down how big and slanted these berries are now.
    /// `angles` are for those that are turned a bit differently because their parent leans or is flat.
    pub(in crate::editor) fn write_stretch(&mut self, engine: &mut Engine, group: &str, message: &str, all: &[(usize, [f32; 4])], angles: &[(usize, f32)]) {
        if self.records() {
            for (i, stretch) in all {
                self.shown[*i].local.stretch = *stretch;
            }
            for (i, angle) in angles {
                self.shown[*i].local.angle = *angle;
            }
            all.iter().for_each(|(i, _)| self.put_local(*i));
            return self.record(group);
        }
        let mut new = Vec::new();
        for (i, stretch) in all {
            for ((name, _), to) in STRETCH.iter().zip(lines(self.usual_stretch(*i), *stretch)) {
                let now = self.scene.placed[*i].values.iter().find(|v| v.0 == *name).map(|v| v.1);
                if now != to {
                    new.push((*i, *name, to));
                }
            }
        }
        new.extend(angles.iter().map(|(i, angle)| (*i, "angle", Some(tidy(*angle)))));
        // The first one of its kind makes room for these values.
        let first = all.iter().any(|(i, _)| self.program().kinds[self.shown[*i].kind].stretch().is_none());
        self.apply(engine, group, message, first, |d| new.iter().try_for_each(|(i, name, to)| d.own_value(*i, name, *to)));
        self.refresh();
    }

    /// The point that others of its kind turn around.
    fn usual_pivot(&self, i: usize) -> Vec2 {
        let kind = &self.program().kinds[self.shown[i].kind];
        kind.pivot().map_or(Vec2::ZERO, |first| Vec2::new(kind.columns[first].1, kind.columns[first + 1].1))
    }

    /// Writes down which point these berries turn around. They and their children stay where they are.
    pub(in crate::editor) fn write_pivots(&mut self, engine: &mut Engine, group: &str, new: &[(usize, Vec2)]) {
        self.end_record();
        let moved = self.show_pivots(new);
        let places: Vec<_> = moved.iter().map(|i| (*i, self.shown[*i].local.at.x, self.shown[*i].local.at.y)).collect();
        let mut lines = Vec::new();
        for (i, pivot) in new {
            let usual = self.usual_pivot(*i).to_array().map(tidy);
            for ((name, _), (to, usual)) in PIVOT.iter().zip(pivot.to_array().map(tidy).into_iter().zip(usual)) {
                lines.push((*i, *name, (to != usual).then_some(to)));
            }
        }
        let message = match new {
            [(_, p)] if *p == Vec2::ZERO => "It turns and grows around its middle".into(),
            [(_, p)] => format!("pivotx = {}, pivoty = {}", number_text(tidy(p.x)), number_text(tidy(p.y))),
            _ => format!("{} berries turn and grow around another point", new.len()),
        };
        let first = new.iter().any(|(i, _)| self.program().kinds[self.shown[*i].kind].pivot().is_none());
        self.apply(engine, group, &message, first, |d| {
            // First the places: these other lines can move the lines of the script.
            d.shift(&places)?;
            lines.iter().try_for_each(|(i, name, to)| d.own_value(*i, name, *to))
        });
        self.refresh();
    }

    /// Nine small dots for the middle, the sides and the corners. The answer is the one that was clicked.
    fn nine(&mut self, r: Rect, now: Option<Vec2>) -> Option<Vec2> {
        self.ui.framed(r, DEEP, LINE);
        let mut clicked = None;
        for n in 0..9 {
            let side = Vec2::new((n % 3) as f32 - 1.0, 1.0 - (n / 3) as f32);
            let step = r.size / 3.0;
            let cell = Rect { at: r.at + step * Vec2::new((n % 3) as f32, (n / 3) as f32), size: step };
            let over = self.ui.over(cell);
            let on = now.is_some_and(|now| now.distance(side) < 0.02);
            let size = if on || over { 5.0 } else { 3.0 };
            self.ui.round(Rect { at: cell.middle() - size * 0.5, size: Vec2::splat(size) }, if on || over { LEMON } else { DIM }, size * 0.5);
            if over {
                let word = ["bottom", "", "top"][(side.y + 1.0) as usize].to_string() + ["left", "", "right"][(side.x + 1.0) as usize];
                let word = word.replace("topleft", "top left").replace("topright", "top right").replace("bottomleft", "bottom left").replace("bottomright", "bottom right");
                self.hint = format!("Turn and grow around the {}", if word.is_empty() { "middle" } else { &word });
            }
            if self.ui.pressed(cell) {
                clicked = Some(side);
            }
        }
        clicked
    }

    /// The next berry that is clicked in the scene becomes the parent of what is chosen.
    pub(in crate::editor) fn pick_parent(&mut self) {
        self.picking = !self.picking && !self.selected.is_empty();
        self.brush = None;
        self.page = Page::Scene;
        self.message = if self.picking {
            "Now click the berry that takes it along. Esc stops this"
        } else if self.selected.is_empty() {
            "Choose a berry in the scene first"
        } else {
            ""
        }.into();
    }

    /// Two fields next to each other, red for sideways and green for up.
    fn red_and_green(&mut self, id: &str, r: Rect, now: [f32; 2], step: f32, dim: bool) -> Option<(usize, f32)> {
        let mut new = None;
        for (half, color) in [ruler::ACROSS, ruler::UPWARDS].into_iter().enumerate() {
            let r = r.column(half, 2);
            if let Some(to) = self.ui.number(&format!("{id} {half}"), r, now[half], step, dim) {
                new = Some((half, to));
            }
            self.ui.round(Rect::new(r.at.x + 1.0, r.at.y + 4.0, 2.0, r.size.y - 8.0), color, 1.0);
        }
        new
    }

    /// The same for all chosen berries. The fields show the one that was chosen last.
    pub(super) fn transform_part(&mut self, f: &mut Flow, kind: &KindInfo) {
        let all = self.selected.clone();
        let Some(last) = all.last().copied() else { return };
        let berry = self.shown[last].clone();
        let [x, y] = scene::both(berry.local.stretch);
        let state = format!("{}, {}", number_text(berry.local.at.x), number_text(berry.local.at.y));
        if !self.section(f, Sign::Move, "Transform", true, &state) {
            return;
        }
        let what = if all.len() == 1 { kind.name.clone() } else { format!("{} berries", all.len()) };
        let given = |e: &Self, names: &[&str]| all.iter().any(|i| e.scene.placed[*i].values.iter().any(|v| names.contains(&v.0.as_str())));

        let parent = berry.parent.map(|p| self.program().kinds[self.shown[p].kind].name.clone());
        let (r, off) = f.with_cross(&mut self.ui, "Sticks to", parent.is_some());
        if off {
            self.later(|e, g| e.stick_chosen(g, None));
        }
        if self.ui.over(r) {
            self.hint = match &parent {
                Some(p) => format!("It moves, turns and grows with this {p}. Click to choose another one, the cross lets it go"),
                None => "Click here and then on another berry: this one moves, turns and grows with that one".into(),
            };
        }
        let word = if self.picking { "Click a berry" } else { parent.as_deref().unwrap_or("Nothing") };
        if self.ui.sign_button(r, Some(Sign::Chain), word, if self.picking { Style::On } else { Style::Plain }) {
            self.later(|e, _| e.pick_parent());
        }

        let r = f.named(&mut self.ui, "Position");
        if self.ui.over(r) {
            self.hint = match &parent {
                Some(p) => format!("Seen from {p}: 0, 0 is the point that {p} turns around, mostly its middle. x is sideways, y is up"),
                None => "x is sideways, y is up. The middle of the world is 0, 0".into(),
            };
        }
        if let Some((half, to)) = self.red_and_green("this position", r, berry.local.at.to_array().map(tidy), 1.0, false) {
            let mut places: Vec<_> = all.iter().map(|i| (*i, self.shown[*i].local.at.x, self.shown[*i].local.at.y)).collect();
            places.iter_mut().for_each(|p| *(if half == 0 { &mut p.1 } else { &mut p.2 }) = to);
            let message = format!("{what}: {} = {}", ["x", "y"][half], number_text(to));
            self.later(move |e, g| {
                if e.records() {
                    places.iter().for_each(|(i, x, y)| {
                        e.shown[*i].local.at = Vec2::new(*x, *y);
                        e.put_local(*i);
                    });
                    return e.record("place");
                }
                e.apply(g, "place", &message, false, |d| d.shift(&places));
            });
        }

        let own = given(self, &["angle"]);
        let (r, back) = f.with_cross(&mut self.ui, "Rotation", own);
        if self.ui.over(r) {
            self.hint = "In degrees, to the left. In the script: angle".into();
        }
        let to = self.ui.number("this angle", r, tidy(berry.local.angle), 5.0, !own);
        if back || to.is_some() {
            let (all, message) = (all.clone(), if back { format!("{what}: not turned") } else { format!("{what}: angle = {}", number_text(to.unwrap_or(0.0))) });
            self.later(move |e, g| {
                if e.records() {
                    all.iter().for_each(|i| {
                        e.shown[*i].local.angle = to.unwrap_or(0.0);
                        e.put_local(*i);
                    });
                    return e.record("this angle");
                }
                e.apply(g, "this angle", &message, false, |d| all.iter().try_for_each(|i| d.own_value(*i, "angle", to)));
            });
        }

        let own = given(self, &["pivotx", "pivoty"]);
        let (r, back) = f.with_cross(&mut self.ui, "Pivot", own);
        let (r, dots) = with_button(r, 19.0);
        if self.ui.over(r) {
            self.hint = "The point it turns and grows around, seen from its middle, like the hinge of a door. In the script: pivotx and pivoty".into();
        }
        let area = self.area(last);
        let side = (area.inside(berry.place()) / area.half.max(Vec2::splat(0.001))).clamp(Vec2::splat(-9.0), Vec2::splat(9.0));
        let clicked = self.nine(dots, Some(side));
        let typed = self.red_and_green("this pivot", r, berry.pivot.to_array().map(tidy), 1.0, !own);
        if back || clicked.is_some() || typed.is_some() {
            let new = all.iter().map(|i| {
                let mut now = self.shown[*i].pivot;
                if back {
                    now = self.usual_pivot(*i);
                } else if let Some(side) = clicked {
                    let area = self.area(*i);
                    now = tidy_place(self.shown[*i].on_me(area.outside(area.half * side)));
                } else if let Some((half, to)) = typed {
                    now[half] = to;
                }
                (*i, now)
            });
            let new: Vec<_> = new.collect();
            let group = if typed.is_some() { "this pivot" } else { "" };
            self.later(move |e, g| e.write_pivots(g, group, &new));
        }

        let own = given(self, &["scale", "scalex", "scaley"]);
        let (r, back) = f.with_cross(&mut self.ui, "Scale", own);
        let (r, chain) = with_button(r, 19.0);
        if self.ui.over(r) {
            self.hint = "How big it is, sideways and up. 2 is twice as big, -1 is a mirror. In the script: scale, scalex and scaley".into();
        }
        if self.ui.over(chain) {
            self.hint = if self.scale_free { "Each side alone. Click to change both together" } else { "Both sides together. Click to change each side alone" }.into();
        }
        if self.ui.sign_button(chain, Some(Sign::Chain), "", if self.scale_free { Style::Ghost } else { Style::On }) {
            self.scale_free = !self.scale_free;
        }
        let new = self.red_and_green("this scale", r, [x, y], 0.1, !own);
        if back {
            let new = all.iter().map(|i| {
                let [all, wide, high, _] = self.usual_stretch(*i);
                (*i, [all, wide, high, self.shown[*i].local.stretch[3]])
            });
            let new: Vec<_> = new.collect();
            let message = format!("{what}: as big as all others");
            self.later(move |e, g| e.write_stretch(g, "", &message, &new, &[]));
        } else if let Some((half, to)) = new {
            let free = self.scale_free;
            let new = all.iter().map(|i| {
                let mut now = scene::both(self.shown[*i].local.stretch);
                let before = now[half];
                now[half] = to;
                if !free {
                    // The shape stays as it is.
                    now[1 - half] = if before == 0.0 { to } else { now[1 - half] * to / before };
                }
                (*i, [1.0, now[0], now[1], self.shown[*i].local.stretch[3]])
            });
            let new: Vec<_> = new.collect();
            let message = format!("{what}: {} = {}", if free { ["scalex", "scaley"][half] } else { "scale" }, number_text(to));
            self.later(move |e, g| e.write_stretch(g, "this scale", &message, &new, &[]));
        }

        let own = given(self, &["shear"]);
        let (r, back) = f.with_cross(&mut self.ui, "Shear", own);
        if self.ui.over(r) {
            self.hint = "How much it leans to the right, in degrees. In the script: shear".into();
        }
        let to = self.ui.number("this shear", r, berry.local.stretch[3], 5.0, !own);
        if back || to.is_some() {
            let new = all.iter().map(|i| {
                let [all, wide, high, _] = self.shown[*i].local.stretch;
                (*i, [all, wide, high, to.map_or(self.usual_stretch(*i)[3], |to| to.clamp(-MOST_SHEAR, MOST_SHEAR))])
            });
            let new: Vec<_> = new.collect();
            let message = format!("{what}: shear = {}", number_text(new[0].1[3]));
            self.later(move |e, g| e.write_stretch(g, "this shear", &message, &new, &[]));
        }
        self.tint_part(f, kind, &what);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lines_that_are_needed_are_written() {
        let usual = [1.0, 1.0, 1.0, 0.0];
        assert_eq!(lines(usual, [1.0, 2.0, 2.0, 0.0]), [Some(2.0), None, None, None]);
        assert_eq!(lines(usual, [2.0, 1.0, 1.5, 10.004]), [None, Some(2.0), Some(3.0), Some(10.0)]);
        assert_eq!(lines(usual, [0.5, 2.0, 2.0, 0.0]), [None; 4]);
        // All others of its kind are already bigger.
        let usual = [3.0, 1.0, 1.0, 5.0];
        assert_eq!(lines(usual, [1.0, 3.0, 3.0, 5.0]), [None; 4]);
        assert_eq!(lines(usual, [1.0, 1.0, 1.0, 0.0]), [Some(1.0), None, None, Some(0.0)]);
        assert_eq!(lines(usual, [1.0, 1.0, 2.0, 5.0]), [Some(1.0), None, Some(2.0), None]);
    }
}
