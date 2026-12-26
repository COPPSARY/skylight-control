//! Says for a moment what a key just did, at the top of the screen.
use control_core::event::Notice;
use control_core::state::{SILENT, TURBO};
use control_glass::controls::Point;
use control_glass::icons::{self, Icon};
use control_glass::layer::{self, Layer};
use control_glass::motion::{Spring, SWAP};
use control_glass::paint::{rect, WHITE};
use control_glass::text::{style, Align, Style, Text};
use control_glass::theme::{GREEN, ORANGE, RED};
use control_glass::{Backdrop, Colour, Painter, Pixmap, Rect, Theme};

const HEIGHT: f32 = 46.0;
const SIDE: f32 = 17.0;
const ICON: f32 = 21.0;
const LABEL: Style = style(14.5, 620.0, Align::Left);
const NOTE: Style = style(13.0, 480.0, Align::Right);
const BAR: f32 = 96.0;
/// Between the label and what is right of it.
const GAP: f32 = 26.0;
/// Room for the shadow and for springs that go too far.
pub const AIR: f32 = 44.0;
pub const WIDEST: f32 = 440.0;
/// Air between the edge of the screen and the pill.
const TOP: f32 = 10.0;

pub struct Pill {
    shown: Layer,
    drop: Spring,
    width: Spring,
    now: Option<Content>,
    before: Option<Content>,
    level: Spring,
}

struct Content {
    icon: &'static Icon,
    ink: Colour,
    label: String,
    note: String,
    level: bool,
    layer: Layer,
}

fn look(n: &Notice) -> (&'static Icon, Colour) {
    match n.kind.as_str() {
        "mode" => (match n.value { SILENT => &icons::MOON, TURBO => &icons::BOLT, _ => &icons::BALANCE }, WHITE),
        "display" => (&icons::SCREEN, WHITE),
        "keyboard" | "lighting" => (&icons::KEYBOARD, WHITE),
        "brightness" => (&icons::SUN, WHITE),
        "mic" if n.value != 0 => (&icons::MIC_OFF, RED),
        "mic" => (&icons::MIC, GREEN),
        "power" if n.value != 0 => (&icons::PLUG, GREEN),
        "power" => (&icons::BATTERY, WHITE),
        "low" => (&icons::BATTERY, ORANGE),
        "updates" => (&icons::DOWNLOAD, WHITE),
        "device" => (match n.value {
            1 => &icons::MOUSE,
            2 => &icons::KEYBOARD,
            3 => &icons::HEADPHONES,
            4 => &icons::GAMEPAD,
            _ => &icons::PLUG,
        }, WHITE),
        "skylight" => (&icons::LAYERS, WHITE),
        _ => (&icons::ALERT, RED),
    }
}

impl Pill {
    pub fn new() -> Self {
        Self {
            shown: Layer::new(false), drop: Spring::new(-1.0, 0.002), width: Spring::new(HEIGHT, 0.05),
            now: None, before: None, level: Spring::new(0.0, 0.001),
        }
    }

    pub fn show(&mut self, text: &Text, n: &Notice) {
        let (icon, ink) = look(n);
        let (label, note) = n.words();
        let (label, note, part) = (label.to_string(), note.to_string(), n.level());
        let same = |c: &Content| (c.icon as *const Icon, &c.label, &c.note) == (icon as *const Icon, &label, &note);
        if let Some(part) = part {
            // Only a level that is already there can move.
            if self.now.as_ref().is_some_and(|c| c.level) && self.shown.shown() {
                self.level.goal = part;
            } else {
                self.level.jump(part);
            }
        }
        if !self.now.as_ref().is_some_and(same) {
            let mut c = Content { icon, ink, label, note, level: part.is_some(), layer: Layer::new(false) };
            let width = c.width(text);
            if self.shown.shown() {
                if let Some(mut old) = self.now.take() {
                    old.layer.show(false, Some(SWAP));
                    self.before = Some(old);
                }
                c.layer.show(true, Some(SWAP));
                self.width.goal = width;
            } else {
                c.layer = Layer::new(true);
                self.before = None;
                self.width.jump(width);
            }
            self.now = Some(c);
        }
        self.shown.show(true, None);
        self.drop.goal = 0.0;
    }

    pub fn hide(&mut self) {
        self.shown.show(false, None);
        self.drop.goal = -1.0;
    }

    pub fn gone(&self) -> bool {
        self.shown.gone()
    }

    pub fn step(&mut self, t: f32) -> bool {
        let mut on = [self.shown.step(t), self.drop.step(t), self.width.step(t), self.level.step(t)].contains(&true);
        for c in [&mut self.now, &mut self.before].into_iter().flatten() {
            on |= c.layer.step(t);
        }
        if self.before.as_ref().is_some_and(|c| c.layer.gone()) {
            self.before = None;
        }
        on
    }

    /// Size of the window around it. It hangs from the top of the screen.
    pub fn size() -> Point {
        (WIDEST + 2.0 * AIR, TOP + HEIGHT + AIR)
    }

    pub fn area(&self) -> Rect {
        let zoom = self.shown.zoom();
        let r = rect((Self::size().0 - self.width.now) / 2.0, TOP + self.drop.now * 22.0, self.width.now, HEIGHT);
        r.zoom(zoom)
    }

    /// Where it stays once nothing moves.
    pub fn rest(&self) -> Rect {
        rect((Self::size().0 - self.width.goal) / 2.0, TOP, self.width.goal, HEIGHT)
    }

