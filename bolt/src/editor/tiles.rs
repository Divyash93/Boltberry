//! The painter for tile maps. A map stands in the script as rows of letters, and every stroke
//! changes these letters.

use super::panel::{FAR, Flow, ROW, share};
use super::*;
use boltberry_script::{Body, Grid, Landed, Tile, cells};

type Done = Result<(), String>;

/// A map gets at most this many tiles with one stroke.
const MOST: i64 = 1_000_000;

impl Draft {
    /// The letters that the game knows.
    pub fn tiles(&self) -> Vec<Tile> {
        self.find(None).map_or(Vec::new(), |p| p.1.tiles())
    }

    /// Writes down one map of the chosen level. With a number that is not there yet, it is new.
    pub fn paint_map(&mut self, i: usize, grid: &Grid) -> Done {
        self.change_scene(|scene, text| match scene.maps.get(i) {
            Some(_) => scene.write_map(text, i, grid),
            None => scene.add_map(text, grid),
        })
    }

    pub fn add_tile(&mut self, tile: &Tile) -> Done {
        Tile::check_letter(tile.letter)?;
        if self.tiles().iter().any(|t| t.letter == tile.letter) {
            return Err(format!("There is already a tile \"{}\"", tile.letter));
        }
        let (path, game) = self.part(None)?;
        self.with(&path, |text| game.add_setting(text, "tile", &tile.text()))
    }

    /// The same letter looks different or is another berry from now on.
    pub fn change_tile(&mut self, tile: &Tile) -> Done {
        let (path, game) = self.part(None)?;
        let same = |s: &&(String, String)| s.0 == "tile" && Tile::from_text(&s.1).is_some_and(|t| t.letter == tile.letter);
        let old = game.settings.iter().find(same).ok_or("This tile is gone")?;
        self.with(&path, |text| game.change_setting(text, "tile", &old.1, &tile.text()))
    }

    /// Takes a tile out of the game, and out of all maps.
    pub fn remove_tile(&mut self, letter: char) -> Done {
        let before = self.level.take();
        let mut done = Ok(());
        for level in self.levels().into_iter().map(Some).chain([None]) {
            self.level = level;
            let count = self.scene().map_or(0, |s| s.1.maps.len());
            // The last one first: a map that becomes empty goes away.
            for i in (0..count).rev() {
                let Some(mut grid) = self.scene().and_then(|s| s.1.maps.get(i).cloned()) else { continue };
                let mut all = Vec::new();
                for (y, row) in grid.rows.iter().enumerate() {
                    all.extend(row.iter().enumerate().filter(|c| *c.1 == letter).map(|(x, _)| [x as i32, y as i32]));
                }
                if !all.is_empty() {
                    grid.paint(&all, None);
                    grid.trim();
                    done = done.and(self.paint_map(i, &grid));
                }
            }
        }
        self.level = before;
        done?;
        let (path, game) = self.part(None)?;
        let mine = |s: &str| Tile::from_text(s).is_some_and(|t| t.letter == letter);
        self.with(&path, |text| game.drop_settings(text, "tile", mine))
    }
}

/// A letter that no tile has. It fits the berry if possible, so the rows can be read.
fn free_letter(tiles: &[Tile], berry: &str, solid: bool) -> Option<char> {
    let first = if solid { "#=" } else { "" };
    let name = berry.to_lowercase() + &berry.to_uppercase();
    let more = ('a'..='z').chain('A'..='Z').chain('0'..='9').chain("#=+*-~^%@&$!?/<>|:;,_".chars());
    let all = first.chars().chain(name.chars().filter(|c| *c != '_')).chain(more);
    all.into_iter().find(|c| Tile::check_letter(*c).is_ok() && tiles.iter().all(|t| t.letter != *c))
}

