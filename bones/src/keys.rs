//! Keys inside the JSON of an animation: finding, writing and moving them, and the curves between them.

use crate::read::{color, number};
use serde_json::{Map, Value, json};

/// How the value goes from one key to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    /// Always equally fast.
    Linear,
    /// Stays, then jumps at the next key.
    Hold,
    /// A curve with two handles: x1, y1, x2, y2. The way goes from 0, 0 to 1, 1, as in CSS "cubic-bezier".
    Curve([f32; 4]),
}

impl Ease {
    pub const SMOOTH: Ease = Ease::Curve([1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0]);

    /// The named curves of Osteon 2D, for a list in an editor.
    pub const ALL: [(&str, Ease); 18] = [
        ("Linear", Ease::Linear),
        ("Hold", Ease::Hold),
        ("Smooth", Ease::SMOOTH),
        ("Sine In", Ease::Curve([0.12, 0.0, 0.39, 0.0])),
        ("Sine Out", Ease::Curve([0.61, 1.0, 0.88, 1.0])),
        ("Sine In-Out", Ease::Curve([0.37, 0.0, 0.63, 1.0])),
        ("Quad In", Ease::Curve([0.11, 0.0, 0.5, 0.0])),
        ("Quad Out", Ease::Curve([0.5, 1.0, 0.89, 1.0])),
        ("Quad In-Out", Ease::Curve([0.45, 0.0, 0.55, 1.0])),
        ("Cubic In", Ease::Curve([0.32, 0.0, 0.67, 0.0])),
        ("Cubic Out", Ease::Curve([0.33, 1.0, 0.68, 1.0])),
        ("Cubic In-Out", Ease::Curve([0.65, 0.0, 0.35, 1.0])),
        ("Expo In", Ease::Curve([0.7, 0.0, 0.84, 0.0])),
        ("Expo Out", Ease::Curve([0.16, 1.0, 0.3, 1.0])),
        ("Expo In-Out", Ease::Curve([0.87, 0.0, 0.13, 1.0])),
        ("Back In", Ease::Curve([0.36, 0.0, 0.66, -0.56])),
        ("Back Out", Ease::Curve([0.34, 1.56, 0.64, 1.0])),
        ("Back In-Out", Ease::Curve([0.68, -0.6, 0.32, 1.6])),
    ];

    /// How far the value is (0 to 1) after this part of the time (0 to 1).
    pub fn at(self, t: f32) -> f32 {
        match self {
            Ease::Linear => t.clamp(0.0, 1.0),
            Ease::Hold => f32::from(t >= 1.0),
            Ease::Curve(h) => crate::anim::ease([h[0].clamp(0.0, 1.0), h[1], h[2].clamp(0.0, 1.0), h[3]], t),
        }
    }
}

/// What a row of keys holds.
#[derive(Clone, Copy)]
pub enum Form {
    /// Numbers with these names, and what a missing one means.
    Numbers(&'static [&'static str], f32),
    /// "color" with this many parts.
    Color(usize),
    /// Things that jump: names, events, draw order.
    Plain,
}

/// The same moment, as Osteon sees it.
pub fn same(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1e-4
}

pub fn time(key: &Value) -> f32 {
    number(key, "time", 0.0)
}

/// Short numbers in the file: 0.1 and not 0.10000000149.
pub fn short(v: f32) -> Value {
    let v = if v == 0.0 { 0.0 } else { v };
    json!(v.to_string().parse::<f64>().unwrap_or(0.0))
}

/// Writes a field, or removes it when it has its normal value.
pub fn put(j: &mut Value, name: &str, v: f32, normal: f32) {
    if let Some(m) = j.as_object_mut() {
        if v == normal {
            m.shift_remove(name);
        } else {
            m.insert(name.into(), short(v));
        }
    }
}

pub fn hex(color: &[f32]) -> String {
    color.iter().map(|c| format!("{:02x}", (c.clamp(0.0, 1.0) * 255.0).round() as u8)).collect()
}

impl Form {
    pub fn count(self) -> usize {
        match self {
            Form::Numbers(names, _) => names.len(),
            Form::Color(n) => n,
            Form::Plain => 0,
        }
    }

