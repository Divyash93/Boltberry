//! The Draw page: a simple pixel editor for the picture of a berry. Its clips are in timeline.rs.
//!
//! The picture is saved by itself a moment after every stroke, like the scripts. It is written
//! into a new file first, so the old one is never lost when something goes wrong.

use super::canvas::{Block, Brush, CLEAR, Canvas, Cut, Rgba, Sheet};
use super::panel::{COLORS, FAR, Flow, ROW};
use super::timeline::{self, Timeline};
use super::*;
use boltberry_script::{Clip, KindInfo};
use std::io::Write;

/// Seconds between a stroke and saving it.
const WAIT: f32 = 0.6;
/// Seconds until the file is looked at again, for changes by other programs.
const LOOK: f32 = 0.5;
/// How big the squares behind see-through places are, compared to the frame.
const CHECKS: i32 = 16;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pencil,
    Eraser,
    Fill,
    Line,
    Rectangle,
    Pick,
    Choose,
}

const TOOLS: [(Tool, Sign, char, &str); 7] = [
    (Tool::Pencil, Sign::Brush, 'b', "Pencil (B). Shift+click draws a straight line from the last point. Alt picks a colour"),
    (Tool::Eraser, Sign::Eraser, 'e', "Eraser (E)"),
    (Tool::Fill, Sign::Fill, 'f', "Fill (F): everything with the same colour that hangs together"),
    (Tool::Line, Sign::Line, 'l', "Line (L)"),
    (Tool::Rectangle, Sign::Area, 'r', "Rectangle (R). With Shift it is full"),
    (Tool::Pick, Sign::Pick, 'p', "Pick a colour (P) out of the picture"),
    (Tool::Choose, Sign::Choose, 's', "Select (S): drag a box, then drag it to move what is inside"),
];

/// What the mouse does in the picture until it is let go.
#[derive(Clone, Copy)]
enum Drag {
    Paint { last: [i32; 2] },
    Shape { from: [i32; 2] },
    Select { from: [i32; 2] },
    /// Where in the selected box the mouse holds it.
    Move { grip: [i32; 2] },
}

/// What is selected and was moved or put in. It is not mixed with the picture behind it as long
/// as it is selected.
struct Loose {
    piece: Block,
    /// The whole frame without it.
    behind: Block,
}

/// The questions for a new picture.
struct Form {
    size: [u32; 2],
    /// The size is none of the usual ones.
    custom: bool,
    frames: [u32; 2],
}

pub struct Easel {
    open: bool,
    pub berry: String,
    /// None while there is no picture yet.
    file: Option<String>,
    path: PathBuf,
    /// When the file was saved, as we know it.
    saved: Option<SystemTime>,
    pub canvas: Canvas,
    texture: Option<TextureId>,
    form: Option<Form>,
    pub time: Timeline,
    pub clips: Vec<Clip>,
    tool: Tool,
    color: Rgba,
    size: i32,
    mirror: bool,
    grid: bool,
    onion: bool,
    /// How much closer than the whole frame, and how far it is moved.
    closer: f32,
    look: Vec2,
    drag: Option<Drag>,
    last: Option<[i32; 2]>,
    chosen: Option<Cut>,
    loose: Option<Loose>,
    /// What Ctrl+C took, and from where.
    copied: Option<(Block, [i32; 2])>,
    /// Colours that are in the picture.
    used: Vec<Rgba>,
    save_in: f32,
    look_in: f32,
    /// How many steps the scripts had when we last looked.
    steps: usize,
    /// The texts when the page was left. If they are others now, undo would mix things up.
    left: book::Texts,
    /// The game has to load the picture again.
    stale: bool,
}

impl Default for Easel {
    fn default() -> Self {
        Self {
            open: false,
            berry: String::new(),
            file: None,
            path: PathBuf::new(),
            saved: None,
            canvas: Canvas::new(Sheet::empty([16, 16], [1, 1]).expect("it is small")),
            texture: None,
            form: None,
            time: Timeline::default(),
            clips: Vec::new(),
            tool: Tool::Pencil,
            color: [255, 255, 255, 255],
            size: 1,
            mirror: false,
            grid: true,
            onion: false,
            closer: 1.0,
            look: Vec2::ZERO,
            drag: None,
            last: None,
            chosen: None,
            loose: None,
            copied: None,
            used: Vec::new(),
            save_in: 0.0,
            look_in: 0.0,
            steps: 0,
            left: Default::default(),
            stale: false,
        }
    }
}

impl Easel {
    /// One frame, for buttons and the preview.
    pub fn icon(&self, frame: usize) -> Icon {
        let sheet = &self.canvas.sheet;
        let cut = sheet.place(frame);
        let part = |pixel: i32, all: u32| (pixel as f32 / all as f32 * u16::MAX as f32).round() as u16;
        let (w, h) = (sheet.picture.width, sheet.picture.height);
        let [[x, y], size] = [cut.at, cut.size];
        let uv = [part(x, w), part(y, h), part(x + size[0], w), part(y + size[1], h)];
        Icon { texture: self.texture.unwrap_or_default(), uv, size: Vec2::new(size[0] as f32, size[1] as f32) }
    }

    /// Ends what the mouse does, and the selection.
    fn let_go(&mut self) {
        self.canvas.finish();
        (self.drag, self.chosen, self.loose, self.last) = (None, None, None, None);
    }

    fn brush(&self, erase: bool) -> Brush {
        Brush { size: self.size, color: if erase { CLEAR } else { self.color }, mirror: self.mirror }
    }

    /// The colours that are used most.
    fn find_colors(&mut self) {
        let mut count: HashMap<Rgba, usize> = HashMap::new();
        let all = self.canvas.sheet.picture.rgba.as_chunks::<4>().0;
        // Not every pixel of a big picture, so it stays quick.
        for color in all.iter().step_by((all.len() / 65536).max(1)).filter(|c| c[3] > 0) {
            *count.entry(*color).or_default() += 1;
        }
        let mut all: Vec<(Rgba, usize)> = count.into_iter().collect();
        all.sort_by_key(|(color, count)| (std::cmp::Reverse(*count), *color));
        self.used = all.into_iter().take(16).map(|c| c.0).collect();
        self.used.sort_by_key(|c| c.iter().take(3).map(|v| *v as u32).sum::<u32>());
    }
}

/// How the setting `frames` says it.
pub fn frames_text([across, down]: [u32; 2]) -> String {
    if down == 1 { across.to_string() } else { format!("{across} {down}") }
}

fn saved_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Writes a picture so that the old file stays whole until the new one is ready.
pub fn write_picture(path: &Path, picture: &Picture) -> Result<(), String> {
    let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
    let problem = |e: String| format!("I can not save {name}: {e}. The old file is still there");
    let bytes = picture.to_png().map_err(problem)?;
    let new = path.with_file_name(format!("{name}.new"));
    let write = || {
        let mut file = std::fs::File::create(&new)?;
        file.write_all(&bytes)?;
        // It must be on the disk before it takes the place of the old one.
        file.sync_data()?;
        drop(file);
        std::fs::rename(&new, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&new);
        problem(e.to_string())
    })
}

