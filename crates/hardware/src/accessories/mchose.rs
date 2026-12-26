//! MCHOSE mice. There are three kinds, which keep much the same and are spoken to differently.
//!
//! The facts come from mchose-linux (MIT) and the notes of OpenMouse, both tried on real ones of the
//! first kind, the former also on one of the last. Those of the second kind were taken from the
//! program of their maker by both. A lift-off distance they do not agree about is not offered.
use super::*;
use compx::{LOW_HIGH, Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Mchose;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The mouse does not answer. Move it, then try again.";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Each byte turned around, in feature reports.
    Turned,
    /// Frames with a number and a check.
    Framed,
    /// Frames without either.
    Plain,
}
use Kind::*;
const VENDORS: [u16; 2] = [0x3837, 0x5253];
const RECEIVERS: [(u16, Kind); 6] = [(0x100b, Turned), (0x1020, Turned), (0x1014, Framed), (0x1016, Framed), (0x1018, Framed), (0x4245, Plain)];
const THREE: Names = &[(0, "0.7 mm"), (1, "1 mm"), (2, "2 mm")];
const FIVE: Names = &[(0, "0.7 mm"), (1, "0.9 mm"), (2, "1.2 mm"), (3, "1.4 mm"), (4, "1.7 mm")];
/// Its number, kind and name, the highest DPI and what is known of its lift-off distance.
type Known = (u16, Kind, &'static str, u32, Names);
const MODELS: [Known; 25] = [
    (0x4018, Turned, "A7 V2 Pro", 26_000, &[]), (0x4023, Turned, "A7 V2 Pro+", 26_000, &[]), (0x4019, Turned, "A7 V2 Ultra", 42_000, THREE),
    (0x4021, Turned, "A7 V2 Ultra+", 42_000, THREE), (0x0011, Turned, "A7 Ultra", 42_000, THREE), (0x1011, Turned, "A7 Ultra", 42_000, THREE),
    (0x00b0, Turned, "L7 Pro", 26_000, &[]), (0x4015, Turned, "L7 Pro+", 26_000, LOW_HIGH), (0x00b1, Turned, "L7 Ultra", 42_000, THREE),
    (0x4016, Turned, "L7 Ultra+", 42_000, THREE), (0x4035, Framed, "A5 V3 Pro", 26_000, &[]), (0x4026, Framed, "A5 V3 Ultra+", 42_000, THREE),
    (0x4034, Framed, "A5 V3 Ultra+ (3955)", 50_000, FIVE), (0x4027, Framed, "K7 V2 Pro+", 42_000, THREE), (0x4028, Framed, "K7 V2 Ultra+", 50_000, FIVE),
    (0x4030, Framed, "A7 V3", 26_000, &[]), (0x4031, Framed, "A7 V3 Pro", 42_000, THREE), (0x4032, Framed, "A7 V3 Pro+", 42_000, THREE),
    (0x4033, Framed, "A7 V3 Ultra+", 50_000, FIVE), (0x4037, Framed, "K5 Pro", 26_000, &[]), (0x4038, Framed, "K5 Ultra", 50_000, FIVE),
    (0x4036, Framed, "R7 Ultra", 50_000, FIVE), (0x402a, Framed, "V7", 26_000, &[]), (0x4029, Framed, "G3 V3", 12_000, &[]), (0x418c, Plain, "G3 V2", 12_000, LOW_HIGH),
];
const SPEEDS: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
const STAGES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Model {
    kind: Kind,
    air: bool,
    /// Not there if nothing is known about it but that it is one of theirs.
    known: Option<Known>,
}
/// Parts of its memory as they were read, and a byte in one of them.
type Raw = Vec<Vec<u8>>;
type At = (usize, usize);
#[derive(Clone, Copy)]
enum How {
    /// Which bits, from where on, and what they mean.
    Bits(u8, u8, Names),
    Number([i32; 3], &'static str),
}
struct Extra { at: At, id: &'static str, name: &'static str, note: &'static str, how: How }
const NAPS: Names = &[(1, "1 min"), (2, "2 min"), (3, "3 min"), (5, "5 min"), (10, "10 min"), (30, "30 min")];
impl Extra {
    fn number(&self, raw: &Raw) -> Option<i32> {
        let b = *raw.get(self.at.0)?.get(self.at.1)?;
        Some(match self.how {
            How::Bits(mask, from, names) => names.iter().position(|n| n.0 == (b & mask) >> from).map_or(-1, |i| i as i32),
            How::Number([least, ..], _) if least < 0 => (b as i8).into(),
            How::Number(..) => b.into(),
        })
    }
    fn write(&self, raw: &mut Raw, n: i32) -> Result<()> {
        let b = raw.get_mut(self.at.0).and_then(|p| p.get_mut(self.at.1)).ok_or(INVALID)?;
        *b = match self.how {
            How::Bits(mask, from, names) => *b & !mask | usize::try_from(n).ok().and_then(|n| names.get(n)).ok_or(INVALID)?.0 << from,
            How::Number([least, most, _], _) if (least..=most).contains(&n) => n as u8,
            _ => return Err(INVALID.into()),
        };
        Ok(())
    }
}

/// In the order they are kept.
const BUTTONS: [(&str, &str); 6] = [
    ("Left button", CLICKS[0]), ("Middle button", CLICKS[2]), ("Right button", CLICKS[1]), ("Forward button", CLICKS[4]), ("Back button", CLICKS[3]), ("DPI button", "DPI switch"),
];
const OWN: [([u8; 4], &str); 11] = [
    ([1, 1, 0, 0], CLICKS[0]), ([1, 2, 0, 0], CLICKS[1]), ([1, 4, 0, 0], CLICKS[2]), ([1, 8, 0, 0], CLICKS[3]), ([1, 16, 0, 0], CLICKS[4]), ([1, 0, 2, 0], "Scroll up"),
    ([1, 0, 0xfe, 0], "Scroll down"), ([5, 1, 0, 0], "DPI switch"), ([5, 2, 0, 0], "DPI up"), ([5, 3, 0, 0], "DPI down"), ([9, 255, 255, 255], "Nothing"),
];
const MEDIA: [([u8; 4], &str); 7] = [
    ([3, 0xcd, 0, 0], "Play / pause"), ([3, 0xe2, 0, 0], "Mute"), ([3, 0xe9, 0, 0], "Volume up"), ([3, 0xea, 0, 0], "Volume down"), ([3, 0xb5, 0, 0], "Next track"),
    ([3, 0xb6, 0, 0], "Previous track"), ([3, 0xb7, 0, 0], "Stop"),
];
fn does(button: usize, b: [u8; 4]) -> String {
    let known = match b {
        [0, 0, 0, 0] => return BUTTONS[button].1.into(),
        [2, held, key, 0] => Some(via::name(u16::from_be_bytes([held, key]), 0)),
        _ => OWN.iter().chain(&MEDIA).find(|o| o.0 == b).map(|o| o.1.into()),
    };
    known.filter(|n| code(n) == Some(b)).unwrap_or_else(|| format!("Other {:08X}", u32::from_be_bytes(b)))
}
fn code(name: &str) -> Option<[u8; 4]> {
    let own = OWN.iter().chain(&MEDIA).find(|o| o.1 == name).map(|o| o.0);
    own.or_else(|| match via::code(name, 0)?.to_be_bytes() {
        [held @ 0..=15, key @ 4..=255] => Some([2, held, key, 0]),
        _ => None,
    })
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    grouped(OWN.iter().map(|o| o.1.into()).collect(), MEDIA.iter().map(|o| o.1.into()).collect(), |n| code(n).is_some())
}
const KEPT: usize = 20;

impl Model {
    fn name(&self) -> String {
        format!("MCHOSE {}", self.known.map_or("mouse", |k| k.2))
    }
    fn lift(&self) -> Names {
        self.known.map_or(&[], |k| k.4)
    }
    fn dpi(&self) -> [u32; 3] {
        [200, self.known.map_or(0, |k| k.3), 50]
    }
    /// How often it can report, each at its number.
    fn rates(&self) -> Vec<(u8, u16)> {
        let slow = self.known.is_some_and(|k| matches!(k.0, 0x402a | 0x4029));
        let all = SPEEDS.into_iter().filter(|r| *r <= if slow || self.kind == Plain { 1000 } else { 8000 });
        match self.kind {
            Turned => (0..).zip(all.filter(|r| *r != 250)).collect(),
            // It keeps a place for 250, which its own program does not use.
            Framed => (0..).zip(all).filter(|r| r.1 != 250).collect(),
            Plain => (1..).zip(all).collect(),
        }
    }
    fn extras(&self) -> Vec<Extra> {
        let extra = |at, id, name, note, how| Extra { at, id, name, note, how };
        let switch = |byte, bit: u8, id, name, note| extra((0, byte), id, name, note, How::Bits(1 << bit, bit, SWITCH));
        const LIFT: (&str, &str) = ("Lift-off distance", "How high it can be lifted and still move the pointer.");
        const RIPPLE: (&str, &str) = ("Ripple control", "Smooths small waves at a high DPI.");
        const SNAP: (&str, &str) = ("Angle snapping", "Straightens lines that are almost straight.");
        const SYNC: (&str, &str) = ("Motion sync", "Measures in step with its reports.");
        const ANGLE: (&str, &str) = ("Sensor angle", "Turns the direction to how you hold it.");
        let (nap, turn, delay) = (How::Bits(255, 0, NAPS), How::Number([-30, 30, 1], "°"), How::Number([0, 20, 1], " ms"));
        let mut all = vec![];
        if !self.lift().is_empty() {
            let (at, how) = match self.kind {
                Turned => ((0, 17), How::Bits(3, 0, self.lift())),
                Framed if self.lift().len() == 5 => ((3, 0), How::Bits(255, 0, self.lift())),
                Framed => ((0, 5), How::Bits(0x60, 5, self.lift())),
                Plain => ((0, 49), How::Bits(255, 0, self.lift())),
            };
            all.push(extra(at, "lift", LIFT.0, LIFT.1, how));
        }
        match self.kind {
            Turned | Framed => {
                let at = if self.kind == Turned { 17 } else { 5 };
                all.extend([switch(at, 4, "motion", SYNC.0, SYNC.1), switch(at, 3, "snap", SNAP.0, SNAP.1), switch(at, 2, "ripple", RIPPLE.0, RIPPLE.1)]);
            }
            Plain => all.push(switch(50, 0, "snap", SNAP.0, SNAP.1)),
        }
        match self.kind {
            Turned => all.extend([extra((0, 49), "angle", ANGLE.0, ANGLE.1, turn), extra((0, 19), "sleep", "Sleeps after", "", nap), extra((0, 18), "debounce", "Click delay", "", delay)]),
            Framed => {
                if !self.lift().is_empty() {
                    all.push(switch(5, 7, "glass", "Glass mode", "For a pad or table made of glass."));
                }
                all.extend([
                    extra((0, 3), "sleep", "Sleeps after", "", nap), extra((0, 7), "debounce", "Delay of the left button", "", delay),
                    extra((0, 8), "debounce right", "Delay of the right button", "", delay),
                ]);
            }
            Plain => all.extend([extra((0, 55), "angle", ANGLE.0, ANGLE.1, turn), extra((0, 52), "sleep", "Sleeps after", "", nap), extra((0, 51), "debounce", "Click delay", "", delay)]),
        }
        all
    }
    /// Where the stages are, how many there are and which one is used, and what that counts from.
    fn table(&self) -> (At, At, At, u8) {
        match self.kind {
            Turned => ((0, 4), (0, 16), (0, if self.air { 2 } else { 1 }), 0),
            Framed => ((1, 5), (1, 2), (1, 3), 0),
            Plain => ((0, 13), (0, 11), (0, 12), 1),
        }
    }
    fn active(&self, raw: &Raw) -> u8 {
        let (_, _, at, first) = self.table();
        let b = raw[at.0][at.1];
        (if self.kind == Turned { b & 15 } else { b }).wrapping_sub(first)
    }
    /// Which byte says how often it reports, and whether only its upper half does.
    fn rate(&self) -> usize {
        match self.kind {
            Plain => 10,
            _ if self.air => 2,
            _ => 1,
        }
    }
    fn stages(&self, raw: &Raw) -> Result<Vec<u32>> {
        let ((part, from), count, ..) = self.table();
        let count = raw[count.0][count.1] as usize;
        let all: Vec<u32> = raw[part][from..from + 2 * STAGES].chunks(2).take(count).map(|b| u16::from_le_bytes([b[0], b[1]]).into()).collect();
        if !(1..=STAGES).contains(&count) || self.active(raw) as usize >= count || all.iter().any(|d| !(50..=60_000).contains(d)) {
            return Err(STRANGE.into());
        }
        Ok(all)
    }
    fn config(&self, raw: &Raw) -> Result<Config> {
        let b = raw[0][self.rate()];
        let number = if self.kind == Plain { b } else { b >> 4 };
        let polling = match self.rates().iter().find(|r| r.0 == number) {
            Some(r) => r.1,
            None if (self.kind, number) == (Framed, 1) => 250,
            None => return Err(STRANGE.into()),
        };
        let mouse = Mouse { dpi: self.stages(raw)?, active: self.active(raw) + 1, polling, lift: 0, snapping: false };
        let mut more: BTreeMap<String, i32> = self.extras().iter().filter_map(|e| Some((e.id.into(), e.number(raw)?))).collect();
        if self.kind == Framed && raw[0][4] & 1 > 0 {
            // It never sleeps, whatever is written there.
            more.insert("sleep".into(), -1);
        }
        let mut bindings = BTreeMap::new();
        if self.kind == Turned {
            for (i, (b, (name, _))) in raw[0][KEPT..].chunks(4).zip(BUTTONS).enumerate() {
                if b[0] >> 4 != i as u8 {
                    return Err(STRANGE.into());
                }
                bindings.insert(name.into(), does(i, [b[0] & 15, b[1], b[2], b[3]]));
            }
        }
        let profile = if self.kind == Plain { 0 } else { raw[0][0] };
        Ok(Config { profile, mouse: Some(mouse), bindings, more, ..Default::default() })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, raw: &Raw, old: &Config, new: &Config) -> Result<Raw> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: new.mouse.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let mut ok = same == *new && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys());
        ok &= b.lift == 0 && !b.snapping && (1..=STAGES).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&(b.active as usize));
        let [least, most, step] = self.dpi();
        ok &= b.dpi.iter().all(|d| a.dpi.contains(d) || (least..=most).contains(d) && d.is_multiple_of(step));
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let mut out = raw.clone();
        if a.polling != b.polling {
            let number = self.rates().iter().find(|r| r.1 == b.polling).ok_or(INVALID)?.0;
            let byte = &mut out[0][self.rate()];
            *byte = if self.kind == Plain { number } else { *byte & 15 | number << 4 };
        }
        let ((part, from), count, active, first) = self.table();
        for (i, dpi) in b.dpi.iter().enumerate().filter(|(i, d)| a.dpi.get(*i) != Some(*d)) {
            let bytes = (*dpi as u16).to_le_bytes();
            let was = out[part][from + 2 * i..][..2].to_vec();
            out[part][from + 2 * i..][..2].copy_from_slice(&bytes);
            // Down, which follows as long as it was the same as across.
            let down = match self.kind {
                Turned => Some((0, 51)),
                Framed if out[1][4] == 1 => Some((2, 5)),
                _ => None,
            };
            if let Some((part, from)) = down.filter(|(part, from)| i >= a.dpi.len() || out[*part][from + 2 * i..][..2] == was) {
                out[part][from + 2 * i..][..2].copy_from_slice(&bytes);
            }
        }
        out[count.0][count.1] = b.dpi.len() as u8;
        if self.active(raw) + 1 != b.active || a.dpi.len() != b.dpi.len() {
            let at = b.active - 1;
            match self.kind {
                // For the cable and the receiver, as there may be none of the other's any more.
                Turned => [1, 2].into_iter().for_each(|i| out[0][i] = out[0][i] & 0xf0 | at),
                Framed => {
                    [1, 2].into_iter().for_each(|i| out[0][i] = out[0][i] & 0xf0 | at);
                    out[1][active.1] = at;
                    if let Some(down) = out.get_mut(2).filter(|d| !d.is_empty()) {
                        (down[2], down[3]) = (b.dpi.len() as u8, at);
                    }
                }
                Plain => out[0][active.1] = at + first,
            }
        }
        for e in self.extras().iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            e.write(&mut out, *new.more.get(e.id).ok_or(INVALID)?)?;
            if self.kind == Framed && e.id == "sleep" {
                out[0][4] &= !1;
            }
        }
        for (i, (name, _)) in BUTTONS.iter().enumerate() {
            if let Some(to) = new.bindings.get(*name).filter(|v| old.bindings.get(*name) != Some(*v)) {
                let [kind, value @ ..] = code(to).ok_or(INVALID)?;
                out[0][KEPT + 4 * i..][..4].copy_from_slice(&[(i as u8) << 4 | kind, value[0], value[1], value[2]]);
            }
        }
        Ok(out)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let (all, buttons) = (self.known.is_some(), self.known.is_some() && self.kind == Turned);
        let choice = |e: &Extra| {
            let (names, range, unit) = match e.how {
                How::Bits(_, _, n) => (n.iter().map(|n| n.1).collect(), [0; 3], ""),
                How::Number(range, unit) => (vec![], range, unit),
            };
            Choice { id: e.id, name: e.name, note: e.note, names, range, unit }
        };
        let limits = Limits {
            dpi: self.dpi(), stages: (1..=STAGES as u8).collect(), rates: self.rates().iter().map(|r| r.1).collect(), more: self.extras().iter().map(choice).collect(),
            buttons: BUTTONS.iter().filter(|_| buttons).map(|b| b.0.into()).collect(), actions: if buttons { choices() } else { vec![] }, ..Default::default()
        };
        Device {
            id, model: self.name(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: [("battery", true), ("dpi", all), ("polling", all), ("buttons", buttons), ("more", all)].into_iter().filter(|c| c.1).map(|c| c.0).collect(),
            limits: if all { limits } else { Limits::default() }, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

trait Pipe {
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, report: u8) -> Result<Vec<u8>>;
    fn write(&self, b: &[u8]) -> Result<()>;
    /// The next one that comes in within this many milliseconds.
    fn next(&self, ms: u64) -> Option<Vec<u8>>;
    fn pause(&self, ms: u64);
}
struct Link<P> {
    pipe: P,
    model: Model,
}
/// Its two sizes of report.
const SHORT: (u8, usize) = (0x11, 20);
const LONG: (u8, usize) = (0x12, 64);
const CONFIG: [u8; 8] = [0xa5, 0x0b, 0x30, 1, 1, 1, 0, 0];
const LEVEL: [u8; 8] = [0xa5, 0x0b, 0x2e, 1, 1, 1, 0, 0];
fn framed(what: u16, data: &[u8]) -> [u8; 64] {
    let mut b = [0; 64];
    let [low, high] = what.to_le_bytes();
    b[..6].copy_from_slice(&[0x4d, 1, 1, data.len() as u8, low, high]);
    b[8..8 + data.len()].copy_from_slice(data);
    b[8 + data.len()] = b[2..8 + data.len()].iter().fold(0, |x, b| x ^ b);
    b
}
impl<P: Pipe> Link<P> {
    /// It chokes on more than 40 a second.
    fn put(&self, (report, size): (u8, usize), data: &[u8]) -> Result<()> {
        let mut b = vec![255; size + 1];
        b[0] = report;
        b[1..].iter_mut().zip(data).for_each(|(b, d)| *b = !d);
        self.pipe.pause(25);
        self.pipe.put(&b)
    }
    /// All answers share one place, so one counts when it says what it is about, twice the same.
    fn turned(&self, size: (u8, usize), what: u8, want: usize) -> Result<Vec<u8>> {
        let mut last = None;
        for n in 0..30 {
            if n % 5 == 0 {
                self.put(size, &[what])?;
            }
            self.pipe.pause(25);
            let b: Vec<u8> = self.pipe.get(size.0)?.iter().map(|b| !b).collect();
            let now = b.get(2..2 + want).filter(|d| b[1] == what && !d.iter().all(|b| *b == d[0])).map(<[u8]>::to_vec);
            if now.is_some() && now == last {
                return Ok(now.unwrap_or_default());
            }
            last = now.or(last);
        }
        Err(ASLEEP.into())
    }
    /// Its answers and what it tells on its own come the same way.
    fn wait(&self, b: &[u8], mine: impl Fn(&[u8]) -> Option<Vec<u8>>) -> Result<Vec<u8>> {
        for _ in 0..3 {
            self.pipe.pause(25);
            self.pipe.write(b)?;
            for _ in 0..20 {
                match self.pipe.next(400) {
                    Some(b) => {
                        if let Some(b) = mine(&b) {
                            return Ok(b);
                        }
                    }
                    None => break,
                }
            }
        }
        Err(ASLEEP.into())
    }
    fn framed(&self, what: u16, data: &[u8]) -> Result<Vec<u8>> {
        self.wait(&framed(what, data), |b| {
            let size = *b.get(3)? as usize;
            let sum = b.get(2..9 + size)?.iter().fold(0, |x, b| x ^ b);
            // Not there yet if it begins like this.
            let data = &b[8..8 + size];
            (b[0] == 0x4d && b[4..6] == what.to_le_bytes() && (b[2] != 1 || sum == 0) && data.first() != Some(&255)).then(|| data.to_vec())
        })
    }
    fn plain(&self, what: u8, data: &[u8]) -> Result<Vec<u8>> {
        // One more in front, for a report without a number.
        let mut b = vec![0, 0x55, what];
        b.extend(data);
        b.resize(65, 0);
        self.wait(&b, |b| (b.len() >= 64 && b[..2] == [0xaa, what]).then(|| b.to_vec()))
    }

    /// Its own number, how full it is and whether it charges.
    fn state(&self) -> Result<(u16, Option<u8>, bool)> {
        let (id, level, charging) = match self.model.kind {
            Turned => {
                let b = self.turned(SHORT, 6, 11)?;
                // One of these two bits says that it is there, depending on the model. The other is not used.
                if self.model.air && b[8] & 0x18 == 0 {
                    return Err(ASLEEP.into());
                }
                (u16::from_le_bytes([b[2], b[3]]), b[9], b[10] > 0)
            }
            Framed => {
                let b = self.framed(0x0900, &[])?;
                if b.len() < 14 {
                    return Err(STRANGE.into());
                }
                if self.model.air && b[10] == 0 {
                    return Err(ASLEEP.into());
                }
                (u16::from_le_bytes([b[2], b[3]]), b[12], b[11] > 0)
            }
            Plain => {
                if self.model.air && self.plain(0xed, &[])?[8] != 1 {
                    return Err(ASLEEP.into());
                }
                let b = self.plain(0x30, &LEVEL)?;
                (0x418c, b[8], b[9] > 0)
            }
        };
        Ok((id, Some(level).filter(|l| *l <= 100), charging))
    }
    fn raw(&self) -> Result<Raw> {
        let raw = match self.model.kind {
            Turned => vec![self.turned(LONG, 0x67, 63)?],
            Framed => {
                let common = self.framed(2, &[])?;
                let profile = *common.first().filter(|_| common.len() >= 9).ok_or(STRANGE)?;
                let across = self.framed(3, &[profile, 0])?;
                if across.len() < 17 || across[1] != 0 {
                    return Err(STRANGE.into());
                }
                let down = if across[4] == 1 { self.framed(3, &[profile, 1])? } else { vec![] };
                if across[4] == 1 && (down.len() < 17 || down[1] != 1) {
                    return Err(STRANGE.into());
                }
                let lift = if self.model.lift().len() == 5 { self.framed(9, &[profile])? } else { vec![] };
                vec![common, across, down, lift]
            }
            Plain => {
                let b = self.plain(0x0e, &CONFIG)?;
                // A receiver that cannot reach it makes something up.
                if matches!(b[13..15], [0, 0] | [255, 255]) {
                    return Err(ASLEEP.into());
                }
                vec![b]
            }
        };
        Ok(raw)
    }
    fn config(&self) -> Result<Config> {
        self.model.config(&self.raw()?)
    }
    fn tell(&self, old: &Raw, new: &Raw) -> Result<()> {
        let changed = |part: usize, bytes: std::ops::Range<usize>| old[part].get(bytes.clone()) != new[part].get(bytes);
        match self.model.kind {
            Turned => {
                let (was, b) = (&old[0], &new[0]);
                // These two are told all stages in a message of their own.
                let own = self.model.known.is_some_and(|k| matches!(k.0, 0x00b1 | 0x4016));
                if own && (b[1] & 15 != was[1] & 15 || b[2] & 15 != was[2] & 15 || changed(0, 4..17) || changed(0, 51..63)) {
                    self.put(LONG, &[&[0x40, b[1] & 15, b[2] & 15, b[3]], &b[4..17], &[255], &b[51..63]].concat())?;
                    self.pipe.pause(120);
                }
                let mut whole = b.clone();
                // The rest has messages of its own.
                whole[17] = was[17];
                whole[19..50].copy_from_slice(&was[19..50]);
                let again = if own { b[1] >> 4 != was[1] >> 4 || b[2] >> 4 != was[2] >> 4 || b[18] != was[18] } else { whole != *was };
                if again {
                    self.put(LONG, &[&[0x57], &whole[..]].concat())?;
                    self.pipe.pause(120);
                }
                if b[17] != was[17] || b[49] != was[49] {
                    // On, off, or as it is.
                    let flag = |bit: u8| if (b[17] ^ was[17]) & bit == 0 { 0 } else if b[17] & bit > 0 { 1 } else { 2 };
                    let turn = b[49] != was[49];
                    self.put(SHORT, &[0x42, b[17] & 3, flag(4), flag(8), flag(16), 0, 0, 0, turn.into(), if turn { b[49] } else { 0 }])?;
                    self.pipe.pause(120);
                }
                if b[19] != was[19] {
                    self.put(SHORT, &[0x0a, (b[19] > 0).into(), b[19]])?;
                    self.pipe.pause(120);
                }
                for i in (0..BUTTONS.len()).filter(|i| changed(0, KEPT + 4 * i..KEPT + 4 * i + 4)) {
                    let b = &b[KEPT + 4 * i..][..4];
                    self.put(LONG, &[0x52, i as u8, 0, b[0] & 15, b[1], b[2], b[3]])?;
                    self.pipe.pause(120);
                }
            }
            Framed => {
                for (part, b) in new.iter().enumerate().filter(|(i, b)| matches!(i, 1 | 2) && old[*i] != **b) {
                    // Told in another order than it answers.
                    self.framed(0x0103, &[&[b[0], part as u8 - 1, b[4], b[2], b[3]], &b[5..17]].concat())?;
                }
                if old[0] != new[0] {
                    let mut b = new[0].clone();
                    b.resize(19, 0);
                    self.framed(0x0102, &b)?;
                }
                if old[3] != new[3] {
                    self.framed(0x0109, &[new[0][0], new[3][0]])?;
                }
            }
            Plain => {
                let b = &new[0];
                let mut out = [0; 62];
                out[..8].copy_from_slice(&[0xae, 0x0a, 0x30, 1, 1, 1, 0, 0]);
                out[8..23].copy_from_slice(&b[10..25]);
                // Something it does not know is said as this.
                let known = |b: u8, or: u8| if b == 255 { or } else { b };
                out[46..52].copy_from_slice(&[known(b[48], 0), known(b[49], 1), b[50], b[51], b[52], known(b[53], 0)]);
                out[53] = b[55];
                self.plain(0x0f, &out)?;
            }
        }
        Ok(())
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let raw = self.raw()?;
        if self.model.config(&raw)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let edited = self.model.edit(&raw, old, new)?;
        if edited == raw {
            return Ok(());
        }
        self.tell(&raw, &edited)?;
        // It shows what was there before for a moment.
        for _ in 0..8 {
            self.pipe.pause(100);
            if self.config().is_ok_and(|c| self.kept(&c, new)) {
                return Ok(());
            }
        }
        Err("The mouse did not take it. Try again.".into())
    }
    /// The last kind says a distance once anything is saved, even if it did not know it before.
    fn kept(&self, now: &Config, new: &Config) -> bool {
        let mut new = new.clone();
        if self.model.kind == Plain && new.more.get("lift") == Some(&-1) {
            new.more.insert("lift".into(), now.more["lift"]);
        }
        *now == new
    }
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn put(&self, b: &[u8]) -> Result<()> {
        Features::put(&self.0, b)
    }
    fn get(&self, report: u8) -> Result<Vec<u8>> {
        Features::get(&self.0, report)
    }
    fn write(&self, b: &[u8]) -> Result<()> {
        self.0.write(b).map(|_| ()).map_err(|_| OFFLINE.into())
    }
    fn next(&self, ms: u64) -> Option<Vec<u8>> {
        let mut b = [0; 65];
        let n = self.0.read_timeout(&mut b, ms as i32).ok()?;
        (n > 0).then(|| b[..n].to_vec())
    }
    fn pause(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

fn library(id: u16, kind: Kind) -> Option<Known> {
    MODELS.into_iter().find(|m| (m.0, m.1) == (id, kind))
}
/// Whether it is one, and behind a receiver.
fn find(vendor: u16, id: u16) -> Option<(Kind, bool)> {
    if !VENDORS.contains(&vendor) || vendor == 0x5253 && !matches!(id, 0x1020 | 0x0011 | 0x1011 | 0x00b1) {
        return None;
    }
    RECEIVERS.iter().find(|r| r.0 == id).map(|r| (r.1, true)).or_else(|| MODELS.iter().find(|m| m.0 == id).map(|m| (m.1, false)))
}
fn part(d: &DeviceInfo) -> Option<(Kind, bool)> {
    find(d.vendor_id(), d.product_id()).filter(|_| (d.usage_page(), d.usage()) == (0xff01, 1))
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d).is_some_and(|p| p.1)
}
fn wire(api: &HidApi, d: &DeviceInfo, kind: Kind) -> Result<Wire> {
    let fits = match kind {
        Turned => [0x11, 0x12].iter().all(|r| reports(d).contains(r)),
        Framed => outputs(d).contains(&0x4d),
        Plain => reports(d).is_empty(),
    };
    if !fits {
        return Err(INVALID.into());
    }
    Ok(Wire(d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?))
}
/// By its number, or by what the receiver is called, as some do not tell it.
fn named_like(name: &str, kind: Kind) -> Option<Known> {
    let name = name.to_uppercase();
    MODELS.into_iter().filter(|m| m.1 == kind && name.contains(&m.2.to_uppercase())).max_by_key(|m| m.2.len())
}
fn know<P: Pipe>(pipe: P, id: u16, (kind, air): (Kind, bool), name: &str) -> Result<Link<P>> {
    let mut link = Link { pipe, model: Model { kind, air, known: library(id, kind).filter(|_| !air) } };
    if link.model.known.is_none() {
        link.model.known = match link.state() {
            Ok(s) => library(s.0, kind).or_else(|| named_like(name, kind)),
            Err(e) => Some(named_like(name, kind).filter(|_| kind == Turned).ok_or(e)?),
        };
    }
    // What does not make sense here is not offered.
    if link.config().is_err_and(|e| e == STRANGE) {
        link.model.known = None;
        link.state()?;
    }
    Ok(link)
}

/// Those that answered once.
static KNOWN: LazyLock<Mutex<HashMap<CString, Model>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<Link<Wire>> {
    let model = KNOWN.lock().unwrap().get(&t.path).copied().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    Ok(Link { pipe: wire(&api, d, model.kind)?, model })
}
impl Provider for Mchose {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found = vec![];
        for (d, kind) in api.device_list().filter_map(|d| Some((d, part(d)?))) {
            let known = KNOWN.lock().unwrap().get(d.path()).copied();
            let model = match known {
                Some(m) => m,
                None => {
                    let link = wire(api, d, kind.0).and_then(|w| know(w, d.product_id(), kind, d.product_string().unwrap_or("")));
                    let Ok(link) = link else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model);
                    link.model
                }
            };
            let id = named("mchose", d);
            let device = model.device(id.clone(), d.release_number());
            found.push((model, Target { device, path: d.path().into(), physical: id, report: 0, receiver: model.air.then(|| d.path().into()), provider: self }));
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.1.path == *path));
        // With the cable in, its receiver only repeats what it knew.
        let cables: Vec<_> = found.iter().filter(|f| !f.0.air).filter_map(|f| f.0.known).map(|k| k.0).collect();
        found.into_iter().filter(|f| !f.0.air || !f.0.known.is_some_and(|k| cables.contains(&k.0))).map(|f| f.1).collect()
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let link = open(t)?;
        match link.state() {
            Ok((id, level, charging)) => {
                // Another mouse on the same receiver.
                if link.model.air && link.model.known.is_some_and(|k| k.0 != id && library(id, k.1).is_some()) {
                    KNOWN.lock().unwrap().remove(&t.path);
                    return Err(OFFLINE.into());
                }
                Ok((level, charging))
            }
            // Some receivers of the A7 Ultra never tell it.
            Err(_) if link.model.known.is_some_and(|k| k.2 == "A7 Ultra") => link.raw().map(|_| (None, false)),
            Err(e) => Err(e),
        }
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        open(t)?.config()
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if !link.kept(&link.config()?, new) {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::{Cell, RefCell}, collections::VecDeque};

    struct Fake {
        raw: RefCell<Raw>,
        id: u16,
        awake: Cell<bool>,
        /// The one place for all answers, and what comes there after some looks.
        place: RefCell<Vec<u8>>,
        soon: RefCell<VecDeque<Vec<u8>>>,
        coming: RefCell<VecDeque<Vec<u8>>>,
        told: RefCell<Vec<u16>>,
        now: Cell<u64>,
        last: Cell<u64>,
    }
    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }
    fn fake(id: u16, receiver: Option<u16>) -> Link<Fake> {
        let kind = MODELS.iter().find(|m| m.0 == id).unwrap().1;
        let raw = match kind {
            Turned => {
                // As a real one answered.
                let mut b = hex("00 31 31 01 20 03 80 0c 40 06 80 0c 00 19 10 a4 02 81 08 03");
                b.extend(hex("00 00 00 00 10 00 00 00 20 00 00 00 32 00 42 00 42 00 43 00 50 00 00 00 00 00 00 00 00 00 00"));
                let across = b[4..16].to_vec();
                b.extend(across);
                assert_eq!(b.len(), 63);
                vec![b]
            }
            Framed => {
                let across = [vec![1, 0, 3, 1, 1], [400u16, 800, 1600, 3200, 6400, 12000].iter().flat_map(|d| d.to_le_bytes()).collect()].concat();
                let mut down = across.clone();
                (down[1], down[4]) = (1, 1);
                vec![vec![1, 0x31, 0x31, 5, 0, 0x34, 0, 8, 8], across, down, vec![2]]
            }
            Plain => vec![hex(
                "aa 0e a5 f5 2e 01 01 01 00 00 02 06 03 90 01 20 03 40 06 80 0c 00 19 e0 2e 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 ff 01 0a 03 ff 64 00 00 00 00 00 00 00 00 00",
            )],
        };
        let pipe = Fake {
            raw: raw.into(), id, awake: true.into(), place: vec![0; 65].into(), soon: VecDeque::new().into(), coming: VecDeque::new().into(), told: vec![].into(),
            now: 100.into(), last: 0.into(),
        };
        let vendor = if receiver == Some(0x1020) { 0x5253 } else { 0x3837 };
        know(pipe, id, find(vendor, receiver.unwrap_or(id)).unwrap(), "").unwrap()
    }
    impl Fake {
        fn paced(&self) {
            assert!(self.now.get() - self.last.replace(self.now.get()) >= 25);
        }
        fn answer(&self, b: Vec<u8>) {
            self.coming.borrow_mut().push_back(b);
        }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            self.paced();
            assert_eq!(b.len(), if b[0] == 0x11 { 21 } else { 65 });
            let d: Vec<u8> = b[1..].iter().map(|b| !b).collect();
            let mut raw = self.raw.borrow_mut();
            let r = &mut raw[0];
            let mut a = vec![0; 65];
            (a[0], a[1]) = (b[0], !d[0]);
            let mut say = |data: &[u8]| a[2..2 + data.len()].iter_mut().zip(data).for_each(|(a, d)| *a = !d);
            if !matches!(d[0], 6 | 0x67) {
                self.told.borrow_mut().push(d[0].into());
            }
            match (b[0], d[0]) {
                (0x11, 6) => {
                    let [low, high] = self.id.to_le_bytes();
                    say(&[0x37, 0x38, low, high, 1, 2, 3, 4, if self.awake.get() { 0x0a } else { 2 }, 66, 0]);
                }
                (0x12, 0x67) => say(r),
                (0x12, 0x57) => {
                    // What it sets on its own, and what it does not take this way.
                    let kept = (r[3], r[17]);
                    r.copy_from_slice(&d[1..64]);
                    (r[3], r[17]) = (kept.0 ^ 2, kept.1);
                }
                (0x12, 0x40) => {
                    assert!(matches!(self.id, 0x00b1 | 0x4016) && d[17] == 255);
                    (r[1], r[2]) = (r[1] & 0xf0 | d[1], r[2] & 0xf0 | d[2]);
                    r[4..17].copy_from_slice(&d[4..17]);
                    r[51..63].copy_from_slice(&d[18..30]);
                }
                (0x11, 0x42) => {
                    r[17] = r[17] & !3 | d[1];
                    for (d, bit) in d[2..5].iter().zip([4, 8, 16]) {
                        r[17] = match d { 0 => r[17], 1 => r[17] | bit, 2 => r[17] & !bit, _ => panic!() };
                    }
                    if d[8] == 1 {
                        r[49] = d[9];
                    }
                }
                (0x11, 0x0a) => r[19] = d[2],
                (0x12, 0x52) => r[20 + 4 * d[1] as usize..][..4].copy_from_slice(&[d[1] << 4 | d[3], d[4], d[5], d[6]]),
                _ => panic!("{d:x?}"),
            }
            if matches!(d[0], 6 | 0x67) {
                // First the last answer again, then one that is only half there.
                let mut half = a.clone();
                half[6..].fill(0x55);
                *self.soon.borrow_mut() = [self.place.borrow().clone(), half, a].into();
            }
            Ok(())
        }
        fn get(&self, _: u8) -> Result<Vec<u8>> {
            if let Some(next) = self.soon.borrow_mut().pop_front() {
                self.place.replace(next);
            }
            Ok(self.place.borrow().clone())
        }
        fn write(&self, b: &[u8]) -> Result<()> {
            self.paced();
            let mut raw = self.raw.borrow_mut();
            // Something it tells on its own.
            self.answer(vec![0x4d, 1, 0, 1, 0, 6, 0, 0, 3]);
            if b[0] == 0x4d {
                assert_eq!(b.len(), 64);
                let (size, what) = (b[3] as usize, u16::from_le_bytes([b[4], b[5]]));
                assert_eq!(b[2..9 + size].iter().fold(0, |x, b| x ^ b), 0);
                let d = &b[8..8 + size];
                let data = match what {
                    0x0900 => [&[0x37, 0x38], &self.id.to_le_bytes()[..], &[3, 0, 0, 0, 0, 0, u8::from(self.awake.get()), 1, 55, 1]].concat(),
                    2 => raw[0].clone(),
                    3 => raw[1 + d[1] as usize].clone(),
                    9 => raw[3].clone(),
                    0x0102 => {
                        assert!(size == 19 && d[9..] == [0; 10]);
                        raw[0].copy_from_slice(&d[..9]);
                        vec![0]
                    }
                    0x0103 => {
                        assert_eq!(size, 17);
                        raw[1 + d[1] as usize] = [&[d[0], d[1], d[3], d[4], d[2]], &d[5..]].concat();
                        vec![0]
                    }
                    0x0109 => {
                        raw[3] = vec![d[1]];
                        vec![0]
                    }
                    _ => panic!("{what:x}"),
                };
                if what & 0xff00 == 0x0100 {
                    self.told.borrow_mut().push(what);
                }
                self.answer(framed(what, &[255, 1]).to_vec());
                self.answer(framed(what, &data).to_vec());
                return Ok(());
            }
            assert!(b.len() == 65 && b[..2] == [0, 0x55]);
            let mut a = vec![0; 64];
            (a[0], a[1]) = (0xaa, b[2]);
            match b[2] {
                0xed => a[8] = self.awake.get().into(),
                0x30 => (a[8], a[9]) = (88, 1),
                0x0e if self.awake.get() => a = raw[0].clone(),
                0x0e => a[10..].fill(255),
                0x0f => {
                    raw[0][10..].fill(0);
                    raw[0][10..].copy_from_slice(&b[11..65]);
                    raw[0][54] = 0x64;
                    self.told.borrow_mut().push(0x0f);
                }
                _ => panic!(),
            }
            self.answer(a);
            Ok(())
        }
        fn next(&self, _: u64) -> Option<Vec<u8>> {
            // It asks its own again if the first answer was not there yet.
            self.coming.borrow_mut().pop_front()
        }
        fn pause(&self, ms: u64) {
            self.now.set(self.now.get() + ms);
        }
    }
    const EACH: [(u16, Option<u16>); 10] = [
        (0x4021, None), (0x4021, Some(0x100b)), (0x00b0, Some(0x1020)), (0x4016, Some(0x1020)), (0x4015, None), (0x4033, Some(0x1014)), (0x4031, None), (0x402a, Some(0x1016)),
        (0x418c, None), (0x418c, Some(0x4245)),
    ];

    #[test]
    fn it_reads_what_real_ones_say() {
        let c = fake(0x4021, Some(0x100b)).config().unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![800, 3200], 2, 2000));
        assert_eq!(c.more, [("angle", 0), ("debounce", 8), ("lift", 1), ("motion", 0), ("ripple", 0), ("sleep", 2), ("snap", 0)].map(|(k, v)| (k.into(), v)).into());
        assert_eq!(BUTTONS.map(|b| c.bindings[b.0].clone()), ["Left click", "Middle click", "Right click", "F9", "F10", "DPI switch"]);
        let c = fake(0x418c, None).config().unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((mouse.dpi.len(), mouse.active, mouse.polling, c.more["lift"], c.more["snap"], c.more["debounce"], c.more["sleep"]), (6, 3, 250, -1, 1, 10, 2));
        let c = fake(0x4033, Some(0x1014)).config().unwrap();
        assert_eq!((c.profile, c.mouse.unwrap().polling, c.more["lift"], c.more["motion"], c.more["ripple"], c.more["sleep"]), (1, 1000, 2, 1, 1, 3));
        for (id, receiver) in EACH {
            let link = fake(id, receiver);
            let state = link.state().unwrap();
            assert_eq!((state.0, state.1.is_some()), (id, true));
            let (device, c) = (link.model.device("x".into(), 1), link.config().unwrap());
            assert!(device.model.len() > 7 && device.limits.more.iter().all(|m| c.more.contains_key(m.id)) && device.limits.more.len() == c.more.len());
            assert_eq!(device.limits.buttons.len(), c.bindings.len());
            assert!(device.limits.rates.contains(&c.mouse.unwrap().polling) && link.pipe.told.borrow().is_empty());
        }
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for (id, receiver) in EACH {
            let link = fake(id, receiver);
            let device = link.model.device("x".into(), 1);
            let step = |change: &dyn Fn(&mut Config), told: &[u16]| {
                let old = link.config().unwrap();
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                assert_eq!(*link.pipe.told.borrow(), told, "{id:x} {new:?}");
                assert!(link.kept(&link.config().unwrap(), &new));
            };
            let own = matches!(id, 0x00b1 | 0x4016);
            let of = |turned: &[u16], framed: &[u16]| match link.model.kind { Turned => turned.to_vec(), Framed => framed.to_vec(), Plain => vec![0x0f] };
            step(&|_| {}, &[]);
            step(&|c| c.mouse.as_mut().unwrap().polling = 500, &of(&[0x57], &[0x0102]));
            step(&|c| c.mouse.as_mut().unwrap().dpi[0] = 950, &of(&[if own { 0x40 } else { 0x57 }], &[0x0103, 0x0103]));
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.truncate(1); m.active = 1; }, &of(&[if own { 0x40 } else { 0x57 }], &[0x0103, 0x0103, 0x0102]));
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi = vec![950, 12_000, 700]; m.active = 3; }, &of(&[if own { 0x40 } else { 0x57 }], &[0x0103, 0x0103, 0x0102]));
            for m in &device.limits.more {
                let told = match (m.id, link.model.kind) { ("sleep", Turned) => vec![0x0a], ("debounce", Turned) => vec![0x57], ("lift", Framed) if m.names.len() == 5 => vec![0x0109], _ => of(&[0x42], &[0x0102]) };
                for to in if m.names.is_empty() { vec![m.range[1], m.range[0]] } else { vec![0, m.names.len() as i32 - 1] } {
                    if link.config().unwrap().more[m.id] != to {
                        step(&|c| { c.more.insert(m.id.into(), to); }, &told);
                    }
                }
            }
            if link.model.kind == Turned {
                step(&|c| { c.bindings.insert("Back button".into(), "Ctrl+C".into()); c.bindings.insert("Forward button".into(), "Mute".into()); }, &[0x52, 0x52]);
            }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for (id, receiver) in EACH {
            let link = fake(id, receiver);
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
            for wrong in [
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 7]), mouse(&|m| m.dpi[0] = 150), mouse(&|m| m.dpi[0] = 50_050), mouse(&|m| m.dpi[0] = 410), mouse(&|m| m.active = 0),
                mouse(&|m| m.active = 7), mouse(&|m| m.polling = 3000), mouse(&|m| m.snapping = true), more("sleep", 6), more("snap", 2), more("debounce", 21), more("party", 1),
                Config { profile: 5, ..old.clone() }, Config { mouse: None, ..old.clone() }, Config { sleep: 3, ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{id:x} {wrong:?}");
            }
            if link.model.kind == Turned {
                let mut c = old.clone();
                c.bindings.insert("Left button".into(), "Nothing".into());
                assert!(link.apply(&old, &c).is_err());
            }
            assert!(link.pipe.told.borrow().is_empty());
            if link.model.air {
                link.pipe.awake.set(false);
                assert_eq!(link.state().unwrap_err(), ASLEEP);
            }
        }
    }

    #[test]
    fn every_model_is_known_once() {
        for (i, m) in MODELS.iter().enumerate() {
            assert!(MODELS[i + 1..].iter().all(|o| o.0 != m.0) && RECEIVERS.iter().all(|r| r.0 != m.0));
            assert_eq!(named_like(&format!("MCHOSE {} Mouse", m.2), m.1).unwrap().2, m.2);
        }
        // Their keyboards, and others with the same maker of the chip.
        assert!(find(0x3837, 0x3003).is_none() && find(0x5253, 0x4021).is_none() && find(0x1234, 0x4021).is_none());
        for n in choices().into_iter().flat_map(|g| g.1) {
            assert_eq!(does(3, code(&n).unwrap()), n);
        }
        assert_eq!(does(3, [4, 0, 0, 1]), "Other 04000001");
    }
}
