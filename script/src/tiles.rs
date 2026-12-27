//! Maps that are drawn with letters: every letter is a square with a berry on it.
//!
//! The compiler and the editor both ask this file what stands where, so they always agree.

use crate::read::{At, Reader, Token};
use crate::{Error, check_name};
use std::collections::HashMap;

/// These letters are always an empty place.
pub const EMPTY: [char; 2] = ['.', ' '];

/// The most squares a map can have in one direction.
pub const MOST: usize = 4000;

/// What a letter in a map stands for: `tile "#" Ground`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub letter: char,
    pub berry: String,
    /// The picture it shows of all frames: which one, and in which line.
    pub frame: Option<[f32; 2]>,
    /// The picture is chosen by the tiles next to it. It has 4 x 4 frames then.
    pub edges: bool,
}

impl Tile {
    /// Says why this can not be the letter of a tile.
    pub fn check_letter(letter: char) -> Result<(), String> {
        match letter {
            '.' | ' ' => Err("A point or a space is always an empty place. Choose another letter".into()),
            '"' | '{' | '}' | '\t' => Err("This sign can not be a tile. Choose a letter or a number".into()),
            _ => Ok(()),
        }
    }

    /// How it is written after the word `tile`.
    pub fn text(&self) -> String {
        let more = match self.frame {
            _ if self.edges => " edges".into(),
            Some([frame, 0.0]) => format!(" {frame}"),
            Some([frame, line]) => format!(" {frame} {line}"),
            None => String::new(),
        };
        format!("\"{}\" {}{more}", self.letter, self.berry)
    }

    pub(crate) fn read(at: At, tokens: &[Token]) -> Result<Self, Error> {
        let fail = |message: &str| Err(Error { at, message: message.into() });
        const LIKE: &str = "Write a tile like this: tile \"#\" Ground. With one of its frames: tile \"#\" Ground 3";
        let [Token::Text(letter), Token::Name(berry), more @ ..] = tokens else { return fail(LIKE) };
        let mut letters = letter.chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else {
            return fail("A tile has one letter, like: tile \"#\" Ground");
        };
        Self::check_letter(letter).map_err(|message| Error { at, message })?;
        let mut tile = Self { letter, berry: berry.clone(), frame: None, edges: false };
        if check_name(berry).is_err() {
            return fail(LIKE);
        }
        match more {
            [] => {}
            [Token::Name(word)] if word == "edges" => tile.edges = true,
            [Token::Number(frame)] => tile.frame = Some([*frame, 0.0]),
            [Token::Number(frame), Token::Number(line)] => tile.frame = Some([*frame, *line]),
            _ => return fail(LIKE),
        }
        Ok(tile)
    }

    /// Reads what [`Tile::text`] wrote.
    pub fn from_text(text: &str) -> Option<Self> {
        let rows = crate::read::rows(0, text).ok()?;
        let row = rows.first()?;
        Self::read(row.at, Reader { at: row.at, tokens: &row.tokens }.tokens).ok()
    }
}

/// One berry of a map. Its place is seen from the top left corner of the map.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    /// Place in the list of tiles.
    pub tile: usize,
    pub x: f32,
    pub y: f32,
    pub frame: Option<[f32; 2]>,
}

