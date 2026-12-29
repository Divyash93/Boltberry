//! The timeline in the scene: values of a berry that move over time, like its place, its size or its colour.

use boltberry_script::tracks::{Key as TimeKey, Track, WAYS};
use boltberry_script::{Clip, Glide, KindInfo, Picture, STRETCH};

use super::panel::ROW;
use super::panel::transform::tidy;
use super::timeline::how_many;
use super::*;
use crate::keys::{length, value_at, which};

type Done = Result<(), String>;

/// How wide the names on the left are.
const NAMES: f32 = 178.0;
const RULER: f32 = 16.0;
const LINE_HIGH: f32 = 20.0;
/// Keys are set in steps of this many seconds.
const STEP: f32 = 0.05;
/// Pixels for one second.
const WIDES: [f32; 2] = [20.0, 1200.0];
const USUAL: [&str; 5] = ["idle", "open", "hit", "appear", "vanish"];

/// What can be added with one click, with the values that belong to it.
const CHOICES: [(&str, &[&str]); 9] = [
    ("Position", &["x", "y"]),
    ("Rotation", &["angle"]),
    ("Scale", &["scale"]),
    ("Width", &["scalex"]),
    ("Height", &["scaley"]),
    ("Shear", &["shear"]),
    ("Opacity", &["opacity"]),
    ("Color", &["red", "green", "blue"]),
    ("Pivot", &["pivotx", "pivoty"]),
];

/// How a value is called here.
fn label(value: &str) -> String {
    match value {
        "x" => "Position X",
        "y" => "Position Y",
        "angle" => "Rotation",
        "scale" => "Scale",
        "scalex" => "Width",
        "scaley" => "Height",
        "shear" => "Shear",
        "opacity" => "Opacity",
        "red" => "Red",
        "green" => "Green",
        "blue" => "Blue",
        "pivotx" => "Pivot X",
        "pivoty" => "Pivot Y",
        other => other,
    }
    .into()
}

/// How much one press of an arrow changes it.
fn step_of(value: &str) -> f32 {
    match value {
        "scale" | "scalex" | "scaley" | "opacity" | "bright" => 0.1,
        "angle" | "shear" | "red" | "green" | "blue" => 5.0,
        _ => 1.0,
    }
}

/// What a value is while nothing moves it, as a track counts it.
fn usual(kind: &KindInfo, value: &str) -> f32 {
    if boltberry_script::tracks::begins_at_0(value) {
        return 0.0;
    }
    if let Some(column) = kind.columns.iter().find(|c| c.0 == value) {
        return column.1;
    }
    match value {
        "scale" | "scalex" | "scaley" | "opacity" => 1.0,
        "red" => kind.color[0] as f32,
        "green" => kind.color[1] as f32,
        "blue" => kind.color[2] as f32,
        _ => 0.0,
    }
}

#[derive(Clone, PartialEq)]
enum Grab {
    /// The line that says which time is shown.
    Head,
    /// A key: its value, and its time.
    Key(String, f32),
}

pub struct Keys {
    /// Whose animation it is, and which one.
    berry: String,
    name: Option<String>,
    /// Its tracks, also while a key is dragged.
    tracks: Vec<Track>,
    /// Changed here and not in the script yet.
    changed: bool,
    /// It is on its way into the script.
    sent: bool,
    /// The time that is shown, in seconds.
    at: f32,
    pub playing: bool,
    /// Whatever is moved in the scene becomes a key.
    record: bool,
    /// The value and the time of the chosen key.
    chosen: Option<(String, f32)>,
    grab: Option<Grab>,
    /// Where the mouse went down on a key. It only moves once the mouse has.
    held_at: Option<f32>,
    /// Pixels for one second, and how many seconds are left of what is seen.
    wide: f32,
    from: f32,
    adding: bool,
    /// The last click was here, so Del means a key.
    pub active: bool,
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            berry: String::new(),
            name: None,
            tracks: Vec::new(),
            changed: false,
            sent: false,
            at: 0.0,
            playing: false,
            record: false,
            chosen: None,
            grab: None,
            held_at: None,
            wide: 240.0,
            from: 0.0,
            adding: false,
            active: false,
        }
    }
}

impl Keys {
    /// Takes over what the script says, but never while something is dragged.
    fn follow(&mut self, kind: &KindInfo) {
        if self.berry != kind.name {
            *self = Self { berry: kind.name.clone(), wide: self.wide, name: None, ..Self::default() };
        }
        if self.changed || self.sent || self.grab.is_some() {
            return;
        }
        let all = kind.animations();
        if !self.name.as_ref().is_some_and(|n| all.contains(&n.as_str())) {
            self.name = all.first().map(|n| n.to_string());
            (self.at, self.chosen, self.record) = (0.0, None, false);
        }
        self.tracks = kind.tracks.iter().filter(|t| Some(&t.name) == self.name.as_ref()).cloned().collect();
    }

