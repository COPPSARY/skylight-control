//! Small parts that several views use.
use crate::control::{Question, Task};
use armourless_glass::controls::{Button, Pointer};
use armourless_glass::layer::Layer;
use armourless_glass::motion::{Spring, SWAP};
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align, Style, Text};
use armourless_glass::theme::{CORNER, ORANGE};
use armourless_glass::{Colour, Material, Painter, Rect, Shadow, Theme};

/// Text that turns into other text.
#[derive(Default)]
pub struct Line {
    now: Option<(Words, Layer)>,
    before: Option<(Words, Layer)>,
}

#[derive(Clone, PartialEq, Default)]
pub struct Words {
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Tone {
    #[default]
    Quiet,
    Plain,
    Trouble,
    /// With something turning in front of it.
    Working,
}

const LINE: Style = style(12.0, 480.0, Align::Center);

impl Line {
    /// False if it says that already.
    pub fn say(&mut self, words: Words) -> bool {
        if self.now.as_ref().map(|n| &n.0) == Some(&words) || (self.now.is_none() && words.text.is_empty()) {
            return false;
        }
        if let Some((old, mut layer)) = self.now.take() {
            layer.show(false, Some(SWAP));
            self.before = Some((old, layer));
        }
        if !words.text.is_empty() {
            let mut layer = Layer::new(false);
            layer.show(true, Some(SWAP));
            self.now = Some((words, layer));
        }
        true
    }

    /// Whether it looked different before this step, and whether it still moves.
    pub fn step(&mut self, t: f32) -> (bool, bool) {
        let mut moved = (false, false);
        for (words, layer) in [&mut self.now, &mut self.before].into_iter().flatten() {
            let turning = words.tone == Tone::Working && layer.shown();
            let was = layer.moving();
            let is = layer.step(t);
            moved = (moved.0 | was | turning, moved.1 | is | turning);
        }
        if self.before.as_ref().is_some_and(|b| b.1.gone()) {
            self.before = None;
        }
        moved
    }

    pub fn draw(&self, p: &mut Painter, area: Rect, time: f32) {
        for (words, layer) in [&self.before, &self.now].into_iter().flatten() {
            p.layer(area, layer, |p| {
                let (ink, alpha): (Colour, f32) = match words.tone {
                    Tone::Quiet => (WHITE, 0.5),
                    Tone::Plain | Tone::Working => (WHITE, 0.85),
                    Tone::Trouble => (ORANGE, 1.0),
                };
                let turning = words.tone == Tone::Working;
                let room = area.w - if turning { 22.0 } else { 0.0 };
                let lines = p.text.lines(&words.text, LINE, room).len();
                if lines == 1 {
                    let wide = p.text.width(&words.text, LINE).min(room);
                    let left = area.x + (area.w - wide - if turning { 20.0 } else { 0.0 }) / 2.0;
                    if turning {
                        p.spinner((left + 7.0, area.center().1), 14.0, time, 0.9);
                    }
                    let left = left + if turning { 20.0 } else { 0.0 };
                    p.write(&words.text, Style { align: Align::Left, ..LINE }, rect(left, area.y, wide + 1.0, area.h), ink, alpha);
                } else {
                    let tall = p.text.height(&words.text, LINE, area.w);
                    let top = area.y + ((area.h - tall) / 2.0).max(0.0);
                    p.paragraph(&words.text, LINE, Rect { y: top, ..area }, ink, alpha);
                }
            });
        }
    }
}

/// A question that grows out of whatever it is about, and goes back into it.
pub struct Sheet {
    pub q: Question,
    pub yes: Button,
    pub no: Button,
    from: Rect,
    area: Rect,
    at: Spring,
    words: Layer,
}

const PAD: f32 = 20.0;
const TITLE: Style = style(16.0, 680.0, Align::Left);
const BODY: Style = style(13.0, 450.0, Align::Left);

impl Sheet {
    /// `room` is where it may lie.
    pub fn new(text: &Text, q: Question, from: Rect, room: Rect) -> Self {
        let wide = room.w - 2.0 * PAD;
        let title = text.height(&q.title, TITLE, wide);
        let body = text.height(&q.body, BODY, wide);
        let tall = PAD + title + 8.0 + body + 18.0 + 40.0 + PAD;
        let top = (from.center().1 - tall / 2.0).min(room.y + room.h - tall).max(room.y);
        let area = rect(room.x, top, room.w, tall);
        let (mut yes, mut no) = (Button::new(None, &q.action), Button::new(None, &q.cancel));
        yes.on = true;
        let half = (wide - 8.0) / 2.0;
        let y = top + tall - PAD - 40.0;
        no.area = rect(room.x + PAD, y, half, 40.0);
        yes.area = rect(room.x + PAD + half + 8.0, y, half, 40.0);
        let mut at = Spring::new(0.0, 0.0005);
        at.goal = 1.0;
        let mut words = Layer::new(false);
        words.show(true, None);
        Self { q, yes, no, from, area, at, words }
    }

