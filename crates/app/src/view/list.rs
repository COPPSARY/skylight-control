//! Rows on cards, with whatever controls they need. Scrolls when there are many.
use super::bands::{self, Bands};
use super::board::{Board, Face};
use super::chart::{self, Chart};
use super::panel::Key;
use crate::control::Plan;
use control_glass::controls::{Button, Choice, Feel, Pointer, Segments, Slider, Switch, SWITCH};
use control_glass::motion::{Ease, Spring};
use control_glass::paint::{rect, WHITE};
use control_glass::text::{style, Align, Style, Text};
use control_glass::icons::Icon;
use control_glass::theme::ORANGE;
use control_glass::{Colour, Painter, Rect, Theme};
use std::hash::{Hash, Hasher};

/// Something was done to a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answer {
    On(bool),
    /// One of several choices or buttons.
    Pick(usize),
    /// And whether it was let go there.
    Slide(f32, bool),
    Point(usize, f32, bool),
}

type Does = Box<dyn Fn(Answer) -> Plan>;

pub enum Part {
    /// Starts a new card.
    Head,
    /// Below a card.
    Text,
    Fact(String),
    Keys(String, bool),
    Switch(Switch),
    Pick(Segments),
    Buttons(Vec<Button>),
    /// With its value in words.
    Slide(Slider, String),
    Dots(Vec<([u8; 3], Feel, Rect)>, Option<usize>),
    Chart(Box<Chart>),
    Go(Go),
    /// One of many, in as many lines as it takes.
    Chips(Vec<Button>),
    Board(Box<Board>),
    Bands(Box<Bands>),
    /// More about the row above, on the same card.
    Body,
}

/// A whole row to tap. It leads somewhere, or shows more right here.
pub struct Go {
    icon: Option<&'static Icon>,
    value: String,
    open: Option<bool>,
    /// Of the arrow, 1 is down.
    turn: Ease,
    feel: Feel,
    area: Rect,
}

pub struct Item {
    pub label: String,
    note: String,
    /// The note is about something that went wrong.
    trouble: bool,
    part: Part,
    does: Option<Does>,
    top: f32,
    tall: f32,
    card: bool,
    /// Where it is now, on its way to `top`.
    at: Spring,
    /// How far it slides out from under the rows above, when it is new.
    rise: f32,
    /// Its place in the list before this one.
    was: Option<usize>,
}

const LABEL: Style = style(13.0, 520.0, Align::Left);
const NOTE: Style = style(12.0, 460.0, Align::Left);
const FACT: Style = style(13.0, 480.0, Align::Right);
const HEAD: Style = style(12.5, 620.0, Align::Left);
/// Between the edge of a card and what is on it.
const IN: f32 = 14.0;
const ROUND: f32 = 20.0;
const SMALL: f32 = 28.0;
const DOT: f32 = 24.0;

fn item(label: &str, note: &str, part: Part, does: Option<Does>) -> Item {
    let at = Spring::new(0.0, 0.2).with(0.07, 1.0);
    let (label, note) = (label.into(), note.into());
    Item { label, note, trouble: false, part, does, top: 0.0, tall: 0.0, card: false, at, rise: 0.0, was: None }
}

pub fn head(label: &str) -> Item {
    item(label, "", Part::Head, None)
}
pub fn text(note: &str) -> Item {
    item("", note, Part::Text, None)
}
pub fn fact(label: &str, value: impl Into<String>) -> Item {
    item(label, "", Part::Fact(value.into()), None)
}
pub fn keys(label: &str, keys: &str, ok: bool) -> Item {
    item(label, if ok { "" } else { "Another app already uses this shortcut." }, Part::Keys(keys.replace('+', " "), ok), None)
}
pub fn switch(label: &str, note: &str, on: bool, does: impl Fn(bool) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::On(on) = a { does(on) } else { Plan::Nothing };
    item(label, note, Part::Switch(Switch::new(on)), Some(Box::new(does)))
}
pub fn pick(label: &str, note: &str, all: &[&str], chosen: Option<usize>, does: impl Fn(usize) -> Plan + 'static) -> Item {
    let choices = all.iter().map(|l| Choice { label: (*l).into(), icon: None }).collect();
    let does = move |a| if let Answer::Pick(i) = a { does(i) } else { Plan::Nothing };
    item(label, note, Part::Pick(Segments::new(choices, chosen)), Some(Box::new(does)))
}
pub fn buttons(label: &str, note: &str, all: Vec<Button>, does: impl Fn(usize) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::Pick(i) = a { does(i) } else { Plan::Nothing };
    item(label, note, Part::Buttons(all), Some(Box::new(does)))
}
pub fn slide(label: &str, value: f32, words: &str, does: impl Fn(f32, bool) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::Slide(v, end) = a { does(v, end) } else { Plan::Nothing };
    item(label, "", Part::Slide(Slider::new(value), words.into()), Some(Box::new(does)))
}
pub fn hue(label: &str, value: f32, words: &str, does: impl Fn(f32, bool) -> Plan + 'static) -> Item {
    let mut item = slide(label, value, words, does);
    if let Part::Slide(s, _) = &mut item.part {
        s.rainbow = true;
    }
    item
}
pub fn dots(label: &str, all: &[[u8; 3]], chosen: Option<usize>, does: impl Fn(usize) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::Pick(i) = a { does(i) } else { Plan::Nothing };
    let all = all.iter().map(|c| (*c, Feel::default(), Rect::default())).collect();
    item(label, "", Part::Dots(all, chosen), Some(Box::new(does)))
}
pub fn chart(chart: Chart, does: impl Fn(usize, f32, bool) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::Point(i, v, end) = a { does(i, v, end) } else { Plan::Nothing };
    item("", "", Part::Chart(Box::new(chart)), Some(Box::new(does)))
}
/// `open` is None for a row that leads to another page.
pub fn go(label: &str, note: &str, value: &str, open: Option<bool>, does: impl Fn() -> Plan + 'static) -> Item {
    let turn = Ease::new((open == Some(true)) as u8 as f32);
    let go = Go { icon: None, value: value.into(), open, turn, feel: Feel::default(), area: Rect::default() };
    item(label, note, Part::Go(go), Some(Box::new(move |_| does())))
}
pub fn chips(all: &[&str], chosen: Option<usize>, does: impl Fn(usize) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::Pick(i) = a { does(i) } else { Plan::Nothing };
    let all = all.iter().enumerate().map(|(i, l)| {
        let mut b = button(l);
        b.on = chosen == Some(i);
        b
    });
    item("", "", Part::Chips(all.collect()), Some(Box::new(does)))
}
pub fn board(faces: Vec<Face>, keys: Vec<Rect>, does: impl Fn(usize) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::Pick(i) = a { does(i) } else { Plan::Nothing };
    item("", "", Part::Board(Box::new(Board::new(faces, keys))), Some(Box::new(does)))
}
/// Tenths of a decibel for each band.
pub fn bands(values: [i16; 8], does: impl Fn(usize, i16) -> Plan + 'static) -> Item {
    let does = move |a| if let Answer::Point(i, v, _) = a { does(i, v as i16) } else { Plan::Nothing };
    item("", "", Part::Bands(Box::new(Bands::new(values))), Some(Box::new(does)))
}
pub fn body(note: &str) -> Item {
    item("", note, Part::Body, None)
}
pub fn button(label: &str) -> Button {
    Button::new(None, label)
}

