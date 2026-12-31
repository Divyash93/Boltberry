//! Connects compiled scripts with the engine's berries.

use crate::actors::{self, Cast, Puppet};
use crate::chase::{self, Chase};
use crate::areas::Areas;
use crate::bindings::Bindings;
use crate::costs::{Costs, Part};
use crate::{glide, keys, menu};
use crate::knots::{Eyes, Knots};
use crate::touch::Touched;
use crate::why::{Cause, Watch};
#[path = "lens.rs"]
pub mod lens;
#[path = "widgets.rs"]
pub mod widgets;

#[path = "talk.rs"]
mod talk;

pub use widgets::Typed;
use boltberry::{
    ANGLE, Align, Berries, Blend, Body, Far, Font, Frames, Heir, Kind, KindId, Letters, Look, Moves, OWN, Shape, Stand, Stretch, Stretches, TextureId, Vec2, View, Writing,
    X, Y, Z, cores,
};
use boltberry_script::{Body as Acts, Ctx, Follow, Go, Happens, KindInfo, KEYS, Made, Parts, Picture, Program, Tool, number_of, words_of};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use web_time::Instant;

/// The most berries that may appear at once, so a mistake does not eat all memory.
const MOST_MADE: usize = 2_000_000;

/// The most parts of an endless world that may be made at once.
const MOST_AREAS: usize = 4096;

/// A clone is good for going back to this moment, together with [`Berries::copy`].
#[derive(Clone)]
pub struct World {
    program: Rc<Program>,
    pub ctx: Box<Ctx>,
    /// What takes how long, while somebody wants to know.
    pub costs: RefCell<Option<Costs>>,
    /// Where the volumes of music and sounds stand, if the script uses them.
    volumes: [Option<usize>; 2],
    kinds: Vec<KindId>,
    /// For every kind that is a text: the table with its letters.
    letters: Vec<Option<KindId>>,
    /// For every kind that is drawn out of simple shapes: the table with them.
    shapes: Vec<Option<KindId>>,
    /// What was written on the keyboard in this frame.
    pub typed: Vec<Typed>,
    /// Keys that the game does not see until they are let go.
    muted: [bool; KEYS.len()],
    /// None if the game has no dialogs.
    talk: Option<talk::Talk>,
    /// Seconds since the texts were written last.
    since: f32,
    moving: Vec<Option<Moving>>,
    /// Everything that is solid or has physics.
    bodies: Vec<Body>,
    chases: Vec<Chase>,
    eyes: Option<Box<Eyes>>,
    knots: Knots,
    /// What children want to know about their parents.
    heirs: Vec<Heir>,
    /// For these kinds, the column that is 1 as long as they have a parent.
    has_parent: Vec<(KindId, usize)>,
    /// Those that turn around another point than their middle.
    pivots: Vec<KindId>,
    casts: Vec<Cast>,
    places: Places,
    bindings: Bindings,
    started: bool,
    /// Counted from 0.
    level: usize,
    /// Begin with this level, whatever the script says.
    first_level: Option<usize>,
    /// What the camera looks at, and how much closer than normal it is.
    eye: Vec2,
    zoom: f32,
    /// How many degrees the camera is turned.
    turn: f32,
    chased: Chased,
    /// True when the camera should jump to its berry and not glide there.
    jump: bool,
    /// The same for all cameras that berries have.
    jump_all: bool,
    glasses: Vec<lens::Glass>,
    /// How much of the world the window shows with a normal zoom.
    window: Vec2,
    /// Kind, row and width of every text that was written last.
    /// They stand here in the order of kind and row.
    pub text_widths: Vec<(usize, usize, f32)>,
    pairs: Vec<(usize, usize)>,
    me: Vec<*mut f32>,
    other: Vec<*mut f32>,
    /// For blocks that run on many cores.
    parts: Parts,
    /// Something went wrong while playing. In words for the person who wrote the script.
    pub problem: Option<String>,
    areas: Areas,
    /// Where the mouse is on the screen.
    mouse: Vec2,
    /// The same, if it moved just now.
    mouse_at: Option<Vec2>,
    last_mouse: Vec2,
    /// Somebody wants to know why something happens.
    watch: Option<Box<Watch>>,
}

/// From so much work on, a block runs on all cores. Less is done before the others are awake.
const WORTH_IT: usize = 200_000;
const MOST_PARTS: usize = 48;

/// What a camera remembers of the berries that it follows.
#[derive(Clone, Copy)]
struct Chased {
    last: Vec2,
    /// How far it looks ahead now.
    lead: Vec2,
    /// How much smaller everything is so that all of them fit.
    fit: f32,
}

/// Where the shared values and columns are that the game itself fills in, if the scripts use them.
#[derive(Clone)]
struct Places {
    mouse: [Option<usize>; 2],
    /// The same, but seen from the middle of the screen.
    screen: [Option<usize>; 2],
    wheel: Option<usize>,
    camera: [Option<usize>; 4],
    paused: Option<usize>,
    phone: Option<usize>,
    area: [Option<usize>; 2],
    level: Option<usize>,
    /// For every kind: the column that is 1 for berries that stay when a level ends.
    stays: Vec<Option<usize>>,
    /// For every kind: the column with half the width of its text.
    wide: Vec<Option<usize>>,
}

impl Places {
    fn new(program: &Program) -> Self {
        let columns = |name: &str| {
            let one = |k: &KindInfo| k.columns.iter().position(|c| c.0 == name);
            program.kinds.iter().map(one).collect()
        };
        Self {
            mouse: ["mouse x", "mouse y"].map(|n| program.find(n)),
            screen: ["screen x", "screen y"].map(|n| program.find(n)),
            wheel: program.find("mouse wheel"),
            camera: ["camera x", "camera y", "camera zoom", "camera angle"].map(|n| program.find(n)),
            paused: program.find("paused now"),
            phone: program.find("phone now"),
            area: ["area x", "area y"].map(|n| program.find(n)),
            level: program.find("level number"),
            stays: columns("stays always"),
            wide: columns("text wide"),
        }
    }
}

/// Half the width and height of one berry, before it is turned.
pub fn half_of(info: &KindInfo, table: &boltberry::Table, row: usize) -> Vec2 {
    let half = Vec2::from(info.size).abs() * 0.5;
    table.stretch(row).map_or(half, |s| half * s.scale.abs())
}

/// The colour of one berry. Its kind says it, if it has no values for that.
pub fn color_of(info: &KindInfo, table: &boltberry::Table, row: usize) -> [u8; 4] {
    let Some(first) = info.tint() else { return info.color };
    let part = |i: usize| table.column(first + i)[row];
    [part(1) as u8, part(2) as u8, part(3) as u8, (info.color[3] as f32 * part(0).clamp(0.0, 1.0)).round() as u8]
}

/// With what a berry touches.
pub fn shape_of(k: &KindInfo) -> Shape {
    match k.half {
        None => Shape::Round(k.reach),
        Some(half) if k.capsule => Shape::Capsule(half.into()),
        Some(half) => Shape::Box(half.into()),
    }
}

/// The corners of a free shape.
pub fn parts_of(k: &KindInfo) -> Vec<Vec<Vec2>> {
    k.corners.iter().map(|part| part.iter().map(|c| Vec2::from(*c)).collect()).collect()
}

fn heirs(program: &Program, kinds: &[KindId]) -> Vec<Heir> {
    let mut all = Vec::new();
    for (child, info) in kinds.iter().zip(&program.kinds) {
        for (to, name) in info.heirs.iter().filter_map(|(to, name)| Some((*to, name.as_ref()?))) {
            let from = |k: &KindInfo| k.columns.iter().position(|c| c.0 == *name);
            all.extend(kinds.iter().zip(&program.kinds).filter_map(|(parent, k)| Some(Heir { child: *child, to, parent: *parent, from: from(k)? })));
        }
    }
    all
}

fn has_parent(program: &Program, kinds: &[KindId]) -> Vec<(KindId, usize)> {
    let one = |(kind, info): (&KindId, &KindInfo)| Some((*kind, info.heirs.iter().find(|h| h.1.is_none())?.0));
    kinds.iter().zip(&program.kinds).filter_map(one).collect()
}

/// Writes down for every child what it wants to know about its parent.
fn tell_children(berries: &mut Berries, heirs: &[Heir], has_parent: &[(KindId, usize)]) {
    berries.tell_heirs(heirs);
    for (kind, column) in has_parent {
        let rows: Vec<usize> = berries.sticks().filter(|s| s[0].kind() == *kind).filter_map(|s| berries.row(s[0])).collect();
        let column = berries.table_mut(*kind).column_mut(*column);
        column.fill(0.0);
        rows.into_iter().for_each(|row| column[row] = 1.0);
    }
}

fn find_bodies(program: &Program, kinds: &[KindId]) -> Vec<Body> {
    let one = |(i, (k, id)): (usize, (&KindInfo, &KindId))| {
        let column = |name: &str| k.columns.iter().position(|c| c.0 == name).expect("always there");
        let moves = match k.body {
            Acts::None => return None,
            Acts::Solid => Moves::Solid,
            Acts::Platform => Moves::Platform,
            Acts::Physics => Moves::Free {
                speed: [column("vx"), column("vy")],
                ground: column("ground"),
                weight: k.weight,
                falls: k.gravity,
            },
        };
        // Balls roll on, boxes stop. Balls that really turn need something to hold on to.
        let friction = k.friction.unwrap_or(if k.half.is_some() || k.turns { 0.5 } else { 0.05 });
        let physics = k.body == Acts::Physics;
        let runs = |b: &boltberry_script::Block| b.kind == Some(i) && b.happens == Happens::Frame && b.changes_me.contains(&column("vx"));
        Some(Body {
            parts: parts_of(k),
            turns: (physics && k.turns).then(|| column("spin")),
            motor: k.motor.filter(|_| physics && k.turns).map(|_| [column("motor"), column("power")]),
            walks: physics && (k.chase.is_some() || program.blocks.iter().any(runs)),
            ignores: k.ignores.iter().map(|i| kinds[*i]).collect(),
            on: k.columns.iter().position(|c| c.0 == boltberry_script::SOLID),
            bounce: k.bounce,
            friction,
            ..Body::new(*id, shape_of(k), moves)
        })
    };
    program.kinds.iter().zip(kinds).enumerate().filter_map(one).collect()
}

/// The pictures that berries can have.
#[derive(Clone, Default)]
pub struct Pictures {
    pub ball: TextureId,
    pub square: TextureId,
    pub letters: TextureId,
    /// All round shapes are cut out of it.
    pub disc: TextureId,
    /// One for each of [`Program::pictures`].
    pub files: Vec<Sheet>,
    /// One for each of [`Program::bones`].
    pub puppets: Vec<Puppet>,
    /// One for each of [`Program::videos`].
    pub videos: Vec<TextureId>,
    /// One for each berry kind with a camera.
    pub cameras: Vec<TextureId>,
    /// The relief of every kind, if it has one.
    pub reliefs: Vec<Option<TextureId>>,
}

/// A picture file on the graphics card, with the parts for its frames.
#[derive(Clone)]
pub struct Sheet {
    pub texture: TextureId,
    pub frames: Arc<Frames>,
}

/// Where an animated kind has its values.
#[derive(Clone)]
struct Moving {
    /// Columns of frame, row and animate. Berries without frames can still have a flip.
    frame: Option<[usize; 3]>,
    flip: Option<usize>,
    /// Frames in one line.
    across: usize,
    parts: Vec<[u16; 4]>,
    /// True if a script changes one of these values.
    by_script: bool,
    /// What [`boltberry::Table::changes`] said when all of them were seen standing still.
    still: std::cell::Cell<Option<u64>>,
}

fn find_moving(program: &Program, p: &Pictures) -> Vec<Option<Moving>> {
    let one = |(i, k): (usize, &KindInfo)| {
        let column = |name: &str| k.columns.iter().position(|c| c.0 == name);
        let flip = column("flip");
        if k.text.is_some() || matches!(k.picture, Picture::Bones(_)) || (k.frames.is_none() && flip.is_none()) {
            return None;
        }
        let parts = match k.picture {
            Picture::File(i) => p.files[i].frames.parts.clone(),
            _ => vec![[0, 0, u16::MAX, u16::MAX]],
        };
        let frame = k.frames.map(|_| ["frame", "row", "animate"].map(|n| column(n).expect("always there")));
        let mine: Vec<usize> = frame.into_iter().flatten().chain(flip).collect();
        let by_script = !k.clips.is_empty() || !k.tracks.is_empty() || program.blocks.iter().any(|b| {
            let changes = |kind: Option<usize>, columns: &[usize]| kind == Some(i) && columns.iter().any(|c| mine.contains(c));
            let other = if let Happens::Touch(other) = b.happens { Some(other) } else { None };
            changes(b.kind, &b.changes_me) || changes(other, &b.changes_other)
        });
        let across = k.frames.map_or(1, |f| f[0] as usize);
        Some(Moving { frame, flip, across, parts, by_script, still: Default::default() })
    };
    program.kinds.iter().enumerate().map(one).collect()
}

/// Moves a camera after what is between these corners.
fn go_after(how: &Follow, window: Vec2, eye: &mut Vec2, chased: &mut Chased, [low, high]: [Vec2; 2], jump: bool, dt: f32) {
    let part = |speed: f32| if jump { 1.0 } else { 1.0 - (-speed * dt).exp() };
    if let Some(edge) = how.fit {
        let most = window / (high - low + edge * 2.0).max(Vec2::ONE);
        let fit = most.min_element().clamp(0.02, 1.0);
        chased.fit += (fit - chased.fit) * part(how.speed * 0.5);
    }
    let middle = (low + high) * 0.5;
    if how.ahead != 0.0 {
        let way = middle - chased.last;
        // Whoever is suddenly somewhere else did not run there.
        if jump || way.abs().cmpgt(window * 0.25).any() {
            chased.lead = Vec2::ZERO;
        } else if dt > 0.0 {
            let lead = (way / dt * how.ahead).clamp(window * -0.35, window * 0.35);
            chased.lead += (lead - chased.lead) * part(3.0);
        }
        chased.last = middle;
    }
    let mut goal = middle + chased.lead + Vec2::from(how.offset);
    if let Some(size) = how.screens.map(Vec2::from) {
        goal = (goal / size).round() * size;
    }
    let mut away = goal - *eye;
    if !jump {
        let room = Vec2::from(how.room) * 0.5;
        away -= away.clamp(-room, room);
    }
    *eye += away * part(how.speed);
}

/// Tells the engine about every berry in the script.
fn add_kinds(program: &Program, berries: &mut Berries, p: &Pictures) -> Vec<KindId> {
    let add = |k: &KindInfo| {
        // Physics leaves things exactly side by side. That still has to count as a touch.
        let more = if k.body == Acts::None { 0.0 } else { 0.5 };
        let id = berries.add_kind(Kind {
            texture: match k.picture {
                Picture::Ball => p.ball,
                Picture::Square => p.square,
                Picture::File(i) => p.files[i].texture,
                Picture::Bones(_) => p.square,
                Picture::Video(i) => p.videos[i],
                // The editor has worlds without a window.
                Picture::Camera(i) => p.cameras.get(i).copied().unwrap_or(p.square),
            },
            blend: Blend::Soft,
            layer: k.layer,
            look: Look {
                color: k.color,
                uv: match k.picture {
                    Picture::File(i) => p.files[i].frames.parts[0],
                    _ => [0, 0, u16::MAX, u16::MAX],
                },
                size: k.size.into(),
                shear: 0.0,
            },
            reach: match k.half {
                None => k.reach + more,
                // Anything over 0 makes the box a capsule.
                Some(_) => k.capsule as u8 as f32,
            },
            fields: k.columns[Z + 2..].iter().map(|c| c.1).collect(),
            half: k.half.map(|h| Vec2::from(h) + more),
            visible: k.text.is_none() && !k.drawn,
            fixed: k.fixed,
        });
        berries.table_mut(id).far = far_of(k);
        berries.table_mut(id).stands = k.foot().map(Stand::Below);
        berries.table_mut(id).pivot = k.pivot();
        berries.table_mut(id).stretches = k.stretch().map(|first| Stretches { first, more });
        // A ball is the same however it is turned.
        if !k.corners.is_empty() || (k.stands_turned() && (k.half.is_some() || k.stretch().is_some())) {
            berries.table_mut(id).set_form(&parts_of(k), k.stands_turned(), more);
        }
        id
    };
    program.kinds.iter().map(add).collect()
}

/// How it goes along with the camera, if it is a layer of the background.
fn far_of(k: &KindInfo) -> Option<Far> {
    let far = Far { parallax: k.parallax.into(), endless: k.steps().into() };
    (far != Far { parallax: Vec2::ONE, endless: Vec2::ZERO }).then_some(far)
}

/// Columns of letters, if their text stands or has a shader: where the feet of the berry are, and
/// then the own values of the shader.
const LETTER_FOOT: usize = OWN;
pub const LETTER_VALUES: usize = OWN + 1;

/// Is this a text whose letters have a shader?
pub fn shaded_text(k: &KindInfo) -> bool {
    k.text.is_some() && k.shader.is_some()
}

/// Adds a table for the letters of every text.
fn add_letters(program: &Program, berries: &mut Berries, p: &Pictures) -> Vec<Option<KindId>> {
    let add = |k: &KindInfo| {
        (k.text.is_some() || k.label || matches!(k.tool, Some(Tool::Field | Tool::Options))).then(|| {
            let id = berries.add_kind(Kind {
                texture: p.letters,
                blend: Blend::Soft,
                layer: k.layer,
                look: Look::new(Vec2::ONE),
                reach: 0.0,
                fields: if k.stands.is_some() || shaded_text(k) { vec![0.0; 5] } else { Vec::new() },
                half: None,
                visible: true,
                fixed: k.fixed,
            });
            berries.table_mut(id).far = far_of(k);
            // All letters stand where their berry stands.
            berries.table_mut(id).stands = k.stands.map(|_| Stand::Column(LETTER_FOOT));
            id
        })
    };
    program.kinds.iter().map(add).collect()
}

impl World {
    pub fn new(program: impl Into<Rc<Program>>, berries: &mut Berries, pictures: &Pictures, random: u32) -> Self {
        let program = program.into();
        let kinds = add_kinds(&program, berries, pictures);
        let mut ctx = Ctx::new(&program, random);
        // For finding out if the mouse is over a berry.
        for k in &program.kinds {
            for (name, size) in ["wide", "high"].iter().zip(k.size) {
                if let Some(i) = program.find(&format!("{name} {}", k.name)) {
                    ctx.host.shared[i] = size.abs() * 0.5;
                }
            }
        }
        let bindings = Bindings::new(&program);
        bindings.write_names(&mut ctx);
        Self {
            bindings,
            shapes: widgets::add_shapes(&program, berries, pictures),
            letters: add_letters(&program, berries, pictures),
            typed: Vec::new(),
            muted: [false; KEYS.len()],
            talk: talk::Talk::new(&program),
            since: 0.0,
            mouse: Vec2::ZERO,
            moving: find_moving(&program, pictures),
            bodies: find_bodies(&program, &kinds),
            chases: chase::find(&program, &kinds),
            eyes: Eyes::new(&program, &kinds),
            knots: Knots::default(),
            heirs: heirs(&program, &kinds),
            has_parent: has_parent(&program, &kinds),
            pivots: kinds.iter().zip(&program.kinds).filter(|k| k.1.pivot().is_some()).map(|k| *k.0).collect(),
            casts: actors::find(&program, &kinds, &pictures.puppets),
            places: Places::new(&program),
            level: 0,
            first_level: None,
            eye: Vec2::ZERO,
            zoom: 1.0,
            turn: 0.0,
            chased: Chased { last: Vec2::ZERO, lead: Vec2::ZERO, fit: 1.0 },
            jump: true,
            jump_all: true,
            glasses: Vec::new(),
            window: program.game.size.into(),
            kinds,
            ctx,
            costs: RefCell::default(),
            volumes: ["volume music", "volume sound"].map(|name| program.find(name)),
            program,
            started: false,
            areas: Areas::new(random),
            parts: Parts::default(),
            mouse_at: None,
            last_mouse: Vec2::NAN,
            watch: None,
            text_widths: Vec::new(),
            pairs: Vec::new(),
            me: Vec::new(),
            other: Vec::new(),
            problem: None,
        }
    }