    fn track(&self, value: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.value == value)
    }

    /// How much it is at the time that is shown.
    fn now(&self, kind: &KindInfo, value: &str) -> f32 {
        self.track(value).map_or_else(|| usual(kind, value), |t| value_at(t, self.at))
    }

    /// Sets a key at the time that is shown. A new track also gets one at the beginning, so that something moves.
    fn set(&mut self, kind: &KindInfo, value: &str, to: f32) {
        let Some(name) = self.name.clone() else { return };
        if self.track(value).is_none() {
            let mut keys = Vec::new();
            if self.at > 0.0 {
                keys.push(TimeKey { value: tidy(usual(kind, value)), at: 0.0, how: Glide::Soft });
            }
            self.tracks.push(Track { name, value: value.into(), keys });
        }
        let at = self.at;
        let track = self.tracks.iter_mut().find(|t| t.value == value).expect("just made");
        // The way to a key stays when only its number changes.
        let how = track.keys.iter().find(|k| (k.at - at).abs() < 0.0005).map_or(Glide::Soft, |k| k.how);
        track.put(TimeKey { value: to, at, how });
        self.chosen = Some((value.into(), at));
        self.changed = true;
    }

    fn key(&self) -> Option<TimeKey> {
        let (value, at) = self.chosen.as_ref()?;
        self.track(value)?.keys.iter().find(|k| k.at == *at).copied()
    }

    /// Changes the chosen key.
    fn change_key(&mut self, make: impl FnOnce(&mut TimeKey)) {
        let (Some(mut key), Some((value, at))) = (self.key(), self.chosen.clone()) else { return };
        make(&mut key);
        let track = self.tracks.iter_mut().find(|t| t.value == value).expect("it has this key");
        track.keys.retain(|k| k.at != at);
        track.put(key);
        self.chosen = Some((value, key.at));
        self.changed = true;
    }

    fn remove_key(&mut self) {
        let Some((value, at)) = self.chosen.take() else { return };
        for track in self.tracks.iter_mut().filter(|t| t.value == value) {
            track.keys.retain(|k| k.at != at);
        }
        self.tracks.retain(|t| !t.keys.is_empty());
        self.changed = true;
    }
}

impl Draft {
    /// Every line with a track of this animation: whose it is, how it is written, and what it says.
    pub(super) fn tracks_of(&self, berry: &str, name: &str) -> Vec<(String, String, Track)> {
        let mut all: Vec<(String, String, Track)> = Vec::new();
        for owner in self.family(berry) {
            let Some((_, part)) = self.find(Some(&owner)) else { continue };
            for (_, line) in part.settings.iter().filter(|s| s.0 == "track") {
                if let Some(track) = Track::from_text(line).filter(|t| t.name == name)
                    && !all.iter().any(|a| a.2.value == track.value)
                {
                    all.push((owner.clone(), line.clone(), track));
                }
            }
        }
        all
    }

    /// Writes all tracks of one animation. Those that are not in `new` go away.
    pub fn write_tracks(&mut self, berry: &str, name: &str, new: &[Track]) -> Done {
        let old = self.tracks_of(berry, name);
        for (owner, line, track) in &old {
            let to = new.iter().find(|t| t.value == track.value);
            if to == Some(track) {
                continue;
            }
            let (path, part) = self.part(Some(owner))?;
            self.with(&path, |text| match to {
                Some(to) => part.change_setting(text, "track", line, &to.text()),
                None => part.drop_settings(text, "track", |s| s == line),
            })?;
        }
        for track in new.iter().filter(|t| !old.iter().any(|o| o.2.value == t.value)) {
            let (path, part) = self.part(Some(berry))?;
            self.with(&path, |text| part.add_setting(text, "track", &track.text()))?;
        }
        Ok(())
    }

    /// Another name for an animation, also for its clip and in every `animate`.
    pub fn rename_animation(&mut self, berry: &str, old: &str, new: &str) -> Done {
        Clip::check_name(new)?;
        if !self.tracks_of(berry, new).is_empty() || self.clip_of(berry, new).is_some() {
            return Err(format!("There is already an animation called \"{new}\""));
        }
        let lines = self.tracks_of(berry, old);
        for (owner, line, track) in &lines {
            let (path, part) = self.part(Some(owner))?;
            self.with(&path, |text| part.change_setting(text, "track", line, &Track { name: new.into(), ..track.clone() }.text()))?;
        }
        for owner in self.family(berry) {
            let (path, part) = self.part(Some(&owner))?;
            if part.setting("autoplay") == Some(&format!("\"{old}\"")) {
                self.with(&path, |text| part.set_setting(text, "autoplay", &format!("\"{new}\"")))?;
            }
        }
        match self.clip_of(berry, old) {
            // This also changes every `animate`.
            Some(clip) => self.write_clip(berry, Some(old), &Clip { name: new.into(), ..clip }),
            None => self.rename_animates(lines.first().map_or(berry, |l| &l.0), old, new),
        }
    }

    pub fn remove_animation(&mut self, berry: &str, name: &str) -> Done {
        self.write_tracks(berry, name, &[])?;
        if self.clip_of(berry, name).is_some() {
            self.remove_clip(berry, name)?;
        }
        let more = |s: &(String, String)| s.0 == "track" || s.0 == "clip";
        let owners = self.family(berry);
        let empty = !owners.iter().any(|o| self.find(Some(o)).is_some_and(|(_, p)| p.settings.iter().any(more)));
        for owner in owners {
            let (_, part) = self.part(Some(&owner))?;
            if part.setting("autoplay").is_some_and(|a| empty || a == format!("\"{name}\"")) {
                self.setting(Some(&owner), "autoplay", None)?;
            }
        }
        Ok(())
    }
}

impl Editor {
    fn animated(&self) -> Option<KindInfo> {
        self.program().kinds.iter().find(|k| Some(&k.name) == self.about.as_ref()).cloned()
    }

    pub(super) fn sees_keys(&self) -> bool {
        self.broken.is_none() && self.sees_tab(drawer::Tab::Moves)
    }

    /// Opens the tab, high enough to see something.
    pub(super) fn open_keys(&mut self) {
        self.close_rig();
        if self.about.is_none() {
            // The one that is chosen, or the first in the scene.
            let first = self.selected.last().map(|i| self.shown[*i].kind).or(self.shown.first().map(|b| b.kind));
            self.about = first.map(|k| self.program().kinds[k].name.clone());
        }
        self.brush = None;
        (self.page, self.alone, self.mistake_seen) = (Page::Scene, false, true);
        if !self.is_out(docks::Part::Low(drawer::Tab::Moves)) {
            self.desk.tab = Some(drawer::Tab::Moves);
            self.desk.low = self.desk.low.max(240.0);
        }
        self.desk.save();
    }

