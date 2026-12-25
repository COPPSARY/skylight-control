//! What is behind glass, sharp and blurred.
use tiny_skia::Pixmap;

pub type Colour = [f32; 3];

/// Every so many pixels of the blurred copy become one.
const LESS: usize = 4;

/// An opaque picture and where its top left corner is, in pixels of the canvas.
pub struct Backdrop {
    sharp: Vec<[u8; 4]>,
    size: (usize, usize),
    at: (f32, f32),
    soft: Vec<Colour>,
    less: (usize, usize),
    /// Average brightness from 0 to 1.
    pub light: f32,
}

pub fn brightness(c: Colour) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

impl Backdrop {
    /// `pixels` are opaque RGBA. `blur` is the standard deviation in pixels.
    pub fn new(sharp: Vec<[u8; 4]>, size: (usize, usize), at: (f32, f32), blur: f32) -> Self {
        assert_eq!(sharp.len(), size.0 * size.1);
        let (mut soft, less) = shrink(&sharp, size);
        // Three box blurs in a row are hard to tell from a real one.
        let wide = (blur / LESS as f32 * 0.98).round() as usize;
        if wide > 0 && !soft.is_empty() {
            let mut other = soft.clone();
            for _ in 0..3 {
                across(&soft, &mut other, less, wide);
                across(&other, &mut soft, (less.1, less.0), wide);
            }
        }
        let light = soft.iter().map(|c| brightness(*c)).sum::<f32>() / soft.len().max(1) as f32;
        Self { sharp, size, at, soft, less, light }
    }

    /// What was drawn so far, for glass that lies on the panel itself.
    pub fn of(canvas: &Pixmap, area: (i32, i32, i32, i32), blur: f32) -> Self {
        let (w, h) = (canvas.width() as i32, canvas.height() as i32);
        let (left, top) = (area.0.clamp(0, w), area.1.clamp(0, h));
        let (right, bottom) = (area.2.clamp(left, w), area.3.clamp(top, h));
        let all: &[[u8; 4]] = canvas.data().as_chunks().0;
        let mut sharp = Vec::with_capacity(((right - left) * (bottom - top)) as usize);
        for y in top..bottom {
            sharp.extend_from_slice(&all[(y * w + left) as usize..(y * w + right) as usize]);
        }
        let (size, at) = (((right - left) as usize, (bottom - top) as usize), (left as f32, top as f32));
        if blur <= 0.0 {
            return Self { sharp, size, at, soft: vec![], less: (0, 0), light: 0.0 };
        }
        Self::new(sharp, size, at, blur)
    }

    /// Moves it, for a canvas that is only a part of the window.
    pub fn place(&mut self, at: (f32, f32)) {
        self.at = at;
    }

    pub fn is_empty(&self) -> bool {
        self.sharp.is_empty()
    }

    #[inline]
    pub fn sharp(&self, x: f32, y: f32) -> Colour {
        let (at, part) = place(x - self.at.0 - 0.5, y - self.at.1 - 0.5, self.size);
        let c = |i: usize| self.sharp[i].map(|v| v as f32);
        let (a, b, c, d) = (c(at[0]), c(at[1]), c(at[2]), c(at[3]));
        std::array::from_fn(|i| mix(mix(a[i], b[i], part.0), mix(c[i], d[i], part.0), part.1) / 255.0)
    }

    /// One of its three colours, between sharp (0) and soft (1).
    #[inline]
    pub fn one(&self, i: usize, x: f32, y: f32, haze: f32) -> f32 {
        let of = |v: [f32; 4], part: (f32, f32)| mix(mix(v[0], v[1], part.0), mix(v[2], v[3], part.0), part.1);
        let sharp = || {
            let (at, part) = place(x - self.at.0 - 0.5, y - self.at.1 - 0.5, self.size);
            of(at.map(|n| self.sharp[n][i] as f32), part) / 255.0
        };
        if haze <= 0.0 || self.soft.is_empty() {
            return sharp();
        }
        let less = LESS as f32;
        let (at, part) = place((x - self.at.0) / less - 0.5, (y - self.at.1) / less - 0.5, self.less);
        let soft = of(at.map(|n| self.soft[n][i]), part);
        // A part this small cannot be seen.
        if haze > 0.985 { soft } else { mix(sharp(), soft, haze) }
    }

