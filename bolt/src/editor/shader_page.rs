//! The shader creator: blocks that are connected with the mouse, and next to them what comes out.
//!
//! Every change is one step for undo here, and is written into the shader file a moment later.
//! The game takes it over like any other change of that file.

use super::blocks::{self, Block, EXAMPLES, GROUPS, Graph, Node, Steps, Want};
use super::panel::{COLORS, FAR, Flow, ROW};
use super::*;
use std::time::Instant;

/// How wide a block is, and how high its title and its lines are.
const WIDE: f32 = 152.0;
const HEAD: f32 = 20.0;
const LINE_HIGH: f32 = 19.0;
/// How far around a dot it can be taken.
const REACH: f32 = 9.0;
/// How much closer or farther the wheel goes. Only a few steps, so letters are not painted in
/// too many sizes.
const ZOOMS: [f32; 9] = [0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.25, 1.5, 2.0];
/// Seconds without a change before the file is written.
const WAIT: f32 = 0.4;

const BY_HAND: &str = "This shader was written by hand, so it has no blocks. It stays as it is.";

#[derive(Default)]
enum Hold {
    #[default]
    Nothing,
    /// A block out of the list, and where it was pressed.
    New(&'static Block, Vec2),
    /// A block, and where in it.
    Block(u32, Vec2),
    /// A connection from this output, or to this input, that has no other end yet.
    From((u32, usize)),
    To((u32, usize)),
    /// The whole page.
    Page,
}

#[derive(Default)]
pub struct Creator {
    path: PathBuf,
    /// Whose shader it is. None is the whole screen.
    berry: Option<String>,
    /// None if the file has no blocks that can be used. Then `why` says it.
    graph: Option<Graph>,
    why: String,
    /// What is in the file, as far as we know.
    disk: String,
    /// The text below the blocks is not what they would make.
    by_hand: bool,
    steps: Steps,
    /// Seconds until the file is written.
    wait: Option<f32>,

    /// The place in the middle of the page, and which of `ZOOMS`.
    look: Vec2,
    zoom: usize,
    hold: Hold,
    mouse: Vec2,
    /// The block under the mouse when it went down. Only this one gets the mouse.
    top: Option<u32>,
    chosen: Option<u32>,
    /// The input whose colour is open on the right side.
    painting: Option<(u32, usize)>,
    /// Where the field is that is written in.
    field: Option<Rect>,

    /// What the script would give, only for the picture on the right.
    values: [f32; 4],
    /// Where the picture goes.
    show: Option<Rect>,
    shader: Option<ShaderId>,
    table: Option<(KindId, TextureId)>,
    /// The game was just played. The Esc that ended it must not close this page too.
    back: bool,
    /// The text that the graphics card got last, and when it may get the next one.
    tried: String,
    next_try: f32,
    mistake: Option<String>,
}

/// Lines below the title that belong to outputs. A single output is in the title itself.
fn output_lines(block: &Block) -> usize {
    if block.outputs.len() > 1 { block.outputs.len() } else { 0 }
}

fn area(node: &Node) -> Rect {
    let lines = output_lines(node.block) + node.block.inputs.len();
    Rect { at: node.at, size: Vec2::new(WIDE, HEAD + lines as f32 * LINE_HIGH + if lines > 0 { 4.0 } else { 0.0 }) }
}

fn line_of(node: &Node, line: usize) -> Rect {
    Rect::new(node.at.x, node.at.y + HEAD + 1.0 + line as f32 * LINE_HIGH, WIDE, LINE_HIGH)
}

fn output_dot(node: &Node, i: usize) -> Vec2 {
    let y = if output_lines(node.block) == 0 { node.at.y + HEAD * 0.5 } else { line_of(node, i).middle().y };
    Vec2::new(node.at.x + WIDE, y)
}

fn input_dot(node: &Node, i: usize) -> Vec2 {
    Vec2::new(node.at.x, line_of(node, output_lines(node.block) + i).middle().y)
}

/// The dot of an output or input that is nearer to this place than the others.
fn near(graph: &Graph, at: Vec2, reach: f32, outputs: bool) -> Option<(u32, usize)> {
    let dots = graph.nodes.iter().flat_map(|n| {
        let count = if outputs { n.block.outputs.len() } else { n.block.inputs.len() };
        let used = (0..count).filter(move |i| outputs || n.block.inputs[*i].dot);
        used.map(move |i| ((n.id, i), if outputs { output_dot(n, i) } else { input_dot(n, i) }.distance(at)))
    });
    dots.filter(|d| d.1 <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|d| d.0)
}

/// Where a connection ends that is let go here: at a dot, or anywhere on a block.
fn end_at(graph: &Graph, at: Vec2, outputs: bool) -> Option<(u32, usize)> {
    near(graph, at, REACH, outputs).or_else(|| {
        let node = graph.nodes.iter().rev().find(|n| area(n).has(at))?;
        let alone = Graph { nodes: vec![node.clone()] };
        near(&alone, Vec2::new(if outputs { node.at.x + WIDE } else { node.at.x }, at.y), 999.0, outputs)
    })
}

fn curve(ui: &mut Ui, a: Vec2, b: Vec2, thick: f32, color: Color) {
    let bend = Vec2::new(((b.x - a.x).abs() * 0.5).clamp(20.0, 120.0), 0.0);
    let (c, d) = (a + bend, b - bend);
    let count = (a.distance(b) / 9.0).clamp(8.0, 60.0) as usize;
    let mut last = a;
    for i in 1..=count {
        let t = i as f32 / count as f32;
        let s = 1.0 - t;
        let next = a * s * s * s + c * 3.0 * s * s * t + d * 3.0 * s * t * t + b * t * t * t;
        ui.line(last, next, thick, color);
        last = next;
    }
}

fn dot(ui: &mut Ui, at: Vec2, is_on: bool, lit: bool) {
    let around = |r: f32| Rect { at: at - r, size: Vec2::splat(r * 2.0) };
    ui.round(around(5.0), PANEL, 5.0);
    ui.round(around(4.0), if is_on || lit { LEMON } else { FAINT }, 4.0);
    if !is_on && !lit {
        ui.round(around(2.0), PANEL, 2.0);
    }
}

fn color_of(value: [f32; 3]) -> [u8; 3] {
    value.map(|v| v.round().clamp(0.0, 255.0) as u8)
}

impl Creator {
    /// Takes what is in the file.
    fn read(&mut self, text: String) {
        let plain = text.replace("\r\n", "\n");
        (self.graph, self.why, self.by_hand) = match Graph::read(&plain) {
            None => (None, BY_HAND.into(), false),
            Some(Err(e)) => (None, format!("I can not read the blocks of this shader: {e}."), false),
            Some(Ok(graph)) => {
                let changed = !plain.ends_with(&graph.code());
                (Some(graph), String::new(), changed)
            }
        };
        self.disk = text;
    }

