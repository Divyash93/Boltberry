//! The scene: the placed berries, and moving them with mouse and keys.

use super::*;
use boltberry::{Spot, Stretch};
use boltberry_script::{Body, KindInfo, PIVOT, Placed, STRETCH};

/// A placed berry as it is shown.
#[derive(Clone)]
pub struct Shown {
    pub kind: usize,
    /// Which one of its kind it is.
    row: usize,
    /// One for each column of its kind.
    pub values: Vec<f32>,
    /// How big, wide, high and slanted it is, and where its kind has columns for that.
    pub stretch: [f32; 4],
    stretches: Option<usize>,
    /// The point that it turns and grows around, seen from its middle, and where its kind has columns for that.
    pub pivot: Vec2,
    pivots: Option<usize>,
    /// Where that point is in the world. Scripts call this its place.
    at: Vec2,
    /// The one that it sticks to, and where that one sees it. Without a parent that is its place in the world.
    pub parent: Option<usize>,
    pub local: Spot,
}

impl Shown {
    pub fn place(&self) -> Vec2 {
        self.at
    }

    /// Without a pivot this is its place.
    pub fn middle(&self) -> Vec2 {
        Vec2::new(self.values[X], self.values[Y])
    }

    pub fn move_to(&mut self, place: Vec2) {
        self.put(place);
    }

    fn put(&mut self, place: Vec2) {
        self.at = place;
        self.settle();
    }

    /// Puts its middle where its pivot says.
    fn settle(&mut self) {
        if let Some(first) = self.pivots {
            self.values[first..first + PIVOT.len()].copy_from_slice(&[self.pivot.x, self.pivot.y, self.at.x, self.at.y]);
        }
        let away = if self.pivot == Vec2::ZERO { Vec2::ZERO } else { Vec2::from_angle(self.values[ANGLE].to_radians()).rotate(Stretch::new(self.stretch).put(self.pivot)) };
        (self.values[X], self.values[Y]) = (self.at.x - away.x, self.at.y - away.y);
    }

    pub fn turn(&mut self, angle: f32) {
        self.values[ANGLE] = angle;
        self.settle();
    }

    /// Another point to turn around. The berry itself stays where it is.
    pub fn put_pivot(&mut self, new: Vec2) {
        let middle = self.middle();
        self.pivot = new;
        self.at = middle + Vec2::from_angle(self.values[ANGLE].to_radians()).rotate(Stretch::new(self.stretch).put(new));
        self.settle();
    }

    /// Where a point of the world is on the berry, as if it was not turned and not stretched.
    pub fn on_me(&self, point: Vec2) -> Vec2 {
        let Stretch { scale, shear } = Stretch::new(self.stretch);
        let p = Vec2::from_angle(-self.values[ANGLE].to_radians()).rotate(point - self.middle());
        let p = Vec2::new(p.x - p.y * shear, p.y) / scale;
        if p.is_finite() { p } else { Vec2::ZERO }
    }

    pub fn put_stretch(&mut self, new: [f32; 4]) {
        self.stretch = new;
        if let Some(first) = self.stretches {
            self.values[first..first + STRETCH.len()].copy_from_slice(&new);
        }
        self.settle();
    }

    /// How big it is sideways and up, both together.
    pub fn scale(&self) -> [f32; 2] {
        both(self.stretch)
    }

    /// Where it is in the world.
    pub fn spot(&self) -> Spot {
        Spot { at: self.place(), angle: self.values[ANGLE], stretch: self.stretch }
    }

    fn put_spot(&mut self, new: Spot) {
        (self.at, self.values[ANGLE]) = (new.at, new.angle);
        self.put_stretch(new.stretch);
    }
}

/// How big something is sideways and up.
pub fn both([all, wide, high, _]: [f32; 4]) -> [f32; 2] {
    [all * wide, all * high]
}

/// `before` are the ones that are drawn first, behind these.
pub fn shown(placed: &[Placed], program: &Program, before: &[Shown]) -> Vec<Shown> {
    let mut rows = vec![0; program.kinds.len()];
    before.iter().for_each(|b| rows[b.kind] += 1);
    let mut all: Vec<Shown> = Vec::with_capacity(placed.len());
    for p in placed {
        // A kind that is missing is a mistake. Then all or nothing is shown, so numbers still fit.
        let Some(kind) = program.kinds.iter().position(|k| k.name == p.kind) else { return Vec::new() };
        all.push(show_one(p, program, kind, rows[kind], &all));
        rows[kind] += 1;
    }
    all
}

