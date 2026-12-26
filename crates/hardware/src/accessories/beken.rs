//! Mice with a Beken chip, which Attack Shark, Delux, VortexSeries and others sell.
//!
//! They tell on their own what they are and how full, so nobody has to ask for that. Their
//! settings are another matter: each has to be asked for first, and a receiver that is asked or
//! told something too quickly stops moving the pointer until it is plugged in again. So they are
//! read once, with long pauses, and then remembered for as long as it stays plugged in.
//!
//! The facts come from attack-shark-x11-driver, ATKsoft, mousectl and Cheddar (all MIT) and the
//! notes of OpenMouse, some of which were taken from real ones on Windows.
use super::*;
use compx::{LOW_HIGH, Names, SWITCH};
use hidapi::{DeviceInfo, HidApi};
use std::sync::Condvar;

pub struct Beken;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The mouse is asleep. Move it, then try again.";
const VENDOR: u16 = 0x1d57;
const RECEIVERS: [u16; 3] = [0xfa60, 0xfa62, 0xfa65];
const CABLES: [u16; 7] = [0xfa55, 0xfa61, 0xfa71, 0x211b, 0x2126, 0x2155, 0x2015];

const DPI: u8 = 4;
const LIGHT: u8 = 5;
const RATE: u8 = 6;
const BUTTONS: u8 = 8;
const PROFILE: u8 = 12;
const ASK: u8 = 0xa0;
/// How long each is, and how long over a cable. One more number would start an update, so
/// nothing else is ever asked for.
const LENGTHS: [(u8, u8, u8); 5] = [(DPI, 56, 52), (LIGHT, 15, 13), (RATE, 9, 9), (BUTTONS, 59, 59), (PROFILE, 10, 6)];
fn length(report: u8, air: bool) -> usize {
    LENGTHS.iter().find(|l| l.0 == report).map_or(8, |l| if air { l.1 } else { l.2 }).into()
}

/// What is known well enough to be changed.
struct Spec {
    /// Each stage as it is, instead of the place in a table.
    plain: bool,
    dpi: bool,
    light: bool,
    /// Its places, in the order they are written.
    buttons: &'static [(u8, &'static str)],
    /// Report, byte and which half of it.
    extras: &'static [Extra],
}
struct Extra { at: (u8, usize, Part), id: &'static str, name: &'static str, note: &'static str, names: Names }
#[derive(Clone, Copy, PartialEq)]
enum Part {
    High,
    Low,
    All,
}
const SNAP: (&str, &str) = ("Angle snapping", "Straightens lines that are almost straight.");
const RIPPLE: (&str, &str) = ("Ripple control", "Smooths small waves at a high DPI.");
const NAPS: Names = &[(1, "30 s"), (2, "1 min"), (4, "2 min"), (10, "5 min"), (20, "10 min"), (60, "30 min")];
const SLEEP: Extra = Extra { at: (LIGHT, 9, Part::All), id: "sleep", name: "Sleeps after", note: "", names: NAPS };
/// Counted in two milliseconds.
const DEBOUNCE: Extra = Extra { at: (LIGHT, 10, Part::All), id: "debounce", name: "Click delay", note: "", names: &[] };
const DELAY: [i32; 3] = [4, 50, 2];

const FIVE: [(u8, &str); 6] = [(0, "Left"), (1, "Right"), (2, "Middle"), (6, "Forward"), (7, "Back"), (5, "DPI")];
const X11: Spec = Spec {
    plain: false, dpi: true, light: true, buttons: &FIVE,
    extras: &[
        Extra { at: (DPI, 3, Part::Low), id: "snap", name: SNAP.0, note: SNAP.1, names: SWITCH },
        Extra { at: (DPI, 4, Part::Low), id: "ripple", name: RIPPLE.0, note: RIPPLE.1, names: SWITCH }, SLEEP, DEBOUNCE,
    ],
};
/// Nobody has checked how this one writes its DPI.
const X6: Spec = Spec { plain: false, dpi: false, light: true, buttons: &[FIVE[0], FIVE[1], FIVE[2], FIVE[3], FIVE[4]], extras: &[SLEEP, DEBOUNCE] };
const F3: Spec = Spec {
    plain: true, dpi: true, light: false, buttons: &[(0, "Left"), (1, "Right"), (2, "Middle"), (7, "Forward"), (6, "Back")],
    extras: &[
        // It counts from 0, the others do from 1.
        Extra { at: (DPI, 3, Part::High), id: "lift", name: "Lift-off distance", note: "How high it can be lifted and still move the pointer.", names: &[(0, LOW_HIGH[0].1), (1, LOW_HIGH[1].1)] },
        Extra { at: (DPI, 4, Part::Low), id: "motion", name: "Motion sync", note: "Measures in step with its reports.", names: SWITCH },
        Extra { at: (DPI, 4, Part::High), id: "snap", name: SNAP.0, note: SNAP.1, names: SWITCH },
        Extra { at: (DPI, 3, Part::Low), id: "ripple", name: RIPPLE.0, note: RIPPLE.1, names: SWITCH }, SLEEP, DEBOUNCE,
    ],
};
fn spec(model: u8) -> Option<&'static Spec> {
    match model {
        0x55 => Some(&X11),
        0x85 => Some(&X6),
        0xbc => Some(&F3),
        _ => None,
    }
}
fn called(model: u8) -> &'static str {
    let key = format!("{model:02x} ");
    include_str!("../../data/beken.txt").lines().find_map(|l| l.strip_prefix(&key)).unwrap_or("Wireless gaming mouse")
}
/// Most tell their battery in percent, one in tenths. Of the rest, only what can be no tenths is taken.
fn percent(model: u8, value: u8) -> Option<u8> {
    match (model, value) {
        (0x10, 0..=10) => Some(value * 10),
        (_, 11..=100) | (0x02 | 0x06 | 0x08 | 0x20 | 0x24 | 0x4e | 0x55 | 0xbc | 0xe5, 0..=10) => Some(value),
        _ => None,
    }
}

impl Extra {
    fn raw(&self, frame: &[u8]) -> u8 {
        let b = frame[self.at.1];
        match self.at.2 {
            Part::High => b >> 4,
            Part::Low => b & 15,
            Part::All => b,
        }
    }
    fn number(&self, raw: u8) -> i32 {
        if self.names.is_empty() { 2 * i32::from(raw) } else { self.names.iter().position(|n| n.0 == raw).map_or(-1, |i| i as i32) }
    }
    fn write(&self, frame: &mut [u8], n: i32) -> Result<()> {
        let raw = if self.names.is_empty() {
            ((DELAY[0]..=DELAY[1]).contains(&n) && n % 2 == 0).then_some((n / 2) as u8)
        } else {
            usize::try_from(n).ok().and_then(|n| self.names.get(n)).map(|n| n.0)
        }
        .ok_or(INVALID)?;
        let b = &mut frame[self.at.1];
        *b = match self.at.2 {
            Part::High => raw << 4 | *b & 15,
            Part::Low => *b & 0xf0 | raw,
            Part::All => raw,
        };
        Ok(())
    }
}