impl Item {
    pub fn note(mut self, note: &str) -> Self {
        self.note = note.into();
        self
    }
    pub fn trouble(mut self) -> Self {
        self.trouble = true;
        self
    }
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        if let Part::Go(g) = &mut self.part {
            g.icon = Some(icon);
        }
        self
    }
    /// How much of it can be seen while it slides in.
    fn seen(&self) -> f32 {
        if self.rise > 0.0 { (1.0 - (self.at.goal - self.at.now).abs() / self.rise).clamp(0.0, 1.0).powi(2) } else { 1.0 }
    }
    /// Shows that it is being applied.
    pub fn wait(mut self, on: bool) -> Self {
        let busy = on.then_some(0.0);
        match &mut self.part {
            Part::Pick(s) => s.busy = busy,
            Part::Buttons(all) => all.last_mut().into_iter().for_each(|b| b.busy = busy),
            _ => {}
        }
        self
    }

    #[cfg(test)]
    pub fn does(&self, a: Answer) -> Option<Plan> {
        self.does.as_ref().map(|d| d(a))
    }

    /// Everything that is drawn and does not move by itself.
    fn face(&self) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        (&self.label, &self.note, self.trouble, std::mem::discriminant(&self.part)).hash(&mut h);
        match &self.part {
            Part::Fact(v) | Part::Slide(_, v) => v.hash(&mut h),
            Part::Keys(v, ok) => (v, ok).hash(&mut h),
            Part::Buttons(all) | Part::Chips(all) => all.iter().for_each(|b| (&b.label, b.on, b.off, b.busy.is_some()).hash(&mut h)),
            Part::Pick(s) => (s.chosen.is_some(), s.busy.is_some()).hash(&mut h),
            Part::Dots(all, chosen) => (all.len(), chosen).hash(&mut h),
            Part::Go(g) => g.value.hash(&mut h),
            _ => {}
        }
        h.finish()
    }

    /// What tells it from the other rows.
    fn name(&self) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        (&self.label, std::mem::discriminant(&self.part)).hash(&mut h);
        if self.label.is_empty() {
            self.note.hash(&mut h);
            match &self.part {
                Part::Buttons(all) | Part::Chips(all) => all.iter().for_each(|b| b.label.hash(&mut h)),
                Part::Pick(s) => s.choices.iter().for_each(|c| c.label.hash(&mut h)),
                _ => {}
            }
        }
        h.finish()
    }

    /// Keeps moving the way the old one did.
    fn after(&mut self, old: Self) {
        (self.at, self.rise) = (old.at, old.rise);
        match (&mut self.part, old.part) {
            (Part::Switch(new), Part::Switch(mut old)) => {
                old.set(new.on);
                *new = old;
            }
            (Part::Pick(new), Part::Pick(mut old)) if new.choices.iter().map(|c| &c.label).eq(old.choices.iter().map(|c| &c.label)) => {
                old.busy = new.busy.map(|n| old.busy.unwrap_or(n));
                old.choose(new.chosen);
                *new = old;
            }
            (Part::Board(new), Part::Board(old)) => new.after(*old),
            (Part::Bands(new), Part::Bands(old)) => new.after(*old),
            (Part::Buttons(new), Part::Buttons(old)) | (Part::Chips(new), Part::Chips(old)) => {
                for (new, old) in new.iter_mut().zip(old) {
                    new.feel = old.feel;
                    new.busy = new.busy.map(|n| old.busy.unwrap_or(n));
                }
            }
            (Part::Slide(new, _), Part::Slide(mut old, _)) => {
                if !old.held() {
                    old.set(new.value);
                }
                *new = old;
            }
            (Part::Dots(new, _), Part::Dots(old, _)) => new.iter_mut().zip(old).for_each(|(n, o)| n.1 = o.1),
            (Part::Chart(new), Part::Chart(old)) => new.after(*old),
            (Part::Go(new), Part::Go(old)) => {
                (new.turn, new.feel) = (old.turn, old.feel);
                new.turn.go((new.open == Some(true)) as u8 as f32, 0.22);
            }
            _ => {}
        }
    }

    /// Finds out how much room it needs on a card of this width.
    fn measure(&mut self, text: &Text, wide: f32) {
        let wide = wide - 2.0 * IN;
        let below = |room: f32, gap: f32| if self.note.is_empty() { 0.0 } else { gap + text.height(&self.note, NOTE, room) };
        let line = |least: f32, room: f32| (22.0 + 17.0 + below(room, 2.0)).max(least);
        let label = if self.label.is_empty() { 8.0 } else { 35.0 };
        self.tall = match &self.part {
            Part::Head => 36.0,
            Part::Text => below(wide, 0.0) + 8.0,
            Part::Fact(_) | Part::Keys(..) => line(38.0, wide),
            Part::Switch(_) => line(42.0, wide - SWITCH.0 - 14.0),
            Part::Buttons(all) if self.label.is_empty() => 10.0 + 34.0 + 10.0 + if all.is_empty() { -34.0 } else { 0.0 },
            Part::Buttons(all) => line(46.0, wide - row(text, all) - 12.0),
            Part::Pick(_) => label + 32.0 + below(wide, 7.0) + 10.0,
            Part::Slide(..) => label + 24.0 + below(wide, 4.0) + 8.0,
            Part::Dots(..) => label + DOT + 13.0,
            Part::Chart(_) => chart::TALL + 8.0,
            Part::Go(g) => line(46.0, wide - g.around(text)),
            Part::Body => below(wide, 0.0) + 12.0,
            Part::Chips(all) => 20.0 + flow(text, all, wide).last().map_or(0.0, |r| r.y + r.h),
            Part::Board(b) => b.tall(wide) + 24.0,
            Part::Bands(_) => bands::TALL + 8.0,
        };
    }

    /// Puts its controls where they belong. `y` is where the item starts.
    fn place(&mut self, text: &Text, x: f32, y: f32, wide: f32) {
        let right = x + wide - IN;
        let label = if self.label.is_empty() { 8.0 } else { 35.0 };
        // One line and its note are in the middle together.
        match &mut self.part {
            Part::Switch(s) => s.area = rect(right - SWITCH.0, y + (self.tall - SWITCH.1) / 2.0, SWITCH.0, SWITCH.1),
            Part::Pick(s) => s.area = rect(x + IN, y + label, wide - 2.0 * IN, 32.0),
            Part::Slide(s, _) => s.area = rect(x + IN, y + label, wide - 2.0 * IN, 24.0),
            Part::Buttons(all) if self.label.is_empty() => {
                let each = (wide - 2.0 * IN - 8.0 * (all.len() as f32 - 1.0)) / all.len() as f32;
                for (i, b) in all.iter_mut().enumerate() {
                    b.area = rect(x + IN + i as f32 * (each + 8.0), y + 10.0, each, 34.0);
                }
            }
            Part::Buttons(all) => {
                let mut end = right;
                for b in all.iter_mut().rev() {
                    let w = b.wish(text, SMALL);
                    b.area = rect(end - w, y + (self.tall - SMALL) / 2.0, w, SMALL);
                    end -= w + 6.0;
                }
            }
            Part::Dots(all, _) => {
                let each = (wide - 2.0 * IN - DOT) / (all.len().max(2) - 1) as f32;
                for (i, d) in all.iter_mut().enumerate() {
                    d.2 = rect(x + IN + i as f32 * each, y + label, DOT, DOT);
                }
            }
            Part::Chart(c) => c.area = rect(x + 8.0, y + 4.0, wide - 16.0, chart::TALL),
            Part::Chips(all) => {
                for (b, r) in flow(text, all, wide - 2.0 * IN).into_iter().zip(all) {
                    r.area = b.shift(x + IN, y + 10.0);
                }
            }
            Part::Board(b) => b.area = rect(x + IN, y + 12.0, wide - 2.0 * IN, b.tall(wide - 2.0 * IN)),
            Part::Bands(b) => b.area = rect(x + 8.0, y + 4.0, wide - 16.0, bands::TALL),
            Part::Go(g) => g.area = rect(x + 4.0, y + 3.0, wide - 8.0, self.tall - 6.0),
            _ => {}
        }
    }

    fn pointer(&mut self, e: Pointer) -> Option<Answer> {
        match &mut self.part {
            Part::Switch(s) => s.pointer(e).map(Answer::On),
            Part::Pick(s) => s.pointer(e).map(Answer::Pick),
            Part::Board(b) => b.pointer(e).map(Answer::Pick),
            Part::Bands(b) => b.pointer(e).map(|(i, v, end)| Answer::Point(i, v, end)),
            Part::Buttons(all) | Part::Chips(all) => {
                // Every one of them has to hear about it.
                all.iter_mut().enumerate().fold(None, |a, (i, b)| if b.pointer(e) { Some(Answer::Pick(i)) } else { a })
            }
            Part::Slide(s, _) => s.pointer(e).map(|(v, end)| Answer::Slide(v, end)),
            Part::Dots(all, _) => {
                all.iter_mut().enumerate().fold(None, |a, (i, d)| if d.1.pointer(d.2, e) { Some(Answer::Pick(i)) } else { a })
            }
            Part::Chart(c) => c.pointer(e).map(|(i, v, end)| Answer::Point(i, v, end)),
            Part::Go(g) => g.feel.pointer(g.area, e).then_some(Answer::Pick(0)),
            _ => None,
        }
    }

    /// Whether it moved with this step, and whether it still does.
    fn step(&mut self, t: f32, time: f32) -> (bool, bool) {
        let (mut was, mut is) = (false, false);
        let mut see = |w: bool, i: bool| {
            was |= w;
            is |= i;
        };
        match &mut self.part {
            Part::Switch(s) => see(s.moving(), s.step(t)),
            Part::Pick(s) => {
                if let Some(busy) = &mut s.busy {
                    *busy = time;
                    see(true, true);
                }
                see(s.moving(), s.step(t));
            }
            Part::Board(b) => see(b.moving(), b.step()),
            Part::Bands(b) => see(b.moving(), b.step(t)),
            Part::Buttons(all) | Part::Chips(all) => {
                for b in all {
                    if let Some(busy) = &mut b.busy {
                        *busy = time;
                        see(true, true);
                    }
                    see(b.feel.moving(), b.step(t));
                }
            }
            Part::Slide(s, _) => see(s.moving(), s.step(t)),
            Part::Dots(all, _) => all.iter_mut().for_each(|d| see(d.1.moving(), d.1.step(t))),
            Part::Chart(c) => see(c.moving(), c.step(t)),
            Part::Go(g) => see(g.feel.moving() || g.turn.moving(), g.feel.step(t) | g.turn.step(t)),
            _ => {}
        }
        (was, is)
    }

    /// How many places the keyboard can go to here.
    fn stops(&self) -> usize {
        match &self.part {
            Part::Switch(_) | Part::Pick(_) | Part::Slide(..) | Part::Chart(_) => 1,
            Part::Dots(..) | Part::Go(_) | Part::Board(_) | Part::Bands(_) => 1,
            Part::Buttons(all) | Part::Chips(all) => all.len(),
            _ => 0,
        }
    }

    fn draw(&self, p: &mut Painter, theme: &Theme, x: f32, y: f32, wide: f32) {
        let left = x + IN;
        let room = wide - 2.0 * IN;
        let (ink, faint) = if self.trouble { (ORANGE, 1.0) } else { (WHITE, 0.5) };
        // Where the text starts, and how far it may go.
        let (mut start, mut words) = (left, room);
        match &self.part {
            Part::Head => return p.write(&self.label, HEAD, rect(left, y + 12.0, room, 20.0), WHITE, 0.62),
            Part::Text => return p.paragraph(&self.note, NOTE, rect(left, y + 7.0, room, 0.0), ink, faint),
            Part::Fact(value) => {
                let name = p.text.width(&self.label, LABEL) + 14.0;
                // On the line of its name, also when there is more below.
                let tall = if self.note.is_empty() { self.tall } else { 39.0 };
                p.write(value, FACT, rect(left + name, y, room - name, tall), WHITE, 0.6);
            }
            Part::Keys(keys, ok) => {
                let s = style(11.5, 560.0, Align::Center);
                let w = p.text.width(keys, s) + 16.0;
                let r = rect(left + room - w, y + (self.tall - 22.0) / 2.0, w, 22.0);
                p.fill(r, 8.0, WHITE, 0.1);
                p.write(keys, s, r, WHITE, if *ok { 0.85 } else { 0.35 });
                words = room - w - 12.0;
            }
            Part::Switch(s) => {
                s.draw(p, theme);
                words = room - SWITCH.0 - 14.0;
            }
            Part::Buttons(all) => {
                all.iter().for_each(|b| b.draw(p, theme));
                words = room - row(p.text, all) - 12.0;
            }
            Part::Pick(s) => s.draw(p, theme),
            Part::Slide(s, value) => {
                p.write(value, FACT, rect(left, y + 10.0, room, 17.0), WHITE, 0.6);
                s.draw(p, theme);
            }
            Part::Dots(all, chosen) => {
                for (i, (c, feel, r)) in all.iter().enumerate() {
                    let colour: Colour = c.map(|v| v as f32 / 255.0);
                    let r = feel.shape(*r);
                    if *chosen == Some(i) {
                        p.fill(r.grow(3.6), r.h, WHITE, 0.95);
                        p.fill(r.grow(1.8), r.h, [0.08, 0.08, 0.09], 1.0);
                    }
                    p.fill(r, r.h / 2.0, colour, 1.0);
                }
            }
            Part::Chart(c) => c.draw(p, theme),
            Part::Chips(all) => return all.iter().for_each(|b| b.draw(p, theme)),
            Part::Board(b) => return b.draw(p),
            Part::Bands(b) => return b.draw(p),
            Part::Body => return p.paragraph(&self.note, NOTE, rect(left, y, room, 0.0), ink, if self.trouble { 1.0 } else { 0.62 }),
            Part::Go(g) => {
                let cover = 0.05 * g.feel.hover() + if g.feel.down() { 0.05 } else { 0.0 };
                if cover > 0.0 {
                    p.fill(g.area, (ROUND - 4.0).min(g.area.h / 2.0), WHITE, cover);
                }
                let middle = y + self.tall / 2.0;
                if let Some(i) = g.icon {
                    p.icon(i, (left + 10.0, middle), 20.0, WHITE, 0.92);
                    start += 32.0;
                }
                let end = left + room;
                let (sin, cos) = (g.turn.now() * std::f32::consts::FRAC_PI_2).sin_cos();
                let arrow = [(-2.2, -4.6), (2.4, 0.0), (-2.2, 4.6)];
                p.line(&arrow.map(|(x, y)| (end - 5.0 + x * cos - y * sin, middle + x * sin + y * cos)), 1.8, None, WHITE, 0.45);
                p.write(&g.value, FACT, rect(start, y, end - 18.0 - start, self.tall), WHITE, 0.6);
                words = room - g.around(p.text);
            }
        }
        match &self.part {
            Part::Buttons(_) | Part::Chart(_) if self.label.is_empty() => {}
            Part::Pick(_) | Part::Slide(..) | Part::Dots(..) => {
                p.write(&self.label, LABEL, rect(left, y + 10.0, room, 17.0), WHITE, 0.93);
                let below = y + self.tall - 10.0 - p.text.height(&self.note, NOTE, room);
                if !self.note.is_empty() {
                    p.paragraph(&self.note, NOTE, rect(left, below, room, 0.0), ink, faint);
                }
            }
            _ => {
                let note = if self.note.is_empty() { 0.0 } else { p.text.height(&self.note, NOTE, words) + 2.0 };
                let top = y + (self.tall - 17.0 - note) / 2.0;
                p.write(&self.label, LABEL, rect(start, top, words, 17.0), WHITE, 0.93);
                if note > 0.0 {
                    p.paragraph(&self.note, NOTE, rect(start, top + 19.0, words, 0.0), ink, faint);
                }
            }
        }
    }
}