    fn code(&self) -> String {
        match &self.graph {
            Some(graph) if !self.by_hand => graph.code(),
            _ => self.disk.clone(),
        }
    }

    /// Call it before every change of the blocks.
    fn keep(&mut self, group: &str) {
        if let Some(graph) = &self.graph {
            self.steps.keep(graph, group);
            self.wait = Some(WAIT);
            self.by_hand = false;
        }
    }

    fn name(&self) -> String {
        self.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into())
    }

    /// Shows all blocks.
    fn see_all(&mut self, room: Vec2) {
        let Some(graph) = &self.graph else { return };
        let areas = || graph.nodes.iter().map(area);
        let low = areas().map(|r| r.at).reduce(Vec2::min).unwrap_or_default();
        let high = areas().map(|r| r.end()).reduce(Vec2::max).unwrap_or_default();
        self.look = (low + high) * 0.5;
        let most = (room / (high - low + 40.0)).min_element().min(1.0);
        self.zoom = ZOOMS.iter().rposition(|z| *z <= most).unwrap_or(0);
    }

    /// Where a block of this size has nothing under it.
    fn free_place(&self, block: &'static Block) -> Vec2 {
        let mut new = Node { id: 0, block, at: self.look - Vec2::new(WIDE * 0.5, 40.0), slots: Vec::new() };
        let nodes = self.graph.as_ref().map_or(&[][..], |g| &g.nodes);
        while nodes.iter().any(|n| area(n).cut(area(&new).shrink(-6.0)).size.min_element() > 0.0) {
            new.at.y += 24.0;
        }
        new.at
    }

    fn connect(&mut self, from: (u32, usize), to: (u32, usize)) -> Result<(), String> {
        let Some(mut new) = self.graph.clone() else { return Ok(()) };
        new.connect(from, to)?;
        self.keep("");
        self.graph = Some(new);
        Ok(())
    }
}

impl Editor {
    /// The button on the right side that opens the creator, for the chosen shader or a new one.
    pub(super) fn creator_button(&mut self, f: &mut Flow, berry: Option<&str>, file: Option<&str>) {
        let r = f.row(ROW);
        if self.ui.over(r) {
            self.hint = "Make a shader out of blocks, without writing anything".into();
        }
        if !self.ui.sign_button(r, Some(Sign::Piece), "Shader creator", Style::Plain) {
            return;
        }
        let berry = berry.map(String::from);
        if let Some(name) = file.map(String::from) {
            self.later(move |e, _| e.open_creator(&name, berry));
        } else {
            self.new_blocks(berry);
        }
    }

    /// A new file with blocks for this berry, and opens it.
    fn new_blocks(&mut self, berry: Option<String>) {
        match self.new_shader("shader", &Graph::new().source()) {
            Ok(name) => self.later(move |e, g| {
                let message = format!("{name} is new. Click an example on the left, or connect blocks");
                let line = format!("\"{name}\"");
                if e.apply(g, "", &message, true, |d| d.put(berry.as_deref(), "shader", Some(&line))) {
                    e.open_creator(&name, berry);
                }
            }),
            Err(e) => self.message = e,
        }
    }

