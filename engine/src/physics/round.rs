//! Two balls that can roll. What `turning.rs` does for all shapes is much shorter for them: they
//! touch in one spot on the line between their middles, and a push there never turns them.
//! Only what rubs does.

use super::RECOVER;
use super::play::One;
use glam::Vec2;

/// Two balls that are near each other in this frame. Both move freely.
pub(super) struct Round {
    pub a: u32,
    pub b: u32,
    /// How thick they are, from the middle to the edge.
    pub reach: [f32; 2],
    pub friction: f32,
    pub bounce: f32,
    /// From the last small step.
    normal: Vec2,
    push: f32,
    came: f32,
    /// How they were to each other when they last held on: from `b` to `a`, and how far each had
    /// turned. Nothing while they do not touch.
    held: Option<(Vec2, [f32; 2])>,
    /// How far they slid before this frame.
    slid: f32,
    pub name: u64,
}

impl Round {
    pub fn new(a: usize, b: usize, reach: [f32; 2], friction: f32, bounce: f32, name: u64, slid: f32) -> Self {
        let (normal, push, came) = (Vec2::Y, 0.0, 0.0);
        Self { a: a as u32, b: b as u32, reach, friction, bounce, normal, push, came, held: None, slid, name }
    }

    /// Which way `a` must go, and how far. Nothing if they do not touch.
    fn overlap(&self, far: Vec2) -> Option<(Vec2, f32)> {
        let both = self.reach[0] + self.reach[1];
        let long = far.length_squared();
        if long >= both * both {
            return None;
        }
        let long = long.sqrt();
        Some(if long > 1e-5 { (far / long, both - long) } else { (Vec2::Y, both) })
    }

    /// The same for two that are so fast that they could be through each other already. Then they
    /// touch where they first met on their way.
    fn overlap_on_the_way(&self, from: Vec2, way: Vec2) -> Option<(Vec2, f32)> {
        let both = self.reach[0] + self.reach[1];
        let long = from.length();
        if long > 1e-5 && long <= both * 1.001 {
            // They touched already. It must go back to the side it came from.
            let normal = from / long;
            let deep = both - (from + way).dot(normal);
            return (deep > 0.0).then_some((normal, deep));
        }
        let (square, half) = (way.length_squared(), from.dot(way));
        let under = half * half - square * (from.length_squared() - both * both);
        let when = (-half - under.max(0.0).sqrt()) / square;
        if under <= 0.0 || !(0.0..=1.0).contains(&when) {
            return self.overlap(from + way);
        }
        let normal = (from + way * when) / both;
        Some((normal, both - (from + way).dot(normal)))
    }

    /// Whatever the game itself moved into something is put outside, without making it faster.
    pub fn put_outside(&self, a: One, b: One) {
        let (a, b) = (a.quick, b.quick);
        if let Some((normal, deep)) = self.overlap(a.at - b.at)
            && deep > 0.05
        {
            let part = normal * (deep * 0.5 / (a.light + b.light));
            a.at += part * a.light;
            b.at -= part * b.light;
        }
    }

    /// Pushes them apart if they overlap, and holds them where they rub on each other.
    pub fn push(&mut self, one: One, two: One, h: f32) {
        self.push = 0.0;
        let (a, b, ta, tb) = (one.quick, two.quick, one.turn, two.turn);
        let (far, before) = (a.at - b.at, a.before - b.before);
        let way = far - before;
        let fast = way.length_squared() > (self.reach[0] + self.reach[1]).powi(2) * 0.16;
        let Some((n, deep)) = (if fast { self.overlap_on_the_way(before, way) } else { self.overlap(far) }) else {
            (self.held, self.slid) = (None, 0.0);
            return;
        };
        self.normal = n;
        self.came = (a.speed - b.speed).dot(n);
        // Things that already move apart need less, or they would become faster and faster.
        let deep = deep.min(((RECOVER - self.came) * h).max(0.0));
        if deep <= 0.0 {
            (self.held, self.slid) = (None, 0.0);
            return;
        }
        let light = a.light + b.light;
        self.push = deep / light;
        a.at += n * (self.push * a.light);
        b.at -= n * (self.push * b.light);

        let t = n.perp();
        let (was, turned) = self.held.unwrap_or((before, [ta.old_far, tb.old_far]));
        let slip = self.slip((a.at - b.at - was).dot(t), [ta.far - turned[0], tb.far - turned[1]]);
        let [ra, rb] = self.reach;
        let heavy = light + ta.light * ra * ra + tb.light * rb * rb;
        let most = self.friction * self.push;
        let hold = (-slip / heavy).clamp(-most, most);
        a.at += t * (hold * a.light);
        b.at -= t * (hold * b.light);
        ta.roll(-ta.light * ra * hold);
        tb.roll(-tb.light * rb * hold);
        self.slid = 0.0;
        self.held = Some((a.at - b.at, [ta.far, tb.far]));
        if n.y.abs() > 0.5 {
            *if n.y > 0.0 { one.ground } else { two.ground } = true;
        }
    }

    /// How far their edges slid along each other: they moved so far, and turned so far.
    fn slip(&self, along: f32, turned: [f32; 2]) -> f32 {
        along - turned[0] * self.reach[0] - turned[1] * self.reach[1] + self.slid
    }

    /// The name, and how far they slid since they last held on, for the next frame.
    pub fn remember(&self, far: Vec2, turned: [f32; 2]) -> Option<(u64, f32)> {
        let (was, old) = self.held.filter(|_| self.push > 0.0)?;
        Some((self.name, self.slip((far - was).dot(self.normal.perp()), [turned[0] - old[0], turned[1] - old[1]])))
    }

    /// Bouncy ones jump back, once it is known how fast they are.
    pub fn jump_back(&self, one: One, two: One, h: f32) {
        if self.push <= 0.0 {
            return;
        }
        let (a, b) = (one.quick, two.quick);
        let bounces = self.bounce > 0.0 && self.came < -(20.0 + 2.0 * a.falls.abs().max(b.falls.abs()) * h);
        let speed = (a.speed - b.speed).dot(self.normal);
        // Being put outside must not make it fly away, or a pile would never lie still.
        let push = if bounces { (-self.came * self.bounce - speed).max(0.0) } else { self.came.max(0.0).min(speed) - speed };
        let push = self.normal * (push / (a.light + b.light));
        a.speed += push * a.light;
        b.speed -= push * b.light;
    }
}
