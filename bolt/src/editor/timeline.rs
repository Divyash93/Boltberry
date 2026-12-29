//! Clips: the list of them, and the timeline at the bottom of the Draw page.

use super::draw_page::frames_text;
use super::panel::{Flow, ROW};
use super::*;
use boltberry_script::Clip;

type Done = Result<(), String>;

/// How high the timeline is.
pub const HIGH: f32 = 84.0;
/// How wide one frame in it is.
const UNIT: f32 = 34.0;
/// The part of a block that makes it longer.
const EDGE: f32 = 7.0;
const FASTEST: f32 = 60.0;
/// Names for new clips, because most games need these.
const NAMES: [&str; 6] = ["idle", "run", "jump", "fall", "hit", "attack"];

/// A picture, and for how many frames it stays.
type Hold = (u32, usize);

fn holds(frames: &[u32]) -> Vec<Hold> {
    let mut all: Vec<Hold> = Vec::new();
    for frame in frames {
        match all.last_mut() {
            Some(last) if last.0 == *frame => last.1 += 1,
            _ => all.push((*frame, 1)),
        }
    }
    all
}

fn flat(holds: &[Hold]) -> Vec<u32> {
    holds.iter().flat_map(|h| std::iter::repeat_n(h.0, h.1)).collect()
}

fn name_of(setting: &str) -> Option<String> {
    Clip::from_text(setting).map(|c| c.name)
}

/// Changes the name in every `animate "run"` between these lines. Comments stay as they are.
fn rename_animate(text: &str, [first, last]: [usize; 2], old: &str, new: &str) -> String {
    let quoted = format!("\"{old}\"");
    let line = |(i, line): (usize, &str)| {
        let code = line.trim_start_matches('\u{feff}').trim_start();
        let rest = code.strip_prefix("animate").map(str::trim_start);
        if (first..=last).contains(&i) && rest.is_some_and(|r| r.starts_with(&quoted)) {
            line.replacen(&quoted, &format!("\"{new}\""), 1)
        } else {
            line.into()
        }
    };
    text.split_inclusive('\n').enumerate().map(line).collect()
}

impl Draft {
    /// A berry and all pieces that it uses, also through others.
    pub(super) fn family(&self, name: &str) -> Vec<String> {
        let mut all = vec![name.to_string()];
        let mut i = 0;
        while i < all.len() {
            if let Some((_, part)) = self.find(Some(&all[i])) {
                for used in part.uses() {
                    if !all.iter().any(|a| a == used) {
                        all.push(used.into());
                    }
                }
            }
            i += 1;
        }
        all
    }

    /// Where a clip is written: in the berry itself or in one of its pieces. And how.
    fn clip_line(&self, berry: &str, clip: &str) -> Option<(String, String)> {
        self.family(berry).into_iter().find_map(|name| {
            let (_, part) = self.find(Some(&name))?;
            let line = part.settings.iter().find(|s| s.0 == "clip" && name_of(&s.1).as_deref() == Some(clip))?.1.clone();
            Some((name, line))
        })
    }

    /// Writes a clip into the script. `old` is its name until now. None makes a new one.
    pub fn write_clip(&mut self, berry: &str, old: Option<&str>, clip: &Clip) -> Done {
        Clip::check_name(&clip.name)?;
        if old != Some(&clip.name) && self.clip_line(berry, &clip.name).is_some() {
            return Err(format!("There is already a clip called \"{}\"", clip.name));
        }
        let Some(old) = old else {
            let (path, part) = self.part(Some(berry))?;
            return self.with(&path, |text| part.add_setting(text, "clip", &clip.text()));
        };
        let (owner, line) = self.clip_line(berry, old).ok_or("This clip is gone")?;
        let (path, part) = self.part(Some(&owner))?;
        self.with(&path, |text| part.change_setting(text, "clip", &line, &clip.text()))?;
        if old == clip.name {
            return Ok(());
        }
        self.rename_animates(&owner, old, &clip.name)?;
        for (owner, line, track) in self.tracks_of(berry, old) {
            // What moves together with it keeps doing that.
            let (path, part) = self.part(Some(&owner))?;
            self.with(&path, |text| part.change_setting(text, "track", &line, &boltberry_script::tracks::Track { name: clip.name.clone(), ..track }.text()))?;
        }
        Ok(())
    }

