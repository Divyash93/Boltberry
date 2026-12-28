//! Gamepads. All that are plugged in count as one, so it does not matter which one is used.

#[cfg(not(target_arch = "wasm32"))]
use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
#[cfg(not(target_arch = "wasm32"))]
use gilrs::{Axis, Button, EventType, Gilrs, GilrsBuilder};
use glam::Vec2;

/// A button of a gamepad. On a PlayStation gamepad A is the cross, B the circle, X the square
/// and Y the triangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad {
    /// The cross of arrows, or the left stick.
    Left,
    Right,
    Up,
    Down,
    A,
    B,
    X,
    Y,
    /// The upper buttons at the front.
    L1,
    R1,
    /// The lower ones. How far they are pulled is in [`Gamepad::triggers`].
    L2,
    R2,
    Start,
    Back,
}

#[cfg(not(target_arch = "wasm32"))]
const BUTTONS: [(Pad, Button); 14] = [
    (Pad::Left, Button::DPadLeft),
    (Pad::Right, Button::DPadRight),
    (Pad::Up, Button::DPadUp),
    (Pad::Down, Button::DPadDown),
    (Pad::A, Button::South),
    (Pad::B, Button::East),
    (Pad::X, Button::West),
    (Pad::Y, Button::North),
    (Pad::L1, Button::LeftTrigger),
    (Pad::R1, Button::RightTrigger),
    (Pad::L2, Button::LeftTrigger2),
    (Pad::R2, Button::RightTrigger2),
    (Pad::Start, Button::Start),
    (Pad::Back, Button::Select),
];

/// The numbers that browsers give to these buttons.
#[cfg(target_arch = "wasm32")]
const BUTTONS: [(Pad, u32); 14] = [
    (Pad::Left, 14),
    (Pad::Right, 15),
    (Pad::Up, 12),
    (Pad::Down, 13),
    (Pad::A, 0),
    (Pad::B, 1),
    (Pad::X, 2),
    (Pad::Y, 3),
    (Pad::L1, 4),
    (Pad::R1, 5),
    (Pad::L2, 6),
    (Pad::R2, 7),
    (Pad::Start, 9),
    (Pad::Back, 8),
];

/// A stick that nobody touches is never exactly in the middle. So far out counts as nothing.
const DEAD: f32 = 0.2;
/// The left stick counts as an arrow from here on, and stops doing so a bit later. With only one
/// limit it would flicker.
const ARROW: [f32; 2] = [0.5, 0.4];

/// What all gamepads do right now.
#[derive(Default)]
pub struct Gamepad {
    /// None if Windows can not look for gamepads.
    #[cfg(not(target_arch = "wasm32"))]
    source: Option<Gilrs>,
    down: [bool; BUTTONS.len()],
    pressed: [bool; BUTTONS.len()],
    arrows: [bool; 4],
    /// It can shake. That needs a second thread, so only games that use it have it.
    #[cfg(not(target_arch = "wasm32"))]
    can_rumble: bool,
    #[cfg(not(target_arch = "wasm32"))]
    rumbling: Option<Effect>,
    #[cfg(target_arch = "wasm32")]
    rumbling: bool,
    /// From -1 to 1. Up is 1.
    pub left: Vec2,
    pub right: Vec2,
    /// From 0 to 1.
    pub triggers: [f32; 2],
    /// How many are plugged in.
    pub count: usize,
}

/// The way a stick points, without shaking in the middle. Never longer than 1.
fn steady(stick: Vec2) -> Vec2 {
    let far = stick.length();
    if !(far > DEAD) {
        return Vec2::ZERO;
    }
    stick / far * ((far - DEAD) / (1.0 - DEAD)).min(1.0)
}

/// Which arrows (left, right, up, down) this stick stands for, if these were on before.
fn arrows(stick: Vec2, before: [bool; 4]) -> [bool; 4] {
    let far = [-stick.x, stick.x, stick.y, -stick.y];
    std::array::from_fn(|i| far[i] > ARROW[before[i] as usize])
}

