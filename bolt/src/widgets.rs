//! Sliders, switches, bars and fields to write in: what the player does with them, and how they look.

use super::{Pictures, World, far_of, half_of};
use boltberry::{ANGLE, Berries, Blend, Font, Kind, KindId, Letters, Look, Table, Vec2, View, Writing, X, Y};
use boltberry_script::{KEYS, KindInfo, Program, Source, Tool, Widget, number_of, words_of};

/// Something that was written on the keyboard.
#[derive(Clone, Debug, PartialEq)]
pub enum Typed {
    Letters(String),
    Back,
    Delete,
    Left,
    Right,
    Home,
    End,
    /// Enter or escape. With true it is enter.
    Done(bool),
    /// On to the next field.
    Next,
}

/// A held key waits so many seconds, and then moves a slider so often each second.
const WAIT: f32 = 0.35;
const REPEAT: f32 = 0.05;
/// How far words are away from the edge of a field.
const EDGE: f32 = 0.32;

/// A white disc. All round shapes are cut out of it.
pub fn disc() -> (u32, Vec<u8>) {
    let n = 128u32;
    let one = |x: u32, y: u32| {
        let p = Vec2::new(x as f32, y as f32) + 0.5 - n as f32 * 0.5;
        [255, 255, 255, ((n as f32 * 0.5 - p.length()).clamp(0.0, 1.0) * 255.0) as u8]
    };
    (n, (0..n * n).flat_map(|i| one(i % n, i / n)).collect())
}

pub fn is_drawn(k: &KindInfo) -> bool {
    k.drawn || k.tool.is_some()
}

/// Adds a table for the shapes of everything that is drawn out of them.
pub fn add_shapes(program: &Program, berries: &mut Berries, p: &Pictures) -> Vec<Option<KindId>> {
    let add = |k: &KindInfo| {
        is_drawn(k).then(|| {
            let id = berries.add_kind(Kind {
                texture: p.disc,
                blend: Blend::Soft,
                layer: k.layer,
                look: Look::new(Vec2::ONE),
                reach: 0.0,
                fields: Vec::new(),
                half: None,
                visible: true,
                fixed: k.fixed,
            });
            berries.table_mut(id).far = far_of(k);
            id
        })
    };
    program.kinds.iter().map(add).collect()
}

/// Draws shapes around one place, turned like the berry there.
pub struct Brush<'a> {
    pub table: &'a mut Table,
    pub place: Vec2,
    pub angle: f32,
}

impl Brush<'_> {
    fn sprite(&mut self, at: Vec2, size: Vec2, uv: [u16; 4], color: [u8; 4]) {
        let at = if self.angle == 0.0 { at } else { Vec2::from_angle(self.angle.to_radians()).rotate(at) };
        let row = self.table.add(self.place.x + at.x, self.place.y + at.y);
        self.table.looks_mut()[row] = Look { size, uv, color, shear: 0.0 };
        if self.angle != 0.0 {
            self.table.column_mut(ANGLE)[row] = self.angle;
        }
    }

    /// A box with round corners, `at` from the middle.
    pub fn round(&mut self, at: Vec2, size: Vec2, radius: f32, color: [u8; 4]) {
        let half = size * 0.5;
        if half.min_element() <= 0.0 {
            return;
        }
        let r = radius.clamp(0.0, half.min_element());
        const M: u16 = u16::MAX / 2;
        // From, to, and which part of the disc: left, the line in the middle, right.
        let cuts = |half: f32| [(-half, r - half, 0, M), (r - half, half - r, M, M), (half - r, half, M, u16::MAX)];
        for (low, high, top, bottom) in cuts(half.y) {
            for (left, right, a, b) in cuts(half.x) {
                let size = Vec2::new(right - left, high - low);
                if size.min_element() > 0.001 {
                    let middle = at + Vec2::new(left + right, low + high) * 0.5;
                    // The picture begins at the top.
                    // A hair bigger, or there could be a gap between two pieces.
                    self.sprite(middle, size + 0.01, [a, u16::MAX - bottom, b, u16::MAX - top], color);
                }
            }
        }
    }
}

