//! Boltberry's own script language.
//!
//! A script is compiled to real machine code when the game starts. Lines that only change
//! the berry itself run on 4 berries at the same time, without the user doing anything.
//!
//! This crate knows nothing about windows or drawing. It gets lists of numbers, changes them,
//! and writes down what else should happen (berries to make or remove) in a [`Host`].

mod check;
mod clips;
pub mod tracks;
mod compile;
#[cfg(not(target_arch = "wasm32"))]
#[path = "native.rs"]
mod code;
#[cfg(target_arch = "wasm32")]
#[path = "web.rs"]
mod code;
mod effects;
mod corners;
mod crowd;
mod dialogs;
mod grid;
mod lenses;
mod lists;
mod outside;
mod parts;
mod patch;
mod pieces;
mod pivots;
mod read;
mod scene;
mod states;
mod tiles;
mod widgets;
mod words;

pub(crate) use compile::TIE_NUMBERS;

/// The column that says with how many others a berry is tied, if its script asks for `tied`.
pub const TIED: &str = "tied now";
/// The column that switches its body on and off, if a script uses `solid` as a value.
pub const SOLID: &str = "solid now";
pub use compile::{Ctx, Go, Host, Made, Parts, Program, Ray, Told, Wish};
pub use effects::{Asked, Control, EFFECTS, EffectInfo, SCREEN, Shading, control_place, screen_word};
pub use parts::{Part, check_name, parts, rename};
pub use states::Rule;
pub use dialogs::BERRIES as TALK_BERRIES;
pub use pieces::alone;
pub use outside::{Drawing, Given, Land, LandLayer, LandSheet, Outside, Shown, Spot, Thing, asks, is_drawing, is_land};
pub use read::{At, Glide, Sound, Tying};
pub use grid::Grid;
pub use lenses::{FILLS, LENS, Lens};
pub use lists::ListInfo;
pub use scene::{Landed, Placed, Scene};
pub use widgets::{Source, Tool, Widget};
pub use words::{number_of, words_of};
pub use tiles::{Cell, EMPTY, Group, MOST, Map, Tile, cells};

/// Columns every berry has, in the same order as in the engine.
pub const X: usize = 0;
pub const Y: usize = 1;
pub const Z: usize = 2;
pub const ANGLE: usize = 3;
pub const OWN: usize = 4;

/// How big one berry is, how wide and how high, and how slanted in degrees. A kind only has these
/// if anybody uses one of them.
pub const STRETCH: [(&str, f32); 4] = [("scale", 1.0), ("scalex", 1.0), ("scaley", 1.0), ("shear", 0.0)];

/// How much one berry can be seen, from 0 to 1, and its own colour from 0 to 255. Only for kinds that use one of them.
pub const TINT: [(&str, f32); 4] = [("opacity", 1.0), ("red", 255.0), ("green", 255.0), ("blue", 255.0)];

/// The point that one berry turns and grows around, seen from its middle, and then where that point is. A kind
/// only has these if anybody uses one of the first two. Its x and y are here then, and the first columns say
/// where its middle is: they are called [`MIDDLE`].
pub const PIVOT: [(&str, f32); 4] = [("pivotx", 0.0), ("pivoty", 0.0), ("x", 0.0), ("y", 0.0)];
pub(crate) const MIDDLE: [&str; 2] = ["middle x", "middle y"];

/// Names of the ready made sounds. The engine has a sound for each of them.
pub const SOUNDS: [&str; 9] =
    ["coin", "jump", "hit", "shoot", "explode", "pop", "click", "win", "lose"];

/// Keys, mouse buttons and gamepad buttons a script can ask for. Big letters do not matter there,
/// so `padA` is fine too. The number of a key is its place in this list.
pub const KEYS: [&str; 56] = [
    "left", "right", "up", "down", "space", "enter", "shift", "escape", "a", "b", "c", "d", "e", "f",
    "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z",
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "mouse", "rightmouse",
    "pada", "padb", "padx", "pady", "padl1", "padr1", "padl2", "padr2", "padstart", "padback",
];

