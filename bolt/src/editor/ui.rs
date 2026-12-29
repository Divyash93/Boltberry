//! Buttons, fields and sliders. All of them are asked for again in every frame, so there is
//! nothing to keep up to date. Places are points from the top left; Windows can make them bigger.

use super::cursor::{Clipboard, Edit, Held};
use super::signs::{self, BIG, LITTLE, Sign};
use boltberry::*;
use std::collections::HashMap;

pub type Color = [u8; 4];

// Greys from dark to light, and one strong colour with its darker shades.
pub const DEEP: Color = [22, 23, 22, 255];
pub const PANEL: Color = [31, 32, 31, 255];
pub const LINE: Color = [45, 47, 44, 255];
pub const BUTTON: Color = [44, 46, 43, 255];
pub const LIT: Color = [58, 61, 56, 255];
pub const FAINT: Color = [108, 112, 105, 255];
pub const DIM: Color = [150, 154, 147, 255];
pub const TEXT: Color = [230, 233, 227, 255];
pub const LEMON: Color = [196, 240, 66, 255];
/// Lemon under the mouse.
pub const LEMON_SOFT: Color = [170, 210, 54, 255];
/// Selected text.
pub const LEMON_DARK: Color = [70, 88, 28, 255];
/// Behind something that is chosen.
pub const LEMON_DEEP: Color = [47, 57, 26, 255];
/// Letters on lemon.
pub const INK: Color = [24, 30, 8, 255];
pub const RED: Color = [78, 36, 33, 255];

/// How big letters are.
pub const SMALL: f32 = 11.0;
/// For notes, numbers of lines and the buttons inside fields.
pub const TINY: f32 = 10.0;
/// How round the corners are.
pub const ROUND: f32 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub at: Vec2,
    pub size: Vec2,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { at: Vec2::new(x, y), size: Vec2::new(w, h) }
    }

    pub fn end(&self) -> Vec2 {
        self.at + self.size
    }

    pub fn middle(&self) -> Vec2 {
        self.at + self.size * 0.5
    }

    pub fn has(&self, p: Vec2) -> bool {
        p.cmpge(self.at).all() && p.cmplt(self.end()).all()
    }

    /// The part that both have.
    pub fn cut(&self, other: Rect) -> Self {
        let at = self.at.max(other.at);
        Self { at, size: (self.end().min(other.end()) - at).max(Vec2::ZERO) }
    }

    pub fn shrink(&self, by: f32) -> Self {
        Self { at: self.at + by, size: self.size - by * 2.0 }
    }

    /// One of `count` equal columns with gaps between them.
    pub fn column(&self, i: usize, count: usize) -> Self {
        const GAP: f32 = 6.0;
        let w = (self.size.x - GAP * (count - 1) as f32) / count as f32;
        Self::new(self.at.x + i as f32 * (w + GAP), self.at.y, w, self.size.y)
    }
}

/// A picture on the graphics card and the part of it to show.
#[derive(Clone, Copy)]
pub struct Icon {
    pub texture: TextureId,
    pub uv: [u16; 4],
    pub size: Vec2,
}

enum Shape {
    Rect(Rect, Color, f32),
    Icon(Rect, Icon, Color),
    /// From, to, how thick.
    Line(Vec2, Vec2, f32, Color),
    /// A sign around this place.
    Sign(Sign, Vec2, bool, Color),
    Text { text: String, place: Vec2, size: f32, color: Color, align: Align, font: Font },
}

/// What was written into a field.
pub struct Typed {
    pub text: String,
    /// False while it is still being written.
    pub done: bool,
    /// Enter was pressed.
    pub enter: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Plain,
    /// Only letters until the mouse comes.
    Ghost,
    /// The most important button.
    Main,
    /// Chosen among others.
    On,
}

/// A number that is being dragged with the mouse.
struct Pull {
    id: String,
    /// Where the mouse and the number started.
    from: f32,
    start: f32,
    step: f32,
    moved: bool,
    /// What was given to the game last, and when.
    sent: f32,
    at: f32,
}

#[derive(Default)]
pub struct Ui {
    pub mouse: Vec2,
    pub press: Option<Vec2>,
    pub double: bool,
    pub down: bool,
    pub released: bool,
    pub wheel: f32,
    pub held: Held,
    pub presses: Vec<Press>,
    pub scale: f32,
    /// How much bigger the editor should be than Windows wants it.
    pub bigger: f32,
    /// How big the letters of scripts are.
    pub code_size: f32,
    pub size: Vec2,
    /// The windows of tabs that were pulled out, right of this one. In points, like everything.
    pub others: Vec<(u32, Rect)>,
    /// The window that is drawn in now, if it is not the first one.
    pub home: Option<Rect>,
    clip: Option<Rect>,
    /// Where 0, 0 is on the screen and how much bigger everything is, and where the mouse really is.
    lens: Option<(Vec2, f32, Vec2)>,
    /// The field that is being written in.
    pub focus: Option<String>,
    pub edit: Edit,
    /// What was in the field before.
    before: String,
    /// Tab was pressed: the next field is next.
    next: bool,
    /// The slider or field that the mouse holds.
    hold: Option<String>,
    pull: Option<Pull>,
    /// How the mouse looks in this frame.
    pub pointer: Pointer,
    /// What the mouse is over can do this. The line at the bottom shows it.
    pub tip: Option<&'static str>,
    /// A part or a line that is lit for a moment, because it was searched for, until when, and
    /// where it is.
    flash: Option<(String, f32)>,
    pub flash_at: Option<Rect>,
    pub scrolls: HashMap<String, f32>,
    shapes: Vec<(Rect, Shape, bool)>,
    /// While true, boxes and signs are drawn over pictures and not behind them.
    pub on_top: bool,
    time: f32,
    blink_from: f32,
    /// The focused field was asked for in this frame. Fields that are gone lose the cursor.
    seen: bool,
    last_press: (f32, Vec2),
    /// Width of every usual letter at size 1.
    widths: Vec<f32>,
    cell: f32,
}

/// The engine's tables for everything that belongs to the editor and not to the game.
pub struct Tables {
    boxes: KindId,
    top: KindId,
    text: KindId,
    /// For each picture, once for the page and once for what is in front of it.
    icons: HashMap<(TextureId, bool), KindId>,
    /// They stay on the screen when the camera of a game moves.
    fixed: bool,
}

/// The picture for all boxes: a full part, a disc for every size of round corners, and all signs.
/// They are in one table, so they are drawn in the order they were asked for.
const DISCS: u32 = 1024;
const ROUNDEST: u32 = 20;