    /// Is everything that is moved in the scene a key now?
    pub(super) fn records(&self) -> bool {
        self.keys.record && self.sees_keys() && self.keys.name.is_some() && Some(&self.keys.berry) == self.about.as_ref()
    }

    /// Ends the recording. The scene is as it is without an animation.
    pub(super) fn end_record(&mut self) {
        if std::mem::take(&mut self.keys.record) {
            self.refresh();
        }
    }

    /// How much each column of this kind is changed by the animation at the time that is shown.
    pub(super) fn posed(&self) -> Option<(usize, Vec<(usize, f32)>)> {
        if !self.sees_keys() || self.keys.name.is_none() {
            return None;
        }
        let at = self.program().kinds.iter().position(|k| k.name == self.keys.berry)?;
        let kind = &self.program().kinds[at];
        let one = |t: &Track| Some((kind.columns.iter().position(|c| c.0 == t.value)?, value_at(t, self.keys.at) - usual(kind, &t.value)));
        Some((at, self.keys.tracks.iter().filter_map(one).collect()))
    }

    /// For a clip in the scene: which animation it shows, and how many frames after its beginning.
    pub(super) fn clip_time(&self, kind: usize) -> Option<(f32, f32)> {
        let info = &self.program().kinds[kind];
        let first = info.columns.iter().find(|c| c.0 == "clip loop")?.1;
        let (number, time) = match (&self.keys.name, self.sees_keys() && info.name == self.keys.berry) {
            (Some(name), true) => (info.animations().iter().position(|n| n == name)? as f32, self.keys.at),
            _ => (first, self.clock),
        };
        let clip = info.clips.get(which(number)?)?;
        let count = clip.frames.len() as f32;
        // The world adds the time since the editor was started.
        Some((number, ((time - self.clock) * clip.speed).rem_euclid(count)))
    }

    /// Whatever the chosen berry was moved, turned or stretched becomes a key at this time.
    pub(super) fn record(&mut self, group: &str) {
        let Some(kind) = self.animated() else { return };
        let same = |i: &&usize| self.program().kinds[self.shown[**i].kind].name == kind.name;
        let Some(i) = self.selected.iter().rev().find(same).copied() else {
            self.message = format!("While you record, only {} can be moved. Press Record again to stop", kind.name);
            return self.refresh();
        };
        let now = self.shown[i].spot();
        let Some(base) = scene::shown(&self.scene.placed, self.program(), &self.always).get(i).map(|b| b.spot()) else { return };
        let keys = &self.keys;
        let mut new = vec![("x", now.at.x - base.at.x), ("y", now.at.y - base.at.y), ("angle", now.angle - base.angle)];
        let [all, wide, high, shear] = base.stretch;
        let [x, y] = scene::both(now.stretch);
        let usually = STRETCH.map(|s| usual(&kind, s.0));
        let sides = keys.track("scalex").is_some() || keys.track("scaley").is_some();
        if !sides && (x / wide - y / high).abs() < 0.006 {
            new.push(("scale", usually[0] + x / wide - all));
        } else {
            let all = all + keys.now(&kind, "scale") - usually[0];
            if all != 0.0 {
                new.extend([("scalex", usually[1] + x / all - wide), ("scaley", usually[2] + y / all - high)]);
            }
        }
        new.push(("shear", usually[3] + now.stretch[3] - shear));
        new.retain(|(name, to)| to.is_finite() && (to - keys.now(&kind, name)).abs() > 0.006);
        if new.is_empty() {
            return self.refresh();
        }
        for (name, to) in &new {
            self.keys.set(&kind, name, tidy(*to));
        }
        let words: Vec<String> = new.iter().map(|(name, _)| label(name)).collect();
        let message = format!("Key at {} s: {}", number_text(tidy(self.keys.at)), words.join(", "));
        self.send_keys(group, message);
    }

    /// What a value is at the time that is shown, while keys are recorded.
    pub(super) fn recorded(&self, value: &str) -> Option<f32> {
        let kind = self.animated().filter(|_| self.records())?;
        Some(self.keys.now(&kind, value))
    }

    /// Keys for values that were changed on the right side.
    pub(super) fn record_values(&mut self, group: &str, all: &[(&str, f32)]) {
        let Some(kind) = self.animated() else { return };
        for (name, to) in all {
            self.keys.set(&kind, name, *to);
        }
        let words: Vec<String> = all.iter().map(|(name, _)| label(name)).collect();
        self.send_keys(group, format!("Key at {} s: {}", number_text(tidy(self.keys.at)), words.join(", ")));
    }

    fn send_keys(&mut self, group: &str, message: String) {
        self.keys.changed = false;
        let Some(name) = self.keys.name.clone() else { return };
        let (berry, tracks) = (self.keys.berry.clone(), self.keys.tracks.clone());
        self.keys.sent = true;
        let group = group.to_string();
        self.later(move |e, g| {
            e.apply(g, &group, &message, true, |d| d.write_tracks(&berry, &name, &tracks));
            e.keys.sent = false;
        });
    }

    /// Lets time pass, and takes over what the script says.
    pub(super) fn tick_keys(&mut self) {
        if !self.sees_keys() {
            (self.keys.playing, self.keys.active) = (false, false);
            return self.end_record();
        }
        let Some(kind) = self.animated() else { return self.end_record() };
        let before = self.keys.tracks.clone();
        self.keys.follow(&kind);
        if self.keys.record && before != self.keys.tracks {
            // Undone, or changed in the script.
            self.refresh();
        }
        if self.keys.playing {
            let place = kind.animations().iter().position(|n| Some(*n) == self.keys.name.as_deref());
            let long = place.map_or(0.0, |p| length(&kind, p));
            self.keys.at += self.passed;
            if self.keys.at >= long {
                self.keys.at = if long > 0.0 { self.keys.at % long } else { 0.0 };
            }
        }
    }

