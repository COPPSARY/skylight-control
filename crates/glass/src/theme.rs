//! The look: between plain black and clear glass.
use crate::glass::{Material, Shadow};
use crate::paint::WHITE;
use crate::soft::{mix, Colour};

pub const GREEN: Colour = [0.19, 0.82, 0.35];
pub const YELLOW: Colour = [1.0, 0.84, 0.04];
pub const ORANGE: Colour = [1.0, 0.62, 0.04];
pub const RED: Colour = [1.0, 0.27, 0.23];
pub const BLUE: Colour = [0.04, 0.52, 1.0];
pub const GREY: Colour = [0.62, 0.62, 0.66];

/// Outer corners of anything as large as a panel, in DIPs.
pub const CORNER: f32 = 42.0;
/// Standard deviation of the blur behind panes, in DIPs.
pub const BLUR: f32 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// From 0, as clear as text can stand, to 1, black.
    pub black: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self { black: 1.0 }
    }
}

impl Theme {
    /// Nothing shows through, so nobody has to look at what is behind.
    pub fn solid(&self) -> bool {
        self.black >= 0.995
    }

    /// A pane in front of the desktop. `light` is how bright it is behind there.
    pub fn pane(&self, light: f32) -> Material {
        let glass = 1.0 - self.black;
        let cover = mix(0.42, 1.0, self.black.powf(0.95));
        Material {
            tint: [0.022, 0.022, 0.030],
            // White text has to stay easy to read in front of a white window.
            cover: (cover + 0.16 * light * glass).min(1.0),
            haze: 1.0, vivid: 1.55, bezel: 20.0, bend: 30.0, fringe: 0.07,
            // In front of white, a clear edge would only look washed out.
            clear: 0.75 * glass.min(0.5) * 2.0 * (1.0 - light * 0.9),
            rim: mix(0.62, 0.26, self.black), pen: 0.9, sheen: 0.13 * glass,
            shadow: Some(Shadow { down: 7.0, soft: 13.0, strength: mix(0.30, 0.20, light) }),
            ..Default::default()
        }
    }

    /// A button that lies on a pane.
    pub fn button(&self) -> Material {
        Material {
            tint: WHITE, cover: 0.10, haze: 0.0, bezel: 9.0, bend: 5.0,
            rim: 0.34, pen: 0.7, sheen: 0.05, ..Default::default()
        }
    }

    /// Clear glass that was lifted off the pane. `lift` runs from 0 to 1. It starts as
    /// nothing at all rather than see-through, or things behind it would show twice.
    pub fn lens(&self, lift: f32) -> Material {
        let on = lift.clamp(0.0, 1.2);
        let light = on.min(1.0);
        Material {
            tint: WHITE, cover: 0.03 * light, haze: 0.0, vivid: 1.0 + 0.1 * light, bezel: 13.0, bend: 9.0 * on,
            fringe: 0.06, zoom: 1.0 + 0.07 * on, rim: 0.95 * light, pen: 0.9, sheen: 0.16 * light,
            shadow: Some(Shadow { down: 3.0, soft: 6.0, strength: 0.34 * light }),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Backdrop, Painter, Pixmap, Rect};

    /// How well two colours can be told apart, as defined by WCAG.
    fn contrast(a: Colour, b: Colour) -> f32 {
        let light = |c: Colour| {
            let c = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
            crate::soft::brightness(c) + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn text_can_be_read_in_front_of_anything() {
        let text = crate::text::Text::new();
        for back in [[255u8, 255, 255, 255], [0, 0, 0, 255], [255, 230, 0, 255], [90, 200, 255, 255]] {
            for black in [0.0, 0.5, 1.0] {
                let mut p = Pixmap::new(120, 120).unwrap();
                p.data_mut().as_chunks_mut().0.fill(back);
                let behind = Backdrop::of(&p, (0, 0, 120, 120), BLUR);
                let m = Theme { black }.pane(behind.light);
                Painter::new(&mut p, &text, 1.0, (0.0, 0.0)).pane(Rect { x: 10.0, y: 10.0, w: 100.0, h: 100.0 }, 20.0, &m, Some(&behind));
                let c = p.pixel(60, 60).unwrap();
                let c = [c.red(), c.green(), c.blue()].map(|v| v as f32 / 255.0);
                let quiet = c.map(|v| mix(v, 1.0, 0.6));
                assert!(contrast(c, WHITE) > 4.5, "{back:?} {black}: {}", contrast(c, WHITE));
                if black >= 0.5 {
                    assert!(contrast(c, quiet) > 4.5, "{back:?} {black}: {}", contrast(c, quiet));
                }
            }
        }
    }
}
