//! A map of letters as it stands in a script, and painting on it.

use crate::patch::{Patch, comment_of, space_of, tidy};
use crate::tiles::{EMPTY, MOST};

/// A map that is painted never gets more squares than this, or its script would be too long.
const MOST_SQUARES: usize = 1_000_000;

/// One `map` in a level or in the game's `start`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grid {
    /// How big one square is.
    pub size: f32,
    /// The top left corner.
    pub at: [f32; 2],
    pub rows: Vec<Vec<char>>,
    /// The line each row is written in. None for new rows. Lines count from 0.
    pub(crate) lines: Vec<Option<usize>>,
    /// The line with the word `map`.
    pub(crate) line: usize,
    /// The line of its `start`.
    pub(crate) start: usize,
}

impl Grid {
    /// A map without anything on it. Its corner is where squares of this size begin.
    pub fn new(size: f32) -> Self {
        Self { size, ..Default::default() }
    }

    /// The same letters with other squares, or at another place.
    pub fn with(&self, size: f32, at: [f32; 2]) -> Self {
        Self { size, at, ..self.clone() }
    }

    /// Is it the same map to look at?
    pub fn looks_like(&self, other: &Self) -> bool {
        (self.size, self.at, &self.rows) == (other.size, other.at, &other.rows)
    }

    /// Column and row at this place. They can be outside of the map, also below 0.
    pub fn cell(&self, x: f32, y: f32) -> [i32; 2] {
        let far = [(x - self.at[0]) / self.size, (self.at[1] - y) / self.size];
        far.map(|n| n.floor().clamp(-1e6, 1e6) as i32)
    }

    /// The middle of a square.
    pub fn middle(&self, [column, row]: [i32; 2]) -> [f32; 2] {
        [self.at[0] + (column as f32 + 0.5) * self.size, self.at[1] - (row as f32 + 0.5) * self.size]
    }

    /// The letter at a place. None if it is empty.
    pub fn get(&self, [column, row]: [i32; 2]) -> Option<char> {
        let row = self.rows.get(usize::try_from(row).ok()?)?;
        row.get(usize::try_from(column).ok()?).copied().filter(|c| !EMPTY.contains(c))
    }

    pub fn is_empty(&self) -> bool {
        self.rows.iter().flatten().all(|c| EMPTY.contains(c))
    }

    /// How many squares it has in each direction.
    pub fn sides(&self) -> [usize; 2] {
        [self.rows.iter().map(Vec::len).max().unwrap_or(0), self.rows.len()]
    }

    /// Puts a letter on these squares, or without one makes them empty. The map grows where it is
    /// too small. False if it would be too big then; nothing is changed in that case.
    pub fn paint(&mut self, cells: &[[i32; 2]], letter: Option<char>) -> bool {
        let Some(letter) = letter else {
            for &[column, row] in cells {
                let row = usize::try_from(row).ok().and_then(|row| self.rows.get_mut(row));
                if let (Some(row), Ok(column)) = (row, usize::try_from(column))
                    && let Some(old) = row.get_mut(column)
                    && !EMPTY.contains(old)
                {
                    *old = EMPTY[0];
                }
            }
            return true;
        };
        let Some(first) = cells.first() else { return true };
        if self.rows.is_empty() {
            // It begins here.
            let [x, y] = self.middle(*first);
            self.at = [x - self.size * 0.5, y + self.size * 0.5];
            let moved: Vec<[i32; 2]> = cells.iter().map(|c| [c[0] - first[0], c[1] - first[1]]).collect();
            (self.rows, self.lines) = (vec![vec![EMPTY[0]]], vec![None]);
            let fits = self.paint(&moved, Some(letter));
            if !fits {
                (self.rows, self.lines) = (Vec::new(), Vec::new());
            }
            return fits;
        }
        let most = |side: usize| cells.iter().map(|c| c[side]).max().unwrap_or(0);
        let less = |side: usize| cells.iter().map(|c| c[side]).min().unwrap_or(0).min(0).unsigned_abs() as usize;
        let sides = self.sides();
        let (left, above) = (less(0), less(1));
        let new = [0, 1].map(|side| sides[side].max((most(side) + 1).max(0) as usize));
        if new[0] + left > MOST || new[1] + above > MOST || (new[0] + left) * (new[1] + above) > MOST_SQUARES {
            return false;
        }
        if left > 0 || new[0] > sides[0] {
            for row in &mut self.rows {
                row.splice(0..0, std::iter::repeat_n(EMPTY[0], left));
                row.resize(new[0] + left, EMPTY[0]);
            }
        }
        let wide = new[0] + left;
        let blank = || vec![EMPTY[0]; wide];
        self.rows.splice(0..0, std::iter::repeat_with(blank).take(above));
        self.lines.splice(0..0, std::iter::repeat_n(None, above));
        self.rows.resize_with(new[1] + above, blank);
        self.lines.resize(new[1] + above, None);
        self.at = [self.at[0] - left as f32 * self.size, self.at[1] + above as f32 * self.size];
        for &[column, row] in cells {
            let (column, row) = ((column + left as i32) as usize, (row + above as i32) as usize);
            let row = &mut self.rows[row];
            if row.len() <= column {
                row.resize(column + 1, EMPTY[0]);
            }
            row[column] = letter;
        }
        true
    }

