//! The picture that is drawn on: all tools, all changes to its frames, and undo.
//! Knows nothing about windows or files, so all of it can be tested.

use boltberry::Picture;

pub type Rgba = [u8; 4];
pub const CLEAR: Rgba = [0; 4];

/// More than this is not kept for undo. The oldest steps go first.
const MOST_BYTES: usize = 200 << 20;
/// The same as the engine can show.
const LARGEST: u32 = 8192;

/// A part of a frame or of the whole picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub at: [i32; 2],
    pub size: [i32; 2],
}

impl Cut {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { at: [x, y], size: [w, h] }
    }

    /// From one corner to another. Both belong to it.
    pub fn corners(a: [i32; 2], b: [i32; 2]) -> Self {
        let low = [a[0].min(b[0]), a[1].min(b[1])];
        Self { at: low, size: [(a[0] - b[0]).abs() + 1, (a[1] - b[1]).abs() + 1] }
    }

    fn end(&self) -> [i32; 2] {
        [self.at[0] + self.size[0], self.at[1] + self.size[1]]
    }

    pub fn has(&self, [x, y]: [i32; 2]) -> bool {
        let end = self.end();
        x >= self.at[0] && y >= self.at[1] && x < end[0] && y < end[1]
    }

    /// The part that both have. Its size is 0 if there is none.
    pub fn inside(&self, other: Cut) -> Self {
        let at = [0, 1].map(|i| self.at[i].max(other.at[i]));
        let size = [0, 1].map(|i| (self.end()[i].min(other.end()[i]) - at[i]).max(0));
        Self { at, size }
    }

    pub fn is_empty(&self) -> bool {
        self.size[0] <= 0 || self.size[1] <= 0
    }

    fn both(&self, other: Cut) -> Self {
        let at = [0, 1].map(|i| self.at[i].min(other.at[i]));
        let size = [0, 1].map(|i| self.end()[i].max(other.end()[i]) - at[i]);
        Self { at, size }
    }

    fn grow(old: &mut Option<Cut>, new: Cut) {
        *old = Some(old.map_or(new, |o| o.both(new)));
    }
}

/// Pixels that were taken out of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub size: [i32; 2],
    pub pixels: Vec<Rgba>,
}

impl Block {
    fn at(&self, x: i32, y: i32) -> Rgba {
        self.pixels[(y * self.size[0] + x) as usize]
    }

    fn turn(&self, from: impl Fn(i32, i32) -> [i32; 2]) -> Self {
        let [w, h] = self.size;
        let pixels = (0..w * h).map(|i| from(i % w, i / w)).map(|[x, y]| self.at(x, y)).collect();
        Self { size: self.size, pixels }
    }

    /// Left becomes right, or top becomes bottom.
    pub fn flipped(&self, sideways: bool) -> Self {
        let [w, h] = self.size;
        self.turn(|x, y| if sideways { [w - 1 - x, y] } else { [x, h - 1 - y] })
    }
}

fn block_of(p: &Picture, cut: Cut) -> Block {
    let mut pixels = Vec::with_capacity((cut.size[0] * cut.size[1]).max(0) as usize);
    for y in cut.at[1]..cut.end()[1] {
        let from = (y as usize * p.width as usize + cut.at[0] as usize) * 4;
        pixels.extend(p.rgba[from..from + cut.size[0] as usize * 4].chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]]));
    }
    Block { size: cut.size, pixels }
}

fn put_block(p: &mut Picture, [x, y]: [i32; 2], block: &Block) {
    for (i, row) in block.pixels.chunks_exact(block.size[0].max(1) as usize).enumerate() {
        let to = ((y as usize + i) * p.width as usize + x as usize) * 4;
        p.rgba[to..to + row.len() * 4].copy_from_slice(row.as_flattened());
    }
}

/// A picture and how many frames it has: side by side, and lines of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub picture: Picture,
    pub frames: [u32; 2],
}

impl Sheet {
    /// A new one that is see-through everywhere.
    pub fn empty(cell: [u32; 2], frames: [u32; 2]) -> Result<Self, String> {
        let [width, height] = [0, 1].map(|i| cell[i].saturating_mul(frames[i]));
        if width == 0 || height == 0 {
            return Err("A picture needs at least 1 pixel and 1 frame".into());
        }
        if width > LARGEST || height > LARGEST {
            return Err(format!("That is {width} x {height} pixels together. The most is {LARGEST} x {LARGEST}"));
        }
        Ok(Self { picture: Picture { width, height, rgba: vec![0; (width * height * 4) as usize] }, frames })
    }

