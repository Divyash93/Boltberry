//! The scene: the placed berries, and moving them with mouse and keys.

use super::*;
use boltberry_script::{Body, KindInfo, Placed};

/// A placed berry as it is shown.
#[derive(Clone)]
pub struct Shown {
    pub kind: usize,
    /// Which one of its kind it is.
    row: usize,
    /// One for each column of its kind.
    pub values: Vec<f32>,
}

impl Shown {
    pub fn place(&self) -> Vec2 {
        Vec2::new(self.values[X], self.values[Y])
    }

    fn put(&mut self, place: Vec2) {
        (self.values[X], self.values[Y]) = (place.x, place.y);
    }
}

/// `before` are the ones that are drawn first, behind these.
pub fn shown(placed: &[Placed], program: &Program, before: &[Shown]) -> Vec<Shown> {
    let mut rows = vec![0; program.kinds.len()];
    before.iter().for_each(|b| rows[b.kind] += 1);
    let one = |p: &Placed| {
        let kind = program.kinds.iter().position(|k| k.name == p.kind)?;
        let columns = &program.kinds[kind].columns;
        let mut values: Vec<f32> = columns.iter().map(|c| c.1).collect();
        for (name, value) in &p.values {
            if let Some(column) = columns.iter().position(|c| c.0 == *name) {
                values[column] = *value;
            }
        }
        rows[kind] += 1;
        Some(Shown { kind, row: rows[kind] - 1, values })
    };
    // A kind that is missing is a mistake. Then all or nothing is shown, so numbers still fit.
    placed.iter().map(one).collect::<Option<_>>().unwrap_or_default()
}

/// The space a berry takes, for clicking on it and drawing a frame around it.
#[derive(Clone, Copy)]
pub struct Area {
    pub middle: Vec2,
    pub half: Vec2,
    pub angle: f32,
}

impl Area {
    fn has(&self, point: Vec2, grow: f32) -> bool {
        let away = Vec2::from_angle(-self.angle.to_radians()).rotate(point - self.middle).abs();
        away.cmple(self.half + grow).all()
    }
}

/// Tables for what is drawn into the world but does not belong to the game.
pub struct Stage {
    screen: KindId,
    grid: KindId,
    marks: KindId,
}

impl Stage {
    pub fn new(engine: &mut Engine, play: &Play) -> Self {
        let mut add = |layer| {
            engine.berries.add_kind(Kind {
                texture: play.pictures.square,
                blend: Blend::Soft,
                layer,
                look: Look::new(Vec2::ONE),
                reach: 0.0,
                fields: Vec::new(),
                half: None,
                visible: true,
                fixed: false,
            })
        };
        Self { screen: add(-999.0), grid: add(-998.0), marks: add(980.0) }
    }

    /// Frames and everything else that is over the game.
    pub fn marks(&self) -> KindId {
        self.marks
    }
}

fn sprite(engine: &mut Engine, table: KindId, middle: Vec2, size: Vec2, angle: f32, color: Color) {
    let table = engine.berries.table_mut(table);
    let row = table.add(middle.x, middle.y);
    table.looks_mut()[row] = Look { color, ..Look::new(size) };
    table.column_mut(ANGLE)[row] = angle;
}

/// A frame around a berry. `line` is how thick it is in the world.
fn frame(engine: &mut Engine, table: KindId, area: Area, color: Color, line: f32) {
    let half = area.half + line * 1.5;
    let turn = Vec2::from_angle(area.angle.to_radians());
    for (place, size) in [
        (Vec2::new(0.0, half.y), Vec2::new(half.x * 2.0 + line, line)),
        (Vec2::new(0.0, -half.y), Vec2::new(half.x * 2.0 + line, line)),
        (Vec2::new(half.x, 0.0), Vec2::new(line, half.y * 2.0 + line)),
        (Vec2::new(-half.x, 0.0), Vec2::new(line, half.y * 2.0 + line)),
    ] {
        sprite(engine, table, area.middle + turn.rotate(place), size, area.angle, color);
    }
}

/// The corners of the shape that a kind touches with, around its middle.
fn collider(info: &KindInfo) -> Vec<Vec2> {
    let half = info.half.map_or(Vec2::splat(info.reach), Vec2::from).abs();
    if info.half.is_some() && !info.capsule {
        return [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| half * Vec2::new(x, y)).into();
    }
    // A circle is a capsule without a straight part.
    let radius = half.min_element();
    let around = |i: usize| {
        let way = Vec2::from_angle((i as f32 + 0.5) / 48.0 * std::f32::consts::TAU);
        way * radius + way.signum() * (half - radius)
    };
    (0..48).map(around).collect()
}

/// A closed line through these places.
fn ring(engine: &mut Engine, table: KindId, middle: Vec2, corners: &[Vec2], color: Color, line: f32) {
    for (i, a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        let way = b - *a;
        sprite(engine, table, middle + (*a + b) * 0.5, Vec2::new(way.length() + line, line), way.to_angle().to_degrees(), color);
    }
}

