//! Reads the files of Aseprite: .aseprite and .ase. Every frame is put together from its layers,
//! as Aseprite shows it.

use crate::Picture;
use std::io::Read;

/// The most pixels all frames can have together.
const MOST: usize = 1 << 27;

/// A file from Aseprite with all layers put together.
#[derive(Clone, Debug, PartialEq)]
pub struct Aseprite {
    /// Size of one frame.
    pub size: [u32; 2],
    pub frames: Vec<Vec<u8>>,
    /// How long each frame is shown, in milliseconds.
    pub times: Vec<u32>,
    pub tags: Vec<Tag>,
}

/// An animation in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    /// Which frames, in the order in which they are shown.
    pub frames: Vec<u32>,
}

/// True if a file begins like one from Aseprite.
pub fn is_aseprite(bytes: &[u8]) -> bool {
    bytes.get(4..6) == Some(&[0xE0, 0xA5])
}

/// Reads numbers one after the other. Behind the end there are only mistakes.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

const SHORT: &str = "the file is broken: something is missing";

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let (now, rest) = self.0.split_at_checked(count).ok_or(SHORT)?;
        self.0 = rest;
        Ok(now)
    }

    fn some<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.take(N)?.try_into().expect("it has this length"))
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.some::<1>()?[0])
    }

    fn word(&mut self) -> Result<u16, String> {
        self.some().map(u16::from_le_bytes)
    }

    fn short(&mut self) -> Result<i32, String> {
        self.some().map(|b| i16::from_le_bytes(b) as i32)
    }

    fn long(&mut self) -> Result<u32, String> {
        self.some().map(u32::from_le_bytes)
    }

    fn text(&mut self) -> Result<String, String> {
        let length = self.word()? as usize;
        Ok(String::from_utf8_lossy(self.take(length)?).into_owned())
    }
}

/// Makes packed bytes big again. There must be exactly so many.
fn unpack(bytes: &[u8], count: usize) -> Result<Vec<u8>, String> {
    if count > MOST * 4 {
        return Err("it is too big".into());
    }
    let mut all = Vec::with_capacity(count);
    flate2::read::ZlibDecoder::new(bytes).take(count as u64).read_to_end(&mut all).map_err(|e| format!("the file is broken ({e})"))?;
    if all.len() == count { Ok(all) } else { Err(SHORT.into()) }
}

struct Layer {
    visible: bool,
    /// The lowest layer can be one without see-through places.
    background: bool,
    /// A group has no picture of its own, but its layers are only seen if it is.
    group: bool,
    level: u16,
    blend: u16,
    opacity: u8,
    set: Option<usize>,
}

/// A small picture on a layer.
#[derive(Clone)]
struct Cel {
    layer: usize,
    at: [i32; 2],
    opacity: u8,
    order: i32,
    size: [usize; 2],
    /// Colours as red, green, blue and alpha.
    rgba: std::sync::Arc<Vec<u8>>,
}

/// The tiles of a layer that is made of tiles.
struct Set {
    size: [usize; 2],
    count: usize,
    /// All of them below each other, as they stand in the file.
    pixels: Vec<u8>,
}

/// How the pixels of the file are to be read.
struct Colors {
    /// Bytes for each pixel.
    deep: usize,
    clear: u8,
    list: Vec<[u8; 4]>,
}

impl Colors {
    fn rgba(&self, pixels: &[u8], background: bool) -> Vec<u8> {
        match self.deep {
            4 => pixels.to_vec(),
            2 => pixels.as_chunks::<2>().0.iter().flat_map(|[gray, a]| [*gray, *gray, *gray, *a]).collect(),
            _ => pixels
                .iter()
                .flat_map(|i| match self.list.get(*i as usize) {
                    Some(color) if background || *i != self.clear => *color,
                    _ => [0; 4],
                })
                .collect(),
        }
    }
}