    #[inline]
    pub fn soft(&self, x: f32, y: f32) -> Colour {
        if self.soft.is_empty() {
            return self.sharp(x, y);
        }
        let less = LESS as f32;
        let (at, part) = place((x - self.at.0) / less - 0.5, (y - self.at.1) / less - 0.5, self.less);
        let (a, b, c, d) = (self.soft[at[0]], self.soft[at[1]], self.soft[at[2]], self.soft[at[3]]);
        std::array::from_fn(|i| mix(mix(a[i], b[i], part.0), mix(c[i], d[i], part.0), part.1))
    }
}

#[inline]
pub fn mix(a: f32, b: f32, part: f32) -> f32 {
    a + (b - a) * part
}

/// The four pixels around a point and how far it is between them.
#[inline]
fn place(x: f32, y: f32, (w, h): (usize, usize)) -> ([usize; 4], (f32, f32)) {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let (left, top) = (x as usize, y as usize);
    let (right, bottom) = ((left + 1).min(w - 1), (top + 1).min(h - 1));
    ([top * w + left, top * w + right, bottom * w + left, bottom * w + right], (x - left as f32, y - top as f32))
}

fn shrink(from: &[[u8; 4]], (w, h): (usize, usize)) -> (Vec<Colour>, (usize, usize)) {
    let (sw, sh) = (w.div_ceil(LESS), h.div_ceil(LESS));
    let mut out = Vec::with_capacity(sw * sh);
    for y in 0..sh {
        for x in 0..sw {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for row in y * LESS..((y + 1) * LESS).min(h) {
                for p in &from[row * w + x * LESS..row * w + ((x + 1) * LESS).min(w)] {
                    (0..3).for_each(|c| sum[c] += p[c] as u32);
                    n += 1;
                }
            }
            out.push(sum.map(|s| s as f32 / (n * 255) as f32));
        }
    }
    (out, (sw, sh))
}

/// Blurs along the rows and turns the picture on its side.
fn across(from: &[Colour], to: &mut [Colour], (w, h): (usize, usize), wide: usize) {
    let part = 1.0 / (2 * wide + 1) as f32;
    for (y, row) in from.chunks_exact(w).enumerate() {
        let at = |x: isize| row[x.clamp(0, w as isize - 1) as usize];
        let mut sum = [0f32; 3];
        for x in -(wide as isize)..=wide as isize {
            let c = at(x);
            (0..3).for_each(|i| sum[i] += c[i]);
        }
        for x in 0..w {
            to[x * h + y] = sum.map(|s| s * part);
            let (new, old) = (at((x + wide + 1) as isize), at(x as isize - wide as isize));
            (0..3).for_each(|i| sum[i] += new[i] - old[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blur_keeps_plain_colour_and_softens_an_edge() {
        let plain = Backdrop::new(vec![[128, 64, 32, 255]; 64 * 32], (64, 32), (0.0, 0.0), 12.0);
        let c = plain.soft(3.0, 30.0);
        assert!((c[0] - 128.0 / 255.0).abs() < 1e-3 && (c[2] - 32.0 / 255.0).abs() < 1e-3, "{c:?}");
        let half = (0..96 * 32).map(|i| if i % 96 < 48 { [0, 0, 0, 255] } else { [255; 4] }).collect();
        let half = Backdrop::new(half, (96, 32), (10.0, 0.0), 12.0);
        assert!((half.soft(58.0, 16.0)[0] - 0.5).abs() < 0.06);
        assert!(half.soft(20.0, 16.0)[0] < 0.1 && half.sharp(60.0, 16.0)[0] == 1.0);
        assert!((half.light - 0.5).abs() < 0.02);
    }
}
