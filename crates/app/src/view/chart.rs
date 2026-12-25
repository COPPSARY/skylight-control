//! Fan speed over temperature. Points can be dragged, and never below what is safe.
use armourless_core::fans::Curves;
use armourless_glass::controls::Pointer;
use armourless_glass::motion::{Ease, Spring};
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align, Style};
use armourless_glass::theme::{BLUE, ORANGE};
use armourless_glass::{Colour, Material, Painter, Rect, Shadow, Theme};

pub const TALL: f32 = 172.0;
const AXIS: Style = style(10.5, 480.0, Align::Center);
const COLOURS: [Colour; 2] = [ORANGE, BLUE];
const LEFT: f32 = 38.0;
const BELOW: f32 = 18.0;

pub struct Chart {
    pub area: Rect,
    curves: Curves,
    /// Processor and graphics.
    lines: [[Spring; 8]; 2],
    /// Which of them can be moved right now.
    active: [bool; 2],
    temp: Option<u32>,
    held: Option<usize>,
    /// The one the keyboard or the pointer is at.
    pub near: Option<usize>,
    lift: Ease,
    stale: bool,
}

impl Chart {
    pub fn new(curves: Curves, speeds: [[u8; 8]; 2], active: [bool; 2], temp: Option<u32>) -> Self {
        let lines = speeds.map(|l| l.map(|v| Spring::new(v as f32, 0.02)));
        Self { area: Rect::default(), curves, lines, active, temp, held: None, near: None, lift: Ease::new(0.0), stale: false }
    }

    /// Goes on from how the old one looked.
    pub fn after(&mut self, old: Self) {
        self.stale = old.temp != self.temp || old.active != self.active || old.stale || old.curves != self.curves;
        for (new, old) in self.lines.iter_mut().flatten().zip(old.lines.into_iter().flatten()) {
            let goal = new.goal;
            *new = old;
            new.goal = goal;
        }
        (self.held, self.near, self.lift) = (old.held, old.near, old.lift);
    }

    fn plot(&self) -> Rect {
        rect(self.area.x + LEFT, self.area.y + 8.0, self.area.w - LEFT - 10.0, self.area.h - 8.0 - BELOW)
    }
    fn x(&self, degrees: f32) -> f32 {
        let p = self.plot();
        p.x + (degrees - 30.0) / 70.0 * p.w
    }
    fn y(&self, percent: f32) -> f32 {
        let p = self.plot();
        p.y + (1.0 - percent / 100.0) * p.h
    }
    /// The line whose points can be taken.
    fn lead(&self) -> usize {
        !self.active[0] as usize
    }

    /// Point, new speed, and whether that was the end of it.
    pub fn pointer(&mut self, e: Pointer) -> Option<(usize, f32, bool)> {
        let p = self.plot();
        let cell = p.w / 7.0;
        let find = |at: (f32, f32)| {
            let i = ((at.0 - p.x) / cell).round().clamp(0.0, 7.0) as usize;
            let far = (at.1 - self.y(self.lines[self.lead()][i].now)).abs();
            (self.area.holds(at) && far < 26.0).then_some(i)
        };
        let speed = |at: (f32, f32)| (1.0 - (at.1 - p.y) / p.h) * 100.0;
        match e {
            Pointer::Down(at) => {
                self.held = find(at);
                self.near = self.held;
                if self.held.is_some() {
                    self.lift.go(1.0, 0.12);
                }
                None
            }
            Pointer::Move(at) => match self.held {
                Some(i) => Some((i, speed(at), false)),
                None => {
                    let near = find(at);
                    self.stale |= near != self.near;
                    self.near = near;
                    None
                }
            },
            Pointer::Up(at) => {
                let i = self.held.take()?;
                self.lift.go(0.0, 0.2);
                Some((i, speed(at), true))
            }
            Pointer::Leave => {
                self.held = None;
                self.stale |= self.near.is_some();
                self.near = None;
                self.lift.go(0.0, 0.2);
                None
            }
        }
    }

    /// Arrow keys: another point, or another speed for this one.
    pub fn key(&mut self, along: i32, up: i32) -> Option<(usize, f32, bool)> {
        let i = self.near.unwrap_or(4);
        self.stale = true;
        self.near = Some((i as i32 + along).clamp(0, 7) as usize);
        (up != 0).then(|| (i, self.lines[self.lead()][i].goal + up as f32, true))
    }

