//! Reads .mp3, .ogg and .wav music piece by piece, while it plays.
//!
//! A song is never unpacked as a whole: that would take a second and a lot of memory. A small
//! thread stays about one second ahead of the loudspeaker and starts over at the end.
//! A browser has no threads for us: there the sound asks for a small piece whenever it needs one.

use std::io::Cursor;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;
use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;

/// A music file that can be played.
#[derive(Clone)]
pub struct Song {
    bytes: Arc<[u8]>,
}

impl Song {
    /// Makes sure that the file really has music in it.
    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        let song = Self { bytes: bytes.into() };
        let mut some = Vec::new();
        let mut reader = Reader::open(&song)?;
        while some.is_empty() {
            if !reader.more(&mut some) {
                return Err("there is no sound in this file".into());
            }
        }
        Ok(song)
    }

    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.bytes, &other.bytes)
    }
}

/// Unpacks a file from start to end.
pub(crate) struct Reader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    /// Moments for each second.
    pub rate: f32,
    buffer: Vec<f32>,
}

impl Reader {
    pub fn open(song: &Song) -> Result<Self, String> {
        let unknown = || "this is not music I know. Use .mp3, .ogg or .wav".to_string();
        let source = MediaSourceStream::new(Box::new(Cursor::new(song.bytes.clone())), Default::default());
        let format = symphonia::default::get_probe()
            .probe(&Hint::new(), source, Default::default(), Default::default())
            .map_err(|_| unknown())?;
        let track = format.default_track(TrackType::Audio).ok_or_else(unknown)?;
        let settings = track.codec_params.as_ref().and_then(|c| c.audio()).ok_or_else(unknown)?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(settings, &Default::default())
            .map_err(|_| unknown())?;
        let (track, rate) = (track.id, settings.sample_rate.unwrap_or(44_100) as f32);
        Ok(Self { format, decoder, track, rate, buffer: Vec::new() })
    }

    /// Adds the next few moments, left and right. False at the end.
    pub fn more(&mut self, out: &mut Vec<[f32; 2]>) -> bool {
        let packet = match self.format.next_packet() {
            Ok(Some(packet)) => packet,
            _ => return false,
        };
        if packet.track_id != self.track {
            return true;
        }
        match self.decoder.decode(&packet) {
            Ok(sound) => {
                self.rate = sound.spec().rate() as f32;
                let channels = sound.spec().channels().count().max(1);
                sound.copy_to_vec_interleaved(&mut self.buffer);
                let tidy = |s: f32| if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
                let both = |m: &[f32]| [tidy(m[0]), tidy(m[if channels > 1 { 1 } else { 0 }])];
                out.extend(self.buffer.chunks_exact(channels).map(both));
                true
            }
            // One broken piece is skipped, like every music player does.
            Err(Error::DecodeError(_) | Error::IoError(_)) => true,
            Err(_) => false,
        }
    }
}

/// A piece of a song. It starts with the last moment of the piece before it.
struct Piece {
    moments: Vec<[f32; 2]>,
    rate: f32,
}

/// Seconds in a piece. In a browser it is unpacked between two pictures, so it must be quick.
const PIECE: f32 = if cfg!(target_arch = "wasm32") { 0.03 } else { 0.25 };

/// Music that is being played. Lives in the sound thread, if there is one.
pub(crate) struct Tune {
    #[cfg(not(target_arch = "wasm32"))]
    pieces: mpsc::Receiver<Piece>,
    #[cfg(target_arch = "wasm32")]
    pieces: Endless,
    now: Piece,
    at: f64,
    pub volume: f32,
    /// The next piece was not ready. Ask again when the next few moments are wanted.
    late: bool,
}

impl Tune {
    pub fn start(song: Song, volume: f32) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let pieces = {
            let (send, pieces) = mpsc::sync_channel(4);
            std::thread::spawn(move || {
                let mut endless = Endless::new(song);
                // Ends when nobody listens any more.
                while let Some(piece) = endless.piece() && send.send(piece).is_ok() {}
            });
            pieces
        };
        #[cfg(target_arch = "wasm32")]
        let pieces = Endless::new(song);
        Self { pieces, now: Piece { moments: Vec::new(), rate: 1.0 }, at: 0.0, volume, late: false }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn piece(&mut self) -> Option<Piece> {
        self.pieces.try_recv().ok()
    }

