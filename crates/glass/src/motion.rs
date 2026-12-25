//! Motion as in Skylight: one spring for everything that moves, short eases for
//! everything that fades. Times are in seconds.

pub const PERIOD: f32 = 0.062;
pub const DAMPING: f32 = 0.76;
/// For something that is thrown.
pub const LOOSE: f32 = 0.62;
/// For things that answer a finger: a little livelier.
pub const LIVELY: f32 = 0.58;

/// A layer that is hidden is blurred and smaller as well.
pub const HIDDEN_BLUR: f32 = 10.0;
pub const HIDDEN_ZOOM: f32 = 0.85;
pub const SHOW: f32 = 0.320;
pub const HIDE: f32 = 0.160;
pub const SWAP: f32 = 0.170;
pub const PULSE: f32 = 0.260;
pub const POP: f32 = 0.420;
pub const SLIDE: f32 = 0.380;

/// A value that follows its goal like a weight on a spring.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub now: f32,
    pub speed: f32,
    pub goal: f32,
    pub period: f32,
    pub damping: f32,
    /// Closer than this to the goal, and slow, it has arrived.
    near: f32,
}

impl Spring {
    /// `near` is the smallest difference anyone could see.
    pub fn new(at: f32, near: f32) -> Self {
        Self { now: at, speed: 0.0, goal: at, period: PERIOD, damping: DAMPING, near }
    }

    pub fn with(self, period: f32, damping: f32) -> Self {
        Self { period, damping, ..self }
    }

    pub fn jump(&mut self, to: f32) {
        (self.now, self.goal, self.speed) = (to, to, 0.0);
    }

    pub fn moving(&self) -> bool {
        self.now != self.goal || self.speed != 0.0
    }

    /// Exact for any length of step, so a slow computer sees the same motion.
    /// True while it is still on its way.
    pub fn step(&mut self, t: f32) -> bool {
        if !self.moving() {
            return false;
        }
        let w = 1.0 / self.period;
        let a = self.now - self.goal;
        let d = self.damping.min(0.999);
        let wd = w * (1.0 - d * d).sqrt();
        let b = (self.speed + d * w * a) / wd;
        let fall = (-d * w * t).exp();
        let (sin, cos) = (wd * t).sin_cos();
        let x = fall * (a * cos + b * sin);
        self.speed = -d * w * x + fall * wd * (b * cos - a * sin);
        self.now = self.goal + x;
        if x.abs() < self.near && self.speed.abs() * self.period < self.near {
            self.jump(self.goal);
        }
        self.moving()
    }
}

/// A value on its way from one to another in a fixed time.
#[derive(Clone, Copy, Debug)]
pub struct Ease {
    from: f32,
    to: f32,
    past: f32,
    time: f32,
}

impl Ease {
    pub fn new(at: f32) -> Self {
        Self { from: at, to: at, past: 0.0, time: 0.0 }
    }
    pub fn go(&mut self, to: f32, time: f32) {
        if to != self.to {
            *self = Self { from: self.now(), to, past: 0.0, time };
        }
    }
    /// Starts over at `from`.
    pub fn run(&mut self, from: f32, to: f32, time: f32) {
        *self = Self { from, to, past: 0.0, time };
    }
    pub fn goal(&self) -> f32 {
        self.to
    }
    pub fn moving(&self) -> bool {
        self.past < self.time
    }
    pub fn step(&mut self, t: f32) -> bool {
        self.past = (self.past + t).min(self.time);
        self.moving()
    }
    pub fn now(&self) -> f32 {
        let part = if self.time > 0.0 { self.past / self.time } else { 1.0 };
        self.from + (self.to - self.from) * curve(part, (0.0, 0.0), (0.58, 1.0))
    }
}

/// Shrinks something for a moment and lets it spring back. `part` runs from 0 to 1.
pub fn pop(part: f32, low: f32) -> f32 {
    let steps = [(0.0, 1.0), (0.3, low), (0.7, 1.03), (1.0, 1.0)];
    let part = part.clamp(0.0, 1.0);
    let i = steps.iter().rposition(|s| s.0 <= part).unwrap_or(0).min(steps.len() - 2);
    let ((t0, a), (t1, b)) = (steps[i], steps[i + 1]);
    a + (b - a) * curve((part - t0) / (t1 - t0), (0.3, 0.0), (0.2, 1.0))
}

/// Cubic curve from (0, 0) to (1, 1) with two handles, as in a style sheet.
pub fn curve(x: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let at = |p: f32, q: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * p + 3.0 * u * t * t * q + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..18 {
        let mid = (low + high) / 2.0;
        if at(a.0, b.0, mid) < x { low = mid } else { high = mid }
    }
    at(a.1, b.1, (low + high) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_spring_overshoots_a_little_and_arrives() {
        let mut s = Spring::new(0.0, 0.001);
        s.goal = 1.0;
        let (mut most, mut time) = (0f32, 0.0);
        while s.step(1.0 / 240.0) {
            most = most.max(s.now);
            time += 1.0 / 240.0;
        }
        assert_eq!(s.now, 1.0);
        assert!((1.01..1.06).contains(&most), "{most}");
        assert!((0.3..0.7).contains(&time), "{time}");
    }
    #[test]
    fn steps_of_any_length_agree() {
        let run = |steps: usize| {
            let mut s = Spring::new(0.0, 1e-6);
            (s.goal, s.speed) = (100.0, -300.0);
            (0..steps).for_each(|_| { s.step(0.12 / steps as f32); });
            s.now
        };
        assert!((run(1) - run(60)).abs() < 0.05);
    }
    #[test]
    fn eases_end_where_they_should() {
        let mut e = Ease::new(0.0);
        e.go(1.0, SHOW);
        assert_eq!(e.now(), 0.0);
        while e.step(0.05) {}
        assert_eq!(e.now(), 1.0);
        assert_eq!((pop(0.0, 0.9), pop(1.0, 0.9)), (1.0, 1.0));
        assert!((pop(0.3, 0.9) - 0.9).abs() < 1e-3);
    }
}
