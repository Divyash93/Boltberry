//! Makes small test videos with the encoders of Windows.
//!
//! Every picture tells its number: 8 bars on the upper half are the bits, white for 1. The lower
//! half has a colour of its own for each number. The sound is silent, with a beep of a tenth of a
//! second at the start of every second.

#![allow(dead_code)]

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{GUID, HSTRING, Result};

pub struct Make {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub pictures: u32,
    /// Samples for each second.
    pub sound: Option<u32>,
    /// Adds moving noise, so that decoding is as much work as for a real film.
    pub busy: bool,
}

impl Default for Make {
    fn default() -> Self {
        Self { width: 320, height: 192, fps: 30, pictures: 60, sound: Some(48_000), busy: false }
    }
}

/// Y, U and V of the lower half.
pub fn color(number: u32) -> [u8; 3] {
    [60 + (number * 37 % 120) as u8, 60 + (number * 53 % 130) as u8, 60 + (number * 71 % 130) as u8]
}

/// The number in a picture, from its bars. `red` gives the first byte of a pixel.
pub fn number(width: u32, height: u32, first: impl Fn(u32, u32) -> u8) -> u32 {
    (0..8).map(|bit| ((first(width * (bit * 2 + 1) / 16, height / 4) > 128) as u32) << bit).sum()
}

/// A folder of our own for test files.
pub fn folder() -> PathBuf {
    // Two runs at the same time need two folders.
    let folder = std::env::var("BOLTBERRY_TEST_VIDEOS").map_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("target/videos"), PathBuf::from);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

pub fn make(name: &str, m: &Make) -> PathBuf {
    let path = folder().join(name);
    write(&path, m).unwrap_or_else(|e| panic!("could not make {name}: {e}"));
    path
}

fn write(path: &Path, m: &Make) -> Result<()> {
    // Plain calls with objects and memory that are alive.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None)?;
        let kind = |major: &GUID, sub: &GUID| -> Result<IMFMediaType> {
            let kind = MFCreateMediaType()?;
            kind.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
            kind.SetGUID(&MF_MT_SUBTYPE, sub)?;
            Ok(kind)
        };
        let picture = |sub: &GUID| -> Result<IMFMediaType> {
            let kind = kind(&MFMediaType_Video, sub)?;
            kind.SetUINT64(&MF_MT_FRAME_SIZE, (m.width as u64) << 32 | m.height as u64)?;
            kind.SetUINT64(&MF_MT_FRAME_RATE, (m.fps as u64) << 32 | 1)?;
            kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
            kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            Ok(kind)
        };
        let coded = picture(&MFVideoFormat_H264)?;
        coded.SetUINT32(&MF_MT_AVG_BITRATE, if m.busy { m.width * m.height * 4 } else { 1_000_000 })?;
        let pictures = writer.AddStream(&coded)?;
        writer.SetInputMediaType(pictures, &picture(&MFVideoFormat_NV12)?, None)?;

        let mut sounds = None;
        if let Some(rate) = m.sound {
            let sound = |sub: &GUID, bytes: u32| -> Result<IMFMediaType> {
                let kind = kind(&MFMediaType_Audio, sub)?;
                kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
                kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
                Ok(kind)
            };
            let stream = writer.AddStream(&sound(&MFAudioFormat_AAC, 24_000)?)?;
            let input = sound(&MFAudioFormat_PCM, rate * 4)?;
            input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            writer.SetInputMediaType(stream, &input, None)?;
            sounds = Some((stream, rate));
        }
        writer.BeginWriting()?;
        let send = |stream: u32, bytes: &[u8], start: i64, end: i64| -> Result<()> {
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(start)?;
            sample.SetSampleDuration(end - start)?;
            writer.WriteSample(stream, &sample)
        };
        let time = |count: u32, each_second: u32| count as i64 * 10_000_000 / each_second as i64;
        let mut told = 0;
        for i in 0..m.pictures {
            send(pictures, &nv12(i, m), time(i, m.fps), time(i + 1, m.fps))?;
            if let Some((stream, rate)) = sounds {
                let until = (i + 1) * rate / m.fps;
                let bytes: Vec<u8> = (told..until)
                    .flat_map(|n| {
                        let on = if n % rate < rate / 10 { 0.5 } else { 0.0 };
                        let left = (n as f32 * 1000.0 * TAU / rate as f32).sin() * on;
                        // The right side is half as loud.
                        [left, left * 0.5].map(|s| (s * 32767.0) as i16).map(i16::to_le_bytes)
                    })
                    .flatten()
                    .collect();
                send(stream, &bytes, time(told, rate), time(until, rate))?;
                told = until;
            }
        }
        writer.Finalize()
    }
}

fn nv12(number: u32, m: &Make) -> Vec<u8> {
    let (w, h) = (m.width as usize, m.height as usize);
    let [y, u, v] = color(number);
    let mut noise = number.wrapping_mul(77_777) | 1;
    let mut bytes = Vec::with_capacity(w * h * 3 / 2);
    for row in 0..h {
        for x in 0..w {
            bytes.push(if row < h / 2 {
                if number >> (x * 8 / w) & 1 == 1 { 235 } else { 16 }
            } else if m.busy {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let wave = (x + row * 2 + number as usize * 7) % 128;
                (60 + wave + (noise % 24) as usize) as u8
            } else {
                y
            });
        }
    }
    for row in 0..h / 2 {
        for _ in 0..w / 2 {
            bytes.extend(if row < h / 4 { [128, 128] } else { [u, v] });
        }
    }
    bytes
}