    fn open_creator(&mut self, name: &str, berry: Option<String>) {
        self.save();
        let path = self.folder().join(name);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => return self.message = format!("I can not read {name}: {e}"),
        };
        let old = std::mem::take(&mut self.creator);
        // The graphics card keeps every shader, so the same one is used again.
        self.creator = Creator { path, berry, shader: old.shader, table: old.table, values: [0.5; 4], ..Creator::default() };
        self.creator.read(text);
        self.creator.see_all(self.creator_area().size);
        self.page = Page::Shader;
        (self.brush, self.painter.on) = (None, false);
        self.ui.leave_field();
    }

    fn close_creator(&mut self) {
        self.message.clear();
        self.save_shader();
        self.page = Page::Scene;
        self.ui.leave_field();
    }

    /// Writes the shader when nothing changed for a moment, and looks for changes from outside.
    pub(super) fn tick_shader(&mut self, dt: f32) {
        if let Some(wait) = &mut self.creator.wait {
            *wait -= dt;
            if *wait <= 0.0 && !self.ui.down {
                self.save_shader();
            }
        } else if self.page == Page::Shader && self.clock % 1.0 < dt && !self.ui.down {
            self.look_at_shader();
        }
    }

    /// Takes over what another program wrote. True if it did.
    fn look_at_shader(&mut self) -> bool {
        let c = &mut self.creator;
        let Ok(text) = std::fs::read_to_string(&c.path) else { return false };
        if text == c.disk {
            return false;
        }
        if let Some(graph) = &c.graph {
            c.steps.keep(graph, "");
        }
        c.read(text);
        c.wait = None;
        self.message = "Another program changed this shader, so I took its version. Ctrl+Z brings yours back".into();
        true
    }

    pub(super) fn save_shader(&mut self) {
        if self.creator.wait.is_none() || self.look_at_shader() {
            return;
        }
        let c = &mut self.creator;
        let Some(graph) = &c.graph else { return };
        let text = graph.source();
        match std::fs::write(&c.path, &text) {
            Ok(()) => (c.disk, c.wait) = (text, None),
            Err(e) => {
                c.wait = Some(1.0); // It is tried again after this.
                self.message = format!("I can not save {}: {e}", c.name());
            }
        }
    }

    pub(super) fn undo_shader(&mut self, back: bool) {
        self.ui.leave_field();
        let c = &mut self.creator;
        let mut graph = c.graph.take().unwrap_or_else(Graph::new);
        let done = c.steps.go(&mut graph, back);
        if done || c.why.is_empty() {
            c.graph = Some(graph);
        }
        if done {
            (c.wait, c.by_hand, c.painting) = (Some(WAIT), false, None);
            c.why.clear();
        }
        self.message = match (done, back) {
            (false, _) => "There is nothing more",
            (_, true) => "Undone",
            _ => "Done again",
        }
        .into();
    }

    fn creator_area(&self) -> Rect {
        let size = self.ui.size - Vec2::new(SIDE + PANEL_WIDE, TOP + BAR);
        Rect { at: Vec2::new(SIDE, TOP), size: size.max(Vec2::splat(40.0)) }
    }

    pub(super) fn shader_page(&mut self, engine: &Engine) {
        if self.ui.press.is_some() && !self.creator.field.is_some_and(|r| r.has(self.ui.mouse)) {
            // Every number was already taken over while it was written.
            self.ui.leave_field();
        }
        self.creator.field = None;
        if self.ui.press.is_some() {
            self.message.clear();
        }
        // The blocks first: the sides cover what looks out of the page.
        if self.creator.graph.is_some() {
            self.block_page(engine);
        } else {
            self.no_blocks();
        }
        self.block_list();
        self.shader_side();
        self.creator_keys();
        self.creator.back = false;
        if self.ui.released {
            self.creator.hold = Hold::Nothing;
            self.creator.steps.end_group();
        }
    }

    fn creator_keys(&mut self) {
        if self.ui.focus.is_some() {
            return;
        }
        let pressed = |ui: &Ui, key| ui.presses.iter().any(|p| p.key == Some(key));
        if pressed(&self.ui, Key::Escape) && !self.creator.back {
            if matches!(self.creator.hold, Hold::Nothing | Hold::Page) {
                return self.later(|e, _| e.close_creator());
            }
            self.creator.hold = Hold::Nothing;
        }
        if (pressed(&self.ui, Key::Delete) || pressed(&self.ui, Key::Backspace)) && matches!(self.creator.hold, Hold::Nothing) {
            self.remove_shader_block();
        }
    }

    fn remove_shader_block(&mut self) {
        let c = &mut self.creator;
        let Some((id, mut graph)) = c.chosen.zip(c.graph.clone()) else { return };
        if graph.remove(id) {
            c.keep("");
            (c.graph, c.chosen, c.painting) = (Some(graph), None, None);
        } else {
            self.message = "The result must stay, or there is nothing to see".into();
        }
    }

    /// For a shader that has no blocks.
    fn no_blocks(&mut self) {
        let area = self.creator_area();
        self.ui.rect(area, DEEP);
        let wide = 300.0;
        let mut f = Flow { x: area.middle().x - wide * 0.5, y: area.middle().y - 50.0, wide };
        self.ui.strong(&self.creator.name(), f.x, f.y, 12.0, TEXT, Align::Left);
        f.y += 14.0;
        f.y += self.ui.lines(&self.creator.why.clone(), f.x, f.y, SMALL, wide, DIM) + 8.0;
        let r = f.row(ROW + 2.0);
        if self.ui.sign_button(r.column(0, 2), Some(Sign::Plus), "New one with blocks", Style::Main) {
            let berry = self.creator.berry.clone();
            self.new_blocks(berry);
        }
        if self.ui.sign_button(r.column(1, 2), Some(Sign::Back), "Back", Style::Plain) {
            self.later(|e, _| e.close_creator());
        }
    }

    /// The list on the left: examples, and all blocks.
    fn block_list(&mut self) {
        let side = Rect::new(0.0, TOP, SIDE, self.ui.size.y - TOP - BAR);
        self.ui.rect(side, PANEL);
        self.ui.rect(Rect::new(SIDE - 1.0, TOP, 1.0, side.size.y), LINE);
        let count = EXAMPLES.len() + GROUPS.iter().map(|g| g.1.len()).sum::<usize>();
        let high = count as f32 * 20.0 + (GROUPS.len() + 1) as f32 * 26.0 + 12.0;
        let down = self.ui.scroll("blocks", side, high);
        self.ui.only_in(side);
        let mut y = TOP + 4.0 - down;
        let works = self.creator.graph.is_some();
        let head = |ui: &mut Ui, y: &mut f32, name: &str| {
            ui.strong(name, 15.0, *y + 14.0, SMALL, DIM, Align::Left);
            *y += 26.0;
        };
        head(&mut self.ui, &mut y, "Examples");
        for (name, sign, words) in EXAMPLES {
            let r = Rect::new(7.0, y, SIDE - 15.0, 19.0);
            y += 20.0;
            if self.ui.over(r) {
                self.hint = "Takes the place of all your blocks. Ctrl+Z brings them back".into();
            }
            if self.ui.row(r, Some(sign), name, false) && works {
                self.creator.keep("");
                self.creator.graph = Graph::from_words(words).ok();
                (self.creator.chosen, self.creator.painting) = (None, None);
                self.creator.see_all(self.creator_area().size);
                self.message = format!("{name}. Change the numbers and see what happens");
            }
        }
        for (group, blocks) in &GROUPS {
            head(&mut self.ui, &mut y, group);
            for block in blocks.iter() {
                let r = Rect::new(7.0, y, SIDE - 15.0, 19.0);
                y += 20.0;
                if self.ui.over(r) {
                    self.hint = format!("{}. Click, or drag it to its place", block.help);
                }
                if self.ui.row(r, Some(block.sign), block.name, false) && works {
                    self.creator.hold = Hold::New(block, self.ui.mouse);
                }
            }
        }
        self.ui.free();

        let Hold::New(block, from) = self.creator.hold else { return };
        let mouse = self.ui.mouse;
        let page = self.creator_area();
        if self.ui.released {
            let c = &mut self.creator;
            let at = if page.has(mouse) {
                Some((mouse - page.middle()) / ZOOMS[c.zoom] + c.look - Vec2::new(WIDE * 0.5, HEAD * 0.5))
            } else {
                (mouse.distance(from) < 6.0).then(|| c.free_place(block))
            };
            if let Some(at) = at {
                c.keep("");
                c.chosen = c.graph.as_mut().map(|g| g.add(block, at.round()));
            }
        } else if mouse.distance(from) >= 6.0 {
            let r = Rect::new(mouse.x - 50.0, mouse.y - 10.0, 100.0, 20.0);
            self.ui.cover_texts(r);
            self.ui.framed(r, LEMON_DEEP, LEMON);
            self.ui.sign(block.sign, r.at.x + 13.0, r.middle().y, false, LEMON);
            self.ui.text(block.name, r.at.x + 25.0, r.middle().y, SMALL, LEMON, Align::Left);
        }
    }

    /// The blocks and their connections.
    fn block_page(&mut self, engine: &Engine) {
        let page = self.creator_area();
        let s = self.ui.scale;
        let mouse = self.ui.mouse;
        let inside = page.has(mouse);
        let c = &mut self.creator;
        let moved = mouse - std::mem::replace(&mut c.mouse, mouse);
        if inside && self.ui.wheel != 0.0 && matches!(c.hold, Hold::Nothing) {
            // What is under the mouse stays under the mouse.
            let before = (mouse - page.middle()) / ZOOMS[c.zoom];
            c.zoom = (c.zoom as i32 + self.ui.wheel.signum() as i32).clamp(0, ZOOMS.len() as i32 - 1) as usize;
            c.look += before - (mouse - page.middle()) / ZOOMS[c.zoom];
        }
        let right = engine.mouse_down(Mouse::Right);
        if inside && engine.mouse_pressed(Mouse::Right).is_some() && matches!(c.hold, Hold::Nothing) {
            c.hold = Hold::Page;
        }
        if matches!(c.hold, Hold::Page) {
            c.look -= moved / ZOOMS[c.zoom];
            if !right && !self.ui.down {
                c.hold = Hold::Nothing;
            }
        }
        let zoom = ZOOMS[c.zoom];

        self.ui.rect(page, DEEP);
        self.ui.only_in(page);
        // On whole pixels, so nothing shivers while it is moved.
        let from = ((page.middle() - c.look * zoom) * s).round() / s;
        // Points that show how far everything was moved.
        let step = 32.0 * if zoom < 0.8 { 2.0 } else { 1.0 };
        let (low, high) = ((page.at - from) / zoom / step, (page.end() - from) / zoom / step);
        for x in low.x.ceil() as i32..=high.x as i32 {
            for y in low.y.ceil() as i32..=high.y as i32 {
                let at = from + Vec2::new(x as f32, y as f32) * step * zoom;
                self.ui.rect(Rect { at: at - 0.5, size: Vec2::ONE }, LINE);
            }
        }

        self.ui.zoomed(from, zoom);
        let mouse = self.ui.mouse;
        let graph = self.creator.graph.clone().expect("was asked before");
        if self.ui.press.is_some() || !self.ui.down {
            // Dots stick out a bit.
            let top = graph.nodes.iter().rev().find(|n| area(n).shrink(-4.0).has(mouse) && inside);
            self.creator.top = top.map(|n| n.id);
        }
        self.wires(&graph, mouse, inside);
        // Dots before blocks and their fields, but not through a block that lies on top.
        let own = |found: Option<(u32, usize)>| found.filter(|f| self.creator.top.is_none_or(|t| t == f.0));
        let (output, input) = (own(near(&graph, mouse, REACH, true)), own(near(&graph, mouse, REACH, false)));
        if inside && self.ui.press.is_some() && matches!(self.creator.hold, Hold::Nothing) {
            let c = &mut self.creator;
            let taken = input.and_then(|to| c.graph.as_mut()?.slot(to)?.from);
            c.hold = match (output, input, taken) {
                (Some(from), ..) => Hold::From(from),
                (_, Some(to), Some(from)) => {
                    // Pulls the connection off. It can go to another place, or away.
                    c.keep("");
                    if let Some(slot) = c.graph.as_mut().and_then(|g| g.slot(to)) {
                        slot.from = None;
                    }
                    Hold::From(from)
                }
                (_, Some(to), _) => Hold::To(to),
                _ => Hold::Nothing,
            };
            if !matches!(c.hold, Hold::Nothing) {
                self.ui.press = None;
            }
        }
        let (press, far) = (self.ui.press, Vec2::splat(-1e6));
        for node in &graph.nodes {
            // Only the block on top gets the mouse.
            self.ui.mouse = if self.creator.top == Some(node.id) && inside { mouse } else { far };
            self.draw_block(&graph, node);
        }
        self.ui.mouse = mouse;
        if inside && press.is_some() {
            let c = &mut self.creator;
            c.chosen = c.top;
            if c.painting.is_some_and(|p| Some(p.0) != c.top) {
                c.painting = None;
            }
            // Nothing in the block took it, so it is for the block itself.
            if self.ui.press.take().is_some() {
                c.hold = match c.top.and_then(|id| graph.node(id)) {
                    Some(node) => Hold::Block(node.id, mouse - node.at),
                    None => Hold::Page,
                };
            }
            // What was touched last lies on top.
            if let (Some(top), Some(graph)) = (c.top, &mut c.graph) {
                graph.nodes.sort_by_key(|n| n.id == top);
            }
        }
        if let Hold::Block(id, grab) = self.creator.hold {
            let to = (mouse - grab).round();
            if graph.node(id).is_some_and(|n| n.at != to) {
                self.creator.keep("move");
                if let Some(node) = self.creator.graph.as_mut().and_then(|g| g.nodes.iter_mut().find(|n| n.id == id)) {
                    node.at = to;
                }
            }
        }
        self.ui.flat();
        self.ui.free();
    }

    /// Draws the connections, and connects when the mouse lets go.
    fn wires(&mut self, graph: &Graph, mouse: Vec2, inside: bool) {
        for node in &graph.nodes {
            for (i, slot) in node.slots.iter().enumerate() {
                if let Some((node_from, from)) = slot.from.and_then(|(id, i)| Some((graph.node(id)?, i))) {
                    let lit = [Some(node.id), Some(node_from.id)].contains(&self.creator.chosen);
                    curve(&mut self.ui, output_dot(node_from, from), input_dot(node, i), 1.6, if lit { LEMON } else { FAINT });
                }
            }
        }
        let end = |outputs: bool| end_at(graph, mouse, outputs).filter(|_| inside);
        let (from, to) = match self.creator.hold {
            Hold::From(from) => (Some(from), end(false)),
            Hold::To(to) => (end(true), Some(to)),
            _ => return,
        };
        let place = |outputs: bool, end: Option<(u32, usize)>| {
            let found = end.and_then(|(id, i)| graph.node(id).map(|n| if outputs { output_dot(n, i) } else { input_dot(n, i) }));
            found.unwrap_or(mouse)
        };
        curve(&mut self.ui, place(true, from), place(false, to), 1.6, LEMON);
        if self.ui.released
            && let (Some(from), Some(to)) = (from, to)
            && let Err(e) = self.creator.connect(from, to)
        {
            self.message = format!("Not connected. {e}");
        }
    }

    fn draw_block(&mut self, graph: &Graph, node: &Node) {
        let block = node.block;
        let r = area(node);
        let chosen = self.creator.chosen == Some(node.id);
        self.ui.cover_texts(r);
        self.ui.round(r.shrink(-1.0), if chosen { LEMON } else { LIT }, ROUND + 1.0);
        self.ui.round(r, PANEL, ROUND);
        let head = Rect::new(r.at.x, r.at.y, WIDE, HEAD);
        self.ui.round(head, if chosen { LEMON_DEEP } else { BUTTON }, ROUND);
        self.ui.sign(block.sign, r.at.x + 14.0, head.middle().y, false, if chosen { LEMON } else { DIM });
        self.ui.strong(block.name, r.at.x + 26.0, head.middle().y, SMALL, if chosen { LEMON } else { TEXT }, Align::Left);
        if self.ui.over(head) {
            self.hint = block.help.into();
        }
        let used = |i: usize| graph.nodes.iter().flat_map(|n| &n.slots).any(|s| s.from == Some((node.id, i)));
        let holds_to = matches!(self.creator.hold, Hold::To(_));
        let holds_from = matches!(self.creator.hold, Hold::From(_));
        for (i, output) in block.outputs.iter().enumerate() {
            let at = output_dot(node, i);
            if output_lines(block) > 0 {
                self.ui.text(output.name, at.x - 10.0, at.y, SMALL, DIM, Align::Right);
            }
            let lit = holds_to || self.ui.mouse.distance(at) <= REACH;
            dot(&mut self.ui, at, used(i), lit);
        }
        for (i, (input, slot)) in block.inputs.iter().zip(&node.slots).enumerate() {
            let line = line_of(node, output_lines(block) + i);
            let y = line.middle().y;
            self.ui.text(input.name, r.at.x + 10.0, y, SMALL, DIM, Align::Left);
            if input.dot {
                let at = input_dot(node, i);
                let lit = holds_from || self.ui.mouse.distance(at) <= REACH;
                dot(&mut self.ui, at, slot.from.is_some(), lit);
            }
            if slot.from.is_none() {
                let room = Rect::new(line.end().x - 86.0, line.at.y + 1.0, 80.0, LINE_HIGH - 2.0);
                self.input_value(node, i, room);
            }
        }
    }

    /// What stands at an input that is not connected.
    fn input_value(&mut self, node: &Node, i: usize, r: Rect) {
        let (input, value) = (&node.block.inputs[i], node.slots[i].value);
        let id = format!("block {} {i}", node.id);
        let mut new = value;
        let part = |from: f32, wide: f32| Rect::new(r.at.x + from, r.at.y, wide, r.size.y);
        match input.want {
            Want::Place => self.ui.text("here", r.end().x - 2.0, r.middle().y, SMALL, FAINT, Align::Right),
            Want::Picture => self.ui.text("the picture", r.end().x - 2.0, r.middle().y, SMALL, FAINT, Align::Right),
            Want::Number(Some([low, high])) => {
                let at = ((value[0] - low) / (high - low) * 255.0).round().clamp(0.0, 255.0) as u8;
                if let Some(at) = self.ui.slider(&format!("{id} bar"), part(0.0, 36.0), at) {
                    let exact = low + at as f32 / 255.0 * (high - low);
                    let digits = if high - low > 50.0 { 1.0 } else { 100.0 };
                    new[0] = (exact * digits).round() / digits;
                }
                if let Some(n) = self.creator_number(&id, part(41.0, 39.0), value[0], 0.1) {
                    new[0] = n;
                }
            }
            Want::Number(None) | Want::Any => {
                let step = if value[0].abs() < 1.0 { 0.05 } else if value[0].abs() < 10.0 { 0.5 } else { 1.0 };
                if let Some(n) = self.creator_number(&id, part(18.0, 62.0), value[0], step) {
                    new[0] = n;
                }
            }
            Want::Color => {
                let [red, green, blue] = color_of(value);
                let place = part(41.0, 39.0).shrink(3.0);
                let open = self.creator.painting == Some((node.id, i));
                self.ui.framed(place.shrink(-1.0), [red, green, blue, 255], if open { LEMON } else { FAINT });
                if self.ui.pressed(place) {
                    self.ui.press = None;
                    self.creator.painting = (!open).then_some((node.id, i));
                }
            }
            Want::Choice => {
                let now = blocks::choice(value[0]);
                for n in 1..=4 {
                    let place = part((n - 1) as f32 * 20.5, 18.5);
                    if self.ui.button(place, &n.to_string(), if n == now { Style::On } else { Style::Plain }) {
                        new[0] = n as f32;
                    }
                }
            }
            Want::Tick => {
                let on = value[0] > 0.5;
                if self.ui.button(part(46.0, 34.0), if on { "Yes" } else { "No" }, if on { Style::On } else { Style::Plain }) {
                    new[0] = !on as u8 as f32;
                }
            }
        }
        if new != value {
            self.set_input((node.id, i), new);
        }
    }

    /// A number field that remembers where it is while something is written in it.
    fn creator_number(&mut self, id: &str, r: Rect, value: f32, step: f32) -> Option<f32> {
        let new = self.ui.number(id, r, value, step, false);
        if self.ui.focus.as_deref() == Some(id) {
            self.creator.field = Some(self.ui.on_screen(r));
        }
        new
    }

    fn set_input(&mut self, place: (u32, usize), value: [f32; 3]) {
        self.creator.keep(&format!("value {place:?}"));
        if let Some(slot) = self.creator.graph.as_mut().and_then(|g| g.slot(place)) {
            slot.value = value;
        }
    }

    /// The right side: how it looks, and more about the chosen block.
    fn shader_side(&mut self) {
        let size = self.ui.size;
        let r = Rect::new(size.x - PANEL_WIDE, TOP, PANEL_WIDE, size.y - TOP - BAR);
        self.ui.rect(r, PANEL);
        self.ui.rect(Rect::new(r.at.x, r.at.y, 1.0, r.size.y), LINE);
        self.ui.only_in(r);
        let mut f = Flow { x: r.at.x + 12.0, y: r.at.y + 9.0, wide: PANEL_WIDE - 24.0 };
        let head = f.row(ROW);
        let name = self.ui.fit(&self.creator.name(), 12.0, f.wide - 64.0);
        self.ui.strong(&name, f.x, head.middle().y, 12.0, TEXT, Align::Left);
        let back = Rect::new(head.end().x - 56.0, head.at.y, 56.0, ROW);
        if self.ui.sign_button(back, Some(Sign::Back), "Back", Style::Plain) {
            self.later(|e, _| e.close_creator());
        }
        let screen = Rect::new(f.x, f.y, f.wide, (r.size.y * 0.4).min(f.wide));
        self.ui.framed(screen, DEEP, LINE);
        self.creator.show = Some(screen);
        f.y = screen.end().y + 6.0;
        if self.creator.berry.is_none() {
            f.note(&mut self.ui, "Shown on one picture. In the game it is for the whole screen.");
        }
        if let Some(mistake) = self.creator.mistake.clone() {
            let from = f.y;
            // The box is drawn first, so how high the words are must be known before.
            let lines = (self.ui.width(&mistake, TINY) / (f.wide - 28.0)).ceil() + 1.0;
            self.ui.round(Rect::new(f.x, from, f.wide, lines * 14.5 + 8.0), RED, ROUND);
            self.ui.lines(&mistake, f.x + 8.0, from + 4.0, TINY, f.wide - 16.0, TEXT);
            f.y = from + lines * 14.5 + 14.0;
        }
        if self.creator.by_hand {
            f.note(&mut self.ui, "The text below the blocks was changed by hand. As soon as you change a block, it is written new.");
        }
        self.script_part(&mut f);
        self.paint_part(&mut f);
        let chosen = self.creator.chosen.and_then(|id| self.creator.graph.as_ref()?.node(id).cloned());
        if let Some(node) = chosen {
            f.title(&mut self.ui, node.block.sign, node.block.name);
            f.note(&mut self.ui, &format!("{}.", node.block.help));
            if !node.is_result() && self.ui.sign_button(f.row(ROW), Some(Sign::Trash), "Remove", Style::Plain) {
                self.remove_shader_block();
            }
        }
        self.ui.free();
    }

    /// Values that the script will give. Here they can be tried.
    fn script_part(&mut self, f: &mut Flow) {
        let used = self.creator.graph.as_ref().map(Graph::script_values).unwrap_or_default();
        if used.is_empty() {
            return;
        }
        f.title(&mut self.ui, Sign::Code, "Values from the script");
        let program = self.program();
        let names: Vec<String> = match &self.creator.berry {
            Some(berry) => {
                let kind = program.kinds.iter().find(|k| k.name == *berry);
                let own = kind.and_then(|k| Some((k, k.shader.as_ref()?)));
                own.map_or(Vec::new(), |(k, s)| s.own.iter().map(|c| k.columns[*c].0.clone()).collect())
            }
            None => program.game.shader.iter().flat_map(|s| &s.own).map(|p| program.shared[*p].0.clone()).collect(),
        };
        for n in &used {
            let name = names.get(n - 1).cloned().unwrap_or_else(|| format!("Value {n}"));
            let r = f.named(&mut self.ui, &name);
            let now = self.creator.values[n - 1];
            if self.ui.over(r) {
                self.hint = "Only to try it here. In the game the script gives the value".into();
            }
            let bar = Rect::new(r.at.x, r.at.y, r.size.x - 50.0, r.size.y);
            let at = (now * 255.0).round().clamp(0.0, 255.0) as u8;
            if let Some(at) = self.ui.slider(&format!("try {n}"), bar, at) {
                self.creator.values[n - 1] = (at as f32 / 2.55).round() / 100.0;
            }
            let field = Rect::new(r.end().x - 44.0, r.at.y, 44.0, r.size.y);
            if let Some(new) = self.creator_number(&format!("try number {n}"), field, now, 0.1) {
                self.creator.values[n - 1] = new;
            }
        }
        if used.last().is_some_and(|n| *n > names.len()) {
            let file = self.creator.name();
            f.note(&mut self.ui, &format!("The script does not give all of them yet. Write their names behind the file, like: shader \"{file}\" power"));
        }
    }

    /// The colour that was clicked in a block.
    fn paint_part(&mut self, f: &mut Flow) {
        let Some((id, i)) = self.creator.painting else { return };
        let slot = self.creator.graph.as_ref().and_then(|g| g.node(id)).and_then(|n| Some((n.block.inputs.get(i)?, n.slots.get(i)?.clone())));
        // It is gone, or something is connected now.
        let Some((input, slot)) = slot.filter(|s| s.1.from.is_none()) else { return self.creator.painting = None };
        let now = color_of(slot.value);
        let mut new = now;
        f.title(&mut self.ui, Sign::Drop, input.name);
        let cell = (f.wide + 5.0) / 8.0;
        for (i, color) in COLORS.into_iter().enumerate() {
            let place = Rect::new(f.x + (i % 8) as f32 * cell, f.y + (i / 8) as f32 * 18.0, cell - 5.0, 13.0);
            self.ui.framed(place, [color[0], color[1], color[2], 255], if color == now { LEMON } else { LINE });
            if self.ui.pressed(place) {
                new = color;
            }
        }
        f.y += 39.0;
        for (part, label) in ["Red", "Green", "Blue"].into_iter().enumerate() {
            let r = f.named(&mut self.ui, label);
            f.y -= FAR;
            let bar = Rect::new(r.at.x, r.at.y, r.size.x - 34.0, r.size.y);
            self.ui.text(&now[part].to_string(), r.end().x, r.middle().y, SMALL, DIM, Align::Right);
            if let Some(value) = self.ui.slider(&format!("paint {label}"), bar, now[part]) {
                new[part] = value;
            }
        }
        f.y += FAR;
        if new != now {
            self.set_input((id, i), new.map(f32::from));
        }
    }

    /// Gives the shader to the graphics card and draws the berry with it. Gives back how the
    /// window is seen. On other pages there is nothing to draw.
    pub(super) fn show_creator(&mut self, engine: &mut Engine, page: Page) -> Eye {
        if let Some((table, _)) = self.creator.table {
            engine.berries.table_mut(table).clear();
        }
        let (Page::Shader, Some(place)) = (page, self.creator.show) else { return self.eye() };
        let code = self.creator.code();
        let c = &mut self.creator;
        if code != c.tried && self.clock >= c.next_try {
            let start = Instant::now();
            let new = match c.shader {
                Some(id) => engine.replace_shader(id, &code).map(|_| id),
                None => engine.add_shader(&code),
            };
            c.mistake = None;
            match new {
                Ok(id) => c.shader = Some(id),
                Err(e) => c.mistake = Some(e.split_whitespace().collect::<Vec<_>>().join(" ")),
            }
            c.tried = code;
            // Slow graphics cards get fewer of them, so dragging stays smooth.
            c.next_try = self.clock + start.elapsed().as_secs_f32() * 2.0;
        }

        let program = self.program();
        let picture = |i: &usize| matches!(program.kinds[*i].picture, boltberry_script::Picture::File(_));
        let kind = match &self.creator.berry {
            Some(berry) => program.kinds.iter().position(|k| k.name == *berry),
            // The screen has no picture of its own here, so any berry is taken.
            None => (0..program.kinds.len()).find(picture),
        };
        let ball = Icon { texture: self.play.pictures.ball, uv: [0, 0, u16::MAX, u16::MAX], size: Vec2::splat(100.0) };
        let icon = kind.and_then(|k| self.icon(k)).unwrap_or(ball);
        let color = kind.filter(|_| self.creator.berry.is_some()).map_or([255; 4], |k| program.kinds[k].color);
        let size = icon.size.abs().max(Vec2::splat(0.01));

        // The berry is as big as in the game, and the camera so close that it fills the place.
        // So the shader gets the same `size` as in the game.
        let s = self.ui.scale;
        let window = self.ui.size * s;
        let zoom = (place.shrink(12.0).size * s / size).min_element().max(0.001);
        let center = (window * 0.5 - place.middle() * s) * Vec2::new(1.0, -1.0) / zoom;
        let eye = Eye { zoom, center, window, angle: 0.0 };
        engine.camera = Camera::flat(eye.center, eye.window / eye.zoom);
        engine.screen = engine.camera;
        let c = &mut self.creator;
        let table = match c.table {
            Some((table, texture)) if texture == icon.texture => table,
            _ => {
                let new = engine.berries.add_kind(Kind {
                    texture: icon.texture,
                    blend: Blend::Soft,
                    // In front of the boxes of the editor.
                    layer: 992.0,
                    look: Look::new(Vec2::ONE),
                    reach: 0.0,
                    fields: vec![0.0; 4],
                    half: None,
                    visible: true,
                    fixed: false,
                });
                c.table = Some((new, icon.texture));
                new
            }
        };
        let berries = engine.berries.table_mut(table);
        let row = berries.add(0.0, 0.0);
        berries.looks_mut()[row] = Look { color, uv: icon.uv, size };
        for (i, value) in c.values.into_iter().enumerate() {
            berries.column_mut(OWN + i)[row] = value;
        }
        // Nobody else counts the time for shaders while the scene is not seen.
        engine.eye.time = self.clock;
        if let Some(shader) = c.shader {
            engine.eye.shaded.push((table, shader, std::array::from_fn(|i| Some(OWN + i))));
        }
        eye
    }

    /// All tables of the engine are new.
    pub(super) fn forget_creator_table(&mut self) {
        (self.creator.table, self.creator.back) = (None, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_end_at_the_nearest_dot() {
        let graph = Graph::from_words("1 result 400 0; 2 position 0 0; 3 move 200 0").unwrap();
        let spot = output_dot(graph.node(2).unwrap(), 2);
        assert_eq!(near(&graph, spot + 3.0, REACH, true), Some((2, 2)));
        assert_eq!(near(&graph, spot, REACH, false), None);
        // Anywhere in a line of a block is enough.
        let line = line_of(graph.node(3).unwrap(), 1).middle();
        assert_eq!(end_at(&graph, line, false), Some((3, 1)));
        // What can not be connected is never found.
        assert_eq!(end_at(&graph, line_of(graph.node(1).unwrap(), 1).middle(), false), Some((1, 0)));
        assert_eq!(end_at(&graph, Vec2::new(900.0, 900.0), false), None);
    }

    #[test]
    fn a_file_tells_if_it_was_changed_by_hand() {
        let mut c = Creator::default();
        let source = Graph::new().source();
        c.read(source.replace('\n', "\r\n"));
        assert!(c.graph.is_some() && !c.by_hand);
        c.read(source.replace("return", "return 0.5 *"));
        assert!(c.graph.is_some() && c.by_hand && c.code().contains("0.5 *"));
        c.read("fn pixel(in: Pixel) -> vec4<f32> { return in.color; }".into());
        assert!(c.graph.is_none() && c.why == BY_HAND);
    }
}