    /// Takes away empty rows and columns around everything.
    pub fn trim(&mut self) {
        let blank = |row: &Vec<char>| row.iter().all(|c| EMPTY.contains(c));
        let above = self.rows.iter().take_while(|r| blank(r)).count();
        if above == self.rows.len() {
            (self.rows, self.lines) = (Vec::new(), Vec::new());
            return;
        }
        let below = self.rows.iter().rev().take_while(|r| blank(r)).count();
        let end = self.rows.len() - below;
        (self.rows, self.lines) = (self.rows[above..end].to_vec(), self.lines[above..end].to_vec());
        let full = |row: &Vec<char>| row.len() - row.iter().rev().take_while(|c| EMPTY.contains(c)).count();
        let wide = self.rows.iter().map(full).max().unwrap_or(0);
        let left = self.rows.iter().map(|r| r.iter().position(|c| !EMPTY.contains(c)).unwrap_or(usize::MAX)).min().unwrap_or(0);
        for row in &mut self.rows {
            row.truncate(wide);
            row.drain(..left.min(row.len()));
        }
        self.at = [self.at[0] + left as f32 * self.size, self.at[1] - above as f32 * self.size];
    }

    /// All squares that hang together with this one and have the same letter, or are empty like it.
    /// Nothing outside of the map.
    pub fn region(&self, from: [i32; 2]) -> Vec<[i32; 2]> {
        let [wide, high] = self.sides();
        let inside = |c: [i32; 2]| c[0] >= 0 && c[1] >= 0 && (c[0] as usize) < wide && (c[1] as usize) < high;
        if !inside(from) {
            return Vec::new();
        }
        let letter = self.get(from);
        let mut seen = vec![false; wide * high];
        let (mut all, mut open) = (Vec::new(), vec![from]);
        while let Some(cell) = open.pop() {
            if !inside(cell) || std::mem::replace(&mut seen[cell[1] as usize * wide + cell[0] as usize], true) || self.get(cell) != letter {
                continue;
            }
            all.push(cell);
            let [x, y] = cell;
            open.extend([[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]]);
        }
        all
    }

    fn head(&self) -> String {
        format!("map {} at {}, {}", tidy(self.size), tidy(self.at[0]), tidy(self.at[1]))
    }

    fn row(&self, i: usize) -> String {
        format!("\"{}\"", self.rows[i].iter().collect::<String>())
    }

    /// All its lines, for a place where there is no map yet.
    pub(crate) fn text(&self, space: &str) -> Vec<String> {
        let rows = (0..self.rows.len()).map(|i| format!("{space}  {}", self.row(i)));
        [space.to_string() + &self.head()].into_iter().chain(rows).collect()
    }

