//! The left side: levels, every kind of berry in groups, and pieces.

use super::panel::{Flow, ROW};
use super::*;
use boltberry_script::KindInfo;

/// How high one line is.
const HIGH: f32 = 22.0;

/// Where a berry stands in the list. Nobody has to sort them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Group {
    Back,
    World,
    Screen,
}

const GROUPS: [(Group, &str); 3] = [(Group::Back, "Background"), (Group::World, "World"), (Group::Screen, "On the screen")];

fn group_of(kind: &KindInfo) -> Group {
    match kind {
        _ if kind.fixed && kind.layer >= 0.0 => Group::Screen,
        _ if kind.fixed || kind.parallax != [1.0; 2] || kind.endless != [0.0; 2] => Group::Back,
        _ => Group::World,
    }
}

/// Has a name everything that was searched for?
pub(super) fn fits(name: &str, wanted: &str) -> bool {
    let name = name.to_lowercase();
    wanted.to_lowercase().split_whitespace().all(|w| name.contains(w))
}

/// What the list says about the berries in the scene. It is only worked out again when they, what is
/// folded, or what is looked for changed. All but `rows` have one entry for each berry.
#[derive(Default)]
pub struct Limbs {
    made_for: Option<(u32, String)>,
    /// The berries that have a line, from top to bottom.
    pub rows: Vec<usize>,
    /// How many parents are over it.
    deep: Vec<usize>,
    parents: Vec<bool>,
    /// Which one of its kind it is, or 0 if there is only one.
    numbers: Vec<usize>,
    /// How many there are of each kind.
    counts: Vec<usize>,
}

impl Limbs {
    /// `all` has the kind and the parent of each berry, and `fits` says which kinds are looked for.
    fn new(all: impl Iterator<Item = (usize, Option<usize>)>, fits: &[bool], folded: &HashSet<usize>) -> Self {
        let mut new = Self { counts: vec![0; fits.len()], ..Default::default() };
        let (mut kinds, mut shows) = (Vec::new(), Vec::new());
        // Parents always come before their children.
        for (i, (kind, parent)) in all.enumerate() {
            let (deep, show) = parent.map_or((0, true), |p| (new.deep[p] + 1, shows[p] && !folded.contains(&p)));
            if let Some(p) = parent {
                new.parents[p] = true;
            }
            new.counts[kind] += 1;
            new.numbers.push(new.counts[kind]);
            new.deep.push(deep);
            new.parents.push(false);
            kinds.push(kind);
            shows.push(show);
            if show && fits[kind] {
                new.rows.push(i);
            }
        }
        for (number, kind) in new.numbers.iter_mut().zip(kinds) {
            if new.counts[kind] == 1 {
                *number = 0;
            }
        }
        new
    }
}

/// Which lines of a long list can be seen, if the first one begins at `top`.
fn seen(top: f32, count: usize, list: Rect) -> std::ops::Range<usize> {
    let line = |y: f32| ((y - top) / HIGH).max(0.0);
    let end = (line(list.end().y).ceil() as usize).min(count);
    (line(list.at.y) as usize).min(end)..end
}

impl Editor {
    /// The first line of a group. A click folds it.
    fn list_head(&mut self, r: Rect, name: &str, count: usize, plus: Option<(Sign, &str)>) -> (bool, bool) {
        self.list_head_if(r, name, count, plus, true)
    }

    /// `usual` says if it is open as long as nobody clicked it.
    fn list_head_if(&mut self, r: Rect, name: &str, count: usize, plus: Option<(Sign, &str)>, usual: bool) -> (bool, bool) {
        let key = format!("list {name}");
        let open = self.desk.folds.get(&key).copied().unwrap_or(usual) || !self.find.is_empty();
        let over = self.ui.over(r);
        let y = r.middle().y;
        self.ui.sign(if open { Sign::Opened } else { Sign::Folded }, r.at.x + 7.0, y, true, if over { TEXT } else { FAINT });
        self.ui.strong(name, r.at.x + 16.0, y, SMALL, if over { TEXT } else { DIM }, Align::Left);
        let mut added = false;
        if let Some((sign, help)) = plus {
            let button = Rect::new(r.end().x - 20.0, r.at.y + 1.0, 20.0, r.size.y - 2.0);
            if self.ui.over(button) {
                self.hint = help.into();
            }
            added = self.ui.sign_button(button, Some(sign), "", Style::Ghost);
        } else if !open {
            self.ui.text(&count.to_string(), r.end().x - 7.0, y, SMALL, FAINT, Align::Right);
        }
        if self.ui.take_pressed(r) {
            self.desk.folds.insert(key, !open);
            self.desk.save();
        }
        (open, added)
    }

