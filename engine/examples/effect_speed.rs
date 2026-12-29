//! How long one frame takes with particles, lights and screen effects. About a minute.
//! Keep the window visible.
//!
//!   cargo run --release -p boltberry --example effect_speed

use boltberry::*;
use std::time::Instant;

const TESTS: [&str; 13] = [
    "nothing",
    "100,000 particles, 8 big",
    "100,000 particles, 4 big",
    "20,000 particles, 24 big",
    "dark with 50 lights",
    "vignette and scanlines",
    "glow, grey and blocky",
    "all of light and color",
    "the widest bloom",
    "sharpen",
    "noise",
    "round blur",
    "everything at once",
];
const SECONDS: f32 = 1.0;

struct Speed {
    test: usize,
    round: usize,
    left: f32,
    skip: usize,
    last: Instant,
    frames: Vec<f32>,
    updates: Vec<f32>,
    all: Vec<[Vec<f32>; 2]>,
    clock: f32,
}

fn effect(size: f32) -> Effect {
    Effect {
        life: [1.6, 2.4],
        speed: [40.0, 400.0],
        direction: 90.0,
        spread: 360.0,
        size: [size; 2],
        color: [[255, 200, 80, 255], [255, 60, 20, 60]],
        gravity: 60.0,
        slow: 0.5,
        spin: 0.0,
        texture: None,
        glow: true,
        layer: 0.0,
        fixed: false,
    }
}

fn middle(list: &mut [f32]) -> f32 {
    list.sort_by(f32::total_cmp);
    list[list.len() / 2] * 1000.0
}

impl Game for Speed {
    fn start(&mut self, engine: &mut Engine) {
        println!("{:?}", engine.gpu_info());
        engine.eye.effects.set([8.0, 4.0, 24.0].map(effect).into());
        self.last = Instant::now();
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        let took = self.last.elapsed().as_secs_f32();
        self.last = Instant::now();
        if self.skip > 0 {
            self.skip -= 1;
        } else {
            self.frames.push(took);
            self.left -= took;
        }
        if self.left <= 0.0 {
            self.all[self.test][0].push(middle(&mut self.frames));
            self.all[self.test][1].push(middle(&mut self.updates));
            (self.frames, self.updates) = Default::default();
            (self.left, self.skip) = (SECONDS, 10);
            self.test += 1;
            engine.eye.effects.clear();
            engine.eye.lights = Lights::default();
            engine.eye.screen = Screen::default();
            if self.test == TESTS.len() {
                (self.test, self.round) = (0, self.round + 1);
                if self.round == 4 {
                    for (name, [frame, update]) in TESTS.iter().zip(&mut self.all) {
                        let frame = middle(frame) / 1000.0;
                        println!("{name:<28} {frame:6.2} ms a frame, {:5.0} FPS, {:.2} ms of it our own work", 1000.0 / frame, middle(update) / 1000.0);
                    }
                    engine.quit();
                    return;
                }
            }
        }
        let begun = Instant::now();
        self.clock += dt;
        let e = &mut engine.eye;
        e.effects.step(dt);
        let burst = |count| Burst { at: Vec2::ZERO, count, direction: None, color: None, over: 2.0 };
        if let Some((i, wanted)) = [None, Some((0, 100_000)), Some((1, 100_000)), Some((2, 20_000))].get(self.test).copied().flatten() {
            // As many new ones as were gone.
            let missing = wanted - e.effects.count().min(wanted);
            e.effects.burst(i, Burst { over: if missing > 50_000 { 2.0 } else { dt }, ..burst(missing) });
        }
        match self.test {
            4 => {
                e.lights.everywhere = [0.05; 3];
                let one = |i: i32| {
                    let at = Vec2::new((i as f32 + self.clock).sin() * 600.0, (i as f32 * 1.7 + self.clock).cos() * 330.0);
                    Light { at, reach: 150.0, color: [1.0, 0.7, 0.4], beam: Light::AROUND }
                };
                e.lights.shining[0] = (0..50).map(one).collect();
            }
            5 => (e.screen.vignette, e.screen.scanlines) = (0.5, 0.3),
            6 => (e.screen.glow, e.screen.grey, e.screen.blocky, e.screen.unit) = (0.6, 0.5, 4.0, 1.0),
            7.. => {
                let s = &mut e.screen;
                let any = |test| self.test == test || self.test == 12;
                if any(7) {
                    (s.exposure, s.brightness, s.contrast, s.shadows, s.highlights) = (0.3, 0.1, 0.1, 0.1, 0.1);
                    (s.temperature, s.tint, s.vibrance, s.saturation) = (0.3, 0.1, 0.2, 0.1);
                    s.tones = [([60, 110, 200], 0.3); 3];
                }
                if any(8) {
                    (s.glow, s.glow_size) = (1.0, 1.0);
                }
                if any(9) {
                    s.sharpen = 1.0;
                }
                if any(10) {
                    (s.noise, s.noise_seed) = (0.2, (self.clock * 24.0).floor());
                }
                if any(11) {
                    s.blur = 12.0;
                }
            }
            _ => {}
        }
        self.updates.push(begun.elapsed().as_secs_f32() + engine.times().draw);
    }
}

fn main() {
    let config = Config { title: "Effect speed".into(), vsync: false, ..Default::default() };
    let all = TESTS.map(|_| Default::default()).into();
    let game = Speed { test: 0, round: 0, left: SECONDS, skip: 30, last: Instant::now(), frames: Vec::new(), updates: Vec::new(), all, clock: 0.0 };
    if let Err(e) = run(config, game) {
        println!("{e}");
    }
}
