//! Rounded boxes as distances. Everything glass does depends on how far a pixel
//! is from the edge, and which way the edge faces there.

/// In pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub center: (f32, f32),
    pub half: (f32, f32),
    pub radius: f32,
    /// 2 is part of a circle. Higher flows into the sides without a visible start.
    power: f32,
}

const FLOW: f32 = 2.5;

/// Distance to the edge, negative inside, and the way out from there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub away: f32,
    pub out: (f32, f32),
}

impl Shape {
    pub fn new((x, y, w, h): (f32, f32, f32, f32), radius: f32) -> Self {
        let half = (w.max(0.0) / 2.0, h.max(0.0) / 2.0);
        let most = half.0.min(half.1);
        // Corners that flow need more room than round ones. Capsules have none left.
        let flow = ((most - radius) / (radius * 0.25).max(0.01)).clamp(0.0, 1.0);
        Self {
            center: (x + half.0, y + half.1),
            half,
            radius: (radius * (1.0 + 0.22 * flow)).min(most),
            power: if flow == 1.0 { FLOW } else { 2.0 + (FLOW - 2.0) * flow },
        }
    }

    pub fn edge(&self, x: f32, y: f32) -> Edge {
        let (dx, dy) = (x - self.center.0, y - self.center.1);
        let (sx, sy) = (1f32.copysign(dx), 1f32.copysign(dy));
        let qx = dx.abs() - (self.half.0 - self.radius);
        let qy = dy.abs() - (self.half.1 - self.radius);
        if qx <= 0.0 || qy <= 0.0 {
            return if qx > qy {
                Edge { away: qx - self.radius, out: (sx, 0.0) }
            } else {
                Edge { away: qy - self.radius, out: (0.0, sy) }
            };
        }
        if self.power == 2.0 {
            let long = (qx * qx + qy * qy).sqrt().max(1e-4);
            return Edge { away: long - self.radius, out: (sx * qx / long, sy * qy / long) };
        }
        if self.power == FLOW {
            // The same as below, without the slow general powers.
            let (rx, ry) = (qx.sqrt(), qy.sqrt());
            let sum = qx * qx * rx + qy * qy * ry;
            // Two steps from the length for a circle, which is close already.
            let mut long = (qx * qx + qy * qy).sqrt().max(1e-3);
            for _ in 0..2 {
                let slope = long * long.sqrt();
                long -= (long * slope - sum) / (FLOW * slope);
            }
            let part = 1.0 / (long * long.sqrt());
            let (gx, gy) = (qx * rx * part, qy * ry * part);
            let steep = (gx * gx + gy * gy).sqrt().max(1e-4);
            return Edge { away: (long - self.radius) / steep, out: (sx * gx / steep, sy * gy / steep) };
        }
        let long = (qx.powf(self.power) + qy.powf(self.power)).powf(1.0 / self.power).max(1e-4);
        let gx = (qx / long).powf(self.power - 1.0);
        let gy = (qy / long).powf(self.power - 1.0);
        // The slope is not 1 everywhere, so make it one for even edges.
        let steep = (gx * gx + gy * gy).sqrt().max(1e-4);
        Edge { away: (long - self.radius) / steep, out: (sx * gx / steep, sy * gy / steep) }
    }

    /// Smallest box of whole pixels with `more` around it: left, top, right, bottom.
    pub fn bounds(&self, more: f32) -> (i32, i32, i32, i32) {
        (
            (self.center.0 - self.half.0 - more).floor() as i32,
            (self.center.1 - self.half.1 - more).floor() as i32,
            (self.center.0 + self.half.0 + more).ceil() as i32,
            (self.center.1 + self.half.1 + more).ceil() as i32,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distances_and_directions() {
        let s = Shape::new((0.0, 0.0, 200.0, 100.0), 30.0);
        assert_eq!(s.edge(100.0, 0.0), Edge { away: 0.0, out: (0.0, -1.0) });
        assert_eq!(s.edge(190.0, 50.0), Edge { away: -10.0, out: (1.0, 0.0) });
        assert!(s.edge(1.0, 1.0).away > 0.0, "the corner is cut off");
        let e = s.edge(195.0, 95.0);
        assert!((e.out.0 - e.out.1).abs() < 0.05 && (e.out.0.hypot(e.out.1) - 1.0).abs() < 1e-3);
    }
    #[test]
    fn the_short_way_agrees_with_powers() {
        let s = Shape::new((0.0, 0.0, 400.0, 400.0), 60.0);
        assert_eq!(s.power, FLOW);
        for (x, y) in [(10.0, 12.0), (2.0, 50.0), (35.0, 30.0), (70.0, 5.0), (-20.0, -9.0), (-3.0, 70.0)] {
            let (qx, qy) = (s.radius - x, s.radius - y);
            let long = (qx.powf(FLOW) + qy.powf(FLOW)).powf(1.0 / FLOW);
            let slope = ((qx / long).powf(2.0 * FLOW - 2.0) + (qy / long).powf(2.0 * FLOW - 2.0)).sqrt();
            let away = (long - s.radius) / slope;
            assert!((s.edge(x, y).away - away).abs() < 0.01, "{x} {y}: {} {away}", s.edge(x, y).away);
        }
    }
    #[test]
    fn a_capsule_ends_in_circles() {
        let s = Shape::new((0.0, 0.0, 100.0, 40.0), 99.0);
        assert_eq!((s.radius, s.power), (20.0, 2.0));
        let at = 20.0 - 20.0 / 2f32.sqrt();
        assert!(s.edge(at, at).away.abs() < 1e-3);
    }
}
