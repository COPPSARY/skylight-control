//! Icons on a 24 x 24 grid, filled and edged with a round pen so
//! corners stay soft at any size.
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform};

pub struct Icon {
    /// Absolute `M`, `L`, `C` and `Z` commands.
    fill: &'static str,
    /// Open strokes, same commands.
    line: &'static str,
    /// Edge pen for `fill`, stroke pen for `line`.
    pen: (f32, f32),
}

impl Icon {
    /// The same for the same icon in the same size.
    pub(crate) fn key(&self, size: f32) -> (usize, usize, u32) {
        (self.fill.as_ptr() as usize, self.line.as_ptr() as usize, size.to_bits())
    }
}

/// Draws into a square of `size` at the origin of `by`.
pub fn draw(on: &mut PixmapMut, icon: &Icon, size: f32, ink: &Paint, by: Transform) {
    let by = by.pre_scale(size / 24.0, size / 24.0);
    let mut stroke = |path: &Path, width| {
        let pen = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        if width > 0.0 {
            on.stroke_path(path, ink, &pen, by, None);
        }
    };
    let (fill, line) = (path(icon.fill), path(icon.line));
    if let Some(p) = &fill {
        stroke(p, icon.pen.0);
    }
    if let Some(p) = &line {
        stroke(p, icon.pen.1);
    }
    if let Some(p) = &fill {
        on.fill_path(p, ink, FillRule::Winding, by, None);
    }
}

/// Reads absolute `M`, `L`, `C` and `Z` commands.
fn path(source: &str) -> Option<Path> {
    let mut out = PathBuilder::new();
    let mut words = source.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let (command, first) = word.split_at(1);
        let mut n: Vec<f32> = first.parse().into_iter().collect();
        while let Some(v) = words.peek().and_then(|w| w.parse().ok()) {
            n.push(v);
            words.next();
        }
        match command {
            "M" => out.move_to(n[0], n[1]),
            "L" => out.line_to(n[0], n[1]),
            "C" => out.cubic_to(n[0], n[1], n[2], n[3], n[4], n[5]),
            _ => out.close(),
        }
    }
    out.finish()
}

// ---------- from Skylight ----------