/// A mistake in a script, in words for the person who wrote it.
#[derive(Clone, Debug)]
pub struct Error {
    pub at: At,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameInfo {
    /// What is on the screen of a phone while the game is played.
    pub phone: Vec<Press>,
    pub title: String,
    pub size: [f32; 2],
    pub background: [u8; 4],
    /// True shows the pixels of picture files as sharp squares, for pixel art.
    pub sharp: bool,
    /// How much faster falling berries become each second.
    pub gravity: f32,
    /// The kinds of berries that the camera follows. With more than one it looks between them.
    pub camera: Vec<usize>,
    /// How it follows them.
    pub follow: Follow,
    /// Shared values that glide: their place, and the first of the [`GLIDE`] places that belong to them.
    pub glides: Vec<(usize, usize)>,
    /// The camera shows nothing outside of a place this big.
    pub world: Option<[f32; 2]>,
    /// How big one part of an endless world is.
    pub area: Option<[f32; 2]>,
    /// Everything on the screen is coloured with this.
    pub tint: [u8; 4],
    /// Changes the whole picture.
    pub shader: Option<Shading>,
    /// The letters of all texts that do not have their own. Place in [`Program::fonts`].
    pub font: Option<usize>,
    pub window: Window,
    /// The mouse can not be seen over the game.
    pub no_pointer: bool,
    /// The most pictures in each second. None is as many as the screen shows.
    pub pace: Option<f32>,
    /// The picture of the program, and where it is written.
    pub icon: Option<(At, String)>,
    /// What Windows shows in the properties of the finished game.
    pub version: String,
    pub author: String,
}

/// Something on the screen for fingers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// It does the same as the left stick of a gamepad, so it is also the arrow keys.
    Stick,
    /// Two buttons, for the keys left and right.
    Arrows,
    /// Place in [`KEYS`].
    Key(usize),
    /// Place in [`Program::actions`].
    Action(usize),
}

/// How the window of a game begins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Window {
    /// As big as the game. The player can change it.
    #[default]
    Normal,
    /// As big as the game, and it stays like that.
    Fixed,
    /// As big as possible, with its title.
    Big,
    /// The whole screen, and nothing else.
    Full,
}

/// How they are written, in the same order.
pub const WINDOWS: [(&str, Window); 4] = [("normal", Window::Normal), ("fixed", Window::Fixed), ("big", Window::Big), ("full", Window::Full)];

/// How the camera goes after its berries.
#[derive(Clone, Debug, PartialEq)]
pub struct Follow {
    /// A higher number is faster.
    pub speed: f32,
    /// They can walk in a place this big before the camera moves.
    pub room: [f32; 2],
    /// It looks to where they will be in so many seconds.
    pub ahead: f32,
    pub offset: [f32; 2],
    /// It goes away until all of them are in the picture, with this much around them.
    pub fit: Option<f32>,
    /// It shows one screen of this size and then the next one.
    pub screens: Option<[f32; 2]>,
}

impl Default for Follow {
    fn default() -> Self {
        Self { speed: 8.0, room: [0.0; 2], ahead: 0.0, offset: [0.0; 2], fit: None, screens: None }
    }
}

impl Default for GameInfo {
    fn default() -> Self {
        Self { phone: Vec::new(), title: "Boltberry game".into(), size: [960.0, 640.0], background: [28, 26, 38, 255], sharp: false, pace: None, gravity: 900.0, camera: Vec::new(), follow: Follow::default(), glides: Vec::new(), world: None, area: None, tint: [255; 4], shader: None, font: None, window: Window::Normal, no_pointer: false, icon: None, version: String::new(), author: String::new() }
    }
}

/// Which part of a text is at its place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Picture {
    #[default]
    Ball,
    Square,
    /// Place in [`Program::pictures`].
    File(usize),
    /// A character that is moved by bones. Place in [`Program::bones`].
    Bones(usize),
    /// Place in [`Program::videos`].
    Video(usize),
    /// What one more camera sees: the place among all of them.
    Camera(usize),
}

/// A picture file that a berry uses.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureFile {
    /// Where it is used first.
    pub at: At,
    pub name: String,
    /// How many frames it has: side by side, and lines of them.
    pub frames: [u32; 2],
}

