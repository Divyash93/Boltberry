//! Reads PNG pictures and prepares pictures for the graphics card.

use std::sync::LazyLock;

/// The most pixels a picture may be wide or high. Every graphics card can do this.
const LARGEST: u32 = 8192;

/// A picture as red, green, blue and alpha bytes, from the top left to the bottom right.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// Reads a .png file. The mistake is in words for the person who wants to use it.
    pub fn from_png(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(&[0xFF, 0xD8]) {
            return Err("it is a .jpg picture inside. Open it in Paint and save it as PNG".into());
        }
        if !bytes.starts_with(b"\x89PNG") {
            return Err("it is not a .png picture. Open it in Paint and save it as PNG".into());
        }
        let broken = |e: &dyn std::fmt::Display| format!("the file is broken ({e})");
        let limits = png::Limits { bytes: 1 << 30 };
        let mut decoder = png::Decoder::new_with_limits(std::io::Cursor::new(bytes), limits);
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().map_err(|e| broken(&e))?;
        let (width, height) = reader.info().size();
        if width > LARGEST || height > LARGEST {
            return Err(format!(
                "it is {width} x {height} pixels. The most is {LARGEST} x {LARGEST}. Make it smaller first"
            ));
        }
        let mut data = vec![0; reader.output_buffer_size().ok_or("it is too big")?];
        let info = reader.next_frame(&mut data).map_err(|e| broken(&e))?;
        data.truncate(info.buffer_size());
        let rgba = match info.color_type {
            png::ColorType::Rgba => data,
            png::ColorType::Rgb => data.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
            png::ColorType::Grayscale => data.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
            png::ColorType::GrayscaleAlpha => {
                data.chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect()
            }
            png::ColorType::Indexed => return Err("this kind of .png is not supported".into()),
        };
        Ok(Self { width, height, rgba })
    }

    /// Reads a .png file, or the first frame of a file from Aseprite.
    pub fn from_file(bytes: &[u8]) -> Result<Self, String> {
        if crate::is_aseprite(bytes) { Ok(crate::Aseprite::read(bytes)?.sheet([1, 1])) } else { Self::from_png(bytes) }
    }

    /// The picture as a .png file. Nothing is lost, not even the colour of see-through pixels.
    pub fn to_png(&self) -> Result<Vec<u8>, String> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let done = encoder.write_header().and_then(|mut w| {
            w.write_image_data(&self.rgba)?;
            w.finish()
        });
        done.map(|_| file).map_err(|e| e.to_string())
    }
}

/// A picture with many frames of an animation, put in a new order so that neighbours never
/// shine through when it is drawn small.
#[derive(Clone, Debug)]
pub struct Frames {
    pub picture: Picture,
    /// The part of the picture for each frame: left, top, right, bottom.
    pub parts: Vec<[u16; 4]>,
    /// Size of one frame in pixels.
    pub size: [u32; 2],
}

/// Pixels around each frame, and how often the picture may be made half as big. 8 pixels are
/// still 1 pixel when it is drawn 8 times smaller.
const EDGE: u32 = 8;
pub(crate) const FRAME_LEVELS: usize = 4;

impl Frames {
    /// How many fields for frames are side by side in the picture, and how many lines there are.
    pub(crate) fn fields(&self) -> [u32; 2] {
        let field = self.size.map(|s| (s + EDGE * 2).next_multiple_of(EDGE));
        [self.picture.width / field[0], self.picture.height / field[1]]
    }
}

impl Picture {
    /// Cuts a picture into frames of the same size, line by line.
    pub fn frames(&self, columns: u32, rows: u32) -> Result<Frames, String> {
        let [w, h] = [self.width / columns.max(1), self.height / rows.max(1)];
        if w == 0 || h == 0 || columns == 0 || rows == 0 {
            let (a, b) = (self.width, self.height);
            return Err(format!("it is only {a} x {b} pixels, too small for {columns} x {rows} frames"));
        }
        let count = columns * rows;
        let [cell_w, cell_h] = [w, h].map(|s| (s + EDGE * 2).next_multiple_of(EDGE));
        // As square as possible.
        let across = ((count as f32 * cell_h as f32 / cell_w as f32).sqrt().ceil() as u32).clamp(1, count);
        let (width, height) = (across * cell_w, count.div_ceil(across) * cell_h);
        if width > LARGEST || height > LARGEST {
            return Err("its frames are too big together. Make the picture smaller first".into());
        }
        let mut rgba = vec![0; (width * height * 4) as usize];
        let mut parts = Vec::new();
        for i in 0..count {
            let (from_x, from_y) = (i % columns * w, i / columns * h);
            let (to_x, to_y) = (i % across * cell_w, i / across * cell_h);
            for y in 0..cell_h {
                for x in 0..cell_w {
                    // Around the frame, its outermost pixels are repeated.
                    let from_x = from_x + x.saturating_sub(EDGE).min(w - 1);
                    let from_y = from_y + y.saturating_sub(EDGE).min(h - 1);
                    let from = ((from_y * self.width + from_x) * 4) as usize;
                    let to = (((to_y + y) * width + to_x + x) * 4) as usize;
                    rgba[to..to + 4].copy_from_slice(&self.rgba[from..from + 4]);
                }
            }
            let part = |pixel: u32, all: u32| (pixel as f32 / all as f32 * u16::MAX as f32).round() as u16;
            let (left, top) = (to_x + EDGE, to_y + EDGE);
            parts.push([part(left, width), part(top, height), part(left + w, width), part(top + h, height)]);
        }
        Ok(Frames { picture: Self { width, height, rgba }, parts, size: [w, h] })
    }
}

