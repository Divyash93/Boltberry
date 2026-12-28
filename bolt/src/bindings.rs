//! Keys with a name, like `keys jump space padA`. The player can choose other ones while playing.
//!
//! Everything here comes only from the keys of the frame, so going back in time works.

use boltberry_script::{Action, Asked, Ctx, KEYS, Press, Program};

/// Gamepad buttons with an own name begin here in [`KEYS`].
const FIRST_PAD: usize = KEYS.len() - 10;

/// Buttons that also press a key, see `add_pad`: the place of the button and of the key.
const ALSO: [(&str, &str); 3] = [("pada", "space"), ("padstart", "enter"), ("padback", "escape")];

#[derive(Clone, Default)]
pub struct Bindings {
    /// The keys of every action now.
    keys: Vec<Vec<usize>>,
    /// Where the scripts look if it is held down, and if it was just pressed.
    places: Vec<[Option<usize>; 2]>,
    /// The next key is for this action.
    waits: Option<usize>,
    /// A key was just chosen and is still down. The game does not see it.
    quiet: bool,
    /// The player uses the gamepad right now.
    pad: bool,
    /// The names of actions that are buttons on the screen, and if they can be seen.
    on_screen: Vec<Option<String>>,
    pub touches: bool,
}

/// How a key is called in a text.
pub fn title(key: usize) -> String {
    match KEYS[key] {
        "rightmouse" => "Right mouse".into(),
        "padstart" => "Start".into(),
        "padback" => "Back".into(),
        name => {
            let name = name.strip_prefix("pad").filter(|_| key >= FIRST_PAD).unwrap_or(name);
            big(name)
        }
    }
}