/// An animation out of the pictures of one file, like `clip "run" 4 to 9 speed 12`.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    /// Counted from 0 through all lines of the file.
    pub frames: Vec<u32>,
    /// Pictures each second.
    pub speed: f32,
}

/// A text in one language: its words, and which value comes behind each of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    pub parts: Vec<String>,
    pub values: Vec<usize>,
    /// Which of the values are the number of an [`Action`]. The name of its key is shown.
    pub names: Vec<usize>,
    /// Which of the values are words themselves, see [`words_of`].
    pub texts: Vec<usize>,
}

/// Something that the player does with a key, like `keys jump space w`. The key can be changed while playing.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    /// Places in [`KEYS`].
    pub keys: Vec<usize>,
}

/// The columns of a value that glides: where to (not a number: nowhere new), seconds, how (as a [`Glide`]),
/// and what goes on now: from, to, the time that is over, and all seconds (0: nothing).
pub const GLIDE: [(&str, f32); 7] =
    [("goal", f32::NAN), ("seconds", 0.0), ("how", 0.0), ("from", 0.0), ("to", 0.0), ("over", 0.0), ("all", 0.0)];

/// An animation with bones that a script starts by its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    /// Where it is written first.
    pub at: At,
    pub kind: usize,
    pub name: String,
}

/// What the script says about the size of a berry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wanted {
    /// Nothing: as big as the picture is.
    Own,
    /// One number: the longer side. The picture keeps its shape.
    Longest(f32),
    /// Width and height.
    Exact,
}