/// The stick that is pushed further.
fn further(a: Vec2, b: Vec2) -> Vec2 {
    if b.length_squared() > a.length_squared() { b } else { a }
}

#[cfg(not(target_arch = "wasm32"))]
fn find(rumble: bool) -> Option<Gilrs> {
    match GilrsBuilder::new().with_force_feedback(rumble).build() {
        Ok(source) | Err(gilrs::Error::NotImplemented(source)) => Some(source),
        Err(_) => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Gamepad {
    pub(crate) fn new() -> Self {
        Self { source: find(false), ..Self::default() }
    }

    /// Gets ready for [`Gamepad::rumble`]. Does nothing if it was called before.
    pub fn expect_rumble(&mut self) {
        if !std::mem::replace(&mut self.can_rumble, true) {
            self.source = find(true).or(self.source.take());
        }
    }

    /// Lets every gamepad that can do it shake: how strongly, from 0 to 1, and for how many seconds.
    /// A new one takes the place of the last one.
    pub fn rumble(&mut self, strength: f32, seconds: f32) {
        self.expect_rumble();
        self.rumbling = None;
        let Some(source) = &mut self.source else { return };
        let pads: Vec<_> = source.gamepads().filter(|p| p.1.is_ff_supported()).map(|p| p.0).collect();
        // Not a number is no strength at all.
        if pads.is_empty() || !(strength > 0.0 && seconds > 0.0) {
            return;
        }
        let magnitude = (strength.min(1.0) * u16::MAX as f32) as u16;
        let time = Ticks::from_ms((seconds.min(10.0) * 1000.0) as u32);
        let shake = |kind| BaseEffect { kind, scheduling: Replay { play_for: time, ..Default::default() }, ..Default::default() };
        let made = EffectBuilder::new()
            .add_effect(shake(BaseEffectType::Strong { magnitude }))
            .add_effect(shake(BaseEffectType::Weak { magnitude }))
            .repeat(gilrs::ff::Repeat::For(time))
            .gamepads(&pads)
            .finish(source);
        // A gamepad that was pulled out just now is no reason to stop the game.
        self.rumbling = made.ok().filter(|e| e.play().is_ok());
    }

    pub fn stop_rumble(&mut self) {
        self.rumbling = None;
    }

    /// Asks all gamepads. Called once in each frame.
    pub(crate) fn look(&mut self) {
        let Some(source) = &mut self.source else { return };
        let mut hit = [false; BUTTONS.len()];
        while let Some(event) = source.next_event() {
            // Also finds a button that went down and up again within one frame.
            if let EventType::ButtonPressed(button, _) = event.event
                && let Some(i) = BUTTONS.iter().position(|b| b.1 == button)
            {
                hit[i] = true;
            }
        }
        let mut down = [false; BUTTONS.len()];
        let (mut left, mut right, mut triggers) = (Vec2::ZERO, Vec2::ZERO, [0.0f32; 2]);
        let mut count = 0;
        for (_, pad) in source.gamepads() {
            count += 1;
            for (down, (_, button)) in down.iter_mut().zip(BUTTONS) {
                *down |= pad.is_pressed(button);
            }
            // Of two sticks, the one that is pushed further counts.
            let stick = |x, y| Vec2::new(pad.value(x), pad.value(y));
            left = further(left, stick(Axis::LeftStickX, Axis::LeftStickY));
            right = further(right, stick(Axis::RightStickX, Axis::RightStickY));
            for (most, button) in triggers.iter_mut().zip([Button::LeftTrigger2, Button::RightTrigger2]) {
                *most = most.max(pad.button_data(button).map_or(0.0, |b| b.value()));
            }
        }
        self.count = count;
        self.take(down, hit, left, right, triggers);
    }
}

impl Gamepad {
    fn take(&mut self, mut down: [bool; BUTTONS.len()], hit: [bool; BUTTONS.len()], left: Vec2, right: Vec2, triggers: [f32; 2]) {
        (self.left, self.right) = (steady(left), steady(right));
        self.triggers = triggers.map(|t| if t > 0.05 { t.min(1.0) } else { 0.0 });
        self.arrows = arrows(left, self.arrows);
        for (down, arrow) in down.iter_mut().zip(self.arrows) {
            *down |= arrow;
        }
        for i in 0..down.len() {
            self.pressed[i] = (down[i] || hit[i]) && !self.down[i];
        }
        self.down = down;
    }

    /// True while this button is held down.
    pub fn down(&self, button: Pad) -> bool {
        self.down[button as usize]
    }

    /// True only in the frame in which this button went down.
    pub fn pressed(&self, button: Pad) -> bool {
        self.pressed[button as usize]
    }
}

/// Gamepads in a browser. It shows them only after a button of one was pressed.
#[cfg(target_arch = "wasm32")]
mod web {
    use super::{BUTTONS, Gamepad, further};
    use glam::Vec2;
    use js_sys::{Function, Object, Promise, Reflect};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{GamepadButton, GamepadMappingType};

    /// All that are plugged in now. A page may forbid gamepads to a game inside of it: then none.
    fn pads() -> Vec<web_sys::Gamepad> {
        let all = web_sys::window().and_then(|w| w.navigator().get_gamepads().ok());
        let pads = all.into_iter().flatten().filter(|p| !p.is_null() && !p.is_undefined());
        pads.map(|p| p.unchecked_into::<web_sys::Gamepad>()).filter(|p| p.connected()).collect()
    }

    /// Tells every gamepad that can shake to do something. Not every browser can do that.
    fn tell(what: &str, details: &[&JsValue]) -> Result<(), JsValue> {
        for pad in pads() {
            let motor = Reflect::get(&pad, &"vibrationActuator".into())?;
            if !motor.is_object() {
                continue;
            }
            let Ok(call) = Reflect::get(&motor, &what.into())?.dyn_into::<Function>() else { continue };
            if let Ok(done) = call.apply(&motor, &details.iter().collect())?.dyn_into::<Promise>() {
                // If the browser says no, it just does not shake.
                spawn_local(async { drop(JsFuture::from(done).await) });
            }
        }
        Ok(())
    }

    impl Gamepad {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        /// Gets ready for [`Gamepad::rumble`]. A browser is always ready.
        pub fn expect_rumble(&mut self) {}

        /// Lets every gamepad that can do it shake: how strongly, from 0 to 1, and for how many seconds.
        /// A new one takes the place of the last one.
        pub fn rumble(&mut self, strength: f32, seconds: f32) {
            self.stop_rumble();
            // Not a number is no strength at all.
            if !(strength > 0.0 && seconds > 0.0) {
                return;
            }
            let details = Object::new();
            // Browsers refuse more than 5 seconds.
            let time = (seconds.min(5.0) * 1000.0) as f64;
            for (name, value) in [("duration", time), ("strongMagnitude", strength.min(1.0) as f64), ("weakMagnitude", strength.min(1.0) as f64)] {
                let _ = Reflect::set(&details, &name.into(), &value.into());
            }
            self.rumbling = tell("playEffect", &[&"dual-rumble".into(), &details]).is_ok();
        }

        pub fn stop_rumble(&mut self) {
            if std::mem::take(&mut self.rumbling) {
                let _ = tell("reset", &[]);
            }
        }

        /// Asks all gamepads. Called once in each frame.
        pub(crate) fn look(&mut self) {
            let mut down = [false; BUTTONS.len()];
            let (mut left, mut right, mut triggers) = (Vec2::ZERO, Vec2::ZERO, [0.0f32; 2]);
            let pads = pads();
            self.count = pads.len();
            for pad in pads {
                let buttons = pad.buttons();
                let button = |i| Some(buttons.get(i)).filter(|b| b.is_object()).map(|b| b.unchecked_into::<GamepadButton>());
                for (down, (_, i)) in down.iter_mut().zip(BUTTONS) {
                    *down |= button(i).is_some_and(|b| b.pressed());
                }
                for (most, i) in triggers.iter_mut().zip([6, 7]) {
                    *most = most.max(button(i).map_or(0.0, |b| b.value() as f32));
                }
                // For a browser, up is -1.
                let axes = pad.axes();
                let axis = |i| axes.get(i).as_f64().unwrap_or(0.0) as f32;
                left = further(left, Vec2::new(axis(0), -axis(1)));
                // On a gamepad that the browser does not know, these can be anything.
                if pad.mapping() == GamepadMappingType::Standard {
                    right = further(right, Vec2::new(axis(2), -axis(3)));
                }
            }
            // A browser does not tell what happened between two frames.
            self.take(down, [false; BUTTONS.len()], left, right, triggers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: [bool; BUTTONS.len()] = [false; BUTTONS.len()];

    fn with(pad: Pad) -> [bool; BUTTONS.len()] {
        let mut all = NONE;
        all[pad as usize] = true;
        all
    }

    #[test]
    fn the_list_has_the_order_of_the_names() {
        for (i, (pad, _)) in BUTTONS.iter().enumerate() {
            assert_eq!(*pad as usize, i);
        }
    }

    #[test]
    fn sticks_are_calm_in_the_middle_and_full_at_the_edge() {
        assert_eq!(steady(Vec2::new(0.1, -0.12)), Vec2::ZERO);
        assert_eq!(steady(Vec2::new(f32::NAN, 0.0)), Vec2::ZERO);
        assert_eq!(steady(Vec2::new(-1.0, 0.0)), Vec2::new(-1.0, 0.0));
        // It starts slowly behind the dead zone, and corners are not faster.
        assert!(steady(Vec2::new(0.21, 0.0)).x < 0.02);
        assert!((steady(Vec2::new(1.0, 1.0)).length() - 1.0).abs() < 1e-6);
        assert!((steady(Vec2::new(0.0, 0.6)).y - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_left_stick_works_like_arrows() {
        let mut pad = Gamepad::default();
        let mut push = |x: f32, y: f32| {
            pad.take(NONE, NONE, Vec2::new(x, y), Vec2::ZERO, [0.0; 2]);
            let all = [Pad::Left, Pad::Right, Pad::Up, Pad::Down];
            (all.map(|b| pad.down(b)), all.map(|b| pad.pressed(b)))
        };
        assert_eq!(push(0.45, 0.0), ([false; 4], [false; 4]));
        assert_eq!(push(0.55, 0.0), ([false, true, false, false], [false, true, false, false]));
        // A bit back is still held, and not pressed again.
        assert_eq!(push(0.45, 0.0), ([false, true, false, false], [false; 4]));
        assert_eq!(push(0.55, 0.0).1, [false; 4]);
        assert_eq!(push(0.1, 0.0).0, [false; 4]);
        // In a corner two of them.
        assert_eq!(push(-0.7, 0.7).0, [true, false, true, false]);
        assert_eq!(push(0.0, -1.0).0, [false, false, false, true]);
    }

    #[test]
    fn buttons_are_pressed_once() {
        let mut pad = Gamepad::default();
        let a = with(Pad::A);
        let mut look = |down, hit| {
            pad.take(down, hit, Vec2::ZERO, Vec2::ZERO, [0.02, 0.5]);
            (pad.down(Pad::A), pad.pressed(Pad::A))
        };
        assert_eq!(look(a, a), (true, true));
        assert_eq!(look(a, NONE), (true, false));
        assert_eq!(look(NONE, NONE), (false, false));
        // So quick that it is up again already.
        assert_eq!(look(NONE, a), (false, true));
        assert_eq!(look(NONE, NONE), (false, false));
        assert_eq!(pad.triggers, [0.0, 0.5]);
        assert!(!pad.down(Pad::B));
    }

    #[test]
    fn it_works_without_a_gamepad() {
        let mut pad = Gamepad::new();
        pad.look();
        assert_eq!(pad.pressed.len(), BUTTONS.len());
    }
}
