//! Reads the ".atlas" text file: which picture is where on which page.

use crate::data::Page;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Spot {
    pub page: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Empty space that was cut away around the picture, and its full size.
    pub off_x: f32,
    pub off_y: f32,
    pub full_w: f32,
    pub full_h: f32,
    pub turned: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Atlas {
    pub pages: Vec<Page>,
    pub(crate) spots: HashMap<String, Spot>,
}

impl Atlas {
    pub fn parse(text: &str) -> Result<Atlas, String> {
        let mut atlas = Atlas::default();
        let mut names: Vec<(String, i32, Spot)> = Vec::new();
        let mut new_page = true;
        let mut in_spot = false;
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.is_empty() {
                new_page = true;
                in_spot = false;
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                if new_page {
                    atlas.pages.push(Page { file: line.to_string(), size: [0, 0], smooth: true });
                    new_page = false;
                    in_spot = false;
                } else {
                    names.push((line.to_string(), -1, Spot { page: atlas.pages.len() as u32 - 1, ..Spot::default() }));
                    in_spot = true;
                }
                continue;
            };
            let (key, value) = (key.trim(), value.trim());
            let mut n = [0.0f32; 4];
            let mut count = 0;
            for (to, part) in n.iter_mut().zip(value.split(',')) {
                *to = part.trim().parse::<i32>().unwrap_or(0) as f32;
                count += 1;
            }
            if let Some((_, index, s)) = names.last_mut().filter(|_| in_spot) {
                match (key, count) {
                    ("bounds", 4) => (s.x, s.y, s.w, s.h) = (n[0], n[1], n[2], n[3]),
                    ("xy", 2..) => (s.x, s.y) = (n[0], n[1]),
                    ("size", 2..) => (s.w, s.h) = (n[0], n[1]),
                    ("offsets", 4) => (s.off_x, s.off_y, s.full_w, s.full_h) = (n[0], n[1], n[2], n[3]),
                    ("orig", 2..) => (s.full_w, s.full_h) = (n[0], n[1]),
                    ("offset", 2..) => (s.off_x, s.off_y) = (n[0], n[1]),
                    ("rotate", _) => s.turned = value == "true" || value == "90",
                    ("index", _) => *index = n[0] as i32,
                    _ => {}
                }
            } else if let Some(page) = atlas.pages.last_mut() {
                match key {
                    "size" if count >= 2 => page.size = [n[0] as u32, n[1] as u32],
                    "filter" => page.smooth = !value.to_ascii_lowercase().contains("nearest"),
                    _ => {}
                }
            }
        }
        if atlas.pages.is_empty() {
            return Err("The atlas file has no picture pages in it".into());
        }
        // Names with a number ("run_3") win over plain names, and the last of them over earlier ones.
        for (name, index, mut spot) in names {
            if spot.full_w <= 0.0 {
                spot.full_w = spot.w;
            }
            if spot.full_h <= 0.0 {
                spot.full_h = spot.h;
            }
            if index >= 0 {
                atlas.spots.insert(format!("{name}_{index}"), spot.clone());
            }
            atlas.spots.entry(name).or_insert(spot);
        }
        Ok(atlas)
    }

    /// From a place on the picture (0 to 1) to the place on its page.
    pub(crate) fn uv(&self, s: &Spot, uv: [f32; 2]) -> [f32; 2] {
        let x = uv[0] * s.full_w - s.off_x;
        let y = uv[1] * s.full_h - (s.full_h - s.off_y - s.h);
        let (px, py) = if s.turned { (s.x + s.h - y, s.y + x) } else { (s.x + x, s.y + y) };
        let size = self.pages[s.page as usize].size;
        let part = |p: f32, size: u32| if size > 0 { p / size as f32 } else { 0.0 };
        [part(px, size[0]), part(py, size[1])]
    }
}
