//! Things that come and go as in Skylight: they sharpen, grow and fade in.
use crate::motion::{Ease, Spring, HIDDEN_BLUR, HIDDEN_ZOOM, HIDE, SHOW};
use tiny_skia::{Pixmap, PixmapPaint, Transform};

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

/// Puts one picture on another, larger around its own middle.
pub fn put(on: &mut Pixmap, what: &Pixmap, at: (f32, f32), zoom: f32, opacity: f32) {
    let (cx, cy) = (what.width() as f32 / 2.0, what.height() as f32 / 2.0);
    let by = Transform::from_translate(at.0 + cx, at.1 + cy).pre_scale(zoom, zoom).pre_translate(-cx, -cy);
    let quality = if zoom == 1.0 { tiny_skia::FilterQuality::Nearest } else { tiny_skia::FilterQuality::Bilinear };
    let how = PixmapPaint { opacity: opacity.clamp(0.0, 1.0), quality, ..Default::default() };
    on.draw_pixmap(0, 0, what.as_ref(), &how, by, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::{ink, WHITE};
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
}
