//! What takes the time in a game: each block of a script, and the big parts of the engine.
//! It is only measured while somebody looks, see F3.

use boltberry_script::{Block, Program};
use web_time::Instant;

/// The parts of the engine that can be slow, in the order of [`Costs::parts`].
#[derive(Clone, Copy)]
pub enum Part {
    Physics,
    Chase,
    Children,
    Animation,
    Texts,
}

const PARTS: [&str; 5] = ["walls and physics", "chase, finding the way", "parent and child", "animations and particles", "writing texts"];

#[derive(Clone)]
pub struct Costs {
    /// Seconds since the last time somebody took them.
    blocks: Vec<f64>,
    parts: [f64; PARTS.len()],
    frames: u32,
}

/// One line of the list, slowest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Cost {
    /// The berry, or `game`. Empty for a part of the engine.
    pub who: String,
    pub what: String,
    /// Milliseconds in each picture.
    pub ms: f64,
}

impl Cost {
    pub fn line(&self) -> String {
        let name = if self.who.is_empty() { self.what.clone() } else { format!("{}: {}", self.who, self.what) };
        format!("{:.2} ms  {name}", self.ms)
    }
}

impl Costs {
    pub fn new(program: &Program) -> Self {
        Self { blocks: vec![0.0; program.blocks.len()], parts: [0.0; PARTS.len()], frames: 0 }
    }

    pub fn block(&mut self, block: usize, start: Instant) {
        self.blocks[block] += start.elapsed().as_secs_f64();
    }

    pub fn part(&mut self, part: Part, start: Instant) {
        self.parts[part as usize] += start.elapsed().as_secs_f64();
    }

    pub fn next_frame(&mut self) {
        self.frames += 1;
    }

    /// The slowest ones, and begins again.
    pub fn take(&mut self, program: &Program, most: usize) -> Vec<Cost> {
        let each = 1000.0 / self.frames.max(1) as f64;
        let of_block = |(block, seconds): (&Block, &f64)| Cost {
            who: block.kind.map_or("game".into(), |k| program.kinds[k].name.clone()),
            what: match program.line(block.at) {
                line if line.chars().count() > 30 => line.chars().take(29).chain(['…']).collect(),
                line => line.into(),
            },
            ms: seconds * each,
        };
        let of_part = |(name, seconds): (&&str, &f64)| Cost { who: String::new(), what: name.to_string(), ms: seconds * each };
        let mut all: Vec<Cost> = program.blocks.iter().zip(&self.blocks).map(of_block).chain(PARTS.iter().zip(&self.parts).map(of_part)).collect();
        // Less than this is not worth a look.
        all.retain(|c| c.ms >= 0.005);
        all.sort_by(|a, b| b.ms.total_cmp(&a.ms));
        all.truncate(most);
        *self = Self::new(program);
        all
    }
}
