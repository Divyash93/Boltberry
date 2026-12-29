//! Choosing many berries in the list, with Ctrl and Shift, and what can be done with all of them.

use super::panel::{Flow, ROW};
use super::*;

/// What was clicked last in the list, and what is chosen there.
#[derive(Default)]
pub struct Many {
    /// Kinds of berries. With less than two, only `about` counts.
    kinds: Vec<String>,
    /// Where Shift begins.
    from: Option<String>,
    limb_from: Option<usize>,
    /// One of many was pressed. If it is not dragged, it is chosen alone.
    pressed: bool,
    /// The lines of the list, as they stand there.
    pub rows: Vec<String>,
    pub limbs: Vec<usize>,
}

/// Everything from one line to another, in any direction. Without the first one it is only the last.
fn between<T: PartialEq + Clone>(rows: &[T], from: Option<&T>, to: &T) -> Vec<T> {
    let place = |one: &T| rows.iter().position(|r| r == one);
    match (from.and_then(place), place(to)) {
        (Some(a), Some(b)) => rows[a.min(b)..=a.max(b)].to_vec(),
        _ => vec![to.clone()],
    }
}

impl Editor {
    /// The kinds that are chosen in the list, if there are at least two.
    pub(super) fn many(&self) -> &[String] {
        let right = self.many.kinds.len() > 1 && self.about.as_ref().is_some_and(|a| self.many.kinds.contains(a));
        if right { &self.many.kinds } else { &[] }
    }

    pub(super) fn forget_many(&mut self) {
        self.many.kinds.clear();
    }

    /// After the scripts changed: those that are gone can not be chosen.
    pub(super) fn check_many(&mut self) {
        let there: Vec<String> = self.program().kinds.iter().map(|k| k.name.clone()).collect();
        self.many.kinds.retain(|k| there.contains(k));
        self.many.limb_from = None;
    }

    /// A click in the list without Ctrl and Shift. On one of many it can be the start of dragging all of them.
    pub(super) fn click_one(&mut self, name: &str) {
        self.many.from = Some(name.into());
        self.many.pressed = self.many().iter().any(|k| k == name);
        if !self.many.pressed {
            self.forget_many();
        }
    }

    /// `near` says if the mouse is still where it was pressed.
    pub(super) fn let_go(&mut self, near: bool) {
        if !self.ui.down && std::mem::take(&mut self.many.pressed) && near {
            self.forget_many();
        }
    }

    /// A click with Ctrl or Shift.
    pub(super) fn click_more(&mut self, name: String, shift: bool, ctrl: bool) {
        let mut all = match self.many() {
            [] => self.about.clone().filter(|a| self.many.rows.contains(a)).into_iter().collect(),
            many => many.to_vec(),
        };
        if shift {
            let from = self.many.from.clone().or(all.last().cloned());
            let new = between(&self.many.rows, from.as_ref(), &name);
            if !ctrl {
                all.clear();
            }
            all.extend(new.into_iter().filter(|n| !all.contains(n)).collect::<Vec<_>>());
            self.many.from = from.or(Some(name.clone()));
        } else {
            match all.iter().position(|a| *a == name) {
                Some(at) if all.len() > 1 => drop(all.remove(at)),
                Some(_) => {}
                None => all.push(name.clone()),
            }
            self.many.from = Some(name.clone());
        }
        // In the order of the list.
        let rows = &self.many.rows;
        all.sort_by_key(|a| rows.iter().position(|r| r == a));
        (self.brush, self.asking, self.painter.on) = (None, None, false);
        self.selected.clear();
        self.about = if all.contains(&name) { Some(name) } else { all.last().cloned() };
        self.message = if all.len() > 1 { format!("{} chosen. {} puts them into a group", all.len(), self.desk.keys.tell("Ctrl+G", true)) } else { String::new() };
        self.many.kinds = all;
    }

    /// Clicks on berries that stand in the scene, in the list. The answer is what is chosen then.
    pub(super) fn click_limb(&mut self, i: usize, shift: bool, ctrl: bool) -> Vec<usize> {
        let mut all = if ctrl { self.selected.clone() } else { Vec::new() };
        if shift {
            let from = self.many.limb_from.or(self.selected.last().copied());
            all.extend(between(&self.many.limbs, from.as_ref(), &i));
            self.many.limb_from = from.or(Some(i));
            return all;
        }
        self.many.limb_from = Some(i);
        match all.iter().position(|a| *a == i) {
            Some(at) => drop(all.remove(at)),
            None => all.push(i),
        }
        all
    }