impl Aseprite {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        if !is_aseprite(bytes) {
            return Err("it is not a file from Aseprite".into());
        }
        let mut b = Bytes(bytes);
        b.take(6)?;
        let (count, width, height, deep) = (b.word()? as usize, b.word()? as usize, b.word()? as usize, b.word()?);
        let flags = b.long()?;
        let speed = b.word()? as u32;
        b.take(8)?;
        let clear = b.byte()?;
        b.take(128 - 29)?;
        if count == 0 || width == 0 || height == 0 {
            return Err("it has no picture".into());
        }
        if width * height * count > MOST {
            return Err(format!("its {count} frames with {width} x {height} pixels are too big together"));
        }
        let deep = match deep {
            32 => 4,
            16 => 2,
            8 => 1,
            _ => return Err("I do not know its kind of colours".into()),
        };
        let mut colors = Colors { deep, clear, list: Vec::new() };
        // True after the new form of the list of colours.
        let mut knows = false;
        let mut layers: Vec<Layer> = Vec::new();
        let mut sets: Vec<(u32, Set)> = Vec::new();
        let mut tags = Vec::new();
        let mut times = Vec::new();
        let mut all: Vec<Vec<Cel>> = Vec::new();

        for _ in 0..count {
            let length = b.long()? as usize;
            let mut frame = Bytes(b.take(length.checked_sub(4).ok_or(SHORT)?)?);
            if frame.word()? != 0xF1FA {
                return Err("the file is broken: a frame begins in a wrong way".into());
            }
            let old = frame.word()? as u32;
            let time = frame.word()? as u32;
            times.push(if time == 0 { speed } else { time }.max(1));
            frame.take(2)?;
            let chunks = match frame.long()? {
                0 => old,
                new => new,
            };
            let mut cels = Vec::new();
            for _ in 0..chunks {
                let length = frame.long()? as usize;
                let kind = frame.word()?;
                let mut c = Bytes(frame.take(length.checked_sub(6).ok_or(SHORT)?)?);
                match kind {
                    0x2019 => {
                        c.long()?;
                        let (first, last) = (c.long()? as usize, c.long()? as usize);
                        c.take(8)?;
                        if last >= 1 << 16 || first > last {
                            return Err(SHORT.into());
                        }
                        knows = true;
                        if colors.list.len() <= last {
                            colors.list.resize(last + 1, [0, 0, 0, 255]);
                        }
                        for i in first..=last {
                            let named = c.word()? & 1 != 0;
                            colors.list[i] = c.some()?;
                            if named {
                                c.text()?;
                            }
                        }
                    }
                    // The old form. It is also there next to the new one, which knows more.
                    0x0004 | 0x0011 if !knows => {
                        let mut i = 0;
                        for _ in 0..c.word()? {
                            i += c.byte()? as usize;
                            let many = match c.byte()? {
                                0 => 256,
                                n => n as usize,
                            };
                            for _ in 0..many {
                                let color: [u8; 3] = c.some()?;
                                // 6 bits for each colour in the oldest one.
                                let [r, g, b] = if kind == 0x0011 { color.map(|c| c << 2 | c >> 4) } else { color };
                                if colors.list.len() <= i {
                                    colors.list.resize(i + 1, [0, 0, 0, 255]);
                                }
                                colors.list[i] = [r, g, b, 255];
                                i += 1;
                            }
                        }
                    }
                    0x2004 => {
                        let (state, kind, level) = (c.word()?, c.word()?, c.word()?);
                        c.take(4)?;
                        let (blend, opacity) = (c.word()?, c.byte()?);
                        c.take(3)?;
                        c.text()?;
                        let set = if kind == 2 { Some(c.long()? as usize) } else { None };
                        // Without this flag, the number for the opacity means nothing.
                        let counts = if kind == 1 { flags & 2 != 0 } else { flags & 1 != 0 };
                        layers.push(Layer {
                            // Reference layers are only to draw over.
                            visible: state & 1 != 0 && state & 64 == 0,
                            background: state & 8 != 0,
                            group: kind == 1,
                            level,
                            blend: if kind == 1 && !counts { 0 } else { blend },
                            opacity: if counts { opacity } else { 255 },
                            set,
                        });
                    }
                    0x2005 => {
                        let layer = c.word()? as usize;
                        let at = [c.short()?, c.short()?];
                        let (opacity, kind, order) = (c.byte()?, c.word()?, c.short()?);
                        c.take(5)?;
                        let Some(info) = layers.get(layer) else { return Err("the file is broken: a layer is missing".into()) };
                        if kind == 1 {
                            // The same picture as in another frame.
                            let from = c.word()? as usize;
                            let other = all.get(from).and_then(|f: &Vec<Cel>| f.iter().find(|c| c.layer == layer));
                            if let Some(other) = other.cloned() {
                                cels.push(Cel { at, opacity, order, ..other });
                            }
                            continue;
                        }
                        let size = [c.word()? as usize, c.word()? as usize];
                        if size[0] * size[1] > MOST {
                            return Err("it is too big".into());
                        }
                        let (size, pixels) = match kind {
                            0 => (size, c.take(size[0] * size[1] * deep)?.to_vec()),
                            2 => (size, unpack(c.0, size[0] * size[1] * deep)?),
                            3 => {
                                let bits = c.word()?;
                                let masks = [c.long()?, c.long()?, c.long()?, c.long()?];
                                c.take(10)?;
                                if bits != 32 {
                                    return Err("I do not know its kind of tiles".into());
                                }
                                let set = info.set.and_then(|i| sets.iter().find(|s| s.0 as usize == i));
                                let Some((_, set)) = set else { return Err("its tiles are in another file. Put them into this one".into()) };
                                tiles(&unpack(c.0, size[0] * size[1] * 4)?, size, set, masks, deep, clear)?
                            }
                            _ => return Err("it is from a newer Aseprite than I know".into()),
                        };
                        cels.push(Cel { layer, at, opacity, order, size, rgba: colors.rgba(&pixels, info.background).into() });
                    }
                    0x2018 => {
                        let many = c.word()?;
                        c.take(8)?;
                        for _ in 0..many {
                            let (from, to, way) = (c.word()? as u32, c.word()? as u32, c.byte()?);
                            c.take(12)?;
                            let name = c.text()?;
                            let to = to.min(count as u32 - 1);
                            if from <= to {
                                tags.push(Tag { name, frames: walk(from, to, way) });
                            }
                        }
                    }
                    0x2023 => {
                        let (id, flags, many) = (c.long()?, c.long()?, c.long()? as usize);
                        let size = [c.word()? as usize, c.word()? as usize];
                        c.take(16)?;
                        c.text()?;
                        if flags & 1 != 0 {
                            c.take(8)?;
                        }
                        if flags & 2 != 0 {
                            c.long()?;
                            let bytes = size[0].checked_mul(size[1]).and_then(|n| n.checked_mul(many)).and_then(|n| n.checked_mul(deep));
                            let pixels = unpack(c.0, bytes.ok_or("it is too big")?)?;
                            sets.push((id, Set { size, count: many, pixels }));
                        }
                    }
                    _ => {}
                }
            }
            all.push(cels);
        }
        let shown = shown(&layers);
        let frames = all.into_iter().map(|cels| flat(cels, &layers, &shown, [width, height])).collect();
        Ok(Self { size: [width as u32, height as u32], frames, times, tags })
    }

    /// All frames in one picture, with so many side by side and so many lines.
    pub fn sheet(&self, [columns, rows]: [u32; 2]) -> Picture {
        let [w, h] = self.size.map(|n| n as usize);
        let wide = w * columns as usize;
        let mut rgba = vec![0; wide * h * rows as usize * 4];
        for (i, frame) in self.frames.iter().take((columns * rows) as usize).enumerate() {
            let corner = (i / columns as usize * h * wide + i % columns as usize * w) * 4;
            for (y, line) in frame.chunks_exact(w * 4).enumerate() {
                let to = corner + y * wide * 4;
                rgba[to..to + w * 4].copy_from_slice(line);
            }
        }
        Picture { width: wide as u32, height: (h * rows as usize) as u32, rgba }
    }
}

