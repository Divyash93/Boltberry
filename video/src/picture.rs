//! Pictures: from the decoder's form (NV12) to ready bytes.
//!
//! NV12 has one brightness number (Y) for each pixel, and one pair of colour numbers (U, V) for
//! each square of four pixels.

/// How the bytes of a [`Frame`] are ordered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// Red, green, blue, 255. Four bytes for each pixel.
    #[default]
    Rgba,
    /// All Y, then all U and V pairs. Less than half the bytes; [`NV12_WGSL`] makes colours of it.
    Nv12,
}

/// One picture of a video.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Its time in the video, in seconds.
    pub time: f64,
    pub kind: Kind,
    /// Rows from top to bottom, without gaps between them.
    pub pixels: Vec<u8>,
    /// Turns Y, U and V into red, green and blue. Only needed for [`NV12_WGSL`].
    pub colors: Colors,
    /// When it is due, on the clock of the player.
    pub(crate) at: f64,
}

impl Frame {
    /// For NV12: the Y bytes (width x height), and the UV pairs (half of both, rounded up).
    pub fn planes(&self) -> (&[u8], &[u8]) {
        self.pixels.split_at((self.width * self.height) as usize)
    }
}

/// Rows of a matrix: red, green and blue = row dot (y, u, v, 1), all from 0 to 1.
pub type Colors = [[f32; 4]; 3];

/// Shader code for NV12. Y goes into an `R8Unorm` texture of the full size, UV into an `Rg8Unorm`
/// texture of half the size (rounded up). `colors` is [`Frame::colors`].
/// The result is like the bytes of the RGBA form: for an sRGB target, make it linear first.
pub const NV12_WGSL: &str = "
fn video_color(y: f32, uv: vec2<f32>, colors: array<vec4<f32>, 3>) -> vec3<f32> {
    let c = vec4<f32>(y, uv, 1.0);
    return saturate(vec3<f32>(dot(colors[0], c), dot(colors[1], c), dot(colors[2], c)));
}
";

/// How a decoded picture lies in memory.
#[derive(Clone, Debug)]
pub struct Shape {
    /// Bytes from one row to the next, for buffers that do not tell it themselves.
    pub stride: usize,
    /// All rows, also those that are not seen.
    pub rows: usize,
    /// The part that is seen.
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    /// How often it has to be turned by 90 degrees, clockwise, before it is shown.
    pub quarter_turns: u8,
    /// BT.601 instead of BT.709.
    pub old_colors: bool,
    /// Brightness goes from 0 to 255 instead of 16 to 235.
    pub full_range: bool,
}

impl Shape {
    /// The size after turning.
    pub fn shown(&self) -> (u32, u32) {
        let (w, h) = (self.width as u32, self.height as u32);
        if self.quarter_turns % 2 == 1 { (h, w) } else { (w, h) }
    }

    pub fn colors(&self) -> Colors {
        let (red, blue) = if self.old_colors { (0.299, 0.114) } else { (0.2126, 0.0722) };
        let green = 1.0 - red - blue;
        let (y, c, low) =
            if self.full_range { (1.0, 1.0, 0.0) } else { (255.0 / 219.0, 255.0 / 224.0, 16.0 / 255.0) };
        let (rv, bu) = (2.0 * (1.0 - red) * c, 2.0 * (1.0 - blue) * c);
        let (gu, gv) = (-bu * blue / green, -rv * red / green);
        let half = 128.0 / 255.0;
        [
            [y, 0.0, rv, -y * low - rv * half],
            [y, gu, gv, -y * low - (gu + gv) * half],
            [y, bu, 0.0, -y * low - bu * half],
        ]
    }
}

/// The bytes of a decoded picture, starting at the part that is seen.
pub struct Planes<'a> {
    y: &'a [u8],
    uv: &'a [u8],
    stride: usize,
}