/// What the held mouse button is doing.
#[derive(Clone)]
pub enum Hold {
    Nothing,
    /// Moving all chosen berries. `main` is the one under the mouse, and `only` is 0 for a way
    /// that it can not go.
    Berries { main: usize, grip: Vec2, from: Vec2, start: Vec2, moved: bool, only: Vec2 },
    /// Turning them or changing their size.
    Grip(super::tools::Grip),
    /// Carrying a new berry out of the list.
    New,
    /// Choosing with a box that starts here in the world.
    Box(Vec2),
    /// Painting tiles.
    Tiles,
}

impl Hold {
    pub fn moves(&self) -> bool {
        matches!(self, Hold::Berries { .. } | Hold::Tiles | Hold::Grip(_))
    }
}

/// How high the line with the levels is.
const TABS: f32 = 26.0;
const COLLIDER: Color = [124, 154, 42, 255];

impl Editor {
    pub fn work_area(&self) -> Rect {
        let tabs = if self.levels().is_empty() { 0.0 } else { TABS };
        let size = self.ui.size - Vec2::new(SIDE + PANEL_WIDE, TOP + BAR + tabs);
        Rect { at: Vec2::new(SIDE, TOP + tabs), size: size.max(Vec2::splat(40.0)) }
    }

    fn levels(&self) -> &[String] {
        &self.program().levels
    }

    /// Shows another level, or without one what the game's `start` places.
    pub fn choose_level(&mut self, level: Option<String>) {
        if self.level != level {
            self.ui.leave_field();
            (self.level, self.selected, self.hold) = (level, Vec::new(), Hold::Nothing);
            self.painter.map = 0;
            self.message.clear();
            self.refresh();
        }
        self.tab_shows = false;
    }

    /// Changes something about a level, and then shows the one with this name.
    fn change_level(&mut self, message: String, show: String, make: impl FnOnce(&mut Draft) -> Result<(), String> + 'static) {
        self.later(move |e, g| {
            if e.apply(g, "", &message, true, make) {
                e.choose_level(Some(show));
                e.message = message;
            }
        });
    }