    /// Writes down what is different from the old one. Comments stay.
    pub(crate) fn write(&self, old: &Self, text: &str, p: &mut Patch) {
        let lines: Vec<&str> = text.lines().collect();
        if (self.size, self.at) != (old.size, old.at) {
            let line = lines[old.line];
            p.new.insert(old.line, space_of(line) + &self.head() + &comment_of(line));
        }
        let space = old.lines.iter().flatten().next().map_or_else(|| space_of(lines[old.line]) + "  ", |l| space_of(lines[*l]));
        let end = old.lines.iter().flatten().max().map_or(old.line, |l| *l) + 1;
        for (i, line) in self.lines.iter().enumerate() {
            match line {
                Some(line) => {
                    let new = self.row(i);
                    let before = old.lines.iter().position(|l| l.as_ref() == Some(line));
                    if before.is_none_or(|b| old.rows[b] != self.rows[i]) {
                        p.new.insert(*line, space_of(lines[*line]) + &new + &comment_of(lines[*line]));
                    }
                }
                None => {
                    let next = self.lines[i..].iter().flatten().next().map_or(end, |l| *l);
                    p.before.entry(next).or_default().push(space.clone() + &self.row(i));
                }
            }
        }
        p.gone.extend(old.lines.iter().flatten().filter(|l| !self.lines.contains(&Some(**l))));
    }