/// Upper left pixel of the disc with this radius.
fn disc(radius: u32) -> (u32, u32) {
    let (mut x, mut y) = (1, 10);
    for r in 1..=radius {
        if x + r * 2 + 1 > DISCS {
            (x, y) = (1, y + ROUNDEST * 2 + 2);
        }
        if r < radius {
            x += r * 2 + 2;
        }
    }
    (x, y)
}

/// How big a sign is in pixels. Always odd, so lines in the middle are sharp.
fn sign_size(little: bool, scale: f32) -> u32 {
    let size = (if little { LITTLE } else { BIG } * scale).round().clamp(5.0, 49.0) as u32;
    size | 1
}

/// Upper left pixel of a sign.
fn sign_place(sign: Sign, little: bool, scale: f32) -> (u32, u32) {
    let place = |size: u32, top: u32| {
        let across = DISCS / (size + 1);
        let i = sign as u32;
        (i % across * (size + 1), top + i / across * (size + 1))
    };
    let (big, small) = (sign_size(false, scale), sign_size(true, scale));
    let rows = (signs::COUNT as u32).div_ceil(DISCS / (big + 1));
    if little { place(small, 100 + rows * (big + 1)) } else { place(big, 100) }
}

fn part_of(x: u32, y: u32, size: u32) -> [u16; 4] {
    [x, y, x + size, y + size].map(|p| (p as f32 / DISCS as f32 * u16::MAX as f32).round() as u16)
}

fn box_picture(scale: f32) -> Vec<u8> {
    let mut rgba = [255, 255, 255, 0].repeat((DISCS * DISCS) as usize);
    let mut set = |x: u32, y: u32, cover: f32| rgba[((y * DISCS + x) * 4 + 3) as usize] = (cover * 255.0).round() as u8;
    for i in 0..64 {
        set(i % 8, i / 8, 1.0);
    }
    for radius in 1..=ROUNDEST {
        let (x, y) = disc(radius);
        for i in 0..radius * radius * 4 {
            let at = (i % (radius * 2), i / (radius * 2));
            let far = (Vec2::new(at.0 as f32, at.1 as f32) + 0.5).distance(Vec2::splat(radius as f32));
            set(x + at.0, y + at.1, (radius as f32 - far + 0.5).clamp(0.0, 1.0));
        }
    }
    for sign in signs::ALL {
        for little in [false, true] {
            let (size, (x, y)) = (sign_size(little, scale), sign_place(*sign, little, scale));
            for (i, cover) in signs::paint(*sign, size, scale).into_iter().enumerate() {
                set(x + i as u32 % size, y + i as u32 / size, cover);
            }
        }
    }
    rgba
}

/// The sprites of a box with round corners: from, to (both in pixels), and the part of the picture.
fn round_box(a: Vec2, b: Vec2, radius: f32) -> Vec<(Vec2, Vec2, [u16; 4])> {
    let part = part_of;
    let full = part(2, 2, 4);
    let r = radius.min(((b - a) * 0.5).min_element().floor()).clamp(0.0, ROUNDEST as f32);
    if r < 1.0 {
        return vec![(a, b, full)];
    }
    let (x, y) = disc(r as u32);
    let n = r as u32;
    let v = Vec2::new;
    vec![
        (a, a + r, part(x, y, n)),
        (v(b.x - r, a.y), v(b.x, a.y + r), part(x + n, y, n)),
        (v(a.x, b.y - r), v(a.x + r, b.y), part(x, y + n, n)),
        (b - r, b, part(x + n, y + n, n)),
        (v(a.x + r, a.y), v(b.x - r, b.y), full),
        (v(a.x, a.y + r), v(a.x + r, b.y - r), full),
        (v(b.x - r, a.y + r), v(b.x, b.y - r), full),
    ]
}

/// The modern fonts that Windows has. Without them the editor keeps the built in ones.
fn use_system_fonts(letters: &mut Letters) {
    let folder = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    for (font, file) in [(Font::Plain, "segoeui.ttf"), (Font::Strong, "seguisb.ttf"), (Font::Code, "consola.ttf")] {
        if let Ok(file) = std::fs::read(folder.join(file)) {
            letters.set_font(font, &file);
        }
    }
}

/// Makes the picture for the boxes and gets the fonts. Once is enough.
pub fn prepare(engine: &mut Engine) -> TextureId {
    use_system_fonts(&mut engine.letters);
    engine.add_texture(DISCS, DISCS, &box_picture(engine.scale()), Filter::Smooth)
}

/// Paints it again, for a screen where everything is bigger or smaller.
pub fn repaint(engine: &mut Engine, boxes: TextureId, scale: f32) {
    engine.replace_texture(boxes, DISCS, DISCS, &box_picture(scale), Filter::Smooth);
}

fn add_table(berries: &mut Berries, texture: TextureId, layer: f32, fixed: bool) -> KindId {
    berries.add_kind(Kind {
        texture,
        blend: Blend::Soft,
        layer,
        look: Look::new(Vec2::ONE),
        reach: 0.0,
        fields: Vec::new(),
        half: None,
        visible: true,
        fixed,
    })
}

impl Tables {
    /// `boxes` comes from [`prepare`].
    pub fn new(engine: &mut Engine, boxes: TextureId) -> Self {
        Self::add(engine, boxes, false)
    }

    /// For drawing over a game, whatever its camera and its screen effects do.
    pub fn over(engine: &mut Engine, boxes: TextureId) -> Self {
        Self::add(engine, boxes, true)
    }

    fn add(engine: &mut Engine, boxes: TextureId, fixed: bool) -> Self {
        let letters = engine.letters.texture();
        let berries = &mut engine.berries;
        Self {
            boxes: add_table(berries, boxes, 990.0, fixed),
            top: add_table(berries, boxes, 997.0, fixed),
            text: add_table(berries, letters, 999.0, fixed),
            icons: HashMap::new(),
            fixed,
        }
    }

    pub fn all(&self) -> impl Iterator<Item = KindId> {
        [self.boxes, self.top, self.text].into_iter().chain(self.icons.values().copied())
    }

    pub fn clear(&self, berries: &mut Berries) {
        for table in self.all() {
            berries.table_mut(table).clear();
        }
    }
}

/// Which part of the world is shown where. Sizes are pixels.
#[derive(Clone, Copy)]
pub struct Eye {
    /// Pixels for one unit of the world.
    pub zoom: f32,
    pub center: Vec2,
    pub window: Vec2,
    /// How many degrees it is turned.
    pub angle: f32,
}

