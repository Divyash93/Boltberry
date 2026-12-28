//! Writes text. Every letter becomes a small sprite, so text is as fast as everything else.
//!
//! A letter is painted once for each size it is used in, exactly as big as it will be on the
//! screen. That keeps text sharp in every window size. All painted letters share one picture.

use crate::berries::{ANGLE, Table};
use crate::gpu::TextureId;
use crate::sprites::Look;
use glam::Vec2;
use std::collections::HashMap;
use std::sync::Arc;

/// Width and height of the picture that holds the painted letters.
pub(crate) const SHEET: u32 = 1024;
/// Letters are painted at most this big. Larger text is stretched.
const LARGEST: f32 = 200.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// The text starts at its place.
    Left,
    #[default]
    Center,
    /// The text ends at its place.
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Font {
    #[default]
    Bold,
    /// All letters are equally wide, for code.
    Code,
    Plain,
    /// A bit thicker than plain.
    Strong,
    /// One of those from [`Letters::set_own`].
    Own(u8),
}

/// A font file that was read.
#[derive(Clone)]
pub struct FontFile(Arc<fontdue::Font>);

impl FontFile {
    /// From the bytes of a .ttf or .otf file.
    pub fn new(file: &[u8]) -> Result<Self, String> {
        let font = fontdue::Font::from_bytes(file, Default::default()).map_err(|_| "it is no font. It must be a .ttf or .otf file")?;
        Ok(Self(font.into()))
    }
}

/// One line of text and how it should look.
#[derive(Clone, Copy, Debug)]
pub struct Writing<'a> {
    pub text: &'a str,
    pub place: Vec2,
    /// In degrees, anticlockwise.
    pub angle: f32,
    pub size: f32,
    pub color: [u8; 4],
    pub align: Align,
    pub font: Font,
    /// Every letter has some empty room around it, for a shader that draws there.
    pub room: bool,
}

/// So many fonts are always there.
const BUILT_IN: usize = 4;

fn place(font: Font) -> usize {
    match font {
        Font::Bold => 0,
        Font::Code => 1,
        Font::Plain => 2,
        Font::Strong => 3,
        Font::Own(i) => BUILT_IN + i as usize,
    }
}

/// What part of the world the window shows. Needed to paint letters in the right size.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub center: Vec2,
    /// Width of the visible world.
    pub width: f32,
    /// Size of the window in pixels.
    pub window: Vec2,
    /// How many degrees the camera is turned.
    pub angle: f32,
}

/// A painted letter. All numbers are pixels.
#[derive(Clone, Copy)]
struct Letter {
    uv: [u16; 4],
    size: Vec2,
    /// From the start of the letter on the line to its lower left corner.
    corner: Vec2,
    /// How far the next letter is.
    advance: f32,
}

/// A freshly painted part of the sheet that the graphics card does not have yet.
pub(crate) struct Painted {
    pub at: [u32; 2],
    pub size: [u32; 2],
    pub rgba: Vec<u8>,
}

pub struct Letters {
    /// First the built in ones, then the own ones of the game.
    fonts: Vec<Arc<fontdue::Font>>,
    texture: TextureId,
    known: HashMap<(char, u16, Font, bool), Letter>,
    pub(crate) painted: Vec<Painted>,
    /// Where the next letter goes, and how high the current line of letters is.
    next: [u32; 2],
    line: u32,
    full: bool,
}

impl Letters {
    /// Width and height of the picture with all painted letters.
    pub const SHEET: u32 = SHEET;

    /// Paints new letters into this picture and not on the graphics card. It needs
    /// [`Letters::SHEET`] by [`Letters::SHEET`] pixels.
    pub fn paint_into(&mut self, rgba: &mut [u8]) {
        for p in self.painted.drain(..) {
            for (y, line) in p.rgba.chunks_exact(p.size[0] as usize * 4).enumerate() {
                let to = ((p.at[1] as usize + y) * SHEET as usize + p.at[0] as usize) * 4;
                rgba[to..to + line.len()].copy_from_slice(line);
            }
        }
    }