    pub fn cell(&self) -> [i32; 2] {
        [(self.picture.width / self.frames[0]).max(1) as i32, (self.picture.height / self.frames[1]).max(1) as i32]
    }

    pub fn count(&self) -> usize {
        (self.frames[0] * self.frames[1]) as usize
    }

    /// Where a frame is in the picture.
    pub fn place(&self, frame: usize) -> Cut {
        let [w, h] = self.cell();
        let across = self.frames[0] as usize;
        Cut::new((frame % across) as i32 * w, (frame / across) as i32 * h, w, h)
    }

    pub fn is_empty(&self, frame: usize) -> bool {
        block_of(&self.picture, self.place(frame)).pixels.iter().all(|p| p[3] == 0)
    }

    /// The same frames, in a picture with more or fewer of them. `from` says for each new frame
    /// which old one it is.
    fn sorted(&self, frames: [u32; 2], from: impl Fn(usize) -> Option<usize>) -> Result<Self, String> {
        let mut new = Self::empty(self.cell().map(|s| s as u32), frames)?;
        for i in 0..new.count() {
            if let Some(old) = from(i).filter(|o| *o < self.count()) {
                let block = block_of(&self.picture, self.place(old));
                let to = new.place(i).at;
                put_block(&mut new.picture, to, &block);
            }
        }
        Ok(new)
    }

    /// One more empty frame at the end, or a line of them. All others keep their number, so
    /// nothing in the scripts changes its meaning. Also says which one is new.
    pub fn with_more(&self) -> Result<(Self, usize), String> {
        let [across, down] = self.frames;
        let frames = if down == 1 { [across + 1, 1] } else { [across, down + 1] };
        Ok((self.sorted(frames, Some)?, self.count()))
    }

    /// The same frame once more, behind all others.
    pub fn with_copy(&self, frame: usize) -> Result<(Self, usize), String> {
        // A line of frames can have free places at its end.
        let used = (0..self.count()).rev().find(|i| !self.is_empty(*i)).map_or(0, |i| i + 1);
        let free = self.frames[1] > 1 && used < self.count() && used > frame;
        let (mut new, to) = if free { (self.clone(), used) } else { self.with_more()? };
        let block = block_of(&self.picture, self.place(frame));
        let place = new.place(to).at;
        put_block(&mut new.picture, place, &block);
        Ok((new, to))
    }

    /// Without one frame. Also says which number every old frame has now.
    /// In a picture with many lines only the frames behind it in its own line move.
    pub fn without(&self, frame: usize) -> Result<(Self, Vec<Option<u32>>), String> {
        let [across, down] = self.frames;
        if self.count() < 2 {
            return Err("This is the only frame. Del makes it empty".into());
        }
        let in_line = |i: usize| i / across as usize == frame / across as usize;
        let moves = |i: usize| i > frame && (down == 1 || across == 1 || in_line(i));
        let new_place = |i: usize| (i != frame).then_some((i - moves(i) as usize) as u32);
        let places: Vec<Option<u32>> = (0..self.count()).map(new_place).collect();
        let frames = match (across, down) {
            (_, 1) => [across - 1, 1],
            (1, _) => [1, down - 1],
            _ => self.frames,
        };
        let mut new = self.sorted(frames, |i| places.iter().position(|p| *p == Some(i as u32)))?;
        let last = new.frames[1] as usize - 1;
        let line = across as usize;
        if across > 1 && down > 1 && frame / line == last && (last * line..new.count()).all(|i| new.is_empty(i)) {
            new = new.sorted([across, down - 1], Some)?;
        }
        Ok((new, places))
    }
}

enum Change {
    /// Only the scripts changed. It is remembered here to undo everything in the right order.
    Nothing,
    Part { at: [i32; 2], before: Block, after: Block },
    Whole { before: Sheet, after: Sheet },
}

struct Step {
    change: Change,
    /// The frame that was drawn on.
    frame: usize,
    /// The scripts changed together with it.
    script: bool,
}

impl Step {
    fn bytes(&self) -> usize {
        match &self.change {
            Change::Nothing => 0,
            Change::Part { before, after, .. } => (before.pixels.len() + after.pixels.len()) * 4,
            Change::Whole { before, after } => before.picture.rgba.len() + after.picture.rgba.len(),
        }
    }
}

/// What was undone, so that the scripts and the file can follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Went {
    pub script: bool,
    pub whole: bool,
}