    /// How a clip is in the script.
    pub(super) fn clip_of(&self, berry: &str, name: &str) -> Option<Clip> {
        Clip::from_text(&self.clip_line(berry, name)?.1)
    }

    /// Everybody who has an animation of this berry or piece plays it by its new name.
    pub(super) fn rename_animates(&mut self, owner: &str, old: &str, new: &str) -> Done {
        let named = |(_, text): (&PathBuf, &String)| parts(text).unwrap_or_default().into_iter().filter(|p| !p.level && !p.effect).filter_map(|p| p.name).collect::<Vec<_>>();
        let all: Vec<String> = self.texts.iter().flat_map(named).collect();
        for user in all.into_iter().filter(|n| self.family(n).contains(&owner.to_string())).collect::<Vec<_>>() {
            for name in self.family(&user) {
                let (path, part) = self.part(Some(&name))?;
                self.with(&path, |text| rename_animate(text, part.lines, old, new))?;
            }
        }
        Ok(())
    }

    pub fn remove_clip(&mut self, berry: &str, clip: &str) -> Done {
        let (owner, line) = self.clip_line(berry, clip).ok_or("This clip is gone")?;
        let (path, part) = self.part(Some(&owner))?;
        self.with(&path, |text| part.drop_settings(text, "clip", |s| s == line))
    }

    /// The picture of a berry has another number of frames now. Others that use the same picture
    /// in the same way follow. `places` says which number each old frame has now, for the clips.
    pub fn new_frames(&mut self, berry: &str, file: &str, old: [u32; 2], new: [u32; 2], places: &[Option<u32>]) -> Done {
        let quoted = format!("\"{file}\"");
        let count = |s: Option<&str>| s.map_or([1, 1], |s| {
            let mut n = s.split_whitespace().map(|n| n.parse().unwrap_or(1));
            [n.next().unwrap_or(1), n.next().unwrap_or(1)]
        });
        let same = |p: &Part| p.setting("picture") == Some(&quoted) && count(p.setting("frames")) == old;
        let mut users = vec![berry.to_string()];
        for text in self.texts.values() {
            let found = parts(text).unwrap_or_default().into_iter().filter(|p| !p.level && !p.effect && same(p)).filter_map(|p| p.name);
            users.extend(found.filter(|n| n != berry));
        }
        let mut clips: Vec<String> = Vec::new();
        for user in &users {
            let family = self.family(user);
            let has = |n: &String| self.find(Some(n)).is_some_and(|(_, p)| p.setting("clip").is_some());
            let plain = new == [1, 1] && !family.iter().any(has);
            self.put(Some(user), "frames", (!plain).then(|| frames_text(new)).as_deref())?;
            clips.extend(family.into_iter().filter(|n| !clips.contains(n)).collect::<Vec<_>>());
        }
        let last = new[0] * new[1] - 1;
        for name in clips {
            let (_, part) = self.part(Some(&name))?;
            for (_, line) in part.settings.iter().filter(|s| s.0 == "clip") {
                let Some(clip) = Clip::from_text(line) else { continue };
                let mut frames: Vec<u32> = clip.frames.iter().filter_map(|f| places.get(*f as usize).copied().unwrap_or(Some(*f))).map(|f| f.min(last)).collect();
                if frames.is_empty() {
                    // A clip needs at least one.
                    frames.push(clip.frames[0].min(last));
                }
                if frames != clip.frames {
                    let new = Clip { frames, ..clip }.text();
                    let (path, part) = self.part(Some(&name))?;
                    self.with(&path, |text| part.change_setting(text, "clip", line, &new))?;
                }
            }
        }
        Ok(())
    }
}

pub fn how_many(frames: usize) -> String {
    if frames == 1 { "1 frame".into() } else { format!("{frames} frames") }
}

/// What the mouse holds in the timeline.
#[derive(Clone, Copy)]
enum Grab {
    /// The right edge of a block.
    Edge(usize),
    /// A whole block, and where it was taken.
    Block(usize, f32),
}

