//! Text shaped with `rustybuzz` and filled as outlines. The bundled font is Inter;
//! other scripts come from the fonts of the system.
use crate::stamp::{Stamp, Stamps};
use crate::soft::Colour;
use rustybuzz::{Face, Feature, UnicodeBuffer, Variation};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{Path, PathBuilder, Pixmap, Transform};
use ttf_parser::{GlyphId, Tag};

static FONT: &[u8] = include_bytes!("../assets/ui.ttf");

/// Tried in this order for characters the bundled font lacks.
#[cfg(windows)]
const OTHERS: [&str; 9] = [
    "C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/LeelawUI.ttf", "C:/Windows/Fonts/seguisym.ttf",
    "C:/Windows/Fonts/msyh.ttc", "C:/Windows/Fonts/malgun.ttf", "C:/Windows/Fonts/YuGothM.ttc",
    "C:/Windows/Fonts/Nirmala.ttc", "C:/Windows/Fonts/Nirmala.ttf", "C:/Windows/Fonts/ebrima.ttf",
];
#[cfg(not(windows))]
const OTHERS: [&str; 9] = [
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/noto/NotoSansKhmer-Regular.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/khmeros/KhmerOS.ttf",
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    pub size: f32,
    pub weight: f32,
    pub align: Align,
}

pub const fn style(size: f32, weight: f32, align: Align) -> Style {
    Style { size, weight, align }
}

/// One shaped line, as an outline from the start of its baseline.
#[derive(Default)]
struct Line {
    path: Option<Path>,
    width: f32,
    stamps: Stamps<()>,
}

type Key = (String, u32, u32);

pub struct Text {
    main: Face<'static>,
    others: [OnceCell<Option<Face<'static>>>; OTHERS.len()],
    known: RefCell<HashMap<Key, Rc<Line>>>,
    /// Icons that were drawn before, by where their outline is and their size.
    pub(crate) icons: Stamps<(usize, usize, u32)>,
}

impl Default for Text {
    fn default() -> Self {
        Self::new()
    }
}

fn variations(s: Style) -> [Variation; 2] {
    [
        Variation { tag: Tag::from_bytes(b"wght"), value: s.weight },
        Variation { tag: Tag::from_bytes(b"opsz"), value: s.size.clamp(14.0, 32.0) },
    ]
}

impl Text {
    pub fn new() -> Self {
        let main = Face::from_slice(FONT, 0).expect("the bundled font is valid");
        Self { main, others: Default::default(), known: RefCell::default(), icons: Stamps::default() }
    }

    /// Opened by the first text that needs it. Only the parts in use take memory.
    fn other(&self, at: usize) -> Option<&Face<'static>> {
        let open = || {
            let file = std::fs::File::open(OTHERS[at]).ok()?;
            // SAFETY: fonts of the system are not changed while they are installed.
            let data: &'static memmap2::Mmap = Box::leak(Box::new(unsafe { memmap2::Mmap::map(&file) }.ok()?));
            Face::from_slice(data, 0)
        };
        self.others[at].get_or_init(open).as_ref()
    }

