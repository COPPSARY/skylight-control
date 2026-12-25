//! Things that come and go as in Skylight: they sharpen, grow and fade in.
use crate::shape::Shape;
use crate::motion::{Ease, Spring, HIDDEN_BLUR, HIDDEN_ZOOM, HIDE, SHOW};
use crate::glass::rows;
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug)]
pub struct Layer {
    fade: Ease,
    zoom: Spring,
}

impl Layer {
    pub fn new(shown: bool) -> Self {
        let mut zoom = Spring::new(1.0, 0.0005);
        if !shown {
            zoom.jump(HIDDEN_ZOOM);
        }
        Self { fade: Ease::new(shown as u8 as f32), zoom }
    }

    /// `quick` is for something that takes the place of another.
    pub fn show(&mut self, on: bool, time: Option<f32>) {
        self.fade.go(on as u8 as f32, time.unwrap_or(if on { SHOW } else { HIDE }));
        self.zoom.goal = if on { 1.0 } else { HIDDEN_ZOOM };
    }

    pub fn shown(&self) -> bool {
        self.fade.goal() > 0.5
    }
    pub fn moving(&self) -> bool {
        self.fade.moving() || self.zoom.moving()
    }
    /// Nothing of it is left on the screen.
    pub fn gone(&self) -> bool {
        !self.shown() && !self.fade.moving()
    }
    pub fn step(&mut self, t: f32) -> bool {
        let fade = self.fade.step(t);
        self.zoom.step(t) || fade
    }
    pub fn opacity(&self) -> f32 {
        self.fade.now()
    }
    /// In DIPs.
    pub fn blur(&self) -> f32 {
        HIDDEN_BLUR * (1.0 - self.fade.now())
    }
    pub fn zoom(&self) -> f32 {
        self.zoom.now
    }
}

/// Blurs a premultiplied picture. `blur` is the standard deviation in pixels.
pub fn soften(p: &mut Pixmap, blur: f32) {
    let wide = (blur * 0.98).round() as usize;
    if wide == 0 {
        return;
    }
    let (w, h) = (p.width() as usize, p.height() as usize);
    let mut other = vec![[0u8; 4]; w * h];
    let all: &mut [[u8; 4]] = p.data_mut().as_chunks_mut().0;
    for _ in 0..2 {
        across(all, &mut other, (w, h), wide);
        across(&other, all, (h, w), wide);
    }
}

/// Blurs along the rows and turns the picture on its side. Outside is empty.
fn across(from: &[[u8; 4]], to: &mut [[u8; 4]], (w, h): (usize, usize), wide: usize) {
    let part = (1u32 << 16) / (2 * wide as u32 + 1);
    if wide <= 3 {
        // So few that adding them up anew is quicker, as rows need nothing from each other then.
        return rows(to, h, w * h, |x, row| {
            let near = x.saturating_sub(wide)..(x + wide + 1).min(w);
            for (to, line) in row.iter_mut().zip(from.chunks_exact(w)) {
                let (mut even, mut odd) = (0, 0);
                for p in &line[near.clone()] {
                    let c = u32::from_le_bytes(*p);
                    even += c & 0xff00ff;
                    odd += c >> 8 & 0xff00ff;
                }
                let one = |s: u32| (s * part + (1 << 15)) >> 16;
                let (r, g, b, a) = (one(even & 0xffff), one(odd & 0xffff), one(even >> 16), one(odd >> 16));
                *to = (r | g << 8 | b << 16 | a << 24).to_le_bytes();
            }
        });
    }
    for (y, row) in from.chunks_exact(w).enumerate() {
        let mut sum = [0u32; 4];
        for p in &row[..wide.min(w)] {
            (0..4).for_each(|i| sum[i] += p[i] as u32);
        }
        for x in 0..w {
            if let Some(p) = row.get(x + wide) {
                (0..4).for_each(|i| sum[i] += p[i] as u32);
            }
            to[x * h + y] = sum.map(|s| ((s * part + (1 << 15)) >> 16) as u8);
            if x >= wide {
                let p = row[x - wide];
                (0..4).for_each(|i| sum[i] -= p[i] as u32);
            }
        }
    }
}

