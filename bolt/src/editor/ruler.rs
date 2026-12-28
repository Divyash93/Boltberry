//! The rulers along the scene, its grid and the two axes, and how close one looks.

use super::*;

/// How wide the rulers are.
pub const RULER: f32 = 16.0;
/// Sideways is red, and up is green, as for the arrows.
pub const ACROSS: Color = [240, 104, 92, 255];
pub const UPWARDS: Color = [104, 196, 116, 255];

/// Steps that are easy to read: 1, 2 or 5 with zeros. The big ones have a number, and are at least
/// `far` apart when one unit is `zoom` big. Gives back also the small ones between them.
pub fn steps(zoom: f32, far: f32) -> (f32, f32) {
    let least = far / zoom.max(1e-6);
    let ten = 10f32.powf(least.log10().floor());
    let (big, parts) = [(1.0, 5.0), (2.0, 4.0), (5.0, 5.0), (10.0, 5.0)].into_iter().find(|(n, _)| n * ten >= least * 0.999).unwrap_or((10.0, 5.0));
    (big * ten, big * ten / parts)
}

impl Editor {
    /// Where the lines of the grid are: the big and the small steps.
    pub(super) fn grid_steps(&self) -> (f32, f32) {
        let zoom = self.eye().zoom / self.ui.scale;
        let (big, small) = steps(zoom, 64.0);
        // The grid that berries line up with is the one to see, if there is room for it.
        if self.snap() * zoom > 5.0 { (big.max(self.snap() * 5.0), self.snap()) } else { (big, small) }
    }

    /// How much room the rulers take.
    pub(super) fn ruler(&self) -> f32 {
        if self.desk.rulers { RULER } else { 0.0 }
    }

    /// The step that berries line up with. 0 is none.
    pub(super) fn snap(&self) -> f32 {
        self.desk.snap as f32
    }

    pub(super) fn rulers(&mut self) {
        if !self.desk.rulers {
            return;
        }
        let area = self.work_area();
        let eye = self.eye();
        let s = self.ui.scale;
        let (big, small) = steps(eye.zoom / s, 64.0);
        let top = Rect::new(area.at.x, area.at.y - RULER, area.size.x, RULER);
        let left = Rect::new(area.at.x - RULER, area.at.y, RULER, area.size.y);
        let corner = Rect::new(left.at.x, top.at.y, RULER, RULER);
        for r in [top, left, corner] {
            self.ui.rect(r, PANEL);
        }
        let (low, high) = (eye.world(Vec2::new(area.at.x, area.end().y) * s), eye.world(Vec2::new(area.end().x, area.at.y) * s));
        let is_big = |n: f32| (n / big - (n / big).round()).abs() < 0.01;
        let is_half = |n: f32| (n / big * 2.0 - (n / big * 2.0).round()).abs() < 0.01;
        let long = |n: f32| if is_big(n) { RULER } else if is_half(n) { 7.0 } else { 4.0 };
        let tick = |n: f32| if is_big(n) { FAINT } else { LIT };

        self.ui.only_in(top);
        for i in (low.x / small).floor() as i64..=(high.x / small).ceil() as i64 {
            let n = i as f32 * small;
            let x = eye.pixel(Vec2::new(n, 0.0)).x / s;
            self.ui.rect(Rect::new(x, top.end().y - long(n), 1.0, long(n)), tick(n));
            if is_big(n) {
                self.ui.text(&number_text(n), x + 3.0, top.at.y + 6.0, TINY, DIM, Align::Left);
            }
        }
        self.ui.only_in(left);
        for i in (low.y / small).floor() as i64..=(high.y / small).ceil() as i64 {
            let n = i as f32 * small;
            let y = eye.pixel(Vec2::new(0.0, n)).y / s;
            self.ui.rect(Rect::new(left.end().x - long(n), y, long(n), 1.0), tick(n));
            if is_big(n) {
                // One sign below the other, so nobody has to turn their head.
                for (k, c) in number_text(n).chars().enumerate() {
                    self.ui.text(&c.to_string(), left.at.x + 5.5, y + 7.0 + k as f32 * 8.5, TINY, DIM, Align::Center);
                }
            }
        }
        self.ui.free();
        // Where the mouse is.
        let mouse = self.ui.mouse;
        if area.has(mouse) {
            self.ui.rect(Rect::new(mouse.x, top.at.y, 1.0, RULER), LEMON);
            self.ui.rect(Rect::new(left.at.x, mouse.y, RULER, 1.0), LEMON);
        }
        self.ui.rect(Rect::new(corner.at.x, top.end().y - 1.0, RULER + top.size.x, 1.0), LINE);
        self.ui.rect(Rect::new(left.end().x - 1.0, corner.at.y, 1.0, RULER + left.size.y), LINE);
        self.ui.take_pressed(top);
        self.ui.take_pressed(left);
        if self.ui.over(corner) {
            self.hint = "See everything (Home)".into();
        }
        if self.ui.sign_button(corner, None, "", Style::Ghost) {
            self.see_everything();
        }
    }

    pub(super) fn see_everything(&mut self) {
        (self.look, self.closer) = (Vec2::ZERO, 1.0);
    }

    /// How close one looks, right of the tools. `at` is its top left corner.
    pub(super) fn zoom_row(&mut self, at: Vec2) {
        const HIGH: f32 = 19.0;
        let zoom = self.eye().zoom / self.ui.scale;
        let bed = Rect::new(at.x, at.y, 114.0, HIGH + 4.0);
        self.ui.framed(bed, PANEL, LINE);
        let r = |x: f32, wide: f32| Rect::new(at.x + 2.0 + x, at.y + 2.0, wide, HIGH);
        let percent = format!("{}%", if zoom < 0.1 { number_text(zoom * 100.0) } else { format!("{:.0}", zoom * 100.0) });
        for (r, sign, text, help, i) in [
            (r(0.0, 21.0), Some(Sign::Scene), "", "See everything (Home)", 0),
            (r(23.0, 21.0), Some(Sign::Minus), "", "Farther away. The mouse wheel does it too", 1),
            (r(44.0, 45.0), None, percent.as_str(), "Click for 100%: as big as in the script", 2),
            (r(89.0, 21.0), Some(Sign::Plus), "", "Closer. The mouse wheel does it too", 3),
        ] {
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if self.ui.sign_button(r, sign, text, Style::Ghost) {
                match i {
                    0 => self.see_everything(),
                    1 => self.closer /= 1.25,
                    2 => self.closer /= zoom,
                    _ => self.closer *= 1.25,
                }
                self.closer = self.closer.clamp(0.02, 50.0);
            }
        }
        self.ui.take_pressed(bed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_easy_to_read() {
        assert_eq!(steps(1.0, 64.0), (100.0, 20.0));
        assert_eq!(steps(0.239, 64.0), (500.0, 100.0));
        assert_eq!(steps(4.0, 64.0), (20.0, 5.0));
        for i in 1..400 {
            let zoom = i as f32 * 0.05;
            let (big, small) = steps(zoom, 64.0);
            assert!(big * zoom >= 63.0 && big * zoom < 165.0 && small < big, "{zoom}: {big}");
        }
        assert!(steps(0.0, 64.0).0.is_finite());
    }
}