pub const PLAY: Icon = Icon { fill: "M7.5 5 L19 12 L7.5 19 Z", line: "", pen: (2.6, 0.0) };
pub const SPEAKER: Icon = Icon {
    fill: "M3.5 9.8 L6.5 9.8 L10.8 6 L10.8 18 L6.5 14.2 L3.5 14.2 Z",
    line: "M14.4 9 C16 10.7 16 13.3 14.4 15 M17.2 6.6 C20.3 9.6 20.3 14.4 17.2 17.4",
    pen: (1.6, 1.8),
};
pub const HEADPHONES: Icon = Icon {
    fill: "M5 14 L7 14 L7 18.6 L5 18.6 Z M17 14 L19 14 L19 18.6 L17 18.6 Z",
    line: "M4.4 15 C3.4 1.8 20.6 1.8 19.6 15", pen: (2.2, 1.9),
};
pub const BELL: Icon = Icon {
    fill: "M6.4 16 C7.8 14 7.4 12.4 7.6 10.2 C7.9 4.6 16.1 4.6 16.4 10.2 C16.6 12.4 16.2 14 17.6 16 Z",
    line: "M10.6 19.6 C11.4 20.4 12.6 20.4 13.4 19.6", pen: (1.6, 1.8),
};
pub const CHECK: Icon = Icon { fill: "", line: "M5.5 12.8 L10 17.2 L18.5 7.2", pen: (0.0, 2.6) };
pub const ALERT: Icon = Icon {
    fill: "M12 17.9 L12.01 17.9 L12 17.91 Z", line: "M12 5.6 L12 13.4", pen: (2.8, 2.6),
};
/// Settings.
pub const GEAR: Icon = Icon {
    fill: "", pen: (0.0, 3.0),
    line: "M17.3 12 C17.3 14.93 14.93 17.3 12 17.3 C9.07 17.3 6.7 14.93 6.7 12 C6.7 9.07 9.07 6.7 12 6.7 C14.93 6.7 17.3 9.07 17.3 12 Z \
           M18 12 L19.7 12 M16.24 16.24 L17.44 17.44 M12 18 L12 19.7 M7.76 16.24 L6.56 17.44 M6 12 L4.3 12 M7.76 7.76 L6.56 6.56 M12 6 L12 4.3 M16.24 7.76 L17.44 6.56",
};
/// Three sliders, for the sound list.
pub const MIXER: Icon = Icon {
    fill: "M8.2 5.2 L8.2 7.8 L9 7.8 L9 5.2 Z M15 10.7 L15 13.3 L15.8 13.3 L15.8 10.7 Z M10.2 16.2 L10.2 18.8 L11 18.8 L11 16.2 Z",
    line: "M4 6.5 L20 6.5 M4 12 L20 12 M4 17.5 L20 17.5", pen: (2.6, 1.7),
};
pub const STAR: Icon = Icon { fill: STAR_SHAPE, line: "", pen: (1.6, 0.0) };
pub const BACK: Icon = Icon { fill: "", line: "M14.6 5.6 L8.2 12 L14.6 18.4", pen: (0.0, 2.4) };
pub const MORE: Icon = Icon { fill: "", line: "M9.4 5.6 L15.8 12 L9.4 18.4", pen: (0.0, 2.2) };
pub const GO: Icon = Icon {
    fill: "", line: "M7 17 L17 7 M9 7 L17 7 L17 15", pen: (0.0, 2.2),
};
pub const MIC: Icon = Icon { fill: MIC_BODY, line: MIC_STAND, pen: (0.6, 1.9) };
pub const MIC_OFF: Icon = Icon {
    fill: MIC_BODY,
    line: "M6 11.5 C6 15 8.7 17.5 12 17.5 C15.3 17.5 18 15 18 11.5 M12 17.5 L12 20.5 M4.5 4 L19.5 20",
    pen: (0.6, 1.9),
};
pub const BOLT: Icon = Icon { fill: "M13.4 3.4 L6 13.4 L11.2 13.4 L10.6 20.6 L18 10.6 L12.8 10.6 Z", line: "", pen: (1.4, 0.0) };
pub const LEAF: Icon = Icon {
    fill: "M19.4 4.6 C10 4.6 5 8.4 5 13.4 C5 16.6 7.4 18.6 10.4 18.6 C16.4 18.6 19.4 13 19.4 4.6 Z",
    line: "M4.4 20.4 C6 16.6 9 13 13.4 10.6", pen: (0.8, 1.6),
};
/// Dial, for the power mode.
pub const GAUGE: Icon = Icon {
    fill: "M12 13.4 L12.01 13.4 L12 13.41 Z",
    line: "M5.6 18.4 C2.6 15 3 9.6 6.6 6.8 C10 4.2 14.6 4.2 17.6 7 C21 10.2 21.2 15 18.4 18.4 M12 13.4 L15.4 9.6",
    pen: (3.0, 1.9),
};
/// A memory chip: a square with its legs.
pub const MEMORY: Icon = Icon {
    fill: "",
    line: "M7 7 L17 7 L17 17 L7 17 Z M10 3.5 L10 7 M14 3.5 L14 7 M10 17 L10 20.5 M14 17 L14 20.5 \
           M3.5 10 L7 10 M3.5 14 L7 14 M17 10 L20.5 10 M17 14 L20.5 14",
    pen: (0.0, 2.0),
};
pub const BLUETOOTH: Icon = Icon { fill: "", line: "M7 8 L17 16 L12 20.4 L12 3.6 L17 8 L7 16", pen: (0.0, 1.9) };
pub const EARBUDS: Icon = Icon {
    fill: "M9.4 5.2 C6.6 4.4 4 6 4 8.8 C4 11.4 6 12.8 8 12.4 L8 18.4 C8 19.8 10 19.8 10 18.4 L10 8.4 Z \
           M14.6 5.2 C17.4 4.4 20 6 20 8.8 C20 11.4 18 12.8 16 12.4 L16 18.4 C16 19.8 14 19.8 14 18.4 L14 8.4 Z",
    line: "", pen: (0.8, 0.0),
};
pub const KEYBOARD: Icon = Icon {
    fill: "", pen: (0.0, 1.8),
    line: "M5 6.6 L19 6.6 C20.4 6.6 21 7.4 21 8.6 L21 15.4 C21 16.6 20.4 17.4 19 17.4 L5 17.4 C3.6 17.4 3 16.6 3 15.4 L3 8.6 C3 7.4 3.6 6.6 5 6.6 Z \
           M6.8 10.2 L6.81 10.2 M10.2 10.2 L10.21 10.2 M13.6 10.2 L13.61 10.2 M17 10.2 L17.01 10.2 M8.6 14 L15.4 14",
};
pub const MOUSE: Icon = Icon {
    fill: "", line: "M12 3.4 C15.4 3.4 17.4 5.8 17.4 9 L17.4 15 C17.4 18.2 15.4 20.6 12 20.6 C8.6 20.6 6.6 18.2 6.6 15 L6.6 9 C6.6 5.8 8.6 3.4 12 3.4 Z M12 7 L12 10",
    pen: (0.0, 1.9),
};
pub const GAMEPAD: Icon = Icon {
    fill: "", pen: (0.0, 1.8),
    line: "M8 6.8 L16 6.8 C19 6.8 20.4 9 21 13 C21.6 16.6 20.4 18.4 18.6 18.4 C16.6 18.4 16 15.4 14.4 15.4 L9.6 15.4 C8 15.4 7.4 18.4 5.4 18.4 C3.6 18.4 2.4 16.6 3 13 C3.6 9 5 6.8 8 6.8 Z \
           M8.4 9.4 L8.4 12.6 M6.8 11 L10 11 M15.6 11 L15.61 11",
};
pub const PHONE: Icon = Icon {
    fill: "", line: "M9 3 L15 3 C16.6 3 17.4 3.8 17.4 5.4 L17.4 18.6 C17.4 20.2 16.6 21 15 21 L9 21 C7.4 21 6.6 20.2 6.6 18.6 L6.6 5.4 C6.6 3.8 7.4 3 9 3 Z M11 5.6 L13 5.6",
    pen: (0.0, 1.9),
};
pub const WATCH: Icon = Icon {
    fill: "", line: "M9 6.6 L15 6.6 C16.6 6.6 17.4 7.4 17.4 9 L17.4 15 C17.4 16.6 16.6 17.4 15 17.4 L9 17.4 C7.4 17.4 6.6 16.6 6.6 15 L6.6 9 C6.6 7.4 7.4 6.6 9 6.6 Z M9 3.4 L15 3.4 M9 20.6 L15 20.6 M12 9.6 L12 12.2 L13.8 13.4",
    pen: (0.0, 1.8),
};
pub const DROP: Icon = Icon { fill: "M12 3.8 C15.4 8 17.8 11 17.8 14.4 C17.8 17.8 15.2 20.2 12 20.2 C8.8 20.2 6.2 17.8 6.2 14.4 C6.2 11 8.6 8 12 3.8 Z", line: "", pen: (1.0, 0.0) };
pub const PHOTO: Icon = Icon {
    fill: "M5 17.6 L9.4 12.4 L12.2 15.4 L15 12.4 L19 17.6 Z M8.4 8.6 L8.41 8.6 L8.4 8.61 Z", pen: (1.8, 1.8),
    line: "M6 4.6 L18 4.6 C20 4.6 20.8 5.4 20.8 7.4 L20.8 16.6 C20.8 18.6 20 19.4 18 19.4 L6 19.4 C4 19.4 3.2 18.6 3.2 16.6 L3.2 7.4 C3.2 5.4 4 4.6 6 4.6 Z",
};
pub const TIMER: Icon = Icon {
    fill: "", line: "M12 6 C16.4 6 19.4 9 19.4 13.2 C19.4 17.4 16.4 20.4 12 20.4 C7.6 20.4 4.6 17.4 4.6 13.2 C4.6 9 7.6 6 12 6 Z M12 9.6 L12 13.2 L14.4 14.8 M10 3.4 L14 3.4",
    pen: (0.0, 1.9),
};
/// Two arrows going round, for what comes back every day.
pub const REPEAT: Icon = Icon { fill: "", line: "M5 11.4 C5 8.6 6.8 7 9.4 7 L18 7 M15.4 4.4 L18 7 L15.4 9.6 M19 12.6 C19 15.4 17.2 17 14.6 17 L6 17 M8.6 14.4 L6 17 L8.6 19.6", pen: (0.0, 2.0) };
pub const CROSS: Icon = Icon { fill: "", line: "M7 7 L17 17 M17 7 L7 17", pen: (0.0, 2.6) };
/// The arrow of a mouse, its tip at the upper left.
pub const POINTER: Icon = Icon { fill: "M5 3 L5 19 L9.4 15.2 L12.2 21 L14.8 19.8 L12 14.2 L18 13.8 Z", line: "", pen: (1.2, 0.0) };
/// Command prompt, for builds.
pub const PROMPT: Icon = Icon { fill: "", line: "M5.5 7 L10.5 12 L5.5 17 M13 17.5 L19 17.5", pen: (0.0, 2.4) };
const STAR_SHAPE: &str = "M12 4.4 L14.3 9.3 L19.6 10 L15.7 13.7 L16.7 19 L12 16.4 L7.3 19 L8.3 13.7 L4.4 10 L9.7 9.3 Z";
const MIC_BODY: &str = "M12 3.5 C10.3 3.5 9 4.8 9 6.5 L9 11.5 C9 13.2 10.3 14.5 12 14.5 \
    C13.7 14.5 15 13.2 15 11.5 L15 6.5 C15 4.8 13.7 3.5 12 3.5 Z";