    /// `texture` must be an empty picture of [`SHEET`] by [`SHEET`] pixels.
    pub fn new(texture: TextureId) -> Self {
        let font = |file| {
            Arc::new(fontdue::Font::from_bytes(file, Default::default()).expect("the built in font is fine"))
        };
        Self {
            fonts: vec![
                font(dejavu::sans::bold()),
                font(dejavu::sans_mono::regular()),
                font(dejavu::sans::regular()),
                font(dejavu::sans::bold()),
            ],
            texture,
            known: HashMap::new(),
            painted: Vec::new(),
            next: [0, 0],
            line: 0,
            full: false,
        }
    }

    /// Uses another font file (.ttf or .otf). False if it is no font; then nothing changes.
    pub fn set_font(&mut self, font: Font, file: &[u8]) -> bool {
        let Ok(new) = fontdue::Font::from_bytes(file, Default::default()) else { return false };
        self.fonts[place(font)] = new.into();
        self.known.retain(|k, _| k.2 != font);
        true
    }

    /// The fonts of a game, for [`Font::Own`].
    pub fn set_own(&mut self, fonts: &[FontFile]) {
        let old = &self.fonts[BUILT_IN..];
        if old.len() == fonts.len() && old.iter().zip(fonts).all(|(old, new)| Arc::ptr_eq(old, &new.0)) {
            return;
        }
        self.fonts.truncate(BUILT_IN);
        self.fonts.extend(fonts.iter().map(|f| f.0.clone()));
        self.known.retain(|k, _| !matches!(k.2, Font::Own(_)));
    }

    /// The font for this letter. If an own one does not have it, a built in one helps out.
    fn face(&self, c: char, font: Font) -> &fontdue::Font {
        let first = &self.fonts[0];
        self.fonts.get(place(font)).filter(|f| !matches!(font, Font::Own(_)) || f.lookup_glyph_index(c) != 0).unwrap_or(first)
    }

    /// The picture that tables with letters must use.
    pub fn texture(&self) -> TextureId {
        self.texture
    }

    /// Starts with an empty sheet if it was full. Letters written before this lose their picture.
    pub(crate) fn new_frame(&mut self) {
        if std::mem::take(&mut self.full) {
            self.known.clear();
            self.next = [0, 0];
            self.line = 0;
        }
    }

    /// How wide a text is, in the unit of `size`.
    pub fn width(&self, text: &str, size: f32, font: Font) -> f32 {
        text.chars().map(|c| self.face(c, font).metrics(c, size).advance_width).sum()
    }

    fn letter(&mut self, c: char, pixels: u16, font: Font, room: bool) -> Letter {
        if let Some(letter) = self.known.get(&(c, pixels, font, room)) {
            return *letter;
        }
        let (m, cover) = self.face(c, font).rasterize(c, pixels as f32);
        let mut letter = Letter {
            uv: [0; 4],
            size: Vec2::ZERO,
            corner: Vec2::new(m.xmin as f32, m.ymin as f32),
            advance: m.advance_width,
        };
        if m.width > 0 && m.height > 0 {
            // At least one empty pixel around each letter.
            let pad = if room { (pixels as u32).div_ceil(6).max(2) } else { 1 };
            let (w, h) = (m.width as u32 + pad * 2, m.height as u32 + pad * 2);
            if self.next[0] + w > SHEET {
                self.next = [0, self.next[1] + self.line];
                self.line = 0;
            }
            if self.next[1] + h > SHEET {
                // No room. This letter is missing for one frame, then the sheet starts over.
                self.full = true;
                return letter;
            }
            let [x, y] = self.next;
            let mut rgba = [255, 255, 255, 0].repeat((w * h) as usize);
            for (i, cover) in cover.iter().enumerate() {
                let (px, py) = (i % m.width + pad as usize, i / m.width + pad as usize);
                rgba[(py * w as usize + px) * 4 + 3] = *cover;
            }
            self.painted.push(Painted { at: [x, y], size: [w, h], rgba });
            self.next[0] += w;
            self.line = self.line.max(h);
            // The empty pixels are drawn too: they give turned letters soft edges.
            letter.size = Vec2::new(w as f32, h as f32);
            letter.corner -= Vec2::splat(pad as f32);
            let part = |pixel: u32| (pixel as f32 / SHEET as f32 * u16::MAX as f32).round() as u16;
            letter.uv = [part(x), part(y), part(x + w), part(y + h)];
        }
        self.known.insert((c, pixels, font, room), letter);
        letter
    }