/// Where the sum of each is, and what it counts.
fn sum(report: u8) -> Option<(usize, std::ops::Range<usize>)> {
    match report {
        DPI => Some((50, 3..50)),
        LIGHT => Some((11, 3..11)),
        BUTTONS => Some((57, 3..57)),
        _ => None,
    }
}
fn seal(f: &mut [u8]) {
    if let Some((at, what)) = sum(f[0]) {
        let total = f[what].iter().map(|b| u16::from(*b)).sum::<u16>().to_be_bytes();
        f[at..at + 2].copy_from_slice(&total);
    }
}
/// What came back, if it is really that. Some say two more than they are long.
fn fits(report: u8, b: &[u8]) -> bool {
    let size = length(report, true) as u8;
    if b.len() < length(report, false) || b[0] != report || !(b[1] == size || b[1] == size + 2) {
        return false;
    }
    match report {
        RATE => b[3] ^ b[4] == 0xff,
        PROFILE => b[2] ^ b[3] == 0xff && (1..=5).contains(&b[2]),
        _ => {
            let mut again = b.to_vec();
            seal(&mut again);
            again == b
        }
    }
}

const STAGES: usize = 6;
impl Spec {
    /// The lowest, the highest and one step.
    fn limits(&self) -> [u32; 3] {
        [50, if self.plain { 40_000 } else { 22_000 }, 50]
    }
    /// Two bytes and whether it counts double.
    fn raw(&self, dpi: u32) -> (u8, u8, bool) {
        if self.plain {
            let double = dpi > 26_000;
            let [low, high, ..] = ((dpi + 25) / if double { 100 } else { 50 } - 1).to_le_bytes();
            return (low, high, double);
        }
        let (place, page, double) = match dpi {
            ..=10_000 => (dpi / 50, 0, false),
            10_001..=12_000 => ((dpi + 50) / 100, 1, false),
            12_001..=20_000 => ((dpi + 50) / 100, 0, true),
            _ => ((dpi + 100) / 200, 1, true),
        };
        (compx::fine()[place as usize - 1], page, double)
    }
    fn dpi(&self, (low, high, double): (u8, u8, bool)) -> Option<u32> {
        let twice = 1 + u32::from(double);
        let dpi = if self.plain {
            (u32::from(u16::from_le_bytes([low, high])) + 1) * 50 * twice
        } else {
            let place = compx::fine().iter().position(|c| *c == low)? as u32 + 1;
            place * [50, 100].get(high as usize)? * twice
        };
        (dpi <= self.limits()[1].max(26_000)).then_some(dpi)
    }
    /// The stages in use: where, and how fast.
    fn stages(&self, f: &[u8]) -> Option<Vec<(usize, u32)>> {
        let used = (0..8).filter(|i| f[5] >> i & 1 > 0);
        let all: Vec<_> = used.map(|i| Some((i, self.dpi((f[8 + i], f[16 + i], f[6] >> i & 1 > 0))?))).collect::<Option<_>>()?;
        all.iter().any(|s| s.0 + 1 == f[24] as usize).then_some(all)
    }
    fn rate(&self, f: &[u8], air: bool) -> Option<u16> {
        if self.plain {
            // One half for the cable, one for the receiver.
            let code = if air { f[3] >> 4 } else { f[3] & 15 };
            return RATES.get(usize::from(code).checked_sub(1)?).copied();
        }
        [8, 4, 2, 1].iter().position(|c| *c == f[3]).map(|i| RATES[i])
    }
}
const RATES: [u16; 4] = [125, 250, 500, 1000];
const EFFECTS: [&str; 7] = ["Off", "Static", "Breathing", "Cycle", "Breathing cycle", "DPI color", "Breathing DPI color"];

type Frames = BTreeMap<u8, Vec<u8>>;
/// A mouse, the way it is connected, and what it has told so far.
struct Model { model: u8, air: bool, profile: u8 }

const OWN: [(u8, &str); 14] = [
    (2, CLICKS[0]), (3, CLICKS[1]), (4, CLICKS[2]), (5, CLICKS[3]), (6, CLICKS[4]), (7, "Double click"), (9, "Scroll up"), (10, "Scroll down"), (14, "DPI up"),
    (15, "DPI down"), (13, "DPI switch"), (0x40, "Next polling rate"), (0x1d, "Calculator"), (1, "Nothing"),
];
const MEDIA: [(u8, &str); 6] = [(0x18, "Play / pause"), (0x1a, "Mute"), (0x1b, "Volume up"), (0x1c, "Volume down"), (0x17, "Next track"), (0x16, "Previous track")];
const KEY: u8 = 0x11;
fn does(b: [u8; 3]) -> String {
    let known = match b {
        [KEY, held, key] => Some(via::name(u16::from_be_bytes([held, key]), 0)),
        [what, 0, 0] => OWN.iter().chain(&MEDIA).find(|o| o.0 == what).map(|o| o.1.into()),
        _ => None,
    };
    known.filter(|n| code(n) == Some(b)).unwrap_or_else(|| format!("Other {:02X}{:02X}{:02X}", b[0], b[1], b[2]))
}
fn code(name: &str) -> Option<[u8; 3]> {
    let own = OWN.iter().chain(&MEDIA).find(|o| o.1 == name).map(|o| [o.0, 0, 0]);
    own.or_else(|| match via::code(name, 0)?.to_be_bytes() {
        // Its own program knows no more than these four to hold.
        [held @ 0..=15, key @ 4..=0xa4] => Some([KEY, held, key]),
        _ => None,
    })
}
fn button(name: &str) -> String {
    format!("{name} button")
}
/// The X11 answers in another order than it is told. Its fixed button gives that away.
fn sorted(f: &[u8]) -> Vec<u8> {
    const ORDER: [Option<usize>; 18] = {
        let mut all = [None; 18];
        let from = [0, 1, 2, 3, 99, 7, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15, 17, 16];
        let mut i = 0;
        while i < 18 {
            if from[i] < 18 {
                all[i] = Some(from[i]);
            }
            i += 1;
        }
        all
    };
    if f[21] != 0x3c {
        return f.to_vec();
    }
    let mut out = f.to_vec();
    for (to, from) in ORDER.iter().enumerate() {
        out[3 + 3 * to..][..3].copy_from_slice(&from.map_or([1, 0, 0], |i| [f[3 + 3 * i], f[4 + 3 * i], f[5 + 3 * i]]));
    }
    seal(&mut out);
    out
}

