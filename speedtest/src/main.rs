//! Boltberry speed test: how many moving sprites can this computer draw?
//!
//!   cargo run --release -p speedtest              the full test, 10,000 up to 1,000,000
//!   cargo run --release -p speedtest -- 50000     just watch 50,000 sprites
//!
//! Extra words, in any order: `size=8` for smaller sprites, `cutout` for hard edges, `world=5` for a world
//! that is 5 screens wide and high, so most of it is outside of the picture.
use boltberry::*;

const LEVELS: [usize; 6] = [10_000, 50_000, 100_000, 250_000, 500_000, 1_000_000];
const WARM_UP: f32 = 1.0;
const MEASURE: f32 = 4.0;

/// The values each sprite has: its speed along x, y and z, and how fast it turns.
const VX: usize = OWN;
const VY: usize = OWN + 1;
const VZ: usize = OWN + 2;
const TURN: usize = OWN + 3;

struct SpeedTest {
    /// How many screens wide and high the world is.
    world: f32,
    /// Some(n) when the user only wants to watch n sprites.
    watch: Option<usize>,
    size: f32,
    blend: Blend,
    level: usize,
    kind: Option<KindId>,
    count: usize,
    clock: f32,
    first_frame: u64,
    samples: Vec<FrameTimes>,
    skipped: bool,
    random: u32,
}

impl SpeedTest {
    fn random(&mut self) -> f32 {
        // xorshift: the same "random" numbers every run, so runs can be compared.
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random as f32 / u32::MAX as f32
    }

    fn fill(&mut self, engine: &mut Engine, count: usize) {
        let half = engine.size() * 0.5 * self.world;
        let table = engine.berries.table_mut(self.kind.unwrap());
        self.count = count;
        while table.len() < count {
            let x = (self.random() * 2.0 - 1.0) * half.x;
            let y = (self.random() * 2.0 - 1.0) * half.y;
            let row = table.add(x, y);
            table.column_mut(ANGLE)[row] = self.random() * 360.0;
            let mut look = Look::new(Vec2::splat(self.size));
            for c in &mut look.color[..3] {
                *c = (90.0 + self.random() * 165.0) as u8;
            }
            table.looks_mut()[row] = look;
            table.column_mut(VX)[row] = (self.random() - 0.5) * 300.0;
            table.column_mut(VY)[row] = (self.random() - 0.5) * 300.0;
            table.column_mut(TURN)[row] = (self.random() - 0.5) * 230.0;
        }
    }

    fn report(&mut self) {
        let n = self.samples.len().max(1) as f32;
        let average = |f: fn(&FrameTimes) -> f32| self.samples.iter().map(f).sum::<f32>() / n;
        let total = average(|t| t.total);
        let (update, wait, draw) =
            (average(|t| t.update), average(|t| t.wait), average(|t| t.draw));
        let mut frames: Vec<f32> = self.samples.iter().map(|t| t.total).collect();
        frames.sort_by(|a, b| b.total_cmp(a));
        let slow = &frames[..(frames.len() / 100).max(1)];
        let low = slow.len() as f32 / slow.iter().sum::<f32>();
        println!(
            "{:>9} {:>9.0} {:>11.0} {:>10.2} {:>10.2} {:>10.2} {:>10.2}{}",
            self.count,
            1.0 / total,
            low,
            total * 1e3,
            update * 1e3,
            draw * 1e3,
            wait * 1e3,
            if self.skipped { "   (window was hidden: do not trust)" } else { "" }
        );
    }
}

