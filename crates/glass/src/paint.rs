//! Draws into a part of the canvas. Sizes are in DIPs, positions in those of the window.
use crate::glass::{self, Material};
use crate::icons::{self, Icon};
use crate::layer::{self, Layer};
use crate::shape::Shape;
use crate::soft::{Backdrop, Colour};
use crate::stamp::Stamp;
use crate::text::{Style, Text};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder, Pixmap, Point, SpreadMode, Stroke,
    StrokeDash, Transform,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn holds(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn touches(&self, o: &Self) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    /// `more` on every side.
    pub fn grow(&self, more: f32) -> Self {
        self.stretch(more, more)
    }
    pub fn stretch(&self, wide: f32, tall: f32) -> Self {
        rect(self.x - wide, self.y - tall, self.w + 2.0 * wide, self.h + 2.0 * tall)
    }
    pub fn zoom(&self, by: f32) -> Self {
        self.stretch(self.w * (by - 1.0) / 2.0, self.h * (by - 1.0) / 2.0)
    }
    pub fn shift(&self, x: f32, y: f32) -> Self {
        rect(self.x + x, self.y + y, self.w, self.h)
    }
    pub fn join(&self, o: &Self) -> Self {
        if self.w <= 0.0 || self.h <= 0.0 {
            return *o;
        }
        if o.w <= 0.0 || o.h <= 0.0 {
            return *self;
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        rect(x, y, (self.x + self.w).max(o.x + o.w) - x, (self.y + self.h).max(o.y + o.h) - y)
    }
}

pub const WHITE: Colour = [1.0; 3];

/// Colour of a pane of plain colour, or of text.
pub fn ink(c: Colour, alpha: f32) -> Paint<'static> {
    let mut p = Paint { anti_alias: true, ..Default::default() };
    let one = |v: f32| v.clamp(0.0, 1.0);
    p.set_color(Color::from_rgba(one(c[0]), one(c[1]), one(c[2]), one(alpha)).unwrap_or(Color::TRANSPARENT));
    p
}

/// A part of a canvas as it was.
pub struct Kept {
    at: (usize, usize),
    wide: usize,
    pixels: Vec<[u8; 4]>,
}

fn through(points: &[(f32, f32)], close: bool) -> Option<Path> {
    let mut path = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    path.move_to(first.0, first.1);
    rest.iter().for_each(|p| path.line_to(p.0, p.1));
    if close {
        path.close();
    }
    path.finish()
}

pub struct Painter<'a> {
    pub canvas: &'a mut Pixmap,
    pub text: &'a Text,
    pub scale: f32,
    /// Pixel of the window at the top left of the canvas.
    pub origin: (f32, f32),
    /// Where the light comes from.
    pub light: (f32, f32),
    /// Fades everything drawn from now on.
    pub alpha: f32,
    /// Makes everything drawn from now on larger, around a point.
    pub zoom: (f32, (f32, f32)),
    /// The canvas is empty and is put on a pane later.
    pub loose: bool,
    /// Something was drawn that would bend or blur what lies under it, and could not.
    pub bent: bool,
    /// Moves everything drawn from now on down by a part of a pixel.
    pub nudge: f32,
}

impl<'a> Painter<'a> {
    pub fn new(canvas: &'a mut Pixmap, text: &'a Text, scale: f32, origin: (f32, f32)) -> Self {
        Self { canvas, text, scale, origin, light: (-0.5, -0.866), alpha: 1.0, zoom: (1.0, (0.0, 0.0)), loose: false, bent: false, nudge: 0.0 }
    }

    /// From DIPs of the window to pixels of the canvas.
    fn by(&self) -> Transform {
        let (z, (cx, cy)) = self.zoom;
        Transform::from_translate(-self.origin.0, self.nudge - self.origin.1)
            .pre_scale(self.scale, self.scale)
            .pre_translate(cx * (1.0 - z), cy * (1.0 - z))
            .pre_scale(z, z)
    }

    /// False when nothing of `r` is on the canvas, as when only a part is drawn again.
    pub fn sees(&self, r: Rect) -> bool {
        let t = self.by();
        let (x, y) = (r.x * t.sx + t.tx, r.y * t.sy + t.ty);
        x < self.canvas.width() as f32 && y < self.canvas.height() as f32 && x + r.w * t.sx > 0.0 && y + r.h * t.sy > 0.0
    }

