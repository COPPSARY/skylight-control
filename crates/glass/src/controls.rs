//! Controls made of glass. They swell under a finger, glow where it is, follow it
//! a little and spring back. What moves turns into a clear lens while it is held.
use crate::glass::{Glow, Material};
use crate::icons::Icon;
use crate::motion::{Ease, Spring, LIVELY, PERIOD};
use crate::paint::{rect, Painter, Rect, WHITE};
use crate::soft::{mix, Colour};
use crate::text::{style, Align};
use crate::theme::{Theme, GREEN};

pub type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    Move(Point),
    Down(Point),
    Up(Point),
    /// It left the window, or something else took over.
    Leave,
}

/// Follows less and less the further it goes, and never past `most`.
fn rubber(by: f32, most: f32) -> f32 {
    most * (1.0 - 1.0 / (by.abs() / most * 0.55 + 1.0)) * by.signum()
}

/// How something answers to being pressed.
#[derive(Clone, Copy, Debug)]
pub struct Feel {
    hold: Spring,
    pull: (Spring, Spring),
    light: Ease,
    hover: Ease,
    from: Point,
    at: Point,
    down: bool,
}

impl Default for Feel {
    fn default() -> Self {
        let lively = |near| Spring::new(0.0, near).with(PERIOD, LIVELY);
        Self {
            hold: lively(0.002), pull: (lively(0.05), lively(0.05)),
            light: Ease::new(0.0), hover: Ease::new(0.0), from: (0.0, 0.0), at: (0.0, 0.0), down: false,
        }
    }
}

impl Feel {
    pub fn down(&self) -> bool {
        self.down
    }
    pub fn hover(&self) -> f32 {
        self.hover.now()
    }

    /// True when it was pressed and let go again inside `area`.
    pub fn pointer(&mut self, area: Rect, e: Pointer) -> bool {
        match e {
            Pointer::Down(at) if area.holds(at) => {
                (self.down, self.from, self.at) = (true, at, at);
                self.hold.goal = 1.0;
                self.light.go(1.0, 0.10);
            }
            Pointer::Move(at) if self.down => {
                self.at = at;
                self.pull.0.goal = rubber(at.0 - self.from.0, 16.0);
                self.pull.1.goal = rubber(at.1 - self.from.1, 16.0);
            }
            Pointer::Move(at) => self.hover.go(area.holds(at) as u8 as f32, 0.14),
            Pointer::Up(at) if self.down => {
                self.let_go();
                // Letting go far away means changing one's mind.
                return area.grow(18.0).holds(at);
            }
            Pointer::Leave => {
                self.let_go();
                self.hover.go(0.0, 0.2);
            }
            _ => {}
        }
        false
    }

    /// The same as a short press, for the keyboard.
    pub fn tap(&mut self, area: Rect) {
        self.at = area.center();
        self.hold.speed += 9.0;
        self.light.run(0.8, 0.0, 0.48);
    }

    fn let_go(&mut self) {
        self.down = false;
        self.hold.goal = 0.0;
        (self.pull.0.goal, self.pull.1.goal) = (0.0, 0.0);
        self.light.go(0.0, 0.48);
    }

    pub fn moving(&self) -> bool {
        [self.hold, self.pull.0, self.pull.1].iter().any(Spring::moving) || self.light.moving() || self.hover.moving()
    }
    pub fn step(&mut self, t: f32) -> bool {
        [self.hold.step(t), self.pull.0.step(t), self.pull.1.step(t), self.light.step(t), self.hover.step(t)]
            .contains(&true)
    }

    /// Where it is while it is pressed and pulled.
    pub fn shape(&self, r: Rect) -> Rect {
        let swell = self.hold.now * 3.2;
        let (x, y) = (self.pull.0.now, self.pull.1.now);
        // Longer the way it is pulled, and thinner across.
        let (wide, tall) = (x.abs() * 0.34 - y.abs() * 0.12, y.abs() * 0.34 - x.abs() * 0.12);
        r.stretch(swell + wide, swell + tall).shift(x * 0.42, y * 0.42)
    }

    pub fn glow(&self, r: Rect, strength: f32) -> Option<Glow> {
        let on = self.light.now();
        let radius = r.w.max(r.h).min(90.0) * mix(0.7, 1.08, on);
        (on > 0.0).then_some(Glow { at: self.at, radius, strength: strength * on })
    }
}