    /// The list, and the menu of its right button.
    pub(super) fn list_part(&mut self, engine: &mut Engine) {
        self.berry_list();
        if let Some(about) = self.list_over.take().filter(|_| self.broken.is_none()) {
            self.right_click(engine, |_| Some(about));
        }
    }

    fn berry_list(&mut self) {
        self.list_over = None;
        let out = self.is_out(docks::Part::List);
        let r = match self.window_of(docks::Part::List).filter(|_| out) {
            Some(window) => Rect::new(window.at.x, window.at.y, window.size.x, window.size.y - BAR),
            None if self.side() == 0.0 => return,
            None => Rect::new(0.0, TOP, self.side(), self.ui.size.y - TOP - BAR),
        };
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(r.end().x - 1.0, r.at.y, 1.0, r.size.y), LINE);
        let r = self.side_head(docks::Part::List, r);
        let (wide, start) = (r.size.x, r.at.y);
        let line = |y: f32, high: f32| Rect::new(r.at.x + 7.0, y, wide - 15.0, high);
        if self.ui.row(line(start + 7.0, HIGH - 1.0), Some(Sign::Settings), "Project settings", self.about.is_none() && !self.painter.on) {
            self.later(|e, _| e.show_game());
        }
        // What is looked for.
        let field = line(start + 32.0, ROW);
        let find = self.find.clone();
        if let Some(typed) = self.ui.field("find berry", field, &find, false) {
            self.find = if typed.done && !typed.enter && typed.text == find { find.clone() } else { typed.text };
        } else if find.is_empty() && self.ui.focus.as_deref() != Some("find berry") {
            self.ui.sign(Sign::Search, field.at.x + 10.0, field.middle().y, true, FAINT);
            self.ui.text("Find", field.at.x + 18.0, field.middle().y, SMALL, FAINT, Align::Left);
        }
        if !self.find.is_empty() {
            let away = Rect::new(field.end().x - 17.0, field.at.y + 2.0, 15.0, field.size.y - 4.0);
            if self.ui.sign_button(away, Some(Sign::Cross), "", Style::Ghost) {
                self.ui.leave_field();
                self.find.clear();
            }
        }

        let list = Rect::new(r.at.x, start + 57.0, wide - 1.0, r.size.y - 57.0 - 34.0);
        let down = self.ui.scroll("berries", list, self.list_high);
        self.ui.only_in(list);
        let top = list.at.y - down;
        let mut y = top;
        let mut next = |high: f32| {
            y += high;
            line(y - high, high)
        };
        let find = self.find.clone();

        let levels: Vec<String> = self.program().levels.clone();
        let (open, new) = self.list_head(next(HIGH), "Levels", levels.len(), Some((Sign::Plus, "A new level. It has its own berries. All others go away when it begins")));
        if new {
            self.new_level();
        }
        if open && !levels.is_empty() {
            let names = [None].into_iter().chain(levels.into_iter().map(Some));
            for level in names.filter(|l| fits(l.as_deref().unwrap_or("Every level"), &find)) {
                let r = next(HIGH);
                let r = Rect::new(r.at.x, r.at.y, r.size.x, HIGH - 2.0);
                if self.ui.over(r) {
                    self.hint = match &level {
                        None => "Berries that are placed here stay in all levels, like the score".into(),
                        Some(name) => format!("Play begins in {name} when it is chosen here"),
                    };
                }
                let sign = if level.is_none() { Sign::World } else { Sign::Flag };
                if self.ui.row(r, Some(sign), level.as_deref().unwrap_or("Every level"), self.level == level) {
                    self.later(move |e, _| {
                        e.choose_level(level);
                        e.show_game();
                    });
                }
            }
        }