/// The frames of an animation. 0 is forward, 1 back, 2 there and back, 3 the same from the end.
fn walk(from: u32, to: u32, way: u8) -> Vec<u32> {
    let mut there: Vec<u32> = (from..=to).collect();
    if way == 1 || way == 3 {
        there.reverse();
    }
    if way >= 2 && there.len() > 2 {
        let back: Vec<u32> = there[1..there.len() - 1].iter().rev().copied().collect();
        there.extend(back);
    }
    there
}

/// Draws a layer that is made of tiles.
fn tiles(map: &[u8], size: [usize; 2], set: &Set, masks: [u32; 4], deep: usize, clear: u8) -> Result<([usize; 2], Vec<u8>), String> {
    let [w, h] = set.size;
    let big = [size[0] * w, size[1] * h];
    if w == 0 || h == 0 || big[0] * big[1] > MOST {
        return Err("its tiles are too big".into());
    }
    let mut pixels = vec![if deep == 1 { clear } else { 0 }; big[0] * big[1] * deep];
    for (i, tile) in map.as_chunks::<4>().0.iter().enumerate() {
        let tile = u32::from_le_bytes(*tile);
        let number = (tile & masks[0]) as usize;
        // The first tile is always the empty one.
        if number == 0 || number >= set.count {
            continue;
        }
        let [flip_x, flip_y, turn] = [masks[1], masks[2], masks[3]].map(|m| tile & m != 0);
        let corner = [i % size[0] * w, i / size[0] * h];
        for y in 0..h {
            for x in 0..w {
                let (mut from_x, mut from_y) = (if flip_x { w - 1 - x } else { x }, if flip_y { h - 1 - y } else { y });
                if turn {
                    (from_x, from_y) = (from_y.min(w - 1), from_x.min(h - 1));
                }
                let from = ((number * h + from_y) * w + from_x) * deep;
                let to = ((corner[1] + y) * big[0] + corner[0] + x) * deep;
                pixels[to..to + deep].copy_from_slice(&set.pixels[from..from + deep]);
            }
        }
    }
    Ok((big, pixels))
}

