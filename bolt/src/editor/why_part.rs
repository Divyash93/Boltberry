//! The answer to "Why?" in a held game: click a berry, and see which lines changed it last.

use crate::world::lens::Half;
use super::held::{HIGH, OLD_WAY};
use super::*;
use crate::why::{Cause, Change, Watch};
use boltberry_script::At;

/// How high this part is, below the script.
const TALL: f32 = 216.0;
const LINE_HIGH: f32 = 19.0;
/// How many seconds it looks back for a berry, and for berries that are gone.
const BACK: [f32; 2] = [20.0, 4.0];
/// Wait until the time stands still, so moving through it stays quick.
const WAIT: f32 = 0.12;

pub(super) struct Why {
    pub open: bool,
    pub berry: Option<Berry>,
    /// The kind and place of the berry, to find it again after a change of the script.
    known: Option<(String, Vec2)>,
    /// For which moment and version of the game the answer is.
    asked: Option<(u64, u32, Option<Berry>)>,
    wait: f32,
    pub answer: Option<(Watch, f32)>,
}

impl Default for Why {
    fn default() -> Self {
        Self { open: true, berry: None, known: None, asked: None, wait: 0.0, answer: None }
    }
}

impl Why {
    /// Nothing is asked yet.
    pub fn closed_or_not(open: bool) -> Self {
        Self { open, ..Self::default() }
    }
}

/// One line of the answer.
struct Row {
    name: String,
    text: String,
    cause: Cause,
    /// When it happened, and which moment shows it.
    frame: u64,
    show: u64,
    place: Option<Vec2>,
}

impl Editor {
    pub(super) fn why_high(&self) -> f32 {
        if self.held.script && self.held.why.open { TALL.min(self.ui.size.y * 0.45) } else { 0.0 }
    }

    /// The berry in front at this point of the window.
    fn berry_at(&self, engine: &Engine, mouse: Vec2) -> Option<(Berry, String, Vec2)> {
        let world = self.play.world.as_ref()?;
        let s = self.ui.scale;
        let half = Half::Screen(self.held_eye(1).world(mouse * s));
        let mut found: Option<(f32, _)> = None;
        for (info, kind) in world.program().kinds.iter().zip(world.kinds()) {
            // One wants what is in the picture, and not the half of the window that shows it.
            if info.lens.as_ref().is_some_and(|l| l.fills.is_some()) {
                continue;
            }
            let eye = self.held_eye_of(info, half);
            let place = eye.world(mouse * s);
            let table = engine.berries.table(*kind);
            // Small things can be clicked too.
            let half = (Vec2::from(info.size).abs() * 0.5).max(Vec2::splat(5.0 * s / eye.zoom));
            for row in 0..table.len() {
                let [x, y, z, angle] = [X, Y, Z, ANGLE].map(|c| table.column(c)[row]);
                let away = Vec2::from_angle(-angle.to_radians()).rotate(place - Vec2::new(x, y));
                let front = z + info.fixed as usize as f32 * 10000.0;
                if away.abs().cmple(half).all()
                    && found.as_ref().is_none_or(|f| f.0 <= front)
                    && let Some(berry) = engine.berries.name(*kind, row)
                {
                    found = Some((front, (berry, info.name.clone(), Vec2::new(x, y))));
                }
            }
        }
        found.map(|f| f.1)
    }

