//! Shaders made of blocks: what blocks there are, how they are connected, and the WGSL that
//! comes out of them.
//!
//! The blocks are kept inside the shader file, in one comment at its top. So the file works
//! everywhere like one that was written by hand, and there is nothing else to keep with it.

use super::signs::Sign;
use boltberry::Vec2;
use std::collections::HashMap;

/// How the line with the blocks begins. The number is there in case the form changes one day.
const MARK: &str = "//# boltberry blocks 1:";

/// What goes through a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Is {
    Number,
    /// Two numbers: across and down.
    Place,
    Color,
}

/// What an input takes, and what stands there while nothing is connected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Want {
    /// With its lowest and highest value if a slider makes sense.
    Number(Option<[f32; 2]>),
    /// Where this pixel is.
    Place,
    /// The colour of the picture here.
    Picture,
    /// A colour of its own.
    Color,
    /// Anything. The block works with the richest of what is connected.
    Any,
    /// One of the values that the script gives. Nothing can be connected.
    Choice,
    /// Yes or no. Nothing can be connected.
    Tick,
}

pub struct Input {
    pub name: &'static str,
    pub want: Want,
    pub start: [f32; 3],
    /// False for what can only be set at the block.
    pub dot: bool,
}

pub struct Output {
    pub name: &'static str,
    /// None is the same as the richest input.
    is: Option<Is>,
    /// How it is written. `#` is the name of the block.
    code: &'static str,
}

/// One kind of block. In its code `#` is the name of the block and `$0` its first input.
pub struct Block {
    /// How the file calls it. It can never change.
    pub word: &'static str,
    pub name: &'static str,
    pub sign: Sign,
    pub help: &'static str,
    pub inputs: &'static [Input],
    pub outputs: &'static [Output],
    code: &'static str,
    /// Another code for colours, if how much can be seen needs care.
    color_code: &'static str,
    /// A function that it needs.
    needs: &'static str,
}

const fn number(name: &'static str, start: f32) -> Input {
    Input { name, want: Want::Number(None), start: [start, 0.0, 0.0], dot: true }
}
const fn slide(name: &'static str, start: f32, low: f32, high: f32) -> Input {
    Input { name, want: Want::Number(Some([low, high])), start: [start, 0.0, 0.0], dot: true }
}
const fn any(name: &'static str, start: f32) -> Input {
    Input { name, want: Want::Any, start: [start, 0.0, 0.0], dot: true }
}
const fn place() -> Input {
    Input { name: "Place", want: Want::Place, start: [0.0; 3], dot: true }
}
const fn picture() -> Input {
    Input { name: "Colour", want: Want::Picture, start: [0.0; 3], dot: true }
}
const fn color(name: &'static str, start: [f32; 3]) -> Input {
    Input { name, want: Want::Color, start, dot: true }
}
const fn out(name: &'static str, is: Is, code: &'static str) -> Output {
    Output { name, is: Some(is), code }
}
const fn same() -> Output {
    Output { name: "Result", is: None, code: "#" }
}
const fn block(
    (word, name, sign): (&'static str, &'static str, Sign),
    help: &'static str,
    inputs: &'static [Input],
    outputs: &'static [Output],
    code: &'static str,
) -> Block {
    Block { word, name, sign, help, inputs, outputs, code, color_code: "", needs: "" }
}

/// The most that can be seen around a place, for a line around the picture.
const AROUND: &str = "fn around(uv: vec2<f32>, far: vec2<f32>) -> f32 {
    var most = 0.0;
    for (var i = 0; i < 12; i++) {
        let a = f32(i) * 0.5236;
        most = max(most, picture(uv + vec2(cos(a), sin(a)) * far).a);
    }
    return most;
}
";
/// The same, but soft: less with every step away from the picture.
const SOFT_AROUND: &str = "fn soft_around(uv: vec2<f32>, far: vec2<f32>) -> f32 {
    var sum = 0.0;
    for (var i = 0; i < 36; i++) {
        let a = f32(i) * 0.5236;
        let step = f32(i / 12 + 1) / 3.0;
        sum += picture(uv + vec2(cos(a), sin(a)) * far * step).a;
    }
    return sum / 36.0;
}
";

