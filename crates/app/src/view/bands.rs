//! An equaliser. Every band is a point that goes up and down.
use armourless_glass::controls::Pointer;
use armourless_glass::motion::{Ease, Spring};
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align};
use armourless_glass::{Painter, Rect};

pub const TALL: f32 = 196.0;
const NAMES: [&str; 8] = ["100", "200", "400", "800", "1.6k", "3.2k", "6.4k", "12.8k"];
/// Tenths of a decibel, up and down.
const MOST: f32 = 60.0;
const STEP: f32 = 5.0;
const KNOB: f32 = 14.0;

pub struct Bands {
    pub area: Rect,
    line: [Spring; 8],
    held: Option<usize>,
    near: Option<usize>,
    lift: Ease,
    stale: bool,
}

/// "+3", "−1.5" or "0".
fn words(tenths: f32) -> String {
    let v = tenths.round() as i32;
    let sign = match v.signum() { 1 => "+", -1 => "\u{2212}", _ => "" };
    let v = v.abs();
    if v % 10 == 0 { format!("{sign}{}", v / 10) } else { format!("{sign}{}.{}", v / 10, v % 10) }
}

/// The nearest value the headphones know.
fn snap(tenths: f32) -> f32 {
    ((tenths / STEP).round() * STEP).clamp(-MOST, MOST)
}

impl Bands {
    pub fn new(values: [i16; 8]) -> Self {
        let line = values.map(|v| Spring::new(v as f32, 0.1));
        Self { area: Rect::default(), line, held: None, near: None, lift: Ease::new(0.0), stale: false }
    }
    pub fn after(&mut self, old: Self) {
        self.stale = old.stale;
        for (new, old) in self.line.iter_mut().zip(old.line) {
            let goal = new.goal;
            *new = old;
            new.goal = goal;
        }
        (self.held, self.near, self.lift) = (old.held, old.near, old.lift);
    }

    /// Where the points can be.
    fn plot(&self) -> Rect {
        rect(self.area.x, self.area.y + 30.0, self.area.w, self.area.h - 30.0 - 30.0)
    }
    fn x(&self, i: usize) -> f32 {
        let cell = self.area.w / 8.0;
        self.area.x + cell * (i as f32 + 0.5)
    }
    fn y(&self, tenths: f32) -> f32 {
        let p = self.plot();
        p.y + (1.0 - (tenths / MOST + 1.0) / 2.0) * p.h
    }

    /// Band, its new value, and whether that was the end of it.
    pub fn pointer(&mut self, e: Pointer) -> Option<(usize, f32, bool)> {
        let p = self.plot();
        let find = |at: (f32, f32)| {
            let i = ((at.0 - self.area.x) / (self.area.w / 8.0)).floor().clamp(0.0, 7.0) as usize;
            p.grow(KNOB).holds(at).then_some(i)
        };
        let value = |at: (f32, f32)| snap((1.0 - (at.1 - p.y) / p.h * 2.0) * MOST);
        match e {
            Pointer::Down(at) => {
                self.held = find(at);
                self.near = self.held;
                let i = self.held?;
                self.lift.go(1.0, 0.12);
                // Taking hold of a point does not move it, touching its track does.
                ((at.1 - self.y(self.line[i].now)).abs() > KNOB).then(|| (i, value(at), false))
            }
            Pointer::Move(at) => match self.held {
                Some(i) => {
                    let to = value(at);
                    (to != self.line[i].goal).then_some((i, to, false))
                }
                None => {
                    let near = find(at);
                    self.stale |= near != self.near;
                    self.near = near;
                    None
                }
            },
            Pointer::Up(_) | Pointer::Leave => {
                if matches!(e, Pointer::Leave) {
                    self.stale |= self.near.is_some();
                    self.near = None;
                }
                let i = self.held.take()?;
                self.lift.go(0.0, 0.2);
                Some((i, self.line[i].goal, true))
            }
        }
    }

    /// Arrow keys: another band, or another value for this one.
    pub fn key(&mut self, along: i32, up: i32) -> Option<(usize, f32, bool)> {
        self.stale = true;
        let Some(i) = self.near else {
            self.near = Some(0);
            return None;
        };
        self.near = Some((i as i32 + along).clamp(0, 7) as usize);
        (up != 0).then(|| (i, snap(self.line[i].goal + up as f32 * STEP), true))
    }

    pub fn moving(&self) -> bool {
        self.stale || self.lift.moving() || self.line.iter().any(Spring::moving)
    }
    pub fn step(&mut self, t: f32) -> bool {
        self.stale = false;
        let lift = self.lift.step(t);
        self.line.iter_mut().fold(lift, |on, s| s.step(t) | on)
    }