/// How the tools paint.
#[derive(Clone, Copy)]
pub struct Brush {
    pub size: i32,
    pub color: Rgba,
    /// Paints the same on the other side too.
    pub mirror: bool,
}

/// All pixels on the way from one to another.
fn way(a: [i32; 2], b: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    let far = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
    let on = move |i: i32, side: usize| a[side] + ((b[side] - a[side]) as f32 * i as f32 / far.max(1) as f32).round() as i32;
    (0..=far).map(move |i| [on(i, 0), on(i, 1)])
}

pub struct Canvas {
    pub sheet: Sheet,
    /// The frame that is drawn on.
    pub frame: usize,
    /// How the frame was before this stroke, and what the stroke changed.
    before: Option<Block>,
    touched: Option<Cut>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// What the graphics card does not know yet, as a part of the whole picture.
    dirty: Option<Cut>,
    /// The picture has another size, so the card needs all of it.
    pub fresh: bool,
    /// Changed since it was saved.
    pub unsaved: bool,
}

impl Canvas {
    pub fn new(sheet: Sheet) -> Self {
        Self {
            sheet,
            frame: 0,
            before: None,
            touched: None,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: None,
            fresh: true,
            unsaved: false,
        }
    }

    pub fn cell(&self) -> [i32; 2] {
        self.sheet.cell()
    }

    /// The whole frame.
    pub fn all(&self) -> Cut {
        Cut { at: [0, 0], size: self.cell() }
    }

    fn index(&self, [x, y]: [i32; 2]) -> Option<usize> {
        if !self.all().has([x, y]) {
            return None;
        }
        let [left, top] = self.sheet.place(self.frame).at;
        Some(((top + y) as usize * self.sheet.picture.width as usize + (left + x) as usize) * 4)
    }

    pub fn get(&self, at: [i32; 2]) -> Option<Rgba> {
        let i = self.index(at)?;
        self.sheet.picture.rgba[i..i + 4].try_into().ok()
    }

    fn set(&mut self, at: [i32; 2], color: Rgba) {
        let Some(i) = self.index(at) else { return };
        let pixel = &mut self.sheet.picture.rgba[i..i + 4];
        if *pixel != color {
            pixel.copy_from_slice(&color);
            self.touch(Cut { at, size: [1, 1] });
        }
    }

    fn touch(&mut self, cut: Cut) {
        Cut::grow(&mut self.touched, cut);
        let [left, top] = self.sheet.place(self.frame).at;
        Cut::grow(&mut self.dirty, Cut { at: [cut.at[0] + left, cut.at[1] + top], size: cut.size });
    }

    /// The part that has to be painted again on the graphics card.
    pub fn take_dirty(&mut self) -> Option<([u32; 2], [u32; 2], Vec<u8>)> {
        let cut = self.dirty.take()?;
        let block = block_of(&self.sheet.picture, cut);
        Some((cut.at.map(|p| p as u32), cut.size.map(|s| s as u32), block.pixels.into_flattened()))
    }

    /// Everything until `finish` is one step for undo.
    pub fn begin(&mut self) {
        self.finish();
        self.before = Some(self.block(self.all()));
        self.touched = None;
    }

    /// Takes back what was painted since `begin`, to paint it in another way.
    pub fn restore(&mut self) {
        if let (Some(before), Some(cut)) = (self.before.take(), self.touched) {
            self.lay(&before, cut);
            self.before = Some(before);
        }
    }

    /// True if something is different now.
    pub fn finish(&mut self) -> bool {
        let (Some(before), Some(cut)) = (self.before.take(), self.touched.take()) else { return false };
        let after = self.block(cut);
        let old: Vec<Rgba> = (0..after.pixels.len() as i32).map(|i| [cut.at[0] + i % cut.size[0], cut.at[1] + i / cut.size[0]]).map(|[x, y]| before.at(x, y)).collect();
        let before = Block { size: cut.size, pixels: old };
        if before == after {
            return false;
        }
        self.push(Change::Part { at: cut.at, before, after }, false);
        self.unsaved = true;
        true
    }

    fn push(&mut self, change: Change, script: bool) {
        self.redo.clear();
        self.undo.push(Step { change, frame: self.frame, script });
        let mut bytes: usize = self.undo.iter().map(Step::bytes).sum();
        while bytes > MOST_BYTES && self.undo.len() > 1 {
            bytes -= self.undo.remove(0).bytes();
        }
    }

