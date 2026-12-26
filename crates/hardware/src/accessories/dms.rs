//! Mice with a Nordic chip whose settings come in one or two whole blocks: Darmoshark, Orbital and
//! Keychron's 4K and newest 8K ones. The receiver passes on what has a certain bit set.
//!
//! The facts come from the notes of OpenMouse, which has recordings of a real Darmoshark M5 V2, and
//! from Cheddar for the older Darmoshark.
use super::*;
use compx::{LOW_HIGH, Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Dms;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The mouse does not answer. Move it, then try again.";

const NORDIC: u16 = 0x1915;
const KEYCHRON: u16 = 0x3434;
const LEMOKEY: u16 = 0x362d;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Two blocks: one for the sensor, one for the rest.
    Darmoshark,
    Orbital,
    /// The same with several rates to switch between.
    Geared,
    /// Everything in one block.
    Pathfinder,
    FourK,
    /// Only how full it is.
    Level,
}
use Kind::*;
impl Kind {
    fn two(self) -> bool {
        matches!(self, Darmoshark | Orbital | Geared)
    }
}

/// By cable: maker, number, kind, highest DPI and name. Those of Keychron's 4K ones are followed by
/// what they call themselves.
const MICE: [(u16, u16, Kind, u32, &str); 25] = [
    (NORDIC, 0x0802, Darmoshark, 30_000, "Darmoshark M5 Air V2"),
    (NORDIC, 0x0803, Darmoshark, 30_000, "Darmoshark M9"),
    (NORDIC, 0x0806, Darmoshark, 30_000, "Darmoshark M2 SE"),
    (NORDIC, 0x0807, Darmoshark, 30_000, "Darmoshark M3 Ultra"),
    (NORDIC, 0x0808, Darmoshark, 30_000, "Darmoshark M5 V2"),
    (NORDIC, 0x0809, Darmoshark, 30_000, "Darmoshark M3 Micro V2"),
    (NORDIC, 0x080a, Darmoshark, 30_000, "Darmoshark M6"),
    (NORDIC, 0x0811, Darmoshark, 30_000, "Darmoshark M4"),
    (NORDIC, 0x0812, Darmoshark, 40_000, "Darmoshark M6 Ultra"),
    (NORDIC, 0x0814, Darmoshark, 40_000, "Darmoshark AIR28"),
    (NORDIC, 0x0815, Darmoshark, 40_000, "Darmoshark M5 V2S"),
    (NORDIC, 0x0816, Darmoshark, 40_000, "Darmoshark M9 Pro"),
    (NORDIC, 0x0817, Darmoshark, 40_000, "Darmoshark M5 Air V2S"),
    (NORDIC, 0x0818, Darmoshark, 40_000, "Darmoshark M3 Micro V2S"),
    (NORDIC, 0x0819, Darmoshark, 40_000, "Darmoshark M2 Ultra"),
    (NORDIC, 0x080c, Orbital, 30_000, "Orbital Pathfinder V2"),
    (NORDIC, 0x0747, Pathfinder, 26_000, "Orbital Pathfinder"),
    (KEYCHRON, 0xd077, Geared, 30_000, "Keychron G3 Air"),
    (KEYCHRON, 0x2801, Geared, 30_000, "Keychron LM7 Air"),
    (KEYCHRON, 0xd040, FourK, 26_000, "Keychron M4 4K"),
    (KEYCHRON, 0xd046, FourK, 26_000, "Keychron M6 4K"),
    (KEYCHRON, 0xd03c, FourK, 26_000, "Keychron M3 4K"),
    (KEYCHRON, 0xd037, FourK, 26_000, "Keychron M3 Mini 4K"),
    (KEYCHRON, 0xd041, FourK, 26_000, "Keychron M3 Mini 4K"),
    (KEYCHRON, 0xd045, FourK, 26_000, "Keychron M2 4K"),
];
const CALLED: [(u16, u16); 6] = [(0x0621, 0xd040), (0x0624, 0xd046), (0x07a0, 0xd03c), (0x0620, 0xd037), (0x0622, 0xd041), (0x0623, 0xd045)];
/// Those of Keychron that are always spoken to in this way: two mice and two receivers.
pub(super) const NEWEST: [u16; 4] = [0xd077, 0x2801, 0xd05b, 0xd078];
const RECEIVERS: [(u16, Kind); 7] =
    [(0x0801, Darmoshark), (0x0805, Darmoshark), (0x080b, Orbital), (0x0746, Pathfinder), (0x0723, Level), (0x0725, Level), (0x0734, Level)];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    kind: Kind,
    air: bool,
    dpi: u32,
    /// How many of the rates it has.
    rates: usize,
    name: &'static str,
}
fn mouse(vendor: u16, id: u16) -> Option<Known> {
    let &(_, _, kind, dpi, name) = MICE.iter().find(|m| (m.0, m.1) == (vendor, id))?;
    let rates = match kind {
        Pathfinder => 3,
        FourK => 5,
        _ => RATES.len(),
    };
    Some(Known { kind, air: false, dpi, rates, name })
}
/// What is known of it before it is asked. Keychron does not say which numbers its receivers have,
/// so any other one of it with the same way in is asked whether it is one.
fn library(vendor: u16, id: u16) -> Option<Known> {
    let other = |kind, air, name| Some(Known { kind, air, dpi: 30_000, rates: RATES.len(), name });
    if let Some(k) = mouse(vendor, id) {
        return Some(k);
    }
    match (vendor, id) {
        (NORDIC, 0x072d) => other(Level, false, "Darmoshark M3 Pro"),
        (NORDIC, 0x073c) => other(Level, false, "Darmoshark N5"),
        (NORDIC, 0x0725 | 0x0734) => other(Level, true, "Darmoshark M3 Pro"),
        (NORDIC, 0x0746) => Some(Known { air: true, ..mouse(NORDIC, 0x0747)? }),
        (NORDIC, _) => RECEIVERS.iter().find(|r| r.0 == id).and_then(|r| other(r.1, true, "Darmoshark mouse")),
        (KEYCHRON, _) => other(FourK, true, "Keychron mouse"),
        _ => None,
    }
}