    /// Clicks in the game, and new answers. Call this before anything is drawn.
    pub(super) fn ask_why(&mut self, engine: &mut Engine, dt: f32) {
        let Some(at) = self.play.tape().map(|t| t.at) else { return };
        let game = self.game_place();
        if self.ui.pressed(game) && self.ui.mouse.y > HIGH {
            let hit = self.berry_at(engine, self.ui.mouse);
            if hit.is_some() {
                (self.held.script, self.held.why.open) = (true, true);
            }
            let why = &mut self.held.why;
            why.berry = hit.as_ref().map(|h| h.0);
            why.known = hit.map(|h| (h.1, h.2));
            why.wait = 0.0;
        }
        let made = self.play.made;
        let busy = self.held.drags || self.play.watches() || self.try_in.is_some();
        let why = &mut self.held.why;
        if !why.open || busy {
            return;
        }
        let old = why.asked;
        if old.is_some_and(|o| o.1 != made)
            && let (Some((name, place)), Some(world)) = (&why.known, &self.play.world)
        {
            // The script was changed, so every berry has another name now.
            let kind = world.program().kinds.iter().position(|k| k.name == *name).map(|i| world.kinds()[i]);
            why.berry = kind.and_then(|kind| {
                let table = engine.berries.table(kind);
                let far = |row: usize| place.distance_squared(Vec2::new(table.column(X)[row], table.column(Y)[row]));
                let near = (0..table.len()).min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
                engine.berries.name(kind, near)
            });
        }
        let now = (at, made, why.berry);
        if old == Some(now) {
            why.wait = WAIT;
            return;
        }
        why.wait -= dt;
        if why.wait > 0.0 {
            return;
        }
        let berry = why.berry;
        let answer = self.play.why(engine, berry, BACK[berry.is_none() as usize]);
        // The game was put together again if it had to go back over a change.
        let why = &mut self.held.why;
        (why.answer, why.asked, why.wait) = (answer, Some((at, self.play.made, berry)), WAIT);
        if let (Some(berry), Some(known)) = (berry, &mut why.known)
            && let Some(row) = engine.berries.row(berry)
        {
            let table = engine.berries.table(berry.kind());
            known.1 = Vec2::new(table.column(X)[row], table.column(Y)[row]);
        }
    }

    fn why_rows(&self) -> Vec<Row> {
        let (Some((watch, _)), Some(world)) = (&self.held.why.answer, &self.play.world) else { return Vec::new() };
        let program = world.program();
        let kind = watch.berry.and_then(|b| world.kinds().iter().position(|k| *k == b.kind()));
        let Some(kind) = kind else {
            let gone = watch.gone.iter().rev();
            return gone
                .take(40)
                .map(|g| Row {
                    name: program.kinds[g.kind].name.clone(),
                    text: "removed".into(),
                    cause: g.cause,
                    frame: g.frame,
                    show: g.frame,
                    place: Some(g.place),
                })
                .collect();
        };
        let mut rows = Vec::new();
        let names = program.kinds[kind].columns.iter().map(|c| c.0.as_str());
        // What was changed last comes first.
        let mut lists: Vec<(&str, (&Vec<Change>, &Option<Change>))> = names.zip(watch.last.iter().zip(&watch.lines)).filter(|(n, l)| !n.contains(' ') && !l.0.is_empty()).collect();
        lists.sort_by_key(|(_, l)| std::cmp::Reverse(l.0[0].frame));
        // Short, but still as exact as it can be seen.
        let number = |n: f32| number_text(if n.abs() >= 100.0 { (n * 10.0).round() / 10.0 } else { n });
        for (name, (list, line)) in lists {
            let words = program.kinds[kind].columns.iter().position(|c| c.0 == name).is_some_and(|c| program.kinds[kind].is_text(c));
            let number = |n: f32| if words { format!("\"{}\"", boltberry_script::words_of(n)) } else { number(n) };
            // The engine goes on with what a line began, for example when something jumps and falls.
            let line = line.as_ref().filter(|l| !list.contains(l));
            for (i, c) in list.iter().chain(line).enumerate() {
                rows.push(Row {
                    name: if i == 0 { name.into() } else { String::new() },
                    text: format!("{} → {}", number(c.old), number(c.new)),
                    cause: c.cause,
                    frame: c.frame,
                    show: c.frame + 1,
                    place: None,
                });
            }
        }
        if let Some((frame, by)) = watch.made {
            rows.push(Row { name: "made".into(), text: String::new(), cause: Cause::Line(by), frame, show: frame + 1, place: None });
        }
        rows
    }

