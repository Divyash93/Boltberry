//! Suggestions while a script is written: what can stand here, and what it does.

use super::code::KNOWN;
use boltberry_script::Program;

/// Where a word can stand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    /// At the very left.
    Top,
    /// Directly in a berry or piece, in `game`, or in both.
    Berry,
    Game,
    Both,
    /// In a block, where things happen.
    Do,
    /// In a calculation or a question.
    Value,
}

use At::*;

/// What is written, where it can stand, what it does, and words of other engines that find it too.
/// After `|` the cursor stops.
const ALL: &[(&str, At, &str, &str)] = &[
    ("game", Top, "Settings and values for the whole game", "project"),
    ("berry |", Top, "A new kind of berry", "object sprite class node entity"),
    ("level |", Top, "What is in this level", "scene map"),
    ("piece |", Top, "What many berries share", "component prefab"),
    ("dialog |", Top, "What is said, line by line", "talk"),
    ("effect |", Top, "Your own particles", "particles"),
    ("language |", Top, "The game in other words", "translate"),
    ("picture |", Berry, "How it looks: ball, square or \"coin.png\"", "sprite image texture"),
    ("color |", Berry, "Red, green and blue, from 0 to 255", "tint colour"),
    ("size |", Both, "How big, for every berry of this kind", "width height"),
    ("layer |", Berry, "What is in front. More is closer", "zindex order depth"),
    ("text \"|\"", Berry, "A text instead of a picture. {score} shows a value", "label string"),
    ("align left", Berry, "The left end of the text is at x", ""),
    ("align right", Berry, "The right end of the text is at x", ""),
    ("frames |", Berry, "How many frames of an animation are side by side", "spritesheet animation"),
    ("clip \"|\" 0 to 3 speed 12", Berry, "An animation out of some frames", "animation"),
    ("bones \"|\"", Berry, "A character that moves with bones", "skeleton spine rig"),
    ("skin \"|\"", Berry, "The clothes of a character", ""),
    ("video \"|\"", Berry, "Shows a video with its sound", "movie"),
    ("font \"|\"", Both, "The letters of a text", ""),
    ("corners |", Berry, "The corners of the picture keep their size", "nineslice 9slice border"),
    ("round |", Berry, "A box with round corners", "radius"),
    ("stands", Berry, "Who is lower on the screen is in front", "ysort"),
    ("pivot |", Berry, "It turns and grows around this point: left, top, 0 -20", "hinge anchor origin"),
    ("fixed", Berry, "It stays at its place on the screen", "hud ui canvas"),
    ("fixed top left", Berry, "It stays close to this corner", "anchor"),
    ("clear", Berry, "Screen effects do not change it", ""),
    ("parallax |", Berry, "How much it moves with the camera", "background scroll"),
    ("endless", Berry, "It is there again and again, side by side", "repeat tile background"),
    ("solid", Berry, "A wall or a floor. Nothing goes through", "static collider wall"),
    ("platform", Berry, "Solid only from above", "oneway"),
    ("physics", Berry, "It falls, is pushed and stops at walls", "rigidbody dynamic"),
    ("turns", Berry, "It tips over and rolls", "rotation"),
    ("box |", Berry, "Touches with a box: width and height", "collider rectangle"),
    ("capsule |", Berry, "Touches with a box with round ends", "collider"),
    ("reach |", Berry, "Touches with a circle, this far out", "collider radius"),
    ("shape |", Berry, "Touches with your own shape", "collider polygon"),
    ("bounce |", Berry, "0 stops when it lands, 1 jumps back", "restitution"),
    ("friction |", Berry, "0 slides like on ice", ""),
    ("weight |", Berry, "Heavier ones push lighter ones away", "mass"),
    ("gravity |", Both, "In a berry 1 is normal and 0 floats. In game: 900", "fall"),
    ("swims", Berry, "Water lifts it. wet says how much of it is in the water", "float buoyancy"),
    ("motor |", Berry, "It turns by itself on its hinge, in degrees each second", "wheel engine"),
    ("power |", Berry, "How strong its motor is", "torque"),
    ("wind | 90", Berry, "It blows things in its box: how strongly, and where to", "area effector fan"),
    ("magnet | 200", Berry, "It pulls things: how strongly, and how far", "point effector attract"),
    ("inside |", Berry, "It is only seen in the box of this berry", "mask scroll clip"),
    ("options | \"Easy\" \"Hard\"", Berry, "The player chooses one of these. The first one is 1", "dropdown select"),
    ("ignore |", Berry, "They go through each other", "layer mask"),
    ("light |", Berry, "It shines this far", "lamp glow"),
    ("bright |", Berry, "How strong its light is", ""),
    ("cone |", Berry, "It shines in one direction, so many degrees wide", "spotlight beam torch"),
    ("aim |", Berry, "Where its beam goes: 0 is right, 90 is up", "direction"),
    ("shadow", Berry, "Lamps do not shine through it", ""),
    ("relief", Berry, "Lamps make the picture look round", "normal"),
    ("water", Berry, "A lake with waves", ""),
    ("trail |", Berry, "A smooth line behind it, for so many seconds", "line"),
    ("thick |", Berry, "How wide the trail is", ""),
    ("stream |", Berry, "It leaves particles behind: smoke, fire", "particles emitter"),
    ("shader \"|\"", Both, "Your own shader", "material"),
    ("label \"|\"", Berry, "Words on it, for a button", "button"),
    ("choice", Berry, "It can be chosen with keys, gamepad and mouse", "button menu focus"),
    ("press |", Berry, "While a finger is on it, this key is down", "touch button phone"),
    ("slider | 0 to 1", Berry, "The player moves this value", ""),
    ("switch |", Berry, "The player turns this value on and off", "toggle checkbox"),
    ("bar | 0 to 100", Berry, "Shows how big a value is", "progress health"),
    ("field | \"Your name\"", Berry, "The player writes into this value", "input textbox"),
    ("wide |", Berry, "Longer texts go on in the next line", "wrap"),
    ("letters |", Berry, "So many letters come each second", "typewriter"),
    ("always", Berry, "It goes on in a pause", ""),
    ("blend |", Berry, "Seconds from one animation with bones to the next", "crossfade transition mix"),
    ("states |", Berry, "Names for what it is doing", "statemachine"),
    ("use |", Berry, "Everything from a piece", "component inherit"),
    ("group \"|\"", Berry, "Where it is in the list on the left", "folder"),
    ("title \"|\"", Game, "The name of the game", "name"),
    ("background |", Game, "The color behind everything", ""),
    ("pixels sharp", Game, "Pixel art stays sharp", "filter nearest"),
    ("window full", Game, "It begins on the whole screen", "fullscreen"),
    ("pace 60", Game, "At most 60 pictures each second", "fps frame limit battery"),
    ("window big", Game, "It begins in a big window", "maximized"),
    ("pointer off", Game, "Hides the mouse", "cursor"),
    ("icon \"|\"", Game, "The picture of the finished game", ""),
    ("version \"|\"", Game, "The version of the finished game", ""),
    ("author \"|\"", Game, "Who made it", ""),
    ("camera |", Game, "The camera follows this berry", "follow"),
    ("camera.speed |", Game, "How fast it follows. 8 is normal", "smooth damping"),
    ("camera.ahead |", Game, "It looks to where the berry will be", ""),
    ("camera.room |", Game, "Space to walk in before the camera moves", "deadzone"),
    ("camera |", Berry, "It shows what a camera sees that follows this berry", "split screen monitor"),
    ("camera world", Berry, "It shows the whole world, like a small map", "minimap"),
    ("camera.zoom |", Berry, "How close its camera is: 1 is normal", "minimap"),
    ("camera.angle |", Berry, "How far its camera is turned", "rotation"),
    ("camera.hides |", Berry, "Its camera does not show this berry", "layer mask"),
    ("camera.shows |", Berry, "Its camera shows only this berry", "layer mask"),
    ("fills left", Berry, "It fills this part of the window", "split screen player"),
    ("seen |", Berry, "Only this camera berry shows it", "minimap marker layer"),
    ("world |", Game, "How big the world is", "bounds limits"),
    ("save |", Game, "Keeps this value when the game is closed", "store load"),
    ("keys |", Game, "Your own name for some keys: keys jump space w", "input action mapping"),
    ("phone |", Game, "Buttons on a phone: phone stick jump", "touch mobile joystick"),
    ("list |", Game, "Many values in one: list scores", "array"),
    ("tile \"|\"", Game, "Which berry a letter of a map is", "tilemap"),
    ("music.volume |", Game, "How loud all music is, 1 is normal", "audio loud"),
    ("sound.volume |", Game, "How loud all sounds are, 1 is normal", "audio loud"),
    ("dark |", Game, "How dark it is without a light", "ambient night"),
    ("sun |", Game, "Berries with a shadow throw one, all in the same direction", "shadow daylight"),
    ("sun.angle |", Game, "Where the sun stands: 90 is above", ""),
    ("sun.length |", Game, "How long the shadows of the sun are", ""),
    ("echo |", Game, "Sounds echo like in a cave", "reverb"),
    ("muffle |", Game, "Sounds and music as if under water", "lowpass filter"),
    ("bloom |", Game, "Bright things shine", "glow"),
    ("vignette |", Game, "Dark corners", ""),
    ("exposure |", Game, "How much light the picture gets", ""),
    ("contrast |", Game, "Light and dark parts further apart", ""),
    ("saturation |", Game, "More or less of all colors", ""),
    ("sharpen |", Game, "Clear edges", ""),
    ("noise |", Game, "Dots like in an old film", "grain"),
    ("blur |", Game, "Everything around the middle is blurred", ""),
    ("scanlines |", Game, "Lines like an old television", "crt"),
    ("start", Both, "Runs once at the beginning", "ready init awake"),
    ("every frame", Both, "Runs again and again", "update process tick loop"),
    ("every | seconds", Both, "Runs again after so many seconds", "timer interval"),
    ("touch |", Berry, "Runs when it touches this berry. That one is: other", "collision trigger overlap collide hit"),
    ("state |", Berry, "Runs once when this state begins. Can have states inside", "statemachine nested"),
    ("any state", Berry, "Ways that work from every state", ""),
    ("if |", Do, "Only when this is true", "when"),
    ("else", Do, "Otherwise", ""),
    ("else if |", Do, "Otherwise, when this is true", "elif"),
    ("repeat |", Do, "So many times", "for loop"),
    ("for each item in |", Do, "Once for every value of a list", "foreach loop"),
    ("let | = ", Do, "A helper value for the lines around it", "var local const"),
    ("make | at x, y", Do, "Makes a new berry", "spawn instantiate create new"),
    ("remove me", Do, "Takes this berry away", "destroy delete free kill"),
    ("remove other", Do, "Takes away the one that it touches", "destroy delete"),
    ("remove all |", Do, "Takes away all of them", "destroy delete clear"),
    ("play |", Do, "Plays a sound: coin, jump, hit or \"my.wav\"", "sound audio sfx"),
    ("play music \"|\"", Do, "Music, again and again", "song"),
    ("stop music", Do, "Ends the music", ""),
    ("show \"|\"", Do, "Shows words in the title of the window", "print log debug"),
    ("glide | to 0 in 0.5", Do, "Moves a value there softly", "tween lerp animate smooth"),
    ("animate \"|\"", Do, "Plays an animation", ""),
    ("animate \"|\" in 0.3", Do, "Plays an animation with bones, blended in so many seconds", "blend crossfade"),
    ("go to |", Do, "Another level, or another state", "load change scene"),
    ("next level", Do, "Goes to the next level", "scene"),
    ("restart level", Do, "This level from the beginning", "reload reset"),
    ("restart game", Do, "Everything from the beginning", "reload reset"),
    ("burst |", Do, "Particles: sparks, explosion, smoke, magic", "particles emit"),
    ("shake |", Do, "Shakes the camera", "screenshake"),
    ("flash |", Do, "A bright flash, for so many seconds", ""),
    ("fade out 1 seconds", Do, "The screen gets black", "transition"),
    ("fade in 1 seconds", Do, "The picture comes back", "transition"),
    ("chase |", Do, "It finds its way there", "path navigation follow ai"),
    ("stick to |", Do, "It moves along with this berry", "parent attach child"),
    ("unstick", Do, "It goes its own way again", "detach"),
    ("tie to | rope 80", Do, "Ties it to the nearest one", "joint"),
    ("tie to | rope 80 color 160 120 80 breaks 5", Do, "A rope that you see and that breaks", "joint chain"),
    ("tie to | hinge at x, y", Do, "Both turn around this point. For wheels and doors", "joint pin"),
    ("tie to | hinge from -45 to 45", Do, "A hinge that turns only so far", "joint limit"),
    ("tie to | slide 90 from 0 to 200", Do, "Moves only along a line. For lifts", "joint slider prismatic rail"),
    ("tie to | weld", Do, "Both are like one thing", "joint fixed glue"),
    ("line to | color 255 60 60 thick 4", Do, "A line for this one picture", "laser beam draw"),
    ("time.speed = | 0.3", Do, "Slow motion. 1 is as usual", "bullet time scale"),
    ("untie", Do, "Cuts its ropes and hinges", "joint"),
    ("talk |", Do, "Begins a dialog", ""),
    ("add | to ", Do, "Puts a value into a list", "append push"),
    ("sort |", Do, "Sorts a list", ""),
    ("shuffle |", Do, "Mixes a list", ""),
    ("rumble", Do, "The gamepad shakes", "vibrate"),
    ("ask key |", Do, "The player chooses a new key", "rebind"),
    ("key |", Value, "Is this key down?", "input pressed isdown"),
    ("pressed |", Value, "Did this key go down just now?", "input justpressed keydown"),
    ("clicked", Value, "Was it clicked just now?", "mouse button"),
    ("over", Value, "Is the mouse over it?", "hover"),
    ("ground", Value, "1 while it stands on something", "isonfloor grounded"),
    ("other.|", Value, "A value of the one that it touches", ""),
    ("parent.|", Value, "A value of its parent", ""),
    ("mouse.x", Value, "Where the mouse is", "cursor"),
    ("mouse.y", Value, "Where the mouse is", "cursor"),
    ("stick.x", Value, "The left stick of a gamepad, from -1 to 1", "axis joystick"),
    ("stick.y", Value, "The left stick of a gamepad, from -1 to 1", "axis joystick"),
    ("x", Value, "Its place, sideways", "position"),
    ("y", Value, "Its place. Up is more", "position"),
    ("angle", Value, "How far it is turned, in degrees", "rotation"),
    ("scale", Value, "How big it is. 1 is normal", ""),
    ("vx", Value, "Its speed sideways, with physics", "velocity"),
    ("vy", Value, "Its speed upwards, with physics", "velocity"),
    ("spin", Value, "How fast it turns, with turns", "angularvelocity"),
    ("dt", Value, "Seconds since the last frame", "delta deltatime"),
    ("time", Value, "Seconds since the start", ""),
    ("paused", Value, "1 stops everything", "pause"),
    ("state", Value, "What it is doing now", ""),
    ("lasted", Value, "Seconds in this state", ""),
    ("music.volume", Value, "How loud all music is, 1 is normal", "audio loud"),
    ("sound.volume", Value, "How loud all sounds are, 1 is normal", "audio loud"),
    ("width", Value, "How wide the game is", "screen"),
    ("height", Value, "How high the game is", "screen"),
    ("random(|, )", Value, "Any number between two", "rand range"),
    ("clamp(|, 0, 9)", Value, "Never less and never more than these", ""),
    ("distance(|, y, x2, y2)", Value, "How far two places are apart", "length"),
    ("count(|)", Value, "How many there are", "length size"),
    ("toward(x, y, |, mouse.y)", Value, "Into which direction it is, in degrees", "angle look aim"),
    ("tied", Value, "With how many others it is tied now", "joint broken"),
    ("ray(x, y, |, y, Wall)", Value, "How far it is to the first Wall on the way", "raycast"),
    ("min(|, )", Value, "The smaller one", ""),
    ("max(|, )", Value, "The bigger one", ""),
    ("abs(|)", Value, "Without the minus", ""),
    ("sign(|)", Value, "-1, 0 or 1", ""),
    ("sqrt(|)", Value, "Square root", ""),
    ("round(|)", Value, "The nearest whole number", ""),
    ("floor(|)", Value, "Down to a whole number", "int"),
    ("ceil(|)", Value, "Up to a whole number", ""),
    ("sin(|)", Value, "Swings between -1 and 1, in degrees", "wave"),
    ("cos(|)", Value, "Swings between -1 and 1, in degrees", "wave"),
    ("has(|, )", Value, "Is this in the list?", "contains"),
    ("pick(|)", Value, "Any one of a list, by chance", "random choice"),
    ("sum(|)", Value, "All values of a list together", ""),
    ("and |", Value, "Both must be true", "&&"),
    ("or |", Value, "One of them must be true", "||"),
    ("not |", Value, "The opposite", "!"),
];

