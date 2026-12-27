//! The finished triangles, compared with those that Osteon's C runtime makes (its mesh builder, with an atlas).

use boltberry_bones::*;
use std::sync::Arc;

/// x, y, u, v, red, green, blue, alpha.
type Corner = [f32; 8];
/// Page, blend and corners of what is drawn in one colour.
type Part = (u32, u32, Vec<Corner>);

fn data(name: &str) -> String {
    format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn wanted(name: &str) -> Vec<(f32, Vec<Part>)> {
    let text = std::fs::read_to_string(data(name)).unwrap();
    let mut all: Vec<(f32, Vec<Part>)> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words[0] {
            "time" => all.push((words[1].parse().unwrap(), Vec::new())),
            "part" => all.last_mut().unwrap().1.push((words[1].parse().unwrap(), words[2].parse().unwrap(), Vec::new())),
            _ => all.last_mut().unwrap().1.last_mut().unwrap().2.push(std::array::from_fn(|i| words[i].parse().unwrap())),
        }
    }
    all
}

fn made(c: &Character) -> Vec<Corner> {
    let mut out = Triangles::new();
    c.draw(&mut out);
    let mut next = 0;
    let mut all = Vec::new();
    for b in &out.batches {
        assert_eq!(b.first_index, next);
        next += b.index_count;
        for i in &out.indices[b.first_index as usize..next as usize] {
            let v = out.vertices[*i as usize];
            let color = v.color.map(|c| f32::from(c) / 255.0);
            all.push([v.position[0], v.position[1], v.uv[0], v.uv[1], color[0], color[1], color[2], color[3]]);
        }
    }
    assert_eq!(next as usize, out.indices.len());
    all
}

/// Area, and the area times x, y, u, v and their squares. Two ways to cut the same shape into triangles give the same.
fn sums(corners: &[Corner]) -> [f64; 9] {
    let mut s = [0.0; 9];
    for t in corners.as_chunks::<3>().0 {
        let [a, b, c] = [t[0], t[1], t[2]].map(|c| c.map(f64::from));
        let area = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0;
        s[0] += area;
        for k in 0..4 {
            s[1 + k] += area * (a[k] + b[k] + c[k]) / 3.0;
            s[5 + k] += area * (a[k] * a[k] + b[k] * b[k] + c[k] * c[k] + a[k] * b[k] + b[k] * c[k] + c[k] * a[k]) / 6.0;
        }
    }
    s
}

fn compare(rig: &str, animation: &str, golden: &str) {
    let sk = Arc::new(Skeleton::load(data(rig)).unwrap());
    assert_eq!(sk.warnings(), [""; 0]);
    let mut c = Character::new(sk);
    let (mut worst, mut clipped) = (0.0f64, 0);
    for (time, parts) in wanted(golden) {
        assert!(c.show(Some(animation), time));
        let mine = made(&c);
        let mut rest = &mine[..];
        for (n, (_, _, want)) in parts.iter().enumerate() {
            let color = &want[0][4..];
            let same = |m: &&Corner| m[4..].iter().zip(color).all(|(a, b)| (a - b).abs() < 0.6 / 255.0);
            let exact = rest.len() >= want.len() && rest.iter().zip(want).all(|(m, w)| (0..4).all(|k| (m[k] - w[k]).abs() < [2e-3, 2e-3, 1e-5, 1e-5][k]) && same(&m));
            if exact {
                rest = &rest[want.len()..];
                continue;
            }
            // Cut by a clipping shape: the triangles may be others, but they must cover the same with the same picture.
            clipped += 1;
            let count = rest.iter().take_while(same).count();
            let (got, want) = (sums(&rest[..count]), sums(want));
            for (g, w) in got.iter().zip(want) {
                let off = (g - w).abs() / w.abs().max(want[0]).max(1.0);
                worst = worst.max(off);
                assert!(off < 1e-4, "{rig} at {time}, part {n}: {got:?} instead of {want:?}");
            }
            rest = &rest[count..];
        }
        assert!(rest.is_empty(), "{} corners too many", rest.len());
    }
    println!("{rig}: {clipped} clipped parts, largest difference {worst:.1e}");
}

#[test]
fn triangles_are_like_osteon() {
    compare("rigs/clip.json", "go", "golden/triangles_clip.txt");
    compare("rigs/showcase.json", "run", "golden/triangles_showcase.txt");
    compare("rigs/picture.json", "test", "golden/triangles_picture.txt");
}

#[test]
fn pages_and_blends_split_the_batches() {
    let sk = Arc::new(Skeleton::load(data("rigs/clip.json")).unwrap());
    let mut c = Character::new(sk.clone());
    c.first_page = 10;
    let mut out = Triangles::new();
    c.draw(&mut out);
    let got: Vec<_> = out.batches.iter().map(|b| (b.page, b.blend)).collect();
    assert_eq!(got, [(10, Blend::Normal), (10, Blend::Additive), (10, Blend::Normal), (11, Blend::Normal)]);
    assert!(sk.pages()[1].file.ends_with("second.png"));
    // The next frame uses the same memory, and a second character comes behind the first.
    let first = out.clone();
    out.clear();
    c.draw(&mut out);
    c.draw(&mut out);
    assert_eq!(out.vertices.len(), first.vertices.len() * 2);
    assert_eq!(out.batches.len(), 8);
    assert_eq!(out.vertices[out.indices[first.indices.len()] as usize], first.vertices[0]);
}