impl Go {
    /// What it needs next to its text.
    fn around(&self, text: &Text) -> f32 {
        let value = if self.value.is_empty() { 0.0 } else { text.width(&self.value, FACT) + 12.0 };
        value + 18.0 + if self.icon.is_some() { 32.0 } else { 0.0 }
    }
}

/// Places for chips, line after line.
fn flow(text: &Text, all: &[Button], room: f32) -> Vec<Rect> {
    let (mut x, mut y) = (0.0, 0.0);
    all.iter().map(|b| {
        let w = b.wish(text, SMALL).max(34.0);
        if x > 0.0 && x + w > room + 0.5 {
            (x, y) = (0.0, y + SMALL + 7.0);
        }
        let r = rect(x, y, w, SMALL);
        x += w + 6.0;
        r
    }).collect()
}

/// Width of a few buttons next to each other.
fn row(text: &Text, all: &[Button]) -> f32 {
    all.iter().map(|b| b.wish(text, SMALL) + 6.0).sum::<f32>() - 6.0
}

/// Rows that lie on one card.
struct Card {
    first: usize,
    last: usize,
    /// Its lower edge.
    end: Spring,
}

pub struct List {
    items: Vec<Item>,
    cards: Vec<Card>,
    /// What comes next is another page, so nothing slides.
    fresh: bool,
    /// Where it can be seen.
    pub view: Rect,
    tall: f32,
    at: Spring,
    /// The bar that shows where one is.
    bar: Ease,
    rest: f32,
    time: f32,
    /// Item and which of its stops.
    pub focus: Option<(usize, usize)>,
    pub dirty: Vec<Rect>,
}