pub struct Timeline {
    /// The clip that is open.
    pub name: Option<String>,
    /// How it is in the script, and how it is here while something is dragged.
    script: Option<Clip>,
    holds: Vec<Hold>,
    speed: f32,
    chosen: Option<usize>,
    grab: Option<Grab>,
    /// Changed here and not in the script yet.
    changed: bool,
    playing: bool,
    once: bool,
    /// The place that is shown now, in frames from the start.
    at: f32,
    /// How far it is moved to the side.
    from: f32,
    /// The last click was here and not in the picture. So Del means a block.
    pub active: bool,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            name: None,
            script: None,
            holds: Vec::new(),
            speed: 10.0,
            chosen: None,
            grab: None,
            changed: false,
            playing: true,
            once: false,
            at: 0.0,
            from: 0.0,
            active: false,
        }
    }
}

impl Timeline {
    pub fn is_held(&self) -> bool {
        self.grab.is_some() || self.changed
    }

    pub fn play(&mut self) {
        self.playing = !self.playing;
        if self.playing && self.once {
            self.at = 0.0;
        }
    }

    fn count(&self) -> usize {
        self.holds.iter().map(|h| h.1).sum()
    }

    /// Takes over what the script says, but never while something is dragged.
    pub fn follow(&mut self, clips: &[Clip]) {
        if self.is_held() {
            return;
        }
        let now = clips.iter().find(|c| Some(&c.name) == self.name.as_ref()).or(clips.first());
        if now != self.script.as_ref() {
            let same = now.map(|c| &c.name) == self.name.as_ref();
            self.name = now.map(|c| c.name.clone());
            self.holds = now.map_or(Vec::new(), |c| holds(&c.frames));
            self.speed = now.map_or(10.0, |c| c.speed);
            self.script = now.cloned();
            self.chosen = self.chosen.filter(|c| same && *c < self.holds.len());
            if !same {
                (self.at, self.from) = (0.0, 0.0);
            }
        }
    }

    /// Lets time pass.
    pub fn tick(&mut self, dt: f32) {
        let count = self.count() as f32;
        if self.playing && self.grab.is_none() {
            self.at += self.speed * dt;
        }
        if self.at >= count {
            if self.once {
                self.at = (count - 0.01).max(0.0);
                self.playing = false;
            } else {
                self.at %= count.max(1.0);
            }
        }
    }

    /// The frame that the preview shows.
    pub fn frame(&self) -> Option<u32> {
        let mut left = self.at as usize;
        self.holds.iter().find(|h| {
            let here = left < h.1;
            left = left.saturating_sub(h.1);
            here
        }).or(self.holds.last()).map(|h| h.0)
    }

    /// The frame that is shown before this one.
    pub fn before(&self, frame: u32) -> Option<u32> {
        let i = self.chosen.filter(|c| self.holds.get(*c).is_some_and(|h| h.0 == frame));
        let i = i.or(self.holds.iter().position(|h| h.0 == frame))?;
        let count = self.holds.len();
        (count > 1).then(|| self.holds[(i + count - 1) % count].0)
    }

    /// One more frame behind the chosen one, or at the end.
    pub fn add(&mut self, frame: u32) {
        let to = self.chosen.map_or(self.holds.len(), |c| c + 1).min(self.holds.len());
        self.holds.insert(to, (frame, 1));
        // The one behind the same frame only makes it longer.
        self.chosen = Some(if to > 0 && self.holds[to - 1].0 == frame { to - 1 } else { to });
        self.changed = true;
    }

    /// The open clip with one more frame, behind the chosen one or at the end.
    pub fn with(&self, frame: u32) -> Option<Clip> {
        let mut holds = self.holds.clone();
        let to = self.chosen.map_or(holds.len(), |c| c + 1).min(holds.len());
        holds.insert(to, (frame, 1));
        Some(Clip { name: self.name.clone()?, frames: flat(&holds), speed: self.speed })
    }