    pub fn close(&mut self) {
        self.at.goal = 0.0;
        self.words.show(false, None);
    }
    pub fn open(&self) -> bool {
        self.at.goal > 0.5
    }
    pub fn task(&self) -> &Task {
        &self.q.task
    }
    /// Close enough to nothing that nobody sees it go.
    pub fn gone(&self) -> bool {
        !self.open() && self.at.now < 0.02
    }

    pub fn pointer(&mut self, e: Pointer) -> Option<bool> {
        if !self.open() {
            return None;
        }
        let (yes, no) = (self.yes.pointer(e), self.no.pointer(e));
        (yes || no).then_some(yes)
    }

    /// Whether it looked different before this step, and whether it still moves.
    pub fn step(&mut self, t: f32) -> (bool, bool) {
        let was = self.at.moving() || self.words.moving() || self.yes.feel.moving() || self.no.feel.moving();
        let is = [self.at.step(t), self.words.step(t), self.yes.step(t), self.no.step(t)].contains(&true);
        (was, is)
    }

    /// `over` is the pane it lies on.
    pub fn draw(&self, p: &mut Painter, theme: &Theme, over: Rect) {
        let at = self.at.now;
        let mix = |a: f32, b: f32| a + (b - a) * at;
        p.fill(over, CORNER, [0.0; 3], 0.42 * at.clamp(0.0, 1.0));
        let (a, b) = (self.from, self.area);
        let r = rect(mix(a.x, b.x), mix(a.y, b.y), mix(a.w, b.w).max(1.0), mix(a.h, b.h).max(1.0));
        let m = Material {
            tint: [0.085, 0.085, 0.10], cover: 0.62 + 0.38 * theme.black * theme.black, bezel: 15.0, bend: 16.0,
            opacity: (at * 4.0).clamp(0.0, 1.0), clear: 0.3,
            shadow: Some(Shadow { down: 8.0, soft: 14.0, strength: 0.4 * at.clamp(0.0, 1.0) }),
            ..theme.pane(0.0)
        };
        let round = mix(a.h / 2.0, 28.0).max(1.0);
        p.lens(r, round, &m, 10.0);
        p.layer_in(self.area, r, round, &self.words, |p| {
            let wide = self.area.w - 2.0 * PAD;
            let x = self.area.x + PAD;
            let title = p.text.height(&self.q.title, TITLE, wide);
            p.paragraph(&self.q.title, TITLE, rect(x, self.area.y + PAD, wide, title), WHITE, 1.0);
            p.paragraph(&self.q.body, BODY, rect(x, self.area.y + PAD + title + 8.0, wide, 0.0), WHITE, 0.74);
            self.no.draw(p, theme);
            self.yes.draw(p, theme);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{plan, Plan};
    use crate::view::panel::Act;
    use armourless_core::state::{Gpu, State};

    #[test]
    fn a_question_opens_answers_and_goes() {
        let text = Text::new();
        for to in [Gpu::Eco, Gpu::Ultimate] {
            let s = State { gpu: Some(Gpu::Standard), ..Default::default() };
            let Plan::Ask(q) = plan(&Act::Graphics(to), &s) else { panic!() };
            let room = rect(12.0, 12.0, 340.0, 540.0);
            let mut s = Sheet::new(&text, q, rect(16.0, 200.0, 110.0, 30.0), room);
            assert!(s.area.y >= room.y && s.area.y + s.area.h <= room.y + room.h);
            assert!(text.width(&s.yes.label, style(13.0, 580.0, Align::Left)) < s.yes.area.w - 20.0);
            while s.step(0.02).1 {}
            let at = s.yes.area.center();
            assert_eq!(s.pointer(Pointer::Down(at)), None);
            assert_eq!(s.pointer(Pointer::Up(at)), Some(true));
            s.close();
            assert_eq!(s.pointer(Pointer::Down(at)), None, "it is leaving");
            while s.step(0.02).1 {}
            assert!(s.gone());
        }
    }

    #[test]
    fn a_line_changes_softly() {
        let mut l = Line::default();
        let say = |t: &str| Words { text: t.into(), tone: Tone::Quiet };
        assert!(!l.say(say("")));
        assert!(l.say(say("one")) && !l.say(say("one")) && l.say(say("two")));
        assert_eq!(l.step(0.01), (true, true));
        while l.step(0.02).1 {}
        assert!(l.before.is_none());
        assert_eq!(l.step(0.02), (false, false));
        l.say(Words { text: "busy".into(), tone: Tone::Working });
        assert!((0..500).all(|_| l.step(0.02).1), "it keeps turning");
    }
}