    /// The line above the scene: one tab for each level.
    pub fn level_tabs(&mut self) {
        let (levels, area) = (self.levels().to_vec(), self.work_area());
        let new = |e: &mut Editor| {
            let draft = Draft { place: e.play.place.clone(), texts: e.book.texts.clone(), level: None };
            let name = draft.free_level();
            let made = name.clone();
            e.change_level(format!("{name} is new. Only berries that you place here belong to it"), name, move |d| d.new_level(&made));
        };
        let hint = "A level has its own berries. All others go away when it begins";
        if levels.is_empty() {
            let r = Rect::new(area.at.x + 170.0, area.at.y + 9.0, 58.0, 19.0);
            if self.ui.over(r) {
                self.hint = hint.into();
            }
            if self.broken.is_none() && self.ui.sign_button(r, Some(Sign::Plus), "Level", Style::Ghost) {
                new(self);
            }
            return;
        }
        let strip = Rect::new(area.at.x, area.at.y - TABS, area.size.x, TABS);
        self.ui.rect(strip, PANEL);
        self.ui.rect(Rect::new(strip.at.x, strip.end().y - 1.0, strip.size.x, 1.0), LINE);
        let y = strip.at.y + 3.0;

        // What can be done with the chosen one.
        let mut right = strip.end().x - 6.0;
        if let Some(level) = self.level.clone() {
            let mut next = |w: f32| {
                right -= w + 2.0;
                Rect::new(right, y, w, 19.0)
            };
            let places = [next(22.0), next(22.0), next(22.0), next(22.0)];
            let field = next(100.0);
            right -= 6.0;
            let copy = {
                let mut n = 2;
                let base = level.trim_end_matches(char::is_numeric);
                let base = if base.is_empty() { "Level" } else { base };
                let kinds = &self.program().kinds;
                while levels.contains(&format!("{base}{n}")) || kinds.iter().any(|k| k.name == format!("{base}{n}")) {
                    n += 1;
                }
                format!("{base}{n}")
            };
            for (r, sign, word, help) in [
                (places[0], Some(Sign::Trash), "", "Delete this level. Ctrl+Z brings it back"),
                (places[1], Some(Sign::Copy), "", "A copy of this level"),
                (places[2], None, ">", "Play this level later"),
                (places[3], None, "<", "Play this level earlier"),
            ] {
                if self.ui.over(r) {
                    self.hint = help.into();
                }
                if !self.ui.sign_button(r, sign, word, Style::Ghost) {
                    continue;
                }
                let name = level.clone();
                match (sign, word) {
                    (Some(Sign::Trash), _) => {
                        self.change("", format!("{name} is gone. Ctrl+Z brings it back"), move |d| d.remove_level(&name));
                    }
                    (Some(_), _) => {
                        let new = copy.clone();
                        let message = format!("{copy} is a copy of {name}");
                        self.change_level(message, copy.clone(), move |d| d.copy_level(&name, &new));
                    }
                    (None, _) => {
                        let back = word == "<";
                        let message = format!("{name} comes {} now", if back { "earlier" } else { "later" });
                        self.change_level(message, name.clone(), move |d| d.move_level(&name, back));
                    }
                }
            }
            if self.ui.over(field) {
                self.hint = "The name of this level, for: go to Name".into();
            }
            if let Some(typed) = self.ui.field(&format!("level {level}"), field, &level, false)
                && typed.done
                && typed.text.trim() != level
            {
                let (old, name) = (level.clone(), typed.text.trim().to_string());
                let message = format!("{old} is called {name} now, in all scripts");
                let to = name.clone();
                self.change_level(message, name, move |d| d.rename_level(&old, &to));
            }
        }

        // The tabs. With many levels they can be moved with the wheel.
        let tabs = Rect::new(strip.at.x + 6.0, strip.at.y, right - strip.at.x - 6.0, TABS - 1.0);
        let names = [None].into_iter().chain(levels.into_iter().map(Some));
        let mut x = 0.0;
        let places: Vec<(Option<String>, String, f32, f32)> = names
            .map(|level| {
                let text = self.ui.fit(level.as_deref().unwrap_or("Every level"), SMALL, 110.0);
                let wide = self.ui.width(&text, SMALL) + 18.0;
                x += wide + 2.0;
                (level, text, x - wide - 2.0, wide)
            })
            .collect();
        let most = (x + 24.0 - tabs.size.x).max(0.0);
        if tabs.has(self.ui.mouse) {
            self.tab_from -= self.ui.wheel * 60.0;
        }
        if !std::mem::replace(&mut self.tab_shows, true)
            && let Some((_, _, x, wide)) = places.iter().find(|p| p.0 == self.level)
        {
            // Never outside of the line after it was chosen in another way.
            self.tab_from = self.tab_from.clamp((x + wide + 24.0 - tabs.size.x).min(*x), *x);
        }
        self.tab_from = self.tab_from.clamp(0.0, most);
        self.ui.only_in(tabs);
        for (level, text, x, wide) in places {
            let r = Rect::new(tabs.at.x + x - self.tab_from, y, wide, 19.0);
            if self.ui.over(r) {
                self.hint = match &level {
                    None => "Berries that are placed here stay in all levels, like the score".into(),
                    Some(name) => format!("Play begins in {name} when it is chosen here"),
                };
            }
            let style = if self.level == level { Style::On } else { Style::Ghost };
            if self.ui.button(r, &text, style) {
                self.later(move |e, _| e.choose_level(level));
            }
        }
        let r = Rect::new(tabs.at.x + x - self.tab_from, y, 22.0, 19.0);
        if self.ui.over(r) {
            self.hint = "New level".into();
        }
        if self.ui.sign_button(r, Some(Sign::Plus), "", Style::Ghost) {
            new(self);
        }
        self.ui.free();
    }

    pub fn eye(&self) -> Eye {
        let s = self.ui.scale;
        let area = self.work_area();
        let window = self.ui.size * s;
        let game = Vec2::from(self.program().game.size);
        let zoom = (area.size * s / (game * 1.12)).min_element() * self.closer;
        let off = (area.middle() * s - window * 0.5) * Vec2::new(1.0, -1.0);
        Eye { zoom, center: self.look - off / zoom, window, angle: 0.0 }
    }

    pub fn area(&self, i: usize) -> Area {
        let shown = &self.shown[i];
        let world = self.play.world.as_ref().unwrap();
        let info = &world.program().kinds[shown.kind];
        let angle = shown.values[ANGLE];
        let (mut middle, mut half) = (shown.place(), Vec2::from(info.size) * 0.5 * self.size_now(shown.kind));
        if let Some(align) = info.text {
            let width = world.text_widths.iter().find(|t| (t.0, t.1) == (shown.kind, shown.row));
            half.x = width.map_or(half.x, |t| t.2 * 0.5);
            let side = match align {
                boltberry_script::Align::Left => half.x,
                boltberry_script::Align::Center => 0.0,
                boltberry_script::Align::Right => -half.x,
            };
            middle += Vec2::from_angle(angle.to_radians()) * side;
        }
        Area { middle, half: half.abs(), angle }
    }

    /// The berry in front at this place.
    fn find(&self, point: Vec2, grow: f32) -> Option<usize> {
        let layer = |i: usize| self.program().kinds[self.shown[i].kind].layer;
        // Of two on the same layer, the later one is in front.
        (0..self.shown.len())
            .filter(|i| self.area(*i).has(point, grow))
            .max_by(|a, b| layer(*a).total_cmp(&layer(*b)).then(a.cmp(b)))
    }