/// A name for a new picture that no file has yet.
fn free_file(folder: &Path, berry: &str) -> String {
    let base = berry.to_lowercase();
    let more = (2..).map(|n| format!("{base}{n}.png"));
    [format!("{base}.png")].into_iter().chain(more).find(|n| !folder.join(n).exists()).expect("some number is free")
}

impl Draft {
    /// A berry gets a picture that was just made.
    fn drawn(&mut self, berry: &str, file: &str, frames: [u32; 2]) -> Result<(), String> {
        self.picture(berry, &format!("\"{file}\""))?;
        // The colour of a ball would change all colours of the picture.
        self.put(Some(berry), "color", None)?;
        let clips = self.find(Some(berry)).is_some_and(|(_, p)| p.setting("clip").is_some());
        let to = (frames != [1, 1] || clips).then(|| frames_text(frames));
        self.put(Some(berry), "frames", to.as_deref())
    }
}

impl Editor {
    /// The button next to the pictures on the right side.
    pub(super) fn draw_button(&mut self, f: &mut Flow, kind: &KindInfo) {
        let r = f.row(ROW);
        let own = self.picture_file(&kind.name).is_some();
        if self.ui.over(r) {
            self.hint = if own { "Change its picture and make animations" } else { "Draw a new picture for it" }.into();
        }
        if self.ui.sign_button(r, Some(Sign::Brush), "Draw", Style::Plain) {
            let berry = kind.name.clone();
            self.later(move |e, _| e.open_drawing(berry));
        }
    }

    /// The picture file of a berry or a piece.
    fn picture_file(&self, berry: &str) -> Option<String> {
        let part = self.outline.iter().map(|p| &p.1).find(|p| p.name.as_deref() == Some(berry) && !p.effect && !p.level)?;
        if let Some(own) = part.setting("picture") {
            return own.starts_with('"').then(|| own.trim_matches('"').into());
        }
        match self.program().kinds.iter().find(|k| k.name == berry)?.picture {
            boltberry_script::Picture::File(i) => Some(self.program().pictures[i].name.clone()),
            _ => None,
        }
    }

    fn drawn_kind(&self) -> Option<KindInfo> {
        let name = &self.draw.berry;
        self.program().kinds.iter().find(|k| k.name == *name).or(self.piece(name)).cloned()
    }

    pub(super) fn open_drawing(&mut self, berry: String) {
        self.save_picture();
        self.ui.leave_field();
        (self.page, self.brush) = (Page::Draw, None);
        let file = self.picture_file(&berry);
        let path = file.as_ref().map(|f| self.folder().join(f)).unwrap_or_default();
        let d = &mut self.draw;
        let first = !std::mem::replace(&mut d.open, true);
        if d.berry != berry {
            d.time = Timeline::default();
        }
        d.berry = berry;
        d.steps = self.book.steps();
        d.let_go();
        if d.file.is_some() && d.file == file && d.path == path {
            // Still the same picture, so its undo goes on.
            if first && d.left != self.book.texts {
                d.canvas.forget();
            }
            return self.look_at_picture();
        }
        (d.file, d.path, d.saved, d.form) = (file, path, None, None);
        (d.closer, d.look) = (1.0, Vec2::ZERO);
        d.canvas = Canvas::new(Sheet::empty([16, 16], [1, 1]).expect("it is small"));
        d.used.clear();
        if d.file.is_some() {
            let read = match boltberry_script::is_drawing(&d.path.to_string_lossy()) {
                true => Err("change it in Aseprite. A new drawing here takes its place".into()),
                false => std::fs::read(&d.path).map_err(|e| e.to_string()).and_then(|b| Picture::from_png(&b)),
            };
            match read {
                Ok(picture) => {
                    d.saved = saved_at(&d.path);
                    d.canvas = Canvas::new(Sheet { picture, frames: [1, 1] });
                    d.find_colors();
                }
                Err(e) => {
                    self.message = format!("I can not open {}: {e}", d.path.display());
                    d.file = None;
                }
            }
        }
        if d.file.is_none() {
            self.new_form();
        }
        self.follow_script();
    }

    fn new_form(&mut self) {
        self.alone = false;
        // The colour that it had until now is good to begin with.
        let color = self.drawn_kind().map_or([255; 4], |k| k.color);
        let d = &mut self.draw;
        if d.file.is_none() {
            d.color = color;
        }
        d.form = Some(Form { size: [32, 32], custom: false, frames: [1, 1] });
    }

    /// Takes over what the scripts say about this berry, also after an undo.
    fn follow_script(&mut self) {
        let Some(kind) = self.drawn_kind() else {
            self.page = Page::Scene;
            return;
        };
        // Changes in the scripts take their place among the steps of the picture.
        let steps = self.book.steps();
        for _ in self.draw.steps..steps {
            self.draw.canvas.script_changed();
        }
        self.draw.steps = steps;
        self.draw.clips = kind.clips;
        let clips = std::mem::take(&mut self.draw.clips);
        self.draw.time.follow(&clips);
        self.draw.clips = clips;
        if self.draw.file.is_none() {
            return;
        }
        let frames = kind.frames.unwrap_or([1, 1]);
        let picture = &self.draw.canvas.sheet.picture;
        let fits = frames[0] <= picture.width && frames[1] <= picture.height;
        if frames != self.draw.canvas.sheet.frames && fits {
            self.draw.let_go();
            self.draw.canvas.cut_into(frames);
        }
    }

    /// Goes on when the page was left in any way.
    pub(super) fn leave_drawing(&mut self, engine: &mut Engine) {
        if self.page == Page::Draw || !self.draw.open {
            return;
        }
        self.draw.let_go();
        self.hold = Hold::Nothing;
        self.save_picture();
        self.draw.open = false;
        self.draw.form = None;
        self.draw.left = self.book.texts.clone();
        if std::mem::take(&mut self.draw.stale) && self.page != Page::Home {
            self.load(engine);
            self.find_media();
        }
    }

    /// Writes the picture if it was changed. False if that did not work: then nothing is lost,
    /// and it is tried again a bit later.
    pub(super) fn save_picture(&mut self) -> bool {
        if self.draw.file.is_none() || !self.draw.canvas.unsaved {
            return true;
        }
        self.look_at_picture();
        let d = &mut self.draw;
        if !d.canvas.unsaved {
            return true; // Another program was faster. Its picture was taken.
        }
        if let Err(e) = write_picture(&d.path, &d.canvas.sheet.picture) {
            d.save_in = 2.0;
            self.message = e;
            return false;
        }
        d.saved = saved_at(&d.path);
        (d.canvas.unsaved, d.stale) = (false, true);
        d.find_colors();
        // Our own change must not look like somebody else's. A big picture is loaded into the
        // game when this page is left, so drawing never has to wait for that.
        if self.play.files_changed() && self.look_outside() {
            self.try_in = Some(0.0);
        }
        true
    }