/// How much light each screen colour from 0 to 255 is, by the official sRGB formula.
static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| match i as f32 / 255.0 {
        c if c <= 0.04045 => c / 12.92,
        c => ((c + 0.055) / 1.055).powf(2.4),
    })
});

const STEPS: usize = 16384;

/// The way back: from light to screen colour, in many small steps.
static SCREEN: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let screen = |light: f32| {
        let c = if light <= 0.003_130_8 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 };
        (c * 255.0).round() as u8
    };
    (0..=STEPS).map(|i| screen(i as f32 / STEPS as f32)).collect()
});

/// Light and alpha of every pixel, with the light already dimmed by the alpha. Mixing pixels
/// in this form is right: see-through pixels add no colour, so no dark or white edges appear.
type Light = Vec<[f32; 4]>;

fn to_light(rgba: &[u8]) -> Light {
    let light = &*LIGHT;
    let pixel = |p: &[u8]| {
        let alpha = p[3] as f32 / 255.0;
        [light[p[0] as usize] * alpha, light[p[1] as usize] * alpha, light[p[2] as usize] * alpha, alpha]
    };
    rgba.chunks_exact(4).map(pixel).collect()
}

fn to_bytes(light: &[[f32; 4]]) -> Vec<u8> {
    let screen = &*SCREEN;
    let byte = |l: f32| screen[(l * STEPS as f32 + 0.5) as usize];
    light.iter().flat_map(|p| [byte(p[0]), byte(p[1]), byte(p[2]), (p[3] * 255.0).round() as u8]).collect()
}

/// Dims the colours by the alpha, as the graphics card expects them.
pub(crate) fn dimmed(rgba: &[u8]) -> Vec<u8> {
    to_bytes(&to_light(rgba))
}

