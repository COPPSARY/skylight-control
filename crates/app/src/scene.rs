//! Turns views into pictures for a window, and only the parts that changed.
use crate::view::panel::AIR;
use crate::view::pill::Pill;
use control_glass::controls::Point;
use control_glass::layer::{self, Layer};
use control_glass::text::Text;
use control_glass::paint::rect;
use control_glass::theme::{BLUR, CORNER};
use control_glass::{Backdrop, Painter, Pixmap, Rect, Theme};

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

/// Blurred as much as glass needs it.
pub fn backdrop((pixels, size): Behind, scale: f32) -> Backdrop {
    Backdrop::new(pixels, size, (0.0, 0.0), BLUR * scale)
}

/// Everything the glass of a view depends on, except what is behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    body: Rect,
    size: (u32, u32),
    pub scale: f32,
    theme: Theme,
}

impl Glass {
    /// Whether it looks different when it is that much brighter behind.
    pub fn brighter(a: f32, b: f32) -> bool {
        (a - b).abs() >= 0.02
    }

    /// Where it looks different after a change behind it.
    pub fn reach(&self, changed: Option<Area>) -> Area {
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        // Light from there is spread and bent this far.
        let far = ((BLUR * 2.6 + 32.0) * self.scale) as i32;
        changed.map_or((0, 0, w, h), |c| {
            ((c.0 - far).clamp(0, w), (c.1 - far).clamp(0, h), (c.2 + far).clamp(0, w), (c.3 + far).clamp(0, h))
        })
    }

    pub fn draw(&self, text: &Text, behind: Option<&mut Backdrop>, light: f32, (left, top, right, bottom): Area) -> Option<Patch> {
        let mut page = Pixmap::new((right - left).try_into().ok()?, (bottom - top).try_into().ok()?)?;
        let air = AIR * self.scale;
        let mut p = Painter::new(&mut page, text, self.scale, (left as f32 - air, top as f32 - air));
        let mut pane = |b: Option<&Backdrop>| p.pane(rect(0.0, 0.0, self.body.w, self.body.h), CORNER, &self.theme.pane(light), b);
        match behind {
            Some(b) => {
                b.place((-left as f32, -top as f32));
                pane(Some(b));
                b.place((0.0, 0.0));
            }
            None => pane(None),
        }
        Some(Patch { page, at: (left, top) })
    }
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
    #[cfg(feature = "preview")]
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
    /// Everything on the glass, while it opens or closes or something moves behind it.
    content: Option<Pixmap>,
    /// Where that is out of date.
    stale: Vec<Rect>,
    /// Where something bends what lies under it, which only shows when it is drawn on the pane.
    bent: Vec<Rect>,
    /// Where the glass changed since it was shown.
    moved: Rect,
    /// Most of it is drawn again for something that moves on it, or all of it does.
    pub busy: bool,
    /// Smaller copies of the content, for blurring.
    small: Vec<(usize, Pixmap)>,
    /// A picture that was shown and can be drawn into again.
    spare: Option<Pixmap>,
    all: bool,
}

impl<V: View> Scene<V> {
    pub fn new(view: V, theme: Theme, scale: f32) -> Self {
        Self {
            view, scale, theme, shown: Layer::new(false), behind: None, light: 0.0, pane: None, content: None, stale: vec![], bent: vec![],
            moved: Rect::default(), busy: false, small: vec![], spare: None, all: true,
        }
    }

    pub fn glass(&self) -> Glass {
        Glass { body: self.view.body(), size: pixels(self.view.size(), self.scale), scale: self.scale, theme: self.theme }
    }

    /// Something else is behind all of it.
    pub fn look(&mut self, behind: Option<Backdrop>) {
        self.light = behind.as_ref().map_or(0.0, |b| b.light);
        self.behind = behind;
        self.pane = None;
        self.moved = self.view.whole();
    }

