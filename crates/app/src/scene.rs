//! Turns views into pictures for a window, and only the parts that changed.
use crate::view::panel::AIR;
use crate::view::pill::Pill;
use armourless_glass::controls::Point;
use armourless_glass::layer::{self, Layer};
use armourless_glass::text::Text;
use armourless_glass::paint::rect;
use armourless_glass::theme::{BLUR, CORNER};
use armourless_glass::{Backdrop, Painter, Pixmap, Rect, Theme};

/// A new part of a window, in pixels from its top left.
pub struct Patch {
    pub page: Pixmap,
    pub at: (i32, i32),
}

/// What is behind a window: opaque RGBA of exactly its size in pixels.
pub type Behind = (Vec<[u8; 4]>, (usize, usize));

/// Left, top, right and bottom in pixels.
pub type Area = (i32, i32, i32, i32);

/// Size in pixels of a window of `size` DIPs.
pub fn pixels(size: Point, scale: f32) -> (u32, u32) {
    ((size.0 * scale).ceil() as u32, (size.1 * scale).ceil() as u32)
}

fn backdrop(b: Option<Behind>, scale: f32) -> Option<Backdrop> {
    b.map(|(pixels, size)| Backdrop::new(pixels, size, (0.0, 0.0), BLUR * scale))
}

/// Something that lies on a pane of glass of its own.
pub trait View {
    /// The pane, without the air around it.
    fn body(&self) -> Rect;
    /// Where it grows out of.
    fn corner(&self) -> Point;
    /// Something behind it changed there.
    fn touch(&mut self, area: Rect);
    /// Areas that changed since the last time. No control is only partly in one.
    fn take_dirty(&mut self) -> Vec<Rect>;
    /// Moves on by `t` seconds. True while something moves.
    fn step(&mut self, t: f32) -> bool;
    fn draw(&self, p: &mut Painter, theme: &Theme);

    fn whole(&self) -> Rect {
        self.body().grow(AIR)
    }
    fn size(&self) -> Point {
        let r = self.whole();
        (r.w, r.h)
    }
    fn draw_pane(&self, p: &mut Painter, theme: &Theme, light: f32, behind: Option<&Backdrop>) {
        let r = self.body();
        p.pane(rect(0.0, 0.0, r.w, r.h), CORNER, &theme.pane(light), behind);
    }
}

pub struct Scene<V> {
    pub view: V,
    pub scale: f32,
    theme: Theme,
    shown: Layer,
    behind: Option<Backdrop>,
    /// How bright it is behind. It stays the same through small changes.
    light: f32,
    /// The glass, drawn once for as long as nothing behind it changes.
    pane: Option<Pixmap>,
    /// Everything on the glass, while it opens or closes.
    content: Option<Pixmap>,
    all: bool,
}

impl<V: View> Scene<V> {
    pub fn new(view: V, theme: Theme, scale: f32) -> Self {
        Self { view, scale, theme, shown: Layer::new(false), behind: None, light: 0.0, pane: None, content: None, all: true }
    }

