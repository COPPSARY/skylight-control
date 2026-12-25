//! The glass itself. A pane is flat in the middle and curves down to its edge.
//! Light that comes through the curve is bent, so things behind it bunch up along
//! the edge, and the edge itself catches the light.
use crate::shape::{Edge, Shape};
use crate::soft::{brightness, mix, Backdrop, Colour};
use std::sync::OnceLock;
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub at: (f32, f32),
    pub radius: f32,
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub down: f32,
    pub soft: f32,
    pub strength: f32,
}

/// Lengths are in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Colour over what shows through, and how much of it.
    pub tint: Colour,
    pub cover: f32,
    /// 0 shows things behind as they are, 1 blurred.
    pub haze: f32,
    /// Above 1 brings out the colours behind.
    pub vivid: f32,
    /// How wide the curve along the edge is, and how far it bends light.
    pub bezel: f32,
    pub bend: f32,
    /// How much more blue bends than red.
    pub fringe: f32,
    /// How much clearer than the rest the very edge is.
    pub clear: f32,
    /// Makes what is behind larger.
    pub zoom: f32,
    /// Light on the edge, and how wide it is.
    pub rim: f32,
    pub pen: f32,
    /// Light that falls into the curve.
    pub sheen: f32,
    /// Everything together, to fade it.
    pub opacity: f32,
    pub glow: Option<Glow>,
    pub shadow: Option<Shadow>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            tint: [0.0; 3], cover: 0.0, haze: 1.0, vivid: 1.0, bezel: 1.0, bend: 0.0, fringe: 0.0, clear: 0.0, zoom: 1.0,
            rim: 0.0, pen: 1.0, sheen: 0.0, opacity: 1.0, glow: None, shadow: None,
        }
    }
}

const STEPS: usize = 256;
/// Ordinary glass.
const DENSITY: f32 = 1.5;

/// How far light is moved, from the edge (0) to where the pane is flat (1).
/// The greatest is 1.
fn bends() -> &'static [f32; STEPS + 1] {
    static TABLE: OnceLock<[f32; STEPS + 1]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut all: [f32; STEPS + 1] = std::array::from_fn(|i| {
            let x = (i as f32 / STEPS as f32).clamp(0.002, 1.0);
            let left = 1.0 - x;
            // A rounded square, which flows into the flat part.
            let height = (1.0 - left.powi(4)).powf(0.25);
            let slope = left.powi(3) / height.powi(3);
            let hit = slope.atan();
            let inside = (hit.sin() / DENSITY).asin();
            (hit - inside).tan() * (height + 0.35)
        });
        let most = all.iter().copied().fold(0.0, f32::max);
        all.iter_mut().for_each(|v| *v /= most);
        all[STEPS] = 0.0;
        all
    })
}

/// Less than one step of colour, so that dark gradients do not show bands.
const GRAIN: usize = 64;
fn grains() -> &'static [[f32; GRAIN]; GRAIN] {
    static TABLE: OnceLock<[[f32; GRAIN]; GRAIN]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|y| std::array::from_fn(|x| {
            let n = (x as f32 * 0.067_110_56 + y as f32 * 0.005_837_15).fract();
            (52.982_918 * n).fract() - 0.5
        }))
    })
}

/// How dark a shadow is, by how far it is from the shape in tenths of its softness.
fn falls() -> &'static [f32; 32] {
    static TABLE: OnceLock<[f32; 32]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| if i < 27 { (-(i as f32 / 10.0).powi(2) * 0.5).exp() - 0.026 } else { 0.0 }))
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Hands rows to several threads if there is enough to do. `work` gets one row and its number.
pub(crate) fn rows(all: &mut [[u8; 4]], wide: usize, area: usize, work: impl Fn(usize, &mut [[u8; 4]]) + Sync) {
    /// Pixels below which one thread is quicker than several.
    const ALONE: usize = 60_000;
    let tall = all.len() / wide.max(1);
    let threads = if area < ALONE { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get().min(6)) };
    if threads == 1 {
        return all.chunks_exact_mut(wide).enumerate().for_each(|(y, row)| work(y, row));
    }
    // Small parts, handed out as threads get done, because some cores are slower.
    let each = tall.div_ceil(threads * 4).max(1);
    let parts = std::sync::Mutex::new(all.chunks_mut(each * wide).enumerate());
    let next = || parts.lock().ok()?.next();
    let run = || {
        while let Some((n, part)) = next() {
            part.chunks_exact_mut(wide).enumerate().for_each(|(y, row)| work(n * each + y, row));
        }
    };
    std::thread::scope(|s| {
        (1..threads).for_each(|_| { s.spawn(run); });
        run();
    });
}