    /// Chooses these berries, and shows them on the right side.
    fn choose(&mut self, mut all: Vec<usize>) {
        all.sort();
        all.dedup();
        if let Some(i) = all.last() {
            let name = self.program().kinds[self.shown[*i].kind].name.clone();
            if self.about.as_ref() != Some(&name) {
                self.about = Some(name);
                self.asking = None;
            }
        }
        self.selected = all;
    }

    fn place_new(&mut self, engine: &mut Engine, name: &str, at: Vec2) {
        let message = format!("make {name} at {}, {}", number_text(at.x), number_text(at.y));
        if self.apply(engine, "", &message, false, |d| d.place(name, at.x, at.y)) {
            // The new one is the last of all that are placed.
            self.choose(self.shown.len().checked_sub(1).into_iter().collect());
        }
    }

    /// Writes down where all chosen berries are shown now.
    fn write_places(&mut self, engine: &mut Engine, group: &str) {
        let place = |i: &usize| (*i, self.shown[*i].values[X], self.shown[*i].values[Y]);
        let all: Vec<_> = self.selected.iter().map(place).collect();
        let message = match all[..] {
            [(i, x, y)] => {
                let name = &self.program().kinds[self.shown[i].kind].name;
                format!("{name} at {}, {}", number_text(x), number_text(y))
            }
            _ => format!("Moved {} berries", all.len()),
        };
        self.apply(engine, group, &message, false, |d| d.shift(&all));
        // If it was not saved, they must not look as if.
        self.refresh();
    }

    pub fn copy_selected(&mut self, engine: &mut Engine) {
        let place = |i: &usize| (*i, self.shown[*i].values[X] + 20.0, self.shown[*i].values[Y] - 20.0);
        let all: Vec<_> = self.selected.iter().map(place).collect();
        let Some(last) = self.selected.last().copied() else { return };
        if self.apply(engine, "", "Copied", false, |d| d.copy(&all)) {
            self.choose((last + 1..=last + all.len()).collect());
        }
    }

    pub fn remove_selected(&mut self, engine: &mut Engine) {
        let all = self.selected.clone();
        if !all.is_empty() && self.apply(engine, "", "Removed. Ctrl+Z brings it back", false, |d| d.remove(&all)) {
            self.selected.clear();
        }
    }

    /// Mouse and keys in the scene.
    pub fn use_scene(&mut self, engine: &mut Engine) {
        if self.ui.focus.is_none() {
            self.use_scene_keys(engine);
        }
        let area = self.work_area();
        let mouse = self.ui.mouse;
        let moved = mouse - std::mem::replace(&mut self.mouse_before, mouse);
        let inside = area.has(mouse);
        let s = self.ui.scale;
        if inside && self.ui.wheel != 0.0 {
            // What is under the mouse stays under the mouse.
            let before = self.eye().world(mouse * s);
            self.closer = (self.closer * 1.15f32.powf(self.ui.wheel)).clamp(0.1, 20.0);
            self.look += before - self.eye().world(mouse * s);
        }
        let eye = self.eye();
        if inside && (engine.mouse_down(Mouse::Middle) || engine.mouse_down(Mouse::Right)) {
            self.look -= moved * s * Vec2::new(1.0, -1.0) / eye.zoom;
        }

        let point = self.eye().world(mouse * s);
        if self.painter.on {
            return self.use_painter(engine, inside, point);
        }
        let step = match (self.grid > 0.0, self.ui.held.shift) {
            (true, false) => self.grid,
            (false, true) => 20.0,
            _ => 1.0,
        };
        let tidy = |p: Vec2| (p / step).round() * step + 0.0;

        if self.ui.press.is_some() && inside && self.broken.is_none() {
            self.ui.leave_field();
            self.message.clear();
            if let Some(name) = self.brush.clone() {
                self.place_new(engine, &name, tidy(point));
            } else if !self.take_handle(point) {
                let found = self.find(point, 4.0 * s / eye.zoom);
                match found {
                    Some(i) if self.ui.held.ctrl => {
                        let mut all = self.selected.clone();
                        match all.iter().position(|a| *a == i) {
                            Some(at) => drop(all.remove(at)),
                            None => all.push(i),
                        }
                        self.choose(all);
                    }
                    Some(i) => {
                        if !self.selected.contains(&i) {
                            self.choose(vec![i]);
                        }
                        let start = self.shown[i].place();
                        self.hold = Hold::Berries { main: i, grip: start - point, from: mouse, start, moved: false, only: Vec2::ONE };
                    }
                    None => {
                        if !self.ui.held.ctrl {
                            self.selected.clear();
                        }
                        self.hold = Hold::Box(point);
                    }
                }
            }
        }
        self.drag_handle(point);
        if let Hold::Berries { main, grip, from, start, moved, only } = self.hold {
            // A click with a shaking hand is not a move.
            let moved = moved || mouse.distance(from) > 3.0;
            self.hold = Hold::Berries { main, grip, from, start, moved, only };
            if moved && main < self.shown.len() {
                let to = tidy(point + grip);
                let to = Vec2::new(if only.x == 0.0 { start.x } else { to.x }, if only.y == 0.0 { start.y } else { to.y });
                let by = to - self.shown[main].place();
                for i in &self.selected {
                    let place = self.shown[*i].place() + by;
                    self.shown[*i].put(place);
                }
            }
        }
        if !self.ui.down {
            match std::mem::replace(&mut self.hold, Hold::Nothing) {
                Hold::Berries { moved: true, main, start, .. } => {
                    if self.shown.get(main).is_some_and(|b| b.place() != start) {
                        self.write_places(engine, "");
                    }
                }
                Hold::Grip(grip) => self.drop_handle(engine, grip),
                Hold::New if inside => {
                    if let Some(name) = self.brush.take()
                        && self.broken.is_none()
                    {
                        self.place_new(engine, &name, tidy(point));
                    }
                }
                Hold::Box(from) => {
                    let (low, high) = (from.min(point), from.max(point));
                    let big = (high - low) * eye.zoom / s;
                    if big.max_element() > 4.0 {
                        let has = |i: &usize| {
                            let middle = self.area(*i).middle;
                            middle.cmpge(low).all() && middle.cmple(high).all()
                        };
                        let mut all: Vec<usize> = (0..self.shown.len()).filter(has).collect();
                        all.extend(&self.selected);
                        self.choose(all);
                    }
                }
                _ => {}
            }
        }
        self.draw_handles();
    }