impl Eye {
    pub fn world(&self, pixel: Vec2) -> Vec2 {
        let way = (pixel - self.window * 0.5) * Vec2::new(1.0, -1.0) / self.zoom;
        self.center + if self.angle == 0.0 { way } else { Vec2::from_angle(self.angle.to_radians()).rotate(way) }
    }

    /// Where this place of the world is in the window.
    pub fn pixel(&self, world: Vec2) -> Vec2 {
        let way = Vec2::from_angle(-self.angle.to_radians()).rotate(world - self.center);
        way * self.zoom * Vec2::new(1.0, -1.0) + self.window * 0.5
    }

    pub fn camera(&self) -> Camera {
        Camera::turned(self.center, self.window / self.zoom, self.angle)
    }

    pub fn view(&self) -> View {
        View { center: self.center, width: self.window.x / self.zoom, window: self.window, angle: self.angle }
    }
}

/// Cuts a sprite off where `clip` ends. Both are in the world: lower left and upper right corner.
fn cut_sprite(table: &mut Table, row: usize, clip: (Vec2, Vec2)) {
    let middle = Vec2::new(table.column(X)[row], table.column(Y)[row]);
    let half = table.looks()[row].size * 0.5;
    let (low, high) = (middle - half, middle + half);
    if low.cmpge(clip.0).all() && high.cmple(clip.1).all() {
        return;
    }
    let (new_low, new_high) = (low.max(clip.0), high.min(clip.1));
    let look = &mut table.looks_mut()[row];
    if new_low.cmpge(new_high).any() {
        look.size = Vec2::ZERO;
        return;
    }
    let [left, top, right, bottom] = look.uv.map(|v| v as f32);
    let part = |from: f32, to: f32, at: f32| (from + (to - from) * at).round() as u16;
    let size = high - low;
    let (a, b) = ((new_low - low) / size, (new_high - low) / size);
    // Pictures start at the top, the world at the bottom.
    look.uv = [part(left, right, a.x), part(bottom, top, b.y), part(left, right, b.x), part(bottom, top, a.y)];
    look.size = new_high - new_low;
    let middle = (new_low + new_high) * 0.5;
    table.column_mut(X)[row] = middle.x;
    table.column_mut(Y)[row] = middle.y;
}

/// Cuts off text that is too long.
pub fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    text.chars().take(most.saturating_sub(1)).chain(['…']).collect()
}

/// A number as short as possible, with at most 2 digits after the point.
pub fn number_text(n: f32) -> String {
    format!("{}", (n as f64 * 100.0).round() / 100.0 + 0.0)
}

impl Ui {
    /// Collects what the mouse and the keys did since the last frame.
    pub fn begin(&mut self, engine: &Engine, dt: f32) {
        if self.widths.is_empty() {
            let width = |c| engine.letters.width(char::to_string(&c).as_str(), 100.0, Font::Plain) / 100.0;
            self.widths = (0..0x250u32).map(|c| char::from_u32(c).map_or(0.6, width)).collect();
            self.cell = engine.letters.width("M", 100.0, Font::Code) / 100.0;
        }
        self.time += dt;
        self.scale = engine.scale() * self.bigger;
        self.size = engine.size().max(Vec2::ONE) / self.scale;
        self.press = engine.mouse_pressed(Mouse::Left).map(|p| p / self.scale);
        self.released = engine.mouse_released(Mouse::Left).is_some();
        self.down = engine.mouse_down(Mouse::Left);
        let exact = engine.mouse_released(Mouse::Left).or(engine.mouse_pressed(Mouse::Left));
        self.mouse = exact.unwrap_or(engine.mouse()) / self.scale;
        self.wheel = engine.wheel();
        self.double = false;
        if let Some(p) = self.press {
            let (time, place) = self.last_press;
            self.double = self.time - time < 0.4 && place.distance(p) < 4.0;
            // A third click starts from the beginning.
            self.last_press = (if self.double { -9.0 } else { self.time }, p);
        }
        self.held = super::held_now(engine);
        self.presses = engine.presses().to_vec();
        self.shapes.clear();
        self.on_top = false;
        self.pointer = Pointer::Default;
        self.tip = None;
        if self.flash.as_ref().is_some_and(|f| f.1 < self.time) {
            self.flash = None;
        }
        (self.clip, self.home) = (None, None);
        self.lens = None;
        if !std::mem::take(&mut self.seen) {
            self.leave_field();
        }
        if !self.down && !self.released {
            (self.hold, self.pull) = (None, None);
        }
    }

    /// Lights this up for a moment when it is shown next.
    pub fn light_up(&mut self, name: &str) {
        self.flash = Some((name.into(), self.time + 1.6));
        self.flash_at = None;
    }

    /// Does something shine, to be found?
    pub fn is_lit(&self) -> bool {
        self.flash.is_some()
    }

    /// Is this lit up now? Remembers where it is, so a list can move there.
    pub fn flashes(&mut self, name: &str, r: Rect) -> bool {
        let lit = self.flash.as_ref().is_some_and(|f| f.0 == name);
        if lit {
            self.flash_at = Some(r);
        }
        lit
    }

    /// Is the mouse here, and not over something that covers it?
    pub fn over(&self, rect: Rect) -> bool {
        self.clip.map_or(rect, |c| c.cut(rect)).has(self.mouse)
    }

    pub fn pressed(&self, rect: Rect) -> bool {
        self.press.is_some() && self.over(rect)
    }

    /// Takes the press away, so nothing behind this gets it too.
    fn take_press(&mut self) {
        self.press = None;
    }

    /// Was this pressed? Then nothing else is.
    pub fn take_pressed(&mut self, rect: Rect) -> bool {
        let pressed = self.pressed(rect);
        if pressed {
            self.take_press();
        }
        pressed
    }

    /// Something to drag: where the mouse is, from 0 to 1 in both directions, while it is held.
    pub fn pad(&mut self, id: &str, r: Rect) -> Option<Vec2> {
        if self.take_pressed(r) {
            self.leave_field();
            self.hold = Some(id.into());
        }
        (self.hold.as_deref() == Some(id)).then(|| ((self.mouse - r.at) / r.size).clamp(Vec2::ZERO, Vec2::ONE))
    }

