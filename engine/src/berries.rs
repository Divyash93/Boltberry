//! Berries: everything in a game is one. A coin is a berry, the player is a berry.
//!
//! All berries of one kind live in one table, with one list per value. Moving them all
//! is a plain loop over those lists, and the whole table is drawn in one go.

use crate::gpu::{Blend, TextureId};
use crate::form::{Form, Pose, turn_of};
use crate::physics::{Body, Knot, Physics, Shape, Tie, YOUNG};
use crate::sprites::Look;
use crate::stretch::{Stretch, Stretches};
use crate::touch::Grid;
use glam::Vec2;

/// The columns every kind has. `z` is the depth: higher is in front. `ANGLE` is the turn in
/// degrees, anticlockwise. The kind's own values come after these, starting at [`OWN`].
pub const X: usize = 0;
pub const Y: usize = 1;
pub const Z: usize = 2;
pub const ANGLE: usize = 3;
pub const OWN: usize = 4;

/// Names a kind of berry. A plain number, so scripts can hold one too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KindId(pub(crate) u32);

/// Names one berry for as long as it lives. After the berry is removed this name
/// never points at another berry, so it is safe to keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Berry {
    pub(crate) kind: KindId,
    slot: u32,
    life: u32,
}

impl Berry {
    pub fn kind(self) -> KindId {
        self.kind
    }

    /// For lists that are sorted by kind.
    pub(crate) fn numbers(self) -> (u32, u32, u32) {
        (self.kind.0, self.slot, self.life)
    }
}

/// Describes a kind of berry.
#[derive(Clone, Debug)]
pub struct Kind {
    pub texture: TextureId,
    pub blend: Blend,
    /// Kinds with a higher layer are drawn in front. New berries get this as their `z`.
    pub layer: f32,
    /// What a new berry looks like.
    pub look: Look,
    /// Radius of the circle used for touching. If `half` is set, anything over 0
    /// makes it a capsule and not a box.
    pub reach: f32,
    /// Half the width and height of the box used for touching, if it is a box and not a circle.
    pub half: Option<Vec2>,
    /// The kind's own values (speed, health...) and what a new berry starts with.
    pub fields: Vec<f32>,
    /// False for berries that are not drawn themselves, like text, which is drawn letter by letter.
    pub visible: bool,
    /// True for berries that stay in their place on the screen when the camera moves.
    pub fixed: bool,
}

impl Kind {
    fn shape(&self) -> Shape {
        match self.half {
            None => Shape::Round(self.reach),
            Some(half) if self.reach > 0.0 => Shape::Capsule(half),
            Some(half) => Shape::Box(half),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Slot {
    row: u32,
    life: u32,
    leaving: bool,
}

/// Berries of one layer that stand on the ground hide each other: whoever is lower is in front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    /// The feet are so far below the place of the berry.
    Below(f32),
    /// The height of the feet in the world is in this column.
    Column(usize),
}

/// How a layer of the background goes along with the camera, and if it has an end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Far {
    /// How much it moves when the camera moves: 1 is like the world, 0 stays on the screen.
    pub parallax: Vec2,
    /// It is drawn again and again in these steps, as often as the window needs. 0 is only once.
    pub endless: Vec2,
}

/// So many times is one layer drawn at most in each direction.
const MOST_COPIES: f32 = 64.0;

impl Far {
    /// How far away from its place it is drawn, when the camera is here.
    pub fn drift(&self, middle: Vec2) -> Vec2 {
        (1.0 - self.parallax) * middle
    }

