//! Letters and icons keep their shape while they move or fade, so they are filled
//! once and put down from memory after that.
use crate::soft::Colour;
use std::cell::RefCell;
use std::rc::Rc;
use tiny_skia::{FillRule, Mask, Path, Pixmap, Transform};

/// How much of each pixel is covered.
pub struct Stamp {
    /// Where its top left pixel is, from the whole pixel it was made for.
    at: (i32, i32),
    wide: usize,
    cover: Vec<u8>,
}

/// Parts of a pixel that make a difference.
const PARTS: f32 = 16.0;
/// More than are in sight at once.
const MOST: usize = 160;

type Known<K> = (K, u32, (u8, u8), Rc<Stamp>);

/// Stamps of something in the sizes and between the pixels where it was drawn.
pub struct Stamps<K>(RefCell<Vec<Known<K>>>);

impl<K> Default for Stamps<K> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl Stamp {
    fn new((at, wide, cover): ((i32, i32), usize, Vec<u8>)) -> Self {
        Self { at, wide, cover }
    }

    /// Room for something with these edges, and the way there.
    fn room(path: &Path, by: Transform, more: f32) -> Option<((i32, i32), u32, u32, Transform)> {
        let r = path.bounds();
        let (left, top) = ((r.left() - more) * by.sx + by.tx, (r.top() - more) * by.sy + by.ty);
        let (right, bottom) = ((r.right() + more) * by.sx + by.tx, (r.bottom() + more) * by.sy + by.ty);
        let at = (left.floor() as i32 - 1, top.floor() as i32 - 1);
        let (w, h) = (right.ceil() as i32 + 1 - at.0, bottom.ceil() as i32 + 1 - at.1);
        Some((at, w.try_into().ok()?, h.try_into().ok()?, by.post_translate(-at.0 as f32, -at.1 as f32)))
    }

    pub fn filled(path: &Path, by: Transform) -> Option<Self> {
        let (at, w, h, by) = Self::room(path, by, 0.0)?;
        let mut mask = Mask::new(w, h)?;
        mask.fill_path(path, FillRule::Winding, true, by);
        Some(Self::new((at, w as usize, mask.data().to_vec())))
    }

    /// What `draw` puts into a square of `size` at the origin of the way it gets.
    pub fn drawn(size: f32, by: Transform, draw: impl FnOnce(&mut Pixmap, Transform)) -> Option<Self> {
        let square = tiny_skia::PathBuilder::from_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, size, size)?);
        let (at, w, h, by) = Self::room(&square, by, size * 0.1)?;
        let mut page = Pixmap::new(w, h)?;
        draw(&mut page, by);
        Some(Self::new((at, w as usize, page.pixels().iter().map(|p| p.alpha()).collect())))
    }

    fn put(&self, on: &mut Pixmap, (x, y): (i32, i32), c: Colour, alpha: f32) {
        let (w, h) = (on.width() as i32, on.height() as i32);
        let (x, y) = (x + self.at.0, y + self.at.1);
        let (from, to) = ((-x).clamp(0, self.wide as i32) as usize, (w - x).clamp(0, self.wide as i32) as usize);
        if from >= to {
            return;
        }
        let part = (alpha.clamp(0.0, 1.0) * 65536.0 / 255.0) as u32;
        let c = c.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32);
        let c = [c[0], c[1], c[2], 255];
        let all: &mut [[u8; 4]] = on.data_mut().as_chunks_mut().0;
        for (n, row) in self.cover.chunks_exact(self.wide).enumerate() {
            let y = y + n as i32;
            if y < 0 || y >= h {
                continue;
            }
            let start = (y * w + x + from as i32) as usize;
            for (to, cover) in all[start..].iter_mut().zip(&row[from..to]) {
                if *cover > 0 {
                    let on = *cover as u32 * part;
                    *to = std::array::from_fn(|i| ((c[i] * on + to[i] as u32 * (65536 - on) + 32768) >> 16) as u8);
                }
            }
        }
    }
}

impl<K: Copy + PartialEq> Stamps<K> {
    pub fn put(
        &self, on: &mut Pixmap, key: K, by: Transform, c: Colour, alpha: f32, make: impl FnOnce(Transform) -> Option<Stamp>,
    ) {
        if alpha <= 0.0 {
            return;
        }
        let split = |v: f32| {
            let steps = (v * PARTS).round() as i32;
            (steps.div_euclid(PARTS as i32), steps.rem_euclid(PARTS as i32) as u8)
        };
        let ((x, px), (y, py)) = (split(by.tx), split(by.ty));
        let size = by.sx.to_bits();
        let find = |all: &Vec<Known<K>>| all.iter().find(|s| s.0 == key && s.1 == size && s.2 == (px, py)).map(|s| s.3.clone());
        let known = find(&self.0.borrow());
        let stamp = known.or_else(|| {
            let part = |p: u8| p as f32 / PARTS;
            let new = Rc::new(make(Transform::from_row(by.sx, 0.0, 0.0, by.sy, part(px), part(py)))?);
            let mut all = self.0.borrow_mut();
            // While something grows, every step has a size of its own.
            let most = if size_of::<K>() == 0 { 3 } else { MOST };
            if all.len() >= most {
                all.remove(0);
            }
            all.push((key, size, (px, py), new.clone()));
            Some(new)
        });
        if let Some(stamp) = stamp {
            stamp.put(on, (x, y), c, alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::ink;
    use tiny_skia::PathBuilder;

    #[test]
    fn a_stamp_looks_like_the_outline() {
        let path = PathBuilder::from_circle(8.0, 6.0, 5.0).unwrap();
        let stamps = Stamps::<()>::default();
        let c = [0.9, 0.5, 0.2];
        for (n, at) in [(3.0, 4.0), (10.25, 7.5), (-6.0, 20.0), (34.5, -3.25), (3.0, 4.0)].into_iter().enumerate() {
            let by = Transform::from_translate(at.0, at.1).pre_scale(1.5, 1.5);
            let fresh = || {
                let mut p = Pixmap::new(48, 40).unwrap();
                p.fill(tiny_skia::Color::from_rgba8(20, 30, 40, 255));
                p
            };
            let mut b = fresh();
            // Outlines that are cut off by the edge are rounded differently, so cut it off later.
            let mut large = Pixmap::new(48 + 40, 40 + 40).unwrap();
            large.fill(tiny_skia::Color::from_rgba8(20, 30, 40, 255));
            large.fill_path(&path, &ink(c, 0.6), FillRule::Winding, by.post_translate(20.0, 20.0), None);
            let a = large.clone_rect(tiny_skia::IntRect::from_xywh(20, 20, 48, 40).unwrap()).unwrap();
            stamps.put(&mut b, (), by, c, 0.6, |by| Stamp::filled(&path, by));
            let most = a.data().iter().zip(b.data()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(most <= 3, "{n}: {most}");
        }
        assert_eq!(stamps.0.borrow().len(), 3, "old ones make room");
    }
}
