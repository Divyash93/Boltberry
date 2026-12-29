//! Paints a small picture of a game for the home page: how it looks after its first two seconds.
//! It is painted here and not on the graphics card, so it can be done on the side.

use crate::actors::Puppet;
use crate::files::{Album, Files, Rig};
use crate::play::ball;
use crate::world::{Pictures, Sheet, World};
use boltberry::*;
use boltberry_script::Picture as From;
use std::path::Path;
use std::time::Instant;

pub const WIDE: usize = 288;
pub const HIGH: usize = 192;
/// Everything is painted this much bigger first, for soft edges.
const FINER: usize = 2;
const SHEET: usize = Letters::SHEET as usize;

struct Canvas {
    wide: usize,
    high: usize,
    rgb: Vec<[f32; 3]>,
}

/// A picture that is painted from: its width, its height and its colours.
struct Paint<'a>(usize, usize, &'a [u8]);

impl Canvas {
    fn stamp(&mut self, paint: &Paint, look: &Look, place: Vec2, angle: f32, scale: f32) {
        let Paint(w, h, rgba) = *paint;
        let size = look.size * scale;
        let far = size.length() * 0.5;
        let middle = Vec2::new(self.wide as f32 * 0.5 + place.x * scale, self.high as f32 * 0.5 - place.y * scale);
        if !(middle.is_finite() && far.is_finite() && far > 0.0) {
            return;
        }
        let [left, top, right, bottom] = look.uv.map(|p| p as f32 / u16::MAX as f32);
        let turn = Vec2::from_angle(angle.to_radians());
        let range = |middle: f32, most: usize| {
            ((middle - far).floor().max(0.0) as usize)..((middle + far).ceil().clamp(0.0, most as f32) as usize)
        };
        for y in range(middle.y, self.high) {
            for x in range(middle.x, self.wide) {
                let mut sum = [0.0f32; 4];
                // Four places in each pixel, or pictures that are made much smaller look rough.
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let at = turn.rotate(Vec2::new(x as f32 + dx, y as f32 + dy) - middle) / size + 0.5;
                    if !(0.0..1.0).contains(&at.x) || !(0.0..1.0).contains(&at.y) {
                        continue;
                    }
                    let px = (((left + (right - left) * at.x) * w as f32) as usize).min(w - 1);
                    let py = (((top + (bottom - top) * at.y) * h as f32) as usize).min(h - 1);
                    let c = &rgba[(py * w + px) * 4..][..4];
                    let a = c[3] as f32 / 255.0;
                    for i in 0..3 {
                        sum[i] += c[i] as f32 * a;
                    }
                    sum[3] += a;
                }
                let see = look.color[3] as f32 / 255.0 * 0.25;
                let old = &mut self.rgb[y * self.wide + x];
                for i in 0..3 {
                    old[i] = old[i] * (1.0 - sum[3] * see) + sum[i] * see * look.color[i] as f32 / 255.0;
                }
            }
        }
    }

    /// A part of a character.
    fn triangle(&mut self, page: &Picture, v: [MeshVertex; 3], center: Vec2, scale: f32) {
        let half = Vec2::new(self.wide as f32, self.high as f32) * 0.5;
        let p = v.map(|v| (Vec2::from(v.place) - center) * Vec2::new(scale, -scale) + half);
        let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
        if !area.is_finite() || area.abs() < 0.001 {
            return;
        }
        let (low, high) = (p[0].min(p[1]).min(p[2]).max(Vec2::ZERO), p[0].max(p[1]).max(p[2]).min(half * 2.0).max(Vec2::ZERO));
        for y in low.y as usize..high.y.ceil() as usize {
            for x in low.x as usize..high.x.ceil() as usize {
                let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let part = [1, 2, 0].map(|i: usize| (p[(i + 1) % 3] - p[i]).perp_dot(at - p[i]) / area);
                if part.iter().any(|w| *w < 0.0) {
                    continue;
                }
                let uv: Vec2 = (0..3).map(|i| Vec2::from(v[i].uv) * part[i]).sum();
                let px = ((uv.x * page.width as f32) as usize).min(page.width as usize - 1);
                let py = ((uv.y * page.height as f32) as usize).min(page.height as usize - 1);
                let c = &page.rgba[(py * page.width as usize + px) * 4..][..4];
                let a = c[3] as f32 / 255.0 * v[0].color[3] as f32 / 255.0;
                let old = &mut self.rgb[y * self.wide + x];
                for i in 0..3 {
                    old[i] = old[i] * (1.0 - a) + c[i] as f32 * a * v[0].color[i] as f32 / 255.0;
                }
            }
        }
    }
}

/// The first picture of a video with normal colours: width, height, bytes.
fn film(f: &boltberry_video::Frame) -> (usize, usize, Vec<u8>) {
    let (wide, high) = (f.width as usize, f.height as usize);
    let (bright, tint) = f.planes();
    let mut rgba = Vec::with_capacity(wide * high * 4);
    for i in 0..wide * high {
        let at = (i / wide / 2 * wide.div_ceil(2) + i % wide / 2) * 2;
        let c = [bright[i], tint[at], tint[at + 1]].map(|b| b as f32 / 255.0);
        rgba.extend(f.colors.map(|r| ((r[0] * c[0] + r[1] * c[1] + r[2] * c[2] + r[3]) * 255.0) as u8));
        rgba.push(255);
    }
    (wide, high, rgba)
}