    /// Marks in the game: the berry that is asked about, or where others were removed.
    pub(super) fn draw_why(&mut self, engine: &Engine) {
        if !self.held.why.open || !self.held.script {
            return;
        }
        let (Some(world), s) = (self.play.world.as_ref(), self.ui.scale) else { return };
        let on_screen = |eye: Eye, p: Vec2| eye.pixel(p) / s;
        let room = Rect::new(0.0, HIGH, self.script_side().at.x, self.ui.size.y - HIGH);
        if let Some(berry) = self.held.why.berry {
            let Some(row) = engine.berries.row(berry) else { return };
            let Some(info) = world.kinds().iter().position(|k| *k == berry.kind()).map(|i| &world.program().kinds[i]) else { return };
            let table = engine.berries.table(berry.kind());
            let [x, y, angle] = [X, Y, ANGLE].map(|c| table.column(c)[row]);
            let eye = self.held_eye_of(info, Half::World(Vec2::new(x, y)));
            let half = Vec2::from(info.size).abs() * 0.5 + 3.0 * s / eye.zoom;
            let turn = Vec2::from_angle(angle.to_radians());
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(a, b)| on_screen(eye, Vec2::new(x, y) + turn.rotate(half * Vec2::new(a, b))));
            self.ui.only_in(room);
            for i in 0..4 {
                self.ui.line(corners[i], corners[(i + 1) % 4], 1.5, LEMON);
            }
            self.ui.free();
            return;
        }
        let gone: Vec<Vec2> = self.why_rows().iter().filter_map(|r| r.place).map(|p| on_screen(self.held_look(Half::World(p)), p)).collect();
        self.ui.only_in(room);
        for (i, p) in gone.into_iter().enumerate() {
            let color = if self.held.why_over == Some(i) { LEMON } else { OLD_WAY };
            let d = 4.0;
            self.ui.line(p - d, p + d, 1.5, color);
            self.ui.line(p + Vec2::new(-d, d), p + Vec2::new(d, -d), 1.5, color);
        }
        self.ui.free();
    }

    /// The part below the script.
    pub(super) fn why_part(&mut self, r: Rect) {
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(r.at.x, r.at.y, r.size.x, 1.0), LINE);
        let (left, right) = (r.at.x + 10.0, r.end().x - 10.0);
        let y = r.at.y + 15.0;
        let why = &self.held.why;
        let name = why.berry.and(why.known.as_ref()).map(|k| k.0.clone());
        let far = why.answer.as_ref().map_or(0.0, |a| a.1);
        self.ui.sign(Sign::Search, left + 6.0, y, true, LEMON);
        let title = name.as_ref().map_or("Why?".into(), |n| format!("Why is {n} like this?"));
        self.ui.strong(&title, left + 18.0, y, SMALL, TEXT, Align::Left);
        if name.is_some() && self.ui.sign_button(Rect::new(right - 17.0, y - 9.0, 18.0, 18.0), Some(Sign::Cross), "", Style::Ghost) {
            (self.held.why.berry, self.held.why.known) = (None, None);
        }
        let rows = self.why_rows();
        let list = Rect::new(r.at.x, r.at.y + 28.0, r.size.x, r.size.y - 28.0);
        if name.is_none() {
            self.ui.text("Click a berry in the game", right, y, TINY, DIM, Align::Right);
        }
        self.held.why_over = None;
        if rows.is_empty() {
            let text = match (&name, &self.held.why.answer) {
                (_, None) => "One moment ...".to_string(),
                _ if far < 0.005 => "The script was changed here. Let the game go on, then ask again.".to_string(),
                (Some(_), _) => format!("Nothing changed it in the last {far:.1} seconds."),
                (None, _) => format!("Nothing was removed in the last {far:.1} seconds."),
            };
            return self.ui.text(&text, left, list.at.y + 9.0, SMALL, DIM, Align::Left);
        }
        let Some((program, paths)) = self.play.version().map(|v| (v.program.clone(), v.paths.clone())) else { return };
        let Some(tape) = self.play.tape() else { return };
        let ago: Vec<f32> = rows.iter().map(|row| tape.seconds(row.frame + 1, tape.at)).collect();
        let down = self.ui.scroll("why", list, rows.len() as f32 * LINE_HIGH + 6.0);
        self.ui.only_in(list);
        for (i, row) in rows.into_iter().enumerate() {
            let place = Rect::new(r.at.x + 4.0, list.at.y + i as f32 * LINE_HIGH - down, r.size.x - 12.0, LINE_HIGH);
            if place.end().y < list.at.y || place.at.y > list.end().y {
                continue;
            }
            let over = self.ui.over(place) && list.has(self.ui.mouse);
            let (at, words) = match row.cause {
                Cause::Line(at) | Cause::Glide(Some(at)) if at.line > 0 => (Some(at), program.line(at).to_string()),
                Cause::Physics => (None, "physics: speed, gravity and what it hits".into()),
                Cause::Glide(_) => (None, "it glides".into()),
                Cause::Chase => (None, "it chases something".into()),
                Cause::Menu => (None, "the menu".into()),
                Cause::Corner => (None, "it is fixed on the screen".into()),
                Cause::Parent => (None, "the berry that it sticks to".into()),
                Cause::Level => (None, "another level began".into()),
                Cause::Far => (None, "it was too far away".into()),
                Cause::Looks | Cause::Line(_) => (None, "the engine".into()),
            };
            if over {
                self.held.why_over = Some(i);
                self.ui.round(place, BUTTON, ROUND);
            }
            let y = place.middle().y;
            let name = self.ui.fit(&row.name, SMALL, 58.0);
            self.ui.text(&name, left, y, SMALL, TEXT, Align::Left);
            let text = self.ui.fit(&row.text, SMALL, 92.0);
            self.ui.text(&text, left + 62.0, y, SMALL, DIM, Align::Left);
            let time = Rect::new(right - 48.0, place.at.y, 48.0, LINE_HIGH);
            let start = left + 160.0;
            if let Some(at) = at {
                self.ui.text(&at.line.to_string(), start + 18.0, y, TINY, FAINT, Align::Right);
            }
            let words = self.ui.fit(&words, SMALL, time.at.x - start - 28.0);
            let color = if at.is_none() { DIM } else if over { LEMON } else { TEXT };
            self.ui.text(&words, start + 25.0, y, SMALL, color, Align::Left);
            let on_time = over && self.ui.over(time);
            let when = if ago[i] < 0.005 { "now".into() } else { format!("-{:.2} s", ago[i]) };
            self.ui.text(&when, time.end().x - 4.0, y, TINY, if on_time { LEMON } else { FAINT }, Align::Right);
            if over && self.ui.pressed(place) {
                if on_time {
                    let show = row.show;
                    self.later(move |e, g| e.play.show_moment(g, show));
                } else if let Some(at) = at {
                    self.show_line(at, paths.get(at.file).cloned(), program.line(at).to_string());
                }
            }
        }
        self.ui.free();
    }

    /// Opens the script at this line. It may be somewhere else now, if the script was changed since.
    fn show_line(&mut self, at: At, path: Option<PathBuf>, words: String) {
        let Some((path, text)) = path.and_then(|p| self.book.texts.get(&p).map(|t| (p, t.clone()))) else { return };
        let wanted = at.line - 1;
        let same = text.lines().enumerate().filter(|(_, l)| l.trim() == words).map(|(i, _)| i);
        let line = same.min_by_key(|i| i.abs_diff(wanted)).unwrap_or(wanted);
        self.later(move |e, _| e.code.open(path, &text, line));
    }
}