    /// Takes over what another program changed in the picture. Undo brings ours back.
    fn look_at_picture(&mut self) {
        let d = &mut self.draw;
        let time = saved_at(&d.path);
        if d.file.is_none() || time.is_none() || time == d.saved {
            return;
        }
        // While the other program is still writing it can not be read. Then the next time.
        let Some(picture) = std::fs::read(&d.path).ok().and_then(|b| Picture::from_png(&b).ok()) else { return };
        d.saved = time;
        if picture == d.canvas.sheet.picture {
            return;
        }
        d.let_go();
        let before = d.canvas.sheet.clone();
        let [a, b] = before.frames;
        let frames = if a <= picture.width && b <= picture.height { before.frames } else { [1, 1] };
        d.canvas.show(Sheet { picture, frames });
        d.canvas.whole_changed(before, false);
        (d.canvas.unsaved, d.stale) = (false, true);
        d.find_colors();
        self.message = "Another program changed this picture, so I took its version. Ctrl+Z brings yours back".into();
    }

    /// Undo for every page. Here the picture and the scripts have one order together.
    pub(super) fn undo(&mut self, engine: &mut Engine, back: bool) {
        match self.page {
            Page::Draw => {}
            Page::Shader => return self.undo_shader(back),
            Page::Bones => return self.undo_rig(back),
            _ => return self.undo_script(engine, back),
        }
        self.ui.leave_field();
        self.draw.let_go();
        let Some(went) = self.draw.canvas.go(back) else {
            // What was done before this page was opened.
            self.undo_script(engine, back);
            self.draw.steps = self.book.steps();
            return;
        };
        self.message = if back { "Undone" } else { "Done again" }.into();
        self.draw.save_in = WAIT;
        // The script would not fit to the old file.
        if went.whole && !self.save_picture() {
            self.draw.canvas.go(!back);
            return;
        }
        if went.script {
            self.undo_script(engine, back);
            self.draw.steps = self.book.steps();
        }
    }