    pub fn moving(&self) -> bool {
        self.stale || self.lift.moving() || self.lines.iter().flatten().any(Spring::moving)
    }
    pub fn step(&mut self, t: f32) -> bool {
        self.stale = false;
        let lift = self.lift.step(t);
        self.lines.iter_mut().flatten().fold(lift, |on, s| s.step(t) | on)
    }

    pub fn draw(&self, p: &mut Painter, theme: &Theme) {
        let plot = self.plot();
        let grid = self.curves.grid.map(|t| self.x(t as f32));
        let points = |speeds: [f32; 8]| -> Vec<(f32, f32)> { grid.into_iter().zip(speeds.map(|v| self.y(v))).collect() };
        for percent in [0, 25, 50, 75, 100] {
            let y = self.y(percent as f32);
            p.fill(rect(plot.x, y - 0.4, plot.w, 0.8), 0.0, WHITE, if percent == 0 { 0.16 } else { 0.07 });
            if percent > 0 {
                let s = Style { align: Align::Right, ..AXIS };
                p.write(&format!("{percent}%"), s, rect(self.area.x, y - 7.0, LEFT - 6.0, 14.0), WHITE, 0.45);
            }
        }
        for t in [30, 50, 70, 90, 100] {
            p.write(&format!("{t}\u{b0}"), AXIS, rect(self.x(t as f32) - 15.0, plot.y + plot.h + 3.0, 30.0, 14.0), WHITE, 0.45);
        }
        let lead = self.lead();
        let fan = if lead == 0 { &self.curves.cpu } else { &self.curves.gpu };
        // What is below would let it get too hot.
        let mut floor = points(fan.min.map(|v| v as f32));
        floor.extend([(plot.x + plot.w, plot.y + plot.h), (plot.x, plot.y + plot.h)]);
        p.inside(&floor, WHITE, 0.07);
        p.line(&points(fan.factory.map(|v| v as f32)), 1.4, Some(3.0), WHITE, 0.4);
        if let Some(t) = self.temp.filter(|t| *t >= 30) {
            let x = self.x(t.min(100) as f32);
            p.fill(rect(x - 0.6, plot.y, 1.2, plot.h), 0.0, WHITE, 0.4);
        }
        for i in [1 - lead, lead] {
            let line = points(self.lines[i].map(|s| s.now.clamp(0.0, 100.0)));
            p.line(&line, 2.4, None, COLOURS[i], if self.active[i] { 1.0 } else { 0.3 });
        }
        for (i, x) in grid.into_iter().enumerate() {
            let at = (x, self.y(self.lines[lead][i].now));
            let near = self.near == Some(i);
            let size = 9.0 + if near { 3.0 + 6.0 * self.lift.now() } else { 0.0 };
            let r = rect(at.0 - size / 2.0, at.1 - size / 2.0, size, size);
            p.fill(r.grow(1.6), size, [0.05, 0.05, 0.06], 0.9);
            p.fill(r, size / 2.0, if near { WHITE } else { COLOURS[lead] }, 1.0);
        }
        if let Some(i) = self.near {
            let speed = self.lines[lead][i].goal;
            let text = format!("{}\u{b0}  {speed:.0}%", self.curves.grid[i]);
            let s = style(12.0, 620.0, Align::Center);
            let w = p.text.width(&text, s) + 20.0;
            let x = (grid[i] - w / 2.0).clamp(self.area.x + 4.0, self.area.x + self.area.w - w - 4.0);
            let above = self.y(speed) - 44.0;
            let y = if above < self.area.y + 2.0 { self.y(speed) + 18.0 } else { above };
            let bubble = Material {
                tint: [0.12, 0.12, 0.14], cover: 0.72, bezel: 8.0, bend: 6.0,
                shadow: Some(Shadow { down: 3.0, soft: 6.0, strength: 0.35 }), ..theme.button()
            };
            p.lens(rect(x, y, w, 26.0), 13.0, &bubble, 5.0);
            p.write(&text, s, rect(x, y, w, 26.0), WHITE, 1.0);
        }
    }
}