    /// Makes the engine's tables again for a clone of this world, without any berries.
    pub fn add_tables(&self, berries: &mut Berries, pictures: &Pictures) {
        add_kinds(&self.program, berries, pictures);
        widgets::add_shapes(&self.program, berries, pictures);
        add_letters(&self.program, berries, pictures);
    }

    /// How many tables of the engine belong to this world.
    pub fn tables(&self) -> usize {
        self.kinds.len() + self.shapes.iter().chain(&self.letters).flatten().count()
    }

    /// About how many bytes a clone needs.
    pub fn weight(&self) -> usize {
        self.casts.iter().map(Cast::weight).sum::<usize>() + self.chases.iter().map(Chase::weight).sum::<usize>() + self.ctx.host.lists.iter().map(|l| l.capacity() * 4).sum::<usize>() + 4096
    }

    /// Writes down from now on what happens, or stops with that. Gives back what was written.
    pub fn watch(&mut self, watch: Option<Watch>) -> Option<Watch> {
        self.ctx.host.tells = watch.is_some();
        std::mem::replace(&mut self.watch, watch.map(Box::new)).map(|w| *w)
    }

    /// The next step is this frame.
    pub fn next_watched(&mut self, frame: u64) {
        if let Some(watch) = &mut self.watch {
            watch.frame = frame;
        }
    }

    /// Whatever is different now was done by this.
    fn saw(&mut self, berries: &Berries, cause: Cause) {
        if let Some(watch) = &mut self.watch {
            watch.look(berries, cause);
        }
    }

    /// False before the first frame.
    pub fn started(&self) -> bool {
        self.started
    }

    /// The engine's table for every kind in the program.
    pub fn kinds(&self) -> &[KindId] {
        &self.kinds
    }

    /// For every kind that is a text: the engine's table with its letters.
    pub fn letters(&self) -> &[Option<KindId>] {
        &self.letters
    }

    pub fn program(&self) -> &Rc<Program> {
        &self.program
    }

    /// Shows a kind, or without one the background, in another colour. The script stays as it is.
    /// The editor uses this while a colour is being chosen, because it needs no compiling.
    pub fn paint(&mut self, berries: &mut Berries, kind: Option<&str>, color: [u8; 4]) {
        let Some(program) = Rc::get_mut(&mut self.program) else { return };
        let Some(name) = kind else {
            program.game.background = color;
            return;
        };
        if let Some(i) = program.kinds.iter().position(|k| k.name == name) {
            program.kinds[i].color = color;
            berries.table_mut(self.kinds[i]).set_color(color);
        }
    }

    /// Swaps in a changed script while the game goes on. Berries and values stay as they are,
    /// but a first value that was changed in the script is used at once. If the game's own
    /// `start` was changed and `again` is set, the game starts again, or the change would never be seen.
    pub fn replace(&mut self, program: impl Into<Rc<Program>>, berries: &mut Berries, pictures: &Pictures, again: bool) {
        let program = program.into();
        if again && program.start != self.program.start {
            *berries = Berries::default();
            let mut new = Self::new(program, berries, pictures, self.ctx.host.random);
            new.use_saved(&self.saved());
            // Go on in the level that is being worked on.
            let name = self.program.levels.get(self.level);
            new.first_level = name.and_then(|n| new.program.levels.iter().position(|l| l == n));
            new.window = self.window;
            *self = new;
            return;
        }
        /// For every new value: the place of the old one to keep, if any.
        fn keep(old: &[(String, f32)], new: &[(String, f32)]) -> Vec<Option<usize>> {
            // The characters with bones are made again.
            new.iter().map(|n| old.iter().position(|o| o == n && o.0 != "bones id")).collect()
        }
        let mut new_berries = Berries::default();
        let mut new = Self::new(program, &mut new_berries, pictures, self.ctx.host.random);
        for (kind, info) in new.kinds.iter().zip(&new.program.kinds) {
            let Some(old) = self.program.kinds.iter().position(|k| k.name == info.name) else {
                continue;
            };
            let kept = keep(&self.program.kinds[old].columns, &info.columns);
            let from = berries.table(self.kinds[old]);
            let to = new_berries.table_mut(*kind);
            let mut values: Vec<f32> = info.columns.iter().map(|c| c.1).collect();
            for row in 0..from.len() {
                for (value, kept) in values.iter_mut().zip(&kept) {
                    if let Some(column) = kept {
                        *value = from.column(*column)[row];
                    }
                }
                for (value, (name, _)) in values.iter_mut().zip(&info.columns) {
                    // Animations can have other numbers now.
                    if name == "bones loop" || name == "bones once" {
                        let old = self.program.animations.get(*value as usize).filter(|_| *value >= 0.0);
                        let new = old.and_then(|o| new.program.animations.iter().position(|a| a.name == o.name && new.program.kinds[a.kind].name == info.name));
                        *value = new.map_or(-1.0, |i| i as f32);
                    }
                }
                to.add_values(&values);
            }
            to.put_middles(0..to.len());
        }
        let kept = keep(&self.program.shared, &new.program.shared);
        for (value, kept) in new.ctx.host.shared.iter_mut().zip(kept) {
            if let Some(i) = kept {
                *value = self.ctx.host.shared[i];
            }
        }
        for (i, list) in new.program.lists.iter().enumerate() {
            if let Some(old) = self.program.lists.iter().position(|o| o == list) {
                new.ctx.host.lists[i] = std::mem::take(&mut self.ctx.host.lists[old]);
            }
        }
        new_berries.take_ties(berries, |kind| {
            let old = self.kinds.iter().position(|k| *k == kind)?;
            let name = &self.program.kinds[old].name;
            new.program.kinds.iter().position(|k| k.name == *name).map(|i| new.kinds[i])
        });
        new.bindings.keep(&new.program, &self.bindings, &self.program);
        new.bindings.write_names(&mut new.ctx);
        new.keep_talking(self);
        new.ctx.time = self.ctx.time;
        new.started = self.started;
        new.areas = std::mem::take(&mut self.areas);
        (new.level, new.first_level) = (self.level, self.first_level);
        (new.eye, new.zoom, new.jump, new.window) = (self.eye, self.zoom, self.jump, self.window);
        (new.turn, new.chased) = (self.turn, self.chased);
        new.jump_all = self.jump_all;
        *berries = new_berries;
        *self = new;
    }

    /// Moves the game on by `dt` seconds.
    pub fn step(&mut self, berries: &mut Berries, dt: f32) {
        self.stay_mute();
        self.write_in_fields(berries, dt);
        self.since += dt;
        self.hear_answers(berries, dt);
        self.bindings.look(&mut self.ctx);
        self.play(berries, dt);
        if let Some(costs) = self.costs.get_mut() {
            costs.next_frame();
        }
        self.bindings.answer(&self.program, &mut self.ctx);
    }

    fn play(&mut self, berries: &mut Berries, dt: f32) {
        self.ctx.dt = dt;
        self.ctx.time += dt;
        if !self.started {
            self.begin(berries);
        }
        self.stay_in_corners(berries);
        self.saw(berries, Cause::Corner);
        let sideways = !self.slider_is_chosen(berries);
        let mouse = self.mouse_at.map(|m| [self.seen(m), m]);
        menu::step(&self.program, &self.kinds, berries, &self.ctx.host.keys, sideways, mouse, self.eye, |k| !self.is_talk_kind(k));
        self.use_widgets(berries, dt);
        for kind in (0..self.kinds.len()).filter(|k| self.program.kinds[*k].cut) {
            if let Some(place) = self.program.find(&format!("mouse in {}", self.program.kinds[kind].name)) {
                self.ctx.host.shared[place] = self.mouse_in_frame(berries, kind) as u8 as f32;
            }
        }
        self.saw(berries, Cause::Menu);
        self.mouse_at = None;
        if self.paused() {
            self.ctx.time -= dt;
            // Only the game itself goes on, and what is made for a pause, like a menu.
            let awake: Vec<bool> = self.program.kinds.iter().enumerate().map(|(i, k)| k.always && !self.is_talk_kind(i)).collect();
            self.run_all(berries, |kind, happens| happens == Happens::Frame && kind.is_none_or(|k| awake[k]));
            glide::step(&self.program, &self.kinds, berries, dt, true);
            keys::step(&self.program, &self.kinds, berries, dt, true);
            self.put_middles(berries);
            self.saw(berries, Cause::Glide(None));
            self.travel(berries);
            self.go_on_talking(berries);
            self.stay_in_corners(berries);
            self.saw(berries, Cause::Corner);
            self.take_children(berries);
            self.look(berries, dt);
            return self.look_through(berries, dt, true);
        }
        let talks: Vec<bool> = (0..self.kinds.len()).map(|k| self.is_talk_kind(k)).collect();
        self.run_all(berries, |kind, happens| happens == Happens::Frame && kind.is_none_or(|k| !talks[k]));
        glide::step_shared(&self.program, &mut self.ctx.host.shared, dt);
        glide::step(&self.program, &self.kinds, berries, dt, false);
        keys::step(&self.program, &self.kinds, berries, dt, false);
        self.put_middles(berries);
        self.saw(berries, Cause::Glide(None));
        let start = self.timer();
        for chase in &mut self.chases {
            chase.step(berries, dt);
        }
        self.took(Part::Chase, start);
        self.put_pivots(berries);
        self.saw(berries, Cause::Chase);
        if self.bodies.iter().any(|b| matches!(b.moves, Moves::Free { .. })) {
            // What is carried must be where it is now.
            self.take_children(berries);
            let start = self.timer();
            crate::zones::step(&self.program, &self.kinds, berries, dt);
            crate::swim::step(&self.program, &self.kinds, berries, self.ctx.time, dt);
            berries.physics(&self.bodies, self.program.game.gravity, dt);
            self.took(Part::Physics, start);
            self.put_pivots(berries);
            self.count_ties(berries);
        }
        self.saw(berries, Cause::Physics);
        self.take_children(berries);
        self.run_all(berries, |_, happens| matches!(happens, Happens::Touch(_)));
        self.travel(berries);
        self.go_on_talking(berries);
        self.stay_in_corners(berries);
        self.saw(berries, Cause::Corner);
        self.take_children(berries);
        let start = self.timer();
        self.animate(berries, dt);
        let views = self.views(self.window);
        self.pose(berries, dt, views, false);
        self.took(Part::Animation, start);
        self.saw(berries, Cause::Looks);
        self.look(berries, dt);
        self.look_through(berries, dt, true);
        self.come_near(berries);
    }

    /// How quickly the time of the game goes by. 1 is as usual.
    pub fn speed(&self) -> f32 {
        let speed = self.program.find("time speed").map_or(1.0, |place| self.ctx.host.shared[place]);
        if speed.is_finite() { speed.clamp(0.0, 4.0) } else { 1.0 }
    }

    /// For scripts that want to know if something is still tied.
    fn count_ties(&self, berries: &mut Berries) {
        for (info, id) in self.program.kinds.iter().zip(&self.kinds) {
            let Some(column) = info.columns.iter().position(|c| c.0 == boltberry_script::TIED) else { continue };
            for row in 0..berries.table(*id).len() {
                let count = berries.name(*id, row).map_or(0, |name| berries.count_ties(name));
                berries.table_mut(*id).column_mut(column)[row] = count as f32;
            }
        }
    }

    /// The boxes in which a berry of this kind is seen, and if they stand still on the screen.
    pub(super) fn frames_of(&self, berries: &Berries, kind: usize) -> Option<(bool, Vec<[Vec2; 2]>)> {
        let info = &self.program.kinds[kind];
        if !info.cut {
            return None;
        }
        let mut all = Vec::new();
        for frame in &info.inside {
            let (frame_info, table) = (&self.program.kinds[*frame], berries.table(self.kinds[*frame]));
            for row in (0..table.len()).filter(|row| !table.is_leaving(*row)) {
                all.push([Vec2::new(table.column(X)[row], table.column(Y)[row]), half_of(frame_info, table, row)]);
            }
        }
        Some((info.inside.first().is_some_and(|f| self.program.kinds[*f].fixed), all))
    }

    /// Is the mouse where a berry of this kind can be seen?
    pub(super) fn mouse_in_frame(&self, berries: &Berries, kind: usize) -> bool {
        self.frames_of(berries, kind).is_none_or(|(fixed, boxes)| {
            let mouse = if fixed { self.mouse } else { self.seen(self.mouse) };
            boxes.iter().any(|[middle, half]| (mouse - *middle).abs().cmple(*half).all())
        })
    }

    /// Tells the game what fingers do. The keys must be in the input too. Call it before [`World::step`].
    pub fn use_fingers(&mut self, berries: &mut Berries, touched: &Touched) {
        self.bindings.touches = touched.phone;
        if let Some(place) = self.places.phone {
            self.ctx.host.shared[place] = touched.phone as u8 as f32;
        }
        for (i, info) in self.program.kinds.iter().enumerate().filter(|k| k.1.press.is_some()) {
            let column = info.columns.iter().position(|c| c.0 == "held").expect("every button has it");
            let table = berries.table_mut(self.kinds[i]);
            let held = table.column_mut(column);
            held.fill(0.0);
            for (_, row) in touched.held.iter().filter(|h| h.0 == i) {
                if let Some(held) = held.get_mut(*row) {
                    *held = 1.0;
                }
            }
        }
    }

    /// The key that a button on the screen for this action stands for.
    pub fn key_of(&self, action: usize) -> usize {
        self.bindings.first(action)
    }

    /// How loud the script wants all music and all sounds.
    pub fn volumes(&self) -> [f32; 2] {
        self.volumes.map(|place| place.map_or(1.0, |i| self.ctx.host.shared[i]))
    }

    /// Did the script say `paused = 1`?
    pub fn paused(&self) -> bool {
        self.places.paused.is_some_and(|p| self.ctx.host.shared[p] != 0.0)
    }

    /// Makes the parts of an endless world that come near, and takes away what is far.
    fn come_near(&mut self, berries: &mut Berries) {
        let Some(size) = self.program.game.area.map(Vec2::from) else { return };
        let Some(block) = self.program.blocks.iter().position(|b| b.happens == Happens::Area) else { return };
        let Some((new, far)) = self.areas.step(&self.near_eyes(), size) else {
            return;
        };
        if new.len() > MOST_AREAS {
            self.problem = Some("Too many areas are near at once. Make them bigger, like: every area 800 600".into());
            return;
        }
        let tags: Vec<usize> =
            self.program.kinds.iter().map(|k| k.columns.iter().position(|c| c.0 == "area of").expect("always there")).collect();
        if far.any {
            let mut gone = Vec::new();
            // Children go when their parent goes.
            let stuck: HashSet<(KindId, usize)> = berries.sticks().filter_map(|s| Some((s[0].kind(), berries.row(s[0])?))).collect();
            for (kind, tag) in self.kinds.iter().zip(&tags) {
                let table = berries.table(*kind);
                for row in 0..table.len() {
                    let place = table.place(row);
                    // What walked over to the camera stays.
                    if !far.keeps(table.column(*tag)[row] as u32, place) && !stuck.contains(&(*kind, row)) {
                        gone.push((*kind, row));
                    }
                }
            }
            gone.into_iter().for_each(|(kind, row)| self.take_away(berries, kind, row, Cause::Far));
        }
        let random = self.ctx.host.random;
        for area in new {
            for (place, at) in self.places.area.iter().zip(area.middle.to_array()) {
                if let Some(place) = place {
                    self.ctx.host.shared[*place] = at;
                }
            }
            // A part of the world looks the same whenever somebody comes back to it.
            self.ctx.host.random = area.random;
            let before: Vec<usize> = self.kinds.iter().map(|k| berries.table(*k).len()).collect();
            self.run(berries, block, 0, 0);
            self.add_made(berries);
            for ((kind, tag), before) in self.kinds.iter().zip(&tags).zip(before) {
                let table = berries.table_mut(*kind);
                if table.len() > before {
                    table.column_mut(*tag)[before..].fill(area.number as f32);
                }
            }
        }
        self.ctx.host.random = random;
    }

    /// Berries with a pivot stand where that is, after something moved or turned them.
    fn put_middles(&self, berries: &mut Berries) {
        for kind in &self.pivots {
            let table = berries.table_mut(*kind);
            table.put_middles(0..table.len());
        }
    }

    /// The other way around, after the engine itself moved them.
    fn put_pivots(&self, berries: &mut Berries) {
        self.pivots.iter().for_each(|kind| berries.table_mut(*kind).put_pivots());
    }

    /// The same as [`World::put_middles`] for what this block changed.
    fn put_changed(&self, berries: &mut Berries, block: usize) {
        if self.pivots.is_empty() {
            return;
        }
        let block = &self.program.blocks[block];
        let other = if let Happens::Touch(other) = block.happens { Some(other) } else { None };
        for (kind, changed) in [(block.kind, &block.changes_me), (other, &block.changes_other)] {
            let Some(kind) = kind.filter(|_| !changed.is_empty()) else { continue };
            let table = berries.table_mut(self.kinds[kind]);
            table.put_middles(0..table.len());
        }
    }

    /// Everything that sticks to another berry moves with it, and goes when that one goes.
    fn take_children(&mut self, berries: &mut Berries) {
        if self.program.ties.is_empty() {
            return;
        }
        let start = self.timer();
        loop {
            let gone = berries.follow();
            if gone.is_empty() {
                break;
            }
            for child in gone {
                if let Some(row) = berries.row(child) {
                    self.take_away(berries, child.kind(), row, Cause::Parent);
                }
            }
        }
        tell_children(berries, &self.heirs, &self.has_parent);
        self.took(Part::Children, start);
        self.saw(berries, Cause::Parent);
    }

    /// The window can show more than the normal picture. What is fixed to a corner moves out to it.
    fn stay_in_corners(&mut self, berries: &mut Berries) {
        let more = (self.window - Vec2::from(self.program.game.size)) * 0.5;
        for (info, kind) in self.program.kinds.iter().zip(&self.kinds) {
            let Some(corner) = info.corner else { continue };
            let first = info.columns.iter().position(|c| c.0 == "corner x").expect("always there");
            // What sticks to another berry is taken along by that one.
            let stuck: Vec<usize> = berries.sticks().filter(|s| s[0].kind() == *kind).filter_map(|s| berries.row(s[0])).collect();
            let table = berries.table_mut(*kind);
            for (i, (side, more)) in corner.into_iter().zip(more.to_array()).enumerate() {
                let [places, moved] = table.columns_mut([info.place()[i], first + i]);
                for (row, (place, moved)) in places.iter_mut().zip(moved).enumerate() {
                    let wanted = side * more;
                    if *moved != wanted {
                        if !stuck.contains(&row) {
                            *place += wanted - *moved;
                        }
                        *moved = wanted;
                    }
                }
            }
            table.put_middles(0..table.len());
        }
    }

    /// Begin with this level, counted from 0, whatever the script says. Only before the first step.
    pub fn start_at(&mut self, level: usize) {
        self.first_level = Some(level);
    }

    /// Runs the game's `start`, and the first level.
    fn begin(&mut self, berries: &mut Berries) {
        self.started = true;
        (self.jump, self.jump_all) = (true, true);
        self.run_all(berries, |kind, happens| kind.is_none() && happens == Happens::Start);
        for (kind, stays) in self.kinds.iter().zip(&self.places.stays) {
            if let Some(stays) = stays {
                berries.table_mut(*kind).column_mut(*stays).fill(1.0);
            }
        }
        let wanted = match self.ctx.host.go.take() {
            Some(Go::Level(i)) => i,
            _ => 0,
        };
        let first = self.first_level.take().unwrap_or(wanted);
        if first < self.program.levels.len() {
            self.enter(berries, first);
        }
    }