const RATES: [u16; 6] = [125, 500, 1000, 2000, 4000, 8000];
fn rate(code: u8) -> Option<u16> {
    RATES.get(usize::from(code).saturating_sub(1)).copied()
}
fn code(rate: u16) -> Option<u8> {
    RATES.iter().position(|r| *r == rate).map(|i| if i == 0 { 0 } else { i as u8 + 1 })
}

const HEIGHTS: Names = &[(0, "0.7 mm"), (1, "1 mm"), (2, "2 mm")];
const LEVELS: Names = &[(0, "Low"), (1, "Medium"), (2, "High")];
const SPEEDS: Names = &[(0, "Off"), (1, "High"), (2, "Highest")];
/// In minutes.
const NAPS: Names =
    &[(1, "1 min"), (3, "3 min"), (5, "5 min"), (10, "10 min"), (15, "15 min"), (30, "30 min"), (60, "1 hour"), (120, "2 hours"), (240, "4 hours")];

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Pick(Names),
    Bit(u8),
    /// One place for each but the first.
    Speed,
    /// Seconds, here and in the place that is given too.
    Nap(usize),
    Number([i32; 3], &'static str),
}
use How::*;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extra {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    /// Which block, and where in it.
    block: usize,
    at: usize,
    how: How,
}
fn extras(kind: Kind) -> Vec<Extra> {
    let extra = |id, name, note, block, at, how| Extra { id, name, note, block, at, how };
    let two = kind.two();
    let switch = |at, bit| if two { (at, Pick(SWITCH)) } else { (4, Bit(bit)) };
    let mut all = vec![];
    for (id, name, note, (at, how)) in [
        ("motion", "Motion sync", "Measures in step with its reports.", switch(6, 0x20)),
        ("snap", "Angle snapping", "Straightens lines that are almost straight.", switch(4, 1)),
        ("ripple", "Ripple control", "Smooths small waves at a high DPI.", switch(5, 0x10)),
    ] {
        all.push(extra(id, name, note, 0, at, how));
    }
    let lift = match kind {
        FourK => LOW_HIGH,
        Geared => HEIGHTS,
        _ => LEVELS,
    };
    all.push(extra("lift", "Lift-off distance", "How high it can be lifted and still move the pointer.", 0, if two { 11 } else { 43 }, Pick(lift)));
    let faster = match kind {
        Darmoshark => Some((7, Speed)),
        FourK => None,
        _ => Some(switch(8, 2)),
    };
    if let Some((at, how)) = faster {
        all.push(extra("performance", "High speed mode", "Follows faster and needs more battery.", 0, at, how));
    }
    if kind != FourK {
        let most = if kind == Geared { 90 } else { 30 };
        all.push(extra("angle", "Sensor angle", "Turns the direction to how you hold it.", 0, if two { 12 } else { 44 }, Number([-most, most, 1], "°")));
    }
    let (block, nap, delay) = if two { (1, (4, 6), 9) } else { (0, (52, 50), 54) };
    all.push(extra("sleep", "Sleeps after", "", block, nap.0, Nap(nap.1)));
    all.push(extra("debounce", "Click delay", "", block, delay, Number([0, 20, 1], " ms")));
    all
}
impl Extra {
    /// Less than zero for something that has no name here.
    fn number(&self, s: &Sheet) -> i32 {
        let b = &s.blocks[self.block][self.at..];
        let pick = |names: Names, v: u8| names.iter().position(|n| n.0 == v).map_or(-1, |i| i as i32);
        match self.how {
            Pick(names) => pick(names, b[0]),
            Bit(bit) => (b[0] & bit > 0).into(),
            Speed => if b[1] > 0 { 2 } else { (b[0] > 0).into() },
            Nap(_) => {
                let s = u16::from_le_bytes([b[0], b[1]]);
                if s.is_multiple_of(60) { u8::try_from(s / 60).map_or(-1, |m| pick(NAPS, m)) } else { -1 }
            }
            Number([least, ..], _) if least < 0 => (b[0] as i8).into(),
            Number(..) => b[0].into(),
        }
    }
    fn fits(&self, s: &Sheet) -> bool {
        match self.how {
            Nap(_) => true,
            Number([least, most, _], _) => (least..=most).contains(&self.number(s)),
            _ => self.number(s) >= 0,
        }
    }
    fn write(&self, s: &mut Sheet, n: i32) -> Result<()> {
        let b = &mut s.blocks[self.block];
        let pick = |names: Names| usize::try_from(n).ok().and_then(|n| names.get(n)).map(|n| n.0).ok_or(INVALID);
        match self.how {
            Pick(names) => b[self.at] = pick(names)?,
            Bit(bit) => b[self.at] = b[self.at] & !bit | if pick(SWITCH)? > 0 { bit } else { 0 },
            Speed => {
                let v = pick(SPEEDS)?;
                b[self.at..][..2].copy_from_slice(&[u8::from(v == 1), u8::from(v == 2)]);
            }
            Nap(other) => {
                let s = (60 * u16::from(pick(NAPS)?)).to_le_bytes();
                b[self.at..][..2].copy_from_slice(&s);
                b[other..][..2].copy_from_slice(&s);
            }
            Number([least, most, _], _) if (least..=most).contains(&n) => b[self.at] = n as u8,
            _ => return Err(INVALID.into()),
        }
        Ok(())
    }
}