impl Model {
    fn spec(&self) -> Option<&'static Spec> {
        spec(self.model)
    }
    /// What is worth reading, the most useful first.
    fn wanted(&self) -> Vec<u8> {
        self.spec().map_or(vec![], |s| [(PROFILE, !s.plain), (DPI, s.dpi), (RATE, true), (LIGHT, true), (BUTTONS, true)].into_iter().filter(|w| w.1).map(|w| w.0).collect())
    }
    /// Whether it makes sense, beyond its sum.
    fn sound(&self, f: &[u8]) -> bool {
        let Some(s) = self.spec() else { return false };
        match f[0] {
            DPI => s.stages(f).is_some() && s.extras.iter().filter(|e| e.at.0 == DPI).all(|e| e.number(e.raw(f)) >= 0),
            RATE => s.rate(f, self.air).is_some(),
            LIGHT => (2..=25).contains(&f[10]) && (!s.light || f[3] >> 4 < 7),
            BUTTONS => f[3..6] == [2, 0, 0],
            _ => true,
        }
    }
    fn config(&self, frames: &Frames) -> Result<Config> {
        let s = self.spec().ok_or(INVALID)?;
        let mut mouse = Mouse { dpi: vec![], active: 0, polling: 0, lift: 0, snapping: false };
        if let Some(f) = frames.get(&DPI) {
            let stages = s.stages(f).ok_or(STRANGE)?;
            mouse.active = stages.iter().position(|p| p.0 + 1 == f[24] as usize).ok_or(STRANGE)? as u8 + 1;
            mouse.dpi = stages.iter().map(|p| p.1).collect();
        }
        if let Some(f) = frames.get(&RATE) {
            mouse.polling = s.rate(f, self.air).ok_or(STRANGE)?;
        }
        let light = frames.get(&LIGHT).filter(|_| s.light).map(|f| Light {
            effect: EFFECTS.get((f[3] >> 4) as usize).unwrap_or(&"Unchanged").to_string(),
            color: [f[6], f[7], f[8]],
            // From 5, the slowest, to 1.
            speed: 2 - ((f[4] & 15).clamp(1, 5) - 1) / 2,
            brightness: (f[5] & 15).clamp(1, 8) * 25 / 2,
            keys: vec![],
        });
        let bindings = frames.get(&BUTTONS).map(|f| s.buttons.iter().map(|(i, name)| (button(name), does(f[3 + 3 * *i as usize..][..3].try_into().unwrap()))).collect());
        let more = s.extras.iter().filter_map(|e| Some((e.id.to_string(), e.number(e.raw(frames.get(&e.at.0)?))))).collect();
        let any = mouse.active > 0 || mouse.polling > 0;
        Ok(Config { profile: self.profile - 1, mouse: any.then_some(mouse), light, bindings: bindings.unwrap_or_default(), more, ..Default::default() })
    }

    fn check(&self, old: &Config, new: &Config) -> Result<()> {
        let s = self.spec().ok_or(INVALID)?;
        let same = Config { mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let mut ok = same == *new && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys());
        ok &= (old.mouse.is_some(), old.light.is_some()) == (new.mouse.is_some(), new.light.is_some());
        if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
            let [least, most, step] = s.limits();
            ok &= b.lift == 0 && !b.snapping && (a.polling == b.polling || a.polling > 0 && RATES.contains(&b.polling));
            ok &= if a.active == 0 {
                (&a.dpi, a.active) == (&b.dpi, b.active)
            } else {
                (1..=STAGES.max(a.dpi.len())).contains(&b.dpi.len())
                    && (1..=b.dpi.len()).contains(&(b.active as usize))
                    && b.dpi.iter().all(|d| a.dpi.contains(d) || (least..=most).contains(d) && d.is_multiple_of(step))
            };
        }
        if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
            if l.effect == "Unchanged" {
                return Err("Choose an effect first.".into());
            }
            ok &= EFFECTS.contains(&l.effect.as_str()) && l.keys.is_empty() && l.speed < 3 && l.brightness <= 100;
        }
        ok &= new.bindings.iter().all(|(name, v)| old.bindings.get(name) == Some(v) || code(v).is_some());
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)
    }

    /// Whole reports, with only the bytes changed that are meant.
    fn edit(&self, frames: &Frames, old: &Config, new: &Config) -> Result<Vec<Vec<u8>>> {
        let s = self.spec().ok_or(INVALID)?;
        let mut out = frames.clone();
        if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
            if let Some(f) = out.get_mut(&DPI).filter(|_| (&a.dpi, a.active) != (&b.dpi, b.active)) {
                let used = s.stages(f).ok_or(STRANGE)?;
                let mut places: Vec<_> = used.iter().map(|u| u.0).collect();
                places.extend((0..STAGES).filter(|i| f[5] >> i & 1 == 0).take(b.dpi.len().saturating_sub(places.len())).collect::<Vec<_>>());
                places.truncate(b.dpi.len());
                places.sort_unstable();
                f[5] = places.iter().fold(0, |m, i| m | 1 << i);
                for (i, dpi) in places.iter().zip(&b.dpi) {
                    if used.contains(&(*i, *dpi)) {
                        continue;
                    }
                    let (low, high, double) = s.raw(*dpi);
                    (f[8 + i], f[16 + i]) = (low, high);
                    for mask in if s.plain { 6..7 } else { 6..8 } {
                        f[mask] = f[mask] & !(1 << i) | u8::from(double) << i;
                    }
                }
                f[24] = places[b.active as usize - 1] as u8 + 1;
            }
            if let Some(f) = out.get_mut(&RATE).filter(|_| a.polling != b.polling) {
                let at = RATES.iter().position(|r| *r == b.polling).ok_or(INVALID)? as u8;
                f[3] = match (s.plain, self.air) {
                    (false, _) => 8 >> at,
                    (true, true) => (at + 1) << 4 | f[3] & 15,
                    (true, false) => f[3] & 0xf0 | (at + 1),
                };
                f[4] = !f[3];
            }
        }
        if let (Some(l), Some(f)) = (new.light.as_ref().filter(|_| old.light != new.light), out.get_mut(&LIGHT)) {
            f[3] = (EFFECTS.iter().position(|e| *e == l.effect).ok_or(INVALID)? as u8) << 4 | f[3] & 15;
            f[4] = f[4] & 0xf0 | (5 - 2 * l.speed);
            f[5] = f[5] & 0xf0 | (u16::from(l.brightness) * 8).div_ceil(100).max(1) as u8;
            f[6..9].copy_from_slice(&l.color);
        }
        for e in s.extras.iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            e.write(out.get_mut(&e.at.0).ok_or(INVALID)?, *new.more.get(e.id).ok_or(INVALID)?)?;
        }
        if let Some(f) = out.get_mut(&BUTTONS) {
            for (i, name) in s.buttons {
                let name = button(name);
                if let Some(to) = new.bindings.get(&name).filter(|v| old.bindings.get(&name) != Some(*v)) {
                    f[3 + 3 * *i as usize..][..3].copy_from_slice(&code(to).ok_or(INVALID)?);
                }
            }
        }
        for f in out.values_mut() {
            seal(f);
        }
        Ok(out.into_iter().filter(|(report, f)| frames.get(report) != Some(f)).map(|f| f.1).collect())
    }

    fn device(&self, id: String, revision: u16, frames: &Frames) -> Device {
        let has = |report: u8| frames.contains_key(&report);
        let (light, buttons) = (self.spec().is_some_and(|s| s.light) && has(LIGHT), has(BUTTONS));
        let extras: Vec<_> = self.spec().map_or(vec![], |s| s.extras.iter().filter(|e| has(e.at.0)).collect());
        let capabilities = [
            ("battery", true), ("dpi", has(DPI)), ("polling", has(RATE)), ("lighting", light), ("brightness", light), ("speed", light), ("buttons", buttons), ("more", !extras.is_empty()),
        ];
        Device {
            id, model: called(self.model).into(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None,
            charging: false, capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(),
            limits: Limits {
                dpi: self.spec().filter(|_| has(DPI)).map_or([0; 3], Spec::limits), stages: if has(DPI) { (1..=STAGES as u8).collect() } else { vec![] },
                rates: if has(RATE) { RATES.to_vec() } else { vec![] }, effects: if light { EFFECTS.iter().map(|e| e.to_string()).collect() } else { vec![] },
                buttons: self.spec().filter(|_| buttons).map_or(vec![], |s| s.buttons.iter().map(|b| button(b.1)).collect()),
                actions: if buttons { choices() } else { vec![] },
                more: extras.iter().map(|e| Choice { id: e.id, name: e.name, note: e.note, names: e.names.iter().map(|n| n.1).collect(), range: DELAY, unit: " ms" }).collect(),
                ..Default::default()
            },
            profiles: 1, rules: Rules::default(), error: None,
        }
    }
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    grouped(OWN[..13].iter().map(|o| o.1.into()).collect(), MEDIA.iter().map(|o| o.1.into()).collect(), |n| code(n).is_some())
}

