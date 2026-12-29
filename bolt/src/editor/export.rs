//! The Build window: it makes a finished game for Windows, browsers and Android out of the scripts.

use super::panel::Flow;
use super::*;
use crate::{android, pack, web};

/// What a finished game is for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Target {
    #[default]
    Windows,
    Web,
    Android,
    Play,
}

/// Which one, its sign, its name, the end of the file, and what it is good for.
pub const TARGETS: [(Target, Sign, &str, &str, &str); 4] = [
    (Target::Windows, Sign::Screen, "Windows", ".exe", "One file that friends can start with a double click. They need nothing else."),
    (Target::Web, Sign::World, "Web page", ".html", "One file that plays in a browser. Upload it, for example to itch.io, and friends only need the link."),
    (Target::Android, Sign::Phone, "Android", ".apk", "One file for Android phones and tablets. Send it to a phone and open it there. It needs no permissions."),
    (Target::Play, Sign::Phone, "Google Play", ".aab", "The file that Google Play wants. You upload it in the Google Play Console, and Google makes the apps for all phones."),
];

/// The window, and what it did last.
#[derive(Default)]
pub struct Build {
    pub open: bool,
    target: Target,
    /// The words about the last one, and its file if it worked.
    done: Option<(String, Option<PathBuf>)>,
    /// How high the right side was.
    high: f32,
    /// It closes after what is written in a field was taken.
    pub closing: bool,
}

const WIDE: f32 = 540.0;
const HIGH: f32 = 380.0;
const LEFT: f32 = 142.0;
const FOOT: f32 = 54.0;

impl Editor {
    /// Opens the window. Without a target it is the one from before.
    pub(super) fn open_build(&mut self, target: Option<Target>) {
        if self.page == Page::Home {
            return;
        }
        self.ui.leave_field();
        (self.menu, self.finder.open, self.settings, self.versions) = (None, false, None, None);
        (self.build.open, self.build.closing, self.build.done, self.open.list) = (true, false, None, None);
        self.build.target = target.unwrap_or(self.build.target);
    }

    /// The window in front of the page.
    pub(super) fn show_build(&mut self) {
        let size = self.ui.size;
        let (wide, high) = (WIDE.min(size.x - 16.0), HIGH.min(size.y - 16.0));
        let all = Rect::new(((size.x - wide) * 0.5).round(), ((size.y - high) * 0.42).round(), wide, high);
        self.ui.darken_texts();
        self.ui.cover_texts(all);
        self.ui.rect(Rect { at: Vec2::ZERO, size }, [10, 11, 10, 190]);
        self.ui.framed(all, PANEL, LIT);
        let left = Rect::new(all.at.x + 1.0, all.at.y + 1.0, LEFT, high - 2.0);
        self.ui.round(left, DEEP, ROUND);
        let target = self.build.target;
        let (_, sign, name, _, help) = TARGETS[target as usize];
        let x = left.end().x + 20.0;
        let foot = Rect::new(left.end().x, all.end().y - FOOT, all.end().x - left.end().x - 1.0, FOOT - 1.0);

        // First the fields: a click on anything else takes what is written there.
        const AWAY: Vec2 = Vec2::splat(-9999.0);
        let r = Rect::new(x, all.at.y + 36.0, all.end().x - x - 16.0, foot.at.y - all.at.y - 40.0);
        let closes = std::mem::take(&mut self.build.closing);
        let (mouse, press) = (self.ui.mouse, self.ui.press);
        let inside = r.has(mouse) && !closes;
        if !inside {
            (self.ui.mouse, self.ui.press) = (AWAY, if closes { Some(AWAY) } else { press.map(|_| AWAY) });
        }
        let down = self.ui.scroll("build", r, self.build.high);
        self.ui.only_in(r);
        let mut f = Flow { x, y: r.at.y - down, wide: r.size.x - 10.0 };
        let top = f.y;
        f.y += self.ui.lines(help, f.x, f.y + 4.0, SMALL, f.wide, DIM) + 12.0;

        // The picture of the game next to its words.
        const PICTURE: f32 = 48.0;
        let game = self.program().game.clone();
        let bed = Rect::new(f.x, f.y + 1.0, PICTURE, PICTURE);
        self.ui.framed(bed, DEEP, LINE);
        let file = game.icon.as_ref().map_or(crate::files::ICON, |i| i.1.as_str());
        match self.thumbs.get(file).and_then(|t| t.icon) {
            Some(icon) => self.ui.icon(bed.shrink(4.0), icon, [255; 4]),
            None => self.ui.sign(sign, bed.middle().x, bed.middle().y, false, FAINT),
        }
        let start = f.x;
        (f.x, f.wide) = (f.x + PICTURE + 14.0, f.wide - PICTURE - 14.0);
        self.title_field(&mut f, "build title");
        self.words_part(&mut f, "build");
        (f.wide, f.x) = (f.wide + PICTURE + 14.0, start);
        f.y += 6.0;

        for (warns, text) in self.build_notes(target) {
            self.ui.round(Rect::new(f.x, f.y + 3.0, 3.0, 9.0), if warns { settings::WARN } else { LIT }, 1.0);
            f.y += self.ui.lines(&text, f.x + 10.0, f.y, TINY, f.wide - 10.0, if warns { TEXT } else { DIM }) + 6.0;
        }
        if matches!(target, Target::Android | Target::Play) {
            let r = f.row(20.0);
            if self.ui.sign_button(Rect::new(r.at.x + 10.0, r.at.y, 150.0, 20.0), Some(Sign::Folder), "Folder with your keys", Style::Plain) {
                own_folder().iter().for_each(|f| show_folder(f));
            }
        }
        self.ui.free();
        self.build.high = f.y - top;
        if !inside {
            (self.ui.mouse, self.ui.press) = (mouse, press);
        }
        if closes {
            self.build.open = false;
            self.ui.leave_field();
        }

        self.ui.strong("Build", left.at.x + 14.0, left.at.y + 19.0, 13.0, TEXT, Align::Left);
        for (i, (target, sign, name, end, _)) in TARGETS.into_iter().enumerate() {
            let r = Rect::new(left.at.x + 6.0, left.at.y + 36.0 + i as f32 * 25.0, LEFT - 12.0, 22.0);
            if self.ui.row(r, Some(sign), name, self.build.target == target) && self.build.target != target {
                self.ui.leave_field();
                (self.build.target, self.build.done) = (target, None);
            }
            self.ui.text(end, r.end().x - 7.0, r.middle().y, TINY, FAINT, Align::Right);
        }
        if self.ui.row(Rect::new(left.at.x + 6.0, left.end().y - 30.0, LEFT - 12.0, 22.0), Some(Sign::Settings), "Project settings", false) {
            self.build.open = false;
            self.ui.leave_field();
            self.open_project();
            return;
        }
        self.ui.strong(name, x, all.at.y + 20.0, 13.0, TEXT, Align::Left);
        let cross = Rect::new(all.end().x - 28.0, all.at.y + 8.0, 20.0, 20.0);
        let away = self.ui.press.is_some() && !all.has(self.ui.mouse);
        if self.ui.sign_button(cross, Some(Sign::Cross), "", Style::Ghost) || away {
            self.build.open = false;
            self.ui.leave_field();
            return;
        }

        self.ui.rect(Rect::new(foot.at.x, foot.at.y, foot.size.x, 1.0), LINE);
        let button = Rect::new(foot.end().x - 96.0, foot.at.y + 15.0, 80.0, 24.0);
        if self.ui.sign_button(button, Some(Sign::Package), "Build", Style::Main) {
            self.later(move |e, g| e.make(g, target));
        }
        let mut room = button.at.x - x - 10.0;
        if let Some((words, file)) = self.build.done.clone() {
            if let Some(file) = &file {
                let show = Rect::new(button.at.x - 70.0, button.at.y, 62.0, 24.0);
                room -= 72.0;
                let web = target == Target::Web;
                if self.ui.sign_button(show, None, if web { "Try it" } else { "Show it" }, Style::Plain) {
                    let page = std::path::absolute(file).unwrap_or(file.clone());
                    if web { home::show_page(&page.to_string_lossy()) } else { self.open_folder() }
                }
            }
            let color = if file.is_some() { LEMON_SOFT } else { settings::WARN };
            self.ui.only_in(foot);
            self.ui.lines(&words, x, foot.at.y + 13.0, TINY, room, color);
            self.ui.free();
        }
    }