fn mix([r, g, b, a]: [u8; 4], to: u8, part: f32) -> [u8; 4] {
    let one = |c: u8| (c as f32 + (to as f32 - c as f32) * part).round() as u8;
    [one(r), one(g), one(b), a]
}

fn light([r, g, b, _]: [u8; 4]) -> bool {
    r as u32 * 3 + g as u32 * 6 + b as u32 > 1500
}

fn column(info: &KindInfo, name: &str) -> usize {
    info.columns.iter().position(|c| c.0 == name).expect("every berry of this sort has it")
}

/// How far a value is on its way from one end to the other, from 0 to 1.
fn part_of(value: f32, [from, to]: [f32; 2]) -> f32 {
    let part = (value - from) / (to - from);
    if part.is_finite() { part.clamp(0.0, 1.0) } else { 0.0 }
}

/// The value at this part of the way, on one of its steps.
fn value_at(part: f32, [from, to]: [f32; 2], step: f32) -> f32 {
    let mut value = from + (to - from) * part.clamp(0.0, 1.0);
    if step > 0.0 {
        value = from + ((value - from) / step).round() * step;
        // Without this, 3 steps of 0.1 are 0.3000001.
        value = (value * 10000.0).round() / 10000.0;
    }
    value.clamp(from.min(to), from.max(to))
}

/// Which of its options a value means, counted from 0.
fn choice_of(value: f32, widget: &Widget) -> usize {
    (value.max(1.0) as usize - 1).min(widget.choices.len().saturating_sub(1))
}

/// Cuts words into lines that are not longer than `wide`.
pub(super) fn lines(text: &str, wide: Option<f32>, width: impl Fn(&str) -> f32) -> Vec<String> {
    let mut all = Vec::new();
    for part in text.split('\n') {
        let mut line = String::new();
        for word in part.split(' ') {
            let longer = if line.is_empty() { word.into() } else { format!("{line} {word}") };
            if line.is_empty() || wide.is_none_or(|wide| width(&longer) <= wide) {
                line = longer;
            } else {
                all.push(std::mem::replace(&mut line, word.into()));
            }
        }
        all.push(line);
    }
    all
}

impl World {
    fn source(&self, berries: &Berries, kind: usize, row: usize, from: Source) -> f32 {
        match from {
            Source::Own(column) => berries.table(self.kinds[kind]).column(column)[row],
            Source::Shared(place) => self.ctx.host.shared[place],
            Source::Fixed(n) => n,
        }
    }

    fn set_source(&mut self, berries: &mut Berries, kind: usize, row: usize, to: Source, value: f32) {
        match to {
            Source::Own(column) => berries.table_mut(self.kinds[kind]).column_mut(column)[row] = value,
            Source::Shared(place) => self.ctx.host.shared[place] = value,
            Source::Fixed(_) => {}
        }
    }

    /// Every kind with a tool of this sort.
    fn tools(&self, wanted: Tool) -> impl Iterator<Item = (usize, Widget)> + use<> {
        let program = self.program.clone();
        (0..program.kinds.len()).filter_map(move |i| Some((i, program.kinds[i].widget.clone().filter(|w| w.what == wanted)?)))
    }

    fn rows(&self, berries: &Berries, kind: usize) -> Vec<usize> {
        let table = berries.table(self.kinds[kind]);
        (0..table.len()).filter(|row| !table.is_leaving(*row)).collect()
    }

    fn own(&self, berries: &Berries, kind: usize, row: usize, name: &str) -> f32 {
        berries.table(self.kinds[kind]).column(column(&self.program.kinds[kind], name))[row]
    }

