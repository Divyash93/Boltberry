//! The button that makes a finished game out of the scripts.

use super::*;
use crate::pack;

impl Editor {
    /// One line of the game's settings.
    pub(super) fn export_button(&mut self, r: Rect) {
        if self.ui.sign_button(r, Some(Sign::Screen), "Make a game file (.exe)", Style::Plain) {
            self.later(|e, g| e.export(g));
        }
        if self.ui.over(r) {
            self.hint = "One file that friends can start with a double click. They need nothing else".into();
        }
    }

    fn export(&mut self, engine: &mut Engine) {
        self.ui.leave_field();
        self.load(engine);
        self.save();
        if self.broken.is_some() {
            self.message = "First correct the mistake in the script".into();
            return;
        }
        self.message = match pack::export(&self.play.place, None) {
            Ok(file) => format!("{} is in your game's folder now. Give it to your friends", self.name_of(&file)),
            Err(e) => {
                let lines: Vec<_> = e.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                format!("No game file. {}", lines.join("  "))
            }
        };
    }
}