    /// `changed` is the only part that is different from before, in pixels, if that is known.
    pub fn look(&mut self, text: &Text, behind: Option<Behind>, changed: Option<Area>) {
        self.behind = backdrop(behind, self.scale);
        let light = self.behind.as_ref().map_or(0.0, |b| b.light);
        let same = (light - self.light).abs() < 0.02;
        let (Some(pane), Some(changed), true) = (&mut self.pane, changed, same) else {
            if !same {
                self.light = light;
            }
            self.pane = None;
            self.all = true;
            return;
        };
        // Light from there is spread and bent this far.
        let far = ((BLUR * 2.6 + 32.0) * self.scale) as i32;
        let (w, h) = (pane.width() as i32, pane.height() as i32);
        let (left, top) = ((changed.0 - far).clamp(0, w), (changed.1 - far).clamp(0, h));
        let (right, bottom) = ((changed.2 + far).clamp(left, w), (changed.3 + far).clamp(top, h));
        let Some(mut part) = Pixmap::new((right - left) as u32, (bottom - top) as u32) else { return };
        let air = AIR * self.scale;
        let mut p = Painter::new(&mut part, text, self.scale, (left as f32 - air, top as f32 - air));
        if let Some(b) = &mut self.behind {
            b.place((-left as f32, -top as f32));
        }
        self.view.draw_pane(&mut p, &self.theme, self.light, self.behind.as_ref());
        if let Some(b) = &mut self.behind {
            b.place((0.0, 0.0));
        }
        let wide = (right - left) as usize * 4;
        for (y, row) in part.data().chunks_exact(wide).enumerate() {
            let start = ((top as usize + y) * w as usize + left as usize) * 4;
            pane.data_mut()[start..start + wide].copy_from_slice(row);
        }
        let dip = |v: i32| v as f32 / self.scale;
        self.view.touch(Rect { x: dip(left) - AIR, y: dip(top) - AIR, w: dip(right - left), h: dip(bottom - top) });
    }
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.pane = None;
        self.content = None;
        self.all = true;
    }
    pub fn show(&mut self, on: bool) {
        self.shown.show(on, None);
    }
    pub fn gone(&self) -> bool {
        self.shown.gone()
    }
    pub fn step(&mut self, t: f32) -> bool {
        let opening = self.shown.step(t);
        self.view.step(t) || opening
    }

    pub fn frame(&mut self, text: &Text) -> Vec<Patch> {
        let (w, h) = pixels(self.view.size(), self.scale);
        let origin = (-AIR * self.scale, -AIR * self.scale);
        let still = self.shown.opacity() >= 1.0 && self.shown.zoom() == 1.0;
        if !still {
            self.all = true;
            if !self.view.take_dirty().is_empty() {
                self.content = None;
            }
            return self.opening(text, (w, h), origin).into_iter().collect();
        }
        self.content = None;
        let mut dirty = self.view.take_dirty();
        if std::mem::take(&mut self.all) {
            dirty = vec![self.view.whole()];
        }
        if dirty.is_empty() {
            return vec![];
        }
        let pane = self.pane.take().or_else(|| {
            let mut pane = Pixmap::new(w, h)?;
            self.view.draw_pane(&mut Painter::new(&mut pane, text, self.scale, origin), &self.theme, self.light, self.behind.as_ref());
            Some(pane)
        });
        let Some(pane) = pane else { return vec![] };
        let draw = |area| {
            let (at, mut page) = cut(&pane, area, self.scale, origin)?;
            let origin = (origin.0 + at.0 as f32, origin.1 + at.1 as f32);
            self.view.draw(&mut Painter::new(&mut page, text, self.scale, origin), &self.theme);
            Some(Patch { page, at })
        };
        let all = dirty.into_iter().filter_map(draw).collect();
        self.pane = Some(pane);
        all
    }

    /// Grows out of its corner while what is on it sharpens.
    fn opening(&mut self, text: &Text, (w, h): (u32, u32), origin: Point) -> Option<Patch> {
        if self.content.is_none() {
            let mut content = Pixmap::new(w, h)?;
            let mut p = Painter::new(&mut content, text, self.scale, origin);
            p.loose = true;
            self.view.draw(&mut p, &self.theme);
            self.content = Some(content);
        }
        let (zoom, scale) = (self.shown.zoom(), self.scale);
        let corner = self.view.corner();
        let mut page = Pixmap::new(w, h)?;
        let mut p = Painter::new(&mut page, text, scale, origin);
        p.zoom = (zoom, corner);
        p.alpha = self.shown.opacity();
        self.view.draw_pane(&mut p, &self.theme, self.light, self.behind.as_ref());
        let content = self.content.as_ref()?;
        let soft = layer::softened(content, self.shown.blur() * scale * 0.6);
        let (soft, less) = soft.as_ref().map_or((content, 1.0), |s| (&s.0, s.1));
        let middle = |size: u32, corner: f32, from: f32| (corner * scale - from) * (1.0 - zoom) + size as f32 / 2.0 * zoom;
        let at = (middle(w, corner.0, origin.0), middle(h, corner.1, origin.1));
        layer::put(&mut page, soft, at, zoom * less, self.shown.opacity(), None);
        Some(Patch { page, at: (0, 0) })
    }
}

/// The part of a picture that `area` covers, in whole pixels.
fn cut(from: &Pixmap, area: Rect, scale: f32, origin: Point) -> Option<((i32, i32), Pixmap)> {
    let (w, h) = (from.width() as i32, from.height() as i32);
    let left = ((area.x * scale - origin.0).floor() as i32).clamp(0, w);
    let top = ((area.y * scale - origin.1).floor() as i32).clamp(0, h);
    let right = (((area.x + area.w) * scale - origin.0).ceil() as i32).clamp(left, w);
    let bottom = (((area.y + area.h) * scale - origin.1).ceil() as i32).clamp(top, h);
    let mut page = Pixmap::new((right - left) as u32, (bottom - top) as u32)?;
    let wide = (right - left) as usize * 4;
    for (y, row) in page.data_mut().chunks_exact_mut(wide).enumerate() {
        let start = ((top as usize + y) * w as usize + left as usize) * 4;
        row.copy_from_slice(&from.data()[start..start + wide]);
    }
    Some(((left, top), page))
}

pub struct PillScene {
    pub pill: Pill,
    pub scale: f32,
    theme: Theme,
    behind: Option<Backdrop>,
}

