//! How the editor itself is set up: how wide its sides are, which parts are folded, and the parts
//! of the right side that all pages share.

use super::panel::{COLORS, Flow, ROW};
use super::docks::{Dock, PARTS, Part};
use super::drawer::{TABS, Tab};
use super::*;

/// How narrow and how wide the sides can be.
const SIDES: [f32; 2] = [130.0, 340.0];
const PANELS: [f32; 2] = [212.0, 440.0];
const LOWS: [f32; 2] = [96.0, 420.0];

/// What stays the same when the editor is closed and opened again.
#[derive(Debug, PartialEq)]
pub struct Desk {
    pub side: f32,
    pub wide: f32,
    /// How high the part at the bottom of the scene is, and what it shows.
    pub low: f32,
    pub tab: Option<Tab>,
    /// Parts that were opened or folded by hand.
    pub folds: HashMap<String, bool>,
    /// How big the editor is, in percent, and the letters of the scripts.
    pub size: u32,
    pub letters: u32,
    /// The thin lines in the scene, the rulers, and the step that berries line up with. 0 is none.
    pub lines: bool,
    pub rulers: bool,
    pub snap: u32,
    /// Start with the last game, and not with the home page.
    pub last: bool,
    /// Where games are kept, if it is not the usual place.
    pub games: Option<PathBuf>,
    pub keys: Shortcuts,
    /// Tabs can be pulled out into windows of their own, and those that were.
    pub pull: bool,
    pub docks: Vec<Dock>,
}

impl Default for Desk {
    fn default() -> Self {
        Self { side: 150.0, wide: 236.0, low: 124.0, tab: Some(Tab::Files), folds: HashMap::new(),
            size: 100, letters: 12, lines: true, rulers: true, snap: 0, last: false, games: None, keys: Shortcuts::default(),
            pull: false, docks: Vec::new() }
    }
}

impl Desk {
    /// Understands what [`Desk::text`] wrote. What is strange stays as usual.
    pub fn read(text: &str) -> Self {
        let mut desk = Self::default();
        for line in text.lines() {
            let Some((word, rest)) = line.split_once(' ') else { continue };
            let size = |[low, high]: [f32; 2], usual: f32| rest.parse().ok().filter(|n: &f32| n.is_finite()).map_or(usual, |n| n.clamp(low, high));
            let one_of = |all: &[u32], usual: u32| rest.parse().ok().filter(|n| all.contains(n)).unwrap_or(usual);
            match word {
                "left" => desk.side = size(SIDES, desk.side),
                "right" => desk.wide = size(PANELS, desk.wide),
                "low" => desk.low = size(LOWS, desk.low),
                "bottom" => desk.tab = TABS.iter().find(|t| t.2 == rest).map(|t| t.0),
                "open" => drop(desk.folds.insert(rest.into(), true)),
                "folded" => drop(desk.folds.insert(rest.into(), false)),
                "size" => desk.size = one_of(&settings::SIZES, desk.size),
                "letters" => desk.letters = one_of(&settings::LETTERS, desk.letters),
                "snap" => desk.snap = one_of(&settings::SNAPS, desk.snap),
                "grid" => desk.lines = rest != "off",
                "rulers" => desk.rulers = rest != "off",
                "start" => desk.last = rest == "last game",
                "pull" => desk.pull = rest == "on",
                "tab" => {
                    let mut words = rest.split(' ');
                    let part = words.next().and_then(|w| PARTS.into_iter().find(|p| p.name() == w));
                    let out = words.next() == Some("out");
                    let numbers: Vec<i32> = words.filter_map(|n| n.parse().ok()).collect();
                    if let Some(part) = part.filter(|p| desk.docks.iter().all(|d| d.part != *p)) {
                        desk.docks.push(Dock { part, out, place: numbers.try_into().ok() });
                    }
                }
                "key" => desk.keys.read(rest),
                "games" => desk.games = Some(rest.into()),
                _ => {}
            }
        }
        desk
    }