    /// An edge that is moved with the mouse. `along` is the way it moves. The answer is where the
    /// mouse is, while it is held.
    pub fn edge(&mut self, id: &str, r: Rect, sideways: bool) -> Option<f32> {
        if self.over(r) && !self.down || self.hold.as_deref() == Some(id) {
            self.pointer = if sideways { Pointer::EwResize } else { Pointer::NsResize };
        }
        if self.take_pressed(r) {
            self.leave_field();
            self.hold = Some(id.into());
        }
        let held = self.hold.as_deref() == Some(id);
        if held || self.over(r) && !self.down {
            let middle = r.middle();
            let line = if sideways { Rect::new(middle.x - 1.0, r.at.y, 2.0, r.size.y) } else { Rect::new(r.at.x, middle.y - 1.0, r.size.x, 2.0) };
            self.rect(line, if held { LEMON_SOFT } else { FAINT });
        }
        held.then_some(if sideways { self.mouse.x } else { self.mouse.y })
    }

    /// Something that is on or off, with words on the left.
    pub fn switch(&mut self, r: Rect, sign: Option<Sign>, text: &str, on: bool) -> bool {
        const WIDE: f32 = 20.0;
        const HIGH: f32 = 11.0;
        let over = self.over(r);
        let y = r.middle().y;
        let mut x = r.at.x;
        if let Some(sign) = sign {
            self.sign(sign, x + BIG * 0.5, y, false, if over { TEXT } else { DIM });
            x += BIG + 5.0;
        }
        let text = self.fit(text, SMALL, r.end().x - x - WIDE - 6.0);
        self.text(&text, x, y, SMALL, if on || over { TEXT } else { DIM }, Align::Left);
        let bed = Rect::new(r.end().x - WIDE, y - HIGH * 0.5, WIDE, HIGH);
        self.round(bed, if on { LEMON } else if over { FAINT } else { LIT }, HIGH * 0.5);
        let knob = Rect::new(if on { bed.end().x - HIGH + 2.0 } else { bed.at.x + 2.0 }, bed.at.y + 2.0, HIGH - 4.0, HIGH - 4.0);
        self.round(knob, if on { INK } else { TEXT }, 3.5);
        self.take_pressed(r)
    }

    /// A few things of which one is chosen, side by side in one box. The answer is a new choice.
    /// `over` is told which one the mouse is over.
    pub fn choices(&mut self, r: Rect, words: &[&str], on: Option<usize>, mut over: impl FnMut(usize)) -> Option<usize> {
        self.round(r, DEEP, ROUND);
        let wide: Vec<f32> = words.iter().map(|w| self.width(w, SMALL)).collect();
        let more = (r.size.x - 2.0 - wide.iter().sum::<f32>()) / words.len() as f32;
        let (mut x, mut out) = (r.at.x + 1.0, None);
        for (i, word) in words.iter().enumerate() {
            let place = Rect::new(x, r.at.y + 1.0, wide[i] + more, r.size.y - 2.0);
            x += wide[i] + more;
            if self.over(place) {
                over(i);
            }
            if self.button(place, word, if on == Some(i) { Style::On } else { Style::Ghost }) && on != Some(i) {
                out = Some(i);
            }
        }
        out
    }

    /// The window that is drawn in now.
    fn window(&self) -> Rect {
        self.home.unwrap_or(Rect { at: Vec2::ZERO, size: self.size })
    }

    /// The window of a pulled out tab at this place.
    pub fn other_at(&self, at: Vec2) -> Option<Rect> {
        self.others.iter().map(|w| w.1).find(|w| w.has(at))
    }

    /// Where a box of this size can be, so that it is in the same window as this place.
    pub fn fits_at(&self, at: Vec2, size: Vec2) -> Vec2 {
        let window = self.other_at(at).unwrap_or(Rect { at: Vec2::ZERO, size: self.size });
        at.min(window.end() - size - 4.0).max(window.at).round()
    }

    fn shape(&mut self, shape: Shape) {
        let clip = self.clip.unwrap_or(self.window());
        let Some((from, zoom, _)) = self.lens else { return self.shapes.push((clip, shape, self.on_top)) };
        let place = |p: Vec2| from + p * zoom;
        let area = |r: Rect| Rect { at: place(r.at), size: r.size * zoom };
        let shape = match shape {
            Shape::Rect(r, color, radius) => Shape::Rect(area(r), color, radius * zoom),
            Shape::Icon(r, icon, color) => Shape::Icon(area(r), icon, color),
            Shape::Line(a, b, thick, color) => Shape::Line(place(a), place(b), thick * zoom, color),
            Shape::Sign(sign, at, little, color) => Shape::Sign(sign, place(at), little || zoom < 0.8, color),
            Shape::Text { text, place: at, size, color, align, font } => Shape::Text { text, place: place(at), size: size * zoom, color, align, font },
        };
        self.shapes.push((area(clip), shape, self.on_top));
    }

    /// Until `flat`, everything is this much bigger, and 0, 0 is at this place. The mouse too.
    pub fn zoomed(&mut self, from: Vec2, zoom: f32) {
        let inside = |p: Vec2| (p - from) / zoom;
        self.lens = Some((from, zoom, self.mouse));
        self.mouse = inside(self.mouse);
        self.press = self.press.map(inside);
        self.clip = self.clip.map(|c| Rect { at: inside(c.at), size: c.size / zoom });
    }

    pub fn flat(&mut self) {
        if let Some((from, zoom, mouse)) = self.lens.take() {
            self.mouse = mouse;
            self.press = self.press.map(|p| from + p * zoom);
            self.clip = self.clip.map(|c| Rect { at: from + c.at * zoom, size: c.size * zoom });
        }
    }

    /// Where this is in the window.
    pub fn on_screen(&self, r: Rect) -> Rect {
        self.lens.map_or(r, |(from, zoom, _)| Rect { at: from + r.at * zoom, size: r.size * zoom })
    }

    /// Makes all texts so far darker, because something comes in front of them.
    pub fn darken_texts(&mut self) {
        for (_, shape, _) in &mut self.shapes {
            if let Shape::Text { color, .. } = shape {
                color[3] /= 4;
            }
        }
    }

    /// All letters are drawn in front of all boxes. So a box that covers letters that were
    /// asked for before must cut them off.
    pub fn cover_texts(&mut self, r: Rect) {
        let r = self.on_screen(r);
        let mut shapes = std::mem::take(&mut self.shapes);
        for (clip, shape, _) in &mut shapes {
            let Shape::Text { text, place, size, align, font, .. } = shape else { continue };
            let size = (*size * self.scale).round() / self.scale;
            let wide = match font {
                Font::Code => text.chars().count() as f32 * self.cell,
                _ => text.chars().map(|c| self.widths.get(c as usize).unwrap_or(&0.7)).sum::<f32>() * 1.05,
            } * size;
            let left = place.x - wide * match align { Align::Left => 0.0, Align::Center => 0.5, Align::Right => 1.0 };
            let letters = Rect::new(left, place.y - size * 0.6, wide, size * 1.2).cut(*clip);
            if letters.cut(r).size.min_element() <= 0.0 {
                continue;
            }
            // What is left of the box stays, or what is right of it.
            *clip = if letters.at.x < r.at.x {
                Rect { size: Vec2::new(r.at.x - clip.at.x, clip.size.y), ..*clip }
            } else {
                clip.cut(Rect::new(r.end().x, clip.at.y, clip.end().x - r.end().x, clip.size.y))
            };
        }
        self.shapes = shapes;
    }

