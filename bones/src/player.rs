//! Which animations play, and how one turns into the next. Works like Osteon's animation state.

use crate::anim::{self, Applied, Fired, Mix, Playhead};
use crate::data::{NONE, Skeleton};
use crate::pose::Pose;

/// One animation on a track.
#[derive(Clone, Debug, Default)]
pub(crate) struct Entry {
    /// NONE = nothing plays (to fade out).
    pub animation: u32,
    pub looped: bool,
    pub time: f32,
    pub last: f32,
    pub speed: f32,
    pub alpha: f32,
    pub mix_time: f32,
    pub mix_duration: f32,
    pub delay: f32,
    /// The entry that fades out, and the one that waits.
    pub from: u32,
    pub next: u32,
    turns: Vec<f32>,
    /// Several animations that are blended by a value, for example walk and run by speed.
    pub clips: Vec<(f32, u32)>,
    pub blend_value: f32,
    blend_pair: usize,
    blend_turns: Vec<f32>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct TrackSetup {
    pub additive: bool,
    pub mask: Vec<bool>,
}

#[derive(Clone, Debug)]
pub(crate) struct Player {
    pub entries: Vec<Entry>,
    free: Vec<u32>,
    pub tracks: Vec<u32>,
    pub setups: Vec<TrackSetup>,
    pub speed: f32,
    pub default_mix: f32,
    mixes: Vec<(u32, u32, f32)>,
    chain: Vec<u32>,
}

/// Poses that are only needed for a moment. All characters of a thread share them.
#[derive(Default)]
pub(crate) struct SparePoses {
    base: Pose,
    mixed: Pose,
    start: Pose,
    low: Pose,
}

impl SparePoses {
    pub fn fit(&mut self, sk: &Skeleton) {
        let like = &sk.setup;
        for p in [&mut self.base, &mut self.mixed, &mut self.start, &mut self.low] {
            p.values.resize(like.values.len(), 0.0);
            p.inherit.resize(like.inherit.len(), Default::default());
            p.shown.resize(like.shown.len(), NONE);
            p.frame.resize(like.frame.len(), -1);
            p.order.resize(like.order.len(), 0);
            p.deform.resize(like.deform.len(), [0.0; 2]);
            p.deform_for.resize(like.deform_for.len(), NONE);
            p.deform_len.resize(like.deform_len.len(), 0);
            p.ik.resize(like.ik.len(), Default::default());
        }
    }
}

impl Player {
    pub fn new() -> Self {
        Player { entries: vec![], free: vec![], tracks: vec![], setups: vec![], speed: 1.0, default_mix: 0.2, mixes: vec![], chain: vec![] }
    }

    fn new_entry(&mut self, animation: u32, looped: bool) -> u32 {
        let index = self.free.pop().unwrap_or_else(|| {
            self.entries.push(Entry::default());
            self.entries.len() as u32 - 1
        });
        // Keep the memory of the lists.
        let e = &mut self.entries[index as usize];
        let (mut turns, mut blend_turns, mut clips) = (std::mem::take(&mut e.turns), std::mem::take(&mut e.blend_turns), std::mem::take(&mut e.clips));
        turns.clear();
        blend_turns.clear();
        clips.clear();
        *e = Entry { animation, looped, last: -1.0, speed: 1.0, alpha: 1.0, from: NONE, next: NONE, blend_pair: usize::MAX, turns, blend_turns, clips, ..Entry::default() };
        index
    }

    /// Frees an entry with everything it fades from and everything that waits behind it.
    fn drop_all(&mut self, entry: u32) {
        let mut waiting = entry;
        while waiting != NONE {
            let next = self.entries[waiting as usize].next;
            let mut e = waiting;
            while e != NONE {
                self.free.push(e);
                e = self.entries[e as usize].from;
            }
            waiting = next;
        }
    }

    pub fn drop_mix(&mut self, entry: u32) {
        let from = std::mem::replace(&mut self.entries[entry as usize].from, NONE);
        self.drop_all(from);
    }

    pub fn current(&self, track: usize) -> Option<&Entry> {
        self.entries.get(*self.tracks.get(track)? as usize)
    }
    pub fn current_mut(&mut self, track: usize) -> Option<&mut Entry> {
        self.entries.get_mut(*self.tracks.get(track)? as usize)
    }

    pub fn setup(&mut self, track: usize) -> &mut TrackSetup {
        if self.setups.len() <= track {
            self.setups.resize(track + 1, TrackSetup::default());
        }
        &mut self.setups[track]
    }

    pub fn set_mix(&mut self, from: u32, to: u32, seconds: f32) {
        match self.mixes.iter_mut().find(|m| (m.0, m.1) == (from, to)) {
            Some(m) => m.2 = seconds,
            None => self.mixes.push((from, to, seconds)),
        }
    }

    fn mix_time(&self, from: u32, to: u32) -> f32 {
        self.mixes.iter().find(|m| (m.0, m.1) == (from, to)).map_or(self.default_mix, |m| m.2)
    }