    /// How far every copy is away. `there` are the corners around its berries, `shown` those of the
    /// part of the world that the window shows.
    fn copies(&self, middle: Vec2, there: [Vec2; 2], shown: [Vec2; 2]) -> Vec<Vec2> {
        let drift = self.drift(middle);
        let steps = |axis: usize| {
            let step = self.endless[axis];
            if step <= 0.0 {
                return (0.0, 0.0);
            }
            let first = ((shown[0][axis] - drift[axis] - there[1][axis]) / step).ceil();
            let last = ((shown[1][axis] - drift[axis] - there[0][axis]) / step).floor();
            let much = ((last - first + 1.0 - MOST_COPIES) * 0.5).max(0.0).ceil();
            (first + much, last - much)
        };
        let ((x, end), (first, last)) = (steps(0), steps(1));
        let mut all = Vec::new();
        // Not a number is never smaller, so this ends.
        let mut y = first;
        while y <= last {
            let mut x = x;
            while x <= end {
                all.push(drift + Vec2::new(x, y) * self.endless);
                x += 1.0;
            }
            y += 1.0;
        }
        all
    }
}

/// All berries of one kind. Row 5 of every list belongs to the same berry.
///
/// Rows stay put during `update`. They can change between frames, when removed berries
/// are really taken out, so keep a [`Berry`] and not a row for later.
pub struct Table {
    pub(crate) kind: Kind,
    pub(crate) columns: Vec<Vec<f32>>,
    /// Which of x, y, z and angle must be sent to the graphics card again.
    pub(crate) moved: [bool; OWN],
    /// Which columns could have changed since the looks were made from them. See `stretch.rs`.
    pub(crate) touched: Vec<bool>,
    /// How see-through the kind was then.
    pub(crate) alpha: u8,
    pub(crate) looks: Vec<Look>,
    pub(crate) slot_of_row: Vec<u32>,
    pub(crate) slots: Vec<Slot>,
    pub(crate) free: Vec<u32>,
    pub(crate) leaving: Vec<u32>,
    pub(crate) looks_changed: bool,
    /// Is drawn in the place of the berries. Whoever sets it fills it again in every frame.
    pub mesh: Option<crate::Mesh>,
    /// Set for a layer that moves slower than the world, or has no end.
    pub far: Option<Far>,
    /// Set if whoever is lower is drawn in front of the others, also of those in other tables.
    pub stands: Option<Stand>,
    /// Set if single berries can be bigger or slanted.
    pub stretches: Option<Stretches>,
    /// The first of four columns, if berries turn around another point than their middle: see `pivot.rs`.
    pub pivot: Option<usize>,
    /// Rows that only look stretched for one picture, although their kind has no columns for it.
    pub tried: Vec<(usize, Stretch)>,
    /// Only what is in one of these boxes is drawn: the middle and half of the size. With true they stand still on the
    /// screen, like `fixed` berries. Whoever sets it does it again in every frame.
    pub inside: Option<(bool, Vec<[Vec2; 2]>)>,
    pub(crate) changes: u64,
    /// How often an angle could have changed, and if any was not 0 when that was looked at last.
    pub(crate) turned: u64,
    /// Another number whenever a row belongs to another berry than before.
    pub(crate) order: u64,
    pub(crate) tilted: (u64, bool),
    /// The shape for touching, if it can turn or has free corners.
    form: Option<Box<FormInfo>>,
}

struct FormInfo {
    form: Form,
    /// The free corners, if it has any. Without them it is only needed when a berry is turned.
    parts: Vec<Vec<Vec2>>,
    more: f32,
    turns: bool,
}

impl Table {
    fn new(kind: Kind) -> Self {
        Self {
            columns: vec![Vec::new(); OWN + kind.fields.len()],
            moved: [false; OWN],
            touched: vec![true; OWN + kind.fields.len()],
            alpha: 255,
            kind,
            looks: Vec::new(),
            slot_of_row: Vec::new(),
            slots: Vec::new(),
            free: Vec::new(),
            leaving: Vec::new(),
            looks_changed: false,
            mesh: None,
            far: None,
            inside: None,
            stands: None,
            stretches: None,
            pivot: None,
            tried: Vec::new(),
            changes: 0,
            turned: 1,
            order: 1,
            tilted: (0, false),
            form: None,
        }
    }

    /// Where a layer is drawn, as steps away from its place.
    pub(crate) fn copies(&self, camera: &crate::Camera) -> Option<Vec<Vec2>> {
        let far = self.far?;
        if far.endless == Vec2::ZERO {
            return Some(vec![far.drift(camera.middle)]);
        }
        let mut there = [Vec2::INFINITY, Vec2::NEG_INFINITY];
        for (i, look) in self.looks.iter().enumerate() {
            let (at, half) = (Vec2::new(self.columns[X][i], self.columns[Y][i]), look.size.length() * 0.5);
            if at.is_finite() {
                there = [there[0].min(at - half), there[1].max(at + half)];
            }
        }
        Some(far.copies(camera.middle, there, camera.shows()))
    }