    /// A line in any direction.
    pub fn line(&mut self, a: Vec2, b: Vec2, thick: f32, color: Color) {
        // Turned boxes can not be cut off later, so it is done here.
        let clip = self.clip.unwrap_or(self.window());
        let (mut from, mut to) = (0.0f32, 1.0f32);
        for (a, way, low, high) in [(a.x, b.x - a.x, clip.at.x, clip.end().x), (a.y, b.y - a.y, clip.at.y, clip.end().y)] {
            if way.abs() < 1e-6 {
                if a < low || a > high {
                    return;
                }
                continue;
            }
            let (one, two) = ((low - a) / way, (high - a) / way);
            (from, to) = (from.max(one.min(two)), to.min(one.max(two)));
        }
        if from < to {
            self.shape(Shape::Line(a.lerp(b, from), a.lerp(b, to), thick, color));
        }
    }

    /// Until `free`, only this part of the window is drawn in and can be pressed.
    pub fn only_in(&mut self, rect: Rect) {
        self.clip = Some(rect);
    }

    pub fn free(&mut self) {
        self.clip = None;
    }

    pub fn rect(&mut self, rect: Rect, color: Color) {
        self.shape(Shape::Rect(rect, color, 0.0));
    }

    /// A box with round corners.
    pub fn round(&mut self, rect: Rect, color: Color, radius: f32) {
        self.shape(Shape::Rect(rect, color, radius));
    }

    /// A round box with a line around it.
    pub fn framed(&mut self, r: Rect, color: Color, line: Color) {
        self.round(r, line, ROUND);
        self.round(r.shrink(1.0), color, ROUND - 1.0);
    }

    /// Shows a picture as big as fits, without stretching it.
    pub fn icon(&mut self, r: Rect, icon: Icon, color: Color) {
        let size = icon.size.abs().max(Vec2::splat(0.01));
        let size = size * (r.size / size).min_element();
        let rect = Rect { at: r.middle() - size * 0.5, size };
        self.shape(Shape::Icon(rect, icon, color));
    }

    /// A small line icon around this place.
    pub fn sign(&mut self, sign: Sign, x: f32, y: f32, little: bool, color: Color) {
        self.shape(Shape::Sign(sign, Vec2::new(x, y), little, color));
    }

    /// `y` is the middle of the letters.
    pub fn text(&mut self, text: &str, x: f32, y: f32, size: f32, color: Color, align: Align) {
        let text = text.to_string();
        self.shape(Shape::Text { text, place: Vec2::new(x, y), size, color, align, font: Font::Plain });
    }

    /// Thicker letters, for titles.
    pub fn strong(&mut self, text: &str, x: f32, y: f32, size: f32, color: Color, align: Align) {
        let text = text.to_string();
        self.shape(Shape::Text { text, place: Vec2::new(x, y), size, color, align, font: Font::Strong });
    }

    pub fn code(&mut self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        if !text.trim().is_empty() {
            let (text, align) = (text.to_string(), Align::Left);
            self.shape(Shape::Text { text, place: Vec2::new(x, y), size, color, align, font: Font::Code });
        }
    }

    /// Letters are painted in whole pixels, so they are a bit bigger or smaller than asked for.
    fn real(&self, size: f32) -> f32 {
        let scale = self.scale * self.lens.map_or(1.0, |l| l.1);
        (size * scale).round().max(1.0) / scale
    }

    /// How far apart letters of code are.
    pub fn step(&self, size: f32) -> f32 {
        self.cell * self.real(size)
    }

    pub fn width(&self, text: &str, size: f32) -> f32 {
        let size = self.real(size);
        text.chars().map(|c| self.widths.get(c as usize).unwrap_or(&0.7)).sum::<f32>() * size
    }

    /// Cuts off text that is wider than this.
    pub fn fit(&self, text: &str, size: f32, width: f32) -> String {
        let mut most = text.chars().count();
        while most > 1 && self.width(&short(text, most), size) > width {
            most -= 1;
        }
        short(text, most)
    }

    /// Text in as many lines as needed. Gives back how high it is.
    pub fn lines(&mut self, text: &str, x: f32, y: f32, size: f32, width: f32, color: Color) -> f32 {
        let high = size * 1.45;
        let mut line = String::new();
        let mut down = 0.0;
        for word in text.split(' ') {
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if self.width(&longer, size) > width && !line.is_empty() {
                self.text(&line, x, y + down + high * 0.5, size, color, Align::Left);
                down += high;
                line = word.into();
            } else {
                line = longer;
            }
        }
        self.text(&line, x, y + down + high * 0.5, size, color, Align::Left);
        down + high
    }

    pub fn button(&mut self, r: Rect, text: &str, style: Style) -> bool {
        self.sign_button(r, None, text, style)
    }

    /// A button with an icon. Without a text the icon stands alone.
    pub fn sign_button(&mut self, r: Rect, sign: Option<Sign>, text: &str, style: Style) -> bool {
        let over = self.over(r);
        let (back, color) = match style {
            Style::Plain | Style::Ghost if over => (Some(LIT), TEXT),
            Style::Plain => (Some(BUTTON), TEXT),
            Style::Ghost => (None, DIM),
            Style::Main => (Some(if over { LEMON_SOFT } else { LEMON }), INK),
            Style::On => (Some(LIT), TEXT),
        };
        if let Some(back) = back {
            self.round(r, back, ROUND);
        }
        let place = r.middle();
        let little = r.size.y < 16.0;
        let space = match sign {
            Some(_) if text.is_empty() => 0.0,
            Some(_) => BIG + 4.0,
            None => 0.0,
        };
        let text = self.fit(text, SMALL, r.size.x - 8.0 - space);
        let wide = if text.is_empty() { 0.0 } else { self.width(&text, SMALL) };
        let left = place.x - (wide + space) * 0.5;
        if let Some(sign) = sign {
            let x = if text.is_empty() { place.x } else { left + BIG * 0.5 };
            let quiet = matches!(style, Style::Plain | Style::Ghost) && !text.is_empty();
            // One strong colour, only for what is chosen.
            self.sign(sign, x, place.y, little, if style == Style::On { LEMON } else if quiet && !over { DIM } else { color });
        }
        if style == Style::Main {
            self.strong(&text, left + space, place.y, SMALL, color, Align::Left);
        } else {
            self.text(&text, left + space, place.y, SMALL, color, Align::Left);
        }
        let pressed = over && self.press.is_some();
        if pressed {
            self.take_press();
        }
        pressed
    }