impl Default for List {
    fn default() -> Self {
        let at = Spring::new(0.0, 0.2);
        let (items, cards, dirty) = (vec![], vec![], vec![]);
        Self { items, cards, fresh: true, view: Rect::default(), tall: 0.0, at, bar: Ease::new(0.0), rest: 0.0, time: 0.0, focus: None, dirty }
    }
}

impl List {
    /// The same things with other values, or something new. True when nothing of what was here is left.
    pub fn set(&mut self, text: &Text, items: Vec<Item>) -> bool {
        let before: Vec<_> = self.items.iter().map(|i| (i.face(), i.top, i.tall)).collect();
        let cards = std::mem::take(&mut self.cards);
        let mut old = std::mem::take(&mut self.items).into_iter().map(Some).collect::<Vec<_>>();
        self.items = items;
        let names: Vec<_> = old.iter().flatten().map(Item::name).collect();
        for new in &mut self.items {
            let name = new.name();
            new.was = (0..old.len()).find(|i| old[*i].is_some() && names[*i] == name);
            new.was.and_then(|w| old[w].take()).into_iter().for_each(|o| new.after(o));
        }
        // Others are the same if they only changed their words, right after the row they followed before.
        for i in 0..self.items.len() {
            let before = if i == 0 { Some(0) } else { self.items[i - 1].was.map(|w| w + 1) };
            let new = &mut self.items[i];
            let Some(w) = before.filter(|w| new.was.is_none() && *w < old.len()) else { continue };
            let kind = std::mem::discriminant(&new.part);
            if let Some(o) = old[w].take_if(|o| std::mem::discriminant(&o.part) == kind) {
                new.was = Some(w);
                new.after(o);
            }
        }
        if self.focus.is_some_and(|f| self.items.get(f.0).is_none_or(|i| i.stops() <= f.1)) {
            self.focus = None;
        }
        let new = !before.is_empty() && self.items.iter().all(|i| i.was.is_none());
        self.fresh |= new;
        self.arrange(text);
        self.slide(&cards);
        self.place(text);
        if before.len() != self.items.len() || self.items.iter().zip(&before).any(|(i, b)| (i.top, i.tall) != (b.1, b.2)) {
            self.dirty.push(self.view);
            return new;
        }
        for (i, b) in self.items.iter().zip(before) {
            if i.face() != b.0 {
                self.dirty.push(rect(self.view.x, self.view.y + i.top - self.at.now, self.view.w, i.tall));
            }
        }
        new
    }