/// The picture, then the same picture half as big, again and again down to one pixel.
/// The card picks the one that fits, so big pictures look smooth when they are drawn small.
pub(crate) fn smaller_and_smaller(width: u32, height: u32, rgba: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    let (mut w, mut h) = (width as usize, height as usize);
    let mut light = to_light(rgba);
    let mut all = vec![(width, height, to_bytes(&light))];
    while w > 1 || h > 1 {
        let (new_w, new_h) = ((w / 2).max(1), (h / 2).max(1));
        let mut new = Vec::with_capacity(new_w * new_h);
        for y in 0..new_h {
            let lines = [y * 2, (y * 2 + 1).min(h - 1)];
            for x in 0..new_w {
                let columns = [x * 2, (x * 2 + 1).min(w - 1)];
                let mut sum = [0.0; 4];
                for line in lines {
                    for column in columns {
                        for (s, v) in sum.iter_mut().zip(light[line * w + column]) {
                            *s += v * 0.25;
                        }
                    }
                }
                new.push(sum);
            }
        }
        (w, h, light) = (new_w, new_h, new);
        all.push((w as u32, h as u32, to_bytes(&light)));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(color: png::ColorType, depth: png::BitDepth, palette: Option<Vec<u8>>, data: &[u8]) -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 2, 1);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if let Some(palette) = palette {
            encoder.set_palette(palette);
        }
        encoder.write_header().unwrap().write_image_data(data).unwrap();
        file
    }

    #[test]
    fn reads_every_kind_of_png() {
        use png::{BitDepth::*, ColorType::*};
        let read = |file: Vec<u8>| Picture::from_png(&file).unwrap().rgba;
        assert_eq!(read(png(Rgba, Eight, None, &[1, 2, 3, 4, 5, 6, 7, 8])), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(read(png(Rgb, Eight, None, &[1, 2, 3, 4, 5, 6])), [1, 2, 3, 255, 4, 5, 6, 255]);
        assert_eq!(read(png(Rgb, Sixteen, None, &[9, 0, 9, 0, 9, 0, 7, 0, 7, 0, 7, 0])), [9, 9, 9, 255, 7, 7, 7, 255]);
        assert_eq!(read(png(Grayscale, Eight, None, &[10, 20])), [10, 10, 10, 255, 20, 20, 20, 255]);
        assert_eq!(read(png(Grayscale, One, None, &[0b0100_0000])), [0, 0, 0, 255, 255, 255, 255, 255]);
        assert_eq!(read(png(GrayscaleAlpha, Eight, None, &[10, 20, 30, 40])), [10, 10, 10, 20, 30, 30, 30, 40]);
        assert_eq!(read(png(Indexed, Eight, Some(vec![1, 2, 3, 4, 5, 6]), &[1, 0])), [4, 5, 6, 255, 1, 2, 3, 255]);
    }

    #[test]
    fn a_written_picture_reads_the_same() {
        let rgba = (0..7 * 5 * 4).map(|i| (i * 37 % 256) as u8).collect();
        let picture = Picture { width: 7, height: 5, rgba };
        assert_eq!(Picture::from_png(&picture.to_png().unwrap()).unwrap(), picture);
        assert!(Picture { width: 7, height: 5, rgba: vec![0; 9] }.to_png().is_err());
    }

    #[test]
    fn bad_files_are_explained_and_never_crash() {
        assert!(Picture::from_png(&[0xFF, 0xD8, 0xFF]).unwrap_err().contains(".jpg"));
        assert!(Picture::from_png(b"hello").unwrap_err().contains("not a .png"));
        let good = png(png::ColorType::Rgba, png::BitDepth::Eight, None, &[9; 8]);
        for end in 0..good.len() - 12 {
            assert!(Picture::from_png(&good[..end]).is_err(), "cut off after {end}");
        }
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x55;
            let _ = Picture::from_png(&bad);
        }
    }

    #[test]
    fn frames_keep_their_pixels_and_never_mix() {
        // 5 x 2 frames of 3 x 4 pixels. Every frame has its own colour.
        let color = |x: u32, y: u32| [(x / 3 + y / 4 * 5) as u8 * 20 + 30, 0, 0, 255];
        let rgba = (0..8).flat_map(|y| (0..15).flat_map(move |x| color(x, y))).collect();
        let sheet = Picture { width: 15, height: 8, rgba }.frames(5, 2).unwrap();
        assert_eq!((sheet.parts.len(), sheet.size), (10, [3, 4]));
        let levels = smaller_and_smaller(sheet.picture.width, sheet.picture.height, &sheet.picture.rgba);
        for (width, height, rgba) in &levels[..FRAME_LEVELS] {
            for (i, part) in sheet.parts.iter().enumerate() {
                // All pixels that smooth drawing of this frame can touch.
                let at = |v: u16, all: u32| v as f32 / u16::MAX as f32 * all as f32;
                let (x0, x1) = (at(part[0], *width) - 0.49, at(part[2], *width) + 0.49);
                let (y0, y1) = (at(part[1], *height) - 0.49, at(part[3], *height) + 0.49);
                for y in y0 as u32..=(y1 as u32).min(height - 1) {
                    for x in x0 as u32..=(x1 as u32).min(width - 1) {
                        assert_eq!(rgba[((y * width + x) * 4) as usize], i as u8 * 20 + 30, "frame {i}");
                    }
                }
            }
        }
        let small = Picture { width: 4, height: 4, rgba: vec![0; 64] };
        assert!(small.frames(6, 1).unwrap_err().contains("4 x 4"));
        let strip = Picture { width: 8000, height: 10, rgba: vec![0; 320_000] };
        let sheet = strip.frames(100, 1).unwrap().picture;
        assert!(sheet.width < 2000 && sheet.height < 2000);
    }

    #[test]
    fn solid_colours_stay_exactly_the_same() {
        let all: Vec<u8> = (0..=255).flat_map(|c| [c, 255 - c, c / 2, 255]).collect();
        assert_eq!(dimmed(&all), all);
    }

    #[test]
    fn shrinking_ignores_the_colour_of_see_through_pixels() {
        // Two red pixels next to two see-through green ones must give half see-through red.
        let rgba = [255, 0, 0, 255, 0, 255, 0, 0, 255, 0, 0, 255, 0, 255, 0, 0];
        let all = smaller_and_smaller(2, 2, &rgba);
        assert_eq!(all.len(), 2);
        let (w, h, pixel) = &all[1];
        assert_eq!((*w, *h, pixel[1], pixel[2], pixel[3]), (1, 1, 0, 0, 128));
        let sizes: Vec<_> = smaller_and_smaller(5, 2, &[7; 40]).iter().map(|l| (l.0, l.1, l.2.len())).collect();
        assert_eq!(sizes, [(5, 2, 40), (2, 1, 8), (1, 1, 4)]);
    }
}