/// Draws a pane. `light` is where the light comes from, about one long.
pub fn draw(canvas: &mut Pixmap, behind: Option<&Backdrop>, shape: &Shape, m: &Material, light: (f32, f32)) {
    run(canvas, behind, shape, m, light, (false, false));
}

/// Draws a pane in front of what is on the canvas already, of which `behind` is a copy.
pub fn draw_over(canvas: &mut Pixmap, behind: &Backdrop, shape: &Shape, m: &Material, light: (f32, f32)) {
    run(canvas, Some(behind), shape, m, light, (false, true));
}

/// Only what a pane adds to whatever will be behind it, for a canvas that is still empty.
pub fn gleam(canvas: &mut Pixmap, shape: &Shape, m: &Material, light: (f32, f32)) {
    run(canvas, None, shape, m, light, (true, false));
}

fn run(canvas: &mut Pixmap, behind: Option<&Backdrop>, shape: &Shape, m: &Material, light: (f32, f32), (loose, over): (bool, bool)) {
    if m.opacity <= 0.0 || shape.half.0 <= 0.0 || shape.half.1 <= 0.0 {
        return;
    }
    let more = m.shadow.map_or(1.0, |s| s.soft * 2.6 + s.down.abs() + 1.0);
    let (w, h) = (canvas.width() as i32, canvas.height() as i32);
    let (left, top, right, bottom) = shape.bounds(more);
    let (left, top, right, bottom) = (left.clamp(0, w), top.clamp(0, h), right.clamp(0, w), bottom.clamp(0, h));
    if left >= right || top >= bottom {
        return;
    }
    let behind = behind.filter(|b| !b.is_empty());
    let pane = Pane { behind, shape, m, light, bends: bends(), grains: grains(), falls: falls(), loose, over };
    let all: &mut [[u8; 4]] = canvas.data_mut().as_chunks_mut().0;
    // One plain colour is hardly any work.
    let ease = if behind.is_none() && m.shadow.is_none() { 8 } else { 1 };
    let area = ((right - left) * (bottom - top)) as usize / ease;
    rows(&mut all[(top * w) as usize..(bottom * w) as usize], w as usize, area, |y, row| {
        pane.row(&mut row[left as usize..right as usize], left, top + y as i32);
    });
}

/// A line of `wide` pixels along the edge.
pub fn outline(canvas: &mut Pixmap, shape: &Shape, wide: f32, c: Colour, alpha: f32) {
    let (w, h) = (canvas.width() as i32, canvas.height() as i32);
    let (left, top, right, bottom) = shape.bounds(wide + 1.0);
    let (left, right) = (left.clamp(0, w) as usize, right.clamp(0, w) as usize);
    let (top, bottom) = (top.clamp(0, h) as usize, bottom.clamp(0, h) as usize);
    let all: &mut [[u8; 4]] = canvas.data_mut().as_chunks_mut().0;
    for y in top..bottom {
        for x in left..right {
            let away = shape.edge(x as f32 + 0.5, y as f32 + 0.5).away.abs();
            let on = (wide / 2.0 + 0.5 - away).clamp(0.0, 1.0);
            if on > 0.0 {
                over(&mut all[y * w as usize + x], c, on * alpha, 0.0);
            }
        }
    }
}

struct Pane<'a> {
    behind: Option<&'a Backdrop>,
    shape: &'a Shape,
    m: &'a Material,
    light: (f32, f32),
    bends: &'static [f32; STEPS + 1],
    grains: &'static [[f32; GRAIN]; GRAIN],
    falls: &'static [f32; 32],
    /// Only what it adds, for a canvas that is put on something later.
    loose: bool,
    /// What is behind it is what the canvas shows.
    over: bool,
}