/// What a berry is for others that bump into it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Body {
    /// Everything goes through it.
    #[default]
    None,
    Solid,
    /// Only solid from above.
    Platform,
    /// It falls, is pushed and bounces. It also has the values vx, vy and ground.
    Physics,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KindInfo {
    pub name: String,
    /// Set for berries that are a text and not a picture.
    pub text: Option<Align>,
    pub picture: Picture,
    /// Set for animated berries. They also have the values frame, row, flip and animate.
    pub frames: Option<[u32; 2]>,
    pub color: [u8; 4],
    pub size: [f32; 2],
    pub wanted: Wanted,
    /// The pivot is at a side: -1 is left or down, 1 is right or up.
    pub pivot_side: Option<[f32; 2]>,
    pub layer: f32,
    /// Berries of one layer that stand on the ground: whoever is lower is in front. How far their feet are
    /// below their place, or not a number for the lower edge.
    pub stands: Option<f32>,
    /// The letters of a text or label. Place in [`Program::fonts`].
    pub font: Option<usize>,
    /// The corners of the picture keep their size when it is stretched: how wide and high they are in the
    /// picture, and in the game.
    pub corners_stay: Option<[f32; 4]>,
    pub reach: f32,
    /// True when the script says how far it can touch.
    pub reach_given: bool,
    /// Half the width and height, if it touches with a box and not with a circle.
    pub half: Option<[f32; 2]>,
    /// True when the script says how big this box is.
    pub box_given: bool,
    /// The box has round ends: at the top and bottom, or left and right if it is wider than high.
    pub capsule: bool,
    /// The corners of a free shape, in parts that are not hollow. Then `half` is a box around it.
    pub corners: Vec<Vec<[f32; 2]>>,
    /// Its shape turns with `angle`. With physics it tips over, rolls, and has the value spin.
    pub turns: bool,
    /// Kinds that it goes through.
    pub ignores: Vec<usize>,
    pub body: Body,
    pub bounce: f32,
    /// None if the script does not say it. Then balls roll on, and boxes stop.
    pub friction: Option<f32>,
    pub weight: f32,
    /// How strongly it falls. 1 is normal.
    pub gravity: f32,
    /// It stays in its place on the screen when the camera moves.
    pub fixed: bool,
    /// It shows what one more camera sees.
    pub lens: Option<Lens>,
    /// Only these kinds with a camera show it. Empty if everybody sees it.
    pub seen_by: Vec<usize>,
    /// How much it moves when the camera moves: 1 is like the world, less is farther away.
    pub parallax: [f32; 2],
    /// It is there again and again in these steps. 0 is only once, less than 0 is its own width.
    pub endless: [f32; 2],
    /// The screen effects do not change it.
    pub clear: bool,
    /// It finds its way to this kind of berry. Then it also has the value speed.
    pub chase: Option<usize>,
    /// True if it has words on it, which are its text blocks.
    pub label: bool,
    /// What a menu is made of: a slider, a switch, a bar or a field to write in.
    pub tool: Option<Tool>,
    /// The same with all that belongs to it. Always there if `tool` is.
    pub widget: Option<Widget>,
    /// How round the corners of its square are.
    pub round: Option<f32>,
    /// It has no picture. The game draws it out of simple shapes.
    pub drawn: bool,
    /// It is not in the script: a berry of the box in which characters talk.
    pub built_in: bool,
    /// Its words go on in the next line when a line is longer than this.
    pub wide: Option<f32>,
    /// So many letters of its words come each second, one after the other. It also has the values shown
    /// and ready.
    pub letters: Option<f32>,
    /// Its animations made of single pictures.
    pub clips: Vec<Clip>,
    /// Its animations made of keys.
    pub tracks: Vec<tracks::Track>,
    /// The values that they move.
    pub tracked: Vec<tracks::Tracked>,
    /// Its states. The value `state` counts through them.
    /// One with others in it comes after all of those, and is never in `state` itself.
    pub states: Vec<String>,
    /// For each state the one that it is inside of. Empty if there are none like that.
    pub outer: Vec<Option<usize>>,
    /// All ways from one state to another. Empty if the script changes the state itself.
    pub rules: Vec<Rule>,
    /// True if its states have lines of their own.
    pub machine: bool,
    /// Can be chosen with keys or a gamepad, like in a menu.
    pub choice: bool,
    /// It is a button for fingers. While one is on it, or the mouse, this is held down. It also has the value held.
    pub press: Option<Press>,
    /// Goes on while the game is paused.
    pub always: bool,
    /// For something fixed: the corner or edge of the screen that it keeps its distance to, from -1 to 1.
    pub corner: Option<[f32; 2]>,
    /// Values that glide: their column, and the first of the [`GLIDE`] columns that belong to them.
    pub glides: Vec<(usize, usize)>,
    /// The clothes of a character with bones, if it has more than one kind.
    pub skin: Option<String>,
    /// With bones: how many seconds it takes from one animation to the next one.
    pub blend: Option<f32>,
    /// The colour of its light. It also has the values light, how far it shines, and bright.
    pub light: Option<[u8; 3]>,
    /// It stops the light of lamps. The value shadow says how much, from 0 to 1.
    pub shadow: bool,
    /// Its light goes only in one direction. The values `cone` and `aim` say how wide and where to.
    pub cone: bool,
    /// How strongly water lifts it, if it swims: 1 is as strong as it falls.
    pub swims: Option<f32>,
    /// How many degrees its hinges turn it each second.
    pub motor: Option<f32>,
    /// Wind blows in its box, into this direction seen from the berry. The value `wind` says how strongly.
    pub wind: Option<f32>,
    /// It pulls everything with physics that is not farther away than this. The value `magnet` says how strongly.
    pub magnet: Option<f32>,
    /// It is only seen in the boxes of the berries in `inside`.
    pub cut: bool,
    pub inside: Vec<usize>,
    pub relief: Option<Relief>,
    /// It is water, and true if one looks at it from above. It also has the values waves, reflect and flow.
    pub water: Option<bool>,
    /// The ribbon behind it, and its colour if that is not the one of the berry. It also has the values
    /// trail, how many seconds it lasts, and thick. If thick is 0 it is as wide as the berry.
    pub trail: Option<Option<[u8; 4]>>,
    /// Place in [`Program::effects`] of what it leaves behind. It also has the value stream.
    pub stream: Option<usize>,
    pub shader: Option<Shading>,
    /// Name and first value of every column, starting with x, y, z and angle.
    pub columns: Vec<(String, f32)>,
    /// What it wants to know about the berry that it sticks to: its own column, and the name of the value there.
    /// Without a name it is 1 as long as there is a parent.
    pub heirs: Vec<(usize, Option<String>)>,
    /// Columns that are words and not numbers. Their value is the number of the words, see [`words_of`].
    pub texts: Vec<usize>,
}

