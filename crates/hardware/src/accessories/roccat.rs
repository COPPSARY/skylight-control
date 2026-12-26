//! Roccat mice, now made by Turtle Beach: Kone, Kova, Kain, Burst, Tyon, Nyth, Leadr.
//!
//! They hold five profiles, each a block of settings and a block of buttons, and all of them talk the
//! same way: say which block is wanted, wait, read it. What differs is where things stand in it.
//! Found out by rockcat-swarm and konexp (GPL-3.0), roccat-tools (GPL-2.0 or later), ROCCATSwarmApi (MIT)
//! and OpenMouse. Report 9 brings the factory settings back, 1b, 1c and the interface with ff00 start an
//! update. None of these is ever sent.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::cell::Cell;

pub struct Roccat;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const REFUSED: &str = "The mouse did not take it. Try again.";
const UNCHANGED: &str = "Unchanged";
const MAKER: u16 = 0x1e7d;
const PROFILES: u8 = 5;
const STAGES: usize = 5;
const RATES: [u16; 4] = [125, 250, 500, 1000];
const SETTINGS: u8 = 6;
const BUTTONS: u8 = 7;
const SNAP: &str = "snap";
const DELAY: &str = "debounce";
const MOST: i32 = 10;

/// How a speed is written down.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Unit {
    By(u32),
    /// One less than how many hundreds.
    Hundreds,
    /// 200, 300 and so on up to 8500.
    Row,
    Few,
}
use Unit::*;
const ROW: [u8; 84] = [
    0x04, 0x06, 0x08, 0x0b, 0x0d, 0x0f, 0x12, 0x14, 0x16, 0x19, 0x1b, 0x1d, 0x20, 0x22, 0x24, 0x27, 0x29, 0x2b, 0x2e, 0x30, 0x32, 0x34, 0x37, 0x39, 0x3b, 0x3e, 0x40, 0x42,
    0x45, 0x47, 0x49, 0x4c, 0x4e, 0x50, 0x53, 0x55, 0x57, 0x5a, 0x5c, 0x5e, 0x61, 0x63, 0x65, 0x68, 0x6a, 0x6c, 0x6f, 0x71, 0x73, 0x76, 0x78, 0x7a, 0x7d, 0x7f, 0x81, 0x84,
    0x86, 0x88, 0x8b, 0x8d, 0x8f, 0x92, 0x94, 0x96, 0x99, 0x9b, 0x9d, 0xa0, 0xa2, 0xa4, 0xa7, 0xa9, 0xab, 0xad, 0xb0, 0xb2, 0xb4, 0xb7, 0xb9, 0xbc, 0xbe, 0xc0, 0xc3, 0xc5,
];
const FEW: [(u32, u16); 7] = [(400, 0x10), (800, 0), (1200, 0x11), (1600, 0x12), (2000, 0x13), (3200, 2), (4000, 3)];
impl Unit {
    fn pairs(self) -> Vec<(u32, u16)> {
        if self == Few { FEW.into() } else { (2..).zip(ROW).map(|(i, c)| (i * 100, c.into())).collect() }
    }
    fn dpi(self, raw: u16) -> Option<u32> {
        match self {
            By(n) => Some(u32::from(raw) * n),
            Hundreds => Some((u32::from(raw) + 1) * 100),
            _ => self.pairs().iter().find(|p| p.1 == raw).map(|p| p.0),
        }
    }
    fn raw(self, dpi: u32) -> u16 {
        match self {
            By(n) => (dpi / n) as u16,
            Hundreds => (dpi / 100).saturating_sub(1) as u16,
            _ => self.pairs().iter().min_by_key(|p| p.0.abs_diff(dpi)).map_or(0, |p| p.1),
        }
    }
}

/// What makes it show the colour that was chosen, and not one of its own list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Own {
    /// Nothing.
    Always,
    /// The upper half of the byte that switches the lights on, with the number of the colour if it needs one.
    Bits(Option<u8>),
    /// The number of the colour, and a byte of its own at this place.
    Number(usize),
    /// Only its list.
    List,
}
use Own::*;
/// The colours of the Kone[+].
const COLORS: [Rgb; 33] = [
    [100, 0, 0], [250, 0, 0], [250, 15, 0], [250, 25, 0], [250, 40, 0], [250, 60, 0], [250, 80, 0], [250, 100, 0], [250, 125, 0], [250, 175, 0], [250, 250, 0], [125, 250, 0],
    [0, 250, 0], [0, 50, 0], [0, 250, 50], [0, 250, 150], [0, 250, 250], [200, 250, 250], [0, 150, 250], [0, 100, 250], [100, 100, 250], [0, 50, 250], [0, 25, 250], [0, 0, 250],
    [0, 0, 125], [35, 0, 250], [100, 0, 250], [250, 0, 250], [155, 50, 250], [155, 0, 100], [250, 0, 100], [250, 0, 50], [250, 0, 25],
];
fn nearest(c: Rgb) -> usize {
    let far = |o: &Rgb| (0..3).map(|i| i32::from(o[i].abs_diff(c[i])).pow(2)).sum::<i32>();
    (0..COLORS.len()).min_by_key(|i| far(&COLORS[*i])).unwrap_or(0)
}

type Effects = &'static [(u8, &'static str)];
const OFF: &str = "Off";
/// A switch of its own in the older ones, not a number.
const CYCLE: &str = "Cycle";
const FLOW: u8 = 0xff;
const FOUR: Effects = &[(0, OFF), (1, "Static"), (2, "Blinking"), (3, "Breathing"), (4, "Heartbeat"), (FLOW, CYCLE)];
const PURE: Effects = &[(0, OFF), (1, "Static"), (2, "Breathing"), (FLOW, CYCLE)];
/// It is switched off by its lights.
const KOVA: Effects = &[(1, "Static"), (2, "Blinking"), (3, "Breathing"), (FLOW, CYCLE)];
const KOVA_AIMO: Effects = &[(0, OFF), (1, "Static"), (2, "Blinking"), (3, "Breathing"), (4, "Heartbeat"), (9, "AIMO"), (FLOW, CYCLE)];
const NEW: Effects = &[(0, OFF), (1, "Static"), (2, "Blinking"), (3, "Breathing"), (4, "Heartbeat"), (10, "Wave")];
/// Heartbeat only stands still in this one.
const AIMO: Effects = &[(0, OFF), (1, "Static"), (2, "Blinking"), (3, "Breathing"), (5, CYCLE), (10, "Wave")];