    /// First and last line.
    pub(crate) fn all_lines(&self) -> std::ops::RangeInclusive<usize> {
        self.line..=self.lines.iter().flatten().max().map_or(self.line, |l| *l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Program, Scene};

    const GAME: &str = "game
  tile \"#\" A  # walls
  tile \"o\" B
  start
    # the first room
    map 10 at 0, 0  # small
      \"#.#\"  # top
      # in between
      \"...\"
    make A

berry A
berry B
";

    fn scene(text: &str) -> Scene {
        if let Err(e) = Program::new(&[text]) {
            panic!("{}: {}\n{text}", e.at.line, e.message);
        }
        Scene::read(text).unwrap().unwrap()
    }

    fn paint(text: &str, cells: &[[i32; 2]], letter: Option<char>) -> String {
        let s = scene(text);
        let mut grid = s.maps[0].clone();
        assert!(grid.paint(cells, letter));
        if letter.is_none() {
            grid.trim();
        }
        s.write_map(text, 0, &grid)
    }

    #[test]
    fn painting_changes_only_its_rows() {
        let s = scene(GAME);
        assert_eq!((s.maps.len(), s.placed.len(), s.by_code), (1, 1, 0));
        assert_eq!((s.maps[0].size, s.maps[0].at, s.maps[0].sides()), (10.0, [0.0, 0.0], [3, 2]));
        assert_eq!(paint(GAME, &[[1, 1]], Some('o')), GAME.replace("\"...\"", "\".o.\""));
        assert_eq!(paint(GAME, &[[1, 0], [1, 0]], Some('#')), GAME.replace("\"#.#\"  # top", "\"###\"  # top"));
        let windows = GAME.replace('\n', "\r\n");
        assert_eq!(paint(&windows, &[[1, 1]], Some('o')), windows.replace("\"...\"", "\".o.\""));
    }

    #[test]
    fn a_map_grows_in_every_direction() {
        let more = paint(GAME, &[[-2, -1]], Some('o'));
        let wanted = GAME
            .replace("map 10 at 0, 0", "map 10 at -20, 10")
            .replace("      \"#.#\"  # top", "      \"o....\"\n      \"..#.#\"  # top")
            .replace("\"...\"", "\".....\"");
        assert_eq!(more, wanted);
        let windows = paint(&GAME.replace('\n', "\r\n"), &[[-2, -1]], Some('o'));
        assert_eq!(windows, wanted.replace('\n', "\r\n"));
        let more = paint(GAME, &[[4, 3]], Some('o'));
        let wanted = GAME.replace("\"#.#\"", "\"#.#..\"").replace("\"...\"\n", "\".....\"\n      \".....\"\n      \"....o\"\n");
        assert_eq!(more, wanted);
        // Every tile stays at its place in the world.
        let grid = &scene(&paint(GAME, &[[-7, -5]], Some('o'))).maps[0];
        assert_eq!((grid.cell(5.0, -5.0), grid.get(grid.cell(5.0, -5.0))), ([7, 5], Some('#')));
        assert_eq!((grid.get(grid.cell(-65.0, 45.0)), grid.middle([0, 0])), (Some('o'), [-65.0, 45.0]));
        let mut big = grid.clone();
        assert!(!big.paint(&[[5000, 0]], Some('o')) && big == *grid);
    }

    #[test]
    fn erasing_makes_it_smaller_and_takes_the_last_one_away() {
        let less = paint(GAME, &[[0, 0], [9, 9], [-1, 0]], None);
        let wanted = GAME.replace("10 at 0, 0", "10 at 20, 0").replace("\"#.#\"", "\"#\"").replace("      \"...\"\n", "");
        assert_eq!(less, wanted);
        let none = paint(&less, &[[0, 0]], None);
        // Comments are never thrown away.
        assert!(!none.contains("map") && none.contains("    # the first room\n      # in between\n    make A\n"), "{none}");
        // With its last map, the start goes away too.
        let text = "game\n  tile \"#\" A\n  start\n    map 10\n      \"#\"\nberry A\n";
        assert_eq!(paint(text, &[[0, 0]], None), "game\n  tile \"#\" A\nberry A\n");
    }

    #[test]
    fn new_maps_are_written_at_the_end() {
        for end in ["\n", "\r\n"] {
            let text = "game\n  tile \"#\" A\n\nlevel One\n\nberry A\n".replace('\n', end);
            let mut grid = Grid::new(32.0);
            let cell = grid.cell(-40.0, 70.0);
            assert_eq!(cell, [-2, -3]);
            assert!(grid.paint(&[cell, [-1, -3], [-3, -2]], Some('#')));
            for level in [None, Some("One")] {
                let s = Scene::read_level(&text, level).unwrap().unwrap();
                let new = s.add_map(&text, &grid);
                assert!(Program::new(&[&new]).is_ok(), "{new}");
                let s = Scene::read_level(&new, level).unwrap().unwrap();
                assert!(s.maps[0].looks_like(&grid) && grid.at == [-96.0, 96.0], "{new}");
                let rows: Vec<String> = s.maps[0].rows.iter().map(|r| r.iter().collect()).collect();
                assert_eq!(rows, [".##", "#.."]);
                assert_eq!(new.contains("\r\n"), end == "\r\n");
                let mut none = s.maps[0].clone();
                none.paint(&[[1, 0], [2, 0], [0, 1]], None);
                assert_eq!(s.write_map(&new, 0, &none), text);
            }
        }
    }

    #[test]
    fn filling_stops_at_other_letters() {
        let mut grid = Grid::new(1.0);
        let rows = ["..#..", "..#..", "###..", "....."];
        grid.rows = rows.iter().map(|r| r.chars().collect()).collect();
        grid.lines = vec![None; 4];
        assert_eq!(grid.region([0, 0]).len(), 4);
        assert_eq!(grid.region([2, 1]).len(), 5);
        assert_eq!(grid.region([4, 0]).len(), 11);
        assert!(grid.region([5, 0]).is_empty() && grid.region([-1, 0]).is_empty());
    }

    #[test]
    fn maps_worked_out_by_code_are_left_alone() {
        let text = "game\n  tile \"#\" A\n  far = 5\n  start\n    map 10 at far, 0\n      \"#\"\n    if far > 1\n      map 10\n        \"#\"\nberry A\n";
        let s = scene(text);
        assert_eq!((s.maps.len(), s.by_code), (0, 2));
    }
}
