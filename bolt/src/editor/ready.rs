//! Ready made things that a berry can do, and lines to put into a script.

use super::signs::Sign;
use boltberry_script::Body;

/// In all texts, ME is the berry itself and OTHER the one that was chosen.
pub struct Ready {
    pub sign: Sign,
    pub name: &'static str,
    pub help: &'static str,
    /// True if another berry must be chosen.
    pub asks: bool,
    /// What the berry must be for others. None leaves it as it is.
    pub body: Option<Body>,
    /// True if it only makes sense in a game with levels.
    pub levels: bool,
    /// Values for the whole game and for the berry, if they are not there yet.
    pub shared: &'static [(&'static str, f32)],
    pub values: &'static [(&'static str, f32)],
    /// A setting whose value is the other berry.
    pub setting: Option<&'static str>,
    /// Lines for the berry, and for `game`.
    pub lines: &'static str,
    pub game: &'static str,
}

const NOTHING: Ready = Ready {
    sign: Sign::Bolt,
    name: "",
    help: "",
    asks: false,
    body: None,
    levels: false,
    shared: &[],
    values: &[],
    setting: None,
    lines: "",
    game: "",
};

pub const READY: &[Ready] = &[
    Ready {
        sign: Sign::Keys,
        name: "Move with keys",
        help: "Arrow keys, or W A S D",
        values: &[("speed", 300.0)],
        lines: "every frame\n  if key left or key a\n    x -= speed * dt\n  if key right or key d\n    x += speed * dt\n  \
                if key up or key w\n    y += speed * dt\n  if key down or key s\n    y -= speed * dt",
        ..NOTHING
    },
    Ready {
        sign: Sign::Screen,
        name: "Stay on screen",
        help: "It can not go over the edge",
        lines: "every frame\n  x = clamp(x, -width / 2, width / 2)\n  y = clamp(y, -height / 2, height / 2)",
        ..NOTHING
    },
    Ready {
        sign: Sign::Down,
        name: "Fall down",
        help: "And be removed under the screen",
        values: &[("fall", 200.0)],
        lines: "every frame\n  y -= fall * dt\n  if y < -height / 2 - 100\n    remove me",
        ..NOTHING
    },
    Ready {
        sign: Sign::Bounce,
        name: "Bounce",
        help: "Flies around and never leaves",
        values: &[("go_x", 200.0), ("go_y", 150.0)],
        lines: "every frame\n  x += go_x * dt\n  y += go_y * dt\n  if abs(x) > width / 2\n    \
                x = clamp(x, -width / 2, width / 2)\n    go_x = -go_x\n  if abs(y) > height / 2\n    \
                y = clamp(y, -height / 2, height / 2)\n    go_y = -go_y",
        ..NOTHING
    },
    Ready {
        sign: Sign::Turn,
        name: "Turn",
        help: "Round and round",
        values: &[("turn", 90.0)],
        lines: "every frame\n  angle += turn * dt",
        ..NOTHING
    },
    Ready {
        sign: Sign::Follow,
        name: "Follow ...",
        help: "Goes after another berry",
        asks: true,
        values: &[("chase", 120.0)],
        lines: "every frame\n  let away = distance(x, y, OTHER.x, OTHER.y)\n  if away > 4\n    \
                x += (OTHER.x - x) / away * chase * dt\n    y += (OTHER.y - y) / away * chase * dt",
        ..NOTHING
    },
    Ready {
        sign: Sign::Follow,
        name: "Find way to ...",
        help: "Goes to another berry, around everything solid",
        asks: true,
        setting: Some("chase"),
        values: &[("speed", 100.0)],
        ..NOTHING
    },
    Ready {
        sign: Sign::Collect,
        name: "Collect ...",
        help: "Touch it: 1 point and a sound",
        asks: true,
        shared: &[("score", 0.0)],
        lines: "touch OTHER\n  score += 1\n  play coin\n  remove other",
        ..NOTHING
    },
    Ready {
        sign: Sign::Destroyed,
        name: "Hit by ...",
        help: "Touch it and this one is gone",
        asks: true,
        lines: "touch OTHER\n  play explode\n  remove me",
        ..NOTHING
    },
    Ready {
        sign: Sign::Shoot,
        name: "Shoot ...",
        help: "Press space to make one here",
        asks: true,
        lines: "every frame\n  if pressed space\n    make OTHER at x, y\n    play shoot",
        ..NOTHING
    },
    Ready {
        sign: Sign::Repeat,
        name: "Keep coming",
        help: "A new one from the top every second",
        game: "every 1 seconds\n  make ME at random(-width / 2, width / 2), height / 2",
        ..NOTHING
    },
    Ready {
        sign: Sign::Clock,
        name: "Vanish soon",
        help: "Gone after 2 seconds. For sparks and messages",
        values: &[("age", 0.0)],
        lines: "every frame\n  age += dt\n  if age > 2\n    remove me",
        ..NOTHING
    },
];