impl Pane<'_> {
    fn row(&self, row: &mut [[u8; 4]], left: i32, y: i32) {
        // The pane bulges nowhere, so whatever lies between two flat pixels is flat.
        let flat = |i: usize| {
            self.shape.edge((left + i as i32) as f32 + 0.5, y as f32 + 0.5).away <= -self.m.bezel
        };
        let still = self.m.zoom == 1.0 && self.m.haze >= 1.0 && self.m.opacity >= 1.0;
        let tint = self.tint().is_some();
        let plain = self.m.glow.is_none() && (tint || !self.loose && (self.behind.is_none() || still));
        let from = if plain { (0..row.len()).find(|i| flat(*i)) } else { None };
        let Some(from) = from else { return self.part(row, left, y) };
        let to = (from..row.len()).rfind(|i| flat(*i)).unwrap_or(from) + 1;
        self.part(&mut row[..from], left, y);
        self.middle(&mut row[from..to], left + from as i32, y);
        self.part(&mut row[to..], left + to as i32, y);
    }

    /// How much of its colour the flat part puts over what is there, if that is all it does.
    fn tint(&self) -> Option<f32> {
        let clear = self.over && self.m.haze <= 0.0 && self.m.zoom == 1.0 && self.m.vivid == 1.0;
        (self.loose || clear).then_some(self.m.cover * self.m.opacity)
    }

    /// The flat part, where neighbours are so alike that most of the work is shared.
    fn middle(&self, row: &mut [[u8; 4]], left: i32, y: i32) {
        let grains = &self.grains[y as usize % GRAIN];
        let tone = |c: Colour| -> Colour {
            let grey = brightness(c);
            let c: Colour = c.map(|v| (grey + (v - grey) * self.m.vivid).max(0.0));
            std::array::from_fn(|i| (mix(c[i], self.m.tint[i], self.m.cover) * 255.0).clamp(0.0, 254.9) + 0.5)
        };
        if let Some(alpha) = self.tint() {
            let c = self.m.tint.map(|v| (v * 255.0 + 0.5) as u8);
            return blend(row, [c[0], c[1], c[2], 255], alpha);
        }
        let Some(b) = self.behind else {
            let c = tone([0.0; 3]).map(|v| v as u8);
            return blend(row, [c[0], c[1], c[2], 255], self.m.opacity);
        };
        const STEP: usize = 8;
        // In parts of 65536, which only needs whole numbers from here on.
        let whole = |c: Colour| c.map(|v| (v * 65536.0) as i32);
        let see = |x: usize| whole(tone(b.soft((left + x as i32) as f32 + 0.5, y as f32 + 0.5)));
        let mut now = see(0);
        for (n, part) in row.chunks_mut(STEP).enumerate() {
            let next = see((n + 1) * STEP);
            let by: [i32; 3] = std::array::from_fn(|c| (next[c] - now[c]) / STEP as i32);
            let first = left as usize + n * STEP;
            let grain: [i32; STEP] = std::array::from_fn(|i| (grains[(first + i) % GRAIN] * 65500.0) as i32);
            let line = |c: usize| -> [u32; STEP] {
                std::array::from_fn(|i| ((now[c] + by[c] * i as i32 + grain[i]) >> 16) as u32)
            };
            let (r, g, b) = (line(0), line(1), line(2));
            let done: [u32; STEP] = std::array::from_fn(|i| r[i] | g[i] << 8 | b[i] << 16 | 0xff000000);
            for (to, c) in part.iter_mut().zip(done) {
                *to = c.to_le_bytes();
            }
            now = next;
        }
    }

    fn part(&self, row: &mut [[u8; 4]], left: i32, y: i32) {
        let py = y as f32 + 0.5;
        let grains = &self.grains[y as usize % GRAIN];
        for (i, to) in row.iter_mut().enumerate() {
            let x = left + i as i32;
            let px = x as f32 + 0.5;
            let outside = (px - self.shape.center.0).abs() > self.shape.half.0 + 1.0
                || (py - self.shape.center.1).abs() > self.shape.half.1 + 1.0;
            let edge = if outside { Edge { away: 1.0, out: (0.0, 0.0) } } else { self.shape.edge(px, py) };
            let solid = (0.5 - edge.away).clamp(0.0, 1.0);
            if solid < 1.0 {
                if let Some(s) = self.m.shadow.filter(|s| s.strength > 0.0) {
                    let away = self.shape.edge(px, py - s.down).away.max(0.0) / s.soft * 10.0;
                    let n = (away as usize).min(30);
                    if n < 27 {
                        let fall = mix(self.falls[n], self.falls[n + 1], away - n as f32);
                        let stay = 1.0 - s.strength * fall * (1.0 - solid) * self.m.opacity;
                        let stay = (stay * 256.0) as u32;
                        *to = [dim(to[0], stay), dim(to[1], stay), dim(to[2], stay), 255 - dim(255 - to[3], stay)];
                    }
                }
            }
            if solid > 0.0 {
                let deep = (-edge.away / self.m.bezel).clamp(0.0, 1.0);
                let shine = self.shine(px, py, edge, deep);
                if self.loose {
                    let c = self.m.tint.map(|v| v + (1.0 - v) * shine);
                    over(to, c, solid * self.m.opacity * (1.0 - (1.0 - self.m.cover) * (1.0 - shine)), 0.0);
                    continue;
                }
                // Light over light, so it never clips.
                let c = self.colour(px, py, edge.out, deep).map(|v| v + (1.0 - v).max(0.0) * shine);
                over(to, c, solid * self.m.opacity, grains[x as usize % GRAIN]);
            }
        }
    }

    #[inline]
    fn colour(&self, x: f32, y: f32, out: (f32, f32), deep: f32) -> Colour {
        let m = self.m;
        let at = deep * STEPS as f32;
        let i = at as usize;
        let part = at - i as f32;
        let bend = if i >= STEPS { 0.0 } else { mix(self.bends[i], self.bends[i + 1], part) * m.bend };
        let thin = m.clear * (1.0 - deep) * (1.0 - deep);
        let haze = m.haze * (1.0 - thin);
        let mut c = [0.0; 3];
        if let Some(b) = self.behind {
            // The flat part only makes things larger.
            let (cx, cy) = self.shape.center;
            let (zx, zy) = (cx + (x - cx) / m.zoom, cy + (y - cy) / m.zoom);
            let see = |i: usize, bend: f32| b.one(i, zx - out.0 * bend, zy - out.1 * bend, haze);
            // Red bends less than blue.
            let apart = if bend > 0.25 { m.fringe * bend } else { 0.0 };
            c = [see(0, bend - apart), see(1, bend), see(2, bend + apart)];
            if m.vivid != 1.0 {
                let grey = brightness(c);
                c = c.map(|v| (grey + (v - grey) * m.vivid).max(0.0));
            }
        }
        for (v, tint) in c.iter_mut().zip(m.tint) {
            *v = mix(*v, tint, m.cover * (1.0 - thin * 0.5));
        }
        c
    }

    /// Light on the pane itself, from 0 to 1.
    #[inline]
    fn shine(&self, x: f32, y: f32, Edge { away, out }: Edge, deep: f32) -> f32 {
        let m = self.m;
        let mut add = 0.0;
        if deep < 1.0 {
            // Both the edge that faces the light and the one across from it shine.
            let facing = out.0 * self.light.0 + out.1 * self.light.1;
            let (to, from) = (facing.max(0.0), (-facing).max(0.0));
            if m.rim > 0.0 && -away < m.pen + 0.9 {
                let lit = 0.16 + 0.84 * to * to + 0.5 * from * from * from;
                add += m.rim * lit * smooth(m.pen + 0.9, m.pen * 0.35, -away) * smooth(-0.2, 0.5, -away);
            }
            let left = 1.0 - deep;
            add += m.sheen * left * left * left * (0.35 + 0.65 * to);
        }
        if let Some(g) = m.glow {
            let far = ((x - g.at.0).powi(2) + (y - g.at.1).powi(2)) / (g.radius * g.radius);
            add += g.strength * (-far * 2.2).exp();
        }
        add.min(1.0)
    }
}