    pub fn play(&mut self, track: usize, animation: u32, looped: bool) -> u32 {
        if self.tracks.len() <= track {
            self.tracks.resize(track + 1, NONE);
        }
        let new = self.new_entry(animation, looped);
        let mut now = self.tracks[track];
        if now != NONE {
            self.entries[new as usize].mix_duration = self.mix_time(self.entries[now as usize].animation, animation);
            let waiting = std::mem::replace(&mut self.entries[now as usize].next, NONE);
            self.drop_all(waiting);
            // A crossfade that has not moved yet cannot be seen: leave it out.
            loop {
                let e = &self.entries[now as usize];
                if e.from == NONE || e.mix_time > 0.0 || e.mix_duration <= 0.0 {
                    break;
                }
                self.free.push(now);
                now = e.from;
            }
            self.entries[new as usize].from = now;
        }
        self.tracks[track] = new;
        new
    }

    pub fn queue(&mut self, sk: &Skeleton, track: usize, animation: u32, looped: bool, delay: f32) {
        let mut last = self.tracks.get(track).copied().unwrap_or(NONE);
        if last == NONE {
            self.play(track, animation, looped);
            return;
        }
        while self.entries[last as usize].next != NONE {
            last = self.entries[last as usize].next;
        }
        let new = self.new_entry(animation, looped);
        let before = &self.entries[last as usize];
        let delay = if delay > 0.0 { delay } else { (self.length(sk, before) + delay - self.mix_time(before.animation, animation)).max(0.0) };
        self.entries[new as usize].delay = delay;
        self.entries[last as usize].next = new;
    }

    pub fn fade_out(&mut self, track: usize, seconds: f32) {
        let e = self.play(track, NONE, false);
        self.entries[e as usize].mix_duration = seconds.max(0.0);
        if seconds <= 0.0 {
            self.drop_mix(e);
        }
    }

    pub fn play_blend(&mut self, track: usize, clips: &[(f32, u32)], value: f32, looped: bool) -> u32 {
        let first = clips.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or(NONE, |c| c.1);
        let new = self.play(track, first, looped);
        let e = &mut self.entries[new as usize];
        e.clips.extend_from_slice(clips);
        e.clips.sort_by(|a, b| a.0.total_cmp(&b.0));
        e.blend_value = value;
        new
    }

    pub fn set_blend(&mut self, sk: &Skeleton, track: usize, value: f32) {
        let Some(&index) = self.tracks.get(track).filter(|t| **t != NONE) else { return };
        let before = self.length(sk, &self.entries[index as usize]);
        let e = &mut self.entries[index as usize];
        if e.clips.is_empty() || e.blend_value == value {
            return;
        }
        e.blend_value = value;
        let after = self.length(sk, &self.entries[index as usize]);
        if before > 0.0 && after > 0.0 {
            let e = &mut self.entries[index as usize];
            e.time *= after / before;
            if e.last > 0.0 {
                e.last *= after / before;
            }
        }
    }

    pub fn stop(&mut self, track: usize) {
        if let Some(t) = self.tracks.get_mut(track) {
            let old = std::mem::replace(t, NONE);
            self.drop_all(old);
        }
    }

    /// Length in seconds. A blend has a length between those of its two clips.
    pub fn length(&self, sk: &Skeleton, e: &Entry) -> f32 {
        if e.clips.is_empty() {
            return sk.duration(e.animation as usize);
        }
        let (a, b, w) = around(e);
        let (da, db) = (sk.duration(e.clips[a].1 as usize), sk.duration(e.clips[b].1 as usize));
        da + (db - da) * w
    }

    pub fn advance(&mut self, sk: &Skeleton, delta: f32) {
        let delta = delta * self.speed;
        for track in 0..self.tracks.len() {
            let top = self.tracks[track];
            if top == NONE {
                continue;
            }
            // What fades out keeps its own speed; the fade itself runs in real time.
            let mut at = top;
            loop {
                let e = &mut self.entries[at as usize];
                e.last = e.time;
                e.time += delta * e.speed;
                if e.from == NONE {
                    break;
                }
                e.mix_time += delta;
                if e.mix_time >= e.mix_duration {
                    self.drop_mix(at);
                    break;
                }
                at = e.from;
            }
            let e = &self.entries[top as usize];
            let next = e.next;
            if next != NONE {
                let delay = self.entries[next as usize].delay;
                if e.time >= delay || (!e.looped && e.time >= self.length(sk, e) && delay <= e.time) {
                    let mix = self.mix_time(e.animation, self.entries[next as usize].animation);
                    self.entries[top as usize].next = NONE;
                    let n = &mut self.entries[next as usize];
                    n.from = top;
                    n.mix_duration = mix;
                    self.tracks[track] = next;
                }
            }
        }
    }