    pub fn text(&self) -> String {
        let mut folds: Vec<String> = self.folds.iter().map(|(name, open)| format!("{} {name}\n", if *open { "open" } else { "folded" })).collect();
        folds.sort();
        let tab = TABS.iter().find(|t| Some(t.0) == self.tab).map_or("nothing", |t| t.2);
        let on = |on| if on { "on" } else { "off" };
        let mut text = format!("left {}\nright {}\nlow {}\nbottom {tab}\n", self.side, self.wide, self.low);
        text += &format!("size {}\nletters {}\nsnap {}\n", self.size, self.letters, self.snap);
        text += &format!("grid {}\nrulers {}\nstart {}\n", on(self.lines), on(self.rulers), if self.last { "last game" } else { "home page" });
        text += &format!("pull {}\n", on(self.pull));
        for dock in &self.docks {
            let place = dock.place.map_or(String::new(), |p| p.map(|n| format!(" {n}")).concat());
            text += &format!("tab {} {}{place}\n", dock.part.name(), if dock.out { "out" } else { "in" });
        }
        text += &self.games.as_ref().map_or(String::new(), |g| format!("games {}\n", g.display()));
        text + &self.keys.text() + &folds.concat()
    }

    fn file() -> Option<PathBuf> {
        Some(home::own_folder()?.join("editor.txt"))
    }

    pub fn load() -> Self {
        Self::file().and_then(|f| std::fs::read_to_string(f).ok()).map_or_else(Self::default, |t| Self::read(&t))
    }

    /// Only for comfort: when it can not be written, everything else still works.
    pub fn save(&self) {
        if let Some(file) = Self::file() {
            let _ = file.parent().map(std::fs::create_dir_all);
            let _ = super::kept::write(&file, self.text().as_bytes());
        }
    }
}

/// The colour that is being chosen.
#[derive(Default)]
pub struct Picker {
    /// Whose colour is open.
    pub open: Option<String>,
    /// Hue, how strong and how bright, all from 0 to 1, and the colour that this makes. A grey has
    /// no hue, so the last one is kept.
    now: [f32; 3],
    made: [u8; 3],
    /// The field of colours for one hue, and the line with all hues.
    textures: Option<[TextureId; 2]>,
    painted: Option<f32>,
    /// A colour that is still being dragged, for those who only want the last one.
    late: Option<(String, [u8; 4])>,
}

/// Every part from 0 to 1.
pub fn from_hue([hue, strong, bright]: [f32; 3]) -> [u8; 3] {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + hue * 6.0) % 6.0;
        let part = bright - bright * strong * k.min(4.0 - k).clamp(0.0, 1.0);
        (part * 255.0).round() as u8
    })
}

pub fn to_hue(color: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = color.map(|c| c as f32 / 255.0);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let far = high - low;
    let hue = match far {
        0.0 => 0.0,
        _ if high == r => ((g - b) / far).rem_euclid(6.0),
        _ if high == g => (b - r) / far + 2.0,
        _ => (r - g) / far + 4.0,
    };
    [hue / 6.0, if high > 0.0 { far / high } else { 0.0 }, high]
}

/// Like F25C54, also with # in front, or short like F54.
fn from_hex(text: &str) -> Option<[u8; 3]> {
    let text = text.trim().trim_start_matches('#');
    let digits: Vec<u8> = text.chars().map(|c| c.to_digit(16).map(|d| d as u8)).collect::<Option<_>>()?;
    match digits[..] {
        [r, g, b] => Some([r, g, b].map(|d| d * 17)),
        [a, b, c, d, e, f] => Some([a * 16 + b, c * 16 + d, e * 16 + f]),
        _ => None,
    }
}

impl Picker {
    const SIZE: u32 = 48;

    /// Paints the field of colours when the hue is another one.
    pub fn paint(&mut self, engine: &mut Engine) {
        if self.open.is_none() {
            return;
        }
        let of = |i: u32| i as f32 / (Self::SIZE - 1) as f32;
        let full = |[r, g, b]: [u8; 3]| [r, g, b, 255];
        let textures = *self.textures.get_or_insert_with(|| {
            let line: Vec<u8> = (0..Self::SIZE * 4).flat_map(|x| full(from_hue([x as f32 / (Self::SIZE * 4 - 1) as f32, 1.0, 1.0]))).collect();
            [engine.add_texture(1, 1, &[0; 4], Filter::Smooth), engine.add_texture(Self::SIZE * 4, 1, &line, Filter::Smooth)]
        });
        let hue = self.now[0];
        if self.painted != Some(hue) {
            let field: Vec<u8> = (0..Self::SIZE).flat_map(|y| (0..Self::SIZE).flat_map(move |x| full(from_hue([hue, of(x), 1.0 - of(y)])))).collect();
            engine.replace_texture(textures[0], Self::SIZE, Self::SIZE, &field, Filter::Smooth);
            self.painted = Some(hue);
        }
    }
}