/// With a big letter at the beginning.
pub fn big(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

impl Bindings {
    pub fn new(program: &Program) -> Self {
        let place = |a: &Action| ["key", "pressed"].map(|word| program.find(&format!("{word} {}", a.name)));
        Self {
            keys: program.actions.iter().map(|a| a.keys.clone()).collect(),
            places: program.actions.iter().map(place).collect(),
            on_screen: program.actions.iter().enumerate().map(|(i, a)| program.game.phone.contains(&Press::Action(i)).then(|| big(&a.name))).collect(),
            ..Self::default()
        }
    }

    /// Takes over what the player chose before the script was changed.
    pub fn keep(&mut self, mine: &Program, old: &Self, before: &Program) {
        for (keys, action) in self.keys.iter_mut().zip(&mine.actions) {
            if let Some(i) = before.actions.iter().position(|a| a == action) {
                keys.clone_from(&old.keys[i]);
            }
        }
        self.pad = old.pad;
        self.touches = old.touches;
    }

    /// Tells the scripts about the keys of this frame. Call it before anything else happens.
    pub fn look(&mut self, ctx: &mut Ctx) {
        let host = &mut ctx.host;
        let count = KEYS.len();
        let pressed = |keys: &[u8], from: usize, to: usize| (from..to).find(|i| keys[count + i] != 0);
        let button = pressed(&host.keys, FIRST_PAD, count);
        let key = pressed(&host.keys, 0, FIRST_PAD);
        if button.is_some() || key.is_some() {
            self.pad = button.is_some();
        }
        if let Some(action) = self.waits {
            if let Some(new) = button.or(key) {
                self.waits = None;
                self.quiet = true;
                if KEYS[new] != "escape" {
                    // A button takes the place of the buttons, and a key that of the keys.
                    let keys = &mut self.keys[action];
                    keys.retain(|k| (*k >= FIRST_PAD) != (new >= FIRST_PAD));
                    keys.push(new);
                    keys.sort_by_key(|k| *k >= FIRST_PAD);
                }
            }
            host.keys.fill(0);
        } else if self.quiet {
            self.quiet = host.keys[..count].contains(&1);
            host.keys.fill(0);
        }
        for (action, places) in self.places.iter().enumerate() {
            for (part, place) in places.iter().enumerate() {
                if let Some(place) = place {
                    host.shared[*place] = self.on(action, &host.keys[part * count..][..count]) as u8 as f32;
                }
            }
        }
        self.write_names(ctx);
    }

    /// The key that a button on the screen stands for.
    pub fn first(&self, action: usize) -> usize {
        self.keys[action][0]
    }

    fn on(&self, action: usize, down: &[u8]) -> bool {
        let keys = &self.keys[action];
        let own_button = keys.iter().any(|k| *k >= FIRST_PAD);
        keys.iter().any(|k| {
            // Button A is also the space key. But not if the game has something else for it.
            let borrowed = ALSO.iter().find(|a| a.1 == KEYS[*k]).is_some_and(|a| {
                let button = KEYS.iter().position(|k| *k == a.0).expect("it has a name");
                down[button] != 0 && (own_button || self.keys.iter().any(|keys| keys.contains(&button)))
            });
            down[*k] != 0 && !borrowed
        })
    }

    /// For texts like `{key jump}`: the button if the player has a gamepad in the hands, or the key.
    pub fn write_names(&self, ctx: &mut Ctx) {
        let names = &mut ctx.host.key_names;
        names.resize(self.keys.len(), String::new());
        for (i, (name, keys)) in names.iter_mut().zip(&self.keys).enumerate() {
            let best = keys.iter().find(|k| (**k >= FIRST_PAD) == self.pad).or(keys.first());
            let new = match best {
                _ if self.waits == Some(i) => "...".into(),
                _ if self.touches && !self.pad && self.on_screen[i].is_some() => self.on_screen[i].clone().unwrap(),
                Some(key) => title(*key),
                None => String::new(),
            };
            if *name != new {
                *name = new;
            }
        }
    }

    /// Does what the scripts asked for in this frame.
    pub fn answer(&mut self, program: &Program, ctx: &mut Ctx) {
        for asked in &ctx.host.asked {
            match asked {
                Asked::Key(action) => self.waits = Some(*action),
                Asked::ResetKeys => {
                    self.waits = None;
                    self.keys = program.actions.iter().map(|a| a.keys.clone()).collect();
                }
                _ => {}
            }
        }
    }

    /// What the player chose, one action in each line.
    pub fn saved(&self, program: &Program) -> String {
        let changed = program.actions.iter().zip(&self.keys).filter(|(a, keys)| a.keys != **keys);
        let line = |(a, keys): (&Action, &Vec<usize>)| {
            let keys: Vec<_> = keys.iter().map(|k| KEYS[*k]).collect();
            format!("keys {} {}\n", a.name, keys.join(" "))
        };
        changed.map(line).collect()
    }

    /// Takes over one line of [`Bindings::saved`]. False if it is something else.
    pub fn use_saved(&mut self, program: &Program, line: &str) -> bool {
        let mut words = line.split_whitespace();
        let (Some("keys"), Some(name)) = (words.next(), words.next()) else { return false };
        let Some(action) = program.actions.iter().position(|a| a.name == name) else { return false };
        let keys: Vec<usize> = words.filter_map(|w| KEYS.iter().position(|k| *k == w)).collect();
        if !keys.is_empty() {
            self.keys[action] = keys;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "game\n  jumps = 0\n  shots = 0\n  keys jump space w padA\n  keys shoot x\n  every frame\n    if pressed jump\n      jumps += 1\n    if key shoot\n      shots += 1\n    if pressed f\n      ask key jump\n    if pressed r\n      reset keys\n";

    struct Test {
        program: Program,
        ctx: Box<Ctx>,
        bindings: Bindings,
        down: Vec<&'static str>,
    }

    impl Test {
        fn new() -> Self {
            let program = Program::new(&[SCRIPT]).unwrap_or_else(|e| panic!("{}", e.message));
            Self { ctx: Ctx::new(&program, 1), bindings: Bindings::new(&program), program, down: Vec::new() }
        }

        /// One frame with these keys down.
        fn frame(&mut self, down: &[&'static str]) -> [f32; 2] {
            self.ctx.host.keys.fill(0);
            for name in down {
                let i = KEYS.iter().position(|k| k == name).unwrap();
                self.ctx.host.keys[i] = 1;
                self.ctx.host.keys[i + KEYS.len()] = !self.down.contains(name) as u8;
            }
            self.down = down.to_vec();
            self.ctx.host.asked.clear();
            self.bindings.look(&mut self.ctx);
            unsafe { self.program.run(0, &mut self.ctx, &[], &[], 0, 1) };
            self.bindings.answer(&self.program, &mut self.ctx);
            ["jumps", "shots"].map(|n| self.ctx.host.shared[self.program.find(n).unwrap()])
        }
    }

    #[test]
    fn the_player_chooses_another_key() {
        let mut t = Test::new();
        assert_eq!(t.frame(&["space"]), [1.0, 0.0]);
        assert_eq!(t.frame(&["space", "x"]), [1.0, 1.0]);
        assert_eq!(t.ctx.host.key_names, ["Space", "X"]);
        t.frame(&[]);
        t.frame(&["f"]);
        t.frame(&["f"]);
        assert_eq!(t.ctx.host.key_names[0], "...");
        // The new key does nothing else as long as it is down.
        assert_eq!(t.frame(&["x"]), [1.0, 1.0]);
        assert_eq!(t.frame(&["x"]), [1.0, 1.0]);
        assert_eq!(t.ctx.host.key_names[0], "X");
        t.frame(&[]);
        assert_eq!(t.frame(&["space"]), [1.0, 1.0]);
        assert_eq!(t.frame(&["x"]), [2.0, 2.0]);
        // The button of the gamepad is still the same, and its name is shown now.
        assert_eq!(t.frame(&["pada", "space"]), [3.0, 2.0]);
        assert_eq!(t.ctx.host.key_names[0], "A");

        let saved = t.bindings.saved(&t.program);
        assert_eq!(saved, "keys jump x pada\n");
        let mut new = Test::new();
        assert!(new.bindings.use_saved(&new.program, saved.trim()));
        assert!(!new.bindings.use_saved(&new.program, "jumps 5") && !new.bindings.use_saved(&new.program, "keys fly x"));
        assert_eq!(new.frame(&["x"]), [1.0, 1.0]);

        t.frame(&["r"]);
        assert_eq!((t.bindings.saved(&t.program), t.frame(&["w"])), (String::new(), [4.0, 2.0]));
    }

    #[test]
    fn escape_stops_and_buttons_change_only_buttons() {
        let mut t = Test::new();
        t.frame(&["f"]);
        t.frame(&["escape"]);
        t.frame(&[]);
        assert_eq!(t.bindings.saved(&t.program), "");
        t.frame(&["f"]);
        t.frame(&["padb"]);
        t.frame(&[]);
        assert_eq!(t.bindings.saved(&t.program), "keys jump space w padb\n");
        // Button A is not the space key any more for something that has a button.
        assert_eq!(t.frame(&["pada", "space"]), [0.0, 0.0]);
        assert_eq!(t.frame(&["padb"]), [1.0, 0.0]);
    }

    #[test]
    fn keys_have_nice_names() {
        let name = |k: &str| title(KEYS.iter().position(|n| *n == k).unwrap());
        assert_eq!(["left", "p", "7", "rightmouse", "padl1", "padstart"].map(name), ["Left", "P", "7", "Right mouse", "L1", "Start"]);
        assert!(KEYS[FIRST_PAD..].iter().all(|k| k.starts_with("pad")) && !KEYS[FIRST_PAD - 1].starts_with("pad"));
    }
}
