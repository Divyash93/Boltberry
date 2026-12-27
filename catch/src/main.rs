//! Catch: a tiny game made with Boltberry. Catch the gold coins, stay away from the red rocks.
//!
//!   cargo run --release -p catch
//!
//! Move with the left and right arrow keys, or A and D. The score is in the window title.
use boltberry::*;

const WIDTH: f32 = 960.0;
const HEIGHT: f32 = 640.0;
const PLAYER_SPEED: f32 = 620.0;
const LIVES: u32 = 3;

/// The one value coins and rocks have: how fast they fall.
const FALL: usize = OWN;

struct Kinds {
    player: KindId,
    coin: KindId,
    rock: KindId,
}

#[derive(Default)]
struct Catch {
    kinds: Option<Kinds>,
    score: u32,
    best: u32,
    lives: u32,
    next_coin: f32,
    next_rock: f32,
    touches: Vec<(usize, usize)>,
    random: u32,
}

impl Catch {
    fn random(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 17;
        self.random ^= self.random << 5;
        self.random as f32 / u32::MAX as f32
    }

    fn drop_one(&mut self, engine: &mut Engine, kind: KindId) {
        let x = (self.random() - 0.5) * (WIDTH - 60.0);
        let speed = 170.0 + self.random() * 130.0 + self.score as f32 * 3.0;
        let table = engine.berries.table_mut(kind);
        let row = table.add(x, HEIGHT * 0.5 + 30.0);
        table.column_mut(FALL)[row] = speed;
    }

    fn show_score(&self, engine: &Engine) {
        engine.set_title(&format!(
            "Catch  |  Score {}  |  Lives {}  |  Best {}",
            self.score, self.lives, self.best
        ));
    }
}

impl Game for Catch {
    fn start(&mut self, engine: &mut Engine) {
        // The same part of the world is shown whatever size the window is.
        engine.auto_camera = false;
        engine.camera = Camera::flat(Vec2::ZERO, Vec2::new(WIDTH, HEIGHT));
        let (size, pixels) = ball();
        let texture = engine.add_texture(size, size, &pixels, Filter::Smooth);
        let mut kind = |size: f32, color: [u8; 4], layer: f32| {
            engine.berries.add_kind(Kind {
                texture,
                blend: Blend::Soft,
                layer,
                look: Look { color, ..Look::new(Vec2::splat(size)) },
                reach: size * 0.45,
                fields: vec![0.0],
                half: None,
                visible: true,
                fixed: false,
            })
        };
        let kinds = Kinds {
            player: kind(72.0, [110, 150, 255, 255], 1.0),
            coin: kind(32.0, [255, 205, 60, 255], 2.0),
            rock: kind(44.0, [235, 70, 70, 255], 3.0),
        };
        engine.berries.add(kinds.player, 0.0, -HEIGHT * 0.5 + 60.0);
        self.kinds = Some(kinds);
        self.lives = LIVES;
        self.show_score(engine);
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) {
        let &Kinds { player, coin, rock } = self.kinds.as_ref().unwrap();

        let left = engine.key(Key::ArrowLeft) || engine.key(Key::KeyA);
        let right = engine.key(Key::ArrowRight) || engine.key(Key::KeyD);
        let way = right as i32 as f32 - left as i32 as f32;
        let edge = WIDTH * 0.5 - 36.0;
        let x = &mut engine.berries.table_mut(player).column_mut(X)[0];
        *x = (*x + way * PLAYER_SPEED * dt).clamp(-edge, edge);

        self.next_coin -= dt;
        if self.next_coin <= 0.0 {
            self.next_coin = 0.55;
            self.drop_one(engine, coin);
        }
        self.next_rock -= dt;
        if self.next_rock <= 0.0 {
            self.next_rock = 1.3;
            self.drop_one(engine, rock);
        }

        for kind in [coin, rock] {
            let table = engine.berries.table_mut(kind);
            let [y, fall] = table.columns_mut([Y, FALL]);
            for (y, fall) in y.iter_mut().zip(fall) {
                *y -= *fall * dt;
            }
            for row in 0..table.len() {
                if table.column(Y)[row] < -HEIGHT * 0.5 - 40.0 {
                    table.remove(row);
                }
            }
        }

        let before = (self.score, self.lives);
        engine.berries.touching(player, coin, &mut self.touches);
        for &(_, row) in &self.touches {
            if engine.berries.table_mut(coin).remove(row) {
                self.score += 1;
            }
        }
        engine.berries.touching(player, rock, &mut self.touches);
        for &(_, row) in &self.touches {
            if engine.berries.table_mut(rock).remove(row) {
                self.lives = self.lives.saturating_sub(1);
            }
        }
        self.best = self.best.max(self.score);
        if self.lives == 0 {
            // Start again with an empty sky.
            for kind in [coin, rock] {
                let table = engine.berries.table_mut(kind);
                for row in 0..table.len() {
                    table.remove(row);
                }
            }
            (self.score, self.lives) = (0, LIVES);
        }
        if before != (self.score, self.lives) {
            self.show_score(engine);
        }
    }
}

/// A round ball with a shine. Each kind gives it its own colour.
fn ball() -> (u32, Vec<u8>) {
    let n = 64u32;
    let mut pixels = Vec::new();
    for y in 0..n {
        for x in 0..n {
            let p = (Vec2::new(x as f32, y as f32) + 0.5) / n as f32 * 2.0 - 1.0;
            let edge = ((0.97 - p.length()) * 20.0).clamp(0.0, 1.0);
            let shine = (1.0 - (p - Vec2::new(-0.35, -0.35)).length() * 1.1).clamp(0.0, 1.0);
            let c = (170.0 + 85.0 * shine) as u8;
            pixels.extend([c, c, c, (edge * 255.0) as u8]);
        }
    }
    (n, pixels)
}

fn main() -> Result<(), String> {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let game = Catch { random: time.map_or(1, |t| t.subsec_nanos()) | 1, ..Default::default() };
    let config = Config { width: WIDTH as u32, height: HEIGHT as u32, ..Default::default() };
    run(config, game)
}