impl<'a> Planes<'a> {
    /// `None` when the bytes are too few.
    pub fn new(bytes: &'a [u8], stride: usize, s: &Shape) -> Option<Self> {
        // The colours start below all rows, also hidden ones. Graphics cards add hidden rows of
        // their own, so their number comes from the length: rows + rows / 2 = all.
        let all = bytes.len().checked_div(stride)?;
        let rows = s.rows.max(all * 2 / 3);
        let y = bytes.get(s.top * stride + s.left..)?;
        let uv = bytes.get((rows + s.top / 2) * stride + s.left / 2 * 2..)?;
        let wide = s.width.div_ceil(2) * 2;
        let (last_y, last_uv) = (s.height.checked_sub(1)?, s.height.div_ceil(2) - 1);
        let fits = s.width > 0
            && s.left + wide <= stride
            && y.len() >= last_y * stride + s.width
            && uv.len() >= last_uv * stride + wide;
        fits.then_some(Self { y, uv, stride })
    }

    /// Fills a frame with this picture.
    pub fn write(&self, shape: &Shape, kind: Kind, frame: &mut Frame, spare: &mut Vec<u8>) {
        (frame.width, frame.height) = shape.shown();
        frame.kind = kind;
        frame.colors = shape.colors();
        let (w, h) = (shape.width, shape.height);
        if kind == Kind::Nv12 {
            return self.pack(shape, &mut frame.pixels);
        }
        if shape.quarter_turns == 0 {
            return colors(self.y, self.uv, (self.stride, self.stride), w, h, shape, &mut frame.pixels);
        }
        self.pack(shape, spare);
        let (y, uv) = spare.split_at(w * h);
        let (w, h) = (frame.width as usize, frame.height as usize);
        colors(y, uv, (w, w.div_ceil(2) * 2), w, h, shape, &mut frame.pixels);
    }

    /// Copies both planes without gaps, turned.
    fn pack(&self, shape: &Shape, out: &mut Vec<u8>) {
        let (w, h) = (shape.width, shape.height);
        let (half_w, half_h) = (w.div_ceil(2), h.div_ceil(2));
        out.resize(w * h + half_w * half_h * 2, 0);
        let (y, uv) = out.split_at_mut(w * h);
        turn::<1>(self.y, self.stride, w, h, shape.quarter_turns, y);
        turn::<2>(self.uv, self.stride, half_w, half_h, shape.quarter_turns, uv);
    }
}

/// Copies a plane without gaps and turns it clockwise.
fn turn<const N: usize>(from: &[u8], stride: usize, w: usize, h: usize, quarters: u8, to: &mut [u8]) {
    if quarters == 0 {
        for (row, out) in to.chunks_exact_mut(w * N).enumerate() {
            out.copy_from_slice(&from[row * stride..][..w * N]);
        }
        return;
    }
    let wide = if quarters == 2 { w } else { h };
    for (row, out) in to.chunks_exact_mut(wide * N).enumerate() {
        for (column, pixel) in out.as_chunks_mut::<N>().0.iter_mut().enumerate() {
            let (x, y) = match quarters {
                1 => (row, h - 1 - column),
                2 => (w - 1 - column, h - 1 - row),
                _ => (w - 1 - row, column),
            };
            pixel.copy_from_slice(&from[y * stride + x * N..][..N]);
        }
    }
}

/// How many pixels are worked on together.
const LANE: usize = 64;