const WHITE: [f32; 3] = [255.0; 3];

/// The groups in the list, each with its blocks.
pub static GROUPS: [(&str, &[Block]); 5] = [
    ("Begin with", &[
        block(("picture", "Picture", Sign::Scene), "The picture of the berry, looked at in this place", &[place()],
            &[out("Colour", Is::Color, "#"), out("Visible", Is::Number, "#.a")], "let # = picture($0);"),
        block(("position", "Position", Sign::Keys), "Where in the picture. 0 is left and top, 1 is right and bottom", &[],
            &[out("Place", Is::Place, "in.uv"), out("Across", Is::Number, "in.uv.x"), out("Down", Is::Number, "in.uv.y")], ""),
        block(("time", "Time", Sign::Clock), "Seconds since the game began. It makes things move", &[number("Speed", 1.0)],
            &[out("Seconds", Is::Number, "#")], "let # = in.time * $0;"),
        block(("colour", "Colour", Sign::Drop), "One colour", &[Input { name: "Colour", want: Want::Color, start: [196.0, 240.0, 66.0], dot: false }],
            &[out("Colour", Is::Color, "$0")], ""),
        block(("number", "Number", Sign::Values), "One number for many blocks", &[Input { name: "Number", want: Want::Number(None), start: [1.0, 0.0, 0.0], dot: false }],
            &[out("Number", Is::Number, "$0")], ""),
        block(("script", "Script value", Sign::Code), "A value of the berry. shader \"file.wgsl\" speed power gives speed as 1 and power as 2",
            &[Input { name: "Which", want: Want::Choice, start: [1.0, 0.0, 0.0], dot: false }], &[out("Number", Is::Number, "in.own.$0")], ""),
        block(("berry", "Berry colour", Sign::Brush), "The colour that the berry has in the script", &[], &[out("Colour", Is::Color, "in.color")], ""),
    ]),
    ("Place", &[
        block(("move", "Move", Sign::Bounce), "Moves the picture. 1 is as far as it is wide", &[place(), number("Right", 0.0), number("Up", 0.0)],
            &[out("Place", Is::Place, "#")], "let # = $0 + vec2(-$1, $2);"),
        block(("zoom", "Zoom", Sign::Search), "Makes the picture bigger around its middle", &[place(), slide("Size", 1.0, 0.0, 4.0)],
            &[out("Place", Is::Place, "#")], "let # = ($0 - 0.5) / max($1, 0.001) + 0.5;"),
        block(("turn", "Turn", Sign::Turn), "Turns the picture around its middle", &[place(), slide("Degrees", 45.0, 0.0, 360.0)],
            &[out("Place", Is::Place, "#")], "let #_size = max(in.size, vec2(0.001));\n    let # = turn(($0 - 0.5) * #_size, $1) / #_size + 0.5;"),
        block(("pixels", "Pixelate", Sign::Grid), "Big square pixels", &[place(), number("Squares", 16.0)],
            &[out("Place", Is::Place, "#")], "let # = (floor($0 * max($1, 1.0)) + 0.5) / max($1, 1.0);"),
        block(("middle", "From the middle", Sign::Follow), "How far this is from the middle. 1 is the edge. For circles", &[place()],
            &[out("Far", Is::Number, "#")], "let # = length($0 - 0.5) * 2.0;"),
        block(("split", "Split", Sign::More), "Takes a place apart", &[place()],
            &[out("Across", Is::Number, "#.x"), out("Down", Is::Number, "#.y")], "let # = $0;"),
        block(("join", "Join", Sign::Plus), "Makes a place out of two numbers", &[number("Across", 0.0), number("Down", 0.0)],
            &[out("Place", Is::Place, "#")], "let # = vec2($0, $1);"),
    ]),
    ("Patterns", &[
        block(("wave", "Wave", Sign::Repeat), "Goes up and down. Connect Down of Position to see many waves", &[number("Where", 0.0), number("Count", 2.0), number("Speed", 0.5), number("Strong", 1.0)],
            &[out("Number", Is::Number, "#")], "let # = sin(($0 * $1 + in.time * $2) * 6.2832) * $3;"),
        block(("noise", "Noise", Sign::World), "Soft clouds, from 0 to 1", &[place(), number("Count", 8.0)],
            &[out("Number", Is::Number, "#")], "let # = noise($0 * $1);"),
        block(("random", "Random", Sign::Sparks), "Every square gets another number from 0 to 1", &[place(), number("Squares", 16.0)],
            &[out("Number", Is::Number, "#")], "let # = random(floor($0 * $1));"),
        block(("rainbow", "Rainbow", Sign::Eye), "Goes through all colours, and is back at 1", &[number("Where", 0.0)],
            &[out("Colour", Is::Color, "#")], "let # = vec4(rainbow($0), 1.0);"),
    ]),
    ("Numbers and colours", &[
        Block { color_code: "let # = vec4($0.rgb + $1.rgb, min($0.a, $1.a));",
            ..block(("add", "Add", Sign::Plus), "Both together. Colours get brighter", &[any("First", 0.0), any("Second", 0.0)], &[same()], "let # = $0 + $1;") },
        Block { color_code: "let # = vec4($0.rgb - $1.rgb, min($0.a, $1.a));",
            ..block(("subtract", "Subtract", Sign::Minus), "The first without the second", &[any("First", 0.0), any("Second", 0.0)], &[same()], "let # = $0 - $1;") },
        block(("multiply", "Multiply", Sign::Cross), "One times the other. With a colour it paints the picture", &[any("First", 1.0), any("Second", 1.0)], &[same()], "let # = $0 * $1;"),
        // What can not be seen has no colour that could shine through.
        Block { color_code: "let #_see = mix($0.a, $1.a, $2);\n    let # = vec4(mix($0.rgb * $0.a, $1.rgb * $1.a, $2) / max(#_see, 0.0001), #_see);",
            ..block(("mix", "Mix", Sign::Fill), "Something between two things. 0 is the first, 1 the second", &[any("First", 0.0), any("Second", 1.0), slide("Amount", 0.5, 0.0, 1.0)], &[same()], "let # = mix($0, $1, $2);") },
        block(("edge", "Edge", Sign::Area), "0 below the edge, 1 above it", &[number("Number", 0.0), slide("Edge", 0.5, 0.0, 1.0), slide("Soft", 0.05, 0.0, 1.0)],
            &[out("Number", Is::Number, "#")], "let # = smoothstep($1 - max($2, 0.0001), $1 + max($2, 0.0001), $0);"),
        block(("limit", "Limit", Sign::Body), "Never lower and never higher than this", &[number("Number", 0.0), number("Lowest", 0.0), number("Highest", 1.0)],
            &[out("Number", Is::Number, "#")], "let # = min(max($0, $1), $2);"),
    ]),
    ("Effects", &[
        block(("grey", "Grey", Sign::Screen), "Takes the colour away", &[picture(), slide("Amount", 1.0, 0.0, 1.0)],
            &[out("Colour", Is::Color, "#")], "let # = vec4(mix($0.rgb, vec3(grey($0.rgb)), $1), $0.a);"),
        block(("flash", "Flash", Sign::Bolt), "Paints over the picture, like after a hit", &[picture(), color("Paint", WHITE), slide("Amount", 0.5, 0.0, 1.0)],
            &[out("Colour", Is::Color, "#")], "let # = vec4(mix($0.rgb, $1.rgb, $2), $0.a);"),
        block(("fade", "See-through", Sign::Light), "How much of it can be seen", &[picture(), slide("Visible", 0.5, 0.0, 1.0)],
            &[out("Colour", Is::Color, "#")], "let # = vec4($0.rgb, $0.a * clamp($1, 0.0, 1.0));"),
        block(("dissolve", "Dissolve", Sign::Destroyed), "Burns away. 0 is all of it, 1 is nothing", &[picture(), slide("Amount", 0.4, 0.0, 1.0), number("Count", 12.0), color("Fire", [255.0, 150.0, 50.0])],
            &[out("Colour", Is::Color, "#")],
            "let #_left = noise(in.uv * $2) + 0.1 - $1 * 1.15;\n    let #_burn = 1.0 - smoothstep(0.0, 0.1, #_left);\n    let # = vec4(mix($0.rgb, $3.rgb, #_burn), $0.a * smoothstep(-0.01, 0.01, #_left));"),
        Block { needs: AROUND,
            ..block(("outline", "Outline", Sign::Pick), "A line around the picture. It needs some empty space at the edge of the picture", &[place(), color("Line", WHITE), number("Thick", 3.0)],
                &[out("Colour", Is::Color, "#"), out("Only line", Is::Number, "#_rim")],
                "let #_in = picture($0);\n    let #_rim = max(around($0, $2 / max(in.size, vec2(0.001))) - #_in.a, 0.0);\n    let # = vec4(mix($1.rgb, #_in.rgb, #_in.a), #_in.a + #_rim);") },
        Block { needs: SOFT_AROUND,
            ..block(("glow", "Glow edge", Sign::Light), "A soft light around the picture. It needs some empty space at the edge of the picture", &[place(), color("Light", [196.0, 240.0, 66.0]), number("Far", 8.0)],
                &[out("Colour", Is::Color, "#"), out("Only light", Is::Number, "#_shine")],
                "let #_in = picture($0);\n    let #_shine = soft_around($0, $2 / max(in.size, vec2(0.001))) * (1.0 - #_in.a);\n    let # = vec4(mix($1.rgb, #_in.rgb, #_in.a), min(#_in.a + #_shine, 1.0));") },
    ]),
];