    /// Changes the number of frames: first the picture, then the scripts. Both or none. With `join`
    /// the frame that is shown then also gets into the open clip.
    fn change_frames(&mut self, engine: &mut Engine, message: &str, join: bool, make: impl FnOnce(&Sheet) -> Result<(Sheet, usize, Vec<Option<u32>>), String>) {
        if self.broken.is_some() {
            self.message = "First correct the mistake in the script".into();
            return;
        }
        self.draw.let_go();
        let Some(file) = self.draw.file.clone() else { return };
        // Changes by others are taken before, or they would be mixed up with this one.
        if !self.save_picture() {
            return;
        }
        let (before, frame) = (self.draw.canvas.sheet.clone(), self.draw.canvas.frame);
        let (new, to, places) = match make(&before) {
            Ok(new) => new,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        let (old_frames, frames) = (before.frames, new.frames);
        self.draw.canvas.show(new);
        self.draw.canvas.frame = to.min(self.draw.canvas.sheet.count() - 1);
        let clip = join.then(|| self.draw.time.with(self.draw.canvas.frame as u32)).flatten();
        let message = &match &clip {
            Some(clip) => format!("{message}. It is in the clip {} now", clip.name),
            None => message.to_string(),
        };
        let mut done = self.save_picture();
        if done && (clip.is_some() || frames != old_frames || places.iter().enumerate().any(|(i, p)| *p != Some(i as u32))) {
            let berry = self.draw.berry.clone();
            done = self.apply(engine, "", message, true, |d| {
                d.new_frames(&berry, &file, old_frames, frames, &places)?;
                clip.as_ref().map_or(Ok(()), |c| d.write_clip(&berry, Some(&c.name), c))
            });
        }
        if !done {
            let why = self.message.clone();
            self.draw.canvas.show(before);
            self.draw.canvas.frame = frame;
            self.save_picture();
            self.message = why;
            return;
        }
        let steps = self.book.steps();
        self.draw.canvas.whole_changed(before, steps > self.draw.steps);
        self.draw.steps = steps;
        self.message = message.into();
        if clip.is_some() {
            self.draw.time.joined();
        }
    }

    fn add_frame(&mut self, engine: &mut Engine) {
        self.change_frames(engine, "A new empty frame. Draw on it", true, |s| {
            let (new, to) = s.with_more()?;
            Ok((new, to, Vec::new()))
        });
    }

    pub(super) fn copy_frame(&mut self, engine: &mut Engine) {
        let frame = self.draw.canvas.frame;
        self.change_frames(engine, "The same frame once more. Change it a little", true, |s| {
            let (new, to) = s.with_copy(frame)?;
            Ok((new, to, Vec::new()))
        });
    }

    fn delete_frame(&mut self, engine: &mut Engine) {
        let frame = self.draw.canvas.frame;
        self.change_frames(engine, "The frame is gone, also out of all clips. Ctrl+Z brings it back", false, |s| {
            let (new, places) = s.without(frame)?;
            Ok((new, frame, places))
        });
    }

    fn make_picture(&mut self, engine: &mut Engine) {
        let Some(form) = &self.draw.form else { return };
        let frames = form.frames;
        let sheet = match Sheet::empty(form.size, frames) {
            Ok(sheet) => sheet,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        let berry = self.draw.berry.clone();
        let file = free_file(&self.folder(), &berry);
        let path = self.folder().join(&file);
        if let Err(e) = write_picture(&path, &sheet.picture) {
            self.message = e;
            return;
        }
        let sharp = self.program().game.sharp;
        let more = if sharp { "" } else { ". For clear pixels choose Pictures: sharp in the game settings" };
        if self.apply(engine, "", &format!("{file} is new{more}"), true, |d| d.drawn(&berry, &file, frames)) {
            let message = self.message.clone();
            self.find_media();
            self.open_drawing(berry);
            self.draw.tool = Tool::Pencil;
            self.message = message;
        } else {
            // It was made only for this berry, and is still empty.
            let _ = std::fs::remove_file(&path);
        }
    }

    pub(super) fn choose_frame(&mut self, frame: usize) {
        if self.draw.canvas.frame != frame {
            self.draw.let_go();
            self.draw.canvas.frame = frame;
        }
    }

    /// The whole page.
    pub(super) fn draw_page(&mut self, engine: &mut Engine) {
        if self.picture_file(&self.draw.berry) != self.draw.file && self.broken.is_none() && self.draw.file.is_some() {
            // An undo or another program gave the berry another picture.
            let berry = self.draw.berry.clone();
            self.open_drawing(berry);
        }
        self.follow_script();
        if self.page != Page::Draw {
            return;
        }
        self.draw.time.tick(self.passed);
        self.draw_keys(engine);
        if self.page != Page::Draw {
            return;
        }
        let size = self.ui.size;
        let high = if self.draw.file.is_some() && self.draw.form.is_none() { timeline::HIGH } else { 0.0 };
        let middle = Rect::new(self.side(), TOP, (size.x - self.side() - self.wide()).max(40.0), (size.y - TOP - BAR - high).max(40.0));
        // The sides first: clicking anywhere else finishes their fields.
        self.draw_panel();
        self.draw_tools();
        if high > 0.0 {
            self.timeline(Rect::new(middle.at.x, middle.end().y, middle.size.x, high));
        }
        if self.draw.file.is_some() && self.draw.form.is_none() {
            self.picture_area(engine, middle);
        } else {
            self.form_area(middle);
        }
        self.mistake_box(middle);
        // Loading the game again would drop what the mouse holds.
        self.hold = if self.draw.drag.is_some() || self.draw.time.is_held() { Hold::Tiles } else { Hold::Nothing };

        self.draw.look_in -= self.passed;
        if self.draw.look_in <= 0.0 && self.draw.drag.is_none() {
            self.draw.look_in = LOOK;
            self.look_at_picture();
        }
        if self.ui.down || self.draw.drag.is_some() {
            self.draw.save_in = WAIT;
        } else if self.draw.canvas.unsaved {
            self.draw.save_in -= self.passed;
            if self.draw.save_in <= 0.0 {
                self.save_picture();
            }
        }
    }

    /// Sends what was painted to the graphics card. Called once in each frame, after everything.
    pub(super) fn send_picture(&mut self, engine: &mut Engine) {
        let d = &mut self.draw;
        let picture = &d.canvas.sheet.picture;
        let texture = *d.texture.get_or_insert_with(|| {
            d.canvas.fresh = true;
            engine.add_texture(1, 1, &[0; 4], Filter::Sharp)
        });
        if std::mem::take(&mut d.canvas.fresh) {
            engine.replace_texture(texture, picture.width, picture.height, &picture.rgba, Filter::Sharp);
            d.canvas.take_dirty();
        } else if let Some((at, size, pixels)) = d.canvas.take_dirty() {
            engine.update_texture(texture, at, size, &pixels);
        }
    }

    fn draw_keys(&mut self, engine: &mut Engine) {
        if self.ui.focus.is_some() {
            return;
        }
        let (ctrl, shift) = (self.ui.held.ctrl && !self.ui.held.alt, self.ui.held.shift);
        for press in std::mem::take(&mut self.ui.presses) {
            if press.key == Some(Key::Escape) {
                if self.draw.chosen.is_some() || self.draw.drag.is_some() {
                    self.draw.let_go();
                } else if self.draw.form.is_some() && self.draw.file.is_some() {
                    self.draw.form = None;
                } else {
                    self.page = Page::Scene;
                    return;
                }
                continue;
            }
            if self.draw.file.is_none() || self.draw.form.is_some() || self.draw.drag.is_some() {
                continue;
            }
            let far = if shift { 8 } else { 1 };
            let does = self.desk.keys.of(&press, self.ui.held);
            match (press.key, press.letter) {
                _ if does == Some(Does::All) => {
                    self.draw.let_go();
                    (self.draw.tool, self.draw.chosen) = (Tool::Choose, Some(self.draw.canvas.all()));
                }
                (_, Some('c')) if ctrl => self.copy_part(),
                (_, Some('x')) if ctrl => {
                    self.copy_part();
                    self.empty_part();
                }
                (_, Some('v')) if ctrl => self.paste_part(),
                _ if does == Some(Does::Copy) => self.copy_frame(engine),
                (Some(Key::Delete | Key::Backspace), _) => {
                    if self.draw.time.active { self.remove_block() } else { self.empty_part() }
                }
                (Some(Key::Space), _) => self.draw.time.play(),
                (Some(Key::Home), _) => (self.draw.closer, self.draw.look) = (1.0, Vec2::ZERO),
                (Some(Key::ArrowLeft), _) => self.nudge([-far, 0]),
                (Some(Key::ArrowRight), _) => self.nudge([far, 0]),
                (Some(Key::ArrowUp), _) => self.nudge([0, -far]),
                (Some(Key::ArrowDown), _) => self.nudge([0, far]),
                (_, Some(letter)) if !ctrl => {
                    if let Some(tool) = TOOLS.iter().find(|t| t.2 == letter) {
                        self.choose_tool(tool.0);
                    }
                }
                _ => {}
            }
        }
    }

    fn choose_tool(&mut self, tool: Tool) {
        if self.draw.tool != tool {
            self.draw.let_go();
            self.draw.tool = tool;
        }
    }

    /// Arrow keys move what is selected, or go to the next frame.
    fn nudge(&mut self, by: [i32; 2]) {
        if let Some(cut) = self.draw.chosen {
            self.draw.canvas.begin();
            self.move_part([cut.at[0] + by[0], cut.at[1] + by[1]]);
            self.draw.canvas.finish();
            return;
        }
        let [across, _] = self.draw.canvas.sheet.frames;
        let far = by[0].signum() + by[1].signum() * across as i32;
        let to = self.draw.canvas.frame as i32 + far;
        if (0..self.draw.canvas.sheet.count() as i32).contains(&to) {
            self.choose_frame(to as usize);
        }
    }

    /// Puts what is selected somewhere else. Between `begin` and `finish` of the canvas.
    fn move_part(&mut self, to: [i32; 2]) {
        let d = &mut self.draw;
        let Some(cut) = d.chosen else { return };
        let loose = d.loose.get_or_insert_with(|| {
            let piece = d.canvas.block(cut);
            d.canvas.clear(cut);
            Loose { piece, behind: d.canvas.block(d.canvas.all()) }
        });
        d.canvas.lay(&loose.behind, cut);
        d.canvas.stamp(&loose.piece, to);
        d.chosen = Some(Cut { at: to, size: cut.size });
    }

    /// Copies what is selected, or the whole frame.
    fn copy_part(&mut self) {
        let d = &mut self.draw;
        let cut = d.chosen.unwrap_or(d.canvas.all());
        let piece = d.loose.as_ref().map(|l| l.piece.clone());
        d.copied = Some((piece.unwrap_or_else(|| d.canvas.block(cut)), cut.at));
        self.message = if d.chosen.is_some() { "Copied. Ctrl+V puts it into any frame" } else { "The whole frame is copied. Ctrl+V puts it into any frame" }.into();
    }

    fn paste_part(&mut self) {
        let Some((piece, at)) = self.draw.copied.clone() else {
            self.message = "First copy something with Ctrl+C".into();
            return;
        };
        let d = &mut self.draw;
        d.let_go();
        let cut = Cut { at, size: piece.size };
        // From a bigger picture it could be outside of this one.
        let at = if cut.inside(d.canvas.all()).is_empty() { [0, 0] } else { at };
        let behind = d.canvas.block(d.canvas.all());
        d.canvas.begin();
        d.canvas.stamp(&piece, at);
        d.canvas.finish();
        (d.tool, d.chosen, d.loose) = (Tool::Choose, Some(Cut { at, size: piece.size }), Some(Loose { piece, behind }));
        self.message = "Drag it to its place. Esc lets go of it".into();
    }

    /// Makes what is selected empty, or the whole frame.
    fn empty_part(&mut self) {
        let d = &mut self.draw;
        d.canvas.begin();
        match (&d.loose, d.chosen) {
            (Some(loose), Some(cut)) => d.canvas.lay(&loose.behind, cut),
            (_, chosen) => d.canvas.clear(chosen.unwrap_or(d.canvas.all())),
        }
        d.canvas.finish();
        d.let_go();
    }

    fn flip(&mut self, sideways: bool) {
        let d = &mut self.draw;
        let cut = d.chosen.unwrap_or(d.canvas.all());
        d.canvas.begin();
        if let Some(loose) = &mut d.loose {
            loose.piece = loose.piece.flipped(sideways);
            d.canvas.lay(&loose.behind, cut);
            d.canvas.stamp(&loose.piece, cut.at);
        } else {
            let block = d.canvas.block(cut).flipped(sideways);
            d.canvas.clear(cut);
            d.canvas.stamp(&block, cut.inside(d.canvas.all()).at);
        }
        d.canvas.finish();
    }

    /// The left side: tools and colours.
    fn draw_tools(&mut self) {
        if self.alone {
            return;
        }
        let side = Rect::new(0.0, TOP, self.side(), self.ui.size.y - TOP - BAR);
        self.ui.rect(side, PANEL);
        self.ui.rect(Rect::new(self.side() - 1.0, TOP, 1.0, side.size.y), LINE);
        let down = self.ui.scroll("draw tools", side, 440.0);
        self.ui.only_in(side);
        let mut f = Flow { x: 11.0, y: TOP + 8.0 - down, wide: self.side() - 23.0 };
        let r = [f.row(21.0), f.row(21.0)];
        for (i, (tool, sign, _, help)) in TOOLS.into_iter().enumerate() {
            let r = r[i / 4].column(i % 4, 4);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if self.ui.sign_button(r, Some(sign), "", if self.draw.tool == tool { Style::On } else { Style::Plain }) {
                self.choose_tool(tool);
            }
        }
        let place = r[1].column(3, 4);
        if self.ui.over(place) {
            self.hint = "Mirror: paints the same on the other side".into();
        }
        if self.ui.sign_button(place, Some(Sign::Mirror), "", if self.draw.mirror { Style::On } else { Style::Plain }) {
            self.draw.mirror = !self.draw.mirror;
        }
        let r = f.named(&mut self.ui, "Brush");
        if self.ui.over(r) {
            self.hint = "How many pixels wide the pencil, eraser and lines are".into();
        }
        if let Some(size) = self.ui.number("brush size", r, self.draw.size as f32, 1.0, false) {
            self.draw.size = (size.round() as i32).clamp(1, 64);
        }

        f.title(&mut self.ui, Sign::Eye, "Show");
        let r = f.row(ROW);
        let shows = [
            (Sign::Grid, "Grid", self.draw.grid, "Lines between the pixels, when they are big enough"),
            (Sign::Onion, "Before", self.draw.onion, "Onion skin: the frame before this one, very faint"),
        ];
        for (i, (sign, word, on, help)) in shows.into_iter().enumerate() {
            let r = r.column(i, 2);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if self.ui.sign_button(r, Some(sign), word, if on { Style::On } else { Style::Plain }) {
                let which = if i == 0 { &mut self.draw.grid } else { &mut self.draw.onion };
                *which = !on;
            }
        }

        f.title(&mut self.ui, Sign::Drop, "Color");
        let now = self.draw.color;
        let r = f.row(16.0);
        self.ui.framed(r, DEEP, LINE);
        self.ui.round(r.shrink(2.0), now, ROUND - 2.0);
        f.y += 2.0;
        self.swatches(&mut f, &COLORS.map(|[r, g, b]| [r, g, b, 255]));
        for (i, label) in ["R", "G", "B", "A"].into_iter().enumerate() {
            let r = f.row(ROW);
            f.y -= FAR + 2.0;
            if self.ui.over(r) {
                self.hint = ["Red", "Green", "Blue", "How visible it is. 0 is see-through"][i].into();
            }
            self.ui.text(label, r.at.x, r.middle().y, SMALL, DIM, Align::Left);
            self.ui.text(&now[i].to_string(), r.end().x, r.middle().y, SMALL, DIM, Align::Right);
            let bar = Rect::new(r.at.x + 14.0, r.at.y, r.size.x - 40.0, r.size.y);
            if let Some(value) = self.ui.slider(&format!("draw {label}"), bar, now[i]) {
                self.draw.color[i] = value;
            }
        }
        f.y += FAR + 6.0;
        let used = self.draw.used.clone();
        if !used.is_empty() && self.draw.form.is_none() {
            f.note(&mut self.ui, "In this picture");
            self.swatches(&mut f, &used);
        }
        self.ui.free();
    }

    /// Small fields of colour, eight in a line.
    fn swatches(&mut self, f: &mut Flow, colors: &[Rgba]) {
        let start = f.y;
        let cell = (f.wide + 3.0) / 8.0;
        for (i, color) in colors.iter().enumerate() {
            let place = Rect::new(f.x + (i % 8) as f32 * cell, start + (i / 8) as f32 * 16.0, cell - 3.0, 12.0);
            if self.draw.color == *color {
                self.ui.round(place.shrink(-2.0), LEMON, ROUND);
                self.ui.round(place.shrink(-1.0), PANEL, ROUND - 1.0);
            }
            let [r, g, b, _] = *color;
            if r.max(g).max(b) < 60 {
                self.ui.framed(place, [r, g, b, 255], FAINT);
            } else {
                self.ui.round(place, [r, g, b, 255], ROUND - 1.0);
            }
            if self.ui.pressed(place) {
                self.draw.color = *color;
                if matches!(self.draw.tool, Tool::Eraser | Tool::Pick) {
                    self.choose_tool(Tool::Pencil);
                }
            }
        }
        f.y = start + colors.len().div_ceil(8) as f32 * 16.0 + 3.0;
    }

    /// The right side: preview, picture, frames and clips.
    fn draw_panel(&mut self) {
        if self.alone {
            return;
        }
        let size = self.ui.size;
        let side = Rect::new(size.x - self.wide(), TOP, self.wide(), size.y - TOP - BAR);
        self.ui.rect(side, PANEL);
        self.ui.rect(Rect::new(side.at.x, TOP, 1.0, side.size.y), LINE);
        let (x, wide) = (side.at.x + 12.0, self.wide() - 24.0);
        if self.draw.form.is_some() || self.draw.file.is_none() {
            self.ui.only_in(side);
            self.form_part(&mut Flow { x, y: side.at.y + 9.0, wide });
            self.ui.free();
            return;
        }
        // The preview always stays in sight.
        let view = Rect::new(x, side.at.y + 10.0, wide, 104.0);
        self.ui.framed(view, DEEP, LINE);
        let total = self.draw.canvas.sheet.count();
        let frame = self.draw.time.frame().map_or(self.draw.canvas.frame, |f| f as usize);
        if frame < total {
            let color = self.drawn_kind().map_or([255; 4], |k| k.color);
            let icon = self.draw.icon(frame);
            self.ui.icon(view.shrink(8.0), icon, color);
        }
        if self.ui.over(view) {
            self.hint = "How it looks in the game".into();
        }

        let list = Rect::new(side.at.x, view.end().y + 4.0, side.size.x, side.end().y - view.end().y - 4.0);
        let down = self.ui.scroll("draw panel", list, self.panel_high);
        self.ui.only_in(list);
        let mut f = Flow { x, y: list.at.y + 4.0 - down, wide };
        let top = f.y;
        self.picture_part(&mut f);
        self.frames_part(&mut f);
        self.clips_part(&mut f);
        self.panel_high = f.y - top + 16.0;
        self.ui.free();
    }

    fn picture_part(&mut self, f: &mut Flow) {
        let r = f.row(16.0);
        let name = self.draw.file.clone().unwrap_or_default();
        let picture = &self.draw.canvas.sheet.picture;
        let big = format!("{} x {}", picture.width, picture.height);
        let name = self.ui.fit(&name, SMALL, r.size.x - 80.0);
        self.ui.strong(&name, r.at.x, r.middle().y, SMALL, TEXT, Align::Left);
        self.ui.text(&big, r.end().x, r.middle().y, SMALL, DIM, Align::Right);
        let sheet_frames = self.draw.canvas.sheet.frames;
        let r = f.named(&mut self.ui, "Frames");
        if self.ui.over(r) {
            self.hint = "How many frames are side by side in this picture, and how many lines of them".into();
        }
        for i in 0..2 {
            if let Some(new) = self.ui.number(&format!("draw frames {i}"), r.column(i, 2), sheet_frames[i] as f32, 1.0, false) {
                let mut to = sheet_frames;
                to[i] = new.round().clamp(1.0, 1000.0) as u32;
                let berry = self.draw.berry.clone();
                self.change("draw frames", format!("frames {}", frames_text(to)), move |d| d.put(Some(&berry), "frames", Some(&frames_text(to))));
            }
        }
        let r = f.row(ROW);
        for (i, (word, sideways)) in [("Flip sideways", true), ("Flip over", false)].into_iter().enumerate() {
            let r = r.column(i, 2);
            if self.ui.over(r) {
                self.hint = "Flips what is selected, or the whole frame".into();
            }
            if self.ui.button(r, word, Style::Plain) {
                self.flip(sideways);
            }
        }
        if self.ui.sign_button(f.row(ROW), Some(Sign::Plus), "New picture", Style::Plain) {
            self.new_form();
        }
    }

    fn frames_part(&mut self, f: &mut Flow) {
        const CELL: f32 = 35.8;
        f.title(&mut self.ui, Sign::Tiles, "Frames");
        let across = (f.wide / CELL) as usize;
        let start = f.y;
        let count = self.draw.canvas.sheet.count();
        let clip = self.draw.time.name.clone();
        for i in 0..count {
            let r = Rect::new(f.x + (i % across) as f32 * CELL, start + (i / across) as f32 * CELL, CELL - 4.0, CELL - 4.0);
            if r.end().y < TOP || r.at.y > self.ui.size.y {
                continue; // A big sheet has hundreds of them.
            }
            let (mine, over) = (self.draw.canvas.frame == i, self.ui.over(r));
            self.ui.framed(r, if mine { LEMON_DEEP } else { DEEP }, if mine { LEMON } else if over { LIT } else { LINE });
            let icon = self.draw.icon(i);
            self.ui.icon(r.shrink(3.0), icon, [255; 4]);
            if !over {
                continue;
            }
            self.hint = format!("Frame {i}. Click to draw on it");
            if let Some(clip) = &clip {
                // Puts it into the open clip.
                let plus = Rect::new(r.end().x - 14.0, r.end().y - 14.0, 14.0, 14.0);
                self.ui.on_top = true;
                let on_plus = self.ui.over(plus);
                let pressed = self.ui.sign_button(plus, Some(Sign::Plus), "", if on_plus { Style::Main } else { Style::Plain });
                self.ui.on_top = false;
                self.hint = if on_plus { format!("Adds frame {i} to the clip {clip}") } else { format!("Frame {i}. Click to draw on it. + adds it to the clip {clip}") };
                if pressed {
                    self.draw.time.add(i as u32);
                }
            }
            if self.ui.pressed(r) {
                self.choose_frame(i);
            }
        }
        f.y = start + count.div_ceil(across) as f32 * CELL + 1.0;
        let r = f.row(ROW);
        let buttons = [
            (Sign::Plus, "Add", "A new empty frame. It also gets into the open clip"),
            (Sign::Copy, "Copy", "The same frame once more (Ctrl+D). It also gets into the open clip"),
            (Sign::Trash, "Delete", "Takes this frame out of the picture and out of all clips"),
        ];
        for (i, (sign, word, help)) in buttons.into_iter().enumerate() {
            let r = r.column(i, 3);
            if self.ui.over(r) {
                self.hint = help.into();
            }
            if self.ui.sign_button(r, Some(sign), word, Style::Plain) {
                self.later(move |e, g| match i {
                    0 => e.add_frame(g),
                    1 => e.copy_frame(g),
                    _ => e.delete_frame(g),
                });
            }
        }
    }

    /// The questions for a new picture.
    fn form_part(&mut self, f: &mut Flow) {
        let berry = self.draw.berry.clone();
        let Some(form) = &mut self.draw.form else { return };
        let r = f.row(16.0);
        self.ui.strong(&format!("New picture for {berry}"), r.at.x, r.middle().y, 12.0, TEXT, Align::Left);
        f.y += 3.0;
        f.note(&mut self.ui, "How many pixels one frame has. Small ones are easy to draw.");
        let r = f.row(ROW);
        for (i, size) in [16, 32, 64, 0].into_iter().enumerate() {
            let on = if size == 0 { form.custom } else { !form.custom && form.size == [size; 2] };
            let word = if size == 0 { "Other".to_string() } else { size.to_string() };
            if self.ui.button(r.column(i, 4), &word, if on { Style::On } else { Style::Plain }) {
                form.custom = size == 0;
                if size > 0 {
                    form.size = [size; 2];
                }
            }
        }
        let whole = |n: f32, most: f32| n.round().clamp(1.0, most) as u32;
        if form.custom {
            let r = f.named(&mut self.ui, "Size");
            for i in 0..2 {
                if let Some(new) = self.ui.number(&format!("new size {i}"), r.column(i, 2), form.size[i] as f32, 1.0, false) {
                    form.size[i] = whole(new, 4096.0);
                }
            }
        }
        let r = f.named(&mut self.ui, "Frames");
        if self.ui.over(r) {
            self.hint = "For animations: how many frames side by side, and how many lines. You can add more later".into();
        }
        for i in 0..2 {
            if let Some(new) = self.ui.number(&format!("new frames {i}"), r.column(i, 2), form.frames[i] as f32, 1.0, false) {
                form.frames[i] = whole(new, 100.0);
            }
        }
        f.y += 4.0;
        let r = f.row(21.0);
        if self.ui.sign_button(r, Some(Sign::Brush), "Make it", Style::Main) {
            self.later(|e, g| e.make_picture(g));
        }
        if self.draw.file.is_some() {
            if self.ui.button(f.row(ROW), "Cancel", Style::Plain) {
                self.draw.form = None;
            }
            f.note(&mut self.ui, "The old picture stays in the game's folder.");
        }
    }

    fn checks(&mut self, r: Rect, cell: [i32; 2]) {
        self.ui.rect(r, [40, 42, 40, 255]);
        let step = (cell[0].max(cell[1]) as f32 / CHECKS as f32).ceil().max(1.0);
        let point = r.size / Vec2::new(cell[0] as f32, cell[1] as f32) * step;
        let [w, h] = cell.map(|c| (c as f32 / step).ceil() as i32);
        for i in (0..w * h).filter(|i| (i % w + i / w) % 2 == 0) {
            let at = Vec2::new((i % w) as f32, (i / w) as f32) * point;
            self.ui.rect(Rect { at: r.at + at, size: point }.cut(r), [50, 52, 49, 255]);
        }
    }

    fn form_area(&mut self, area: Rect) {
        let Some(form) = &self.draw.form else { return };
        // A small idea of what it will be.
        let (size, frames) = (form.size.map(|s| s as f32), form.frames);
        let all = Vec2::new(size[0] * frames[0] as f32, size[1] * frames[1] as f32);
        let most = (area.size * 0.6).min(Vec2::splat(320.0));
        let shown = all * (most / all).min_element();
        let r = Rect { at: area.middle() - shown * 0.5, size: shown };
        self.checks(r, [16 * frames[0].min(4) as i32, 16 * frames[1].min(4) as i32]);
        for i in 1..frames[0].min(200) {
            self.ui.rect(Rect::new(r.at.x + shown.x * i as f32 / frames[0] as f32, r.at.y, 1.0, shown.y), BETWEEN);
        }
        for i in 1..frames[1].min(200) {
            self.ui.rect(Rect::new(r.at.x, r.at.y + shown.y * i as f32 / frames[1] as f32, shown.x, 1.0), BETWEEN);
        }
        let words = format!("{} x {} pixels", all.x, all.y);
        self.ui.text(&words, area.middle().x, r.end().y + 14.0, SMALL, DIM, Align::Center);
    }

    /// The frame in the middle, and the mouse on it.
    fn picture_area(&mut self, engine: &mut Engine, area: Rect) {
        let s = self.ui.scale;
        let mouse = self.ui.mouse;
        let moved = mouse - std::mem::replace(&mut self.mouse_before, mouse);
        let inside = area.has(mouse);
        let cell = self.draw.canvas.cell();
        let size = Vec2::new(cell[0] as f32, cell[1] as f32);
        // Points for one pixel. Whole pixels of the screen, so all of them are the same size.
        let zoom = |closer: f32| {
            let real = ((area.size - 40.0).max(Vec2::splat(20.0)) / size).min_element() * closer * s;
            (if real >= 1.0 { real.round() } else { real }) / s
        };
        let corner = |look: Vec2, zoom: f32| ((area.middle() + look - size * zoom * 0.5) * s).round() / s;
        let mut z = zoom(self.draw.closer);
        if inside && self.ui.wheel != 0.0 {
            // What is under the mouse stays under the mouse.
            let under = (mouse - corner(self.draw.look, z)) / z;
            let most = 64.0 / zoom(1.0).min(64.0);
            self.draw.closer = (self.draw.closer * 1.25f32.powf(self.ui.wheel)).clamp(0.25, most.max(1.0));
            z = zoom(self.draw.closer);
            self.draw.look += mouse - (corner(self.draw.look, z) + under * z);
        }
        if inside && (engine.mouse_down(Mouse::Right) || engine.mouse_down(Mouse::Middle)) {
            self.draw.look += moved;
        }
        // It can not get lost.
        let far = (size * z + area.size) * 0.5 - 30.0;
        self.draw.look = self.draw.look.clamp(-far, far);
        let at = corner(self.draw.look, z);
        let under = ((mouse - at) / z).floor();
        let pixel = [under.x as i32, under.y as i32];
        self.use_tool(area, pixel);

        self.ui.only_in(area);
        let r = Rect { at, size: size * z };
        self.ui.rect(r.shrink(-1.0), FAINT);
        self.checks(r, cell);
        let frame = self.draw.canvas.frame;
        if self.draw.onion {
            let before = self.draw.time.before(frame as u32).map(|b| b as usize).or(frame.checked_sub(1));
            if let Some(before) = before.filter(|b| *b < self.draw.canvas.sheet.count()) {
                let icon = Icon { size: r.size, ..self.draw.icon(before) };
                self.ui.icon(r, icon, [255, 255, 255, 70]);
            }
        }
        let icon = Icon { size: r.size, ..self.draw.icon(frame) };
        self.ui.icon(r, icon, [255; 4]);

        self.ui.on_top = true;
        let shown = r.cut(area);
        if self.draw.grid && z >= 6.0 {
            let line = 1.0 / s;
            let (low, high) = ((shown.at - at) / z, (shown.end() - at) / z);
            let color = |i: i32| if i % 8 == 0 { [255, 255, 255, 46] } else { [255, 255, 255, 18] };
            for i in (low.x.ceil() as i32).max(1)..=(high.x.floor() as i32).min(cell[0] - 1) {
                self.ui.rect(Rect::new(at.x + i as f32 * z, shown.at.y, line, shown.size.y), color(i));
            }
            for i in (low.y.ceil() as i32).max(1)..=(high.y.floor() as i32).min(cell[1] - 1) {
                self.ui.rect(Rect::new(shown.at.x, at.y + i as f32 * z, shown.size.x, line), color(i));
            }
        }
        if self.draw.mirror {
            self.ui.rect(Rect::new(at.x + r.size.x * 0.5 - 0.5, shown.at.y, 1.0, shown.size.y), LEMON_SOFT);
        }
        let place = |cut: Cut| {
            let [x, y] = cut.at.map(|p| p as f32);
            Rect::new(at.x + x * z, at.y + y * z, cut.size[0] as f32 * z, cut.size[1] as f32 * z)
        };
        if let Some(cut) = self.draw.chosen {
            self.outline_of(place(cut), LEMON);
        } else if inside && self.draw.drag.is_none() && !matches!(self.draw.tool, Tool::Choose) {
            // What the next click would paint.
            let brush = matches!(self.draw.tool, Tool::Pencil | Tool::Eraser | Tool::Line | Tool::Rectangle);
            let n = if brush { self.draw.size } else { 1 };
            let under = Cut::new(pixel[0] - n / 2, pixel[1] - n / 2, n, n);
            if !under.inside(self.draw.canvas.all()).is_empty() {
                self.outline_of(place(under), LEMON_SOFT);
            }
        }
        let mut words = format!("Frame {frame}     {}%", (z * s * 100.0).round());
        if self.draw.canvas.all().has(pixel) && inside {
            words += &format!("     {}, {}", pixel[0], pixel[1]);
        }
        let wide = self.ui.width(&words, TINY) + 12.0;
        self.ui.round(Rect::new(area.at.x + 4.0, area.end().y - 19.0, wide, 16.0), DEEP, ROUND);
        self.ui.on_top = false;
        self.ui.text(&words, area.at.x + 10.0, area.end().y - 11.0, TINY, DIM, Align::Left);
        self.ui.free();
    }

    fn outline_of(&mut self, r: Rect, color: Color) {
        let (end, one) = (r.end(), 1.0);
        for side in [
            Rect::new(r.at.x - one, r.at.y - one, r.size.x + 2.0, one),
            Rect::new(r.at.x - one, end.y, r.size.x + 2.0, one),
            Rect::new(r.at.x - one, r.at.y, one, r.size.y),
            Rect::new(end.x, r.at.y, one, r.size.y),
        ] {
            self.ui.rect(side, color);
        }
    }

    /// The mouse with a tool. `p` is the pixel under it.
    fn use_tool(&mut self, area: Rect, p: [i32; 2]) {
        let (shift, alt) = (self.ui.held.shift, self.ui.held.alt);
        if self.ui.pressed(area) {
            self.ui.press = None;
            self.ui.leave_field();
            self.message.clear();
            let d = &mut self.draw;
            d.canvas.finish();
            let tool = if alt { Tool::Pick } else { d.tool };
            match tool {
                Tool::Pick => match d.canvas.get(p) {
                    Some(color) if color[3] > 0 => {
                        d.color = color;
                        if d.tool == Tool::Pick {
                            d.tool = Tool::Pencil;
                        }
                    }
                    _ => self.message = "There is no colour here".into(),
                },
                Tool::Fill => {
                    d.canvas.begin();
                    d.canvas.fill(p, d.color);
                    d.canvas.finish();
                }
                Tool::Pencil | Tool::Eraser => {
                    d.canvas.begin();
                    let from = d.last.filter(|_| shift).unwrap_or(p);
                    d.canvas.line(from, p, d.brush(tool == Tool::Eraser));
                    d.drag = Some(Drag::Paint { last: p });
                }
                Tool::Line | Tool::Rectangle => {
                    d.canvas.begin();
                    d.canvas.line(p, p, d.brush(false));
                    d.drag = Some(Drag::Shape { from: p });
                }
                Tool::Choose => match d.chosen {
                    Some(cut) if cut.has(p) => {
                        d.canvas.begin();
                        d.drag = Some(Drag::Move { grip: [p[0] - cut.at[0], p[1] - cut.at[1]] });
                    }
                    _ => {
                        d.let_go();
                        d.drag = Some(Drag::Select { from: p });
                    }
                },
            }
        }
        let d = &mut self.draw;
        match d.drag {
            Some(Drag::Paint { last }) if last != p => {
                d.canvas.line(last, p, d.brush(d.tool == Tool::Eraser));
                d.drag = Some(Drag::Paint { last: p });
            }
            Some(Drag::Shape { from }) => {
                d.canvas.restore();
                let brush = d.brush(false);
                if d.tool == Tool::Line { d.canvas.line(from, p, brush) } else { d.canvas.rectangle(from, p, brush, shift) }
            }
            Some(Drag::Select { from }) => {
                let cut = Cut::corners(from, p).inside(d.canvas.all());
                // A click selects nothing.
                d.chosen = (from != p && !cut.is_empty()).then_some(cut);
            }
            Some(Drag::Move { grip }) => {
                let to = [p[0] - grip[0], p[1] - grip[1]];
                if d.chosen.is_some_and(|c| c.at != to) {
                    self.move_part(to);
                }
            }
            _ => {}
        }
        if !self.ui.down {
            let d = &mut self.draw;
            if d.drag.take().is_some_and(|drag| matches!(drag, Drag::Paint { .. } | Drag::Shape { .. })) {
                d.last = Some(p);
            }
            d.canvas.finish();
        }
    }
}

/// Lines between the frames of a picture that is not made yet.
const BETWEEN: Color = [124, 154, 42, 255];

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("boltberry-draw-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn picture(first: u8) -> Picture {
        let rgba = (0..9 * 4 * 4).map(|i| (i as u8).wrapping_mul(29).wrapping_add(first)).collect();
        Picture { width: 9, height: 4, rgba }
    }

    #[test]
    fn a_saved_picture_reads_the_same() {
        let f = Folder::new("save");
        let path = f.0.join("a.png");
        for first in [0, 7] {
            write_picture(&path, &picture(first)).unwrap();
            assert_eq!(Picture::from_png(&std::fs::read(&path).unwrap()).unwrap(), picture(first));
        }
        assert_eq!(std::fs::read_dir(&f.0).unwrap().count(), 1, "no other file is left");
        assert_eq!((free_file(&f.0, "A").as_str(), free_file(&f.0, "B").as_str()), ("a2.png", "b.png"));
    }

    #[test]
    fn the_old_picture_stays_when_saving_fails() {
        let f = Folder::new("fails");
        let path = f.0.join("a.png");
        write_picture(&path, &picture(1)).unwrap();
        let before = std::fs::read(&path).unwrap();
        // The new file can not be written, because a folder has its name.
        std::fs::create_dir(f.0.join("a.png.new")).unwrap();
        assert!(write_picture(&path, &picture(2)).unwrap_err().contains("a.png"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // A picture that makes no sense is not written either.
        std::fs::remove_dir(f.0.join("a.png.new")).unwrap();
        assert!(write_picture(&path, &Picture { rgba: Vec::new(), ..picture(2) }).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[test]
    fn a_berry_gets_its_new_picture() {
        let place = PathBuf::from("game.berry");
        let texts = [(place.clone(), "berry A\n  color 255 0 0\n  speed = 2\n".to_string())].into();
        let mut d = Draft { place: place.clone(), texts, level: None };
        d.drawn("A", "a.png", [4, 1]).unwrap();
        assert_eq!(d.texts[&place], "berry A\n  picture \"a.png\"\n  frames 4\n  speed = 2\n");
        d.drawn("A", "b.png", [2, 3]).unwrap();
        assert!(d.texts[&place].contains("picture \"b.png\"\n  frames 2 3\n"));
        d.drawn("A", "c.png", [1, 1]).unwrap();
        assert_eq!(d.texts[&place], "berry A\n  picture \"c.png\"\n  speed = 2\n");
    }
}