    fn set_own(&self, berries: &mut Berries, kind: usize, row: usize, name: &str, to: f32) {
        berries.table_mut(self.kinds[kind]).column_mut(column(&self.program.kinds[kind], name))[row] = to;
    }

    /// Where the mouse is, seen from the middle of this berry.
    fn mouse_from(&self, berries: &Berries, kind: usize, row: usize) -> Vec2 {
        let (info, table) = (&self.program.kinds[kind], berries.table(self.kinds[kind]));
        let mouse = if info.fixed { self.mouse } else { self.seen(self.mouse) } - Vec2::from(info.drift(self.eye.into()));
        mouse - Vec2::new(table.column(X)[row], table.column(Y)[row])
    }

    fn mouse_is_over(&self, berries: &Berries, kind: usize, row: usize) -> bool {
        self.mouse_from(berries, kind, row).abs().cmple(half_of(&self.program.kinds[kind], berries.table(self.kinds[kind]), row)).all() && self.mouse_in_frame(berries, kind)
    }

    /// Was this one clicked, or pressed while it is chosen?
    fn is_clicked(&self, berries: &Berries, kind: usize, row: usize) -> bool {
        let pressed = |name: &str| self.ctx.host.keys[KEYS.iter().position(|k| *k == name).unwrap() + KEYS.len()] != 0;
        pressed("mouse") && self.mouse_is_over(berries, kind, row)
            || (pressed("space") || pressed("enter")) && self.own(berries, kind, row, "chosen") != 0.0
    }

    /// Does somebody write into a field? Then the keys are letters.
    pub fn is_typing(&self, berries: &Berries) -> bool {
        self.tools(Tool::Field).any(|(kind, _)| berries.table(self.kinds[kind]).column(column(&self.program.kinds[kind], "typing")).iter().any(|t| *t != 0.0))
    }

    /// Takes over what was written. Call it before anybody looks at the keys.
    pub(super) fn write_in_fields(&mut self, berries: &mut Berries, dt: f32) {
        let typed = std::mem::take(&mut self.typed);
        let mut goes_on = false;
        let mut next = None;
        for (kind, widget) in self.tools(Tool::Field) {
            for row in self.rows(berries, kind) {
                self.set_own(berries, kind, row, "entered", 0.0);
                if self.own(berries, kind, row, "typing") == 0.0 {
                    continue;
                }
                goes_on = true;
                let mut letters: Vec<char> = words_of(self.source(berries, kind, row, widget.value)).chars().collect();
                let mut after = (self.own(berries, kind, row, "field at").max(0.0) as usize).min(letters.len());
                for typed in &typed {
                    let at = letters.len() - after;
                    match typed {
                        Typed::Letters(new) => {
                            let room = widget.most.saturating_sub(letters.len());
                            letters.splice(at..at, new.chars().filter(|c| !c.is_control()).take(room));
                        }
                        Typed::Back if at > 0 => {
                            letters.remove(at - 1);
                        }
                        Typed::Delete if after > 0 => {
                            letters.remove(at);
                            after -= 1;
                        }
                        Typed::Left => after = (after + 1).min(letters.len()),
                        Typed::Right => after = after.saturating_sub(1),
                        Typed::Home => after = letters.len(),
                        Typed::End => after = 0,
                        Typed::Done(enter) => {
                            self.set_own(berries, kind, row, "typing", 0.0);
                            self.set_own(berries, kind, row, "entered", *enter as u8 as f32);
                            break;
                        }
                        Typed::Next => {
                            next = Some((kind, row));
                            break;
                        }
                        Typed::Back | Typed::Delete => {}
                    }
                }
                // The line where the next letter goes blinks, but not while somebody writes.
                let time = if typed.is_empty() { self.own(berries, kind, row, "field time") + dt } else { 0.0 };
                self.set_own(berries, kind, row, "field time", time);
                self.set_own(berries, kind, row, "field at", after as f32);
                self.set_source(berries, kind, row, widget.value, number_of(&letters.into_iter().collect::<String>()));
            }
        }
        if let Some(from) = next {
            self.next_field(berries, from);
        }
        if goes_on {
            self.mute();
        }
    }