    /// Everything starts where it was, and new rows from under the ones above them.
    fn slide(&mut self, cards: &[Card]) {
        let jump = std::mem::take(&mut self.fresh);
        for c in &mut self.cards {
            let was = self.items[c.first].was.and_then(|w| cards.iter().find(|o| (o.first..=o.last).contains(&w)));
            if let Some(o) = was.filter(|_| !jump) {
                (c.end.now, c.end.speed) = (o.end.now, o.end.speed);
            }
        }
        let mut i = 0;
        while i < self.items.len() {
            if jump {
                let to = self.items[i].top;
                self.items[i].at.jump(to);
                (self.items[i].rise, i) = (0.0, i + 1);
                continue;
            }
            let new = self.items[i..].iter().take_while(|i| i.was.is_none()).count();
            // Never from above the list, where nobody would clean up behind it.
            let tall = self.items[i..i + new].iter().map(|i| i.tall).sum::<f32>().min(56.0).min(self.items[i].top);
            for item in &mut self.items[i..i + new] {
                item.at.now = item.top - tall;
                item.rise = tall;
            }
            i += new.max(1);
        }
    }

    pub fn arrange(&mut self, text: &Text) {
        let (mut y, mut card, mut empty) = (0.0, false, true);
        self.cards.clear();
        for (n, i) in self.items.iter_mut().enumerate() {
            i.measure(text, self.view.w);
            (i.top, i.at.goal) = (y, y);
            i.card = card && !matches!(i.part, Part::Head | Part::Text);
            y += i.tall;
            match i.part {
                Part::Head | Part::Text => card = false,
                _ => {
                    match self.cards.last_mut().filter(|_| card) {
                        Some(c) => (c.last, _) = (n, c.end.jump(y)),
                        None => self.cards.push(Card { first: n, last: n, end: Spring::new(y, 0.2).with(0.07, 1.0) }),
                    }
                    card = true;
                }
            }
            empty = false;
        }
        self.tall = if empty { 0.0 } else { y + 18.0 };
        self.fit(text);
    }

