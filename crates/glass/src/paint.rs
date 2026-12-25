//! Draws into a part of the canvas. Sizes are in DIPs, positions in those of the window.
use crate::glass::{self, Material};
use crate::icons::{self, Icon};
use crate::shape::Shape;
use crate::soft::{Backdrop, Colour};
use crate::text::{Style, Text};
use tiny_skia::{Color, Paint, Pixmap, Transform};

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
}

impl<'a> Painter<'a> {
    pub fn new(canvas: &'a mut Pixmap, text: &'a Text, scale: f32, origin: (f32, f32)) -> Self {
        Self { canvas, text, scale, origin, light: (-0.5, -0.866), alpha: 1.0, zoom: (1.0, (0.0, 0.0)), loose: false }
    }

    /// From DIPs of the window to pixels of the canvas.
    fn by(&self) -> Transform {
        let (z, (cx, cy)) = self.zoom;
        Transform::from_translate(-self.origin.0, -self.origin.1)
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
            glow: m.glow.map(|g| glass::Glow { at: (g.at.0 * s + t.tx, g.at.1 * s + t.ty), radius: g.radius * s, ..g }),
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
            return glass::gleam(self.canvas, &shape, &m, self.light);
        }
        // Light can come from outside when it bends the other way or is blurred.
        let more = m.bend.max(0.0) * 0.2 + blur * self.scale * 2.0 + 2.0;
        let behind = Backdrop::of(self.canvas, shape.bounds(more), blur * self.scale);
        glass::draw(self.canvas, Some(&behind), &shape, &m, self.light);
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

    pub fn icon(&mut self, icon: &Icon, at: (f32, f32), size: f32, c: Colour, alpha: f32) {
        if !self.sees(rect(at.0 - size / 2.0, at.1 - size / 2.0, size, size)) {
            return;
        }
        let by = self.by().pre_translate(at.0 - size / 2.0, at.1 - size / 2.0);
        icons::draw(&mut self.canvas.as_mut(), icon, size, &ink(c, alpha * self.alpha), by);
    }

    /// One line, vertically centred.
    pub fn write(&mut self, text: &str, s: Style, r: Rect, c: Colour, alpha: f32) {
        if !self.sees(r) {
            return;
        }
        let by = self.by();
        self.text.draw(&mut self.canvas.as_mut(), text, s, (r.x, r.y, r.w, r.h), &ink(c, alpha * self.alpha), by);
    }

    pub fn paragraph(&mut self, text: &str, s: Style, r: Rect, c: Colour, alpha: f32) {
        let by = self.by();
        self.text.wrap(&mut self.canvas.as_mut(), text, s, (r.x, r.y, r.w), &ink(c, alpha * self.alpha), by);
    }
}