/// All squares on the way from one to another.
fn way(a: [i32; 2], b: [i32; 2]) -> Vec<[i32; 2]> {
    let far = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
    let on = |i: i32, side: usize| a[side] + ((b[side] - a[side]) as f32 * i as f32 / far.max(1) as f32).round() as i32;
    (0..=far).map(|i| [on(i, 0), on(i, 1)]).collect()
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Tool {
    #[default]
    Brush,
    Eraser,
    Area,
    Fill,
    Pick,
}

const TOOLS: [(Tool, Sign, char, &str); 5] = [
    (Tool::Brush, Sign::Brush, 'b', "Brush (B). Shift erases"),
    (Tool::Eraser, Sign::Eraser, 'e', "Eraser (E)"),
    (Tool::Area, Sign::Area, 'r', "Rectangle (R): drag from corner to corner. Shift erases"),
    (Tool::Fill, Sign::Fill, 'f', "Fill (F): everything that hangs together. Shift erases"),
    (Tool::Pick, Sign::Pick, 'p', "Pick (P): click a tile in the map to paint with it"),
];

/// A mouse button that is held down on the map. Places are in the world, because the map can
/// grow to the left and to the top.
struct Stroke {
    before: Grid,
    from: Vec2,
    last: Vec2,
    letter: Option<char>,
}

/// How a letter looks: its berry, all values, and where the picture is said.
struct Stamp {
    kind: usize,
    values: Vec<f32>,
    look: Option<[usize; 3]>,
}

/// One tile in the world: which stamp, its place, and its picture.
type Mark = (usize, Vec2, [f32; 2]);

#[derive(Default)]
pub struct Painter {
    pub on: bool,
    tool: Tool,
    letter: Option<char>,
    /// Which map of the level. The number after the last one is a new map.
    pub map: usize,
    /// How big the squares of a new map are.
    size: f32,
    /// The map as it looks now, also while the mouse is still painting.
    grid: Grid,
    stroke: Option<Stroke>,
    /// Choosing the berry for a new tile.
    adding: bool,
    tiles: Vec<Tile>,
    stamps: Vec<Stamp>,
    /// Those of `grid`, those of the other maps here, and those that every level has.
    mine: Vec<Mark>,
    others: Vec<Mark>,
    always: Vec<Mark>,
}

impl Painter {
    fn marks<'a>(&self, grids: impl Iterator<Item = &'a Grid>) -> Vec<Mark> {
        let mut all = Vec::new();
        for grid in grids {
            let corner = Vec2::from(grid.at);
            // An unknown letter is a mistake that is shown elsewhere.
            let found = cells(grid.size, &grid.rows, &self.tiles).unwrap_or_default();
            all.extend(found.iter().map(|c| (c.tile, corner + Vec2::new(c.x, c.y), c.frame.unwrap_or_default())));
        }
        all
    }

    fn show_grid(&mut self) {
        self.mine = self.marks([&self.grid].into_iter());
    }
}

impl Editor {
    /// Takes over what the scripts say about tiles. `always` are the maps of the game's `start`.
    pub fn refresh_tiles(&mut self, always: &[Grid], always_lands: &[Landed]) {
        let game = self.outline.iter().find(|p| p.1.name.is_none());
        let tiles = game.map_or(Vec::new(), |p| p.1.tiles());
        let kinds = &self.program().kinds;
        let stamp = |t: &Tile| {
            let kind = kinds.iter().position(|k| k.name == t.berry)?;
            let columns = &kinds[kind].columns;
            let find = |name: &str| columns.iter().position(|c| c.0 == name);
            let look = if t.edges || t.frame.is_some() { Some([find("frame")?, find("row")?, find("animate")?]) } else { None };
            Some(Stamp { kind, values: columns.iter().map(|c| c.1).collect(), look })
        };
        let stamps: Option<Vec<Stamp>> = tiles.iter().map(stamp).collect();
        let maps = &self.scene.maps;
        let p = &mut self.painter;
        // Without all kinds nothing is shown, so the numbers still fit.
        (p.tiles, p.stamps) = stamps.map_or_else(Default::default, |s| (tiles, s));
        p.stroke = None;
        p.map = p.map.min(maps.len());
        if p.size == 0.0 {
            p.size = 32.0;
        }
        if p.letter.is_none_or(|l| p.tiles.iter().all(|t| t.letter != l)) {
            p.letter = p.tiles.first().map(|t| t.letter);
        }
        p.grid = maps.get(p.map).cloned().unwrap_or_else(|| Grid::new(p.size));
        p.show_grid();
        p.others = p.marks(maps.iter().enumerate().filter(|m| m.0 != p.map).map(|m| m.1));
        p.always = p.marks(always.iter());
        for land in self.scene.lands.clone() {
            self.show_land(&land, false);
        }
        for land in always_lands {
            self.show_land(land, true);
        }
    }