    pub fn read(self, key: &Value) -> Vec<f32> {
        match self {
            Form::Numbers(names, normal) => names.iter().map(|n| number(key, n, normal)).collect(),
            Form::Color(n) => color(crate::read::text(key, "color"), [1.0; 4])[..n].to_vec(),
            Form::Plain => Vec::new(),
        }
    }

    fn write(self, key: &mut Value, values: &[f32]) {
        match self {
            Form::Numbers(names, normal) => names.iter().zip(values).for_each(|(n, v)| put(key, n, *v, normal)),
            Form::Color(_) => key["color"] = hex(values).into(),
            Form::Plain => {}
        }
    }
}

/// The curve of one value between two keys. `bump`: the keys are equal, so y is a distance and not a part.
struct Handles {
    at: [f32; 4],
    bump: bool,
}

/// The way from the key `i` to the next, without its times and values. None: straight, a jump, or the last key.
fn shape(keys: &[Value], i: usize, form: Form) -> Option<Vec<Handles>> {
    let (key, next) = (keys.get(i)?, keys.get(i + 1)?);
    let curve: Vec<f32> = key.get("curve")?.as_array()?.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32).collect();
    let (t0, dt) = (time(key), time(next) - time(key));
    if dt <= 0.0 {
        return None;
    }
    let (from, to) = (form.read(key), form.read(next));
    let one = |(c, (a, b)): (&[f32; 4], (&f32, &f32))| {
        let (x1, x2) = ((c[0] - t0) / dt, (c[2] - t0) / dt);
        if (b - a).abs() > 1e-4 {
            Handles { at: [x1, (c[1] - a) / (b - a), x2, (c[3] - a) / (b - a)], bump: false }
        } else if (c[1] - a).abs() > 1e-3 || (c[3] - b).abs() > 1e-3 {
            Handles { at: [x1, c[1] - a, x2, c[3] - b], bump: true }
        } else {
            Handles { at: [x1, 0.0, x2, 1.0], bump: false }
        }
    };
    let all: Vec<Handles> = curve.as_chunks::<4>().0.iter().zip(from.iter().zip(&to)).map(one).collect();
    (all.len() == form.count() && !all.is_empty()).then_some(all)
}

fn bend(keys: &mut [Value], i: usize, form: Form, shape: Option<Vec<Handles>>) {
    let (Some(shape), true) = (shape, i < keys.len().saturating_sub(1)) else { return };
    let (t0, dt) = (time(&keys[i]), time(&keys[i + 1]) - time(&keys[i]));
    let (from, to) = (form.read(&keys[i]), form.read(&keys[i + 1]));
    let mut curve = Vec::new();
    for (h, (a, b)) in shape.iter().zip(from.iter().zip(&to)) {
        let [x1, y1, x2, y2] = h.at;
        let (y1, y2) = if h.bump { (a + y1, b + y2) } else { (a + (b - a) * y1, a + (b - a) * y2) };
        curve.extend([t0 + dt * x1, y1, t0 + dt * x2, y2].map(short));
    }
    keys[i]["curve"] = Value::Array(curve);
}

fn straight(key: &mut Value) {
    if let Some(m) = key.as_object_mut() {
        m.shift_remove("curve");
    }
}

/// The ease of the way that starts at the key `i`. Of several values the one that changes most counts.
pub fn ease_of(keys: &[Value], i: usize, form: Form) -> Ease {
    if keys.get(i).and_then(|k| k.get("curve")).is_some_and(Value::is_string) {
        return Ease::Hold;
    }
    let Some(shape) = shape(keys, i, form) else { return Ease::Linear };
    let (from, to) = (form.read(&keys[i]), form.read(&keys[i + 1]));
    let change = |v: &usize| (to[*v] - from[*v]).abs();
    let most = (0..shape.len()).max_by(|a, b| change(a).total_cmp(&change(b))).unwrap_or(0);
    if shape[most].bump { Ease::Linear } else { Ease::Curve(shape[most].at) }
}

pub fn set_ease(keys: &mut [Value], i: usize, form: Form, ease: Ease) {
    if i + 1 >= keys.len() || form.count() == 0 {
        return;
    }
    straight(&mut keys[i]);
    match ease {
        Ease::Linear => {}
        Ease::Hold => keys[i]["curve"] = "stepped".into(),
        Ease::Curve([x1, y1, x2, y2]) => {
            let at = [x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2];
            let shape = (0..form.count()).map(|_| Handles { at, bump: false }).collect();
            bend(keys, i, form, Some(shape));
        }
    }
}