/// Where the light stands. Nothing stands at 0, so that means it is not there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    effect: usize,
    speed: usize,
    /// How many steps of speed it has.
    paces: u8,
    bright: usize,
    on: usize,
    flow: usize,
    /// The first colour, how far to the next, and how many.
    at: usize,
    step: usize,
    count: usize,
    /// How strong a light is, right before its colour.
    alpha: bool,
    /// Blue comes before green.
    turned: bool,
    own: Own,
    effects: Effects,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    /// Number, name, and whether that is its receiver.
    ids: &'static [(u16, &'static str, bool)],
    size: usize,
    summed: bool,
    /// Both layers of buttons: how long, with a sum at the end, and how many bytes each has.
    keys: usize,
    checked: bool,
    width: usize,
    buttons: &'static [&'static str],
    mask: usize,
    active: usize,
    /// Across, and down.
    dpi: [usize; 2],
    wide: bool,
    unit: Unit,
    range: [u32; 3],
    polling: usize,
    snap: &'static [usize],
    delay: usize,
    look: Look,
    /// Switches its profile with three bytes, not four.
    short: bool,
    /// Its blocks go in small pieces through a single report.
    air: bool,
}
const LEFT: &str = "Left button";
const RIGHT: &str = "Right button";
const MIDDLE: &str = "Middle button";
const BACK: &str = "Back button";
const FORWARD: &str = "Forward button";
const UP: &str = "Wheel up";
const DOWN: &str = "Wheel down";
const TILTS: [&str; 2] = ["Wheel left", "Wheel right"];
const PLUS: &str = "Plus button";
const MINUS: &str = "Minus button";
const TOP: &str = "Top button";
const NYTH: &[&str] = &[
    LEFT, RIGHT, MIDDLE, UP, DOWN, TOP, "Fin left", "Fin right", "Side 1", "Side 2", "Side 3", "Side 4", "Side 5", "Side 6", "Side 7", "Side 8", "Side 9", "Side 10", "Side 11", "Side 12",
];
const TYON: &[&str] = &[
    LEFT, RIGHT, MIDDLE, BACK, FORWARD, "Thumb pedal", "Paddle up", "Paddle down", "Left rear", "Left front", "Right rear", "Right front", "Fin right", "Fin left", UP, DOWN,
];
const KOVAS: &[&str] = &[LEFT, RIGHT, MIDDLE, "Left front", "Left forward", "Left back", "Right front", "Right forward", "Right back", TOP, UP, DOWN];
const KONES: &[&str] = &[LEFT, RIGHT, MIDDLE, FORWARD, BACK, TILTS[0], TILTS[1], UP, DOWN, PLUS, MINUS, TOP];
const PURES: &[&str] = &[LEFT, RIGHT, MIDDLE, FORWARD, BACK, UP, DOWN, PLUS, MINUS];
const AIMOS: &[&str] = &[LEFT, RIGHT, MIDDLE, TILTS[0], TILTS[1], UP, DOWN, FORWARD, BACK, "Thumb button", PLUS, MINUS];
const EIGHT: &[&str] = &[LEFT, RIGHT, MIDDLE, UP, DOWN, FORWARD, BACK, "DPI button"];
const THUMBS: [&str; 5] = ["Thumb 1", "Thumb 2", "Thumb 3", "Thumb 4", "Lower thumb button"];
const XPS: &[&str] = &[LEFT, RIGHT, MIDDLE, TILTS[0], TILTS[1], UP, DOWN, PLUS, MINUS, THUMBS[0], THUMBS[1], THUMBS[2], THUMBS[3], THUMBS[4], TOP];
const XP_AIRS: &[&str] = &[LEFT, RIGHT, MIDDLE, UP, DOWN, THUMBS[0], THUMBS[1], PLUS, MINUS, THUMBS[2], THUMBS[3], TILTS[0], TILTS[1], THUMBS[4], TOP];

const OLD_LOOK: Look = Look { effect: 21, speed: 22, paces: 3, bright: 0, on: 19, flow: 20, at: 24, step: 4, count: 1, alpha: false, turned: false, own: Bits(None), effects: FOUR };
const NEW_LOOK: Look = Look { effect: 30, speed: 31, paces: 11, bright: 32, on: 0, flow: 0, at: 38, step: 5, count: 3, alpha: true, turned: false, own: Always, effects: NEW };
const EMP: Known = Known {
    ids: &[(0x2e24, "Kone EMP", false)], size: 41, summed: true, keys: 71, checked: true, width: 3, buttons: &[LEFT, RIGHT, MIDDLE, FORWARD, BACK, TILTS[0], TILTS[1], UP, DOWN, PLUS, MINUS],
    mask: 6, active: 17, dpi: [7, 12], wide: false, unit: Hundreds, range: [100, 12000, 100], polling: 18, snap: &[], delay: 0, look: Look { count: 4, own: Bits(Some(0x1e)), ..OLD_LOOK }, short: false, air: false,
};
const OWL_LOOK: Look = Look { on: 21, flow: 22, effect: 23, speed: 24, at: 26, ..OLD_LOOK };
const KONE_LOOK: Look = Look { on: 20, own: Number(0), count: 4, ..OWL_LOOK };
const PURE_LOOK: Look = Look { own: Number(21), count: 1, effects: PURE, ..KONE_LOOK };
const XTD: Known = Known {
    ids: &[(0x2e22, "Kone XTD", false)], size: 43, keys: 77, buttons: KONES, active: 12, dpi: [7, 13], unit: By(50), range: [200, 8200, 200], polling: 19, look: KONE_LOOK, short: true, ..EMP
};
const THIN: Known = Known { ids: &[(0x2dbe, "Kone Pure", false)], size: 31, keys: 59, buttons: PURES, look: PURE_LOOK, ..XTD };
const GRAY: Known = Known {
    ids: &[(0x2cee, "Kova", false), (0x2cef, "Kova", false), (0x2cf0, "Kova", false)], size: 28, keys: 75, checked: false, buttons: KOVAS, active: 12, dpi: [7, 0], unit: By(50), range: [250, 7000, 50],
    polling: 13, look: Look { on: 14, flow: 15, effect: 16, speed: 17, at: 19, count: 2, effects: KOVA, ..OLD_LOOK }, ..EMP
};
const KAIN: Known = Known {
    ids: &[(0x2d5c, "Kain 120", false)], size: 63, keys: 69, width: 4, buttons: EIGHT, mask: 5, active: 6, dpi: [7, 17], wide: true, unit: By(50), range: [50, 16000, 50], polling: 29, look: NEW_LOOK, ..EMP
};
const REMASTERED: Known = Known {
    ids: &[(0x2e2c, "Kone AIMO Remastered", false)], size: 126, keys: 75, checked: false, width: 3, buttons: AIMOS, mask: 4, active: 5, dpi: [6, 16], range: [100, 16000, 50], polling: 26, snap: &[27], delay: 29,
    look: Look { effect: 33, speed: 34, bright: 35, at: 62, count: 11, effects: AIMO, ..NEW_LOOK }, ..KAIN
};
const XP: Known = Known {
    ids: &[(0x2c8b, "Kone XP", false)], size: 174, keys: 125, buttons: XPS, range: [50, 19000, 50], snap: &[27], look: Look { step: 6, count: 20, ..NEW_LOOK }, ..KAIN
};
const MICE: [Known; 19] = [
    Known { ids: &[(0x2e7c, "Nyth", false), (0x2e7d, "Nyth", false)], size: 33, keys: 123, checked: false, buttons: NYTH, dpi: [7, 0], wide: true, unit: By(1), range: [200, 12000, 10], look: Look { count: 2, ..OLD_LOOK }, ..EMP },
    Known {
        ids: &[(0x2e4a, "Tyon", false), (0x2e4b, "Tyon", false)], size: 30, keys: 99, buttons: TYON, range: [200, 8200, 200], look: Look { step: 5, effects: FOUR, ..GRAY.look }, short: true, ..GRAY
    },
    EMP,
    Known { ids: &[(0x2dcd, "Kone Pure Owl-Eye", false)], size: 35, keys: 59, buttons: PURES, look: OWL_LOOK, ..EMP },
    // Nobody knows which of the two is its receiver.
    Known { ids: &[(0x2e4c, "Leadr", false), (0x2e4e, "Leadr", false)], size: 35, keys: 99, checked: false, buttons: TYON, look: Look { count: 2, ..OWL_LOOK }, ..EMP },
    GRAY,
    Known {
        ids: &[(0x2cf1, "Kova AIMO", false), (0x2cf2, "Kova AIMO", false), (0x2cf3, "Kova AIMO", false)], size: 37, range: [100, 7000, 50], look: Look { paces: 11, effects: KOVA_AIMO, ..GRAY.look }, ..GRAY
    },
    Known { ids: &[(0x2d51, "Kone[+]", false)], unit: By(100), range: [100, 6000, 100], look: Look { own: List, ..KONE_LOOK }, ..XTD },
    XTD,
    Known { ids: &[(0x2e23, "Kone XTD Optical", false)], size: 46, dpi: [13, 7], range: [100, 6400, 100], snap: &[18, 41], ..XTD },
    THIN,
    Known { ids: &[(0x2db4, "Kone Pure Optical", false)], active: 17, dpi: [7, 0], unit: Few, range: [400, 4000, 400], ..THIN },
    Known {
        ids: &[(0x2dbf, "Kone Pure Military", false), (0x2dc2, "Kone Pure Optical Black", false)], summed: false, range: [100, 5000, 100], snap: &[18], look: Look { turned: true, ..PURE_LOOK }, ..THIN
    },
    KAIN,
    Known { ids: &[(0x2d00, "Kain 100", false), (0x2de6, "Burst Core", false)], unit: Row, range: [200, 8500, 100], ..KAIN },
    Known { ids: &[(0x2de1, "Burst Pro", false)], ..KAIN },
    // How its buttons are kept is not known.
    Known { ids: &[(0x2c88, "Kone Pro", false)], size: 69, keys: 0, buttons: &[], range: [50, 19000, 50], look: Look { count: 2, ..NEW_LOOK }, ..KAIN },
    REMASTERED,
    XP,
];
const ORIGINAL: Known = Known {
    ids: &[(0x2e27, "Kone AIMO", false)], size: 105, dpi: [5, 0], wide: false, active: 10, range: [100, 12000, 50], polling: 11, snap: &[12], delay: 14,
    look: Look { effect: 18, speed: 19, bright: 20, at: 47, ..REMASTERED.look }, ..REMASTERED
};
const XP_AIR: Known = Known {
    ids: &[(0x2cb2, "Kone XP Air", false), (0x2cb6, "Kone XP Air", true)], size: 78, buttons: XP_AIRS, unit: By(1), look: Look { count: 7, ..NEW_LOOK }, air: true, ..XP
};
fn all() -> impl Iterator<Item = &'static Known> {
    MICE.iter().chain(&[ORIGINAL, XP_AIR])
}