/// The end of every shader. It is always there once, so it is not in the list.
static RESULT: Block = block(("result", "Result", Sign::Flag), "What you see in the end",
    &[picture(), Input { name: "Berry colour", want: Want::Tick, start: [1.0, 0.0, 0.0], dot: false }], &[], "");

pub fn all() -> impl Iterator<Item = &'static Block> {
    GROUPS.iter().flat_map(|g| g.1).chain([&RESULT])
}

/// Things to start from, in the form of the line in the file.
pub const EXAMPLES: [(&str, Sign, &str); 6] = [
    ("Wave", Sign::Repeat, "1 result 670 90 @2.0; 2 picture 470 90 @3.0; 3 move 260 90 - @4.0; 4 wave 50 90 @5.2 1.5 0.6 0.04; 5 position -145 90"),
    ("Hit flash", Sign::Bolt, "1 result 480 90 @2.0; 2 flash 250 90 @3.0 - @4.0; 3 picture 50 40; 4 script 50 170 1"),
    ("Dissolve", Sign::Destroyed, "1 result 480 90 @2.0; 2 dissolve 250 90 @3.0 @4.0 10; 3 picture 50 40; 4 script 50 170 1"),
    ("Outline", Sign::Pick, "1 result 480 90 @2.0; 2 outline 250 90 @3.0 196,240,66 2; 3 zoom 50 90 - 0.85"),
    ("Rainbow", Sign::Eye, "1 result 685 90 @2.0; 2 multiply 480 90 @3.0 @4.0; 3 grey 260 20; 4 rainbow 260 150 @5.0; 5 add 50 150 @6.1 @7.0; 6 position -155 110; 7 time -155 230 0.4"),
    ("Water", Sign::Drop, "1 result 890 90 @2.0; 2 flash 685 90 @3.0 70,150,255 0.35; 3 picture 480 90 @5.0; \
        5 move 260 40 - @6.0 @7.0; 6 wave 50 20 @8.2 2 0.5 0.03; 7 wave 50 180 @8.1 3 0.35 0.02; 8 position -155 90"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    /// Used while nothing is connected. Colours are from 0 to 255.
    pub value: [f32; 3],
    /// The block and which of its outputs.
    pub from: Option<(u32, usize)>,
}

#[derive(Clone)]
pub struct Node {
    pub id: u32,
    pub block: &'static Block,
    pub at: Vec2,
    pub slots: Vec<Slot>,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        (self.id, self.block.word, self.at) == (other.id, other.block.word, other.at) && self.slots == other.slots
    }
}