    /// One line of a list, with the words on the left.
    pub fn row(&mut self, r: Rect, sign: Option<Sign>, text: &str, on: bool) -> bool {
        let over = self.over(r);
        if on || over {
            self.round(r, if on { LEMON_DEEP } else { BUTTON }, ROUND);
        }
        let mut x = r.at.x + 8.0;
        if let Some(sign) = sign {
            self.sign(sign, x + BIG * 0.5 - 1.0, r.middle().y, false, if on { LEMON } else { DIM });
            x += BIG + 6.0;
        }
        let text = self.fit(text, SMALL, r.end().x - x - 6.0);
        let color = if on { LEMON } else { TEXT };
        self.text(&text, x, r.middle().y, SMALL, color, Align::Left);
        let pressed = over && self.press.is_some();
        if pressed {
            self.take_press();
        }
        pressed
    }

    pub fn leave_field(&mut self) {
        self.focus = None;
        self.next = false;
    }

    /// Puts the cursor into a field.
    pub fn enter_field(&mut self, id: &str, value: &str) {
        self.focus = Some(id.into());
        self.edit = Edit::all(value);
        self.before = value.into();
        self.blink_from = self.time;
        self.seen = true;
    }

    /// The cursor blinks.
    pub fn blink(&self) -> bool {
        (self.time - self.blink_from) % 1.0 < 0.55
    }

    /// The cursor is always visible right after something was done.
    pub fn show_cursor(&mut self) {
        if !self.presses.is_empty() || self.press.is_some() {
            self.blink_from = self.time;
        }
    }

    /// A field to write in. `dim` is for a value that nobody has set.
    pub fn field(&mut self, id: &str, r: Rect, value: &str, dim: bool) -> Option<Typed> {
        self.field_with(id, r, value, dim, 0.0)
    }

    /// A field with some space kept free on the right.
    fn field_with(&mut self, id: &str, r: Rect, value: &str, dim: bool, free: f32) -> Option<Typed> {
        const SIZE: f32 = SMALL;
        const SPACE: f32 = 6.0;
        let step = self.step(SIZE);
        let most = (((r.size.x - SPACE * 2.0 - free) / step) as usize).max(2);
        let mut out = None;
        if std::mem::take(&mut self.next) || (self.pressed(r) && self.focus.as_deref() != Some(id)) {
            self.enter_field(id, value);
            self.take_press();
        }
        if self.over(r) && self.pointer == Pointer::Default {
            self.pointer = Pointer::Text;
        }
        let mine = self.focus.as_deref() == Some(id);
        let first = |edit: &Edit| edit.line_and_column(edit.at).1.saturating_sub(most - 1);
        if mine {
            self.seen = true;
            self.show_cursor();
            let column = ((self.mouse.x - r.at.x - SPACE) / step + first(&self.edit) as f32).round().max(0.0);
            if self.press.is_some() && !self.over(r) {
                out = Some(Typed { text: self.edit.text.clone(), done: true, enter: false });
                self.leave_field();
            } else if self.press.is_some() {
                let at = self.edit.place(0, column as usize);
                if self.double {
                    self.edit.select_word(at);
                } else {
                    self.edit.go(at, self.held.shift);
                }
                self.hold = Some(id.into());
                self.take_press();
            } else if self.down && self.hold.as_deref() == Some(id) && !self.double {
                let at = self.edit.place(0, column as usize);
                if at != self.edit.at {
                    self.edit.go(at, true);
                }
            }
            for press in std::mem::take(&mut self.presses) {
                let done = match press.key {
                    _ if self.focus.is_none() => break,
                    Some(Key::Enter | Key::NumpadEnter) => Some(self.edit.text.clone()),
                    Some(Key::Tab) => {
                        self.next = true;
                        Some(self.edit.text.clone())
                    }
                    Some(Key::Escape) => Some(self.before.clone()),
                    _ => None,
                };
                if let Some(text) = done {
                    self.focus = None;
                    let enter = matches!(press.key, Some(Key::Enter | Key::NumpadEnter));
                    out = Some(Typed { text, done: true, enter });
                } else if self.edit.key(&press, self.held, None, &mut Clipboard) {
                    out = Some(Typed { text: self.edit.text.clone(), done: false, enter: false });
                }
            }
        }
        let mine = self.focus.as_deref() == Some(id);
        let line = if mine { LEMON } else if self.over(r) { LIT } else { LINE };
        self.framed(r, DEEP, line);
        let y = r.middle().y;
        if mine {
            let first = first(&self.edit);
            let column = |edit: &Edit, at| edit.line_and_column(at).1.clamp(first, first + most) - first;
            let range = self.edit.range();
            let (a, b) = (column(&self.edit, range.start), column(&self.edit, range.end));
            let x = r.at.x + SPACE;
            if a != b {
                self.rect(Rect::new(x + a as f32 * step, y - 7.0, (b - a) as f32 * step, 14.0), LEMON_DARK);
            }
            let text: String = self.edit.text.chars().skip(first).take(most).collect();
            self.code(&text, x, y, SIZE, TEXT);
            if self.blink() {
                let at = column(&self.edit, self.edit.at);
                self.rect(Rect::new(x + at as f32 * step - 0.5, y - 6.0, 1.0, 12.0), LEMON);
            }
        } else {
            self.code(&short(value, most), r.at.x + SPACE, y, SIZE, if dim { FAINT } else { TEXT });
        }
        out
    }