    /// How wide this is in the world when it is written.
    pub fn seen_width(&self, view: View, text: &str, size: f32, font: Font) -> f32 {
        let scale = view.window.x / view.width;
        let wanted = size * scale;
        if !(wanted.is_finite() && wanted >= 1.0) {
            return 0.0;
        }
        let pixels = wanted.round().min(LARGEST);
        let unit = if wanted > LARGEST { size / pixels } else { 1.0 / scale };
        let mut before = None;
        let mut width = 0.0;
        for c in text.chars().filter(|c| !c.is_control()) {
            let face = self.face(c, font);
            width += before.and_then(|b| face.horizontal_kern(b, c, pixels)).unwrap_or(0.0) + face.metrics(c, pixels).advance_width;
            before = Some(c);
        }
        width * unit
    }

    /// Adds one sprite for each letter to `table`. Gives back how wide the text is in the world.
    pub fn write(&mut self, table: &mut Table, view: View, w: Writing) -> f32 {
        let scale = view.window.x / view.width;
        let wanted = w.size * scale;
        if !(wanted.is_finite() && wanted >= 1.0 && w.place.is_finite()) {
            return 0.0;
        }
        let pixels = wanted.round().min(LARGEST);
        // How much of the world one painted pixel covers. Normally exactly one screen pixel.
        let unit = if wanted > LARGEST { w.size / pixels } else { 1.0 / scale };

        // Lay the letters out in painted pixels, starting at 0.
        let mut width = 0.0;
        let mut before = None;
        let mut line = Vec::with_capacity(w.text.len());
        for c in w.text.chars().filter(|c| !c.is_control()) {
            if let Some(before) = before {
                width += self.face(c, w.font).horizontal_kern(before, c, pixels).unwrap_or(0.0);
            }
            before = Some(c);
            let letter = self.letter(c, pixels as u16, w.font, w.room);
            line.push((width, letter));
            width += letter.advance;
        }
        let start = match w.align {
            Align::Left => 0.0,
            Align::Center => -width * 0.5,
            Align::Right => -width,
        };
        // The middle of a capital letter sits exactly on the place.
        let capital = self.face('H', w.font).metrics('H', pixels).height as f32;
        let mut origin = Vec2::new(start, capital * -0.5);
        let turned = w.angle != 0.0;
        if !turned {
            // Put it on whole screen pixels, or it would look blurry.
            let on_screen = (w.place - view.center) * scale + view.window * 0.5;
            let whole = (on_screen + origin * unit * scale).round();
            origin = (whole - on_screen) / (unit * scale);
        }
        let turn = Vec2::from_angle(w.angle.to_radians());
        for (at, letter) in line {
            if letter.size == Vec2::ZERO {
                continue;
            }
            let at = if turned { at } else { at.round() };
            let middle = origin + Vec2::new(at, 0.0) + letter.corner + letter.size * 0.5;
            let middle = middle * unit;
            let place = w.place + if turned { turn.rotate(middle) } else { middle };
            let row = table.add(place.x, place.y);
            table.looks_mut()[row] = Look { size: letter.size * unit, uv: letter.uv, color: w.color, shear: 0.0 };
            if turned {
                table.column_mut(ANGLE)[row] = w.angle;
            }
        }
        width * unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Berries, Blend, Kind, X, Y};

    fn write(letters: &mut Letters, view: View, w: Writing) -> (Vec<Vec2>, Vec<Look>) {
        let mut berries = Berries::default();
        let kind = berries.add_kind(Kind {
            texture: letters.texture(),
            blend: Blend::Soft,
            layer: 0.0,
            look: Look::new(Vec2::ONE),
            reach: 0.0,
            fields: vec![],
            half: None,
            visible: true,
            fixed: false,
        });
        let table = berries.table_mut(kind);
        letters.write(table, view, w);
        let places = table.column(X).iter().zip(table.column(Y)).map(|(x, y)| Vec2::new(*x, *y));
        (places.collect(), table.looks().to_vec())
    }

    const VIEW: View = View { center: Vec2::ZERO, width: 960.0, window: Vec2::new(1920.0, 1280.0), angle: 0.0 };