        let kinds = self.program().kinds.clone();
        if self.limbs.made_for.as_ref().is_none_or(|m| (m.0, &m.1) != (self.read, &find)) {
            let right: Vec<bool> = kinds.iter().map(|k| fits(&k.name, &find)).collect();
            self.limbs = Limbs::new(self.shown.iter().map(|s| (s.kind, s.parent)), &right, &self.folded);
            self.limbs.made_for = Some((self.read, find.clone()));
        }
        let groups: Vec<Vec<usize>> = GROUPS.iter().map(|g| (0..kinds.len()).filter(|i| !kinds[*i].built_in && group_of(&kinds[*i]) == g.0 && fits(&kinds[*i].name, &find)).collect()).collect();
        let one = groups.iter().filter(|g| !g.is_empty()).count() < 2;
        let mut names = Vec::new();
        let of_group: Vec<Option<String>> = kinds.iter().map(|k| self.group_name(&k.name)).collect();
        // The group under the mouse. The inner None is a place without a group.
        let mut over_group: Option<Option<String>> = None;
        for ((_, name), all) in GROUPS.iter().zip(groups) {
            if all.is_empty() {
                continue;
            }
            let r = next(HIGH);
            let folder = Some((Sign::Folder, "A new group with the chosen berries (Ctrl+G). Ctrl+click and Shift+click choose many"));
            let (open, new) = self.list_head(r, if one { "Berries" } else { name }, all.len(), folder);
            if new {
                self.group_of_chosen();
            }
            if self.ui.over(r) {
                over_group = Some(None);
            }
            if !open {
                continue;
            }
            let (mut rows, alone): (Vec<usize>, Vec<usize>) = all.into_iter().partition(|i| of_group[*i].is_some());
            // The groups by their names, and then the berries without one.
            rows.sort_by_key(|i| of_group[*i].as_ref().map(|g| g.to_lowercase()));
            let mut before = None;
            let mut shows = true;
            for i in rows.into_iter().chain(alone) {
                let group = &of_group[i];
                if group.is_some() && before != Some(group) {
                    let r = next(HIGH);
                    shows = self.group_head(Rect::new(r.at.x, r.at.y, r.size.x, HIGH - 2.0), group.as_ref().unwrap(), &kinds);
                    if self.ui.over(r) {
                        over_group = Some(group.clone());
                    }
                }
                before = Some(group);
                if group.is_some() && !shows {
                    continue;
                }
                let r = next(HIGH);
                if self.ui.over(r) {
                    over_group = Some(group.clone());
                }
                let deep = if group.is_some() { 12.0 } else { 0.0 };
                if group.is_some() {
                    self.ui.rect(Rect::new(r.at.x + 7.0, r.at.y, 1.0, HIGH), LINE);
                }
                names.push(kinds[i].name.clone());
                self.berry_row(Rect::new(r.at.x + deep, r.at.y, r.size.x - deep, HIGH - 2.0), i, &kinds[i], self.limbs.counts[i]);
            }
        }

        self.many.rows = names;
        self.carry_into(over_group);

        // What stands in the scene, with children under their parents.
        let count = self.shown.len();
        if count > 0 {
            let r = next(HIGH);
            // Many of them would only push everything else down.
            let (open, _) = self.list_head_if(r, "In the scene", count, None, count <= 12);
            let mut to: Option<Option<usize>> = self.ui.over(r).then_some(None);
            if open {
                // Only the lines that can be seen are asked and drawn, so it does not matter how many there are.
                let all = next(HIGH * self.limbs.rows.len() as f32);
                for line in seen(all.at.y, self.limbs.rows.len(), list) {
                    let i = self.limbs.rows[line];
                    let r = Rect::new(all.at.x, all.at.y + HIGH * line as f32, all.size.x, HIGH);
                    if self.ui.over(r) {
                        to = Some(Some(i));
                    }
                    self.scene_row(Rect::new(r.at.x, r.at.y, r.size.x, HIGH - 2.0), i);
                }
            }
            self.carry_limb(to);
        }

