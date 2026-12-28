//! Runs dialogs: which step comes next, and the box with what is said.

use super::World;
use boltberry::{Berries, Vec2};
use boltberry_script::{Happens, Program, TALK_BERRIES};

/// The most answers that can be chosen from.
const ANSWERS: usize = 8;

/// Where everything about talking is. All of it is written by the steps of the dialog.
#[derive(Clone)]
pub struct Talk {
    at: usize,
    waits: usize,
    next: usize,
    picked: usize,
    count: usize,
    now: usize,
    name: usize,
    to: [usize; ANSWERS],
    options: [usize; ANSWERS],
    /// The kinds of the box: box, name, text, sign for more, answer.
    kinds: [usize; 5],
    /// The block for every step.
    steps: Vec<usize>,
}

const TEXT: usize = 2;
const ANSWER: usize = 4;

impl Talk {
    /// None if the game has no dialogs.
    pub fn new(program: &Program) -> Option<Self> {
        let find = |name: &str| program.find(name);
        let at = find("talk at")?;
        let place = |name: String| find(&name).expect("every game with a dialog has it");
        let kind = |name: &str| program.kinds.iter().position(|k| k.name == name).expect("it is added if it is missing");
        Some(Self {
            at,
            waits: place("talk waits".into()),
            next: place("talk next".into()),
            picked: place("talk picked".into()),
            count: place("talk count".into()),
            now: place("talking now".into()),
            name: place("talk name".into()),
            to: std::array::from_fn(|i| place(format!("talk to {}", i + 1))),
            options: std::array::from_fn(|i| place(format!("talk option {}", i + 1))),
            kinds: TALK_BERRIES.map(kind),
            // They stand behind each other, in this order.
            steps: (0..program.blocks.len()).filter(|i| matches!(program.blocks[*i].happens, Happens::Talk(_))).collect(),
        })
    }

    pub fn steps(&self) -> usize {
        self.steps.len()
    }
}

impl World {
    pub(super) fn is_talk_kind(&self, kind: usize) -> bool {
        self.talk.as_ref().is_some_and(|t| t.kinds.contains(&kind))
    }

    pub fn is_talking(&self) -> bool {
        self.talk.as_ref().is_some_and(|t| self.ctx.host.shared[t.waits] != 0.0)
    }

    pub(super) fn stop_talking(&mut self) {
        if let Some(t) = &self.talk {
            for place in [t.at, t.waits, t.next, t.picked, t.now] {
                self.ctx.host.shared[place] = 0.0;
            }
        }
    }

    /// While somebody talks, only the box sees the keys and the mouse. Call it before anybody else looks at them.
    pub(super) fn hear_answers(&mut self, berries: &mut Berries, dt: f32) {
        if !self.is_talking() {
            return;
        }
        let mouse = self.mouse_at.take().map(|m| [self.seen(m), m]);
        let program = self.program.clone();
        crate::menu::step(&program, &self.kinds, berries, &self.ctx.host.keys, true, mouse, self.eye, |k| self.is_talk_kind(k));
        self.ctx.dt = dt;
        let mine: Vec<bool> = (0..program.kinds.len()).map(|k| self.is_talk_kind(k)).collect();
        self.run_all(berries, |kind, happens| happens == Happens::Frame && kind.is_some_and(|k| mine[k]));
        self.go_on_talking(berries);
        self.mute();
        self.ctx.host.keys.fill(0);
    }