    /// Goes from this field to the one below, or from the last one to the first.
    fn next_field(&mut self, berries: &mut Berries, from: (usize, usize)) {
        let mut all = Vec::new();
        for (kind, _) in self.tools(Tool::Field) {
            let table = berries.table(self.kinds[kind]);
            all.extend(self.rows(berries, kind).into_iter().map(|row| (kind, row, Vec2::new(table.column(X)[row], table.column(Y)[row]))));
        }
        all.sort_by(|a, b| b.2.y.total_cmp(&a.2.y).then(a.2.x.total_cmp(&b.2.x)));
        let at = all.iter().position(|f| (f.0, f.1) == from).unwrap_or(0);
        let new = all[(at + 1) % all.len()];
        self.write_only_in(berries, Some((new.0, new.1)));
    }

    /// Nobody writes in another field any more.
    fn write_only_in(&self, berries: &mut Berries, field: Option<(usize, usize)>) {
        for (kind, _) in self.tools(Tool::Field) {
            for row in self.rows(berries, kind) {
                let on = field == Some((kind, row));
                self.set_own(berries, kind, row, "typing", on as u8 as f32);
                if on {
                    self.set_own(berries, kind, row, "chosen", 1.0);
                    self.set_own(berries, kind, row, "field at", 0.0);
                    self.set_own(berries, kind, row, "field time", 0.0);
                } else if field.is_some() {
                    self.set_own(berries, kind, row, "chosen", 0.0);
                }
            }
        }
    }

    /// The game does not see the keys that are down now until they are let go. The mouse stays.
    pub(super) fn mute(&mut self) {
        let count = KEYS.len();
        for i in (0..count).filter(|i| !KEYS[*i].ends_with("mouse")) {
            let keys = &mut self.ctx.host.keys;
            self.muted[i] |= keys[i] != 0;
            (keys[i], keys[i + count]) = (0, 0);
        }
    }

    /// Hides the keys that are muted.
    pub(super) fn stay_mute(&mut self) {
        let keys = &mut self.ctx.host.keys;
        for (i, muted) in self.muted.iter_mut().enumerate().filter(|m| *m.1) {
            *muted = keys[i] != 0;
            (keys[i], keys[i + KEYS.len()]) = (0, 0);
        }
    }