/// Everything that stands in a map. If a letter is not known: its row, and the letter.
pub fn cells<R: AsRef<[char]>>(size: f32, rows: &[R], tiles: &[Tile]) -> Result<Vec<Cell>, (usize, char)> {
    let known: HashMap<char, usize> = tiles.iter().enumerate().map(|(i, t)| (t.letter, i)).collect();
    let mut grid: Vec<Vec<Option<usize>>> = Vec::with_capacity(rows.len());
    for (y, row) in rows.iter().enumerate() {
        let one = |c: &char| match known.get(c) {
            _ if EMPTY.contains(c) => Ok(None),
            Some(tile) => Ok(Some(*tile)),
            None => Err((y, *c)),
        };
        grid.push(row.as_ref().iter().map(one).collect::<Result<_, _>>()?);
    }
    let mut all = Vec::new();
    for (y, row) in grid.iter().enumerate() {
        for (x, tile) in row.iter().enumerate() {
            let Some(tile) = *tile else { continue };
            let Tile { berry, edges, .. } = &tiles[tile];
            let mut frame = tiles[tile].frame;
            if *edges {
                // Is there more of the same next to it?
                let same = |x: Option<usize>, y: Option<usize>| {
                    let other = grid.get(y?)?.get(x?).copied()??;
                    (tiles[other].edges && tiles[other].berry == *berry).then_some(())
                };
                let (left, right) = (same(x.checked_sub(1), Some(y)), same(Some(x + 1), Some(y)));
                let (above, below) = (same(Some(x), y.checked_sub(1)), same(Some(x), Some(y + 1)));
                frame = Some([edge(left.is_some(), right.is_some()), edge(above.is_some(), below.is_some())]);
            }
            all.push(Cell { tile, x: (x as f32 + 0.5) * size, y: -(y as f32 + 0.5) * size, frame });
        }
    }
    Ok(all)
}

/// Which of the 4 pictures in one direction fits: the beginning, the middle, the end, or one that
/// stands alone.
fn edge(before: bool, after: bool) -> f32 {
    match (before, after) {
        (false, true) => 0.0,
        (true, true) => 1.0,
        (true, false) => 2.0,
        (false, false) => 3.0,
    }
}

/// A map that is ready to be put into the world.
#[derive(Clone, Debug, Default)]
pub struct Map {
    pub groups: Vec<Group>,
}

/// All berries of one letter.
#[derive(Clone, Debug)]
pub struct Group {
    pub kind: usize,
    /// The columns for frame, row and animate, if the letter says which picture to show.
    pub look: Option<[usize; 3]>,
    /// x, y, frame and row.
    pub places: Vec<[f32; 4]>,
}

impl Map {
    pub fn count(&self) -> usize {
        self.groups.iter().map(|g| g.places.len()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(text: &str) -> Tile {
        Tile::from_text(text).unwrap()
    }

    #[test]
    fn tiles_are_read_and_written() {
        for text in ["\"#\" Ground", "\"a\" Ground 3", "\"é\" Ground 3 1", "\"1\" Ground edges"] {
            assert_eq!(tile(text).text(), text);
        }
        for wrong in ["\"\" A", "\"ab\" A", "\".\" A", "\" \" A", "\"{\" A", "\"a\"", "a A", "\"a\" A b", "\"a\" A 1 2 3", "\"a\" if"] {
            assert_eq!(Tile::from_text(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn edges_choose_their_picture() {
        let rows: Vec<Vec<char>> = ["###..#", "###.#o", "###..."].iter().map(|r| r.chars().collect()).collect();
        let tiles = [tile("\"#\" A edges"), tile("\"o\" B")];
        let all = cells(10.0, &rows, &tiles).unwrap();
        let at = |x: usize, y: usize| {
            let place = ((x as f32 + 0.5) * 10.0, (y as f32 + 0.5) * -10.0);
            all.iter().find(|c| (c.x, c.y) == place).unwrap().frame
        };
        assert_eq!([at(0, 0), at(1, 1), at(2, 2)], [Some([0.0, 0.0]), Some([1.0, 1.0]), Some([2.0, 2.0])]);
        assert_eq!([at(1, 0), at(0, 2)], [Some([1.0, 0.0]), Some([0.0, 2.0])]);
        // One alone, and another berry next to it does not count.
        assert_eq!([at(5, 0), at(4, 1), at(5, 1)], [Some([3.0, 3.0]), Some([3.0, 3.0]), None]);
        assert_eq!(cells(1.0, &[vec!['#'], vec!['.', 'x']], &tiles), Err((1, 'x')));
    }
}