    /// Lets the shape for touching turn with the angle, or gives it free corners: parts that are
    /// not hollow, anticlockwise. `more` makes it bigger on all sides.
    pub fn set_form(&mut self, parts: &[Vec<Vec2>], turns: bool, more: f32) {
        let form = if parts.is_empty() { Form::new(self.kind.shape(), &[], 0.0) } else { Form::new(self.kind.shape(), parts, more) };
        self.form = Some(Box::new(FormInfo { form, parts: parts.to_vec(), more, turns }));
    }

    /// While this number stays the same, no angle has changed.
    pub(crate) fn turned(&self) -> u64 {
        self.turned
    }

    /// True if touching needs more than upright boxes and balls.
    fn needs_form(&mut self) -> bool {
        if self.any_stretch() {
            return true;
        }
        let Some(info) = &self.form else { return false };
        if !info.parts.is_empty() || !info.turns {
            return !info.parts.is_empty();
        }
        if self.tilted.0 != self.turned {
            self.tilted = (self.turned, self.columns[ANGLE].iter().any(|a| *a != 0.0));
        }
        self.tilted.1
    }

    /// The shape of a berry that is not like its kind.
    fn own_form(&self, row: usize) -> Option<Form> {
        let (stretch, skin) = (self.stretch(row)?, self.stretches?.more);
        let (parts, more) = self.form.as_ref().map_or((&[][..], 0.0), |f| (&f.parts[..], f.more));
        Some(Form::stretched(self.kind.shape(), parts, if parts.is_empty() { skin } else { more }, stretch))
    }

    /// How many times farther the biggest one reaches.
    fn most_stretch(&self) -> f32 {
        if self.stretches.is_none() { 1.0 } else { (0..self.len()).filter_map(|i| self.stretch(i)).map(Stretch::most).fold(1.0, f32::max) }
    }

    fn pose(&self, row: usize, turns: bool) -> Pose {
        let turn = if turns { turn_of(self.columns[ANGLE][row]) } else { Vec2::X };
        Pose { at: Vec2::new(self.columns[X][row], self.columns[Y][row]), turn }
    }

    /// The colour that new berries get. Those that are there keep theirs.
    pub fn set_color(&mut self, color: [u8; 4]) {
        self.kind.look.color = color;
    }

    pub fn len(&self) -> usize {
        self.slot_of_row.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slot_of_row.is_empty()
    }

    /// Adds a berry as the last row and returns that row.
    pub fn add(&mut self, x: f32, y: f32) -> usize {
        let row = self.new_row();
        let first = [x, y, self.kind.layer, 0.0];
        for (column, &value) in self.columns.iter_mut().zip(first.iter().chain(&self.kind.fields)) {
            column.push(value);
        }
        row
    }

    /// Adds a berry with a value for every column.
    pub fn add_values(&mut self, values: &[f32]) -> usize {
        assert_eq!(values.len(), self.columns.len(), "one value for every column");
        for (column, &value) in self.columns.iter_mut().zip(values) {
            column.push(value);
        }
        self.new_row()
    }

    /// Everything a new row needs besides its columns.
    fn new_row(&mut self) -> usize {
        let row = self.slot_of_row.len();
        self.looks.push(self.kind.look);
        let slot = self.free.pop().unwrap_or_else(|| {
            self.slots.push(Slot { row: 0, life: 0, leaving: false });
            self.slots.len() as u32 - 1
        });
        self.slots[slot as usize].row = row as u32;
        self.slot_of_row.push(slot);
        self.order += 1;
        self.looks_changed = true;
        self.changes += 1;
        self.turned += 1;
        self.moved = [true; OWN];
        self.touched.fill(true);
        row
    }

    /// Removes the berry in this row at the end of the frame.
    /// False if it was already being removed, so a coin can not be counted twice.
    pub fn remove(&mut self, row: usize) -> bool {
        let slot = self.slot_of_row[row];
        let s = &mut self.slots[slot as usize];
        if s.leaving {
            return false;
        }
        s.leaving = true;
        s.life = s.life.wrapping_add(1);
        self.leaving.push(slot);
        true
    }