    fn writing(text: &str) -> Writing<'_> {
        let place = Vec2::new(10.3, -7.7);
        Writing { text, place, angle: 0.0, size: 32.0, color: [1, 2, 3, 4], align: Align::Center, font: Font::Bold, room: false }
    }

    fn edges((places, looks): &(Vec<Vec2>, Vec<Look>)) -> (Vec2, Vec2) {
        let corners = || places.iter().zip(looks);
        (
            corners().map(|(p, l)| *p - l.size * 0.5).fold(Vec2::INFINITY, Vec2::min),
            corners().map(|(p, l)| *p + l.size * 0.5).fold(Vec2::NEG_INFINITY, Vec2::max),
        )
    }

    #[test]
    fn letters_stand_where_the_text_was_put() {
        let mut letters = Letters::new(TextureId::default());
        let center = write(&mut letters, VIEW, writing("HOH"));
        assert_eq!(center.0.len(), 3);
        assert!(center.0[0].x < center.0[1].x && center.0[1].x < center.0[2].x);
        let (low, high) = edges(&center);
        assert!(((low + high) * 0.5 - Vec2::new(10.3, -7.7)).abs().max_element() < 1.0);
        let (low, _) = edges(&write(&mut letters, VIEW, Writing { align: Align::Left, ..writing("HOH") }));
        assert!((low.x - 10.3).abs() < 3.0, "{low}");
        let (_, high) = edges(&write(&mut letters, VIEW, Writing { align: Align::Right, ..writing("HOH") }));
        assert!((high.x - 10.3).abs() < 3.0, "{high}");
    }

    #[test]
    fn straight_letters_fill_whole_screen_pixels() {
        let mut letters = Letters::new(TextureId::default());
        for window in [Vec2::new(1920.0, 1280.0), Vec2::new(701.0, 467.0)] {
            let view = View { window, ..VIEW };
            let (places, looks) = write(&mut letters, view, writing("Score: 1,234 gÄß"));
            for (p, l) in places.iter().zip(&looks) {
                let corner = (*p - l.size * 0.5) * (window.x / view.width) + window * 0.5;
                assert!((corner - corner.round()).abs().max_element() < 0.01, "{corner}");
            }
        }
    }

    #[test]
    fn a_full_sheet_starts_over() {
        let mut letters = Letters::new(TextureId::default());
        let sheet = SHEET;
        let mut started_over = 0;
        for frame in 0..300 {
            letters.new_frame();
            started_over += (letters.next == [0, 0]) as u32;
            let size = 20.0 + (frame % 80) as f32;
            write(&mut letters, VIEW, Writing { size, ..writing("ABCDEFGHIJKLMNOPQRSTUVWXYZ") });
            for p in letters.painted.drain(..) {
                assert!(p.at[0] + p.size[0] <= sheet && p.at[1] + p.size[1] <= sheet);
                assert_eq!(p.rgba.len() as u32, p.size[0] * p.size[1] * 4);
            }
        }
        assert!(started_over > 1);
        // After starting over, everything is there again.
        letters.new_frame();
        letters.new_frame();
        assert_eq!(write(&mut letters, VIEW, writing("ABC")).0.len(), 3);
    }

    #[test]
    fn fonts_can_be_changed() {
        let mut letters = Letters::new(TextureId::default());
        let before = letters.width("W", 20.0, Font::Plain);
        assert!(!letters.set_font(Font::Plain, b"no font"));
        assert_eq!(letters.width("W", 20.0, Font::Plain), before);
        assert!(letters.set_font(Font::Plain, dejavu::sans_mono::regular()));
        assert_eq!(letters.width("W", 20.0, Font::Plain), letters.width("i", 20.0, Font::Plain));
    }

    #[test]
    fn strange_text_is_no_problem() {
        let mut letters = Letters::new(TextureId::default());
        for text in ["", "   ", "\n\t", "漢字 🎮 \u{200d}"] {
            write(&mut letters, VIEW, writing(text));
        }
        for size in [0.0, -5.0, f32::NAN, f32::INFINITY, 5000.0] {
            write(&mut letters, VIEW, Writing { size, ..writing("A") });
        }
    }
}