type Act = [u8; 4];
/// Three bytes each in the older ones: what, which keys are held with it, which key.
const OLD_DOES: &[(Act, &str)] = &[
    ([1, 0, 0, 0], CLICKS[0]), ([2, 0, 0, 0], CLICKS[1]), ([3, 0, 0, 0], CLICKS[2]), ([8, 0, 0, 0], CLICKS[3]), ([7, 0, 0, 0], CLICKS[4]), ([4, 0, 0, 0], "Double click"),
    ([13, 0, 0, 0], "Scroll up"), ([14, 0, 0, 0], "Scroll down"), ([9, 0, 0, 0], "Scroll left"), ([10, 0, 0, 0], "Scroll right"), ([0x14, 0, 0, 0], "DPI switch"), ([0x15, 0, 0, 0], "DPI up"),
    ([0x16, 0, 0, 0], "DPI down"), ([0x10, 0, 0, 0], "Profile switch"), ([0x11, 0, 0, 0], "Next profile"), ([0x12, 0, 0, 0], "Previous profile"), ([0x41, 0, 0, 0], "Easy-Shift"), ([6, 0, 0, 0], NOTHING),
    ([0, 0, 0, 0], NOTHING),
];
const OLD_MEDIA: &[(Act, &str)] = &[
    ([0x23, 0, 0, 0], "Play / pause"), ([0x25, 0, 0, 0], "Mute"), ([0x26, 0, 0, 0], "Volume up"), ([0x27, 0, 0, 0], "Volume down"), ([0x22, 0, 0, 0], "Next track"), ([0x21, 0, 0, 0], "Previous track"),
];
/// And four in the newer ones: two of its own, which, and what kind.
const NEW_DOES: &[(Act, &str)] = &[
    ([0, 0, 1, 1], CLICKS[0]), ([0, 0, 2, 1], CLICKS[1]), ([0, 0, 3, 1], CLICKS[2]), ([0, 0, 6, 1], CLICKS[3]), ([0, 0, 5, 1], CLICKS[4]), ([0, 0, 4, 1], "Double click"), ([0, 0, 9, 1], "Scroll up"),
    ([0, 0, 10, 1], "Scroll down"), ([0, 0, 7, 1], "Scroll left"), ([0, 0, 8, 1], "Scroll right"), ([0, 0, 1, 2], "DPI switch"), ([0, 0, 2, 2], "DPI up"), ([0, 0, 3, 2], "DPI down"),
    ([0, 0, 1, 8], "Profile switch"), ([0, 0, 2, 8], "Next profile"), ([0, 0, 3, 8], "Previous profile"), ([0, 0, 1, 10], "Easy-Shift"), ([0, 0, 0, 0], NOTHING),
];
/// Play, mute and the tracks only tell the program of the maker, which then has to do it.
const NEW_MEDIA: &[(Act, &str)] = &[([0, 0, 7, 3], "Volume up"), ([0, 0, 8, 3], "Volume down")];
const NOTHING: &str = "Nothing";
impl Known {
    fn later(&self) -> bool {
        self.width == 4
    }
    fn own(&self) -> impl Iterator<Item = &'static (Act, &'static str)> {
        let (does, media) = if self.later() { (NEW_DOES, NEW_MEDIA) } else { (OLD_DOES, OLD_MEDIA) };
        does.iter().chain(media)
    }
    fn act(&self, name: &str) -> Option<Act> {
        let key = || {
            let (held, key) = match via::code(name, 0)? {
                c @ 4..=0x73 => (false, c as u8),
                c @ 0x0104..=0x011d => (true, c as u8),
                _ => return None,
            };
            Some(if self.later() { [0, key, held.into(), 6] } else { [5, if held { 4 } else { 0 }, key, 0] })
        };
        self.own().find(|d| d.1 == name).map(|d| d.0).or_else(key)
    }
    fn does(&self, a: Act) -> String {
        let (key, kind, held) = if self.later() { (a[1], a[3] == 6, a[2] == 1) } else { (a[2], a[0] == 5, a[1] == 4) };
        let key = || kind.then(|| via::name(u16::from(key) | if held { 0x100 } else { 0 }, 0)).filter(|n| self.act(n) == Some(a));
        let other = || a[..self.width].iter().fold("Other ".to_string(), |s, b| format!("{s}{b:02X}"));
        self.own().find(|d| d.0 == a).map(|d| d.1.into()).or_else(key).unwrap_or_else(other)
    }

    fn word(&self, b: &[u8], at: usize, stage: usize) -> u16 {
        if self.wide { u16::from_le_bytes([b[at + 2 * stage], b[at + 2 * stage + 1]]) } else { b[at + stage].into() }
    }
    fn lit(&self, b: &[u8]) -> Light {
        let l = &self.look;
        let on = l.on == 0 || b[l.on] & l.all() > 0;
        let name = if on && l.flow > 0 && b[l.flow] > 0 && b[l.effect] > 0 { Some(CYCLE) } else { l.effects.iter().find(|e| e.0 == b[l.effect]).map(|e| e.1) };
        let color = if l.turned { [b[l.at], b[l.at + 2], b[l.at + 1]] } else { [b[l.at], b[l.at + 1], b[l.at + 2]] };
        Light {
            effect: if on { name.unwrap_or(UNCHANGED) } else { OFF }.into(), color, speed: l.pace(b[l.speed]),
            brightness: if l.bright > 0 { ((u16::from(b[l.bright]) * 100 + 127) / 255) as u8 } else { 100 }, keys: vec![],
        }
    }
    fn config(&self, h: &Held) -> Result<Config> {
        let b = &h.settings;
        let on: Vec<usize> = self.on(b).collect();
        let dpi: Option<Vec<u32>> = on.iter().map(|i| self.unit.dpi(self.word(b, self.dpi[0], *i)).filter(|d| (50..=self.range[1]).contains(d))).collect();
        let dpi = dpi.filter(|d| !d.is_empty() && usize::from(b[self.active]) < STAGES).ok_or(STRANGE)?;
        // One that is switched off can still be the one in use.
        let active = on.iter().position(|i| *i == usize::from(b[self.active])).map_or(1, |i| i as u8 + 1);
        let mut more = BTreeMap::new();
        if let Some(at) = self.snap.last() {
            more.insert(SNAP.into(), (b[*at] & 1).into());
        }
        if self.delay > 0 {
            more.insert(DELAY.into(), b[self.delay].into());
        }
        let key = |i: usize| {
            let mut a = [0; 4];
            a[..self.width].copy_from_slice(&h.keys[3 + self.width * i..][..self.width]);
            a
        };
        Ok(Config {
            profile: h.profile, light: Some(self.lit(b)), more, bindings: self.buttons.iter().enumerate().map(|(i, n)| (n.to_string(), self.does(key(i)))).collect(),
            mouse: Some(Mouse { dpi, active, polling: RATES.get(usize::from(b[self.polling] & 15)).copied().unwrap_or(0), lift: 0, snapping: false }), ..Default::default()
        })
    }
    fn on(&self, b: &[u8]) -> impl Iterator<Item = usize> {
        let mask = b[self.mask];
        (0..STAGES).filter(move |i| mask >> i & 1 == 1)
    }
    /// What will really be there: it does not have every colour and every speed.
    fn meant(&self, old: &Config, new: &Config) -> Result<Config> {
        keeps_a_click(old, new)?;
        let (Some(a), Some(b), Some(was), Some(light)) = (&old.mouse, &new.mouse, &old.light, &new.light) else { return Err(INVALID.into()) };
        let same = Config { mouse: old.mouse.clone(), light: old.light.clone(), bindings: old.bindings.clone(), more: old.more.clone(), ..new.clone() };
        if same != *old || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) {
            return Err(INVALID.into());
        }
        let [low, high, step] = self.range;
        let l = &self.look;
        let mut ok = (1..=STAGES).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&b.active.into());
        ok &= b.dpi.iter().enumerate().all(|(i, d)| a.dpi.len() == b.dpi.len() && a.dpi[i] == *d || (low..=high).contains(d) && d.is_multiple_of(step));
        ok &= (b.polling == a.polling || RATES.contains(&b.polling)) && b.lift == a.lift && b.snapping == a.snapping;
        ok &= light.effect == was.effect || l.effects.iter().any(|e| e.1 == light.effect) || light.effect == OFF;
        ok &= light.speed <= 2 && light.brightness <= 100 && (l.bright > 0 || light.brightness == was.brightness) && light.keys.is_empty();
        ok &= new.bindings.iter().all(|(k, v)| old.bindings.get(k) == Some(v) || self.act(v).is_some());
        ok &= new.more.iter().all(|(k, v)| old.more.get(k) == Some(v) || (0..=if k == SNAP { 1 } else { MOST }).contains(v));
        if !ok {
            return Err(INVALID.into());
        }
        let mut new = new.clone();
        if let Some(m) = &mut new.mouse {
            m.dpi.iter_mut().for_each(|d| *d = self.unit.dpi(self.unit.raw(*d)).unwrap_or(*d));
        }
        if let (List, Some(n)) = (l.own, new.light.as_mut().filter(|n| n.color != was.color)) {
            n.color = COLORS[nearest(n.color)];
        }
        Ok(new)
    }
    fn edit(&self, h: &Held, old: &Config, new: &Config) -> Held {
        let mut h = h.clone();
        let b = &mut h.settings;
        if let (Some(a), Some(m)) = (&old.mouse, &new.mouse) {
            if (&a.dpi, a.active) != (&m.dpi, m.active) {
                // Those that are switched off stay where they are, unless there are more or fewer now.
                if a.dpi.len() != m.dpi.len() {
                    b[self.mask] = b[self.mask] & 0xe0 | ((1 << m.dpi.len()) - 1);
                }
                let on: Vec<usize> = self.on(b).collect();
                b[self.active] = on[usize::from(m.active) - 1] as u8;
                for (d, i) in m.dpi.iter().zip(on) {
                    let raw = self.unit.raw(*d);
                    if raw != self.word(b, self.dpi[0], i) {
                        for at in self.dpi.into_iter().filter(|at| *at > 0) {
                            if self.wide { b[at + 2 * i..at + 2 * i + 2].copy_from_slice(&raw.to_le_bytes()) } else { b[at + i] = raw as u8 }
                        }
                    }
                }
            }
            if a.polling != m.polling {
                b[self.polling] = b[self.polling] & 0xf0 | RATES.iter().position(|r| *r == m.polling).unwrap_or(3) as u8;
            }
        }
        for (k, v) in new.more.iter().filter(|(k, v)| old.more.get(*k) != Some(*v)) {
            if k == DELAY {
                b[self.delay] = *v as u8;
            } else {
                self.snap.iter().for_each(|at| b[*at] = b[*at] & !1 | *v as u8);
            }
        }
        if let (Some(was), Some(light)) = (&old.light, &new.light) {
            self.look.paint(b, was, light);
        }
        for (i, name) in self.buttons.iter().enumerate().filter(|(_, n)| old.bindings.get(**n) != new.bindings.get(**n)) {
            if let Some(a) = new.bindings.get(*name).and_then(|v| self.act(v)) {
                h.keys[3 + self.width * i..][..self.width].copy_from_slice(&a[..self.width]);
            }
        }
        for (b, summed) in [(&mut h.settings, self.summed), (&mut h.keys, self.checked)] {
            if summed && !b.is_empty() {
                let at = b.len() - 2;
                let sum = sum(b).to_le_bytes();
                b[at..].copy_from_slice(&sum);
            }
        }
        h
    }

    fn device(&self, id: String, name: &str, air: bool, revision: u16) -> Device {
        let choice = |id, name, note, names: Names, range, unit| Choice { id, name, note, names: names.iter().map(|n| n.1).collect(), range, unit };
        let mut more = vec![];
        if !self.snap.is_empty() {
            more.push(choice(SNAP, "Angle snapping", "Straightens almost straight lines.", SWITCH, [0; 3], ""));
        }
        if self.delay > 0 {
            more.push(choice(DELAY, "Click delay", "", &[], [0, MOST, 1], "ms"));
        }
        let names = |all: &[(Act, &str)]| all.iter().filter(|d| d.1 != NOTHING).map(|d| d.1.to_string()).collect();
        let (does, media) = if self.later() { (NEW_DOES, NEW_MEDIA) } else { (OLD_DOES, OLD_MEDIA) };
        let some = !self.buttons.is_empty();
        let mut effects: Vec<String> = self.look.effects.iter().map(|e| e.1.into()).collect();
        if !effects.iter().any(|e| e == OFF) {
            effects.insert(0, OFF.into());
        }
        let capabilities = [
            ("battery", self.air), ("dpi", true), ("polling", true), ("lighting", true), ("brightness", self.look.bright > 0), ("speed", true), ("buttons", some), ("more", !more.is_empty()), ("profiles", true),
        ];
        let limits = Limits {
            dpi: self.range, stages: (1..=STAGES as u8).collect(), rates: RATES.into(), effects, buttons: self.buttons.iter().map(|b| b.to_string()).collect(),
            actions: if some { grouped(names(does), names(media), |n| self.act(n).is_some()) } else { vec![] }, more, ..Default::default()
        };
        Device {
            id, model: format!("Roccat {name}"), kind: "mouse", connection: if air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits, profiles: PROFILES, rules: Rules::default(), error: None,
        }
    }
}
use compx::{Names, SWITCH};
impl Look {
    fn all(&self) -> u8 {
        (1 << self.count.min(4)) - 1
    }
    fn pace(&self, raw: u8) -> u8 {
        if self.paces == 3 { raw.saturating_sub(1).min(2) } else { match raw { 0..=4 => 0, 5..=8 => 1, _ => 2 } }
    }
    fn paint(&self, b: &mut [u8], was: &Light, new: &Light) {
        if was.effect != new.effect {
            let code = self.effects.iter().find(|e| e.1 == new.effect).map(|e| e.0);
            if self.flow > 0 && new.effect != OFF {
                b[self.flow] = u8::from(code == Some(FLOW));
            }
            if self.on > 0 {
                // One without a number for it is switched off by its lights.
                b[self.on] = if code.is_none() { b[self.on] & !self.all() } else { b[self.on] | self.all() };
            }
            if let Some(code) = code {
                b[self.effect] = if code == FLOW { 1 } else { code };
            }
        }
        if was.speed != new.speed {
            b[self.speed] = if self.paces == 3 { new.speed + 1 } else { [3, 6, 10][usize::from(new.speed)] };
        }
        if was.brightness != new.brightness && self.bright > 0 {
            b[self.bright] = ((u16::from(new.brightness) * 255 + 50) / 100) as u8;
        }
        if was.color == new.color {
            return;
        }
        let [r, g, blue] = new.color;
        for i in 0..self.count {
            let at = self.at + self.step * i;
            b[at..at + 3].copy_from_slice(&if self.turned { [r, blue, g] } else { [r, g, blue] });
            if self.alpha {
                b[at - 1] = 255;
            }
            match self.own {
                Bits(Some(n)) => b[at - 1] = n,
                Number(_) => b[at - 1] = 255,
                List => b[at - 1] = nearest(new.color) as u8,
                _ => {}
            }
        }
        match self.own {
            Bits(_) => b[self.on] |= self.all() << 4,
            Number(at) if at > 0 => b[at] = 1,
            _ => {}
        }
    }
}

