mod maker;

use boltberry_video::{Frame, Kind, Settings, Video, VideoSound};
use maker::{Make, color, make};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;

fn quiet(graphics_card: bool) -> Settings {
    Settings { sound_rate: 0, graphics_card, ..Settings::default() }
}

fn number(f: &Frame) -> u32 {
    maker::number(f.width, f.height, |x, y| match f.kind {
        Kind::Rgba => f.pixels[((y * f.width + x) * 4) as usize],
        Kind::Nv12 => f.pixels[(y * f.width + x) as usize],
    })
}

/// Asks again and again at the same moment, until there is a picture.
fn wait(video: &mut Video, now: f64) -> Frame {
    let start = Instant::now();
    loop {
        if let Some(frame) = video.frame(now) {
            return frame.clone();
        }
        assert!(start.elapsed() < Duration::from_secs(10), "no picture at {now}: {:?}", video.problem());
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// When a picture is shown, a little after it begins.
fn moment(number: u32) -> f64 {
    if number == 0 { 0.0 } else { (number as f64 + 0.1) / 30.0 }
}

fn check_colors(f: &Frame, number: u32) {
    let [y, u, v] = color(number).map(|c| c as f32 / 255.0);
    let exact = f.colors.map(|c| ((c[0] * y + c[1] * u + c[2] * v + c[3]) * 255.0).clamp(0.0, 255.0));
    // Close to all corners of the lower half, where a wrong size or stride would show.
    for x in [4, f.width / 2, f.width - 5] {
        for y in [f.height / 2 + 6, f.height * 3 / 4, f.height - 5] {
            let got = &f.pixels[((y * f.width + x) * 4) as usize..][..4];
            for (exact, got) in exact.iter().zip(got) {
                assert!((exact - *got as f32).abs() < 9.0, "picture {number} at {x} {y}: {exact} {got}");
            }
        }
    }
}

/// Plays with a clock of 60 pictures a second. The sound is pulled like a sound card does it.
/// Gives back the numbers of the pictures with the time they came, and the sound.
fn play(video: &mut Video, sound: &mut Option<VideoSound>, seconds: f64) -> (Vec<(f64, u32)>, Vec<[f32; 2]>) {
    let (mut seen, mut heard) = (Vec::new(), Vec::new());
    let start = Instant::now();
    let mut began = None;
    for i in 0.. {
        let now = i as f64 / 60.0;
        while start.elapsed().as_secs_f64() < now {
            std::thread::sleep(Duration::from_millis(1));
        }
        if let Some(frame) = video.frame(now) {
            let began = *began.get_or_insert(now);
            seen.push((now - began, number(frame)));
        }
        if let (Some(sound), Some(_)) = (&mut *sound, began) {
            let mut out = [[0.0; 2]; RATE as usize / 60];
            sound.pull(&mut out);
            heard.extend(out);
        }
        if began.is_some_and(|began| now - began >= seconds) {
            break;
        }
    }
    (seen, heard)
}

/// Where beeps start, in seconds.
fn beeps(sound: &[[f32; 2]]) -> Vec<f64> {
    let mut found = Vec::new();
    let mut quiet = usize::MAX / 2;
    for (i, s) in sound.iter().enumerate() {
        if s[0].abs() > 0.1 {
            if quiet > RATE as usize / 5 {
                found.push(i as f64 / RATE as f64);
            }
            quiet = 0;
        } else {
            quiet += 1;
        }
    }
    found
}

#[test]
fn every_picture_comes_at_its_time_with_the_right_colors() {
    let path = make("plain.mp4", &Make::default());
    for card in [false, true] {
        let mut video = Video::open_with(&path, &quiet(card)).unwrap();
        println!("on the graphics card: {}", video.on_graphics_card());
        assert_eq!(video.size(), (320, 192));
        assert!((video.duration() - 2.0).abs() < 0.05, "{}", video.duration());
        assert!(!video.has_sound() && video.take_sound().is_none());
        for i in 0..60 {
            let frame = wait(&mut video, 100.0 + moment(i));
            assert_eq!(number(&frame), i);
            check_colors(&frame, i);
            assert!((frame.time - i as f64 / 30.0).abs() < 0.001, "{} {}", frame.time, i);
            assert!(video.frame(100.0 + (i as f64 + 0.9) / 30.0).is_none(), "no picture is new twice");
        }
        assert!(!video.is_over());
        assert!(video.frame(110.0).is_none() && video.is_over());
        assert_eq!(video.last_frame().map(number), Some(59));
        assert_eq!((video.dropped(), video.problem()), (0, None));
    }
}

#[test]
fn sizes_that_do_not_fit_the_blocks_of_the_decoder() {
    for (width, height) in [(322, 182), (130, 98), (854, 480), (1280, 720), (1920, 1080)] {
        let m = Make { width, height, pictures: 4, sound: None, ..Make::default() };
        let path = make(&format!("{width}x{height}.mp4"), &m);
        for card in [false, true] {
            for kind in [Kind::Rgba, Kind::Nv12] {
                let mut video = Video::open_with(&path, &Settings { kind, ..quiet(card) }).unwrap();
                assert_eq!(video.size(), (width, height));
                for i in 0..4 {
                    let frame = wait(&mut video, moment(i));
                    assert_eq!((frame.width, frame.height, number(&frame)), (width, height, i));
                    if kind == Kind::Rgba {
                        check_colors(&frame, i);
                        continue;
                    }
                    let (y, uv) = frame.planes();
                    assert_eq!((y.len() as u32, uv.len() as u32), (width * height, width * height / 2));
                    let last = [y[y.len() - 5], uv[uv.len() - 6], uv[uv.len() - 5]];
                    for (got, exact) in last.iter().zip(color(i)) {
                        assert!(got.abs_diff(exact) < 6, "{last:?} {:?}", color(i));
                    }
                }
            }
        }
    }
}

#[test]
fn sound_and_picture_stay_together() {
    for rate in [48_000, 44_100] {
        let path = make(&format!("sound{rate}.mp4"), &Make { pictures: 90, sound: Some(rate), ..Make::default() });
        let mut video = Video::open(&path).unwrap();
        assert!(video.has_sound());
        let mut sound = video.take_sound();
        let (seen, heard) = play(&mut video, &mut sound, 2.9);
        for (time, number) in &seen {
            let off = time - *number as f64 / 30.0;
            assert!((-0.02..0.05).contains(&off), "picture {number} came {off} late");
        }
        assert!(seen.len() > 80, "{}", seen.len());
        let beeps = beeps(&heard);
        println!("{rate}: beeps at {beeps:?}, dropped {}", video.dropped());
        assert_eq!(beeps.len(), 3);
        for (i, at) in beeps.iter().enumerate() {
            assert!((at - i as f64).abs() < 0.03, "beep {i} at {at}");
        }
        let loudest = |side: usize| heard.iter().map(|s| s[side].abs()).fold(0.0, f32::max);
        assert!((loudest(0) - 0.5).abs() < 0.1 && (loudest(1) - 0.25).abs() < 0.05, "{} {}", loudest(0), loudest(1));
        assert_eq!(video.problem(), None);
    }
}

#[test]
fn the_picture_follows_a_sound_card_with_another_clock() {
    let path = make("drift.mp4", &Make { pictures: 150, ..Make::default() });
    let mut video = Video::open(&path).unwrap();
    let mut sound = video.take_sound().unwrap();
    wait(&mut video, 0.0);
    let mut pulled = 0;
    let mut number_now = 0;
    for i in 1..240 {
        // A sound card that is 5 percent too fast.
        let mut out = [[0.0; 2]; 840];
        sound.pull(&mut out);
        pulled += 840;
        std::thread::sleep(Duration::from_millis(12));
        if let Some(frame) = video.frame(i as f64 / 60.0) {
            number_now = number(frame);
        }
        let apart = pulled as f64 / RATE as f64 - number_now as f64 / 30.0;
        assert!((-0.05..0.12).contains(&apart), "{apart} apart after {i}");
    }
}

#[test]
fn loops_without_a_gap() {
    let path = make("loop.mp4", &Make { pictures: 30, ..Make::default() });
    let mut video = Video::open(&path).unwrap();
    video.set_looping(true);
    let mut sound = video.take_sound();
    let (seen, heard) = play(&mut video, &mut sound, 3.5);
    let numbers: Vec<u32> = seen.iter().map(|s| s.1).collect();
    println!("length {}", video.duration());
    assert!(numbers.len() > 95, "{numbers:?}");
    let back = numbers.windows(2).filter(|n| n[1] < n[0]).count();
    assert_eq!(back, 3, "{numbers:?}");
    println!("length {} beeps {:?}", video.duration(), beeps(&heard));
    for (i, at) in beeps(&heard).iter().enumerate() {
        assert!((at - i as f64 * video.duration()).abs() < 0.03, "beep {i} at {at}");
    }
    assert!(!video.is_over());

    // Without looping it stops at the end of this round, though the next one is ready.
    video.set_looping(false);
    let (seen, heard) = play_on(&mut video, &mut sound, 1.5);
    assert!(video.is_over());
    assert_eq!(seen.last().map(|s| s.1), Some(29));
    assert!(heard[heard.len() - RATE as usize / 2..].iter().all(|s| s[0] == 0.0), "silence after the end");
    assert!(beeps(&heard).is_empty(), "nothing of the next round is heard");
    assert!((video.position() - video.duration()).abs() < 0.001);

    // From here it can go on or start again.
    video.set_looping(true);
    let (seen, _) = play_on(&mut video, &mut sound, 0.3);
    assert_eq!(seen[0].1, 0);
}

/// Like `play`, for a video that runs already.
fn play_on(video: &mut Video, sound: &mut Option<VideoSound>, seconds: f64) -> (Vec<(f64, u32)>, Vec<[f32; 2]>) {
    let (mut seen, mut heard) = (Vec::new(), Vec::new());
    for i in 0..(seconds * 60.0) as u32 {
        std::thread::sleep(Duration::from_millis(16));
        let now = 1000.0 + i as f64 / 60.0;
        if let Some(frame) = video.frame(if i == 0 { f64::NAN } else { now }) {
            seen.push((now, number(frame)));
        }
        if let Some(sound) = sound {
            let mut out = [[0.0; 2]; RATE as usize / 60];
            sound.pull(&mut out);
            heard.extend(out);
        }
    }
    (seen, heard)
}

#[test]
fn seeks_to_the_exact_picture() {
    let path = make("seek.mp4", &Make { pictures: 200, ..Make::default() });
    for card in [false, true] {
        let mut video = Video::open_with(&path, &Settings { graphics_card: card, ..Settings::default() }).unwrap();
        let mut sound = video.take_sound();
        wait(&mut video, 0.0);
        for (seconds, wanted) in [(5.01, 150), (1.0, 30), (0.0, 0), (3.35, 100), (99.0, 199), (-5.0, 0), (f64::NAN, 0), (2.99, 89)] {
            let start = Instant::now();
            video.seek(seconds);
            let frame = wait(&mut video, 1.0);
            println!("seek to {seconds} took {:?}", start.elapsed());
            assert_eq!(number(&frame), wanted, "after a seek to {seconds}");
        }
        // The next beep after 2.99 is at 3.0.
        let (seen, heard) = play_on(&mut video, &mut sound, 0.5);
        assert_eq!(seen[0].1, 90);
        let at = beeps(&heard)[0];
        assert!((at - 0.01).abs() < 0.03, "beep at {at}");

        // Many seeks at once end at the last one, with pictures on the way.
        let mut between = 0;
        for i in 0..100 {
            video.seek(i as f64 / 30.0 + 0.01);
            between += video.frame(2000.0).is_some() as u32;
            std::thread::sleep(Duration::from_millis(4));
        }
        while number(video.last_frame().unwrap()) != 99 {
            wait(&mut video, 2000.0);
        }
        println!("{between} pictures while seeking 100 times");
        assert!(between > 3);

        // A paused video shows the new place, and stays there.
        video.set_paused(true);
        video.seek(4.01);
        assert_eq!(number(&wait(&mut video, 3000.0)), 120);
        assert!(video.frame(3005.0).is_none());
        assert!((video.position() - 4.01).abs() < 0.001);
    }
}

#[test]
fn a_pause_stops_picture_and_sound() {
    let path = make("pause.mp4", &Make::default());
    let mut video = Video::open(&path).unwrap();
    let mut sound = video.take_sound();
    play(&mut video, &mut sound, 1.02);
    let before = video.position();
    video.set_paused(true);
    let (seen, heard) = play_on(&mut video, &mut sound, 0.5);
    assert!(seen.is_empty() && video.position() == before);
    assert!(heard[128..].iter().all(|s| *s == [0.0; 2]), "soft for a moment, then silent");
    assert!(heard.windows(2).all(|s| (s[0][0] - s[1][0]).abs() < 0.1), "no click");
    video.set_paused(false);
    let (seen, _) = play_on(&mut video, &mut sound, 0.5);
    assert!(seen.len() >= 13, "{seen:?}");
}

#[test]
fn sound_that_nobody_pulls_does_not_stop_the_picture() {
    let path = make("unheard.mp4", &Make { pictures: 120, ..Make::default() });
    let mut video = Video::open(&path).unwrap();
    let mut sound = None;
    let (seen, _) = play(&mut video, &mut sound, 2.5);
    assert!(seen.len() > 70);
    // Listening starts at the right place.
    let place = video.position();
    let mut sound = video.take_sound();
    let (_, heard) = play_on(&mut video, &mut sound, 1.0);
    let at = beeps(&heard)[0] + place;
    assert!((at - 3.0).abs() < 0.06, "beep at {at}");
}

#[test]
fn a_slow_game_gets_fewer_pictures_but_the_right_ones() {
    let path = make("slow.mp4", &Make { pictures: 90, ..Make::default() });
    let mut video = Video::open_with(&path, &quiet(true)).unwrap();
    let start = Instant::now();
    let mut began = 0.0;
    let mut seen = 0;
    while !video.is_over() {
        std::thread::sleep(Duration::from_millis(90));
        let now = start.elapsed().as_secs_f64();
        if let Some(frame) = video.frame(now) {
            if seen == 0 {
                began = now;
            }
            seen += 1;
            let late = now - began - number(frame) as f64 / 30.0;
            // Only three pictures wait, so after a long game frame the newest is a little old.
            assert!((-0.01..0.2).contains(&late), "{late} late");
        }
    }
    println!("{seen} pictures, {} dropped", video.dropped());
    assert!(video.dropped() > 20);
}

#[test]
fn catches_up_after_a_very_long_stop() {
    let path = make("long.mp4", &Make { pictures: 250, ..Make::default() });
    let mut video = Video::open(&path).unwrap();
    video.set_looping(true);
    wait(&mut video, 0.0);
    // As if the game stood still for many rounds, and then came back.
    let length = video.duration();
    let place = length * 20.0 + 4.0;
    let stopped = Instant::now();
    for i in 0..400 {
        let now = place + i as f64 / 100.0;
        std::thread::sleep(Duration::from_millis(10));
        if let Some(frame) = video.frame(now) {
            let late = (now % length) - number(frame) as f64 / 30.0;
            if (0.0..0.1).contains(&late) {
                println!("right again after {:?}, {} dropped", stopped.elapsed(), video.dropped());
                return;
            }
        }
    }
    panic!("never came back");
}

#[test]
fn dropping_in_the_middle_is_quick_and_clean() {
    let path = make("drop.mp4", &Make::default());
    for i in 0..30 {
        let mut video = Video::open_with(&path, &Settings { graphics_card: i % 2 == 0, ..Settings::default() }).unwrap();
        let mut sound = video.take_sound().unwrap();
        std::thread::sleep(Duration::from_millis(i));
        video.frame(0.0);
        if i % 3 == 0 {
            video.seek(1.0);
        }
        let start = Instant::now();
        drop(video);
        assert!(start.elapsed() < Duration::from_millis(500), "{:?}", start.elapsed());
        assert!(sound.is_gone());
        sound.pull(&mut [[0.0; 2]; 100]);
    }
}

#[test]
fn plays_from_memory_and_on_another_thread() {
    let path = make("memory.mp4", &Make::default());
    let bytes = std::fs::read(path).unwrap();
    let video = std::thread::spawn(move || Video::from_bytes(bytes, &Settings::default()).unwrap());
    let mut video = video.join().unwrap();
    let sound = video.take_sound().unwrap();
    std::thread::spawn(move || drop(sound)).join().unwrap();
    assert!(video.has_sound());
    assert_eq!(number(&wait(&mut video, 0.0)), 0);
}

#[test]
fn says_what_is_wrong_in_plain_words() {
    let error = |path: PathBuf| Video::open(path).err().unwrap();
    let missing = error(maker::folder().join("nothing.mp4"));
    assert!(missing.contains("nothing.mp4") && missing.contains("no such file"), "{missing}");
    let text = maker::folder().join("text.mp4");
    std::fs::write(&text, "I am not a video. ".repeat(100)).unwrap();
    let wrong = error(text);
    assert!(wrong.contains("not a video"), "{wrong}");
    let empty = maker::folder().join("empty.mp4");
    std::fs::write(&empty, "").unwrap();
    println!("{wrong}\n{}\n{}", error(empty), error(maker::folder()));
    assert!(Video::from_bytes(vec![1, 2, 3], &Settings::default()).is_err());
}

#[test]
fn broken_files_never_crash_or_hang() {
    let good = std::fs::read(make("whole.mp4", &Make { pictures: 30, ..Make::default() })).unwrap();
    let mut random = 7u32;
    for round in 0..40 {
        let mut bytes = good.clone();
        if round % 4 == 0 {
            bytes.truncate(good.len() * (round + 1) / 41);
        } else {
            for _ in 0..round * 3 {
                random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                let place = (random >> 8) as usize % bytes.len();
                bytes[place] = random as u8;
            }
        }
        let Ok(mut video) = Video::from_bytes(bytes, &Settings { graphics_card: round % 2 == 0, ..Settings::default() }) else {
            continue;
        };
        let mut sound = video.take_sound();
        let start = Instant::now();
        let mut i = 0;
        while !video.is_over() && start.elapsed() < Duration::from_millis(500) {
            video.frame(i as f64 / 60.0);
            if let Some(sound) = &mut sound {
                sound.pull(&mut [[0.0; 2]; 800]);
            }
            i += 1;
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Makes a file with ffmpeg. `None` when this computer has no ffmpeg.
fn ffmpeg(name: &str, options: &str) -> Option<PathBuf> {
    let path = maker::folder().join(name);
    let mut command = Command::new("ffmpeg");
    let made = command.args(["-y", "-v", "error"]).args(options.split(' ')).arg(&path).stdin(std::process::Stdio::null()).spawn();
    let Ok(mut made) = made else {
        println!("no ffmpeg here, left out: {name}");
        return None;
    };
    // Now and then a test never ended. If it is ffmpeg, this says so.
    let start = Instant::now();
    loop {
        if let Some(status) = made.try_wait().unwrap() {
            assert!(status.success());
            return Some(path);
        }
        if start.elapsed() > Duration::from_secs(40) {
            let _ = made.kill();
            panic!("ffmpeg did not end: {name}");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Left upper corner red, right upper corner green, the rest blue.
const CORNERS: &str = "-f lavfi -i color=blue:s=SIZE:r=30:d=1,drawbox=0:0:iw/2:ih/2:red:fill,drawbox=iw/2:0:iw/2:ih/2:lime:fill";

fn corner(f: &Frame, right: bool, down: bool) -> char {
    let (x, y) = (f.width * (1 + 2 * right as u32) / 4, f.height * (1 + 2 * down as u32) / 4);
    let p = &f.pixels[((y * f.width + x) * 4) as usize..][..3];
    ['r', 'g', 'b'][(0..3).max_by_key(|i| p[*i]).unwrap()]
}

#[test]
fn turned_videos_from_phones() {
    let Some(flat) = ffmpeg("flat.mp4", &(CORNERS.replace("SIZE", "320x192") + " -pix_fmt yuv420p")) else { return };
    // ffmpeg counts against the clock.
    for (angle, wanted) in [(0, "rgbb"), (-90, "brbg"), (180, "bbgr"), (90, "gbrb")] {
        let path = ffmpeg(&format!("turned{angle}.mp4"), &format!("-display_rotation {angle} -i {} -c copy", flat.display())).unwrap();
        for card in [false, true] {
            let mut video = Video::open_with(&path, &quiet(card)).unwrap();
            let f = wait(&mut video, 0.0);
            let size = if angle % 180 == 0 { (320, 192) } else { (192, 320) };
            assert_eq!((video.size(), (f.width, f.height)), (size, size), "{angle}");
            let corners: String = [(false, false), (true, false), (false, true), (true, true)].map(|(r, d)| corner(&f, r, d)).iter().collect();
            assert_eq!(corners, wanted, "{angle}, graphics card {card}");
        }
    }
}

#[test]
fn odd_sizes_and_other_formats() {
    let corners = |size: &str| CORNERS.replace("SIZE", size);
    let files = [
        ("odd.avi", corners("321x183") + " -c:v mjpeg -pix_fmt yuvj420p", (321, 183)),
        ("even.wmv", corners("320x192") + " -c:v wmv2 -b:v 2M", (320, 192)),
        ("full.mp4", corners("320x192") + " -c:v libx264 -pix_fmt yuvj420p", (320, 192)),
        ("small.mkv", corners("64x48") + " -c:v libx264 -pix_fmt yuv420p", (64, 48)),
        ("odd.webm", corners("321x183") + " -c:v libvpx-vp9 -pix_fmt yuv420p", (321, 183)),
        ("ten.mp4", corners("320x192") + " -c:v libx265 -x265-params log-level=error -pix_fmt yuv420p10le", (320, 192)),
    ];
    for (name, options, size) in files {
        let Some(path) = ffmpeg(name, &options) else { return };
        for card in [false, true] {
            match Video::open_with(&path, &quiet(card)) {
                Ok(mut video) => {
                    println!("{name}: plays, {:?}, graphics card {}", video.size(), video.on_graphics_card());
                    let f = wait(&mut video, 0.0);
                    assert_eq!((f.width, f.height), size, "{name}");
                    let corners = [corner(&f, false, false), corner(&f, true, false), corner(&f, true, true)];
                    assert_eq!(corners, ['r', 'g', 'b'], "{name}");
                    let red = &f.pixels[..3];
                    assert!(red[0] > 245 && red[1] < 12 && red[2] < 12, "{name}: red is {red:?}");
                }
                Err(e) => println!("{e}"),
            }
        }
    }
}

#[test]
fn files_from_ffmpeg_have_the_same_timing() {
    // Pictures that point to later ones, a sound start that is cut by an edit list, 5.1 sound.
    let options = "-f lavfi -i testsrc2=s=320x192:r=30:d=3 -f lavfi -i sine=1000:d=3:r=44100,asetnsamples=64,volume='if(lt(mod(t,1),0.1),8,0)':eval=frame,aformat=channel_layouts=5.1 -c:v libx264 -bf 3 -pix_fmt yuv420p -c:a aac";
    let Some(path) = ffmpeg("bframes.mp4", options) else { return };
    let mut video = Video::open(&path).unwrap();
    let mut sound = video.take_sound();
    let mut times = Vec::new();
    let mut heard = Vec::new();
    for i in 0..170 {
        std::thread::sleep(Duration::from_millis(12));
        if let Some(frame) = video.frame(i as f64 / 60.0) {
            times.push(frame.time);
        }
        if !times.is_empty() {
            let mut out = [[0.0; 2]; 800];
            sound.as_mut().unwrap().pull(&mut out);
            heard.extend(out);
        }
    }
    println!("first pictures {:?}, beeps {:?}, length {}", &times[..3], beeps(&heard), video.duration());
    assert_eq!(times[0], 0.0);
    assert!(times.windows(2).all(|t| t[1] > t[0]));
    for (i, at) in beeps(&heard).iter().enumerate() {
        assert!((at - i as f64).abs() < 0.05, "beep {i} at {at}");
    }
}

#[test]
fn missing_decoders_are_named() {
    let make = |name, codec: &str| ffmpeg(name, &format!("-f lavfi -i color=red:s=320x192:r=30:d=1 {codec}"));
    let Some(path) = make("prores.mov", "-c:v prores") else { return };
    let e = Video::open(&path).err().unwrap();
    println!("{e}");
    assert!(e.contains("no decoder"), "{e}");
    let sound = "-f lavfi -i color=red:s=320x192:r=30:d=1 -f lavfi -i sine=d=1 -pix_fmt yuv420p -c:a wavpack";
    let mut video = Video::open(ffmpeg("wavpack.mkv", sound).unwrap()).unwrap();
    println!("{:?}", video.problem());
    assert!(!video.has_sound() && video.problem().unwrap().contains("sound"));
    wait(&mut video, 0.0);
    let only_sound = ffmpeg("only.m4a", "-f lavfi -i sine=d=1").unwrap();
    let e = Video::open(only_sound).err().unwrap();
    assert!(e.contains("no picture"), "{e}");
}

#[test]
fn sound_can_be_longer_than_the_picture() {
    let options = "-f lavfi -i testsrc2=s=320x192:r=30:d=1 -f lavfi -i sine=1000:d=3:r=48000 -pix_fmt yuv420p -c:a aac";
    let Some(path) = ffmpeg("longer.mp4", options) else { return };
    let mut video = Video::open(path).unwrap();
    assert!((video.duration() - 3.0).abs() < 0.05);
    wait(&mut video, 0.0);
    for _ in 0..3 {
        video.seek(2.5);
        assert!((wait(&mut video, 0.0).time - 29.0 / 30.0).abs() < 0.001);
        assert!((video.position() - 2.5).abs() < 0.001);
    }
    assert!(video.frame(0.4).is_none() && !video.is_over());
    assert!(video.frame(0.6).is_none() && video.is_over());
}