    fn use_scene_keys(&mut self, engine: &mut Engine) {
        if engine.key_pressed(Key::Escape) {
            if self.hold.moves() {
                self.refresh();
            } else if self.painter.on {
                self.show_painter(false);
            } else if self.brush.take().is_none() {
                self.selected.clear();
            }
            self.hold = Hold::Nothing;
        }
        if engine.key_pressed(Key::Home) {
            (self.look, self.closer) = (Vec2::ZERO, 1.0);
        }
        if self.broken.is_some() || self.hold.moves() {
            return;
        }
        if self.painter.on {
            return self.painter_keys();
        }
        let plain = !self.ui.held.ctrl && !self.ui.held.alt;
        let ctrl = self.ui.held.ctrl && !self.ui.held.alt;
        let mut step = Vec2::ZERO;
        for press in std::mem::take(&mut self.ui.presses) {
            let far = if self.ui.held.shift { 10.0 } else { 1.0 };
            match (press.key, press.letter) {
                (_, Some('a')) if ctrl => self.choose((0..self.shown.len()).collect()),
                (_, Some('d')) if ctrl => self.copy_selected(engine),
                (Some(Key::Delete | Key::Backspace), _) => self.remove_selected(engine),
                (Some(Key::ArrowLeft), _) => step.x -= far,
                (Some(Key::ArrowRight), _) => step.x += far,
                (Some(Key::ArrowUp), _) => step.y += far,
                (Some(Key::ArrowDown), _) => step.y -= far,
                (_, letter) if plain => drop(self.tool_key(letter.map(|l| l.to_ascii_lowercase()))),
                _ => {}
            }
        }
        if step != Vec2::ZERO && !self.selected.is_empty() {
            for i in &self.selected {
                let place = self.shown[*i].place() + step;
                self.shown[*i].put(place);
            }
            self.write_places(engine, "arrow keys");
        }
    }