/// A capsule with an icon, a label or both.
pub struct Button {
    pub area: Rect,
    pub icon: Option<&'static Icon>,
    pub label: String,
    /// Small number behind the label.
    pub count: usize,
    pub on: bool,
    /// Cannot be used right now.
    pub off: bool,
    /// Doing its work for so many seconds.
    pub busy: Option<f32>,
    pub feel: Feel,
}

impl Button {
    pub fn new(icon: Option<&'static Icon>, label: &str) -> Self {
        Self { area: Rect::default(), icon, label: label.into(), count: 0, on: false, off: false, busy: None, feel: Feel::default() }
    }

    pub fn pointer(&mut self, e: Pointer) -> bool {
        if self.off || self.busy.is_some() {
            self.feel.pointer(self.area, Pointer::Leave);
            return false;
        }
        self.feel.pointer(self.area, e)
    }
    pub fn step(&mut self, t: f32) -> bool {
        self.feel.step(t)
    }

    /// How wide it wants to be next to others, for how high it is.
    pub fn wish(&self, text: &crate::text::Text, tall: f32) -> f32 {
        let words = text.width(&self.label, self.style(tall));
        let icon = if self.icon.is_some() || self.busy.is_some() { 24.0 } else { 0.0 };
        (words + icon + tall * 0.82).max(tall)
    }
    fn style(&self, tall: f32) -> crate::text::Style {
        style(if tall < 32.0 { 12.5 } else { 13.0 }, 580.0, Align::Left)
    }

    pub fn draw(&self, p: &mut Painter, theme: &Theme) {
        let before = p.alpha;
        if self.off {
            p.alpha *= 0.4;
        }
        self.draw_all(p, theme);
        p.alpha = before;
    }

    fn draw_all(&self, p: &mut Painter, theme: &Theme) {
        let r = self.feel.shape(self.area);
        let cover = if self.on { 0.92 } else { 0.10 + 0.06 * self.feel.hover() };
        let m = Material { cover, glow: self.feel.glow(r, 0.34), ..theme.button() };
        p.lens(r, r.h / 2.0, &m, 0.0);
        let ink = if self.on { [0.0; 3] } else { WHITE };
        let text = self.style(self.area.h);
        let (cx, cy) = r.center();
        let size = if self.label.is_empty() { r.h * 0.56 } else { 17.0 };
        let glyph = self.icon.is_some() || self.busy.is_some();
        let gap = if glyph && !self.label.is_empty() { 7.0 } else { 0.0 };
        let words = p.text.width(&self.label, text);
        let count = if self.count > 0 { self.count.to_string() } else { String::new() };
        let small = style(11.5, 640.0, Align::Center);
        let badge = if self.count > 0 { (p.text.width(&count, small) + 10.0).max(18.0) } else { 0.0 };
        let room = if badge > 0.0 { badge + 7.0 } else { 0.0 };
        let icon = if glyph { size } else { 0.0 };
        let mut x = cx - (icon + gap + words + room) / 2.0;
        if let Some(time) = self.busy {
            p.spinner_of((x + size / 2.0, cy), size, time, ink, 0.95);
        } else if let Some(i) = self.icon {
            p.icon(i, (x + size / 2.0, cy), size, ink, 0.95);
        }
        if glyph {
            x += size + gap;
        }
        p.write(&self.label, text, rect(x, r.y, words + 1.0, r.h), ink, 0.95);
        if badge > 0.0 {
            let b = rect(x + words + 7.0, cy - 9.0, badge, 18.0);
            p.fill(b, 9.0, WHITE, 0.92);
            p.write(&count, small, b, [0.0; 3], 0.9);
        }
    }
}

pub struct Choice {
    pub label: String,
    pub icon: Option<&'static Icon>,
}

/// One of a few. The thumb can be tapped to a place or dragged there.
pub struct Segments {
    pub area: Rect,
    pub choices: Vec<Choice>,
    pub chosen: Option<usize>,
    /// Being applied for so many seconds, so it cannot be changed right now.
    pub busy: Option<f32>,
    at: Spring,
    lift: Spring,
    /// Where the thumb was held, from its middle and in segments.
    held: Option<f32>,
    light: Feel,
    over: Option<usize>,
    /// Looks different, though nothing moves.
    stale: bool,
}