    /// Runs steps until somebody waits again, and shows what is said.
    pub(super) fn go_on_talking(&mut self, berries: &mut Berries) {
        let Some(t) = self.talk.clone() else { return };
        let get = |world: &Self, place: usize| world.ctx.host.shared[place];
        let picked = get(self, t.picked);
        match get(self, t.waits) as u32 {
            1 if get(self, t.next) != 0.0 => self.ctx.host.shared[t.waits] = 0.0,
            2 if picked >= 1.0 && picked <= get(self, t.count) => {
                self.ctx.host.shared[t.at] = get(self, t.to[picked as usize - 1]);
                self.ctx.host.shared[t.waits] = 0.0;
            }
            _ => {}
        }
        (self.ctx.host.shared[t.next], self.ctx.host.shared[t.picked]) = (0.0, 0.0);
        let mut steps = 0;
        while get(self, t.waits) == 0.0 && get(self, t.at) >= 1.0 {
            let block = t.steps.get(get(self, t.at) as usize - 1).filter(|_| steps < 1000);
            let Some(block) = block else {
                self.stop_talking();
                self.problem = Some("The dialogs lead to each other, but nobody ever says anything".into());
                break;
            };
            steps += 1;
            self.run(berries, *block, 0, 0);
            self.add_made(berries);
            // Answers that are not possible now are left out. Without any it goes on.
            if get(self, t.waits) == 2.0 {
                let count = get(self, t.count) as usize;
                let there: Vec<usize> = (0..count).filter(|i| get(self, t.to[*i]) >= 0.0).collect();
                for (to, from) in there.iter().enumerate() {
                    self.ctx.host.shared[t.to[to]] = get(self, t.to[*from]);
                    self.ctx.host.shared[t.options[to]] = get(self, t.options[*from]);
                }
                self.ctx.host.shared[t.count] = there.len() as f32;
                if there.is_empty() {
                    self.ctx.host.shared[t.waits] = 0.0;
                }
            }
        }
        self.ctx.host.shared[t.now] = (get(self, t.waits) != 0.0) as u8 as f32;
        self.show_talk(berries, &t);
    }

    /// Makes the berries of the box, or takes them away.
    fn show_talk(&mut self, berries: &mut Berries, t: &Talk) {
        let shared = &self.ctx.host.shared;
        let (talks, chooses) = (shared[t.waits] != 0.0, shared[t.waits] == 2.0);
        let column = |kind: usize, name: &str| self.program.kinds[kind].columns.iter().position(|c| c.0 == name);
        let text = berries.table(self.kinds[t.kinds[TEXT]]);
        let ready = column(t.kinds[TEXT], "ready").is_none_or(|c| text.column(c).iter().all(|r| *r != 0.0)) && !text.is_empty();
        let answers = if chooses { shared[t.count] as usize } else { 0 };
        let wanted = [talks, talks && shared[t.name] != 0.0, talks, talks && !chooses && ready].map(|w| w as usize);
        for (kind, count) in t.kinds.iter().zip(wanted.into_iter().chain([answers])) {
            let info = &self.program.kinds[*kind];
            let table = berries.table(self.kinds[*kind]);
            let rows: Vec<usize> = (0..table.len()).filter(|row| !table.is_leaving(*row)).collect();
            if rows.len() != count {
                for row in rows {
                    berries.table_mut(self.kinds[*kind]).remove(row);
                }
                for i in 0..count {
                    let mut values: Vec<f32> = info.columns.iter().map(|c| c.1).collect();
                    // Levels can change while somebody talks.
                    for (name, value) in [("stays always", 1.0), ("number", (i + 1) as f32)] {
                        if let Some(column) = column(*kind, name) {
                            values[column] = value;
                        }
                    }
                    // The answers stand above each other, the last one at the bottom.
                    values[info.place()[1]] += (count - 1 - i) as f32 * Vec2::from(info.size).y * 1.18;
                    if *kind == t.kinds[ANSWER] && i == 0 {
                        column(*kind, "chosen").into_iter().for_each(|c| values[c] = 1.0);
                    }
                    berries.table_mut(self.kinds[*kind]).add_values(&values);
                }
            }
        }
        let kind = t.kinds[ANSWER];
        if let (Some(words), Some(number)) = (column(kind, "words"), column(kind, "number")) {
            let [words, numbers] = berries.table_mut(self.kinds[kind]).columns_mut([words, number]);
            for (words, number) in words.iter_mut().zip(numbers) {
                if let Some(place) = (*number as usize).checked_sub(1).and_then(|i| t.options.get(i)) {
                    *words = self.ctx.host.shared[*place];
                }
            }
        }
    }

    /// Brings over what is said into a changed script.
    pub(super) fn keep_talking(&mut self, old: &Self) {
        let steps = |t: &Option<Talk>| t.as_ref().map(Talk::steps);
        if steps(&self.talk) != steps(&old.talk) {
            self.stop_talking();
        }
    }
}
