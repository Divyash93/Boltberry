//! Free shapes: checks the corners a script gives, and cuts hollow shapes into parts that are not.

type Point = [f32; 2];

/// The most corners of one part, and of a whole shape.
const MOST: usize = 8;
const ALL: usize = 64;

/// Above 0 when going from `a` over `b` to `c` turns left.
fn left(a: Point, b: Point, c: Point) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn is_convex(p: &[Point]) -> bool {
    let n = p.len();
    (0..n).all(|i| left(p[i], p[(i + 1) % n], p[(i + 2) % n]) >= 0.0)
}

/// Do these two lines cross or touch?
fn cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let on = |a: Point, b: Point, p: Point| {
        left(a, b, p) == 0.0 && (0..2).all(|i| p[i] >= a[i].min(b[i]) && p[i] <= a[i].max(b[i]))
    };
    let apart = |a, b, c, d| left(a, b, c) * left(a, b, d) < 0.0;
    (apart(a, b, c, d) && apart(c, d, a, b)) || on(a, b, c) || on(a, b, d) || on(c, d, a) || on(c, d, b)
}

/// The parts of a shape, each with its corners anticlockwise. Or what is wrong with it.
pub fn cut(numbers: &[f32]) -> Result<Vec<Vec<Point>>, String> {
    const EXAMPLE: &str = "like: shape -20 -20, 20 -20, 0 30";
    if numbers.len() % 2 != 0 {
        return Err(format!("Each corner of a shape needs two numbers, {EXAMPLE}"));
    }
    let mut p: Vec<Point> = numbers.chunks(2).map(|c| [c[0], c[1]]).collect();
    if p.len() > ALL {
        return Err(format!("A shape can have up to {ALL} corners"));
    }
    p.dedup();
    if p.len() > 1 && p.first() == p.last() {
        p.pop();
    }
    if p.len() < 3 {
        return Err(format!("A shape needs at least 3 corners, {EXAMPLE}"));
    }
    let line = format!("This shape is only a line. Its corners must be around something, {EXAMPLE}");
    if p.iter().all(|c| left(p[0], p[1], *c).abs() < 1e-3) {
        return Err(line);
    }
    let n = p.len();
    for i in 0..n {
        for j in i + 2..n {
            if (i, j) != (0, n - 1) && cross(p[i], p[i + 1], p[j], p[(j + 1) % n]) {
                return Err(format!("The sides of this shape cross each other. Go around it once, from corner to corner, {EXAMPLE}"));
            }
        }
    }
    let size: f32 = (1..n - 1).map(|i| left(p[0], p[i], p[i + 1])).sum::<f32>() * 0.5;
    if size.abs() < 0.5 {
        return Err(line);
    }
    if size < 0.0 {
        p.reverse();
    }
    // Corners in the middle of a straight side do nothing.
    while let Some(i) = (0..p.len()).find(|&i| {
        let (a, b, c) = (p[(i + p.len() - 1) % p.len()], p[i], p[(i + 1) % p.len()]);
        left(a, b, c).abs() < 1e-3
    }) {
        p.remove(i);
        if p.len() < 3 {
            return Err(line);
        }
    }
    if p.len() <= MOST && is_convex(&p) {
        return Ok(vec![p]);
    }
    Ok(join(triangles(p)))
}

/// Cuts off one corner after the other.
fn triangles(mut p: Vec<Point>) -> Vec<Vec<Point>> {
    let mut found = Vec::new();
    while p.len() > 3 {
        let n = p.len();
        let ear = |i: &usize| {
            let [a, b, c] = [p[(i + n - 1) % n], p[*i], p[(i + 1) % n]];
            let inside = |q: &&Point| left(a, b, **q) >= 0.0 && left(b, c, **q) >= 0.0 && left(c, a, **q) >= 0.0;
            left(a, b, c) > 0.0 && !p.iter().filter(|q| ![a, b, c].contains(q)).any(|q| inside(&q))
        };
        // The fattest one first, so there are no needles.
        let fat = |i: &usize| {
            let [a, b, c] = [p[(i + n - 1) % n], p[*i], p[(i + 1) % n]];
            let long = |a: Point, b: Point| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
            left(a, b, c) / long(a, b).max(long(b, c)).max(long(c, a))
        };
        let i = (0..n).filter(ear).max_by(|a, b| fat(a).total_cmp(&fat(b))).unwrap_or(0);
        let [a, b, c] = [p[(i + n - 1) % n], p[i], p[(i + 1) % n]];
        if left(a, b, c) > 1e-3 {
            found.push(vec![a, b, c]);
        }
        p.remove(i);
    }
    if left(p[0], p[1], p[2]) > 1e-3 {
        found.push(p);
    }
    found
}