/// Changes or adds a key. The curves around it keep their form. As Osteon does it: a new key gives its ease to the way
/// after it, and when it is the last key also to the straight way before it.
pub fn set(keys: &mut Vec<Value>, form: Form, at: f32, values: &[f32], ease: Ease) {
    if let Some(i) = find(keys, at) {
        let before = i.checked_sub(1).and_then(|b| shape(keys, b, form));
        let after = shape(keys, i, form);
        form.write(&mut keys[i], values);
        bend(keys, i.wrapping_sub(1), form, before);
        bend(keys, i, form, after);
        return;
    }
    let i = keys.partition_point(|k| time(k) < at);
    let before = i.checked_sub(1).and_then(|b| shape(keys, b, form));
    let last = i == keys.len();
    let mut key = new_key(at);
    form.write(&mut key, values);
    keys.insert(i, key);
    set_ease(keys, i, form, ease);
    if i > 0 {
        bend(keys, i - 1, form, before);
        if last && keys[i - 1].get("curve").is_none() {
            set_ease(keys, i - 1, form, ease);
        }
    }
}

pub fn new_key(at: f32) -> Value {
    let mut key = Value::Object(Map::new());
    put(&mut key, "time", at, 0.0);
    key
}

pub fn find(keys: &[Value], at: f32) -> Option<usize> {
    keys.iter().position(|k| same(time(k), at))
}

pub fn remove(keys: &mut Vec<Value>, i: usize, form: Form) {
    let before = i.checked_sub(1).and_then(|b| shape(keys, b, form));
    keys.remove(i);
    if i > 0 {
        bend(keys, i - 1, form, before);
    }
    if let Some(last) = keys.last_mut() {
        straight(last);
    }
}

/// Moves a key in time. A key that is already there goes away.
pub fn shift(keys: &mut Vec<Value>, i: usize, form: Form, to: f32) {
    let own = shape(keys, i, form);
    let after = |k: usize| k == 0 || time(&keys[k - 1]) + 1e-4 < to;
    if after(i) && keys.get(i + 1).is_none_or(|next| to + 1e-4 < time(next)) {
        // Still between the same keys, so both curves stay.
        let before = i.checked_sub(1).and_then(|b| shape(keys, b, form));
        put(&mut keys[i], "time", to, 0.0);
        bend(keys, i.wrapping_sub(1), form, before);
        bend(keys, i, form, own);
        return;
    }
    let mut key = keys[i].clone();
    remove(keys, i, form);
    if let Some(old) = find(keys, to) {
        remove(keys, old, form);
    }
    let i = keys.partition_point(|k| time(k) < to);
    let before = i.checked_sub(1).and_then(|b| shape(keys, b, form));
    put(&mut key, "time", to, 0.0);
    keys.insert(i, key);
    if i > 0 {
        bend(keys, i - 1, form, before);
    }
    bend(keys, i, form, own);
    if i + 1 == keys.len() {
        straight(&mut keys[i]);
    }
}

/// The time of the last key anywhere in an animation.
pub fn last_time(v: &Value) -> f32 {
    match v {
        Value::Array(all) => all.iter().fold(0.0, |most, k| last_time(k).max(most).max(time(k))),
        Value::Object(all) => all.values().fold(0.0, |most, v| last_time(v).max(most)),
        _ => 0.0,
    }
}

/// Makes everything in an animation slower or faster.
pub fn stretch(v: &mut Value, by: f32) {
    match v {
        Value::Array(all) => {
            for key in all {
                if key.get("time").is_some_and(Value::is_number) {
                    let to = time(key) * by;
                    put(key, "time", to, 0.0);
                }
                if let Some(curve) = key.get_mut("curve").and_then(Value::as_array_mut) {
                    for t in curve.iter_mut().step_by(2) {
                        *t = short(t.as_f64().unwrap_or(0.0) as f32 * by);
                    }
                }
                stretch(key, by);
            }
        }
        Value::Object(all) => all.values_mut().for_each(|v| stretch(v, by)),
        _ => {}
    }
}