    /// Shows a map from Tiled behind what can be painted.
    fn show_land(&mut self, land: &Landed, always: bool) {
        let world = self.play.world.as_ref().unwrap();
        let program = world.program();
        let Some(shown) = program.shown.iter().find(|s| (&s.file, s.size) == (&land.file, land.size)) else { return };
        let corner = Vec2::from(land.at);
        let values = |kind: usize| program.kinds[kind].columns.iter().map(|c| c.1).collect::<Vec<f32>>();
        let p = &mut self.painter;
        let marks = if always { &mut p.always } else { &mut p.others };
        for group in &program.maps[shown.map].groups {
            marks.extend(group.places.iter().map(|[x, y, frame, row]| (p.stamps.len(), corner + Vec2::new(*x, *y), [*frame, *row])));
            p.stamps.push(Stamp { kind: group.kind, values: values(group.kind), look: group.look });
        }
        for (kind, [x, y, angle], frame) in &shown.things {
            let mut values = values(*kind);
            values[boltberry::ANGLE] = *angle;
            marks.push((p.stamps.len(), corner + Vec2::new(*x, *y), frame.unwrap_or_default()));
            let find = |name: &str| program.kinds[*kind].columns.iter().position(|c| c.0 == name);
            let look = frame.and_then(|_| Some([find("frame")?, find("row")?, find("animate")?]));
            p.stamps.push(Stamp { kind: *kind, values, look });
        }
    }

    pub fn choose_map(&mut self, i: usize) {
        if i >= self.scene.maps.len() {
            // Most maps of a game have the same squares.
            self.painter.size = self.painter.grid.size;
        }
        self.painter.map = i;
        self.refresh();
    }

    /// Opens or closes the painter.
    pub fn show_painter(&mut self, on: bool) {
        self.ui.leave_field();
        self.painter.on = on;
        (self.brush, self.selected, self.asking) = (None, Vec::new(), None);
        self.painter.adding = false;
        self.message.clear();
    }

    /// Draws the maps into the world. Those of the game's `start` are faint on the page of a level.
    pub fn draw_tiles(&mut self, engine: &mut Engine, eye: Eye) {
        let p = &mut self.painter;
        let world = self.play.world.as_ref().unwrap();
        let far = eye.window * 0.5 / eye.zoom;
        for (marks, faint) in [(&p.always, true), (&p.others, false), (&p.mine, false)] {
            for &(tile, place, [frame, row]) in marks {
                let stamp = &mut p.stamps[tile];
                let info = &world.program().kinds[stamp.kind];
                // Only what can be seen. Turned ones stick out a bit.
                let half = Vec2::splat(Vec2::from(info.size).abs().element_sum() * 0.5);
                if (place - eye.center).abs().cmpgt(far + half).any() {
                    continue;
                }
                let [x, y] = info.place();
                (stamp.values[x], stamp.values[y]) = (place.x, place.y);
                if let Some([f, r, animate]) = stamp.look {
                    (stamp.values[f], stamp.values[r], stamp.values[animate]) = (frame, row, 0.0);
                }
                let table = engine.berries.table_mut(world.kinds()[stamp.kind]);
                let at = table.add_values(&stamp.values);
                table.put_middles(at..at + 1);
                if faint {
                    let [r, g, b, a] = info.color;
                    table.looks_mut()[at].color = [r, g, b, a / 7];
                }
            }
        }
    }

    /// Size and corner of the squares that are painted on, and the frame around the square under
    /// the mouse or around the rectangle.
    pub fn painter_squares(&self, eye: Eye) -> Option<(f32, Vec2, Option<(Vec2, Vec2)>)> {
        let p = &self.painter;
        if !p.on {
            return None;
        }
        let size = p.grid.size;
        let mouse = eye.world(self.ui.mouse * self.ui.scale);
        let middle = |at: Vec2| Vec2::from(p.grid.middle(p.grid.cell(at.x, at.y)));
        let to = middle(mouse);
        let from = p.stroke.as_ref().filter(|_| p.tool == Tool::Area).map_or(to, |s| middle(s.from));
        let shows = self.work_area().has(self.ui.mouse) || p.stroke.is_some();
        let frame = shows.then(|| ((from + to) * 0.5, (from - to).abs() * 0.5 + size * 0.5));
        Some((size, Vec2::from(p.grid.at), frame))
    }

