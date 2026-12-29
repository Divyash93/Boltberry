//! Tabs that can be pulled out of the editor into windows of their own, for example on another screen,
//! and put back. Only if the settings allow it. For the editor, such a window is more space to the right
//! of its own window, so all parts work there in the same way.

use super::drawer::{TABS, Tab};
use super::*;

/// Between the end of one window and the beginning of the next one, in points. Nothing is there.
const APART: f32 = 400.0;
/// How far a tab is pulled until it comes off.
const FAR: f32 = 26.0;
/// How high the line with the tab is.
pub const HEAD: f32 = 25.0;

/// What can be pulled out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// The list on the left side.
    List,
    /// The right side.
    Side,
    Low(Tab),
}

pub const PARTS: [Part; 6] = [Part::List, Part::Side, Part::Low(Tab::Files), Part::Low(Tab::Mistakes), Part::Low(Tab::Moves), Part::Low(Tab::States)];

impl Part {
    fn id(self) -> u32 {
        PARTS.iter().position(|p| *p == self).unwrap_or(0) as u32
    }

    fn look(self) -> (Sign, &'static str) {
        match self {
            Part::List => (Sign::Body, "Berries"),
            Part::Side => (Sign::Values, "Settings"),
            Part::Low(tab) => TABS.iter().find(|t| t.0 == tab).map_or((Sign::File, ""), |t| (t.1, t.2)),
        }
    }

    pub fn name(self) -> &'static str {
        self.look().1
    }

    /// How big its first window is, in points.
    fn size(self) -> [f32; 2] {
        match self {
            Part::List => [240.0, 640.0],
            Part::Side => [280.0, 640.0],
            Part::Low(_) => [820.0, 320.0],
        }
    }
}

/// A part that was pulled out once, and where its window was last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dock {
    pub part: Part,
    pub out: bool,
    pub place: Option<Place>,
}

/// A tab that the mouse holds.
pub struct Pull {
    part: Part,
    from: Vec2,
    /// It came off, and its window follows the mouse.
    flies: bool,
}

impl Editor {
    /// Is this part in a window of its own?
    pub(super) fn is_out(&self, part: Part) -> bool {
        self.desk.pull && self.desk.docks.iter().any(|d| d.part == part && d.out)
    }

    /// The window of this part, if it is there already.
    pub(super) fn window_of(&self, part: Part) -> Option<Rect> {
        self.ui.others.iter().find(|w| w.0 == part.id()).map(|w| w.1)
    }

    fn dock(&mut self, part: Part) -> &mut Dock {
        let docks = &mut self.desk.docks;
        let i = docks.iter().position(|d| d.part == part).unwrap_or_else(|| {
            docks.push(Dock { part, out: false, place: None });
            docks.len() - 1
        });
        &mut docks[i]
    }

    pub(super) fn put_back(&mut self, part: Part) {
        self.dock(part).out = false;
        if let Part::Low(tab) = part {
            self.desk.tab = Some(tab);
        }
        self.message = format!("{} is back in its place", part.name());
        self.desk.save();
    }

    pub(super) fn all_back(&mut self) {
        self.desk.docks.iter_mut().for_each(|d| d.out = false);
        self.desk.save();
    }

    /// Lets tabs be pulled out, or puts all of them back and keeps them there.
    pub(super) fn switch_pull(&mut self) {
        self.desk.pull = !self.desk.pull;
        self.message = if self.desk.pull { "Now drag a tab, like Files or Settings, to pull it out into its own window" } else { "All tabs are in their places and stay there" }.into();
        if !self.desk.pull {
            self.all_back();
        }
        self.desk.save();
    }