/// Which layers are seen, and how strongly with the groups around them.
fn shown(layers: &[Layer]) -> Vec<Option<f32>> {
    let mut groups: Vec<(u16, Option<f32>)> = Vec::new();
    let mut all = Vec::new();
    for layer in layers {
        groups.retain(|g| g.0 < layer.level);
        let above = groups.last().map_or(Some(1.0), |g| g.1);
        let mine = above.filter(|_| layer.visible).map(|a| a * layer.opacity as f32 / 255.0);
        if layer.group {
            groups.push((layer.level, mine));
        }
        all.push(mine.filter(|_| !layer.group));
    }
    all
}

/// Puts all layers of one frame on top of each other.
fn flat(mut cels: Vec<Cel>, layers: &[Layer], shown: &[Option<f32>], [width, height]: [usize; 2]) -> Vec<u8> {
    let mut to = vec![0u8; width * height * 4];
    // The number in a cel moves it up or down between the layers.
    cels.sort_by_key(|c| (c.layer as i32 + c.order, c.order));
    for cel in &cels {
        let Some(strong) = shown[cel.layer] else { continue };
        let strong = strong * cel.opacity as f32 / 255.0;
        for y in 0..cel.size[1] {
            let Some(on_y) = usize::try_from(cel.at[1] + y as i32).ok().filter(|n| *n < height) else { continue };
            for x in 0..cel.size[0] {
                let Some(on_x) = usize::try_from(cel.at[0] + x as i32).ok().filter(|n| *n < width) else { continue };
                let from = (y * cel.size[0] + x) * 4;
                let new: [u8; 4] = cel.rgba[from..from + 4].try_into().unwrap();
                let at = (on_y * width + on_x) * 4;
                let old: [u8; 4] = to[at..at + 4].try_into().unwrap();
                to[at..at + 4].copy_from_slice(&mix(old, new, strong, layers[cel.layer].blend));
            }
        }
    }
    to
}

