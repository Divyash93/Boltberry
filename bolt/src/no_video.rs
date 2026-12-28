//! In a browser, videos can not be shown yet. A game goes on as if the video was over.

use std::path::Path;
use std::sync::Arc;

pub enum Kind {
    Nv12,
}

pub struct Settings {
    pub sound_rate: u32,
    pub kind: Kind,
    pub graphics_card: bool,
}

#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub colors: [[f32; 4]; 3],
}

impl Frame {
    pub fn planes(&self) -> (&[u8], &[u8]) {
        (&[], &[])
    }
}

pub struct VideoSound;

impl VideoSound {
    pub fn pull(&mut self, _: &mut [[f32; 2]]) {}

    pub fn is_gone(&self) -> bool {
        true
    }
}

/// Only knows how big it is.
pub struct Video((u32, u32));

impl Video {
    pub fn open_with(_: &Path, _: &Settings) -> Result<Self, String> {
        Err("there are no files in a browser".into())
    }

    pub fn from_bytes(bytes: Arc<[u8]>, _: &Settings) -> Result<Self, String> {
        Ok(Self(size_of(&bytes).unwrap_or((16, 9))))
    }

    pub fn size(&self) -> (u32, u32) {
        self.0
    }

    pub fn frame(&mut self, _: f64) -> Option<&Frame> {
        None
    }

    pub fn take_sound(&mut self) -> Option<VideoSound> {
        None
    }

    pub fn position(&self) -> f64 {
        0.0
    }

    pub fn duration(&self) -> f64 {
        0.0
    }

    pub fn seek(&mut self, _: f64) {}

    pub fn set_paused(&mut self, _: bool) {}

    pub fn set_looping(&mut self, _: bool) {}

    pub fn is_over(&self) -> bool {
        true
    }
}

/// An .mp4 says it in the head of each track, at its end. The tracks for sound say 0.
fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    let heads = bytes.windows(4).enumerate().filter(|(i, w)| *w == b"tkhd" && *i >= 4);
    heads.filter_map(|(i, _)| {
        let number = |at: usize| Some(u32::from_be_bytes(*bytes.get(at..at + 4)?.as_array()?));
        let end = (i - 4).checked_add(number(i - 4)? as usize)?;
        // With 16 bits behind the point.
        let size = (number(end.checked_sub(8)?)? >> 16, number(end - 4)? >> 16);
        (size.0 > 0 && size.1 > 0).then_some(size)
    }).next()
}