    /// Something was changed in the scripts, and nothing in the picture.
    pub fn script_changed(&mut self) {
        self.push(Change::Nothing, true);
    }

    /// Takes another picture. `before` is how it was.
    pub fn whole_changed(&mut self, before: Sheet, script: bool) {
        self.push(Change::Whole { before, after: self.sheet.clone() }, script);
    }

    /// Puts another picture here without a step for undo.
    pub fn show(&mut self, sheet: Sheet) {
        self.fresh |= (sheet.picture.width, sheet.picture.height) != (self.sheet.picture.width, self.sheet.picture.height);
        self.dirty = Some(Cut::new(0, 0, sheet.picture.width as i32, sheet.picture.height as i32));
        self.sheet = sheet;
        self.frame = self.frame.min(self.sheet.count() - 1);
        (self.before, self.touched) = (None, None);
        self.unsaved = true;
    }

    /// Another way to count the frames of the same picture.
    pub fn cut_into(&mut self, frames: [u32; 2]) {
        self.finish();
        self.sheet.frames = frames;
        self.frame = self.frame.min(self.sheet.count() - 1);
    }

    pub fn forget(&mut self) {
        (self.undo, self.redo) = (Vec::new(), Vec::new());
    }

    /// Goes back one step, or forward again.
    pub fn go(&mut self, back: bool) -> Option<Went> {
        self.finish();
        let step = if back { &mut self.undo } else { &mut self.redo }.pop()?;
        match &step.change {
            Change::Nothing => {}
            Change::Part { at, before, after } => {
                self.frame = step.frame.min(self.sheet.count() - 1);
                let block = if back { before } else { after };
                let cut = Cut { at: *at, size: block.size };
                if cut.inside(self.all()) == cut {
                    let [left, top] = self.sheet.place(self.frame).at;
                    put_block(&mut self.sheet.picture, [left + at[0], top + at[1]], block);
                    self.touch(cut);
                    self.touched = None;
                    self.unsaved = true;
                }
            }
            Change::Whole { before, after } => {
                self.show(if back { before } else { after }.clone());
                self.frame = step.frame.min(self.sheet.count() - 1);
            }
        }
        let went = Went { script: step.script, whole: matches!(step.change, Change::Whole { .. }) };
        if back { &mut self.redo } else { &mut self.undo }.push(step);
        Some(went)
    }

    // The tools. All of them only paint inside of the frame.

    fn dot(&mut self, [x, y]: [i32; 2], brush: Brush) {
        let n = brush.size;
        let wide = self.cell()[0];
        for i in 0..n * n {
            let [dx, dy] = [i % n, i / n];
            // Big ones are round.
            let far = |d: i32| (d * 2 + 1 - n).pow(2);
            if n > 2 && far(dx) + far(dy) > n * n {
                continue;
            }
            let at = [x + dx - n / 2, y + dy - n / 2];
            self.set(at, brush.color);
            if brush.mirror {
                self.set([wide - 1 - at[0], at[1]], brush.color);
            }
        }
    }

    pub fn line(&mut self, a: [i32; 2], b: [i32; 2], brush: Brush) {
        way(a, b).for_each(|p| self.dot(p, brush));
    }

    pub fn rectangle(&mut self, a: [i32; 2], b: [i32; 2], brush: Brush, full: bool) {
        if full {
            let cut = Cut::corners(a, b).inside(self.all());
            let wide = self.cell()[0];
            for y in cut.at[1]..cut.end()[1] {
                for x in cut.at[0]..cut.end()[0] {
                    self.set([x, y], brush.color);
                    if brush.mirror {
                        self.set([wide - 1 - x, y], brush.color);
                    }
                }
            }
            return;
        }
        for (from, to) in [(a, [b[0], a[1]]), ([b[0], a[1]], b), (b, [a[0], b[1]]), ([a[0], b[1]], a)] {
            self.line(from, to, brush);
        }
    }

    /// Everything with the same colour that hangs together.
    pub fn fill(&mut self, at: [i32; 2], color: Rgba) {
        let Some(old) = self.get(at).filter(|old| *old != color) else { return };
        let mut open = vec![at];
        while let Some([x, y]) = open.pop() {
            if self.get([x, y]) == Some(old) {
                self.set([x, y], color);
                open.extend([[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]]);
            }
        }
    }

    pub fn block(&self, cut: Cut) -> Block {
        let cut = cut.inside(self.all());
        let [left, top] = self.sheet.place(self.frame).at;
        block_of(&self.sheet.picture, Cut { at: [cut.at[0] + left, cut.at[1] + top], size: cut.size })
    }