    /// The clip of [`Self::with`] is in the script now.
    pub fn joined(&mut self) {
        self.changed = false;
        // The next one comes behind this one.
        self.chosen = self.chosen.map(|c| c + 1);
        self.holds.push((0, 1));
        self.script = None;
    }

    /// Takes the chosen block out. False if it is the only one.
    fn remove(&mut self) -> bool {
        let Some(i) = self.chosen.filter(|i| *i < self.holds.len()) else { return true };
        if self.holds.len() < 2 {
            return false;
        }
        self.holds.remove(i);
        self.chosen = Some(i.min(self.holds.len() - 1));
        self.changed = true;
        true
    }

    /// Where every block begins, in frames.
    fn starts(&self) -> Vec<usize> {
        self.holds.iter().scan(0, |at, h| Some(std::mem::replace(at, *at + h.1))).collect()
    }

    /// The mouse drags something. `at` is its place, counted in frames.
    fn drag(&mut self, at: f32) {
        match self.grab {
            Some(Grab::Edge(i)) if i < self.holds.len() => {
                let long = (at - self.starts()[i] as f32).round().clamp(1.0, 999.0) as usize;
                self.changed |= long != self.holds[i].1;
                self.holds[i].1 = long;
            }
            Some(Grab::Block(i, from)) if i < self.holds.len() && (at - from).abs() > 0.2 => {
                // Over the middle of a neighbour it changes places with it.
                let starts = self.starts();
                let middle = |n: usize| starts[n] as f32 + self.holds[n].1 as f32 * 0.5;
                let to = if i > 0 && at < middle(i - 1) {
                    i - 1
                } else if i + 1 < self.holds.len() && at > middle(i + 1) {
                    i + 1
                } else {
                    return;
                };
                self.holds.swap(i, to);
                self.chosen = Some(to);
                self.grab = Some(Grab::Block(to, from));
                self.changed = true;
            }
            _ => {}
        }
    }
}

impl Editor {
    /// Writes the open clip into the script, after the mouse let go of it.
    fn send_clip(&mut self) {
        let t = &mut self.draw.time;
        if !t.changed || self.ui.down {
            return;
        }
        t.changed = false;
        let Some(name) = t.name.clone() else { return };
        // Neighbours with the same picture are one block from now on.
        let clip = Clip { name: name.clone(), frames: flat(&t.holds), speed: t.speed };
        t.script = None;
        let berry = self.draw.berry.clone();
        self.change("clip", format!("clip {}", clip.text()), move |d| d.write_clip(&berry, Some(&name), &clip));
    }

    pub fn remove_block(&mut self) {
        if !self.draw.time.remove() {
            self.message = "A clip needs at least one frame. Delete the whole clip on the right side".into();
        }
    }

    /// The timeline at the bottom.
    pub(super) fn timeline(&mut self, r: Rect) {
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(r.at.x, r.at.y, r.size.x, 1.0), LINE);
        if self.ui.press.is_some() {
            self.draw.time.active = r.has(self.ui.mouse);
        }
        if self.draw.time.name.is_none() {
            let y = r.at.y + 26.0;
            let one = self.draw.canvas.sheet.count() == 1;
            let words = if one {
                "To animate a picture, make a clip, copy the frame, and change the copy a little"
            } else {
                "A clip is an animation out of these frames, like \"run\". The script plays it with: animate \"run\""
            };
            self.ui.text(words, r.middle().x, y, SMALL, DIM, Align::Center);
            if self.ui.sign_button(Rect::new(r.middle().x - 45.0, y + 14.0, 90.0, ROW), Some(Sign::Plus), "New clip", Style::Plain) {
                self.new_clip();
            }
            return;
        }
        self.timeline_tools(Rect::new(r.at.x + 8.0, r.at.y + 6.0, r.size.x - 16.0, ROW));

