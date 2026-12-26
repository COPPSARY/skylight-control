//! Endgame Gear mice with 8K and 4K: OP1 8K, XM2 8K, EL1, OP1w 4K and XM2w 4K, old and new.
//!
//! They give all they hold as one block. By cable the 8K ones take the whole block back, the 4K ones
//! only its parts. Found out by vole (MIT, tried on real ones), the EGG web configurator (GPL-3.0) and OpenMouse,
//! and what they do not agree on is left out. Message 13 brings the factory settings back and 70 pairs
//! again, so neither is ever sent.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::cell::Cell;

pub struct Endgame;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const REFUSED: &str = "The mouse did not take it. Try again.";
const GLASS_FIRST: &str = "Switch off its glass mode first.";
const MAKER: u16 = 0x3367;
const RECEIVER: u16 = 0x1970;
const WHOLE: u8 = 0xa0;
const SHORT: u8 = 0xa1;
/// The block starts here in what it sends.
const START: usize = 16;
const SIZE: usize = 1024;
const STAGES: usize = 4;

/// Where things stand in the block.
const TILT: usize = 1;
const DEEP: usize = 3;
const REST: usize = 4;
const RATE: usize = 5;
const FLAGS: usize = 6;
const LAMP: usize = 8;
const LIFT: usize = 9;
const SNAP: usize = 10;
const RIPPLE: usize = 11;
const MOTION: usize = 12;
const ACTIVE: usize = 13;
const COUNT: usize = 14;
const DPI: usize = 0x23;
/// Seven bytes each: what it does, and how long it waits for a second click.
const KEYS: usize = 0x37;
const GLASS: usize = 0x6f;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// 1 at this place.
    Switch(usize),
    /// A part of the byte with several.
    Bit(u8),
    Names(usize, &'static [(u8, &'static str)]),
    /// Minutes, and with the highest bit never.
    Minutes(usize),
    Degrees(usize),
    /// How a main button notices that it is pressed.
    Click(usize),
}
use Kind::*;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extra { id: &'static str, name: &'static str, note: &'static str, kind: Kind }
const fn extra(id: &'static str, name: &'static str, note: &'static str, kind: Kind) -> Extra {
    Extra { id, name, note, kind }
}
const TENTHS: &[(u8, &str)] = &[
    (0, "0.7 mm"), (1, "0.8 mm"), (2, "0.9 mm"), (3, "1 mm"), (4, "1.1 mm"), (5, "1.2 mm"), (6, "1.3 mm"), (7, "1.4 mm"), (8, "1.5 mm"), (9, "1.6 mm"), (10, "1.7 mm"),
];
const LIFTS: [&str; 2] = ["Lift-off distance", "How high it still moves the pointer."];
const MOTIONS: Extra = extra("motion", "Motion sync", "Reads the sensor in step with the reports.", Switch(MOTION));
const TIMES: [(u8, &str); 9] = [(0x80, "Never"), (1, "1 min"), (2, "2 min"), (3, "3 min"), (5, "5 min"), (10, "10 min"), (15, "15 min"), (30, "30 min"), (60, "1 h")];
const CLICK: [(u8, &str); 3] = [(8, "Usual"), (0xf0, "Fast, safe"), (0xf1, "Fastest")];
const TILTS: [i32; 3] = [-30, 30, 1];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Model {
    id: u16,
    name: &'static str,
    /// With a radio: it takes its settings in parts and has a battery.
    air: bool,
    /// The second kind of its settings.
    later: bool,
    most: u32,
}
const fn model(id: u16, name: &'static str, air: bool, later: bool, most: u32) -> Model {
    Model { id, name, air, later, most }
}
const EL1: u16 = 0x1988;
const MICE: [Model; 10] = [
    model(0x1964, "OP1 8K", false, false, 26_000), model(0x1966, "XM2 8K", false, false, 26_000), model(0x1976, "OP1 8K Purple Frost", false, false, 26_000), model(0x1978, "OP1 8K v2", false, true, 30_000),
    model(0x1980, "XM2 8K v2", false, true, 30_000), model(EL1, "EL1", false, true, 40_000), model(0x1972, "OP1w 4K", true, false, 26_000), model(0x1968, "XM2w 4K", true, false, 26_000),
    model(0x1984, "OP1w 4K v2", true, true, 30_000), model(0x1982, "XM2w 4K v2", true, true, 30_000),
];
const BUTTONS: [(&str, usize); 7] = [("Left button", 0), ("Right button", 1), ("Middle button", 2), ("Back button", 3), ("Forward button", 4), ("Wheel up", 6), ("Wheel down", 7)];
/// Which of the two is in front is told differently for these.
const SIDES: [&str; 2] = ["Side button 1", "Side button 2"];

type Act = [u8; 6];
const DOES: &[(Act, &str)] = &[
    ([0, 1, 0, 0, 0, 0], CLICKS[0]), ([0, 2, 0, 0, 0, 0], CLICKS[1]), ([0, 4, 0, 0, 0, 0], CLICKS[2]), ([0, 8, 0, 0, 0, 0], CLICKS[3]), ([0, 16, 0, 0, 0, 0], CLICKS[4]), ([1, 1, 0, 0, 0, 0], "Scroll up"),
    ([1, 255, 0, 0, 0, 0], "Scroll down"), ([9, 0xf1, 0, 0, 0, 0], "DPI switch"), ([255, 0, 0, 0, 0, 0], NOTHING),
];
const NOTHING: &str = "Nothing";
const MEDIA: &[(Act, &str)] = &[
    ([32, 0xcd, 0, 0, 0, 0], "Play / pause"), ([32, 0xe2, 0, 0, 0, 0], "Mute"), ([32, 0xe9, 0, 0, 0, 0], "Volume up"), ([32, 0xea, 0, 0, 0, 0], "Volume down"), ([32, 0xb5, 0, 0, 0, 0], "Next track"),
    ([32, 0xb6, 0, 0, 0, 0], "Previous track"),
];
fn act(name: &str) -> Option<Act> {
    let key = || match via::code(name, 0)? {
        c @ 4..=0x73 => Some([2, 0, c as u8, 0, 0, 0]),
        c @ 0x0104..=0x011d => Some([2, 1, c as u8, 0, 0, 0]),
        _ => None,
    };
    DOES.iter().chain(MEDIA).find(|d| d.1 == name).map(|d| d.0).or_else(key)
}
fn does(a: Act) -> String {
    let key = || (a[0] == 2).then(|| via::name(u16::from(a[2]) | if a[1] == 1 { 0x100 } else { 0 }, 0)).filter(|n| act(n) == Some(a));
    DOES.iter().chain(MEDIA).find(|d| d.0 == a).map(|d| d.1.into()).or_else(key).unwrap_or_else(|| a.iter().fold("Other ".to_string(), |s, b| format!("{s}{b:02X}")))
}

impl Model {
    fn extras(&self) -> Vec<Extra> {
        let slam = extra("slam", "Slam-Click filter", "Ignores clicks that come from setting it down.", Bit(1));
        let mut all = vec![MOTIONS, extra("snap", "Angle snapping", "Straightens almost straight lines.", Switch(SNAP)), slam];
        // The EL1 keeps two things there.
        if self.id != EL1 {
            all.push(extra("ripple", "Ripple control", "Smooths out shaking at high DPI.", Switch(RIPPLE)));
        }
        if !self.later {
            all.push(extra("jitter", "Jitter filter", "Ignores tiny movements.", Bit(16)));
        }
        let lift = match (self.air, self.later) {
            (true, false) => Some(&[(1, "1 mm"), (2, "2 mm")][..]),
            (_, true) if self.id != EL1 => Some(TENTHS),
            _ => None,
        };
        all.extend(lift.map(|n| extra("lift", LIFTS[0], LIFTS[1], Names(LIFT, n))));
        if self.air && self.later {
            all.push(extra("fps", "Highest sensor speed", "Follows faster and uses more battery.", Bit(64)));
            all.push(extra("tilt", "Sensor angle", "For a hand that holds it turned.", Degrees(TILT)));
            all.push(extra("glass", "Glass mode", "For glass pads. It sets the lift-off distance anew.", Switch(GLASS)));
        }
        all.push(extra("left", "Left button speed", "How it notices a click.", Click(0)));
        all.push(extra("right", "Right button speed", "How it notices a click.", Click(1)));
        if self.air {
            all.push(extra("lamp", "Light when lifted", "", Switch(LAMP)));
            all.push(extra("sleep", "Rests after", "", Minutes(REST)));
            all.push(extra("deep", "Sleeps deeply after", "It takes a moment to wake up from that.", Minutes(DEEP)));
        }
        all
    }
    fn buttons(&self) -> impl Iterator<Item = (&'static str, usize)> + '_ {
        BUTTONS.iter().map(|(name, i)| (if !self.air && (3..=4).contains(i) { SIDES[i - 3] } else { name }, KEYS + 7 * i))
    }
    /// Only the newer 4K ones let the stage be chosen here.
    fn switched(&self) -> bool {
        !(self.air && self.later)
    }
    /// The number for each rate.
    fn rates(&self) -> &'static [(u16, u8)] {
        match (self.air, self.later) {
            (true, false) => &[(1000, 8), (2000, 4), (4000, 2)],
            (true, true) => &[(125, 64), (1000, 8), (2000, 4), (4000, 2)],
            _ => &[(125, 64), (250, 32), (500, 16), (1000, 8), (2000, 4), (4000, 2), (8000, 1)],
        }
    }
    fn fine(&self, b: &[u8]) -> bool {
        let n = usize::from(b[COUNT]);
        b.len() == SIZE && (1..=STAGES).contains(&n) && b[RATE] > 0 && (0..n).all(|i| (1..=self.most).contains(&dpi(b, i))) && (0..8).all(|i| b[KEYS + 7 * i] <= 0x20 || b[KEYS + 7 * i] == 255)
    }
    fn value(&self, b: &[u8], e: &Extra) -> i32 {
        let place = |n: &[(u8, &str)], v: u8| n.iter().position(|n| n.0 == v).map_or(-1, |i| i as i32);
        match e.kind {
            // With glass mode other numbers count.
            Names(LIFT, _) if self.air && self.later && b[GLASS] > 0 => -1,
            Switch(at) => (b[at] > 0).into(),
            Bit(bit) => (b[FLAGS] & bit > 0).into(),
            Names(at, n) => place(n, b[at]),
            Minutes(at) => place(&TIMES, if b[at] & 0x80 > 0 { 0x80 } else { b[at] }),
            Degrees(at) => (b[at] as i8).into(),
            Click(i) => place(&CLICK, b[KEYS + 7 * i + 6]).max(0),
        }
    }
    fn config(&self, b: &[u8]) -> Config {
        let n = usize::from(b[COUNT]);
        // The one that saves power reports as often as the usual one.
        let rate = if self.air && b[RATE] == 0x80 { Some(1000) } else { self.rates().iter().find(|r| r.1 == b[RATE]).map(|r| r.0) };
        let key = |at: usize| -> Act { b[at..at + 6].try_into().unwrap() };
        Config {
            mouse: Some(Mouse { dpi: (0..n).map(|i| dpi(b, i)).collect(), active: if usize::from(b[ACTIVE]) < n { b[ACTIVE] + 1 } else { 1 }, polling: rate.unwrap_or(0), lift: 0, snapping: false }),
            bindings: self.buttons().map(|(name, at)| (name.to_string(), does(key(at)))).collect(), more: self.extras().iter().map(|e| (e.id.to_string(), self.value(b, e))).collect(), ..Default::default()
        }
    }
    /// What will really be there.
    fn meant(&self, old: &Config, new: &Config) -> Result<Config> {
        let (Some(a), Some(m)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let mut m = m.clone();
        if self.switched() {
            m.active = if usize::from(a.active) <= m.dpi.len() { a.active } else { 1 };
        }
        let mut new = Config { mouse: Some(m.clone()), ..new.clone() };
        // The first 8K ones cannot do both.
        if self.id == 0x1964 || self.id == 0x1966 {
            let on = |c: &Config| c.more.get(MOTIONS.id) == Some(&1);
            if m.polling == 8000 && on(&new) {
                if !on(old) {
                    return Err("Motion sync does not work with 8000 Hz.".into());
                }
                new.more.insert(MOTIONS.id.into(), 0);
            }
        }
        Ok(new)
    }
    fn edit(&self, was: &[u8], old: &Config, new: &Config) -> Result<Vec<u8>> {
        keeps_a_click(old, new)?;
        let same = Config { mouse: old.mouse.clone(), bindings: old.bindings.clone(), more: old.more.clone(), ..new.clone() };
        if same != *old || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) {
            return Err(INVALID.into());
        }
        let new = self.meant(old, new)?;
        let (Some(a), Some(m)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let n = m.dpi.len();
        let mut ok = (1..=STAGES).contains(&n) && (1..=n).contains(&m.active.into()) && m.lift == a.lift && m.snapping == a.snapping;
        ok &= m.dpi.iter().enumerate().all(|(i, d)| a.dpi.get(i) == Some(d) || (50..=self.most).contains(d) && d.is_multiple_of(50));
        if !ok {
            return Err(INVALID.into());
        }
        let mut b = was.to_vec();
        b[COUNT] = n as u8;
        if m.active != a.active && !self.switched() {
            b[ACTIVE] = m.active - 1;
        }
        for (i, d) in m.dpi.iter().enumerate().filter(|(i, d)| dpi(was, *i) != **d) {
            let [low, high] = (*d as u16).to_le_bytes();
            b[DPI + 5 * i..DPI + 5 * i + 5].copy_from_slice(&[0, low, high, low, high]);
        }
        if m.polling != a.polling {
            if !self.air && b[GLASS] > 0 {
                return Err(GLASS_FIRST.into());
            }
            b[RATE] = self.rates().iter().find(|r| r.0 == m.polling).ok_or(INVALID)?.1;
        }
        for (name, at) in self.buttons().filter(|(name, _)| old.bindings.get(*name) != new.bindings.get(*name)) {
            b[at..at + 6].copy_from_slice(&new.bindings.get(name).and_then(|v| act(v)).ok_or(INVALID)?);
        }
        for e in self.extras() {
            let v = new.more[e.id];
            // Glass mode sets the lift-off distance itself.
            if old.more[e.id] == v || e.id == "lift" && old.more.get("glass") != new.more.get("glass") {
                continue;
            }
            let pick = |n: &[(u8, &'static str)]| usize::try_from(v).ok().and_then(|i| n.get(i)).map(|n| n.0).ok_or(INVALID);
            let on = || if (0..=1).contains(&v) { Ok(v as u8) } else { Err(INVALID) };
            match e.kind {
                Switch(GLASS) => {
                    (b[GLASS], b[LIFT]) = (on()?, if v == 1 { if b[LIFT] <= 7 { 1 } else { 2 } } else if b[LIFT] == 2 { 10 } else { 3 });
                }
                Names(LIFT, _) if self.air && self.later && b[GLASS] > 0 => return Err(GLASS_FIRST.into()),
                Switch(at) => b[at] = on()?,
                Bit(bit) => b[FLAGS] = b[FLAGS] & !bit | (on()? * bit),
                Names(at, n) => b[at] = pick(n)?,
                // Never keeps the time that it had.
                Minutes(at) => b[at] = if v == 0 { b[at] | 0x80 } else { pick(&TIMES)? },
                Degrees(at) => b[at] = if (TILTS[0]..=TILTS[1]).contains(&v) { v as i8 as u8 } else { return Err(INVALID.into()) },
                Click(i) => b[KEYS + 7 * i + 6] = pick(&CLICK)?,
            }
        }
        Ok(b)
    }
    fn device(&self, id: String, far: bool, revision: u16) -> Device {
        let more = self.extras().into_iter().map(|e| {
            let (names, range, unit): (Vec<_>, _, _) = match e.kind {
                Switch(_) | Bit(_) => (compx::SWITCH.iter().map(|n| n.1).collect(), [0; 3], ""),
                Names(_, n) => (n.iter().map(|n| n.1).collect(), [0; 3], ""),
                Minutes(_) => (TIMES.iter().map(|n| n.1).collect(), [0; 3], ""),
                Click(_) => (CLICK.iter().map(|n| n.1).collect(), [0; 3], ""),
                Degrees(_) => (vec![], TILTS, "\u{b0}"),
            };
            Choice { id: e.id, name: e.name, note: e.note, names, range, unit }
        });
        let names = |all: &[(Act, &str)]| all.iter().filter(|d| d.1 != NOTHING).map(|d| d.1.to_string()).collect();
        let limits = Limits {
            dpi: [50, self.most, 50], stages: (1..=STAGES as u8).collect(), rates: self.rates().iter().map(|r| r.0).collect(), buttons: self.buttons().map(|b| b.0.into()).collect(),
            actions: grouped(names(DOES), names(MEDIA), |n| act(n).is_some()), more: more.collect(), ..Default::default()
        };
        let capabilities = [("battery", self.air), ("dpi", true), ("polling", true), ("buttons", true), ("more", true), ("switched", self.switched())];
        Device {
            id, model: format!("Endgame Gear {}", self.name), kind: "mouse", connection: if far { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}
fn dpi(b: &[u8], stage: usize) -> u32 {
    u16::from_le_bytes([b[DPI + 5 * stage + 1], b[DPI + 5 * stage + 2]]).into()
}
/// Its parts, as the 4K ones take them: which, what it says of its length, which piece, and what is in it.
type Part = (u8, u8, u8, Vec<u8>);
fn parts(b: &[u8], later: bool) -> [Part; 4] {
    let mut sensor = vec![b[7], b[LAMP], b[LIFT], b[SNAP], b[RIPPLE], b[TILT], b[COUNT], b[ACTIVE]];
    sensor.extend(&b[DPI..KEYS]);
    let mut power = vec![b[MOTION], b[RATE], b[FLAGS], b[REST]];
    power.extend((0..5).map(|i| b[KEYS + 7 * i + 6]));
    power.push(b[DEEP]);
    // The length says ten, but the newer ones also take this one, and take none for off.
    if later {
        power.push(b[GLASS]);
    }
    [(0x14, 28, 0, sensor), (0x15, 10, 0, power), (0x16, 28, 1, b[KEYS..KEYS + 28].into()), (0x16, 28, 2, b[KEYS + 28..KEYS + 56].into())]
}

/// The way there: reports that are written and read.
trait Pipe {
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, id: u8) -> Result<Vec<u8>>;
    fn wait(&self, ms: u64);
}
struct Link<P: Pipe> {
    pipe: P,
    /// Its own number, or that of the receiver.
    id: u16,
    /// After something went wrong, nothing is answered until this.
    ready: Cell<bool>,
}
const WHO: u8 = 0x0e;
const PROBE: u8 = 0x0f;
const LOAD: u8 = 0x12;
const LEVEL: u8 = 0xb4;
impl<P: Pipe> Link<P> {
    fn to(pipe: P, id: u16) -> Self {
        Link { pipe, id, ready: false.into() }
    }
    fn far(&self) -> bool {
        self.id == RECEIVER
    }
    fn send(&self, what: u8, head: [u8; 5], data: &[u8]) -> Result<()> {
        let mut b = [0; 64];
        (b[0], b[1]) = (SHORT, what);
        b[2..7].copy_from_slice(&head);
        b[START..START + data.len()].copy_from_slice(data);
        self.pipe.put(&b)
    }
    fn answer(&self, id: u8, right: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>> {
        let mut last = OFFLINE;
        for i in 1..=8 {
            let b = self.pipe.get(id)?;
            match b.get(1) {
                // The answer to the one before may still be there.
                Some(1) if right(&b) => return Ok(b),
                Some(1) => last = STRANGE,
                Some(3) => last = OFFLINE,
                Some(7) => return Err(INVALID.into()),
                _ => break,
            }
            self.pipe.wait(50 * i);
        }
        self.ready.set(false);
        Err(last.into())
    }
    /// Only for those with a radio.
    fn prepare(&self) -> Result<()> {
        if self.far() && !self.ready.get() {
            let probe = |to| {
                self.send(PROBE, [to, 0, 0, 0, 0], &[])?;
                self.pipe.wait(100);
                self.answer(SHORT, |_| true)
            };
            probe(1).or_else(|_| probe(15))?;
        }
        self.ready.set(true);
        Ok(())
    }
    fn model(&self) -> Result<Model> {
        let known = |id| MICE.into_iter().find(|m| m.id == id);
        if !self.far() {
            return Ok(known(self.id).ok_or(INVALID)?);
        }
        self.prepare()?;
        self.send(WHO, [0; 5], &[])?;
        self.pipe.wait(150);
        let b = self.answer(SHORT, |b| b.len() >= 24 && b[START..START + 2] == MAKER.to_le_bytes())?;
        Ok(known(u16::from_le_bytes([b[START + 2], b[START + 3]])).filter(|m| m.air).ok_or(INVALID)?)
    }
    /// The whole report, with the block in it.
    fn held(&self, m: &Model) -> Result<Vec<u8>> {
        self.prepare()?;
        self.send(LOAD, [0; 5], &[])?;
        self.pipe.wait(if self.far() { 350 } else { 80 });
        self.answer(WHOLE, |b| b.len() >= START + SIZE && m.fine(&b[START..START + SIZE]))
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let m = self.model()?;
        if !m.air {
            return Err(INVALID.into());
        }
        self.prepare()?;
        self.send(LEVEL, [0; 5], &[])?;
        self.pipe.wait(150);
        // Percent, and the voltage of a cell.
        let b = self.answer(SHORT, |b| b.len() >= 19 && (2500..=4600).contains(&u16::from_le_bytes([b[START + 1], b[START + 2]])))?;
        // While it charges, the number is not to be trusted before it is full.
        Ok(match (b[START], self.far()) {
            (p, true) => (Some(p).filter(|p| (1..=100).contains(p)), false),
            (100.., _) => (Some(100), false),
            _ => (None, true),
        })
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let m = self.model()?;
        let mut whole = self.held(&m)?;
        let now = whole[START..START + SIZE].to_vec();
        if m.config(&now) != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let to = m.edit(&now, old, new)?;
        if to == now {
            return Ok(());
        }
        if m.air {
            let before = parts(&now, m.later);
            let all = parts(&to, m.later);
            for p in all.iter().filter(|p| all.iter().zip(&before).any(|(a, b)| a.0 == p.0 && a != b)) {
                self.send(p.0, [15, p.1, 0, 0, p.2], &p.3)?;
                self.pipe.wait(300);
                self.answer(SHORT, |_| true)?;
            }
        } else {
            (whole[0], whole[1]) = (WHOLE, 0x11);
            whole[START..START + SIZE].copy_from_slice(&to);
            whole.resize(1041, 0);
            self.pipe.put(&whole)?;
            self.pipe.wait(300);
            self.answer(SHORT, |_| true)?;
        }
        // Through the air the block from before may be given once more.
        for _ in 0..3 {
            if self.held(&m)?[START..START + SIZE] == to {
                return Ok(());
            }
        }
        Err(REFUSED.into())
    }
    fn verify(&self, old: &Config, new: &Config) -> Result<()> {
        let m = self.model()?;
        let now = m.config(&self.held(&m)?[START..START + SIZE]);
        let mut meant = m.meant(old, new)?;
        if old.more.get("glass") != new.more.get("glass") {
            meant.more.extend(now.more.get("lift").map(|v| ("lift".to_string(), *v)));
        }
        if now == meant { Ok(()) } else { Err("It holds something else than what was saved. Try again.".into()) }
    }
}

struct Wire {
    device: HidDevice,
}
impl Pipe for Wire {
    fn put(&self, b: &[u8]) -> Result<()> {
        self.device.send_feature_report(b).map_err(|_| OFFLINE.into())
    }
    fn get(&self, id: u8) -> Result<Vec<u8>> {
        let mut b = vec![0; 1100];
        b[0] = id;
        self.device.get_feature_report(&mut b).map_err(|_| OFFLINE)?;
        Ok(b)
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> bool {
    d.vendor_id() == MAKER && (d.usage_page(), d.usage()) == (0xff01, 2) && (d.product_id() == RECEIVER || MICE.iter().any(|m| m.id == d.product_id())) && [WHOLE, SHORT].iter().all(|n| reports(d).contains(n))
}
/// A receiver is there even when its mouse is not.
pub(super) fn ours(d: &DeviceInfo) -> bool {
    d.product_id() == RECEIVER && part(d)
}
fn link(api: &HidApi, d: &DeviceInfo) -> Result<Link<Wire>> {
    Ok(Link::to(Wire { device: d.open_device(api).map_err(|_| BUSY)? }, d.product_id()))
}
fn open(t: &Target) -> Result<Link<Wire>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| part(d) && d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    link(&api, d)
}
/// Those that gave a sensible answer once.
static KNOWN: LazyLock<Mutex<BTreeMap<CString, Model>>> = LazyLock::new(Mutex::default);
impl Provider for Endgame {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d)) {
            let before = KNOWN.lock().unwrap().get(d.path()).copied();
            let ask = || link(api, d).and_then(|l| { let m = l.model()?; l.held(&m).map(|_| m) }).ok();
            let Some(m) = before.or_else(ask) else { continue };
            KNOWN.lock().unwrap().insert(d.path().into(), m);
            let (id, far) = (named("endgame", d), d.product_id() == RECEIVER);
            let receiver = far.then(|| d.path().into());
            found.push(Target { device: m.device(id.clone(), far, d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = open(t)?;
        let m = link.model()?;
        Ok(m.config(&link.held(&m)?[START..START + SIZE]))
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

    /// What a real OP1w 4K v2 gave: as it comes, and used.
    const REAL: [&str; 2] = [
        "000000030108010001030000000304ffff0001010000ff0102ff0000010300ff00010400900190010020032003004006400600800c800c000100000000080002000000000800040000000008000800000000080010000000000809f100000000080101000000000801ff000000000800",
        "00f600030102210001080001000002ffff0001010000ff0102ff0000010300ff00010400900190010020032003004006400600800c800c000100000000080002000000000800040000000008020204000000080010000000000809f1000000000801010000000008ff00000000000800",
    ];
    fn real(which: usize) -> Vec<u8> {
        let s = REAL[which];
        let mut b: Vec<u8> = (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect();
        b.resize(SIZE, 0);
        b
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Mood {
        Fine,
        Sleeping,
        Mad,
        Stubborn,
    }
    struct Fake {
        /// The number it has by cable, and whether that is how it is there.
        id: u16,
        far: bool,
        block: RefCell<Vec<u8>>,
        short: RefCell<Vec<u8>>,
        /// It answers only after this many times.
        late: Cell<u8>,
        wedged: Cell<bool>,
        told: RefCell<Vec<[u8; 2]>>,
        mood: Cell<Mood>,
        level: Cell<u8>,
    }
    impl Fake {
        fn say(&self, status: u8, data: &[u8]) {
            let mut a = self.short.borrow_mut();
            (a[0], a[1]) = (SHORT, status);
            a[START..START + data.len()].copy_from_slice(data);
            self.late.set(2);
        }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            let m = MICE.iter().find(|m| m.id == self.id).unwrap();
            let mut block = self.block.borrow_mut();
            if b[0] == WHOLE {
                assert!(!m.air && b.len() == 1041 && b[1] == 0x11 && b[2..START] == [7; 14] && b[1040] == 9);
                self.told.borrow_mut().push([0x11, 0]);
                if self.mood.get() != Mood::Stubborn {
                    block.copy_from_slice(&b[START..START + SIZE]);
                }
                self.say(1, &[]);
                return Ok(());
            }
            assert_eq!((b.len(), b[0]), (64, SHORT));
            let asleep = self.mood.get() == Mood::Sleeping;
            if b[1] == PROBE {
                assert!(self.far);
                let fine = b[2] == 15 || !asleep;
                self.wedged.set(!fine);
                self.say(if fine { 1 } else { 8 }, &[]);
                return Ok(());
            }
            if self.wedged.get() || asleep {
                self.wedged.set(self.far);
                self.say(if self.wedged.get() { 8 } else { 0x11 }, &[]);
                return Ok(());
            }
            let data = &b[START..];
            match (b[1], b[2], b[3], b[6]) {
                (WHO, 0, 0, 0) => {
                    let [low, high] = self.id.to_le_bytes();
                    self.say(1, &[0x67, 0x33, low, high, low - 1, high, 1, 7]);
                }
                (LEVEL, 0, 0, 0) => self.say(1, &[self.level.get(), 0x33, 0x0f]),
                (LOAD, 0, 0, 0) => self.say(1, &[]),
                (0x14..=0x16, 15, n, piece) if m.air => {
                    self.told.borrow_mut().push([b[1], piece]);
                    if self.mood.get() != Mood::Stubborn {
                        let mut put = |at: &[usize]| at.iter().zip(data).for_each(|(at, v)| block[*at] = *v);
                        match (b[1], n, piece) {
                            (0x14, 28, 0) => {
                                put(&[7, 8, 9, 10, 11, 1, 14, 13]);
                                block[0x23..0x37].copy_from_slice(&data[8..28]);
                            }
                            (0x15, 10, 0) => put(&[12, 5, 6, 4, 0x3d, 0x44, 0x4b, 0x52, 0x59, 3, 0x6f][..if m.later { 11 } else { 10 }]),
                            (0x16, 28, 1..=2) => block[0x37 + 28 * (usize::from(piece) - 1)..][..28].copy_from_slice(&data[..28]),
                            _ => panic!("{b:02x?}"),
                        }
                    }
                    self.say(1, &[]);
                }
                _ => panic!("{b:02x?} must never be sent"),
            }
            Ok(())
        }
        fn get(&self, id: u8) -> Result<Vec<u8>> {
            if self.late.get() > 0 {
                self.late.set(self.late.get() - 1);
                return Ok([&[SHORT, 3][..], &[0; 62]].concat());
            }
            if id == SHORT || self.short.borrow()[1] != 1 {
                return Ok(self.short.borrow().clone());
            }
            let mut b = vec![7; START];
            (b[0], b[1]) = (SHORT, 1);
            b.extend(self.block.borrow().iter());
            b.push(9);
            if self.mood.get() == Mood::Mad {
                b[START..].fill(0xa5);
            }
            Ok(b)
        }
        fn wait(&self, _: u64) {}
    }
    fn fake(id: u16, far: bool) -> Link<Fake> {
        let m = MICE.iter().find(|m| m.id == id).unwrap();
        let mut b = real(0);
        if !m.later && m.air {
            b[LIFT] = 1;
        }
        let pipe = Fake {
            id, far, block: b.into(), short: vec![0; 64].into(), late: 0.into(), wedged: far.into(), told: vec![].into(), mood: Mood::Fine.into(), level: 65.into(),
        };
        Link::to(pipe, if far { RECEIVER } else { id })
    }
    fn every() -> Vec<Link<Fake>> {
        MICE.iter().map(|m| fake(m.id, false)).chain(MICE.iter().filter(|m| m.air).map(|m| fake(m.id, true))).collect()
    }
    fn read(link: &Link<Fake>) -> Config {
        let m = link.model().unwrap();
        m.config(&link.held(&m).unwrap()[START..START + SIZE])
    }

    #[test]
    fn every_one_is_read() {
        let used = MICE[8].config(&real(1));
        assert_eq!(used.mouse, Some(Mouse { dpi: vec![400, 800], active: 1, polling: 4000, lift: 0, snapping: false }));
        assert_eq!((&used.bindings["Back button"][..], &used.bindings["Forward button"][..], &used.bindings["Wheel down"][..]), ("Other 020204000000", "Forward", "Nothing"));
        assert_eq!((used.more["tilt"], used.more["lift"], used.more["ripple"], used.more["glass"]), (-10, 8, 1, 0));
        for link in every() {
            let m = link.model().unwrap();
            let (d, c) = (m.device("x".into(), link.far(), 1), read(&link));
            assert_eq!((m.id, d.limits.dpi[1]), (link.pipe.id, m.most));
            assert_eq!(c.mouse, Some(Mouse { dpi: vec![400, 800, 1600, 3200], active: 4, polling: 1000, lift: 0, snapping: false }), "{}", m.name);
            assert_eq!((&c.bindings["Left button"][..], &c.bindings["Right button"][..], &c.bindings["Middle button"][..], &c.bindings["Wheel up"][..]), ("Left click", "Right click", "Middle click", "Scroll up"));
            assert_eq!(d.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert!(d.limits.actions.iter().flat_map(|a| &a.1).all(|n| act(n).is_some_and(|a| does(a) == *n)));
            assert!(c.more.values().all(|v| *v >= 0), "{:?}", c.more);
            assert_eq!((c.more["motion"], c.more["slam"], c.more["left"], c.more.get("sleep").copied().unwrap_or(1)), (0, 1, 0, 1));
            assert_eq!(link.battery().ok(), m.air.then_some(if link.far() { (Some(65), false) } else { (None, true) }));
            link.pipe.level.set(101);
            assert_eq!(link.battery().ok(), m.air.then_some(if link.far() { (None, false) } else { (Some(100), false) }));
            assert!(link.pipe.told.borrow().is_empty());
        }
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for link in every() {
            let m = link.model().unwrap();
            // Which parts are sent, or the whole block.
            let step = |change: &dyn Fn(&mut Config), part: u8| {
                let old = read(&link);
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap_or_else(|e| panic!("{} {e} {new:?}", m.name));
                let told: Vec<[u8; 2]> = match part {
                    0 => vec![],
                    _ if !m.air => vec![[0x11, 0]],
                    0x16 => vec![[0x16, 1], [0x16, 2]],
                    n => vec![[n, 0]],
                };
                assert_eq!(*link.pipe.told.borrow(), told, "{} {new:?}", m.name);
                link.verify(&old, &new).unwrap();
            };
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            step(&|_| {}, 0);
            step(&|c| mouse(c, &|m| m.dpi[1] = 12_350), 0x14);
            assert_eq!(link.pipe.block.borrow()[0x28..0x2d], [0, 0x3e, 0x30, 0x3e, 0x30]);
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (m.dpi[..2].into(), 1)), 0x14);
            step(&|c| mouse(c, &|m| m.active = 2), if m.switched() { 0 } else { 0x14 });
            step(&|c| mouse(c, &|m| m.polling = 4000), 0x15);
            step(&|c| { c.bindings.insert(if m.air { "Back button" } else { SIDES[0] }.into(), "Ctrl+C".into()); }, 0x16);
            assert_eq!(link.pipe.block.borrow()[0x4c..0x53], [2, 1, 6, 0, 0, 0, 8]);
            step(&|c| { c.bindings.insert("Wheel down".into(), "Volume down".into()); }, 0x16);
            step(&|c| { c.bindings.insert("Left button".into(), "Right click".into()); c.bindings.insert("Right button".into(), "Left click".into()); }, 0x16);
            for e in m.extras().iter().filter(|e| e.id != "glass") {
                let all = match e.kind { Switch(_) | Bit(_) => 0..2, Names(_, n) => 0..n.len() as i32, Minutes(_) => 0..9, Click(_) => 0..3, Degrees(_) => -30..31 };
                let part = match e.kind { Switch(MOTION) | Bit(_) | Minutes(_) => 0x15, _ => 0x14 };
                for v in all {
                    let same = read(&link).more[e.id] == v;
                    if matches!(e.kind, Click(_)) && !same && m.air {
                        // It is kept with the button too, so both are told.
                        let old = read(&link);
                        let mut new = old.clone();
                        new.more.insert(e.id.into(), v);
                        link.apply(&old, &new).and_then(|_| link.verify(&old, &new)).unwrap();
                    } else {
                        step(&|c| { c.more.insert(e.id.into(), v); }, if same { 0 } else { part });
                    }
                }
            }
            if m.air && m.later {
                let glass = |on: i32| {
                    let old = read(&link);
                    let mut new = old.clone();
                    new.more.insert("glass".into(), on);
                    link.apply(&old, &new).and_then(|_| link.verify(&old, &new)).unwrap();
                    let b = link.pipe.block.borrow().clone();
                    (b[GLASS], b[LIFT], read(&link).more["lift"])
                };
                assert_eq!((glass(1), glass(0)), ((1, 2, -1), (0, 10, 10)));
                step(&|c| { c.more.insert("lift".into(), 3); }, 0x14);
                assert_eq!((glass(1), glass(0)), ((1, 1, -1), (0, 3, 3)));
                glass(1);
                let old = read(&link);
                let mut new = old.clone();
                new.more.insert("lift".into(), 4);
                assert_eq!(link.apply(&old, &new).unwrap_err(), GLASS_FIRST);
            }
            // What nobody knows about is as it was.
            let (now, was) = (link.pipe.block.borrow().clone(), real(0));
            assert!(now[0x0f..0x23] == was[0x0f..0x23] && now[0x5a..0x61] == was[0x5a..0x61] && now[0x70..] == was[0x70..] && now[0] == was[0] && now[2] == was[2]);
        }
        let link = fake(0x1964, false);
        let old = read(&link);
        let mut on = old.clone();
        on.more.insert("motion".into(), 1);
        link.apply(&old, &on).unwrap();
        let mut fast = on.clone();
        fast.mouse.as_mut().unwrap().polling = 8000;
        link.apply(&on, &fast).unwrap();
        link.verify(&on, &fast).unwrap();
        let now = read(&link);
        assert_eq!((now.more["motion"], now.mouse.as_ref().unwrap().polling), (0, 8000));
        assert!(link.apply(&now, &fast).is_err());
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for link in every() {
            let m = link.model().unwrap();
            let old = read(&link);
            let with = |change: &dyn Fn(&mut Config)| { let mut c = old.clone(); change(&mut c); c };
            let mouse = |change: &dyn Fn(&mut Mouse)| with(&|c| change(c.mouse.as_mut().unwrap()));
            let more = |k: &str, v: i32| with(&|c| { c.more.insert(k.into(), v); });
            let bind = |b: &str, v: &str| with(&|c| { c.bindings.insert(b.into(), v.into()); });
            let mut bad = vec![
                mouse(&|m| m.dpi = vec![]), mouse(&|m| m.dpi = vec![800; 5]), mouse(&|m| m.dpi[0] = 45000), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 801), mouse(&|m| m.polling = 1), mouse(&|m| m.lift = 1),
                with(&|c| c.mouse = None), with(&|c| c.sleep = 5), with(&|c| c.profile = 1), more("party", 1), more("snap", 2), more("motion", -1), more("left", 3), bind("Left button", "Nothing"),
                bind("Middle button", "Dance"), bind("Fifth", "F1"),
            ];
            if !m.switched() {
                bad.extend([mouse(&|m| m.active = 5), mouse(&|m| m.active = 0), more("tilt", 31), more("lift", 11), more("sleep", 9)]);
            }
            bad.iter().for_each(|b| assert!(link.apply(&old, b).is_err(), "{} {b:?}", m.name));
            let good = mouse(&|m| m.polling = 2000);
            assert!(link.apply(&good, &old).is_err() && link.verify(&old, &good).is_err());
            for (mood, says) in [(Mood::Sleeping, OFFLINE), (Mood::Mad, STRANGE)] {
                link.pipe.mood.set(mood);
                assert_eq!(link.held(&m).unwrap_err(), says);
                assert!(link.apply(&old, &good).is_err());
            }
            link.pipe.mood.set(Mood::Fine);
            // It is there again at once when it was woken up.
            link.ready.set(false);
            assert_eq!(read(&link), old);
            assert!(link.pipe.told.borrow().is_empty());
            link.pipe.mood.set(Mood::Stubborn);
            assert_eq!(link.apply(&old, &good).unwrap_err(), REFUSED);
        }
    }
}