/// The way to its settings.
trait Pipe {
    /// Waits until this much time has passed since it was last asked or told something.
    fn rest(&self, least: Duration);
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, report: u8, size: usize) -> Result<Vec<u8>>;
    /// Whether it said that it took this one, if it said anything.
    fn took(&self, report: u8) -> Option<bool>;
}
/// The shortest time between two messages, and until an answer is there.
fn pace(air: bool, writing: bool) -> Duration {
    Duration::from_millis(match (air, writing) {
        (true, false) => 2000,
        (true, true) => 1200,
        (false, _) => 250,
    })
}
fn fetch<P: Pipe>(p: &P, m: &Model, report: u8) -> Result<Vec<u8>> {
    // Its number again, or the profile it is about.
    let which = if report == PROFILE { 0 } else { m.profile };
    let ask = [ASK, report, length(report, true) as u8, 0, which, 0, 0, 0];
    p.rest(pace(m.air, false));
    // It sometimes refuses the first one, and takes the same a moment later.
    if p.put(&ask).is_err() {
        p.rest(pace(m.air, false));
        p.put(&ask)?;
    }
    for wait in [if m.air { 520 } else { 250 }, 250, 250] {
        p.rest(Duration::from_millis(wait));
        if p.get(ASK, 8).is_ok_and(|b| b.get(1) == Some(&1)) {
            let mut b = p.get(report, length(report, true)).or_else(|_| p.get(report, length(report, false)))?;
            if !fits(report, &b) {
                return Err(STRANGE.into());
            }
            b.resize(length(report, true), 0);
            b[1] = length(report, true) as u8;
            return Ok(if report == BUTTONS { sorted(&b) } else { b });
        }
    }
    Err(ASLEEP.into())
}
/// Says it, and makes sure that it arrived.
fn tell<P: Pipe>(p: &P, m: &Model, frame: &[u8]) -> Result<()> {
    for _ in 0..2 {
        p.rest(pace(m.air, true));
        let _ = p.put(&frame[..length(frame[0], m.air)]);
        match p.took(frame[0]) {
            Some(true) => return Ok(()),
            Some(false) => return Err(INVALID.into()),
            None if fetch(p, m, frame[0])?[2..length(frame[0], false)] == frame[2..length(frame[0], false)] => return Ok(()),
            None => {}
        }
    }
    Err("The mouse did not take it. Move it, then try again.".into())
}

/// What a receiver or cable has told so far.
#[derive(Default)]
struct Told {
    model: u8,
    /// Seen twice in a row, as the first one after a start may be made up.
    battery: Option<(u8, bool)>,
    before: Option<[u8; 2]>,
    heard: Option<Instant>,
    frames: Frames,
    profile: u8,
    /// When it may be read again, and how often that failed.
    next: Option<Instant>,
    failed: u32,
    took: Option<(u8, bool)>,
    /// When it was last asked or told something.
    busy: Option<Instant>,
}
#[derive(Default)]
struct Ear {
    told: Mutex<Told>,
    /// One at a time.
    talk: Mutex<()>,
    news: Condvar,
}
impl Told {
    /// One of its messages. Says whether the page has something new to show.
    fn hear(&mut self, b: &[u8], now: Instant) -> bool {
        let b = if b.first() == Some(&0) { &b[1..] } else { b };
        let [3, model, what, first, second, ..] = *b else { return false };
        if model == 0 {
            return false;
        }
        let back = self.heard.is_none_or(|h| now.duration_since(h) > SILENT);
        self.heard = Some(now);
        let mut new = back;
        if self.model != model {
            // Another mouse on the same receiver.
            *self = Told { model, heard: self.heard, busy: self.busy, next: Some(now), profile: 1, ..Default::default() };
            new = true;
        }
        match what {
            // A new stage.
            0x10 => {
                if let Some(f) = self.frames.get_mut(&DPI).filter(|f| (1..=8).contains(&first) && f[5] >> (first - 1) & 1 > 0) {
                    f[24] = first;
                    seal(f);
                }
            }
            0x40 | 0x41 | 0x43 if (1..=3).contains(&first) => {
                let sure = self.before.replace([first, second]) == Some([first, second]);
                if let Some(p) = percent(model, second).filter(|_| sure) {
                    new |= self.battery.is_none();
                    self.battery = Some((p, first == 3));
                }
            }
            0x50 => self.took = Some((second, first == 0)),
            // Another profile has its own settings.
            0x80 => {
                self.frames.clear();
                self.profile = first.min(4) + 1;
                (self.next, self.failed) = (Some(now + Duration::from_secs(2)), 0);
                new = true;
            }
            _ => {}
        }
        new
    }
}
/// It says something every few seconds. After this long it is off.
const SILENT: Duration = Duration::from_secs(40);
/// How long to leave it alone after it did not answer.
fn patience(failed: u32) -> Duration {
    Duration::from_secs([20, 60, 180, 600][failed.min(3) as usize])
}