        // The blocks.
        let field = Rect::new(r.at.x + 8.0, r.at.y + 31.0, r.size.x - 16.0, 46.0);
        self.ui.round(field, DEEP, ROUND);
        let inner = field.shrink(3.0);
        let t = &mut self.draw.time;
        let most = (t.count() as f32 * UNIT - inner.size.x + 20.0).max(0.0);
        if self.ui.over(field) {
            t.from -= self.ui.wheel * 60.0;
        }
        t.from = t.from.clamp(0.0, most);
        let left = inner.at.x - t.from;
        let mouse = (self.ui.mouse.x - left) / UNIT;
        self.ui.only_in(inner);
        let total = self.draw.canvas.sheet.count() as u32;
        let all: Vec<(usize, Hold)> = self.draw.time.starts().into_iter().zip(self.draw.time.holds.clone()).collect();
        for (i, (start, (frame, long))) in all.into_iter().enumerate() {
            let place = Rect::new(left + start as f32 * UNIT, inner.at.y, long as f32 * UNIT - 2.0, inner.size.y);
            let mine = self.draw.time.chosen == Some(i);
            let over = self.ui.over(place);
            let edge = Rect::new(place.end().x - EDGE, place.at.y, EDGE + 2.0, place.size.y);
            let on_edge = self.ui.over(edge) || matches!(self.draw.time.grab, Some(Grab::Edge(e)) if e == i);
            self.ui.framed(place, if mine { LEMON_DEEP } else { BUTTON }, if mine { LEMON } else if over { LIT } else { LINE });
            let picture = Rect::new(place.at.x + 3.0, place.at.y + 2.0, UNIT - 9.0, 25.0);
            if frame < total {
                let icon = self.draw.icon(frame as usize);
                self.ui.icon(picture, icon, [255; 4]);
            } else {
                self.ui.text("?", picture.middle().x, picture.middle().y, 12.0, DIM, Align::Center);
            }
            let words = if long > 1 { format!("{frame}  x{long}") } else { frame.to_string() };
            self.ui.text(&words, place.at.x + 5.0, place.end().y - 7.0, TINY, if mine { LEMON } else { DIM }, Align::Left);
            self.ui.rect(Rect::new(place.end().x - 3.5, place.at.y + 10.0, 1.0, place.size.y - 20.0), if on_edge { LEMON } else { FAINT });
            if on_edge {
                self.hint = "Drag this edge: the frame stays longer or shorter".into();
            } else if over {
                self.hint = "Drag to another place. The right edge makes it longer. Del takes it out".into();
            }
            if self.ui.pressed(edge) || self.ui.pressed(place) {
                let t = &mut self.draw.time;
                t.grab = Some(if on_edge { Grab::Edge(i) } else { Grab::Block(i, mouse) });
                (t.chosen, t.at) = (Some(i), start as f32);
                self.ui.press = None;
                self.ui.leave_field();
                if frame < total {
                    self.choose_frame(frame as usize);
                }
            }
        }
        if self.draw.time.holds.len() == 1 {
            let x = left + self.draw.time.count() as f32 * UNIT + 14.0;
            let words = "One frame does not move. Copy it, then change the copy a little:";
            self.ui.text(words, x, inner.middle().y, SMALL, TEXT, Align::Left);
            let button = Rect::new(x + self.ui.width(words, SMALL) + 12.0, inner.middle().y - ROW * 0.5, 92.0, ROW);
            if self.ui.sign_button(button, Some(Sign::Copy), "Copy frame", Style::Main) {
                self.later(|e, g| e.copy_frame(g));
            }
        }
        let t = &mut self.draw.time;
        if self.ui.pressed(inner) {
            t.chosen = None;
        }
        t.drag(mouse);
        if !self.ui.down {
            t.grab = None;
        }
        // Where the preview is.
        let x = left + t.at * UNIT;
        self.ui.on_top = true;
        self.ui.rect(Rect::new(x, inner.at.y, 1.5, inner.size.y), LEMON);
        self.ui.on_top = false;
        self.ui.free();
        self.send_clip();
    }

    fn timeline_tools(&mut self, r: Rect) {
        let mut x = r.at.x;
        let mut next = |w: f32| {
            let place = Rect::new(x, r.at.y, w, r.size.y);
            x += w + 4.0;
            place
        };
        let playing = self.draw.time.playing;
        let place = next(24.0);
        if self.ui.over(place) {
            self.hint = "Play or stop the preview (Space)".into();
        }
        if self.ui.sign_button(place, Some(if playing { Sign::Stop } else { Sign::Play }), "", Style::Plain) {
            self.draw.time.play();
        }
        for (word, once, help) in [
            ("Loop", false, "The preview goes on and on. In the script: animate \"name\""),
            ("Once", true, "The preview plays it one time. In the script: animate \"name\" once"),
        ] {
            let place = next(38.0);
            if self.ui.over(place) {
                self.hint = help.replace("name", self.draw.time.name.as_deref().unwrap_or_default());
            }
            let on = self.draw.time.once == once;
            if self.ui.button(place, word, if on { Style::On } else { Style::Ghost }) {
                let t = &mut self.draw.time;
                (t.once, t.at, t.playing) = (once, 0.0, true);
            }
        }
        let name = self.draw.time.name.clone().unwrap_or_default();
        let place = next(90.0);
        let name = self.ui.fit(&name, SMALL, 84.0);
        self.ui.strong(&name, place.at.x + 6.0, place.middle().y, SMALL, TEXT, Align::Left);

        // From the right: throwing away, how long it is, and how fast.
        let bin = Rect::new(r.end().x - 24.0, r.at.y, 24.0, r.size.y);
        if self.ui.over(bin) {
            self.hint = "Takes the chosen frame out of the clip (Del). It stays in the picture".into();
        }
        if self.ui.sign_button(bin, Some(Sign::Trash), "", Style::Ghost) {
            self.remove_block();
        }
        let (count, speed) = (self.draw.time.count(), self.draw.time.speed);
        let words = format!("{} s", number_text(count as f32 / speed.max(0.01)));
        self.ui.text(&words, bin.at.x - 8.0, r.middle().y, SMALL, DIM, Align::Right);
        let field = Rect::new(bin.at.x - 114.0, r.at.y, 58.0, r.size.y);
        let bar = Rect::new(field.at.x - 98.0, r.at.y, 90.0, r.size.y);
        self.ui.text("Speed", bar.at.x - 8.0, r.middle().y, SMALL, DIM, Align::Right);
        if self.ui.over(Rect::new(bar.at.x, r.at.y, field.end().x - bar.at.x, r.size.y)) {
            self.hint = "Frames each second".into();
        }
        let mut new = self.ui.number("clip speed", field, speed, 1.0, false);
        let part = ((speed - 1.0) / (FASTEST - 1.0) * 255.0).clamp(0.0, 255.0) as u8;
        if let Some(to) = self.ui.slider("clip speed bar", bar, part) {
            new = Some((1.0 + to as f32 / 255.0 * (FASTEST - 1.0)).round());
        }
        if let Some(new) = new.map(|n| n.clamp(0.1, 1000.0)).filter(|n| *n != speed) {
            self.draw.time.speed = new;
            self.draw.time.changed = true;
        }
    }

    /// The first new clip has all frames, every other one only the frame that is drawn on.
    fn new_clip(&mut self) {
        let clips = self.draw.clips.clone();
        let free = |n: &String| clips.iter().all(|c| c.name != *n);
        let more = (1..).map(|n| format!("clip{n}"));
        let name = NAMES.iter().map(|n| n.to_string()).chain(more).find(free).unwrap();
        let count = self.draw.canvas.sheet.count() as u32;
        let frames = if clips.is_empty() { (0..count.min(64)).collect() } else { vec![self.draw.canvas.frame as u32] };
        let clip = Clip { name: name.clone(), frames, speed: 10.0 };
        let (berry, frames) = (self.draw.berry.clone(), self.draw.canvas.sheet.frames);
        self.later(move |e, g| {
            let message = format!("In the script, this plays it: animate \"{name}\"");
            let done = e.apply(g, "", &message, true, |d| {
                if frames == [1, 1] {
                    // Even with one frame the script has to say how many there are.
                    d.put(Some(&berry), "frames", Some("1 1"))?;
                }
                d.write_clip(&berry, None, &clip)
            });
            if done {
                e.draw.time = Timeline { name: Some(name), ..Timeline::default() };
            }
        });
    }

    /// Shows this animation, on the page that is open.
    pub(super) fn show_animation(&mut self, name: String) {
        if let (Page::Bones, Some(p)) = (self.page, &mut self.rig) {
            p.choose_animation(name);
        } else if self.draw.clips.iter().any(|c| c.name == name) {
            self.draw.time = Timeline { name: Some(name), ..Timeline::default() };
        }
    }

    /// The list of clips on the right side.
    pub(super) fn clips_part(&mut self, f: &mut Flow) {
        f.title(&mut self.ui, Sign::Video, "Clips");
        let clips = self.draw.clips.clone();
        for clip in &clips {
            let on = self.draw.time.name.as_ref() == Some(&clip.name);
            if self.ui.row(f.row(ROW), None, &format!("{}   {}", clip.name, how_many(clip.frames.len())), on) && !on {
                self.draw.time = Timeline { name: Some(clip.name.clone()), once: self.draw.time.once, ..Timeline::default() };
            }
        }
        if let Some(name) = self.draw.time.name.clone().filter(|n| clips.iter().any(|c| c.name == *n)) {
            let r = f.named(&mut self.ui, "Name");
            if let Some(typed) = self.ui.field("clip name", r, &name, false)
                && typed.done
                && typed.text.trim() != name
                && let Some(clip) = clips.iter().find(|c| c.name == name)
            {
                let (berry, clip) = (self.draw.berry.clone(), Clip { name: typed.text.trim().into(), ..clip.clone() });
                self.later(move |e, g| {
                    let message = format!("The clip is called {} now, also in every animate", clip.name);
                    if e.apply(g, "", &message, true, |d| d.write_clip(&berry, Some(&name), &clip)) {
                        e.draw.time.name = Some(clip.name);
                    }
                });
            }
        }
        let r = f.row(ROW);
        if self.ui.sign_button(r.column(0, 2), Some(Sign::Plus), "New clip", Style::Plain) {
            self.new_clip();
        }
        if let Some(name) = self.draw.time.name.clone()
            && self.ui.sign_button(r.column(1, 2), Some(Sign::Trash), "Delete clip", Style::Plain)
        {
            let berry = self.draw.berry.clone();
            self.change("", format!("The clip {name} is gone. Ctrl+Z brings it back"), move |d| d.remove_clip(&berry, &name));
        }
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

    fn clip(name: &str, frames: &[u32], speed: f32) -> Clip {
        Clip { name: name.into(), frames: frames.into(), speed }
    }

    const TEXT: &str = "piece Walker
  clip \"run\" 0 to 3 speed 12 # legs

berry Hero
  use Walker
  picture \"a.png\"
  frames 6
  clip \"jump\" 4 4 5 speed 10
  every frame
    animate \"run\" # \"run\" is fast
    if key space
      animate \"jump\" once

berry Shadow
  use Walker
  picture \"a.png\"
  frames 6
  every frame
    animate \"run\"
";

    #[test]
    fn clips_are_written_into_the_script_and_read_again() {
        for end in ["\n", "\r\n"] {
            let mut d = draft(&TEXT.replace('\n', end));
            let new = clip("land", &[5, 4, 3], 8.0);
            d.write_clip("Hero", None, &new).unwrap();
            let line = format!("speed 10{end}  clip \"land\" 5 to 3 speed 8{end}");
            assert!(text(&d).contains(&line), "{}", text(&d));
            assert!(Program::new(&[&text(&d)]).unwrap().kinds.iter().find(|k| k.name == "Hero").unwrap().clips.contains(&new));
            assert!(d.write_clip("Hero", None, &clip("run", &[1], 1.0)).unwrap_err().contains("already"));
            assert!(d.write_clip("Hero", None, &clip(" ", &[1], 1.0)).is_err());
            // One that comes from a piece is changed there.
            d.write_clip("Hero", Some("run"), &clip("run", &[0, 1, 1], 6.0)).unwrap();
            assert!(text(&d).contains("  clip \"run\" 0 1 1 speed 6  # legs"));
            d.remove_clip("Hero", "land").unwrap();
            assert!(!text(&d).contains("land"));
        }
    }

    #[test]
    fn a_new_name_is_used_everywhere() {
        let mut d = draft(TEXT);
        d.write_clip("Hero", Some("run"), &clip("walk", &[0, 1, 2, 3], 12.0)).unwrap();
        let wanted = TEXT.replace("\"run\"", "\"walk\"").replace("# \"walk\" is fast", "# \"run\" is fast").replace(" # legs", "  # legs");
        assert_eq!(text(&d), wanted);
    }

    #[test]
    fn a_new_frame_gets_into_the_open_clip() {
        let mut t = Timeline::default();
        assert!(t.with(1).is_none(), "no clip is open");
        t.follow(&[clip("idle", &[0], 10.0)]);
        let two = t.with(1).unwrap();
        assert_eq!(two, clip("idle", &[0, 1], 10.0));
        t.joined();
        t.follow(&[two]);
        assert_eq!((t.count(), t.is_held()), (2, false));
        // Behind the chosen one, and the next one behind that.
        t.chosen = Some(0);
        let three = t.with(2).unwrap();
        assert_eq!(three.frames, [0, 2, 1]);
        t.joined();
        t.follow(&[three]);
        assert_eq!(t.with(3).unwrap().frames, [0, 2, 3, 1]);
    }

    #[test]
    fn clips_follow_when_a_frame_is_taken_out() {
        let mut d = draft(TEXT);
        let places = [Some(0), None, Some(1), Some(2), Some(3), Some(4)];
        d.new_frames("Hero", "a.png", [6, 1], [5, 1], &places).unwrap();
        let wanted = TEXT.replace("frames 6", "frames 5").replace("0 to 3 speed 12", "0 to 2 speed 12").replace("4 4 5", "3 3 4").replace(" # legs", "  # legs");
        assert_eq!(text(&d), wanted, "the other berry with this picture follows too");
        // A clip never becomes empty.
        let mut d = draft("berry A\n  picture \"a.png\"\n  frames 2\n  clip \"x\" 1 speed 5\n");
        d.new_frames("A", "a.png", [2, 1], [1, 1], &[Some(0), None]).unwrap();
        assert!(text(&d).contains("frames 1\n  clip \"x\" 0 speed 5"));
    }

    fn timeline(frames: &[u32]) -> Timeline {
        let mut t = Timeline::default();
        t.follow(&[clip("a", frames, 10.0)]);
        t
    }

    #[test]
    fn blocks_are_dragged_longer_shorter_and_to_other_places() {
        let mut t = timeline(&[3, 4, 4, 5]);
        assert_eq!(t.holds, [(3, 1), (4, 2), (5, 1)]);
        assert_eq!(flat(&t.holds), [3, 4, 4, 5]);
        t.grab = Some(Grab::Edge(1));
        t.drag(5.2);
        assert_eq!(flat(&t.holds), [3, 4, 4, 4, 4, 5]);
        t.drag(-9.0);
        assert_eq!(flat(&t.holds), [3, 4, 5], "never shorter than one frame");
        t.grab = Some(Grab::Block(0, 0.5));
        t.drag(0.6);
        assert_eq!(flat(&t.holds), [3, 4, 5]);
        t.drag(1.8);
        t.drag(2.8);
        assert_eq!((flat(&t.holds), t.chosen), (vec![4, 5, 3], Some(2)));
        t.grab = None;
        t.add(3);
        assert_eq!(holds(&flat(&t.holds)), [(4, 1), (5, 1), (3, 2)]);
        t.follow(&[clip("a", &[1], 10.0)]);
        assert_eq!(t.count(), 4, "it does not change before it was written");
    }

    #[test]
    fn the_preview_plays_like_the_game() {
        let mut t = timeline(&[3, 4, 4]);
        let mut seen = vec![t.frame().unwrap()];
        for _ in 0..4 {
            t.tick(0.1001);
            seen.push(t.frame().unwrap());
        }
        assert_eq!(seen, [3, 4, 4, 3, 4]);
        t.once = true;
        t.tick(1.0);
        assert_eq!((t.frame(), t.playing), (Some(4), false));
        assert_eq!((t.before(3), t.before(4), t.before(9)), (Some(4), Some(3), None));
        assert_eq!(timeline(&[]).frame(), None);
    }
}