    #[cfg(target_arch = "wasm32")]
    fn piece(&mut self) -> Option<Piece> {
        self.pieces.piece()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn try_again(&mut self) {
        self.late = false;
    }

    /// The next moment for a loudspeaker with this rate.
    pub fn next(&mut self, rate: f32) -> [f32; 2] {
        while self.at as usize + 1 >= self.now.moments.len() {
            if self.late {
                return [0.0; 2];
            }
            let Some(piece) = self.piece() else {
                self.late = true;
                return [0.0; 2];
            };
            self.at -= self.now.moments.len().saturating_sub(1) as f64;
            self.now = piece;
        }
        let (i, part) = (self.at as usize, self.at.fract() as f32);
        let (a, b) = (self.now.moments[i], self.now.moments[i + 1]);
        self.at += (self.now.rate / rate) as f64;
        [0, 1].map(|side| (a[side] + (b[side] - a[side]) * part) * self.volume)
    }
}

/// Reads a song again and again.
struct Endless {
    song: Song,
    /// None at the end of the file, and before the first start.
    reader: Option<Reader>,
    moments: Vec<[f32; 2]>,
    /// Nothing was sent since the file was opened.
    empty: bool,
}

impl Endless {
    fn new(song: Song) -> Self {
        Self { song, reader: None, moments: vec![[0.0; 2]], empty: false }
    }

    /// None if there is nothing to play in this file.
    fn piece(&mut self) -> Option<Piece> {
        loop {
            let reader = match &mut self.reader {
                Some(reader) => reader,
                none => {
                    self.empty = true;
                    none.insert(Reader::open(&self.song).ok()?)
                }
            };
            while reader.more(&mut self.moments) {
                if self.moments.len() as f32 > reader.rate * PIECE {
                    self.empty = false;
                    let last = self.moments[self.moments.len() - 1];
                    let moments = std::mem::replace(&mut self.moments, vec![last]);
                    return Some(Piece { moments, rate: reader.rate });
                }
            }
            // The rest is sent together with the beginning, so there is no gap.
            self.reader = None;
            if self.empty && self.moments.len() < 2 {
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MP3: &[u8] = include_bytes!("../tests/sounds/beep.mp3");
    const OGG: &[u8] = include_bytes!("../tests/sounds/beep.ogg");

    #[test]
    fn reads_mp3_and_ogg_on_both_sides() {
        for bytes in [MP3, OGG] {
            let mut reader = Reader::open(&Song::new(bytes.to_vec()).unwrap()).unwrap();
            let mut all = Vec::new();
            while reader.more(&mut all) {}
            let seconds = all.len() as f32 / reader.rate;
            assert!((0.45..0.6).contains(&seconds), "{seconds}");
            let loudest = |side: usize| all.iter().fold(0.0f32, |m, s| m.max(s[side].abs()));
            assert!((loudest(0) - 0.5).abs() < 0.08 && (loudest(1) - 0.1).abs() < 0.05);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_song_repeats_without_a_gap() {
        let mut tune = Tune::start(Song::new(OGG.to_vec()).unwrap(), 1.0);
        // Three seconds of a half second song, at another rate than the file has.
        let mut quiet = 0;
        let mut longest = 0;
        for _ in 0..3 * 48_000 {
            let mut s = tune.next(48_000.0);
            while tune.late {
                std::thread::sleep(std::time::Duration::from_millis(1));
                tune.try_again();
                s = tune.next(48_000.0);
            }
            quiet = if s[0].abs() < 0.01 { quiet + 1 } else { 0 };
            longest = longest.max(quiet);
        }
        assert!(longest < 480, "silent for {longest} moments");
    }

    #[test]
    fn bad_files_are_explained() {
        assert!(Song::new(b"hello".to_vec()).err().unwrap().contains(".mp3"));
        assert!(Song::new(Vec::new()).is_err());
        for end in (0..OGG.len()).step_by(97) {
            let _ = Song::new(OGG[..end].to_vec()); // must not crash
        }
    }
}