/// Everything of the profile in use, with the numbers in front as they are sent.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    profile: u8,
    settings: Vec<u8>,
    keys: Vec<u8>,
}
/// Of all but the last two, where it stands.
fn sum(b: &[u8]) -> u16 {
    b[..b.len() - 2].iter().fold(0, |s, b| s.wrapping_add(u16::from(*b)))
}
fn fits(b: &[u8], id: u8, profile: u8, summed: bool) -> bool {
    let n = b.len();
    b[..3] == [id, n as u8, profile] && (!summed || sum(b).to_le_bytes() == b[n - 2..])
}

/// The way there: reports that are written and read.
trait Pipe {
    fn put(&self, b: &[u8]) -> Result<()>;
    /// As long as its longest one, with leftovers behind.
    fn get(&self, id: u8) -> Result<Vec<u8>>;
    fn wait(&self, ms: u64);
}
struct Link<P: Pipe> {
    pipe: P,
    known: &'static Known,
    /// Through the receiver.
    far: bool,
    /// It was told that a program is there.
    greeted: Cell<bool>,
}
/// What the wireless one is asked. 01, 12, 31 to 34 and 49 pair it, start an update or bring the factory settings back.
const STATE: u8 = 0x44;
const PROFILE: u8 = 0x45;
const PROGRAM: u8 = 0x4e;
const PIECE: usize = 25;
impl<P: Pipe> Link<P> {
    fn to(pipe: P, known: &'static Known, far: bool) -> Self {
        Link { pipe, known, far, greeted: false.into() }
    }