static EARS: LazyLock<Mutex<HashMap<CString, Arc<Ear>>>> = LazyLock::new(Mutex::default);
pub(super) fn ours(d: &DeviceInfo) -> bool {
    let id = d.product_id();
    d.vendor_id() == VENDOR
        && (RECEIVERS.contains(&id) || CABLES.contains(&id))
        && (d.usage_page() == 0x0a || (id, d.usage_page(), d.usage()) == (0xfa65, 0xff00, 1))
}
/// Its settings are in another part. Windows shows no numbers for it, so its place has to do.
fn settings_of<'a>(api: &'a HidApi, d: &DeviceInfo) -> Option<&'a DeviceInfo> {
    let known = matches!(d.product_id(), 0xfa60 | 0xfa55 | 0x211b);
    api.device_list().find(|o| known && o.vendor_id() == VENDOR && o.usage_page() == 0x0b && family(o) == family(d))
}

/// Windows is told the exact length each time: with any other, this chip loses its connection.
struct Wire {
    file: std::fs::File,
    ear: Arc<Ear>,
}
impl Wire {
    fn open(path: &CString, ear: Arc<Ear>) -> Result<Self> {
        let file = std::fs::OpenOptions::new().read(true).write(true).open(path.to_string_lossy().as_ref());
        Ok(Self { file: file.map_err(|_| "Another program is using it. Close the program of its maker and try again.")?, ear })
    }
    fn handle(&self) -> windows::Win32::Foundation::HANDLE {
        use std::os::windows::io::AsRawHandle;
        windows::Win32::Foundation::HANDLE(self.file.as_raw_handle())
    }
    fn done(&self) {
        self.ear.told.lock().unwrap().busy = Some(Instant::now());
    }
}
impl Pipe for Wire {
    fn rest(&self, least: Duration) {
        let last = self.ear.told.lock().unwrap().busy;
        if let Some(left) = last.and_then(|l| least.checked_sub(l.elapsed())) {
            std::thread::sleep(left);
        }
    }
    fn put(&self, b: &[u8]) -> Result<()> {
        self.ear.told.lock().unwrap().took = None;
        let ok = unsafe { windows::Win32::Devices::HumanInterfaceDevice::HidD_SetFeature(self.handle(), b.as_ptr().cast(), b.len() as u32) };
        self.done();
        if ok == 0 { Err(OFFLINE.into()) } else { Ok(()) }
    }
    fn get(&self, report: u8, size: usize) -> Result<Vec<u8>> {
        let mut b = vec![0; size];
        b[0] = report;
        let ok = unsafe { windows::Win32::Devices::HumanInterfaceDevice::HidD_GetFeature(self.handle(), b.as_mut_ptr().cast(), size as u32) };
        self.done();
        if ok == 0 { Err(OFFLINE.into()) } else { Ok(b) }
    }
    fn took(&self, report: u8) -> Option<bool> {
        let told = self.ear.told.lock().unwrap();
        let mine = |t: &mut Told| !t.took.is_some_and(|t| t.0 == report);
        let (told, _) = self.ear.news.wait_timeout_while(told, Duration::from_millis(900), mine).unwrap();
        told.took.filter(|t| t.0 == report).map(|t| t.1)
    }
}

/// Reads what is not known yet, one after the other. Stops at the first that does not answer.
fn learn<P: Pipe>(p: &P, m: &mut Model, frames: &mut Frames) -> Result<()> {
    for report in m.wanted() {
        if frames.contains_key(&report) {
            continue;
        }
        match fetch(p, m, report) {
            Ok(f) if report == PROFILE => m.profile = f[2],
            // It has only one then, or the next question shows what is wrong.
            Err(_) if report == PROFILE => {}
            Ok(f) if m.sound(&f) => {
                frames.insert(report, f);
            }
            Err(e) if e != STRANGE => return Err(e),
            // That one works otherwise than it should, so it is left out.
            _ => {}
        }
    }
    Ok(())
}
/// Listens for as long as it is plugged in.
fn listen(path: CString, settings: Option<CString>, air: bool, ear: Arc<Ear>) {
    let device = HidApi::new().ok().and_then(|api| api.open_path(&path).ok());
    let mut b = [0; 64];
    while let Some(Ok(n)) = device.as_ref().map(|d| d.read_timeout(&mut b, 1000)) {
        let now = Instant::now();
        let mut told = ear.told.lock().unwrap();
        let new = n > 0 && told.hear(&b[..n], now);
        ear.news.notify_all();
        let due = told.next.is_some_and(|t| t <= now) && told.heard.is_some_and(|h| now.duration_since(h) < Duration::from_secs(5));
        if due {
            told.next = None;
            if let Some(settings) = settings.clone().filter(|_| spec(told.model).is_some()) {
                // On its own, so that it goes on listening.
                let ear = ear.clone();
                std::thread::spawn(move || first(settings, air, ear));
            }
        }
        drop(told);
        if new {
            wake();
        }
    }
    EARS.lock().unwrap().remove(&path);
    if device.is_some() {
        wake();
    }
}
fn first(settings: CString, air: bool, ear: Arc<Ear>) {
    let _alone = ear.talk.lock();
    let (mut m, mut frames) = {
        let told = ear.told.lock().unwrap();
        (Model { model: told.model, air, profile: told.profile }, told.frames.clone())
    };
    let done = Wire::open(&settings, ear.clone()).and_then(|p| learn(&p, &mut m, &mut frames));
    let mut told = ear.told.lock().unwrap();
    if told.model == m.model {
        // Another profile was chosen meanwhile, so what was read is about the last one.
        if told.next.is_none() {
            (told.frames, told.profile) = (frames, m.profile);
        }
        if done.is_err() {
            told.next = Some(Instant::now() + patience(told.failed));
            told.failed += 1;
        }
    }
    drop(told);
    wake();
}

fn ear(t: &Target) -> Result<Arc<Ear>> {
    EARS.lock().unwrap().get(&t.path).cloned().ok_or_else(|| OFFLINE.into())
}
fn known(t: &Target) -> Result<(Model, Frames)> {
    let ear = ear(t)?;
    let told = ear.told.lock().unwrap();
    if told.frames.is_empty() {
        return Err(ASLEEP.into());
    }
    Ok((Model { model: told.model, air: t.receiver.is_some(), profile: told.profile }, told.frames.clone()))
}