    /// Takes away everything of the old level and starts another one.
    fn enter(&mut self, berries: &mut Berries, level: usize) {
        self.take_children(berries);
        for [child, parent] in berries.sticks().collect::<Vec<_>>() {
            let column = |kind: KindId| self.places.stays[self.kinds.iter().position(|k| *k == kind).expect("a kind of this world")];
            let (Some(from), Some(to)) = (column(parent.kind()), column(child.kind())) else { continue };
            let (Some(row), Some(on)) = (berries.row(child), berries.row(parent)) else { continue };
            if berries.table(parent.kind()).column(from)[on] != 0.0 {
                // It comes along into the next level.
                berries.table_mut(child.kind()).column_mut(to)[row] = 1.0;
            } else if berries.table(child.kind()).column(to)[row] != 0.0 {
                berries.unstick(child);
            }
        }
        let mut gone = Vec::new();
        for (kind, stays) in self.kinds.iter().zip(&self.places.stays) {
            let table = berries.table(*kind);
            for row in 0..table.len() {
                if stays.is_none_or(|stays| table.column(stays)[row] == 0.0) {
                    gone.push((*kind, row));
                }
            }
        }
        gone.into_iter().for_each(|(kind, row)| self.take_away(berries, kind, row, Cause::Level));
        self.level = level;
        (self.jump, self.jump_all) = (true, true);
        self.areas.forget();
        if let Some(place) = self.places.level {
            self.ctx.host.shared[place] = level as f32 + 1.0;
        }
        self.run_all(berries, |_, happens| happens == Happens::Level(level));
    }

    /// Goes to another level if a script said so.
    fn travel(&mut self, berries: &mut Berries) {
        for _ in 0..100 {
            let Some(go) = self.ctx.host.go.take() else { return };
            let level = match go {
                Go::Level(i) => i,
                Go::Again => self.level,
                // After the last one comes the first one again.
                Go::Next => (self.level + 1) % self.program.levels.len(),
                Go::Game => {
                    let saved = self.saved();
                    self.kinds.iter().for_each(|k| berries.table_mut(*k).clear());
                    for (i, (name, first)) in self.program.shared.iter().enumerate() {
                        // Names with a space belong to the game itself.
                        if !name.contains(' ') {
                            self.ctx.host.shared[i] = *first;
                        }
                    }
                    for (list, info) in self.ctx.host.lists.iter_mut().zip(&self.program.lists) {
                        list.clone_from(&info.first);
                    }
                    if let Some(paused) = self.places.paused {
                        self.ctx.host.shared[paused] = 0.0;
                    }
                    self.stop_talking();
                    glide::stop_shared(&self.program, &mut self.ctx.host.shared);
                    self.use_saved(&saved);
                    self.ctx.time = 0.0;
                    self.areas.forget();
                    self.begin(berries);
                    continue;
                }
            };
            self.enter(berries, level);
        }
        self.ctx.host.go = None;
        self.problem = Some("The levels lead to each other without an end".into());
    }

    /// Moves the camera after its berry.
    fn look(&mut self, berries: &Berries, dt: f32) {
        let shared = &mut self.ctx.host.shared;
        for (i, place) in self.places.camera[..2].iter().enumerate() {
            if let Some(place) = place {
                self.eye[i] = shared[*place];
            }
        }
        let zoom = self.places.camera[2].map_or(1.0, |place| shared[place]);
        self.zoom = if zoom.is_finite() { zoom.clamp(0.01, 100.0) } else { 1.0 };
        let turn = self.places.camera[3].map_or(0.0, |place| shared[place]);
        self.turn = if turn.is_finite() { turn } else { 0.0 };
        let how = &self.program.game;
        if let Some(corners) = self.corners_of(berries, &how.camera, how.follow.fit.is_some()) {
            let jump = std::mem::take(&mut self.jump);
            go_after(&how.follow, self.window, &mut self.eye, &mut self.chased, corners, jump, dt);
        }
        self.zoom = (self.zoom * self.chased.fit).max(0.01);
        if let Some(world) = self.program.game.world {
            let room = (Vec2::from(world) * 0.5 - self.half()).max(Vec2::ZERO);
            self.eye = self.eye.clamp(-room, room);
        }
        if !self.eye.is_finite() {
            self.eye = Vec2::ZERO;
        }
        let shared = &mut self.ctx.host.shared;
        for (i, place) in self.places.camera[..2].iter().enumerate() {
            if let Some(place) = place {
                shared[*place] = self.eye[i];
            }
        }
    }

    /// The corners around all berries that a camera follows. When all of them must fit, all count. Otherwise the
    /// first one of each kind.
    fn corners_of(&self, berries: &Berries, kinds: &[usize], fit: bool) -> Option<[Vec2; 2]> {
        let mut found: Option<[Vec2; 2]> = None;
        for kind in kinds {
            let table = berries.table(self.kinds[*kind]);
            let count = if fit { usize::MAX } else { 1 };
            for row in (0..table.len()).filter(|row| !table.is_leaving(*row)).take(count) {
                let at = table.place(row);
                found = Some(found.map_or([at; 2], |[low, high]| [low.min(at), high.max(at)]));
            }
        }
        found
    }

    /// Half of what the window shows of the world. A turned window reaches farther.
    fn half(&self) -> Vec2 {
        let half = self.window / self.zoom * 0.5;
        if self.turn == 0.0 {
            return half;
        }
        let (sin, cos) = self.turn.to_radians().sin_cos();
        Vec2::new(half.x * cos.abs() + half.y * sin.abs(), half.x * sin.abs() + half.y * cos.abs())
    }

    /// Which place of the world is at this place of the screen.
    fn seen(&self, screen: Vec2) -> Vec2 {
        if let Some(there) = self.seen_through(screen) {
            return there;
        }
        let way = screen / self.zoom;
        self.eye + if self.turn == 0.0 { way } else { Vec2::from_angle(self.turn.to_radians()).rotate(way) }
    }

    /// Tells the game where the mouse is, in pixels from the top left corner of the window.
    /// Call it before [`World::step`].
    pub fn point(&mut self, window: Vec2, mouse: Vec2, wheel: f32) {
        // The whole game is shown whatever shape the window has.
        let window = window.max(Vec2::ONE);
        self.window = window * (Vec2::from(self.program.game.size) / window).max_element();
        let screen = (mouse / window - 0.5) * self.window * Vec2::new(1.0, -1.0);
        self.mouse = screen;
        if self.last_mouse != mouse {
            // Only a mouse that moves chooses something.
            self.mouse_at = Some(screen);
            self.last_mouse = mouse;
        }
        let seen = self.seen(screen);
        let shared = &mut self.ctx.host.shared;
        for (places, at) in [(self.places.screen, screen), (self.places.mouse, seen)] {
            for (i, place) in places.iter().enumerate() {
                if let Some(place) = place {
                    shared[*place] = at[i];
                }
            }
        }
        if let Some(place) = self.places.wheel {
            shared[place] = wheel;
        }
    }

    /// The tables that the screen effects leave alone.
    pub fn clear(&self) -> impl Iterator<Item = KindId> {
        let clear = self.program.kinds.iter().zip(self.kinds.iter().zip(self.shapes.iter().zip(&self.letters))).filter(|k| k.0.clear);
        clear.flat_map(|(_, (kind, (shapes, letters)))| [*kind].into_iter().chain(*shapes).chain(*letters))
    }

    /// What the window shows of the world, and of berries that are fixed on the screen.
    pub fn views(&self, window: Vec2) -> [View; 2] {
        [
            View { center: self.eye, width: self.window.x / self.zoom, window, angle: self.turn },
            View { center: Vec2::ZERO, width: self.window.x, window, angle: 0.0 },
        ]
    }

    /// The values that are kept when the game is closed, one in each line.
    pub fn saved(&self) -> String {
        let line = |i: &usize| {
            let value = self.ctx.host.shared[*i];
            if self.program.shared_texts.contains(i) {
                // A quote inside is fine: only the first and the last one count.
                return Some(format!("{} \"{}\"\n", self.program.shared[*i].0, words_of(value).replace('\n', " ")));
            }
            value.is_finite().then(|| format!("{} {value}\n", self.program.shared[*i].0))
        };
        let values: String = self.program.saved.iter().filter_map(line).collect();
        let lists = self.program.saved_lists.iter().map(|i| {
            let (list, info) = (&self.ctx.host.lists[*i], &self.program.lists[*i]);
            // First the list becomes empty, then every value has its own line.
            let mut lines = format!("list {}\n", info.name);
            for v in list.iter().filter(|v| v.is_finite()) {
                lines += &match info.texts {
                    true => format!("{}[] \"{}\"\n", info.name, words_of(*v).replace('\n', " ")),
                    false => format!("{}[] {v}\n", info.name),
                };
            }
            lines
        });
        values + &lists.collect::<String>() + &self.bindings.saved(&self.program)
    }