const MIC_STAND: &str = "M6 11.5 C6 15 8.7 17.5 12 17.5 C15.3 17.5 18 15 18 11.5 M12 17.5 L12 20.5";

// ---------- drawn for Skylight Control, with the same pen ----------

/// Three blades around a hub.
pub const FAN: Icon = Icon {
    fill: "M12 9.6 C10.6 8.2 9.4 6 10.2 4.4 C11.2 2.6 15.2 3 16 5.4 C16.6 7.4 14.6 9.2 13.6 9.9 C13.1 9.6 12.5 9.5 12 9.6 Z M14.08 13.2 C15.99 12.69 18.5 12.75 19.48 14.24 C20.54 16.01 18.19 19.27 15.72 18.76 C13.68 18.28 13.12 15.65 13.02 14.44 C13.53 14.15 13.92 13.68 14.08 13.2 Z M9.92 13.2 C9.41 15.11 8.1 17.25 6.32 17.36 C4.26 17.39 2.61 13.73 4.28 11.84 C5.72 10.32 8.28 11.15 9.38 11.66 C9.37 12.25 9.58 12.82 9.92 13.2 Z \
           M12 11.4 C12.8 11.4 13.2 12.6 12 12.6 C10.8 12.6 11.2 11.4 12 11.4 Z",
    line: "", pen: (1.0, 0.0),
};
/// A graphics card with its fan.
pub const CARD: Icon = Icon {
    fill: "M9.6 11.99 L9.61 11.99 L9.6 12 Z", pen: (2.2, 1.8),
    line: "M3.4 4.6 L3.4 19.4 M3.4 6.6 L18.6 6.6 C20 6.6 20.8 7.4 20.8 8.8 L20.8 15.2 C20.8 16.6 20 17.4 18.6 17.4 L3.4 17.4 \
           M13.2 12 C13.2 14 11.6 15.4 9.6 15.4 M6.2 12 C6.2 10 7.6 8.6 9.6 8.6 M16.8 10.2 L16.8 13.8 M7.4 17.4 L7.4 19.6 M11.4 17.4 L11.4 19.6",
};
pub const SCREEN: Icon = Icon {
    fill: "", pen: (0.0, 1.9),
    line: "M5.4 4.6 L18.6 4.6 C20.2 4.6 21 5.4 21 7 L21 13.6 C21 15.2 20.2 16 18.6 16 L5.4 16 C3.8 16 3 15.2 3 13.6 L3 7 C3 5.4 3.8 4.6 5.4 4.6 Z M8.4 19.6 L15.6 19.6 M12 16 L12 19.6",
};
pub const BATTERY: Icon = Icon {
    fill: "M6.6 10.4 L13 10.4 L13 13.6 L6.6 13.6 Z", pen: (1.6, 1.8),
    line: "M5.6 6.8 L16.2 6.8 C17.8 6.8 18.8 7.8 18.8 9.4 L18.8 14.6 C18.8 16.2 17.8 17.2 16.2 17.2 L5.6 17.2 C4 17.2 3 16.2 3 14.6 L3 9.4 C3 7.8 4 6.8 5.6 6.8 Z M21.4 10.6 L21.4 13.4",
};
pub const PLUG: Icon = Icon {
    fill: "M7.4 9.6 L16.6 9.6 L16.6 11.4 C16.6 14.2 14.8 16 12 16 C9.2 16 7.4 14.2 7.4 11.4 Z",
    line: "M9.4 4 L9.4 9 M14.6 4 L14.6 9 M12 16 L12 20.6", pen: (1.4, 2.0),
};
pub const MOON: Icon = Icon {
    fill: "M10 4.4 C8.4 9.6 12.6 15.8 19.2 15 C17.6 18.2 14.8 19.8 11.8 19.6 C7.6 19.4 4.4 16 4.4 11.8 C4.4 8.4 6.6 5.4 10 4.4 Z", line: "", pen: (1.4, 0.0),
};
/// Two sides that weigh the same.
pub const BALANCE: Icon = Icon {
    fill: "M2.8 13.6 L9 13.6 C8.6 15.4 7.4 16.2 5.9 16.2 C4.4 16.2 3.2 15.4 2.8 13.6 Z M15 13.6 L21.2 13.6 C20.8 15.4 19.6 16.2 18.1 16.2 C16.6 16.2 15.4 15.4 15 13.6 Z",
    line: "M12 4 L12 19.8 M8.6 19.8 L15.4 19.8 M5.4 6.8 L18.6 6.8 M5.9 6.8 L3 13.4 M5.9 6.8 L8.8 13.4 M18.1 6.8 L15.2 13.4 M18.1 6.8 L21 13.4", pen: (0.8, 1.6),
};
pub const ROCKET: Icon = Icon {
    fill: "M19.8 4.2 C14.6 4 10.8 6.6 8.4 11.4 L12.6 15.6 C17.4 13.2 20 9.4 19.8 4.2 Z",
    line: "M9.6 9.4 L6 9.8 L4 13 L8 12.6 M14.6 14.4 L14.2 18 L11 20 L11.4 16 M6.4 15.8 C5 16.6 4.4 18 4.4 19.6 C6 19.6 7.4 19 8.2 17.6", pen: (1.2, 1.7),
};
/// Sheets on top of each other, for both graphics cards together.
pub const LAYERS: Icon = Icon {
    fill: "M12 4 L20 8.2 L12 12.4 L4 8.2 Z", line: "M4.4 12.2 L12 16.2 L19.6 12.2 M4.4 16 L12 20 L19.6 16", pen: (1.4, 1.8),
};
pub const SUN: Icon = Icon {
    fill: "M12 8.4 C14 8.4 15.6 10 15.6 12 C15.6 14 14 15.6 12 15.6 C10 15.6 8.4 14 8.4 12 C8.4 10 10 8.4 12 8.4 Z", pen: (0.6, 2.0),
    line: "M12 3 L12 4.6 M12 19.4 L12 21 M3 12 L4.6 12 M19.4 12 L21 12 M5.6 5.6 L6.8 6.8 M17.2 17.2 L18.4 18.4 M18.4 5.6 L17.2 6.8 M6.8 17.2 L5.6 18.4",
};
pub const DOWNLOAD: Icon = Icon { fill: "", line: "M12 4 L12 14.6 M7.2 10.2 L12 15 L16.8 10.2 M5 19.4 L19 19.4", pen: (0.0, 2.2) };
pub const POWER: Icon = Icon { fill: "", line: "M12 3.6 L12 11.4 M7.4 6.4 C2.6 10 4.4 19.4 12 19.4 C19.6 19.4 21.4 10 16.6 6.4", pen: (0.0, 2.1) };
/// Skylight Control: the two leaves of Skylight, as two switches.
pub const MARK: Icon = Icon {
    line: "", pen: (0.0, 0.0),
    fill: "M21 3 L21 7.26 C21 9.62 19.09 11.53 16.74 11.53 L3 11.53 C3 6.82 6.82 3 11.53 3 Z M18.99 7.26 C18.99 6.02 17.98 5.01 16.74 5.01 C15.49 5.01 14.49 6.02 14.49 7.26 C14.49 8.51 15.49 9.51 16.74 9.51 C17.98 9.51 18.99 8.51 18.99 7.26 Z M3 21 L3 16.74 C3 14.38 4.91 12.47 7.26 12.47 L21 12.47 C21 17.18 17.18 21 12.47 21 Z M9.51 16.74 C9.51 15.49 8.51 14.49 7.26 14.49 C6.02 14.49 5.01 15.49 5.01 16.74 C5.01 17.98 6.02 18.99 7.26 18.99 C8.51 18.99 9.51 17.98 9.51 16.74 Z",
};