    /// The view got higher or lower.
    pub fn fit(&mut self, text: &Text) {
        let most = self.most();
        self.at.goal = self.at.goal.clamp(0.0, most);
        self.at.now = self.at.now.min(most);
        self.place(text);
    }

    fn place(&mut self, text: &Text) {
        for i in &mut self.items {
            i.place(text, self.view.x, self.view.y + i.at.now - self.at.now, self.view.w);
        }
    }

    /// How far it can go.
    fn most(&self) -> f32 {
        (self.tall - self.view.h).max(0.0)
    }
    pub fn empty(&self) -> bool {
        self.items.is_empty()
    }
    /// How high its rows are together.
    pub fn tall(&self) -> f32 {
        self.items.last().map_or(0.0, |i| i.top + i.tall)
    }
    pub fn rewind(&mut self) {
        self.at.jump(0.0);
        self.focus = None;
        self.fresh = true;
    }
    pub fn wheel(&mut self, by: f32) {
        self.scroll(self.at.goal - by * 72.0);
    }
    fn scroll(&mut self, to: f32) {
        self.at.goal = to.clamp(0.0, self.most());
        if self.at.moving() {
            self.bar = Ease::new(1.0);
            self.rest = 0.0;
        }
    }

    fn does(&self, i: usize, a: Answer) -> Option<Plan> {
        self.items[i].does.as_ref().map(|d| d(a))
    }

    pub fn pointer(&mut self, e: Pointer) -> Option<Plan> {
        // Under the title nothing can be reached, but what is held stays held.
        let e = match e {
            Pointer::Down(at) if !self.view.holds(at) => return None,
            Pointer::Down(_) => {
                if self.focus.take().is_some() {
                    self.dirty.push(self.view);
                }
                e
            }
            e => e,
        };
        let mut plan = None;
        for i in 0..self.items.len() {
            if let Some(a) = self.items[i].pointer(e) {
                plan = self.does(i, a);
            }
        }
        plan
    }

    fn stops(&self) -> Vec<(usize, usize)> {
        self.items.iter().enumerate().flat_map(|(i, item)| (0..item.stops()).map(move |s| (i, s))).collect()
    }

    /// Goes to the next stop. False when there is none.
    pub fn go(&mut self, by: i32) -> bool {
        let all = self.stops();
        let now = self.focus.and_then(|f| all.iter().position(|s| *s == f));
        let to = match now {
            Some(n) => n as i32 + by,
            None if by > 0 => 0,
            None => all.len() as i32 - 1,
        };
        self.focus = usize::try_from(to).ok().and_then(|t| all.get(t)).copied();
        self.dirty.push(self.view);
        if let Some((i, _)) = self.focus {
            let (top, bottom) = (self.items[i].top, self.items[i].top + self.items[i].tall);
            let seen = self.at.goal;
            if top - 30.0 < seen {
                self.scroll(top - 30.0);
            } else if bottom + 30.0 > seen + self.view.h {
                self.scroll(bottom + 30.0 - self.view.h);
            }
        }
        self.focus.is_some()
    }

    /// For the row the keyboard is on. None when it has no use for the key.
    pub fn key(&mut self, key: Key) -> Option<Plan> {
        let (i, stop) = self.focus?;
        self.dirty.push(self.view);
        let by = match key {
            Key::Left => -1,
            Key::Right => 1,
            _ => 0,
        };
        let answer = match (&mut self.items[i].part, key) {
            (Part::Switch(s), Key::Press) => {
                s.set(!s.on);
                Answer::On(s.on)
            }
            (Part::Pick(s), Key::Left | Key::Right) => Answer::Pick(s.next(by)?),
            (Part::Slide(s, _), Key::Left | Key::Right) => {
                s.set((s.value + by as f32 * 0.05).clamp(0.0, 1.0));
                Answer::Slide(s.value, true)
            }
            (Part::Board(b), Key::Left | Key::Right | Key::Up | Key::Down) => {
                b.go(by, (key == Key::Down) as i32 - (key == Key::Up) as i32);
                return None;
            }
            (Part::Board(b), Key::Press) => Answer::Pick(b.near()?),
            (Part::Buttons(all) | Part::Chips(all), Key::Press) if !all[stop].off && all[stop].busy.is_none() => {
                let area = all[stop].area;
                all[stop].feel.tap(area);
                Answer::Pick(stop)
            }
            (Part::Go(g), Key::Press) => {
                g.feel.tap(g.area);
                Answer::Pick(0)
            }
            (Part::Dots(all, chosen), Key::Left | Key::Right) => {
                let to = (chosen.map_or(0, |c| c as i32 + by)).clamp(0, all.len() as i32 - 1);
                Answer::Pick(to as usize)
            }
            (Part::Bands(b), Key::Left | Key::Right | Key::Up | Key::Down) => {
                let (i, v, end) = b.key(by, (key == Key::Up) as i32 - (key == Key::Down) as i32)?;
                Answer::Point(i, v, end)
            }
            (Part::Chart(c), Key::Left | Key::Right | Key::Up | Key::Down) => {
                let up = (key == Key::Up) as i32 - (key == Key::Down) as i32;
                let (i, v, end) = c.key(by, up)?;
                Answer::Point(i, v, end)
            }
            _ => return None,
        };
        self.does(i, answer)
    }
    /// Where the control is that the keyboard is on.
    pub fn spot(&self) -> Option<Rect> {
        let (i, stop) = self.focus?;
        Some(match &self.items[i].part {
            Part::Switch(s) => s.area,
            Part::Pick(s) => s.area,
            Part::Slide(s, _) => s.area,
            Part::Buttons(all) | Part::Chips(all) => all[stop].area,
            // It shows the key itself.
            Part::Board(_) => return None,
            Part::Chart(c) => c.area,
            Part::Bands(b) => b.area,
            Part::Go(g) => g.area,
            Part::Dots(all, chosen) => all[chosen.unwrap_or(0)].2.grow(4.0),
            _ => return None,
        })
    }
    /// `r` and every row it touches, so that no control is drawn only in part.
    pub fn widen(&self, r: Rect) -> Rect {
        let up = self.view.y - self.at.now;
        let rows = self.items.iter().map(|i| rect(self.view.x - 6.0, up + i.at.now, self.view.w + 18.0, i.tall));
        rows.filter(|row| row.touches(&r)).fold(r, |all, row| all.join(&row))
    }
    /// The chart and the keys need up and down for themselves.
    pub fn takes_arrows(&self) -> bool {
        self.focus.is_some_and(|f| matches!(self.items[f.0].part, Part::Chart(_) | Part::Board(_) | Part::Bands(_)))
    }

