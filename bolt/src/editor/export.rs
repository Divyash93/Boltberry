//! The buttons that make a finished game out of the scripts.

use super::*;
use crate::{android, pack, web};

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

    /// The same for browsers. When the page is there, it can be tried at once.
    pub(super) fn web_button(&mut self, mut r: Rect) {
        const TRY: f32 = 44.0;
        if let Some(page) = self.web_page.clone().filter(|p| p.starts_with(self.folder())) {
            r.size.x -= TRY + 6.0;
            let small = Rect::new(r.end().x + 6.0, r.at.y, TRY, r.size.y);
            if self.ui.sign_button(small, None, "Try it", Style::Plain) {
                let page = std::path::absolute(&page).unwrap_or(page);
                home::show_page(&page.to_string_lossy());
            }
            if self.ui.over(small) {
                self.hint = "Opens the page in your browser".into();
            }
        }
        if self.ui.sign_button(r, Some(Sign::Screen), "Make a web page (.html)", Style::Plain) {
            self.later(|e, g| e.export_web(g));
        }
        if self.ui.over(r) {
            self.hint = "One file that plays in a browser. Upload it, for example to itch.io, and friends only need the link".into();
        }
    }

    pub(super) fn android_button(&mut self, r: Rect) {
        if self.ui.sign_button(r, Some(Sign::Screen), "Make an Android app (.apk)", Style::Plain) {
            self.later(|e, g| e.export_android(g));
        }
        if self.ui.over(r) {
            self.hint = "One file for Android phones and tablets. Send it to a phone and open it there. It needs no permissions".into();
        }
    }

    /// Saves everything. False if the game has a mistake.
    fn ready_to_export(&mut self, engine: &mut Engine) -> bool {
        self.ui.leave_field();
        self.load(engine);
        self.save();
        if self.broken.is_some() {
            self.message = "First correct the mistake in the script".into();
        }
        self.broken.is_none()
    }

    pub(super) fn export(&mut self, engine: &mut Engine) {
        if !self.ready_to_export(engine) {
            return;
        }
        self.message = match pack::export(&self.play.place, None) {
            Ok(file) => format!("{} is in your game's folder now. Give it to your friends", self.name_of(&file)),
            Err(e) => format!("No game file. {}", in_one_line(&e)),
        };
    }

    pub(super) fn export_web(&mut self, engine: &mut Engine) {
        if !self.ready_to_export(engine) {
            return;
        }
        self.message = match web::export(&self.play.place, None) {
            Ok(made) => {
                let more = if made.videos { web::NO_VIDEOS } else { "Upload it as it is, and friends only need the link" };
                let message = format!("{} ({}) is in your game's folder now. {more}", self.name_of(&made.file), made.size());
                self.web_page = Some(made.file);
                message
            }
            Err(e) => format!("No web page. {}", in_one_line(&e)),
        };
    }

    pub(super) fn export_android(&mut self, engine: &mut Engine) {
        if !self.ready_to_export(engine) {
            return;
        }
        self.message = match android::export(&self.play.place, None) {
            Ok(made) => {
                let more = if made.videos { web::NO_VIDEOS } else if self.program().game.phone.is_empty() {
                    "It has no buttons for fingers yet: see \"On a phone\" in Project settings"
                } else {
                    "Send it to an Android phone and open it there"
                };
                format!("{} ({}) is in your game's folder now. {more}", self.name_of(&made.file), made.size())
            }
            Err(e) => format!("No Android app. {}", in_one_line(&e)),
        };
    }
}

fn in_one_line(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.join("  ")
}
