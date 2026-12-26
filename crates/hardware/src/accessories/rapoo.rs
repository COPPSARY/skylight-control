//! Rapoo's mice for games. Their settings are one piece of memory, read and written in parts.
//!
//! The facts come from rapoo-software-linux and mousectl (both MIT) and the notes of OpenMouse and
//! ClickSync. A VT2, VT3 Pro and VT9 Pro were tried for those. Where they disagree about a model,
//! that setting is not offered on it.
use super::*;
use compx::{ELEVEN, Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Rapoo;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The mouse does not answer. Move it, then try again.";
const VENDOR: u16 = 0x24ae;

const READ: u8 = 0xa4;
const WRITE: u8 = 0xa5;
const LEVEL: u8 = 0xaa;

/// Which profile is used. Each has its own part of the memory.
const PROFILE: u16 = 0x010c;
const FIRST: u16 = 0x0600;
const NEXT: u16 = 0x0400;
/// Places within a profile.
const RATE: u16 = 0x280;
const SENSOR: u16 = 0x284;
const ACROSS: u16 = 0x288;
const ACTIVE: u16 = 0x298;
const TIMING: u16 = 0x2c0;
const ANGLE: u16 = 0x2c4;
const DOWN: u16 = 0x2c8;
const PARTS: [(u16, u8); 7] = [(RATE, 4), (SENSOR, 4), (ACROSS, 16), (ACTIVE, 4), (TIMING, 4), (ANGLE, 4), (DOWN, 16)];
const BUTTONS: [(u16, &str); 5] = [(0, "Left button"), (8, "Right button"), (4, "Middle button"), (20, "Forward button"), (24, "Back button")];
/// How many stages there are.
const COUNT: usize = 14;
const STAGES: usize = 7;
const DPI: [u32; 3] = [50, 26_000, 50];
const RATES: [(u8, u16); 7] = [(8, 125), (4, 250), (2, 500), (1, 1000), (0x84, 2000), (0x82, 4000), (0x81, 8000)];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Model {
    name: &'static str,
    sensor: &'static str,
    air: bool,
    /// Whether it works without a cable at all.
    cell: bool,
}
fn library(product: u16) -> Option<Model> {
    include_str!("../../data/rapoo.txt").lines().skip(1).find_map(|l| {
        let mut parts = l.splitn(4, ' ');
        let [cable, air] = [(); 2].map(|_| u16::from_str_radix(parts.next()?, 16).ok());
        let (cable, air) = (cable?, air?);
        let sensor = parts.next()?;
        (product == cable || product == air && air > 0).then_some(Model { name: parts.next()?, sensor, air: product == air, cell: air > 0 })
    })
}

#[derive(Clone, Copy)]
enum How {
    Names(Names),
    /// On while this bit is not set.
    Unset(u8),
    Number([i32; 3], &'static str),
}
struct Extra { at: (u16, usize), id: &'static str, name: &'static str, note: &'static str, how: How }
const PRESS: Extra = Extra { at: (TIMING, 0), id: "press", name: "Click delay", note: "", how: How::Number([0, 16, 1], " ms") };
const RELEASE: Extra = Extra { at: (TIMING, 1), id: "release", name: "Release delay", note: "", how: How::Number([0, 16, 1], " ms") };
/// The older ones only know these.
const DELAYS: How = How::Names(&[(1, "1 ms"), (2, "2 ms"), (4, "4 ms"), (8, "8 ms"), (16, "16 ms"), (24, "24 ms"), (32, "32 ms")]);
const NAPS: Names = &[(2, "2 min"), (5, "5 min"), (10, "10 min"), (20, "20 min"), (30, "30 min"), (60, "1 h")];

type Sheet = BTreeMap<u16, Vec<u8>>;
impl Extra {
    fn number(&self, s: &Sheet) -> Option<i32> {
        let b = *s.get(&self.at.0)?.get(self.at.1)?;
        Some(match self.how {
            How::Names(names) => names.iter().position(|n| n.0 == b).map_or(-1, |i| i as i32),
            How::Unset(bit) => (b & bit == 0).into(),
            How::Number([least, ..], _) if least < 0 => (b as i8).into(),
            How::Number(..) => b.into(),
        })
    }
    fn write(&self, s: &mut Sheet, n: i32) -> Result<()> {
        let b = s.get_mut(&self.at.0).and_then(|p| p.get_mut(self.at.1)).ok_or(INVALID)?;
        *b = match self.how {
            How::Names(names) => usize::try_from(n).ok().and_then(|n| names.get(n)).ok_or(INVALID)?.0,
            How::Unset(bit) if n == 0 => *b | bit,
            How::Unset(bit) if n == 1 => *b & !bit,
            How::Number([least, most, _], _) if (least..=most).contains(&n) => n as u8,
            _ => return Err(INVALID.into()),
        };
        Ok(())
    }
}

const OWN: [([u8; 4], &str); 7] = [
    ([3, 0, 1, 0], CLICKS[0]), ([3, 0, 2, 0], CLICKS[1]), ([3, 0, 4, 0], CLICKS[2]), ([3, 0, 8, 0], CLICKS[3]), ([3, 0, 16, 0], CLICKS[4]), ([8, 0, 3, 0], "DPI switch"),
    ([3, 0, 7, 0], "Nothing"),
];
const MEDIA: [([u8; 4], &str); 7] = [
    ([4, 0, 0, 0xcd], "Play / pause"), ([4, 0, 0, 0xe2], "Mute"), ([4, 0, 0, 0xe9], "Volume up"), ([4, 0, 0, 0xea], "Volume down"), ([4, 0, 0, 0xb5], "Next track"),
    ([4, 0, 0, 0xb6], "Previous track"), ([4, 0, 0, 0xb7], "Stop"),
];
fn does(b: [u8; 4]) -> String {
    let known = match b {
        [0, 0, key, 0] => Some(via::name(key.into(), 0)),
        [2, key, held, 0] => Some(via::name(u16::from_be_bytes([held, key]), 0)),
        _ => OWN.iter().chain(&MEDIA).find(|o| o.0 == b).map(|o| o.1.into()),
    };
    known.filter(|n| code(n) == Some(b)).unwrap_or_else(|| format!("Other {:08X}", u32::from_be_bytes(b)))
}
fn code(name: &str) -> Option<[u8; 4]> {
    let own = OWN.iter().chain(&MEDIA).find(|o| o.1 == name).map(|o| o.0);
    own.or_else(|| match via::code(name, 0)?.to_be_bytes() {
        [0, key @ 4..=0xa4] => Some([0, 0, key, 0]),
        [held @ 1..=15, key @ 4..=0xa4] => Some([2, key, held, 0]),
        _ => None,
    })
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    grouped(OWN.iter().map(|o| o.1.into()).collect(), MEDIA.iter().map(|o| o.1.into()).collect(), |n| code(n).is_some())
}

impl Model {
    fn old(&self) -> bool {
        self.sensor == "old"
    }
    fn extras(&self) -> Vec<Extra> {
        let mut all = vec![];
        let new = matches!(self.sensor, "3950U" | "3955U");
        if new {
            all.push(Extra { at: (SENSOR, 0), id: "lift", name: "Lift-off distance", note: "How high it can be lifted and still move the pointer.", how: How::Names(ELEVEN) });
        }
        all.extend([
            Extra { at: (SENSOR, 1), id: "motion", name: "Motion sync", note: "Measures in step with its reports.", how: How::Names(SWITCH) },
            Extra { at: (TIMING, 3), id: "snap", name: "Angle snapping", note: "Straightens lines that are almost straight.", how: How::Unset(1) },
            Extra { at: (TIMING, 3), id: "ripple", name: "Ripple control", note: "Smooths small waves at a high DPI.", how: How::Unset(2) },
        ]);
        if new {
            all.push(Extra { at: (ANGLE, 1), id: "glass", name: "Glass mode", note: "For a pad or table made of glass.", how: How::Names(SWITCH) });
        }
        if !self.old() {
            all.push(Extra { at: (ANGLE, 0), id: "angle", name: "Sensor angle", note: "Turns the direction to how you hold it.", how: How::Number([-30, 30, 1], "°") });
        }
        if self.cell {
            all.push(Extra { at: (TIMING, 2), id: "sleep", name: "Sleeps after", note: "", how: How::Names(NAPS) });
        }
        all.extend([PRESS, RELEASE].map(|e| if self.old() { Extra { how: DELAYS, ..e } } else { e }));
        all
    }
    fn rates(&self) -> Vec<u16> {
        // The sources do not agree about more on the smallest one.
        let most = if self.old() { 4000 } else if self.name == "VT0" { 1000 } else { 8000 };
        RATES.iter().map(|r| r.1).filter(|r| *r <= most).collect()
    }
    /// The older ones keep one for the receiver and one for the cable.
    fn rate(&self) -> usize {
        if self.old() && !self.air { 2 } else { 0 }
    }
    fn parts(&self) -> Vec<(u16, u8)> {
        let buttons = BUTTONS.iter().filter(|_| !self.old()).map(|b| (b.0, 4));
        PARTS.into_iter().chain(buttons).collect()
    }
    fn config(&self, profile: u8, s: &Sheet) -> Result<Config> {
        let polling = RATES.iter().find(|r| r.0 == s[&RATE][self.rate()]).ok_or(STRANGE)?.1;
        let (count, active) = (s[&ACROSS][COUNT] as usize + 1, s[&ACTIVE][0] as usize + 1);
        let dpi: Vec<u32> = s[&ACROSS].chunks(2).take(count.min(STAGES)).map(|b| u16::from_le_bytes([b[0], b[1]]).into()).collect();
        if count > STAGES || active > count || dpi.iter().any(|d| !(10..=60_000).contains(d)) {
            return Err(STRANGE.into());
        }
        let bindings: BTreeMap<_, _> = BUTTONS.iter().filter_map(|(at, name)| Some((name.to_string(), does(s.get(at)?[..].try_into().ok()?)))).collect();
        // Without any click it is kept in another way than known.
        let bindings = if bindings.values().any(|v| v == CLICKS[0]) { bindings } else { BTreeMap::new() };
        let more = self.extras().iter().filter_map(|e| Some((e.id.into(), e.number(s)?))).collect();
        let mouse = Mouse { dpi, active: active as u8, polling, lift: 0, snapping: false };
        Ok(Config { profile, mouse: Some(mouse), bindings, more, ..Default::default() })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Sheet> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: new.mouse.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let mut ok = same == *new && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys());
        ok &= b.lift == 0 && !b.snapping && (a.polling == b.polling || self.rates().contains(&b.polling));
        ok &= (1..=STAGES).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&(b.active as usize));
        ok &= b.dpi.iter().all(|d| a.dpi.contains(d) || (DPI[0]..=DPI[1]).contains(d) && d.is_multiple_of(DPI[2]));
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let mut out = s.clone();
        if a.polling != b.polling {
            out.get_mut(&RATE).ok_or(INVALID)?[self.rate()] = RATES.iter().find(|r| r.1 == b.polling).ok_or(INVALID)?.0;
        }
        for (i, dpi) in b.dpi.iter().enumerate().filter(|(i, d)| a.dpi.get(*i) != Some(*d)) {
            for part in [ACROSS, DOWN] {
                out.get_mut(&part).ok_or(INVALID)?[2 * i..][..2].copy_from_slice(&(*dpi as u16).to_le_bytes());
            }
        }
        out.get_mut(&ACROSS).ok_or(INVALID)?[COUNT] = b.dpi.len() as u8 - 1;
        out.get_mut(&ACTIVE).ok_or(INVALID)?[0] = b.active - 1;
        for e in self.extras().iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            e.write(&mut out, *new.more.get(e.id).ok_or(INVALID)?)?;
        }
        for (at, name) in BUTTONS {
            if let Some(to) = new.bindings.get(name).filter(|v| old.bindings.get(name) != Some(*v)) {
                out.insert(at, code(to).ok_or(INVALID)?.to_vec());
            }
        }
        Ok(out)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let capabilities = [(self.cell, "battery"), (true, "dpi"), (true, "polling"), (!self.old(), "buttons"), (true, "more")];
        let choice = |e: &Extra| {
            let (names, range, unit) = match e.how {
                How::Names(n) => (n.iter().map(|n| n.1).collect(), [0; 3], ""),
                How::Unset(_) => (SWITCH.iter().map(|n| n.1).collect(), [0; 3], ""),
                How::Number(range, unit) => (vec![], range, unit),
            };
            Choice { id: e.id, name: e.name, note: e.note, names, range, unit }
        };
        Device {
            id, model: format!("Rapoo {}", self.name), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None,
            charging: false, capabilities: capabilities.into_iter().filter(|c| c.0).map(|c| c.1).collect(),
            limits: Limits {
                dpi: DPI, stages: (1..=STAGES as u8).collect(), rates: self.rates(), buttons: BUTTONS.iter().filter(|_| !self.old()).map(|b| b.1.into()).collect(),
                actions: if self.old() { vec![] } else { choices() }, more: self.extras().iter().map(choice).collect(), ..Default::default()
            },
            profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

trait Pipe {
    fn send(&self, frame: &[u8]) -> Result<()>;
    /// Its last answer, from the byte that says whether it is done.
    fn look(&self) -> Result<Vec<u8>>;
    fn pause(&self, ms: u64);
    /// How full, which the newer ones tell on their own every few seconds.
    fn level(&self) -> Option<u8>;
}
struct Link<P> {
    pipe: P,
    model: Model,
}
impl<P: Pipe> Link<P> {
    fn say(&self, what: u8, at: u16, size: u8, data: &[u8]) -> Result<Vec<u8>> {
        let [low, high] = at.to_le_bytes();
        let frame = [&[if self.model.air { 0xa5 } else { 0xff }, what, size, low, high, 0, 0], data].concat();
        let (old, mut answer) = (self.model.old(), None);
        for _ in 0..if old { 5 } else { 2 } {
            self.pipe.pause(if old { 50 } else { 12 });
            self.pipe.send(&frame)?;
            // The older ones show the last answer until they start with this one, and lose many.
            let mut busy = !old;
            for n in 0..if old { 150 } else { 40 } {
                self.pipe.pause(if old { 4 } else if n == 0 { 12 } else { 25 });
                match self.pipe.look() {
                    Ok(b) if b.first() == Some(&1) => {
                        if busy || (what == LEVEL && b.get(1).is_some_and(|b| *b > 0)) {
                            answer = Some(b);
                            break;
                        }
                        if n >= 30 {
                            break;
                        }
                    }
                    _ => busy = true,
                }
            }
            if answer.is_some() {
                break;
            }
        }
        answer.ok_or_else(|| ASLEEP.into())
    }
    /// Counts once it is the same twice, as it may still be the answer from before.
    fn read(&self, at: u16, size: u8) -> Result<Vec<u8>> {
        let mut last = None;
        for _ in 0..6 {
            let b = self.say(READ, at, size, &[])?;
            // Not zero if it is about the battery.
            let b = b.get(4..4 + size as usize).filter(|_| !self.model.old() || b[1] == 0).map(<[u8]>::to_vec);
            if b.is_some() && b == last {
                return Ok(b.unwrap_or_default());
            }
            last = b;
        }
        Err(STRANGE.into())
    }
    fn profile(&self) -> Result<u8> {
        // Only one is known on the older ones.
        let profile = if self.model.old() { 0 } else { self.read(PROFILE, 1)?[0] };
        if profile < 8 { Ok(profile) } else { Err(STRANGE.into()) }
    }
    fn sheet(&self) -> Result<(u8, Sheet)> {
        let profile = self.profile()?;
        let base = FIRST + NEXT * u16::from(profile);
        let sheet = self.model.parts().into_iter().map(|(at, size)| Ok((at, self.read(base + at, size)?))).collect::<Result<_>>()?;
        Ok((profile, sheet))
    }
    fn config(&self) -> Result<Config> {
        let (profile, sheet) = self.sheet()?;
        self.model.config(profile, &sheet)
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let (profile, sheet) = self.sheet()?;
        if self.model.config(profile, &sheet)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let edited = self.model.edit(&sheet, old, new)?;
        let base = FIRST + NEXT * u16::from(profile);
        let mut changed: Vec<_> = edited.iter().filter(|(at, b)| sheet[*at] != **b).collect();
        // The stage in use is always one that there is.
        let fewer = edited[&ACROSS][COUNT] < sheet[&ACROSS][COUNT];
        changed.sort_by_key(|(at, _)| (**at != ACTIVE) == fewer);
        for (at, b) in changed {
            let differs = |i: &usize| sheet[at][*i] != b[*i];
            // The older ones are told whole parts, as by their own program.
            let (from, to) = if self.model.old() { (0, b.len()) } else { ((0..b.len()).find(differs).unwrap_or(0), (0..b.len()).rfind(differs).map_or(b.len(), |i| i + 1)) };
            let (place, data) = (base + at + from as u16, &b[from..to]);
            let mut arrived = false;
            for _ in 0..3 {
                self.say(WRITE, place, data.len() as u8, data)?;
                arrived = self.read(place, data.len() as u8)? == data;
                if arrived {
                    break;
                }
            }
            if !arrived {
                return Err("The mouse did not take it. Try again.".into());
            }
        }
        Ok(())
    }
    /// The last one it told is enough for a while, as waiting for the next takes seconds.
    fn battery(&self, last: Option<u8>) -> Result<(Option<u8>, bool)> {
        // Shows that it is there, and that what comes next is no old answer.
        if !self.model.old() {
            self.read(PROFILE, 1)?;
            let level = if self.model.cell { last.or_else(|| self.pipe.level()) } else { None };
            return Ok((level, self.model.cell && !self.model.air));
        }
        self.read(FIRST + RATE, 4)?;
        let b = self.say(LEVEL, 0, 0, &[])?;
        Ok(match b[..] {
            [_, state @ 1..=2, level @ 0..=100, ..] => (Some(level), state == 2),
            _ => (None, false),
        })
    }
}

struct Wire {
    device: HidDevice,
    old: bool,
}
impl Pipe for Wire {
    fn send(&self, frame: &[u8]) -> Result<()> {
        // It is filled up with zeros to the length that it has to have.
        self.device.write(&[&[if self.old { 0xba } else { 6 }], frame].concat()).map(|_| ()).map_err(|_| OFFLINE.into())
    }
    fn look(&self) -> Result<Vec<u8>> {
        let mut b = if self.old {
            let mut b = vec![0; 33];
            b[0] = 0xba;
            let n = self.device.get_input_report(&mut b).map_err(|_| OFFLINE)?;
            b.truncate(n);
            b
        } else {
            self.device.get(8)?
        };
        // Its number is there or not, and is none of the first bytes it may have.
        if matches!(b.first(), Some(8 | 0xba)) {
            b.remove(0);
        }
        Ok(b)
    }
    fn pause(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn level(&self) -> Option<u8> {
        let until = Instant::now() + Duration::from_millis(3600);
        let mut b = [0; 65];
        loop {
            let left = until.checked_duration_since(Instant::now())?.as_millis() as i32;
            if self.device.read_timeout(&mut b, left).ok()? > 8 && b[0] == 7 {
                return Some(b[8]).filter(|l| (1..=100).contains(l));
            }
        }
    }
}
/// The last level that each told, and when.
static LEVELS: LazyLock<Mutex<HashMap<CString, (Instant, u8)>>> = LazyLock::new(Mutex::default);

fn model(d: &DeviceInfo) -> Option<Model> {
    let m = library(d.product_id()).filter(|_| d.vendor_id() == VENDOR)?;
    ((d.usage_page(), d.usage()) == (0xff00, if m.old() { 0x0e } else { 2 })).then_some(m)
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    model(d).is_some_and(|m| m.air)
}
fn open(t: &Target) -> Result<Link<Wire>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    let model = model(d).ok_or(OFFLINE)?;
    let device = d.open_device(&api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?;
    Ok(Link { pipe: Wire { device, old: model.old() }, model })
}

impl Provider for Rapoo {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found = vec![];
        for (d, m) in api.device_list().filter_map(|d| Some((d, model(d)?))) {
            if if m.old() { !outputs(d).contains(&0xba) } else { !outputs(d).contains(&6) || !reports(d).contains(&8) } {
                continue;
            }
            let id = named("rapoo", d);
            let device = m.device(id.clone(), d.release_number());
            found.push(Target { device, path: d.path().into(), physical: id, report: 8, receiver: m.air.then(|| d.path().into()), provider: self });
        }
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let last = LEVELS.lock().unwrap().get(&t.path).filter(|l| l.0.elapsed() < Duration::from_secs(600)).map(|l| l.1);
        let now = open(t)?.battery(last)?;
        if let (Some(level), None) = (now.0, last) {
            LEVELS.lock().unwrap().insert(t.path.clone(), (Instant::now(), level));
        }
        Ok(now)
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        open(t)?.config()
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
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

    struct Fake {
        memory: RefCell<Vec<u8>>,
        old: bool,
        air: bool,
        awake: Cell<bool>,
        answer: RefCell<Vec<u8>>,
        /// How often it still says that it is busy, and what comes then.
        coming: RefCell<Option<(u8, Vec<u8>)>>,
        turn: Cell<u32>,
        told: RefCell<Vec<(u16, Vec<u8>)>>,
        /// Milliseconds.
        now: Cell<u64>,
    }
    fn fake(product: u16) -> Link<Fake> {
        let model = library(product).unwrap();
        let mut memory = vec![0xee; 0x2600];
        memory[PROFILE as usize] = 2;
        let base = if model.old() { 0 } else { 2 * NEXT } + FIRST;
        let mut put = |at: u16, b: &[u8]| memory[(base + at) as usize..][..b.len()].copy_from_slice(b);
        // As real ones answered.
        let dpi = [0x90, 1, 0x20, 3, 0xb0, 4, 0x40, 6, 0x80, 0x0c, 0, 0x19, 0x90, 0x65, 2, 0];
        put(RATE, &[0x82, 0, 1, 0xff]);
        put(SENSOR, &[1, 1, 1, 0]);
        put(ACROSS, &dpi);
        put(DOWN, &dpi);
        put(ACTIVE, &[1, 0, 2, 1]);
        put(TIMING, &[8, 8, 10, 3]);
        put(ANGLE, &[0, 0, 1, 0]);
        for ((at, _), click) in BUTTONS.iter().zip([1, 2, 4, 16, 8]) {
            put(*at, &[3, 0, click, 0]);
        }
        let pipe = Fake {
            memory: memory.into(), old: model.old(), air: model.air, awake: true.into(), answer: vec![1, 0, 0, 0, 9, 9, 9, 9].into(), coming: None.into(), turn: 0.into(),
            told: vec![].into(), now: 0.into(),
        };
        Link { pipe, model }
    }
    impl Pipe for Fake {
        fn send(&self, b: &[u8]) -> Result<()> {
            assert!(b.len() <= 31 && b[0] == if self.air { 0xa5 } else { 0xff } && b[5..7] == [0, 0]);
            self.turn.set(self.turn.get() + 1);
            // Two of five get lost on the older ones.
            if !self.awake.get() || self.old && matches!(self.turn.get() % 5, 1 | 3) {
                return Ok(());
            }
            let (at, size) = (u16::from_le_bytes([b[3], b[4]]) as usize, b[2] as usize);
            let mut memory = self.memory.borrow_mut();
            let mut a = vec![1, 0, 0, 0];
            match b[1] {
                READ => {
                    // The older ones know only whole parts.
                    assert!(!self.old || PARTS.contains(&((at as u16) - FIRST, size as u8)) && b.len() == 7);
                    a.extend(&memory[at..at + size]);
                }
                WRITE => {
                    assert_eq!(b.len(), 7 + size);
                    memory[at..at + size].copy_from_slice(&b[7..]);
                    self.told.borrow_mut().push((at as u16, b[7..].to_vec()));
                }
                _ => {
                    assert!(self.old && b[1] == LEVEL);
                    a = vec![1, 2, 98, 0];
                }
            }
            a.resize(32, 0);
            // Now and then it is done, but shows the last answer once more.
            if self.old && self.turn.get().is_multiple_of(17) {
                a = self.answer.borrow().clone();
            }
            *self.coming.borrow_mut() = Some((2, a));
            Ok(())
        }
        fn look(&self) -> Result<Vec<u8>> {
            let mut coming = self.coming.borrow_mut();
            Ok(match &mut *coming {
                Some((0, a)) => {
                    let a = std::mem::take(a);
                    *coming = None;
                    self.answer.replace(a.clone());
                    a
                }
                Some((left, _)) => {
                    *left -= 1;
                    vec![2; 32]
                }
                None if self.awake.get() || self.old => self.answer.borrow().clone(),
                None => vec![2; 32],
            })
        }
        fn pause(&self, ms: u64) {
            self.now.set(self.now.get() + ms);
        }
        fn level(&self) -> Option<u8> {
            Some(77)
        }
    }

    #[test]
    fn it_reads_what_real_ones_say() {
        for (product, polling) in [(0x1422, 4000), (0x4622, 4000), (0x14a1, 4000), (0x1205, 4000), (0x4405, 1000), (0x1231, 4000)] {
            let link = fake(product);
            let c = link.config().unwrap();
            let mouse = c.mouse.clone().unwrap();
            assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![400, 800, 1200], 2, polling), "{product:x}");
            assert_eq!((c.more["snap"], c.more["ripple"], c.more["motion"], c.more["sleep"]), (0, 0, 1, 2));
            assert_eq!(c.more["press"], if link.model.old() { 3 } else { 8 });
            assert_eq!((c.more.contains_key("lift"), c.more.contains_key("glass"), c.more.contains_key("angle")), (product == 0x14a1, product == 0x14a1, !link.model.old()));
            let device = link.model.device("x".into(), 1);
            assert_eq!(device.limits.buttons.len(), c.bindings.len());
            assert!(link.model.old() || c.bindings["Forward button"] == "Forward" && c.bindings["Middle button"] == "Middle click" && c.profile == 2);
            assert!(device.limits.more.iter().map(|m| m.id).all(|id| c.more.contains_key(id)) && device.limits.more.len() == c.more.len());
            assert!(link.pipe.told.borrow().is_empty());
            // Short enough to be done every now and then.
            assert!(link.pipe.now.get() < 9000, "{}", link.pipe.now.get());
        }
        assert_eq!(fake(0x1205).battery(None).unwrap(), (Some(98), true));
        assert_eq!((fake(0x1422).battery(None).unwrap(), fake(0x4622).battery(Some(50)).unwrap()), ((Some(77), false), (Some(50), true)));
        assert_eq!(fake(0x4631).battery(None).unwrap(), (None, false));
        assert!(!fake(0x4631).model.device("x".into(), 1).capabilities.contains(&"battery"));
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for product in [0x1422, 0x4622, 0x14a5, 0x1205, 0x4431] {
            let link = fake(product);
            let base = FIRST + if link.model.old() { 0 } else { 2 * NEXT };
            let step = |change: &dyn Fn(&mut Config), told: &[(u16, &[u8])]| {
                let old = link.config().unwrap();
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                let before = link.pipe.memory.borrow().clone();
                link.apply(&old, &new).unwrap();
                assert_eq!(link.config().unwrap(), new);
                if !link.model.old() {
                    let told: Vec<_> = told.iter().map(|(at, b)| (base + at, b.to_vec())).collect();
                    assert_eq!(*link.pipe.told.borrow(), told);
                }
                // Nothing else than that is different.
                let after = link.pipe.memory.borrow();
                let meant = |i: usize| told.iter().any(|(at, b)| (*at as usize..*at as usize + b.len()).contains(&i.wrapping_sub(base as usize)));
                assert!((0..after.len()).all(|i| before[i] == after[i] || meant(i)));
            };
            step(&|_| {}, &[]);
            let place = if product == 0x4431 { RATE + 2 } else { RATE };
            step(&|c| c.mouse.as_mut().unwrap().polling = 500, &[(place, &[2])]);
            step(&|c| c.mouse.as_mut().unwrap().dpi[1] = 850, &[(ACROSS + 2, &[0x52]), (DOWN + 2, &[0x52])]);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.truncate(1); m.active = 1; }, &[(ACTIVE, &[0]), (ACROSS + 14, &[0])]);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.push(26_000); m.active = 2; }, &[(ACROSS + 2, &[0x90, 0x65, 0xb0, 4, 0x40, 6, 0x80, 0x0c, 0, 0x19, 0x90, 0x65, 1]), (DOWN + 2, &[0x90, 0x65]), (ACTIVE, &[1])]);
            step(&|c| { c.more.insert("snap".into(), 1); }, &[(TIMING + 3, &[2])]);
            step(&|c| { c.more.insert("sleep".into(), 5); c.more.insert("ripple".into(), 1); }, &[(TIMING + 2, &[60, 0])]);
            if !link.model.old() {
                step(&|c| { c.more.insert("angle".into(), -7); }, &[(ANGLE, &[0xf9])]);
                step(&|c| { c.bindings.insert("Back button".into(), "Ctrl+C".into()); }, &[(24, &[2, 6, 1])]);
            }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for product in [0x1422, 0x1205] {
            let link = fake(product);
            let old = link.config().unwrap();
            link.pipe.awake.set(false);
            assert_eq!(link.config().unwrap_err(), ASLEEP);
            assert!(link.battery(None).is_err() && link.apply(&old, &old).is_err());
            link.pipe.awake.set(true);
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
            let bound = |name: &str, to: &str| {
                let mut c = old.clone();
                c.bindings.insert(name.into(), to.into());
                c
            };
            for wrong in [
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 8]), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 26_050), mouse(&|m| m.dpi[0] = 410), mouse(&|m| m.active = 0),
                mouse(&|m| m.active = 4), mouse(&|m| m.polling = 3000), mouse(&|m| m.snapping = true), more("sleep", 6), more("snap", 2), more("press", 17), more("motion", -1),
                more("party", 1), bound("Left button", "Nothing"), bound("Back button", "Other 0A000000"), bound("DPI button", "Back"), Config { profile: 5, ..old.clone() },
                Config { mouse: None, ..old.clone() }, Config { sleep: 3, ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{wrong:?}");
            }
            assert!(link.pipe.told.borrow().is_empty());
            // Changed on the mouse meanwhile.
            let base = old.profile as usize * NEXT as usize + FIRST as usize;
            link.pipe.memory.borrow_mut()[base + ACTIVE as usize] = 2;
            assert!(link.apply(&old, &more("snap", 1)).is_err() && link.pipe.told.borrow().is_empty());
            link.pipe.memory.borrow_mut()[base + ACTIVE as usize] = 3;
            assert_eq!(link.config().unwrap_err(), STRANGE);
        }
        assert!(library(0).is_none() && library(0x464f).is_none());
        assert_eq!((library(0x4610).unwrap().rates().len(), library(0x1205).unwrap().rates().len()), (4, 6));
    }

    #[test]
    fn every_model_is_there_once() {
        let mut seen = std::collections::BTreeSet::new();
        for l in include_str!("../../data/rapoo.txt").lines().skip(1) {
            for id in l.split(' ').take(2).map(|p| u16::from_str_radix(p, 16).unwrap()).filter(|p| *p > 0) {
                assert!(seen.insert(id), "{l}");
                assert!(l.ends_with(library(id).unwrap().name));
            }
        }
        assert!(seen.len() > 140);
        for n in choices().into_iter().flat_map(|g| g.1) {
            assert_eq!(does(code(&n).unwrap()), n);
        }
        assert_eq!((does([2, 6, 1, 0]).as_str(), does([2, 7, 8, 0]).as_str(), does([0, 0, 4, 0]).as_str()), ("Ctrl+C", "Other 02070800", "A"));
    }
}