    /// A press on the tab of this part can be the beginning of pulling. Ask before its button is asked.
    pub(super) fn can_pull(&mut self, part: Part, r: Rect) {
        if self.desk.pull && self.ui.pressed(r) {
            self.pull = Some(Pull { part, from: self.ui.mouse, flies: false });
        }
        if self.desk.pull && self.ui.over(r) && self.hint.is_empty() {
            self.hint = if self.is_out(part) { "Drag this into the big window, or close this window, to put it back" } else { "Drag this tab to pull it out into its own window" }.into();
        }
    }

    /// The line with the tab over a side, if it can be pulled out. The answer is the room under it.
    pub(super) fn side_head(&mut self, part: Part, r: Rect) -> Rect {
        if !self.desk.pull {
            return r;
        }
        self.tab_line(part, r);
        Rect::new(r.at.x, r.at.y + HEAD, r.size.x, r.size.y - HEAD)
    }

    fn tab_line(&mut self, part: Part, r: Rect) {
        let (sign, name) = part.look();
        self.ui.rect(Rect::new(r.at.x, r.at.y, r.size.x, HEAD), DEEP);
        self.ui.rect(Rect::new(r.at.x, r.at.y + HEAD - 1.0, r.size.x, 1.0), LINE);
        let tab = Rect::new(r.at.x + 5.0, r.at.y + 3.0, self.ui.width(name, SMALL) + signs::BIG + 17.0, HEAD - 6.0);
        self.can_pull(part, tab);
        self.ui.sign_button(tab, Some(sign), name, Style::On);
    }

    /// Opens and closes windows as it is wanted, and moves a tab that the mouse holds.
    pub(super) fn tend_docks(&mut self, engine: &mut Engine) {
        while let Some((id, why)) = engine.side_ended() {
            let Some(part) = PARTS.get(id as usize).copied() else { continue };
            self.put_back(part);
            if !why.is_empty() {
                self.message = format!("{} can not have its own window: {why}", part.name());
            }
        }
        self.pull_tab(engine);
        let scale = self.ui.scale;
        self.ui.others.clear();
        let mut x = self.ui.size.x + APART;
        for part in PARTS {
            if !self.is_out(part) {
                engine.close_side(part.id());
                continue;
            }
            match engine.side_size(part.id()) {
                None => {
                    let place = self.dock(part).place;
                    let size = part.size().map(|n| (n * scale) as i32);
                    engine.open_side(part.id(), &format!("{} - Boltberry", part.name()), place, size);
                }
                Some(size) => {
                    if let Some(place) = engine.side_place(part.id()) {
                        self.dock(part).place = Some(place);
                    }
                    if size.min_element() > 0.0 {
                        self.ui.others.push((part.id(), Rect { at: Vec2::new((x * scale).round() / scale, 0.0), size: size / scale }));
                        x += size.x / scale + APART;
                    }
                }
            }
        }
    }

    fn pull_tab(&mut self, engine: &mut Engine) {
        let Some(mut pull) = self.pull.take() else { return };
        let mouse = engine.mouse() / self.ui.scale;
        let held = engine.mouse_down(Mouse::Left);
        if self.is_out(pull.part) && !pull.flies {
            let home = Rect { at: Vec2::ZERO, size: self.ui.size };
            if held {
                self.pull = Some(pull);
            } else if home.has(mouse) {
                self.put_back(pull.part);
            }
            return;
        }
        if !held {
            if pull.flies {
                self.desk.save();
            }
            return;
        }
        // Its title bar is under the mouse.
        let place = engine.on_screens(engine.mouse()).map(|p| (p - Vec2::new(70.0, 14.0) * self.ui.scale).round());
        if !pull.flies && mouse.distance(pull.from) > FAR {
            pull.flies = true;
            let part = pull.part;
            let size = part.size().map(|n| (n * self.ui.scale) as i32);
            let dock = self.dock(part);
            let [wide, high] = dock.place.map_or(size, |p| [p[2], p[3]]);
            dock.out = true;
            dock.place = place.map(|p| [p.x as i32, p.y as i32, wide, high]);
            self.message = format!("{} has its own window. Close it to put it back", part.name());
            self.ui.leave_field();
        } else if let Some(place) = place.filter(|_| pull.flies) {
            engine.move_side(pull.part.id(), place);
        }
        self.pull = Some(pull);
    }