        // Pieces stand under the berries. They can not be placed.
        let pieces: Vec<String> = self.pieces.iter().map(|p| p.name.clone()).filter(|n| fits(n, &find)).collect();
        let (open, new) = self.list_head(next(HIGH), "Pieces", pieces.len(), Some((Sign::Plus, "A new piece: something that many berries share")));
        if new {
            self.later(|e, g| e.new_piece(g));
        }
        for name in pieces.into_iter().filter(|_| open) {
            let r = next(HIGH);
            let on = self.about.as_ref() == Some(&name) && !self.painter.on;
            if self.ui.over(r) {
                self.hint = "Berries that use this piece get everything it has".into();
            }
            if self.ui.row(Rect::new(r.at.x, r.at.y, r.size.x, HIGH - 2.0), Some(Sign::Piece), &name, on) {
                self.later(move |e, _| {
                    e.message.clear();
                    e.show_piece(name);
                });
            }
        }
        let dialogs: Vec<String> = self.program().dialogs.iter().filter(|n| fits(n, &find)).cloned().collect();
        let (open, new) = self.list_head(next(HIGH), "Dialogs", dialogs.len(), Some((Sign::Plus, "A new dialog: characters that talk, and answers for the player")));
        if new {
            self.new_dialog();
        }
        for name in dialogs.into_iter().filter(|_| open) {
            let r = next(HIGH);
            if self.ui.over(r) {
                self.hint = format!("Opens its script. It starts with: talk {name}");
            }
            if self.ui.row(Rect::new(r.at.x, r.at.y, r.size.x, HIGH - 2.0), Some(Sign::Book), &name, false) {
                self.later(move |e, _| e.show_dialog(&name));
            }
        }
        self.list_high = next(8.0).end().y - top;
        self.ui.free();
        if self.ui.sign_button(line(r.end().y - 28.0, 21.0), Some(Sign::Plus), "New berry", Style::Plain) {
            self.later(|e, g| e.add_plain_berry(g));
        }
    }

    /// One kind of berry: click it, then click where it should be.
    fn berry_row(&mut self, row: Rect, i: usize, kind: &KindInfo, count: usize) {
        let brush = self.brush.as_ref() == Some(&kind.name);
        let about = (self.about.as_ref() == Some(&kind.name) || self.many().contains(&kind.name)) && !self.painter.on;
        let hidden = self.hidden.contains(&kind.name);
        let (over, middle) = (self.ui.over(row), row.middle().y);
        if brush {
            // It is on the mouse now.
            self.ui.framed(row, LEMON_DEEP, LEMON_SOFT);
        } else if about || over {
            self.ui.round(row, if about { LEMON_DEEP } else { BUTTON }, ROUND);
        }
        let x = row.at.x;
        let faint = |c: Color| if hidden { [c[0], c[1], c[2], c[3] / 3] } else { c };
        match self.icon(i) {
            Some(icon) => self.ui.icon(Rect::new(x + 7.0, middle - 7.5, 15.0, 15.0), icon, faint(kind.color)),
            None if kind.text.is_none() => self.ui.sign(if kind.lens.is_some() { Sign::Camera } else { Sign::Bones }, x + 14.0, middle, false, faint(TEXT)),
            None => self.ui.text("Aa", x + 14.0, middle, SMALL, faint(kind.color), Align::Center),
        }
        let eye = Rect::new(row.end().x - 21.0, row.at.y, 20.0, row.size.y);
        let locked = self.locked.contains(&kind.name);
        let name = self.ui.fit(&kind.name, SMALL, row.size.x - if locked || over { 70.0 } else { 50.0 });
        let color = if about || brush { LEMON } else if hidden { FAINT } else { TEXT };
        self.ui.text(&name, x + 28.0, middle, SMALL, color, Align::Left);
        if locked || over {
            let r = Rect::new(eye.at.x - 19.0, eye.at.y, 19.0, eye.size.y);
            self.lock_button(r, &kind.name);
        }
        if hidden || over {
            if self.ui.over(eye) {
                self.hint = if hidden { "Show it in the scene again" } else { "Hide it while you build. In the game it is always there" }.into();
            }
            if self.ui.sign_button(eye, Some(if hidden { Sign::Hidden } else { Sign::Eye }), "", Style::Ghost) {
                let name = kind.name.clone();
                self.later(move |e, _| e.hide(name));
            }
        } else if count > 0 {
            self.ui.text(&count.to_string(), row.end().x - 8.0, middle, SMALL, FAINT, Align::Right);
        }
        if over {
            self.list_over = Some(finder::About::Kind(kind.name.clone()));
            if self.hint.is_empty() && self.message.is_empty() && self.brush.is_none() {
                self.hint = "Click it, then click where it should be. Ctrl+click and Shift+click choose many".into();
            }
        }
        if self.ui.take_pressed(row) {
            let name = kind.name.clone();
            self.ui.leave_field();
            self.carried_from = self.ui.mouse;
            let held = self.ui.held;
            self.later(move |e, _| {
                e.message.clear();
                if held.ctrl || held.shift {
                    return e.click_more(name, held.shift, held.ctrl);
                }
                e.click_one(&name);
                // Clicking the chosen one again puts it back.
                let again = e.brush.as_ref() == Some(&name);
                if e.about.as_ref() != Some(&name) {
                    e.asking = None;
                }
                (e.about, e.selected) = (Some(name.clone()), Vec::new());
                e.brush = (!again).then_some(name);
                if !again {
                    e.hold = Hold::New;
                }
                e.painter.on = false;
            });
        }
    }

    // ---- groups

    /// The group that a berry is in.
    pub(super) fn group_name(&self, berry: &str) -> Option<String> {
        let part = self.outline.iter().find(|p| p.1.name.as_deref() == Some(berry) && !p.1.level && !p.1.effect && !p.1.piece)?;
        let name = part.1.setting("group")?.trim_matches('"').trim();
        (!name.is_empty()).then(|| name.to_string())
    }

    pub(super) fn kinds_in(&self, group: &str) -> Vec<String> {
        let kinds = self.program().kinds.iter().map(|k| k.name.clone());
        kinds.filter(|k| self.group_name(k).as_deref() == Some(group)).collect()
    }

    pub(super) fn group_names(&self) -> Vec<String> {
        let mut all: Vec<String> = self.program().kinds.iter().filter_map(|k| self.group_name(&k.name)).collect();
        all.sort();
        all.dedup();
        all
    }

    pub(super) fn put_into(&mut self, berries: Vec<String>, group: Option<String>) {
        let what = if let [one] = &berries[..] { format!("{one} is") } else { format!("{} berries are", berries.len()) };
        let message = group.as_ref().map_or(format!("{what} in no group now"), |g| format!("{what} in the group {g} now"));
        self.change("", message, move |d| d.group(&berries, group.as_deref()));
    }

    /// A new group with these berries in it. Its name can be written at once.
    pub(super) fn new_group(&mut self, berries: Vec<String>) {
        let all = self.group_names();
        let name = (1..).map(|n| if n == 1 { "Group".into() } else { format!("Group {n}") }).find(|n| !all.contains(n)).unwrap();
        self.put_into(berries, Some(name.clone()));
        // It would be strange not to see it.
        self.desk.folds.insert(format!("group {name}"), true);
        self.name_group(name);
    }

    pub(super) fn group_of_chosen(&mut self) {
        self.page = Page::Scene;
        match self.chosen_kinds() {
            all if all.is_empty() => self.message = "Choose berries in the list first, with Ctrl+click or Shift+click. Then this makes a group with them".into(),
            all => self.new_group(all),
        }
    }

    /// The name can be written now.
    pub(super) fn name_group(&mut self, name: String) {
        self.later(move |e, _| {
            e.brush = None;
            e.ui.enter_field(&format!("group {name}"), &name);
            e.naming = Some(name);
        });
    }

    pub(super) fn hide_all(&mut self, kinds: &[String], away: bool) {
        for name in kinds {
            if self.hidden.contains(name) != away {
                self.hide(name.clone());
            }
        }
        self.message = if away { "They are hidden here. In the game they are still there" } else { "They are shown again" }.into();
    }

    /// The line of a group. The answer is true if it is open.
    fn group_head(&mut self, row: Rect, name: &str, kinds: &[KindInfo]) -> bool {
        let key = format!("group {name}");
        let open = self.desk.folds.get(&key).copied().unwrap_or(true) || !self.find.is_empty();
        if self.naming.as_deref() == Some(name) {
            let field = Rect::new(row.at.x + 20.0, row.at.y, row.size.x - 20.0, row.size.y);
            self.ui.sign(Sign::Folder, row.at.x + 10.0, row.middle().y, false, LEMON);
            let typed = self.ui.field(&key, field, name, false);
            if self.ui.focus.as_deref() != Some(&key) {
                self.naming = None;
            }
            if let Some(typed) = typed.filter(|t| t.done) {
                self.naming = None;
                let new = typed.text.replace('"', "").trim().to_string();
                if !new.is_empty() && new != name {
                    let mine = self.kinds_in(name);
                    self.change("", format!("The group {name} is called {new} now"), move |d| d.group(&mine, Some(&new)));
                }
            }
            return open;
        }
        let (over, y) = (self.ui.over(row), row.middle().y);
        if over {
            self.ui.round(row, BUTTON, ROUND);
            self.hint = "Click folds it. Drag berries into it, or out of it. The right button has more".into();
            self.list_over = Some(finder::About::Group(name.into()));
        }
        let mine: Vec<String> = kinds.iter().map(|k| k.name.clone()).filter(|k| self.group_name(k).as_deref() == Some(name)).collect();
        let hidden = mine.iter().all(|k| self.hidden.contains(k));
        self.ui.sign(if open { Sign::Opened } else { Sign::Folded }, row.at.x + 7.0, y, true, if over { TEXT } else { FAINT });
        self.ui.sign(Sign::Folder, row.at.x + 20.0, y, false, if hidden { FAINT } else { DIM });
        let text = self.ui.fit(name, SMALL, row.size.x - 54.0);
        self.ui.text(&text, row.at.x + 31.0, y, SMALL, if hidden { FAINT } else { TEXT }, Align::Left);
        if over || hidden {
            let eye = Rect::new(row.end().x - 21.0, row.at.y, 20.0, row.size.y);
            if self.ui.over(eye) {
                self.hint = if hidden { "Show all of this group again" } else { "Hide all of this group while you build" }.into();
            }
            if self.ui.sign_button(eye, Some(if hidden { Sign::Hidden } else { Sign::Eye }), "", Style::Ghost) {
                self.later(move |e, _| e.hide_all(&mine, !hidden));
            }
        } else {
            self.ui.text(&mine.len().to_string(), row.end().x - 8.0, y, SMALL, FAINT, Align::Right);
        }
        if self.ui.take_pressed(row) {
            self.desk.folds.insert(key, !open);
            self.desk.save();
        }
        open
    }

    /// One berry that stands in the scene.
    fn scene_row(&mut self, row: Rect, i: usize) {
        let (kind, number, deep, parent) = (self.shown[i].kind, self.limbs.numbers[i], self.limbs.deep[i], self.limbs.parents[i]);
        let info = &self.program().kinds[kind];
        let (name, color, text) = (info.name.clone(), info.color, info.text.is_some());
        let (over, on, y) = (self.ui.over(row), self.selected.contains(&i), row.middle().y);
        if on || over {
            self.ui.round(row, if on { LEMON_DEEP } else { BUTTON }, ROUND);
        }
        let x = row.at.x + (deep as f32 * 11.0).min(row.size.x * 0.5);
        if deep > 0 {
            self.ui.rect(Rect::new(x - 4.0, row.at.y - 1.0, 1.0, row.size.y * 0.5 + 1.0), LIT);
            self.ui.rect(Rect::new(x - 4.0, y, 6.0, 1.0), LIT);
        }
        let fold = Rect::new(x, row.at.y, 13.0, row.size.y);
        let folded = self.folded.contains(&i);
        if parent {
            self.ui.sign(if folded { Sign::Folded } else { Sign::Opened }, x + 7.0, y, true, if self.ui.over(fold) { TEXT } else { FAINT });
        }
        match self.icon(kind) {
            Some(icon) => self.ui.icon(Rect::new(x + 14.0, y - 6.5, 13.0, 13.0), icon, color),
            None if text => self.ui.text("Aa", x + 20.0, y, SMALL, color, Align::Center),
            None => self.ui.sign(if self.program().kinds[kind].lens.is_some() { Sign::Camera } else { Sign::Bones }, x + 20.0, y, false, TEXT),
        }
        let fits = self.ui.fit(&name, SMALL, row.end().x - x - 52.0);
        self.ui.text(&fits, x + 32.0, y, SMALL, if on { LEMON } else { TEXT }, Align::Left);
        if number > 0 {
            self.ui.text(&number.to_string(), row.end().x - 8.0, y, SMALL, FAINT, Align::Right);
        }
        if over {
            self.hint = "Click chooses it, with Ctrl or Shift many. Drag it onto another one: then it sticks to that one. Drag it onto \"In the scene\" and it is free again".into();
        }
        if parent && self.ui.take_pressed(fold) {
            if !self.folded.remove(&i) {
                self.folded.insert(i);
            }
            self.limbs.made_for = None;
        } else if self.ui.take_pressed(row) {
            self.ui.leave_field();
            self.carried_from = self.ui.mouse;
            let held = self.ui.held;
            self.later(move |e, g| {
                e.message.clear();
                e.brush = None;
                e.painter.on = false;
                e.page = Page::Scene;
                if std::mem::take(&mut e.picking) {
                    return e.stick_chosen(g, Some(i));
                }
                let all = e.click_limb(i, held.shift, held.ctrl);
                e.choose(all);
                if !held.shift && !held.ctrl {
                    e.hold = Hold::Limb(i);
                }
            });
        }
    }

    /// A placed berry that is dragged onto another one in the list sticks to it. The inner None is the head line.
    fn carry_limb(&mut self, over: Option<Option<usize>>) {
        let Hold::Limb(i) = self.hold else { return };
        let far = self.ui.mouse.distance(self.carried_from) > 8.0;
        let to = over.filter(|to| far && i < self.shown.len() && *to != Some(i) && self.shown[i].parent != *to);
        if self.ui.down {
            if let Some(to) = to {
                let words = to.map_or("On its own".into(), |to| format!("Sticks to {}", self.program().kinds[self.shown[to].kind].name));
                let at = self.ui.mouse + Vec2::new(14.0, 4.0);
                let wide = self.ui.width(&words, SMALL) + 12.0;
                self.ui.framed(Rect::new(at.x, at.y, wide, 17.0), LEMON_DEEP, LEMON_SOFT);
                self.ui.text(&words, at.x + 6.0, at.y + 8.5, SMALL, TEXT, Align::Left);
            }
            return;
        }
        self.hold = Hold::Nothing;
        if let Some(to) = to {
            self.later(move |e, g| e.stick_chosen(g, to));
        }
    }

    /// A berry that is dragged inside of the list goes into the group under the mouse.
    fn carry_into(&mut self, over: Option<Option<String>>) {
        let near = self.ui.mouse.distance(self.carried_from) < 8.0;
        self.let_go(near);
        let (Hold::New, Some(berry), Some(to)) = (&self.hold, self.brush.clone(), over) else { return };
        let mut all = if self.many().contains(&berry) { self.many().to_vec() } else { vec![berry.clone()] };
        all.retain(|b| self.group_name(b) != to);
        if near || all.is_empty() {
            return;
        }
        let berry = if let [one] = &all[..] { one.clone() } else { format!("{} berries", all.len()) };
        if self.ui.down {
            self.hint = match &to {
                Some(to) => format!("Let go: {berry} into {to}"),
                None => format!("Let go: {berry} out of the group"),
            };
            let words = to.map_or("No group".into(), |to| format!("Into {to}"));
            let at = self.ui.mouse + Vec2::new(14.0, 4.0);
            let wide = self.ui.width(&words, SMALL) + 12.0;
            self.ui.framed(Rect::new(at.x, at.y, wide, 17.0), LEMON_DEEP, LEMON_SOFT);
            self.ui.text(&words, at.x + 6.0, at.y + 8.5, SMALL, TEXT, Align::Left);
        } else {
            self.brush = None;
            self.put_into(all, to);
        }
    }

    pub(super) fn show_game(&mut self) {
        (self.about, self.brush, self.selected, self.asking) = (None, None, Vec::new(), None);
        self.painter.on = false;
    }

    /// Hides a kind of berry in the scene, or shows it again.
    pub(super) fn hide(&mut self, name: String) {
        if self.hidden.remove(&name) {
            return;
        }
        let kinds: Vec<bool> = self.program().kinds.iter().map(|k| k.name == name).collect();
        self.selected.retain(|i| !kinds[self.shown[*i].kind]);
        self.message = format!("{name} is hidden here. In the game it is still there");
        self.hidden.insert(name);
    }

    /// Is this placed berry hidden in the scene?
    pub(super) fn is_hidden(&self, i: usize) -> bool {
        !self.hidden.is_empty() && self.hidden.contains(&self.program().kinds[self.shown[i].kind].name)
    }

    // ---- levels

    /// Shows another level, or without one what the game's `start` places.
    pub fn choose_level(&mut self, level: Option<String>) {
        if self.level != level {
            self.ui.leave_field();
            (self.level, self.selected, self.hold) = (level, Vec::new(), Hold::Nothing);
            self.painter.map = 0;
            self.message.clear();
            self.refresh();
        }
    }

    /// Changes something about a level, and then shows the one with this name.
    fn change_level(&mut self, message: String, show: String, make: impl FnOnce(&mut Draft) -> Result<(), String> + 'static) {
        self.later(move |e, g| {
            if e.apply(g, "", &message, true, make) {
                e.choose_level(Some(show));
                e.message = message;
            }
        });
    }

    pub(super) fn new_level(&mut self) {
        let draft = Draft { place: self.play.place.clone(), texts: self.book.texts.clone(), level: None };
        let name = draft.free_level();
        let made = name.clone();
        self.change_level(format!("{name} is new. Only berries that you place here belong to it"), name, move |d| d.new_level(&made));
    }

    /// On the right side: the name of the level that is worked on, and what can be done with it.
    pub(super) fn level_part(&mut self, f: &mut Flow) {
        let Some(level) = self.level.clone() else { return };
        let levels = &self.program().levels;
        let copy = {
            let mut n = 2;
            let base = level.trim_end_matches(char::is_numeric);
            let base = if base.is_empty() { "Level" } else { base };
            let kinds = &self.program().kinds;
            while levels.contains(&format!("{base}{n}")) || kinds.iter().any(|k| k.name == format!("{base}{n}")) {
                n += 1;
            }
            format!("{base}{n}")
        };
        let r = f.named(&mut self.ui, "Level");
        const BUTTON: f32 = 19.0;
        let field = Rect::new(r.at.x, r.at.y, r.size.x - BUTTON * 4.0 - 3.0, r.size.y);
        for (i, (sign, word, help)) in [
            (None, "↑", "Play this level earlier"),
            (None, "↓", "Play this level later"),
            (Some(Sign::Copy), "", "A copy of this level"),
            (Some(Sign::Trash), "", "Delete this level. Ctrl+Z brings it back"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::new(field.end().x + 3.0 + i as f32 * BUTTON, r.at.y, BUTTON, r.size.y);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if !self.ui.sign_button(r, sign, word, Style::Ghost) {
                continue;
            }
            let name = level.clone();
            match i {
                0 | 1 => {
                    let back = i == 0;
                    let message = format!("{name} comes {} now", if back { "earlier" } else { "later" });
                    self.change_level(message, name.clone(), move |d| d.move_level(&name, back));
                }
                2 => {
                    let new = copy.clone();
                    self.change_level(format!("{copy} is a copy of {name}"), copy.clone(), move |d| d.copy_level(&name, &new));
                }
                _ => self.change("", format!("{name} is gone. Ctrl+Z brings it back"), move |d| d.remove_level(&name)),
            }
        }
        if self.ui.over(field) {
            self.hint = "The name of this level, for: go to Name".into();
        }
        if let Some(typed) = self.ui.field(&format!("level {level}"), field, &level, false)
            && typed.done
            && typed.text.trim() != level
        {
            let (old, name) = (level.clone(), typed.text.trim().to_string());
            let message = format!("{old} is called {name} now, in all scripts");
            let to = name.clone();
            self.change_level(message, name, move |d| d.rename_level(&old, &to));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn berries_find_their_group() {
        let text = "game\n  start\n    make A at 0, 0\nberry A\n  fixed\nberry B\n  parallax 0.3\nberry C\nberry Sky\n  fixed\n  layer -10\nberry D\n  endless\n";
        let program = Program::new(&[text]).unwrap_or_else(|e| panic!("{}", e.message));
        let of = |name: &str| group_of(program.kinds.iter().find(|k| k.name == name).unwrap());
        assert_eq!([of("A"), of("B"), of("C"), of("Sky"), of("D")], [Group::Screen, Group::Back, Group::World, Group::Back, Group::Back]);
    }

    #[test]
    fn the_list_knows_parents_numbers_and_what_is_folded() {
        // 0 has 1 and 3, 1 has 2, and 4 is alone.
        let all = [(0, None), (1, Some(0)), (1, Some(1)), (2, Some(0)), (1, None)];
        let list = |fits: [bool; 3], folded: &[usize]| Limbs::new(all.into_iter(), &fits, &folded.iter().copied().collect());
        let l = list([true; 3], &[]);
        assert_eq!((&l.rows[..], &l.deep[..]), (&[0, 1, 2, 3, 4][..], &[0, 1, 2, 1, 0][..]));
        assert_eq!((&l.numbers[..], &l.counts[..]), (&[0, 1, 2, 0, 3][..], &[1, 3, 1][..]));
        assert_eq!(l.parents, [true, true, false, false, false]);
        assert_eq!(list([true; 3], &[1]).rows, [0, 1, 3, 4]);
        assert_eq!(list([true; 3], &[0]).rows, [0, 4]);
        // A search shows children without their parent, but not out of a folded one.
        assert_eq!(list([false, true, false], &[]).rows, [1, 2, 4]);
        assert_eq!(list([false, true, false], &[1]).rows, [1, 4]);
        assert!(Limbs::new([].into_iter(), &[], &HashSet::new()).rows.is_empty());
    }

    #[test]
    fn only_lines_inside_of_the_list_are_drawn() {
        let list = Rect::new(0.0, 100.0, 200.0, HIGH * 3.0);
        assert_eq!(seen(100.0, 10_000, list), 0..3);
        assert_eq!(seen(100.0 - HIGH * 50.5, 10_000, list), 50..54);
        assert_eq!(seen(100.0 + HIGH * 2.5, 10_000, list), 0..1);
        assert_eq!(seen(100.0 - HIGH * 9_999.0, 10_000, list), 9_999..10_000);
        assert!(seen(400.0, 10, list).is_empty() && seen(-9_000.0, 10, list).is_empty() && seen(100.0, 0, list).is_empty());
    }

    #[test]
    fn a_search_needs_all_words() {
        assert!(fits("Big Coin", "coi bi") && fits("Coin", "") && !fits("Coin", "coin gold"));
    }
}