impl Segments {
    pub fn new(choices: Vec<Choice>, chosen: Option<usize>) -> Self {
        Self {
            area: Rect::default(), choices, chosen, busy: None,
            at: Spring::new(chosen.unwrap_or(0) as f32, 0.001),
            lift: Spring::new(0.0, 0.002).with(PERIOD, 0.7),
            held: None, light: Feel::default(), over: None, stale: false,
        }
    }

    pub fn choose(&mut self, to: Option<usize>) {
        if self.chosen.is_none() {
            self.at.jump(to.unwrap_or(0) as f32);
        }
        self.chosen = to;
        if let (Some(to), None) = (to, self.held) {
            self.at.goal = to as f32;
        }
    }

    fn cell(&self) -> f32 {
        self.area.w / self.choices.len().max(1) as f32
    }
    fn along(&self, x: f32) -> f32 {
        (x - self.area.x) / self.cell() - 0.5
    }
    fn last(&self) -> f32 {
        self.choices.len().saturating_sub(1) as f32
    }

    /// Which one was chosen, if that is another one.
    pub fn pointer(&mut self, e: Pointer) -> Option<usize> {
        self.light.pointer(self.area, e);
        match e {
            Pointer::Down(at) if self.area.holds(at) && self.busy.is_none() => {
                let along = self.along(at.0);
                let on_thumb = self.chosen.is_some() && (along - self.at.now).abs() <= 0.5;
                self.held = Some(if on_thumb { along - self.at.now } else { 0.0 });
                if !on_thumb {
                    self.at.goal = along.round().clamp(0.0, self.last());
                }
                self.lift.goal = 1.0;
            }
            Pointer::Move(at) => {
                let along = self.along(at.0);
                self.hover(self.area.holds(at).then(|| along.round().clamp(0.0, self.last()) as usize));
                if let Some(held) = self.held {
                    let to = along - held;
                    let kept = to.clamp(0.0, self.last());
                    self.at.goal = kept + rubber(to - kept, 0.12);
                    // Close to the finger, but still soft.
                    self.at.period = PERIOD * 0.45;
                }
            }
            Pointer::Up(_) if self.held.is_some() => {
                let to = self.at.goal.round().clamp(0.0, self.last());
                self.let_go(to);
                let to = to as usize;
                if self.chosen != Some(to) {
                    self.chosen = Some(to);
                    return Some(to);
                }
            }
            Pointer::Leave => {
                self.hover(None);
                if self.held.is_some() {
                    self.let_go(self.chosen.unwrap_or(0) as f32);
                }
            }
            _ => {}
        }
        None
    }

    fn hover(&mut self, over: Option<usize>) {
        self.stale |= self.over != over;
        self.over = over;
    }

    fn let_go(&mut self, to: f32) {
        self.held = None;
        self.at.goal = to;
        self.at.period = PERIOD;
        self.lift.goal = 0.0;
    }

    /// For arrow keys.
    pub fn next(&mut self, by: i32) -> Option<usize> {
        let to = (self.chosen? as i32 + by).clamp(0, self.last() as i32) as usize;
        (self.busy.is_none() && Some(to) != self.chosen).then(|| {
            self.lift.speed += 14.0;
            self.choose(Some(to));
            to
        })
    }

    pub fn over(&self) -> Option<usize> {
        self.over
    }
    pub fn moving(&self) -> bool {
        self.stale || self.at.moving() || self.lift.moving() || self.light.moving()
    }
    pub fn step(&mut self, t: f32) -> bool {
        self.stale = false;
        [self.at.step(t), self.lift.step(t), self.light.step(t)].contains(&true)
    }

    pub fn thumb(&self) -> Rect {
        let cell = self.cell();
        let r = rect(self.area.x + self.at.now * cell, self.area.y, cell, self.area.h).grow(-2.5);
        // Fast things get longer and thinner.
        let fast = (self.at.speed.abs() * cell / 2600.0).min(0.16);
        let lift = self.lift.now;
        r.stretch(r.w * fast * 0.5 + lift * 5.0, lift * 6.0 - r.h * fast * 0.35)
    }

