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
    /// More settings, if they are not there yet.
    pub settings: &'static [(&'static str, &'static str)],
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
    settings: &[],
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
    Ready {
        sign: Sign::Keys,
        name: "Walk seen from above",
        help: "Arrow keys or W A S D, and walls stop it",
        body: Some(Body::Physics),
        settings: &[("gravity", "0")],
        values: &[("speed", 250.0)],
        lines: "every frame\n  vx = 0\n  vy = 0\n  if key left or key a\n    vx = -speed\n  if key right or key d\n    vx = speed\n  if key up or key w\n    vy = speed\n  if key down or key s\n    vy = -speed",
        ..NOTHING
    },
    Ready {
        sign: Sign::Shoot,
        name: "Dash",
        help: "Shift: very fast for a moment",
        body: Some(Body::Physics),
        values: &[("dash", 0.0), ("looks_to", 1.0)],
        lines: "every frame\n  if key left or key a\n    looks_to = -1\n  if key right or key d\n    looks_to = 1\n  dash -= dt\n  if pressed shift and dash < -0.4\n    dash = 0.15\n    play shoot\n  if dash > 0\n    vx = looks_to * 900\n    vy = 0",
        ..NOTHING
    },
    Ready {
        sign: Sign::Body,
        name: "Crouch",
        help: "The down key makes it half as high",
        lines: "every frame\n  if key down or key s\n    scaley = 0.5\n  else\n    scaley = 1",
        ..NOTHING
    },
    Ready {
        sign: Sign::Move,
        name: "Climb ...",
        help: "A ladder: up and down while it touches it",
        asks: true,
        body: Some(Body::Physics),
        lines: "touch OTHER\n  vy = 900 * dt\n  if key up or key w\n    vy = 160\n  if key down or key s\n    vy = -160",
        ..NOTHING
    },
    Ready {
        sign: Sign::Jump,
        name: "Jump off walls: ...",
        help: "Space next to this wall jumps away from it",
        asks: true,
        body: Some(Body::Physics),
        lines: "every frame\n  if pressed space and not ground\n    if ray(x, y, x - 40, y, OTHER) < 40\n      vx = 400\n      vy = 450\n      play jump\n    if ray(x, y, x + 40, y, OTHER) < 40\n      vx = -400\n      vy = 450\n      play jump",
        ..NOTHING
    },
    Ready {
        sign: Sign::Repeat,
        name: "Walk to and fro",
        help: "100 to both sides of where it begins",
        values: &[("home", 0.0), ("way", 1.0)],
        lines: "start\n  home = x\nevery frame\n  x += way * 80 * dt\n  if x > home + 100\n    way = -1\n  if x < home - 100\n    way = 1",
        ..NOTHING
    },
    Ready {
        sign: Sign::Repeat,
        name: "Moving platform",
        help: "Solid, goes up and down and carries others",
        body: Some(Body::Solid),
        values: &[("home", 0.0), ("since", 0.0)],
        lines: "start\n  home = y\nevery frame\n  since += dt\n  y = home + sin(since * 90) * 80",
        ..NOTHING
    },
    Ready {
        sign: Sign::Eye,
        name: "Guard: sees ...",
        help: "It comes when the other one is near, and stays otherwise",
        asks: true,
        values: &[("sees", 300.0), ("speed", 120.0)],
        lines: "every frame\n  let away = distance(x, y, OTHER.x, OTHER.y)\n  # So that walls hide you: and ray(x, y, OTHER.x, OTHER.y, Wall) > away - 1\n  if away < sees and away > 4\n    x += (OTHER.x - x) / away * speed * dt\n    y += (OTHER.y - y) / away * speed * dt",
        ..NOTHING
    },
    Ready {
        sign: Sign::Destroyed,
        name: "Health: hurt by ...",
        help: "Three lives. After a hit it is safe for a second",
        asks: true,
        values: &[("health", 3.0), ("safe", 0.0)],
        lines: "every frame\n  safe = max(safe - dt, 0)\ntouch OTHER\n  if safe == 0\n    health -= 1\n    safe = 1\n    play hit\n    shake 6\n    if health <= 0\n      burst explosion\n      play explode\n      remove me",
        ..NOTHING
    },
    Ready {
        sign: Sign::Flag,
        name: "Checkpoint at ...",
        help: "It comes back to the last one that it touched after a fall",
        asks: true,
        values: &[("back_x", 0.0), ("back_y", 0.0)],
        lines: "start\n  back_x = x\n  back_y = y\ntouch OTHER\n  back_x = other.x\n  back_y = other.y\nevery frame\n  if y < back_y - 800\n    x = back_x\n    y = back_y\n    play lose",
        ..NOTHING
    },
    Ready {
        sign: Sign::Keys,
        name: "Use ... with E",
        help: "Next to it, the key E does something. Write what",
        asks: true,
        lines: "touch OTHER\n  if pressed e\n    play click",
        ..NOTHING
    },
    Ready {
        sign: Sign::Shoot,
        name: "Shoot to the mouse ...",
        help: "A click makes one that flies there. Give that one: Fly ahead",
        asks: true,
        lines: "every frame\n  if pressed mouse\n    make OTHER at x, y\n      angle = toward(x, y, mouse.x, mouse.y)\n    play shoot",
        ..NOTHING
    },
    Ready {
        sign: Sign::Bolt,
        name: "Fly ahead",
        help: "To where it is turned, for 3 seconds. For shots",
        values: &[("fast", 600.0), ("flown", 0.0)],
        lines: "every frame\n  x += cos(angle) * fast * dt\n  y += sin(angle) * fast * dt\n  flown += dt\n  if flown > 3\n    remove me",
        ..NOTHING
    },
    Ready {
        sign: Sign::Bolt,
        name: "Laser to the mouse",
        help: "A red line while the mouse is down",
        lines: "every frame\n  if key mouse\n    line to mouse.x, mouse.y color 255 60 60 thick 4",
        ..NOTHING
    },
    Ready {
        sign: Sign::Mouse,
        name: "Drag with the mouse",
        help: "Take it, move it and let it go",
        values: &[("taken", 0.0)],
        lines: "every frame\n  if over and pressed mouse\n    taken = 1\n  if not key mouse\n    taken = 0\n  if taken == 1\n    x = mouse.x\n    y = mouse.y",
        ..NOTHING
    },
    Ready {
        sign: Sign::Light,
        name: "Flicker like fire",
        help: "Its light is not always equally strong",
        settings: &[("light", "200 255 190 110")],
        lines: "every frame\n  bright = 1 + sin(time * 700) * 0.08 + random(-0.08, 0.08)",
        ..NOTHING
    },
    Ready {
        sign: Sign::Clock,
        name: "Slow motion",
        help: "While Q is down, time goes by slowly",
        lines: "every frame\n  if key q\n    time.speed = 0.3\n  else\n    time.speed = 1",
        ..NOTHING
    },
    Ready {
        sign: Sign::Clock,
        name: "Count down",
        help: "60 seconds for the whole game, then a sound. Show it: text {seconds_left}",
        shared: &[("seconds_left", 60.0)],
        game: "every 1 seconds\n  if seconds_left > 0\n    seconds_left -= 1\n    if seconds_left == 0\n      play lose",
        ..NOTHING
    },
    Ready {
        sign: Sign::Screen,
        name: "Seen only inside ...",
        help: "For lists that scroll with the wheel, and for windows",
        asks: true,
        setting: Some("inside"),
        lines: "every frame\n  y -= mouse.wheel * 40",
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
    ("a line or laser", "line to 100, 50 color 255 60 60 thick 4"),
    ("slow motion", "time.speed = 0.3"),
    ("look to the mouse", "angle = toward(x, y, mouse.x, mouse.y)"),
    ("tie with a rope", "tie to Coin rope 80 color 160 120 80"),
    ("sounds as if under water", "muffle = 0.8"),
    ("repeat", "repeat 10\n  "),
    ("a note", "# "),
];