    pub(super) fn play_keys(&mut self) {
        if self.keys.name.is_some() {
            self.keys.playing = !self.keys.playing;
            self.end_record();
        }
    }

    fn show_time(&mut self, at: f32) {
        self.keys.at = at;
        self.keys.playing = false;
        if self.keys.record {
            self.refresh();
        }
    }

    /// Del in the scene. False if no key is chosen.
    pub(super) fn remove_chosen_key(&mut self) -> bool {
        if !self.sees_keys() || !self.keys.active || self.keys.chosen.is_none() {
            return false;
        }
        self.keys.remove_key();
        self.send_keys("", "The key is gone. Ctrl+Z brings it back".into());
        true
    }

    /// A new animation of the berry on the right side.
    pub(super) fn new_animation(&mut self) {
        let Some(kind) = self.animated() else { return self.message = "Choose a berry first".into() };
        let all = kind.animations();
        let more = (1..).map(|n| format!("move{n}"));
        let name = USUAL.iter().map(|n| n.to_string()).chain(more).find(|n| !all.contains(&n.as_str())).expect("endless");
        // An animation is its tracks, so it begins with one. Nothing moves yet.
        let track = Track { name: name.clone(), value: "y".into(), keys: vec![TimeKey { value: 0.0, at: 0.0, how: Glide::Soft }] };
        let (berry, message) = (kind.name.clone(), format!("Choose a time, press Record, and move {} in the scene. In the script: animate \"{name}\"", kind.name));
        self.later(move |e, g| {
            if e.apply(g, "", &message, true, |d| d.write_tracks(&berry, &name, &[track])) {
                e.keys = Keys { berry, name: Some(name), at: 0.5, wide: e.keys.wide, ..Keys::default() };
            }
        });
    }

    pub(super) fn keys_page(&mut self, r: Rect, kind: &KindInfo) {
        if self.ui.press.is_some() {
            self.keys.active = r.has(self.ui.mouse);
        }
        if kind.animations().is_empty() {
            let (x, y) = (r.middle().x, r.at.y + r.size.y * 0.35);
            self.ui.text(&format!("Move, turn, scale, shear, fade or color {} over time", kind.name), x, y - 16.0, SMALL, TEXT, Align::Center);
            if self.ui.sign_button(Rect::new(x - 142.0, y, 138.0, 22.0), Some(Sign::Plus), "New animation", Style::Main) {
                self.new_animation();
            }
            let can = self.can_be_drawn(&kind.name);
            let button = Rect::new(x + 4.0, y, 138.0, 22.0);
            if self.ui.over(button) {
                self.hint = "For a picture that changes, like legs that walk".into();
            }
            if can && self.ui.sign_button(button, Some(Sign::Brush), "Draw frames", Style::Plain) {
                self.later(|e, g| e.go_to(g, Page::Draw));
            }
            return;
        }
        self.keys_tools(Rect::new(r.at.x, r.at.y, r.size.x, ROW), kind);
        let foot = Rect::new(r.at.x, r.end().y - ROW - 3.0, r.size.x - 4.0, ROW);
        let body = Rect::new(r.at.x, r.at.y + ROW + 6.0, r.size.x - 4.0, foot.at.y - r.at.y - ROW - 11.0);
        if self.keys.adding {
            self.keys_choices(body, kind);
        } else {
            self.keys_lines(body, kind);
        }
        self.key_foot(foot);
        if self.keys.changed && !self.ui.down {
            self.send_keys("keys", "The animation is changed".into());
        }
    }