    /// Until it is done with what it was told.
    fn settle(&self) -> Result<u8> {
        self.pipe.wait(if self.known.later() { 150 } else { 110 });
        for _ in 0..60 {
            match self.pipe.get(4)?.get(1).ok_or(STRANGE)? {
                3 => self.pipe.wait(50),
                n => return Ok(*n),
            }
        }
        Err("The mouse is busy. Try again.".into())
    }
    fn choose(&self, profile: u8, what: u8) -> Result<()> {
        for _ in 0..3 {
            let b = [4, profile, what, 0];
            self.pipe.put(&b[..if self.known.later() { 4 } else { 3 }])?;
            // It says 4 while it still saves something, and would then give what was asked for before.
            match self.settle()? {
                2 => return Err(INVALID.into()),
                4 => self.pipe.wait(150),
                _ => return Ok(()),
            }
        }
        Err("The mouse is busy. Try again.".into())
    }
    fn block(&self, id: u8, profile: u8) -> Result<Vec<u8>> {
        let k = self.known;
        let (size, summed) = if id == SETTINGS { (k.size, k.summed) } else { (k.keys, k.checked) };
        if k.air {
            return self.pieces(id, profile, size);
        }
        self.choose(profile, if id == SETTINGS { 0x80 } else { 0x90 })?;
        let mut b = self.pipe.get(id)?;
        let asked = b.len() as u8;
        if b.len() < size {
            return Err(STRANGE.into());
        }
        b.truncate(size);
        // Some give back how much was asked for.
        if b[1] == asked {
            b[1] = size as u8;
        }
        if fits(&b, id, profile, summed) { Ok(b) } else { Err(STRANGE.into()) }
    }
    fn profile(&self) -> Result<u8> {
        let p = if self.known.air { self.ask(PROFILE, &[], 30)?[0] } else { *self.pipe.get(5)?.get(2).ok_or(STRANGE)? };
        if p < PROFILES { Ok(p) } else { Err(STRANGE.into()) }
    }
    fn part(&self, profile: u8) -> Result<Held> {
        Ok(Held { profile, settings: self.block(SETTINGS, profile)?, keys: if self.known.buttons.is_empty() { vec![] } else { self.block(BUTTONS, profile)? } })
    }
    fn held(&self) -> Result<Held> {
        self.part(self.profile()?)
    }
    fn tell(&self, b: &[u8]) -> Result<()> {
        if self.known.air && b[0] != 5 {
            let what = 0x40 + b[0];
            for (i, piece) in b.chunks(PIECE).enumerate() {
                self.order(what, &[i as u8, b[2]])?;
                self.order(what, piece)?;
            }
            return Ok(());
        }
        self.pipe.put(b)?;
        if self.settle()? == 2 { Err(REFUSED.into()) } else { Ok(()) }
    }

    /// One message to the wireless one, and what it says to that.
    fn say(&self, to: u8, what: u8, how: u8, data: &[u8], ms: u64) -> Result<Vec<u8>> {
        let mut b = vec![6, to, what, how, data.len() as u8];
        b.extend(data);
        b.resize(30, 0);
        self.pipe.put(&b)?;
        for _ in 0..12 {
            self.pipe.wait(ms);
            let a = self.pipe.get(6)?;
            if a.len() >= 30 && a[2] == what && a[3] > 0 {
                return Ok(a);
            }
        }
        Err(OFFLINE.into())
    }
    fn greet(&self) -> Result<()> {
        if self.far {
            self.say(0, 0, 4, &[], 50)?;
            let a = self.say(0, 0, 5, &[], 50)?;
            if a[3] != 8 || a[13] != 1 {
                return Err(OFFLINE.into());
            }
        }
        Ok(())
    }
    fn ask(&self, what: u8, data: &[u8], ms: u64) -> Result<Vec<u8>> {
        for _ in 0..2 {
            let a = self.say(self.far.into(), what, 7, data, ms)?;
            match a[3] {
                8 => return Ok(a[5..30].to_vec()),
                // It wants to know first that a program is there.
                12 if !self.greeted.get() => {
                    self.greet()?;
                    self.greeted.set(true);
                    self.say(self.far.into(), PROGRAM, 6, &[1, 0, 0, 255], 80)?;
                }
                _ => break,
            }
        }
        Err(OFFLINE.into())
    }
    fn order(&self, what: u8, data: &[u8]) -> Result<()> {
        self.say(self.far.into(), what, 6, data, 80)?;
        if self.ask(STATE, &[], 40)?[0] == 1 { Ok(()) } else { Err(REFUSED.into()) }
    }
    fn pieces(&self, id: u8, profile: u8, size: usize) -> Result<Vec<u8>> {
        // Its sum tells when that went too fast.
        for ms in [30, 90, 90] {
            let mut b = vec![];
            for i in 0..size.div_ceil(PIECE) {
                self.say(self.far.into(), 0x40 + id, 6, &[i as u8, profile], ms)?;
                b.extend(self.ask(0x40 + id, &[], ms)?);
            }
            b.truncate(size);
            if fits(&b, id, profile, true) {
                return Ok(b);
            }
        }
        Err(STRANGE.into())
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        if !self.known.air {
            return Err(INVALID.into());
        }
        let a = self.ask(STATE, &[], 40)?;
        Ok((Some(a[2]).filter(|p| (1..=100).contains(p)), a[1] == 0))
    }

    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let k = self.known;
        let now = self.held()?;
        if k.config(&now)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        if old.profile != new.profile {
            if new.profile >= PROFILES || *new != (Config { profile: new.profile, ..old.clone() }) {
                return Err(if new.profile >= PROFILES { INVALID } else { "Switch profiles separately." }.into());
            }
            if self.part(new.profile).and_then(|h| k.config(&h)).is_err() {
                return Err("There is nothing in this profile yet.".into());
            }
            if k.air {
                let count = self.ask(PROFILE, &[], 30)?[1];
                return if new.profile < count { self.order(PROFILE, &[new.profile, count]) } else { Err("This profile is not in use.".into()) };
            }
            let count = *self.pipe.get(5)?.get(3).ok_or(STRANGE)?;
            return self.tell(&[5, if k.short { 3 } else { 4 }, new.profile, count][..if k.short { 3 } else { 4 }]);
        }
        let to = k.edit(&now, old, &k.meant(old, new)?);
        if to.settings != now.settings {
            self.tell(&to.settings)?;
        }
        if to.keys != now.keys {
            self.tell(&to.keys)?;
        }
        Ok(())
    }
    fn verify(&self, old: &Config, new: &Config) -> Result<()> {
        let fine = if old.profile != new.profile { self.profile()? == new.profile } else { self.known.config(&self.held()?)? == self.known.meant(old, new)? };
        if fine { Ok(()) } else { Err("It holds something else than what was saved. Try again.".into()) }
    }
}
impl<P: Pipe> Drop for Link<P> {
    fn drop(&mut self) {
        if self.greeted.get() {
            let _ = self.say(self.far.into(), PROGRAM, 6, &[0, 0, 0, 255], 80);
        }
    }
}