    pub fn draw(&self, p: &mut Painter, theme: &Theme) {
        let round = self.area.h / 2.0;
        p.fill(self.area, round, WHITE, 0.075);
        let (lift, thumb) = (self.lift.now.clamp(0.0, 1.0), self.thumb());
        if self.chosen.is_some() || self.held.is_some() {
            let m = Material { cover: 0.17, rim: 0.30, bend: 0.0, opacity: 1.0 - lift, ..theme.button() };
            p.lens(thumb, thumb.h / 2.0, &m, 0.0);
        }
        let cell = self.cell();
        for (i, c) in self.choices.iter().enumerate() {
            let near = if self.chosen.is_none() && self.held.is_none() { 0.0 } else { (1.0 - (i as f32 - self.at.now).abs()).clamp(0.0, 1.0) };
            let hover = if self.over == Some(i) && self.busy.is_none() { 0.14 } else { 0.0 };
            let alpha = mix(0.60 + hover, 1.0, near);
            // In steps, or a moving thumb would need new outlines all the time.
            let text = style(13.0, 520.0 + (near * 8.0).round() * 12.5, Align::Left);
            let words = p.text.width(&c.label, text);
            let busy = self.busy.filter(|_| self.chosen == Some(i));
            let icon = if c.icon.is_some() || busy.is_some() { 16.0 } else { 0.0 };
            let gap = if icon > 0.0 { 6.0 } else { 0.0 };
            let x = self.area.x + (i as f32 + 0.5) * cell - (icon + gap + words) / 2.0;
            if let Some(time) = busy {
                p.spinner((x + icon / 2.0, self.area.center().1), icon, time, alpha);
            } else if let Some(glyph) = c.icon {
                p.icon(glyph, (x + icon / 2.0, self.area.center().1), icon, WHITE, alpha);
            }
            p.write(&c.label, text, rect(x + icon + gap, self.area.y, words + 1.0, self.area.h), WHITE, alpha);
        }
        if lift > 0.0 {
            let m = Material { glow: self.light.glow(thumb, 0.16), ..theme.lens(self.lift.now) };
            p.lens(thumb, thumb.h / 2.0, &m, 0.0);
        }
    }

    /// Everything it may draw on.
    pub fn reach(&self) -> Rect {
        self.area.grow(24.0)
    }
}

/// On or off.
pub struct Switch {
    pub area: Rect,
    pub on: bool,
    part: Spring,
    lift: Spring,
    held: Option<(f32, bool)>,
}

pub const SWITCH: (f32, f32) = (46.0, 24.0);
const KNOB: (f32, f32) = (27.0, 20.0);

impl Switch {
    pub fn new(on: bool) -> Self {
        Self {
            area: rect(0.0, 0.0, SWITCH.0, SWITCH.1), on, part: Spring::new(on as u8 as f32, 0.002),
            lift: Spring::new(0.0, 0.002).with(PERIOD, 0.7), held: None,
        }
    }
    pub fn set(&mut self, on: bool) {
        self.on = on;
        if self.held.is_none() {
            self.part.goal = on as u8 as f32;
        }
    }
    /// The new value, if it is another one.
    pub fn pointer(&mut self, e: Pointer) -> Option<bool> {
        let way = SWITCH.0 - KNOB.0 - 4.0;
        match e {
            Pointer::Down(at) if self.area.grow(4.0).holds(at) => {
                self.held = Some((at.0, false));
                self.lift.goal = 1.0;
            }
            Pointer::Move(at) => {
                if let Some((from, moved)) = &mut self.held {
                    *moved |= (at.0 - *from).abs() > 3.0;
                    if *moved {
                        self.part.goal = (self.on as u8 as f32 + (at.0 - *from) / way).clamp(0.0, 1.0);
                    }
                }
            }
            Pointer::Up(_) => {
                if let Some((_, moved)) = self.held.take() {
                    self.lift.goal = 0.0;
                    let on = if moved { self.part.goal > 0.5 } else { !self.on };
                    self.part.goal = on as u8 as f32;
                    return (std::mem::replace(&mut self.on, on) != on).then_some(on);
                }
            }
            Pointer::Leave => {
                self.held = None;
                self.lift.goal = 0.0;
                self.part.goal = self.on as u8 as f32;
            }
            _ => {}
        }
        None
    }
    pub fn moving(&self) -> bool {
        self.part.moving() || self.lift.moving()
    }
    pub fn step(&mut self, t: f32) -> bool {
        [self.part.step(t), self.lift.step(t)].contains(&true)
    }
    pub fn draw(&self, p: &mut Painter, theme: &Theme) {
        let on = self.part.now.clamp(0.0, 1.0);
        let c: Colour = std::array::from_fn(|i| mix(1.0, GREEN[i], on));
        p.fill(self.area, SWITCH.1 / 2.0, c, mix(0.20, 1.0, on));
        let way = SWITCH.0 - KNOB.0 - 4.0;
        let fast = (self.part.speed.abs() * way / 1200.0).min(0.16);
        let lift = self.lift.now;
        let knob = rect(self.area.x + 2.0 + way * self.part.now, self.area.y + 2.0, KNOB.0, KNOB.1);
        let knob = knob.stretch(lift * 5.0 + knob.w * fast * 0.5, lift * 5.0 - knob.h * fast * 0.3);
        p.fill(knob, knob.h / 2.0, WHITE, 1.0 - lift.clamp(0.0, 1.0));
        if lift > 0.0 {
            p.lens(knob, knob.h / 2.0, &Material { bezel: 9.0, ..theme.lens(lift) }, 0.0);
        }
    }
}

