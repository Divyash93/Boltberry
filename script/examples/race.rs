//! Races compiled scripts against the same work written by hand in Rust. About 15 seconds.
//!
//!   cargo run --release -p boltberry-script --example race
use boltberry_script::{Ctx, Program};
use std::time::Instant;

const FALL: &str = "
berry Coin
  fall = 1
  every frame
    y -= fall * dt
    if y < -360
      remove me
";

const BOUNCE: &str = "
berry Drop
  vx = 0
  vy = 0
  every frame
    x += vx * dt
    y += vy * dt
    if x > 640 or x < -640
      vx = -sign(x) * abs(vx)
    if y > 360 or y < -360
      vy = -sign(y) * abs(vy)
";

const WAVE: &str = "
berry Leaf
  speed = 1
  every frame
    angle += speed * dt
    x += sin(angle) * dt
    y += cos(angle) * dt
";

type Columns = Vec<Vec<f32>>;

fn sign(v: f32) -> f32 {
    if v > 0.0 { 1.0 } else if v < 0.0 { -1.0 } else { 0.0 }
}

fn fall(c: &mut Columns, dt: f32, removed: &mut Vec<u32>) {
    let [_, y, _, _, fall] = &mut c[..] else { unreachable!() };
    for (row, (y, fall)) in y.iter_mut().zip(&*fall).enumerate() {
        *y -= fall * dt;
        if *y < -360.0 {
            removed.push(row as u32);
        }
    }
}

fn bounce(c: &mut Columns, dt: f32, _: &mut Vec<u32>) {
    let [x, y, _, _, vx, vy] = &mut c[..] else { unreachable!() };
    for (((x, y), vx), vy) in x.iter_mut().zip(y).zip(vx).zip(vy) {
        *x += *vx * dt;
        *y += *vy * dt;
        *vx = if *x > 640.0 || *x < -640.0 { -sign(*x) * vx.abs() } else { *vx };
        *vy = if *y > 360.0 || *y < -360.0 { -sign(*y) * vy.abs() } else { *vy };
    }
}

fn wave(c: &mut Columns, dt: f32, _: &mut Vec<u32>) {
    let [x, y, _, angle, speed] = &mut c[..] else { unreachable!() };
    for (((x, y), angle), speed) in x.iter_mut().zip(y).zip(angle).zip(&*speed) {
        *angle += speed * dt;
        *x += angle.to_radians().sin() * dt;
        *y += angle.to_radians().cos() * dt;
    }
}

fn main() {
    println!("Time to update all berries once, in thousandths of a second. One CPU core.\n");
    println!("{:>8} {:>10} {:>10} {:>10} {:>16}", "", "berries", "Bolt", "Rust", "Bolt speed");
    let races: [(&str, &str, fn(&mut Columns, f32, &mut Vec<u32>)); 3] =
        [("fall", FALL, fall), ("bounce", BOUNCE, bounce), ("wave", WAVE, wave)];
    let mut compile_time = 0.0;
    for (name, script, by_hand) in races {
        let start = Instant::now();
        let program = Program::new(&[script]).unwrap_or_else(|e| panic!("{}", e.message));
        compile_time += start.elapsed().as_secs_f64() * 1e3;
        let mut ctx = Ctx::new(&program, 1);
        ctx.dt = 1.0 / 60.0;
        for count in [1_000, 50_000, 1_000_000] {
            let mut random = 0x9E37_79B9u32;
            let mut columns: Columns = Vec::new();
            for c in 0..program.kinds[0].columns.len() {
                let spread = [1280.0, 700.0, 0.0, 360.0, 300.0, 300.0][c];
                columns.push(
                    (0..count)
                        .map(|_| {
                            random ^= random << 13;
                            random ^= random >> 17;
                            random ^= random << 5;
                            (random as f32 / u32::MAX as f32 - 0.5) * spread
                        })
                        .collect(),
                );
            }
            if name == "fall" {
                // Half fall, half rise, so berries do not all leave during the race.
                columns[4].iter_mut().for_each(|f| *f *= 0.001);
            }
            let mut other = columns.clone();
            let mut removed = Vec::new();
            let (mut bolt, mut rust) = (Vec::new(), Vec::new());
            // They take turns, so a slow moment of the computer hits both.
            let begin = Instant::now();
            while bolt.len() < 20 || begin.elapsed().as_secs_f32() < 1.5 {
                let start = Instant::now();
                let me: Vec<*mut f32> = columns.iter_mut().map(|c| c.as_mut_ptr()).collect();
                unsafe { program.run(0, &mut ctx, &me, &[], 0, count) };
                bolt.push(start.elapsed().as_secs_f64() * 1e3);
                ctx.host.removed.clear();

                let start = Instant::now();
                by_hand(&mut other, ctx.dt, &mut removed);
                rust.push(start.elapsed().as_secs_f64() * 1e3);
                removed.clear();
            }
            let far = |a: &Vec<f32>, b: &Vec<f32>| a.iter().zip(b).any(|(a, b)| (a - b).abs() > 0.1);
            assert!(!columns.iter().zip(&other).any(|(a, b)| far(a, b)), "both must do the same work");
            let middle = |v: &mut Vec<f64>| {
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            };
            let (bolt, rust) = (middle(&mut bolt), middle(&mut rust));
            println!("{name:>8} {count:>10} {bolt:>10.4} {rust:>10.4} {:>13.2} x", rust / bolt);
        }
    }
    println!("\nCompiling a script took {:.1} ms on average.", compile_time / 3.0);
}
