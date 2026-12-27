//! Plays a state machine made in Osteon 2D: states with animations, and rules for going from one to the next.

use crate::character::Character;
use crate::data::{NONE, Skeleton};
use crate::read::{number, parse, text};
use serde_json::Value;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Test {
    On,
    Off,
    Triggered,
    More,
    Less,
    Same,
    Different,
}

#[derive(Clone, Debug)]
struct State {
    name: String,
    animation: u32,
    looped: bool,
    speed: f32,
    /// Blend by this parameter.
    clips: Vec<(f32, u32)>,
    parameter: usize,
}

#[derive(Clone, Debug)]
struct Way {
    /// NONE = from every state.
    from: u32,
    to: u32,
    exit: Option<f32>,
    fade: f32,
    interruptible: bool,
    /// Parameter, test, value to compare with.
    tests: Vec<(usize, Test, f32)>,
}

/// The states and rules. Read from ".states.json" or from an Osteon project that has a state machine in it.
#[derive(Clone, Debug)]
pub struct StateMachine {
    entry: u32,
    parameters: Vec<(String, f32)>,
    states: Vec<State>,
    ways: Vec<Way>,
}

impl StateMachine {
    pub fn from_json(json: &str, skeleton: &Skeleton) -> Result<StateMachine, String> {
        let root = parse(json)?;
        Self::from_value(root.get("osteon").and_then(|o| o.get("stateMachine")).unwrap_or(&root), skeleton)
    }

    pub(crate) fn from_value(root: &Value, sk: &Skeleton) -> Result<StateMachine, String> {
        let list = |j: &Value, key: &str| j.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
        let flag = |j: &Value, key: &str, normal: bool| j.get(key).and_then(Value::as_bool).unwrap_or(normal);
        if list(root, "states").is_empty() {
            return Err("There is no state machine in this file".into());
        }
        if number(root, "osteonStateMachine", 1.0) > 1.0 {
            return Err("This state machine was made by a newer Osteon 2D".into());
        }
        let parameters: Vec<(String, f32)> = list(root, "parameters")
            .iter()
            .map(|p| {
                let normal = if flag(p, "default", false) { 1.0 } else { number(p, "default", 0.0) };
                (text(p, "name").to_string(), if text(p, "type") == "trigger" { 0.0 } else { normal })
            })
            .collect();
        let parameter = |name: &str| parameters.iter().position(|p| p.0 == name).unwrap_or(usize::MAX);
        let animation = |name: &str| sk.animation(name).map_or(NONE, |a| a as u32);
        let states: Vec<State> = list(root, "states")
            .iter()
            .map(|s| State {
                name: text(s, "name").to_string(),
                animation: animation(text(s, "animation")),
                looped: flag(s, "loop", true),
                speed: number(s, "speed", 1.0),
                clips: list(s, "blend").iter().map(|c| (number(c, "at", 0.0), animation(text(c, "animation")))).filter(|c| c.1 != NONE).collect(),
                parameter: parameter(text(s, "blendParameter")),
            })
            .collect();
        let state = |name: &str| states.iter().position(|s| s.name == name).map(|i| i as u32);
        let mut ways = Vec::new();
        for t in list(root, "transitions") {
            let from = if flag(&t, "anyState", false) { Some(NONE) } else { state(text(&t, "from")) };
            let (Some(from), Some(to)) = (from, state(text(&t, "to"))) else { continue };
            let tests = list(&t, "conditions")
                .iter()
                .map(|c| {
                    let test = match text(c, "op") {
                        "false" => Test::Off,
                        "triggered" => Test::Triggered,
                        ">" => Test::More,
                        "<" => Test::Less,
                        "==" => Test::Same,
                        "!=" => Test::Different,
                        _ => Test::On,
                    };
                    (parameter(text(c, "param")), test, number(c, "value", 0.0))
                })
                .collect();
            let exit = t.get("exitTime").map(|_| number(&t, "exitTime", 1.0));
            ways.push(Way { from, to, exit, fade: number(&t, "mix", 0.2).max(0.0), interruptible: flag(&t, "interruptible", false), tests });
        }
        // Rules for every state come first.
        ways.sort_by_key(|w| w.from != NONE);
        Ok(StateMachine { entry: state(text(root, "entry")).unwrap_or(0), parameters, states, ways })
    }

    pub fn parameter_names(&self) -> impl Iterator<Item = &str> {
        self.parameters.iter().map(|p| p.0.as_str())
    }
}