/// A blurred copy, which is smaller when nobody can tell, and by how much.
/// None if it is sharp enough as it is.
pub fn softened(p: &Pixmap, blur: f32) -> Option<(Pixmap, f32)> {
    let less = shrinks(blur)?;
    let mut small = shrunk(p, less)?;
    soften(&mut small, blur / less as f32);
    Some((small, less as f32))
}

/// How much smaller something can be when it is blurred that much. None if it is sharp enough.
pub fn shrinks(blur: f32) -> Option<usize> {
    match blur {
        b if b < 0.8 => None,
        b if b < 2.7 => Some(2),
        _ => Some(4),
    }
}

/// Every so many pixels become one.
pub fn shrunk(p: &Pixmap, less: usize) -> Option<Pixmap> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let (sw, sh) = (w.div_ceil(less), h.div_ceil(less));
    let mut small = Pixmap::new(sw as u32, sh as u32)?;
    let from: &[[u8; 4]] = p.data().as_chunks().0;
    let part = 65536 / (less * less) as u32;
    rows(small.data_mut().as_chunks_mut().0, sw, w * h / 4, |y, row| {
        for (x, to) in row.iter_mut().enumerate() {
            let mut sum = [32768u32; 4];
            for y in y * less..(y + 1) * less {
                let line = &from[y.min(h - 1) * w..][..w];
                for x in x * less..(x + 1) * less {
                    let p = line[x.min(w - 1)];
                    (0..4).for_each(|i| sum[i] += p[i] as u32 * part);
                }
            }
            *to = sum.map(|s| (s >> 16) as u8);
        }
    });
    Some(small)
}

/// Puts one picture on another, `zoom` times as large, with its middle at a point.
pub fn put(on: &mut Pixmap, what: &Pixmap, middle: (f32, f32), zoom: f32, opacity: f32, within: Option<&Shape>) {
    let (w, h) = (what.width() as i32, what.height() as i32);
    let from: &[[u8; 4]] = what.data().as_chunks().0;
    let (left, top) = (middle.0 - w as f32 / 2.0 * zoom, middle.1 - h as f32 / 2.0 * zoom);
    let (wide, tall) = (on.width() as usize, on.height() as usize);
    let clamp = |v: f32, most: usize| (v.max(0.0) as usize).min(most);
    let (x0, x1) = (clamp(left.floor(), wide), clamp((left + w as f32 * zoom).ceil(), wide));
    let (y0, y1) = (clamp(top.floor(), tall), clamp((top + h as f32 * zoom).ceil(), tall));
    let part = (opacity.clamp(0.0, 1.0) * 256.0) as u32;
    if x0 >= x1 || y0 >= y1 || part == 0 {
        return;
    }
    // In parts of 65536 between two pixels.
    let step = (65536.0 / zoom) as i32;
    let start = |n: usize, from: f32| (((n as f32 + 0.5 - from) / zoom - 0.5) * 65536.0) as i32;
    let all: &mut [[u8; 4]] = on.data_mut().as_chunks_mut().0;
    rows(&mut all[y0 * wide..y1 * wide], wide, (x1 - x0) * (y1 - y0), |y, row| {
        let v = start(y0 + y, top);
        let (sy, fy) = (v >> 16, (v >> 8 & 255) as u32);
        let line = |y: i32| (y >= 0 && y < h).then(|| &from[(y * w) as usize..][..w as usize]);
        let (a, b) = (line(sy), line(sy + 1));
        if a.is_none() && b.is_none() {
            return;
        }
        // Steps would add up to a visible error, so every so often it starts anew.
        for (n, to) in row[x0..x1].chunks_mut(64).enumerate() {
            let first = start(x0 + n * 64, left);
            for (i, to) in to.iter_mut().enumerate() {
                let u = first + step * i as i32;
                let (sx, fx) = (u >> 16, (u >> 8 & 255) as u32);
                let at = |line: Option<&[[u8; 4]]>, x: i32| line.and_then(|l| l.get(x as usize)).copied().unwrap_or([0; 4]);
                let (p, q, r, s) = (at(a, sx), at(a, sx + 1), at(b, sx), at(b, sx + 1));
                if p[3] | q[3] | r[3] | s[3] == 0 {
                    continue;
                }
                let part = within.map_or(part, |s| {
                    let away = s.edge((x0 + n * 64 + i) as f32 + 0.5, (y0 + y) as f32 + 0.5).away;
                    (part as f32 * (0.5 - away).clamp(0.0, 1.0)) as u32
                });
                let c: [u32; 4] = std::array::from_fn(|i| {
                    let above = p[i] as u32 * (256 - fx) + q[i] as u32 * fx;
                    let below = r[i] as u32 * (256 - fx) + s[i] as u32 * fx;
                    (((above * (256 - fy) + below * fy) >> 8) * part) >> 8
                });
                // `c` is in parts of 256 now.
                let stay = 65536 - ((c[3] * 257) >> 8).min(65536);
                *to = std::array::from_fn(|i| ((c[i] * 256 + to[i] as u32 * stay + 32768) >> 16).min(255) as u8);
            }
        }
    });
}