    /// A soft line through all points, never above or below its neighbours.
    fn curve(&self) -> Vec<(f32, f32)> {
        let at: Vec<_> = (0..8).map(|i| (self.x(i), self.y(self.line[i].now.clamp(-MOST - 4.0, MOST + 4.0)))).collect();
        let mut all = vec![at[0]];
        for pair in at.windows(2) {
            for n in 1..=12 {
                let part = n as f32 / 12.0;
                let ease = part * part * (3.0 - 2.0 * part);
                all.push((pair[0].0 + (pair[1].0 - pair[0].0) * part, pair[0].1 + (pair[1].1 - pair[0].1) * ease));
            }
        }
        all
    }

    pub fn draw(&self, p: &mut Painter) {
        let plot = self.plot();
        let zero = self.y(0.0);
        let small = style(10.0, 520.0, Align::Center);
        let cell = self.area.w / 8.0;
        p.fill(rect(plot.x + 4.0, zero - 0.4, plot.w - 8.0, 0.8), 0.0, WHITE, 0.16);
        for (i, name) in NAMES.iter().enumerate() {
            let (x, near) = (self.x(i), self.near == Some(i));
            p.fill(rect(x - 1.5, plot.y - 1.5, 3.0, plot.h + 3.0), 1.5, WHITE, if near { 0.16 } else { 0.08 });
            let value = words(self.line[i].goal);
            p.write(&value, small, rect(x - cell / 2.0, self.area.y + 4.0, cell, 14.0), WHITE, if near { 1.0 } else { 0.6 });
            p.write(name, small, rect(x - cell / 2.0, plot.y + plot.h + 13.0, cell, 14.0), WHITE, 0.45);
        }
        let curve = self.curve();
        let mut below = curve.clone();
        below.extend([(self.x(7), zero), (self.x(0), zero)]);
        p.inside(&below, WHITE, 0.09);
        p.line(&curve, 2.2, None, WHITE, 0.75);
        for i in 0..8 {
            let near = self.near == Some(i);
            let size = KNOB + if near { 1.5 + 5.0 * self.lift.now() } else { 0.0 };
            let r = rect(self.x(i) - size / 2.0, self.y(self.line[i].now) - size / 2.0, size, size);
            p.fill(r.grow(1.8), size, [0.05, 0.05, 0.06], 0.9);
            p.fill(r, size / 2.0, WHITE, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bands(values: [i16; 8]) -> Bands {
        let mut b = Bands::new(values);
        b.area = rect(0.0, 0.0, 320.0, TALL);
        b
    }

    #[test]
    fn values_are_written_short() {
        assert_eq!([0.0, 30.0, -15.0, 5.0].map(words), ["0", "+3", "\u{2212}1.5", "+0.5"]);
    }

    #[test]
    fn a_point_moves_only_when_it_is_dragged() {
        let mut b = bands([30, 0, 0, 0, 0, 0, 0, -60]);
        let at = |b: &Bands, i: usize, v: f32| (b.x(i), b.y(v));
        assert_eq!(b.pointer(Pointer::Down(at(&b, 0, 28.0))), None);
        assert_eq!(b.pointer(Pointer::Move(at(&b, 0, 28.0))), None, "still the same step");
        assert_eq!(b.pointer(Pointer::Move(at(&b, 5, 41.0))), Some((0, 40.0, false)), "keeps the band it took");
        b.pointer(Pointer::Up((0.0, 0.0)));
        assert_eq!(b.pointer(Pointer::Down(at(&b, 3, 60.0))), Some((3, 60.0, false)), "a touch on the track");
        assert_eq!(b.pointer(Pointer::Move((b.x(3), -500.0))), Some((3, 60.0, false)));
        assert!(b.pointer(Pointer::Up((0.0, 0.0))).is_some_and(|e| e.2));
        assert_eq!(b.pointer(Pointer::Down((b.x(3), TALL + 60.0))), None);
    }

    #[test]
    fn arrows_go_in_steps_and_stop_at_the_ends() {
        let mut b = bands([60, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(b.key(0, 1), None, "the first one only shows where it is");
        assert_eq!(b.key(0, 1), Some((0, 60.0, true)));
        assert_eq!(b.key(0, -1), Some((0, 55.0, true)));
        b.key(1, 0);
        assert_eq!(b.key(0, -1), Some((1, -5.0, true)));
    }
}
