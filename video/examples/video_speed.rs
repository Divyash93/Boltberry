//! Measures how much work a video is, without a window and without a loudspeaker.
//! `cargo run --release --example video_speed` or `... --example speed my.mp4`

#[path = "../tests/maker/mod.rs"]
mod maker;

use boltberry_video::{Kind, Settings, Video};
use maker::{Make, make};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

/// Seconds that all processor cores together worked for this program.
fn worked() -> f64 {
    let mut times = [FILETIME::default(); 4];
    let [a, b, kernel, user] = &mut times;
    // Safe: all four places are alive.
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, kernel, user) }.unwrap();
    [kernel, user].map(|t| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7).iter().sum()
}

fn main() {
    let own: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let files = if own.is_empty() {
        [(1280, 720), (1920, 1080)]
            .map(|(width, height)| make(&format!("busy{height}.mp4"), &Make { width, height, pictures: 300, busy: true, ..Make::default() }))
            .to_vec()
    } else {
        own
    };
    for file in files {
        println!("{}", file.file_name().unwrap_or_default().display());
        for graphics_card in [true, false] {
            for kind in [Kind::Rgba, Kind::Nv12] {
                measure(&file, &Settings { kind, graphics_card, ..Settings::default() });
            }
        }
    }
}

fn measure(file: &Path, settings: &Settings) {
    let start = Instant::now();
    let mut video = Video::open_with(file, settings).unwrap();
    let opened = start.elapsed();
    while video.frame(0.0).is_none() {
        std::thread::sleep(Duration::from_micros(200));
    }
    let first = start.elapsed();

    // As fast as it can: the clock jumps to the next picture as soon as there is one.
    let (start, before) = (Instant::now(), worked());
    let (mut now, mut pictures) = (1.0 / 30.0, 0);
    while !video.is_over() && start.elapsed() < Duration::from_secs(5) {
        if video.frame(now).is_some() {
            pictures += 1;
            now += 1.0 / 30.0;
        } else if video.position() + 0.05 > video.duration() {
            break;
        } else {
            std::thread::sleep(Duration::from_micros(200));
        }
    }
    let each = start.elapsed().as_secs_f64() * 1000.0 / pictures as f64;
    let work = (worked() - before) * 1000.0 / pictures as f64;

    // Like in a game: 60 times a second, with sound.
    video.seek(0.0);
    let mut sound = video.take_sound();
    let (dropped, before, start) = (video.dropped(), worked(), Instant::now());
    let (mut slowest, mut shown) = (0.0f64, 0);
    for i in 1..=300 {
        let asked = Instant::now();
        shown += video.frame(100.0 + i as f64 / 60.0).is_some() as u32;
        slowest = slowest.max(asked.elapsed().as_secs_f64() * 1000.0);
        if let Some(sound) = &mut sound {
            sound.pull(&mut [[0.0; 2]; 800]);
        }
        std::thread::sleep((start + Duration::from_secs_f64(i as f64 / 60.0)).saturating_duration_since(Instant::now()));
    }
    let percent = (worked() - before) / start.elapsed().as_secs_f64() * 100.0;
    println!(
        "  {:<13} {:?}: open {:>3.0} ms, first picture {:>3.0} ms | flat out {each:>5.2} ms a picture, {work:>5.2} ms of processor \
         | playing {percent:>4.1} % of one core, {shown} shown, {} dropped, slowest frame() {slowest:.2} ms",
        if video.on_graphics_card() { "graphics card" } else { "processor" },
        settings.kind,
        opened.as_secs_f64() * 1000.0,
        first.as_secs_f64() * 1000.0,
        video.dropped() - dropped,
    );
}