    /// The box around the whole map: its middle and half its size.
    pub fn painter_edge(&self) -> Option<(Vec2, Vec2)> {
        let grid = &self.painter.grid;
        let [wide, high] = grid.sides().map(|n| n as f32 * grid.size);
        let half = Vec2::new(wide, high) * 0.5;
        (self.painter.on && wide > 0.0).then(|| (Vec2::from(grid.at) + Vec2::new(half.x, -half.y), half))
    }

    /// The mouse on the map. `point` is its place in the world.
    pub fn use_painter(&mut self, engine: &mut Engine, inside: bool, point: Vec2) {
        let p = &mut self.painter;
        let cell = p.grid.cell(point.x, point.y);
        if self.ui.press.is_some() && inside && self.broken.is_none() {
            self.ui.leave_field();
            self.message.clear();
            let erase = p.tool == Tool::Eraser || self.ui.held.shift;
            if p.tool == Tool::Pick {
                match p.grid.get(cell) {
                    Some(letter) => (p.letter, p.tool) = (Some(letter), Tool::Brush),
                    None => self.message = "There is no tile here in this map".into(),
                }
                return;
            }
            if !erase && p.letter.is_none() {
                p.adding = true;
                self.message = "First choose a berry for your first tile, on the right side".into();
                return;
            }
            let letter = p.letter.filter(|_| !erase);
            p.stroke = Some(Stroke { before: p.grid.clone(), from: point, last: point, letter });
            self.hold = Hold::Tiles;
            let fits = if p.tool == Tool::Fill {
                let all = p.grid.region(cell);
                if all.is_empty() {
                    self.message = "Fill works inside of the map. Draw a line around the place first, or use the rectangle".into();
                }
                p.grid.paint(&all, letter)
            } else {
                p.grid.paint(&[cell], letter)
            };
            self.after_paint(fits);
        }
        let p = &mut self.painter;
        let Some(stroke) = &mut p.stroke else { return };
        if self.ui.down && p.tool != Tool::Fill {
            let last = p.grid.cell(stroke.last.x, stroke.last.y);
            let cell = p.grid.cell(point.x, point.y);
            if cell != last {
                stroke.last = point;
                let fits = if p.tool == Tool::Area {
                    let from = stroke.before.cell(stroke.from.x, stroke.from.y);
                    let to = stroke.before.cell(point.x, point.y);
                    let (low, high) = ([from[0].min(to[0]), from[1].min(to[1])], [from[0].max(to[0]), from[1].max(to[1])]);
                    let few = (high[0] - low[0] + 1) as i64 * (high[1] - low[1] + 1) as i64 <= MOST;
                    p.grid = stroke.before.clone();
                    let mut all = Vec::new();
                    if few {
                        (low[1]..=high[1]).for_each(|y| all.extend((low[0]..=high[0]).map(|x| [x, y])));
                    }
                    few && p.grid.paint(&all, stroke.letter)
                } else {
                    p.grid.paint(&way(last, cell), stroke.letter)
                };
                self.after_paint(fits);
            }
        }
        if !self.ui.down {
            let p = &mut self.painter;
            let Some(stroke) = p.stroke.take() else { return };
            self.hold = Hold::Nothing;
            if stroke.letter.is_none() {
                p.grid.trim();
            }
            let (i, grid) = (p.map, p.grid.clone());
            if grid.rows != stroke.before.rows || grid.at != stroke.before.at {
                let [wide, high] = grid.sides();
                self.apply(engine, "", &format!("The map is {wide} x {high} squares now"), false, |d| d.paint_map(i, &grid));
            }
            self.refresh();
        }
    }

    fn after_paint(&mut self, fits: bool) {
        if !fits {
            self.message = "A map can not be that big. Make a second one, or use bigger squares".into();
        }
        self.painter.show_grid();
    }

    pub fn painter_keys(&mut self) {
        for press in std::mem::take(&mut self.ui.presses) {
            if !self.ui.held.ctrl
                && let Some(tool) = TOOLS.iter().find(|t| Some(t.2) == press.letter)
            {
                self.painter.tool = tool.0;
            } else if let Some(what @ (Does::Paint | Does::Grid | Does::Snap)) = self.desk.keys.of(&press, self.ui.held) {
                self.tool_key(what);
            }
        }
    }