/// A value from 0 to 1.
pub struct Slider {
    pub area: Rect,
    pub value: f32,
    /// Its track shows every colour, from red to red.
    pub rainbow: bool,
    at: Spring,
    lift: Spring,
    held: Option<f32>,
}

const TRACK: f32 = 6.0;

impl Slider {
    pub fn new(value: f32) -> Self {
        Self {
            area: Rect::default(), value, rainbow: false, at: Spring::new(value, 0.0005),
            lift: Spring::new(0.0, 0.002).with(PERIOD, 0.7), held: None,
        }
    }
    pub fn set(&mut self, value: f32) {
        self.value = value;
        self.at.goal = value;
    }
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    pub fn moving(&self) -> bool {
        self.at.moving() || self.lift.moving()
    }
    fn way(&self) -> f32 {
        (self.area.w - KNOB.0).max(1.0)
    }
    /// The value while it is dragged, and whether that was the end of it.
    pub fn pointer(&mut self, e: Pointer) -> Option<(f32, bool)> {
        match e {
            Pointer::Down(at) if self.area.grow(4.0).holds(at) => {
                let along = (at.0 - self.area.x - KNOB.0 / 2.0) / self.way();
                let on_knob = (along - self.at.now).abs() * self.way() <= KNOB.0 / 2.0 + 3.0;
                self.held = Some(if on_knob { along - self.at.now } else { 0.0 });
                self.lift.goal = 1.0;
                self.at.period = PERIOD * 0.35;
                self.drag(at)
            }
            Pointer::Move(at) => self.drag(at),
            Pointer::Up(_) | Pointer::Leave => {
                self.held.take()?;
                self.lift.goal = 0.0;
                self.at.period = PERIOD;
                Some((self.value, true))
            }
            _ => None,
        }
    }
    fn drag(&mut self, at: Point) -> Option<(f32, bool)> {
        let along = (at.0 - self.area.x - KNOB.0 / 2.0) / self.way() - self.held?;
        self.set(along.clamp(0.0, 1.0));
        Some((self.value, false))
    }
    pub fn step(&mut self, t: f32) -> bool {
        [self.at.step(t), self.lift.step(t)].contains(&true)
    }
    pub fn draw(&self, p: &mut Painter, theme: &Theme) {
        let lift = self.lift.now;
        let thick = TRACK * (1.0 + 0.5 * lift);
        let middle = self.area.center().1;
        let track = rect(self.area.x, middle - thick / 2.0, self.area.w, thick);
        let x = self.area.x + self.way() * self.at.now;
        if self.rainbow {
            p.rainbow(track, KNOB.0 / 2.0);
        } else {
            p.fill(track, thick / 2.0, WHITE, 0.22);
            p.fill(Rect { w: x + KNOB.0 / 2.0 - self.area.x, ..track }, thick / 2.0, WHITE, 0.92);
        }
        let fast = (self.at.speed.abs() * self.way() / 2600.0).min(0.2);
        let knob = rect(x, middle - KNOB.1 / 2.0, KNOB.0, KNOB.1);
        let knob = knob.stretch(lift * 5.0 + knob.w * fast * 0.5, lift * 5.0 - knob.h * fast * 0.3);
        let solid = Material {
            tint: WHITE, cover: 1.0, opacity: 1.0 - lift.clamp(0.0, 1.0),
            shadow: Some(crate::Shadow { down: 1.0, soft: 2.5, strength: 0.3 }), ..Default::default()
        };
        p.pane(knob, knob.h / 2.0, &solid, None);
        if lift > 0.0 {
            p.lens(knob, knob.h / 2.0, &Material { bezel: 9.0, ..theme.lens(lift) }, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> Segments {
        let choice = |l: &str| Choice { label: l.into(), icon: None };
        let mut s = Segments::new(vec![choice("a"), choice("b"), choice("c")], Some(0));
        s.area = rect(0.0, 0.0, 300.0, 34.0);
        s
    }
    fn rest(mut step: impl FnMut(f32) -> bool) {
        assert!((0..2000).any(|_| !step(0.008)), "it never comes to rest");
    }

    #[test]
    fn segments_can_be_tapped_and_dragged() {
        let mut s = three();
        assert_eq!(s.pointer(Pointer::Down((250.0, 10.0))), None);
        assert_eq!(s.pointer(Pointer::Up((250.0, 10.0))), Some(2));
        rest(|t| s.step(t));
        assert_eq!(s.thumb(), rect(200.0, 0.0, 100.0, 34.0).grow(-2.5));
        // Taken off centre, it does not jump under the finger.
        s.pointer(Pointer::Down((290.0, 10.0)));
        s.pointer(Pointer::Move((189.0, 40.0)));
        s.step(0.15);
        assert!(s.thumb().h > 34.0, "lifted: {:?}", s.thumb());
        assert_eq!(s.pointer(Pointer::Up((189.0, 40.0))), Some(1));
        // Pulled far out it stays close.
        s.pointer(Pointer::Down((150.0, 10.0)));
        s.pointer(Pointer::Move((-900.0, 10.0)));
        rest(|t| s.step(t));
        assert!(s.thumb().x > -20.0);
        assert_eq!(s.pointer(Pointer::Leave), None);
        assert_eq!(s.chosen, Some(1));
    }

    #[test]
    fn a_busy_row_does_not_move() {
        let mut s = three();
        s.busy = Some(0.0);
        s.pointer(Pointer::Down((250.0, 10.0)));
        assert_eq!(s.pointer(Pointer::Up((250.0, 10.0))), None);
        assert_eq!(s.next(1), None);
    }

    #[test]
    fn switches_flip_and_buttons_change_their_mind() {
        let mut s = Switch::new(false);
        s.pointer(Pointer::Down((5.0, 5.0)));
        assert_eq!(s.pointer(Pointer::Up((5.0, 5.0))), Some(true));
        s.pointer(Pointer::Down((40.0, 5.0)));
        s.pointer(Pointer::Move((36.0, 5.0)));
        assert_eq!(s.pointer(Pointer::Up((36.0, 5.0))), None, "not far enough");
        let mut b = Button::new(None, "x");
        b.area = rect(0.0, 0.0, 60.0, 30.0);
        b.pointer(Pointer::Down((10.0, 10.0)));
        assert!(!b.pointer(Pointer::Up((200.0, 10.0))));
        b.pointer(Pointer::Down((10.0, 10.0)));
        assert!(b.pointer(Pointer::Up((12.0, 10.0))));
        rest(|t| b.step(t));
        assert_eq!(b.feel.shape(b.area), b.area);
    }

    #[test]
    fn sliders_follow_and_report_the_end() {
        let mut s = Slider::new(0.0);
        s.area = rect(0.0, 0.0, 127.0, 24.0);
        assert_eq!(s.pointer(Pointer::Move((60.0, 5.0))), None);
        assert_eq!(s.pointer(Pointer::Down((63.5, 5.0))), Some((0.5, false)));
        assert_eq!(s.pointer(Pointer::Move((900.0, 5.0))), Some((1.0, false)));
        assert_eq!(s.pointer(Pointer::Up((900.0, 5.0))), Some((1.0, true)));
    }
}