    /// What the engine was told about this kind.
    pub fn kind(&self) -> &Kind {
        &self.kind
    }

    /// Removes all berries right now, not at the end of the frame.
    pub fn clear(&mut self) {
        for row in 0..self.len() {
            self.remove(row);
        }
        self.tidy();
        self.tried.clear();
        if let Some(mesh) = &mut self.mesh {
            mesh.clear();
        }
    }

    /// Really takes out removed berries. The last row moves into each gap.
    fn tidy(&mut self) {
        for slot in self.leaving.drain(..) {
            let s = &mut self.slots[slot as usize];
            s.leaving = false;
            let row = s.row as usize;
            self.looks.swap_remove(row);
            for column in &mut self.columns {
                column.swap_remove(row);
            }
            self.slot_of_row.swap_remove(row);
            self.order += 1;
            if let Some(&moved) = self.slot_of_row.get(row) {
                self.slots[moved as usize].row = row as u32;
            }
            self.free.push(slot);
            self.looks_changed = true;
            self.changes += 1;
            self.turned += 1;
            self.moved = [true; OWN];
            self.touched.fill(true);
        }
    }

    /// How often a berry came or went. While this stays the same, all rows are the same berries.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    pub fn looks(&self) -> &[Look] {
        &self.looks
    }

    /// Asking for this sends every look in the table to the graphics card again.
    pub fn looks_mut(&mut self) -> &mut [Look] {
        self.looks_changed = true;
        self.touched.fill(true);
        &mut self.looks
    }

    /// How many values every berry has, with the first [`OWN`].
    pub fn width(&self) -> usize {
        self.columns.len()
    }

    /// One value of every berry: [`X`], [`Y`], [`Z`], [`ANGLE`] or one of the kind's own.
    pub fn column(&self, column: usize) -> &[f32] {
        &self.columns[column]
    }

    pub fn column_mut(&mut self, column: usize) -> &mut [f32] {
        self.mark_moved(column);
        &mut self.columns[column]
    }

    /// Several columns together. Looping over these is the fast way to move things.
    /// Panics if the same column is asked for twice.
    pub fn columns_mut<const N: usize>(&mut self, columns: [usize; N]) -> [&mut [f32]; N] {
        columns.into_iter().for_each(|c| self.mark_moved(c));
        let lists = self.columns.get_disjoint_mut(columns).expect("different, existing columns");
        lists.map(Vec::as_mut_slice)
    }

    /// Where every column starts, for compiled scripts. Good until a berry is added or tidied
    /// away. Whoever writes through these must call [`Table::mark_moved`].
    pub fn pointers(&mut self) -> impl Iterator<Item = *mut f32> {
        self.columns.iter_mut().map(|c| c.as_mut_ptr())
    }

    /// Says that a column changed, so it is sent to the graphics card again if it is needed there.
    pub fn mark_moved(&mut self, column: usize) {
        if let Some(moved) = self.moved.get_mut(column) {
            *moved = true;
            self.turned += (column == ANGLE) as u64;
        }
        if let Some(touched) = self.touched.get_mut(column) {
            *touched = true;
        }
    }

    /// How many berries will still be there after this frame.
    pub fn staying(&self) -> usize {
        self.len() - self.leaving.len()
    }

    /// True while a removed berry waits for the end of the frame.
    pub fn is_leaving(&self, row: usize) -> bool {
        self.slots[self.slot_of_row[row] as usize].leaving
    }

    /// Its slot, and how often that slot was used before. Together they never name another berry.
    pub(crate) fn name_of(&self, row: usize) -> (usize, u32) {
        let slot = self.slot_of_row[row] as usize;
        (slot, self.slots[slot].life)
    }

    fn spots(&self) -> [&[f32]; 2] {
        [&self.columns[X], &self.columns[Y]]
    }
}

/// Every berry in the game.
#[derive(Default)]
pub struct Berries {
    pub(crate) tables: Vec<Table>,
    grid: Grid,
    pub(crate) physics: Physics,
    pub(crate) sticks: crate::stick::Sticks,
}