/// Runs a `StateMachine` for one character, on its track 0.
#[derive(Clone, Debug)]
pub struct StateRunner {
    machine: Arc<StateMachine>,
    values: Vec<f32>,
    current: u32,
    /// The rule that is fading over now.
    way: Option<usize>,
    /// How often the animation has run through. Less than 0 = it has no length.
    phase: f32,
    last_phase: f32,
}

impl StateRunner {
    pub fn new(machine: Arc<StateMachine>) -> Self {
        let values = machine.parameters.iter().map(|p| p.1).collect();
        StateRunner { machine, values, current: NONE, way: None, phase: 0.0, last_phase: -1.0 }
    }

    /// Sets a parameter; for yes and no use 1 and 0. False when there is none with this name.
    pub fn set(&mut self, name: &str, value: f32) -> bool {
        let at = self.machine.parameters.iter().position(|p| p.0 == name);
        at.map(|i| self.values[i] = value).is_some()
    }
    /// A trigger is on until a rule has used it.
    pub fn trigger(&mut self, name: &str) -> bool {
        self.set(name, 1.0)
    }
    pub fn state(&self) -> &str {
        self.machine.states.get(self.current as usize).map_or("", |s| &s.name)
    }

    /// Use this instead of `Character::update`.
    pub fn update(&mut self, character: &mut Character, delta: f32) {
        self.step(character, delta);
        character.apply();
        character.place_bones();
    }

    fn value(&self, parameter: usize) -> f32 {
        self.values.get(parameter).copied().unwrap_or(0.0)
    }

    fn enter(&mut self, character: &mut Character, state: u32, way: Option<usize>) {
        let machine = self.machine.clone();
        let s = &machine.states[state as usize];
        let player = &mut character.player;
        let e = if s.clips.is_empty() {
            player.play(0, s.animation, s.looped)
        } else {
            player.play_blend(0, &s.clips, self.value(s.parameter), s.looped)
        };
        let fade = way.map_or(0.0, |w| machine.ways[w].fade);
        let entry = &mut player.entries[e as usize];
        entry.speed = s.speed;
        entry.mix_duration = fade;
        if fade <= 0.0 {
            player.drop_mix(e);
        }
        self.way = way.filter(|_| player.entries[e as usize].from != NONE);
        self.current = state;
        self.phase = 0.0;
        self.last_phase = -1e-6;
    }

    fn step(&mut self, character: &mut Character, delta: f32) {
        let machine = self.machine.clone();
        if self.current == NONE || character.player.current(0).is_none() {
            let state = if self.current == NONE { machine.entry } else { self.current };
            self.enter(character, state, None);
        } else {
            let s = &machine.states[self.current as usize];
            if !s.clips.is_empty() {
                character.set_blend(0, self.value(s.parameter));
            }
            self.last_phase = self.phase.max(0.0);
        }
        character.advance(delta);
        let Some(e) = character.player.current(0) else { return };
        let length = character.player.length(character.skeleton(), e);
        self.phase = if length > 0.0 { e.time / length } else { -1.0 };
        if e.from == NONE {
            self.way = None;
        }
        if self.way.is_some_and(|w| !machine.ways[w].interruptible) {
            return;
        }
        let looped = machine.states[self.current as usize].looped;
        let found = machine.ways.iter().position(|w| {
            let here = if w.from == NONE { w.to != self.current } else { w.from == self.current };
            here && w.exit.is_none_or(|exit| self.exit_reached(exit, looped)) && w.tests.iter().all(|t| self.passes(t))
        });
        if let Some(way) = found {
            for t in &machine.ways[way].tests {
                if t.1 == Test::Triggered && t.0 < self.values.len() {
                    self.values[t.0] = 0.0;
                }
            }
            self.enter(character, machine.ways[way].to, Some(way));
        }
    }

    fn exit_reached(&self, exit: f32, looped: bool) -> bool {
        self.phase < 0.0 || (self.phase >= exit && (!looped || (self.phase - exit).floor() > (self.last_phase - exit).floor()))
    }

    fn passes(&self, &(parameter, test, with): &(usize, Test, f32)) -> bool {
        let v = self.value(parameter);
        match test {
            Test::On | Test::Triggered => v != 0.0,
            Test::Off => v == 0.0,
            Test::More => v > with,
            Test::Less => v < with,
            Test::Same => v.round() == with.round(),
            Test::Different => v.round() != with.round(),
        }
    }
}