/// `all` has at least its parent.
fn show_one(p: &Placed, program: &Program, kind: usize, row: usize, all: &[Shown]) -> Shown {
    let columns = &program.kinds[kind].columns;
    let mut values: Vec<f32> = columns.iter().map(|c| c.1).collect();
    for (name, value) in &p.values {
        if let Some(column) = columns.iter().position(|c| c.0 == *name) {
            values[column] = *value;
        }
    }
    for (name, words) in &p.words {
        if let Some(column) = columns.iter().position(|c| c.0 == *name) {
            values[column] = boltberry_script::number_of(words);
        }
    }
    let stretches = program.kinds[kind].stretch();
    let stretch = std::array::from_fn(|i| stretches.map_or(STRETCH[i].1, |first| values[first + i]));
    let pivots = program.kinds[kind].pivot();
    let pivot = pivots.map_or(Vec2::ZERO, |first| Vec2::new(values[first], values[first + 1]));
    let at = Vec2::from(program.kinds[kind].place().map(|c| values[c]));
    let local = Spot { at, angle: values[ANGLE], stretch };
    let mut new = Shown { kind, row, values, stretch, stretches, pivot, pivots, at, parent: p.parent, local };
    new.put_spot(p.parent.map_or(local, |parent| local.on(&all[parent].spot())));
    new
}

/// Shows these and their children again after they moved. The same as `shown`, but the others stay as they are.
fn show_moved(all: &mut [Shown], scene: &Scene, program: &Program, moved: &[usize]) {
    let marks = scene.with_children(moved);
    for i in (0..all.len()).filter(|i| marks[*i]) {
        all[i] = show_one(&scene.placed[i], program, all[i].kind, all[i].row, all);
    }
}

/// The space a berry takes, for clicking on it and drawing a frame around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub middle: Vec2,
    pub half: Vec2,
    pub angle: f32,
    /// How far it leans to the right for each unit up.
    pub shear: f32,
}

impl Area {
    pub fn flat(middle: Vec2, half: Vec2) -> Self {
        Self { middle, half, angle: 0.0, shear: 0.0 }
    }

    /// Where a place of the world is, seen from the berry, as if it was not turned and not slanted.
    pub fn inside(&self, point: Vec2) -> Vec2 {
        let p = Vec2::from_angle(-self.angle.to_radians()).rotate(point - self.middle);
        Vec2::new(p.x - p.y * self.shear, p.y)
    }

    /// The other way around.
    pub fn outside(&self, p: Vec2) -> Vec2 {
        self.middle + Vec2::from_angle(self.angle.to_radians()).rotate(Vec2::new(p.x + p.y * self.shear, p.y))
    }