    /// Sliders move, switches turn and fields open. True if left and right belong to a slider now.
    pub(super) fn use_widgets(&mut self, berries: &mut Berries, dt: f32) {
        let paused = self.paused();
        let program = self.program.clone();
        let sleeps = |kind: usize| paused && !program.kinds[kind].always;
        let key = |world: &Self, name: &str| world.ctx.host.keys[KEYS.iter().position(|k| *k == name).unwrap()] != 0;
        let clicks = self.ctx.host.keys[KEYS.iter().position(|k| *k == "mouse").unwrap() + KEYS.len()] != 0;
        for (kind, widget) in self.tools(Tool::Slider).filter(|t| !sleeps(t.0)) {
            for row in self.rows(berries, kind) {
                let size = Vec2::from(program.kinds[kind].size).abs();
                let ends = widget.ends.map(|e| self.source(berries, kind, row, e));
                let old = self.source(berries, kind, row, widget.value);
                let mut new = old;
                if clicks && self.mouse_is_over(berries, kind, row) {
                    self.set_own(berries, kind, row, "slider held", 1.0);
                }
                if self.own(berries, kind, row, "slider held") != 0.0 {
                    if key(self, "mouse") || clicks {
                        // The knob stays inside, so its way is a bit shorter.
                        let way = (size.x - size.y).max(1.0);
                        let wide = berries.table(self.kinds[kind]).stretch(row).map_or(1.0, |s| s.scale.x.abs().max(0.01));
                        new = value_at(self.mouse_from(berries, kind, row).x / wide / way + 0.5, ends, widget.step);
                    } else {
                        self.set_own(berries, kind, row, "slider held", 0.0);
                    }
                }
                let way = key(self, "right") as i32 - key(self, "left") as i32;
                let mut held = self.own(berries, kind, row, "slider key");
                if way != 0 && self.own(berries, kind, row, "chosen") != 0.0 {
                    let count = |held: f32| if held < WAIT { 0.0 } else { ((held - WAIT) / REPEAT).floor() + 1.0 };
                    let first = held == 0.0;
                    let before = count(held);
                    held += dt.max(0.0001);
                    let times = first as u8 as f32 + count(held) - before;
                    let step = if widget.step > 0.0 { widget.step } else { (ends[1] - ends[0]).abs() / 20.0 };
                    let part = part_of(new + step * times * way as f32 * (ends[1] - ends[0]).signum(), ends);
                    if times > 0.0 {
                        new = value_at(part, ends, widget.step);
                    }
                } else {
                    held = 0.0;
                }
                self.set_own(berries, kind, row, "slider key", held);
                if new != old {
                    self.set_source(berries, kind, row, widget.value, new);
                }
            }
        }
        for (kind, widget) in self.tools(Tool::Switch).filter(|t| !sleeps(t.0)) {
            for row in self.rows(berries, kind) {
                if self.is_clicked(berries, kind, row) {
                    let on = self.source(berries, kind, row, widget.value) != 0.0;
                    self.set_source(berries, kind, row, widget.value, !on as u8 as f32);
                }
            }
        }
        for (kind, widget) in self.tools(Tool::Options).filter(|t| !sleeps(t.0)) {
            for row in self.rows(berries, kind) {
                let pressed = |name: &str| self.ctx.host.keys[KEYS.iter().position(|k| *k == name).unwrap() + KEYS.len()] != 0;
                let chosen = self.own(berries, kind, row, "chosen") != 0.0;
                let mut way = if chosen { pressed("right") as i32 - pressed("left") as i32 } else { 0 };
                if way == 0 && self.is_clicked(berries, kind, row) {
                    // The left end goes back, everything else goes on.
                    let half = half_of(&program.kinds[kind], berries.table(self.kinds[kind]), row);
                    let back = clicks && self.mouse_is_over(berries, kind, row) && self.mouse_from(berries, kind, row).x < half.x * -0.4;
                    way = if back { -1 } else { 1 };
                }
                if way != 0 {
                    let count = widget.choices.len() as i32;
                    let now = choice_of(self.source(berries, kind, row, widget.value), &widget) as i32;
                    self.set_source(berries, kind, row, widget.value, ((now + way).rem_euclid(count) + 1) as f32);
                }
            }
        }
        let mut opened = None;
        for (kind, _) in self.tools(Tool::Field).filter(|t| !sleeps(t.0)) {
            let clicked = |row: &usize| self.is_clicked(berries, kind, *row);
            opened = opened.or(self.rows(berries, kind).into_iter().find(clicked).map(|row| (kind, row)));
        }
        if opened.is_some() || clicks {
            // A click somewhere else is enough to stop.
            self.write_only_in(berries, opened);
        }
        if opened.is_some() {
            self.mute();
        }
    }

    /// Is a slider or one with options chosen? Then left and right belong to it.
    pub(super) fn slider_is_chosen(&self, berries: &Berries) -> bool {
        self.tools(Tool::Slider).chain(self.tools(Tool::Options)).any(|(kind, _)| berries.table(self.kinds[kind]).column(column(&self.program.kinds[kind], "chosen")).iter().any(|c| *c != 0.0))
    }