/// Puts one pixel over another.
fn mix(old: [u8; 4], new: [u8; 4], strong: f32, blend: u16) -> [u8; 4] {
    if new[3] == 0 || strong == 0.0 {
        return old;
    }
    if blend == 0 && new[3] == 255 && strong >= 1.0 {
        return new;
    }
    let part = |c: [u8; 4]| [c[0], c[1], c[2]].map(|n| n as f32 / 255.0);
    let (below, above) = (part(old), part(new));
    let (a, b) = (new[3] as f32 / 255.0 * strong, old[3] as f32 / 255.0);
    let all = a + b * (1.0 - a);
    // Where nothing is below, there is nothing to mix with.
    let mixed = blended(below, above, blend);
    let color: [f32; 3] = std::array::from_fn(|i| {
        let over = above[i] * (1.0 - b) + mixed[i] * b;
        (over * a + below[i] * b * (1.0 - a)) / all
    });
    let [r, g, b] = color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
    [r, g, b, (all * 255.0).round() as u8]
}

/// The 19 ways in which Aseprite mixes a layer with what is below it.
fn blended(b: [f32; 3], s: [f32; 3], blend: u16) -> [f32; 3] {
    let each = |f: fn(f32, f32) -> f32| std::array::from_fn(|i| f(b[i], s[i]));
    fn hard(b: f32, s: f32) -> f32 {
        if s <= 0.5 { b * 2.0 * s } else { screen(b, 2.0 * s - 1.0) }
    }
    fn screen(b: f32, s: f32) -> f32 {
        b + s - b * s
    }
    let most = |c: [f32; 3]| c[0].max(c[1]).max(c[2]);
    let least = |c: [f32; 3]| c[0].min(c[1]).min(c[2]);
    let strength = |c: [f32; 3]| most(c) - least(c);
    match blend {
        1 => each(|b, s| b * s),
        2 => each(screen),
        3 => each(|b, s| hard(s, b)),
        4 => each(f32::min),
        5 => each(f32::max),
        6 => each(|b, s| if b == 0.0 { 0.0 } else if b >= 1.0 - s { 1.0 } else { b / (1.0 - s) }),
        7 => each(|b, s| if b == 1.0 { 1.0 } else if 1.0 - b >= s { 0.0 } else { 1.0 - (1.0 - b) / s }),
        8 => each(hard),
        9 => each(|b, s| {
            let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
            if s <= 0.5 { b - (1.0 - 2.0 * s) * b * (1.0 - b) } else { b + (2.0 * s - 1.0) * (d - b) }
        }),
        10 => each(|b, s| (b - s).abs()),
        11 => each(|b, s| b + s - 2.0 * b * s),
        12 => with_light(with_strength(s, strength(b)), light(b)),
        13 => with_light(with_strength(b, strength(s)), light(b)),
        14 => with_light(s, light(b)),
        15 => with_light(b, light(s)),
        16 => each(|b, s| (b + s).min(1.0)),
        17 => each(|b, s| (b - s).max(0.0)),
        18 => each(|b, s| if b == 0.0 { 0.0 } else if b >= s { 1.0 } else { b / s }),
        _ => s,
    }
}