/// None if the game has a mistake.
pub fn cover(place: &Path) -> Option<Picture> {
    let mut files = Files::read(place).ok()?;
    let loaded = files.load(&mut Album::default()).ok()?;
    let game = loaded.program.game.clone();
    let sheet = |f: &std::sync::Arc<Frames>| Sheet { texture: TextureId::default(), frames: f.clone() };
    let puppet = |r: &std::sync::Arc<Rig>| Puppet { rig: r.clone(), textures: Vec::new() };
    let pictures = Pictures {
        files: loaded.pictures.iter().map(sheet).collect(),
        puppets: loaded.rigs.iter().map(puppet).collect(),
        videos: vec![TextureId::default(); loaded.films.len()],
        ..Default::default()
    };
    let mut berries = Berries::default();
    let mut world = World::new(loaded.program, &mut berries, &pictures, 7);
    let window = Vec2::new((WIDE * FINER) as f32, (HIGH * FINER) as f32);
    let begun = Instant::now();
    for _ in 0..60 {
        world.point(window, window * 0.5, 0.0);
        world.step(&mut berries, 1.0 / 30.0);
        berries.tidy();
        world.ctx.host.played.clear();
        if world.problem.is_some() || begun.elapsed().as_millis() > 300 {
            break;
        }
    }
    let (wide, high) = (WIDE * FINER, HIGH * FINER);
    let mut letters = Letters::new(TextureId::default());
    let views = world.views(window);
    world.write(&mut berries, &mut letters, views);
    let mut painted = vec![0; SHEET * SHEET * 4];
    letters.paint_into(&mut painted);

    let back = [0, 1, 2].map(|i| game.background[i] as f32);
    let mut canvas = Canvas { wide, high, rgb: vec![back; wide * high] };
    let (ball_size, ball) = ball();
    let ball = Paint(ball_size as usize, ball_size as usize, &ball);
    let (square, words) = (Paint(1, 1, &[255; 4]), Paint(SHEET, SHEET, &painted));
    let program = world.program();
    let files: Vec<Paint> = loaded
        .pictures
        .iter()
        .map(|f| Paint(f.picture.width as usize, f.picture.height as usize, &f.picture.rgba))
        .collect();
    let films: Vec<_> = loaded.films.iter().map(|f| f.first.as_ref().map(film)).collect();
    let films: Vec<_> = films.iter().map(|f| f.as_ref().map(|(w, h, rgba)| Paint(*w, *h, rgba))).collect();
    let mut tables = Vec::new();
    for (i, info) in program.kinds.iter().enumerate() {
        match (world.letters()[i], info.picture) {
            (Some(letters), _) => tables.push((letters, &words)),
            (None, From::Ball) => tables.push((world.kinds()[i], &ball)),
            (None, From::Square) => tables.push((world.kinds()[i], &square)),
            (None, From::File(f)) => tables.push((world.kinds()[i], &files[f])),
            (None, From::Video(v)) => tables.push((world.kinds()[i], films[v].as_ref().unwrap_or(&square))),
            // One sees the world behind it.
            (None, From::Camera(_)) => {}
            // Its picture is not used.
            (None, From::Bones(_)) => tables.push((world.kinds()[i], &square)),
        }
    }
    let layer = |k: KindId| berries.table(k).kind().layer;
    tables.sort_by(|a, b| layer(a.0).total_cmp(&layer(b.0)));
    for (kind, paint) in tables {
        let table = berries.table(kind);
        let view = views[table.kind().fixed as usize];
        let scale = window.x / view.width;
        if let (Some(mesh), Some(pages)) = (&table.mesh, world.pages(kind)) {
            let info = program.kinds.iter().zip(world.kinds()).find(|(_, k)| **k == kind).map(|(info, _)| info.picture);
            let Some(From::Bones(rig)) = info else { continue };
            for (part, page) in mesh.parts.iter().zip(pages) {
                let Some((page, _)) = loaded.rigs[rig].pages.get(page) else { continue };
                for three in mesh.indices[part.first as usize..][..part.count as usize].chunks_exact(3) {
                    canvas.triangle(page, [0, 1, 2].map(|i| mesh.vertices[three[i] as usize]), view.center, scale);
                }
            }
            continue;
        }
        for row in 0..table.len() {
            let place = Vec2::new(table.column(X)[row], table.column(Y)[row]);
            canvas.stamp(paint, &table.looks()[row], place - view.center, table.column(ANGLE)[row], scale);
        }
    }
    let mut rgba = Vec::with_capacity(WIDE * HIGH * 4);
    for y in 0..HIGH {
        for x in 0..WIDE {
            let mut sum = [0.0; 3];
            for i in 0..FINER * FINER {
                let c = canvas.rgb[(y * FINER + i / FINER) * wide + x * FINER + i % FINER];
                (0..3).for_each(|i| sum[i] += c[i]);
            }
            rgba.extend(sum.map(|c| (c / (FINER * FINER) as f32).round().clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
    }
    Some(Picture { width: WIDE as u32, height: HIGH as u32, rgba })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_shows_the_game() {
        let file = std::env::temp_dir().join(format!("boltberry-cover-{}.berry", std::process::id()));
        let script = "game\n  background 10 20 30\n  start\n    make Box at 240, 160\nberry Box\n  picture square\n  color 200 100 50\n  size 100\n";
        std::fs::write(&file, script).unwrap();
        let cover = cover(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        let at = |x: usize, y: usize| cover.rgba[(y * WIDE + x) * 4..][..3].to_vec();
        assert_eq!(at(5, 5), [10, 20, 30]);
        // Right of the middle, and up.
        assert_eq!(at(WIDE * 3 / 4, HIGH / 4), [200, 100, 50]);
        assert_eq!(at(WIDE / 4, HIGH * 3 / 4), [10, 20, 30]);
    }
}