    pub fn shape(&self, r: Rect, radius: f32) -> Shape {
        let t = self.by();
        Shape::new((r.x * t.sx + t.tx, r.y * t.sy + t.ty, r.w * t.sx, r.h * t.sy), radius * t.sx)
    }

    /// `m` in DIPs, as well as the place of its glow.
    fn pixels(&self, m: &Material) -> Material {
        let t = self.by();
        let s = t.sx;
        Material {
            bezel: (m.bezel * s).max(1.0), bend: m.bend * s, pen: m.pen * s, opacity: m.opacity * self.alpha,
            glow: m.glow.filter(|g| g.strength > 0.001).map(|g| glass::Glow { at: (g.at.0 * s + t.tx, g.at.1 * s + t.ty), radius: g.radius * s, ..g }),
            shadow: m.shadow.map(|g| glass::Shadow { down: g.down * s, soft: g.soft * s, ..g }),
            ..*m
        }
    }

    /// Glass in front of the desktop.
    pub fn pane(&mut self, r: Rect, radius: f32, m: &Material, behind: Option<&Backdrop>) {
        let (shape, m) = (self.shape(r, radius), self.pixels(m));
        glass::draw(self.canvas, behind, &shape, &m, self.light);
    }

    /// Glass in front of what was drawn so far. `blur` is in DIPs.
    pub fn lens(&mut self, r: Rect, radius: f32, m: &Material, blur: f32) {
        if m.opacity <= 0.0 || !self.sees(r.grow(m.shadow.map_or(1.0, |s| s.soft * 2.6 + s.down.abs() + 1.0))) {
            return;
        }
        let (shape, m) = (self.shape(r, radius), self.pixels(m));
        if self.loose {
            self.bent |= m.zoom != 1.0 || blur > 0.0;
            return glass::gleam(self.canvas, &shape, &m, self.light);
        }
        // Light can come from outside when it bends the other way or is blurred.
        let more = m.bend.max(0.0) * 0.2 + blur * self.scale * 2.0 + 2.0;
        let behind = Backdrop::of(self.canvas, shape.bounds(more), blur * self.scale);
        glass::draw_over(self.canvas, &behind, &shape, &m, self.light);
    }

    /// Plain colour.
    pub fn fill(&mut self, r: Rect, radius: f32, c: Colour, alpha: f32) {
        if alpha <= 0.0 || !self.sees(r.grow(1.0)) {
            return;
        }
        let shape = self.shape(r, radius);
        let m = Material { tint: c, cover: 1.0, opacity: alpha * self.alpha, ..Default::default() };
        glass::draw(self.canvas, None, &shape, &m, self.light);
    }

