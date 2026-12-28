//! When the next picture is drawn. Usually at once, as fast as the screen can show them.

use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

/// After something happened, everything goes on this long without resting. Seconds.
const AWAKE: f32 = 0.5;

pub struct Pace {
    /// When the picture after the last one should come, if there is a limit.
    due: Option<Instant>,
    /// Nothing has to be drawn until then, if nothing happens.
    rests: Option<Instant>,
    awake: Instant,
    /// Pictures that the screen shows in each second, if it is waited for.
    screen: Option<f32>,
}

impl Pace {
    pub fn new(screen: Option<f32>, now: Instant) -> Self {
        Self { due: None, rests: None, awake: now + Duration::from_secs(1), screen }
    }

    /// A picture begins now. There may be `most` in each second, and the game has nothing to show for
    /// `rest` seconds.
    pub fn drawn(&mut self, now: Instant, most: Option<f32>, rest: f32) {
        // A screen that is not faster than the limit makes the limit by itself.
        let most = most.filter(|m| *m >= 1.0 && self.screen.is_none_or(|s| s > m * 1.02));
        self.due = most.map(|most| {
            let step = Duration::from_secs_f32(1.0 / most);
            // Steps are counted from where the last picture should have been, so that small delays do
            // not add up. After a long one it starts again from now.
            self.due.map(|d| d + step).filter(|d| *d > now && *d <= now + step * 2).unwrap_or(now + step)
        });
        self.rests = (rest > 0.0).then(|| now + Duration::from_secs_f32(rest.min(1.0)));
    }

    /// A key, the mouse, or anything else.
    pub fn happened(&mut self, now: Instant) {
        self.awake = now + Duration::from_secs_f32(AWAKE);
    }

    /// Until when to wait, or None if the next picture can be drawn now.
    pub fn wait(&self, now: Instant) -> Option<Instant> {
        // The screen shows a picture only when its own next one comes. Half of that earlier is in time.
        let early = Duration::from_secs_f32(self.screen.map_or(0.0, |s| 0.5 / s));
        let due = self.due.and_then(|d| d.checked_sub(early));
        let rests = self.rests.filter(|_| now >= self.awake);
        due.max(rests).filter(|at| *at > now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many pictures come in two seconds, if time goes on in small steps.
    fn count(screen: Option<f32>, most: Option<f32>, rest: f32, event: bool) -> usize {
        let start = Instant::now();
        let mut pace = Pace::new(screen, start);
        let mut n = 0;
        for i in 0..30_000 {
            let now = start + Duration::from_micros(i * 100);
            if event && i % 1000 == 0 {
                pace.happened(now);
            }
            if pace.wait(now).is_none() {
                pace.drawn(now, most, rest);
                n += (i >= 10_000) as usize;
            }
        }
        n
    }

    #[test]
    fn there_are_not_more_pictures_than_wanted() {
        assert!((118..=122).contains(&count(None, Some(60.0), 0.0, false)));
        assert!((58..=62).contains(&count(Some(144.0), Some(30.0), 0.0, false)));
        assert!(count(None, None, 0.0, false) > 10_000);
        assert!(count(Some(60.0), Some(60.0), 0.0, false) > 10_000, "the screen does that itself");
    }

    #[test]
    fn it_rests_only_while_nothing_happens() {
        assert!((18..=22).contains(&count(None, None, 0.1, false)));
        assert!(count(None, None, 0.1, true) > 10_000);
        assert!((118..=122).contains(&count(None, Some(60.0), 0.1, true)));
    }
}