    pub fn clear(&mut self, cut: Cut) {
        self.rectangle(cut.at, [cut.end()[0] - 1, cut.end()[1] - 1], Brush { size: 1, color: CLEAR, mirror: false }, true);
    }

    /// Puts pixels on top. See-through ones leave what is there.
    pub fn stamp(&mut self, block: &Block, [x, y]: [i32; 2]) {
        for (i, color) in block.pixels.iter().enumerate().filter(|(_, c)| c[3] > 0) {
            self.set([x + i as i32 % block.size[0], y + i as i32 / block.size[0]], *color);
        }
    }

    /// Makes a part look like in `frame`, which is a whole frame.
    pub fn lay(&mut self, frame: &Block, cut: Cut) {
        let cut = cut.inside(self.all());
        for y in cut.at[1]..cut.end()[1] {
            for x in cut.at[0]..cut.end()[0] {
                self.set([x, y], frame.at(x, y));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = [255, 0, 0, 255];
    const BLUE: Rgba = [0, 0, 255, 128];
    const PEN: Brush = Brush { size: 1, color: RED, mirror: false };

    /// Two frames of 6 x 4 pixels.
    fn canvas() -> Canvas {
        Canvas::new(Sheet::empty([6, 4], [2, 1]).unwrap())
    }

    /// The frame as letters.
    fn look(c: &Canvas) -> String {
        let [w, h] = c.cell();
        let letter = |x, y| match c.get([x, y]).unwrap() {
            CLEAR => '.',
            RED => 'r',
            BLUE => 'b',
            _ => '?',
        };
        (0..h).map(|y| (0..w).map(|x| letter(x, y)).collect::<String>()).collect::<Vec<_>>().join("/")
    }

    #[test]
    fn tools_paint_only_what_they_should() {
        let mut c = canvas();
        c.line([0, 0], [3, 3], PEN);
        assert_eq!(look(&c), "r...../.r..../..r.../...r..");
        c.line([-5, 0], [-1, 9], PEN);
        c.fill([5, 0], BLUE);
        assert_eq!(look(&c), "rbbbbb/.rbbbb/..rbbb/...rbb");
        c.clear(c.all());
        c.rectangle([4, 3], [1, 0], PEN, false);
        assert_eq!(look(&c), ".rrrr./.r..r./.r..r./.rrrr.");
        c.fill([2, 1], BLUE);
        c.line([1, 0], [1, 0], Brush { color: CLEAR, ..PEN });
        assert_eq!(look(&c), "..rrr./.rbbr./.rbbr./.rrrr.");
        c.clear(c.all());
        c.line([0, 1], [1, 1], Brush { mirror: true, ..PEN });
        c.line([3, 3], [3, 3], Brush { size: 2, ..PEN });
        assert_eq!(look(&c), "....../rr..rr/..rr../..rr..");
        c.frame = 1;
        assert_eq!(look(&c), "....../....../....../......", "the other frame is still empty");
    }

    #[test]
    fn a_part_can_be_moved_and_flipped() {
        let mut c = canvas();
        c.line([0, 0], [1, 0], PEN);
        c.line([0, 1], [0, 1], Brush { color: BLUE, ..PEN });
        let cut = Cut::corners([1, 1], [0, 0]);
        let block = c.block(cut);
        c.clear(cut);
        // See-through pixels do not cover, and the edge of the frame cuts it off.
        c.line([4, 3], [4, 3], PEN);
        c.stamp(&block, [3, 2]);
        assert_eq!(look(&c), "....../....../...rr./...br.");
        c.stamp(&block.flipped(true), [5, 0]);
        c.stamp(&block.flipped(false), [0, 0]);
        assert_eq!(look(&c), "b....r/rr..../...rr./...br.");
    }

    #[test]
    fn every_step_can_be_undone_and_done_again() {
        let mut c = canvas();
        let mut seen = vec![look(&c)];
        c.begin();
        c.line([0, 0], [5, 0], PEN);
        c.restore();
        c.line([0, 0], [0, 3], PEN);
        assert!(c.finish() && c.unsaved);
        seen.push(look(&c));
        assert_eq!(seen[1], "r...../r...../r...../r.....", "what was only a try is gone");
        c.begin();
        c.fill([3, 3], BLUE);
        assert!(c.finish());
        seen.push(look(&c));
        c.begin();
        c.line([0, 0], [0, 0], PEN);
        assert!(!c.finish(), "nothing changed, so there is no step");
        c.script_changed();
        assert_eq!(c.go(true), Some(Went { script: true, whole: false }));
        for i in [1, 0] {
            assert_eq!(c.go(true), Some(Went { script: false, whole: false }));
            assert_eq!(look(&c), seen[i]);
        }
        assert_eq!(c.go(true), None);
        for i in [1, 2] {
            c.go(false);
            assert_eq!(look(&c), seen[i]);
        }
    }

    #[test]
    fn only_changed_pixels_go_to_the_card() {
        let mut c = canvas();
        c.frame = 1;
        c.line([1, 2], [2, 2], PEN);
        assert_eq!(c.take_dirty(), Some(([7, 2], [2, 1], [RED, RED].concat())));
        assert_eq!(c.take_dirty(), None);
        c.line([1, 2], [2, 2], PEN);
        assert_eq!(c.take_dirty(), None);
    }

    /// A picture where every frame has its own colour.
    fn sheet(frames: [u32; 2], full: usize) -> Sheet {
        let mut sheet = Sheet::empty([2, 3], frames).unwrap();
        for i in 0..full {
            let place = sheet.place(i).at;
            put_block(&mut sheet.picture, place, &Block { size: [2, 3], pixels: vec![[i as u8 + 1, 0, 0, 255]; 6] });
        }
        sheet
    }

    fn colors(s: &Sheet) -> Vec<u8> {
        let one = |i| {
            let block = block_of(&s.picture, s.place(i));
            assert!(block.pixels.iter().all(|p| *p == block.pixels[0]), "frame {i} is mixed");
            block.pixels[0][0]
        };
        (0..s.count()).map(one).collect()
    }

    #[test]
    fn new_frames_keep_all_others() {
        let (more, new) = sheet([3, 1], 3).with_more().unwrap();
        assert_eq!((more.frames, new, colors(&more)), ([4, 1], 3, vec![1, 2, 3, 0]));
        let (more, new) = sheet([2, 2], 4).with_more().unwrap();
        assert_eq!((more.frames, new, colors(&more)), ([2, 3], 4, vec![1, 2, 3, 4, 0, 0]));
        let (copy, new) = sheet([3, 1], 3).with_copy(1).unwrap();
        assert_eq!((copy.frames, new, colors(&copy)), ([4, 1], 3, vec![1, 2, 3, 2]));
        // Free places at the end are used first.
        let (copy, new) = sheet([2, 2], 3).with_copy(0).unwrap();
        assert_eq!((copy.frames, new, colors(&copy)), ([2, 2], 3, vec![1, 2, 3, 1]));
        assert!(Sheet::empty([64, 64], [128, 1]).unwrap().with_more().is_err(), "too big for the card");
    }

    #[test]
    fn a_frame_can_be_taken_out() {
        let (less, places) = sheet([3, 1], 3).without(1).unwrap();
        assert_eq!((less.frames, colors(&less), places), ([2, 1], vec![1, 3], vec![Some(0), None, Some(1)]));
        // With many lines, the other lines stay as they are.
        let (less, places) = sheet([2, 2], 4).without(0).unwrap();
        assert_eq!((less.frames, colors(&less)), ([2, 2], vec![2, 0, 3, 4]));
        assert_eq!(places, [None, Some(0), Some(2), Some(3)]);
        let (less, _) = sheet([2, 2], 3).without(2).unwrap();
        assert_eq!((less.frames, colors(&less)), ([2, 1], vec![1, 2]));
        let (less, _) = sheet([1, 3], 3).without(1).unwrap();
        assert_eq!((less.frames, colors(&less)), ([1, 2], vec![1, 3]));
        assert!(sheet([1, 1], 1).without(0).is_err());
    }

    #[test]
    fn changes_of_the_whole_picture_are_undone_too() {
        let mut c = canvas();
        c.begin();
        c.line([0, 0], [5, 3], PEN);
        c.finish();
        let before = c.sheet.clone();
        let (more, new) = before.with_more().unwrap();
        c.show(more.clone());
        c.frame = new;
        c.whole_changed(before.clone(), true);
        assert_eq!(c.go(true), Some(Went { script: true, whole: true }));
        assert_eq!(c.sheet, before);
        c.go(false);
        assert_eq!((c.sheet == more, c.frame), (true, 2));
        c.go(true);
        c.go(true);
        assert_eq!(look(&c), "....../....../....../......");
    }
}