#[inline]
fn dim(v: u8, stay: u32) -> u8 {
    ((v as u32 * stay + 128) >> 8) as u8
}

/// Puts one colour over a row.
fn blend(row: &mut [[u8; 4]], c: [u8; 4], alpha: f32) {
    let part = (alpha.clamp(0.0, 1.0) * 256.0).round() as u32;
    if part >= 256 {
        return row.fill(c);
    }
    // Two of the four at a time.
    let (c, stay) = (u32::from_le_bytes(c), 256 - part);
    let (even, odd) = ((c & 0xff00ff) * part + 0x800080, (c >> 8 & 0xff00ff) * part + 0x800080);
    for to in row {
        let old = u32::from_le_bytes(*to);
        let (even, odd) = (even + (old & 0xff00ff) * stay, odd + (old >> 8 & 0xff00ff) * stay);
        *to = ((even >> 8 & 0xff00ff) | (odd & 0xff00ff00)).to_le_bytes();
    }
}

/// Puts a colour over a premultiplied pixel.
#[inline]
fn over(to: &mut [u8; 4], c: Colour, alpha: f32, grain: f32) {
    let stay = 1.0 - alpha;
    for i in 0..3 {
        to[i] = (c[i].min(1.0) * alpha * 255.0 + to[i] as f32 * stay + 0.5 + grain * alpha) as u8;
    }
    to[3] = (alpha * 255.0 + to[3] as f32 * stay + 0.5) as u8;
    // Grain must not make a colour brighter than its own alpha.
    for i in 0..3 {
        to[i] = to[i].min(to[3]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stripes(w: usize, h: usize) -> Backdrop {
        let all = (0..w * h).map(|i| if (i % w / 8).is_multiple_of(2) { [255; 4] } else { [0, 0, 0, 255] }).collect();
        Backdrop::new(all, (w, h), (0.0, 0.0), 0.0)
    }
    fn at(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let c = p.pixel(x, y).unwrap();
        [c.red(), c.green(), c.blue(), c.alpha()]
    }

    #[test]
    fn light_bends_most_near_the_edge() {
        let b = bends();
        assert_eq!(b[STEPS], 0.0);
        assert!(b[40] > b[120] && b[120] > b[220], "{} {} {}", b[40], b[120], b[220]);
        assert!(b.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn the_middle_is_clear_and_the_edge_is_not() {
        // Brighter to the right, so a colour tells where the light came from.
        let ramp = (0..200 * 100).map(|i| [(i % 200) as u8, 0, 0, 255]).collect();
        let behind = Backdrop::new(ramp, (200, 100), (0.0, 0.0), 0.0);
        let mut p = Pixmap::new(200, 100).unwrap();
        let shape = Shape::new((20.0, 20.0, 160.0, 60.0), 30.0);
        let m = Material { haze: 0.0, bezel: 16.0, bend: 14.0, ..Default::default() };
        draw(&mut p, Some(&behind), &shape, &m, (0.0, -1.0));
        let moved: Vec<i32> = (0..200).map(|x| at(&p, x, 50)[0] as i32 - x as i32).collect();
        assert!(moved[40..160].iter().all(|m| m.abs() <= 1), "the flat part changes nothing");
        assert!((7..=14).contains(&moved[21]) && (-14..=-7).contains(&moved[178]), "{} {}", moved[21], moved[178]);
        assert!(moved[21..36].windows(2).all(|m| m[1] <= m[0] + 1), "less and less: {:?}", &moved[21..36]);
        assert_eq!(at(&p, 5, 5), [0; 4], "nothing outside");
    }

    #[test]
    fn colours_stay_valid() {
        let behind = stripes(120, 80);
        let mut p = Pixmap::new(120, 80).unwrap();
        let m = Material {
            cover: 0.7, vivid: 1.8, bezel: 20.0, bend: 18.0, fringe: 0.1, rim: 1.0, sheen: 0.5, opacity: 0.6,
            glow: Some(Glow { at: (60.0, 40.0), radius: 30.0, strength: 0.6 }),
            shadow: Some(Shadow { down: 6.0, soft: 8.0, strength: 0.5 }),
            ..Default::default()
        };
        draw(&mut p, Some(&behind), &Shape::new((20.0, 20.0, 80.0, 40.0), 12.0), &m, (-0.6, -0.8));
        assert!(p.pixels().iter().all(|c| c.red().max(c.green()).max(c.blue()) <= c.alpha()));
        assert!(at(&p, 60, 66)[3] > 20, "a shadow below");
    }

    #[test]
    fn a_tint_is_the_same_the_quick_way() {
        let mut quick = Pixmap::new(200, 90).unwrap();
        let all: &mut [[u8; 4]] = quick.data_mut().as_chunks_mut().0;
        all.iter_mut().enumerate().for_each(|(i, p)| *p = [(i % 200) as u8, (i / 200 * 2) as u8, 90, 255]);
        let mut slow = quick.clone();
        let behind = Backdrop::of(&quick, (0, 0, 200, 90), 0.0);
        let shape = Shape::new((20.0, 15.0, 160.0, 57.0), 28.0);
        let m = Material { tint: [1.0; 3], cover: 0.1, haze: 0.0, bezel: 13.0, bend: 7.0, rim: 0.3, sheen: 0.1, ..Default::default() };
        draw_over(&mut quick, &behind, &shape, &m, (-0.5, -0.8));
        draw(&mut slow, Some(&behind), &shape, &m, (-0.5, -0.8));
        let most = quick.data().iter().zip(slow.data()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(most <= 1, "{most}");
    }

    #[test]
    fn several_threads_draw_the_same() {
        let behind = stripes(700, 400);
        let shape = Shape::new((10.0, 10.0, 680.0, 380.0), 40.0);
        let m = Material { cover: 0.5, bezel: 30.0, bend: 20.0, ..Default::default() };
        let mut whole = Pixmap::new(700, 400).unwrap();
        draw(&mut whole, Some(&behind), &shape, &m, (0.0, -1.0));
        // Row by row, each small enough for one thread.
        let mut rows = Pixmap::new(700, 400).unwrap();
        let pane = Pane { behind: Some(&behind), shape: &shape, m: &m, light: (0.0, -1.0), bends: bends(), grains: grains(), falls: falls(), loose: false, over: false };
        for (y, row) in rows.data_mut().as_chunks_mut().0.as_chunks_mut::<700>().0.iter_mut().enumerate() {
            pane.row(row, 0, y as i32);
        }
        assert!(whole.data() == rows.data());
    }
}