fn light(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

/// The same colour, as light as this.
fn with_light(c: [f32; 3], to: f32) -> [f32; 3] {
    let more = to - light(c);
    let c = c.map(|n| n + more);
    let (l, low, high) = (light(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if low < 0.0 {
        c.map(|n| l + (n - l) * l / (l - low))
    } else if high > 1.0 {
        c.map(|n| l + (n - l) * (1.0 - l) / (high - l))
    } else {
        c
    }
}

/// The same colour, as strong as this. 0 is gray.
fn with_strength(c: [f32; 3], to: f32) -> [f32; 3] {
    let (low, high) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if high <= low { [0.0; 3] } else { c.map(|n| (n - low) * to / (high - low)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pack(bytes: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(bytes).unwrap();
        e.finish().unwrap()
    }

    fn words(all: &[u16]) -> Vec<u8> {
        all.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn text(t: &str) -> Vec<u8> {
        [words(&[t.len() as u16]), t.as_bytes().to_vec()].concat()
    }

    fn chunk(kind: u16, bytes: &[u8]) -> Vec<u8> {
        [(bytes.len() as u32 + 6).to_le_bytes().to_vec(), words(&[kind]), bytes.to_vec()].concat()
    }

    fn layer(state: u16, kind: u16, level: u16, blend: u16, opacity: u8) -> Vec<u8> {
        chunk(0x2004, &[words(&[state, kind, level, 0, 0, blend]), vec![opacity, 0, 0, 0], text("a layer")].concat())
    }

    fn cel(layer: u16, at: [i16; 2], size: [u16; 2], order: i16, pixels: &[u8]) -> Vec<u8> {
        let head = words(&[layer, at[0] as u16, at[1] as u16]);
        chunk(0x2005, &[head, vec![255], words(&[2, order as u16]), vec![0; 5], words(&size), pack(pixels)].concat())
    }

    fn file(size: [u16; 2], deep: u16, clear: u8, frames: &[(u16, Vec<Vec<u8>>)]) -> Vec<u8> {
        let mut all = Vec::new();
        for (time, chunks) in frames {
            let body = chunks.concat();
            all.extend((body.len() as u32 + 16).to_le_bytes());
            all.extend(words(&[0xF1FA, chunks.len() as u16, *time, 0]));
            all.extend((chunks.len() as u32).to_le_bytes());
            all.extend(body);
        }
        let mut head = ((all.len() + 128) as u32).to_le_bytes().to_vec();
        head.extend(words(&[0xA5E0, frames.len() as u16, size[0], size[1], deep, 1, 0, 100]));
        head.extend([0; 8]);
        head.push(clear);
        head.resize(128, 0);
        head.extend(all);
        head
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const NONE: [u8; 4] = [0; 4];

    #[test]
    fn layers_lie_on_each_other() {
        let tag = |from: u16, to: u16, way: u8, name: &str| [words(&[from, to]), vec![way], vec![0; 12], text(name)].concat();
        let tags = chunk(0x2018, &[words(&[2]), vec![0; 8], tag(0, 1, 0, "walk"), tag(0, 2, 2, "wave")].concat());
        let linked = chunk(0x2005, &[words(&[0, 1, 0]), vec![255], words(&[1, 0]), vec![0; 5], words(&[0])].concat());
        let first = vec![
            layer(1, 0, 0, 0, 255),
            layer(1, 0, 0, 0, 255),
            // It is not shown, and so is what is in it.
            layer(0, 1, 0, 0, 255),
            layer(1, 0, 1, 0, 255),
            tags,
            cel(0, [0, 0], [2, 1], 0, &[RED, RED].concat()),
            // It sticks out on the left.
            cel(1, [-1, 0], [2, 1], 0, &[RED, BLUE].concat()),
            cel(3, [0, 0], [1, 1], 0, &BLUE),
        ];
        let made = Aseprite::read(&file([2, 1], 32, 0, &[(100, first), (0, vec![linked]), (50, vec![])])).unwrap();
        assert_eq!(made.frames, [[BLUE, RED].concat(), [NONE, RED].concat(), vec![0; 8]]);
        assert_eq!((made.size, &made.times[..]), ([2, 1], &[100, 100, 50][..]));
        assert_eq!(made.tags[0], Tag { name: "walk".into(), frames: vec![0, 1] });
        assert_eq!(made.tags[1].frames, [0, 1, 2, 1]);
        let sheet = made.sheet([2, 2]);
        assert_eq!((sheet.width, sheet.height), (4, 2));
        assert_eq!(sheet.rgba, [BLUE, RED, NONE, RED, NONE, NONE, NONE, NONE].concat());
    }

    #[test]
    fn a_cel_can_be_moved_below_another() {
        let two = |order| vec![layer(1, 0, 0, 0, 255), layer(1, 0, 0, 0, 255), cel(0, [0, 0], [1, 1], order, &RED), cel(1, [0, 0], [1, 1], 0, &BLUE)];
        assert_eq!(Aseprite::read(&file([1, 1], 32, 0, &[(1, two(0)), ])).unwrap().frames, [BLUE]);
        assert_eq!(Aseprite::read(&file([1, 1], 32, 0, &[(1, two(2)), ])).unwrap().frames, [RED]);
    }

    #[test]
    fn colors_from_a_list_and_gray_ones() {
        let list = chunk(0x2019, &[3u32.to_le_bytes(), 0u32.to_le_bytes(), 2u32.to_le_bytes(), [0; 4], [0; 4]].concat().into_iter()
            .chain([0, 0, 9, 9, 9, 255, 0, 0]).chain(RED).chain([0, 0]).chain(BLUE).collect::<Vec<_>>());
        let of = |state| {
            let chunks = vec![list.clone(), layer(state, 0, 0, 0, 255), cel(0, [0, 0], [3, 1], 0, &[0, 1, 2])];
            Aseprite::read(&file([3, 1], 8, 0, &[(1, chunks)])).unwrap().frames.remove(0)
        };
        assert_eq!(of(1), [NONE, RED, BLUE].concat());
        // The background has no see-through places.
        assert_eq!(of(9), [[9, 9, 9, 255], RED, BLUE].concat());
        let gray = vec![layer(1, 0, 0, 0, 255), cel(0, [0, 0], [1, 1], 0, &[80, 200])];
        assert_eq!(Aseprite::read(&file([1, 1], 16, 0, &[(1, gray)])).unwrap().frames, [[80, 80, 80, 200]]);
    }

    #[test]
    fn tiles_are_drawn() {
        // Two tiles: the empty one, and red next to blue.
        let set = [0u32, 2, 2].iter().flat_map(|n| n.to_le_bytes()).chain(words(&[2, 1, 1])).chain([0; 14]).chain(text("set")).collect::<Vec<_>>();
        let pixels = pack(&[NONE, NONE, RED, BLUE].concat());
        let set = chunk(0x2023, &[set, (pixels.len() as u32).to_le_bytes().to_vec(), pixels].concat());
        let info = chunk(0x2004, &[words(&[1, 2, 0, 0, 0, 0]), vec![255, 0, 0, 0], text("t"), 0u32.to_le_bytes().to_vec()].concat());
        let masks: Vec<u8> = [0x1fff_ffffu32, 0x8000_0000, 0x4000_0000, 0x2000_0000].iter().flat_map(|n| n.to_le_bytes()).collect();
        let map: Vec<u8> = [1u32, 0, 0x8000_0001].iter().flat_map(|n| n.to_le_bytes()).collect();
        let cel = chunk(0x2005, &[words(&[0, 0, 0]), vec![255], words(&[3, 0]), vec![0; 5], words(&[3, 1, 32]), masks, vec![0; 10], pack(&map)].concat());
        let made = Aseprite::read(&file([6, 1], 32, 0, &[(1, vec![set, info, cel])])).unwrap();
        assert_eq!(made.frames, [[RED, BLUE, NONE, NONE, BLUE, RED].concat()]);
    }

    #[test]
    fn layers_mix() {
        assert_eq!(mix(RED, BLUE, 0.5, 0), [128, 0, 128, 255]);
        assert_eq!(mix([200, 100, 0, 255], [128, 128, 128, 255], 1.0, 1), [100, 50, 0, 255]);
        assert_eq!(mix([200, 100, 0, 255], [100, 100, 100, 255], 1.0, 16), [255, 200, 100, 255]);
        // Without anything below, every way shows the picture itself.
        for blend in 0..19 {
            assert_eq!(mix(NONE, [200, 100, 50, 255], 1.0, blend), [200, 100, 50, 255], "{blend}");
        }
        // Gray has no colour to give away.
        let gray = mix([200, 100, 50, 255], [90, 90, 90, 255], 1.0, 13);
        assert!(gray[0] == gray[1] && gray[1] == gray[2]);
    }

    #[test]
    fn broken_files_are_told() {
        let good = file([2, 2], 32, 0, &[(1, vec![layer(1, 0, 0, 0, 255), cel(0, [0, 0], [2, 2], 0, &[7; 16])])]);
        assert!(Aseprite::read(&good).is_ok());
        for end in 0..good.len() {
            assert!(Aseprite::read(&good[..end]).is_err(), "{end}");
        }
        // Any wrong byte is a mistake or another picture, but never a crash.
        for i in 0..good.len() {
            for new in [0, 1, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[i] = new;
                let _ = Aseprite::read(&bad);
            }
        }
    }
}