impl Berries {
    pub fn add_kind(&mut self, kind: Kind) -> KindId {
        self.tables.push(Table::new(kind));
        KindId(self.tables.len() as u32 - 1)
    }

    pub fn table(&self, kind: KindId) -> &Table {
        &self.tables[kind.0 as usize]
    }

    pub fn table_mut(&mut self, kind: KindId) -> &mut Table {
        &mut self.tables[kind.0 as usize]
    }

    /// Adds a berry and returns its lasting name.
    pub fn add(&mut self, kind: KindId, x: f32, y: f32) -> Berry {
        let table = self.table_mut(kind);
        let row = table.add(x, y);
        let slot = table.slot_of_row[row];
        Berry { kind, slot, life: table.slots[slot as usize].life }
    }

    /// The lasting name of the berry in this row. None if it is being removed.
    pub fn name(&self, kind: KindId, row: usize) -> Option<Berry> {
        let table = self.table(kind);
        let (slot, life) = (row < table.len() && !table.is_leaving(row)).then(|| table.name_of(row))?;
        Some(Berry { kind, slot: slot as u32, life })
    }

    /// Ties two berries to each other. Without `long` it is as long as they are apart now. `at` is
    /// the point in the world that a hinge turns around, and without it that is halfway between
    /// them. The knot is gone when one of them is removed. At least one needs physics.
    pub fn tie(&mut self, a: Berry, b: Berry, how: Tie, long: Option<f32>, at: Option<Vec2>) {
        let place = |berry: Berry| {
            let (table, row) = (self.table(berry.kind), self.row(berry)?);
            Some(Vec2::new(table.columns[X][row], table.columns[Y][row]))
        };
        let (Some(from), Some(to)) = (place(a), place(b)) else { return };
        if a == b {
            return;
        }
        let same = |k: &&mut Knot| {
            let kind = std::mem::discriminant(&k.how) == std::mem::discriminant(&how);
            kind && (k.ends == [a, b] || k.ends == [b, a])
        };
        if let Some(old) = self.physics.ties.knots.iter_mut().find(same) {
            // Two that touch say it again in every frame.
            (old.how, old.long) = (how, long.unwrap_or(old.long));
            return;
        }
        let long = long.unwrap_or(from.distance(to)).max(0.0);
        let at = match how {
            Tie::Hinge => Some(at.unwrap_or((from + to) * 0.5)),
            Tie::Slide(_) => Some(from),
            _ => None,
        };
        self.physics.ties.knots.push(Knot { ends: [a, b], how, long, at, arms: [Vec2::ZERO; 2], was: [None; 2], breaks: f32::INFINITY, limit: None, rest: None, strain: 0.0, young: YOUNG, look: None });
    }

    /// For a knot that [`Berries::tie`] made: with which force it breaks, and its colour and thickness if it can be
    /// seen. A force of 900 holds a berry with a weight of 1. `limit` is how far a hinge turns, in degrees, or how far
    /// something slides, counted from now.
    pub fn dress_tie(&mut self, a: Berry, b: Berry, how: Tie, breaks: f32, look: Option<([u8; 4], f32)>, limit: Option<[f32; 2]>) {
        let kind = |k: &Knot| std::mem::discriminant(&k.how) == std::mem::discriminant(&how);
        if let Some(knot) = self.physics.ties.knots.iter_mut().find(|k| kind(k) && (k.ends == [a, b] || k.ends == [b, a])) {
            (knot.breaks, knot.look, knot.limit) = (breaks, look, limit);
        }
    }

    /// With how many others is it tied?
    pub fn count_ties(&self, berry: Berry) -> usize {
        self.physics.ties.knots.iter().filter(|k| k.ends.contains(&berry)).count()
    }

    /// Everything that is tied and can be seen: who, how, how long it is, its colour and its thickness.
    pub fn seen_ties(&self) -> impl Iterator<Item = ([Berry; 2], Tie, f32, [u8; 4], f32)> {
        self.physics.ties.knots.iter().filter_map(|k| k.look.map(|(color, thick)| (k.ends, k.how, k.long, color, thick)))
    }