    /// A field for a number. Dragging sideways changes it, a click writes into it. Buttons for a
    /// bit less and a bit more show up under the mouse.
    pub fn number(&mut self, id: &str, r: Rect, value: f32, step: f32, dim: bool) -> Option<f32> {
        const SIDE: f32 = 13.0;
        let step = if self.held.shift { step * 10.0 } else { step };
        let more = Rect::new(r.end().x - SIDE - 3.0, r.at.y + 3.0, SIDE, r.size.y - 6.0);
        let less = Rect::new(more.at.x - SIDE - 1.0, more.at.y, SIDE, more.size.y);
        let buttons = self.over(r) && r.size.x >= 56.0;
        let mut new = None;
        // The buttons are inside the field, so they come first.
        if buttons && (self.pressed(less) || self.pressed(more)) {
            new = Some(if self.pressed(less) { value - step } else { value + step });
            self.leave_field();
            self.take_press();
        }
        let mine = self.focus.as_deref() == Some(id);
        if !mine && new.is_none() && !self.next && self.take_pressed(r) {
            self.leave_field();
            self.pull = Some(Pull { id: id.into(), from: self.mouse.x, start: value, step, moved: false, sent: value, at: 0.0 });
        }
        let mut shown = value;
        if let Some(mut pull) = self.pull.take_if(|p| p.id == id) {
            /// So many points of the mouse are one step.
            const FAR: f32 = 3.0;
            /// Seconds between two changes of the game, so dragging is smooth in big games too.
            const WAIT: f32 = 0.07;
            pull.moved |= (self.mouse.x - pull.from).abs() > 3.0;
            if pull.moved {
                if (value - pull.sent).abs() > 0.001 {
                    // It can not be more or less than this.
                    (pull.from, pull.start, pull.sent) = (self.mouse.x, value, value);
                }
                let steps = ((self.mouse.x - pull.from) / FAR).round();
                if step != pull.step {
                    // Faster or slower from here on.
                    (pull.start, pull.from) = (pull.start + steps * pull.step, self.mouse.x);
                    pull.step = step;
                }
                let steps = ((self.mouse.x - pull.from) / FAR).round();
                shown = ((pull.start + steps * step) * 1000.0).round() / 1000.0;
                if shown != pull.sent && (self.time - pull.at > WAIT || !self.down) {
                    (pull.sent, pull.at) = (shown, self.time);
                    new = Some(shown);
                }
                self.pointer = Pointer::EwResize;
            } else if !self.down {
                self.enter_field(id, &number_text(value));
            }
            if self.down {
                self.pull = Some(pull);
            }
        } else if self.over(r) && !mine && !self.down {
            self.pointer = Pointer::EwResize;
            self.tip = Some("Drag left or right to change it, with Shift faster. Click to write a number");
        }
        let typed = self.field_with(id, r, &number_text(shown), dim, if buttons { SIDE * 2.0 } else { 0.0 });
        if let Some(typed) = typed {
            new = typed.text.trim().replace(',', ".").parse().ok().filter(|n: &f32| n.is_finite());
        }
        if buttons {
            self.sign_button(less, Some(Sign::Minus), "", Style::Ghost);
            self.sign_button(more, Some(Sign::Plus), "", Style::Ghost);
        }
        new.filter(|n| *n != value)
    }

    /// A number from 0 to 255 that is changed by dragging.
    pub fn slider(&mut self, id: &str, r: Rect, value: u8) -> Option<u8> {
        self.dial(id, r, value as f32, [0.0, 255.0], 0.0, false).map(|n| n.round() as u8).filter(|n| *n != value)
    }

    /// Any number that is changed by dragging. The line is lit from `usual` on.
    pub fn dial(&mut self, id: &str, r: Rect, value: f32, [low, high]: [f32; 2], usual: f32, dim: bool) -> Option<f32> {
        let room = r.size.x;
        if self.pressed(r) {
            self.hold = Some(id.into());
            self.leave_field();
            self.take_press();
        }
        const KNOB: f32 = 7.0;
        const THIN: f32 = 2.0;
        let line = Rect::new(r.at.x, r.middle().y - THIN * 0.5, room, THIN);
        self.round(line, LIT, 1.0);
        let place = |n: f32| ((n - low) / (high - low)).clamp(0.0, 1.0) * room;
        let (x, from) = (place(value), place(usual));
        let held = self.over(r) || self.hold.as_deref() == Some(id);
        self.round(Rect::new(line.at.x + x.min(from), line.at.y, (x - from).abs(), THIN), if dim { LIT } else { DIM }, 1.0);
        if from > 0.0 && from < room {
            // Where nothing is changed.
            self.rect(Rect::new(line.at.x + from, line.at.y - 1.0, 1.0, THIN + 2.0), FAINT);
        }
        let knob = Rect::new(line.at.x + (x - KNOB * 0.5).clamp(0.0, room - KNOB), r.middle().y - KNOB * 0.5, KNOB, KNOB);
        self.round(knob, if held { LEMON } else if dim { DIM } else { TEXT }, KNOB * 0.5);
        if self.hold.as_deref() != Some(id) {
            return None;
        }
        let new = low + ((self.mouse.x - r.at.x) / room).clamp(0.0, 1.0) * (high - low);
        // Easy to put back.
        let new = if (place(new) - from).abs() < 2.5 { usual } else { new };
        (new != value).then_some(new)
    }

    /// How far a list of this height is scrolled down.
    pub fn scroll(&mut self, id: &str, r: Rect, high: f32) -> f32 {
        let wheel = if self.over(r) { self.wheel } else { 0.0 };
        let most = (high - r.size.y).max(0.0);
        let at = self.scrolls.entry(id.into()).or_default();
        *at = (*at - wheel * 60.0).clamp(0.0, most);
        let at = *at;
        if most > 0.0 {
            let part = r.size.y / high;
            let bar = Rect::new(r.end().x - 5.0, r.at.y + at * part + 2.0, 3.0, r.size.y * part - 4.0);
            self.round(bar, LIT, 1.5);
        }
        at
    }