/// Lamps shine on a picture from one side, as if it was not flat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Relief {
    /// Place in [`Program::pictures`] of a normal map. None makes it out of the picture itself.
    pub file: Option<usize>,
    pub strong: f32,
}

impl KindInfo {
    /// Which values of `state` mean this state: more than one if there are others in it. It begins in the first one.
    pub fn state(&self, name: &str) -> Option<std::ops::Range<usize>> {
        let place = self.states.iter().position(|s| s == name)?;
        Some(self.first_in(place)..place + 1)
    }

    /// The state in which this one begins: itself, or the first one inside it.
    pub fn first_in(&self, state: usize) -> usize {
        let mut first = state;
        while let Some(inside) = self.outer.iter().position(|o| *o == Some(first)) {
            first = inside;
        }
        first
    }

    /// Is `state` this one, or somewhere inside it?
    pub fn is_inside(&self, state: usize, outer: usize) -> bool {
        (self.first_in(outer)..=outer).contains(&state)
    }

    /// Is this column words and not a number?
    pub fn is_text(&self, column: usize) -> bool {
        self.texts.contains(&column)
    }

    /// The first column of [`STRETCH`], if it has them.
    pub fn stretch(&self) -> Option<usize> {
        self.columns.windows(STRETCH.len()).position(|all| all.iter().zip(&STRETCH).all(|(a, b)| a.0 == b.0))
    }

    /// The first column of [`TINT`], if it has them.
    pub fn tint(&self) -> Option<usize> {
        self.columns.windows(TINT.len()).position(|all| all.iter().zip(&TINT).all(|(a, b)| a.0 == b.0))
    }

    /// The names of its animations out of pictures and keys. The value `clip loop` counts through them: first
    /// all clips, then the tracks that have no clip. Half a number more means that it stays at its end.
    pub fn animations(&self) -> Vec<&str> {
        let mut all: Vec<&str> = self.clips.iter().map(|c| c.name.as_str()).collect();
        for track in &self.tracks {
            if !all.contains(&track.name.as_str()) {
                all.push(&track.name);
            }
        }
        all
    }

    /// The first column of [`PIVOT`], if it has them.
    pub fn pivot(&self) -> Option<usize> {
        self.columns.windows(PIVOT.len()).position(|all| all.iter().zip(&PIVOT).all(|(a, b)| a.0 == b.0))
    }

    /// Where it keeps the place that scripts know: its x and y.
    pub fn place(&self) -> [usize; 2] {
        self.pivot().map_or([X, Y], |first| [first + 2, first + 3])
    }

    /// The pivot is at a side or a corner, so it needs to know how big the berry is.
    pub(crate) fn pivot_up(&mut self) {
        if let (Some(side), Some(first)) = (self.pivot_side, self.pivot()) {
            (0..2).for_each(|i| self.columns[first + i].1 = side[i] * self.size[i].abs() * 0.5);
        }
    }

    /// How far its feet are below its place, if it stands on the ground.
    pub fn foot(&self) -> Option<f32> {
        self.stands.map(|foot| if foot.is_nan() { self.size[1].abs() * 0.5 } else { foot })
    }

    /// How far from its place it is seen, when the camera is here.
    pub fn drift(&self, camera: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| (1.0 - self.parallax[i]) * camera[i])
    }

    /// How far it is to the next one of the same. 0 if there is none.
    pub fn steps(&self) -> [f32; 2] {
        std::array::from_fn(|i| if self.endless[i] < 0.0 { self.size[i].abs().max(8.0) } else { self.endless[i] })
    }

    /// True if the shape stands like `angle` says.
    pub fn stands_turned(&self) -> bool {
        self.turns || matches!(self.body, Body::Solid | Body::Platform)
    }

    /// Works out size and reach once the size of the picture file is known.
    pub fn fit(&mut self, picture: [f32; 2]) {
        match self.wanted {
            Wanted::Own => self.size = picture,
            Wanted::Longest(n) => self.size = picture.map(|side| side * n / picture[0].max(picture[1])),
            Wanted::Exact => {}
        }
        self.shape_up();
        self.pivot_up();
    }

    /// Chooses with what it touches, if the script does not say so.
    pub(crate) fn shape_up(&mut self) {
        if self.reach_given || self.box_given {
            return;
        }
        let small = self.size[0].min(self.size[1]);
        match (self.body, self.picture) {
            // Text does not touch anything unless it is asked to.
            (Body::None, _) => self.reach = if self.text.is_some() { 0.0 } else { small * 0.45 },
            (Body::Solid | Body::Physics, Picture::Ball) => self.reach = small * 0.48,
            _ => self.half = Some(self.size.map(|s| s * 0.5)),
        }
    }
}