    /// Puts all tracks on the pose, the lowest first.
    pub fn apply(&mut self, to: &mut Applied, spare: &mut SparePoses, fired: &mut Vec<Fired>) {
        let sk = to.sk;
        let mut fitted = false;
        for track in 0..self.tracks.len() {
            let top = self.tracks[track];
            if top == NONE {
                continue;
            }
            let setup = self.setups.get(track);
            let mix = match setup {
                Some(s) if s.additive => Mix::Add,
                _ if track == 0 => Mix::First,
                _ => Mix::Replace,
            };
            let mask = setup.map(|s| s.mask.as_slice()).filter(|m| !m.is_empty());
            let e = &self.entries[top as usize];
            if !fitted && (e.from != NONE || !e.clips.is_empty()) {
                spare.fit(sk);
                fitted = true;
            }
            let on = On { track: track as u32, mix, mask };
            if e.from == NONE {
                apply_entry(&mut self.entries[top as usize], &on, to, &mut spare.start, &mut spare.low, Some(fired));
                continue;
            }
            // A crossfade mixes whole poses, each made on its own from the pose below this track, the oldest first.
            self.chain.clear();
            let mut at = top;
            while at != NONE {
                self.chain.push(at);
                at = self.entries[at as usize].from;
            }
            spare.base.copy_from(to.pose, &sk.deform_at);
            for (i, &at) in self.chain.iter().rev().enumerate() {
                if i > 0 {
                    spare.mixed.copy_from(to.pose, &sk.deform_at);
                    to.pose.copy_from(&spare.base, &sk.deform_at);
                }
                let e = &mut self.entries[at as usize];
                let events = if at == top { Some(&mut *fired) } else { None };
                apply_entry(e, &on, to, &mut spare.start, &mut spare.low, events);
                if i > 0 {
                    let w = if e.mix_duration > 0.0 { (e.mix_time / e.mix_duration).min(1.0) } else { 1.0 };
                    to.pose.mix_from(&spare.mixed, w, &mut e.turns, sk.bones.len(), &sk.deform_at);
                }
            }
        }
    }
}

struct On<'a> {
    track: u32,
    mix: Mix,
    mask: Option<&'a [bool]>,
}

/// The two clips around the value of a blend, and how much of the second one is used.
fn around(e: &Entry) -> (usize, usize, f32) {
    let b = e.clips.partition_point(|c| c.0 <= e.blend_value);
    if b == 0 {
        return (0, 0, 0.0);
    }
    if b == e.clips.len() {
        return (b - 1, b - 1, 0.0);
    }
    let (from, to) = (e.clips[b - 1].0, e.clips[b].0);
    (b - 1, b, if to > from { (e.blend_value - from) / (to - from) } else { 0.0 })
}

fn apply_entry(e: &mut Entry, on: &On, to: &mut Applied, start: &mut Pose, low: &mut Pose, fired: Option<&mut Vec<Fired>>) {
    if e.clips.is_empty() {
        apply_clip(e, e.animation, 1.0, on, to, fired);
        return;
    }
    let sk = to.sk;
    let (a, b, w) = around(e);
    let (clip_a, clip_b) = (e.clips[a].1, e.clips[b].1);
    let (da, db) = (sk.duration(clip_a as usize), sk.duration(clip_b as usize));
    let length = da + (db - da) * w;
    let scale = |d: f32| if length > 0.0 { d / length } else { 1.0 };
    if a == b || w <= 0.0 {
        apply_clip(e, clip_a, scale(da), on, to, fired);
        return;
    }
    if e.blend_pair != a {
        e.blend_pair = a;
        e.blend_turns.clear();
    }
    // Only the stronger clip fires its events.
    let (events_a, events_b) = if w < 0.5 { (fired, None) } else { (None, fired) };
    start.copy_from(to.pose, &sk.deform_at);
    apply_clip(e, clip_a, scale(da), on, to, events_a);
    low.copy_from(to.pose, &sk.deform_at);
    to.pose.copy_from(start, &sk.deform_at);
    apply_clip(e, clip_b, scale(db), on, to, events_b);
    to.pose.mix_from(low, w, &mut e.blend_turns, sk.bones.len(), &sk.deform_at);
}

/// `scale`: seconds of this clip per second of the entry.
fn apply_clip(e: &Entry, animation: u32, scale: f32, on: &On, to: &mut Applied, fired: Option<&mut Vec<Fired>>) {
    let Some(a) = to.sk.animations.get(animation as usize) else { return };
    let mut time = e.time * scale;
    let mut last = if e.last < 0.0 { -1.0 } else { e.last * scale };
    if !e.looped {
        time = time.min(a.duration);
        last = last.min(a.duration);
    }
    let head = Playhead { last, time, looped: e.looped, alpha: e.alpha, mix: on.mix };
    anim::apply(a, to, &head, on.mask);
    if let Some(fired) = fired {
        anim::fire(a, animation, on.track, &head, fired);
    }
}