impl std::fmt::Debug for Node {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} {} {:?}", self.id, self.block.word, self.slots)
    }
}

/// All blocks of one shader. Later ones lie on top. There is always one result.
#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub nodes: Vec<Node>,
}

fn read_value(text: &str, start: [f32; 3]) -> Result<[f32; 3], String> {
    let mut value = start;
    if text.is_empty() || text == "-" {
        return Ok(value);
    }
    for (to, part) in value.iter_mut().zip(text.split(',')) {
        *to = part.parse().ok().filter(|n: &f32| n.is_finite()).ok_or_else(|| format!("\"{part}\" is not a number"))?;
    }
    Ok(value)
}

/// Makes one kind of value into another, so everything can be connected with everything.
fn convert(code: String, from: Is, to: Is) -> String {
    match (from, to) {
        (Is::Number, Is::Place) => format!("vec2({code})"),
        (Is::Number, Is::Color) => format!("vec4(vec3({code}), 1.0)"),
        (Is::Place, Is::Number) => format!("{code}.x"),
        (Is::Place, Is::Color) => format!("vec4({code}, 0.0, 1.0)"),
        (Is::Color, Is::Number) => format!("grey({code}.rgb)"),
        (Is::Color, Is::Place) => format!("{code}.rg"),
        _ => code,
    }
}