/// Joins parts that share a side, as long as they do not become hollow.
fn join(mut parts: Vec<Vec<Point>>) -> Vec<Vec<Point>> {
    let both = |a: &[Point], b: &[Point]| {
        for i in 0..a.len() {
            let (from, to) = (a[i], a[(i + 1) % a.len()]);
            let Some(j) = (0..b.len()).find(|j| b[*j] == to && b[(j + 1) % b.len()] == from) else { continue };
            // Around `a` from the end of the shared side, then around `b`.
            let mut all: Vec<Point> = (0..a.len()).map(|k| a[(i + 1 + k) % a.len()]).collect();
            all.extend((2..b.len()).map(|k| b[(j + k) % b.len()]));
            if all.len() <= MOST && is_convex(&all) {
                return Some(all);
            }
        }
        None
    };
    'again: loop {
        for i in 0..parts.len() {
            for j in i + 1..parts.len() {
                if let Some(new) = both(&parts[i], &parts[j]) {
                    parts[i] = new;
                    parts.remove(j);
                    continue 'again;
                }
            }
        }
        return parts;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(p: &[Point]) -> f32 {
        (1..p.len() - 1).map(|i| left(p[0], p[i], p[i + 1])).sum::<f32>() * 0.5
    }

    #[test]
    fn convex_shapes_stay_in_one_part() {
        assert_eq!(cut(&[-20.0, -20.0, 20.0, -20.0, 0.0, 30.0]).unwrap(), [[[-20.0, -20.0], [20.0, -20.0], [0.0, 30.0]]]);
        // The other way around, with a corner too much and the first one again at the end.
        let same = cut(&[0.0, 30.0, 20.0, -20.0, 0.0, -20.0, -20.0, -20.0, 0.0, 30.0]).unwrap();
        assert_eq!((same.len(), same[0].len()), (1, 3));
        assert!(size(&same[0]) > 0.0);
    }

    #[test]
    fn hollow_and_round_shapes_are_cut() {
        let around = |n: usize, r: fn(usize) -> f32| -> Vec<f32> {
            (0..n).flat_map(|i| [(i as f32 / n as f32 * std::f32::consts::TAU).cos() * r(i), (i as f32 / n as f32 * std::f32::consts::TAU).sin() * r(i)]).collect()
        };
        for (corners, most) in [
            (vec![0.0, 0.0, 30.0, 0.0, 30.0, 10.0, 10.0, 10.0, 10.0, 30.0, 0.0, 30.0], 2),
            (around(10, |i| if i % 2 == 0 { 40.0 } else { 16.0 }), 6),
            (around(20, |_| 40.0), 4),
            (vec![0.0, 0.0, 40.0, 0.0, 40.0, 30.0, 30.0, 30.0, 30.0, 10.0, 10.0, 10.0, 10.0, 30.0, 0.0, 30.0], 4),
        ] {
            let parts = cut(&corners).unwrap();
            assert!(parts.len() > 1 && parts.len() <= most, "{} parts", parts.len());
            assert!(parts.iter().all(|p| p.len() <= MOST && is_convex(p)));
            let all: Vec<Point> = corners.chunks(2).map(|c| [c[0], c[1]]).collect();
            let sum: f32 = parts.iter().map(|p| size(p)).sum();
            assert!((sum - size(&all)).abs() < 0.1, "{sum} and {}", size(&all));
        }
    }

    #[test]
    fn wrong_shapes_say_why() {
        for (corners, word) in [
            (vec![0.0, 0.0, 10.0], "two numbers"),
            (vec![0.0, 0.0, 10.0, 0.0], "at least 3"),
            (vec![0.0, 0.0, 10.0, 0.0, 20.0, 0.0, 30.0, 0.0], "line"),
            (vec![0.0, 0.0, 10.0, 10.0, 10.0, 0.0, 0.0, 10.0], "cross"),
        ] {
            let message = cut(&corners).unwrap_err();
            assert!(message.contains(word), "{message}");
        }
    }
}
