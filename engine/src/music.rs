//! Reads .mp3, .ogg and .wav music piece by piece, while it plays.
//!
//! A song is never unpacked as a whole: that would take a second and a lot of memory. A small
//! thread stays about one second ahead of the loudspeaker and starts over at the end.

use std::io::Cursor;
use std::sync::{Arc, mpsc};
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

/// Music that is being played. Lives in the sound thread.
pub(crate) struct Tune {
    pieces: mpsc::Receiver<Piece>,
    now: Piece,
    at: f64,
    pub volume: f32,
    /// The next piece was not ready. Ask again when the next few moments are wanted.
    late: bool,
}

impl Tune {
    pub fn start(song: Song, volume: f32) -> Self {
        let (send, pieces) = mpsc::sync_channel(4);
        std::thread::spawn(move || read_forever(&song, &send));
        Self { pieces, now: Piece { moments: Vec::new(), rate: 1.0 }, at: 0.0, volume, late: false }
    }

    pub fn try_again(&mut self) {
        self.late = false;
    }

    /// The next moment for a loudspeaker with this rate.
    pub fn next(&mut self, rate: f32) -> [f32; 2] {
        while self.at as usize + 1 >= self.now.moments.len() {
            if self.late {
                return [0.0; 2];
            }
            let Ok(piece) = self.pieces.try_recv() else {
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

/// Ends when nobody listens any more.
fn read_forever(song: &Song, send: &mpsc::SyncSender<Piece>) {
    let mut last = [0.0; 2];
    let mut moments = vec![last];
    while let Ok(mut reader) = Reader::open(song) {
        let mut empty = true;
        while reader.more(&mut moments) {
            if moments.len() as f32 > reader.rate * 0.25 {
                last = moments[moments.len() - 1];
                empty = false;
                let piece = Piece { moments: std::mem::replace(&mut moments, vec![last]), rate: reader.rate };
                if send.send(piece).is_err() {
                    return;
                }
            }
        }
        // The rest is sent together with the beginning, so there is no gap.
        if empty && moments.len() < 2 {
            return;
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