    /// One picture of a berry: which frame, and in which line.
    fn frame_icon(&self, kind: usize, [frame, row]: [f32; 2]) -> Option<Icon> {
        let mut icon = self.icon(kind)?;
        let info = &self.program().kinds[kind];
        if let (boltberry_script::Picture::File(i), Some([across, _])) = (info.picture, info.frames) {
            let parts = &self.play.pictures.files.get(i)?.frames.parts;
            icon.uv = *parts.get(row.max(0.0) as usize * across as usize + frame.max(0.0) as usize)?;
        }
        Some(icon)
    }

    /// The right side while the painter is open.
    pub(super) fn painter_panel(&mut self, f: &mut Flow) {
        let r = f.row(ROW);
        self.ui.strong("Tile map", r.at.x, r.middle().y, 12.0, TEXT, Align::Left);
        let done = Rect::new(r.end().x - 46.0, r.at.y, 46.0, r.size.y);
        if self.ui.over(done) {
            self.hint = "Close the painter (Esc)".into();
        }
        if self.ui.button(done, "Done", Style::Plain) {
            self.later(|e, _| e.show_painter(false));
        }
        let r = f.row(22.0);
        for (i, (tool, sign, _, help)) in TOOLS.into_iter().enumerate() {
            let r = r.column(i, TOOLS.len());
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if self.ui.sign_button(r, Some(sign), "", if self.painter.tool == tool { Style::On } else { Style::Plain }) {
                self.painter.tool = tool;
            }
        }

        f.title(&mut self.ui, Sign::Tiles, "Tiles");
        self.tile_list(f);
        self.map_part(f);
    }

    fn tile_list(&mut self, f: &mut Flow) {
        const CELL: f32 = 33.2;
        let tiles = self.painter.tiles.clone();
        let across = (f.wide / CELL) as usize;
        let start = f.y;
        let place = |i: usize| Rect::new(f.x + (i % across) as f32 * CELL, start + (i / across) as f32 * CELL, CELL - 5.0, CELL - 5.0);
        for (i, tile) in tiles.iter().enumerate() {
            let (r, kind) = (place(i), self.painter.stamps[i].kind);
            let mine = self.painter.letter == Some(tile.letter);
            let over = self.ui.over(r);
            self.ui.framed(r, if mine { LEMON_DEEP } else { DEEP }, if mine { LEMON } else if over { LIT } else { LINE });
            let color = self.program().kinds[kind].color;
            // A tile with edges shows the one that stands alone.
            let frame = if tile.edges { [3.0, 3.0] } else { tile.frame.unwrap_or_default() };
            match self.frame_icon(kind, frame) {
                Some(icon) => self.ui.icon(r.shrink(5.0), icon, color),
                None => self.ui.text("Aa", r.middle().x, r.middle().y, 12.0, color, Align::Center),
            }
            if over {
                self.hint = format!("{} is \"{}\" in the script", tile.berry, tile.letter);
            }
            if self.ui.pressed(r) {
                (self.painter.letter, self.painter.adding) = (Some(tile.letter), false);
                if matches!(self.painter.tool, Tool::Eraser | Tool::Pick) {
                    self.painter.tool = Tool::Brush;
                }
            }
        }
        let r = place(tiles.len());
        if self.ui.over(r) {
            self.hint = "A new tile".into();
        }
        if self.ui.sign_button(r, Some(Sign::Plus), "", if self.painter.adding { Style::On } else { Style::Plain }) {
            self.painter.adding = !self.painter.adding;
        }
        f.y = start + (tiles.len() + 1).div_ceil(across) as f32 * CELL + 2.0;

        if self.painter.adding || tiles.is_empty() {
            f.note(&mut self.ui, "Every tile is a berry. Which one?");
            let kinds: Vec<(String, bool, f32)> = {
                let all = self.program().kinds.iter().filter(|k| k.text.is_none() && !k.built_in);
                all.map(|k| (k.name.clone(), k.body == Body::Solid, k.size[0].abs().max(k.size[1].abs()))).collect()
            };
            if kinds.is_empty() {
                f.note(&mut self.ui, "There is no berry yet. Make one first, with + on the left side.");
            }
            for pair in kinds.chunks(2) {
                let r = f.row(ROW);
                for (i, (berry, solid, big)) in pair.iter().enumerate() {
                    if self.ui.button(r.column(i, 2), berry, Style::Plain) {
                        let (berry, solid, big) = (berry.clone(), *solid, *big);
                        self.later(move |e, g| e.new_tile(g, berry, solid, big));
                    }
                }
            }
            return;
        }
        let Some(i) = tiles.iter().position(|t| Some(t.letter) == self.painter.letter) else { return };
        self.tile_part(f, &tiles[i], self.painter.stamps[i].kind);
    }