    /// Takes over what [`World::saved`] gave back. Names that the game does not know are left out.
    pub fn use_saved(&mut self, text: &str) {
        for line in text.lines() {
            if self.bindings.use_saved(&self.program, line) {
                continue;
            }
            let line = line.trim();
            let list = |name: &str| self.program.saved_lists.iter().copied().find(|i| self.program.lists[*i].name == name);
            if let Some((name, value)) = line.split_once("[] ") {
                let Some(i) = list(name) else { continue };
                let value = match value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
                    Some(words) if self.program.lists[i].texts => number_of(words),
                    None if !self.program.lists[i].texts => value.parse().unwrap_or(f32::NAN),
                    _ => continue,
                };
                if value.is_finite() {
                    self.ctx.host.lists[i].push(value);
                }
                continue;
            }
            if let Some(i) = line.strip_prefix("list ").and_then(list) {
                self.ctx.host.lists[i].clear();
                continue;
            }
            if let Some((name, words)) = line.split_once(" \"").and_then(|(name, words)| Some((name, words.strip_suffix('"')?))) {
                let place = self.program.saved.iter().find(|i| self.program.shared[**i].0 == name && self.program.shared_texts.contains(i));
                if let Some(place) = place {
                    self.ctx.host.shared[*place] = number_of(words);
                }
                continue;
            }
            let Some((name, value)) = line.rsplit_once(' ') else { continue };
            let place = self.program.saved.iter().find(|i| self.program.shared[**i].0 == name.trim());
            if let (Some(place), Ok(value)) = (place, value.parse::<f32>())
                && value.is_finite()
                && !self.program.shared_texts.contains(place)
            {
                self.ctx.host.shared[*place] = value;
            }
        }
    }

    /// Moves everybody with bones. With `same` the berries are new in every frame, but in the same order: the editor
    /// does that, and nobody should begin again.
    pub fn pose(&mut self, berries: &mut Berries, dt: f32, views: [View; 2], same: bool) {
        let far = self.far_eyes();
        for cast in &mut self.casts {
            cast.step(berries, dt, views, &far, same);
        }
    }

    /// The triangles of a kind with bones: for every part of its mesh the number of its picture.
    pub fn pages(&self, kind: KindId) -> Option<Vec<usize>> {
        self.casts.iter().find(|c| c.kind == kind).map(Cast::pages)
    }

    /// Shows the right frame of every animated berry, `dt` seconds later.
    pub fn animate(&mut self, berries: &mut Berries, dt: f32) {
        self.kinds.iter().for_each(|kind| berries.table_mut(*kind).show_stretches());
        for (kind, info) in self.kinds.iter().zip(&self.program.kinds) {
            let column = |name: &str| info.columns.iter().position(|c| c.0 == name).expect("always there");
            if !info.states.is_empty() {
                let [state, lasted, before] = berries.table_mut(*kind).columns_mut(["state", "lasted", "state before"].map(column));
                for ((state, lasted), before) in state.iter().zip(lasted).zip(before) {
                    *lasted = if state == before { *lasted + dt } else { 0.0 };
                    *before = *state;
                }
            }
            if !info.clips.is_empty() {
                let columns = ["frame", "busy", "clip loop", "clip once", "clip now", "clip at"].map(column);
                let [frame, busy, again, once, now, at] = berries.table_mut(*kind).columns_mut(columns);
                for i in 0..frame.len() {
                    let wanted = if once[i] >= 0.0 { once[i] } else { again[i] };
                    let found = if wanted >= 0.0 { info.clips.get(wanted as usize) } else { None };
                    let Some(mut clip) = found else {
                        // Nothing plays, or only tracks.
                        now[i] = wanted;
                        if info.tracks.is_empty() {
                            busy[i] = 0.0;
                        }
                        continue;
                    };
                    if now[i] != wanted {
                        (now[i], at[i]) = (wanted, 0.0);
                    } else {
                        at[i] += clip.speed * dt;
                    }
                    if at[i] >= clip.frames.len() as f32 {
                        if wanted.fract() != 0.0 || (once[i] >= 0.0 && !info.tracks.is_empty()) {
                            // It stays at its end, or waits for its tracks.
                            at[i] = clip.frames.len() as f32;
                        } else if once[i] >= 0.0 {
                            // Back to the one that goes on and on.
                            (once[i], at[i], now[i]) = (-1.0, 0.0, again[i]);
                            clip = info.clips.get(again[i].max(0.0) as usize).unwrap_or(clip);
                        } else {
                            at[i] %= clip.frames.len() as f32;
                        }
                    }
                    if info.tracks.is_empty() {
                        let stays = wanted.fract() != 0.0 && at[i] < clip.frames.len() as f32;
                        busy[i] = (once[i] >= 0.0 || stays) as u8 as f32;
                    }
                    frame[i] = clip.frames[(at[i] as usize).min(clip.frames.len() - 1)] as f32;
                }
            }
        }
        for (kind, info) in self.kinds.iter().zip(&self.program.kinds) {
            // Where the values are is the same for all of them. Looking for it takes longer than the rest.
            if let Some(first) = info.tint() {
                berries.table_mut(*kind).show_colors(first, info.color[3]);
            }
        }
        for (kind, moving) in self.kinds.iter().zip(&self.moving) {
            let Some(Moving { frame, flip, across, parts, by_script, still }) = moving else { continue };
            let table = berries.table_mut(*kind);
            // Big maps are full of berries that never change their picture.
            if !by_script && still.get() == Some(table.changes()) {
                continue;
            }
            still.set(Some(table.changes()));
            if let Some([frame, _, animate]) = frame {
                let [frames, speeds] = table.columns_mut([*frame, *animate]);
                for (frame, speed) in frames.iter_mut().zip(speeds) {
                    // With animate = 0, the script chooses the frame itself.
                    if *speed != 0.0 {
                        still.set(None);
                        *frame = (*frame + *speed * dt).rem_euclid(*across as f32);
                    }
                }
            }
            // The part of the picture for each berry, from its frame, its line and its flip.
            let last = parts.len() - 1;
            let part = |frame: f32, line: f32, flip: f32| {
                let at = (line.max(0.0) as u32 as usize).saturating_mul(*across).saturating_add(frame.max(0.0) as u32 as usize);
                let [a, b, c, d] = parts[at.min(last)];
                if flip > 0.0 { [c, b, a, d] } else { [a, b, c, d] }
            };
            for row in 0..table.len() {
                let [frame, line] = frame.map_or([0.0; 2], |[f, l, _]| [table.column(f)[row], table.column(l)[row]]);
                let uv = part(frame, line, flip.map_or(0.0, |c| table.column(c)[row]));
                // Looks are only sent again when one of them changes.
                if table.looks()[row].uv != uv {
                    table.looks_mut()[row].uv = uv;
                }
            }
        }
    }

    /// Turns all text berries into letters. Call it after [`World::step`].
    pub fn write(&mut self, berries: &mut Berries, letters: &mut Letters, [view, screen]: [View; 2]) {
        let dt = std::mem::take(&mut self.since);
        let start = self.timer();
        self.draw_shapes(berries, letters, [view, screen], dt);
        for kind in (0..self.kinds.len()).filter(|k| self.program.kinds[*k].cut) {
            let frames = self.frames_of(berries, kind);
            for table in [Some(self.kinds[kind]), self.letters[kind], self.shapes[kind]].into_iter().flatten() {
                berries.table_mut(table).inside.clone_from(&frames);
            }
        }
        let paused = self.paused();
        self.text_widths.clear();
        for i in 0..self.program.blocks.len() {
            let block = &self.program.blocks[i];
            let (Some(kind), Happens::Text) = (block.kind, block.happens) else { continue };
            let sheet = self.letters[kind].expect("made for every text");
            berries.table_mut(sheet).clear();
            let rows = berries.table(self.kinds[kind]).len();
            self.run(berries, i, 0, rows);
            let host = &mut self.ctx.host;
            let info = &self.program.kinds[kind];
            for (row, words) in host.written.drain(..) {
                let row = row as usize;
                let from = berries.table(self.kinds[kind]);
                if from.is_leaving(row) {
                    continue;
                }
                let tone = color_of(info, from, row);
                let mut writing = Writing {
                    text: &host.words[words],
                    place: Vec2::new(from.column(X)[row], from.column(Y)[row]),
                    angle: from.column(ANGLE)[row],
                    size: info.size[0],
                    color: tone,
                    align: match info.text {
                        Some(boltberry_script::Align::Left) => Align::Left,
                        Some(boltberry_script::Align::Right) => Align::Right,
                        _ => Align::Center,
                    },
                    font: info.font.map_or(Font::Bold, |i| Font::Own(i as u8)),
                    room: shaded_text(info),
                };
                if info.label {
                    // Half as high as the berry, and dark on something light.
                    let [r, g, b, _] = tone.map(|c| c as u32);
                    let light = r * 3 + g * 6 + b > 1500;
                    writing.size = (info.size[1].abs() * 0.5).max(8.0);
                    writing.color = if light { [28, 26, 38, tone[3]] } else { [255, 255, 255, tone[3]] };
                }
                let view = if info.fixed { screen } else { view };
                let stretch = from.stretch(row).unwrap_or(Stretch::NONE);
                // The letters are written as high as they will be, so they stay sharp.
                let high = stretch.scale.y.abs().max(0.01);
                writing.size *= high;
                let (at, turned) = (writing.place, writing.angle);
                let foot = writing.place.y - info.foot().unwrap_or(0.0) * high;
                let own = info.shader.as_ref().filter(|_| shaded_text(info)).map(|s| s.own.iter().map(|c| from.column(*c)[row]).collect::<Vec<_>>());
                let begin = berries.table(sheet).len();
                let mut words = writing.text.to_string();
                if words.contains("\\n") {
                    words = words.replace("\\n", "\n");
                }
                let mut width = 0.0f32;
                if info.wide.is_none() && info.letters.is_none() && !words.contains('\n') {
                    width = letters.write(berries.table_mut(sheet), view, writing);
                } else {
                    let mut left = usize::MAX;
                    if let Some(speed) = info.letters {
                        let [shown, ready, before] = ["shown", "ready", "shown words"].map(|n| info.columns.iter().position(|c| c.0 == n).expect("always there"));
                        let [shown, ready, before] = berries.table_mut(self.kinds[kind]).columns_mut([shown, ready, before]);
                        let (number, count) = (number_of(&words), words.chars().filter(|c| *c != '\n').count());
                        let still = paused && !info.always;
                        shown[row] = if before[row] == number { shown[row] + if still { 0.0 } else { speed * dt } } else { 0.0 }.min(count as f32);
                        (before[row], ready[row]) = (number, (shown[row] >= count as f32) as u8 as f32);
                        left = shown[row] as usize;
                    }
                    let lines = widgets::lines(&words, info.wide.map(|w| w * high), |t| letters.seen_width(view, t, writing.size, writing.font));
                    let step = Vec2::from_angle(writing.angle.to_radians()).rotate(Vec2::new(0.0, writing.size * -1.35));
                    // Words on a berry stay in its middle. Others begin at their place and go down.
                    let first = if info.label { step * (lines.len() - 1) as f32 * -0.5 } else { Vec2::ZERO };
                    let whole = writing.place + first;
                    for (i, line) in lines.iter().enumerate() {
                        // All letters keep their place while they come.
                        let wide = letters.seen_width(view, line, writing.size, writing.font);
                        width = width.max(wide);
                        let part: String = line.chars().take(left).collect();
                        left = left.saturating_sub(line.chars().count());
                        writing.place = whole + step * i as f32;
                        if part.len() < line.len() && writing.align != Align::Left {
                            let back = if writing.align == Align::Center { -0.5 } else { -1.0 };
                            writing.place += Vec2::from_angle(writing.angle.to_radians()) * wide * back;
                            letters.write(berries.table_mut(sheet), view, Writing { text: &part, align: Align::Left, ..writing });
                        } else {
                            letters.write(berries.table_mut(sheet), view, Writing { text: &part, ..writing });
                        }
                    }
                }
                if stretch != Stretch::NONE {
                    let rest = Stretch { scale: stretch.scale / high, ..stretch };
                    let sheet = berries.table_mut(sheet);
                    sheet.stretch_rows(begin..sheet.len(), at, turned, rest);
                    width *= rest.scale.x.abs();
                }
                if info.stands.is_some() || own.is_some() {
                    let sheet = berries.table_mut(sheet);
                    sheet.column_mut(LETTER_FOOT)[begin..].fill(foot);
                    for (i, value) in own.into_iter().flatten().enumerate().take(4) {
                        sheet.column_mut(LETTER_VALUES + i)[begin..].fill(value);
                    }
                }
                if let Some(wide) = self.places.wide[kind] {
                    berries.table_mut(self.kinds[kind]).column_mut(wide)[row] = width * 0.5;
                }
                if !info.label {
                    self.text_widths.push((kind, row, width));
                }
            }
            host.words.clear();
        }
        self.text_widths.sort_by_key(|t| (t.0, t.1));
        self.took(Part::Texts, start);
    }

    fn run_all(&mut self, berries: &mut Berries, wanted: impl Fn(Option<usize>, Happens) -> bool) {
        for i in 0..self.program.blocks.len() {
            let block = &self.program.blocks[i];
            if wanted(block.kind, block.happens) {
                let start = self.timer();
                match (block.kind, block.happens) {
                    (Some(kind), Happens::Touch(other)) => self.touch(berries, i, kind, other),
                    (Some(kind), _) => {
                        let rows = berries.table(self.kinds[kind]).len();
                        self.run(berries, i, 0, rows);
                    }
                    (None, _) => self.run(berries, i, 0, 0),
                }
                self.add_made(berries);
                if let (Some(costs), Some(start)) = (self.costs.get_mut(), start) {
                    costs.block(i, start);
                }
            }
        }
    }

    /// The time now, but only while somebody wants to know what takes how long.
    fn timer(&self) -> Option<Instant> {
        self.costs.borrow().as_ref().map(|_| Instant::now())
    }

    fn took(&mut self, part: Part, start: Option<Instant>) {
        if let (Some(costs), Some(start)) = (self.costs.get_mut(), start) {
            costs.part(part, start);
        }
    }

    /// Fills in what the block may ask about: counts and other berries' values.
    fn prepare(&mut self, berries: &mut Berries, block: usize) {
        if let Some(eyes) = &mut self.eyes {
            self.ctx.host.ray = eyes.look(berries, &self.program.blocks[block]);
        }
        let host = &mut self.ctx.host;
        for (count, kind) in host.counts.iter_mut().zip(&self.kinds) {
            *count = berries.table(*kind).staying() as f32;
        }
        for (value, (kind, column)) in host.peeks.iter_mut().zip(&self.program.peeks) {
            let table = berries.table(self.kinds[*kind]);
            let first = (0..table.len()).find(|row| !table.is_leaving(*row));
            *value = first.map_or(0.0, |row| table.column(*column)[row]);
        }
        let block = &self.program.blocks[block];
        self.me.clear();
        self.other.clear();
        if let Some(kind) = block.kind {
            let table = berries.table_mut(self.kinds[kind]);
            self.me.extend(table.pointers());
            block.changes_me.iter().for_each(|c| table.mark_moved(*c));
        }
        if let Happens::Touch(kind) = block.happens {
            let table = berries.table_mut(self.kinds[kind]);
            self.other.extend(table.pointers());
            block.changes_other.iter().for_each(|c| table.mark_moved(*c));
        }
        if let Some(watch) = &self.watch {
            let other = if let Happens::Touch(kind) = block.happens { Some(self.kinds[kind]) } else { None };
            watch.ask(berries, &mut self.ctx, block.kind.map(|k| self.kinds[k]), other);
        }
    }

    fn run(&mut self, berries: &mut Berries, block: usize, start: usize, end: usize) {
        if start == end && self.program.blocks[block].kind.is_some() {
            return;
        }
        self.prepare(berries, block);
        let (info, rows) = (&self.program.blocks[block], end - start);
        // Safe: `prepare` just took the columns of this block's kind, and rows are inside it.
        if info.wide && rows * info.work >= WORTH_IT && !self.ctx.host.tells {
            let size = (WORTH_IT / 4 / info.work).max(rows / MOST_PARTS);
            let parts = self.program.cut(block, &mut self.ctx, &self.me, start..end, size, &mut self.parts);
            cores::each(parts, |_, part| unsafe { part.run() });
            self.parts.finish(&mut self.ctx);
        } else {
            unsafe { self.program.run(block, &mut self.ctx, &self.me, &self.other, start, end) };
        }
        self.put_changed(berries, block);
        self.hear();
        self.remove(berries, block);
    }

    /// Takes over what the block told.
    fn hear(&mut self) {
        if let Some(watch) = &mut self.watch {
            watch.hear(&mut self.ctx);
        }
    }

    fn take_away(&mut self, berries: &mut Berries, kind: KindId, row: usize, cause: Cause) {
        if berries.table_mut(kind).remove(row)
            && let Some(watch) = &mut self.watch
        {
            let place = self.kinds.iter().position(|k| *k == kind).expect("a kind of this world");
            watch.removed(berries, &self.kinds, place, row, cause);
        }
    }

    fn touch(&mut self, berries: &mut Berries, block: usize, kind: usize, other: usize) {
        let (a, b) = (self.kinds[kind], self.kinds[other]);
        let mut pairs = std::mem::take(&mut self.pairs);
        berries.touching(a, b, &mut pairs);
        if !pairs.is_empty() {
            self.prepare(berries, block);
        }
        for &(i, j) in &pairs {
            // Two of the same kind touch each other, so both get their turn.
            let turns = [(i, j), (j, i)];
            for &(i, j) in &turns[..if kind == other { 2 } else { 1 }] {
                // Something that was removed does not touch anything any more.
                if berries.table(a).is_leaving(i) || berries.table(b).is_leaving(j) {
                    continue;
                }
                // Safe: no rows are added until all pairs are done, so the columns stay put.
                unsafe { self.program.run(block, &mut self.ctx, &self.me, &self.other, i, j) };
                self.hear();
                self.remove(berries, block);
            }
        }
        if !pairs.is_empty() {
            self.put_changed(berries, block);
        }
        self.pairs = pairs;
    }

    fn remove(&mut self, berries: &mut Berries, block: usize) {
        let block = &self.program.blocks[block];
        let (kind, happens) = (block.kind, block.happens);
        let host = &mut self.ctx.host;
        let [mut by, mut emptied_by] = [&mut host.removed_by, &mut host.emptied_by].map(|l| std::mem::take(l).into_iter());
        let mut removed = std::mem::take(&mut host.removed);
        for (other, row) in removed.drain(..) {
            let kind = match happens {
                Happens::Touch(kind) if other => kind,
                _ => kind.expect("only berries can be removed"),
            };
            self.take_away(berries, self.kinds[kind], row as usize, Cause::Line(by.next().unwrap_or_default()));
        }
        // The list keeps its memory.
        self.ctx.host.removed = removed;
        for kind in std::mem::take(&mut self.ctx.host.emptied) {
            let cause = Cause::Line(emptied_by.next().unwrap_or_default());
            for row in 0..berries.table(self.kinds[kind]).len() {
                self.take_away(berries, self.kinds[kind], row, cause);
            }
        }
    }

    /// Adds the berries that scripts made and runs their `start`, which may make even more.
    fn add_made(&mut self, berries: &mut Berries) {
        let mut total = 0;
        while !self.ctx.host.made.is_empty() || !self.ctx.host.maps.is_empty() || !self.ctx.host.ties.is_empty() {
            let before: Vec<usize> = self.kinds.iter().map(|k| berries.table(*k).len()).collect();
            let host = &mut self.ctx.host;
            // Good enough for maps: they are nearly always the last thing that is said.
            let line = host.line;
            total += host.made.len() + host.maps.iter().map(|m| self.program.maps[m.0].count()).sum::<usize>();
            if std::mem::take(&mut host.too_many) || total > MOST_MADE {
                host.made.clear();
                host.made_values.clear();
                host.maps.clear();
                host.ties.clear();
                self.problem = Some(format!(
                    "The game made more than {MOST_MADE} berries at once. Does a berry make itself under \"start\"?"
                ));
                return;
            }
            for Made { kind, at, by } in host.made.drain(..) {
                let columns = self.program.kinds[kind].columns.len();
                let row = berries.table_mut(self.kinds[kind]).add_values(&host.made_values[at..at + columns]);
                berries.table_mut(self.kinds[kind]).put_middles(row..row + 1);
                if !self.program.ties.is_empty() {
                    self.knots.made(berries, self.kinds[kind], row);
                }
                if let Some(watch) = &mut self.watch {
                    watch.made(berries, self.kinds[kind], row, by);
                }
            }
            self.knots.tie(berries, &self.program, &self.kinds, &mut host.ties);
            // Their start already knows the parent.
            tell_children(berries, &self.heirs, &self.has_parent);
            host.made_values.clear();
            for (map, x, y) in host.maps.drain(..) {
                for group in &self.program.maps[map].groups {
                    let mut values: Vec<f32> = self.program.kinds[group.kind].columns.iter().map(|c| c.1).collect();
                    let [across, high] = self.program.kinds[group.kind].place();
                    for [right, up, frame, row] in &group.places {
                        let table = berries.table_mut(self.kinds[group.kind]);
                        (values[across], values[high]) = (x + right, y + up);
                        if let Some(look) = group.look {
                            // Without animate, the picture stays.
                            look.into_iter().zip([*frame, *row, 0.0]).for_each(|(c, v)| values[c] = v);
                        }
                        let new = table.add_values(&values);
                        table.put_middles(new..new + 1);
                        if let Some(watch) = &mut self.watch {
                            watch.made(berries, self.kinds[group.kind], new, line);
                        }
                    }
                }
            }
            for i in 0..self.program.blocks.len() {
                let block = &self.program.blocks[i];
                if let (Some(kind), Happens::Start) = (block.kind, block.happens) {
                    // Only berries from this round. Ones made by these blocks come next round.
                    let rows = berries.table(self.kinds[kind]).len();
                    self.run(berries, i, before[kind], rows);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boltberry_script::Sound;

    const VIEW: View = View { center: Vec2::ZERO, width: 960.0, window: Vec2::new(960.0, 640.0), angle: 0.0 };

    struct Test {
        berries: Berries,
        world: World,
    }

    impl Test {
        fn new(script: &str) -> Self {
            let mut berries = Berries::default();
            let program = Program::new(&[script]).unwrap_or_else(|e| panic!("{e:?}"));
            let world = World::new(program, &mut berries, &Default::default(), 1);
            Self { berries, world }
        }

        fn step(&mut self, dt: f32) -> &mut Self {
            self.world.step(&mut self.berries, dt);
            self.berries.tidy();
            self
        }

        fn shared(&self, name: &str) -> f32 {
            let place = self.world.program.shared.iter().position(|s| s.0 == name).unwrap();
            self.world.ctx.host.shared[place]
        }

        fn values(&self, kind: &str, name: &str) -> Vec<f32> {
            let i = self.world.program.kinds.iter().position(|k| k.name == kind).unwrap();
            let c = self.world.program.kinds[i].columns.iter().position(|c| c.0 == name).unwrap();
            self.berries.table(self.world.kinds[i]).column(c).to_vec()
        }
    }

    #[test]
    fn letters_stand_and_shine_like_their_berry() {
        let script = "game\n  start\n    make A at 0, 100\n    make T at 0, 50\nberry A\n  picture square\n  size 40 60\n  stands\n  label \"ab\"\n\
            berry T\n  text \"xyz\"\n  size 20\n  much = 7\n  shader \"a.wgsl\" much\n";
        let mut t = Test::new(script);
        t.step(0.1);
        t.world.write(&mut t.berries, &mut Letters::new(Default::default()), [VIEW; 2]);
        let [label, text] = [0, 1].map(|i| t.berries.table(t.world.letters[i].unwrap()));
        assert_eq!((label.stands, label.column(LETTER_FOOT)), (Some(Stand::Column(LETTER_FOOT)), &[70.0; 2][..]));
        assert_eq!((text.stands, text.column(LETTER_VALUES)), (None, &[7.0; 3][..]));
        assert_eq!(t.berries.table(t.world.kinds[0]).stands, Some(Stand::Below(30.0)));
    }

    #[test]
    fn single_berries_are_bigger_and_slanted() {
        let mut t = Test::new("game\n  hits = 0\n  start\n    make Box at 0, 0\n    make Box at 200, 0\n      scale = 2\n      scaley = -1.5\n      shear = 45\nberry Box\n  size 40 20\n  solid\n  every frame\n    if clicked\n      hits += 1\n");
        t.step(0.0);
        let looks: Vec<_> = t.berries.table(t.world.kinds[0]).looks().iter().map(|l| (l.size, l.shear)).collect();
        assert_eq!(looks[0], (Vec2::new(40.0, 20.0), 0.0));
        assert_eq!(looks[1].0, Vec2::new(80.0, -60.0));
        assert!((looks[1].1 - 1.0).abs() < 1e-5);
        // A click where only the big one reaches.
        t.press(&["mouse"], [235.0, 25.0], true).press(&[], [0.0, 0.0], false).press(&["mouse"], [35.0, 0.0], true);
        assert_eq!(t.shared("hits"), 1.0);
    }

    #[test]
    fn texts_and_buttons_can_be_bigger() {
        let mut t = Test::new("game\n  volume = 0.5\n  start\n    make Word at 0, 0\n    make Word at 0, 0\n      scale = 2\n    make Bar at 0, 0\n    make Bar at 0, 0\n      scalex = 3\nberry Word\n  text \"Hello\"\n  size 30\n  every frame\n    if clicked\n      remove me\nberry Bar\n  slider volume 0 to 1\n  size 100 20\n");
        t.step(0.0);
        t.world.write(&mut t.berries, &mut Letters::new(Default::default()), [VIEW; 2]);
        let widths: Vec<f32> = t.world.text_widths.iter().map(|w| w.2).collect();
        assert!((widths[1] / widths[0] - 2.0).abs() < 0.05, "{widths:?}");
        let shapes = t.berries.table(t.world.shapes[1].unwrap());
        let far = |range: std::ops::Range<usize>| range.map(|i| shapes.column(X)[i].abs() + shapes.looks()[i].size.x.abs() * 0.5).fold(0.0, f32::max);
        let half = shapes.len() / 2;
        assert!((far(half..half * 2) / far(0..half) - 3.0).abs() < 0.01);
    }

    impl Test {
        /// Presses keys for one frame, with the mouse at this place on the screen.
        fn press(&mut self, names: &[&str], mouse: [f32; 2], fresh: bool) -> &mut Self {
            self.world.ctx.host.keys.fill(0);
            for name in names {
                let i = KEYS.iter().position(|k| k == name).unwrap();
                self.world.ctx.host.keys[i] = 1;
                self.world.ctx.host.keys[i + KEYS.len()] = fresh as u8;
            }
            let window = Vec2::new(960.0, 640.0);
            self.world.point(window, Vec2::new(mouse[0], -mouse[1]) + window * 0.5, 0.0);
            self.step(0.1)
        }

        fn write(&mut self, typed: &[Typed]) -> &mut Self {
            self.world.typed = typed.to_vec();
            self.press(&[], [900.0, 900.0], false)
        }

        fn words(&self, name: &str) -> String {
            words_of(self.shared(name)).to_string()
        }
    }

    #[test]
    fn sliders_and_switches_change_values() {
        let script = "game\n  volume = 0.5\n  sound = 1\n  top = 10\n  start\n    make Volume at 0, 100\n    make Sound at 0, 0\n    make Life at 0, -100\n\
            berry Volume\n  slider volume 0 to top step 1\nberry Sound\n  switch sound\nberry Life\n  health = 30\n  bar health 0 to 100\n  label \"{health}\"\n";
        let mut t = Test::new(script);
        const FAR: [f32; 2] = [400.0, 300.0];
        t.press(&[], FAR, false);
        // The way of the knob is 196 long. It follows the mouse even outside, until it is let go.
        t.press(&["mouse"], [98.0, 100.0], true);
        assert_eq!((t.shared("volume"), t.values("Volume", "chosen")), (10.0, vec![1.0]));
        t.press(&["mouse"], [-20.0, 300.0], false);
        assert_eq!(t.shared("volume"), 4.0);
        t.press(&[], [98.0, 100.0], false).press(&[], FAR, false);
        assert_eq!(t.shared("volume"), 4.0);
        // One step for one press. Held down it goes on after a while.
        t.press(&["right"], FAR, true);
        assert_eq!(t.shared("volume"), 5.0);
        t.press(&["right"], FAR, false).press(&["right"], FAR, false);
        assert_eq!(t.shared("volume"), 5.0);
        (0..9).for_each(|_| _ = t.press(&["right"], FAR, false));
        assert_eq!(t.shared("volume"), 10.0);
        t.press(&["down"], FAR, true);
        assert_eq!(t.values("Sound", "chosen"), [1.0]);
        t.press(&["enter"], FAR, true);
        assert_eq!(t.shared("sound"), 0.0);
        t.press(&["mouse"], [10.0, 0.0], true);
        assert_eq!(t.shared("sound"), 1.0);
        t.world.write(&mut t.berries, &mut Letters::new(Default::default()), [VIEW; 2]);
        let shapes = |i: usize| t.berries.table(t.world.shapes[i].unwrap()).looks().iter().map(|l| l.size.x).fold(0.0, f32::max);
        assert!(shapes(0) > 150.0 && shapes(2) > 150.0);
        assert_eq!(t.world.tables(), t.world.kinds.len() + 4);
    }

    #[test]
    fn words_are_written_into_fields() {
        let script = "game\n  name = \"\"\n  town = \"Rome\"\n  jumps = 0\n  ready = 0\n  save name\n  keys jump space\n  start\n    make Name at 0, 100\n    make Town at 0, 0\n  every frame\n    if pressed jump or pressed a\n      jumps += 1\nberry Name\n  field name \"Your name\" most 5\n  every frame\n    if entered\n      ready += 1\nberry Town\n  field town\n";
        let mut t = Test::new(script);
        const FAR: [f32; 2] = [400.0, 300.0];
        let say = |text: &str| Typed::Letters(text.into());
        t.press(&["mouse"], [0.0, 100.0], true);
        assert!(t.world.is_typing(&t.berries));
        t.world.typed = vec![say("An"), say("na")];
        t.press(&["a", "space"], FAR, true);
        assert_eq!((t.words("name"), t.shared("jumps")), ("Anna".into(), 0.0), "the game does not see letters");
        t.write(&[Typed::Left, Typed::Back, say("ddd"), Typed::Home, Typed::Delete]);
        assert_eq!(t.words("name"), "ndda");
        t.write(&[Typed::Next]).write(&[Typed::Back, say("a!")]);
        assert_eq!((t.words("name"), t.words("town")), ("ndda".into(), "Roma!".into()));
        t.write(&[Typed::Next, ]).write(&[Typed::End]);
        t.world.typed = vec![Typed::Done(true)];
        t.press(&["enter", "a"], FAR, true);
        assert_eq!((t.shared("ready"), t.world.is_typing(&t.berries)), (1.0, false));
        // The key is still down, but it does not count before it is pressed again.
        t.press(&["a"], FAR, true).press(&[], FAR, false);
        assert_eq!((t.shared("ready"), t.shared("jumps")), (1.0, 0.0));
        t.press(&["a"], FAR, true);
        assert_eq!(t.shared("jumps"), 1.0);
        t.press(&["mouse"], [0.0, 0.0], true).press(&[], FAR, false).press(&["mouse"], FAR, true);
        assert!(!t.world.is_typing(&t.berries), "a click somewhere else stops it");
        assert_eq!(t.world.saved(), "name \"ndda\"\n");
        t.world.use_saved("name \"Bo \"X\"\"\ntown \"No\"\n");
        assert_eq!((t.words("name"), t.words("town")), ("Bo \"X\"".into(), "Roma!".into()));
        t.world.write(&mut t.berries, &mut Letters::new(Default::default()), [VIEW; 2]);
        assert_eq!(t.berries.table(t.world.letters[0].unwrap()).len(), 5, "a space is not drawn");
    }

    #[test]
    fn states_go_on_by_their_rules() {
        let script = "game\n  start\n    make Hero\n    make Enemy at 900, 0\nberry Enemy\n  size 10\nberry Hero\n  size 10\n  health = 2\n  log = 0\n\
            \u{20} state idle\n    log = log * 10 + 1\n    go to run if key right\n\
            \u{20} state run\n    log = log * 10 + 2\n    if health > 1\n      y = 1\n    else\n      y = 2\n    every frame\n      x += 1\n    end\n      y = 0\n    go to idle if not key right\n    go to jump if pressed up\n\
            \u{20} state jump\n    log = log * 10 + 3\n    go to idle after 0.25\n\
            \u{20} state hurt\n    log = log * 10 + 4\n    health -= 1\n    touch Enemy\n      log = 0\n    go to idle after 0.1\n\
            \u{20} state dead\n    log = log * 10 + 5\n\
            \u{20} any state\n    go to dead if health < 1\n\
            \u{20} every frame\n    if pressed h\n      go to hurt\n";
        let mut t = Test::new(script);
        const FAR: [f32; 2] = [400.0, 300.0];
        let see = |t: &Test| ["log", "x", "y"].map(|n| t.values("Hero", n)[0]);
        t.press(&[], FAR, false).press(&[], FAR, false);
        assert_eq!(see(&t), [1.0, 0.0, 0.0], "it begins once");
        t.press(&["right"], FAR, true);
        assert_eq!(see(&t), [12.0, 1.0, 1.0], "it changes and moves in the same frame");
        t.press(&["right"], FAR, false).press(&["right", "up"], FAR, true);
        assert_eq!(see(&t), [123.0, 2.0, 0.0], "the end of one comes before the next one");
        t.press(&[], FAR, false).press(&[], FAR, false);
        assert_eq!(see(&t)[0], 123.0);
        t.press(&[], FAR, false).press(&[], FAR, false);
        assert_eq!(see(&t)[0], 1231.0);
        // Any other line can change the state too. The second time nothing is left.
        t.press(&["h"], FAR, true).press(&[], FAR, false);
        assert_eq!((see(&t)[0], t.values("Hero", "health")[0]), (12314.0, 1.0));
        t.press(&[], FAR, false).press(&[], FAR, false).press(&["h"], FAR, true);
        t.press(&[], FAR, false).press(&[], FAR, false).press(&[], FAR, false);
        assert_eq!((t.values("Hero", "state"), t.values("Hero", "health")), (vec![4.0], vec![0.0]));
    }

    #[test]
    fn states_can_have_states_inside() {
        let script = "game\n  start\n    make Hero\n    make Other\nberry Hero\n  log = 0\n  frames = 0\n  here = 0\n  away = 0\n\
            \u{20} state alive\n    log = log * 10 + 1\n    go to dead if pressed d\n    go to tired after 0.55\n    every frame\n      frames += 1\n    end\n      log = log * 10 + 9\n\
            \u{20}   state idle\n      log = log * 10 + 2\n      go to run if key right\n\
            \u{20}   state run\n      log = log * 10 + 3\n      go to idle if not key right\n      end\n        log = log * 10 + 4\n\
            \u{20}   state tired\n      log = log * 10 + 5\n\
            \u{20} state dead\n    log = log * 10 + 6\n    go to alive if pressed up\n\
            \u{20} every frame\n    if state == alive\n      here += 1\n    if state != alive\n      away += 1\n\
            berry Other\n  state only\n    x = 1\n";
        let mut t = Test::new(script);
        let info = &t.world.program().kinds[0];
        assert_eq!((info.states.join(" "), info.outer.clone()), ("idle run tired alive dead".into(), vec![Some(3), Some(3), Some(3), None, None]));
        assert_eq!((info.state("alive"), info.state("run"), info.first_in(3)), (Some(0..4), Some(1..2), 0));
        assert!(info.is_inside(2, 3) && !info.is_inside(4, 3) && info.is_inside(4, 4));
        assert!(t.world.program().kinds[1].outer.is_empty() && !t.world.program().kinds[1].columns.iter().any(|c| c.0 == "state left"), "it costs nothing if it is not used");
        const FAR: [f32; 2] = [400.0, 300.0];
        let see = |t: &Test, n: &str| t.values("Hero", n)[0];
        t.press(&[], FAR, false);
        assert_eq!(see(&t, "log"), 12.0, "the outer one begins first");
        t.press(&["right"], FAR, true);
        assert_eq!((see(&t, "log"), see(&t, "state")), (123.0, 1.0), "the outer one goes on");
        t.press(&["d"], FAR, true);
        assert_eq!((see(&t, "log"), see(&t, "state")), (123496.0, 4.0), "the ways of the outer one work in every inner one, and it ends last");
        let (frames, here, away) = (see(&t, "frames"), see(&t, "here"), see(&t, "away"));
        assert_eq!(frames, 2.0);
        assert_eq!(here + away, 3.0);
        t.press(&["up"], FAR, true);
        assert_eq!(see(&t, "state"), 0.0, "it begins with the first one inside");
        // Its own clock goes on while it changes inside, and the way does not close the others.
        for i in 0..10 {
            t.press(if i % 2 == 0 { &["right"] } else { &[] }, FAR, i % 2 == 0);
            if see(&t, "state") == 2.0 {
                assert!((4..8).contains(&i), "{i}");
                return;
            }
        }
        panic!("it was never tired");
    }

    #[test]
    fn lists_are_saved_and_begin_again() {
        let script = "game\n  list best\n  list bag \"Map\"\n  list now 1, 2\n  save best bag\n  every frame\n    if pressed up\n      add 7 to best\n      add \"a \\ b\" to bag\n      clear now\n    if pressed down\n      restart game\n";
        let mut t = Test::new(script);
        t.press(&["up"], [0.0; 2], true);
        assert_eq!(t.world.saved(), "list best\nbest[] 7\nlist bag\nbag[] \"Map\"\nbag[] \"a \\ b\"\n");
        t.press(&["up"], [0.0; 2], true);
        t.press(&["down"], [0.0; 2], true);
        t.press(&[], [0.0; 2], true);
        let counts = |t: &Test| t.world.ctx.host.lists.iter().map(Vec::len).collect::<Vec<_>>();
        assert_eq!(counts(&t), [2, 3, 2], "only what is saved stays");
        let saved = t.world.saved();
        let mut new = Test::new(script);
        new.world.use_saved(&saved);
        new.world.use_saved("list other\nother[] 5\nbest[] words\nbag[] 3\nnow[] 9\nlist now\n");
        assert_eq!((new.world.saved(), counts(&new)), (saved, vec![2, 3, 2]));
        new.world.use_saved("list bag\n");
        assert_eq!(counts(&new), [2, 0, 2], "an empty list stays empty");
    }

    /// Run it with: cargo test --release -p bolt -- --ignored --nocapture speed_of_lists
    #[test]
    #[ignore = "only for measuring"]
    fn speed_of_lists() {
        let fill = "  list a\n  sum = 0\n  start\n    repeat 100000\n      add random(0, 100) to a\n";
        let berries = "    repeat 100000\n      make A at random(0, 100), 0\n";
        for (name, script) in [
            ("nothing", format!("game\n{fill}")),
            ("for each over 100000 values", format!("game\n{fill}  every frame\n    for each v in a\n      sum += v\n")),
            ("write 100000 values", format!("game\n{fill}  every frame\n    for each v, i in a\n      a[i] = v * 1.01\n")),
            ("sum( ) of 100000 values", format!("game\n{fill}  every frame\n    sum = sum(a)\n")),
            ("sort 100000 values", format!("game\n{fill}  every frame\n    shuffle a\n    sort a\n")),
            ("100000 berries, no list", format!("game\n{fill}{berries}berry A\n  every frame\n    x += 0.5\n")),
            ("100000 berries read one value each", format!("game\n{fill}{berries}berry A\n  every frame\n    x += a[x]\n    if x > 90000\n      x = 1\n")),
        ] {
            let mut t = Test::new(&script);
            let mut times = Vec::new();
            for _ in 0..200 {
                let start = std::time::Instant::now();
                t.step(1.0 / 60.0);
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            times.sort_by(f64::total_cmp);
            println!("{name}: {:.3} ms each frame", times[100]);
        }
    }

    #[test]
    fn dialogs_go_on_with_answers() {
        let script = "game\n  name = \"Bo\"\n  gold = 0\n  jumps = 0\n  start\n    talk Meeting\n  every frame\n    if pressed space\n      jumps += 1\n\
            dialog Meeting\n  say \"Hello {name}!\" by \"Anna\"\n  gold += 5\n  choose \"Do you want it?\"\n    \"Yes\"\n      gold += 10\n      say \"Fine.\"\n    \"Take 50\" if gold > 50\n      talk Meeting\n    \"No\"\n  if gold > 9\n    say \"Rich!\"\n  else\n    talk End\n  name = \"X\"\n\
            dialog End\n  say \"Bye.\"\n";
        const FAR: [f32; 2] = [400.0, 300.0];
        let mut letters = Letters::new(Default::default());
        let play = |answer: &[&str], letters: &mut Letters| {
            let mut t = Test::new(script);
            t.press(&[], FAR, false);
            let mut heard = Vec::new();
            for i in 0..12 {
                t.world.write(&mut t.berries, letters, [VIEW; 2]);
                let at = t.world.program.kinds.iter().position(|k| k.name == "TalkText").unwrap();
                if t.berries.table(t.world.kinds[at]).staying() == 0 {
                    break;
                }
                heard.push(t.words("talk words"));
                assert_eq!(t.shared("talking now"), 1.0);
                let choice = t.values("TalkChoice", "words").len();
                if choice > 0 {
                    assert_eq!(t.values("TalkChoice", "words").iter().map(|w| words_of(*w).to_string()).collect::<Vec<_>>(), ["Yes", "No"]);
                    answer.iter().for_each(|key| _ = t.press(&[key], FAR, true).press(&[], FAR, false));
                } else {
                    // The first press shows all letters, and the second one goes on.
                    t.press(&["space"], FAR, true);
                    t.world.write(&mut t.berries, letters, [VIEW; 2]);
                    t.press(&[], FAR, false);
                    t.press(&["space"], FAR, true).press(&["space"], FAR, false).press(&[], FAR, false);
                }
                assert!(i < 11, "it never ends");
            }
            assert_eq!((t.shared("talking now"), t.shared("jumps")), (0.0, 0.0), "the game did not see the keys");
            t.press(&["space"], FAR, true);
            assert_eq!(t.shared("jumps"), 1.0);
            assert_eq!(t.values("TalkBox", "x").len(), 0);
            (heard, t.shared("gold"), t.words("name"))
        };
        let (heard, gold, name) = play(&["enter"], &mut letters);
        assert_eq!((heard.join("|"), gold, name), ("Hello Bo!|Do you want it?|Fine.|Rich!".into(), 15.0, "X".into()));
        let (heard, gold, name) = play(&["down", "enter"], &mut letters);
        assert_eq!((heard.join("|"), gold, name), ("Hello Bo!|Do you want it?|Bye.".into(), 5.0, "Bo".into()));
    }

    #[test]
    fn letters_come_one_after_the_other() {
        let script = "game\n  line = \"One two three\"\n  start\n    make T\nberry T\n  text \"{line}\"\n  size 20\n  wide 90\n  letters 20\n";
        let mut t = Test::new(script);
        let mut letters = Letters::new(Default::default());
        let mut count = |t: &mut Test| {
            t.step(0.1);
            t.world.write(&mut t.berries, &mut letters, [VIEW; 2]);
            let table = t.berries.table(t.world.letters[0].unwrap());
            let mut lines: Vec<bool> = table.column(Y).iter().map(|y| *y < -13.0).collect();
            lines.dedup();
            (table.len(), lines.len())
        };
        assert_eq!(count(&mut t), (0, 0));
        assert_eq!(count(&mut t).0, 2);
        assert_eq!(t.values("T", "ready"), [0.0]);
        (0..6).for_each(|_| _ = count(&mut t));
        assert_eq!((count(&mut t), t.values("T", "ready")), ((11, 2), vec![1.0]));
        let place = t.world.program.find("line").unwrap();
        t.world.ctx.host.shared[place] = number_of("New");
        assert_eq!((count(&mut t).0, count(&mut t).0), (0, 2), "new words begin again");
    }

    #[test]
    fn chosen_keys_stay_after_a_change_of_the_script() {
        let script = "game\n  n = 0\n  keys jump space\n  every frame\n    if key jump\n      n += 1\n    if pressed f\n      ask key jump\n";
        let mut t = Test::new(script);
        for name in ["f", "k"] {
            let i = KEYS.iter().position(|k| *k == name).unwrap();
            (t.world.ctx.host.keys[i], t.world.ctx.host.keys[i + KEYS.len()]) = (1, 1);
            t.step(0.1);
            t.world.ctx.host.keys.fill(0);
        }
        assert_eq!(t.world.saved(), "keys jump k\n");
        let new = Program::new(&[script.replace("+= 1", "+= 2")]).unwrap_or_else(|e| panic!("{}", e.message));
        t.world.replace(new, &mut t.berries, &Default::default(), false);
        t.step(0.1);
        t.world.ctx.host.keys[KEYS.iter().position(|k| *k == "k").unwrap()] = 1;
        t.step(0.1);
        assert_eq!((t.shared("n"), t.world.ctx.host.key_names[0].as_str()), (2.0, "K"));
    }

    #[test]
    fn tracks_move_values_and_leave_the_rest_to_the_script() {
        let mut t = Test::new("game\n  what = 0\n  start\n    make A at 100, 50\n    make B at 0, 0\n      opacity = 0.5\nberry A\n  size 10\n  track \"idle\" y 0 at 0, 10 at 1 straight, 0 at 2 straight\n  \
             track \"hit\" scale 1 at 0, 3 at 1 straight\n  track \"open\" angle 0 at 0, 90 at 1 straight\n  done = 0\n  every frame\n    x += 10 * dt\n    if what == 1\n      animate \"hit\" once\n    if what == 2\n      animate \"open\" stay\n    if what == 3\n      stop animation\n    done = busy\n\
             berry B\n  size 10\n  color 200 100 50 100\n  track \"go\" red 200 at 0, 0 at 1 straight\n  autoplay off\n");
        let kind = t.world.program().kinds[0].clone();
        let see = |t: &Test, name: &str| t.berries.table(t.world.kinds()[0]).column(kind.columns.iter().position(|c| c.0 == name).unwrap())[0];
        let say = |t: &mut Test, what: f32| {
            let place = t.world.program.shared.iter().position(|s| s.0 == "what").unwrap();
            t.world.ctx.host.shared[place] = what;
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} is not {b}");
        t.step(0.1);
        for _ in 0..5 {
            t.step(0.1);
        }
        near(see(&t, "y"), 55.0);
        near(see(&t, "x"), 106.0);
        // Nothing of B plays, and it is half as visible as its kind.
        assert_eq!(t.berries.table(t.world.kinds()[1]).looks()[0].color, [200, 100, 50, 50]);
        say(&mut t, 1.0);
        t.step(0.1);
        say(&mut t, 0.0);
        for _ in 0..5 {
            t.step(0.1);
        }
        near(see(&t, "y"), 50.0);
        near(see(&t, "scale"), 2.0);
        near(see(&t, "busy"), 1.0);
        for _ in 0..5 {
            t.step(0.1);
        }
        // Over: it plays the first one again.
        near(see(&t, "scale"), 1.0);
        near(see(&t, "busy"), 0.0);
        say(&mut t, 2.0);
        t.step(0.1);
        say(&mut t, 0.0);
        for _ in 0..30 {
            t.step(0.1);
        }
        near(see(&t, "angle"), 90.0);
        near(see(&t, "busy"), 0.0);
        say(&mut t, 3.0);
        t.step(0.1);
        near(see(&t, "angle"), 0.0);
        near(see(&t, "y"), 50.0);
    }

    #[test]
    fn clips_and_states_go_on_by_themselves() {
        let program = Program::new(&["game\n  start\n    make A\nberry A\n  picture \"a.png\"\n  frames 4 2\n  states idle run\n  clip \"idle\" 0 speed 1\n  clip \"run\" 4 to 6 speed 10\n  clip \"jump\" 7 3 speed 10\n\
             \u{20} every frame\n    if time > 0.15\n      state = run\n    if state == run\n      animate \"run\"\n    if state == run and lasted > 0.15 and lasted < 0.25\n      animate \"jump\" once\n"]).unwrap_or_else(|e| panic!("{} {}", e.at.line, e.message));
        let pictures = Pictures { files: vec![sheet([4, 2])], ..Default::default() };
        let mut berries = Berries::default();
        let mut world = World::new(program, &mut berries, &pictures, 1);
        let mut frames = Vec::new();
        for _ in 0..9 {
            world.step(&mut berries, 0.1);
            let table = berries.table(world.kinds[0]);
            let get = |name: &str| table.column(world.program.kinds[0].columns.iter().position(|c| c.0 == name).unwrap())[0];
            frames.push((get("frame"), get("busy")));
        }
        assert_eq!(frames, [(0.0, 0.0), (4.0, 0.0), (5.0, 0.0), (6.0, 0.0), (7.0, 1.0), (3.0, 1.0), (4.0, 0.0), (5.0, 0.0), (6.0, 0.0)]);
    }

    #[test]
    fn a_menu_works_with_keys_and_mouse() {
        let mut t = Test::new(
            "game\n  start\n    make A at 0, 100\n    make B at 0, 0\n    make B at 200, 0\nberry A\n  square\n  size 100 40\n  choice\n  label \"Start\"\n  n = 0\n  every frame\n    if clicked\n      n += 1\n\
             berry B\n  square\n  size 100 40\n  choice\n"
                .replace("  square\n", "").as_str(),
        );
        let key = |name: &str| KEYS.iter().position(|k| *k == name).unwrap() + KEYS.len();
        t.step(0.1);
        assert_eq!((t.values("A", "chosen"), t.values("B", "chosen")), (vec![1.0], vec![0.0, 0.0]));
        t.world.ctx.host.keys[key("enter")] = 1;
        t.step(0.1);
        assert_eq!(t.values("A", "n"), [1.0]);
        t.world.ctx.host.keys = [0; KEYS.len() * 2];
        t.world.ctx.host.keys[key("down")] = 1;
        t.step(0.1);
        assert_eq!((t.values("A", "chosen"), t.values("B", "chosen")), (vec![0.0], vec![1.0, 0.0]));
        t.world.ctx.host.keys = [0; KEYS.len() * 2];
        t.world.ctx.host.keys[key("right")] = 1;
        t.step(0.1);
        assert_eq!(t.values("B", "chosen"), [0.0, 1.0]);
        t.world.ctx.host.keys = [0; KEYS.len() * 2];
        t.world.point(Vec2::new(960.0, 640.0), Vec2::new(480.0, 220.0), 0.0);
        t.step(0.1);
        assert_eq!(t.values("A", "chosen"), [1.0]);
    }

    #[test]
    fn an_endless_world_is_only_there_around_the_camera() {
        let mut t = Test::new(
            "game\n  camera Player\n  start\n    make Player\n  every area 1000 1000\n    make Tree at area.x + random(-400, 400), area.y\nberry Player\nberry Tree\n",
        );
        for _ in 0..3 {
            t.step(0.1);
        }
        let first = t.values("Tree", "x");
        assert!((9..=16).contains(&first.len()), "{}", first.len());
        let x = |t: &Test| t.world.program.kinds[0].columns.iter().position(|c| c.0 == t.world.program.kinds[0].columns[0].0).unwrap();
        for way in 1..=40 {
            let column = x(&t);
            let player = t.world.kinds[0];
            t.berries.table_mut(player).column_mut(column)[0] = way as f32 * 500.0;
            for _ in 0..40 {
                t.step(0.1);
            }
            assert!(t.values("Tree", "x").len() <= 30);
        }
        assert!(t.values("Tree", "x").iter().all(|x| *x > 15000.0));
        let column = x(&t);
        let player = t.world.kinds[0];
        t.berries.table_mut(player).column_mut(column)[0] = 0.0;
        for _ in 0..200 {
            t.step(0.1);
        }
        let again = t.values("Tree", "x");
        assert!(first.iter().all(|x| again.contains(x)), "{first:?} {again:?}");
        assert_eq!(t.values("Player", "x").len(), 1);
    }

    #[test]
    fn values_glide_and_land_exactly() {
        let mut t = Test::new(
            "game\n  start\n    make A at 0, 0\n    make B\nberry A\n  start\n    glide x to 100 in 1 straight\n    glide angle to 90 in 0.5\n\
             berry B\n  high = 0\n  every frame\n    glide high to 10 in 0.4 bounce\n",
        );
        t.step(0.25);
        assert!((t.values("A", "x")[0] - 25.0).abs() < 0.01 && (t.values("A", "angle")[0] - 45.0).abs() < 0.01);
        for _ in 0..8 {
            t.step(0.1);
        }
        assert_eq!((t.values("A", "angle")[0], t.values("B", "high")[0]), (90.0, 10.0));
        t.step(0.1);
        assert_eq!(t.values("A", "x"), [100.0]);
    }

    #[test]
    fn a_pause_stops_everything_but_the_menu() {
        let mut t = Test::new(
            "game\n  n = 0\n  start\n    make A\n    make Menu\n  every frame\n    n += 1\n    if n == 2\n      paused = 1\n    if n == 5\n      paused = 0\n\
             berry A\n  every frame\n    x += 1\nberry Menu\n  fixed top right\n  always\n  every frame\n    y += 0\n    angle += 1\n",
        );
        for _ in 0..4 {
            t.step(0.1);
        }
        assert_eq!((t.values("A", "x")[0], t.values("Menu", "angle")[0]), (2.0, 4.0));
        for _ in 0..3 {
            t.step(0.1);
        }
        assert_eq!((t.values("A", "x")[0], t.values("Menu", "angle")[0]), (4.0, 7.0));
        // A wider window: the menu goes out to its corner.
        assert_eq!(t.values("Menu", "x"), [0.0]);
        t.world.point(Vec2::new(1920.0, 640.0), Vec2::ZERO, 0.0);
        t.step(0.1);
        assert_eq!((t.values("Menu", "x")[0], t.values("Menu", "y")[0]), (480.0, 0.0));
    }

    #[test]
    fn groups_of_sounds_have_their_own_volume() {
        // The game part comes last on purpose.
        let mut t = Test::new("berry Bar\n  slider music.volume 0 to 1\n\nberry Voice\n  every frame\n    play coin volume 0.5 in voices\n    play jump\n    voices.volume -= 0.25\n\ngame\n  music.volume 0.8\n  voices.volume 0.5\n  save music.volume voices.volume\n  start\n    make Bar at 0, 0\n    make Voice at 0, 0\n    glide sound.volume to 0 in 1\n");
        t.step(0.5);
        let played: Vec<f32> = t.world.ctx.host.played.iter().map(|p| p.1).collect();
        assert_eq!(played, [0.25, 1.0]);
        let [music, sounds] = t.world.volumes();
        assert!(music == 0.8 && sounds > 0.0 && sounds < 1.0, "{sounds}");
        t.step(0.6);
        assert_eq!(t.world.volumes()[1], 0.0);
        let saved = t.world.saved();
        assert!(saved.contains("volume music 0.8") && saved.contains("volume voices 0"), "{saved}");
        t.world.use_saved("volume music 0.3\n");
        assert_eq!(t.world.volumes()[0], 0.3);

        let wrong = |script: &str| Program::new(&[script]).err().expect("has a mistake").message;
        assert!(wrong("game\n  start\n    play coin in voices\n").contains("Under \"game\", write: voices.volume 1"));
        assert!(wrong("game\n  voices.volume 1\n  start\n    play coin in voises\n").contains("voices"));
        assert!(wrong("game\n  save voices.volume\n").contains("no group of sounds"));
        assert!(wrong("game\n  music.volume -1\n").contains("silent"));
    }

    #[test]
    fn what_takes_the_time_is_found() {
        let mut t = Test::new("game\n  n = 0\n  start\n    make Slow at 0, 0\n    make Quick at 0, 0\n\nberry Quick\n  every frame\n    x += 1\n\nberry Slow\n  every frame\n    repeat 200000\n      n += random(0, 1)\n");
        t.step(0.1);
        assert!(t.world.costs.borrow().is_none(), "nobody looks, so nothing is measured");
        let program = t.world.program().clone();
        t.world.costs.replace(Some(Costs::new(&program)));
        t.step(0.1).step(0.1);
        let found = t.world.costs.get_mut().as_mut().unwrap().take(&program, 3);
        assert_eq!((found[0].who.as_str(), found[0].what.as_str()), ("Slow", "every frame"), "{found:?}");
        assert!(found[0].line().contains(" ms  Slow: every frame"));
        assert!(t.world.costs.get_mut().as_mut().unwrap().take(&program, 3).is_empty(), "it begins again");
    }

    #[test]
    fn a_coin_is_counted_once_even_with_two_players_on_it() {
        let mut t = Test::new(
            "game\n  score = 0\n  start\n    make Player\n    make Player\n    make Coin\n\
             berry Player\n  touch Coin\n    score += 1\n    remove other\nberry Coin\n  touch Player\n    score += 100\n",
        );
        t.step(0.1);
        assert_eq!(t.shared("score"), 1.0);
        assert!(t.values("Coin", "x").is_empty());
        assert_eq!(t.values("Player", "x").len(), 2);
    }

    #[test]
    fn berries_of_one_kind_both_get_their_turn() {
        let mut t = Test::new(
            "game\n  start\n    make A\n      x = 1\n    make A\n      x = 2\nberry A\n  met = 0\n  touch A\n    met += other.x\n",
        );
        t.step(0.1);
        assert_eq!(t.values("A", "met"), [2.0, 1.0]);
    }

    #[test]
    fn new_berries_start_once_and_can_make_others() {
        let mut t = Test::new(
            "game\n  start\n    make Tree\nberry Tree\n  start\n    repeat 3\n      make Apple\n        x = x + 5\n\
             berry Apple\n  old = 0\n  start\n    old += 1\n    y = count(Tree)\n",
        );
        t.step(0.1).step(0.1);
        assert_eq!(t.values("Apple", "old"), [1.0; 3]);
        assert_eq!(t.values("Apple", "x"), [5.0; 3]);
        assert_eq!(t.values("Apple", "y"), [1.0; 3]);
    }

    #[test]
    fn a_berry_that_makes_itself_forever_is_stopped() {
        let mut t = Test::new("game\n  start\n    make A\nberry A\n  start\n    repeat 10\n      make A\n");
        t.step(0.1);
        assert!(t.world.problem.is_some());
        let mut t = Test::new("game\n  start\n    repeat 5000000\n      make A\nberry A\n");
        t.step(0.1);
        assert!(t.world.problem.is_some());
    }

    #[test]
    fn maps_become_normal_berries() {
        let program = Program::new(&[
            "game\n  tile \"#\" Wall\n  tile \"b\" Ball 2 1\n  tile \"c\" Ball\n  a = 100\n  start\n    make Wall at 7, 7\n    map 10 at a, 50\n      \"#.b\"\n      \"#c\"\n\
             berry Wall\n  worth = 3\n  start\n    worth += 1\n\
             berry Ball\n  picture \"ball.png\"\n  frames 4 2\n",
        ]);
        let pictures = Pictures { files: vec![sheet([4, 2])], ..Default::default() };
        let mut berries = Berries::default();
        let mut t = Test { world: World::new(program.unwrap(), &mut berries, &pictures, 7), berries };
        t.step(0.1);
        assert_eq!((t.values("Wall", "x"), t.values("Wall", "y")), (vec![7.0, 105.0, 105.0], vec![7.0, 45.0, 35.0]));
        assert_eq!(t.values("Wall", "worth"), [4.0; 3], "each one runs its start");
        assert_eq!((t.values("Ball", "x"), t.values("Ball", "y")), (vec![125.0, 115.0], vec![45.0, 35.0]));
        // The first one shows one picture of the sheet, the other one is animated as always.
        assert_eq!((t.values("Ball", "row"), t.values("Ball", "animate")), (vec![1.0, 0.0], vec![0.0, 10.0]));
        assert_eq!(t.values("Ball", "frame")[0], 2.0);
    }

    #[test]
    fn maps_come_and_go_with_their_level() {
        let mut t = Test::new(
            "game\n  tile \"#\" Wall\n  start\n    map 10\n      \"#\"\nlevel One\n  map 10\n    \"##\"\n  next level\nlevel Two\n  map 10\n    \"###\"\n\
             berry Wall\n",
        );
        t.step(0.1);
        let mut places = t.values("Wall", "x");
        places.sort_by(f32::total_cmp);
        assert_eq!(places, [5.0, 5.0, 15.0, 25.0]);
    }

    #[test]
    fn tiles_that_stand_still_change_when_a_script_says_so() {
        let game = |more: &str| {
            let text = format!("game\n  tile \"b\" Ball 2\n  start\n    map 10\n      \"bb\"\n  every frame\n    if time > 0.25 and time < 0.35\n      make Ball at 5, 5\nberry Ball\n  picture \"ball.png\"\n  frames 4 2\n{more}");
            let pictures = Pictures { files: vec![sheet([4, 2])], ..Default::default() };
            let mut berries = Berries::default();
            Test { world: World::new(Program::new(&[&text]).unwrap(), &mut berries, &pictures, 7), berries }
        };
        let parts = sheet([4, 2]).frames.parts.clone();
        let shown = |t: &Test| t.berries.table(t.world.kinds[0]).looks().iter().map(|l| l.uv).collect::<Vec<_>>();
        let mut t = game("");
        t.step(0.1).step(0.1);
        assert_eq!(shown(&t), [parts[2], parts[2]]);
        // A new one that is animated.
        t.step(0.1).step(0.1);
        assert_eq!(t.values("Ball", "x").len(), 3);
        assert_eq!((shown(&t)[0], shown(&t)[2] == parts[0]), (parts[2], false));
        let mut t = game("  every frame\n    if time > 0.15\n      frame = 1\n      row = 1\n");
        t.step(0.1);
        assert_eq!(shown(&t)[0], parts[2]);
        t.step(0.1);
        assert_eq!(shown(&t)[0], parts[5]);
    }

    #[test]
    fn pieces_work_while_playing() {
        let mut t = Test::new(
            "game\n  n = 0\n  start\n    make Player\n    make Bee\n    make Bug\n    make Cat\n  every frame\n    n = count(Enemy)\n\
             piece Enemy\n  hurt = 1\n  every frame\n    hurt *= 2\nberry Bee\n  use Enemy\n  every frame\n    hurt += 1\nberry Bug\n  use Enemy\nberry Cat\n\
             berry Player\n  life = 10\n  touch Enemy\n    life -= other.hurt\n    remove other\n",
        );
        t.step(0.1).step(0.1);
        assert_eq!(t.values("Player", "life"), [5.0], "3 from the bee and 2 from the bug");
        assert_eq!((t.shared("n"), t.values("Cat", "x").len()), (0.0, 1));
    }

    /// Run it alone, with --ignored and --nocapture.
    #[test]
    #[ignore]
    fn how_fast_big_maps_are() {
        let row = |y: usize| (0..350).map(|x| if (x + y * 7) % 11 == 0 { "." } else { "#" }).collect::<String>();
        let rows: String = (0..315).map(|y| format!("      \"{}\"\n", row(y))).collect();
        for (name, wall, more) in [
            ("only pictures", "", ""),
            ("edges", "  picture \"a.png\"\n  frames 4 4\n", ""),
            ("all animated", "  picture \"a.png\"\n  frames 4 4\n", ""),
            ("solid, nothing with physics", "  solid\n", ""),
            ("solid, 1 player with physics, no touch", "  solid\n", "    make Player at 0, 100\n"),
            ("solid, 1 player with physics", "  solid\n", "    make Player at 0, 100\n"),
        ] {
            let text = format!(
                "game\n  tile \"#\" Wall\n  start\n{more}    map 32 at -3200, 3200\n{rows}berry Wall\n  picture square\n  size 32\n{wall}berry Player\n  physics\n  touch Wall\n    x += 0\n"
            );
            let text = if more.is_empty() { text.replace("  physics\n", "") } else { text };
            let text = if name == "edges" { text.replace("\"#\" Wall", "\"#\" Wall edges") } else { text };
            let text = if name.ends_with("touch") { text.replace("  touch Wall\n    x += 0\n", "") } else { text };
            let start = std::time::Instant::now();
            let program = Program::new(&[&text]).unwrap();
            let read = start.elapsed();
            let mut berries = Berries::default();
            let pictures = Pictures { files: vec![sheet([4, 4])], ..Default::default() };
            let mut world = World::new(program, &mut berries, &pictures, 1);
            let start = std::time::Instant::now();
            world.step(&mut berries, 1.0 / 60.0);
            berries.tidy();
            let first = start.elapsed();
            let start = std::time::Instant::now();
            for _ in 0..200 {
                world.step(&mut berries, 1.0 / 60.0);
                berries.tidy();
            }
            let each = start.elapsed() / 200;
            let count = berries.table(world.kinds[0]).len();
            println!("{name}: {count} tiles, read and compiled in {read:?}, first frame {first:?}, then {each:?} each");
        }
    }

    #[test]
    fn timers_and_remove_all_work() {
        let mut t = Test::new(
            "game\n  ticks = 0\n  every 0.5 seconds\n    ticks += 1\n    make A\n    if ticks == 3\n      remove all A\nberry A\n",
        );
        for _ in 0..8 {
            t.step(0.25);
        }
        // Made at 1, 2, 3, 4. The third turn removed the first two, then added its own.
        assert_eq!(t.shared("ticks"), 4.0);
        assert_eq!(t.values("A", "x").len(), 2);
    }

    #[test]
    fn saving_a_change_keeps_the_game_going() {
        let script = "game\n  score = 5\n  lives = 3\n  start\n    score = 9\n    lives = 1\n    make A\n      x = 7\n\
                      berry A\n  speed = 1\n  every frame\n    x += speed\n";
        let mut t = Test::new(script);
        t.step(0.1);
        let changed = script.replace("speed = 1", "extra = 4\n  speed = 100").replace("lives = 3", "lives = 8");
        t.world.replace(Program::new(&[changed]).unwrap(), &mut t.berries, &Default::default(), true);
        t.step(0.1);
        assert_eq!(t.values("A", "x"), [108.0], "place kept, new speed used");
        assert_eq!(t.values("A", "extra"), [4.0]);
        assert_eq!((t.shared("score"), t.shared("lives")), (9.0, 8.0));
    }

    /// A made up picture with frames of 4 x 4 pixels.
    fn sheet([columns, rows]: [u32; 2]) -> Sheet {
        let (width, height) = (columns * 4, rows * 4);
        let picture = boltberry::Picture { width, height, rgba: vec![255; (width * height * 4) as usize] };
        Sheet { texture: Default::default(), frames: Arc::new(picture.frames(columns, rows).unwrap()) }
    }

    #[test]
    fn animations_play_turn_and_stop() {
        let script = "game\n  start\n    make A\n    make A\n      animate = 0\n      frame = 5\n      flip = 1\n    make A\n      row = 1\n\
             berry A\n  picture \"a.png\"\n  frames 4 2\nberry B\n  flip = 1\n";
        let program = Program::new(&[script]).unwrap();
        let pictures = Pictures { files: vec![sheet([4, 2])], ..Default::default() };
        let parts = pictures.files[0].frames.parts.clone();
        let mut berries = Berries::default();
        let mut t = Test { world: World::new(program, &mut berries, &pictures, 7), berries };
        let shown = |t: &Test| t.berries.table(t.world.kinds[0]).looks().iter().map(|l| l.uv).collect::<Vec<_>>();
        let mut turned = parts[5];
        turned.swap(0, 2);
        for (dt, frame) in [(0.05, 0), (0.1, 1), (0.1, 2), (0.1, 3), (0.1, 0), (0.1, 1)] {
            t.step(dt);
            assert_eq!(shown(&t), [parts[frame], turned, parts[4 + frame]]);
        }
        t.berries.add(t.world.kinds[1], 0.0, 0.0);
        t.step(0.1);
        assert_eq!(t.berries.table(t.world.kinds[1]).looks()[0].uv, [u16::MAX, 0, 0, u16::MAX]);
    }

    #[test]
    fn texts_follow_their_berry_and_values() {
        let mut t = Test::new(
            "game\n  n = 5\n  start\n    make Points\n      amount = 12\n      x = 100\n    make Points\n      x = -100\n\
             berry Points\n  text \"+{amount} {n}\"\n  layer 4\n  amount = 0\n  every frame\n    x += 10\n    if amount == 0\n      remove me\n",
        );
        let mut letters = Letters::new(Default::default());
        for frame in 1..4 {
            t.world.step(&mut t.berries, 0.1);
            t.world.write(&mut t.berries, &mut letters, [VIEW; 2]);
            t.berries.tidy();
            let shown = t.berries.table(t.world.letters[0].unwrap());
            // "+12 5" of the first one. The second one is already leaving.
            assert_eq!(shown.len(), 4);
            assert_eq!(shown.column(Z), [4.0; 4]);
            let x = shown.column(X);
            let middle = (x[0] + x[3]) * 0.5;
            assert!((middle - (100.0 + frame as f32 * 10.0)).abs() < 4.0, "{middle}");
        }
    }

    #[test]
    fn a_changed_start_starts_the_game_again() {
        let script = "game\n  score = 5\n  start\n    score += 1\n";
        let mut t = Test::new(script);
        t.step(0.1);
        let changed = Program::new(&[format!("{script}    make A\nberry A\n")]).unwrap();
        t.world.replace(changed, &mut t.berries, &Default::default(), true);
        t.step(0.1);
        assert_eq!((t.shared("score"), t.values("A", "x").len()), (6.0, 1));
    }

    #[test]
    fn the_engine_has_every_ready_made_sound() {
        assert_eq!(boltberry::SOUNDS, boltberry_script::SOUNDS);
    }

    /// A long wall between the two, with the only way around its upper end.
    fn chase_around_a_wall(more: &str) -> Test {
        let script = format!(
            "game\n  start\n    make Player at 200, 0\n    make Ghost at -200, 0\n    make Wall at 0, -100\n\
             berry Player\n  size 20\nberry Wall\n  picture square\n  size 20 500\n  solid\n\
             berry Ghost\n  size 30\n  chase Player\n  speed = 200\n  caught = 0\n{more}  touch Player\n    caught = 1\n",
        );
        Test::new(&script)
    }

    #[test]
    fn chasing_goes_around_walls() {
        for more in ["", "  physics\n  gravity 0\n"] {
            let mut t = chase_around_a_wall(more);
            let mut highest = 0.0f32;
            for i in 0..300 {
                t.step(1.0 / 60.0);
                let (x, y) = (t.values("Ghost", "x")[0], t.values("Ghost", "y")[0]);
                highest = highest.max(y);
                // The wall reaches from x -10 to 10 and up to y 150. The ghost is 13.5 or more wide.
                assert!(x.abs() > 18.0 || y > 155.0, "{more:?}: inside of the wall at {x}, {y} in step {i}");
            }
            assert_eq!(t.values("Ghost", "caught"), [1.0], "{more:?}: {:?} {highest}", t.values("Ghost", "x"));
            assert!((155.0..230.0).contains(&highest), "{more:?}: {highest}");
        }
    }

    #[test]
    fn chasing_ends_when_nobody_is_there() {
        let mut t = chase_around_a_wall("  physics\n  gravity 0\n");
        t.step(1.0 / 60.0);
        assert!(t.values("Ghost", "vx")[0] != 0.0 || t.values("Ghost", "vy")[0] != 0.0);
        let player = t.world.kinds()[0];
        t.berries.table_mut(player).clear();
        t.step(1.0 / 60.0);
        assert_eq!((t.values("Ghost", "vx")[0], t.values("Ghost", "vy")[0]), (0.0, 0.0));
    }

    #[test]
    fn a_player_can_jump_on_the_ground() {
        let mut t = Test::new(
            "game\n  start\n    make Player at 0, 0\n    make Ground at 0, -100\n\
             berry Player\n  size 40\n  physics\n  landed = 0\n  every frame\n    if pressed space and ground\n      vy = 400\n\
             \x20 touch Ground\n    landed += 1\nberry Ground\n  picture square\n  size 400 20\n  solid\n",
        );
        let space = boltberry_script::KEYS.iter().position(|k| *k == "space").unwrap() + boltberry_script::KEYS.len();
        for _ in 0..60 {
            t.step(1.0 / 60.0);
        }
        assert!((t.values("Player", "y")[0] + 70.8).abs() < 0.1, "{}", t.values("Player", "y")[0]);
        let landed = t.values("Player", "landed")[0];
        t.step(1.0 / 60.0);
        assert_eq!(t.values("Player", "landed"), [landed + 1.0], "standing on it is touching it, in every frame");
        t.world.ctx.host.keys[space] = 1;
        t.step(1.0 / 60.0);
        t.world.ctx.host.keys[space] = 0;
        let mut highest = -100.0f32;
        for _ in 0..60 {
            t.step(1.0 / 60.0);
            highest = highest.max(t.values("Player", "y")[0]);
        }
        // Half of 400 * 400 / 900 above the ground.
        assert!((highest - 18.0).abs() < 5.0, "{highest}");
        assert_eq!(t.values("Player", "ground"), [1.0]);
    }

    #[test]
    fn levels_take_their_berries_away_again() {
        let mut t = Test::new(
            "game\n  score = 0\n  best = 0\n  save best\n  start\n    make Score\n  every frame\n    if key a\n      next level\n\
             \x20   if key b\n      restart game\n    if key c\n      go to Big\n    score += 1\n    best = max(best, score)\n\
             level One\n  make Coin at 1, 0\nlevel Big\n  repeat 3\n    make Coin at 2, level\n\
             berry Coin\nberry Score\n  every frame\n    if key d\n      make Coin\n",
        );
        let key = |t: &mut Test, name: &str| {
            let at = boltberry_script::KEYS.iter().position(|k| *k == name).unwrap();
            t.world.ctx.host.keys[at] = 1;
            t.step(0.1);
            t.world.ctx.host.keys[at] = 0;
            (t.values("Coin", "x"), t.values("Score", "x").len())
        };
        t.step(0.1);
        assert_eq!(t.values("Coin", "x"), [1.0]);
        assert_eq!(key(&mut t, "d").0, [1.0, 0.0]);
        assert_eq!(key(&mut t, "a"), (vec![2.0; 3], 1));
        assert_eq!(t.values("Coin", "y"), [2.0; 3]);
        // After the last one comes the first one.
        assert_eq!(key(&mut t, "a"), (vec![1.0], 1));
        assert_eq!(key(&mut t, "c"), (vec![2.0; 3], 1));
        assert_eq!((t.shared("score"), t.shared("best")), (5.0, 5.0));
        assert_eq!(key(&mut t, "b"), (vec![1.0], 1));
        assert_eq!((t.shared("score"), t.shared("best")), (0.0, 6.0), "only saved values stay");
        assert_eq!(t.world.saved(), "best 6\n");
        t.world.use_saved("best 40\nscore 9\nbest x\n\nother 3\n");
        assert_eq!((t.shared("score"), t.shared("best")), (0.0, 40.0));
    }

    #[test]
    fn a_changed_level_goes_on_in_that_level() {
        let script = "game\n  start\n    let a = 1\nlevel A\nlevel B\n  make Coin\nberry Coin\n";
        let mut t = Test::new(&script.replace("let a = 1", "go to B"));
        t.step(0.1);
        assert_eq!(t.values("Coin", "x"), [0.0]);
        let changed = Program::new(&[format!("{script}level C\n").replace("make Coin", "make Coin at 7, 7")]).unwrap();
        t.world.replace(changed, &mut t.berries, &Default::default(), true);
        t.step(0.1);
        assert_eq!(t.values("Coin", "x"), [7.0]);
    }

    #[test]
    fn levels_without_an_end_are_noticed() {
        let mut t = Test::new("game\n  start\n    let a = 1\nlevel A\n  next level\nlevel B\n  next level\n");
        t.step(0.1);
        assert!(t.world.problem.as_ref().is_some_and(|p| p.contains("levels")));
    }

    #[test]
    fn the_camera_follows_and_stays_in_the_world() {
        let mut t = Test::new(
            "game\n  size 200 100\n  camera A\n  world 1000 100\n  start\n    make A at 100, 20\n    make B\n\
             \x20 every frame\n    camera.zoom = 2\nberry A\n  size 20\n  hit = 0\n  every frame\n    if clicked\n      hit = 1\n\
             berry B\n  fixed\n  size 20\n  hit = 0\n  every frame\n    if clicked\n      hit += 1\n",
        );
        let window = Vec2::new(400.0, 200.0);
        t.world.point(window, window * 0.5, 0.0);
        t.step(0.1);
        assert_eq!((t.world.eye, t.world.zoom), (Vec2::new(100.0, 20.0), 2.0), "it begins at its berry");
        assert_eq!(t.world.views(window)[0].width, 100.0);
        // The middle of the window is over both now.
        let mouse = boltberry_script::KEYS.iter().position(|k| *k == "mouse").unwrap() + boltberry_script::KEYS.len();
        t.world.ctx.host.keys[mouse] = 1;
        t.world.point(window, window * 0.5, 0.0);
        t.step(0.1);
        assert_eq!((t.values("A", "hit"), t.values("B", "hit")), (vec![1.0], vec![1.0]));
        // 30 pixels to the right are 7.5 in the world, but 15 on the screen.
        t.berries.table_mut(t.world.kinds[0]).column_mut(X)[0] = 100.0;
        t.world.point(window, window * 0.5 + Vec2::new(30.0, 0.0), 0.0);
        let before = t.values("B", "hit");
        t.step(0.1);
        assert_eq!(t.values("B", "hit"), before);
        t.berries.table_mut(t.world.kinds[0]).column_mut(X)[0] = 5000.0;
        for _ in 0..100 {
            t.step(0.1);
        }
        assert_eq!(t.world.eye, Vec2::new(450.0, 20.0), "it shows nothing outside of the world");
    }

    #[test]
    fn more_cameras_follow_their_own_berries() {
        let mut t = Test::new(
            "game\n  size 200 100\n  world 2000 400\n  start\n    make A at -300, 0\n    make B at 400, 0\n    make Left\n    make Right\n    make Map at 70, 30\n    make M at 0, 0\n\
             berry A\n  every frame\n    x += 100 * dt\nberry B\n  size 20\n  hit = 0\n  every frame\n    if clicked\n      hit += 1\n\
             berry M\n  seen Map\nberry Left\n  camera A\n  fills left\nberry Right\n  camera B\n  fills right\nberry Map\n  camera world\n  fixed\n  size 40 8\n",
        );
        let window = Vec2::new(400.0, 200.0);
        t.world.point(window, window * 0.5, 0.0);
        t.step(0.1);
        let eyes: Vec<Vec2> = t.world.far_eyes().iter().map(|e| e.0).collect();
        assert_eq!(eyes[1..], [Vec2::new(400.0, 0.0), Vec2::ZERO]);
        assert!((eyes[0].x + 290.0).abs() < 0.01, "it begins at its berry: {}", eyes[0]);
        // Together they fill the window, whatever form it has.
        assert!(t.world.is_covered());
        let insets = t.world.insets(window, Vec2::ZERO, |_| Some(TextureId::default()));
        assert_eq!(insets.iter().map(|i| i.size).collect::<Vec<_>>(), [[200, 200], [200, 200], [80, 16]]);
        // The mark is only on the map, and the game itself shows nothing of the world.
        let mark = t.world.kinds()[2];
        assert!(insets[0].hidden.contains(&mark) && !insets[2].hidden.contains(&mark));
        let unseen = t.world.unseen();
        assert!(unseen.contains(&t.world.kinds()[0]) && !unseen.contains(&t.world.kinds()[3]));
        // The middle of the right half shows B, so a click there is on B.
        let mouse = boltberry_script::KEYS.iter().position(|k| *k == "mouse").unwrap() + boltberry_script::KEYS.len();
        t.world.ctx.host.keys[mouse] = 1;
        t.world.point(window, Vec2::new(300.0, 100.0), 0.0);
        t.step(0.1);
        assert_eq!(t.values("B", "hit"), [1.0]);
        t.world.point(window, Vec2::new(100.0, 100.0), 0.0);
        t.step(0.1);
        assert_eq!(t.values("B", "hit"), [1.0], "the left half shows another place");
    }

    #[test]
    fn a_camera_of_a_berry_can_be_moved_by_its_script() {
        let mut t = Test::new(
            "game\n  size 200 100\n  start\n    make Tv at 50, 0\nberry Tv\n  camera 500 20\n  camera.zoom 2\n  size 40 20\n  every frame\n    camera.x += 10\n    glide camera.angle to 90 in 0.1\n",
        );
        t.step(0.1);
        t.step(0.1);
        let far = t.world.far_eyes()[0];
        assert_eq!(far.0, Vec2::new(520.0, 20.0));
        assert!((far.1 - Vec2::new(10.0, 5.0).length()).abs() < 0.001);
        assert!(!t.world.is_covered() && t.world.eye == Vec2::ZERO);
        assert_eq!(t.world.insets(Vec2::new(400.0, 200.0), Vec2::ZERO, |_| Some(TextureId::default()))[0].size, [80, 40]);
    }

    /// A game of 200 x 100 with this in its game part, and an A at 0, 0 that goes `vx` to the side.
    fn filmed(game: &str) -> Test {
        let mut t = Test::new(&format!("game\n  size 200 100\n{game}\n  start\n    make A\n    make B at 0, 0\nberry A\n  vx = 0\n  every frame\n    x += vx * dt\nberry B\n"));
        t.step(0.1);
        t
    }

    fn put(t: &mut Test, kind: usize, x: f32) {
        t.berries.table_mut(t.world.kinds[kind]).column_mut(X)[0] = x;
    }

    #[test]
    fn the_camera_can_follow_in_many_ways() {
        // It starts with its offset, and is there sooner with more speed.
        let mut t = filmed("  camera A\n  camera.offset 10 -5\n  camera.speed 2");
        t.step(0.1);
        assert_eq!(t.world.eye, Vec2::new(10.0, -5.0));
        put(&mut t, 0, 100.0);
        t.step(0.1);
        assert!((t.world.eye.x - (10.0 + 100.0 * (1.0 - (-0.2f32).exp()))).abs() < 0.01, "{}", t.world.eye);

        // Nothing moves while it stays in its room, and then only as far as it must.
        let mut t = filmed("  camera A\n  camera.room 80 40\n  camera.speed 1000");
        t.step(0.1);
        put(&mut t, 0, 39.0);
        t.step(0.1);
        assert_eq!(t.world.eye.x, 0.0);
        put(&mut t, 0, 60.0);
        t.step(0.1);
        assert_eq!(t.world.eye.x, 20.0);

        // It looks to where A will be in half a second, and back when A stands still.
        let mut t = filmed("  camera A\n  camera.ahead 0.5\n  camera.speed 1000");
        t.step(0.02);
        t.berries.table_mut(t.world.kinds[0]).column_mut(4)[0] = 100.0;
        for _ in 0..200 {
            t.step(0.02);
        }
        let ahead = t.world.eye.x - t.values("A", "x")[0];
        assert!((ahead - 50.0).abs() < 0.5, "{ahead}");
        t.berries.table_mut(t.world.kinds[0]).column_mut(4)[0] = 0.0;
        for _ in 0..200 {
            t.step(0.02);
        }
        assert!((t.world.eye.x - t.values("A", "x")[0]).abs() < 0.5);

        // One screen, and then the next one.
        let mut t = filmed("  camera A\n  camera.screens 200 100\n  camera.speed 1000");
        for (x, eye) in [(99.0, 0.0), (101.0, 200.0), (-120.0, -200.0)] {
            put(&mut t, 0, x);
            t.step(0.1);
            assert_eq!(t.world.eye.x, eye);
        }
    }

    #[test]
    fn the_camera_keeps_everybody_in_the_picture() {
        let mut t = filmed("  camera A B\n  camera.fit 20\n  camera.speed 1000");
        t.step(0.1);
        assert_eq!(t.world.zoom, 1.0, "it never comes closer than normal");
        put(&mut t, 1, 360.0);
        t.step(0.1);
        assert_eq!((t.world.eye.x, t.world.zoom), (180.0, 0.5));
        // Without `fit` it only looks between them.
        let mut t = filmed("  camera A B\n  camera.speed 1000");
        put(&mut t, 1, 360.0);
        t.step(0.1);
        assert_eq!((t.world.eye.x, t.world.zoom), (180.0, 1.0));
    }

    #[test]
    fn the_camera_turns_and_glides() {
        let mut t = Test::new("game\n  size 200 100\n  start\n    glide camera.zoom to 2 in 1 straight\n    camera.angle = 90\n    glide open to 1 in 0.5\n  open = 0\n  at = 0\n  every frame\n    at = mouse.y\n");
        for _ in 0..5 {
            t.step(0.1);
        }
        assert!((t.world.zoom - 1.5).abs() < 0.001 && t.world.turn == 90.0, "{}", t.world.zoom);
        assert_eq!(t.shared("open"), 1.0);
        for _ in 0..6 {
            t.step(0.1);
        }
        assert_eq!(t.world.zoom, 2.0);
        // What is on the right of the screen is above the middle of the world.
        let window = Vec2::new(200.0, 100.0);
        t.world.point(window, Vec2::new(140.0, 50.0), 0.0);
        t.step(0.1);
        assert!((t.shared("at") - 20.0).abs() < 0.001, "{}", t.shared("at"));
        // A turned window is as wide as it was high.
        assert!(t.world.half().distance(Vec2::new(25.0, 50.0)) < 0.001);
    }

    #[test]
    fn scripts_do_the_same_on_all_cores() {
        let run = |alone: bool| {
            let mut t = Test::new(
                "game\n  wind = 3\n  start\n    repeat 50003\n      make Leaf at random(-400, 400), random(-200, 400)\n        speed = random(1, 90)\n\
                 berry Leaf\n  speed = 1\n  every frame\n    angle += speed * dt\n    x += sin(angle) * wind + cos(y * 0.01)\n    y -= speed * dt * 4\n    if y < -220 and speed > 20\n      remove me\n    if key left\n      x += 5\n",
            );
            t.world.ctx.host.keys[boltberry_script::KEYS.iter().position(|k| *k == "left").unwrap()] = 1;
            assert!(t.world.program.blocks.iter().any(|b| b.wide && b.work * 45_000 > WORTH_IT), "too little work to test it");
            for _ in 0..20 {
                if alone { cores::alone(|| { t.step(0.02); }) } else { t.step(0.02); }
            }
            let table = t.berries.table(t.world.kinds[0]);
            (table.len(), (0..table.width()).flat_map(|c| table.column(c).iter().map(|v| v.to_bits())).collect::<Vec<_>>())
        };
        let (one, all) = (run(true), run(false));
        assert!(one.0 > 40_000 && one.0 < 50_000 && one == all);
    }

    #[test]
    fn far_layers_are_clicked_where_they_are_seen() {
        let mut t = Test::new("game\n  size 200 100\n  start\n    make Hill at 0, 0\n    camera.x = 100\nberry Hill\n  size 20\n  parallax 0.25 1\n  endless\n  on = 0\n  every frame\n    on = over\n");
        let window = Vec2::new(200.0, 100.0);
        t.step(0.1);
        assert_eq!(t.world.eye.x, 100.0);
        // It moved 25 to the left.
        for (x, on) in [(-25.0, 1.0), (0.0, 0.0), (-100.0, 0.0)] {
            t.world.point(window, window * 0.5 + Vec2::new(x, 0.0), 0.0);
            t.step(0.1);
            assert_eq!(t.values("Hill", "on"), [on], "at {x}");
        }
        let far = t.berries.table(t.world.kinds[0]).far.unwrap();
        assert_eq!((far.parallax, far.endless), (Vec2::new(0.25, 1.0), Vec2::new(20.0, 0.0)));
    }

    #[test]
    fn the_mouse_finds_texts_by_their_words() {
        let mut t = Test::new(
            "game\n  start\n    make A at 0, 0\nberry A\n  text \"PLAY THE GAME\"\n  align left\n  size 40\n  on = 0\n  every frame\n    on = over\n",
        );
        let window = Vec2::new(960.0, 640.0);
        let mut letters = Letters::new(Default::default());
        for (x, wanted) in [(-20.0, 0.0), (100.0, 1.0), (250.0, 1.0), (600.0, 0.0)] {
            for _ in 0..2 {
                t.world.point(window, window * 0.5 + Vec2::new(x, 0.0), 0.0);
                t.step(0.1);
                let views = t.world.views(window);
                t.world.write(&mut t.berries, &mut letters, views);
            }
            assert_eq!(t.values("A", "on"), [wanted], "mouse at {x}");
        }
    }

    #[test]
    fn capsules_work_in_scripts() {
        let mut t = Test::new(
            "game\n  start\n    make Player at 0, 100\n    make Ground at 0, -20\n    make Coin at 24, 46\n    make Coin at 24, 57\n\
             berry Player\n  capsule 30 60\n  physics\n  coins = 0\n  on = 0\n  touch Coin\n    coins += 1\n    remove other\n\
             \x20 touch Ground\n    on = 1\nberry Ground\n  picture square\n  size 400 40\n  solid\nberry Coin\n  reach 10\n",
        );
        for _ in 0..90 {
            t.step(1.0 / 60.0);
        }
        assert!((t.values("Player", "y")[0] - 30.0).abs() < 0.1, "{}", t.values("Player", "y")[0]);
        assert_eq!((t.values("Player", "on")[0], t.values("Player", "ground")[0]), (1.0, 1.0));
        // Falling past them it touched both. A box would do that too, so one more place: near the
        // corner of the box, but outside of the round end.
        assert_eq!(t.values("Player", "coins"), [2.0]);
        let coin = t.world.program.kinds.iter().position(|k| k.name == "Coin").unwrap();
        t.berries.table_mut(t.world.kinds[coin]).add(21.0, 66.0);
        t.step(1.0 / 60.0);
        assert_eq!(t.values("Coin", "x").len(), 1);
    }

    fn seconds(t: &mut Test, seconds: f32) {
        (0..(seconds * 60.0) as usize).for_each(|_| {
            t.step(1.0 / 60.0);
        });
    }

    #[test]
    fn crates_tip_over_and_players_walk_up_slopes() {
        let mut t = Test::new(
            "game\n  start\n    make Ground at 0, -20\n    make Crate at 200, 160\n      angle = 30\n    make Player at -200, 31\n    make Ground at 0, 0\n      angle = 20\n\
             berry Ground\n  picture square\n  size 1000 40\n  solid\nberry Crate\n  picture square\n  size 40\n  physics\n  turns\n  spin = 5\n\
             berry Player\n  capsule 30 60\n  physics\n  friction 0\n  on = 0\n  every frame\n    vx = 100\n    on = 0\n  touch Ground\n    on += 1\n",
        );
        t.step(0.01);
        let first = t.values("Player", "y")[0];
        seconds(&mut t, 3.0);
        assert!(t.values("Player", "y")[0] > first + 30.0 && t.values("Player", "ground")[0] == 1.0, "{:?}", t.values("Player", "y"));
        assert!(t.values("Player", "on")[0] >= 1.0, "it touches the slope");
        let angle = t.values("Crate", "angle")[0];
        assert!((angle.rem_euclid(90.0) - 20.0).abs() < 1.0, "it lies flat on the slope, not at {angle}");
        assert!(t.values("Crate", "spin")[0].abs() < 5.0);
    }

    fn near(t: &Test, kind: &str, x: f32, y: f32) -> bool {
        (t.values(kind, "x")[0] - x).abs() < 0.01 && (t.values(kind, "y")[0] - y).abs() < 0.01
    }

    #[test]
    fn children_move_turn_and_grow_with_their_parent() {
        let mut t = Test::new(
            "game\n  start\n    make Ship at 100, 0\n      make Gun at 20, 0\n        angle = 10\n        make Light at 5, 0\n\
             berry Ship\n  size 9\n  every 1 seconds\n    x += 50\n    angle = 90\n    scale = 2\n  every 3 seconds\n    remove me\n\
             berry Gun\n  size 5\n  first = 0\n  start\n    first = x\nberry Light\n  size 3\n  seen = 0\n  every frame\n    seen = parent.first\n",
        );
        t.step(0.5);
        assert!(near(&t, "Gun", 120.0, 0.0) && t.values("Gun", "first") == [120.0], "its start already knows where it is");
        t.step(0.6);
        assert!(near(&t, "Gun", 150.0, 40.0), "{:?}", (t.values("Gun", "x"), t.values("Gun", "y")));
        assert_eq!((t.values("Gun", "angle"), t.values("Gun", "scale"), t.values("Light", "scale")), (vec![100.0], vec![2.0], vec![2.0]));
        assert_eq!(t.values("Light", "seen"), [120.0]);
        t.step(2.0);
        assert!(["Ship", "Gun", "Light"].iter().all(|k| t.values(k, "x").is_empty()));
    }

    #[test]
    fn things_are_carried_and_thrown() {
        let mut t = Test::new(
            "game\n  start\n    make Hero at 0, 0\n    make Crate at 12, 0\n\
             berry Hero\n  size 20\n  age = 0\n  every frame\n    x += 60 * dt\n    age += dt\n\
             berry Crate\n  picture square\n  size 10\n  physics\n  held = 0\n  touch Hero\n    if other.age < 1\n      stick to other\n\
             \x20 every frame\n    held = 0\n    if parent\n      held = 1\n      if parent.age > 1\n        unstick\n",
        );
        seconds(&mut t, 0.9);
        assert_eq!((t.values("Crate", "held")[0], t.values("Crate", "ground")[0]), (1.0, 0.0));
        let (hero, crate_) = (t.values("Hero", "x")[0], [t.values("Crate", "x")[0], t.values("Crate", "y")[0]]);
        assert!((crate_[0] - hero - 11.0).abs() < 1.5 && crate_[1] > -1.0, "it does not fall: {crate_:?} {hero}");
        seconds(&mut t, 0.5);
        assert!((t.values("Crate", "vx")[0] - 60.0).abs() < 3.0, "it flies on: {:?}", t.values("Crate", "vx"));
        assert!(t.values("Crate", "y")[0] < -5.0 && t.values("Crate", "held") == [0.0], "and it falls");
    }

    #[test]
    fn children_stay_with_their_parent_in_other_levels() {
        let mut t = Test::new(
            "game\n  start\n    make Hero at 0, 0\n    make Ghost at 50, 0\n  every 1 seconds\n    next level\nlevel A\n  make Sword at 5, 0\n    stick to Hero\n  make Boat at 50, 0\n\
             level B\n  make Boat at 9, 9\nberry Hero\nberry Sword\nberry Boat\nberry Ghost\n  every frame\n    if Boat.x > 40\n      stick to Boat\n",
        );
        seconds(&mut t, 1.2);
        assert_eq!((t.values("Boat", "x"), t.values("Sword", "x"), t.values("Ghost", "x")), (vec![9.0], vec![5.0], vec![50.0]));
    }

    #[test]
    fn saving_a_change_keeps_children() {
        let text = "game\n  start\n    make A at 5, 0\n      make B at 5, 0\nberry A\n  every frame\n    x += 1\nberry B\n";
        let mut t = Test::new(text);
        t.step(0.1);
        let program = Program::new(&[text.replace("x += 1", "x += 10")]).unwrap();
        t.world.replace(program, &mut t.berries, &Default::default(), true);
        t.step(0.1);
        assert!(near(&t, "B", 21.0, 0.0), "{:?}", t.values("B", "x"));
    }

    #[test]
    fn berries_turn_and_grow_around_their_pivot() {
        let mut t = Test::new("game\n  start\n    make Door at 100, 50\n    make Box at 0, 0\n    make Gun at 7, 7\nberry Door\n  picture square\n  size 40 10\n  pivot left\n  hits = 0\n  every frame\n    angle = 90\n  touch Box\n    hits += 1\nberry Box\n  size 10\n  x = 1\n  every frame\n    x = 100\n    y = 75\nberry Gun\n  size 20\n  pivot -5 0\n  start\n    make Flash at 10, 0\n      stick to me\n  every frame\n    x = Box.x\n    y = 0\n    angle = 180\n    scale = 2\nberry Flash\n  size 2\n");
        t.step(0.1).step(0.1);
        assert!(near(&t, "Door", 100.0, 50.0), "its hinge stays");
        let middle = |t: &Test, kind: usize| t.berries.table(t.world.kinds[kind]).column(X)[0];
        assert!((middle(&t, 0) - 100.0).abs() < 0.01 && t.values("Door", "hits")[0] >= 1.0, "it stands up and touches the box");
        assert!(near(&t, "Gun", 100.0, 0.0) && (middle(&t, 2) - 90.0).abs() < 0.01, "{}", middle(&t, 2));
        // The place of a child is seen from the pivot too.
        assert!(near(&t, "Flash", 94.0, 14.0), "{:?} {:?}", t.values("Flash", "x"), t.values("Flash", "y"));
        // A new pivot while the game goes on: the place stays, and the picture moves over.
        let new = Program::new(&["game\n  start\n    make Door at 100, 50\nberry Door\n  picture square\n  size 40 10\n  pivot bottom right\n"]).unwrap();
        t.world.replace(new, &mut t.berries, &Default::default(), false);
        t.step(0.1);
        assert!(near(&t, "Door", 100.0, 50.0) && (middle(&t, 0) - 95.0).abs() < 0.01, "{}", middle(&t, 0));
    }

    #[test]
    fn physics_and_walkers_take_their_pivot_along() {
        let mut t = Test::new("game\n  gravity 900\n  start\n    make Player at 0, 20\n    make Floor at 0, 0\n    make Ghost at 200, 80\nberry Player\n  picture square\n  size 20 40\n  pivot bottom\n  physics\nberry Floor\n  picture square\n  size 900 10\n  pivot top\n  solid\nberry Ghost\n  size 20\n  pivot top\n  chase Player\n  speed = 100\n");
        seconds(&mut t, 1.0);
        assert!(near(&t, "Player", 0.0, 0.0), "its feet stand on the floor: {:?}", t.values("Player", "y"));
        let (x, y) = (t.values("Ghost", "x")[0], t.values("Ghost", "y")[0]);
        assert!(((x - 200.0).hypot(y - 80.0) - 100.0).abs() < 3.0 && x < 120.0, "{x} {y}");
    }

    #[test]
    fn free_shapes_touch_where_they_are() {
        let mut t = Test::new(
            "game\n  start\n    make Star\n    make Dot at 24, 24\n    make Dot at 5, 24\n    make Dot at 24, 5\n\
             berry Star\n  hits = 0\n  turns\n  shape 0 0, 30 0, 30 10, 10 10, 10 30, 0 30\n  touch Dot\n    hits += 1\nberry Dot\n  reach 2\n",
        );
        t.step(0.1);
        assert_eq!(t.values("Star", "hits"), [2.0]);
        let star = t.world.kinds[0];
        t.berries.table_mut(star).column_mut(ANGLE)[0] = 180.0;
        t.step(0.1);
        assert_eq!(t.values("Star", "hits"), [2.0], "it is turned away now");
    }

    #[test]
    fn ghosts_go_through_but_still_touch() {
        let mut t = Test::new(
            "game\n  start\n    make Ghost at 0, 100\n    make Ghost at 5, 160\n    make Shelf at 0, 50\n    make Floor at 0, -20\n\
             berry Ghost\n  size 20\n  physics\n  ignore Shelf, me\n  met = 0\n  touch Shelf\n    met = 1\n\
             berry Shelf\n  picture square\n  size 100 10\n  solid\nberry Floor\n  picture square\n  size 400 40\n  solid\n",
        );
        seconds(&mut t, 2.0);
        assert_eq!(t.values("Ghost", "met"), [1.0; 2]);
        assert!(t.values("Ghost", "y").iter().all(|y| (*y - 9.6).abs() < 0.2), "{:?}", t.values("Ghost", "y"));
    }

    #[test]
    fn rays_say_how_far_it_is() {
        let mut t = Test::new(
            "game\n  seen = 0\n  start\n    make Eye\n    make Wall at 100, 0\n    make Wall at 0, -60\n    make Bush at 50, 0\n\
             berry Eye\n  a = 0\n  b = 0\n  c = 0\n  d = 0\n  every frame\n    a = ray(x, y, x + 300, y, Wall)\n    b = ray(x, y, x + 300, y, Wall, Bush)\n    \
             c = ray(x, y, x - 30, y + 40, Wall)\n    d = ray(x, y, x, y + 9, Eye)\n    if ray(x, y, Bush.x, Bush.y, Wall) >= distance(x, y, Bush.x, Bush.y)\n      seen = 1\n\
             piece Green\n  picture square\nberry Wall\n  picture square\n  size 20\n  solid\nberry Bush\n  use Green\n  box 10 10\n",
        );
        t.step(0.1);
        let near = |name: &str, wanted: f32| assert!((t.values("Eye", name)[0] - wanted).abs() < 0.01, "{name}: {:?}", t.values("Eye", name));
        near("a", 90.0);
        near("b", 45.0);
        near("c", 50.0);
        near("d", 9.0);
        assert_eq!(t.shared("seen"), 1.0);
    }

    #[test]
    fn berries_are_tied_and_untied() {
        let mut t = Test::new(
            "game\n  cut = 0\n  start\n    make Hook at 0, 200\n    make Hook at 900, 200\n    make Lamp at 30, 150\n    repeat 5\n      make Link at 400, 0\n        tie to last rod 20\n\
             berry Hook\nberry Lamp\n  size 10\n  physics\n  start\n    tie to Hook rope 80\n  every frame\n    if cut\n      untie\n\
             berry Link\n  size 6\n  physics\n  gravity 0\nberry Player\n  physics\n  start\n    make Lamp at x, y - 50\n      tie to me hinge at x, y - 25\n  touch Lamp\n    tie to other rope\n",
        );
        seconds(&mut t, 3.0);
        let far = |t: &Test| Vec2::new(t.values("Lamp", "x")[0], t.values("Lamp", "y")[0]).distance(Vec2::new(0.0, 200.0));
        assert!((far(&t) - 80.0).abs() < 1.0, "it hangs {} from the nearest hook", far(&t));
        // The first one is tied to the lamp that was made before it.
        assert_eq!(t.berries.ties().count(), 1 + 5);
        // Saving a change keeps everything tied.
        let mut program = Program::new(&["game\nberry Hook\nberry New\nberry Lamp\n  physics\n"]).unwrap();
        program.start = t.world.program.start.clone();
        let mut berries = std::mem::take(&mut t.berries);
        let mut world = std::mem::replace(&mut t.world, World::new(Program::new(&["game\n"]).unwrap(), &mut Berries::default(), &Default::default(), 1));
        let place = world.program.shared.iter().position(|s| s.0 == "cut").unwrap();
        world.ctx.host.shared[place] = 1.0;
        world.step(&mut berries, 0.01);
        assert_eq!(berries.ties().count(), 4, "the lamp cut both of its ties");
        berries.tidy();
        world.replace(program, &mut berries, &Default::default(), true);
        assert_eq!(berries.ties().count(), 0, "there are no links any more");
    }

    #[test]
    fn saving_a_change_keeps_berries_tied() {
        let script = "game\n  start\n    make Hook\n    make Lamp at 0, -50\n      tie to last rope\nberry Hook\nberry Lamp\n  physics\n";
        let mut t = Test::new(script);
        t.step(0.01);
        let program = Program::new(&[format!("{script}  size 9\nberry More\n")]).unwrap();
        t.world.replace(program, &mut t.berries, &Default::default(), true);
        assert_eq!(t.berries.ties().count(), 1);
        seconds(&mut t, 2.0);
        assert!((t.values("Lamp", "y")[0] + 50.0).abs() < 0.5);
        // Without the hook the knot is gone.
        let hook = t.world.kinds[0];
        t.berries.table_mut(hook).remove(0);
        seconds(&mut t, 1.0);
        assert!(t.values("Lamp", "y")[0] < -200.0 && t.berries.ties().count() == 0);
    }

    /// Run it with: cargo test --release -p bolt -- --ignored --nocapture speed_of_scripts
    #[test]
    #[ignore = "only for measuring"]
    fn speed_of_scripts() {
        let small = "    x += vx * dt\n    if x > 400 or x < -400\n      vx = -vx\n";
        let big = "    x += sin(time + y * 0.02) * vx * dt\n    y += cos(time * 2 + x * 0.01) * 20 * dt\n    angle += vx * dt\n    vx += cos(time * 3 + x) * 4 * dt\n";
        for (name, lines) in [("small", small), ("big", big)] {
            for many in [1_000, 10_000, 30_000, 100_000, 1_000_000] {
                let script = format!("game\n  start\n    repeat {many}\n      make A at random(-400, 400), random(-200, 200)\n        vx = random(-90, 90)\nberry A\n  vx = 1\n  every frame\n{lines}");
                let mut t = Test::new(&script);
                let block = t.world.program.blocks.iter().find(|b| b.happens == Happens::Frame).unwrap();
                assert!(block.wide);
                let work = block.work;
                let mut times = [Vec::new(), Vec::new()];
                for i in 0..400 {
                    let start = std::time::Instant::now();
                    if i % 40 < 20 { cores::alone(|| { t.step(1.0 / 60.0); }) } else { t.step(1.0 / 60.0); }
                    times[(i % 40 >= 20) as usize].push(start.elapsed().as_secs_f64() * 1000.0);
                }
                let [one, all] = times.map(|mut t| { t.sort_by(f64::total_cmp); t[t.len() / 2] });
                println!("{name} script, work {work:>3}, {many:>7} berries: one core {one:.3} ms, {} cores {all:.3} ms, {:.1} times", cores::count(), one / all);
            }
        }
    }

    /// Run it with: cargo test --release -p bolt -- --ignored --nocapture speed_of_states
    #[test]
    #[ignore = "only for measuring"]
    fn speed_of_states() {
        let states = "  state wait\n    vx = 0\n    go to walk after 0.4\n  state walk\n    vx = 60\n    every frame\n      x += vx * dt\n    go to back if x > 400\n    go to wait after 1.5\n\
            \u{20} state back\n    vx = -90\n    every frame\n      x += vx * dt\n    go to walk if x < -400\n  any state\n    go to back if y > 5000\n";
        let by_hand = "  states wait walk back\n  every frame\n    if state == wait\n      if lasted > 0.4\n        state = walk\n        vx = 60\n    else if state == walk\n      x += vx * dt\n      if x > 400\n        state = back\n        vx = -90\n\
            \u{20}     else if lasted > 1.5\n        state = wait\n        vx = 0\n    else\n      x += vx * dt\n      if x < -400\n        state = walk\n        vx = 60\n";
        for (name, lines) in [("states", states), ("by hand", by_hand)] {
            for many in [1_000, 10_000, 100_000] {
                let script = format!("game\n  start\n    repeat {many}\n      make A at random(-400, 400), random(-200, 200)\n        wait_more = random(0, 1)\nberry A\n  vx = 0\n  wait_more = 0\n{lines}");
                let mut t = Test::new(&script);
                let block = t.world.program.blocks.iter().find(|b| b.happens == Happens::Frame).unwrap();
                let wide = block.wide;
                let mut times = Vec::new();
                for _ in 0..400 {
                    let start = std::time::Instant::now();
                    t.step(1.0 / 60.0);
                    times.push(start.elapsed().as_secs_f64() * 1000.0);
                }
                times.sort_by(f64::total_cmp);
                println!("{name}: {many:>6} berries, four at once {wide}: {:.3} ms each frame", times[200]);
            }
        }
    }

    /// Run it with: cargo test --release -p bolt -- --ignored --nocapture speed_of_a_physics_game
    #[test]
    #[ignore = "only for measuring"]
    fn speed_of_a_physics_game() {
        for many in [2_000, 10_000] {
            let mut t = Test::new(&format!(
                "game\n  size 4000 2000\n  hits = 0\n  start\n    repeat {many}\n      make Ball at random(-1900, 1900), random(-800, 900)\n    \
                 make Floor at 0, -950\n    make Side at -2000, 0\n    make Side at 2000, 0\n    make Player at 0, 950\n\
                 berry Ball\n  size 16\n  physics\n  bounce 0.3\n  hot = 0\n  every frame\n    if ground\n      hot += dt\n    else\n      hot = 0\n    \
                 vx = clamp(vx, -300, 300)\n    if y < -1000\n      y = 900\n      vy = 0\n\
                 berry Floor\n  picture square\n  size 4100 40\n  solid\nberry Side\n  picture square\n  size 40 4000\n  solid\n\
                 berry Player\n  capsule 40 80\n  physics\n  every frame\n    if ground\n      vy = 500\n  touch Ball\n    hits += 1\n",
            ));
            let frame = t.world.program.blocks.iter().position(|b| b.happens == Happens::Frame).unwrap();
            let wide = t.world.program.blocks[frame].wide;
            let mut times = Vec::new();
            for i in 0..420 {
                let start = std::time::Instant::now();
                t.step(1.0 / 60.0);
                if i >= 120 {
                    times.push(start.elapsed().as_secs_f64() * 1000.0);
                }
            }
            times.sort_by(f64::total_cmp);
            println!("{many:>6} balls, 4 at once: {wide}, fastest {:.2} ms, middle {:.2} ms", times[0], times[times.len() / 2]);
        }
    }

    #[test]
    fn catch_can_be_played() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../games/catch/");
        let files = ["game", "player", "coin", "rock", "texts"]
            .map(|f| std::fs::read_to_string(format!("{folder}{f}.berry")).unwrap());
        let mut berries = Berries::default();
        let program = Program::new(&files).unwrap_or_else(|e| panic!("{e:?}"));
        let pictures = Pictures { files: program.pictures.iter().map(|p| sheet(p.frames)).collect(), ..Default::default() };
        let mut t = Test { world: World::new(program, &mut berries, &pictures, 7), berries };
        let left = boltberry_script::KEYS.iter().position(|k| *k == "left").unwrap();
        for frame in 0..60 * 60 {
            let go_left = frame / 80 % 2 == 0;
            t.world.ctx.host.keys[left] = go_left as u8;
            t.world.ctx.host.keys[left + 1] = !go_left as u8;
            t.step(1.0 / 60.0);
            assert!(t.values("Player", "x")[0].abs() <= 444.0);
            assert!(t.values("Coin", "x").len() < 12, "coins that fell out must go away");
        }
        assert!(t.shared("best") > 5.0);
        assert_eq!(t.values("Player", "y"), [-260.0]);
        // A coin that is caught makes a sound.
        let coin = t.world.program.sounds.iter().position(|(_, s)| *s == Sound::Ready("coin".into())).unwrap();
        assert!(t.world.ctx.host.played.iter().filter(|p| p.0 == coin as u32).count() > 5);
        let mut letters = Letters::new(Default::default());
        t.world.write(&mut t.berries, &mut letters, [VIEW; 2]);
        let score = t.world.program.kinds.iter().position(|k| k.name == "Score").unwrap();
        let shown = t.berries.table(t.world.letters[score].unwrap());
        // The spaces need no sprite.
        assert_eq!(shown.len(), format!("Score{}", t.shared("score")).len());
        assert!(shown.column(X).iter().all(|x| (-460.0..0.0).contains(x)));
    }
}
