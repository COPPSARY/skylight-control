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
    let less = match blur {
        b if b < 0.8 => return None,
        b if b < 6.0 => 2,
        _ => 4,
    };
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
    soften(&mut small, blur / less as f32);
    Some((small, less as f32))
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
    // In parts of 256 between two pixels.
    let step = (256.0 / zoom) as i32;
    let start = |n: usize, from: f32| (((n as f32 + 0.5 - from) / zoom - 0.5) * 256.0) as i32;
    let all: &mut [[u8; 4]] = on.data_mut().as_chunks_mut().0;
    rows(&mut all[y0 * wide..y1 * wide], wide, (x1 - x0) * (y1 - y0), |y, row| {
        let v = start(y0 + y, top);
        let (sy, fy) = (v >> 8, (v & 255) as u32);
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
                let (sx, fx) = (u >> 8, (u & 255) as u32);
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