    /// Glass that was drawn elsewhere, for what is behind it now.
    pub fn take(&mut self, part: Patch) {
        let size = (part.page.width() as i32, part.page.height() as i32);
        match &mut self.pane {
            Some(pane) if (pane.width() as i32, pane.height() as i32) != size => paste(pane, &part),
            pane if part.at == (0, 0) => *pane = Some(part.page),
            _ => return,
        }
        let dip = |v: i32| v as f32 / self.scale;
        let area = Rect { x: dip(part.at.0) - AIR, y: dip(part.at.1) - AIR, w: dip(size.0), h: dip(size.1) };
        self.moved = if self.moved.w > 0.0 { self.moved.join(&area) } else { area };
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

    /// Takes back what was shown, so that the next picture needs no new memory.
    pub fn reuse(&mut self, patches: Vec<Patch>) {
        self.spare = patches.into_iter().map(|p| p.page).max_by_key(|p| p.width() * p.height()).or(self.spare.take());
    }

    pub fn frame(&mut self, text: &Text) -> Vec<Patch> {
        let (w, h) = pixels(self.view.size(), self.scale);
        let origin = (-AIR * self.scale, -AIR * self.scale);
        let mut dirty = self.view.take_dirty();
        let still = self.shown.opacity() >= 1.0 && self.shown.zoom() == 1.0;
        if std::mem::take(&mut self.all) && still {
            dirty = vec![self.view.whole()];
        }
        if self.content.is_some() {
            for d in &dirty {
                self.stale.retain(|s| !holds(d, s));
                if !self.stale.iter().any(|s| holds(s, d)) {
                    self.stale.push(*d);
                }
            }
        }
        let whole = self.view.whole();
        self.busy = !still || dirty.iter().map(|d| d.w * d.h).sum::<f32>() > whole.w * whole.h * 0.2;
        let moved = std::mem::take(&mut self.moved);
        if still && dirty.is_empty() && moved.w <= 0.0 {
            return vec![];
        }
        if self.pane.is_none() {
            let glass = self.glass();
            self.pane = glass.draw(text, self.behind.as_mut(), self.light, glass.reach(None)).map(|p| p.page);
        }
        if !still {
            // Only the last picture is drawn the exact way.
            self.all = true;
            return self.opening(text, (w, h), origin).into_iter().collect();
        }
        let mut all = vec![];
        if moved.w > 0.0 && !dirty.iter().any(|d| holds(d, &moved)) {
            self.refresh(text, (w, h), origin);
            if self.bent.is_empty() {
                all.extend(self.over(moved, origin));
            } else {
                // No control may be drawn only in part.
                self.view.touch(moved);
                dirty.append(&mut self.view.take_dirty());
                }
        }
        let Some(pane) = &self.pane else { return vec![] };
        for area in dirty {
            let Some((at, mut page)) = cut(pane, area, self.scale, origin, self.spare.take()) else { continue };
            let origin = (origin.0 + at.0 as f32, origin.1 + at.1 as f32);
            self.view.draw(&mut Painter::new(&mut page, text, self.scale, origin), &self.theme);
            all.push(Patch { page, at });
        }
        all
    }

    /// The glass of an area with what lies on it, as it was last drawn.
    fn over(&mut self, area: Rect, origin: Point) -> Option<Patch> {
        let (at, mut page) = cut(self.pane.as_ref()?, area, self.scale, origin, self.spare.take())?;
        layer::cover(&mut page, self.content.as_ref()?, at);
        Some(Patch { page, at })
    }

    /// Draws whatever changed on the content since the last time.
    fn refresh(&mut self, text: &Text, (w, h): (u32, u32), origin: Point) {
        // It may have become higher or lower since.
        if self.content.as_ref().is_none_or(|c| (c.width(), c.height()) != (w, h)) {
            self.content = Pixmap::new(w, h);
            self.small.clear();
            self.stale = vec![self.view.whole()];
            self.bent.clear();
        }
        let Some(content) = &mut self.content else { return };
        for area in std::mem::take(&mut self.stale) {
            self.small.clear();
            let Some((at, right, bottom)) = covers((w, h), area, self.scale, origin) else { continue };
            let Some(mut page) = Pixmap::new((right - at.0) as u32, (bottom - at.1) as u32) else { continue };
            let mut p = Painter::new(&mut page, text, self.scale, (origin.0 + at.0 as f32, origin.1 + at.1 as f32));
            p.loose = true;
            self.view.draw(&mut p, &self.theme);
            self.bent.retain(|b| !holds(&area, b));
            if p.bent {
                self.bent.push(area);
            }
            paste(content, &Patch { page, at });
        }
    }

    /// Grows out of its corner while what is on it sharpens.
    fn opening(&mut self, text: &Text, (w, h): (u32, u32), origin: Point) -> Option<Patch> {
        self.refresh(text, (w, h), origin);
        let blur = self.shown.blur() * self.scale * 0.6;
        let content = self.content.as_ref()?;
        let soft = match layer::shrinks(blur) {
            None => None,
            Some(less) => {
                if !self.small.iter().any(|s| s.0 == less) {
                    self.small.push((less, layer::shrunk(content, less)?));
                }
                let mut soft = self.small.iter().find(|s| s.0 == less)?.1.clone();
                layer::soften(&mut soft, blur / less as f32);
                Some((soft, less as f32))
            }
        };
        let on = soft.as_ref().map_or((content, 1.0), |s| (&s.0, s.1));
        let mut page = self.spare.take().filter(|p| (p.width(), p.height()) == (w, h)).or_else(|| Pixmap::new(w, h))?;
        let corner = self.view.corner();
        let corner = (corner.0 * self.scale - origin.0, corner.1 * self.scale - origin.1);
        layer::grow(&mut page, self.pane.as_ref()?, on, corner, self.shown.zoom(), self.shown.opacity());
        Some(Patch { page, at: (0, 0) })
    }
}

fn paste(on: &mut Pixmap, part: &Patch) {
    let (w, wide) = (on.width() as usize * 4, part.page.width() as usize * 4);
    for (y, row) in part.page.data().chunks_exact(wide).enumerate() {
        let start = (part.at.1 as usize + y) * w + part.at.0 as usize * 4;
        on.data_mut()[start..start + wide].copy_from_slice(row);
    }
}

fn holds(a: &Rect, b: &Rect) -> bool {
    a.x <= b.x && a.y <= b.y && a.x + a.w >= b.x + b.w && a.y + a.h >= b.y + b.h
}

/// The whole pixels of a picture that `area` covers: its corner, its right and its bottom.
fn covers((w, h): (u32, u32), area: Rect, scale: f32, origin: Point) -> Option<((i32, i32), i32, i32)> {
    let (w, h) = (w as i32, h as i32);
    let left = ((area.x * scale - origin.0).floor() as i32).clamp(0, w);
    let top = ((area.y * scale - origin.1).floor() as i32).clamp(0, h);
    let right = (((area.x + area.w) * scale - origin.0).ceil() as i32).clamp(left, w);
    let bottom = (((area.y + area.h) * scale - origin.1).ceil() as i32).clamp(top, h);
    (right > left && bottom > top).then_some(((left, top), right, bottom))
}

/// The part of a picture that `area` covers. `spare` can be drawn into if it fits.
fn cut(from: &Pixmap, area: Rect, scale: f32, origin: Point, spare: Option<Pixmap>) -> Option<((i32, i32), Pixmap)> {
    let ((left, top), right, bottom) = covers((from.width(), from.height()), area, scale, origin)?;
    let size = ((right - left) as u32, (bottom - top) as u32);
    let mut page = spare.filter(|p| (p.width(), p.height()) == size).or_else(|| Pixmap::new(size.0, size.1))?;
    let (w, wide) = (from.width() as usize, size.0 as usize * 4);
    for (y, row) in page.data_mut().chunks_exact_mut(wide).enumerate() {
        let start = ((top as usize + y) * w + left as usize) * 4;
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
    pub fn look(&mut self, behind: Option<Backdrop>) {
        self.behind = behind;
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
    use control_glass::controls::Pointer;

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
    fn nothing_flickers_while_something_moves_behind() {
        let text = Text::new();
        let mut s = Scene::new(Panel::new(sample()), Theme::default(), 1.5);
        let size = pixels(s.view.size(), s.scale);
        s.look(Some(backdrop(picture(size), 1.5)));
        s.show(true);
        while s.step(0.02) {
            let shown = s.frame(&text);
            s.reuse(shown);
        }
        let exact = s.frame(&text).pop().unwrap().page;
        // The same again, as if it had come from the watch.
        let glass = s.glass();
        let light = s.light;
        s.take(glass.draw(&text, Some(&mut backdrop(picture(size), 1.5)), light, glass.reach(None)).unwrap());
        let quick = s.frame(&text).pop().unwrap().page;
        assert_eq!((quick.width(), quick.height()), size);
        let far: Vec<u8> = exact.data().iter().zip(quick.data()).map(|(a, b)| a.abs_diff(*b)).collect();
        let (most, seen) = (far.iter().max().unwrap(), far.iter().filter(|d| **d > 6).count());
        assert!(*most <= 24 && seen < far.len() / 2000, "{most}, {seen} of {}", far.len());
        // A lifted lens bends what is under it, so then everything is drawn the exact way.
        s.view.pointer(Pointer::Down((182.0, 60.0 + 50.0 + 12.0 + 26.0 + 17.0)));
        (0..30).for_each(|_| { s.step(0.01); s.frame(&text); });
        s.take(glass.draw(&text, Some(&mut backdrop(picture(size), 1.5)), light, glass.reach(None)).unwrap());
        s.frame(&text);
        assert!(!s.bent.is_empty());
    }

    #[test]
    fn it_can_get_higher_and_lower_while_it_opens() {
        use crate::view::panel::Level;
        let text = Text::new();
        let mut s = Scene::new(Panel::new(sample()), Theme::default(), 1.5);
        s.show(true);
        let one = Level { id: "a".into(), name: "Mouse".into(), icon: &control_glass::icons::MOUSE, level: 50, charging: false };
        for i in 0..12 {
            s.step(0.01);
            s.view.batteries(if i % 4 > 1 { vec![one.clone()] } else { vec![] });
            // As the window does it.
            s.look(None);
            let size = pixels(s.view.size(), s.scale);
            let shown = s.frame(&text);
            assert_eq!((shown[0].page.width(), shown[0].page.height()), size);
            s.reuse(shown);
        }
        while s.step(0.02) {
            s.frame(&text);
        }
        let mut new = Scene::new(Panel::new(sample()), Theme::default(), 1.5);
        new.view.batteries(vec![one]);
        new.shown = Layer::new(true);
        while new.step(0.02) {}
        s.all = true;
        assert!(s.frame(&text).pop().unwrap().page == new.frame(&text).pop().unwrap().page);
    }

    #[test]
    fn parts_add_up_to_the_whole() {
        let text = Text::new();
        let mut s = Scene::new(Panel::new(sample()), Theme::default(), 1.25);
        let size = pixels(s.view.size(), s.scale);
        s.look(Some(backdrop(picture(size), 1.25)));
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
        let (glass, light) = (s.glass(), s.light);
        let part = glass.reach(Some((200, 300, 230, 320)));
        s.take(glass.draw(&text, Some(&mut backdrop(new.clone(), 1.25)), light, part).unwrap());
        let part = s.frame(&text).pop().unwrap();
        assert!(part.page.height() < size.1 / 2);
        other.look(Some(backdrop(new, 1.25)));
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