impl Editor {
    /// The edges of the sides can be moved.
    pub(super) fn edges(&mut self) {
        if self.page == Page::Home || self.alone && self.low() == 0.0 {
            return;
        }
        let (size, before) = (self.ui.size, [self.desk.side, self.desk.wide, self.desk.low]);
        let high = size.y - TOP - BAR;
        let (left, right) = (self.side(), size.x - self.wide());
        if !self.alone {
            if left > 0.0
                && let Some(x) = self.ui.edge("left side", Rect::new(left - 3.0, TOP, 5.0, high), true)
            {
                self.desk.side = x.round().clamp(SIDES[0], SIDES[1]);
            }
            // The words on the right of the script are as wide as the left side.
            if self.page != Page::Script && right < size.x
                && let Some(x) = self.ui.edge("right side", Rect::new(right - 2.0, TOP, 5.0, high), true)
            {
                self.desk.wide = (size.x - x).round().clamp(PANELS[0], PANELS[1]);
            }
        }
        let low = self.low();
        if self.page == Page::Scene && low > 0.0 {
            let r = Rect::new(left + 3.0, size.y - BAR - low - 2.0, right - left - 6.0, 5.0);
            if let Some(y) = self.ui.edge("low side", r, false) {
                self.desk.low = (size.y - BAR - y).round().clamp(LOWS[0], LOWS[1]);
            }
        }
        if before != [self.desk.side, self.desk.wide, self.desk.low] {
            self.unsaved_desk = true;
        }
        if self.unsaved_desk && !self.ui.down {
            self.unsaved_desk = false;
            self.desk.save();
        }
    }

    /// How wide the left and the right side are. 0 while they are hidden.
    pub(super) fn side(&self) -> f32 {
        if self.alone || self.page == Page::Scene && self.is_out(Part::List) { 0.0 } else { self.desk.side }
    }

    pub(super) fn wide(&self) -> f32 {
        if self.alone || self.page == Page::Scene && self.is_out(Part::Side) { 0.0 } else { self.desk.wide }
    }

    /// The first line of a part of the right side. A click folds it. The answer says if it is
    /// open. `state` says in a few words what is in it.
    pub(super) fn section(&mut self, f: &mut Flow, sign: Sign, name: &str, open: bool, state: &str) -> bool {
        let open = self.desk.folds.get(name).copied().unwrap_or(open);
        f.y += 4.0;
        self.ui.rect(Rect::new(f.x - 12.0, f.y, f.wide + 24.0, 1.0), LINE);
        f.y += 3.0;
        let r = f.row(19.0);
        let whole = Rect::new(r.at.x - 6.0, r.at.y, r.size.x + 12.0, r.size.y);
        let lit = self.ui.flashes(name, whole);
        if self.ui.over(whole) || lit {
            self.ui.round(whole, if lit { LEMON_DEEP } else { BUTTON }, ROUND);
        }
        let y = r.middle().y;
        self.ui.sign(if open { Sign::Opened } else { Sign::Folded }, r.at.x + 1.0, y, true, FAINT);
        self.ui.sign(sign, r.at.x + 15.0, y, false, DIM);
        self.ui.strong(name, r.at.x + 27.0, y, SMALL, TEXT, Align::Left);
        let room = r.size.x - 40.0 - self.ui.width(name, SMALL) * 1.08;
        if !open && !state.is_empty() && room > 24.0 {
            let state = self.ui.fit(state, SMALL, room);
            self.ui.text(&state, r.end().x, y, SMALL, FAINT, Align::Right);
        }
        if self.ui.take_pressed(whole) {
            self.desk.folds.insert(name.into(), !open);
            self.desk.save();
        }
        open
    }