    /// Takes away everything that this berry is tied with.
    pub fn untie(&mut self, berry: Berry) {
        self.physics.ties.knots.retain(|k| !k.ends.contains(&berry));
    }

    /// Everything that is tied together.
    pub fn ties(&self) -> impl Iterator<Item = ([Berry; 2], Tie)> {
        self.physics.ties.knots.iter().map(|k| (k.ends, k.how))
    }

    /// Takes over the knots and the children of other berries that are in the same rows here. `kind` says what each
    /// kind is called here.
    pub fn take_ties(&mut self, old: &Berries, kind: impl Fn(KindId) -> Option<KindId>) {
        for knot in &old.physics.ties.knots {
            let new = |berry: Berry| self.name(kind(berry.kind)?, old.row(berry)?);
            if let [Some(a), Some(b)] = knot.ends.map(new) {
                self.physics.ties.knots.push(Knot { ends: [a, b], ..*knot });
            }
        }
        self.take_sticks(old, kind);
    }

    /// Where a berry is in its table right now. None once it has been removed.
    pub fn row(&self, berry: Berry) -> Option<usize> {
        let slot = self.table(berry.kind).slots.get(berry.slot as usize)?;
        (slot.life == berry.life).then_some(slot.row as usize)
    }

    /// Removes a berry at the end of the frame. False if it was already gone.
    pub fn remove(&mut self, berry: Berry) -> bool {
        match self.row(berry) {
            Some(row) => self.table_mut(berry.kind).remove(row),
            None => false,
        }
    }

    /// Fills `found` with (row of `a`, row of `b`) for every pair that touches.
    /// Ask with the same kind twice to find berries of one kind touching each other.
    pub fn touching(&mut self, a: KindId, b: KindId, found: &mut Vec<(usize, usize)>) {
        found.clear();
        // Both are asked, so both know it.
        if self.tables[a.0 as usize].needs_form() | self.tables[b.0 as usize].needs_form() {
            return self.touching_forms(a, b, found);
        }
        let (one, two) = (&self.tables[a.0 as usize], &self.tables[b.0 as usize]);
        let boxes = one.kind.half.is_some() || two.kind.half.is_some();
        let reach = if boxes {
            // A circle around both. What is not that near is found out afterwards.
            let half = |k: &Kind| k.half.unwrap_or(Vec2::splat(k.reach));
            (half(&one.kind) + half(&two.kind)).length()
        } else {
            one.kind.reach + two.kind.reach
        };
        if a == b {
            self.grid.within(one.spots(), reach, found);
        } else {
            self.grid.between(one.spots(), two.spots(), reach, found);
        }
        if boxes {
            let (first, second) = (one.kind.shape(), two.kind.shape());
            let place = |t: &Table, row: usize| Vec2::new(t.columns[X][row], t.columns[Y][row]);
            found.retain(|&(i, j)| first.touches(second, place(two, j) - place(one, i)));
        }
    }

    /// The same for berries that are turned or have free shapes.
    fn touching_forms(&mut self, a: KindId, b: KindId, found: &mut Vec<(usize, usize)>) {
        let (one, two) = (&self.tables[a.0 as usize], &self.tables[b.0 as usize]);
        let form = |t: &Table| match &t.form {
            Some(info) => (info.form.clone(), info.turns),
            None => (Form::new(t.kind.shape(), &[], 0.0), false),
        };
        let ((first, turns), (second, turns_too)) = (form(one), form(two));
        let reach = first.reach * one.most_stretch() + second.reach * two.most_stretch();
        if a == b {
            self.grid.within(one.spots(), reach, found);
        } else {
            self.grid.between(one.spots(), two.spots(), reach, found);
        }
        found.retain(|&(i, j)| {
            let own = (one.own_form(i), two.own_form(j));
            let (first, second) = (own.0.as_ref().unwrap_or(&first), own.1.as_ref().unwrap_or(&second));
            first.touches(one.pose(i, turns), second, two.pose(j, turns_too))
        });
    }

    /// Lets things fall, push each other and stop at walls, for `dt` seconds. `pull` is how much
    /// faster falling things become each second.
    pub fn physics(&mut self, bodies: &[Body], pull: f32, dt: f32) {
        let mut physics = std::mem::take(&mut self.physics);
        physics.step(self, bodies, pull, dt);
        self.physics = physics;
    }