impl Graph {
    /// Only the picture as it is.
    pub fn new() -> Self {
        Self::from_words("1 result 330 90 @2.0; 2 picture 140 90").expect("is tested")
    }

    pub fn from_words(words: &str) -> Result<Self, String> {
        let mut nodes: Vec<Node> = Vec::new();
        for text in words.split(';').map(str::trim).filter(|t| !t.is_empty()) {
            let mut parts = text.split_whitespace();
            let mut next = || parts.next().ok_or_else(|| format!("\"{text}\" is not complete"));
            let id = next()?;
            let id = id.parse().map_err(|_| format!("\"{id}\" is not the number of a block"))?;
            let word = next()?;
            let block = all().find(|b| b.word == word).ok_or_else(|| format!("I do not know the block \"{word}\". Maybe a newer Boltberry made it"))?;
            let [x, y] = [next()?, next()?].map(|n| read_value(n, [0.0; 3]).map(|v| v[0]));
            if nodes.iter().any(|n: &Node| n.id == id) {
                return Err(format!("There are two blocks with the number {id}"));
            }
            let mut slots = Vec::new();
            for input in block.inputs {
                let text = parts.next().unwrap_or("-");
                let (value, from) = text.split_once('@').map_or((text, None), |(v, f)| (v, Some(f)));
                let from = from.map(|f| f.split_once('.').and_then(|(id, i)| Some((id.parse().ok()?, i.parse().ok()?))));
                if from == Some(None) {
                    return Err(format!("\"{text}\" is not a connection"));
                }
                slots.push(Slot { value: read_value(value, input.start)?, from: from.flatten() });
            }
            nodes.push(Node { id, block, at: Vec2::new(x?, y?), slots });
        }
        if nodes.iter().filter(|n| n.is_result()).count() != 1 {
            return Err("There must be one result".into());
        }
        // One connection after the other, so that circles are found here too.
        let mut new = Self { nodes };
        let mut wires = Vec::new();
        for node in &mut new.nodes {
            wires.extend(node.slots.iter_mut().enumerate().filter_map(|(i, s)| s.from.take().map(|from| (from, (node.id, i)))));
        }
        for (from, to) in wires {
            new.connect(from, to)?;
        }
        Ok(new)
    }

    pub fn words(&self) -> String {
        let one = |n: &Node| {
            let mut text = format!("{} {} {} {}", n.id, n.block.word, n.at.x, n.at.y);
            for (slot, input) in n.slots.iter().zip(n.block.inputs) {
                let [a, b, c] = slot.value;
                text += &match input.want {
                    _ if slot.value == input.start => " -".into(),
                    Want::Color => format!(" {a},{b},{c}"),
                    _ => format!(" {a}"),
                };
                if let Some((id, i)) = slot.from {
                    text += &format!("@{id}.{i}");
                }
            }
            text
        };
        self.nodes.iter().map(one).collect::<Vec<_>>().join("; ")
    }

