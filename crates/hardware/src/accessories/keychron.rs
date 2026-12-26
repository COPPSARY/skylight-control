//! Most mice of Keychron, and the first Darmoshark M3, which is sold by Attack Shark too. The newer
//! ones are asked with one report and answer with the next, the older ones hold their answer ready.
//!
//! The facts come from the notes of OpenMouse, keychron-mouse-suite, which has answers of a real M7 8K,
//! and darmoshark-m3-configurator, which was made with a real M3.
use super::*;
use compx::{Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Keychron;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The mouse does not answer. Move it, then try again.";
const KEYCHRON: u16 = 0x3434;
const TELINK: u16 = 0x248a;
const RECEIVERS: [(u16, u16); 9] =
    [(KEYCHRON, 0xd024), (KEYCHRON, 0xd026), (KEYCHRON, 0xd027), (KEYCHRON, 0xd028), (KEYCHRON, 0xd029), (KEYCHRON, 0xd030), (KEYCHRON, 0xd031), (KEYCHRON, 0xd05a), (TELINK, 0xff30)];

type Steps = Vec<(u8, &'static str)>;
#[derive(Clone, Debug, PartialEq)]
struct Known {
    name: &'static str,
    dpi: [u32; 2],
    /// Most reports a second.
    rate: u16,
    lift: Steps,
    /// The same for those that count it in levels.
    levels: Steps,
    /// Which number, what it is called and what it does unless told otherwise.
    buttons: Vec<(u8, String, &'static str)>,
    effects: Vec<u8>,
    /// Whether the sensor has anything to choose.
    sensor: bool,
}
const HEIGHTS: [&str; 12] = ["0.7 mm", "0.8 mm", "0.9 mm", "1 mm", "1.1 mm", "1.2 mm", "1.3 mm", "1.4 mm", "1.5 mm", "1.6 mm", "1.7 mm", "2 mm"];
/// Its own, whatever that is.
const OWN: &str = "Its own function";
const BUTTONS: [(&str, &str, &str); 17] = [
    ("left", "Left button", CLICKS[0]),
    ("right", "Right button", CLICKS[1]),
    ("middle", "Middle button", CLICKS[2]),
    ("backward", "Back button", CLICKS[3]),
    ("forward", "Forward button", CLICKS[4]),
    ("upScroll", "Wheel up", "Scroll up"),
    ("downScroll", "Wheel down", "Scroll down"),
    ("leftScroll", "Side wheel left", "Scroll left"),
    ("rightScroll", "Side wheel right", "Scroll right"),
    ("dpiLoop", "DPI button", "DPI switch"),
    ("pageUp", "Page up button", "PgUp"),
    ("pageDown", "Page down button", "PgDn"),
    ("leftTilt", "Wheel tilted left", OWN),
    ("rightTilt", "Wheel tilted right", OWN),
    ("light", "Light button", OWN),
    ("front", "Front side button", OWN),
    ("rear", "Rear side button", OWN),
];
fn library(vendor: u16, id: u16) -> Option<Known> {
    let key = format!("{vendor:04x} {id:04x} ");
    let line = include_str!("../../data/keychron.txt").lines().find_map(|l| l.strip_prefix(&key))?;
    let parts: Vec<_> = line.splitn(9, ' ').collect();
    let pairs = |s: &'static str| s.split(',').filter_map(|p| p.split_once('=')).filter_map(|(n, v)| Some((n.parse::<u8>().ok()?, v)));
    let steps = |s| pairs(s).filter_map(|(n, v)| Some((n, *HEIGHTS.iter().find(|h| h.strip_suffix(" mm") == Some(v))?))).collect();
    let mut buttons: Vec<(u8, String, &'static str)> = vec![];
    for (n, id) in pairs(parts[5]) {
        let (_, name, does) = BUTTONS.iter().find(|b| b.0 == id)?;
        let twice = buttons.iter().any(|b| b.1 == *name);
        buttons.push((n, if twice { format!("{name} 2") } else { name.to_string() }, does));
    }
    Some(Known {
        name: parts[8], dpi: [parts[0].parse().ok()?, parts[1].parse().ok()?], rate: parts[2].parse().ok()?, lift: steps(parts[3]), levels: steps(parts[4]), buttons,
        effects: parts[6].bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect(), sensor: parts[7] == "1",
    })
}

const RATES: [u16; 7] = [125, 500, 1000, 2000, 4000, 8000, 250];
/// In minutes.
const NAPS: Names =
    &[(1, "1 min"), (3, "3 min"), (5, "5 min"), (10, "10 min"), (15, "15 min"), (30, "30 min"), (60, "1 hour"), (120, "2 hours"), (240, "4 hours")];
const EFFECTS: [&str; 5] = ["Off", "Static", "Breathing", "Cycle", "Wave"];
const UNCHANGED: &str = "Unchanged";

type Code = [u8; 8];
const DOES: [([u8; 4], &str); 14] = [
    ([1, 1, 0, 0], CLICKS[0]), ([1, 2, 0, 0], CLICKS[1]), ([1, 4, 0, 0], CLICKS[2]), ([1, 8, 0, 0], CLICKS[3]), ([1, 16, 0, 0], CLICKS[4]), ([1, 0x80, 0, 0], "Double click"),
    ([1, 0, 2, 0], "Scroll up"), ([1, 0, 0xfe, 0], "Scroll down"), ([1, 0, 0, 0xfe], "Scroll left"), ([1, 0, 0, 2], "Scroll right"), ([5, 1, 0, 0], "DPI switch"), ([5, 2, 0, 0], "DPI up"),
    ([5, 3, 0, 0], "DPI down"), ([9, 0, 0, 0], "Nothing"),
];
const MEDIA: [(u8, &str); 6] = [(0xcd, "Play / pause"), (0xe2, "Mute"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track")];
/// Keys that are held go to a place of their own.
const HELD: std::ops::RangeInclusive<u16> = 0xe0..=0xe7;
fn code(name: &str, older: bool) -> Option<Code> {
    let long = |b: &[u8]| {
        let mut c = [0; 8];
        c[..b.len()].copy_from_slice(b);
        c
    };
    if name == OWN {
        return Some([0; 8]);
    }
    if let Some((c, _)) = DOES.iter().find(|d| d.1 == name) {
        // Back and forward are the other way round there.
        let swap = older && c[0] == 1 && matches!(c[1], 8 | 16);
        return Some(long(&if swap { [1, 24 - c[1], 0, 0] } else { *c }));
    }
    if let Some(m) = MEDIA.iter().find(|m| m.1 == name) {
        return Some(long(&[3, m.0]));
    }
    let key = via::code(name, 0)?;
    match key.to_be_bytes() {
        _ if HELD.contains(&key) => Some(long(&[2, 1 << (key - HELD.start())])),
        [held @ 0..=15, key @ 4..=0xa4] => Some(long(&[2, held, key])),
        _ => None,
    }
}
fn does(b: &Code, own: &'static str, older: bool) -> String {
    let keys = |held: u8, key: u8| match (held, key) {
        (held, 0) if held.is_power_of_two() => via::name(HELD.start() + held.trailing_zeros() as u16, 0),
        _ => via::name(u16::from_be_bytes([held, key]), 0),
    };
    let known = match *b {
        [0, ..] => return own.into(),
        [2, held, key, 0, ..] => Some(keys(held, key)),
        // A shortcut of its own, which is the same with another name.
        [8, 7, held, key, ..] => Some(keys(held, key)),
        [3, key, 0, ..] => MEDIA.iter().find(|m| m.0 == key).map(|m| m.1.into()),
        _ => DOES.iter().find(|d| code(d.1, older).is_some_and(|c| c[..4] == b[..4])).map(|d| d.1.into()),
    };
    known.filter(|n: &String| !n.starts_with("0x")).unwrap_or_else(|| b[..4].iter().fold("Other ".to_string(), |s, b| s + &format!("{b:02X}")))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Lift,
    Level,
    /// A bit for the sensor.
    Bit(u8),
    Fast,
    Angle,
    Sleep,
    Delay,
    /// How deep a button without contacts has to go, and how far back until it can again.
    Press(u8),
    Rapid(u8),
}
use What::*;
#[derive(Clone, Debug, PartialEq)]
struct Extra {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    what: What,
    names: Steps,
    range: [i32; 3],
    unit: &'static str,
}

/// What a mouse says it can do, in the order of its bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Skills([u8; 4]);
impl Skills {
    fn has(self, byte: usize, bits: u8) -> bool {
        self.0[byte] & bits > 0
    }
    /// It says its highest speed and steps itself.
    fn limits(self) -> bool {
        self.has(0, 8)
    }
    fn gears(self) -> bool {
        self.has(0, 0x10)
    }
    fn fast(self) -> bool {
        self.has(0, 0x80)
    }
    fn angle(self) -> bool {
        // How this goes together with levels is told in two ways.
        self.has(1, 4) && !self.levels()
    }
    fn magnets(self) -> bool {
        self.has(1, 0x68)
    }
    fn axes(self) -> bool {
        self.has(2, 1)
    }
    fn split(self) -> bool {
        self.has(2, 2)
    }
    fn levels(self) -> bool {
        self.has(3, 0x10)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Model {
    known: Known,
    /// Its answers are fetched.
    older: bool,
    air: bool,
    /// Which mouse the receiver had.
    pair: Option<u16>,
    /// By cable, by receiver or by Bluetooth.
    way: usize,
    version: u16,
    features: Skills,
    dpi: [u32; 3],
    /// Between how many rates it switches; it may take others in their place.
    rates: Vec<u16>,
    extras: Vec<Extra>,
    buttons: bool,
    light: bool,
    settings: bool,
}
/// What it holds, as it came.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sheet {
    status: Vec<u8>,
    axes: Vec<u8>,
    gears: Vec<u8>,
    magnets: Vec<u8>,
    buttons: Vec<Code>,
    /// Effect, brightness, speed and colour.
    light: Option<[u8; 6]>,
}
const FLAGS: usize = 15;
const COUNT: usize = 16;
const DELAY: usize = 17;
const SLEEP: usize = 18;
const SPEED: usize = 52;
const ANGLE: usize = 55;
const LEVEL: usize = 61;
/// The part of the magnets for the left or the right one.
fn magnet(all: &[u8], which: u8) -> Option<usize> {
    [2, 24].into_iter().find(|i| all.get(*i) == Some(&which))
}
impl Extra {
    /// Less than zero for something that has no name here.
    fn number(&self, s: &Sheet) -> i32 {
        let b = &s.status;
        let pick = |v: u8| self.names.iter().position(|n| n.0 == v).map_or(-1, |i| i as i32);
        let deep = |which| magnet(&s.magnets, which).map(|i| &s.magnets[i..i + 22]);
        match self.what {
            Lift => pick(b[FLAGS] & 3),
            Level => pick(b[LEVEL] & 15),
            Bit(bit) => (b[FLAGS] & bit > 0).into(),
            Fast => (b[SPEED] & 1).into(),
            Angle => (b[ANGLE] as i8).into(),
            Sleep => pick(b[SLEEP]),
            Delay => b[DELAY].into(),
            Press(which) => deep(which).map(|r| i32::from(word(r, 5))).filter(|t| (10..=65).contains(t) && t % 5 == 0).map_or(-1, |t| t / 5 - 1),
            Rapid(which) => deep(which).map_or(-1, |r| match (r[12] >> 4, i32::from(word(r, 13))) {
                (0, _) => 0,
                (1, t) if (5..=55).contains(&t) && t % 5 == 0 => t / 5,
                _ => -1,
            }),
        }
    }
    fn fits(&self, s: &Sheet) -> bool {
        let n = self.number(s);
        self.what == Sleep && s.status[SLEEP] > 0 || if self.names.is_empty() { (self.range[0]..=self.range[1]).contains(&n) } else { n >= 0 }
    }
    fn write(&self, s: &mut Sheet, n: i32) -> Result<()> {
        let name = usize::try_from(n).ok().and_then(|n| self.names.get(n)).map(|n| n.0);
        if if self.names.is_empty() { !(self.range[0]..=self.range[1]).contains(&n) } else { name.is_none() } {
            return Err(INVALID.into());
        }
        let v = name.unwrap_or(n as u8);
        let set = |b: &mut u8, mask: u8, to: u8| *b = *b & !mask | to & mask;
        match self.what {
            Lift => set(&mut s.status[FLAGS], 3, v),
            Level => set(&mut s.status[LEVEL], 15, v),
            Bit(bit) => set(&mut s.status[FLAGS], bit, if v > 0 { bit } else { 0 }),
            Fast => set(&mut s.status[SPEED], 1, v),
            Angle => s.status[ANGLE] = v,
            Sleep => s.status[SLEEP] = v,
            Delay => s.status[DELAY] = v,
            Press(which) => {
                let i = magnet(&s.magnets, which).ok_or(INVALID)?;
                let travel = 5 * (u16::from(v) + 1);
                s.magnets[i + 5..][..2].copy_from_slice(&travel.to_le_bytes());
                s.magnets[i + 7..][..2].copy_from_slice(&travel.saturating_sub(10).max(5).to_le_bytes());
            }
            Rapid(which) => {
                let i = magnet(&s.magnets, which).ok_or(INVALID)?;
                set(&mut s.magnets[i + 12], 0xf0, if v > 0 { 0x10 } else { 0 });
                if v > 0 {
                    let back = (5 * u16::from(v)).to_le_bytes();
                    s.magnets[i + 13..][..2].copy_from_slice(&back);
                    s.magnets[i + 15..][..2].copy_from_slice(&back);
                }
            }
        }
        Ok(())
    }
}
fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

impl Model {
    fn extras(&self, s: &Sheet) -> Vec<Extra> {
        let extra = |id, name, note, what, names: Names, range, unit| Extra { id, name, note, what, names: names.to_vec(), range, unit };
        let switch = |id, name, note, what| extra(id, name, note, what, SWITCH, [0; 3], "");
        let mut all = vec![];
        let height = |what, names: Steps| Extra { names, ..extra("lift", "Lift-off distance", "How high it can be lifted and still move the pointer.", what, &[], [0; 3], "") };
        if self.features.levels() {
            let mut steps = if self.known.levels.is_empty() { self.known.lift.clone() } else { self.known.levels.clone() };
            steps.sort_unstable();
            let count = usize::from(s.status[LEVEL] >> 4);
            steps.truncate(if count > 0 { count } else { steps.len() });
            all.push(height(Level, steps));
        } else {
            all.push(height(Lift, self.known.lift.clone()));
        }
        if self.known.sensor {
            all.push(switch("motion", "Motion sync", "Measures in step with its reports.", Bit(0x10)));
            all.push(switch("snap", "Angle snapping", "Straightens lines that are almost straight.", Bit(8)));
            all.push(switch("ripple", "Ripple control", "Smooths small waves at a high DPI.", Bit(4)));
        }
        if self.features.fast() {
            all.push(switch("performance", "High speed mode", "Follows faster and needs more battery.", Fast));
        }
        if self.features.angle() {
            all.push(extra("angle", "Sensor angle", "Turns the direction to how you hold it.", Angle, &[], [-90, 90, 1], "°"));
        }
        all.push(switch("reverse", "Scroll the other way", "", Bit(0x40)));
        if self.features.magnets() {
            for (press, rapid, a, b, which) in [
                ("pressLeft", "rapidLeft", "Left button depth", "Left button rapid trigger", 0),
                ("pressRight", "rapidRight", "Right button depth", "Right button rapid trigger", 2),
            ] {
                all.push(extra(press, a, "How deep it goes until it clicks.", Press(which), &[], [1, 12, 1], ""));
                all.push(extra(rapid, b, "How far it comes back until it can click again. 0 is off.", Rapid(which), &[], [0, 11, 1], ""));
            }
        }
        if !self.older {
            all.push(extra("sleep", "Sleeps after", "", Sleep, NAPS, [0; 3], ""));
        }
        all.push(extra("debounce", "Click delay", "", Delay, &[], [0, 20, 1], " ms"));
        all.into_iter().filter(|e| e.names.len() != 1 && (!e.names.is_empty() || e.range[1] > 0) && e.fits(s)).collect()
    }
    /// The one in use, how many there are, and where they are.
    fn gears<'a>(&self, s: &'a Sheet) -> (usize, usize, &'a [u8]) {
        let level = usize::from(s.status[2 + self.way] >> 4);
        if self.older {
            (level, 3, &[0, 1, 2])
        } else if self.features.split() {
            let i = usize::from(self.way == 1);
            (s.gears[1 + i].into(), s.gears[3 + i].into(), &s.gears[5 + 6 * i..][..6])
        } else {
            (level, s.status[49].into(), &s.status[43..49])
        }
    }
    fn held(&self, s: &Sheet) -> Vec<u16> {
        let (_, count, all) = self.gears(s);
        all.iter().take(count).filter_map(|c| RATES.get(usize::from(*c)).copied()).collect()
    }
    /// Speeds, the one in use and how many there are.
    fn stages<'a>(&self, s: &'a Sheet) -> (&'a [u8], usize, usize) {
        let b = if self.features.axes() { &s.axes } else { &s.status };
        if self.features.axes() { (&b[5..15], usize::from(b[1 + self.way] & 15), b[4].into()) } else { (&b[5..15], usize::from(b[2 + self.way] & 15), b[COUNT].into()) }
    }
    fn config(&self, s: &Sheet) -> Result<Config> {
        let (all, active, count) = self.stages(s);
        let (level, gears, table) = self.gears(s);
        if !(1..=5).contains(&count) || active >= count || !(1..=6).contains(&gears) || level >= gears || s.status[1] > 4 {
            return Err(STRANGE.into());
        }
        let dpi: Vec<u32> = (0..count).map(|i| word(all, 2 * i).into()).collect();
        if dpi.iter().any(|d| !(50..=50_000).contains(d)) {
            return Err(STRANGE.into());
        }
        let polling = *RATES.get(usize::from(table[level])).ok_or(STRANGE)?;
        let light = s.light.map(|l| Light {
            effect: EFFECTS.get(usize::from(l[0])).unwrap_or(&UNCHANGED).to_string(), brightness: ((u16::from(l[1]) * 100 + 127) / 255) as u8, speed: l[2] / 86, color: [l[3], l[4], l[5]],
            keys: vec![],
        });
        Ok(Config {
            profile: s.status[1], light, mouse: Some(Mouse { dpi, active: active as u8 + 1, polling, lift: 0, snapping: false }),
            bindings: self.known.buttons.iter().zip(&s.buttons).map(|(b, c)| (b.1.clone(), does(c, b.2, self.older))).collect(),
            more: self.extras.iter().map(|e| (e.id.into(), e.number(s))).collect(),
            ..Default::default()
        })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Sheet> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let mut ok = same == *new && old.light.is_some() == new.light.is_some() && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys());
        ok &= b.lift == 0 && !b.snapping && (1..=5).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&b.active.into());
        let [least, most, step] = self.dpi;
        ok &= b.dpi.iter().all(|d| a.dpi.contains(d) || (least..=most).contains(d) && d.is_multiple_of(step));
        ok &= a.polling == b.polling || self.rates.contains(&b.polling);
        if let (Some(a), Some(b)) = (&old.light, &new.light) {
            ok &= if b.effect == UNCHANGED { a == b } else { self.effects().contains(&&b.effect[..]) && b.keys.is_empty() && b.speed < 3 && b.brightness <= 100 };
        }
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let mut out = s.clone();
        if (&a.dpi, a.active) != (&b.dpi, b.active) {
            let (_, _, had) = self.stages(s);
            let axes = self.features.axes();
            let all = if axes { &mut out.axes } else { &mut out.status };
            for (i, dpi) in b.dpi.iter().enumerate() {
                let dpi = (*dpi as u16).to_le_bytes();
                let (x, y) = (5 + 2 * i, 21 + 2 * i);
                let new = all[x..x + 2] != dpi || i >= had;
                // Down follows as long as it was the same as across.
                if axes && new && (i >= had || all[x..x + 2] == all[y..y + 2]) {
                    all[y..y + 2].copy_from_slice(&dpi);
                }
                all[x..x + 2].copy_from_slice(&dpi);
            }
            let (levels, count) = if axes { (1, 4) } else { (2, COUNT) };
            all[count] = b.dpi.len() as u8;
            // The older of those with two axes keep the stage for each of them.
            let now = b.active - 1;
            let mask = if axes && self.version < 6 { 0xff } else { 15 };
            for l in &mut all[levels..levels + 3] {
                *l = *l & !mask | (now << 4 | now) & mask;
            }
        }
        if a.polling != b.polling {
            let (level, count, table) = self.gears(s);
            let to = RATES.iter().position(|r| *r == b.polling).ok_or(INVALID)? as u8;
            let found = table[..count].iter().position(|c| *c == to);
            let i = usize::from(self.way == 1);
            if found.is_none() {
                let at = if self.features.split() { &mut out.gears[5 + 6 * i + level] } else { &mut out.status[43 + level] };
                *at = to;
            }
            let level = found.unwrap_or(level) as u8;
            if self.features.split() {
                out.gears[1 + i] = level;
            } else {
                out.status[2..5].iter_mut().for_each(|l| *l = *l & 15 | level << 4);
            }
        }
        for e in self.extras.iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            e.write(&mut out, *new.more.get(e.id).ok_or(INVALID)?)?;
        }
        let changed = if s.magnets != out.magnets { [0, 2].map(|w| magnet(&out.magnets, w)) } else { [None; 2] };
        for i in changed.into_iter().flatten() {
            let r = &mut out.magnets[i..i + 22];
            let room = 65u16.saturating_sub(word(r, 5));
            if word(r, 13) > room {
                if r[12] >> 4 == 1 {
                    return Err("There is no room for that much rapid trigger below this depth. Choose less of one of them.".into());
                }
                let back = room.max(1).to_le_bytes();
                r[13..15].copy_from_slice(&back);
                r[15..17].copy_from_slice(&back);
            }
        }
        for ((_, name, own), b) in self.known.buttons.iter().zip(&mut out.buttons) {
            if let Some(to) = new.bindings.get(name).filter(|v| old.bindings.get(name) != Some(*v)) {
                if to == OWN && *own != OWN {
                    return Err(format!("Choose \u{201c}{own}\u{201d} to give it back what it does by itself."));
                }
                *b = if to == own { [0; 8] } else { code(to, self.older).ok_or(INVALID)? };
            }
        }
        if let (Some(a), Some(b), Some(l)) = (&old.light, &new.light, &mut out.light) {
            if a.effect != b.effect {
                l[0] = EFFECTS.iter().position(|e| *e == b.effect).ok_or(INVALID)? as u8;
            }
            if a.brightness != b.brightness {
                l[1] = (u16::from(b.brightness) * 255 / 100) as u8;
            }
            if a.speed != b.speed {
                l[2] = [43, 128, 255][usize::from(b.speed)];
            }
            l[3..].copy_from_slice(&b.color);
        }
        Ok(out)
    }
    fn effects(&self) -> Vec<&'static str> {
        EFFECTS.iter().enumerate().filter(|(i, _)| *i == 0 || self.known.effects.contains(&(*i as u8))).map(|e| *e.1).collect()
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let choice = |e: &Extra| Choice { id: e.id, name: e.name, note: e.note, names: e.names.iter().map(|n| n.1).collect(), range: e.range, unit: e.unit };
        let mut own: Vec<String> = DOES.iter().filter(|d| d.1 != "Nothing").map(|d| d.1.into()).collect();
        if self.known.buttons.iter().any(|b| b.2 == OWN) {
            own.push(OWN.into());
        }
        let actions = grouped(own, MEDIA.iter().map(|m| m.1.into()).collect(), |n| code(n, self.older).is_some());
        let limits = Limits {
            dpi: self.dpi, stages: (1..=5).collect(), rates: self.rates.clone(), more: self.extras.iter().map(choice).collect(),
            effects: if self.light { self.effects().into_iter().map(Into::into).collect() } else { vec![] },
            buttons: self.known.buttons.iter().filter(|_| self.buttons).map(|b| b.1.clone()).collect(), actions: if self.buttons { actions } else { vec![] },
            ..Default::default()
        };
        let (all, light) = (self.settings, self.light);
        let capabilities = [
            ("battery", true), ("dpi", all), ("polling", all), ("lighting", light), ("brightness", light), ("speed", light), ("buttons", self.buttons), ("more", !self.extras.is_empty()),
        ];
        Device {
            id, model: self.known.name.into(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits: if all { limits } else { Limits::default() }, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

trait Pipe {
    fn write(&self, b: &[u8]) -> Result<()>;
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, report: u8) -> Result<Vec<u8>>;
    /// The next one that comes by itself.
    fn next(&self, ms: u64) -> Option<Vec<u8>>;
}
struct Link<P> {
    pipe: P,
    model: Model,
}
const TOOK: u8 = 0xe4;
/// A short one for settings, a long one for what does not fit.
#[derive(Clone, Copy, PartialEq)]
enum Size {
    Short,
    Long,
}
use Size::*;
impl<P: Pipe> Link<P> {
    fn frame(&self, size: Size, data: &[u8]) -> Vec<u8> {
        let (report, len) = match (self.model.older, size) {
            (true, Short) => (0x51, 20),
            (true, Long) => (0x52, 64),
            (false, Short) => (0xb5, 20),
            (false, Long) => (0xb3, 63),
        };
        let mut b = vec![0; len + 1];
        b[0] = report;
        b[1..=data.len()].copy_from_slice(data);
        b
    }
    /// Waits for an answer that repeats this. What was fetched before may still be there.
    fn fetch(&self, report: u8, echo: &[u8], ms: u64) -> Result<Option<Vec<u8>>> {
        for _ in 0..ms / 25 {
            if let Some(b) = self.pipe.next(25) {
                if b.starts_with(&[0x54, TOOK, 2]) {
                    return Err(ASLEEP.into());
                }
            }
            let mut b = self.pipe.get(report)?;
            if b.get(1..=echo.len()) == Some(echo) {
                b.resize(65, 0);
                return Ok(Some(b.split_off(1)));
            }
        }
        Ok(None)
    }
    /// The answer repeats the first of what was sent.
    fn ask(&self, size: Size, data: &[u8], echo: u8, repeats: usize) -> Result<Vec<u8>> {
        let b = self.frame(size, data);
        let start = [&[echo], &data[1..repeats]].concat();
        for _ in 0..3 {
            if self.model.older {
                if self.pipe.get(b[0])?.get(1..=repeats) == Some(&start) {
                    // An older answer to the same. Asked something else, it makes room.
                    let mut other = vec![if data[0] == 3 { 7 } else { 3 }];
                    if repeats > 1 {
                        other = data.to_vec();
                        other[1] = u8::from(data[1] == 0);
                    }
                    self.pipe.put(&self.frame(size, &other))?;
                    self.fetch(b[0], &other, 300)?;
                }
                self.pipe.put(&b)?;
                if let Some(a) = self.fetch(b[0], &start, 800)? {
                    return Ok(a);
                }
                continue;
            }
            self.pipe.write(&b)?;
            let until = Instant::now() + Duration::from_millis(600);
            while let Some(mut a) = self.pipe.next(until.saturating_duration_since(Instant::now()).as_millis() as u64) {
                if a[0] == b[0] + 1 && a.get(1..=repeats) == Some(&start) {
                    a.resize(65, 0);
                    return Ok(a.split_off(1));
                }
            }
        }
        Err(ASLEEP.into())
    }
    fn tell(&self, size: Size, data: &[u8]) -> Result<()> {
        let b = self.frame(size, data);
        let (ms, times) = if self.model.older { (800, 1) } else { (600, 2) };
        for _ in 0..times {
            if self.model.older { self.pipe.put(&b)? } else { self.pipe.write(&b)? }
            if self.model.older && !self.model.air {
                // It says nothing about it.
                self.pipe.next(20);
                return Ok(());
            }
            let until = Instant::now() + Duration::from_millis(ms);
            while let Some(a) = self.pipe.next(until.saturating_duration_since(Instant::now()).as_millis() as u64) {
                match a[..] {
                    [0x54, TOOK, 2, ..] => return Err(ASLEEP.into()),
                    [0x54, TOOK, ..] if self.model.older => return Ok(()),
                    [r, TOOK, state, what, ..] if r == b[0] + 1 && what == data[0] => return if state == 0 { Ok(()) } else { Err("The mouse did not take it. Try again.".into()) },
                    [r, what, ..] if r == b[0] + 1 && what == data[0] => return Ok(()),
                    _ => {}
                }
            }
        }
        // The older ones do not promise to say anything. Reading it back shows it.
        if self.model.older { Ok(()) } else { Err(ASLEEP.into()) }
    }

    fn status(&self) -> Result<Vec<u8>> {
        if self.model.older { self.ask(Short, &[7], 7, 1) } else { self.ask(Long, &[6], 6, 1) }
    }
    /// The mouse that the receiver is linked to.
    fn linked(&self) -> Result<Option<(u16, u16)>> {
        let b = self.ask(Short, &[3], 3, 1)?;
        Ok((0..usize::from(b[1]).min(3)).map(|i| &b[2 + 5 * i..][..5]).find(|m| m[4] == 1).map(|m| (word(m, 0), word(m, 2))))
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        if let Some(pair) = self.model.pair {
            if self.linked()?.is_some_and(|l| l.1 != pair) {
                return Err(OFFLINE.into());
            }
        }
        let (level, charging) = if self.model.older {
            let b = self.ask(Short, &[6], 6, 1)?;
            (b[10], b[11] & 3 == 1)
        } else {
            let b = self.status()?;
            (b[19] & 127, b[19] > 127)
        };
        Ok((Some(level).filter(|l| *l <= 100), charging))
    }
    fn buttons(&self) -> Result<Vec<Code>> {
        let one = |i: u8| Ok(self.ask(Long, &[0x62, i], 0x62, 2)?[3..11].try_into().unwrap());
        self.model.known.buttons.iter().map(|b| one(b.0)).collect()
    }
    fn light(&self) -> Result<[u8; 6]> {
        if self.model.older {
            let effect = self.ask(Short, &[0x12], 0x12, 1)?[3];
            let b = self.ask(Short, &[0x18, effect], 0x18, 1)?;
            return Ok([effect, b[5], b[6], b[2], b[3], b[4]]);
        }
        Ok(self.ask(Short, &[0x23], 0x21, 1)?[1..7].try_into().unwrap())
    }
    fn sheet(&self) -> Result<Sheet> {
        let (m, f) = (&self.model, self.model.features);
        Ok(Sheet {
            status: self.status()?,
            axes: if f.axes() { self.ask(Long, &[0x49], 0x49, 1)? } else { vec![] },
            gears: if f.split() { self.ask(Short, &[0x4b], 0x4b, 1)? } else { vec![] },
            magnets: if f.magnets() { self.ask(Long, &[0x65], 0x65, 1)? } else { vec![] },
            buttons: if m.buttons { self.buttons()? } else { vec![] },
            light: if m.light { Some(self.light()?) } else { None },
        })
    }
    fn config(&self) -> Result<Config> {
        self.model.config(&self.sheet()?)
    }

    /// Finds out which one it is and what it can do.
    fn know(pipe: P, vendor: u16, id: u16, older: bool) -> Result<Self> {
        let air = RECEIVERS.contains(&(vendor, id));
        // A keyboard is not asked anything.
        if !air && library(vendor, id).is_none() {
            return Err(INVALID.into());
        }
        let nobody = Known { name: "", dpi: [0; 2], rate: 0, lift: vec![], levels: vec![], buttons: vec![], effects: vec![], sensor: false };
        let model = Model {
            known: nobody, older, air, pair: None, way: air.into(), version: 0, features: Skills::default(), dpi: [0; 3], rates: vec![], extras: vec![], buttons: false, light: false,
            settings: false,
        };
        let mut link = Link { pipe, model };
        let own = if older { link.ask(Short, &[6], 6, 1)? } else { link.ask(Short, &[2, air.into()], 2, 1)? };
        let m = &mut link.model;
        m.way = usize::from(own[9] & 7).min(2);
        let known = if air {
            let said = (word(&own, 3), word(&own, 5));
            let linked = link.linked()?;
            link.model.pair = linked.map(|l| l.1);
            linked.and_then(|l| library(l.0, l.1)).or_else(|| library(said.0, said.1))
        } else {
            library(vendor, id)
        };
        // A keyboard, or one that is not known.
        link.model.known = known.ok_or(INVALID)?;
        link.battery()?;
        let status = link.status()?;
        let m = &mut link.model;
        if !older {
            m.version = word(&own, 1);
            m.features = Skills(if m.version >= 6 { [own[11], own[12], own[13], own[15]] } else { [status[26], status[53], status[60], 0] });
        }
        let (most, step) = (word(&status, 40).into(), status[42].into());
        let [least, highest] = m.known.dpi;
        m.dpi = [least, if m.features.limits() && most > least { most } else { highest }, if m.features.limits() && step > 0 { step } else { 50 }];
        let sheet = match link.sheet() {
            Ok(s) if link.model.config(&s).is_ok() => s,
            Err(e) if e == ASLEEP => return Err(e),
            _ => return Ok(link),
        };
        let m = &mut link.model;
        m.settings = true;
        m.rates = m.held(&sheet);
        if m.features.gears() {
            m.rates.extend(RATES[..6].iter().filter(|r| **r <= m.known.rate));
        }
        m.rates.sort_unstable();
        m.rates.dedup();
        m.extras = m.extras(&sheet);
        // One of them is a left click.
        let left = |all: &Vec<Code>, m: &Model| m.known.buttons.iter().zip(all).any(|(b, c)| does(c, b.2, older) == CLICKS[0]);
        link.model.buttons = link.buttons().is_ok_and(|all| left(&all, &link.model));
        link.model.light = !link.model.known.effects.is_empty() && link.light().is_ok_and(|l| l[0] <= 6);
        Ok(link)
    }
    fn write(&self, old: &Sheet, new: &Sheet) -> Result<()> {
        let m = &self.model;
        let (a, b) = (&old.status, &new.status);
        let speeds = |s: &[u8]| ([s[2] & 15, s[3] & 15, s[4] & 15], s[5..15].to_vec(), s[COUNT]);
        if speeds(a) != speeds(b) {
            let (now, all, count) = speeds(b);
            self.tell(Short, &[&[0x40], &[now[m.way]; 3][..], &all, &[count]].concat())?;
        }
        if old.axes != new.axes {
            let c = &new.axes;
            let end = if m.version >= 6 { 38 } else { 45 };
            self.tell(Long, &[&[0x48], &c[1..15], &[0; 6], &c[21..31], &[0; 6], &c[37..end]].concat())?;
        }
        let rates = |s: &[u8]| (s[2 + m.way] >> 4, s[43..50].to_vec());
        if rates(a) != rates(b) {
            let (level, all) = rates(b);
            if m.older {
                self.tell(Short, &[0x41, level, level, 0, 1, 2])?;
            } else {
                let count = usize::from(all[6]);
                let mut c = [0x41, level, level, 0, 0, 0, 0, 0, 0, all[6]];
                c[3..3 + count].copy_from_slice(&all[..count]);
                self.tell(Short, &c)?;
            }
        }
        if old.gears != new.gears {
            self.tell(Short, &[&[0x4a], &new.gears[1..17]].concat())?;
        }
        let sensor = |s: &[u8]| (s[FLAGS], s[SPEED] & 1, s[LEVEL] & 15);
        if sensor(a) != sensor(b) {
            let (flags, fast, level) = sensor(b);
            let on = |bit: u8| if flags & bit > 0 { 1 } else { 2 };
            let levels = m.features.levels();
            // All of it at once. Nothing leaves one as it is.
            let c = [0x42, if levels { 0 } else { flags & 3 }, on(4), on(8), on(0x10), 0, 3 - on(0x40), 0, if m.features.fast() { 1 + fast } else { 0 }, 0, 0, if levels { level } else { 0 }];
            self.tell(Short, &c)?;
        }
        if a[ANGLE] != b[ANGLE] {
            self.tell(Short, &[0x42, 0, 0, 0, 0, 0, 0, 0, 0, 2, b[ANGLE]])?;
        }
        if a[DELAY] != b[DELAY] {
            self.tell(Short, &[0x43, b[DELAY]])?;
        }
        if a[SLEEP] != b[SLEEP] {
            self.tell(Short, &[0x0a, 1, b[SLEEP]])?;
        }
        if old.magnets != new.magnets {
            // The rest of each is what it measures.
            let one = |i: usize| [&new.magnets[i..i + 17], &[0; 5]].concat();
            self.tell(Long, &[vec![0x55, 2], one(2), one(24)].concat())?;
        }
        for (i, c) in new.buttons.iter().enumerate().filter(|(i, c)| old.buttons[*i] != **c) {
            self.tell(Long, &[&[0x52, m.known.buttons[i].0, 0], &c[..]].concat())?;
        }
        match new.light.filter(|l| old.light != Some(*l)) {
            Some([effect, bright, speed, r, g, b]) if m.older => {
                self.tell(Short, &[0x22, 1, effect])?;
                if effect > 0 {
                    self.tell(Short, &[0x23, 1, effect, bright])?;
                    self.tell(Short, &[0x27, 1, effect, speed])?;
                    self.tell(Short, &[0x28, 1, effect, r, g, b])?;
                }
            }
            Some(l) => self.tell(Short, &[&[0x24], &l[..]].concat())?,
            None => {}
        }
        Ok(())
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let now = self.sheet()?;
        if self.model.config(&now)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let edited = self.model.edit(&now, old, new)?;
        if edited == now {
            return Ok(());
        }
        self.write(&now, &edited)?;
        // Told through a receiver it takes a moment.
        for _ in 0..6 {
            self.pipe.next(80);
            if self.config().is_ok_and(|c| kept(&c, new)) {
                return Ok(());
            }
        }
        Err("The mouse did not take it. Try again.".into())
    }
}
/// The colour and the rest do not matter while the light is off.
fn kept(now: &Config, new: &Config) -> bool {
    let mut now = now.clone();
    let off = |c: &Config| c.light.as_ref().is_some_and(|l| l.effect == EFFECTS[0]);
    if off(&now) && off(new) {
        now.light = new.light.clone();
    }
    now == *new
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn write(&self, b: &[u8]) -> Result<()> {
        self.0.write(b).map(|_| ()).map_err(|_| OFFLINE.into())
    }
    fn put(&self, b: &[u8]) -> Result<()> {
        Features::put(&self.0, b)
    }
    fn get(&self, report: u8) -> Result<Vec<u8>> {
        Features::get(&self.0, report)
    }
    fn next(&self, ms: u64) -> Option<Vec<u8>> {
        let mut b = [0; 65];
        let n = self.0.read_timeout(&mut b, ms as i32).ok()?;
        (n > 1).then(|| b[..n].to_vec())
    }
}
/// Whether it is one of the older ones. Those that another part of this program speaks to are left out.
fn part(d: &DeviceInfo) -> Option<bool> {
    let older = match (d.usage_page(), d.usage()) {
        (0xffc1, 1) => false,
        (0x8c, 1) => true,
        _ => return None,
    };
    match (d.vendor_id(), d.product_id()) {
        (KEYCHRON, id) => !dms::NEWEST.contains(&id),
        // By cable it does not say what it holds.
        (TELINK, id) => older && id == 0xff30,
        _ => false,
    }
    .then_some(older)
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d).is_some() && RECEIVERS.contains(&(d.vendor_id(), d.product_id()))
}
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    let fits = if part(d).ok_or(INVALID)? {
        // One that has the newer way in too is asked there.
        let newer = |o: &DeviceInfo| (o.vendor_id(), o.product_id(), o.usage_page()) == (d.vendor_id(), d.product_id(), 0xffc1);
        reports(d).contains(&0x51) && !api.device_list().any(newer)
    } else {
        [0xb3, 0xb5].iter().all(|r| outputs(d).contains(r))
    };
    if !fits {
        return Err(INVALID.into());
    }
    Ok(Wire(d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?))
}

/// Those that answered once.
static KNOWN: LazyLock<Mutex<HashMap<CString, Model>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<Link<Wire>> {
    let model = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    Ok(Link { pipe: wire(&api, d)?, model })
}
impl Provider for Keychron {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list() {
            let Some(older) = part(d) else { continue };
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let Ok(link) = wire(api, d).and_then(|w| Link::know(w, d.vendor_id(), d.product_id(), older)) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            let id = named("keychron", d);
            let receiver = model.air.then(|| d.path().into());
            found.push(Target { device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let level = open(t)?.battery();
        if level.as_ref().is_err_and(|e| e == OFFLINE) {
            // Another mouse on the same receiver, perhaps.
            KNOWN.lock().unwrap().remove(&t.path);
        }
        level
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = open(t)?;
        if link.model.settings { link.config() } else { Ok(Config::default()) }
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if link.model.settings { link.apply(old, new) } else { Err(INVALID.into()) }
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        if !kept(&open(t)?.config()?, new) {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    struct Fake {
        older: bool,
        air: bool,
        own: Vec<u8>,
        linked: (u16, u16),
        held: RefCell<Sheet>,
        /// By number, with what they do.
        buttons: RefCell<HashMap<u8, Code>>,
        out: RefCell<VecDeque<Vec<u8>>>,
        /// What can be fetched, by the number of the report.
        ready: RefCell<HashMap<u8, Vec<u8>>>,
        awake: Cell<bool>,
        told: RefCell<Vec<u8>>,
    }
    fn bytes(s: &str) -> Vec<u8> {
        let mut b: Vec<u8> = s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
        b.resize(64, 0);
        b
    }
    /// As a real M7 8K answered through its receiver.
    const WHO: &str = "02 04 00 34 34 56 d0 01 01 11 04";
    const M7: &str = "06 00 32 32 02 90 01 20 03 40 06 80 0c 88 13 13 05 00 0a 46 00 00 00 00 00 00 b7 00 00 00 00 \
                      00 00 00 00 00 00 00 04 04 00 00 00 00 00 02 03 04 05 06 05";
    /// As a real Darmoshark M3 answered through its receiver.
    const M3: &str = "07 00 13 13 03 90 01 20 03 40 06 80 0c c0 12 35 05 08 00 00";
    fn pipe(vendor: u16, id: u16, older: bool, model: u16) -> Fake {
        let air = RECEIVERS.contains(&(vendor, id));
        let mut own = bytes(WHO);
        own[3..5].copy_from_slice(&vendor.to_le_bytes());
        own[5..7].copy_from_slice(&model.to_le_bytes());
        own[9] = u8::from(air) | 0x10;
        if older {
            (own[0], own[10], own[11]) = (6, 88, 1);
        }
        let mut status = bytes(if older { M3 } else { M7 });
        let k = library(vendor, model).unwrap();
        if !k.levels.is_empty() || !k.lift.iter().any(|l| l.0 == 3) {
            status[FLAGS] = status[FLAGS] & !3 | 1;
        }
        let light = (!k.effects.is_empty()).then_some([1, 255, 128, 0, 96, 255]);
        let mut magnets = bytes("65 02 02 02 03 19 1e 19 00 0f 00 07 28 00 12 05 00 05 00");
        magnets.copy_within(2..24, 24);
        magnets[24] = 0;
        let mut axes = bytes("49 22 22 22 05");
        axes[5..15].copy_from_slice(&status[5..15]);
        axes[21..31].copy_from_slice(&status[5..15]);
        let gears = bytes("4b 02 05 03 06 00 01 02 00 00 00 00 01 02 03 04 05");
        Fake {
            older, air, own, linked: (vendor, model), held: Sheet { status, axes, gears, magnets, buttons: vec![], light }.into(),
            buttons: HashMap::from([(0, [1, 1, 0, 0, 0, 0, 0, 0]), (3, [8, 7, 1, 6, 0, 0, 0, 0])]).into(), out: VecDeque::new().into(), ready: HashMap::new().into(), awake: true.into(),
            told: vec![].into(),
        }
    }
    impl Fake {
        fn with(self, features: [u8; 4], version: u8) -> Self {
            let mut f = self;
            f.own[1] = version;
            let status = &mut f.held.get_mut().status;
            [f.own[11], f.own[12], f.own[13], f.own[15]] = features;
            (status[26], status[53], status[60]) = (features[0], features[1], features[2]);
            f
        }
        fn hear(&self, b: &[u8]) {
            let (report, b) = (b[0], &b[1..]);
            let short = matches!(report, 0x51 | 0xb5);
            assert_eq!(b.len(), if short { 20 } else if self.older { 64 } else { 63 });
            let mut out = self.out.borrow_mut();
            // Its receiver answers for itself.
            let itself = matches!(b[0], 2 | 3) || self.older && b[0] == 6;
            if !self.awake.get() && !(itself && self.air) {
                if self.older && self.air {
                    out.push_back(vec![0x54, TOOK, 2, 0]);
                }
                return;
            }
            let mut held = self.held.borrow_mut();
            let mut a = b.to_vec();
            a.resize(64, 0);
            let mut told = true;
            {
                let Sheet { status, axes, gears, magnets, light, .. } = &mut *held;
                match (b[0], short) {
                    (2, true) if !self.older => (a, told) = (self.own.clone(), false),
                    (6, true) if self.older => (a, told) = (self.own.clone(), false),
                    (3, true) => {
                        let (v, i) = (self.linked.0.to_le_bytes(), self.linked.1.to_le_bytes());
                        // One that is not there comes first.
                        a = [&[3, 2, 0x34, 0x34, 1, 2, 0], &v[..], &i, &[1]].concat();
                        told = false;
                    }
                    (6, false) if !self.older => (a, told) = (status.clone(), false),
                    (7, true) if self.older => (a, told) = (status.clone(), false),
                    (0x49, false) => (a, told) = (axes.clone(), false),
                    (0x4b, true) => (a, told) = (gears.clone(), false),
                    (0x65, false) => (a, told) = (magnets.clone(), false),
                    (0x62, false) => {
                        a[3..11].copy_from_slice(self.buttons.borrow().get(&b[1]).unwrap_or(&[0; 8]));
                        told = false;
                    }
                    (0x23, true) if !self.older => {
                        a[0] = 0x21;
                        a[1..7].copy_from_slice(&light.unwrap());
                        told = false;
                    }
                    (0x12, true) => (a[3], told) = (light.unwrap()[0], false),
                    (0x18, true) => {
                        let [_, bright, speed, r, g, b] = light.unwrap();
                        a[2..7].copy_from_slice(&[r, g, b, bright, speed]);
                        told = false;
                    }
                    (0x40, true) => {
                        (0..3).for_each(|i| status[2 + i] = status[2 + i] & 0xf0 | b[1 + i]);
                        status[5..15].copy_from_slice(&b[4..14]);
                        status[COUNT] = b[14];
                    }
                    (0x41, true) => {
                        (0..3).for_each(|i| status[2 + i] = status[2 + i] & 15 | b[1] << 4);
                        if self.older {
                            assert_eq!(b[3..6], [0, 1, 2]);
                        } else {
                            status[43..49].copy_from_slice(&b[3..9]);
                            status[49] = b[9];
                        }
                    }
                    (0x42, true) if b[9] == 2 => status[ANGLE] = b[10],
                    (0x42, true) => {
                        let on = |v: u8, bit: u8| if v == 1 { bit } else { assert_eq!(v, 2); 0 };
                        status[FLAGS] = if b[1] > 0 { b[1] } else { status[FLAGS] & 3 } | on(b[2], 4) | on(b[3], 8) | on(b[4], 0x10) | on(3 - b[6], 0x40);
                        status[SPEED] = u8::from(b[8] == 2);
                        status[LEVEL] = status[LEVEL] & 0xf0 | b[11];
                    }
                    (0x43, true) => status[DELAY] = b[1],
                    (0x0a, true) => status[SLEEP] = b[2],
                    (0x48, false) => axes[1..45].copy_from_slice(&b[1..45]),
                    (0x4a, true) => gears[1..17].copy_from_slice(&b[1..17]),
                    (0x55, false) => {
                        for i in [2, 24] {
                            assert_eq!(b[i + 17..i + 22], [0; 5]);
                            magnets[i..i + 17].copy_from_slice(&b[i..i + 17]);
                        }
                    }
                    (0x52, false) => {
                        self.buttons.borrow_mut().insert(b[1], b[3..11].try_into().unwrap());
                    }
                    (0x24, true) => *light = Some(b[1..7].try_into().unwrap()),
                    (0x22, true) => light.as_mut().unwrap()[0] = b[2],
                    (0x23, true) => light.as_mut().unwrap()[1] = b[3],
                    (0x27, true) => light.as_mut().unwrap()[2] = b[3],
                    (0x28, true) => light.as_mut().unwrap()[3..].copy_from_slice(&b[3..6]),
                    _ => panic!("{b:02x?}"),
                }
            }
            a.resize(64, 0);
            if told {
                self.told.borrow_mut().push(b[0]);
                a = vec![TOOK, 0, b[0]];
                if self.older {
                    if self.air {
                        out.push_back(vec![0x54, TOOK, 0, 0]);
                    }
                    return;
                }
            }
            if self.older {
                self.ready.borrow_mut().insert(report, [&[report], &a[..]].concat());
            } else {
                // Something that was not asked for comes in between.
                out.push_back(vec![0xb4, 0xe2, 1, 0]);
                out.push_back([&[report + 1], &a[..a.len().min(63)]].concat());
            }
        }
    }
    impl Pipe for Fake {
        fn write(&self, b: &[u8]) -> Result<()> {
            assert!(!self.older);
            self.hear(b);
            Ok(())
        }
        fn put(&self, b: &[u8]) -> Result<()> {
            assert!(self.older);
            self.hear(b);
            Ok(())
        }
        fn get(&self, report: u8) -> Result<Vec<u8>> {
            Ok(self.ready.borrow().get(&report).cloned().unwrap_or(vec![report; 21]))
        }
        fn next(&self, _: u64) -> Option<Vec<u8>> {
            self.out.borrow_mut().pop_front()
        }
    }
    fn know(f: Fake, vendor: u16, id: u16) -> Result<Link<Fake>> {
        let older = f.older;
        Link::know(f, vendor, id, older)
    }
    /// One of each way: by receiver and by cable, with and without all that some can do.
    fn each() -> Vec<Link<Fake>> {
        let all = |f: Fake| f.with([0x98, 0x44, 3, 0], 6);
        let mut top = pipe(KEYCHRON, 0xd086, false, 0xd086).with([0x90, 0x40, 0, 0x10], 6);
        top.held.get_mut().status[LEVEL] = 0xb4;
        let mut own = all(pipe(KEYCHRON, 0xd074, false, 0xd074));
        own.held.get_mut().status[40..43].copy_from_slice(&[0x30, 0x75, 10]);
        vec![
            know(pipe(KEYCHRON, 0xd028, false, 0xd056), KEYCHRON, 0xd028).unwrap(),
            know(pipe(KEYCHRON, 0xd056, false, 0xd056), KEYCHRON, 0xd056).unwrap(),
            know(own, KEYCHRON, 0xd074).unwrap(),
            know(pipe(KEYCHRON, 0xd05a, false, 0xd074).with([0x90, 0, 3, 0], 5), KEYCHRON, 0xd05a).unwrap(),
            know(top, KEYCHRON, 0xd086).unwrap(),
            know(pipe(KEYCHRON, 0xd033, false, 0xd033).with([0x10, 0, 0, 0], 5), KEYCHRON, 0xd033).unwrap(),
            know(pipe(KEYCHRON, 0xd033, true, 0xd033), KEYCHRON, 0xd033).unwrap(),
            know(pipe(KEYCHRON, 0xd030, true, 0xd036), KEYCHRON, 0xd030).unwrap(),
            know(pipe(TELINK, 0xff30, true, 0xff12), TELINK, 0xff30).unwrap(),
        ]
    }

    #[test]
    fn it_reads_what_real_ones_say() {
        let link = know(pipe(KEYCHRON, 0xd028, false, 0xd056), KEYCHRON, 0xd028).unwrap();
        assert_eq!((link.model.known.name, link.battery().unwrap()), ("Keychron M7 8K", (Some(70), false)));
        let c = link.config().unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![400, 800, 1600, 3200, 5000], 3, 2000));
        let more = [("debounce", 0), ("lift", 0), ("motion", 1), ("performance", 0), ("reverse", 0), ("ripple", 0), ("sleep", 3), ("snap", 0)];
        assert_eq!(c.more, more.map(|(k, v)| (k.into(), v)).into());
        assert_eq!(["Left button", "Right button", "Back button", "Page down button"].map(|b| &c.bindings[b][..]), ["Left click", "Right click", "Ctrl+C", "PgDn"]);

        let link = know(pipe(TELINK, 0xff30, true, 0xff12), TELINK, 0xff30).unwrap();
        assert_eq!((link.model.known.name, link.battery().unwrap()), ("Darmoshark M3", (Some(88), true)));
        let c = link.config().unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![400, 800, 1600, 3200, 4800], 4, 500));
        assert_eq!((c.more["debounce"], c.more["lift"], c.more["motion"], c.more["ripple"], c.more.contains_key("sleep")), (8, 0, 1, 1, false));
        assert_eq!(&c.bindings["Rear side button"], OWN);

        for link in each() {
            let (device, c) = (link.model.device("x".into(), 1), link.config().unwrap());
            assert!(link.model.settings && link.model.buttons && link.pipe.told.borrow().is_empty());
            assert_eq!(device.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert!(device.limits.rates.contains(&c.mouse.unwrap().polling) && device.limits.buttons.len() == c.bindings.len(), "{}", link.model.known.name);
            assert_eq!(c.light.is_some(), link.model.known.name == "Keychron M3");
        }
        let all = each();
        let (own, top) = (&all[2], &all[4]);
        assert_eq!((own.model.dpi, own.config().unwrap().mouse.unwrap().polling), ([50, 30_000, 10], 1000));
        assert_eq!(all[3].config().unwrap().mouse.unwrap().polling, 8000);
        let c = own.config().unwrap();
        assert_eq!((c.more["pressLeft"], c.more["rapidRight"], c.more["angle"]), (4, 1, 0));
        // It counts in levels, from 0.7 mm up.
        assert_eq!((top.config().unwrap().more["lift"], top.model.extras[0].names.len()), (3, 11));
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for link in each() {
            let (m, name) = (&link.model, link.model.known.name);
            let device = m.device("x".into(), 1);
            let step = |change: &dyn Fn(&mut Config), told: &[u8]| {
                let old = link.config().unwrap();
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                assert_eq!(*link.pipe.told.borrow(), told, "{name} {new:?}");
                assert!(kept(&link.config().unwrap(), &new));
            };
            let rate = if m.features.split() { 0x4a } else { 0x41 };
            let dpi = if m.features.axes() { 0x48 } else { 0x40 };
            step(&|_| {}, &[]);
            for to in [125, 500, 1000] {
                if m.rates.contains(&to) && link.config().unwrap().mouse.unwrap().polling != to {
                    step(&|c| c.mouse.as_mut().unwrap().polling = to, &[rate]);
                }
            }
            step(&|c| c.mouse.as_mut().unwrap().dpi[1] = 950, &[dpi]);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.truncate(2); m.active = 1; }, &[dpi]);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.push(26_000); m.active = 3; }, &[dpi]);
            // The deepest, and the most that is left to come back.
            if m.features.magnets() {
                step(&|c| { c.more.insert("rapidLeft".into(), 0); c.more.insert("pressLeft".into(), 12); }, &[0x55]);
                step(&|c| { c.more.insert("pressLeft".into(), 1); c.more.insert("rapidLeft".into(), 11); }, &[0x55]);
                let old = link.config().unwrap();
                let mut new = old.clone();
                new.more.insert("pressLeft".into(), 5);
                assert!(link.apply(&old, &new).unwrap_err().contains("no room"));
            }
            for e in device.limits.more.iter().filter(|e| !e.id.starts_with("press") && !e.id.starts_with("rapid")) {
                let what = match e.id {
                    "sleep" => 0x0a,
                    "debounce" => 0x43,
                    _ => 0x42,
                };
                for to in if e.names.is_empty() { vec![e.range[1], e.range[0]] } else { vec![0, e.names.len() as i32 - 1] } {
                    if link.config().unwrap().more[e.id] != to {
                        step(&|c| { c.more.insert(e.id.into(), to); }, &[what]);
                    }
                }
            }
            step(&|c| { c.bindings.insert("Middle button".into(), "Back".into()); }, &[0x52]);
            assert_eq!(link.pipe.buttons.borrow()[&1][..2], [1, if m.older { 16 } else { 8 }]);
            step(&|c| { c.bindings.insert("Middle button".into(), "Shift".into()); c.bindings.insert("Right button".into(), "Mute".into()); }, &[0x52, 0x52]);
            step(&|c| { c.bindings.insert("Middle button".into(), "Middle click".into()); }, &[0x52]);
            assert_eq!(link.pipe.buttons.borrow()[&1], [0; 8]);
            for effect in &device.limits.effects {
                let lit = |c: &mut Config| c.light = Some(Light { effect: effect.clone(), color: [1, 2, 3], speed: 2, brightness: 40, keys: vec![] });
                let told: &[u8] = match (m.older, &effect[..]) {
                    (true, "Off") => &[0x22],
                    (true, _) => &[0x22, 0x23, 0x27, 0x28],
                    _ => &[0x24],
                };
                step(&lit, told);
            }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for link in each() {
            let (name, old) = (link.model.known.name, link.config().unwrap());
            let mouse = |change: &dyn Fn(&mut Mouse)| {
                let mut c = old.clone();
                change(c.mouse.as_mut().unwrap());
                c
            };
            let more = |id: &str, v| {
                let mut c = old.clone();
                c.more.insert(id.into(), v);
                c
            };
            let bound = |b: &str, to: &str| {
                let mut c = old.clone();
                c.bindings.insert(b.into(), to.into());
                c
            };
            let lit = Light { effect: "Party".into(), color: [0; 3], speed: 0, brightness: 1, keys: vec![] };
            for wrong in [
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 6]), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 50_050), mouse(&|m| m.dpi[0] = 415), mouse(&|m| m.active = 0),
                mouse(&|m| m.active = 6), mouse(&|m| m.polling = 250), mouse(&|m| m.lift = 1), more("sleep", 9), more("snap", 2), more("party", 1), more("debounce", 21), more("lift", 11),
                bound("Left button", "Nothing"), bound("Left button", OWN), bound("Right button", "Hold for layer 2"), bound("Fifth button", "Back"), Config { profile: 3, ..old.clone() },
                Config { mouse: None, ..old.clone() }, Config { light: Some(lit), ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{name} {wrong:?}");
            }
            link.pipe.awake.set(false);
            assert_eq!(link.config().unwrap_err(), ASLEEP);
            assert!(link.apply(&old, &mouse(&|m| m.active = 1)).is_err() && link.pipe.told.borrow().is_empty());
        }
        // Another mouse on the same receiver is not taken for the one before.
        let mut link = each().remove(0);
        link.pipe.linked.1 = 0xd050;
        assert_eq!(link.battery().unwrap_err(), OFFLINE);
        // One that is not known, as a keyboard, is left alone.
        let mut other = pipe(KEYCHRON, 0xd028, false, 0xd056);
        (other.linked.1, other.own[5]) = (0x0123, 0x23);
        assert!(know(other, KEYCHRON, 0xd028).is_err());
        let mut other = pipe(KEYCHRON, 0xd056, false, 0xd056);
        other.awake = false.into();
        assert_eq!(know(other, KEYCHRON, 0x0123).err().unwrap(), INVALID);
        // Speeds that make no sense: there is only its battery.
        let mut odd = pipe(KEYCHRON, 0xd056, false, 0xd056);
        odd.held.get_mut().status[COUNT] = 0;
        assert_eq!(know(odd, KEYCHRON, 0xd056).unwrap().model.device("x".into(), 1).capabilities, ["battery"]);
    }

    #[test]
    fn every_line_of_the_list_is_good() {
        let mut seen = HashSet::new();
        for l in include_str!("../../data/keychron.txt").lines().skip(1) {
            let hex = |i: usize| u16::from_str_radix(l.split(' ').nth(i).unwrap(), 16).unwrap();
            let k = library(hex(0), hex(1)).unwrap();
            let ids: HashSet<_> = k.buttons.iter().map(|b| b.0).collect();
            let names: HashSet<_> = k.buttons.iter().map(|b| &b.1).collect();
            assert!(seen.insert((hex(0), hex(1))) && !RECEIVERS.contains(&(hex(0), hex(1))) && !dms::NEWEST.contains(&hex(1)), "{l}");
            assert!((ids.len(), names.len()) == (k.buttons.len(), k.buttons.len()) && k.buttons.len() == l.split(' ').nth(7).unwrap().split(',').count(), "{l}");
            assert!(k.lift.len() == l.split(' ').nth(5).unwrap().matches('=').count() && k.levels.len() == l.split(' ').nth(6).unwrap().matches('=').count(), "{l}");
            assert!(k.dpi[0] < k.dpi[1] && RATES.contains(&k.rate) && k.effects.iter().all(|e| (1..=6).contains(e)), "{l}");
        }
        assert_eq!(seen.len(), 58);
        for older in [false, true] {
            for n in grouped(DOES.iter().map(|d| d.1.into()).collect(), MEDIA.iter().map(|m| m.1.into()).collect(), |n| code(n, older).is_some()).into_iter().flat_map(|g| g.1) {
                assert_eq!(does(&code(&n, older).unwrap(), OWN, older), n);
            }
        }
    }
}