    pub fn step(&mut self, text: &Text, t: f32) -> bool {
        self.time += t;
        let scrolling = self.at.moving();
        let mut on = scrolling;
        if scrolling {
            // Right where the wheel is, without gliding there.
            self.at.jump(self.at.goal);
            self.place(text);
            self.rest = 0.0;
        } else if self.bar.goal() > 0.0 {
            self.rest += t;
            on = true;
            if self.rest > 0.7 {
                self.bar.go(0.0, 0.3);
            }
        }
        if scrolling || self.bar.moving() {
            on |= self.bar.step(t) | scrolling;
            self.dirty.push(self.view.grow(12.0));
        }
        let slides = self.items.iter().any(|i| i.at.moving()) || self.cards.iter().any(|c| c.end.moving());
        if slides {
            for i in &mut self.items {
                on |= i.at.step(t);
                if !i.at.moving() {
                    i.rise = 0.0;
                }
            }
            on |= self.cards.iter_mut().fold(false, |on, c| c.end.step(t) | on);
            self.place(text);
            self.dirty.push(self.view.grow(12.0));
        }
        for i in &mut self.items {
            let (was, is) = i.step(t, self.time);
            on |= is;
            if was {
                let row = rect(self.view.x, self.view.y + i.at.now - self.at.now, self.view.w, i.tall);
                // What is lifted gets larger than its row. A chart stays inside.
                let more = if matches!(i.part, Part::Chart(_) | Part::Board(_) | Part::Bands(_)) { 0.0 } else { 26.0 };
                self.dirty.push(row.grow(more));
            }
        }
        on
    }