/// Part of the way from one colour to another, in parts of 256.
#[inline(always)]
fn between(a: u32, b: u32, part: u32) -> u32 {
    let of = |a: u32, b: u32| (a & 0xff00ff) * (256 - part) + (b & 0xff00ff) * part;
    ((of(a, b) >> 8) & 0xff00ff) | (of(a >> 8, b >> 8) & 0xff00ff00)
}

/// So many parts of 256 of a colour.
#[inline(always)]
fn less(a: u32, part: u32) -> u32 {
    ((((a & 0xff00ff) * part) >> 8) & 0xff00ff) | ((((a >> 8) & 0xff00ff) * part) & 0xff00ff00)
}

/// A picture that is read between its pixels. Places are in parts of 65536.
struct Reader<'a> {
    from: &'a [[u8; 4]],
    size: (i32, i32),
}

impl<'a> Reader<'a> {
    fn new(p: &'a Pixmap) -> Self {
        Self { from: p.data().as_chunks().0, size: (p.width() as i32, p.height() as i32) }
    }
    /// The two rows around a place, and how far it is between them.
    fn rows(&self, v: i32) -> (&'a [[u8; 4]], &'a [[u8; 4]], u32) {
        let (w, h) = self.size;
        let row = |y: i32| &self.from[(y.clamp(0, h - 1) * w) as usize..][..w as usize];
        (row(v >> 16), row((v >> 16) + 1), (v >> 8) as u32 & 255)
    }
    #[inline(always)]
    fn at(&self, (a, b, fy): (&[[u8; 4]], &[[u8; 4]], u32), u: i32) -> u32 {
        let most = self.size.0 as usize - 1;
        let x = ((u >> 16).max(0) as usize).min(most);
        let next = (x + 1).min(most);
        let fx = (u >> 8) as u32 & 255;
        let c = |row: &[[u8; 4]], x: usize| u32::from_le_bytes(row[x]);
        between(between(c(a, x), c(a, next), fx), between(c(b, x), c(b, next), fx), fy)
    }
}

/// Fills a picture with a pane and what lies on it, both grown around `corner`. `on` can be
/// `shrunk` that many times. Nothing of what the picture showed before is left.
pub fn grow(to: &mut Pixmap, pane: &Pixmap, on: (&Pixmap, f32), corner: (f32, f32), zoom: f32, opacity: f32) {
    let (w, h) = (to.width() as i32, to.height() as i32);
    let (pane, (on, shrunk)) = (Reader::new(pane), (Reader::new(on.0), on.1));
    let part = (opacity.clamp(0.0, 1.0) * 256.0) as u32;
    let whole = |v: f32| (v * 65536.0) as i32;
    // Where a pixel comes from: in the pane, and in what may be smaller.
    let place = |n: i32, corner: f32| {
        let v = (n as f32 + 0.5 - corner) / zoom + corner;
        (whole(v - 0.5), whole(v / shrunk - 0.5))
    };
    let (by, slow) = (whole(1.0 / zoom), whole(1.0 / zoom / shrunk));
    let clear = |u: i32, most: i32| u <= -65536 || u >= most << 16;
    let all: &mut [[u8; 4]] = to.data_mut().as_chunks_mut().0;
    rows(all, w as usize, (w * h) as usize, |y, row| {
        let (v, small) = place(y as i32, corner.1);
        if clear(v, h) || part == 0 {
            return row.fill([0; 4]);
        }
        let (under, over) = (pane.rows(v), on.rows(small));
        // Steps would add up to a visible error, so every so often it starts anew.
        for (n, row) in row.chunks_mut(64).enumerate() {
            let (mut u, mut small) = place(n as i32 * 64, corner.0);
            for to in row {
                *to = if clear(u, w) {
                    [0; 4]
                } else {
                    let top = on.at(over, small);
                    let c = pane.at(under, u);
                    let c = if top >> 24 == 0 { c } else { top + less(c, 256 - (top >> 24) - (top >> 31)) };
                    (if part == 256 { c } else { less(c, part) }).to_le_bytes()
                };
                u += by;
                small += slow;
            }
        }
    });
}