    /// One line with a colour. A click on it opens everything to change it. The answer is the new
    /// colour, and if it is done or still being dragged. If it is not `live`, there is only an answer
    /// when it is done.
    pub(super) fn color_box(&mut self, f: &mut Flow, label: &str, id: &str, mut now: [u8; 4], clear: bool, live: bool) -> Option<([u8; 4], bool)> {
        let mut out = None;
        if let Some((_, color)) = self.picker.late.take_if(|l| l.0 == id) {
            now = color;
            if self.ui.down {
                self.picker.late = Some((id.into(), color));
            } else {
                out = Some((color, true));
            }
        }
        let [r, g, b, visible] = now;
        let rgb = [r, g, b];
        let line = f.named(&mut self.ui, label);
        let place = Rect::new(line.at.x, line.at.y, 34.0, line.size.y);
        let open = self.picker.open.as_deref() == Some(id);
        self.ui.framed(place, [r, g, b, 255], if open { LEMON } else if self.ui.over(place) { DIM } else { LIT });
        if self.ui.over(place) {
            self.hint = "Click to choose another colour".into();
        }
        if self.ui.take_pressed(place) {
            self.ui.leave_field();
            self.picker.open = (!open).then(|| id.to_string());
        }
        let field = Rect::new(place.end().x + 5.0, line.at.y, line.end().x - place.end().x - 5.0, line.size.y);
        if let Some(typed) = self.ui.field(&format!("{id} hex"), field, &format!("{r:02X}{g:02X}{b:02X}"), false)
            && typed.done
            && let Some([r, g, b]) = from_hex(&typed.text)
            && [r, g, b] != rgb
        {
            out = Some(([r, g, b, visible], true));
        }
        if !open {
            return out;
        }

        if self.picker.made != rgb {
            let new = to_hue(rgb);
            // Grey and black have no hue, and black is not strong either.
            let hue = if new[1] == 0.0 { self.picker.now[0] } else { new[0] };
            (self.picker.now, self.picker.made) = ([hue, new[1], new[2]], rgb);
        }
        let [hue, strong, bright] = self.picker.now;
        let mut new = [hue, strong, bright];
        let field = f.row(104.0);
        let hues = f.row(12.0);
        if let Some(at) = self.ui.pad(&format!("{id} field"), field) {
            (new[1], new[2]) = (at.x, 1.0 - at.y);
        }
        if let Some(at) = self.ui.pad(&format!("{id} hue"), hues) {
            // All the way right is the same red again.
            new[0] = at.x.min(0.999);
        }
        if let Some([one, all]) = self.picker.textures {
            let uv = [0, 0, u16::MAX, u16::MAX];
            self.ui.icon(field, Icon { texture: one, uv, size: field.size }, [255; 4]);
            self.ui.icon(hues, Icon { texture: all, uv, size: hues.size }, [255; 4]);
        }
        let over = std::mem::replace(&mut self.ui.on_top, true);
        let at = field.at + field.size * Vec2::new(new[1], 1.0 - new[2]);
        let ring = |ui: &mut Ui, r: Rect, color: Color| {
            ui.round(r.shrink(-2.0), [0, 0, 0, 160], r.size.min_element() * 0.5 + 2.0);
            ui.round(r.shrink(-1.0), [255; 4], r.size.min_element() * 0.5 + 1.0);
            ui.round(r, color, r.size.min_element() * 0.5);
        };
        let [nr, ng, nb] = from_hue(new);
        ring(&mut self.ui, Rect::new(at.x - 4.0, at.y - 4.0, 8.0, 8.0), [nr, ng, nb, 255]);
        let [hr, hg, hb] = from_hue([new[0], 1.0, 1.0]);
        ring(&mut self.ui, Rect::new(hues.at.x + new[0] * hues.size.x - 2.0, hues.at.y, 4.0, hues.size.y), [hr, hg, hb, 255]);
        self.ui.on_top = over;
        if new != [hue, strong, bright] {
            (self.picker.now, self.picker.made) = (new, [nr, ng, nb]);
            if [nr, ng, nb] != rgb {
                out = Some(([nr, ng, nb, visible], false));
            }
        }

        if clear {
            let r = f.named(&mut self.ui, "Visible");
            let bar = Rect::new(r.at.x, r.at.y, r.size.x - 34.0, r.size.y);
            self.ui.text(&format!("{}%", (visible as f32 / 2.55).round()), r.end().x, r.middle().y, SMALL, DIM, Align::Right);
            if let Some(new) = self.ui.slider(&format!("{id} visible"), bar, visible) {
                out = Some(([now[0], now[1], now[2], new], false));
            }
        }
        let cell = (f.wide + 3.0) / 8.0;
        for (i, [r, g, b]) in COLORS.into_iter().enumerate() {
            let place = Rect::new(f.x + (i % 8) as f32 * cell, f.y + (i / 8) as f32 * 14.0, cell - 3.0, 11.0);
            self.ui.framed(place, [r, g, b, 255], if self.ui.over(place) { TEXT } else { LINE });
            if self.ui.take_pressed(place) {
                out = Some(([r, g, b, visible], true));
            }
        }
        f.y += COLORS.len().div_ceil(8) as f32 * 14.0 + 3.0;
        if let (false, Some((color, false))) = (live, out) {
            self.picker.late = Some((id.into(), color));
            return None;
        }
        out
    }