    /// What is good to know before this game is made. True is something that could be better.
    fn build_notes(&self, target: Target) -> Vec<(bool, String)> {
        let program = self.program();
        let mut all = Vec::new();
        if self.broken.is_some() {
            all.push((true, "A script has a mistake. Correct it first.".into()));
        }
        if target == Target::Windows {
            return all;
        }
        if program.kinds.iter().any(|k| matches!(k.picture, boltberry_script::Picture::Video(_))) {
            all.push((true, format!("{}.", web::NO_VIDEOS)));
        }
        if program.game.phone.is_empty() {
            let what = if target == Target::Web { "On a phone it has" } else { "It has" };
            all.push((true, format!("{what} no buttons for fingers yet. Choose them in Project settings, \"On a phone\".")));
        }
        if target == Target::Play {
            all.push((false, "Google Play wants a higher version with every upload, like 1.1 after 1.0.".into()));
        }
        if matches!(target, Target::Android | Target::Play) {
            all.push((false, format!("It is signed with your own key, {}. Keep a copy of it, and give it to nobody.", android::key_name(target == Target::Play))));
        }
        all
    }

    /// Makes the game, and says in the window how it went.
    fn make(&mut self, engine: &mut Engine, target: Target) {
        if !self.ready_to_export(engine) {
            self.build.done = Some(("First correct the mistake in the script".into(), None));
            return;
        }
        let place = &self.play.place;
        let made = match target {
            Target::Windows => pack::export(place, None).map(|file| web::Made { size: std::fs::metadata(&file).map_or(0, |m| m.len() as usize), file, videos: false }),
            Target::Web => web::export(place, None),
            Target::Android => android::export(android::Kind::Apk, place, None),
            Target::Play => android::export(android::Kind::Aab, place, None),
        };
        self.build.done = Some(match made {
            Ok(made) => (format!("{} ({}) is in your game's folder now", self.name_of(&made.file), made.size()), Some(made.file)),
            Err(e) => (in_one_line(&e), None),
        });
        self.message = self.build.done.iter().map(|d| d.0.clone()).collect();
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
}

fn in_one_line(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines.join("  ")
}