    /// Takes out removed berries. The engine does this after every `update`.
    pub fn tidy(&mut self) {
        for table in &mut self.tables {
            table.tidy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> (Berries, KindId) {
        let mut berries = Berries::default();
        let kind = berries.add_kind(Kind {
            texture: TextureId(0),
            blend: Blend::Soft,
            layer: 2.0,
            look: Look::new(Vec2::ONE),
            reach: 1.0,
            half: None,
            fields: vec![7.0, 0.0],
            visible: true,
            fixed: false,
        });
        (berries, kind)
    }

    #[test]
    fn a_layer_moves_slower_and_fills_the_window() {
        let far = Far { parallax: Vec2::new(0.25, 1.0), endless: Vec2::ZERO };
        assert_eq!(far.drift(Vec2::new(100.0, 40.0)), Vec2::new(75.0, 0.0));
        // One hill of 300, every 400. Wherever the camera is, every place it should cover is covered.
        let far = Far { parallax: Vec2::splat(0.5), endless: Vec2::new(400.0, 0.0) };
        for middle in [-12345.0, -200.0, 0.0, 99.0, 1e5] {
            let shown = [Vec2::new(middle - 480.0, -320.0), Vec2::new(middle + 480.0, 320.0)];
            let all = far.copies(Vec2::new(middle, 0.0), [Vec2::splat(-150.0), Vec2::splat(150.0)], shown);
            assert!((3..=4).contains(&all.len()), "{all:?}");
            let covered = |x: f32| ((x - middle * 0.5 + 200.0).rem_euclid(400.0) - 200.0).abs() < 149.0;
            for x in (0..960).map(|i| shown[0].x + i as f32).filter(|x| covered(*x)) {
                assert!(all.iter().any(|a| (a.x - x).abs() <= 150.0), "nothing at {x} from {middle}: {all:?}");
            }
        }
        // Tiny steps in a big window do not make the game stand still. Nonsense is no harm.
        let tiny = Far { parallax: Vec2::ONE, endless: Vec2::splat(1.0) };
        let big = [Vec2::splat(-5000.0), Vec2::splat(5000.0)];
        assert!((3000..=4096).contains(&tiny.copies(Vec2::ZERO, [Vec2::ZERO; 2], big).len()));
        assert!(tiny.copies(Vec2::ZERO, [Vec2::INFINITY, Vec2::NEG_INFINITY], big).is_empty());
        assert!(tiny.copies(Vec2::NAN, [Vec2::ZERO; 2], big).is_empty());
    }

    #[test]
    fn new_berries_start_as_their_kind_says() {
        let (mut w, k) = world();
        w.add(k, 3.0, 4.0);
        let first: Vec<f32> = (0..OWN + 2).map(|c| w.table(k).column(c)[0]).collect();
        assert_eq!(first, [3.0, 4.0, 2.0, 0.0, 7.0, 0.0]);
    }

    #[test]
    fn boxes_touch_exactly_at_their_sides() {
        let mut w = Berries::default();
        let kind = |half: Option<Vec2>, reach| Kind { half, reach, ..world().0.tables.remove(0).kind };
        let (wide, ball) = (w.add_kind(kind(Some(Vec2::new(50.0, 5.0)), 0.0)), w.add_kind(kind(None, 10.0)));
        w.add(wide, 0.0, 0.0);
        w.add(wide, 99.0, 9.0);
        w.add(wide, 0.0, 11.0);
        // Above it, too high, at the corner, and just past the corner.
        for (x, y) in [(40.0, 14.0), (0.0, -16.0), (-56.0, -12.0), (-58.0, -13.0)] {
            w.add(ball, x, y);
        }
        let mut found = Vec::new();
        w.touching(wide, wide, &mut found);
        found.sort();
        assert_eq!(found, [(0, 1), (1, 2)]);
        w.touching(wide, ball, &mut found);
        found.sort();
        assert_eq!(found, [(0, 0), (0, 2), (1, 0), (2, 0)]);
    }

    #[test]
    fn bigger_and_slanted_berries_touch_farther_away() {
        let (mut w, small) = world();
        let kind = Kind { fields: vec![1.0, 1.0, 1.0, 0.0], reach: 10.0, ..w.tables[0].kind.clone() };
        let big = w.add_kind(kind);
        w.table_mut(big).stretches = Some(Stretches { first: OWN, more: 0.0 });
        w.add(big, 0.0, 0.0);
        w.add(small, 0.0, 25.0);
        w.add(small, 25.0, 0.0);
        let mut count = |all: [f32; 4]| {
            for (i, v) in all.into_iter().enumerate() {
                w.table_mut(big).column_mut(OWN + i)[0] = v;
            }
            w.table_mut(big).show_stretches();
            let look = w.table(big).looks()[0];
            let mut found = Vec::new();
            w.touching(big, small, &mut found);
            found.sort();
            (found, look.size)
        };
        assert_eq!(count([1.0, 1.0, 1.0, 0.0]), (vec![], Vec2::ONE));
        assert_eq!(count([2.5, 1.0, 1.0, 0.0]), (vec![(0, 0), (0, 1)], Vec2::splat(2.5)));
        assert_eq!(count([1.0, 1.0, -2.5, 0.0]), (vec![(0, 0)], Vec2::new(1.0, -2.5)));
        // Pushed over, its top is far to the right and no longer above its middle.
        assert_eq!(count([2.5, 1.0, 1.0, 70.0]).0, vec![(0, 1)]);
    }

    #[test]
    fn clear_empties_a_table_at_once() {
        let (mut w, k) = world();
        let old = w.add(k, 1.0, 1.0);
        w.add(k, 2.0, 2.0);
        w.table_mut(k).clear();
        assert!(w.table(k).is_empty());
        let new = w.add(k, 3.0, 3.0);
        assert_eq!((w.row(old), w.row(new)), (None, Some(0)));
    }

    #[test]
    fn names_survive_other_berries_leaving() {
        let (mut w, k) = world();
        let names: Vec<Berry> = (0..5).map(|i| w.add(k, i as f32, 0.0)).collect();
        for (i, v) in w.table_mut(k).column_mut(OWN + 1).iter_mut().enumerate() {
            *v = i as f32;
        }
        assert!(w.remove(names[0]) && w.remove(names[4]) && w.remove(names[2]));
        assert!(!w.remove(names[2]), "removed twice");
        assert_eq!(w.table(k).len(), 5, "rows must not move during a frame");
        w.tidy();
        assert_eq!(w.table(k).len(), 2);
        for i in [1, 3] {
            let row = w.row(names[i]).unwrap();
            assert_eq!(w.table(k).column(X)[row], i as f32);
            assert_eq!(w.table(k).column(OWN + 1)[row], i as f32);
        }
        // New berries reuse the space but never the old names.
        for _ in 0..3 {
            w.add(k, 9.0, 9.0);
        }
        for i in [0, 2, 4] {
            assert_eq!(w.row(names[i]), None);
            assert!(!w.remove(names[i]));
        }
    }

    #[test]
    fn random_adding_and_removing_never_mixes_berries_up() {
        let (mut w, k) = world();
        let mut alive: Vec<(Berry, f32)> = Vec::new();
        let mut random = 12345u32;
        for step in 0..20_000 {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            if random % 5 < 3 || alive.is_empty() {
                let tag = step as f32;
                let berry = w.add(k, tag, 0.0);
                let row = w.row(berry).unwrap();
                w.table_mut(k).column_mut(OWN + 1)[row] = tag;
                alive.push((berry, tag));
            } else {
                let (berry, _) = alive.swap_remove(random as usize / 8 % alive.len());
                assert!(w.remove(berry));
                assert_eq!(w.row(berry), None);
            }
            if step % 7 == 0 {
                w.tidy();
                assert_eq!(w.table(k).len(), alive.len());
            }
        }
        w.tidy();
        for &(berry, tag) in &alive {
            let row = w.row(berry).unwrap();
            assert_eq!((w.table(k).column(X)[row], w.table(k).column(OWN + 1)[row]), (tag, tag));
        }
    }
}