    /// 0 is the bundled font.
    fn face(&self, at: usize) -> &Face<'static> {
        at.checked_sub(1).and_then(|at| self.other(at)).unwrap_or(&self.main)
    }

    fn face_for(&self, c: char) -> usize {
        if c.is_ascii() || self.main.glyph_index(c).is_some() {
            return 0;
        }
        (0..OTHERS.len()).find(|i| self.other(*i).is_some_and(|f| f.glyph_index(c).is_some())).map_or(0, |i| i + 1)
    }

    /// Panels draw the same few lines again and again.
    fn shape(&self, text: &str, s: Style) -> Rc<Line> {
        let key = (text.to_owned(), s.size.to_bits(), s.weight.to_bits());
        if let Some(line) = self.known.borrow().get(&key) {
            return line.clone();
        }
        let line = Rc::new(self.outline(text, s));
        let mut all = self.known.borrow_mut();
        if all.len() >= 400 {
            all.clear();
        }
        all.insert(key, line.clone());
        line
    }

    fn outline(&self, text: &str, s: Style) -> Line {
        let mut out = PathBuilder::new();
        let mut width = 0.0;
        // Equal-width digits keep readings from jittering.
        let digits = [Feature::new(Tag::from_bytes(b"tnum"), 1, ..)];
        let number = text.starts_with(|c: char| c.is_ascii_digit());
        let mut pieces: Vec<(usize, usize, usize)> = vec![];
        for (from, c) in text.char_indices() {
            let to = from + c.len_utf8();
            let joins = c == ' ' || matches!(c, '\u{200c}' | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{300}'..='\u{36f}');
            let face = match pieces.last() {
                Some(last) if joins => last.0,
                _ => self.face_for(c),
            };
            match pieces.last_mut() {
                Some(last) if last.0 == face => last.2 = to,
                _ => pieces.push((face, from, to)),
            }
        }
        for (at, from, to) in pieces {
            let mut face = self.face(at).clone();
            face.set_variations(&variations(s));
            let scale = s.size / face.units_per_em() as f32;
            let mut buffer = UnicodeBuffer::new();
            buffer.push_str(&text[from..to]);
            buffer.guess_segment_properties();
            let shaped = rustybuzz::shape(&face, if number { &digits } else { &[] }, buffer);
            for (g, p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
                let at = (width + p.x_offset as f32 * scale, -p.y_offset as f32 * scale);
                face.outline_glyph(GlyphId(g.glyph_id as u16), &mut Outline { out: &mut out, at, scale });
                width += p.x_advance as f32 * scale;
            }
        }
        Line { path: out.finish(), width, stamps: Stamps::default() }
    }

    /// Ascent and full height of a line.
    fn metrics(&self, s: Style) -> (f32, f32) {
        let scale = s.size / self.main.units_per_em() as f32;
        let ascent = self.main.ascender() as f32 * scale;
        (ascent, ascent + (self.main.line_gap() as f32 - self.main.descender() as f32) * scale)
    }

    pub fn width(&self, text: &str, s: Style) -> f32 {
        self.shape(text, s).width
    }

    /// `text`, cut with an ellipsis if it is wider than `width`.
    fn trimmed(&self, text: &str, s: Style, width: f32) -> Rc<Line> {
        let whole = self.shape(text, s);
        if whole.width <= width + 0.5 {
            return whole;
        }
        let cuts: Vec<usize> = text.char_indices().map(|c| c.0).collect();
        let cut = |n: usize| self.shape(&format!("{}\u{2026}", text[..cuts[n]].trim_end()), s);
        let (mut low, mut high) = (0, cuts.len().saturating_sub(1));
        while low < high {
            let mid = (low + high).div_ceil(2);
            if cut(mid).width <= width { low = mid } else { high = mid - 1 }
        }
        cut(low)
    }

    /// Breaks `text` into the lines it takes at this width.
    pub fn lines<'a>(&self, text: &'a str, s: Style, width: f32) -> Vec<&'a str> {
        let mut lines = vec![];
        for part in text.split('\n') {
            let (mut start, mut end) = (0, 0);
            for (i, _) in part.match_indices(' ').chain([(part.len(), "")]) {
                if end > start && self.width(&part[start..i], s) > width {
                    lines.push(&part[start..end]);
                    start = end + 1;
                }
                end = i;
            }
            lines.push(&part[start.min(part.len())..]);
        }
        lines
    }

    pub fn height(&self, text: &str, s: Style, width: f32) -> f32 {
        self.lines(text, s, width).len() as f32 * self.metrics(s).1
    }

    fn begin(line: &Line, s: Style, width: f32) -> f32 {
        match s.align {
            Align::Left => 0.0,
            Align::Center => (width - line.width) / 2.0,
            Align::Right => width - line.width,
        }
    }

    /// Fills one line. `(x, y)` is the start of its baseline.
    fn paint(on: &mut Pixmap, line: &Line, (x, y): (f32, f32), (c, alpha): (Colour, f32), by: Transform) {
        if let Some(path) = &line.path {
            line.stamps.put(on, (), by.pre_translate(x, y), c, alpha, |by| Stamp::filled(path, by));
        }
    }

    /// One line, vertically centred in the box `(x, y, width, height)`.
    pub fn draw(&self, on: &mut Pixmap, text: &str, s: Style, (x, y, w, h): (f32, f32, f32, f32), ink: (Colour, f32), by: Transform) {
        if w <= 0.0 || text.is_empty() {
            return;
        }
        let line = self.trimmed(text, s, w);
        let (ascent, height) = self.metrics(s);
        Self::paint(on, &line, (x + Self::begin(&line, s, w), y + (h - height) / 2.0 + ascent), ink, by);
    }

    /// Over several lines from the top of the box.
    pub fn wrap(&self, on: &mut Pixmap, text: &str, s: Style, (x, y, w): (f32, f32, f32), ink: (Colour, f32), by: Transform) {
        let (ascent, height) = self.metrics(s);
        for (i, text) in self.lines(text, s, w).into_iter().enumerate() {
            let line = self.shape(text, s);
            Self::paint(on, &line, (x + Self::begin(&line, s, w), y + ascent + i as f32 * height), ink, by);
        }
    }
}

/// Collects outlines of glyphs, which have their up the other way round.
struct Outline<'a> {
    out: &'a mut PathBuilder,
    at: (f32, f32),
    scale: f32,
}

impl Outline<'_> {
    fn to(&self, x: f32, y: f32) -> (f32, f32) {
        (self.at.0 + x * self.scale, self.at.1 - y * self.scale)
    }
}

impl ttf_parser::OutlineBuilder for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let a = self.to(x, y);
        self.out.move_to(a.0, a.1);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let a = self.to(x, y);
        self.out.line_to(a.0, a.1);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b) = (self.to(x1, y1), self.to(x, y));
        self.out.quad_to(a.0, a.1, b.0, b.1);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c) = (self.to(x1, y1), self.to(x2, y2), self.to(x, y));
        self.out.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
    }
    fn close(&mut self) {
        self.out.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measures_wraps_and_trims() {
        let t = Text::new();
        let s = style(14.0, 500.0, Align::Left);
        let words = "one two three four five six seven eight nine ten";
        assert!(t.width(words, s) > 200.0);
        let lines = t.lines(words, s, 100.0);
        assert!(lines.len() >= 3 && lines.iter().all(|l| t.width(l, s) <= 100.0));
        assert_eq!(lines.join(" "), words);
        assert_eq!(t.lines("a\nb", s, 400.0), ["a", "b"]);
        assert!(t.trimmed(words, s, 90.0).width <= 90.0);
        assert!(t.width("Island", style(20.0, 800.0, Align::Left)) > t.width("Island", style(20.0, 300.0, Align::Left)));
    }
    #[test]
    fn readings_do_not_jitter() {
        let t = Text::new();
        let s = style(18.0, 600.0, Align::Left);
        assert_eq!(t.width("1,111", s), t.width("8,888", s));
    }
}
