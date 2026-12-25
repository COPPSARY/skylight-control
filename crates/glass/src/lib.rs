//! Liquid glass and everything drawn on it, in software. The panel is small and
//! mostly still, so this costs less than waking a graphics card, looks the same
//! everywhere, and can be tested by comparing pictures.
pub mod controls;
pub mod glass;
pub mod icons;
pub mod layer;
pub mod motion;
pub mod paint;
pub mod shape;
pub mod soft;
mod stamp;
pub mod text;
pub mod theme;

pub use glass::{Glow, Material, Shadow};
pub use paint::{Painter, Rect};
pub use shape::Shape;
pub use soft::{Backdrop, Colour};
pub use theme::Theme;
pub use tiny_skia::Pixmap;