    pub fn draw(&self, p: &mut Painter, theme: &Theme, behind: Option<&Backdrop>) {
        let r = self.area();
        let mut m = theme.pane(behind.map_or(0.0, |b| b.light));
        (m.bezel, m.bend) = (15.0, 20.0);
        m.opacity = self.shown.opacity();
        p.pane(r, r.h / 2.0, &m, behind);
        for c in [&self.before, &self.now].into_iter().flatten() {
            c.draw(p, r, self.level.now, &self.shown);
        }
    }
}

/// How wide the label and the note get, when both do not fit. The label keeps its room for as
/// long as the note has some as well.
fn share(room: f32, label: f32, note: f32) -> (f32, f32) {
    if note <= 0.0 {
        return (label.min(room), 0.0);
    }
    let note = note.min((room - GAP - label).max(room * 0.4));
    (label.min(room - GAP - note), note)
}

impl Content {
    fn parts(&self, text: &Text) -> (f32, f32) {
        // Rounded up, or the last letter may not fit.
        let rest = if self.level { BAR } else { text.width(&self.note, NOTE).ceil() };
        (text.width(&self.label, LABEL).ceil(), rest)
    }

    fn width(&self, text: &Text) -> f32 {
        let (label, rest) = self.parts(text);
        let gap = if rest > 0.0 { GAP } else { 0.0 };
        (SIDE + ICON + 11.0 + label + gap + rest + SIDE + 3.0).min(WIDEST)
    }

    fn draw(&self, p: &mut Painter, pill: Rect, level: f32, shown: &Layer) {
        // Its own picture, because it is blurred while it comes and goes.
        let blur = self.layer.blur() + shown.blur();
        let zoom = self.layer.zoom() * shown.zoom();
        let own = self.width(p.text);
        let (w, h) = ((own * p.scale).ceil() as u32 + 2, (HEIGHT * p.scale).ceil() as u32 + 2);
        let Some(mut page) = Pixmap::new(w, h) else { return };
        let mut q = Painter::new(&mut page, p.text, p.scale, (0.0, 0.0));
        let middle = HEIGHT / 2.0;
        q.icon(self.icon, (SIDE + ICON / 2.0, middle), ICON, self.ink, 1.0);
        let x = SIDE + ICON + 11.0;
        let end = own - SIDE - 3.0;
        let (label, note) = self.parts(p.text);
        let (label, note) = share(end - x, label, note);
        q.write(&self.label, LABEL, rect(x, 0.0, label, HEIGHT), WHITE, 1.0);
        if self.level {
            let bar = rect(end - BAR, middle - 3.0, BAR, 6.0);
            q.fill(bar, 3.0, WHITE, 0.22);
            if level > 0.0 {
                q.fill(Rect { w: (BAR * level).max(6.0), ..bar }, 3.0, WHITE, 0.92);
            }
        } else {
            q.write(&self.note, NOTE, rect(end - note, 0.0, note, HEIGHT), WHITE, 0.52);
        }
        layer::soften(&mut page, blur * p.scale * 0.5);
        let (cx, cy) = pill.center();
        let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
        let mut at = (cx * p.scale - p.origin.0, cy * p.scale - p.origin.1);
        if zoom == 1.0 {
            // On whole pixels, or it would be blurred once more.
            at = ((at.0 - hw).round() + hw, (at.1 - hh).round() + hh);
        }
        layer::put(p.canvas, &page, at, zoom, self.layer.opacity() * shown.opacity() * p.alpha, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn notice(kind: &str, label: &str, value: u32) -> Notice {
        Notice { kind: kind.into(), label: label.into(), value }
    }
    #[test]
    fn it_comes_changes_and_goes() {
        let text = Text::new();
        let mut p = Pill::new();
        assert!(p.gone());
        p.show(&text, &notice("mode", "Silent", SILENT));
        while p.step(0.01) {}
        let first = p.area();
        assert_eq!((first.y, first.h), (TOP, HEIGHT));
        p.show(&text, &notice("brightness", "60%", 60));
        p.step(0.02);
        assert!(p.before.is_some(), "the old one fades");
        while p.step(0.01) {}
        assert!(p.before.is_none() && p.area().w != first.w);
        p.show(&text, &notice("brightness", "70%", 70));
        assert_eq!(p.level.goal, 0.7);
        p.hide();
        while p.step(0.01) {}
        assert!(p.gone());
    }
    #[test]
    fn a_label_and_its_note_never_meet() {
        assert_eq!(share(370.0, 60.0, 100.0), (60.0, 100.0), "both fit");
        assert_eq!(share(370.0, 60.0, 900.0), (60.0, 284.0), "the note is cut");
        assert_eq!(share(370.0, 900.0, 40.0), (304.0, 40.0), "the label is cut, not the level");
        assert_eq!(share(370.0, 900.0, 0.0), (370.0, 0.0));
        for (label, note) in [(900.0, 900.0), (300.0, 200.0), (344.0, 96.0)] {
            let (l, n) = share(370.0, label, note);
            assert!(l > 0.0 && n > 0.0 && l + GAP + n <= 370.01, "{l} {n}");
        }
    }
    #[test]
    fn long_messages_stay_inside() {
        let text = Text::new();
        let mut p = Pill::new();
        p.show(&text, &notice("error", &"Could not change that. ".repeat(20), 0));
        while p.step(0.01) {}
        assert_eq!(p.area().w, WIDEST);
    }
}