    /// The line at the top: play, record, the time, and which animation it is.
    fn keys_tools(&mut self, r: Rect, kind: &KindInfo) {
        let mut x = r.at.x;
        let mut next = |w: f32| {
            let place = Rect::new(x, r.at.y, w, r.size.y);
            x += w + 4.0;
            place
        };
        let play = next(24.0);
        if self.ui.over(play) {
            self.hint = "Play or stop it here in the scene (Space)".into();
        }
        if self.ui.sign_button(play, Some(if self.keys.playing { Sign::Stop } else { Sign::Play }), "", Style::Plain) {
            self.play_keys();
        }
        let record = next(62.0);
        if self.ui.over(record) {
            self.hint = format!("While this is on, moving, turning or scaling {} in the scene sets keys at the time that is shown", kind.name);
        }
        let on = self.keys.record;
        if on {
            self.ui.round(record, RED, ROUND);
        }
        if self.ui.button(record, "   Record", if on { Style::Ghost } else { Style::Plain }) {
            (self.keys.record, self.keys.playing) = (!on, false);
            if !on && self.selected.is_empty() {
                // So that its handles are there at once.
                let first = (0..self.shown.len()).find(|i| self.program().kinds[self.shown[*i].kind].name == kind.name);
                self.selected.extend(first);
            }
            self.refresh();
        }
        self.ui.round(Rect::new(record.at.x + 8.0, record.middle().y - 3.5, 7.0, 7.0), [226, 84, 72, 255], 3.5);
        let time = next(56.0);
        if self.ui.over(time) {
            self.hint = "The time that is shown, in seconds".into();
        }
        if let Some(to) = self.ui.number("key time", time, tidy(self.keys.at), STEP, false) {
            self.show_time(to.clamp(0.0, 600.0));
        }
        let unit = next(8.0);
        self.ui.text("s", unit.at.x, unit.middle().y, SMALL, DIM, Align::Left);

        // From the right: throwing away, playing by itself, the name.
        let Some(name) = self.keys.name.clone() else { return };
        let place = kind.animations().iter().position(|n| *n == name);
        let bin = Rect::new(r.end().x - 28.0, r.at.y, 24.0, r.size.y);
        if self.ui.over(bin) {
            self.hint = format!("Deletes the animation {name}. Ctrl+Z brings it back");
        }
        if self.ui.sign_button(bin, Some(Sign::Trash), "", Style::Ghost) {
            let (berry, name) = (kind.name.clone(), name.clone());
            self.end_record();
            self.change("", format!("The animation {name} is gone. Ctrl+Z brings it back"), move |d| d.remove_animation(&berry, &name));
        }
        let auto = Rect::new(bin.at.x - 100.0, r.at.y, 96.0, r.size.y);
        let first = kind.columns.iter().find(|c| c.0 == "clip loop").map(|c| c.1);
        let by_itself = first.and_then(which) == place;
        if self.ui.over(auto) {
            self.hint = if by_itself { "It plays when the berry is made, on and on" } else { "It only plays when the script says it" }.into();
        }
        if self.ui.button(auto, "Plays by itself", if by_itself { Style::On } else { Style::Plain }) {
            let (berry, to) = (kind.name.clone(), if by_itself { "off".to_string() } else { format!("\"{name}\"") });
            let message = if by_itself { format!("Now the script plays it: animate \"{name}\". With \"once\" or \"stay\" behind it, only one time") } else { format!("{name} plays by itself") };
            self.change("", message, move |d| d.setting(Some(&berry), "autoplay", Some(&to)));
        }
        let field = Rect::new(auto.at.x - 98.0, r.at.y, 94.0, r.size.y);
        if self.ui.over(field) {
            self.hint = "The name of this animation. Every animate in the script follows".into();
        }
        if let Some(typed) = self.ui.field("animation name", field, &name, false)
            && typed.done
            && typed.text.trim() != name
        {
            let (berry, old, new) = (kind.name.clone(), name.clone(), typed.text.trim().to_string());
            self.later(move |e, g| {
                let message = format!("It is called {new} now. In the script: animate \"{new}\"");
                if e.apply(g, "", &message, true, |d| d.rename_animation(&berry, &old, &new)) {
                    e.keys.name = Some(new);
                }
            });
        }

        // All animations of this berry, as many as there is room for.
        let end = field.at.x - 32.0;
        for other in kind.animations() {
            let wide = self.ui.width(other, SMALL) + 16.0;
            if x + wide > end {
                break;
            }
            let place = Rect::new(x, r.at.y, wide, r.size.y);
            x += wide + 2.0;
            if self.ui.button(place, other, if other == name { Style::On } else { Style::Ghost }) && other != name {
                self.end_record();
                self.keys = Keys { berry: kind.name.clone(), name: Some(other.into()), wide: self.keys.wide, ..Keys::default() };
            }
        }
        let plus = Rect::new(x, r.at.y, 22.0, r.size.y);
        if self.ui.over(plus) {
            self.hint = "One more animation".into();
        }
        if self.ui.sign_button(plus, Some(Sign::Plus), "", Style::Ghost) {
            self.end_record();
            self.new_animation();
        }
    }

    /// What can be moved over time.
    fn keys_choices(&mut self, r: Rect, kind: &KindInfo) {
        let own: Vec<String> = kind.columns.iter().enumerate().filter(|(i, c)| {
            !c.0.contains(' ') && !kind.is_text(*i) && c.0 != "z" && !["busy", "frame", "row", "animate", "ground", "held", "chosen"].contains(&c.0.as_str())
                && !CHOICES.iter().any(|w| w.1.contains(&c.0.as_str()))
        }).map(|c| c.1.0.clone()).collect();
        let mut all: Vec<(String, Vec<String>)> = CHOICES.iter().map(|(name, values)| (name.to_string(), values.iter().map(|v| v.to_string()).collect())).collect();
        all.extend(own.into_iter().map(|v| (v.clone(), vec![v])));
        all.retain(|(_, values)| values.iter().any(|v| self.keys.track(v).is_none()));
        self.ui.text("What should move over time?", r.at.x + 2.0, r.at.y + 9.0, SMALL, DIM, Align::Left);
        let close = Rect::new(r.end().x - 60.0, r.at.y, 60.0, ROW);
        if self.ui.button(close, "Back", Style::Ghost) {
            self.keys.adding = false;
        }
        const WIDE: f32 = 92.0;
        let across = ((r.size.x / WIDE) as usize).max(1);
        for (i, (name, values)) in all.into_iter().enumerate() {
            let place = Rect::new(r.at.x + (i % across) as f32 * WIDE, r.at.y + 24.0 + (i / across) as f32 * 24.0, WIDE - 4.0, 20.0);
            if place.end().y > r.end().y {
                break;
            }
            let short = self.ui.fit(&name, SMALL, WIDE - 12.0);
            if self.ui.button(place, &short, Style::Plain) {
                for value in values.iter().filter(|v| self.keys.track(v).is_none()).cloned().collect::<Vec<_>>() {
                    self.keys.set(kind, &value, tidy(usual(kind, &value)));
                }
                self.keys.adding = false;
                self.send_keys("", format!("{name} has keys now. Change its number at another time to make the next key"));
            }
        }
    }