    fn new_tile(&mut self, engine: &mut Engine, berry: String, solid: bool, big: f32) {
        let Some(letter) = free_letter(&self.painter.tiles, &berry, solid) else {
            self.message = "There are no letters left".into();
            return;
        };
        let first = self.painter.tiles.is_empty() && self.painter.map == self.scene.maps.len();
        let tile = Tile { letter, berry, frame: None, edges: false };
        let message = format!("tile {}. Now paint with it", tile.text());
        if self.apply(engine, "", &message, true, |d| d.add_tile(&tile)) {
            (self.painter.letter, self.painter.adding, self.painter.tool) = (Some(letter), false, Tool::Brush);
            if first {
                // The first squares are as big as the first tile.
                self.painter.size = big.round().clamp(1.0, 4096.0);
                self.refresh();
            }
        }
    }

    /// What can be changed about the chosen tile.
    fn tile_part(&mut self, f: &mut Flow, tile: &Tile, kind: usize) {
        let info = self.program().kinds[kind].clone();
        let change = |e: &mut Editor, message: &str, new: Tile| e.change("", message.into(), move |d| d.change_tile(&new));
        if let Some([across, down]) = info.frames {
            // Which picture it shows.
            let ways = [
                ("Moving", tile.frame.is_none() && !tile.edges, "It is animated like every other berry of this kind"),
                ("One picture", tile.frame.is_some(), "Always the same frame of its picture"),
                ("Edges", tile.edges, "The picture is chosen by the tiles around it. It needs 4 lines of 4 frames"),
            ];
            let count = if [across, down] == [4, 4] { 3 } else { 2 };
            let places = share(&self.ui, f.row(ROW), &ways.map(|w| w.0)[..count]);
            for (i, (r, (word, on, help))) in places.into_iter().zip(ways).enumerate() {
                if self.ui.over(r) {
                    self.hint = help.into();
                }
                if self.ui.button(r, word, if on { Style::On } else { Style::Plain }) && !on {
                    change(self, help, Tile { frame: (i == 1).then_some([0.0; 2]), edges: i == 2, ..tile.clone() });
                }
            }
            if let Some(now) = tile.frame {
                const CELL: f32 = 23.5;
                let in_line = (f.wide / CELL) as usize;
                // More would be too small to choose from. The script can say any number.
                let count = (across * down).min(180) as usize;
                let start = f.y;
                for i in 0..count {
                    let r = Rect::new(f.x + (i % in_line) as f32 * CELL, start + (i / in_line) as f32 * CELL, CELL - 3.0, CELL - 3.0);
                    let to = [(i as u32 % across) as f32, (i as u32 / across) as f32];
                    let over = self.ui.over(r);
                    self.ui.framed(r, DEEP, if to == now { LEMON } else if over { LIT } else { LINE });
                    if let Some(icon) = self.frame_icon(kind, to) {
                        self.ui.icon(r.shrink(2.0), icon, info.color);
                    }
                    if self.ui.pressed(r) && to != now {
                        change(self, "This tile shows another picture now", Tile { frame: Some(to), ..tile.clone() });
                    }
                }
                f.y = start + count.div_ceil(in_line) as f32 * CELL + FAR;
            }
        }
        let size = self.painter.grid.size;
        let [w, h] = info.size.map(f32::abs);
        if w.max(h) != size {
            f.note(&mut self.ui, &format!("{} is {} big, and the squares are {}.", info.name, number_text(w.max(h)), number_text(size)));
            if self.ui.button(f.row(ROW), &format!("Make {} {} big", info.name, number_text(size)), Style::Plain) {
                let (berry, to) = (info.name.clone(), number_text(size));
                let to = if w == h { to } else { format!("{to} {to}") };
                self.change("", format!("{berry} fits into the squares now"), move |d| d.put(Some(&berry), "size", Some(&to)));
            }
        }
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = "Takes it out of all maps too. The berry stays. Ctrl+Z brings it back".into();
        }
        if self.ui.sign_button(r, Some(Sign::Trash), &format!("Remove tile {}", info.name), Style::Plain) {
            let letter = tile.letter;
            self.change("", "The tile is gone. Ctrl+Z brings it back".into(), move |d| d.remove_tile(letter));
        }
    }

    fn map_part(&mut self, f: &mut Flow) {
        f.title(&mut self.ui, Sign::Grid, "Maps");
        let sides: Vec<[usize; 2]> = self.scene.maps.iter().map(Grid::sides).collect();
        for (i, [wide, high]) in sides.iter().enumerate() {
            if self.ui.row(f.row(ROW), None, &format!("Map {}: {wide} x {high}", i + 1), self.painter.map == i) {
                self.later(move |e, _| e.choose_map(i));
            }
        }
        self.lands_part(f);
        let new = self.painter.map == sides.len();
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = "Another map in this level, for example behind the first one. Paint where it should be".into();
        }
        if self.ui.sign_button(r, Some(Sign::Plus), "New map", if new { Style::On } else { Style::Plain }) {
            self.later(move |e, _| e.choose_map(usize::MAX));
        }
        let grid = self.painter.grid.clone();
        let r = f.named(&mut self.ui, "Squares");
        if self.ui.over(r) {
            self.hint = "How big one square is".into();
        }
        if let Some(size) = self.ui.number("map squares", r, grid.size, 1.0, false) {
            let size = size.clamp(1.0, 4096.0);
            self.painter.size = size;
            self.change_map("map squares", "The squares have another size", grid.with(size, grid.at));
        }
        if new {
            f.note(&mut self.ui, "This map is empty. Paint in the scene, and it begins there.");
            return;
        }
        let r = f.named(&mut self.ui, "Corner");
        if self.ui.over(r) {
            self.hint = "The place of its top left corner. This moves the whole map".into();
        }
        for i in 0..2 {
            if let Some(to) = self.ui.number(&format!("map place {i}"), r.column(i, 2), grid.at[i], grid.size, false) {
                let mut at = grid.at;
                at[i] = to;
                self.change_map("map place", "The whole map moved", grid.with(grid.size, at));
            }
        }
        if self.ui.sign_button(f.row(ROW), Some(Sign::Trash), "Delete map", Style::Plain) {
            self.change_map("", "The map is gone. Ctrl+Z brings it back", Grid::new(grid.size));
        }
    }

    /// The maps from Tiled in this level.
    fn lands_part(&mut self, f: &mut Flow) {
        for (i, land) in self.scene.lands.clone().into_iter().enumerate() {
            let name = land.file.rsplit('/').next().unwrap_or(&land.file);
            let (r, gone) = f.with_cross(&mut self.ui, name, true);
            if gone {
                self.change("", "The map is gone. Ctrl+Z brings it back".into(), move |d| d.change_scene(|s, text| s.change_land(text, i, None)));
            }
            if self.ui.sign_button(r, Some(Sign::Tiles), "Open in Tiled", Style::Plain) {
                self.open_outside(&land.file);
            }
            let r = f.named(&mut self.ui, "Squares");
            if self.ui.over(r) {
                self.hint = "How big one square is here. Without a number it is as in Tiled".into();
            }
            let own = self.play.album.square_of(&self.folder().join(&land.file)).unwrap_or(32.0);
            if let Some(size) = self.ui.number(&format!("land squares {i}"), r, land.size.unwrap_or(own), 1.0, land.size.is_none()) {
                let size = Some(size.clamp(1.0, 4096.0)).filter(|s| *s != own);
                self.change("land squares", "The squares have another size".into(), move |d| d.change_scene(|s, text| s.change_land(text, i, Some((size, land.at)))));
            }
            let r = f.named(&mut self.ui, "Corner");
            for side in 0..2 {
                if let Some(to) = self.ui.number(&format!("land place {i} {side}"), r.column(side, 2), land.at[side], land.size.unwrap_or(own), false) {
                    let mut at = land.at;
                    at[side] = to;
                    self.change("land place", "The whole map moved".into(), move |d| d.change_scene(|s, text| s.change_land(text, i, Some((land.size, at)))));
                }
            }
        }
    }

    /// Changes something about the whole map. A new one is not in the script yet.
    fn change_map(&mut self, group: &'static str, message: &'static str, to: Grid) {
        let i = self.painter.map;
        self.later(move |e, g| {
            if i < e.scene.maps.len() {
                e.apply(g, group, message, false, |d| d.paint_map(i, &to));
            } else {
                e.refresh();
            }
        });
    }
}