impl PillScene {
    pub fn new(theme: Theme, scale: f32) -> Self {
        Self { pill: Pill::new(), scale, theme, behind: None }
    }
    pub fn look(&mut self, behind: Option<Behind>) {
        self.behind = backdrop(behind, self.scale);
    }
    pub fn frame(&self, text: &Text) -> Option<Patch> {
        let (w, h) = pixels(Pill::size(), self.scale);
        let mut page = Pixmap::new(w, h)?;
        self.pill.draw(&mut Painter::new(&mut page, text, self.scale, (0.0, 0.0)), &self.theme, self.behind.as_ref());
        Some(Patch { page, at: (0, 0) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::panel::{sample, Panel};
    use armourless_glass::controls::Pointer;

    /// Puts patches where a window would have them.
    struct Window(Pixmap);
    impl Window {
        fn take(&mut self, p: Patch) {
            let w = self.0.width() as usize * 4;
            let wide = p.page.width() as usize * 4;
            for (y, row) in p.page.data().chunks_exact(wide).enumerate() {
                let start = (p.at.1 as usize + y) * w + p.at.0 as usize * 4;
                self.0.data_mut()[start..start + wide].copy_from_slice(row);
            }
        }
    }
    fn picture(size: (u32, u32)) -> Behind {
        let (w, h) = (size.0 as usize, size.1 as usize);
        ((0..w * h).map(|i| [(i % w * 255 / w) as u8, (i / w * 255 / h) as u8, 120, 255]).collect(), (w, h))
    }

    #[test]
    fn parts_add_up_to_the_whole() {
        let text = Text::new();
        let mut s = Scene::new(Panel::new(sample()), Theme::default(), 1.25);
        let size = pixels(s.view.size(), s.scale);
        s.look(&text, Some(picture(size)), None);
        s.show(true);
        let mut window = Window(Pixmap::new(size.0, size.1).unwrap());
        while s.step(0.02) {
            s.frame(&text).into_iter().for_each(|p| window.take(p));
        }
        s.frame(&text).into_iter().for_each(|p| window.take(p));
        assert!(s.frame(&text).is_empty(), "nothing changed, nothing to draw");
        // Drag the first thumb across, hover others and let go.
        let at = |x: f32| (x, 60.0 + 50.0 + 12.0 + 26.0 + 17.0);
        s.view.pointer(Pointer::Down(at(182.0)));
        let mut largest = 0;
        for i in 0..40 {
            s.view.pointer(Pointer::Move(at(182.0 + 3.0 * i as f32)));
            s.step(0.01);
            for p in s.frame(&text) {
                largest = largest.max(p.page.height());
                window.take(p);
            }
        }
        assert!(largest < size.1 / 3, "only a part is drawn: {largest}");
        let again = |s: &mut Scene<Panel>| {
            s.all = true;
            let whole = s.frame(&text).pop().unwrap();
            let wide = size.0 as usize * 4;
            let far = window.0.data().iter().zip(whole.page.data()).enumerate().filter(|(_, (a, b))| a.abs_diff(**b) > 1);
            let places: Vec<_> = far.map(|(i, (a, b))| (i % wide / 4, i / wide, *a, *b)).collect();
            // Edges of letters may be rounded differently here and there.
            assert!(places.len() < 60 && places.iter().all(|p| p.2.abs_diff(p.3) <= 24), "{places:?}");
        };
        again(&mut s);
        // Something small changes behind it.
        let mut new = picture(size);
        let spot = (200..230, 300..320);
        for y in spot.1.clone() {
            for x in spot.0.clone() {
                new.0[y * size.0 as usize + x] = [255, 255, 255, 255];
            }
        }
        let mut other = Scene::new(Panel::new(sample()), Theme::default(), 1.25);
        s.look(&text, Some(new.clone()), Some((200, 300, 230, 320)));
        let part = s.frame(&text).pop().unwrap();
        assert!(part.page.height() < size.1 / 2);
        other.look(&text, Some(new), None);
        (other.light, other.shown) = (s.light, Layer::new(true));
        let (whole, (x, y)) = (other.frame(&text).pop().unwrap().page, part.at);
        // The lens is still lifted in one of them, so compare the empty part between two rows.
        let line = ((AIR + 60.0 + 50.0 + 12.0 + 2.5 * 74.0) * 1.25) as u32;
        for x in (x as u32..x as u32 + part.page.width()).step_by(7) {
            let (a, b) = (part.page.pixel(x - part.at.0 as u32, line - y as u32).unwrap(), whole.pixel(x, line).unwrap());
            assert!(a.red().abs_diff(b.red()) <= 2 && a.blue().abs_diff(b.blue()) <= 2, "{x}: {a:?} {b:?}");
        }
        s.view.pointer(Pointer::Up(at(300.0)));
        s.show(false);
        while s.step(0.02) {}
        assert!(s.gone());
    }
}