/// Makes RGBA. Written in short fixed loops, which the compiler turns into SIMD.
fn colors(y: &[u8], uv: &[u8], steps: (usize, usize), w: usize, h: usize, shape: &Shape, out: &mut Vec<u8>) {
    out.resize(w * h * 4, 0);
    let m = shape.colors();
    // Whole numbers with 13 bits behind the point.
    let fixed = |n: f32| (n * 8192.0).round() as i16;
    let low = if shape.full_range { 0 } else { 16 };
    let n = [low, fixed(m[0][0]), fixed(m[0][2]), fixed(m[1][1]), fixed(m[1][2]), fixed(m[2][1])];
    for (row, out) in out.chunks_exact_mut(w * 4).enumerate() {
        let y = &y[row * steps.0..][..w];
        let uv = &uv[row / 2 * steps.1..][..w.div_ceil(2) * 2];
        let (whole, rest) = out.as_chunks_mut::<{ LANE * 4 }>();
        let (y_whole, y_rest) = y.as_chunks::<LANE>();
        // With an odd width there is one more colour byte than pixels.
        let (uv_whole, uv_rest) = uv.split_at(y.len() - y_rest.len());
        let uv_whole = uv_whole.as_chunks::<LANE>().0;
        for ((out, y), uv) in whole.iter_mut().zip(y_whole).zip(uv_whole) {
            lane(y, uv, n, out);
        }
        if !y_rest.is_empty() {
            let (mut y, mut uv, mut colors) = ([0; LANE], [0; LANE], [0; LANE * 4]);
            y[..y_rest.len()].copy_from_slice(y_rest);
            uv[..uv_rest.len()].copy_from_slice(uv_rest);
            lane(&y, &uv, n, &mut colors);
            rest.copy_from_slice(&colors[..rest.len()]);
        }
    }
}

/// Each step is a small loop in a function of its own: then the compiler makes SIMD of it. All in
/// one function it did not, and that was several times slower.
fn lane(y: &[u8; LANE], uv: &[u8; LANE], [low, bright, rest @ ..]: [i16; 6], out: &mut [u8; LANE * 4]) {
    let (mut light, mut add, mut sides) = ([0; LANE], [[0; LANE / 2]; 3], [[0; LANE]; 3]);
    brightness(y, low, bright, &mut light);
    colors_to_add(uv, rest, &mut add);
    for (side, add) in sides.iter_mut().zip(&add) {
        one_side(&light, add, side);
    }
    join(&sides, out);
}

/// The upper half of a product. This is one SIMD instruction.
#[inline(always)]
fn times(a: i16, b: i16) -> i16 {
    ((a as i32 * b as i32) >> 16) as i16
}

#[inline(never)]
fn brightness(y: &[u8; LANE], low: i16, bright: i16, light: &mut [i16; LANE]) {
    for (light, y) in light.iter_mut().zip(y) {
        *light = times((*y as i16 - low) << 7, bright);
    }
}

/// What the colours add to red, green and blue.
#[inline(never)]
fn colors_to_add(uv: &[u8; LANE], [rv, gu, gv, bu]: [i16; 4], add: &mut [[i16; LANE / 2]; 3]) {
    let mut pairs = [0u16; LANE / 2];
    for (pair, bytes) in pairs.iter_mut().zip(uv.as_chunks().0) {
        *pair = u16::from_le_bytes(*bytes);
    }
    for i in 0..LANE / 2 {
        let (u, v) = (((pairs[i] & 255) as i16 - 128) << 7, ((pairs[i] >> 8) as i16 - 128) << 7);
        add[0][i] = times(v, rv);
        add[1][i] = times(u, gu) + times(v, gv);
        add[2][i] = times(u, bu);
    }
}

#[inline(never)]
fn one_side(light: &[i16; LANE], add: &[i16; LANE / 2], side: &mut [u8; LANE]) {
    // One pair of colours for two pixels.
    let mut twice = [0; LANE];
    for i in 0..LANE / 2 {
        twice[i * 2] = add[i];
        twice[i * 2 + 1] = add[i];
    }
    for i in 0..LANE {
        side[i] = ((light[i] + twice[i] + 8) >> 4).clamp(0, 255) as u8;
    }
}

