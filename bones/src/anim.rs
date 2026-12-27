//! Animations: keys in flat arrays, and how they change a pose.

use crate::data::*;
use crate::pose::*;
use crate::world::Swing;

/// How a value of a key is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    /// Added to the setup value.
    Offset,
    /// Multiplied with the setup value.
    Scale,
    /// The value itself.
    Value,
    /// One divided by the value (mass).
    Inverse,
    /// The value itself. Before its first key the whole colour of the slot goes back (`usize` = first colour value).
    Color(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Play {
    Hold,
    Once,
    Loop,
    PingPong,
    OnceReverse,
    LoopReverse,
    PingPongReverse,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum What {
    /// `count` numbers go to Pose::values[to], [to + step], ...
    Values { to: u32, step: u32, count: u32, op: Op },
    Inherit,
    Picture { slot: u32 },
    Deform { slot: u32, key: u32, points: u32 },
    Sequence { slot: u32 },
    DrawOrder,
    IkFlags { rule: u32 },
    PhysicsReset { rule: u32 },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Track {
    pub what: What,
    /// The bone that is moved or that holds the slot. NONE for everything else.
    pub bone: u32,
    /// First key time, number of keys. Tracks with equal times share them.
    pub times: u32,
    pub keys: u32,
    /// First entry in the list that this kind of track uses, and entries per key.
    pub data: u32,
    pub width: u32,
    pub curves: u32,
}

/// The way from a key to the next one. Other numbers are a place in Animation::beziers.
pub(crate) const LINEAR: u32 = u32::MAX;
pub(crate) const STEPPED: u32 = u32::MAX - 1;

/// Two handles: how far along in time (0 to 1) and the value there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Frames {
    pub index: i32,
    pub play: Play,
    pub delay: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct EventKey {
    pub time: f32,
    pub event: u32,
    pub int: i32,
    pub float: f32,
    pub text: String,
    pub volume: f32,
    pub balance: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Animation {
    pub name: String,
    pub duration: f32,
    pub tracks: Vec<Track>,
    pub times: Vec<f32>,
    pub values: Vec<f32>,
    pub curves: Vec<u32>,
    pub beziers: Vec<Bezier>,
    pub numbers: Vec<u32>,
    pub frames: Vec<Frames>,
    pub deforms: Vec<[f32; 2]>,
    pub orders: Vec<u32>,
    pub events: Vec<EventKey>,
}

/// How an animation is put on the pose that is already there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mix {
    /// From the setup pose.
    Setup,
    /// From the current pose; before the first key back to the setup pose.
    First,
    /// From the current pose; before the first key nothing happens.
    Replace,
    Add,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Playhead {
    pub last: f32,
    pub time: f32,
    pub looped: bool,
    pub alpha: f32,
    pub mix: Mix,
}

/// What an animation is applied to.
pub(crate) struct Applied<'a> {
    pub sk: &'a Skeleton,
    pub table: &'a [u32],
    pub active: &'a [bool],
    pub pose: &'a mut Pose,
    pub swings: &'a mut [Swing],
}

/// An event that fired: numbers only, so nothing is allocated.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fired {
    pub track: u32,
    pub animation: u32,
    pub key: u32,
}

/// How far along the curve is at `t` (0 to 1), as the parameter of the bezier.
fn solve(x1: f32, x2: f32, t: f32) -> f32 {
    let (a, b, c) = (1.0 - 3.0 * x2 + 3.0 * x1, 3.0 * x2 - 6.0 * x1, 3.0 * x1);
    let x = |s: f32| ((a * s + b) * s + c) * s;
    let mut s = t;
    let mut error = x(s) - t;
    for _ in 0..8 {
        if error.abs() < 1e-7 {
            return s;
        }
        let slope = (3.0 * a * s + 2.0 * b) * s + c;
        let next = s - error / slope;
        if slope.abs() < 1e-9 || !(0.0..=1.0).contains(&next) {
            break;
        }
        s = next;
        error = x(s) - t;
    }
    if error.abs() <= 1e-6 {
        return s;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..26 {
        s = (low + high) * 0.5;
        if x(s) < t {
            low = s;
        } else {
            high = s;
        }
    }
    s
}

fn along(s: f32, v0: f32, y1: f32, y2: f32, v1: f32) -> f32 {
    let w = 1.0 - s;
    w * w * w * v0 + 3.0 * w * w * s * y1 + 3.0 * w * s * s * y2 + s * s * s * v1
}

/// Value between two keys on a bezier with these handles, everything from 0 to 1.
pub(crate) fn ease(handles: [f32; 4], t: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else if t >= 1.0 {
        1.0
    } else {
        along(solve(handles[0], handles[2], t), 0.0, handles[1], handles[3], 1.0)
    }
}

/// The last key at or before `time`, None = before the first key.
fn key_before(times: &[f32], time: f32) -> Option<usize> {
    times.partition_point(|&t| t <= time).checked_sub(1)
}

pub(crate) fn apply(a: &Animation, to: &mut Applied, head: &Playhead, mask: Option<&[bool]>) {
    let (mut time, mut last) = (head.time, head.last);
    if head.looped && a.duration > 0.0 {
        time %= a.duration;
        if last > 0.0 {
            last %= a.duration;
        }
    }
    let to_setup = matches!(head.mix, Mix::Setup | Mix::First);
    let alpha = head.alpha;
    let mut found = (u32::MAX, None);
    for t in &a.tracks {
        if let Some(mask) = mask
            && (t.bone == NONE || !mask[t.bone as usize])
        {
            continue;
        }
        if t.bone != NONE && !to.active[t.bone as usize] {
            continue;
        }
        let keys = t.keys as usize;
        let times = &a.times[t.times as usize..][..keys];
        if found.0 != t.times {
            found = (t.times, key_before(times, time));
        }
        let key = found.1;
        let data = t.data as usize + key.unwrap_or(0) * t.width as usize;
        let pose = &mut *to.pose;
        let setup = &to.sk.setup;
        match t.what {
            What::Values { to: first, step, count, op } => {
                let Some(key) = key else {
                    if to_setup {
                        let (first, step, count) = match op {
                            Op::Color(all) => (all, 1, SLOT_VALUES),
                            _ => (first as usize, step as usize, count as usize),
                        };
                        for i in 0..count {
                            let at = first + i * step;
                            let back = setup.values[at];
                            let v = &mut pose.values[at];
                            *v = if head.mix == Mix::Setup { back } else { *v + (back - *v) * alpha };
                        }
                    }
                    continue;
                };
                let width = t.width as usize;
                let curve = a.curves[t.curves as usize + key];
                let steady = key + 1 >= keys || curve == STEPPED;
                let mut part = 0.0;
                if !steady {
                    let span = times[key + 1] - times[key];
                    part = if span > 0.0 { (time - times[key]) / span } else { 0.0 };
                }
                let mut solved = (f32::NAN, f32::NAN, 0.0);
                for i in 0..count as usize {
                    let v0 = a.values[data + i];
                    let v = if steady {
                        v0
                    } else {
                        let v1 = a.values[data + width + i];
                        if curve == LINEAR {
                            v0 + (v1 - v0) * part
                        } else {
                            let b = &a.beziers[curve as usize + i];
                            if (solved.0, solved.1) != (b.x1, b.x2) {
                                solved = (b.x1, b.x2, solve(b.x1, b.x2, part));
                            }
                            along(solved.2, v0, b.y1, b.y2, v1)
                        }
                    };
                    let at = first as usize + i * step as usize;
                    let back = setup.values[at];
                    let (wanted, may_add) = match op {
                        Op::Offset => (back + v, true),
                        Op::Scale => (back * v, true),
                        Op::Value | Op::Color(_) => (v, false),
                        Op::Inverse => (if v > 1e-6 { 1.0 / v } else { 1e6 }, false),
                    };
                    let now = &mut pose.values[at];
                    *now = match head.mix {
                        Mix::Setup => back + (wanted - back) * alpha,
                        Mix::Add if may_add => *now + (wanted - back) * alpha,
                        _ => *now + (wanted - *now) * alpha,
                    };
                }
            }
            What::Inherit => {
                let bone = t.bone as usize;
                if key.is_some() {
                    pose.inherit[bone] = inherit_from(a.numbers[data]);
                } else if to_setup {
                    pose.inherit[bone] = setup.inherit[bone];
                }
            }
            What::Picture { slot } => {
                let slot = slot as usize;
                if key.is_some() {
                    let shown = a.numbers[data];
                    if pose.shown[slot] != shown {
                        pose.shown[slot] = shown;
                        pose.deform_for[slot] = NONE;
                    }
                } else if to_setup {
                    pose.shown[slot] = setup.shown[slot];
                }
            }
            What::Deform { slot, key: owner, points } => {
                let next = key.filter(|k| k + 1 < keys).map(|_| data + t.width as usize);
                let part = match (key, next) {
                    (Some(key), Some(_)) => {
                        let curve = a.curves[t.curves as usize + key];
                        let span = times[key + 1] - times[key];
                        let part = if span > 0.0 { (time - times[key]) / span } else { 0.0 };
                        match curve {
                            STEPPED => 0.0,
                            LINEAR => part,
                            c => {
                                let b = &a.beziers[c as usize];
                                ease([b.x1, b.y1, b.x2, b.y2], part)
                            }
                        }
                    }
                    (None, _) if !to_setup => {
                        // The slot still has to have a deform, as in Osteon.
                        start_deform(to, slot as usize, owner);
                        continue;
                    }
                    _ => 0.0,
                };
                let Some(range) = start_deform(to, slot as usize, owner) else { continue };
                let points = points as usize;
                for (i, v) in to.pose.deform[range].iter_mut().enumerate() {
                    let mut wanted = [0.0; 2];
                    if key.is_some() && i < points {
                        wanted = a.deforms[data + i];
                        if let Some(next) = next {
                            let b = a.deforms[next + i];
                            wanted = [wanted[0] + (b[0] - wanted[0]) * part, wanted[1] + (b[1] - wanted[1]) * part];
                        }
                    }
                    for k in 0..2 {
                        v[k] = match head.mix {
                            Mix::Setup => wanted[k] * alpha,
                            Mix::Add => v[k] + wanted[k] * alpha,
                            _ => v[k] + (wanted[k] - v[k]) * alpha,
                        };
                    }
                }
            }
            What::Sequence { slot } => {
                let slot = slot as usize;
                let count = attachment(to.sk, to.table, pose.shown[slot]).and_then(|a| a.sequence).map_or(0, |s| s.count);
                if count <= 0 {
                    continue;
                }
                match key {
                    Some(key) => pose.frame[slot] = frame_at(&a.frames[data], time - times[key], count),
                    None if to_setup => pose.frame[slot] = -1,
                    None => {}
                }
            }
            What::DrawOrder => {
                if alpha < 0.5 && head.mix != Mix::Setup {
                    continue;
                }
                match key.map(|_| a.numbers[data]) {
                    None if !to_setup => {}
                    None | Some(NONE) => pose.order.copy_from_slice(&setup.order),
                    Some(at) => {
                        let n = pose.order.len();
                        pose.order.copy_from_slice(&a.orders[at as usize..][..n]);
                    }
                }
            }
            What::IkFlags { rule } => {
                let rule = rule as usize;
                if key.is_some() {
                    let bits = a.numbers[data];
                    pose.ik[rule] = IkFlags { bend: bits & 1 != 0, compress: bits & 2 != 0, stretch: bits & 4 != 0 };
                } else if to_setup {
                    pose.ik[rule] = setup.ik[rule];
                }
            }
            What::PhysicsReset { rule } => {
                if times.iter().any(|&t| if last == time { (t - time).abs() < 1e-4 } else { t > last && t <= time }) {
                    to.swings[rule as usize].reset = true;
                }
            }
        }
    }
}

/// Finds the events between the last time and now.
pub(crate) fn fire(a: &Animation, index: u32, track: u32, head: &Playhead, out: &mut Vec<Fired>) {
    if a.events.is_empty() {
        return;
    }
    let (mut time, mut last) = (head.time, head.last);
    if head.looped && a.duration > 0.0 {
        time %= a.duration;
        if last > 0.0 {
            last %= a.duration;
        }
    }
    let mut between = |last: f32, time: f32| {
        for (key, e) in a.events.iter().enumerate() {
            if e.time > last && e.time <= time {
                out.push(Fired { track, animation: index, key: key as u32 });
            }
        }
    };
    if last > time {
        between(last, a.duration);
        between(-1.0, time);
    } else {
        between(last, time);
    }
}

pub(crate) fn inherit_from(number: u32) -> Inherit {
    match number {
        1 => Inherit::OnlyTranslation,
        2 => Inherit::NoRotationOrReflection,
        3 => Inherit::NoScale,
        4 => Inherit::NoScaleOrReflection,
        _ => Inherit::Normal,
    }
}

fn attachment<'a>(sk: &'a Skeleton, table: &[u32], key: u32) -> Option<&'a Attachment> {
    sk.attachments.get(*table.get(key as usize)? as usize)
}

/// Makes the slot ready for a deform of the mesh `owner`. None when the slot shows something else now.
fn start_deform(to: &mut Applied, slot: usize, owner: u32) -> Option<std::ops::Range<usize>> {
    let shown = to.pose.shown[slot];
    let a = attachment(to.sk, to.table, shown)?;
    if (shown != owner && a.follows != owner) || a.geometry == NONE {
        return None;
    }
    let points = to.sk.geometry[a.geometry as usize].deform_points();
    let at = to.sk.deform_at[slot][0] as usize;
    let range = at..at + points;
    let pose = &mut *to.pose;
    if pose.deform_for[slot] != shown || pose.deform_len[slot] != points as u32 {
        pose.deform[range.clone()].fill([0.0; 2]);
        pose.deform_for[slot] = shown;
        pose.deform_len[slot] = points as u32;
    }
    Some(range)
}

fn frame_at(f: &Frames, passed: f32, count: i32) -> i32 {
    let mut i = f.index;
    if f.play != Play::Hold && f.delay > 0.0 {
        i = i.saturating_add((passed / f.delay + 0.0001) as i32).max(0);
        let there_and_back = (count * 2 - 2).max(1);
        i = match f.play {
            Play::Hold | Play::Once => i.min(count - 1),
            Play::Loop => i % count,
            Play::PingPong => {
                let k = i % there_and_back;
                if k >= count { there_and_back - k } else { k }
            }
            Play::OnceReverse => (count - 1 - i).max(0),
            Play::LoopReverse => count - 1 - i % count,
            Play::PingPongReverse => {
                let k = i.saturating_add(count - 1) % there_and_back;
                if k >= count { there_and_back - k } else { k }
            }
        };
    }
    i.clamp(0, count - 1)
}