/// More of them, for games with physics, the mouse or levels. Give these to a berry with
/// `Draft::give`, which also takes care of `body`.
pub const MORE: &[Ready] = &[
    Ready {
        sign: Sign::Jump,
        name: "Walk and jump",
        help: "Arrow keys or A and D, and space to jump. It needs something solid to stand on",
        body: Some(Body::Physics),
        values: &[("speed", 300.0), ("jump", 450.0)],
        lines: "every frame\n  vx = 0\n  if key left or key a\n    vx = -speed\n  if key right or key d\n    vx = speed\n  \
                if ground and (pressed space or pressed up or pressed w)\n    vy = jump\n    play jump",
        ..NOTHING
    },
    Ready {
        sign: Sign::Mouse,
        name: "Follow mouse",
        help: "It is always where the mouse is",
        lines: "every frame\n  x = mouse.x\n  y = mouse.y",
        ..NOTHING
    },
    Ready {
        sign: Sign::Click,
        name: "Button",
        help: "A click makes a sound. Write into its script what else should happen",
        lines: "every frame\n  if clicked\n    play click",
        ..NOTHING
    },
    Ready {
        sign: Sign::Flag,
        name: "Next level at ...",
        help: "Touch it and the next level begins",
        asks: true,
        levels: true,
        lines: "touch OTHER\n  play win\n  next level",
        ..NOTHING
    },
];

/// What a new person with bones does by itself.
pub const PERSON: Ready = Ready {
    lines: "every frame\n  if key right or key left\n    animate \"walk\"\n    flip = key left\n  else\n    animate \"stand\"\n  if pressed space\n    animate \"jump\" once",
    ..NOTHING
};

/// Everything ready made with its number. Some only for games with levels.
pub fn all(levels: bool) -> Vec<(usize, &'static Ready)> {
    READY.iter().chain(MORE).enumerate().filter(|r| levels || !r.1.levels).collect()
}

/// What the script page offers: a name and the lines.
pub const LINES: &[(&str, &str)] = &[
    ("again and again", "every frame\n  "),
    ("every second", "every 1 seconds\n  "),
    ("at the start", "start\n  "),
    ("when it touches", "touch Coin\n  "),
    ("if a key is down", "if key left\n  "),
    ("if a key was pressed", "if pressed space\n  "),
    ("if it is clicked", "if clicked\n  "),
    ("if the mouse is on it", "if over\n  "),
    ("jump with physics", "if pressed space and ground\n  vy = 450"),
    ("if ... else", "if x > 100\n  x = 0\nelse\n  x += 1"),
    ("move", "x += 100 * dt"),
    ("go to the mouse", "x = mouse.x\ny = mouse.y"),
    ("make a berry", "make Coin at 0, 0"),
    ("remove it", "remove me"),
    ("a random number", "x = random(-100, 100)"),
    ("play a sound", "play coin"),
    ("play music", "play music \"song.mp3\" volume 0.5"),
    ("stop the music", "stop music"),
    ("a new level", "level Cave\n  make Coin at 0, 0"),
    ("a map of tiles", "map 32 at -160, 0\n  \"#...#\"\n  \"#####\""),
    ("a piece to share", "piece Enemy\n  speed = 100"),
    ("use a piece", "use Enemy"),
    ("next level", "next level"),
    ("this level again", "restart level"),
    ("the whole game again", "restart game"),
    ("sparks", "burst sparks"),
    ("an explosion", "burst explosion\nshake 12"),
    ("own particles", "burst dust 20 at x, y color 255 200 60"),
    ("flash the screen", "flash 0.2 seconds"),
    ("fade to black", "fade out 1 seconds"),
    ("make it dark", "dark = 0.8"),
    ("zoom the camera", "camera.zoom = 1.5"),
    ("move there softly", "glide x to 100 in 0.5"),
    ("play a clip", "animate \"run\""),
    ("a sound from here", "play coin here"),
    ("pause the game", "paused = 1"),
    ("an endless world", "every area 800 600\n  make Coin at area.x, area.y"),
    ("another language", "language German\n  \"Start\" = \"Los\""),
    ("repeat", "repeat 10\n  "),
    ("a note", "# "),
];