    fn has(&self, point: Vec2, grow: f32) -> bool {
        self.inside(point).abs().cmple(self.half + grow).all()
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
    if area.shear != 0.0 {
        let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| area.outside(half * Vec2::new(x, y)) - area.middle);
        return ring(engine, table, area.middle, &corners, color, line);
    }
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

/// The corners of the shape that a berry touches with, around its middle.
fn collider(info: &KindInfo, stretch: Stretch, angle: f32) -> Vec<Vec2> {
    let half = info.half.map_or(Vec2::splat(info.reach), Vec2::from).abs() * stretch.scale.abs();
    let turn = Vec2::from_angle(if info.stands_turned() { angle.to_radians() } else { 0.0 });
    let lean = |p: Vec2| turn.rotate(Vec2::new(p.x + p.y * stretch.shear, p.y));
    if info.half.is_some() && !info.capsule {
        return [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].map(|(x, y)| lean(half * Vec2::new(x, y))).into();
    }
    // A circle is a capsule without a straight part.
    let radius = half.min_element();
    let around = |i: usize| {
        let way = Vec2::from_angle((i as f32 + 0.5) / 48.0 * std::f32::consts::TAU);
        lean(way * radius + way.signum() * (half - radius))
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
    /// Carrying a placed berry inside of the list, onto the one that it should stick to.
    Limb(usize),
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

const COLLIDER: Color = [124, 154, 42, 255];

impl Editor {
    pub fn work_area(&self) -> Rect {
        let size = self.ui.size - Vec2::new(self.side() + self.wide(), TOP + BAR + self.low()) - self.ruler();
        Rect { at: Vec2::new(self.side(), TOP) + self.ruler(), size: size.max(Vec2::splat(40.0)) }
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
        let stretch = Stretch::new(shown.stretch);
        let (mut middle, mut half) = (shown.middle(), Vec2::from(info.size) * 0.5 * stretch.scale.abs());
        if let Some(align) = info.text {
            let me = (shown.kind, shown.row);
            let place = world.text_widths.partition_point(|t| (t.0, t.1) < me);
            let width = world.text_widths.get(place).filter(|t| (t.0, t.1) == me);
            // The measured width is already the stretched one.
            half.x = width.map_or(half.x, |t| t.2 * 0.5);
            let side = match align {
                boltberry_script::Align::Left => half.x,
                boltberry_script::Align::Center => 0.0,
                boltberry_script::Align::Right => -half.x,
            };
            middle += Vec2::from_angle(angle.to_radians()) * side * stretch.scale.x.signum();
        }
        Area { middle, half: half.abs(), angle, shear: stretch.shear }
    }

    /// The berry in front at this place.
    fn find(&self, point: Vec2, grow: f32) -> Option<usize> {
        let layer = |i: usize| self.program().kinds[self.shown[i].kind].layer;
        // Of two on the same layer, the later one is in front.
        (0..self.shown.len())
            .filter(|i| !self.is_hidden(*i) && !self.is_locked(*i) && self.area(*i).has(point, grow))
            .max_by(|a, b| layer(*a).total_cmp(&layer(*b)).then(a.cmp(b)))
    }

    /// Chooses these berries, and shows them on the right side.
    pub(super) fn choose(&mut self, mut all: Vec<usize>) {
        self.forget_many();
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

    pub(super) fn place_new(&mut self, engine: &mut Engine, name: &str, at: Vec2) {
        let message = format!("make {name} at {}, {}", number_text(at.x), number_text(at.y));
        if self.apply(engine, "", &message, false, |d| d.place(name, at.x, at.y)) {
            // The new one is the last of all that are placed.
            self.choose(self.shown.len().checked_sub(1).into_iter().collect());
        }
    }

    /// What is chosen, without the children of others that are chosen. Those come along anyway.
    pub(super) fn tops(&self) -> Vec<usize> {
        if self.scene.placed.len() == self.shown.len() { self.scene.tops(&self.selected) } else { Vec::new() }
    }

    /// While chosen berries are moved: works out where their parents see them, and takes their children along.
    pub(super) fn show_children(&mut self) {
        for i in self.tops() {
            let now = self.shown[i].spot();
            let parent = self.shown[i].parent.map(|p| self.shown[p].spot());
            self.shown[i].local = parent.map_or(Some(now), |p| now.seen_from(&p)).unwrap_or(now);
        }
        // Parents stand before their children.
        let mut moved: Vec<bool> = (0..self.shown.len()).map(|_| false).collect();
        self.selected.iter().for_each(|i| moved[*i] = true);
        for i in 0..self.shown.len() {
            if let Some(p) = self.shown[i].parent.filter(|p| moved[*p]) {
                moved[i] = true;
                let new = self.shown[i].local.on(&self.shown[p].spot());
                self.shown[i].put_spot(new);
            }
        }
    }

    /// The chosen berries stick to this one from now on, or to none. They stay where they are.
    pub(super) fn stick_chosen(&mut self, engine: &mut Engine, parent: Option<usize>) {
        let name = |e: &Self, i: usize| e.program().kinds[e.shown[i].kind].name.clone();
        let circle = |i: usize| parent.is_some_and(|p| self.scene.belongs_to(p, i));
        let mut all: Vec<usize> = self.tops().into_iter().filter(|i| self.shown[*i].parent != parent && !circle(*i)).collect();
        if all.is_empty() {
            self.message = if parent.is_some() { "That does not work: nothing can stick to itself or to its own child" } else { "It sticks to nothing" }.into();
            return;
        }
        let seat = parent.map_or(Spot::default(), |p| self.shown[p].spot());
        let who = if let [i] = all[..] { name(self, i) } else { format!("{} berries", all.len()) };
        let message = parent.map_or(format!("{who} goes its own way now"), |p| format!("{who} sticks to {} now, and goes everywhere with it", name(self, p)));
        all.sort();
        let news: Vec<(usize, Option<Spot>)> = all.iter().map(|i| (*i, self.shown[*i].spot().seen_from(&seat))).collect();
        let Some(news) = news.into_iter().map(|(i, s)| Some((i, s?))).collect::<Option<Vec<_>>>() else {
            self.message = "Its parent has no size, so nothing can stick to it".into();
            return;
        };
        let usual: Vec<[f32; 4]> = all.iter().map(|i| self.usual_stretch(*i)).collect();
        let grows = |i: usize| self.program().kinds[self.shown[i].kind].stretch().is_some();
        let first = news.iter().any(|(i, s)| s.stretch != self.shown[*i].local.stretch) || parent.is_some_and(|p| grows(p) && all.iter().any(|i| !grows(*i)));
        let own: Vec<Placed> = all.iter().map(|i| self.scene.placed[*i].clone()).collect();
        let mut chosen = all.clone();
        let done = self.apply(engine, "", &message, first, |d| {
            let mut parent = parent;
            for (n, (_, spot)) in news.iter().enumerate() {
                let numbers = d.hang(chosen[n], spot, parent)?;
                parent = parent.map(|p| numbers[p]);
                chosen.iter_mut().for_each(|c| *c = numbers[*c]);
                for (name, to) in panel::transform::lines_for(&own[n], usual[n], spot) {
                    d.own_value(chosen[n], name, to)?;
                }
            }
            Ok(())
        });
        if done {
            self.choose(chosen);
        }
        self.refresh();
    }

    /// Gives berries another point to turn around. They stay where they are, and so do their children, but where
    /// the script says that they are changes. The answer are all of them.
    pub(super) fn show_pivots(&mut self, new: &[(usize, Vec2)]) -> Vec<usize> {
        for (i, pivot) in new {
            self.shown[*i].put_pivot(*pivot);
        }
        let new: HashSet<usize> = new.iter().map(|n| n.0).collect();
        let has = |i: usize| new.contains(&i);
        let all: Vec<usize> = (0..self.shown.len()).filter(|i| has(*i) || self.shown[*i].parent.is_some_and(has)).collect();
        for i in &all {
            let now = self.shown[*i].spot();
            let parent = self.shown[*i].parent.map(|p| self.shown[p].spot());
            if let Some(local) = parent.map_or(Some(now), |p| now.seen_from(&p)) {
                self.shown[*i].local.at = local.at;
            }
        }
        all
    }

    /// Shows a berry where its parent sees it, after `local` was changed.
    pub(super) fn put_local(&mut self, i: usize) {
        let local = self.shown[i].local;
        let new = self.shown[i].parent.map_or(local, |p| local.on(&self.shown[p].spot()));
        self.shown[i].put_spot(new);
    }

    /// While keys are recorded: every berry of that kind is where its animation has it now.
    pub(super) fn show_pose(&mut self) {
        let Some((kind, moved)) = self.posed().filter(|_| self.records()) else { return };
        let columns = self.program().kinds[kind].columns.clone();
        let by = |name: &str| moved.iter().find(|m| columns[m.0].0 == name).map_or(0.0, |m| m.1);
        let (at, angle) = (Vec2::new(by("x"), by("y")), by("angle"));
        let stretch = STRETCH.map(|s| by(s.0));
        let mut changed = vec![false; self.shown.len()];
        for i in 0..self.shown.len() {
            let parent = self.shown[i].parent;
            if parent.is_some_and(|p| changed[p]) {
                self.put_local(i);
                changed[i] = true;
            }
            if self.shown[i].kind == kind {
                let mut new = self.shown[i].spot();
                (new.at, new.angle) = (new.at + at, new.angle + angle);
                (0..4).for_each(|n| new.stretch[n] += stretch[n]);
                self.shown[i].put_spot(new);
                let parent = parent.map(|p| self.shown[p].spot());
                self.shown[i].local = parent.map_or(Some(new), |p| new.seen_from(&p)).unwrap_or(new);
                changed[i] = true;
            }
        }
    }

    /// Writes down where all chosen berries are shown now.
    pub(super) fn write_places(&mut self, engine: &mut Engine, group: &str) {
        self.show_children();
        if self.records() {
            return self.record(group);
        }
        let place = |i: &usize| (*i, self.shown[*i].local.at.x, self.shown[*i].local.at.y);
        let all: Vec<_> = self.tops().iter().map(place).collect();
        let message = match all[..] {
            [(i, x, y)] => {
                let name = &self.program().kinds[self.shown[i].kind].name;
                format!("{name} at {}, {}", number_text(x), number_text(y))
            }
            _ => format!("Moved {} berries", all.len()),
        };
        if self.write_moved(group, &message, &all) {
            return;
        }
        let read = self.read;
        self.apply(engine, group, &message, false, |d| d.shift(&all));
        // If it was not saved, they must not look as if.
        if self.read == read {
            self.refresh();
        }
    }

    /// Moving changes only numbers in the script. So nothing has to be read again, and all that is known
    /// about the scene stays right. False, and nothing is changed, if this is not such a change.
    fn write_moved(&mut self, group: &str, message: &str, all: &[(usize, f32, f32)]) -> bool {
        let Some((texts, level, path)) = &mut self.scene_from else { return false };
        // While somebody types, the scripts are newer than what is shown.
        let same = *texts == self.book.texts && *level == self.level && self.shown.len() == self.scene.placed.len();
        if !same || self.broken.is_some() {
            return false;
        }
        let Some(new) = self.scene.shift_here(&texts[path], all) else { return false };
        if new != texts[path] {
            texts.insert(path.clone(), new);
            self.book.change(texts.clone(), group);
            self.message = message.into();
        }
        let moved: Vec<usize> = all.iter().map(|a| a.0).collect();
        show_moved(&mut self.shown, &self.scene, self.play.world.as_ref().unwrap().program(), &moved);
        true
    }

    pub fn copy_selected(&mut self, engine: &mut Engine) {
        self.end_record();
        let place = |i: &usize| (*i, self.shown[*i].local.at.x + 20.0, self.shown[*i].local.at.y - 20.0);
        let all: Vec<_> = self.tops().iter().map(place).collect();
        if all.is_empty() {
            return;
        }
        let mut new = Vec::new();
        if self.apply(engine, "", "Copied", false, |d| d.copy(&all).map(|numbers| new = numbers)) {
            self.choose(new);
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
        if self.ui.focus.is_none() && !self.covered {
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
            self.closer = (self.closer * 1.15f32.powf(self.ui.wheel)).clamp(0.02, 50.0);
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
        if inside && self.broken.is_none() {
            self.right_click(engine, |e| {
                e.brush = None;
                match e.find(point, 0.0) {
                    Some(i) => {
                        if !e.selected.contains(&i) {
                            e.choose(vec![i]);
                        }
                        Some(finder::About::Placed)
                    }
                    None => Some(finder::About::Place(point)),
                }
            });
        }
        let step = match (self.snap() > 0.0, self.ui.held.shift) {
            (true, false) => self.snap(),
            (false, true) => 20.0,
            _ => 1.0,
        };
        let tidy = |p: Vec2| (p / step).round() * step + 0.0;

        if self.ui.press.is_some() && inside && self.broken.is_none() {
            self.ui.leave_field();
            self.message.clear();
            if self.picking {
                self.picking = false;
                match self.find(point, 4.0 * s / eye.zoom) {
                    Some(i) => self.stick_chosen(engine, Some(i)),
                    None => self.message = "There is no berry here. Nothing changed".into(),
                }
            } else if let Some(name) = self.brush.clone() {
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
                            // Shift adds it. On a chosen one it means steps while dragging.
                            let mut all = if self.ui.held.shift { self.selected.clone() } else { Vec::new() };
                            all.push(i);
                            self.choose(all);
                        }
                        let start = self.shown[i].place();
                        self.hold = Hold::Berries { main: i, grip: start - point, from: mouse, start, moved: false, only: Vec2::ONE };
                    }
                    None => {
                        if !self.ui.held.ctrl && !self.ui.held.shift {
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
                self.guides = [None; 2];
                let to = if step == 1.0 && !self.ui.held.ctrl { self.hold_on(main, to, only, arrange::NEAR * s / eye.zoom) } else { to };
                let by = to - self.shown[main].place();
                for i in self.tops() {
                    let place = self.shown[i].place() + by;
                    self.shown[i].put(place);
                }
                self.show_children();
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
                        let mut all: Vec<usize> = (0..self.shown.len()).filter(|i| !self.is_hidden(*i) && !self.is_locked(*i)).filter(has).collect();
                        all.extend(&self.selected);
                        self.choose(all);
                    }
                }
                _ => {}
            }
        }
        self.draw_handles();
        self.draw_guides();
    }

    pub(super) fn choose_all(&mut self) {
        self.choose((0..self.shown.len()).filter(|i| !self.is_hidden(*i) && !self.is_locked(*i)).collect());
    }

    fn use_scene_keys(&mut self, engine: &mut Engine) {
        if engine.key_pressed(Key::Escape) {
            if self.picking {
                self.picking = false;
                self.message.clear();
            } else if self.hold.moves() {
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
        let mut step = Vec2::ZERO;
        for press in std::mem::take(&mut self.ui.presses) {
            let far = if self.ui.held.shift { 10.0 } else { 1.0 };
            match (press.key, self.desk.keys.of(&press, self.ui.held)) {
                (_, Some(Does::All)) => self.choose_all(),
                (_, Some(Does::Copy)) => self.copy_selected(engine),
                (Some(Key::Delete | Key::Backspace), _) if self.remove_chosen_key() => {}
                (Some(Key::Delete | Key::Backspace), _) => self.remove_selected(engine),
                (Some(Key::Space), _) if self.sees_keys() => self.play_keys(),
                _ if self.ui.held.ctrl && press.letter == Some('c') => _ = self.keep_chosen(),
                _ if self.ui.held.ctrl && press.letter == Some('x') => {
                    if self.keep_chosen() {
                        self.remove_selected(engine);
                    }
                }
                _ if self.ui.held.ctrl && press.letter == Some('v') => {
                    let at = if self.work_area().has(self.ui.mouse) { self.eye().world(self.ui.mouse * self.ui.scale) } else { self.look };
                    self.put_kept(engine, at);
                }
                (Some(Key::ArrowLeft), _) => step.x -= far,
                (Some(Key::ArrowRight), _) => step.x += far,
                (Some(Key::ArrowUp), _) => step.y += far,
                (Some(Key::ArrowDown), _) => step.y -= far,
                (_, Some(what)) => self.tool_key(what),
                _ => {}
            }
        }
        if step != Vec2::ZERO && !self.selected.is_empty() {
            for i in self.tops() {
                let place = self.shown[i].place() + step;
                self.shown[i].put(place);
            }
            self.write_places(engine, "arrow keys");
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
        let hidden: Vec<bool> = self.program().kinds.iter().map(|k| self.hidden.contains(&k.name)).collect();
        let moves = self.posed();
        let recorded = self.records();
        let clips: Vec<Option<([usize; 3], f32, f32)>> = self.program().kinds.iter().enumerate().map(|(i, k)| {
            let (number, at) = self.clip_time(i)?;
            let column = |name: &str| k.columns.iter().position(|c| c.0 == name);
            Some(([column("clip loop")?, column("clip now")?, column("clip at")?], number, at))
        }).collect();
        // Shows an animation: what stands still in the script is moved to where it is at this time.
        let posed = |kind: usize, info: &KindInfo, values: &[f32]| {
            let mut values = values.to_vec();
            if let Some(([again, now, at], number, time)) = clips[kind] {
                (values[again], values[now], values[at]) = (number, number, time);
            }
            for (column, by) in moves.iter().filter(|m| m.0 == kind).flat_map(|m| &m.1) {
                let name = &info.columns[*column].0;
                if !recorded || !(["x", "y", "angle"].contains(&name.as_str()) || STRETCH.iter().any(|s| s.0 == name)) {
                    values[*column] += by;
                }
            }
            values
        };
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
            for berry in self.always.iter().filter(|b| !hidden[b.kind]) {
                let color = world.program().kinds[berry.kind].color;
                let table = engine.berries.table_mut(world.kinds()[berry.kind]);
                let info = &world.program().kinds[berry.kind];
                let mut values = posed(berry.kind, info, &berry.values);
                if let Some(opacity) = info.tint() {
                    values[opacity] /= 7.0;
                }
                let row = table.add_values(&values);
                table.looks_mut()[row].color = [color[0], color[1], color[2], color[3] / 7];
            }
            if !self.always.is_empty() {
                world.write(&mut engine.berries, &mut engine.letters, [eye.view(); 2]);
                faint_letters.extend(world.letters().iter().flatten().map(|t| (*t, engine.berries.table(*t).len())));
            }
            for berry in self.shown.iter().filter(|b| !hidden[b.kind]) {
                let table = engine.berries.table_mut(world.kinds()[berry.kind]);
                let info = &world.program().kinds[berry.kind];
                let row = table.add_values(&posed(berry.kind, info, &berry.values));
                if info.pivot().is_some() && moves.as_ref().is_some_and(|m| m.0 == berry.kind) {
                    table.put_middles(row..row + 1);
                }
                if berry.stretches.is_none() && berry.stretch != STRETCH.map(|s| s.1) {
                    // The first time, while a handle is dragged. Its kind has no columns for it yet.
                    let stretch = Stretch::new(berry.stretch);
                    let look = &mut table.looks_mut()[row];
                    look.size *= stretch.scale;
                    look.shear = stretch.shear;
                    table.tried.push((row, stretch));
                }
            }
            // A character that will be placed is drawn like the others. For the rest a picture is enough.
            let brush = self.brush.as_ref().and_then(|n| world.program().kinds.iter().position(|k| k.name == *n));
            let brush = brush.filter(|k| matches!(world.program().kinds[*k].picture, boltberry_script::Picture::Bones(_)));
            if let (Some(kind), true) = (brush, self.work_area().has(self.ui.mouse)) {
                let mut values: Vec<f32> = self.program().kinds[kind].columns.iter().map(|c| c.1).collect();
                let at = eye.world(self.ui.mouse * self.ui.scale);
                let [x, y] = self.program().kinds[kind].place();
                (values[x], values[y]) = (at.x, at.y);
                let table = engine.berries.table_mut(self.play.world.as_ref().unwrap().kinds()[kind]);
                let row = table.add_values(&values);
                table.put_middles(row..row + 1);
                table.looks_mut()[row].color[3] /= 2;
            }
            self.draw_tiles(engine, eye);
            // Animations play in the editor too.
            let world = self.play.world.as_mut().unwrap();
            // Berries with a camera show live what it sees.
            world.look_through(&mut engine.berries, 0.0, false);
            let cameras = &self.play.pictures.cameras;
            let pixels = Vec2::from(world.program().game.size) * eye.zoom;
            engine.insets = world.insets(pixels, Vec2::ZERO, |i| cameras.get(i).copied());
            let own: Vec<_> = self.tables.as_ref().unwrap().all().chain([grid, marks]).collect();
            engine.insets.iter_mut().for_each(|i| i.hidden.extend(&own));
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
        // Only the lines that can be seen.
        let far = eye.window * 0.5 / eye.zoom;
        let (low, high) = (eye.center - far, eye.center + far);
        if squares.is_none() && self.desk.lines {
            let (big, small) = self.grid_steps();
            for (step, alpha) in [(small, 3), (big, 5)] {
                let color = [255, 255, 255, alpha];
                for i in (low.x / step).ceil() as i32..=(high.x / step).floor() as i32 {
                    sprite(engine, grid, Vec2::new(i as f32 * step, eye.center.y), Vec2::new(line, far.y * 2.0), 0.0, color);
                }
                for i in (low.y / step).ceil() as i32..=(high.y / step).floor() as i32 {
                    sprite(engine, grid, Vec2::new(eye.center.x, i as f32 * step), Vec2::new(far.x * 2.0, line), 0.0, color);
                }
            }
        }
        // The two axes go through the middle of the world, in front of everything.
        let line_of = line * 1.5;
        let axis = |c: Color| [c[0], c[1], c[2], 150];
        sprite(engine, marks, Vec2::new(eye.center.x, 0.0), Vec2::new(far.x * 2.0, line_of), 0.0, axis(ruler::ACROSS));
        sprite(engine, marks, Vec2::new(0.0, eye.center.y), Vec2::new(line_of, far.y * 2.0), 0.0, axis(ruler::UPWARDS));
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
                frame(engine, marks, Area::flat(middle, half), COLLIDER, line);
            }
            if let Some((middle, half)) = under {
                frame(engine, marks, Area::flat(middle, half), LEMON, line * 1.5);
            }
        }
        frame(engine, marks, Area::flat(Vec2::ZERO, game * 0.5), LINE, line);
        // The edge of a camera's picture, because the world around it can look the same.
        for i in (0..self.shown.len()).filter(|i| program.kinds[self.shown[*i].kind].lens.is_some() && !hidden[self.shown[*i].kind]) {
            frame(engine, marks, self.area(i), DIM, line);
        }
        if world_size.is_some() {
            frame(engine, marks, Area::flat(Vec2::ZERO, half), FAINT, line);
        }
        // What the chosen berries touch with, or without a chosen one all of the kind on the right.
        let about = self.about.as_ref().and_then(|n| program.kinds.iter().position(|k| k.name == *n));
        let chosen: Vec<&Shown> = if self.selected.is_empty() {
            self.shown.iter().filter(|b| Some(b.kind) == about && !hidden[b.kind]).take(300).collect()
        } else {
            self.selected.iter().map(|i| &self.shown[*i]).collect()
        };
        for berry in chosen {
            let info = &program.kinds[berry.kind];
            if info.body != Body::None || info.box_given || info.reach_given {
                ring(engine, marks, berry.middle(), &collider(info, Stretch::new(berry.stretch), berry.values[ANGLE]), COLLIDER, line);
            }
        }
        for i in &self.selected {
            let area = self.area(*i);
            frame(engine, marks, area, LEMON, line * 1.5);
        }
        let mouse = eye.world(self.ui.mouse * self.ui.scale);
        if let Hold::Box(from) = self.hold {
            let area = Area::flat((from + mouse) * 0.5, (from - mouse).abs() * 0.5);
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
            // The mouse holds it at its pivot.
            let pivot = info.pivot().map_or(Vec2::ZERO, |first| Vec2::new(-info.columns[first].1, info.columns[first + 1].1));
            let mouse = self.ui.mouse + pivot * eye.zoom / self.ui.scale;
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
    fn moved_ones_are_shown_like_all_of_them() {
        let text = "game\n  start\n    make A at 1, 2\n      angle = 30\n      make B at 10, 0.5\n        make B at 3, 4\n    make B at 7, 7\n    make A at -3, 0\n      make B at 1, 1\nberry A\n  picture square\n  scale = 2\nberry B\n  picture square\n  pivot 5 -3\n";
        let program = Program::new(&[text]).unwrap_or_else(|e| panic!("{}: {}", e.at.line, e.message));
        let mut scene = Scene::read(text).unwrap().unwrap();
        let mut all = shown(&scene.placed, &program, &[]);
        let as_text = |all: &[Shown]| all.iter().map(|s| format!("{} {} {:?} {:?} {:?} {:?} {:?} {:?}", s.kind, s.row, s.values, s.at, s.pivot, s.stretch, s.local, s.parent)).collect::<Vec<_>>();
        for moves in [vec![(0, 5.125, -4.333)], vec![(1, 0.1, 0.2)], vec![(3, 1.0, 1.0), (4, 9.0, 9.0)]] {
            // Dragging leaves numbers that are not as in the script.
            moves.iter().for_each(|m| all[m.0].move_to(Vec2::splat(77.7)));
            let new = scene.shift_here(text, &moves).unwrap();
            let moved: Vec<usize> = moves.iter().map(|m| m.0).collect();
            show_moved(&mut all, &scene, &program, &moved);
            assert_eq!(as_text(&all), as_text(&shown(&scene.placed, &program, &[])));
            assert!(new != text);
        }
    }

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
    fn shows_how_big_each_berry_is() {
        let text = "game\n  start\n    make A\n    make A\n      scaley = 3\n      shear = 20\n    make B\nberry A\n  scale = 2\nberry B\n";
        let mut all = shown(&Scene::read(text).unwrap().unwrap().placed, &Program::new(&[text]).unwrap(), &[]);
        assert_eq!([0, 1, 2].map(|i: usize| all[i].stretch), [[2.0, 1.0, 1.0, 0.0], [2.0, 1.0, 3.0, 20.0], [1.0, 1.0, 1.0, 0.0]]);
        assert_eq!(all[1].scale(), [2.0, 6.0]);
        all[0].put_stretch([1.0, 5.0, 1.0, 0.0]);
        let first = all[0].stretches.unwrap();
        assert_eq!(all[0].values[first..first + 4], [1.0, 5.0, 1.0, 0.0]);
        all[2].put_stretch([4.0, 1.0, 1.0, 0.0]);
        assert_eq!(all[2].scale(), [4.0, 4.0]);
    }

    #[test]
    fn a_new_pivot_moves_nothing_that_is_seen() {
        let text = "game\n  start\n    make Door at 100, 50\n      angle = 90\n      scale = 2\nberry Door\n  size 40 10\n  pivot left\n";
        let mut all = shown(&Scene::read(text).unwrap().unwrap().placed, &Program::new(&[text]).unwrap(), &[]);
        let door = &mut all[0];
        let near = |a: Vec2, b: Vec2| assert!(a.distance(b) < 0.001, "{a} {b}");
        near(door.place(), Vec2::new(100.0, 50.0));
        near(door.middle(), Vec2::new(100.0, 90.0));
        near(door.on_me(Vec2::new(100.0, 130.0)), Vec2::new(20.0, 0.0));
        door.put_pivot(Vec2::new(20.0, 0.0));
        near(door.middle(), Vec2::new(100.0, 90.0));
        near(door.place(), Vec2::new(100.0, 130.0));
        door.turn(0.0);
        near(door.place(), Vec2::new(100.0, 130.0));
        near(door.middle(), Vec2::new(60.0, 130.0));
    }

    #[test]
    fn colliders_are_drawn_as_big_as_they_are() {
        let corners = |lines: &str| collider(&Program::new(&[format!("berry A\n  size 10\n{lines}")]).unwrap().kinds[0], Stretch::NONE, 0.0);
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
        let area = Area { middle: Vec2::new(10.0, 0.0), half: Vec2::new(50.0, 5.0), angle: 90.0, shear: 0.0 };
        assert!(area.has(Vec2::new(10.0, 40.0), 0.0));
        assert!(!area.has(Vec2::new(50.0, 0.0), 0.0));
        // It leans to the right, so its top is there and its foot is not.
        let area = Area { shear: 1.0, ..Area::flat(Vec2::ZERO, Vec2::new(10.0, 50.0)) };
        assert!(area.has(Vec2::new(40.0, 40.0), 0.0) && area.has(Vec2::new(-40.0, -40.0), 0.0) && !area.has(Vec2::new(0.0, 40.0), 0.0));
        assert!(area.inside(area.outside(Vec2::new(3.0, 7.0))).distance(Vec2::new(3.0, 7.0)) < 1e-4);
    }

    #[test]
    fn children_are_shown_where_their_parent_takes_them() {
        let text = "game\n  start\n    make Ship at 100, 50\n      angle = 90\n      scale = 2\n      make Gun at 10, 0\n        angle = 5\n        make Light at 0, 3\n\nberry Ship\n  size 40\n\nberry Gun\n  size 10\n\nberry Light\n  size 5\n";
        let program = boltberry_script::Program::new(&[text]).unwrap();
        let start = boltberry_script::Scene::read(text).unwrap().unwrap();
        let all = shown(&start.placed, &program, &[]);
        assert_eq!(all.iter().map(|s| s.parent).collect::<Vec<_>>(), [None, Some(0), Some(1)]);
        // 10 to its right, with everything turned to the left and twice as big.
        let gun = &all[1];
        assert!(gun.place().distance(Vec2::new(100.0, 70.0)) < 0.01, "{}", gun.place());
        assert!((gun.values[ANGLE] - 95.0).abs() < 0.01 && gun.scale().iter().all(|s| (s - 2.0).abs() < 0.001));
        assert_eq!(gun.local.at, Vec2::new(10.0, 0.0));
        // What is written into the script again is what stood there.
        for s in &all[1..] {
            let back = s.spot().seen_from(&all[s.parent.unwrap()].spot()).unwrap();
            assert!(back.at.distance(s.local.at) < 0.001 && (back.angle - s.local.angle).abs() < 0.001);
        }
    }
}