/// Puts the part of a picture from `at` on over another, both with see-through parts of their own.
pub fn cover(to: &mut Pixmap, on: &Pixmap, at: (i32, i32)) {
    let (w, h) = (to.width() as usize, to.height() as usize);
    let (wide, x, y) = (on.width() as usize, at.0.max(0) as usize, at.1.max(0) as usize);
    let from: &[[u8; 4]] = on.data().as_chunks().0;
    let all: &mut [[u8; 4]] = to.data_mut().as_chunks_mut().0;
    rows(all, w, w * h / 2, |n, row| {
        let Some(line) = from.get((y + n) * wide + x..(y + n + 1) * wide) else { return };
        for (to, from) in row.iter_mut().zip(line) {
            let top = u32::from_le_bytes(*from);
            if top != 0 {
                *to = (top + less(u32::from_le_bytes(*to), 256 - (top >> 24) - (top >> 31))).to_le_bytes();
            }
        }
    });
}

/// Copies a row and swaps red and blue, which is how a screen wants it.
pub fn swapped(to: &mut [[u8; 4]], from: &[[u8; 4]]) {
    for (to, from) in to.iter_mut().zip(from) {
        let c = u32::from_le_bytes(*from);
        *to = ((c & 0xff00ff00) | (c & 0xff) << 16 | (c >> 16) & 0xff).to_le_bytes();
    }
}