    /// The blocks in a shader file. None if it was written by hand.
    pub fn read(source: &str) -> Option<Result<Self, String>> {
        let line = source.lines().find_map(|l| l.trim_start_matches('\u{feff}').strip_prefix(MARK))?;
        Some(Self::from_words(line))
    }

    /// The whole shader file.
    pub fn source(&self) -> String {
        format!("{MARK} {}\n// Made with the shader creator of Boltberry. It writes everything below new.\n{}", self.words(), self.code())
    }

    pub fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn slot(&mut self, (id, i): (u32, usize)) -> Option<&mut Slot> {
        self.nodes.iter_mut().find(|n| n.id == id)?.slots.get_mut(i)
    }

    pub fn add(&mut self, block: &'static Block, at: Vec2) -> u32 {
        let id = self.nodes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
        let slots = block.inputs.iter().map(|i| Slot { value: i.start, from: None }).collect();
        self.nodes.push(Node { id, block, at, slots });
        id
    }

    /// The result can not be removed.
    pub fn remove(&mut self, id: u32) -> bool {
        if self.node(id).is_none_or(Node::is_result) {
            return false;
        }
        self.nodes.retain(|n| n.id != id);
        for slot in self.nodes.iter_mut().flat_map(|n| &mut n.slots) {
            slot.from = slot.from.filter(|f| f.0 != id);
        }
        true
    }

    /// Does this block get something from the other one, over any number of blocks between?
    fn needs(&self, id: u32, other: u32) -> bool {
        let mut open = vec![id];
        let mut seen = Vec::new();
        while let Some(id) = open.pop() {
            if id == other {
                return true;
            }
            if !seen.contains(&id) {
                seen.push(id);
                open.extend(self.node(id).into_iter().flat_map(|n| &n.slots).filter_map(|s| s.from).map(|f| f.0));
            }
        }
        false
    }

    /// Connects an output with an input. What was connected there before is not any more.
    pub fn connect(&mut self, from: (u32, usize), to: (u32, usize)) -> Result<(), String> {
        let output = self.node(from.0).and_then(|n| n.block.outputs.get(from.1));
        let input = self.node(to.0).and_then(|n| n.block.inputs.get(to.1)).filter(|i| i.dot);
        if output.is_none() || input.is_none() {
            return Err("There is nothing to connect with".into());
        }
        if self.needs(from.0, to.0) {
            return Err("That would go around in a circle".into());
        }
        self.slot(to).expect("was looked for").from = Some(from);
        Ok(())
    }