struct Wire {
    device: HidDevice,
    longest: usize,
}
impl Pipe for Wire {
    fn put(&self, b: &[u8]) -> Result<()> {
        self.device.send_feature_report(b).map_err(|_| OFFLINE.into())
    }
    fn get(&self, id: u8) -> Result<Vec<u8>> {
        // Windows wants room for the longest one, whichever it is.
        let mut b = vec![0; self.longest];
        b[0] = id;
        self.device.get_feature_report(&mut b).map_err(|_| OFFLINE)?;
        Ok(b)
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn listed(d: &DeviceInfo) -> Option<(&'static Known, &'static str, bool)> {
    let known = all().find_map(|k| k.ids.iter().find(|i| i.0 == d.product_id()).map(|i| (k, i.1, i.2)));
    known.filter(|_| d.vendor_id() == MAKER)
}
/// A receiver is there even when its mouse is not.
pub(super) fn ours(d: &DeviceInfo) -> bool {
    d.usage_page() == 0xff03 && listed(d).is_some_and(|k| k.2)
}
fn link(api: &HidApi, d: &DeviceInfo) -> Result<Link<Wire>> {
    let (known, _, far) = listed(d).ok_or(INVALID)?;
    let there = reports(d);
    if !(if known.air { d.usage_page() == 0xff03 && there.contains(&6) } else { [4, 5, 6, 7].iter().all(|n| there.contains(n)) }) {
        return Err(INVALID.into());
    }
    let longest = described(d, |_, caps| usize::from(caps.FeatureReportByteLength)).filter(|n| *n >= if known.air { 30 } else { known.size.max(known.keys) }).ok_or(INVALID)?;
    Ok(Link::to(Wire { device: d.open_device(api).map_err(|_| BUSY)?, longest }, known, far))
}
fn open(t: &Target) -> Result<Link<Wire>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    link(&api, d)
}
/// Those that gave a sensible answer once.
static KNOWN: LazyLock<Mutex<HashSet<CString>>> = LazyLock::new(Mutex::default);
impl Provider for Roccat {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list() {
            let Some((known, name, far)) = listed(d) else { continue };
            if !KNOWN.lock().unwrap().contains(d.path()) {
                if !link(api, d).and_then(|l| known.config(&l.held()?)).is_ok() {
                    continue;
                }
                KNOWN.lock().unwrap().insert(d.path().into());
            }
            let id = named("roccat", d);
            let receiver = far.then(|| d.path().into());
            found.push(Target { device: known.device(id.clone(), name, far, d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = open(t)?;
        link.known.config(&link.held()?)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.verify(old, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const LONGEST: usize = 1043;
    struct Fake {
        known: &'static Known,
        far: bool,
        settings: RefCell<Vec<Vec<u8>>>,
        keys: RefCell<Vec<Vec<u8>>>,
        profile: Cell<u8>,
        chosen: Cell<[u8; 2]>,
        state: Cell<u8>,
        busy: Cell<u8>,
        told: RefCell<Vec<u8>>,
        /// The wireless one: what it says next, whether it was greeted, which piece is meant, and what came so far.
        answer: RefCell<Vec<u8>>,
        greeted: Cell<bool>,
        piece: Cell<[u8; 3]>,
        came: RefCell<Vec<u8>>,
        /// Answers with rubbish.
        mad: Cell<bool>,
        online: Cell<bool>,
    }
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }
    fn sealed(mut b: Vec<u8>, summed: bool) -> Vec<u8> {
        if summed {
            let (at, s) = (b.len() - 2, sum(&b).to_le_bytes());
            b[at..].copy_from_slice(&s);
        }
        b
    }
    /// What real ones answered, for the second of their profiles or the first.
    fn recorded(id: u16) -> Option<[&'static str; 2]> {
        Some(match id {
            0x2cee => ["061c010006ff02082e30468c010303000102000590fe000590fe9205", "074b01010000020000030000640000d0000041000065000005001c0500630000000d00000e0000080000070000250000210000230000000000220000620000630000100000260000270000"],
            0x2e4a => ["061e010006061f10204080a4000303000102000590fe00000590fe001305", "0763010100000200000300000800000700004100008200008300001600001500008a00008b00000a00000900000d00000e0000080000070000250000000000000000000000800000810000120000110000880000890000860000870000260000270000"],
            0x2e24 => ["0629000001011002070b1b7702070b1b7704030f0001031437006e1504caff1437006e150000001005", "0747000100000200000300000700000800000900000a00000d00000e0000110000120000000000000000000000000000000000000000000000000000000000000000000000b400"],
            0x2d5c => ["063f0006061f011e006c00350035004a001e006c00350035004a000100030106ff0f0000ffff000bffffff000bff14ff0048ff00000000000000000000700c", "0745000000010100000201000003010000090100000a0100000501000006010000010200000000000000000000000000000000000000000000000000000000000000007a00"],
            0x2de6 => ["063f0006060402080012001b0024004900080012001b0024004900000003010600120000140000000014ff0048ff14ff0048ff000000000000000000007f06", "0745000000010100000201000003010000090100000a010048000600000301000102070000000000000000000000000000000000000000000000000000000000000000c600"],
            0x2e2c => ["067e01061f02080010001800200040000800100018002000400003000008ff07000906ff1d13ff00ff59ff0000fffdfd0000fff4640000fff4000000ffff00ff0000ff00ff0000ff00ff3200ff00ff3200ff00ff6400ff00ff0000ff00ff3200ff00ff3200ff00ff6400ff00ff6400ff00ff640086010000000000007c28", "074b010100000200000300000900000a00000d00000e0000070000080000050021150000160000000000000000230000210000220000260000270000000000000000000000110000120000"],
            0x2c8b => ["06ae010606010024001e00180020004000080010001800200040000000030401b70f000014ffff01006414ffff01006414ffff0e006414ffff0e006414ffff21006414ffff21006414ffff31006414ffff31006414ffff41006414fffa5d006414fff569006414fff569006414fff075006414fff075006414ffeb81006414ffeb81006414ffe68b006414ffe68b006414ffff50006414ffff5000640164fff40000008002000000000000002f3c", "077d0100000101000002010000030100000701000008010000090100000a010000010200000000000005010000060100150006000a00060000010a000001080000010100000201000004030000020300000303000007030000080300220006002300060020000600210006001e0006001f000600000000000001081f02"],
            _ => return None,
        })
    }
    /// As the maker ships it: 400, 800, 1600 and so on, the second one in use.
    fn plain(k: &Known) -> [Vec<u8>; 2] {
        let mut b = vec![0; k.size];
        (b[0], b[1], b[k.mask], b[k.active], b[k.polling]) = (6, k.size as u8, 0x1f, 1, 0x13);
        for (i, d) in [400, 800, 1600, 3200, 4000].into_iter().enumerate() {
            for at in k.dpi.into_iter().filter(|a| *a > 0) {
                let raw = k.unit.raw(d).to_le_bytes();
                if k.wide { b[at + 2 * i..at + 2 * i + 2].copy_from_slice(&raw) } else { b[at + i] = raw[0] }
            }
        }
        let l = &k.look;
        (b[l.effect], b[l.speed]) = (1, if l.paces == 3 { 2 } else { 6 });
        if l.on > 0 {
            b[l.on] = l.all();
        }
        if l.bright > 0 {
            b[l.bright] = 255;
        }
        for i in 0..l.count {
            b[l.at + i * l.step..][..3].copy_from_slice(&if l.turned { [0, 255, 72] } else { [0, 72, 255] });
        }
        let mut keys = vec![0; k.keys];
        if k.keys > 0 {
            (keys[0], keys[1]) = (7, k.keys as u8);
            for i in 0..k.buttons.len() {
                let a = if i < 3 { k.act(CLICKS[i]).unwrap() } else { k.act("F5").unwrap() };
                keys[3 + k.width * i..][..k.width].copy_from_slice(&a[..k.width]);
            }
        }
        [b, keys]
    }
    fn fake(id: u16) -> Link<Fake> {
        let (known, far) = all().find_map(|k| k.ids.iter().find(|i| i.0 == id).map(|i| (k, i.2))).unwrap();
        let [settings, keys] = recorded(id).map_or_else(|| plain(known), |r| r.map(hex));
        if recorded(id).is_some() {
            assert!(settings.len() == known.size && keys.len() == known.keys && fits(&settings, 6, settings[2], true) && fits(&keys, 7, settings[2], known.checked), "{id:04x}");
        }
        let five = |b: Vec<u8>, summed| (0..PROFILES).map(|p| if b.is_empty() { vec![] } else { sealed([&b[..2], &[p], &b[3..]].concat(), summed) }).collect::<Vec<_>>();
        let mut settings = five(settings, known.summed);
        // Nothing was ever saved there.
        settings[4] = sealed([vec![6, known.size as u8, 4], vec![0; known.size - 3]].concat(), known.summed);
        let pipe = Fake {
            far, settings: settings.into(), keys: five(keys, known.checked).into(), profile: 1.into(), chosen: [9; 2].into(), state: 1.into(), busy: 0.into(), told: vec![].into(), known,
            answer: vec![0; 30].into(), greeted: false.into(), piece: [9; 3].into(), came: vec![].into(), mad: false.into(), online: true.into(),
        };
        Link::to(pipe, known, far)
    }
    impl Fake {
        fn takes(&self, b: &[u8]) -> bool {
            let k = self.known;
            let (to, summed, size) = if b[0] == SETTINGS { (&self.settings, k.summed, k.size) } else { (&self.keys, k.checked, k.keys) };
            if b.len() != size || b[2] >= PROFILES || !fits(b, b[0], b[2], summed) {
                return false;
            }
            self.told.borrow_mut().push(b[0]);
            to.borrow_mut()[usize::from(b[2])] = b.to_vec();
            true
        }
        fn near(&self, b: &[u8]) {
            let k = self.known;
            let fine = match b[0] {
                4 => {
                    assert!(b.len() == if k.later() { 4 } else { 3 } && b[1] < PROFILES && matches!(b[2], 0x80 | 0x90));
                    self.chosen.set([b[1], b[2]]);
                    true
                }
                5 => {
                    self.profile.set(b[2]);
                    self.told.borrow_mut().push(5);
                    if k.short { b.len() == 3 && b[1] == 3 } else { b[1..] == [4, b[2], 5] }
                }
                6 | 7 => self.takes(b),
                n => panic!("{n:02x} must never be sent"),
            };
            self.state.set(if fine { 1 } else { 2 });
            self.busy.set(2);
        }
        fn distant(&self, b: &[u8]) {
            assert_eq!((b.len(), b[0]), (30, 6));
            let data = &b[5..5 + usize::from(b[4])];
            let say = |status: u8, v: &[u8]| {
                let mut a = vec![6, b[1], b[2], status, v.len() as u8];
                a.extend(v);
                a.resize(30, 0);
                *self.answer.borrow_mut() = a;
            };
            if b[2] == 0 {
                assert!(self.far && b[1] == 0 && matches!(b[3], 4 | 5));
                return say(8, &if b[3] == 5 { [1, 2, 3, 4, 5, 6, 7, 8, self.online.get().into()] } else { [0; 9] });
            }
            assert_eq!(b[1], u8::from(self.far));
            if b[2] == PROGRAM {
                self.greeted.set(data[0] == 1);
                return say(8, &[]);
            }
            if self.far && !self.greeted.get() || !self.online.get() {
                return say(12, &[]);
            }
            let block = |id: u8| (if id == 6 { &self.settings } else { &self.keys }).borrow()[usize::from(self.piece.get()[2])].clone();
            match (b[2], b[3]) {
                (STATE, 7) => say(8, &[self.state.get(), self.far.into(), 80]),
                (PROFILE, 7) => say(8, &[self.profile.get(), 4]),
                (PROFILE, 6) => {
                    assert_eq!(data[1], 4);
                    self.profile.set(data[0]);
                    self.told.borrow_mut().push(5);
                    say(8, &[]);
                }
                (0x46 | 0x47, 6) if data.len() == 2 => {
                    self.piece.set([b[2], data[0], data[1]]);
                    if data[0] == 0 {
                        self.came.borrow_mut().clear();
                    }
                    say(8, &[]);
                }
                (0x46 | 0x47, 6) => {
                    assert_eq!((self.piece.get()[0], usize::from(self.piece.get()[1]) * PIECE), (b[2], self.came.borrow().len()));
                    self.came.borrow_mut().extend(data);
                    let size = if b[2] == 0x46 { self.known.size } else { self.known.keys };
                    if self.came.borrow().len() == size {
                        assert!(self.takes(&self.came.borrow()));
                    }
                    say(8, &[]);
                }
                (0x46 | 0x47, 7) => say(8, block(b[2] - 0x40).chunks(PIECE).nth(self.piece.get()[1].into()).unwrap()),
                other => panic!("{other:02x?} must never be sent"),
            }
        }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            if !self.online.get() && !self.known.air {
                return Err(OFFLINE.into());
            }
            if self.known.air { self.distant(b) } else { self.near(b) }
            Ok(())
        }
        fn get(&self, id: u8) -> Result<Vec<u8>> {
            if self.known.air {
                let mut a = self.answer.borrow().clone();
                if self.mad.get() {
                    a[5..].fill(0xa5);
                }
                return Ok(a);
            }
            if !self.online.get() {
                return Err(OFFLINE.into());
            }
            let p = usize::from(self.chosen.get()[0]);
            let b = match (id, self.chosen.get()[1]) {
                (4, _) if self.busy.get() > 0 => {
                    self.busy.set(self.busy.get() - 1);
                    vec![4, 3, 0, 0]
                }
                (4, _) => vec![4, self.state.get(), 0, 0],
                // It tells how much was asked for.
                (5, _) => vec![5, LONGEST as u8, self.profile.get(), 5],
                (6, 0x80) => self.settings.borrow()[p].clone(),
                (7, 0x90) => self.keys.borrow()[p].clone(),
                other => panic!("{other:02x?}"),
            };
            let mut all = vec![0xa5; LONGEST];
            if !self.mad.get() || id == 4 {
                all[..b.len()].copy_from_slice(&b);
            }
            Ok(all)
        }
        fn wait(&self, _: u64) {}
    }
    fn ids() -> Vec<u16> {
        all().flat_map(|k| k.ids.iter().map(|i| i.0)).collect()
    }
    fn read(link: &Link<Fake>) -> Config {
        link.known.config(&link.held().unwrap()).unwrap()
    }

    #[test]
    fn every_one_is_read() {
        let every = ids();
        assert_eq!(every.iter().collect::<HashSet<_>>().len(), every.len());
        for id in &every {
            let link = fake(*id);
            let (k, c) = (link.known, read(&link));
            let device = k.device("x".into(), "Kone", link.far, 1);
            assert_eq!(device.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert!(device.limits.buttons.iter().eq(k.buttons) && c.bindings.len() == k.buttons.len() && (c.profile, c.mouse.as_ref().unwrap().polling) == (1, 1000));
            assert!(k.buttons.is_empty() || c.bindings[LEFT] == "Left click" && c.bindings[RIGHT] == "Right click" && c.bindings[MIDDLE] == "Middle click");
            assert_eq!(k.keys, if k.buttons.is_empty() { 0 } else { 3 + 2 * k.width * k.buttons.len() + if k.checked { 2 } else { 0 } }, "{id:04x}");
            for (_, names) in &device.limits.actions {
                assert!(names.iter().all(|n| k.act(n).is_some_and(|a| k.does(a) == *n)));
            }
            if recorded(*id).is_none() {
                let m = c.mouse.unwrap();
                assert_eq!((m.dpi, m.active), (vec![400, 800, 1600, 3200, 4000], 2), "{id:04x}");
                assert_eq!(c.light, Some(Light { effect: "Static".into(), color: [0, 72, 255], speed: 1, brightness: 100, keys: vec![] }));
            }
            let l = &k.look;
            assert!(l.at + l.step * (l.count - 1) + 3 <= k.size - if k.summed { 2 } else { 0 } && k.dpi[0] + STAGES * if k.wide { 2 } else { 1 } <= k.size);
            assert_eq!(link.battery().ok(), k.air.then_some((Some(80), !link.far)));
            assert!(link.pipe.told.borrow().is_empty());
        }
        let real = |id: u16| { let c = read(&fake(id)); let (m, l) = (c.mouse.unwrap(), c.light.unwrap()); (m.dpi, m.active, l.effect, l.color, c.bindings) };
        let (dpi, active, effect, color, keys) = real(0x2cee);
        assert_eq!((dpi, active, &effect[..], color), (vec![2300], 1, "Static", [5, 144, 254]));
        assert_eq!([&keys["Left back"], &keys["Right forward"], &keys["Wheel up"], &keys["Left front"]], ["Easy-Shift", "Y", "Scroll up", "Other 640000"]);
        let (dpi, active, effect, _, keys) = real(0x2e4a);
        assert_eq!((dpi, active, &effect[..]), (vec![800, 1600, 3200, 6400, 8200], 1, "Static"));
        assert_eq!([&keys["Back button"], &keys["Fin left"], &keys["Left front"], &keys["Paddle up"]], ["Back", "Scroll left", "DPI up", "Other 820000"]);
        let (dpi, active, effect, color, _) = real(0x2e24);
        assert_eq!((dpi, active, &effect[..], color), (vec![12000], 1, "Static", [55, 0, 110]));
        let (dpi, active, effect, color, _) = real(0x2d5c);
        assert_eq!((dpi, active, &effect[..], color), (vec![1500, 5400, 2650, 2650, 3700], 2, "Static", [0, 11, 255]));
        let (dpi, active, _, _, keys) = real(0x2de6);
        assert_eq!((dpi, active, &keys[FORWARD][..]), (vec![1200], 1, "Pause"));
        let (dpi, active, effect, color, keys) = real(0x2e2c);
        assert_eq!((dpi, active, &effect[..], color, &keys["Thumb button"][..]), (vec![400, 800, 1200, 1600, 3200], 3, UNCHANGED, [0, 255, 0], "4"));
        let (dpi, active, effect, color, keys) = real(0x2c8b);
        assert_eq!((dpi, active, &effect[..], color, &keys[THUMBS[2]][..], &keys[TOP][..]), (vec![1800], 1, "Heartbeat", [255, 1, 0], "R", "Profile switch"));
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for id in ids() {
            let link = fake(id);
            let k = link.known;
            let first = (link.pipe.settings.borrow().clone(), link.pipe.keys.borrow().clone());
            let step = |change: &dyn Fn(&mut Config), kinds: &[u8]| {
                let old = read(&link);
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap_or_else(|e| panic!("{id:04x} {e} {new:?}"));
                assert_eq!(*link.pipe.told.borrow(), kinds, "{id:04x} {new:?}");
                link.verify(&old, &new).unwrap();
                if old.profile == new.profile {
                    assert_eq!(read(&link), k.meant(&old, &new).unwrap());
                }
            };
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            let light = |c: &mut Config, change: &dyn Fn(&mut Light)| change(c.light.as_mut().unwrap());
            step(&|_| {}, &[]);
            step(&|c| mouse(c, &|m| m.polling = 500), &[6]);
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![k.range[0], 2000, k.range[1]], 3)), &[6]);
            let h = link.held().unwrap();
            assert_eq!((h.settings[k.mask] & 0x1f, h.settings[k.active]), (7, 2));
            step(&|c| mouse(c, &|m| m.dpi[1] = 1200), &[6]);
            if k.dpi[1] > 0 {
                let b = link.held().unwrap().settings;
                assert_eq!(k.word(&b, k.dpi[1], 1), k.unit.raw(1200));
            }
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (m.dpi[..2].into(), 1)), &[6]);
            for e in k.look.effects {
                let same = read(&link).light.unwrap().effect == e.1;
                step(&|c| light(c, &|l| l.effect = e.1.into()), if same { &[] } else { &[6] });
                let b = link.held().unwrap().settings;
                assert!(if e.0 == FLOW { b[k.look.flow] == 1 && b[k.look.effect] == 1 } else { b[k.look.effect] == e.0 && (k.look.flow == 0 || e.0 == 0 || b[k.look.flow] == 0) });
            }
            step(&|c| light(c, &|l| l.effect = OFF.into()), &[6]);
            step(&|c| light(c, &|l| (l.effect, l.color, l.speed) = ("Breathing".into(), [250, 0, 100], 2)), &[6]);
            step(&|c| light(c, &|l| l.speed = 0), &[6]);
            step(&|c| light(c, &|l| l.color = [1, 2, 3]), &[6]);
            if k.look.bright > 0 {
                step(&|c| light(c, &|l| l.brightness = 40), &[6]);
            }
            for m in k.device("x".into(), "", false, 0).limits.more {
                let v = i32::from(read(&link).more[m.id] == 0);
                step(&|c| { c.more.insert(m.id.into(), v); }, &[6]);
            }
            let before = link.held().unwrap().keys;
            if let Some(last) = k.buttons.last() {
                step(&|c| { c.bindings.insert(last.to_string(), "Volume up".into()); }, &[7]);
                step(&|c| { c.bindings.insert(last.to_string(), "Ctrl+C".into()); }, &[7]);
                step(&|c| { c.bindings.insert(last.to_string(), "Nothing".into()); }, &[7]);
                step(&|c| { c.bindings.insert(LEFT.into(), "Right click".into()); c.bindings.insert(RIGHT.into(), "Left click".into()); }, &[7]);
                // The other layer is as it was.
                let (now, at) = (link.held().unwrap().keys, 3 + k.width * k.buttons.len());
                assert_eq!(now[at..at + k.width * k.buttons.len()], before[at..at + k.width * k.buttons.len()]);
            }
            step(&|c| c.profile = 0, &[5]);
            step(&|c| c.profile = 3, &[5]);
            // Those that are not in use are as they were.
            for p in [0, 2, 3, 4] {
                assert!(link.pipe.settings.borrow()[p] == first.0[p] && link.pipe.keys.borrow()[p] == first.1[p]);
            }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for id in ids() {
            let link = fake(id);
            let old = read(&link);
            let with = |change: &dyn Fn(&mut Config)| { let mut c = old.clone(); change(&mut c); c };
            let mouse = |change: &dyn Fn(&mut Mouse)| with(&|c| change(c.mouse.as_mut().unwrap()));
            let light = |change: &dyn Fn(&mut Light)| with(&|c| change(c.light.as_mut().unwrap()));
            let mut bad = vec![
                mouse(&|m| m.dpi = vec![]), mouse(&|m| m.dpi = vec![800; 6]), mouse(&|m| (m.dpi, m.active) = (vec![800], 2)), mouse(&|m| m.active = 0), mouse(&|m| m.dpi[0] = 30000), mouse(&|m| m.dpi[0] = 801),
                mouse(&|m| m.polling = 8000), mouse(&|m| m.lift = 1), mouse(&|m| m.snapping = true), light(&|l| l.effect = "Party".into()), light(&|l| l.speed = 3), light(&|l| l.brightness = 101),
                light(&|l| l.keys = vec![[1; 3]]), with(&|c| c.light = None), with(&|c| c.mouse = None), with(&|c| c.sleep = 5), with(&|c| { c.more.insert("party".into(), 1); }),
                with(&|c| { c.bindings.insert("Wheel".into(), "F1".into()); }), with(&|c| c.profile = 5), with(&|c| c.profile = 4), with(&|c| (c.profile, c.mouse.as_mut().unwrap().polling) = (0, 125)),
            ];
            for k in old.more.keys() {
                bad.extend([-1, MOST + 1].map(|v| with(&|c| { c.more.insert(k.clone(), v); })));
            }
            if !link.known.buttons.is_empty() {
                bad.push(with(&|c| { c.bindings.insert(LEFT.into(), "Nothing".into()); }));
                bad.push(with(&|c| { c.bindings.insert(MIDDLE.into(), "Dance".into()); }));
            }
            let mut other = old.clone();
            other.mouse.as_mut().unwrap().polling = 250;
            bad.iter().for_each(|b| assert!(link.apply(&old, b).is_err(), "{id:04x} {b:?}"));
            assert!(link.apply(&other, &old).is_err());
            let good = mouse(&|m| m.polling = 125);
            assert!(link.verify(&old, &good).is_err());
            link.pipe.mad.set(true);
            assert!(link.held().is_err() && link.apply(&old, &good).is_err());
            link.pipe.mad.set(false);
            link.pipe.online.set(false);
            assert_eq!(link.held().unwrap_err(), OFFLINE);
            assert!(link.apply(&old, &good).is_err() && link.pipe.told.borrow().is_empty());
        }
    }
}