    /// `ends` is how far above and below the view the pane goes on.
    pub fn draw(&self, p: &mut Painter, theme: &Theme, ends: (f32, f32)) {
        let v = self.view;
        let up = v.y - self.at.now;
        const SOFT: f32 = 14.0;
        let above = rect(v.x - 20.0, v.y - ends.0, v.w + 40.0, ends.0 + SOFT);
        let below = rect(v.x - 20.0, v.y + v.h - SOFT, v.w + 40.0, ends.1 + SOFT);
        let (top, bottom) = (self.at.now, self.most() - self.at.now);
        let kept = (
            (top > 0.0).then(|| p.keep(above)),
            (bottom > 0.0).then(|| p.keep(below)),
        );
        // By whole pixels, or letters would change their shape with every step.
        let past = self.at.now * p.scale;
        p.nudge = past - past.round();
        for c in &self.cards {
            let top = self.items[c.first].at.now;
            let r = rect(v.x, up + top, v.w, (c.end.now - top).max(0.0));
            if r.touches(&v.grow(30.0)) {
                p.fill(r, ROUND.min(r.h / 2.0), WHITE, 0.06 * self.items[c.first].seen());
            }
        }
        for i in &self.items {
            let y = up + i.at.now;
            if y > v.y + v.h || y + i.tall < v.y {
                continue;
            }
            let before = p.alpha;
            p.alpha *= i.seen();
            if i.card && !matches!(i.part, Part::Body) {
                p.fill(rect(v.x + IN, y - 0.35, v.w - 2.0 * IN, 0.7), 0.0, WHITE, 0.09);
            }
            i.draw(p, theme, v.x, y, v.w);
            p.alpha = before;
        }
        if let Some(r) = self.spot() {
            p.ring(r, (r.h / 2.0).min(17.0), WHITE, 0.85);
        }
        p.nudge = 0.0;
        if let Some(k) = kept.0 {
            p.fade(k, v.y, v.y + SOFT, top / 10.0);
        }
        if let Some(k) = kept.1 {
            p.fade(k, v.y + v.h, v.y + v.h - SOFT, bottom / 10.0);
        }
        if self.bar.now() > 0.0 && self.most() > 0.0 {
            let part = v.h / self.tall;
            let long = (v.h * part).max(30.0);
            let y = v.y + (v.h - long) * (self.at.now / self.most()).clamp(0.0, 1.0);
            p.fill(rect(v.x + v.w + 5.0, y, 3.5, long), 1.75, WHITE, 0.4 * self.bar.now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn text_of(t: &str) -> Item {
        text(t)
    }
    fn many(on: bool, seen: &Rc<RefCell<Vec<Answer>>>) -> Vec<Item> {
        let tell = |s: &Rc<RefCell<Vec<Answer>>>| {
            let s = s.clone();
            move |a: Answer| {
                s.borrow_mut().push(a);
                Plan::Nothing
            }
        };
        let (a, b, c, d) = (tell(seen), tell(seen), tell(seen), tell(seen));
        let mut all = vec![
            head("One"),
            switch("Switch", "With a note that is long enough to need more than a single line of text.", on, move |v| a(Answer::On(v))),
            pick("Pick", "", &["a", "b", "c"], Some(0), move |v| b(Answer::Pick(v))),
            buttons("Buttons", "", vec![button("First"), button("Second")], move |v| c(Answer::Pick(v))),
            slide("Slide", 0.5, "half", move |v, end| d(Answer::Slide(v, end))),
            text("Below the card."),
        ];
        all.extend((0..20).map(|i| fact(&format!("Fact {i}"), "value")));
        all
    }
    fn list(seen: &Rc<RefCell<Vec<Answer>>>, text: &Text) -> List {
        let mut l = List { view: rect(16.0, 60.0, 340.0, 300.0), ..Default::default() };
        l.set(text, many(false, seen));
        l
    }
    fn tap(l: &mut List, at: (f32, f32)) {
        l.pointer(Pointer::Down(at));
        l.pointer(Pointer::Up(at));
    }

    #[test]
    fn every_control_answers_where_it_is_drawn() {
        let (seen, text) = (Rc::default(), Text::new());
        let mut l = list(&seen, &text);
        let area = |l: &List, i: usize| match &l.items[i].part {
            Part::Switch(s) => s.area,
            Part::Pick(s) => s.area,
            Part::Buttons(b) => b[1].area,
            Part::Slide(s, _) => s.area,
            _ => unreachable!(),
        };
        let at = area(&l, 1).center();
        tap(&mut l, at);
        let r = area(&l, 2);
        tap(&mut l, (r.x + r.w - 10.0, r.center().1));
        let at = area(&l, 3).center();
        tap(&mut l, at);
        assert_eq!(*seen.borrow(), [Answer::On(true), Answer::Pick(2), Answer::Pick(1)]);
        seen.borrow_mut().clear();
        let r = area(&l, 4);
        tap(&mut l, (r.x + r.w, r.center().1));
        assert_eq!(seen.borrow().last(), Some(&Answer::Slide(1.0, true)));
        // Rows are below each other, and the note got the room it needs.
        assert!(l.items.windows(2).all(|w| w[1].top == w[0].top + w[0].tall));
        assert!(l.items[1].tall > 60.0);
        assert_eq!(l.cards.len(), 2);
    }

    #[test]
    fn it_scrolls_no_further_than_its_ends() {
        let (seen, text) = (Rc::default(), Text::new());
        let mut l = list(&seen, &text);
        while l.step(&text, 0.02) {}
        l.wheel(-100.0);
        assert!(l.step(&text, 0.001));
        assert_eq!(l.at.now, l.most(), "there with the next frame");
        while l.step(&text, 0.02) {}
        let last = l.items.last().unwrap();
        assert!(l.view.y + last.top + last.tall - l.at.now <= l.view.y + l.view.h);
        // What scrolled away cannot be pressed any more.
        let at = match &l.items[1].part {
            Part::Switch(s) => s.area.center(),
            _ => unreachable!(),
        };
        tap(&mut l, at);
        assert!(seen.borrow().is_empty());
        l.wheel(100.0);
        while l.step(&text, 0.02) {}
        assert_eq!(l.at.now, 0.0);
    }

    #[test]
    fn new_values_do_not_interrupt_what_moves() {
        let (seen, text) = (Rc::default(), Text::new());
        let mut l = list(&seen, &text);
        while l.step(&text, 0.02) {}
        l.set(&text, many(true, &seen));
        assert!(l.step(&text, 0.01), "the knob goes over by itself");
        l.set(&text, many(true, &seen));
        assert!(l.step(&text, 0.01));
        while l.step(&text, 0.02) {}
        l.dirty.clear();
        l.set(&text, many(true, &seen));
        assert!(l.dirty.is_empty(), "the same again needs no drawing");
        let mut other = many(true, &seen);
        other[7] = fact("Fact 1", "another");
        l.set(&text, other);
        assert_eq!(l.dirty.len(), 1);
    }

    #[test]
    fn the_keyboard_goes_through_and_follows() {
        let (seen, text) = (Rc::default(), Text::new());
        let mut l = list(&seen, &text);
        assert!(l.go(1));
        l.key(Key::Press);
        assert!(l.go(1));
        l.key(Key::Right);
        assert!(l.go(1) && l.go(1));
        l.key(Key::Press);
        assert_eq!(*seen.borrow(), [Answer::On(true), Answer::Pick(1), Answer::Pick(1)]);
        assert!(l.go(1));
        assert!(!l.go(1), "that was the last");
        assert!(l.go(-1), "and it comes back in from below");
    }

    #[test]
    fn new_rows_slide_out_and_the_rest_makes_room() {
        let text = Text::new();
        let page = |open: bool| {
            let mut all = vec![head("One"), go("Row", "", "", Some(open), || Plan::Nothing)];
            if open {
                all.extend([body("More about it."), buttons("", "", vec![button("Do")], |_| Plan::Nothing)]);
            }
            all.extend([head("Two"), fact("Last", ""), buttons("", "", vec![button("Another")], |_| Plan::Nothing)]);
            all
        };
        let mut l = List { view: rect(0.0, 0.0, 352.0, 400.0), ..Default::default() };
        l.set(&text, page(false));
        assert!(!l.items.iter().any(|i| i.at.moving()), "the first page is just there");
        // Other words do not make it another row.
        let mut words = page(false);
        words[1].label = "Row with news".into();
        l.set(&text, words);
        assert!(!l.items.iter().any(|i| i.at.moving() || i.was.is_none()));
        l.set(&text, page(false));
        let (last, end) = (l.items[3].at.now, l.cards[0].end.now);
        l.set(&text, page(true));
        // It starts exactly as it looked before.
        assert_eq!((l.items[5].at.now, l.cards[0].end.now, l.items[2].seen()), (last, end, 0.0));
        while l.step(&text, 0.01) {}
        assert_eq!((l.items[5].at.now, l.items[2].seen()), (l.items[5].top, 1.0));
        assert_eq!(l.cards[0].end.now, l.items[3].top + l.items[3].tall);
        // However much there is, nothing is ever above the list.
        let mut long = page(false);
        long.splice(1..1, (0..30).map(|i| fact(&format!("Fact {i}"), "")));
        l.set(&text, long);
        while l.step(&text, 0.004) {
            assert!(l.items.iter().all(|i| i.at.now >= -0.5));
        }
        l.set(&text, page(false));
        while l.step(&text, 0.01) {}
        assert_eq!((l.items[3].at.now, l.cards[0].end.now), (last, end));
        assert!(l.set(&text, vec![text_of("Something else")]), "another page");
        assert!(!l.items[0].at.moving());
    }
}