#[inline(never)]
fn join([red, green, blue]: &[[u8; LANE]; 3], out: &mut [u8; LANE * 4]) {
    let (mut first, mut second) = ([0u16; LANE], [0u16; LANE]);
    for i in 0..LANE {
        first[i] = red[i] as u16 | (green[i] as u16) << 8;
        second[i] = blue[i] as u16 | 255 << 8;
    }
    for (i, out) in out.as_chunks_mut().0.iter_mut().enumerate() {
        *out = (first[i] as u32 | (second[i] as u32) << 16).to_le_bytes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(w: usize, h: usize, stride: usize, quarter_turns: u8) -> Shape {
        Shape {
            stride, rows: h.div_ceil(2) * 2, left: 0, top: 0, width: w, height: h, quarter_turns,
            old_colors: false, full_range: false,
        }
    }

    /// Any bytes, always the same.
    fn noise(count: usize) -> Vec<u8> {
        let mut n = 12345u32;
        (0..count).map(|_| { n = n.wrapping_mul(1664525).wrapping_add(1013904223); (n >> 24) as u8 }).collect()
    }

    #[test]
    fn colors_are_like_the_exact_formula() {
        for (old_colors, full_range) in [(false, false), (true, false), (false, true), (true, true)] {
            for w in [1, 2, 31, 32, 33, 101] {
                let h = 7;
                let s = Shape { old_colors, full_range, ..shape(w, h, 128, 0) };
                let bytes = noise(128 * 12);
                let mut frame = Frame::default();
                Planes::new(&bytes, 128, &s).unwrap().write(&s, Kind::Rgba, &mut frame, &mut Vec::new());
                assert_eq!(frame.pixels.len(), w * h * 4);
                for y in 0..h {
                    for x in 0..w {
                        let uv = 128 * (8 + y / 2) + x / 2 * 2;
                        let c = [bytes[y * 128 + x], bytes[uv], bytes[uv + 1]].map(|b| b as f32 / 255.0);
                        let got = &frame.pixels[(y * w + x) * 4..][..4];
                        for (row, got) in s.colors().iter().zip(got) {
                            let exact = row[0] * c[0] + row[1] * c[1] + row[2] * c[2] + row[3];
                            let exact = (exact * 255.0).clamp(0.0, 255.0);
                            assert!((exact - *got as f32).abs() < 1.6, "{exact} {got}");
                        }
                        assert_eq!(got[3], 255);
                    }
                }
            }
        }
    }

    #[test]
    fn turning_moves_every_pixel_to_its_place() {
        // 3 x 2 pixels: 1 2 3 / 4 5 6, with a gap after each row.
        let from = [1, 2, 3, 0, 4, 5, 6, 0];
        let turned = |quarters| {
            let mut to = [0; 6];
            turn::<1>(&from, 4, 3, 2, quarters, &mut to);
            to
        };
        assert_eq!(turned(0), [1, 2, 3, 4, 5, 6]);
        assert_eq!(turned(1), [4, 1, 5, 2, 6, 3]);
        assert_eq!(turned(2), [6, 5, 4, 3, 2, 1]);
        assert_eq!(turned(3), [3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn too_few_bytes_are_refused() {
        let s = shape(5, 5, 8, 0);
        assert!(Planes::new(&[0; 8 * 9], 8, &s).is_some());
        assert!(Planes::new(&[0; 8 * 8], 8, &s).is_none());
        assert!(Planes::new(&[], 8, &s).is_none());
        assert!(Planes::new(&[0; 100], 0, &s).is_none());
        assert!(Planes::new(&[0; 100], 4, &s).is_none());
    }

    /// `cargo test --release -- --ignored --nocapture how_fast`
    #[test]
    #[ignore = "only measures"]
    fn how_fast() {
        let s = Shape { rows: 1088, ..shape(1920, 1080, 1920, 0) };
        let bytes = noise(1920 * 1088 * 3 / 2);
        for kind in [Kind::Rgba, Kind::Nv12] {
            let (mut frame, mut spare) = (Frame::default(), Vec::new());
            let start = std::time::Instant::now();
            for _ in 0..200 {
                Planes::new(&bytes, 1920, &s).unwrap().write(&s, kind, &mut frame, &mut spare);
            }
            println!("1080p to {kind:?}: {:?} each", start.elapsed() / 200);
        }
    }
}