    /// Everything in the windows of parts that were pulled out.
    pub(super) fn show_docks(&mut self, engine: &mut Engine) {
        for part in PARTS {
            let Some(all) = self.window_of(part).filter(|_| self.is_out(part)) else { continue };
            self.ui.home = Some(all);
            self.ui.rect(all, PANEL);
            if self.page == Page::Scene {
                match part {
                    Part::Side => self.panel(),
                    Part::List => self.list_part(engine),
                    Part::Low(tab) => {
                        self.tab_line(part, all);
                        let r = Rect::new(all.at.x + 8.0, all.at.y + HEAD + 6.0, all.size.x - 14.0, all.size.y - HEAD - BAR - 7.0);
                        self.low_part(tab, r);
                    }
                }
            } else {
                self.tab_line(part, all);
                let words = if self.page == Page::Home { "Open a game first" } else { "This belongs to the page Scene" };
                let words = self.ui.fit(words, SMALL, all.size.x - 16.0);
                self.ui.text(&words, all.middle().x, all.middle().y, SMALL, DIM, Align::Center);
            }
            // What the mouse is over is told where one looks.
            let bar = Rect::new(all.at.x, all.end().y - BAR, all.size.x, BAR);
            self.ui.rect(bar, PANEL);
            self.ui.rect(Rect::new(bar.at.x, bar.at.y, bar.size.x, 1.0), LINE);
            if all.has(self.ui.mouse) {
                let hint = if self.hint.is_empty() { self.ui.tip.unwrap_or_default().into() } else { std::mem::take(&mut self.hint) };
                let hint = self.desk.keys.tell(&hint, true);
                let hint = self.ui.fit(&hint, SMALL, bar.size.x - GAP * 2.0);
                self.ui.text(&hint, bar.at.x + GAP, bar.middle().y, SMALL, TEXT, Align::Left);
            }
            self.ui.home = None;
        }
    }

    /// What the mouse carries over the first window, to be put back there.
    pub(super) fn show_pull(&mut self) {
        let Some(part) = self.pull.as_ref().filter(|p| !p.flies && self.is_out(p.part)).map(|p| p.part) else { return };
        let mouse = self.ui.mouse;
        if !(Rect { at: Vec2::ZERO, size: self.ui.size }).has(mouse) {
            return;
        }
        let (sign, name) = part.look();
        let r = Rect::new(mouse.x - 20.0, mouse.y - 9.0, self.ui.width(name, SMALL) + signs::BIG + 17.0, HEAD - 6.0);
        self.ui.cover_texts(r);
        self.ui.framed(r, LEMON_DEEP, LEMON_SOFT);
        self.ui.sign(sign, r.at.x + 11.0, r.middle().y, false, TEXT);
        self.ui.text(name, r.at.x + 22.0, r.middle().y, SMALL, TEXT, Align::Left);
        self.hint = format!("Let go: {name} goes back to its place");
    }

    /// Tells the engine what to draw in each window. `eye` is the one that the editor is drawn with.
    pub(super) fn send_docks(&mut self, engine: &mut Engine, eye: Eye) {
        let kinds: Vec<KindId> = self.tables.as_ref().map_or(Vec::new(), |t| t.all().collect());
        let crosses = self.carry.is_some() || self.pull.is_some() || matches!(self.hold, Hold::New);
        for (id, all) in &self.ui.others {
            let Some(size) = engine.side_size(*id) else { continue };
            let from = (all.at * self.ui.scale).round();
            let camera = Camera::turned(eye.world(from + size * 0.5), size / eye.zoom, eye.angle);
            engine.side_views.push(SideView { id: *id, kinds: kinds.clone(), camera, from, crosses });
        }
    }
}