/// The same for a picture of the screen, which says nothing about being see-through.
pub fn opaque(to: &mut [[u8; 4]], from: &[[u8; 4]]) {
    for (to, from) in to.iter_mut().zip(from) {
        let c = u32::from_le_bytes(*from);
        *to = (0xff000000 | (c & 0xff00) | (c & 0xff) << 16 | (c >> 16) & 0xff).to_le_bytes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::{ink, WHITE};
    use tiny_skia::Transform;
    #[test]
    fn softening_spreads_but_keeps_the_amount() {
        let mut p = Pixmap::new(60, 40).unwrap();
        p.fill_rect(tiny_skia::Rect::from_xywh(25.0, 15.0, 10.0, 10.0).unwrap(), &ink(WHITE, 1.0), Transform::identity(), None);
        let sum = |p: &Pixmap| p.pixels().iter().map(|c| c.alpha() as f32).sum::<f32>();
        let before = sum(&p);
        soften(&mut p, 4.0);
        assert!((sum(&p) / before - 1.0).abs() < 0.05, "{} {before}", sum(&p));
        assert!(p.pixel(22, 20).unwrap().alpha() > 0 && p.pixel(30, 20).unwrap().alpha() < 255);
        assert!(p.pixels().iter().all(|c| c.red() <= c.alpha()));
    }
    #[test]
    fn little_blurs_are_the_same_the_quick_way() {
        let mut p = Pixmap::new(50, 30).unwrap();
        p.fill_rect(tiny_skia::Rect::from_xywh(0.0, 9.0, 21.0, 13.0).unwrap(), &ink([0.9, 0.4, 0.1], 0.8), Transform::identity(), None);
        let from: &[[u8; 4]] = p.data().as_chunks().0;
        for wide in 1..=3usize {
            let mut quick = vec![[0; 4]; 50 * 30];
            across(from, &mut quick, (50, 30), wide);
            let part = 1.0 / (2 * wide + 1) as f32;
            for (i, c) in quick.iter().enumerate() {
                let (x, y) = (i / 30, i % 30);
                let near = x.saturating_sub(wide)..(x + wide + 1).min(50);
                let sum: [f32; 4] = std::array::from_fn(|c| near.clone().map(|x| from[y * 50 + x][c] as f32).sum::<f32>() * part);
                assert!((0..4).all(|i| (sum[i] - c[i] as f32).abs() <= 1.0), "{wide} {x} {y}: {sum:?} {c:?}");
            }
        }
    }
    #[test]
    fn layers_come_and_go() {
        let mut l = Layer::new(false);
        assert!(l.gone() && l.blur() == HIDDEN_BLUR && l.zoom() == HIDDEN_ZOOM);
        l.show(true, None);
        while l.step(0.01) {}
        assert_eq!((l.opacity(), l.blur(), l.zoom()), (1.0, 0.0, 1.0));
        l.show(false, None);
        assert!(!l.gone());
        while l.step(0.01) {}
        assert!(l.gone());
    }
    #[test]
    fn growing_is_the_same_as_putting_one_after_another() {
        let mut pane = Pixmap::new(120, 90).unwrap();
        pane.fill_rect(tiny_skia::Rect::from_xywh(12.0, 10.0, 96.0, 70.0).unwrap(), &ink([0.1, 0.2, 0.3], 0.8), Transform::identity(), None);
        let mut on = Pixmap::new(120, 90).unwrap();
        on.fill_rect(tiny_skia::Rect::from_xywh(30.0, 30.0, 40.0, 20.0).unwrap(), &ink(WHITE, 0.7), Transform::identity(), None);
        for (zoom, opacity) in [(1.0, 1.0), (0.9, 0.5), (1.03, 1.0)] {
            let corner = (108.0, 45.0);
            let mut old = Pixmap::new(120, 90).unwrap();
            let middle = (corner.0 + (60.0 - corner.0) * zoom, corner.1);
            put(&mut old, &pane, middle, zoom, 1.0, None);
            put(&mut old, &on, middle, zoom, 1.0, None);
            let mut new = Pixmap::new(120, 90).unwrap();
            new.fill(tiny_skia::Color::WHITE);
            grow(&mut new, &pane, (&on, 1.0), corner, zoom, opacity);
            let far = old.data().iter().zip(new.data()).map(|(a, b)| (*a as f32 * opacity - *b as f32).abs()).fold(0.0, f32::max);
            assert!(far <= 5.0, "{zoom}: {far}");
            // The left edge of the pane, by what is covered in a row through it.
            let covered = (0..60).map(|x| new.pixel(x, 20).unwrap().alpha() as f32).sum::<f32>() / (0.8 * 255.0 * opacity);
            let edge = 60.0 - (corner.0 + (12.0 - corner.0) * zoom);
            assert!((covered - edge).abs() < 0.4, "{zoom}: {covered} {edge}");
            assert!(new.pixels().iter().all(|c| c.red().max(c.green()).max(c.blue()) <= c.alpha()));
        }
        cover(&mut pane, &on, (0, 0));
        let c = pane.pixel(50, 40).unwrap();
        assert!(c.alpha() >= 237 && c.red() > 175 && pane.pixel(2, 2).unwrap().alpha() == 0, "{c:?}");
        let mut row = [[0; 4]; 2];
        swapped(&mut row, &[[1, 2, 3, 4], [250, 9, 8, 255]]);
        assert_eq!(row, [[3, 2, 1, 4], [8, 9, 250, 255]]);
    }
    #[test]
    fn putting_keeps_size_place_and_colour() {
        let mut dot = Pixmap::new(20, 20).unwrap();
        dot.data_mut().as_chunks_mut().0.fill([200, 100, 50, 255]);
        let mut on = Pixmap::new(100, 60).unwrap();
        on.data_mut().as_chunks_mut().0.fill([0, 0, 0, 255]);
        put(&mut on, &dot, (50.0, 30.0), 1.0, 1.0, None);
        let at = |p: &Pixmap, x, y| p.pixel(x, y).unwrap();
        assert_eq!((at(&on, 40, 20).red(), at(&on, 59, 39).red(), at(&on, 39, 30).red(), at(&on, 60, 30).red()), (200, 200, 0, 0));
        put(&mut on, &dot, (50.0, 30.0), 2.0, 0.5, None);
        assert!(at(&on, 34, 30).red().abs_diff(100) <= 2, "half of it over black: {}", at(&on, 34, 30).red());
        assert!(at(&on, 50, 30).red().abs_diff(200) <= 2);
        assert_eq!((at(&on, 28, 30).red(), at(&on, 50, 5).red()), (0, 0));
        let (small, less) = softened(&dot, 8.0).unwrap();
        assert_eq!((small.width(), less), (5, 4.0));
        assert!(softened(&dot, 0.5).is_none());
    }
}
