//! Changes whole lines of a text and leaves everything else exactly as it is.

use std::collections::{BTreeMap, BTreeSet};

/// Lines count from 0.
#[derive(Default)]
pub struct Patch {
    pub gone: BTreeSet<usize>,
    pub new: BTreeMap<usize, String>,
    /// New lines that go in front of a line.
    pub before: BTreeMap<usize, Vec<String>>,
}

impl Patch {
    pub fn apply(&self, text: &str) -> String {
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let mut all = String::with_capacity(text.len() + 64);
        let add = |all: &mut String, new: &[String]| {
            if !all.is_empty() && !all.ends_with('\n') {
                all.push_str(end);
            }
            for line in new {
                all.push_str(line);
                all.push_str(end);
            }
        };
        for (n, line) in lines.iter().enumerate() {
            if let Some(new) = self.before.get(&n) {
                add(&mut all, new);
            }
            if self.gone.contains(&n) {
                continue;
            }
            match self.new.get(&n) {
                Some(new) => {
                    all.push_str(new);
                    all.push_str(&line[line.trim_end_matches(['\r', '\n']).len()..]);
                }
                None => all.push_str(line),
            }
        }
        for new in self.before.range(lines.len()..).map(|(_, new)| new) {
            add(&mut all, new);
        }
        all
    }
}

/// The space in front of a line.
pub fn space_of(line: &str) -> String {
    let line = line.trim_start_matches('\u{feff}');
    line[..line.len() - line.trim_start().len()].into()
}

/// The comment at the end of a line, with some space before it.
pub fn comment_of(line: &str) -> String {
    let mut in_text = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_text = !in_text,
            '#' if !in_text => return format!("  {}", &line[i..]),
            _ => {}
        }
    }
    String::new()
}

/// At most 2 digits after the point, and never "-0".
pub fn tidy(n: f32) -> f64 {
    (n as f64 * 100.0).round() / 100.0 + 0.0
}