    /// The names with their numbers, and the time with all keys.
    fn keys_lines(&mut self, r: Rect, kind: &KindInfo) {
        let lane = Rect::new(r.at.x + NAMES, r.at.y, r.size.x - NAMES, r.size.y);
        // Zooming, around the mouse.
        if self.ui.over(lane) && self.ui.wheel != 0.0 && (self.ui.held.ctrl || self.ui.mouse.y < lane.at.y + RULER) {
            let under = (self.ui.mouse.x - lane.at.x) / self.keys.wide + self.keys.from;
            self.keys.wide = (self.keys.wide * 1.2f32.powf(self.ui.wheel)).clamp(WIDES[0], WIDES[1]);
            self.keys.from = under - (self.ui.mouse.x - lane.at.x) / self.keys.wide;
            self.ui.wheel = 0.0;
        }
        if self.ui.over(lane) && self.ui.held.shift {
            self.keys.from -= std::mem::take(&mut self.ui.wheel) * 60.0 / self.keys.wide;
        }
        self.keys.from = self.keys.from.max(0.0);
        const SPACE: f32 = 8.0;
        let (wide, from) = (self.keys.wide, self.keys.from);
        let to_x = |time: f32| lane.at.x + SPACE + (time - from) * wide;
        let to_time = |x: f32| ((x - lane.at.x - SPACE) / wide + from).max(0.0);
        let free = self.ui.held.shift;
        let tidy_time = |t: f32| if free { (t * 100.0).round() / 100.0 } else { tidy((t / STEP).round() * STEP) };

        // The ruler.
        let ruler = Rect::new(lane.at.x, lane.at.y, lane.size.x, RULER);
        self.ui.round(Rect::new(lane.at.x, lane.at.y, lane.size.x, lane.size.y), DEEP, ROUND);
        self.ui.only_in(lane);
        let step = [0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().find(|s| s * wide > 44.0).unwrap_or(30.0);
        let mut n = (from / step).floor().max(0.0);
        while to_x(n * step) < lane.end().x {
            let x = to_x(n * step).round();
            self.ui.rect(Rect::new(x, ruler.at.y, 1.0, lane.size.y), PANEL);
            self.ui.text(&number_text(tidy(n * step)), x + 3.0, ruler.middle().y, TINY, DIM, Align::Left);
            n += 1.0;
        }
        self.ui.free();
        if self.ui.over(ruler) {
            self.hint = "Click or drag to choose the time. Wheel: closer. Shift+wheel: to the side".into();
        }
        if self.ui.take_pressed(ruler) {
            self.ui.leave_field();
            self.keys.grab = Some(Grab::Head);
        }

        // One line for each value.
        let rows = Rect::new(r.at.x, r.at.y + RULER + 2.0, r.size.x, r.size.y - RULER - 2.0);
        let place = kind.animations().iter().position(|n| Some(*n) == self.keys.name.as_deref());
        let clip = place.and_then(|p| kind.clips.get(p)).cloned();
        let count = self.keys.tracks.len() + clip.is_some() as usize + 1;
        let down = self.ui.scroll("key lines", rows, count as f32 * LINE_HIGH);
        let mut y = rows.at.y - down;
        let mut set = None;
        let mut gone = None;
        self.ui.only_in(rows);
        if let Some(clip) = clip {
            let line = Rect::new(rows.at.x, y, rows.size.x, LINE_HIGH);
            y += LINE_HIGH;
            self.ui.sign(Sign::Video, line.at.x + 8.0, line.middle().y, true, DIM);
            self.ui.text(&format!("Frames   {}", how_many(clip.frames.len())), line.at.x + 18.0, line.middle().y, SMALL, TEXT, Align::Left);
            let open = Rect::new(line.at.x + NAMES - 48.0, y - LINE_HIGH + 1.0, 42.0, LINE_HIGH - 2.0);
            if self.ui.button(open, "Draw", Style::Ghost) {
                let name = clip.name.clone();
                self.later(move |e, g| {
                    e.go_to(g, Page::Draw);
                    e.show_animation(name);
                });
            }
            self.ui.only_in(lane.cut(rows));
            if let Picture::File(file) = kind.picture {
                for (i, frame) in clip.frames.iter().enumerate() {
                    let x = to_x(i as f32 / clip.speed.max(0.01));
                    let Some(sheet) = self.play.pictures.files.get(file).filter(|_| x > lane.at.x - 20.0 && x < lane.end().x) else { continue };
                    if let Some(uv) = sheet.frames.parts.get(*frame as usize) {
                        let icon = Icon { texture: sheet.texture, uv: *uv, size: kind.size.into() };
                        self.ui.icon(Rect::new(x, y - LINE_HIGH + 1.0, LINE_HIGH - 2.0, LINE_HIGH - 2.0), icon, kind.color);
                    }
                }
            }
            self.ui.only_in(rows);
        }
        for track in self.keys.tracks.clone() {
            let line = Rect::new(rows.at.x, y, rows.size.x, LINE_HIGH);
            y += LINE_HIGH;
            if line.end().y < rows.at.y || line.at.y > rows.end().y {
                continue;
            }
            let mine = self.keys.chosen.as_ref().is_some_and(|c| c.0 == track.value);
            let name = self.ui.fit(&label(&track.value), SMALL, 74.0);
            self.ui.text(&name, line.at.x + 4.0, line.middle().y, SMALL, if mine { LEMON } else { TEXT }, Align::Left);
            let field = Rect::new(line.at.x + 80.0, line.at.y + 1.0, 58.0, LINE_HIGH - 2.0);
            if self.ui.over(field) {
                self.hint = format!("{} at this time. Another number sets a key here. In the script: {}", label(&track.value), track.value);
            }
            let now = tidy(value_at(&track, self.keys.at));
            if let Some(to) = self.ui.number(&format!("key {}", track.value), field, now, step_of(&track.value), false) {
                set = Some((track.value.clone(), to));
            }
            let here = track.keys.iter().find(|k| (k.at - self.keys.at).abs() < 0.0005).copied();
            let dot = Rect::new(field.end().x + 2.0, field.at.y, 16.0, field.size.y);
            if self.ui.over(dot) {
                self.hint = if here.is_some() { "Takes this key away" } else { "Sets a key here" }.into();
            }
            if self.ui.button(dot, "", Style::Ghost) {
                match here {
                    Some(key) => gone = Some((track.value.clone(), key.at)),
                    None => set = Some((track.value.clone(), now)),
                }
            }
            self.diamond(dot.middle(), 3.0, if here.is_some() { LEMON } else { DIM });
            let bin = Rect::new(dot.end().x, field.at.y, 16.0, field.size.y);
            if self.ui.over(bin) {
                self.hint = format!("{} does not move any more", label(&track.value));
            }
            if self.ui.sign_button(bin, Some(Sign::Cross), "", Style::Ghost) {
                self.keys.tracks.retain(|t| t.value != track.value);
                self.keys.chosen = None;
                self.send_keys("", format!("{} has no keys any more", label(&track.value)));
            }

            self.ui.only_in(lane.cut(rows));
            self.ui.rect(Rect::new(lane.at.x, line.end().y - 1.0, lane.size.x, 1.0), PANEL);
            let (first, last) = (to_x(track.keys[0].at), to_x(track.length()));
            self.ui.rect(Rect::new(first, line.middle().y - 0.5, last - first, 1.0), FAINT);
            for key in &track.keys {
                let middle = Vec2::new(to_x(key.at), line.middle().y);
                let hit = Rect { at: middle - 7.0, size: Vec2::splat(14.0) };
                let on = self.keys.chosen.as_ref() == Some(&(track.value.clone(), key.at));
                let over = self.ui.over(hit);
                self.diamond(middle, if over || on { 5.0 } else { 4.0 }, if on { LEMON } else if over { TEXT } else { [176, 180, 172, 255] });
                if over {
                    self.hint = format!("{} is {} at {} s, {}. Drag it to another time. Del takes it away", label(&track.value), number_text(tidy(key.value)), number_text(tidy(key.at)), key.how.word());
                }
                if self.ui.take_pressed(hit) {
                    self.ui.leave_field();
                    self.keys.chosen = Some((track.value.clone(), key.at));
                    self.keys.grab = Some(Grab::Key(track.value.clone(), key.at));
                    self.keys.held_at = Some(self.ui.mouse.x);
                    self.show_time(key.at);
                }
            }
            self.ui.only_in(rows);
        }
        let add = Rect::new(rows.at.x, y + 1.0, 80.0, LINE_HIGH - 2.0);
        if self.ui.over(add) {
            self.hint = "Something else that moves over time: position, rotation, scale, shear, opacity, color, or a value of your own".into();
        }
        if self.ui.sign_button(add, Some(Sign::Plus), "Add value", Style::Ghost) {
            self.keys.adding = true;
        }
        self.ui.free();
        // A click beside the keys.
        if self.ui.take_pressed(lane) {
            self.ui.leave_field();
            self.keys.chosen = None;
            self.keys.grab = Some(Grab::Head);
        }

        if self.keys.held_at.is_some_and(|x| (x - self.ui.mouse.x).abs() > 3.0) {
            self.keys.held_at = None;
        }
        // A quick click is already over when it is seen here.
        if self.ui.down || self.keys.grab == Some(Grab::Head) {
            let time = tidy_time(to_time(self.ui.mouse.x));
            match self.keys.grab.clone() {
                Some(Grab::Head) if time != self.keys.at => self.show_time(time),
                Some(Grab::Key(value, at)) if time != at && self.keys.held_at.is_none() => {
                    // Not onto another one: that one would be lost.
                    let taken = self.keys.track(&value).is_some_and(|t| t.keys.iter().any(|k| (k.at - time).abs() < 0.0005));
                    if !taken {
                        self.keys.change_key(|k| k.at = time);
                        self.keys.grab = Some(Grab::Key(value, time));
                        self.show_time(time);
                    }
                }
                _ => {}
            }
        }
        if !self.ui.down {
            (self.keys.grab, self.keys.held_at) = (None, None);
        }
        if let Some((value, to)) = set {
            self.keys.playing = false;
            self.keys.at = tidy(self.keys.at);
            self.keys.set(kind, &value, to);
            let message = format!("{} is {} at {} s", label(&value), number_text(to), number_text(self.keys.at));
            self.send_keys(&format!("key {value}"), message);
        } else if gone.is_some() {
            self.keys.chosen = gone;
            self.keys.remove_key();
            self.send_keys("", "The key is gone. Ctrl+Z brings it back".into());
        }

        // The time that is shown.
        self.ui.only_in(lane);
        self.ui.on_top = true;
        let x = to_x(self.keys.at);
        self.ui.rect(Rect::new(x - 0.75, lane.at.y, 1.5, lane.size.y), LEMON);
        self.ui.round(Rect::new(x - 4.0, lane.at.y, 8.0, 7.0), LEMON, 2.0);
        self.ui.on_top = false;
        self.ui.free();
    }

    fn diamond(&mut self, middle: Vec2, size: f32, color: Color) {
        // Thin lines beside each other, so its corners are sharp.
        let count = (size * 2.0).ceil();
        for i in 0..=count as i32 {
            let y = -size + i as f32 * (2.0 * size / count);
            let half = size - y.abs();
            self.ui.rect(Rect::new(middle.x - half, middle.y + y - 0.5, half * 2.0, 1.1), color);
        }
    }

    /// The chosen key in numbers, and the way to it.
    fn key_foot(&mut self, r: Rect) {
        let Some(key) = self.keys.key() else {
            let words = if self.keys.record { "Recording: choose a time above, then move, turn or scale the berry in the scene" } else { "Click a key to change it. Record sets keys while you move the berry in the scene" };
            let words = self.ui.fit(words, SMALL, r.size.x - 4.0);
            return self.ui.text(&words, r.at.x + 2.0, r.middle().y, SMALL, DIM, Align::Left);
        };
        let value = self.keys.chosen.as_ref().map(|c| c.0.clone()).unwrap_or_default();
        let mut x = r.at.x + 2.0;
        for (word, id, now, step) in [(label(&value), "chosen key value", key.value, step_of(&value)), ("at".into(), "chosen key time", key.at, STEP)] {
            let word = self.ui.fit(&word, SMALL, 80.0);
            self.ui.text(&word, x, r.middle().y, SMALL, DIM, Align::Left);
            x += self.ui.width(&word, SMALL) + 7.0;
            let field = Rect::new(x, r.at.y, 60.0, r.size.y);
            x += 70.0;
            if let Some(to) = self.ui.number(id, field, tidy(now), step, false) {
                let time = id.ends_with("time");
                self.keys.change_key(|k| if time { k.at = tidy(to.clamp(0.0, 600.0)) } else { k.value = to });
                if time {
                    self.show_time(tidy(to.clamp(0.0, 600.0)));
                }
                self.send_keys(id, format!("{} is {} at {} s", label(&value), number_text(tidy(if time { key.value } else { to })), number_text(tidy(if time { to } else { key.at }))));
            }
        }
        if key.at == 0.0 {
            return;
        }
        let words = WAYS.map(|w| w.1);
        let place = Rect::new(x, r.at.y, 330.0f32.min(r.end().x - x), r.size.y);
        let mut help = None;
        let now = WAYS.iter().position(|w| w.0 == key.how);
        let to = self.ui.choices(place, &words, now, |i| help = Some(i));
        if let Some(i) = help {
            self.hint = [
                "The way to this key: starts and stops slowly",
                "The way to this key: always as fast",
                "The way to this key: starts slowly and gets faster",
                "The way to this key: starts fast and gets slower",
                "The way to this key: falls and bounces a few times",
                "The way to this key: goes a bit too far and comes back",
                "The way to this key: waits, and is there at once",
            ][i].into();
        }
        if let Some(i) = to {
            self.keys.change_key(|k| k.how = WAYS[i].0);
            self.send_keys("", format!("The way to this key: {}", WAYS[i].1));
        }
    }

    /// A character with bones has its own animations. It can have keys as well.
    pub(super) fn has_keys(&self, kind: &KindInfo) -> bool {
        !matches!(kind.picture, Picture::Bones(_)) || !kind.tracks.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boltberry_script::Program;

    fn draft(text: &str) -> Draft {
        let texts = [(PathBuf::from("game.berry"), text.to_string())].into();
        Draft { place: PathBuf::from("game.berry"), texts, level: None }
    }

    fn text(d: &Draft) -> String {
        let text = d.texts.values().next().unwrap().clone();
        if let Err(e) = Program::new(&[&text]) {
            panic!("line {}: {}\n{text}", e.at.line, e.message);
        }
        text
    }

    fn track(text: &str) -> Track {
        Track::from_text(text).unwrap()
    }

    const DOOR: &str = "piece Pulse\n  track \"idle\" scale 1 at 0, 2 at 1  # big\n\nberry Door\n  use Pulse\n  size 10\n  track \"open\" angle 0 at 0, 90 at 0.5\n  autoplay \"open\"\n  start\n    animate \"open\" once\n";

    #[test]
    fn tracks_are_written_where_they_stand() {
        let mut d = draft(DOOR);
        d.write_tracks("Door", "open", &[track("\"open\" angle 0 at 0, 45 at 1 bounce"), track("\"open\" x 0 at 0, 9 at 1")]).unwrap();
        assert!(text(&d).contains("  track \"open\" angle 0 at 0, 45 at 1 bounce\n") && text(&d).contains("  track \"open\" x 0 at 0, 9 at 1\n"));
        // The piece keeps its line, with its comment.
        d.write_tracks("Door", "idle", &[track("\"idle\" scale 1 at 0, 3 at 1")]).unwrap();
        assert!(text(&d).starts_with("piece Pulse\n  track \"idle\" scale 1 at 0, 3 at 1  # big\n"), "{}", text(&d));
        d.write_tracks("Door", "open", &[track("\"open\" x 0 at 0, 9 at 1")]).unwrap();
        assert!(!text(&d).contains("angle"));
    }

    #[test]
    fn an_animation_gets_another_name_everywhere() {
        let mut d = draft(DOOR);
        assert!(d.rename_animation("Door", "open", "idle").is_err());
        d.rename_animation("Door", "open", "swing").unwrap();
        let new = text(&d);
        assert!(!new.contains("\"open\"") && new.contains("animate \"swing\" once") && new.contains("autoplay \"swing\"") && new.contains("track \"swing\" angle"), "{new}");
        d.remove_animation("Door", "idle").unwrap();
        assert!(text(&d).contains("autoplay"));
        let mut d = draft("berry A\n  size 9\n  track \"a\" x 1 at 0\n  autoplay off\n");
        d.remove_animation("A", "a").unwrap();
        assert_eq!(text(&d), "berry A\n  size 9\n");
    }

    #[test]
    fn a_new_track_begins_at_the_start() {
        let program = Program::new(&["berry A\n  size 9\n  color 10 20 30\n  track \"a\" y 0 at 0\n"]).unwrap_or_else(|e| panic!("{}", e.message));
        let kind = &program.kinds[0];
        let mut keys = Keys::default();
        keys.follow(kind);
        assert_eq!((keys.name.as_deref(), keys.tracks.len()), (Some("a"), 1));
        keys.at = 0.5;
        keys.set(kind, "red", 200.0);
        assert_eq!(keys.track("red").unwrap().text(), "\"a\" red 10 at 0, 200 at 0.5");
        keys.change_key(|k| (k.at, k.how) = (0.75, Glide::Bounce));
        keys.at = 0.75;
        keys.set(kind, "red", 100.0);
        assert_eq!(keys.track("red").unwrap().text(), "\"a\" red 10 at 0, 100 at 0.75 bounce");
        keys.remove_key();
        assert_eq!(keys.track("red").unwrap().keys.len(), 1);
        // Nothing is lost while it is not in the script yet.
        keys.follow(kind);
        assert_eq!(keys.tracks.len(), 2);
    }
}