    /// A capsule with every colour, from red to red. It starts and ends `inset` from the edges.
    pub fn rainbow(&mut self, r: Rect, inset: f32) {
        let steps = [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 0.0, 0.0]];
        let alpha = self.alpha;
        let stop = |(i, c): (usize, [f32; 3])| {
            GradientStop::new(i as f32 / 6.0, Color::from_rgba(c[0], c[1], c[2], alpha).unwrap_or(Color::TRANSPARENT))
        };
        let (y, half) = (r.center().1, r.h / 2.0);
        let (from, to) = (Point::from_xy(r.x + inset, y), Point::from_xy(r.x + r.w - inset, y));
        let stops = steps.into_iter().enumerate().map(stop).collect();
        let Some(shader) = LinearGradient::new(from, to, stops, SpreadMode::Pad, Transform::identity()) else { return };
        let paint = Paint { shader, anti_alias: true, ..Default::default() };
        let pen = Stroke { width: r.h, line_cap: LineCap::Round, ..Default::default() };
        if let Some(line) = through(&[(r.x + half, y), (r.x + r.w - half, y)], false) {
            self.canvas.stroke_path(&line, &paint, &pen, self.by(), None);
        }
    }

    /// Around whatever the keyboard is on.
    pub fn ring(&mut self, r: Rect, radius: f32, c: Colour, alpha: f32) {
        if self.sees(r.grow(3.0)) {
            let shape = self.shape(r.grow(1.5), radius + 1.5);
            glass::outline(self.canvas, &shape, 2.0 * self.by().sx, c, alpha * self.alpha);
        }
    }

    /// Eight strokes that take turns, for something that is on its way. `time` is in seconds.
    pub fn spinner(&mut self, at: (f32, f32), size: f32, time: f32, alpha: f32) {
        self.spinner_of(at, size, time, WHITE, alpha);
    }

    pub fn spinner_of(&mut self, (x, y): (f32, f32), size: f32, time: f32, c: Colour, alpha: f32) {
        if !self.sees(rect(x - size / 2.0, y - size / 2.0, size, size)) {
            return;
        }
        let pen = Stroke { width: size * 0.13, line_cap: LineCap::Round, ..Default::default() };
        for i in 0..8 {
            let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let mut line = PathBuilder::new();
            line.move_to(x + sin * size * 0.24, y - cos * size * 0.24);
            line.line_to(x + sin * size * 0.43, y - cos * size * 0.43);
            let ago = (time * 1.25 - i as f32 / 8.0).rem_euclid(1.0);
            let ink = ink(c, alpha * self.alpha * (1.0 - ago * 0.78));
            if let Some(line) = line.finish() {
                self.canvas.stroke_path(&line, &ink, &pen, self.by(), None);
            }
        }
    }

    /// A line through points with round corners, in parts of `dash` if there is one.
    pub fn line(&mut self, points: &[(f32, f32)], wide: f32, dash: Option<f32>, c: Colour, alpha: f32) {
        let Some(path) = through(points, false) else { return };
        let pen = Stroke {
            width: wide, line_cap: LineCap::Round, line_join: LineJoin::Round,
            dash: dash.and_then(|d| StrokeDash::new(vec![d, d + wide], 0.0)), ..Default::default()
        };
        self.canvas.stroke_path(&path, &ink(c, alpha * self.alpha), &pen, self.by(), None);
    }

    /// Everything inside a line through points.
    pub fn inside(&mut self, points: &[(f32, f32)], c: Colour, alpha: f32) {
        if let Some(path) = through(points, true) {
            self.canvas.fill_path(&path, &ink(c, alpha * self.alpha), FillRule::Winding, self.by(), None);
        }
    }

    /// Remembers a part of what was drawn so far, for `fade`.
    pub fn keep(&self, r: Rect) -> Kept {
        let t = self.by();
        let (w, h) = (self.canvas.width() as f32, self.canvas.height() as f32);
        let at = |v: f32, s: f32, t: f32, most: f32| (v * s + t).clamp(0.0, most) as usize;
        let (left, right) = (at(r.x, t.sx, t.tx, w), at(r.x + r.w, t.sx, t.tx, w));
        let (top, bottom) = (at(r.y, t.sy, t.ty, h), at(r.y + r.h, t.sy, t.ty, h));
        let all: &[[u8; 4]] = self.canvas.data().as_chunks().0;
        let rows = (top..bottom).flat_map(|y| &all[y * w as usize + left..y * w as usize + right]);
        Kept { at: (left, top), wide: right - left, pixels: rows.copied().collect() }
    }

    /// Brings back what was kept, all of it from `solid` on and nothing from `clear` on.
    pub fn fade(&mut self, kept: Kept, solid: f32, clear: f32, strength: f32) {
        if kept.wide == 0 {
            return;
        }
        let (t, w) = (self.by(), self.canvas.width() as usize);
        let all: &mut [[u8; 4]] = self.canvas.data_mut().as_chunks_mut().0;
        for (n, row) in kept.pixels.chunks_exact(kept.wide).enumerate() {
            let y = (kept.at.1 + n) as f32 + 0.5;
            let part = (((y - t.ty) / t.sy - clear) / (solid - clear)).clamp(0.0, 1.0);
            // Slow at both ends.
            let on = if part >= 1.0 { 256 } else { (part * part * (3.0 - 2.0 * part) * strength.clamp(0.0, 1.0) * 256.0) as u32 };
            if on == 0 {
                continue;
            }
            let start = (kept.at.1 + n) * w + kept.at.0;
            for (to, from) in all[start..start + kept.wide].iter_mut().zip(row) {
                *to = std::array::from_fn(|i| ((from[i] as u32 * on + to[i] as u32 * (256 - on) + 128) >> 8) as u8);
            }
        }
    }

    /// Draws something that comes or goes: blurred, smaller and fainter.
    pub fn layer(&mut self, area: Rect, layer: &Layer, draw: impl FnOnce(&mut Painter)) {
        if self.sees(area) {
            self.put(area, layer, area.center(), None, draw);
        }
    }

    /// The same inside a card that is still growing into `area`: it goes along and never sticks out.
    pub fn layer_in(&mut self, area: Rect, card: Rect, radius: f32, layer: &Layer, draw: impl FnOnce(&mut Painter)) {
        if self.sees(card) {
            let shape = (card != area).then(|| self.shape(card, radius));
            self.put(area, layer, card.center(), shape, draw);
        }
    }

    fn put(&mut self, area: Rect, layer: &Layer, middle: (f32, f32), within: Option<Shape>, draw: impl FnOnce(&mut Painter)) {
        if layer.opacity() <= 0.0 {
            return;
        }
        if layer.opacity() >= 1.0 && layer.zoom() == 1.0 && within.is_none() {
            return draw(self);
        }
        let t = self.by();
        let (w, h) = ((area.w * t.sx).ceil() as u32 + 1, (area.h * t.sy).ceil() as u32 + 1);
        let Some(mut page) = Pixmap::new(w, h) else { return };
        let mut p = Painter::new(&mut page, self.text, t.sx, (area.x * t.sx, area.y * t.sx));
        (p.light, p.loose) = (self.light, true);
        draw(&mut p);
        self.bent |= p.bent;
        let soft = layer::softened(&page, layer.blur() * t.sx * 0.6);
        let (soft, less) = soft.as_ref().map_or((&page, 1.0), |s| (&s.0, s.1));
        // The page is a little larger than the area, to the right and below.
        let corner = (middle.0 - area.w / 2.0, middle.1 - area.h / 2.0);
        let middle = (corner.0 * t.sx + t.tx + w as f32 / 2.0, corner.1 * t.sy + t.ty + h as f32 / 2.0);
        layer::put(self.canvas, soft, middle, layer.zoom() * less, layer.opacity() * self.alpha, within.as_ref());
    }

    pub fn icon(&mut self, icon: &Icon, at: (f32, f32), size: f32, c: Colour, alpha: f32) {
        if !self.sees(rect(at.0 - size / 2.0, at.1 - size / 2.0, size, size)) {
            return;
        }
        let by = self.by().pre_translate(at.0 - size / 2.0, at.1 - size / 2.0);
        let make = |by| Stamp::drawn(size, by, |on, by| icons::draw(&mut on.as_mut(), icon, size, &ink(WHITE, 1.0), by));
        self.text.icons.put(self.canvas, icon.key(size), by, c, alpha * self.alpha, make);
    }

    /// One line, vertically centred.
    pub fn write(&mut self, text: &str, s: Style, r: Rect, c: Colour, alpha: f32) {
        if !self.sees(r) {
            return;
        }
        let by = self.by();
        self.text.draw(self.canvas, text, s, (r.x, r.y, r.w, r.h), (c, alpha * self.alpha), by);
    }

    pub fn paragraph(&mut self, text: &str, s: Style, r: Rect, c: Colour, alpha: f32) {
        let by = self.by();
        self.text.wrap(self.canvas, text, s, (r.x, r.y, r.w), (c, alpha * self.alpha), by);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_kept_comes_back_softly() {
        let (mut page, text) = (Pixmap::new(20, 100).unwrap(), Text::new());
        page.fill(Color::from_rgba8(200, 0, 0, 255));
        // The canvas is the lower part of a window.
        let mut p = Painter::new(&mut page, &text, 2.0, (0.0, 20.0));
        let kept = p.keep(rect(0.0, 0.0, 10.0, 30.0));
        p.fill(rect(0.0, 0.0, 10.0, 60.0), 0.0, [0.0, 1.0, 0.0], 1.0);
        p.fade(kept, 20.0, 30.0, 1.0);
        let red = |y: f32| p.canvas.pixel(10, (y * 2.0) as u32 - 20).unwrap().red();
        assert_eq!((red(12.0), red(19.5)), (200, 200));
        assert!((60..140).contains(&red(25.0)), "{}", red(25.0));
        assert_eq!(red(31.0), 0);
    }
}