    /// Everything that the result needs, in an order in which it can be worked out.
    fn order(&self) -> Vec<&Node> {
        fn visit<'a>(graph: &'a Graph, node: &'a Node, done: &mut Vec<&'a Node>) {
            if done.iter().any(|d| d.id == node.id) {
                return;
            }
            for from in node.slots.iter().filter_map(|s| s.from) {
                visit(graph, graph.node(from.0).expect("connections have both ends"), done);
            }
            done.push(node);
        }
        let mut done = Vec::new();
        visit(self, self.nodes.iter().find(|n| n.is_result()).expect("there is always one"), &mut done);
        done
    }

    /// The values of the script that are used, from 1 to 4.
    pub fn script_values(&self) -> Vec<usize> {
        let used = self.order().into_iter().filter(|n| n.block.word == "script");
        let mut used: Vec<usize> = used.map(|n| choice(n.slots[0].value[0])).collect();
        used.sort();
        used.dedup();
        used
    }

    /// The shader without the line with the blocks.
    pub fn code(&self) -> String {
        let mut before = String::new();
        let mut lines = String::new();
        // What every output is, and how it is written.
        let mut known: HashMap<(u32, usize), (Is, String)> = HashMap::new();
        for node in self.order() {
            let block = node.block;
            let name = format!("{}{}", block.word, node.id);
            let connected = |slot: &Slot| slot.from.map(|f| known[&f].clone());
            let rich = block.inputs.iter().zip(&node.slots).filter(|(i, _)| i.want == Want::Any);
            let rich = rich.filter_map(|(_, s)| connected(s)).map(|c| c.0).max().unwrap_or(Is::Number);
            let mut inputs = Vec::new();
            for (input, slot) in block.inputs.iter().zip(&node.slots) {
                let to = match input.want {
                    Want::Place => Is::Place,
                    Want::Picture | Want::Color => Is::Color,
                    Want::Any => rich,
                    _ => Is::Number,
                };
                if let Some((is, code)) = connected(slot) {
                    inputs.push(convert(code, is, to));
                    continue;
                }
                let own = format!("{name}_{}", input.name.to_lowercase().replace([' ', '-'], "_"));
                let [a, b, c] = slot.value;
                // Values get names, so the shader can be read, and changed by hand.
                let value = match input.want {
                    Want::Place => {
                        inputs.push("in.uv".into());
                        continue;
                    }
                    Want::Picture => "picture(in.uv)".into(),
                    Want::Color => format!("vec4(rgb({a:?}, {b:?}, {c:?}), 1.0)"),
                    Want::Choice => {
                        inputs.push(["x", "y", "z", "w"][choice(a) - 1].into());
                        continue;
                    }
                    Want::Tick => {
                        inputs.push(if a > 0.5 { " * in.color" } else { "" }.into());
                        continue;
                    }
                    Want::Number(_) | Want::Any => format!("{a:?}"),
                };
                lines += &format!("    let {own} = {value};\n");
                inputs.push(convert(own, if input.want == Want::Any { Is::Number } else { to }, to));
            }
            let fill = |code: &str| {
                let code = code.replace('#', &name);
                inputs.iter().enumerate().fold(code, |code, (i, input)| code.replace(&format!("${i}"), input))
            };
            if node.is_result() {
                lines += &format!("    return {}{};\n", inputs[0], inputs[1]);
                continue;
            }
            let code = if rich == Is::Color && !block.color_code.is_empty() { block.color_code } else { block.code };
            if !code.is_empty() {
                lines += &format!("    {}\n", fill(code));
            }
            if !before.contains(block.needs) {
                before += block.needs;
            }
            for (i, output) in block.outputs.iter().enumerate() {
                known.insert((node.id, i), (output.is.unwrap_or(rich), fill(output.code)));
            }
        }
        format!("{before}fn pixel(in: Pixel) -> vec4<f32> {{\n{lines}}}\n")
    }
}

/// Which value of the script a block means.
pub fn choice(value: f32) -> usize {
    value.round().clamp(1.0, 4.0) as usize
}

impl Node {
    pub fn is_result(&self) -> bool {
        self.block.word == RESULT.word
    }
}

/// The blocks as they were before every change.
#[derive(Default)]
pub struct Steps {
    back: Vec<Graph>,
    forth: Vec<Graph>,
    /// What is being changed. More of the same is one step.
    group: String,
}

impl Steps {
    /// Call it before a change. Changes with the same group are undone together.
    pub fn keep(&mut self, graph: &Graph, group: &str) {
        if group.is_empty() || self.group != group {
            self.back.push(graph.clone());
            if self.back.len() > 500 {
                self.back.remove(0);
            }
        }
        self.group = group.into();
        self.forth.clear();
    }

    pub fn end_group(&mut self) {
        self.group.clear();
    }

    pub fn go(&mut self, graph: &mut Graph, back: bool) -> bool {
        self.end_group();
        let (from, to) = if back { (&mut self.back, &mut self.forth) } else { (&mut self.forth, &mut self.back) };
        let Some(other) = from.pop() else { return false };
        to.push(std::mem::replace(graph, other));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use boltberry::shaders::check;

    fn block(word: &str) -> &'static Block {
        all().find(|b| b.word == word).unwrap()
    }

    fn good(graph: &Graph, what: &str) {
        let source = graph.source();
        check(&source).unwrap_or_else(|e| panic!("{what}: {e}\n\n{source}"));
        let again = Graph::read(&source).unwrap().unwrap();
        assert_eq!(&again, graph);
        assert_eq!(again.source(), source);
    }

