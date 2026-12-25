//! A second pane next to the panel, for everything one needs less often.
use super::list::{Item, List};
use super::panel::Key;
use super::parts::Sheet;
use crate::control::{Plan, Question, Task};
use crate::scene::View;
use armourless_glass::controls::{Button, Choice, Pointer, Segments};
use armourless_glass::icons;
use armourless_glass::layer::Layer;
use armourless_glass::motion::SHOW;
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align, Style, Text};
use armourless_glass::{Painter, Rect, Theme};
use std::rc::Rc;

pub const WIDTH: f32 = 384.0;
const PAD: f32 = 16.0;
const HEAD: f32 = 58.0;
const TABS: f32 = 44.0;
const TITLE: Style = style(16.0, 680.0, Align::Left);

/// What it shows.
pub struct Page {
    pub title: String,
    pub tabs: Vec<&'static str>,
    pub tab: usize,
    pub items: Vec<Item>,
}

#[derive(Debug, PartialEq)]
pub enum Act {
    Do(Plan),
    Tab(usize),
    Close,
    Answer(bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Tabs,
    List,
    Close,
    /// Of a question.
    Yes,
    No,
}

pub struct Side {
    text: Rc<Text>,
    title: String,
    close: Button,
    tabs: Option<Segments>,
    list: List,
    sheet: Option<Sheet>,
    /// The page comes in softly.
    swap: Layer,
    focus: Option<Spot>,
    dirty: Vec<Rect>,
    all: bool,
    height: f32,
    /// The panel is on its right.
    pub left: bool,
    /// Where it was touched last, for questions to come from.
    touched: (f32, f32),
}

impl Side {
    pub fn new(text: Rc<Text>, page: Page, height: f32, left: bool) -> Self {
        let mut me = Self {
            text, title: String::new(), close: Button::new(Some(&icons::CROSS), ""), tabs: None, list: List::default(),
            sheet: None, swap: Layer::new(true), focus: None, dirty: vec![], all: true, height, left, touched: (0.0, 0.0),
        };
        me.set(page, false);
        me
    }

    /// `fresh` is another page, not just news about this one.
    pub fn set(&mut self, page: Page, fresh: bool) {
        if fresh {
            self.list.rewind();
            self.swap = Layer::new(false);
            self.swap.show(true, Some(SHOW * 0.7));
            self.focus = self.focus.filter(|f| *f == Spot::Tabs);
            self.sheet = None;
        }
        self.all |= fresh || self.title != page.title;
        self.title = page.title;
        if page.tabs.is_empty() {
            self.tabs = None;
        } else {
            let same = |t: &Segments| t.choices.iter().map(|c| c.label.as_str()).eq(page.tabs.iter().copied());
            match self.tabs.as_mut().filter(|t| same(t)) {
                Some(t) => t.choose(Some(page.tab)),
                None => {
                    let choices = page.tabs.iter().map(|l| Choice { label: (*l).into(), icon: None }).collect();
                    self.tabs = Some(Segments::new(choices, Some(page.tab)));
                    self.all = true;
                }
            }
        }
        self.arrange();
        self.list.set(&self.text, page.items);
    }

    pub fn resize(&mut self, height: f32) {
        self.height = height;
        self.all = true;
        self.arrange();
        self.list.arrange(&self.text);
    }

    fn arrange(&mut self) {
        self.close.area = rect(WIDTH - PAD - 30.0, 15.0, 30.0, 30.0);
        let mut top = HEAD;
        if let Some(t) = &mut self.tabs {
            t.area = rect(PAD, HEAD, WIDTH - 2.0 * PAD, 34.0);
            top += TABS;
        }
        self.list.view = rect(PAD, top, WIDTH - 2.0 * PAD, self.height - top - PAD);
    }

    pub fn title(&self) -> Rect {
        rect(0.0, 0.0, self.close.area.x - 8.0, HEAD - 6.0)
    }
    pub fn wheel(&mut self, by: f32) {
        if self.sheet.is_none() {
            self.list.wheel(by);
        }
    }

    pub fn ask(&mut self, q: Question) {
        let room = rect(0.0, 0.0, WIDTH, self.height).grow(-12.0);
        let from = rect(self.touched.0 - 30.0, self.touched.1 - 13.0, 60.0, 26.0);
        self.sheet = Some(Sheet::new(&self.text, q, from, room));
        if self.focus.is_some() {
            self.focus = Some(Spot::No);
        }
    }
    pub fn answer(&mut self, yes: bool) -> Option<Task> {
        let sheet = self.sheet.as_mut().filter(|s| s.open())?;
        sheet.close();
        self.focus = self.focus.map(|_| Spot::List);
        yes.then(|| sheet.task().clone())
    }
    pub fn asking(&self) -> bool {
        self.sheet.as_ref().is_some_and(Sheet::open)
    }