/// True if the letters of these two are the same everywhere.
pub fn same_maps(a: &[Grid], b: &[Grid]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.looks_like(b))
}

/// The letters of a map without what is empty, for tests and messages.
#[cfg(test)]
fn count(grid: &Grid) -> usize {
    grid.rows.iter().flatten().filter(|c| !boltberry_script::EMPTY.contains(c)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use boltberry_script::Program;

    const TEXT: &str = "game\n  tile \"#\" Wall # hard\n\nlevel One\n\nberry Wall\n  solid\n\nberry Door\n  picture \"d.png\"\n  frames 4 4\n";

    fn draft(text: &str) -> Draft {
        Draft { place: "a.berry".into(), texts: [(PathBuf::from("a.berry"), text.to_string())].into(), level: None }
    }

    fn text(d: &Draft) -> String {
        let text = d.texts.values().next().unwrap().clone();
        if let Err(e) = Program::new(&[&text]) {
            panic!("{}: {}\n{text}", e.at.line, e.message);
        }
        text
    }

    #[test]
    fn tiles_are_made_changed_and_removed() {
        let mut d = draft(TEXT);
        assert_eq!(free_letter(&d.tiles(), "Wall", true), Some('='));
        assert_eq!(free_letter(&d.tiles(), "Door", false), Some('d'));
        d.add_tile(&Tile::from_text("\"d\" Door").unwrap()).unwrap();
        assert!(d.add_tile(&Tile::from_text("\"d\" Wall").unwrap()).is_err());
        d.change_tile(&Tile::from_text("\"d\" Door edges").unwrap()).unwrap();
        assert!(text(&d).contains("Wall # hard\n  tile \"d\" Door edges\n"));
        // Painted at the start and in a level.
        for level in [None, Some("One".to_string())] {
            d.level = level;
            let mut grid = Grid::new(16.0);
            assert!(grid.paint(&[[0, 0], [1, 0]], Some('d')) && grid.paint(&[[1, 1]], Some('#')));
            d.paint_map(0, &grid).unwrap();
            assert_eq!(count(&d.scene().unwrap().1.maps[0]), 3);
        }
        text(&d);
        d.remove_tile('#').unwrap();
        assert_eq!(d.level.as_deref(), Some("One"));
        assert_eq!(text(&d).matches("\"dd\"").count(), 2);
        // With its berry a tile goes too, and an empty map with it.
        d.remove_berry("Door").unwrap();
        assert!(!text(&d).contains("tile") && !text(&d).contains("map") && !text(&d).contains("start"));
        assert_eq!(d.level.as_deref(), Some("One"));
    }

    #[test]
    fn letters_never_run_into_each_other() {
        let mut tiles = Vec::new();
        while let Some(letter) = free_letter(&tiles, "My_Öl", false) {
            tiles.push(Tile { letter, berry: "A".into(), frame: None, edges: false });
        }
        assert!(tiles.len() > 70);
        // Every letter can be written and read again.
        let row: String = tiles.iter().map(|t| t.letter).collect();
        let lines: String = tiles.iter().map(|t| format!("  tile {}\n", t.text())).collect();
        text(&draft(&format!("game\n{lines}  start\n    map 8\n      \"{row}\"\nberry A\n")));
    }

    #[test]
    fn a_fast_stroke_has_no_holes() {
        assert_eq!(way([0, 0], [0, 0]), [[0, 0]]);
        let all = way([2, 1], [-3, 4]);
        assert!(all[0] == [2, 1] && *all.last().unwrap() == [-3, 4]);
        assert!(all.windows(2).all(|p| (p[0][0] - p[1][0]).abs() <= 1 && (p[0][1] - p[1][1]).abs() <= 1));
    }
}