impl Provider for Beken {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found = vec![];
        for d in api.device_list().filter(|d| ours(d)) {
            let air = RECEIVERS.contains(&d.product_id());
            let settings = settings_of(api, d).map(|s| CString::from(s.path()));
            let ear = {
                let mut ears = EARS.lock().unwrap();
                ears.entry(d.path().into()).or_insert_with(|| {
                    let (ear, path, settings) = (Arc::<Ear>::default(), CString::from(d.path()), settings.clone());
                    let listener = ear.clone();
                    std::thread::spawn(move || listen(path, settings, air, listener));
                    ear
                }).clone()
            };
            let told = ear.told.lock().unwrap();
            if told.model == 0 || told.heard.is_none_or(|h| h.elapsed() > SILENT) {
                continue;
            }
            let m = Model { model: told.model, air, profile: told.profile };
            let device = m.device(named("beken", d), d.release_number(), &told.frames);
            let physical = settings.map_or_else(|| device.id.clone(), |s| s.to_string_lossy().into());
            found.push(Target { device, path: d.path().into(), physical, report: 3, receiver: air.then(|| d.path().into()), provider: self });
        }
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let ear = ear(t)?;
        let told = ear.told.lock().unwrap();
        Ok(told.battery.map_or((None, false), |b| (Some(b.0), b.1)))
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let (m, frames) = known(t)?;
        m.config(&frames)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let (m, frames) = known(t)?;
        m.check(old, new)?;
        if old == new {
            return Ok(());
        }
        let ear = ear(t)?;
        let _alone = ear.talk.lock();
        let wire = Wire::open(&CString::new(t.physical.as_str()).map_err(|_| OFFLINE)?, ear.clone())?;
        for f in m.edit(&frames, old, new)? {
            tell(&wire, &m, &f)?;
            let mut told = ear.told.lock().unwrap();
            if told.model != m.model {
                return Err(OFFLINE.into());
            }
            told.frames.insert(f[0], f);
        }
        Ok(())
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        // It said itself that it took each one, or was read again.
        let (m, frames) = known(t)?;
        if m.config(&frames)? != m.settled(old, new)? {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}
impl Model {
    /// What it will hold, as some numbers are rounded.
    fn settled(&self, old: &Config, new: &Config) -> Result<Config> {
        let (s, mut c) = (self.spec().ok_or(INVALID)?, new.clone());
        if let (Some(a), Some(m)) = (&old.mouse, &mut c.mouse) {
            for d in m.dpi.iter_mut().filter(|d| !a.dpi.contains(d)) {
                *d = s.dpi(s.raw(*d)).ok_or(INVALID)?;
            }
        }
        if let Some(l) = c.light.as_mut().filter(|_| old.light != new.light) {
            l.brightness = ((u16::from(l.brightness) * 8).div_ceil(100).max(1) * 25 / 2) as u8;
        }
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Fake {
        frames: RefCell<Frames>,
        air: bool,
        /// Milliseconds.
        now: Cell<u64>,
        last: Cell<Option<u64>>,
        /// The report it may be asked for, once, and from when on.
        granted: Cell<Option<(u8, u64)>>,
        awake: bool,
        /// Whether it says that it took something, and how many it loses.
        took: Cell<Option<u8>>,
        loses: Cell<u8>,
        /// The first message of all is refused.
        shy: Cell<bool>,
        told: RefCell<Vec<u8>>,
        asked: RefCell<Vec<u8>>,
    }
    impl Pipe for Fake {
        fn rest(&self, least: Duration) {
            if let Some(last) = self.last.get() {
                self.now.set(self.now.get().max(last + least.as_millis() as u64));
            }
        }
        fn put(&self, b: &[u8]) -> Result<()> {
            let (now, asks) = (self.now.get(), b[0] == ASK);
            if let Some(last) = self.last.replace(Some(now)) {
                let least = if !self.air { 200 } else if asks { 2000 } else { 1000 };
                assert!(now - last >= least, "too fast: {} {b:x?}", now - last);
            }
            if self.shy.take() {
                return Err(OFFLINE.into());
            }
            if asks {
                assert!(LENGTHS.iter().any(|l| (l.0, l.1) == (b[1], b[2])) && b.len() == 8);
                assert_eq!(b[4] == 0, b[1] == PROFILE);
                self.asked.borrow_mut().push(b[1]);
                self.granted.set(self.awake.then_some((b[1], now + if self.air { 500 } else { 200 })));
                return Ok(());
            }
            assert_eq!(b.len(), length(b[0], self.air));
            let mut full = b.to_vec();
            full.resize(length(b[0], true), 0);
            assert!(fits(b[0], &full));
            self.told.borrow_mut().push(b[0]);
            self.took.set(None);
            if self.loses.get() > 0 {
                self.loses.set(self.loses.get() - 1);
                return Ok(());
            }
            self.took.set(Some(b[0]));
            self.frames.borrow_mut().insert(b[0], full);
            Ok(())
        }
        fn get(&self, report: u8, size: usize) -> Result<Vec<u8>> {
            self.last.set(Some(self.now.get()));
            let ready = self.granted.get().filter(|g| g.1 <= self.now.get());
            if report == ASK {
                return Ok(vec![ASK, ready.is_some() as u8, 0, 0, 0, 0, 0, 0]);
            }
            assert_eq!(ready.map(|g| g.0), Some(report), "not without asking");
            self.granted.set(None);
            let mut b = self.frames.borrow()[&report].clone();
            b.truncate(size);
            Ok(b)
        }
        fn took(&self, report: u8) -> Option<bool> {
            self.took.get().filter(|t| *t == report).map(|_| true)
        }
    }
    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }
    /// As real ones answered.
    fn fake(model: u8, air: bool) -> (Fake, Model) {
        let dpi = if model == 0xbc {
            "04 38 01 00 00 3f 20 00 1f 2f 3f 6f 9f 8f 00 00 00 00 00 00 00 01 00 00 01 ff 00 00 00 ff 00 00 00 ff ff ff 00 00 ff ff ff 00 ff ff 40 00 ff ff ff 02 0f c0 00 00 00 00"
        } else {
            "04 38 01 00 01 07 20 20 0c 0e 0f 12 75 81 01 01 00 00 00 00 00 01 00 00 02 ff 00 00 00 ff 00 00 00 ff ff ff 00 00 ff ff ff 00 ff ff 40 00 ff ff ff 02 0e b3 00 00 00 00"
        };
        let buttons = match model {
            0x55 => "02 00 00 03 00 00 04 00 00 01 00 00 06 00 00 05 00 00 3c 00 00 0d 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 0a 00 00 09 00 00",
            0x85 => "02 00 00 03 00 00 04 00 00 0d 00 00 0e 00 00 0f 00 00 06 00 00 05 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 09 00 00 0a 00 00",
            _ => "02 00 00 03 00 00 04 00 00 01 00 00 01 00 00 01 00 00 05 00 00 06 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 01 00 00 09 00 00 0a 00 00",
        };
        let mut b = hex(&format!("08 3b 01 {buttons} 00 00"));
        seal(&mut b);
        let rate = if model == 0xbc { "06 09 01 44 bb 00 00 00 00" } else { "06 09 01 01 fe 00 00 00 00" };
        let all = [hex(dpi), hex("05 0f 01 00 03 a8 00 ff 00 01 04 01 af 00 00"), hex(rate), hex("0c 0c 01 fe 01 fe 00 00 00 00"), b];
        let frames: Frames = all.into_iter().map(|f| (f[0], f)).collect();
        let fake = Fake {
            frames: frames.into(), air, now: 5000.into(), last: None.into(), granted: None.into(), awake: true, took: None.into(), loses: 0.into(), shy: false.into(),
            told: vec![].into(), asked: vec![].into(),
        };
        (fake, Model { model, air, profile: 1 })
    }
    fn learned(p: &Fake, m: &mut Model) -> Frames {
        let mut frames = Frames::new();
        learn(p, m, &mut frames).unwrap();
        frames
    }
    fn save(p: &Fake, m: &Model, frames: &mut Frames, old: &Config, new: &Config) -> Result<()> {
        m.check(old, new)?;
        for f in m.edit(frames, old, new)? {
            tell(p, m, &f)?;
            frames.insert(f[0], f);
        }
        Ok(())
    }