    /// The kinds that a command is for: many in the list, those that are chosen in the scene, or the one on the right side.
    pub(super) fn chosen_kinds(&self) -> Vec<String> {
        let kinds = &self.program().kinds;
        let mut all: Vec<String> = match self.many() {
            [] if !self.selected.is_empty() => self.selected.iter().map(|i| kinds[self.shown[*i].kind].name.clone()).collect(),
            [] => self.about.clone().into_iter().collect(),
            many => many.to_vec(),
        };
        all.sort();
        all.dedup();
        all.retain(|n| kinds.iter().any(|k| k.name == *n));
        all
    }

    pub(super) fn lock_all(&mut self, all: &[String], on: bool) {
        for name in all.iter().filter(|n| self.locked.contains(*n) != on).cloned().collect::<Vec<_>>() {
            self.lock(name);
        }
        self.message = if on { "They are locked: clicks in the scene go through them" } else { "They can be clicked in the scene again" }.into();
    }

    pub(super) fn delete_kinds(&mut self, engine: &mut Engine, all: &[String]) {
        let message = format!("{} kinds of berries are gone. Ctrl+Z brings them back", all.len());
        let before = (self.about.take(), std::mem::take(&mut self.selected), self.brush.take());
        if !self.apply(engine, "", &message, true, |d| all.iter().try_for_each(|b| d.delete_berry(b))) {
            (self.about, self.selected, self.brush) = before;
        }
    }

    /// The right side while many kinds are chosen in the list.
    pub(super) fn many_part(&mut self, f: &mut Flow) {
        let all = self.many().to_vec();
        f.title(&mut self.ui, Sign::Folder, &format!("{} kinds of berries", all.len()));
        let names = self.ui.fit(&all.join(", "), SMALL, f.wide);
        let r = f.row(ROW);
        self.ui.text(&names, r.at.x, r.middle().y, SMALL, DIM, Align::Left);

        let key = self.desk.keys.tell("Ctrl+G", true);
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = format!("Puts them into a new group of the list. Then write its name ({key})");
        }
        if self.ui.sign_button(r, Some(Sign::Folder), "Group them", Style::Main) {
            let all = all.clone();
            self.later(move |e, _| e.new_group(all));
        }
        for group in self.group_names().into_iter().take(8) {
            if all.iter().all(|k| self.group_name(k).as_ref() == Some(&group)) {
                continue;
            }
            let name = self.ui.fit(&format!("Put into {group}"), SMALL, f.wide - 40.0);
            if self.ui.sign_button(f.row(ROW), Some(Sign::Drop), &name, Style::Plain) {
                let all = all.clone();
                self.later(move |e, _| e.put_into(all, Some(group)));
            }
        }
        if all.iter().any(|k| self.group_name(k).is_some()) && self.ui.sign_button(f.row(ROW), Some(Sign::Cross), "Out of their group", Style::Plain) {
            let all = all.clone();
            self.later(move |e, _| e.put_into(all, None));
        }
        let (hidden, locked) = (all.iter().all(|k| self.hidden.contains(k)), all.iter().all(|k| self.locked.contains(k)));
        let r = f.row(ROW);
        if self.ui.sign_button(r.column(0, 2), Some(if hidden { Sign::Eye } else { Sign::Hidden }), if hidden { "Show" } else { "Hide" }, Style::Plain) {
            let all = all.clone();
            self.later(move |e, _| e.hide_all(&all, !hidden));
        }
        if self.ui.sign_button(r.column(1, 2), Some(if locked { Sign::Unlocked } else { Sign::Locked }), if locked { "Unlock" } else { "Lock" }, Style::Plain) {
            let all = all.clone();
            self.later(move |e, _| e.lock_all(&all, !locked));
        }
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = "Deletes these kinds of berries with their scripts. Ctrl+Z brings them back".into();
        }
        if self.ui.sign_button(r, Some(Sign::Trash), "Delete these kinds", Style::Plain) {
            self.later(move |e, g| e.delete_kinds(g, &all));
        }
        f.note(&mut self.ui, "Click one berry alone to change its settings.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_takes_everything_between_two_lines() {
        let rows = ["A", "B", "C", "D"];
        assert_eq!(between(&rows, Some(&"B"), &"D"), ["B", "C", "D"]);
        assert_eq!(between(&rows, Some(&"C"), &"A"), ["A", "B", "C"]);
        assert_eq!(between(&rows, None, &"C"), ["C"]);
        // It was folded away or deleted.
        assert_eq!(between(&rows, Some(&"X"), &"B"), ["B"]);
    }
}