const BUTTONS: [(&str, u8); 5] = [("Left button", 0), ("Right button", 1), ("Middle button", 2), ("Back button", 4), ("Forward button", 3)];
const DOES: [([u8; 4], &str); 11] = [
    ([1, 0, 0xf0, 0], CLICKS[0]),
    ([1, 0, 0xf1, 0], CLICKS[1]),
    ([1, 0, 0xf2, 0], CLICKS[2]),
    ([1, 0, 0xf3, 0], CLICKS[3]),
    ([1, 0, 0xf4, 0], CLICKS[4]),
    ([1, 0, 0xf8, 1], "Scroll up"),
    ([1, 0, 0xf8, 0xff], "Scroll down"),
    ([7, 0, 3, 0], "DPI switch"),
    ([7, 0, 1, 0], "DPI up"),
    ([7, 0, 2, 0], "DPI down"),
    ([0; 4], "Nothing"),
];
fn does(b: [u8; 4]) -> String {
    DOES.iter().find(|d| d.0 == b).map_or_else(|| b.iter().fold("Other ".to_string(), |s, b| s + &format!("{b:02X}")), |d| d.1.into())
}

#[derive(Clone, Debug, PartialEq)]
struct Model {
    known: Known,
    /// Which mouse the receiver had.
    pair: Option<u16>,
    extras: Vec<Extra>,
    buttons: bool,
    settings: bool,
    /// Whether it has rates of its own for the receiver.
    split: bool,
}
/// What it holds: the blocks as they came, places counted from the start of the answer.
#[derive(Clone, Debug, PartialEq)]
struct Sheet {
    profile: u8,
    blocks: Vec<Vec<u8>>,
    buttons: Vec<[u8; 4]>,
}
impl Sheet {
    fn stage(&self, at: usize) -> [u16; 2] {
        let b = &self.blocks[0][at..];
        [u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]])]
    }
}
impl Model {
    /// Where the speeds are, which of them are on, and the one in use.
    fn speeds(&self) -> [usize; 3] {
        if self.known.kind.two() { [15, 14, 13] } else { [8, 6, 7] }
    }
    /// Which rate is in use, how many there are and where they start.
    fn gears(&self) -> [usize; 3] {
        if self.split { [28, 29, 30] } else { [8, 20, 21] }
    }
    fn dpi(&self) -> [u32; 3] {
        [if matches!(self.known.kind, Geared | FourK) { 100 } else { 50 }, self.known.dpi, 50]
    }
    fn polling(&self, s: &Sheet) -> Option<u16> {
        match self.known.kind {
            Geared => {
                let b = &s.blocks[1];
                let [level, _, table] = self.gears();
                rate(*b[table..table + 6].get(b[level] as usize)?)
            }
            Darmoshark | Orbital => rate(s.blocks[1][8]),
            _ => rate(s.blocks[0][5]),
        }
    }
    fn config(&self, s: &Sheet) -> Result<Config> {
        let [first, on, active] = self.speeds().map(|i| (i, s.blocks[0][i]));
        let count = on.1.count_ones() as usize;
        let dpi: Vec<u32> = (0..count.min(5)).map(|i| s.stage(first.0 + 4 * i)[0].into()).collect();
        let polling = self.polling(s).filter(|r| RATES[..self.known.rates].contains(r)).ok_or(STRANGE)?;
        if !(1..=5).contains(&count) || on.1 != (1 << count) - 1 || active.1 as usize >= count || s.profile > 4 || dpi.iter().any(|d| !(50..=self.known.dpi).contains(d)) {
            return Err(STRANGE.into());
        }
        Ok(Config {
            profile: s.profile,
            mouse: Some(Mouse { dpi, active: active.1 + 1, polling, lift: 0, snapping: false }),
            bindings: BUTTONS.iter().zip(&s.buttons).map(|(n, b)| (n.0.into(), does(*b))).collect(),
            more: self.extras.iter().map(|e| (e.id.into(), e.number(s))).collect(),
            ..Default::default()
        })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Sheet> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: new.mouse.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let mut ok = same == *new && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys());
        ok &= b.lift == 0 && !b.snapping && (1..=5).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&b.active.into());
        let [least, most, step] = self.dpi();
        ok &= b.dpi.iter().all(|d| a.dpi.contains(d) || (least..=most).contains(d) && d.is_multiple_of(step));
        ok &= RATES[..self.known.rates].contains(&b.polling);
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let mut out = s.clone();
        if a.polling != b.polling {
            let to = code(b.polling).ok_or(INVALID)?;
            match self.known.kind {
                Geared => {
                    let [level, on, table] = self.gears();
                    let all = &mut out.blocks[1];
                    // One of those it switches between, or else the one in use becomes it.
                    let count = (all[on].count_ones() as usize).min(6);
                    match all[table..table + count].iter().position(|c| rate(*c) == Some(b.polling)) {
                        Some(i) => all[level] = i as u8,
                        None => {
                            let at = table + all[level] as usize;
                            all[at] = to;
                        }
                    }
                }
                Darmoshark | Orbital => out.blocks[1][8] = to,
                _ => out.blocks[0][5] = to,
            }
        }
        let [first, on, active] = self.speeds();
        out.blocks[0][on] = (1 << b.dpi.len()) - 1;
        out.blocks[0][active] = b.active - 1;
        for (i, dpi) in b.dpi.iter().enumerate() {
            let at = first + 4 * i;
            let [x, y] = s.stage(at);
            let dpi = *dpi as u16;
            let new = i >= a.dpi.len();
            if new || x != dpi {
                // Down follows as long as it was the same as across.
                let down = if new || x == y { dpi } else { y };
                out.blocks[0][at..][..2].copy_from_slice(&dpi.to_le_bytes());
                out.blocks[0][at + 2..][..2].copy_from_slice(&down.to_le_bytes());
            }
        }
        for e in self.extras.iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            e.write(&mut out, *new.more.get(e.id).ok_or(INVALID)?)?;
        }
        for ((name, _), b) in BUTTONS.iter().zip(&mut out.buttons) {
            if let Some(to) = new.bindings.get(*name).filter(|v| old.bindings.get(*name) != Some(*v)) {
                *b = DOES.iter().find(|d| d.1 == to).ok_or(INVALID)?.0;
            }
        }
        Ok(out)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let choice = |e: &Extra| {
            let (names, range, unit) = match e.how {
                Pick(n) => (n, [0; 3], ""),
                Bit(_) => (SWITCH, [0; 3], ""),
                Speed => (SPEEDS, [0; 3], ""),
                Nap(_) => (NAPS, [0; 3], ""),
                Number(range, unit) => (&[] as Names, range, unit),
            };
            Choice { id: e.id, name: e.name, note: e.note, names: names.iter().map(|n| n.1).collect(), range, unit }
        };
        let own = DOES.iter().filter(|d| d.1 != "Nothing").map(|d| d.1.into()).collect();
        let limits = Limits {
            dpi: self.dpi(), stages: (1..=5).collect(), rates: RATES[..self.known.rates].to_vec(), more: self.extras.iter().map(choice).collect(),
            buttons: BUTTONS.iter().filter(|_| self.buttons).map(|b| b.0.into()).collect(), actions: if self.buttons { grouped(own, vec![], |_| false) } else { vec![] },
            ..Default::default()
        };
        let all = self.settings;
        Device {
            id, model: self.known.name.into(), kind: "mouse", connection: if self.known.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None,
            charging: false,
            capabilities: [("battery", true), ("dpi", all), ("polling", all), ("buttons", self.buttons), ("more", !self.extras.is_empty())]
                .into_iter().filter(|c| c.1).map(|c| c.0).collect(),
            limits: if all { limits } else { Limits::default() }, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

/// Reports of 64 bytes without a number, there and back.
trait Pipe {
    fn put(&self, b: &[u8; 64]) -> Result<()>;
    /// The next one that comes before the time is up.
    fn next(&self, until: Instant) -> Option<Vec<u8>>;
    fn pause(&self, ms: u64);
}
struct Link<P> {
    pipe: P,
    model: Model,
}
const VERSION: [u8; 3] = [0, 0x81, 0];
const STATUS: [u8; 3] = [1, 0x81, 1];
const SENSOR: [u8; 3] = [4, 0x81, 1];
const SYSTEM: [u8; 3] = [4, 0x83, 3];
const SAVE: [u8; 3] = [0x0a, 0x81, 1];
/// What the receiver has passed on, or should pass on.
const ON: u8 = 0x40;
impl<P: Pipe> Link<P> {
    fn send(&self, what: [u8; 3], data: &[u8], on: bool) -> Result<Vec<u8>> {
        let mut b = [0; 64];
        (b[0], b[2], b[3]) = (what[0] | if on { ON } else { 0 }, what[1], what[2]);
        b[4..4 + data.len()].copy_from_slice(data);
        b[63] = 0xa1u8.wrapping_sub(b[..63].iter().fold(0, |s, b| s.wrapping_add(*b)));
        for _ in 0..3 {
            self.pipe.put(&b)?;
            let until = Instant::now() + Duration::from_millis(400);
            while let Some(a) = self.pipe.next(until) {
                if a.len() < 64 {
                    continue;
                }
                let gone = a[0] == 1 && a[2..5] == [0x87, 3, 0];
                if on && gone {
                    return Err(ASLEEP.into());
                }
                // One button after the other: it repeats which.
                let which = what != [3, 0x82, 3] || a[4] == data[0];
                let mine = a[0] == what[0] || on && a[0] == what[0] | ON;
                if mine && a[3] == what[2] && which || !on && what == STATUS && gone {
                    return Ok(a);
                }
            }
        }
        Err(ASLEEP.into())
    }
    fn ask(&self, what: [u8; 3], data: &[u8]) -> Result<Vec<u8>> {
        self.send(what, data, self.model.known.air)
    }
    /// Told, and kept for the next time it is switched on.
    fn tell(&self, what: [u8; 3], data: &[u8]) -> Result<()> {
        self.ask(what, data)?;
        self.ask(SAVE, &[]).map(|_| ())
    }

    fn status(&self) -> Result<([u8; 3], Vec<u8>)> {
        let b = self.ask(STATUS, &[])?;
        // The older receivers of Darmoshark take newer mice too.
        let at = if self.model.known.kind.two() || self.model.known.kind == Level && word(&b, 6) == NORDIC { 10 } else { 5 };
        Ok(([b[at], b[at + 1], b[at + 2]], b))
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let ([charging, level, _], b) = self.status()?;
        if let Some(pair) = self.model.pair {
            let now = if self.model.known.kind.two() { word(&b, 8) } else { word(&self.ask(VERSION, &[])?, 4) };
            if now != pair {
                return Err(OFFLINE.into());
            }
        }
        let charging = match self.model.known.kind {
            k if k.two() => charging == 1,
            Level => charging != 0,
            _ => matches!(charging, 1 | 3),
        };
        Ok((Some(level).filter(|l| *l <= 100), charging))
    }
    fn buttons(&self) -> Result<Vec<[u8; 4]>> {
        let code = |b: &[u8], at: usize| [b[at], b[at + 1], b[at + 2], b[at + 3]];
        match self.model.known.kind {
            Geared => {
                let b = self.ask([3, 0x81, 1], &[])?;
                Ok(BUTTONS.iter().map(|(_, i)| code(&b, 4 + 4 * *i as usize)).collect())
            }
            Darmoshark => BUTTONS.iter().map(|(_, i)| Ok(code(&self.ask([3, 0x82, 3], &[*i])?, 5))).collect(),
            // How the others are asked is not known.
            _ => Err(INVALID.into()),
        }
    }
    fn sheet(&self) -> Result<Sheet> {
        let mut blocks = vec![self.ask(SENSOR, &[])?];
        if self.model.known.kind.two() {
            blocks.push(self.ask(SYSTEM, &[])?);
        }
        Ok(Sheet { profile: self.status()?.0[2], blocks, buttons: if self.model.buttons { self.buttons()? } else { vec![] } })
    }
    fn config(&self) -> Result<Config> {
        self.model.config(&self.sheet()?)
    }

    /// Finds out which one it is and what it can do.
    fn know(pipe: P, vendor: u16, id: u16) -> Result<Self> {
        let known = library(vendor, id).ok_or(INVALID)?;
        let mut link = Link { pipe, model: Model { known, pair: None, extras: vec![], buttons: false, settings: false, split: false } };
        if known.kind == Level {
            link.battery()?;
            return Ok(link);
        }
        // Meant for the receiver itself, which says who belongs to it.
        let own = link.send(STATUS, &[], false)?;
        let (maker, paired) = (word(&own, 6), word(&own, 8));
        let k = &mut link.model.known;
        if vendor == KEYCHRON {
            let newer = matches!(maker, KEYCHRON | LEMOKEY);
            if known.air && newer {
                *k = Known { air: true, ..mouse(maker, paired).filter(|m| m.kind == Geared).unwrap_or(Known { kind: Geared, ..known }) };
                link.model.pair = Some(paired);
            } else if newer != (known.kind == Geared) {
                return Err(INVALID.into());
            } else if known.air {
                let called = word(&link.ask(VERSION, &[])?, 4);
                let id = CALLED.iter().find(|c| c.0 == called).ok_or(INVALID)?.1;
                link.model.known = Known { air: true, ..mouse(vendor, id).ok_or(INVALID)? };
                link.model.pair = Some(called);
            }
        } else if known.air && known.kind.two() {
            let found = mouse(maker, paired);
            if maker != NORDIC || known.kind == Orbital && found.is_none() {
                return Err(INVALID.into());
            }
            *k = Known { air: true, ..found.filter(|m| m.kind.two()).unwrap_or(known) };
            link.model.pair = Some(paired);
        }
        if matches!(link.model.known.kind, Darmoshark | Orbital) && (1..=6).contains(&own[5]) {
            link.model.known.rates = own[5].into();
        }
        if link.model.known.kind == Geared {
            let v = link.ask(VERSION, &[])?;
            link.model.split = link.model.known.air && (v[9], v[8] >> 4) >= (1, 6);
        }
        let sheet = link.sheet()?;
        if link.model.config(&sheet).is_err() {
            return Ok(link);
        }
        link.model.settings = true;
        link.model.extras = extras(link.model.known.kind).into_iter().filter(|e| e.fits(&sheet)).collect();
        link.model.buttons = link.buttons().is_ok_and(|all| all.iter().any(|b| does(*b) == CLICKS[0]));
        Ok(link)
    }
    fn write(&self, old: &Sheet, new: &Sheet) -> Result<()> {
        let k = self.model.known.kind;
        if old.blocks[0] != new.blocks[0] {
            let (was, mut b) = (&old.blocks[0], new.blocks[0].clone());
            match k {
                _ if k.two() => self.tell([4, 0xbc, 2], &b[4..58])?,
                FourK => {
                    b.copy_within(52..54, 50);
                    self.tell([4, 0xb5, 2], &b[4..57])?;
                }
                _ => {
                    // Its sleep and click delay are told on their own, and so are some others once more.
                    let own = b[52..55].to_vec();
                    b[52..55].copy_from_slice(&was[52..55]);
                    b.copy_within(52..54, 50);
                    if b[4..50] != was[4..50] {
                        self.tell([4, 0xb5, 2], &b[4..57])?;
                    }
                    if b[5] != was[5] {
                        self.tell([4, 0x84, 4], &[b[5]])?;
                    }
                    if (b[4], &b[43..45]) != (was[4], &was[43..45]) {
                        self.tell([4, 0x84, 10], &[b[4], b[43], b[44]])?;
                    }
                    if own != was[52..55] {
                        self.tell([4, 0x86, 14], &[own[0], own[1], own[0], own[1], own[2]])?;
                    }
                }
            }
        }
        if k.two() && old.blocks[1] != new.blocks[1] {
            let size = match k {
                Geared if self.model.split => 32,
                Geared => 24,
                _ => 16,
            };
            self.tell([4, 0x80 | size, 4], &new.blocks[1][4..4 + size as usize])?;
        }
        for (i, b) in new.buttons.iter().enumerate().filter(|(i, b)| old.buttons[*i] != **b) {
            self.tell([3, 0x85, 4], &[&[BUTTONS[i].1], &b[..]].concat())?;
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
        for _ in 0..4 {
            self.pipe.pause(50);
            if self.config().is_ok_and(|c| c == *new) {
                return Ok(());
            }
        }
        Err("The mouse did not take it. Try again.".into())
    }
}
fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn put(&self, b: &[u8; 64]) -> Result<()> {
        self.0.write(&[&[0], &b[..]].concat()).map(|_| ()).map_err(|_| OFFLINE.into())
    }
    fn next(&self, until: Instant) -> Option<Vec<u8>> {
        let mut b = [0; 65];
        let left = until.saturating_duration_since(Instant::now()).as_millis() as i32;
        let n = self.0.read_timeout(&mut b, left).ok()?;
        (n > 0).then(|| b[..n].to_vec())
    }
    fn pause(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> Option<Known> {
    library(d.vendor_id(), d.product_id()).filter(|_| (d.usage_page(), d.usage()) == (0xff0a, 1))
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d).is_some_and(|k| k.air)
}
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    // Others of Keychron have this way in too, but are to be spoken to through another one.
    let other = |o: &DeviceInfo| !NEWEST.contains(&d.product_id()) && (o.vendor_id(), o.product_id(), o.usage_page()) == (d.vendor_id(), d.product_id(), 0xffc1);
    if outputs(d) != [0] || api.device_list().any(other) {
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
impl Provider for Dms {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d).is_some()) {
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let Ok(link) = wire(api, d).and_then(|w| Link::know(w, d.vendor_id(), d.product_id())) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            let id = named("dms", d);
            let receiver = model.known.air.then(|| d.path().into());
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
        if open(t)?.config()? != *new {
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
        air: bool,
        /// What the receiver says of itself.
        own: Vec<u8>,
        /// Whole answers, by the first and the last of what is asked.
        held: RefCell<HashMap<[u8; 2], Vec<u8>>>,
        buttons: RefCell<Vec<[u8; 4]>>,
        out: RefCell<VecDeque<Vec<u8>>>,
        awake: Cell<bool>,
        told: RefCell<Vec<Vec<u8>>>,
        saved: Cell<bool>,
    }
    fn hex(s: &str) -> Vec<u8> {
        let mut b: Vec<u8> = s.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect();
        b.resize(64, 0);
        b
    }
    fn at(mut b: Vec<u8>, parts: &[(usize, &[u8])]) -> Vec<u8> {
        parts.iter().for_each(|(i, p)| b[*i..i + p.len()].copy_from_slice(p));
        b
    }
    /// As a real M5 V2 and its receiver answered.
    const SAID: &str = "0100990101061519080800480001ee02ee0205000603ff020505020600";
    const LIFE: &str = "440099033c003c0006040101010100010000f00100";
    fn sensor() -> Vec<u8> {
        at(hex("4400b6010000010102010001000103100e100eee02ee02"), &[(43, &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0])])
    }
    fn fake(vendor: u16, id: u16) -> Link<Fake> {
        Link::know(pipe(vendor, id), vendor, id).unwrap()
    }
    fn pipe(vendor: u16, id: u16) -> Fake {
        let k = library(vendor, id).unwrap();
        let two = k.kind.two() || id == 0xd05b;
        let mut own = hex(SAID);
        match (vendor, id) {
            (_, 0xd05b) => own = at(own, &[(6, &[0x34, 0x34, 0x77, 0xd0])]),
            (KEYCHRON, _) if two => own[6..8].copy_from_slice(&[0x34, 0x34]),
            (_, 0x080b) => own[8] = 0x0c,
            _ if !two => own = hex("01008e0100005502"),
            _ => {}
        }
        let block = at(hex("0400b50131030300"), &[(8, &[0x20, 3, 0x20, 3, 0x40, 6, 0x40, 6, 0x80, 12]), (28, &[9, 8, 7]), (43, &[1, 0xfb]), (52, &[0x2c, 1, 6])]);
        let life = if two && vendor == KEYCHRON { at(hex(LIFE), &[(8, &[1]), (20, &[7, 0, 3, 6]), (28, &[2, 7, 0, 3, 4])]) } else { hex(LIFE) };
        // What the 2 of the real one means is known for its maker only.
        let sensor = match k.kind {
            Darmoshark => sensor(),
            _ if two => at(sensor(), &[(8, &[1])]),
            _ => block,
        };
        let version = if two { hex("0000a600f07d00006001") } else { hex("0000a60024060000") };
        Fake {
            air: k.air,
            held: HashMap::from([([0, 0], version), ([1, 1], own.clone()), ([4, 1], sensor), ([4, 3], life)]).into(),
            own,
            buttons: vec![[1, 0, 0xf0, 0], [1, 0, 0xf1, 0], [1, 0, 0xf2, 0], [1, 0, 0xf4, 0], [9, 1, 2, 3]].into(),
            out: VecDeque::new().into(),
            awake: true.into(),
            told: vec![].into(),
            saved: true.into(),
        }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8; 64]) -> Result<()> {
            assert_eq!(b.iter().fold(0u8, |s, b| s.wrapping_add(*b)), 0xa1);
            let mut out = self.out.borrow_mut();
            // It speaks up by itself at times.
            out.push_back(hex("1100000500"));
            if b[0] & ON == 0 && self.air {
                assert_eq!((b[0], b[2], b[3]), (1, 0x81, 1));
                out.push_back(if self.awake.get() { self.own.clone() } else { at(self.own.clone(), &[(2, &[0x87, 3, 0])]) });
                return Ok(());
            }
            assert_eq!(b[0] & ON > 0, self.air);
            if !self.awake.get() {
                if self.air {
                    out.push_back(at(self.own.clone(), &[(2, &[0x87, 3, 0])]));
                }
                return Ok(());
            }
            let what = [b[0] & !ON, b[3]];
            let mut held = self.held.borrow_mut();
            let mut buttons = self.buttons.borrow_mut();
            let mut a = b.to_vec();
            match (what, b[2]) {
                ([0, 0] | [1, 1] | [4, 1], 0x81) | ([4, 3], 0x83) => a = held[&what].clone(),
                ([3, 1], 0x81) => a[4..24].copy_from_slice(&buttons.concat()),
                ([3, 3], 0x82) => {
                    // One from before comes first.
                    out.push_back(at(b.to_vec(), &[(0, &[b[0] | ON]), (4, &[9, 1, 1, 1, 1])]));
                    a[5..9].copy_from_slice(&buttons[b[4] as usize]);
                }
                ([0x0a, 1], 0x81) => assert!(!self.saved.replace(true)),
                _ => {
                    assert!(self.saved.replace(false));
                    let size = (b[2] & 0x7f) as usize;
                    assert!(b[(4 + size).min(63)..63].iter().all(|b| *b == 0));
                    self.told.borrow_mut().push(vec![b[0] & !ON, b[2], b[3]]);
                    match (what, b[2]) {
                        ([3, 4], 0x85) => buttons[b[4] as usize].copy_from_slice(&b[5..9]),
                        ([4, 2], 0xbc | 0xb5) => held.get_mut(&[4, 1]).unwrap()[4..58].copy_from_slice(&b[4..58]),
                        ([4, 4], 0x84) => held.get_mut(&[4, 1]).unwrap()[5] = b[4],
                        ([4, 10], 0x84) => held.get_mut(&[4, 1]).unwrap()[43..45].copy_from_slice(&b[5..7]),
                        ([4, 14], 0x86) => held.get_mut(&[4, 1]).unwrap()[52..55].copy_from_slice(&b[6..9]),
                        ([4, 4], 0x90 | 0x98 | 0xa0) => held.get_mut(&[4, 3]).unwrap()[4..4 + size].copy_from_slice(&b[4..4 + size]),
                        _ => panic!("{b:02x?}"),
                    }
                }
            }
            a[0] = b[0];
            a[3] = b[3];
            out.push_back(a);
            Ok(())
        }
        fn next(&self, _: Instant) -> Option<Vec<u8>> {
            self.out.borrow_mut().pop_front()
        }
        fn pause(&self, _: u64) {}
    }
    const EACH: [(u16, u16); 9] = [
        (NORDIC, 0x0801), (NORDIC, 0x0808), (NORDIC, 0x080b), (NORDIC, 0x0746), (KEYCHRON, 0xd077), (KEYCHRON, 0xd05b), (KEYCHRON, 0xd040), (KEYCHRON, 0xd040 + 0xff), (NORDIC, 0x0747),
    ];

    #[test]
    fn it_reads_what_real_ones_say() {
        let link = fake(NORDIC, 0x0801);
        assert_eq!((link.model.known.name, link.battery().unwrap()), ("Darmoshark M5 V2", (Some(72), false)));
        let c = link.config().unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((c.profile, mouse.dpi, mouse.active, mouse.polling), (0, vec![3600, 750], 2, 8000));
        let more = [("angle", 0), ("debounce", 4), ("lift", 1), ("motion", 1), ("performance", 2), ("ripple", 0), ("sleep", 0), ("snap", 0)];
        assert_eq!(c.more, more.map(|(k, v)| (k.into(), v)).into());
        assert_eq!(BUTTONS.map(|b| c.bindings[b.0].clone()), ["Left click", "Right click", "Middle click", "Other 09010203", "Forward"]);

        let c = fake(NORDIC, 0x0746).config().unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((mouse.dpi, mouse.active, mouse.polling, c.bindings.len()), (vec![800, 1600], 1, 1000, 0));
        assert_eq!((c.more["angle"], c.more["sleep"], c.more["debounce"], c.more["snap"], c.more["ripple"], c.more["motion"]), (-5, 2, 6, 1, 1, 1));

        // By cable it uses the rates for the cable, over the air its others.
        assert_eq!([0xd077, 0xd05b].map(|id| fake(KEYCHRON, id).config().unwrap().mouse.unwrap().polling), [1000, 2000]);
        assert_eq!([0xd077, 0xd05b, 0xd13f].map(|id| fake(KEYCHRON, id).model.known.name), ["Keychron G3 Air", "Keychron G3 Air", "Keychron M6 4K"]);
        for (v, id) in EACH {
            let link = fake(v, id);
            let (device, c) = (link.model.device("x".into(), 1), link.config().unwrap());
            assert!(link.model.settings && link.pipe.told.borrow().is_empty());
            assert_eq!(device.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert_eq!((device.limits.buttons.len(), extras(link.model.known.kind).len()), (c.bindings.len(), c.more.len()));
            assert!(device.limits.rates.contains(&c.mouse.unwrap().polling));
        }
        let level = Link::know(Fake { air: true, ..pipe(NORDIC, 0x0747) }, NORDIC, 0x0725).unwrap();
        assert_eq!((level.battery().unwrap(), level.model.settings), ((Some(85), false), false));
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for (v, id) in EACH {
            let link = fake(v, id);
            let kind = link.model.known.kind;
            let split = link.model.split;
            let device = link.model.device("x".into(), 1);
            let step = |change: &dyn Fn(&mut Config), told: &[[u8; 3]]| {
                let old = link.config().unwrap();
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                assert_eq!(*link.pipe.told.borrow(), told, "{id:x} {new:?}");
                assert!(link.pipe.saved.get() && link.config().unwrap() == new);
            };
            let sensor: &[[u8; 3]] = if kind.two() { &[[4, 0xbc, 2]] } else { &[[4, 0xb5, 2]] };
            let system: &[[u8; 3]] = match kind {
                Geared if split => &[[4, 0xa0, 4]],
                Geared => &[[4, 0x98, 4]],
                FourK => sensor,
                Pathfinder => &[[4, 0x86, 14]],
                _ => &[[4, 0x90, 4]],
            };
            step(&|_| {}, &[]);
            let rate: &[[u8; 3]] = if kind == Pathfinder { &[[4, 0xb5, 2], [4, 0x84, 4]] } else { system };
            for to in [500, 125, 1000] {
                step(&|c| c.mouse.as_mut().unwrap().polling = to, rate);
            }
            step(&|c| c.mouse.as_mut().unwrap().dpi[1] = 950, sensor);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.push(26_000); m.active = 3; }, sensor);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.truncate(1); m.active = 1; }, sensor);
            let own: &[[u8; 3]] = if kind == Pathfinder { &[[4, 0xb5, 2], [4, 0x84, 10]] } else { sensor };
            for (m, e) in device.limits.more.iter().zip(&link.model.extras) {
                let rest = matches!(e.id, "sleep" | "debounce");
                for to in if m.names.is_empty() { vec![m.range[1], m.range[0]] } else { vec![0, m.names.len() as i32 - 1] } {
                    if link.config().unwrap().more[m.id] != to {
                        step(&|c| { c.more.insert(m.id.into(), to); }, if rest { system } else { own });
                    }
                }
            }
            if link.model.buttons {
                step(&|c| { c.bindings.insert("Back button".into(), "Nothing".into()); c.bindings.insert("Middle button".into(), "DPI up".into()); }, &[[3, 0x85, 4]; 2]);
                assert_eq!(link.pipe.buttons.borrow()[2..], [[7, 0, 1, 0], [1, 0, 0xf4, 0], [0; 4]]);
            }
            // What is not shown of it is still there.
            let held = link.pipe.held.borrow();
            if kind.two() {
                assert_eq!((&held[&[4, 1]][43..55], &held[&[4, 3]][10..20]), (&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0][..], &[1, 1, 1, 1, 0, 1, 0, 0, 0xf0, 1][..]));
            } else {
                assert_eq!(held[&[4, 1]][28..31], [9, 8, 7]);
            }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for (v, id) in EACH {
            let link = fake(v, id);
            let old = link.config().unwrap();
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
            let mut odd = old.clone();
            odd.bindings.insert("Left button".into(), "Nothing".into());
            for wrong in [
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 6]), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 50_050), mouse(&|m| m.dpi[0] = 410), mouse(&|m| m.active = 0),
                mouse(&|m| m.active = 3), mouse(&|m| m.polling = 250), mouse(&|m| m.lift = 1), more("sleep", 9), more("sleep", -1), more("snap", 2), more("party", 1), more("debounce", 21), odd,
                Config { profile: 3, ..old.clone() }, Config { mouse: None, ..old.clone() }, Config { low: Some(3), ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{id:x} {wrong:?}");
            }
            link.pipe.awake.set(false);
            assert_eq!((link.battery().unwrap_err(), link.config().unwrap_err()), (ASLEEP.to_string(), ASLEEP.to_string()));
            assert!(link.apply(&old, &mouse(&|m| m.active = 1)).is_err() && link.pipe.told.borrow().is_empty());
        }
        // Another mouse on the same receiver is not taken for the one before.
        let link = fake(NORDIC, 0x0801);
        link.pipe.held.borrow_mut().get_mut(&[1, 1]).unwrap()[8] = 0x12;
        assert_eq!(link.battery().unwrap_err(), OFFLINE);
        // A cable or receiver of Keychron that speaks otherwise is left alone, and so is one that is not known.
        let mut other = pipe(KEYCHRON, 0xd13f);
        other.held.get_mut().get_mut(&[0, 0]).unwrap()[4] = 0x55;
        assert!(Link::know(other, KEYCHRON, 0xd13f).is_err());
        assert!(Link::know(Fake { air: false, ..pipe(KEYCHRON, 0xd05b) }, KEYCHRON, 0xd040).is_err());
        // Speeds with a hole between them are not understood, so there is only its battery.
        let mut hole = pipe(NORDIC, 0x0808);
        hole.held.get_mut().get_mut(&[4, 1]).unwrap()[14] = 5;
        assert_eq!(Link::know(hole, NORDIC, 0x0808).unwrap().model.device("x".into(), 1).capabilities, ["battery"]);
    }

    #[test]
    fn every_line_of_the_list_is_good() {
        let ids: HashSet<_> = MICE.iter().map(|m| (m.0, m.1)).chain(RECEIVERS.iter().map(|r| (NORDIC, r.0))).collect();
        assert_eq!(ids.len(), MICE.len() + RECEIVERS.len());
        assert!(CALLED.iter().all(|c| mouse(KEYCHRON, c.1).is_some_and(|k| k.kind == FourK)));
        assert!(RECEIVERS.iter().all(|r| library(NORDIC, r.0).is_some_and(|k| k.air && k.kind == r.1)));
        assert!(library(NORDIC, 0xae1c).is_none() && RATES.iter().all(|r| rate(code(*r).unwrap()) == Some(*r)));
    }
}