    pub fn pointer(&mut self, e: Pointer) -> Option<Act> {
        if let Pointer::Down(at) = e {
            self.touched = at;
            if self.focus.take().is_some() {
                self.all = true;
            }
        }
        if let Some(s) = &mut self.sheet {
            return s.pointer(e).map(Act::Answer);
        }
        let mut act = self.list.pointer(e).map(Act::Do);
        if let Some(i) = self.tabs.as_mut().and_then(|t| t.pointer(e)) {
            act = Some(Act::Tab(i));
        }
        if self.close.pointer(e) {
            act = Some(Act::Close);
        }
        act
    }

    pub fn key(&mut self, key: Key) -> Option<Act> {
        self.all = true;
        if let Some(s) = &mut self.sheet {
            let yes = self.focus == Some(Spot::Yes);
            match key {
                Key::Escape => return Some(Act::Answer(false)),
                Key::Press if self.focus.is_some() => {
                    let button = if yes { &mut s.yes } else { &mut s.no };
                    button.feel.tap(button.area);
                    return Some(Act::Answer(yes));
                }
                Key::Press => {}
                _ => self.focus = Some(if self.focus == Some(Spot::No) { Spot::Yes } else { Spot::No }),
            }
            return None;
        }
        let first = if self.tabs.is_some() { Spot::Tabs } else { Spot::List };
        let step = match key {
            Key::Escape => return Some(Act::Close),
            Key::Up | Key::Down if self.focus == Some(Spot::List) && self.list.takes_arrows() => 0,
            Key::Next | Key::Down => 1,
            Key::Back | Key::Up => -1,
            _ => 0,
        };
        if step == 0 {
            return match (self.focus?, key) {
                (Spot::Tabs, Key::Left | Key::Right) => {
                    let by = if key == Key::Left { -1 } else { 1 };
                    self.tabs.as_mut()?.next(by).map(Act::Tab)
                }
                (Spot::Close, Key::Press) => {
                    self.close.feel.tap(self.close.area);
                    Some(Act::Close)
                }
                (Spot::List, _) => {
                    if let Some(at) = self.list.spot() {
                        self.touched = at.center();
                    }
                    self.list.key(key).map(Act::Do)
                }
                _ => None,
            };
        }
        self.focus = Some(match (self.focus, step) {
            (None, 1) => first,
            (None, _) => Spot::Close,
            (Some(Spot::Close), 1) => first,
            (Some(Spot::Tabs), -1) => Spot::Close,
            (Some(Spot::List), _) if self.list.go(step) => Spot::List,
            (Some(Spot::List), 1) => Spot::Close,
            (Some(Spot::List), _) => if self.tabs.is_some() { Spot::Tabs } else { Spot::Close },
            // Into the list, from its top or its bottom.
            (Some(_), _) => if self.list.go(step) { Spot::List } else { Spot::Close },
        });
        if self.focus == Some(Spot::List) && self.list.focus.is_none() && !self.list.go(step) {
            self.focus = Some(Spot::Close);
        }
        if self.focus != Some(Spot::List) {
            self.list.focus = None;
        }
        None
    }
}

impl View for Side {
    fn body(&self) -> Rect {
        rect(0.0, 0.0, WIDTH, self.height)
    }
    fn corner(&self) -> (f32, f32) {
        (if self.left { WIDTH } else { 0.0 }, self.height / 2.0)
    }
    fn touch(&mut self, area: Rect) {
        self.dirty.push(area);
    }

    fn take_dirty(&mut self) -> Vec<Rect> {
        self.dirty.append(&mut self.list.dirty);
        if self.dirty.is_empty() && !self.all {
            return vec![];
        }
        let whole = self.whole();
        // A page that is swapped or lies under a question is drawn as one.
        if std::mem::take(&mut self.all) || self.sheet.is_some() || self.swap.opacity() < 1.0 || self.swap.zoom() != 1.0 {
            self.dirty.clear();
            return vec![whole];
        }
        let mut done: Vec<Rect> = vec![];
        for mut d in std::mem::take(&mut self.dirty) {
            if let Some(t) = self.tabs.as_ref().filter(|t| t.area.touches(&d)) {
                d = d.join(&t.area.grow(8.0));
            }
            d = self.list.widen(d);
            if d.y < HEAD - 6.0 {
                d = d.join(&rect(0.0, 0.0, WIDTH, HEAD - 6.0));
            }
            while let Some(i) = done.iter().position(|o| o.touches(&d)) {
                d = d.join(&done.swap_remove(i));
            }
            done.push(d);
        }
        done
    }