    /// Two columns of buttons. The answer is the one that was pressed.
    pub(super) fn button_list(&mut self, f: &mut Flow, all: &[(Sign, &str, &str)]) -> Option<usize> {
        let mut out = None;
        for (line, pair) in all.chunks(2).enumerate() {
            let r = f.row(ROW);
            for (i, (sign, name, help)) in pair.iter().enumerate() {
                let r = r.column(i, 2);
                if self.ui.over(r) {
                    self.hint = help.to_string();
                }
                if self.ui.sign_button(r, Some(*sign), name, Style::Plain) {
                    out = Some(line * 2 + i);
                }
                if self.ui.flashes(name, r) {
                    self.ui.framed(r, LEMON_DEEP, LEMON_SOFT);
                    self.ui.text(name, r.middle().x + 8.0, r.middle().y, SMALL, LEMON, Align::Center);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_way_to_hue_and_back() {
        for r in (0..=255u8).step_by(15) {
            for g in (0..=255u8).step_by(15) {
                for b in (0..=255u8).step_by(15) {
                    assert_eq!(from_hue(to_hue([r, g, b])), [r, g, b]);
                }
            }
        }
        assert_eq!(from_hue([0.0, 1.0, 1.0]), [255, 0, 0]);
        assert_eq!(from_hue([1.0 / 3.0, 1.0, 1.0]), [0, 255, 0]);
    }

    #[test]
    fn colours_can_be_written() {
        assert_eq!(from_hex(" #F25c54 "), Some([0xF2, 0x5C, 0x54]));
        assert_eq!(from_hex("fa0"), Some([255, 170, 0]));
        for wrong in ["", "#", "12345", "F25C5G", "F25C54FF", "äöü"] {
            assert_eq!(from_hex(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_desk_stays_as_it_was() {
        let mut desk = Desk { side: 180.0, wide: 300.0, low: 200.0, tab: None, ..Desk::default() };
        (desk.size, desk.letters, desk.snap, desk.lines, desk.rulers, desk.last) = (125, 16, 20, false, false, true);
        desk.pull = true;
        desk.docks.push(Dock { part: Part::Side, out: true, place: Some([-1920, 40, 300, 700]) });
        desk.docks.push(Dock { part: Part::Low(Tab::Moves), out: false, place: None });
        desk.games = Some("D:/My games".into());
        desk.folds.insert("Screen effects".into(), true);
        desk.folds.insert("World".into(), false);
        assert_eq!(Desk::read(&desk.text()), desk);
        let strange = Desk::read("tab Files out 1 2 x\ntab Nothing out\nleft NaN\nright 99999\nsize 0\nletters x\nsnap -5\nwhat is this\nopen\n\n");
        assert_eq!((strange.size, strange.letters, strange.snap), (100, 12, 0));
        assert_eq!(strange.docks, [Dock { part: Part::Low(Tab::Files), out: true, place: None }]);
        assert_eq!((strange.side, strange.wide, strange.folds.len()), (150.0, PANELS[1], 0));
    }
}