    /// The left side: every kind of berry, and new ones.
    pub fn berry_list(&mut self) {
        const ROW: f32 = 24.0;
        let r = Rect::new(0.0, TOP, SIDE, self.ui.size.y - TOP - BAR);
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(SIDE - 1.0, TOP, 1.0, r.size.y), LINE);
        let game = Rect::new(7.0, TOP + 7.0, SIDE - 15.0, 22.0);
        if self.ui.row(game, Some(Sign::Settings), "Game settings", self.about.is_none() && !self.painter.on) {
            self.later(|e, _| {
                (e.about, e.brush, e.selected, e.asking) = (None, None, Vec::new(), None);
                e.painter.on = false;
            });
        }
        self.ui.strong("Berries", 15.0, TOP + 44.0, SMALL, DIM, Align::Left);
        let list = Rect::new(0.0, TOP + 55.0, SIDE - 1.0, r.size.y - 55.0 - 34.0);
        let kinds = self.program().kinds.clone();
        let pieces: Vec<String> = self.pieces.iter().map(|p| p.name.clone()).collect();
        let more = if pieces.is_empty() { 0.0 } else { 26.0 + pieces.len() as f32 * ROW };
        let down = self.ui.scroll("berries", list, kinds.len() as f32 * ROW + more);
        self.ui.only_in(list);
        for (i, kind) in kinds.iter().enumerate() {
            let row = Rect::new(7.0, list.at.y + i as f32 * ROW - down, SIDE - 15.0, ROW - 2.0);
            let brush = self.brush.as_ref() == Some(&kind.name);
            let about = self.about.as_ref() == Some(&kind.name) && !self.painter.on;
            if brush {
                self.ui.round(row, LEMON, ROUND);
            } else if about || self.ui.over(row) {
                self.ui.round(row, if about { LEMON_DEEP } else { BUTTON }, ROUND);
            }
            let middle = row.middle().y;
            match self.icon(i) {
                Some(icon) => self.ui.icon(Rect::new(13.0, middle - 8.0, 16.0, 16.0), icon, kind.color),
                None if kind.text.is_none() => self.ui.sign(Sign::Bones, 21.0, middle, false, if brush { INK } else { TEXT }),
                None => self.ui.text("Aa", 21.0, middle, SMALL, if brush { INK } else { kind.color }, Align::Center),
            }
            let name = self.ui.fit(&kind.name, SMALL, SIDE - 78.0);
            let color = if brush { INK } else if about { LEMON } else { TEXT };
            self.ui.text(&name, 35.0, middle, SMALL, color, Align::Left);
            let count = self.shown.iter().filter(|b| b.kind == i).count();
            if count > 0 {
                let color = if brush { INK } else { FAINT };
                self.ui.text(&count.to_string(), SIDE - 16.0, middle, SMALL, color, Align::Right);
            }
            if self.ui.pressed(row) {
                let name = kind.name.clone();
                self.ui.leave_field();
                self.later(move |e, _| {
                    e.message.clear();
                    // Clicking the chosen one again puts it back.
                    let again = e.brush.as_ref() == Some(&name);
                    if e.about.as_ref() != Some(&name) {
                        e.asking = None;
                    }
                    (e.about, e.selected) = (Some(name.clone()), Vec::new());
                    e.brush = (!again).then_some(name);
                    if !again {
                        e.hold = Hold::New;
                    }
                    e.painter.on = false;
                });
            }
        }
        // Pieces stand under the berries. They can not be placed.
        let under = list.at.y + kinds.len() as f32 * ROW - down;
        if !pieces.is_empty() {
            self.ui.strong("Pieces", 15.0, under + 14.0, SMALL, DIM, Align::Left);
        }
        for (i, name) in pieces.into_iter().enumerate() {
            let row = Rect::new(7.0, under + 26.0 + i as f32 * ROW, SIDE - 15.0, ROW - 2.0);
            let on = self.about.as_ref() == Some(&name) && !self.painter.on;
            if self.ui.over(row) {
                self.hint = "Berries that use this piece get everything it has".into();
            }
            if self.ui.row(row, Some(Sign::Piece), &name, on) {
                self.later(move |e, _| {
                    e.message.clear();
                    e.show_piece(name);
                });
            }
        }
        self.ui.free();
        let new = Rect::new(7.0, r.end().y - 28.0, SIDE - 15.0, 21.0);
        if self.ui.sign_button(new.column(0, 2), Some(Sign::Plus), "Berry", Style::Plain) {
            self.later(|e, g| e.add_berry(g, "Berry", "  picture ball\n  color 120 200 255\n  size 40\n"));
        }
        if self.ui.over(new.column(1, 2)) {
            self.hint = "A new piece: something that many berries share".into();
        }
        if self.ui.sign_button(new.column(1, 2), Some(Sign::Plus), "Piece", Style::Plain) {
            self.later(|e, g| e.new_piece(g));
        }
    }

    /// Draws the world. `visible` is false when another page covers it.
    pub fn draw_scene(&mut self, engine: &mut Engine, visible: bool) {
        self.play.show_shaders(engine, visible, self.clock);
        let eye = self.eye();
        // Far layers are at their place here, wherever one looks.
        engine.camera = Camera { middle: Vec2::ZERO, ..eye.camera() };
        // Here even fixed berries stand in the world, at their place in the first picture.
        engine.screen = engine.camera;
        engine.background = [0.0048, 0.0052, 0.0048];
        let squares = self.painter_squares(eye).zip(Some(self.painter_edge()));
        let sizes: Vec<Vec2> = (0..self.program().kinds.len()).map(|k| self.size_now(k)).collect();
        let world = self.play.world.as_mut().unwrap();
        for table in world.kinds() {
            engine.berries.table_mut(*table).clear();
        }
        self.tables.as_ref().unwrap().clear(&mut engine.berries);
        let stage = self.stage.as_ref().unwrap();
        let (screen, grid, marks) = (stage.screen, stage.grid, stage.marks);
        for table in [screen, grid, marks] {
            engine.berries.table_mut(table).clear();
        }
        // How many letters belong to texts of the game's start.
        let mut faint_letters = Vec::new();
        if visible {
            for berry in &self.always {
                let color = world.program().kinds[berry.kind].color;
                let table = engine.berries.table_mut(world.kinds()[berry.kind]);
                let row = table.add_values(&berry.values);
                table.looks_mut()[row].color = [color[0], color[1], color[2], color[3] / 7];
            }
            if !self.always.is_empty() {
                world.write(&mut engine.berries, &mut engine.letters, [eye.view(); 2]);
                faint_letters.extend(world.letters().iter().flatten().map(|t| (*t, engine.berries.table(*t).len())));
            }
            for berry in &self.shown {
                let table = engine.berries.table_mut(world.kinds()[berry.kind]);
                let row = table.add_values(&berry.values);
                let bigger = sizes[berry.kind];
                if bigger != Vec2::ONE {
                    table.looks_mut()[row].size *= bigger;
                }
            }
            // A character that will be placed is drawn like the others. For the rest a picture is enough.
            let brush = self.brush.as_ref().and_then(|n| world.program().kinds.iter().position(|k| k.name == *n));
            let brush = brush.filter(|k| matches!(world.program().kinds[*k].picture, boltberry_script::Picture::Bones(_)));
            if let (Some(kind), true) = (brush, self.work_area().has(self.ui.mouse)) {
                let mut values: Vec<f32> = self.program().kinds[kind].columns.iter().map(|c| c.1).collect();
                let at = eye.world(self.ui.mouse * self.ui.scale);
                (values[X], values[Y]) = (at.x, at.y);
                let table = engine.berries.table_mut(self.play.world.as_ref().unwrap().kinds()[kind]);
                let row = table.add_values(&values);
                table.looks_mut()[row].color[3] /= 2;
            }
            self.draw_tiles(engine, eye);
            // Animations play in the editor too.
            let world = self.play.world.as_mut().unwrap();
            world.animate(&mut engine.berries, self.clock);
            world.pose(&mut engine.berries, self.passed, [eye.view(); 2], true);
        }
        let world = self.play.world.as_mut().unwrap();
        world.write(&mut engine.berries, &mut engine.letters, [eye.view(); 2]);
        for (table, count) in faint_letters {
            for look in &mut engine.berries.table_mut(table).looks_mut()[..count] {
                look.color[3] /= 7;
            }
        }
        if !visible {
            return;
        }

        let line = self.ui.scale / eye.zoom;
        let program = self.program();
        let game = Vec2::from(program.game.size);
        // Where the camera can go. The screen is what it shows at the beginning.
        let world_size = program.game.world.map(|w| Vec2::from(w).max(game));
        let whole = world_size.unwrap_or(game);
        let half = whole * 0.5;
        sprite(engine, screen, Vec2::ZERO, whole, 0.0, program.game.background);
        if self.grid * eye.zoom > 5.0 * self.ui.scale && squares.is_none() {
            let color = [255, 255, 255, 9];
            // Only the lines that can be seen.
            let far = eye.window * 0.5 / eye.zoom;
            let (low, high) = ((eye.center - far).max(-half) / self.grid, (eye.center + far).min(half) / self.grid);
            for i in low.x.ceil() as i32..=high.x.floor() as i32 {
                let x = i as f32 * self.grid;
                sprite(engine, grid, Vec2::new(x, 0.0), Vec2::new(line, whole.y), 0.0, color);
            }
            for i in low.y.ceil() as i32..=high.y.floor() as i32 {
                let y = i as f32 * self.grid;
                sprite(engine, grid, Vec2::new(0.0, y), Vec2::new(whole.x, line), 0.0, color);
            }
        }
        if let Some(((size, corner, under), edge)) = squares {
            // The squares of the map that is painted on. They go on outside of the world.
            let far = eye.window * 0.5 / eye.zoom;
            if size * eye.zoom > 5.0 * self.ui.scale {
                let color = [255, 255, 255, 6];
                let (low, high) = ((eye.center - far - corner) / size, (eye.center + far - corner) / size);
                for i in low.x.ceil() as i32..=high.x.floor() as i32 {
                    let x = corner.x + i as f32 * size;
                    sprite(engine, marks, Vec2::new(x, eye.center.y), Vec2::new(line, far.y * 2.0), 0.0, color);
                }
                for i in low.y.ceil() as i32..=high.y.floor() as i32 {
                    let y = corner.y + i as f32 * size;
                    sprite(engine, marks, Vec2::new(eye.center.x, y), Vec2::new(far.x * 2.0, line), 0.0, color);
                }
            }
            if let Some((middle, half)) = edge {
                frame(engine, marks, Area { middle, half, angle: 0.0 }, COLLIDER, line);
            }
            if let Some((middle, half)) = under {
                frame(engine, marks, Area { middle, half, angle: 0.0 }, LEMON, line * 1.5);
            }
        }
        frame(engine, marks, Area { middle: Vec2::ZERO, half: game * 0.5, angle: 0.0 }, LINE, line);
        if world_size.is_some() {
            frame(engine, marks, Area { middle: Vec2::ZERO, half, angle: 0.0 }, FAINT, line);
        }
        // What the chosen berries touch with, or without a chosen one all of the kind on the right.
        let about = self.about.as_ref().and_then(|n| program.kinds.iter().position(|k| k.name == *n));
        let chosen: Vec<&Shown> = if self.selected.is_empty() {
            self.shown.iter().filter(|b| Some(b.kind) == about).take(300).collect()
        } else {
            self.selected.iter().map(|i| &self.shown[*i]).collect()
        };
        for berry in chosen {
            let info = &program.kinds[berry.kind];
            if info.body != Body::None || info.box_given || info.reach_given {
                ring(engine, marks, berry.place(), &collider(info), COLLIDER, line);
            }
        }
        for i in &self.selected {
            let area = self.area(*i);
            frame(engine, marks, area, LEMON, line * 1.5);
        }
        let mouse = eye.world(self.ui.mouse * self.ui.scale);
        if let Hold::Box(from) = self.hold {
            let area = Area { middle: (from + mouse) * 0.5, half: (from - mouse).abs() * 0.5, angle: 0.0 };
            sprite(engine, marks, area.middle, area.half * 2.0, 0.0, [196, 240, 66, 22]);
            frame(engine, marks, area, LEMON, line);
        }
        // The berry that will be placed.
        let area = self.work_area();
        let brush = self.brush.as_ref().and_then(|n| self.program().kinds.iter().position(|k| k.name == *n));
        if let (Some(kind), true) = (brush, area.has(self.ui.mouse)) {
            let info = self.program().kinds[kind].clone();
            let [r, g, b, a] = info.color;
            let size = Vec2::from(info.size) * eye.zoom / self.ui.scale;
            let mouse = self.ui.mouse;
            self.ui.only_in(area);
            match self.icon(kind) {
                Some(icon) => self.ui.icon(Rect { at: mouse - size.abs() * 0.5, size: size.abs() }, icon, [r, g, b, a / 2]),
                None if matches!(info.picture, boltberry_script::Picture::Bones(_)) => {}
                None => self.ui.text(&info.name, mouse.x, mouse.y, size.y, [r, g, b, a / 2], Align::Center),
            }
            self.ui.free();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_values_of_each_berry() {
        let text = "game\n  start\n    make A\n    make B\n    make A at 5, 6\n      angle = 30\nberry A\n  y = -7\n  v = 2\nberry B\n";
        let all = shown(&Scene::read(text).unwrap().unwrap().placed, &Program::new(&[text]).unwrap(), &[]);
        let seen: Vec<_> = all.iter().map(|s| (s.kind, s.row, s.place(), s.values[ANGLE])).collect();
        assert_eq!(seen[0], (0, 0, Vec2::new(0.0, -7.0), 0.0));
        assert_eq!(seen[1], (1, 0, Vec2::ZERO, 0.0));
        assert_eq!(seen[2], (0, 1, Vec2::new(5.0, 6.0), 30.0));
        assert_eq!(all[0].values[4], 2.0);
        // Those of a level come after the ones that are always there.
        let more = shown(&Scene::read(text).unwrap().unwrap().placed, &Program::new(&[text]).unwrap(), &all);
        assert_eq!(more.iter().map(|s| s.row).collect::<Vec<_>>(), [2, 1, 3]);
    }

    #[test]
    fn colliders_are_drawn_as_big_as_they_are() {
        let corners = |lines: &str| collider(&Program::new(&[format!("berry A\n  size 10\n{lines}")]).unwrap().kinds[0]);
        let most = |c: &[Vec2]| c.iter().fold(Vec2::ZERO, |a, b| a.max(b.abs()));
        let boxed = corners("  box 40 60\n");
        assert_eq!((boxed.len(), most(&boxed)), (4, Vec2::new(20.0, 30.0)));
        assert!(corners("  reach 7\n").iter().all(|c| (c.length() - 7.0).abs() < 0.001));
        for (lines, size, middle) in [("  capsule 30 60\n", (15.0, 30.0), (0.0, 15.0)), ("  capsule 60 30\n", (30.0, 15.0), (15.0, 0.0))] {
            let capsule = corners(lines);
            assert!((most(&capsule) - Vec2::from(size)).abs().max_element() < 0.1, "{capsule:?}");
            // Each corner is as far from the middle of its round end.
            assert!(capsule.iter().all(|c| ((c.abs() - Vec2::from(middle)).max(Vec2::ZERO).length() - 15.0).abs() < 0.1));
        }
    }

    #[test]
    fn clicks_hit_turned_berries() {
        let area = Area { middle: Vec2::new(10.0, 0.0), half: Vec2::new(50.0, 5.0), angle: 90.0 };
        assert!(area.has(Vec2::new(10.0, 40.0), 0.0));
        assert!(!area.has(Vec2::new(50.0, 0.0), 0.0));
    }
}
