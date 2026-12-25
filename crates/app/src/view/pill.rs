//! Says for a moment what a key just did, at the top of the screen.
use armourless_core::event::Notice;
use armourless_core::state::{SILENT, TURBO};
use armourless_glass::controls::Point;
use armourless_glass::icons::{self, Icon};
use armourless_glass::layer::{self, Layer};
use armourless_glass::motion::{Spring, SWAP};
use armourless_glass::paint::{rect, WHITE};
use armourless_glass::text::{style, Align, Style, Text};
use armourless_glass::theme::{GREEN, ORANGE, RED};
use armourless_glass::{Backdrop, Colour, Painter, Pixmap, Rect, Theme};

const HEIGHT: f32 = 46.0;
const SIDE: f32 = 17.0;
const ICON: f32 = 21.0;
const LABEL: Style = style(14.5, 620.0, Align::Left);
const NOTE: Style = style(13.0, 480.0, Align::Right);
const BAR: f32 = 96.0;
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

fn look(n: &Notice) -> (&'static Icon, Colour, &'static str) {
    match n.kind.as_str() {
        "mode" => (match n.value { SILENT => &icons::MOON, TURBO => &icons::BOLT, _ => &icons::BALANCE }, WHITE, "Mode"),
        "display" => (&icons::SCREEN, WHITE, "Refresh rate"),
        "keyboard" => (&icons::KEYBOARD, WHITE, "Keyboard"),
        "lighting" => (&icons::KEYBOARD, WHITE, "Lighting"),
        "brightness" => (&icons::SUN, WHITE, "Brightness"),
        "mic" if n.value != 0 => (&icons::MIC_OFF, RED, "Microphone"),
        "mic" => (&icons::MIC, GREEN, "Microphone"),
        "power" if n.value != 0 => (&icons::PLUG, GREEN, "Power"),
        "power" => (&icons::BATTERY, WHITE, "Power"),
        "low" => (&icons::BATTERY, ORANGE, "Battery"),
        "updates" => (&icons::DOWNLOAD, WHITE, "Updates"),
        _ => (&icons::ALERT, RED, ""),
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
        let (icon, ink, note) = look(n);
        let (label, note) = match n.label.split_once(" \u{b7} ") {
            Some((label, rest)) => (label.into(), rest.into()),
            None => (n.label.clone(), note.to_string()),
        };
        let part = match n.kind.as_str() {
            "brightness" => Some(n.value as f32 / 100.0),
            "keyboard" => Some(n.value as f32 / 3.0),
            _ => None,
        };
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

impl Content {
    fn width(&self, text: &Text) -> f32 {
        let label = text.width(&self.label, LABEL);
        let rest = if self.level { BAR } else { text.width(&self.note, NOTE) };
        let gap = if rest > 0.0 { 26.0 } else { 0.0 };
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
        q.write(&self.label, LABEL, rect(x, 0.0, end - x, HEIGHT), WHITE, 1.0);
        if self.level {
            let bar = rect(end - BAR, middle - 3.0, BAR, 6.0);
            q.fill(bar, 3.0, WHITE, 0.22);
            if level > 0.0 {
                q.fill(Rect { w: (BAR * level).max(6.0), ..bar }, 3.0, WHITE, 0.92);
            }
        } else {
            q.write(&self.note, NOTE, rect(x, 0.0, end - x, HEIGHT), WHITE, 0.52);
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
    fn long_messages_stay_inside() {
        let text = Text::new();
        let mut p = Pill::new();
        p.show(&text, &notice("error", &"Could not change that. ".repeat(20), 0));
        while p.step(0.01) {}
        assert_eq!(p.area().w, WIDEST);
    }
}