/// Names out of the game.
#[derive(Default)]
pub struct Names {
    pub berries: Vec<String>,
    pub pieces: Vec<String>,
    pub levels: Vec<String>,
    pub dialogs: Vec<String>,
    pub shared: Vec<String>,
    pub lists: Vec<String>,
    pub effects: Vec<String>,
    /// Berry, and the names of its values.
    pub own: Vec<(String, Vec<String>)>,
    /// Keys, and the game's own names for them.
    pub keys: Vec<String>,
    pub pictures: Vec<String>,
    pub sounds: Vec<String>,
}

impl Names {
    pub fn of(program: &Program) -> Self {
        let plain = |n: &&String| !n.contains(' ');
        Self {
            berries: program.kinds.iter().map(|k| k.name.clone()).filter(|n| !n.contains(' ')).collect(),
            levels: program.levels.clone(),
            dialogs: program.dialogs.clone(),
            shared: program.shared.iter().map(|s| &s.0).filter(plain).cloned().collect(),
            lists: program.lists.iter().map(|l| l.name.clone()).collect(),
            effects: program.effects.iter().map(|e| e.name.clone()).collect(),
            own: program.kinds.iter().map(|k| (k.name.clone(), k.columns.iter().map(|c| &c.0).filter(plain).cloned().collect())).collect(),
            keys: program.actions.iter().map(|a| a.name.clone()).chain(boltberry_script::KEYS.map(String::from)).collect(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    /// What is shown and written, and where the cursor is then.
    pub text: String,
    pub cursor: usize,
    pub help: String,
}

impl Hint {
    /// With a mark where something is missing.
    pub fn shown(&self) -> String {
        self.text.trim_end().replacen("  ", " … ", 1)
    }
}

/// Everything that fits, and how many bytes before the cursor it takes the place of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hints {
    pub all: Vec<Hint>,
    pub typed: usize,
}

const MOST: usize = 8;

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// What could be written at this place of a script. Without `asked`, only when a word was begun.
pub fn hints(text: &str, at: usize, names: &Names, asked: bool) -> Hints {
    let none = Hints::default();
    let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let line = &text[line_start..at];
    // Nothing in the middle of a word, and nothing in notes.
    if text[at..].chars().next().is_some_and(is_word) || line.contains('#') && !line.contains("\"#") {
        return none;
    }
    if line.matches('"').count() % 2 == 1 {
        return files(line, names);
    }
    let typed: String = line.chars().rev().take_while(|c| is_word(*c)).collect::<Vec<_>>().into_iter().rev().collect();
    let before = &line[..line.len() - typed.len()];
    if typed.starts_with(|c: char| c.is_ascii_digit()) || typed.is_empty() && !asked && !before.ends_with('.') {
        return none;
    }
    let first = before.trim().is_empty();
    let indent = |l: &str| l.len() - l.trim_start().len();
    // The part that the line is in, and the block in it.
    let above: Vec<&str> = text[..line_start].lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).collect();
    let part = above.iter().rposition(|l| indent(l) == 0);
    let part_line = part.map_or("", |i| above[i].trim());
    let (word, own_name) = part_line.split_once(' ').unwrap_or((part_line, ""));
    let inside = part.map_or(&above[..0], |i| &above[i + 1..]);
    let here = indent(before);
    let settings_at = inside.first().map_or(here, |l| indent(l));
    let own: Vec<String> = {
        let known = names.own.iter().find(|o| o.0 == own_name).map_or(Vec::new(), |o| o.1.clone());
        // Values that were only just written.
        let new = inside.iter().filter_map(|l| {
            let l = l.trim();
            let (name, rest) = l.strip_prefix("let ").unwrap_or(l).split_once(' ')?;
            (rest.starts_with("= ") && name.chars().all(is_word)).then(|| name.to_string())
        });
        let mut all: Vec<String> = Vec::new();
        known.into_iter().chain(new).for_each(|n| if !all.contains(&n) { all.push(n) });
        all
    };

    let mut found: Vec<(u8, Hint)> = Vec::new();
    let low = typed.to_lowercase();
    let mut offer = |shown: &str, help: &str, also: &str, plus: u8| {
        let name = shown.trim_start_matches('"').split(['|', '"']).next().unwrap_or("").trim_end().to_lowercase();
        let good = if name.starts_with(&low) {
            0
        } else if low.len() >= 3 && (also.split(' ').any(|w| w.starts_with(&low)) || name.contains(&low)) {
            4
        } else {
            return;
        };
        let cursor = shown.find('|').unwrap_or(shown.len());
        let text = shown.replacen('|', "", 1);
        // What is there already is no help.
        if text != typed && !found.iter().any(|f| f.1.text == text) {
            found.push((good + plus, Hint { text, cursor, help: help.into() }));
        }
    };
    macro_rules! names_of {
        ($all:expr, $help:expr, $plus:expr) => {
            $all.iter().for_each(|n| offer(n, $help, "", $plus))
        };
    }

    let words: Vec<&str> = before.split_whitespace().collect();
    let last = words.last().copied().unwrap_or("");
    if let Some(owner) = before.strip_suffix('.') {
        // The values of another berry.
        let owner: String = owner.chars().rev().take_while(|c| is_word(*c)).collect::<Vec<_>>().into_iter().rev().collect();
        let touched = || inside.iter().rev().find_map(|l| l.trim().strip_prefix("touch "));
        let who = if owner == "other" { touched().unwrap_or("") } else { &owner };
        match names.own.iter().find(|o| o.0 == who) {
            Some((_, all)) => names_of!(all, &format!("A value of {who}"), 0),
            None if owner == "me" => names_of!(&own, "Its own value", 0),
            None => {}
        }
    } else if first && here == 0 {
        ALL.iter().filter(|a| a.1 == Top).for_each(|a| offer(a.0, a.2, a.3, 0));
    } else if first {
        let direct = here <= settings_at;
        let blocks = ["game", "berry", "piece", "level", "dialog"].contains(&word);
        for (shown, at, help, also) in ALL {
            let fits = match at {
                Top | Value => false,
                Berry => direct && ["berry", "piece"].contains(&word),
                Game => direct && word == "game",
                Both => direct && ["berry", "piece", "game"].contains(&word),
                Do => blocks && (!direct || word == "level" || word == "dialog"),
            };
            if fits {
                offer(shown, help, also, 0);
            }
        }
        if !direct {
            names_of!(&own, "Its own value", 1);
            names_of!(&names.shared, "A value of the game", 1);
        }
    } else if last == "key" || last == "pressed" || words[0] == "keys" && words.len() > 1 || words[0] == "press" {
        names_of!(&names.keys, "A key", 0);
    } else if ["make", "touch", "ignore", "inside", "camera", "camera.hides", "camera.shows", "seen", "chase", "tile"].contains(&words[0]) && words.len() <= 2 || ["to", "all"].contains(&last) && ["stick", "tie", "remove"].contains(&words[0]) {
        names_of!(&names.berries, "A berry", 0);
        if words[0] != "make" {
            names_of!(&names.pieces, "Every berry with this piece", 1);
        }
    } else if words[0] == "use" {
        names_of!(&names.pieces, "A piece", 0);
    } else if words[0] == "talk" {
        names_of!(&names.dialogs, "A dialog", 0);
    } else if words == ["go", "to"] {
        names_of!(&names.levels, "A level", 0);
    } else if words == ["play"] {
        names_of!(&boltberry::SOUNDS.map(String::from), "A ready made sound", 0);
        offer("music \"|\"", "Music, again and again", "song", 0);
    } else if words == ["picture"] {
        offer("ball", "A round ball", "circle", 0);
        offer("square", "A plain square", "box rectangle", 0);
        names.pictures.iter().for_each(|p| offer(&format!("\"{p}\""), "A file of this game", p, 0));
    } else if words == ["burst"] || words == ["stream"] {
        names_of!(&["sparks", "explosion", "smoke", "fire", "dust", "magic"].map(String::from), "Ready made particles", 0);
        names_of!(&names.effects, "Your own particles", 0);
    } else if words == ["pivot"] || words == ["fixed"] {
        names_of!(&["left", "right", "top", "bottom"].map(String::from), "This side", 0);
    } else if ["berry", "level", "piece", "dialog", "effect", "let", "state", "states"].contains(&words[0]) && words.len() == 1 {
        // A new name. Nobody can guess it.
    } else if words[0] == "game" || !(words.contains(&"=") || ["+=", "-=", "*=", "/="].iter().any(|w| words.contains(w)) || ["if", "else", "make", "repeat", "glide", "go", "add", "for", "every", "sort", "shuffle", "slider", "bar", "switch", "field", "options", "save"].contains(&words[0]) || before.contains('(')) {
        // Settings with numbers.
    } else {
        names_of!(&own, "Its own value", 0);
        names_of!(&names.shared, "A value of the game", 0);
        names_of!(&names.lists, "A list", 0);
        if !["glide", "sort", "shuffle", "slider", "bar", "switch", "field", "options", "save"].contains(&words[0]) {
            ALL.iter().filter(|a| a.1 == Value).for_each(|a| offer(a.0, a.2, a.3, 1));
            names_of!(&names.berries, "The first one of these berries", 2);
        }
    }
    // A whole word stands there. A list in front of the text would only be in the way, if it can not go on.
    found.sort_by_key(|f| f.0);
    let goes_on = found.iter().any(|f| f.0 == 0 && f.1.text.trim_end().strip_prefix(&typed).is_some_and(|rest| rest.starts_with(' ')));
    if !asked && !goes_on && (KNOWN.contains(&typed.as_str()) || own.contains(&typed) || names.berries.contains(&typed) || names.shared.contains(&typed)) {
        return none;
    }
    found.truncate(MOST);
    Hints { all: found.into_iter().map(|f| f.1).collect(), typed: typed.len() }
}

/// Names of files, inside of quotes.
fn files(line: &str, names: &Names) -> Hints {
    let (before, typed) = line.rsplit_once('"').unwrap_or(("", line));
    let all = match before.trim() {
        "picture" | "relief" | "icon" => &names.pictures,
        "play" | "play music" => &names.sounds,
        _ => return Hints::default(),
    };
    let low = typed.to_lowercase();
    let fits = all.iter().filter(|n| n.to_lowercase().contains(&low) && **n != typed).take(MOST);
    let hint = |n: &String| Hint { text: n.clone(), cursor: n.len(), help: "A file of this game".into() };
    Hints { all: fits.map(hint).collect(), typed: typed.len() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "game\n  score = 0\n  list bag\n  start\n    make Coin at 0, 0\n\nberry Coin\n  worth = 5\n\nberry Player\n  speed = 200\n  touch Coin\n    score += other.worth\n";

    fn names() -> Names {
        let program = Program::new(&[GAME]).unwrap_or_else(|e| panic!("{}", e.message));
        Names { pictures: vec!["hero.png".into(), "coin.png".into()], ..Names::of(&program) }
    }

    /// The hints at the end of these lines, behind the game.
    fn after(lines: &str) -> Vec<String> {
        let text = format!("{GAME}{lines}");
        hints(&text, text.len(), &names(), false).all.into_iter().map(|h| h.text).collect()
    }

    #[test]
    fn it_knows_what_can_stand_where() {
        assert_eq!(after("ber"), ["berry "]);
        assert_eq!(after("  phy"), ["physics"]);
        assert_eq!(after("  every"), ["every frame", "every  seconds"], "a whole word that goes on");
        assert_eq!(after("  every frame\n    phy"), Vec::<String>::new(), "a setting is not an instruction");
        assert_eq!(after("  every frame\n    make C"), ["Coin"]);
        assert_eq!(after("  every frame\n    x += sp")[0], "speed");
        assert!(after("  every frame\n    if key lef").contains(&"left".into()));
        assert_eq!(after("  touch Coin\n    score += other.wo"), ["worth"]);
        assert_eq!(after("  every frame\n    score = Player.spe"), ["speed"]);
        assert_eq!(after("  jumps = 2\n  every frame\n    ju"), ["jumps"], "a value that was only just written");
        assert_eq!(after("  picture \"he"), ["hero.png"]);
        assert_eq!(after("  picture he"), ["\"hero.png\""]);
    }

    #[test]
    fn words_of_other_engines_help_too() {
        assert_eq!(after("  every frame\n    spawn"), ["make  at x, y"]);
        assert!(after("  update").contains(&"every frame".into()));
        assert!(after("  collision").contains(&"touch ".into()));
        assert!(after("  every frame\n    destroy").contains(&"remove me".into()));
    }

    #[test]
    fn it_is_quiet_when_it_would_be_in_the_way() {
        for lines in ["  solid", "  size 3", "  # phy", "berry Pla", "  every frame\n    x += speed", "  text \"phy", "  ", ""] {
            assert_eq!(after(lines), Vec::<String>::new(), "{lines:?}");
        }
        let text = format!("{GAME}  phy");
        assert!(hints(&text, text.len() - 1, &names(), false).all.is_empty(), "in the middle of a word");
        assert_eq!(hints(&format!("{GAME}  "), GAME.len() + 2, &names(), true).all.len(), MOST, "asked for");
    }

    #[test]
    fn every_hint_starts_with_a_real_word() {
        for (shown, at, help, _) in ALL {
            let word: String = shown.chars().take_while(|c| is_word(*c)).collect();
            assert!(KNOWN.contains(&word.as_str()) || ["x", "y", "angle"].contains(&word.as_str()), "{word}");
            assert!(!help.is_empty() && help.len() < 60 && !help.ends_with('.'), "{shown}: {help}");
            assert!(*at != Value || !shown.contains('"'));
        }
    }
}