    #[test]
    fn every_block_works() {
        for b in all().filter(|b| b.word != "result") {
            for output in 0..b.outputs.len() {
                // Alone, and with every kind of value in all of its inputs.
                for giver in ["", "time", "position", "berry"] {
                    let mut graph = Graph::new();
                    let id = graph.add(b, Vec2::new(-3.5, 1e3));
                    graph.connect((id, output), (1, 0)).unwrap();
                    if !giver.is_empty() {
                        let from = graph.add(block(giver), Vec2::ZERO);
                        for i in (0..b.inputs.len()).filter(|i| b.inputs[*i].dot) {
                            graph.connect((from, 0), (id, i)).unwrap();
                        }
                    }
                    good(&graph, &format!("{} with {giver}", b.name));
                }
            }
            // Odd numbers do not break it either.
            for odd in [0.0, -1.0, 1e-9, 3e38, 0.1 + 0.2] {
                let mut graph = Graph::new();
                let id = graph.add(b, Vec2::ZERO);
                graph.connect((id, 0), (1, 0)).unwrap();
                for i in 0..b.inputs.len() {
                    graph.slot((id, i)).unwrap().value[0] = odd;
                }
                good(&graph, &format!("{} with {odd}", b.name));
            }
        }
    }

    #[test]
    fn mixed_values_are_converted() {
        for word in ["add", "subtract", "multiply", "mix"] {
            for [a, b] in [["time", "berry"], ["berry", "position"], ["position", "time"]] {
                let mut graph = Graph::new();
                let ids = [a, b, word].map(|w| graph.add(block(w), Vec2::ZERO));
                graph.connect((ids[0], 0), (ids[2], 0)).unwrap();
                graph.connect((ids[1], 0), (ids[2], 1)).unwrap();
                graph.connect((ids[2], 0), (1, 0)).unwrap();
                good(&graph, word);
            }
        }
    }

    #[test]
    fn examples_work() {
        good(&Graph::new(), "new");
        for (name, _, words) in EXAMPLES {
            let graph = Graph::from_words(words).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(graph.order().len(), graph.nodes.len(), "{name} has a block that does nothing");
            good(&graph, name);
        }
    }

    #[test]
    fn no_circles() {
        let mut graph = Graph::new();
        let [a, b, c] = [(); 3].map(|_| graph.add(block("add"), Vec2::ZERO));
        graph.connect((a, 0), (b, 0)).unwrap();
        graph.connect((b, 0), (c, 1)).unwrap();
        for (from, to) in [(c, a), (b, a), (a, a)] {
            assert!(graph.connect((from, 0), (to, 0)).unwrap_err().contains("circle"));
        }
        assert!(graph.connect((a, 5), (b, 0)).is_err() && graph.connect((a, 0), (b, 5)).is_err());
        // The same out of a file.
        assert!(Graph::from_words("1 result 0 0 @2.0; 2 add 0 0 @3.0; 3 add 0 0 @2.0").is_err());
        assert!(Graph::from_words("1 result 0 0 @7.0").is_err());
    }

    #[test]
    fn files_by_hand_and_broken_ones_are_told_apart() {
        assert!(Graph::read("// mine\nfn pixel(in: Pixel) -> vec4<f32> { return in.color; }").is_none());
        for words in ["", "1 result", "1 result 0 x", "1 magic 0 0", "1 result 0 0; 1 time 0 0", "1 result 0 0 @", "1 result NaN 0"] {
            assert!(Graph::read(&format!("{MARK} {words}\r\nrest")).unwrap().is_err(), "{words}");
        }
    }

    #[test]
    fn undo_goes_back_and_forth() {
        let (mut graph, mut steps) = (Graph::new(), Steps::default());
        let first = graph.clone();
        for i in 0..3 {
            steps.keep(&graph, "move");
            graph.nodes[0].at.x = i as f32;
        }
        steps.keep(&graph, "");
        assert!(graph.remove(2) && !graph.remove(1));
        assert_eq!(graph.nodes[0].slots[0].from, None);
        assert!(steps.go(&mut graph, true) && steps.go(&mut graph, true));
        assert_eq!(graph, first);
        assert!(!steps.go(&mut graph, true));
        assert!(steps.go(&mut graph, false) && steps.go(&mut graph, false) && !steps.go(&mut graph, false));
        assert_eq!(graph.nodes.len(), 1);
    }
}
