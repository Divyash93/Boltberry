//! Choosing things with the arrow keys, a gamepad or the mouse, like in a menu.

use crate::world::half_of;
use boltberry::{Berries, KindId, Vec2, X, Y};
use boltberry_script::{KEYS, Program};

/// One berry that can be chosen: its kind, row, place on the screen and half its size.
type Choice = (usize, usize, Vec2, Vec2);

/// The best choice from here in this direction.
fn next(choices: &[Choice], from: usize, way: Vec2) -> Option<usize> {
    let rate = |i: usize| {
        let step = choices[i].2 - choices[from].2;
        let along = step.dot(way);
        (i != from && along > 0.5).then(|| along + (step - way * along).length() * 2.0)
    };
    (0..choices.len()).filter_map(|i| Some((i, rate(i)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|b| b.0)
}

/// Without `sideways`, left and right are for something else, like a slider.
/// Only kinds that are `mine` count. `mouse` is set when the mouse moved: its place in the world, and on the screen. `eye` is where the camera is.
pub fn step(program: &Program, kinds: &[KindId], berries: &mut Berries, keys: &[u8], sideways: bool, mouse: Option<[Vec2; 2]>, eye: Vec2, mine: impl Fn(usize) -> bool) {
    if !program.kinds.iter().any(|k| k.choice) {
        return;
    }
    let column = |kind: usize, name: &str| program.kinds[kind].columns.iter().position(|c| c.0 == name);
    let mut choices: Vec<Choice> = Vec::new();
    let mut chosen = None;
    for (i, info) in program.kinds.iter().enumerate().filter(|k| k.1.choice && mine(k.0)) {
        let table = berries.table(kinds[i]);
        let place = column(i, "chosen").expect("every choice has it");
        let wide = info.text.and_then(|_| column(i, "text wide"));
        for row in (0..table.len()).filter(|row| !table.is_leaving(*row)) {
            if table.column(place)[row] != 0.0 {
                chosen = Some(choices.len());
            }
            let mut half = half_of(info, table, row);
            if let Some(wide) = wide {
                half.x = table.column(wide)[row];
            }
            choices.push((i, row, Vec2::new(table.column(X)[row], table.column(Y)[row]), half));
        }
    }
    if choices.is_empty() {
        return;
    }
    // The first one is at the top left.
    let first = || (0..choices.len()).min_by(|a, b| {
        let rate = |i: usize| choices[i].2.x * 0.1 - choices[i].2.y;
        rate(*a).total_cmp(&rate(*b))
    });
    let mut new = chosen.or_else(first).unwrap();
    for (key, way) in [("left", Vec2::NEG_X), ("right", Vec2::X), ("up", Vec2::Y), ("down", Vec2::NEG_Y)] {
        let key = KEYS.iter().position(|k| *k == key).unwrap() + KEYS.len();
        if keys[key] != 0 && (sideways || way.x == 0.0) {
            new = next(&choices, new, way).unwrap_or(new);
        }
    }
    if let Some(mouse) = mouse {
        let over = |c: &Choice| {
            let info = &program.kinds[c.0];
            let mouse = mouse[info.fixed as usize] - Vec2::from(info.drift(eye.into()));
            (mouse - c.2).abs().cmple(c.3).all()
        };
        new = choices.iter().position(over).unwrap_or(new);
    }
    if chosen != Some(new) {
        for (i, (kind, row, ..)) in choices.iter().enumerate() {
            let place = column(*kind, "chosen").unwrap();
            berries.table_mut(kinds[*kind]).column_mut(place)[*row] = (i == new) as u8 as f32;
        }
    }
}