    fn step(&mut self, t: f32) -> bool {
        let mut on = false;
        let mut see = |was: bool, is: bool, area: Rect, dirty: &mut Vec<Rect>| {
            on |= is;
            if was {
                dirty.push(area.grow(26.0));
            }
        };
        see(self.close.feel.moving(), self.close.step(t), self.close.area, &mut self.dirty);
        if let Some(s) = &mut self.tabs {
            see(s.moving(), s.step(t), s.area, &mut self.dirty);
        }
        let whole = rect(0.0, 0.0, WIDTH, self.height);
        see(self.swap.moving(), self.swap.step(t), whole, &mut self.dirty);
        if let Some(s) = &mut self.sheet {
            let (was, is) = s.step(t);
            see(was, is, whole, &mut self.dirty);
            if s.gone() {
                self.sheet = None;
                self.all = true;
            }
        }
        self.list.step(&self.text, t) || on
    }

    fn draw(&self, p: &mut Painter, theme: &Theme) {
        let below = self.height - self.list.view.y - self.list.view.h + 40.0;
        p.layer(self.list.view.grow(PAD), &self.swap, |p| self.list.draw(p, theme, (self.list.view.y + 40.0, below)));
        p.write(&self.title, TITLE, rect(PAD + 6.0, 15.0, self.close.area.x - PAD - 14.0, 30.0), WHITE, 1.0);
        self.close.draw(p, theme);
        if let Some(t) = &self.tabs {
            t.draw(p, theme);
        }
        if let Some(s) = &self.sheet {
            s.draw(p, theme, rect(0.0, 0.0, WIDTH, self.height));
        }
        let ring = |p: &mut Painter, r: Rect| p.ring(r, r.h / 2.0, WHITE, 0.85);
        match (self.focus, &self.sheet, &self.tabs) {
            (Some(Spot::Yes), Some(s), _) if s.open() => ring(p, s.yes.area),
            (Some(Spot::No), Some(s), _) if s.open() => ring(p, s.no.area),
            (Some(Spot::Tabs), None, Some(t)) => ring(p, t.area),
            (Some(Spot::Close), None, _) => ring(p, self.close.area),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::{Desk, Look, Subject};
    use crate::view::panel::sample;

    fn side(tab: usize) -> Side {
        let mut d = Desk::new(Look { black: 0.5, seen: false });
        d.open(Subject::Details);
        d.set(sample());
        d.turn(tab);
        Side::new(Rc::new(Text::new()), d.page(), 560.0, true)
    }
    fn tap(s: &mut Side, at: (f32, f32)) -> Option<Act> {
        assert_eq!(s.pointer(Pointer::Down(at)), None);
        s.pointer(Pointer::Up(at))
    }

    #[test]
    fn tabs_and_the_cross_answer() {
        let mut s = side(0);
        let t = s.tabs.as_ref().unwrap().area;
        assert_eq!(tap(&mut s, (t.x + t.w - 10.0, t.center().1)), Some(Act::Tab(3)));
        let at = s.close.area.center();
        assert_eq!(tap(&mut s, at), Some(Act::Close));
        assert_eq!(s.key(Key::Escape), Some(Act::Close));
    }

    #[test]
    fn the_keyboard_goes_around_once() {
        let mut s = side(1);
        let mut seen = vec![];
        for _ in 0..40 {
            s.key(Key::Next);
            let now = (s.focus.unwrap(), s.list.focus);
            if seen.first() == Some(&now) {
                break;
            }
            assert!(!seen.contains(&now), "{now:?}");
            seen.push(now);
        }
        assert_eq!(seen.first().map(|s| s.0), Some(Spot::Tabs));
        assert_eq!(seen.last().map(|s| s.0), Some(Spot::Close));
        assert_eq!(seen.iter().filter(|s| s.0 == Spot::List).count(), 2);
        // And back the same way.
        s.key(Key::Back);
        assert_eq!(s.focus, Some(Spot::Close));
        s.key(Key::Back);
        assert_eq!((s.focus, s.list.focus), (Some(Spot::List), seen[seen.len() - 2].1));
    }

    #[test]
    fn it_comes_to_rest_and_then_draws_nothing() {
        let mut s = side(2);
        s.wheel(-3.0);
        assert!((0..1000).any(|_| !s.step(0.01)));
        s.take_dirty();
        s.step(0.01);
        assert!(s.take_dirty().is_empty());
    }
}