    /// Draws all shapes, and the words in fields.
    pub(super) fn draw_shapes(&mut self, berries: &mut Berries, letters: &mut Letters, views: [View; 2], dt: f32) {
        let program = self.program.clone();
        for (kind, info) in program.kinds.iter().enumerate() {
            let Some(shapes) = self.shapes[kind] else { continue };
            berries.table_mut(shapes).clear();
            let writes = matches!(info.tool, Some(Tool::Field | Tool::Options));
            if writes {
                berries.table_mut(self.letters[kind].expect("made for every field")).clear();
            }
            let size = Vec2::from(info.size).abs();
            // The first shape and the first letter of every berry that is bigger or slanted.
            let words = self.letters[kind].filter(|_| writes);
            let count = |berries: &Berries| [Some(shapes), words].map(|t| t.map_or(0, |t| berries.table(t).len()));
            let mut begins = Vec::new();
            for row in self.rows(berries, kind) {
                let table = berries.table(self.kinds[kind]);
                let place = Vec2::new(table.column(X)[row], table.column(Y)[row]);
                let angle = table.column(ANGLE)[row];
                if table.stretches.is_some() || !table.tried.is_empty() {
                    begins.push((count(berries), place, angle, table.stretch(row)));
                }
                let tone = super::color_of(info, table, row);
                let chosen = info.choice && self.own(berries, kind, row, "chosen") != 0.0;
                let bright = |color: [u8; 4]| if chosen { mix(color, 255, 0.16) } else { color };
                // A bar or a slider is round at its ends, everything else a bit at its corners.
                let radius = info.round.unwrap_or(match info.tool {
                    Some(Tool::Field | Tool::Options) => 8.0,
                    _ => f32::MAX,
                });
                let Some(widget) = &info.widget else {
                    Brush { table: berries.table_mut(shapes), place, angle }.round(Vec2::ZERO, size, radius, bright(tone));
                    continue;
                };
                let value = self.source(berries, kind, row, widget.value);
                let part = part_of(value, widget.ends.map(|e| self.source(berries, kind, row, e)));
                let dark = mix(tone, 24, 0.78);
                match widget.what {
                    Tool::Bar => {
                        let mut brush = Brush { table: berries.table_mut(shapes), place, angle };
                        if info.drawn {
                            brush.round(Vec2::ZERO, size, radius, dark);
                        }
                        // Always as high as the bar, so a small part is not a flat drop.
                        let wide = (size.x * part).max(if part > 0.0 { size.y.min(size.x) } else { 0.0 });
                        brush.round(Vec2::new((wide - size.x) * 0.5, 0.0), Vec2::new(wide, size.y), radius, tone);
                    }
                    Tool::Slider => {
                        let mut brush = Brush { table: berries.table_mut(shapes), place, angle };
                        let line = size.y * 0.3;
                        let way = (size.x - size.y).max(0.0);
                        let x = way * (part - 0.5);
                        if info.drawn {
                            brush.round(Vec2::ZERO, Vec2::new(way + line, line), radius, dark);
                        }
                        let wide = way * part + line;
                        brush.round(Vec2::new((wide - way - line) * 0.5, 0.0), Vec2::new(wide, line), radius, bright(tone));
                        let knob = size.y * if chosen { 0.92 } else { 0.78 };
                        brush.round(Vec2::new(x, 0.0), Vec2::splat(knob), radius, [255, 255, 255, tone[3]]);
                    }
                    Tool::Switch => {
                        let on = (value != 0.0) as u8 as f32;
                        let old = self.own(berries, kind, row, "switch at");
                        // It slides over. The first picture shows it where it is.
                        let at = if old < 0.0 { on } else { old + (on - old).clamp(-dt * 8.0, dt * 8.0) };
                        self.set_own(berries, kind, row, "switch at", at);
                        let mut brush = Brush { table: berries.table_mut(shapes), place, angle };
                        if info.drawn {
                            let color = std::array::from_fn(|i| (dark[i] as f32 + (tone[i] as f32 - dark[i] as f32) * at) as u8);
                            brush.round(Vec2::ZERO, size, radius, bright(color));
                        }
                        let knob = size.y * 0.74;
                        let way = (size.x - size.y).max(0.0);
                        brush.round(Vec2::new(way * (at - 0.5), 0.0), Vec2::splat(knob), radius, [255, 255, 255, tone[3]]);
                    }
                    Tool::Options => {
                        let ink = if light(tone) { [28, 26, 38, tone[3]] } else { [255, 255, 255, tone[3]] };
                        let mut brush = Brush { table: berries.table_mut(shapes), place, angle };
                        if info.drawn {
                            brush.round(Vec2::ZERO, size + 3.0, radius + 1.5, mix(tone, if light(tone) { 0 } else { 255 }, if chosen { 0.55 } else { 0.14 }));
                            brush.round(Vec2::ZERO, size, radius, bright(tone));
                        }
                        // An arrow at both ends, each out of two short lines.
                        let arm = (size.y * 0.2).max(2.0);
                        let thin = (size.y * 0.07).max(1.5);
                        for side in [-1.0, 1.0] {
                            for up in [-1.0, 1.0] {
                                let tip = Vec2::new(side * (size.x * 0.5 - size.y * 0.36), 0.0);
                                let turn = Vec2::from_angle(angle.to_radians());
                                let middle = tip + Vec2::new(-side, up) * arm * 0.35;
                                let mut line = Brush { table: berries.table_mut(shapes), place: place + turn.rotate(middle), angle: angle - 45.0 * side * up };
                                line.round(Vec2::ZERO, Vec2::new(arm + thin, thin), thin * 0.5, [ink[0], ink[1], ink[2], (ink[3] as f32 * 0.7) as u8]);
                            }
                        }
                        let view = views[info.fixed as usize];
                        let font = info.font.map_or(Font::Plain, |i| Font::Own(i as u8));
                        let mut text = self.ctx.host.words(widget.choices[choice_of(value, widget)]).to_string();
                        let mut high = (size.y * 0.45).max(6.0);
                        let (room, wide) = (size.x - size.y * 1.4, letters.seen_width(view, &text, high, font));
                        if wide > room {
                            high *= (room / wide).max(0.5);
                        }
                        while !text.is_empty() && letters.seen_width(view, &text, high, font) > room {
                            text.pop();
                        }
                        let writing = Writing { text: &text, place, angle, size: high, color: ink, align: boltberry::Align::Center, font, room: false };
                        letters.write(berries.table_mut(self.letters[kind].unwrap()), view, writing);
                    }
                    Tool::Field => {
                        let typing = self.own(berries, kind, row, "typing") != 0.0;
                        let mut brush = Brush { table: berries.table_mut(shapes), place, angle };
                        if info.drawn {
                            let line = if light(tone) { 0 } else { 255 };
                            brush.round(Vec2::ZERO, size + 3.0, radius + 1.5, mix(tone, line, if typing { 0.55 } else { 0.14 }));
                            brush.round(Vec2::ZERO, size, radius, if typing { tone } else { bright(tone) });
                        }
                        let words = words_of(value);
                        let ink = if light(tone) { [28, 26, 38, tone[3]] } else { [255, 255, 255, tone[3]] };
                        let view = views[info.fixed as usize];
                        let font = info.font.map_or(Font::Plain, |i| Font::Own(i as u8));
                        let high = (size.y * 0.45).max(6.0);
                        let edge = size.y * EDGE;
                        let room = size.x - edge * 2.0;
                        let hint = words.is_empty();
                        let mut text: String = if hint { self.ctx.host.words(widget.hint).to_string() } else { words.to_string() };
                        let mut before = if hint { 0 } else { text.chars().count().saturating_sub(self.own(berries, kind, row, "field at") as usize) };
                        // Long words move to the left, so that one sees what is written.
                        while typing && before > 0 && letters.seen_width(view, &text.chars().take(before).collect::<String>(), high, font) > room {
                            text.remove(0);
                            before -= 1;
                        }
                        while !text.is_empty() && letters.seen_width(view, &text, high, font) > room {
                            text.pop();
                        }
                        let turn = Vec2::from_angle(angle.to_radians());
                        let start = Vec2::new(edge - size.x * 0.5, 0.0);
                        if typing && self.own(berries, kind, row, "field time") % 1.0 < 0.55 {
                            let x = letters.seen_width(view, &text.chars().take(before).collect::<String>(), high, font);
                            let thin = (high * 0.08).max(1.0);
                            let mut brush = Brush { table: berries.table_mut(shapes), place, angle };
                            brush.round(start + Vec2::new(x + thin, 0.0), Vec2::new(thin, high * 1.25), 0.0, ink);
                        }
                        let ink = if hint { [ink[0], ink[1], ink[2], (ink[3] as f32 * 0.45) as u8] } else { ink };
                        let writing = Writing { text: &text, place: place + turn.rotate(start), angle, size: high, color: ink, align: boltberry::Align::Left, font, room: false };
                        letters.write(berries.table_mut(self.letters[kind].unwrap()), view, writing);
                    }
                }
            }
            let mut ends = count(berries);
            for (begin, place, angle, stretch) in begins.into_iter().rev() {
                if let Some(stretch) = stretch {
                    berries.table_mut(shapes).stretch_rows(begin[0]..ends[0], place, angle, stretch);
                    if let Some(words) = words {
                        berries.table_mut(words).stretch_rows(begin[1]..ends[1], place, angle, stretch);
                    }
                }
                ends = begin;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_knows_its_steps() {
        assert_eq!(value_at(0.32, [0.0, 1.0], 0.1), 0.3);
        assert_eq!(value_at(2.0, [0.0, 10.0], 3.0), 9.0);
        assert_eq!(value_at(0.25, [10.0, 0.0], 0.0), 7.5);
        assert_eq!((part_of(5.0, [0.0, 10.0]), part_of(-5.0, [0.0, 10.0]), part_of(1.0, [1.0, 1.0])), (0.5, 0.0, 0.0));
    }

    #[test]
    fn long_texts_get_lines() {
        let cut = |text: &str, wide| lines(text, wide, |t| t.chars().count() as f32);
        assert_eq!(cut("one two three", Some(7.0)), ["one two", "three"]);
        assert_eq!(cut("a verylongword b", Some(5.0)), ["a", "verylongword", "b"]);
        assert_eq!(cut("one\ntwo  x", None), ["one", "two  x"]);
        assert_eq!(cut("", Some(5.0)), [""]);
    }

    #[test]
    fn round_boxes_are_nine_pieces() {
        let mut berries = Berries::default();
        let kind = berries.add_kind(Kind { texture: Pictures::default().square, blend: Blend::Soft, layer: 0.0, look: Look::new(Vec2::ONE), reach: 0.0, fields: vec![], half: None, visible: true, fixed: false });
        let mut area = |size: Vec2, radius: f32| {
            let table = berries.table_mut(kind);
            table.clear();
            Brush { table, place: Vec2::ZERO, angle: 0.0 }.round(Vec2::ZERO, size, radius, [255; 4]);
            (table.len(), table.looks().iter().map(|l| (l.size.x - 0.01) * (l.size.y - 0.01)).sum::<f32>().round())
        };
        assert_eq!(area(Vec2::new(100.0, 40.0), 10.0), (9, 4000.0));
        // The ends of a pill, and a disc.
        assert_eq!(area(Vec2::new(100.0, 40.0), 99.0).0, 6);
        assert_eq!(area(Vec2::splat(40.0), 99.0).0, 4);
        assert_eq!(area(Vec2::new(100.0, 40.0), 0.0), (1, 4000.0));
        assert_eq!(area(Vec2::ZERO, 5.0).0, 0);
    }
}