    /// Gives everything that was asked for to the engine.
    pub fn draw(&mut self, engine: &mut Engine, tables: &mut Tables, eye: Eye) {
        let s = self.scale;
        let corners = |r: Rect| {
            let (a, b) = (eye.world(r.at * s), eye.world(r.end() * s));
            (Vec2::new(a.x, b.y), Vec2::new(b.x, a.y))
        };
        for (clip, shape, on_top) in self.shapes.drain(..) {
            let boxes = if on_top { tables.top } else { tables.boxes };
            let clip = corners(clip);
            let (table, first) = match shape {
                Shape::Rect(r, color, radius) => {
                    let table = engine.berries.table_mut(boxes);
                    let first = table.len();
                    // On whole pixels, so every edge is sharp.
                    for (a, b, uv) in round_box((r.at * s).round(), (r.end() * s).round(), (radius * s).round()) {
                        let (a, b) = (eye.world(a), eye.world(b));
                        let row = table.add((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
                        table.looks_mut()[row] = Look { color, uv, size: (b - a).abs(), shear: 0.0 };
                    }
                    (table, first)
                }
                Shape::Line(a, b, thick, color) => {
                    let table = engine.berries.table_mut(tables.boxes);
                    // The middle of a disc has soft edges above and below, however it is turned.
                    const R: u32 = 4;
                    let (x, y) = disc(R);
                    let edge = |p: u32| (p as f32 / DISCS as f32 * u16::MAX as f32).round() as u16;
                    let uv = [edge(x + R), edge(y - 1), edge(x + R), edge(y + R * 2 + 1)];
                    let (a, b) = (eye.world(a * s), eye.world(b * s));
                    let high = thick * s * (R * 2 + 2) as f32 / (R * 2) as f32;
                    let row = table.add((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
                    table.looks_mut()[row] = Look { color, uv, size: Vec2::new(a.distance(b), high / eye.zoom), shear: 0.0 };
                    table.column_mut(ANGLE)[row] = (b - a).to_angle().to_degrees();
                    (table, row + 1)
                }
                Shape::Icon(r, icon, color) => {
                    let (berries, fixed) = (&mut engine.berries, tables.fixed);
                    let known = tables.icons.entry((icon.texture, on_top));
                    let id = *known.or_insert_with(|| add_table(berries, icon.texture, if on_top { 998.0 } else { 995.0 }, fixed));
                    let (low, high) = corners(r);
                    let table = berries.table_mut(id);
                    let row = table.add((low.x + high.x) * 0.5, (low.y + high.y) * 0.5);
                    table.looks_mut()[row] = Look { color, uv: icon.uv, size: high - low, shear: 0.0 };
                    (table, row)
                }
                Shape::Sign(sign, place, little, color) => {
                    let table = engine.berries.table_mut(boxes);
                    let size = sign_size(little, s);
                    let (x, y) = sign_place(sign, little, s);
                    let from = (place * s - size as f32 * 0.5).round();
                    let (a, b) = (eye.world(from), eye.world(from + size as f32));
                    let row = table.add((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
                    table.looks_mut()[row] = Look { color, uv: part_of(x, y, size), size: (b - a).abs(), shear: 0.0 };
                    (table, row)
                }
                Shape::Text { text, place, size, color, align, font } => {
                    let place = eye.world(place * s);
                    let size = size * s / eye.zoom;
                    let table = engine.berries.table_mut(tables.text);
                    let first = table.len();
                    let writing = Writing { text: &text, place, angle: 0.0, size, color, align, font, room: false };
                    engine.letters.write(table, eye.view(), writing);
                    (table, first)
                }
            };
            for row in first..table.len() {
                cut_sprite(table, row, clip);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_finds_the_right_place() {
        let eye = Eye { zoom: 2.0, center: Vec2::new(100.0, 50.0), window: Vec2::new(800.0, 600.0), angle: 0.0 };
        assert_eq!(eye.world(Vec2::new(400.0, 300.0)), Vec2::new(100.0, 50.0));
        assert_eq!(eye.world(Vec2::new(0.0, 0.0)), Vec2::new(-100.0, 200.0));
    }

    #[test]
    fn sprites_are_cut_with_their_picture() {
        let mut berries = Berries::default();
        let id = add_table(&mut berries, TextureId::default(), 0.0, false);
        let table = berries.table_mut(id);
        for x in [0.0, 50.0] {
            let row = table.add(x, 0.0);
            table.looks_mut()[row] = Look { uv: [0, 100, 1000, 300], ..Look::new(Vec2::splat(20.0)) };
            // Only the right half and the upper quarter of the first one can be seen.
            cut_sprite(table, row, (Vec2::new(0.0, 5.0), Vec2::new(30.0, 30.0)));
        }
        assert_eq!((table.column(X)[0], table.column(Y)[0]), (5.0, 7.5));
        assert_eq!((table.looks()[0].size, table.looks()[0].uv), (Vec2::new(10.0, 5.0), [500, 100, 1000, 150]));
        assert_eq!(table.looks()[1].size, Vec2::ZERO);
    }

    #[test]
    fn round_boxes_have_no_gaps() {
        let picture = box_picture(1.0);
        for (size, radius) in [(Vec2::new(30.0, 20.0), 4.0), (Vec2::new(9.0, 9.0), 5.0), (Vec2::new(60.0, 41.0), 99.0)] {
            // Paints the box into a small picture.
            let mut seen = vec![0; (size.x * size.y) as usize];
            for (a, b, uv) in round_box(Vec2::ZERO, size, radius) {
                let [left, top, right, bottom] = uv.map(|v| v as f32 / u16::MAX as f32 * DISCS as f32);
                for y in a.y as usize..b.y as usize {
                    for x in a.x as usize..b.x as usize {
                        let part = (Vec2::new(x as f32, y as f32) + 0.5 - a) / (b - a);
                        let (px, py) = (left + (right - left) * part.x, top + (bottom - top) * part.y);
                        assert_eq!(seen[y * size.x as usize + x], 0, "painted twice");
                        seen[y * size.x as usize + x] = picture[(py as usize * DISCS as usize + px as usize) * 4 + 3];
                    }
                }
            }
            let at = |x: f32, y: f32| seen[(y * size.x + x) as usize];
            assert!(at(0.0, 0.0) < 128 && at(size.x - 1.0, size.y - 1.0) == at(0.0, 0.0));
            let (x, y) = ((size.x * 0.5).floor(), (size.y * 0.5).floor());
            assert_eq!([at(x, 0.0), at(0.0, y), at(x, y), at(size.x - 1.0, y), at(x, size.y - 1.0)], [255; 5]);
        }
    }

    #[test]
    fn all_signs_fit_into_the_picture() {
        for scale in [1.0, 1.25, 1.5, 2.0, 3.0, 4.0] {
            let mut used = std::collections::HashSet::new();
            for sign in signs::ALL {
                for little in [false, true] {
                    let (size, (x, y)) = (sign_size(little, scale), sign_place(*sign, little, scale));
                    assert!(y > disc(ROUNDEST).1 + ROUNDEST * 2 && x + size <= DISCS && y + size <= DISCS);
                    for i in 0..size * size {
                        assert!(used.insert((x + i % size, y + i / size)), "{sign:?} is on top of another");
                    }
                }
            }
        }
    }

    #[test]
    fn numbers_and_long_texts_are_short() {
        assert_eq!([1.0, -0.001, 2.499, 0.1].map(number_text), ["1", "0", "2.5", "0.1"]);
        assert_eq!((short("abcd", 4).as_str(), short("abcde", 4).as_str()), ("abcd", "abc…"));
    }
}