pub const ALL: &[(&str, &Icon)] = &[
    ("PLAY", &PLAY),
    ("SPEAKER", &SPEAKER),
    ("HEADPHONES", &HEADPHONES),
    ("BELL", &BELL),
    ("CHECK", &CHECK),
    ("ALERT", &ALERT),
    ("GEAR", &GEAR),
    ("MIXER", &MIXER),
    ("STAR", &STAR),
    ("BACK", &BACK),
    ("MORE", &MORE),
    ("GO", &GO),
    ("MIC", &MIC),
    ("MIC_OFF", &MIC_OFF),
    ("BOLT", &BOLT),
    ("LEAF", &LEAF),
    ("GAUGE", &GAUGE),
    ("MEMORY", &MEMORY),
    ("BLUETOOTH", &BLUETOOTH),
    ("EARBUDS", &EARBUDS),
    ("KEYBOARD", &KEYBOARD),
    ("MOUSE", &MOUSE),
    ("GAMEPAD", &GAMEPAD),
    ("PHONE", &PHONE),
    ("WATCH", &WATCH),
    ("DROP", &DROP),
    ("PHOTO", &PHOTO),
    ("TIMER", &TIMER),
    ("REPEAT", &REPEAT),
    ("CROSS", &CROSS),
    ("POINTER", &POINTER),
    ("PROMPT", &PROMPT),
    ("FAN", &FAN),
    ("CARD", &CARD),
    ("SCREEN", &SCREEN),
    ("BATTERY", &BATTERY),
    ("PLUG", &PLUG),
    ("MOON", &MOON),
    ("BALANCE", &BALANCE),
    ("ROCKET", &ROCKET),
    ("LAYERS", &LAYERS),
    ("SUN", &SUN),
    ("DOWNLOAD", &DOWNLOAD),
    ("POWER", &POWER),
    ("MARK", &MARK),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_icon_draws_inside_its_square() {
        for (name, icon) in ALL {
            let mut p = tiny_skia::Pixmap::new(56, 56).unwrap();
            let ink = Paint { anti_alias: true, ..Default::default() };
            draw(&mut p.as_mut(), icon, 48.0, &ink, Transform::from_translate(4.0, 4.0));
            let on = |i: usize| p.pixels()[i].alpha() > 0;
            assert!((0..56 * 56).filter(|i| on(*i)).count() > 60, "{name} is empty");
            let outside = (0..56 * 56).any(|i| on(i) && (i % 56 < 3 || i % 56 > 52 || i / 56 < 3 || i / 56 > 52));
            assert!(!outside, "{name} is cut off");
        }
    }
}