impl Game for SpeedTest {
    fn start(&mut self, engine: &mut Engine) {
        let (w, h, pixels) = berry();
        let texture = engine.add_texture(w, h, &pixels, Filter::Smooth);
        self.kind = Some(engine.berries.add_kind(Kind {
            texture,
            blend: self.blend,
            layer: 0.0,
            look: Look::new(Vec2::splat(self.size)),
            reach: 0.0,
            fields: vec![0.0; 4],
            half: None,
            visible: true,
            fixed: false,
        }));
        self.fill(engine, self.watch.unwrap_or(LEVELS[0]));

        let info = engine.gpu_info();
        println!("Graphics card : {} ({})", info.name, info.backend);
        println!("Window        : {} x {}", engine.size().x, engine.size().y);
        println!("Screen sync   : {}", info.present_mode);
        println!("Direct upload : {}", info.direct_upload);
        println!("Sprites       : {} px, {:?} edges, all moving and turning, 1 draw call\n", self.size, self.blend);
        println!("  sprites  avg FPS  slowest 1%   frame ms  moving ms sending ms waiting ms");
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        let half = engine.size() * 0.5 * self.world;
        let table = engine.berries.table_mut(self.kind.unwrap());
        let [x, y, z, angle, vx, vy, vz, turn] =
            table.columns_mut([X, Y, Z, ANGLE, VX, VY, VZ, TURN]);
        // One short loop for each direction: the CPU does several sprites at once in these.
        for ((x, vx), edge) in x.iter_mut().zip(vx).zip(std::iter::repeat(half.x)) {
            *x += *vx * dt;
            // Outside the window: head back in. Written without `if` so the CPU can do many at once.
            *vx = if x.abs() > edge { -vx.abs() * x.signum() } else { *vx };
        }
        for ((y, vy), edge) in y.iter_mut().zip(vy).zip(std::iter::repeat(half.y)) {
            *y += *vy * dt;
            *vy = if y.abs() > edge { -vy.abs() * y.signum() } else { *vy };
        }
        for (z, vz) in z.iter_mut().zip(vz) {
            *z += *vz * dt;
        }
        for (angle, turn) in angle.iter_mut().zip(turn) {
            *angle += *turn * dt;
        }

        let before = self.clock;
        self.clock += engine.times().total;
        if self.clock < WARM_UP {
            return;
        }
        if before < WARM_UP {
            // The first measured frame still holds setup time, so start with the next one.
            self.samples.clear();
            self.first_frame = engine.frames();
            return;
        }
        self.samples.push(engine.times());
        if self.clock < WARM_UP + MEASURE {
            return;
        }
        self.skipped = engine.frames() - self.first_frame < self.samples.len() as u64;
        self.report();
        let fps = self.samples.len() as f32 / MEASURE;
        engine.set_title(&format!("Boltberry: {} sprites, {fps:.0} FPS", self.count));
        self.clock = 0.0;
        if self.watch.is_none() {
            self.level += 1;
            match LEVELS.get(self.level) {
                Some(&count) => self.fill(engine, count),
                None => engine.quit(),
            }
        }
    }
}

/// Draws a small round berry with a shine and soft edges.
fn berry() -> (u32, u32, Vec<u8>) {
    let n = 32u32;
    let mut pixels = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let p = (Vec2::new(x as f32, y as f32) + 0.5) / n as f32 * 2.0 - 1.0;
            let edge = ((0.95 - p.length()) * 10.0).clamp(0.0, 1.0);
            let shine = (1.0 - (p - Vec2::new(-0.35, -0.35)).length() * 1.1).clamp(0.0, 1.0);
            let c = (150.0 + 105.0 * shine) as u8;
            pixels.extend([c, c, c, (edge * 255.0) as u8]);
        }
    }
    (n, n, pixels)
}

fn main() -> Result<(), String> {
    let (mut watch, mut size, mut blend, mut world) = (None, 16.0, Blend::Soft, 1.0);
    for word in std::env::args().skip(1) {
        if word == "cutout" {
            blend = Blend::Cutout;
        } else if let Some(Ok(n)) = word.strip_prefix("size=").map(str::parse) {
            size = n;
        } else if let Some(Ok(n)) = word.strip_prefix("world=").map(str::parse) {
            world = n;
        } else if let Ok(n) = word.replace(['_', ','], "").parse() {
            watch = Some(n);
        } else {
            return Err(format!(
                "I do not know \"{word}\". Try: cargo run --release -p speedtest -- 50000 size=8 cutout"
            ));
        }
    }
    let game = SpeedTest {
        world,
        watch,
        size,
        blend,
        level: 0,
        kind: None,
        count: 0,
        clock: 0.0,
        first_frame: 0,
        samples: Vec::new(),
        skipped: false,
        random: 0x9E37_79B9,
    };
    run(Config { title: "Boltberry speed test".into(), vsync: false, ..Default::default() }, game)
}