impl Default for KindInfo {
    fn default() -> Self {
        Self {
            name: String::new(),
            text: None,
            picture: Picture::Ball,
            frames: None,
            color: [255; 4],
            lens: None,
            seen_by: Vec::new(),
            size: [32.0; 2],
            wanted: Wanted::Own,
            pivot_side: None,
            layer: 0.0,
            stands: None,
            font: None,
            corners_stay: None,
            reach: 0.0,
            reach_given: false,
            half: None,
            box_given: false,
            capsule: false,
            corners: Vec::new(),
            turns: false,
            ignores: Vec::new(),
            heirs: Vec::new(),
            body: Body::None,
            bounce: 0.0,
            friction: None,
            weight: 1.0,
            gravity: 1.0,
            fixed: false,
            parallax: [1.0; 2],
            endless: [0.0; 2],
            clear: false,
            light: None,
            shadow: false,
            cone: false,
            swims: None,
            motor: None,
            wind: None,
            magnet: None,
            cut: false,
            inside: Vec::new(),
            relief: None,
            water: None,
            trail: None,
            stream: None,
            shader: None,
            chase: None,
            label: false,
            tool: None,
            widget: None,
            round: None,
            drawn: false,
            built_in: false,
            wide: None,
            letters: None,
            clips: Vec::new(),
            tracks: Vec::new(),
            tracked: Vec::new(),
            states: Vec::new(),
            outer: Vec::new(),
            rules: Vec::new(),
            machine: false,
            choice: false,
            press: None,
            always: false,
            corner: None,
            glides: Vec::new(),
            skin: None,
            blend: None,
            columns: Vec::new(),
            texts: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happens {
    /// Once: when the game starts, or for each new berry.
    Start,
    Frame,
    /// When this berry touches one of the other kind.
    Touch(usize),
    /// When this level begins.
    Level(usize),
    /// Works out the words of a text berry, or the words on any other.
    Text,
    /// For each part of an endless world that comes near. The size is in [`GameInfo::area`].
    Area,
    /// This step of a dialog, counted from 1.
    Talk(usize),
}

/// What is tied to what or sticks to what, for each `tie` and `stick` in a script. The kinds of both berries in its block come first.
#[derive(Clone, Debug, PartialEq)]
pub struct Tie {
    pub me: Option<usize>,
    pub other: Option<usize>,
    /// The kind of the berry that was just made, if that one is tied and not this one.
    pub new: Option<usize>,
    /// None for `untie` and `unstick`. That is about `me`, or `other` if there is no `me`.
    pub to: Option<To>,
    pub how: Tying,
}

#[derive(Clone, Debug, PartialEq)]
pub enum To {
    Me,
    Other,
    /// The berry that was made before this one. Children do not count.
    Last,
    /// The one that was made so many before this one.
    Back(usize),
    /// The nearest berry of these kinds.
    Nearest(Vec<usize>),
}

/// One `start`, `every` or `touch` part of a script.
#[derive(Clone, Debug)]
pub struct Block {
    pub at: At,
    /// None for the `game` part.
    pub kind: Option<usize>,
    pub happens: Happens,
    /// True when it runs on 4 berries at once.
    pub wide: bool,
    /// Columns it changes.
    pub changes_me: Vec<usize>,
    pub changes_other: Vec<usize>,
    /// Kinds that a `ray( )` in it looks for.
    pub rays: Vec<usize>,
    /// About how much one berry has to work out. 1 is one plus or one comparison.
    pub work: usize,
}