    #[test]
    fn it_reads_what_real_ones_say() {
        let (p, mut m) = fake(0x55, true);
        let frames = learned(&p, &mut m);
        let c = m.config(&frames).unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![550, 600, 650], 2, 1000));
        assert_eq!(c.more, [("debounce", 8), ("ripple", 1), ("sleep", 0), ("snap", 0)].map(|(k, v)| (k.to_string(), v)).into());
        assert_eq!(["Left", "Right", "Middle", "Forward", "Back", "DPI"].map(|b| c.bindings[&button(b)].as_str()), ["Left click", "Right click", "Middle click", "Forward", "Back", "DPI switch"]);
        assert_eq!(c.light.unwrap(), Light { effect: "Off".into(), color: [0, 255, 0], speed: 1, brightness: 100, keys: vec![] });
        // Everything once, and no more than that.
        assert_eq!(p.asked.take(), [PROFILE, DPI, RATE, LIGHT, BUTTONS]);
        assert!(p.told.borrow().is_empty());

        let (p, mut m) = fake(0xbc, false);
        p.shy.set(true);
        let c = { let f = learned(&p, &mut m); m.config(&f).unwrap() };
        assert_eq!((c.mouse.unwrap().dpi, c.light, c.more["lift"], c.more.len()), (vec![1600, 2400, 3200, 5600, 8000, 40_000], None, 0, 6));
        assert_eq!((c.bindings["Forward button"].as_str(), c.bindings["Back button"].as_str(), c.bindings.contains_key("DPI button")), ("Forward", "Back", false));
        let (p, mut m) = fake(0x85, true);
        let device = { let f = learned(&p, &mut m); m.device("x".into(), 1, &f) };
        assert_eq!(device.capabilities, ["battery", "polling", "lighting", "brightness", "speed", "buttons", "more"]);
        // One of which only the name and battery are known.
        assert_eq!(Model { model: 0x4e, air: true, profile: 1 }.device("x".into(), 1, &Frames::new()).capabilities, ["battery"]);
        assert!(Model { model: 0x4e, air: true, profile: 1 }.wanted().is_empty());
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for (model, air) in [(0x55, true), (0x55, false), (0x85, true), (0xbc, true), (0xbc, false)] {
            let (p, mut m) = fake(model, air);
            let mut frames = learned(&p, &mut m);
            let device = m.device("x".into(), 1, &frames);
            let old = m.config(&frames).unwrap();
            save(&p, &m, &mut frames, &old, &old).unwrap();
            assert!(p.told.borrow().is_empty());
            let step = |frames: &mut Frames, change: &dyn Fn(&mut Config), reports: &[u8]| {
                let old = m.config(frames).unwrap();
                let mut new = old.clone();
                change(&mut new);
                p.told.borrow_mut().clear();
                save(&p, &m, frames, &old, &new).unwrap();
                assert_eq!(*p.told.borrow(), reports, "{model:x}");
                assert_eq!(m.config(frames).unwrap(), m.settled(&old, &new).unwrap());
                // What it holds is what is remembered.
                assert!(p.frames.borrow().iter().filter(|f| *f.0 != PROFILE).all(|(k, f)| k == &BUTTONS || !frames.contains_key(k) || f == &frames[k]));
            };
            for rate in RATES {
                if rate < 1000 {
                    step(&mut frames, &|c| c.mouse.as_mut().unwrap().polling = rate, &[RATE]);
                }
            }
            for c in &device.limits.more {
                let report = m.spec().unwrap().extras.iter().find(|e| e.id == c.id).unwrap().at.0;
                step(&mut frames, &|new| { new.more.insert(c.id.into(), if c.names.is_empty() { 50 } else { (old.more[c.id] + 1) % c.names.len() as i32 }); }, &[report]);
            }
            step(&mut frames, &|c| { c.bindings.insert("Back button".into(), "Ctrl+C".into()); c.bindings.insert("Forward button".into(), "Volume up".into()); }, &[BUTTONS]);
            if device.capabilities.contains(&"lighting") {
                step(&mut frames, &|c| c.light = Some(Light { effect: "Breathing".into(), color: [1, 2, 3], speed: 2, brightness: 40, keys: vec![] }), &[LIGHT]);
                assert_eq!((frames[&LIGHT][3], frames[&LIGHT][4] & 15, frames[&LIGHT][5]), (0x20, 1, 0xa4));
            }
            if device.capabilities.contains(&"dpi") {
                let colors = frames[&DPI][25..50].to_vec();
                step(&mut frames, &|c| { let m = c.mouse.as_mut().unwrap(); m.dpi = vec![800, 1600, 12_050, 6400, 20_150]; m.active = 5; }, &[DPI]);
                step(&mut frames, &|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.truncate(2); m.active = 1; }, &[DPI]);
                assert_eq!((&frames[&DPI][25..50], frames[&DPI][5]), (&colors[..], 3));
            }
            // The other half of the polling rate is about the other connection.
            if model == 0xbc {
                assert_eq!(frames[&RATE][3], if air { 0x34 } else { 0x43 });
            }
        }
    }

    #[test]
    fn numbers_lead_back() {
        for s in [&X11, &F3] {
            let [least, most, step] = s.limits();
            for dpi in (least..=most).step_by(step as usize) {
                let near = s.dpi(s.raw(dpi)).unwrap();
                assert!(near.abs_diff(dpi) <= 100 && s.dpi(s.raw(near)) == Some(near), "{dpi} {near}");
                assert!(dpi > 10_000 || near == dpi);
            }
        }
        // As their own programs write them.
        assert_eq!([800, 1600, 5000, 22_000].map(|d| X11.raw(d)), [(0x12, 0, false), (0x25, 0, false), (0x75, 0, false), (0x81, 1, true)]);
        assert_eq!([1600, 26_000, 40_000].map(|d| F3.raw(d)), [(0x1f, 0, false), (0x07, 2, false), (0x8f, 1, true)]);
        for n in choices().into_iter().flat_map(|g| g.1) {
            assert_eq!(does(code(&n).unwrap()), n);
        }
        assert_eq!((does([0x11, 1, 6]).as_str(), does([0x12, 3, 0]).as_str()), ("Ctrl+C", "Other 120300"));
    }

    #[test]
    fn it_is_left_alone_when_it_does_not_answer() {
        let (p, mut m) = fake(0x55, true);
        let p = Fake { awake: false, ..p };
        let mut frames = Frames::new();
        assert_eq!(learn(&p, &mut m, &mut frames).unwrap_err(), ASLEEP);
        assert!(frames.is_empty() && p.asked.borrow().len() == 2);
        // One report that looks different is left out, the rest works.
        let (p, mut m) = fake(0x55, true);
        p.frames.borrow_mut().get_mut(&LIGHT).unwrap()[9] = 9;
        p.frames.borrow_mut().get_mut(&RATE).unwrap()[..5].copy_from_slice(&[6, 9, 1, 0x44, 0xbb]);
        let frames = learned(&p, &mut m);
        assert_eq!(frames.keys().copied().collect::<Vec<_>>(), [DPI, BUTTONS]);
        assert_eq!(m.device("x".into(), 1, &frames).capabilities, ["battery", "dpi", "buttons", "more"]);
        // A message that got lost is said again, and what it says nothing about is read.
        let (p, mut m) = fake(0x55, true);
        let mut frames = learned(&p, &mut m);
        let old = m.config(&frames).unwrap();
        let mut new = old.clone();
        new.mouse.as_mut().unwrap().polling = 125;
        p.loses.set(1);
        save(&p, &m, &mut frames, &old, &new).unwrap();
        assert_eq!((*p.told.borrow()).clone(), [RATE, RATE]);
        assert_eq!(p.frames.borrow()[&RATE][3], 8);
        p.loses.set(9);
        assert!(save(&p, &m, &mut frames, &new, &old).is_err() && m.config(&frames).unwrap() == new);
    }

    #[test]
    fn it_listens() {
        let (mut t, start) = (Told::default(), Instant::now());
        let at = |s| start + Duration::from_secs(s);
        // The first one after a start is made up.
        assert!(t.hear(&[3, 0x55, 0x40, 1, 100], at(0)) && t.battery.is_none() && t.next.is_some());
        assert!(!t.hear(&[3, 0x55, 0x40, 1, 64], at(2)));
        assert!(t.hear(&[3, 0x55, 0x40, 1, 64], at(4)) && t.battery == Some((64, false)));
        assert!(!t.hear(&[0, 3, 0x55, 0x40, 3, 64], at(6)) && !t.hear(&[3, 0x55, 0x40, 3, 64], at(8)) && t.battery == Some((64, true)));
        assert!(!t.hear(&[3, 0, 0x40, 1, 5], at(9)) && !t.hear(&[1, 0x55, 0x40, 1, 5], at(9)) && !t.hear(&[3, 0x55], at(9)));
        let (p, mut m) = fake(0x55, true);
        t.frames = learned(&p, &mut m);
        // Its DPI button. A stage that is not in use makes no sense.
        t.hear(&[3, 0x55, 0x10, 3, 0], at(10));
        t.hear(&[3, 0x55, 0x10, 7, 0], at(10));
        assert!(t.frames[&DPI][24] == 3 && fits(DPI, &t.frames[&DPI]));
        t.hear(&[3, 0x55, 0x50, 1, 4], at(11));
        assert_eq!(t.took, Some((4, false)));
        t.next = None;
        assert!(t.hear(&[3, 0x55, 0x80, 2, 0], at(12)) && t.frames.is_empty() && t.profile == 3 && t.next == Some(at(14)));
        // Back after a while, and then another one on the same receiver.
        assert!(t.hear(&[3, 0x55, 0x40, 1, 60], at(100)));
        assert!(t.hear(&[3, 0x10, 0x40, 1, 7], at(102)) && t.battery.is_none() && t.model == 0x10);
        assert!(t.hear(&[3, 0x10, 0x40, 1, 7], at(104)) && t.battery == Some((70, false)));
        assert_eq!([(0x85, 7), (0x85, 70), (0x55, 7), (0x55, 101), (0x77, 10)].map(|(m, v)| percent(m, v)), [None, Some(70), Some(7), None, None]);
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let (p, mut m) = fake(0x55, true);
        let mut frames = learned(&p, &mut m);
        let old = m.config(&frames).unwrap();
        let with = |change: &dyn Fn(&mut Mouse)| {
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
        let lit = |effect: &str, speed| Config { light: Some(Light { effect: effect.into(), color: [0; 3], speed, brightness: 1, keys: vec![] }), ..old.clone() };
        for wrong in [
            with(&|m| m.dpi.clear()), with(&|m| m.dpi = vec![800; 7]), with(&|m| m.dpi[0] = 0), with(&|m| m.dpi[0] = 830), with(&|m| m.dpi[0] = 22_050), with(&|m| m.active = 0),
            with(&|m| m.active = 4), with(&|m| m.polling = 2000), with(&|m| m.snapping = true), more("debounce", 5), more("debounce", 52), more("sleep", -1), more("snap", 2),
            more("party", 1), bound("Left button", "Nothing"), bound("Back button", "Other 120300"), bound("Back button", "Right Ctrl+C"), bound("Side button", "Back"),
            lit("Wave", 1), lit("Unchanged", 1), lit("Static", 3), Config { profile: 1, ..old.clone() }, Config { mouse: None, ..old.clone() }, Config { sleep: 1, ..old.clone() },
        ] {
            assert!(save(&p, &m, &mut frames, &old, &wrong).is_err(), "{wrong:?}");
        }
        assert!(p.told.borrow().is_empty());
        assert!(include_str!("../../data/beken.txt").lines().skip(1).all(|l| called(u8::from_str_radix(&l[..2], 16).unwrap()) == &l[3..]));
    }
}
