//! ASUS mice of the ROG and TUF families, by cable, with their own receiver, or with the Omni one.
//!
//! They speak one language and differ in what they have, which is in `data/asusmice.txt`. It was put
//! together from the peripherals of G-Helper (GPL-3.0), libratbag (MIT) and OpenRGB, with the notes of
//! OpenMouse. Where they disagree about a model, it does not get that setting.
use super::*;
use compx::{Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Rog;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASUS: u16 = 0x0b05;
/// Reports of a mouse behind the Omni receiver, and of those that come with one like it.
const OMNI: u8 = 3;
/// Its own receiver, which works the same way.
const HARPE_II: u16 = 0x1ad0;

const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
const NAPS: Names = &[(255, "Never"), (0, "1 min"), (1, "2 min"), (2, "3 min"), (3, "5 min"), (4, "10 min")];
const HEIGHTS: Names = &[(0, "Low"), (1, "High")];
const DELAY: [i32; 3] = [12, 32, 4];
const TURN: [i32; 3] = [-20, 20, 1];
const EFFECTS: [(char, &str); 8] = [('S', "Static"), ('B', "Breathing"), ('C', "Cycle"), ('W', "Wave"), ('R', "Reactive"), ('K', "Comet"), ('P', "Battery"), ('O', "Off")];

const DOES: [(u16, &str); 10] = [
    (0x1f0, CLICKS[0]), (0x1f1, CLICKS[1]), (0x1f2, CLICKS[2]), (0x1e4, CLICKS[3]), (0x1e5, CLICKS[4]), (0x1e8, "Scroll up"), (0x1e9, "Scroll down"), (0x1e6, "DPI switch"),
    (0x1e3, "Double click"), (0x1ff, "Nothing"),
];
/// The next and the previous track are the other way round in one of the sources.
const MEDIA: [(u16, &str); 4] = [(0xf0, "Play / pause"), (0xf4, "Mute"), (0xf6, "Volume up"), (0xf5, "Volume down")];
const SIDES: [(u8, &str); 8] = [
    (0xf0, "Left button"), (0xf1, "Right button"), (0xf2, "Middle button"), (0xe4, "Back button"), (0xe5, "Forward button"), (0xe6, "DPI button"), (0xe8, "Wheel up"), (0xe9, "Wheel down"),
];
fn code(name: &str) -> Option<u16> {
    let own = DOES.iter().chain(&MEDIA).find(|d| d.1 == name).map(|d| d.0);
    own.or_else(|| via::code(name, 0).filter(|k| (4..=0x73).contains(k)))
}
fn does(c: u16) -> String {
    let own = DOES.iter().chain(&MEDIA).find(|d| d.0 == c).map(|d| d.1.to_string());
    let key = || (4..=0x73).contains(&c).then(|| via::name(c, 0));
    let nothing = (c == 0).then(|| "Nothing".to_string());
    own.or(nothing).or_else(key).filter(|n| c == 0 || code(n) == Some(c)).unwrap_or_else(|| format!("Other {c:04X}"))
}

#[derive(Clone, Debug, PartialEq)]
struct Known {
    id: u16,
    name: &'static str,
    /// The part of it that listens, where that is known.
    part: Option<i32>,
    air: bool,
    stages: usize,
    dpi: [u32; 3],
    has: &'static str,
    profiles: u8,
    /// Where the profile stands.
    at: usize,
    rates: Vec<u16>,
    /// The brightest there is, and which of its lights is told.
    bright: u8,
    zone: u8,
    effects: Vec<(&'static str, u8)>,
    buttons: usize,
}
static LIBRARY: LazyLock<Vec<Known>> = LazyLock::new(|| include_str!("../../data/asusmice.txt").lines().filter(|l| !l.starts_with('#')).map(line).collect());
fn line(l: &'static str) -> Known {
    let p: Vec<&'static str> = l.split('|').collect();
    let numbers = |s: &str| s.split(' ').filter_map(|n| n.parse().ok()).collect::<Vec<u32>>();
    let (dpi, profiles, light) = (numbers(p[5]), numbers(p[7]), numbers(p[9]));
    let effect = |e: &'static str| {
        let name = EFFECTS.iter().find(|n| e.starts_with(n.0)).unwrap().1;
        (name, u8::from_str_radix(&e[1..], 16).unwrap())
    };
    Known {
        id: u16::from_str_radix(p[0], 16).unwrap(), name: p[1], part: p[2].parse().ok(), air: p[3] == "1", stages: p[4].parse().unwrap(), dpi: [dpi[0], dpi[1], dpi[2]], has: p[6],
        profiles: profiles[0] as u8, at: profiles[1] as usize, rates: numbers(p[8]).into_iter().map(|r| r as u16).collect(), bright: light[0] as u8, zone: light[1] as u8,
        effects: p[10].split(' ').filter(|e| !e.is_empty()).map(effect).collect(), buttons: p[11].parse().unwrap(),
    }
}
fn library(id: u16) -> Option<&'static Known> {
    LIBRARY.iter().find(|k| k.id == id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Lift,
    Snap,
    Turn,
    Motion,
    Delay,
    Sleep,
}
use What::*;
#[derive(Debug, PartialEq)]
struct Extra { what: What, id: &'static str, name: &'static str, note: &'static str, has: &'static [char], names: Names, range: [i32; 3], unit: &'static str }
const EXTRAS: [Extra; 6] = [
    Extra { what: Lift, id: "lift", name: "Lift-off distance", note: "How high it can be lifted and still move the pointer.", has: &['l', 'L'], names: HEIGHTS, range: [0; 3], unit: "" },
    Extra { what: Snap, id: "snap", name: "Angle snapping", note: "Straightens lines that are almost straight.", has: &['s'], names: SWITCH, range: [0; 3], unit: "" },
    Extra { what: Turn, id: "turn", name: "Turn the sensor", note: "For a hand that holds it at an angle.", has: &['t'], names: &[], range: TURN, unit: "\u{b0}" },
    Extra { what: Motion, id: "motion", name: "Motion sync", note: "Reads the sensor in step with the reports. Not at 8 kHz.", has: &['m'], names: SWITCH, range: [0; 3], unit: "" },
    Extra { what: Delay, id: "debounce", name: "Click delay", note: "", has: &['d'], names: &[], range: DELAY, unit: " ms" },
    Extra { what: Sleep, id: "sleep", name: "Sleeps after", note: "", has: &['z'], names: NAPS, range: [0; 3], unit: "" },
];
impl Extra {
    /// Less than zero for something that has no name here.
    fn shown(&self, raw: i16) -> i32 {
        match self.what {
            Turn => raw.into(),
            Delay => i32::from(raw) * 4 + 4,
            _ => self.names.iter().position(|n| i16::from(n.0) == raw).map_or(-1, |i| i as i32),
        }
    }
    fn raw(&self, n: i32) -> Option<i16> {
        if self.names.is_empty() {
            let [low, high, step] = self.range;
            let ok = (low..=high).contains(&n) && (n - low) % step == 0;
            return ok.then(|| if self.what == Delay { n / 4 - 1 } else { n } as i16);
        }
        self.names.get(usize::try_from(n).ok()?).map(|n| n.0.into())
    }
    fn fits(&self, raw: i16) -> bool {
        self.raw(self.shown(raw)) == Some(raw)
    }
}

/// What it holds, as it came.
#[derive(Clone, Debug, Default, PartialEq)]
struct Held {
    profile: u8,
    active: u8,
    /// How many of its speeds are in use.
    count: usize,
    dpi: Vec<u16>,
    colors: Vec<Rgb>,
    rate: u8,
    more: BTreeMap<What, i16>,
    light: Option<[u8; 5]>,
    buttons: Vec<u16>,
    /// When it warns of an empty battery. It is told together with the sleep.
    warn: u8,
}
#[derive(Clone, Debug, PartialEq)]
struct Model {
    known: Known,
    /// The number its reports carry.
    report: u8,
    air: bool,
    /// The receiver can report more often than usual, and says so in a place of its own.
    fast: bool,
    extras: Vec<What>,
    light: bool,
    buttons: Vec<usize>,
    mouse: bool,
}
impl Model {
    fn has(&self, what: char) -> bool {
        self.known.has.contains(what)
    }
    /// Without an agreement about the step there are no speeds to show.
    fn stages(&self) -> usize {
        if self.known.dpi[2] > 0 { self.known.stages } else { 0 }
    }
    fn extra(&self) -> impl Iterator<Item = &'static Extra> + '_ {
        EXTRAS.iter().filter(|e| self.extras.contains(&e.what))
    }
    fn rates(&self) -> Vec<u16> {
        if self.fast { RATES.to_vec() } else { self.known.rates.clone() }
    }
    fn effect(&self, raw: u8) -> Option<&'static str> {
        self.known.effects.iter().find(|e| e.1 == raw || raw > 6 && e.0 == "Off").map(|e| e.0)
    }
    fn config(&self, h: &Held) -> Result<Config> {
        let step = self.known.dpi[2];
        let dpi: Vec<u32> = h.dpi.iter().take(h.count).map(|d| (u32::from(*d) + 1) * step).collect();
        let speeds = !dpi.is_empty();
        if speeds && (dpi.iter().any(|d| !(50..=70_000).contains(d)) || usize::from(h.active) > dpi.len()) {
            return Err(STRANGE.into());
        }
        let polling = if self.known.rates.is_empty() { 0 } else { *RATES.get(usize::from(h.rate)).ok_or(STRANGE)? };
        let light = h.light.filter(|_| self.light).and_then(|[mode, bright, r, g, b]| {
            Some(Light { effect: self.effect(mode)?.into(), color: [r, g, b], speed: 1, brightness: (u32::from(bright) * 100 / u32::from(self.known.bright)).min(100) as u8, keys: vec![] })
        });
        Ok(Config {
            profile: if self.known.profiles > 1 { h.profile } else { 0 },
            // While it is told by a button there is none in use.
            mouse: self.mouse.then(|| Mouse { active: if speeds { h.active.max(1) } else { 0 }, dpi, polling, lift: 0, snapping: false }),
            light,
            bindings: self.buttons.iter().map(|i| (SIDES[*i].1.into(), does(h.buttons[*i]))).collect(),
            more: self.extra().filter_map(|e| Some((e.id.into(), e.shown(*h.more.get(&e.what)?)))).collect(),
            ..Default::default()
        })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, h: &Held, new: &Config) -> Result<Held> {
        let old = self.config(h)?;
        let same = Config { mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        if same != *new || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) || old.light.is_some() != new.light.is_some() || old.mouse.is_some() != new.mouse.is_some() {
            return Err(INVALID.into());
        }
        keeps_a_click(&old, new)?;
        let mut out = h.clone();
        if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
            let [least, most, step] = self.known.dpi;
            let mut ok = b.lift == 0 && !b.snapping && (a.dpi.len() == b.dpi.len() || self.has('f') && (2..=4).contains(&b.dpi.len()));
            ok &= b.dpi.iter().enumerate().all(|(i, d)| a.dpi.get(i) == Some(d) || (least..=most).contains(d) && d.is_multiple_of(step));
            ok &= a.active == b.active || (1..=b.dpi.len()).contains(&b.active.into());
            ok &= usize::from(b.active) <= b.dpi.len() && (a.polling == b.polling || self.rates().contains(&b.polling));
            if !ok {
                return Err(INVALID.into());
            }
            out.count = b.dpi.len();
            for (i, d) in b.dpi.iter().enumerate().filter(|(i, d)| a.dpi.get(*i) != Some(*d)) {
                out.dpi[i] = (d / step - 1) as u16;
            }
            if a.active != b.active {
                out.active = b.active;
            }
            if a.polling != b.polling {
                out.rate = RATES.iter().position(|r| *r == b.polling).ok_or(INVALID)? as u8;
            }
        }
        for e in self.extra().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            out.more.insert(e.what, new.more.get(e.id).and_then(|n| e.raw(*n)).ok_or(INVALID)?);
        }
        if out.rate == 6 && out.more.get(&Motion) == Some(&1) && *h != out {
            return Err("Motion sync does not work at 8 kHz.".into());
        }
        if let (Some(a), Some(b), Some(l)) = (&old.light, &new.light, &mut out.light) {
            let mode = self.known.effects.iter().find(|e| e.0 == b.effect).ok_or(INVALID)?.1;
            if b.speed != 1 || b.brightness > 100 || !b.keys.is_empty() {
                return Err(INVALID.into());
            }
            if a.effect != b.effect {
                l[0] = mode;
            }
            if a.brightness != b.brightness {
                l[1] = ((u32::from(b.brightness) * u32::from(self.known.bright) + 50) / 100) as u8;
            }
            l[2..].copy_from_slice(&b.color);
        }
        for i in &self.buttons {
            let name = SIDES[*i].1;
            if let Some(to) = new.bindings.get(name).filter(|v| old.bindings.get(name) != Some(*v)) {
                out.buttons[*i] = code(to).ok_or(INVALID)?;
            }
        }
        Ok(out)
    }
    /// What to tell it, one after the other.
    fn changes(&self, now: &Held, to: &Held) -> Vec<Vec<u8>> {
        let mut out = vec![];
        let field = |n: usize| (self.known.stages + n) as u8;
        if now.count != to.count {
            out.push(vec![0x51, 0x31, 10, 0, to.count as u8]);
        }
        for i in (0..to.count).filter(|i| now.count != to.count || now.dpi[*i] != to.dpi[*i]) {
            let [low, high] = to.dpi[i].to_le_bytes();
            let mut b = vec![0x51, 0x31, i as u8, 0, low, high];
            // Without its colour it would get dark.
            b.extend(to.colors.get(i).into_iter().flatten());
            out.push(b);
        }
        if now.active != to.active {
            out.push(vec![0x51, 0x31, 9, 0, to.active - u8::from(self.has('a'))]);
        }
        for e in EXTRAS.iter().filter(|e| now.more.get(&e.what) != to.more.get(&e.what)) {
            let v = to.more[&e.what];
            let [low, high] = v.to_le_bytes();
            out.push(match e.what {
                Lift if self.has('L') => vec![0x51, 0x35, 0, 0, low],
                Lift => vec![0x51, 0x35, 255, 0, 255, low],
                Snap => vec![0x51, 0x31, field(2), 0, low],
                Turn => vec![0x51, 0x31, 11, 0, low, high],
                Motion => vec![0x51, 0x31, 18, 0, low],
                Delay => vec![0x51, 0x31, field(1), 0, low],
                Sleep => vec![0x51, 0x37, 0, 0, low, 0, to.warn],
            });
        }
        if let (Some(a), Some(b)) = (now.light, to.light) {
            if a != b {
                // The one with a speed gets the middle one.
                let speed = match self.effect(b[0]) {
                    Some("Wave") if self.known.stages == 2 => 0x64,
                    Some("Wave") => 7,
                    _ => 0,
                };
                out.push([&[0x51, 0x28, self.known.zone, 0], &b[..], &[0, 0, speed]].concat());
            }
        }
        for i in self.buttons.iter().filter(|i| now.buttons[**i] != to.buttons[**i]) {
            let [low, high] = to.buttons[*i].to_le_bytes();
            out.push(vec![0x51, 0x21, 0, 0, SIDES[*i].0, 1, low, high]);
        }
        if now.rate != to.rate {
            out.push(vec![0x51, 0x31, field(0), 0, to.rate]);
        }
        out
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let k = &self.known;
        let choice = |e: &Extra| Choice { id: e.id, name: e.name, note: e.note, names: e.names.iter().map(|n| n.1).collect(), range: e.range, unit: e.unit };
        let actions = || grouped(DOES[..9].iter().map(|d| d.1.into()).collect(), MEDIA.iter().map(|m| m.1.into()).collect(), |n| code(n).is_some());
        let limits = Limits {
            dpi: if self.stages() > 0 { k.dpi } else { [0; 3] },
            stages: if self.has('f') { vec![2, 3, 4] } else if self.stages() > 0 { vec![self.stages() as u8] } else { vec![] },
            rates: self.rates(), effects: if self.light { k.effects.iter().map(|e| e.0.into()).collect() } else { vec![] },
            buttons: self.buttons.iter().map(|i| SIDES[*i].1.into()).collect(), actions: if self.buttons.is_empty() { vec![] } else { actions() }, more: self.extra().map(choice).collect(), ..Default::default()
        };
        let capabilities = [
            ("battery", self.has('b') || self.has('q') || self.has('Q')), ("dpi", self.mouse && self.stages() > 0), ("polling", self.mouse && !k.rates.is_empty()), ("lighting", self.light),
            ("brightness", self.light), ("buttons", !self.buttons.is_empty()), ("more", !self.extras.is_empty()), ("profiles", k.profiles > 1),
        ];
        Device {
            id, model: k.name.into(), kind: "mouse", connection: if self.report == OMNI && k.id != HARPE_II { "Omni 2.4 GHz" } else if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"),
            battery: None, charging: false, capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits, profiles: k.profiles, rules: Rules::default(), error: None,
        }
    }
}

/// The way there, without the number of the report.
trait Pipe {
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>>;
}
struct Link<P> {
    pipe: P,
    model: Model,
}
const SAVE: [u8; 2] = [0x50, 3];
impl<P: Pipe> Link<P> {
    /// It answers everything, also what it is told.
    fn ask(&self, b: &[u8]) -> Result<Vec<u8>> {
        // Of what it holds there are several parts, and the answer says which one it is.
        let part = if b[0] == 0x12 && matches!(b[1], 0 | 4) { 3 } else { 2 };
        let mut slept = false;
        for _ in 0..3 {
            for _ in 0..8 {
                if self.pipe.get(0)?.is_none() {
                    break;
                }
            }
            self.pipe.put(b)?;
            for _ in 0..4 {
                let Some(a) = self.pipe.get(300)? else { break };
                if a.len() < 32 {
                    continue;
                }
                if a[..2] == [0xff, 0xaa] {
                    // The first question often only wakes it.
                    if slept {
                        return Err(OFFLINE.into());
                    }
                    slept = true;
                    break;
                }
                if a[..part] == b[..part] {
                    return Ok(a);
                }
            }
        }
        Err(OFFLINE.into())
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let m = &self.model;
        let quarters = m.has('q') || m.has('Q');
        if !quarters && !m.has('b') {
            return Err(INVALID.into());
        }
        let b = self.ask(&[0x12, 7])?;
        let level = b[if m.has('Q') { 6 } else { 4 }];
        let charging = !m.has('Q') && b[9] > 0;
        if m.air && level == 0 && !charging {
            // The receiver answers for a mouse that is not there.
            return Err(OFFLINE.into());
        }
        Ok((level.checked_mul(if quarters { 25 } else { 1 }).filter(|v| (1..=100).contains(v)), charging))
    }
    fn held(&self) -> Result<Held> {
        let (m, k) = (&self.model, &self.model.known);
        if !m.mouse && !m.light && m.extras.is_empty() && m.buttons.is_empty() && k.profiles == 1 {
            // There is nothing to set. Whether it is there is all that counts.
            return self.ask(&[0x12, 0, 0]).map(|_| Held::default());
        }
        let state = self.ask(&[0x12, 0, 0])?;
        let word = |b: &[u8], at: usize| u16::from_le_bytes([b[at], b[at + 1]]);
        let settings = if k.stages > 0 { self.ask(&[0x12, 4, 0])? } else { vec![0; 64] };
        let field = |n: usize| settings[4 + 2 * (k.stages + n)];
        let n = m.stages();
        let dpi = if m.has('x') && n > 0 {
            // Across and down on their own.
            let b = self.ask(&[0x12, 4, 2])?;
            (0..n).map(|i| word(&b, 4 + 4 * i)).collect()
        } else {
            (0..n).map(|i| word(&settings, 4 + 2 * i)).collect()
        };
        let colors = if m.has('c') && n > 0 {
            let b = self.ask(&[0x12, 4, 3])?;
            (0..n).map(|i| [b[4 + 3 * i], b[5 + 3 * i], b[6 + 3 * i]]).collect()
        } else {
            vec![]
        };
        let count = if m.has('f') { usize::from(state[18]) } else { n };
        if count > n || state[k.at] >= k.profiles.max(8) {
            return Err(STRANGE.into());
        }
        let mut more = BTreeMap::new();
        let mut warn = 0;
        for e in m.extra() {
            let v = match e.what {
                Lift => self.ask(&[0x12, 6])?[if m.has('L') { 4 } else { 7 }].into(),
                Snap => field(2).into(),
                Turn => word(&settings, 18) as i16,
                Motion => self.ask(&[0x12, 4, 4])?[4].into(),
                Delay => field(1).into(),
                Sleep => {
                    let b = self.ask(&[0x12, 7])?;
                    warn = b[if m.has('Q') { 5 } else { 6 }];
                    b[if m.has('Q') { 4 } else { 5 }].into()
                }
            };
            more.insert(e.what, v);
        }
        let light = if m.light { self.ask(&[0x12, 3, 0])?[4..9].try_into().ok() } else { None };
        let buttons = if m.buttons.is_empty() { vec![] } else { self.keys()? };
        let rate = field(0);
        let rate = if m.fast && rate >> 4 > 0 { rate >> 4 } else { rate & 7 };
        Ok(Held { profile: state[k.at], active: state[k.at + 1], count, dpi, colors, rate: if k.rates.is_empty() { 0 } else { rate }, more, light, buttons, warn })
    }
    fn keys(&self) -> Result<Vec<u16>> {
        let b = self.ask(&[0x12, 5, 0])?;
        Ok((0..self.model.known.buttons).map(|i| u16::from_le_bytes([b[4 + 2 * i], b[5 + 2 * i]])).collect())
    }

    fn know(pipe: P, known: &Known, report: u8, air: bool) -> Result<Self> {
        let extras = EXTRAS.iter().filter(|e| known.has.contains(e.has)).map(|e| e.what).collect();
        let model = Model { report, air, fast: false, extras, light: !known.effects.is_empty(), buttons: (0..known.buttons).collect(), mouse: known.stages > 0, known: known.clone() };
        let mut link = Link { pipe, model };
        if ["b", "q", "Q"].iter().any(|b| known.has.contains(b)) {
            link.battery()?;
        }
        if report == OMNI && known.id != HARPE_II {
            link.model.fast = link.ask(&[0x7d, 0x20, 2]).is_ok_and(|b| b[4] == 1);
        }
        // What does not answer, or not with sense, is left out.
        link.ask(&[0x12, 0, 0])?;
        for (what, question) in [(Lift, [0x12, 6, 0]), (Motion, [0x12, 4, 4])] {
            if link.model.extras.contains(&what) && link.ask(&question[..if what == Lift { 2 } else { 3 }]).is_err() {
                link.model.extras.retain(|e| *e != what);
            }
        }
        link.model.light &= link.ask(&[0x12, 3, 0]).is_ok();
        let keys = if known.buttons > 0 { link.keys().unwrap_or_default() } else { vec![] };
        let named = |v: &u16| !does(*v).starts_with("Other");
        link.model.buttons = (0..keys.len()).filter(|i| named(&keys[*i])).collect();
        if !keys.contains(&DOES[0].0) {
            link.model.buttons.clear();
        }
        let held = match link.held() {
            Ok(h) => h,
            Err(e) if e == OFFLINE => return Err(e),
            Err(_) => {
                link.model.mouse = false;
                let m = &mut link.model;
                m.known.stages = 0;
                m.known.rates.clear();
                m.known.has = if m.has('b') { "b" } else if m.has('q') { "q" } else { "" };
                m.known.profiles = 1;
                m.extras.clear();
                m.buttons.clear();
                m.light = false;
                return Ok(link);
            }
        };
        let m = &mut link.model;
        m.extras = EXTRAS.iter().filter(|e| held.more.get(&e.what).is_some_and(|v| e.fits(*v))).map(|e| e.what).collect();
        m.light = held.light.is_some_and(|l| m.effect(l[0]).is_some() && l[1] <= m.known.bright);
        if held.profile >= m.known.profiles {
            m.known.profiles = 1;
        }
        m.mouse = m.config(&held).is_ok_and(|c| c.mouse.is_some_and(|c| !c.dpi.is_empty() || c.polling > 0));
        if let Some(rate) = RATES.get(usize::from(held.rate)).filter(|r| m.mouse && !m.known.rates.is_empty() && !m.known.rates.contains(r)) {
            m.known.rates.push(*rate);
            m.known.rates.sort_unstable();
        }
        Ok(link)
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let m = &self.model;
        let now = self.held()?;
        if m.config(&now)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        if old.profile != new.profile {
            let only = Config { profile: new.profile, ..old.clone() };
            if new.profile >= m.known.profiles || *new != only {
                return Err(if new.profile >= m.known.profiles { INVALID } else { "Switch profiles separately." }.into());
            }
            self.ask(&[0x50, 2, new.profile])?;
            self.ask(&SAVE)?;
            return Ok(());
        }
        let to = m.edit(&now, new)?;
        let changes = m.changes(&now, &to);
        if changes.is_empty() {
            return Ok(());
        }
        for b in &changes {
            self.ask(b)?;
        }
        self.ask(&SAVE)?;
        Ok(())
    }
    fn verify(&self, old: &Config, new: &Config) -> Result<()> {
        let now = self.held()?;
        let ok = if old.profile != new.profile { now.profile == new.profile } else { self.model.edit(&now, new).is_ok_and(|to| to == now) };
        if ok { Ok(()) } else { Err("The mouse did not take it. Try again.".into()) }
    }
}

struct Wire {
    device: HidDevice,
    report: u8,
}
impl Pipe for Wire {
    fn put(&self, b: &[u8]) -> Result<()> {
        let mut all = [&[self.report], b].concat();
        all.resize(64, 0);
        self.device.write(&all).map(|_| ()).map_err(|_| OFFLINE.into())
    }
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>> {
        let mut b = [0; 65];
        let n = self.device.read_timeout(&mut b, ms).map_err(|_| OFFLINE)?;
        let numbered = usize::from(self.report > 0);
        if n > 0 && numbered > 0 && b[0] != self.report {
            // Something else it wanted to say.
            return Ok(Some(vec![]));
        }
        Ok((n > numbered).then(|| b[numbered..n].to_vec()))
    }
}

/// The model, the number of its reports, and whether it stands behind a receiver.
type Found = (&'static Known, u8, bool);
fn part(d: &DeviceInfo) -> Option<Found> {
    if d.vendor_id() != ASUS || d.usage_page() < 0xff00 {
        return None;
    }
    let k = library(d.product_id())?;
    let fits = if k.id == HARPE_II { d.interface_number() == 2 } else { (d.usage_page(), d.usage()) == (0xff01, 1) && k.part.is_none_or(|p| p == d.interface_number()) };
    fits.then_some((k, if k.id == HARPE_II { OMNI } else { 0 }, k.air))
}
fn behind(api: &HidApi, d: &DeviceInfo) -> Option<(Found, CString)> {
    let path = asus::path(d);
    if (d.vendor_id(), d.product_id()) != (ASUS, asus::OMNI) || !path.contains("mi_02&col03") {
        return None;
    }
    let same = |r: &&DeviceInfo| (r.vendor_id(), r.product_id()) == (ASUS, asus::OMNI) && asus::path(r).contains("mi_02&col01") && asus::instance(&asus::path(r)) == asus::instance(&path);
    let receiver: CString = api.device_list().find(same)?.path().into();
    let lock = gate(&asus::key(&receiver.to_string_lossy().to_ascii_lowercase()));
    let _guard = lock.lock().unwrap();
    let k = asus::paired(api, &receiver).ok()?.into_iter().find_map(library)?;
    Some(((k, OMNI, true), receiver))
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    d.vendor_id() == ASUS && (d.product_id() == asus::OMNI || part(d).is_some_and(|p| p.2))
}
fn wire(api: &HidApi, d: &DeviceInfo, report: u8) -> Result<Wire> {
    if !outputs(d).contains(&report) {
        return Err(INVALID.into());
    }
    let device = d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?;
    Ok(Wire { device, report })
}

/// Those that answered once, with their number.
static KNOWN: LazyLock<Mutex<HashMap<CString, (u16, Model)>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<Link<Wire>> {
    let (id, model) = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    if model.report == OMNI && id != HARPE_II {
        // Another one may belong to the receiver by now.
        let receiver = t.receiver.as_ref().ok_or(OFFLINE)?;
        if !asus::paired(&api, receiver)?.contains(&id) {
            KNOWN.lock().unwrap().remove(&t.path);
            return Err(OFFLINE.into());
        }
    }
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    Ok(Link { pipe: wire(&api, d, model.report)?, model })
}
impl Provider for Rog {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| d.vendor_id() == ASUS) {
            let direct = part(d).map(|p| (p, d.path().to_owned()));
            let Some(((k, report, air), receiver)) = direct.or_else(|| behind(api, d)) else { continue };
            // One with a rare edition that counts its speed in another way says so in its name.
            let rare = k.id == HARPE_II && d.product_string().unwrap_or_default().to_lowercase().contains("extreme");
            let known = KNOWN.lock().unwrap().get(d.path()).filter(|m| m.0 == k.id).cloned();
            let model = match known {
                Some((_, m)) => m,
                None => {
                    let mut k = k.clone();
                    if rare {
                        (k.name, k.dpi) = ("ROG Harpe II Extreme", [0; 3]);
                    }
                    let Ok(link) = wire(api, d, report).and_then(|w| Link::know(w, &k, report, air)) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), (k.id, link.model.clone()));
                    link.model
                }
            };
            let id = named("rog", d);
            let omni = report == OMNI && k.id != HARPE_II;
            let physical = if omni { asus::key(&receiver.to_string_lossy().to_ascii_lowercase()) } else { id.clone() };
            found.push(Target { device: model.device(id, d.release_number()), path: d.path().into(), physical, report, receiver: air.then_some(receiver), provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = open(t)?;
        link.model.config(&link.held()?)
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
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    /// Holds all of it in the places where a real one tells it.
    struct Fake {
        k: Known,
        fast: bool,
        state: RefCell<[u8; 64]>,
        settings: RefCell<[u8; 64]>,
        speeds: RefCell<[u8; 64]>,
        colors: RefCell<[u8; 64]>,
        motion: Cell<u8>,
        lift: Cell<u8>,
        light: Cell<[u8; 5]>,
        keys: RefCell<[u8; 64]>,
        power: RefCell<[u8; 64]>,
        out: RefCell<VecDeque<Vec<u8>>>,
        online: Cell<bool>,
        /// It only wakes from the first question.
        slept: Cell<bool>,
        told: RefCell<Vec<Vec<u8>>>,
        saved: Cell<bool>,
    }
    fn fake(k: &Known) -> Fake {
        let has = |c: char| k.has.contains(c);
        let (mut state, mut settings, mut speeds, mut colors, mut keys, mut power) = ([0; 64], [0; 64], [0; 64], [0; 64], [0; 64], [0; 64]);
        (state[k.at], state[k.at + 1], state[18]) = (0, 2, k.stages as u8);
        for i in 0..k.stages {
            let raw = (800 * (i as u16 + 1) / k.dpi[2].max(50) as u16 - 1).to_le_bytes();
            settings[4 + 2 * i..][..2].copy_from_slice(&raw);
            speeds[4 + 4 * i..][..2].copy_from_slice(&raw);
            speeds[6 + 4 * i..][..2].copy_from_slice(&raw);
            colors[4 + 3 * i..][..3].copy_from_slice(&[i as u8 + 1, 7, 9]);
        }
        for (n, v) in [(0, 3), (1, 2), (2, 0)] {
            settings[4 + 2 * (k.stages + n)] = v;
        }
        if has('t') {
            settings[18..20].copy_from_slice(&(-5i16).to_le_bytes());
        }
        for (i, s) in SIDES.iter().enumerate() {
            keys[4 + 2 * i..][..2].copy_from_slice(&[s.0, 1]);
        }
        let quarter = has('q') || has('Q');
        let level = if quarter { 3 } else { 75 };
        if has('Q') { (power[4], power[6]) = (3, level) } else { (power[4], power[5], power[6], power[9]) = (level, 3, if quarter { 1 } else { 20 }, 1) }
        Fake {
            k: k.clone(), fast: false, state: state.into(), settings: settings.into(), speeds: speeds.into(), colors: colors.into(), motion: 0.into(), lift: 1.into(),
            light: [0, k.bright / 2, 10, 20, 30].into(), keys: keys.into(), power: power.into(), out: VecDeque::new().into(), online: true.into(), slept: true.into(), told: vec![].into(), saved: true.into(),
        }
    }
    impl Pipe for Fake {
        fn get(&self, _: i32) -> Result<Option<Vec<u8>>> {
            Ok(self.out.borrow_mut().pop_front())
        }
        fn put(&self, b: &[u8]) -> Result<()> {
            let mut out = self.out.borrow_mut();
            if !self.online.get() || self.slept.replace(false) {
                let mut a = vec![0xff, 0xaa];
                a.resize(63, 0);
                out.push_back(a);
                return Ok(());
            }
            // Now and then it says something on its own.
            out.push_back([&[0x12, 1][..], &[0; 61]].concat());
            let (k, at) = (&self.k, |i: usize| b.get(i).copied().unwrap_or(0));
            let mut a = [0; 64];
            match (b[0], b[1], at(2)) {
                (0x12, 0, 0) => a = *self.state.borrow(),
                (0x12, 4, 0) => a = *self.settings.borrow(),
                (0x12, 4, 2) if k.has.contains('x') => a = *self.speeds.borrow(),
                (0x12, 4, 3) if k.has.contains('c') => a = *self.colors.borrow(),
                (0x12, 4, 4) if k.has.contains('m') => a[4] = self.motion.get(),
                (0x12, 6, _) => a[if k.has.contains('L') { 4 } else { 7 }] = self.lift.get(),
                (0x12, 3, 0) => a[4..9].copy_from_slice(&self.light.get()),
                (0x12, 5, 0) => a = *self.keys.borrow(),
                (0x12, 7, _) => a = *self.power.borrow(),
                (0x7d, 0x20, 2) => a[4] = self.fast.into(),
                (0x50, 3, _) => self.saved.set(true),
                (0x50, 2, p) => self.state.borrow_mut()[k.at] = p,
                (0x51, what, first) => {
                    self.told.borrow_mut().push(b.to_vec());
                    self.saved.set(false);
                    let n = k.stages;
                    let mut settings = self.settings.borrow_mut();
                    match (what, usize::from(first)) {
                        (0x31, i) if i < n => {
                            settings[4 + 2 * i..][..2].copy_from_slice(&b[4..6]);
                            self.speeds.borrow_mut()[4 + 4 * i..][..2].copy_from_slice(&b[4..6]);
                            assert_eq!(b.len(), if k.has.contains('c') { 9 } else { 6 });
                            if b.len() > 6 {
                                self.colors.borrow_mut()[4 + 3 * i..][..3].copy_from_slice(&b[6..]);
                            }
                        }
                        (0x31, i) if i == n && self.fast => settings[4 + 2 * i] = if b[4] > 3 { b[4] << 4 | 3 } else { b[4] },
                        (0x31, i) if i < n + 3 => settings[4 + 2 * i] = b[4],
                        (0x31, 9) => self.state.borrow_mut()[k.at + 1] = b[4] + u8::from(k.has.contains('a')),
                        (0x31, 10) => self.state.borrow_mut()[18] = b[4],
                        (0x31, 11) => settings[18..20].copy_from_slice(&b[4..6]),
                        (0x31, 18) => self.motion.set(b[4]),
                        (0x35, 0) => self.lift.set(b[4]),
                        (0x35, 255) => self.lift.set(b[5]),
                        (0x37, 0) => {
                            let at = if k.has.contains('Q') { 4 } else { 5 };
                            assert_eq!(b[6], self.power.borrow()[at + 1]);
                            self.power.borrow_mut()[at] = b[4];
                        }
                        (0x28, _) => self.light.set(b[4..9].try_into().unwrap()),
                        (0x21, 0) => {
                            let i = SIDES.iter().position(|s| [s.0, 1] == b[4..6]).unwrap();
                            self.keys.borrow_mut()[4 + 2 * i..][..2].copy_from_slice(&b[6..8]);
                        }
                        _ => panic!("{b:02x?}"),
                    }
                }
                _ => {
                    a[..2].copy_from_slice(&[0xff, 0xaa]);
                    out.push_back(a.into());
                    return Ok(());
                }
            }
            a[..b.len().min(3)].copy_from_slice(&b[..b.len().min(3)]);
            out.push_back(a.into());
            Ok(())
        }
    }
    fn link(k: &Known, report: u8, fast: bool) -> Link<Fake> {
        Link::know(Fake { fast, ..fake(k) }, k, report, k.air).unwrap()
    }
    fn read(link: &Link<Fake>) -> Config {
        link.model.config(&link.held().unwrap()).unwrap()
    }

    #[test]
    fn every_line_of_the_list_is_good() {
        let ids: HashSet<_> = LIBRARY.iter().map(|k| k.id).collect();
        assert!(ids.len() == LIBRARY.len() && ids.len() > 65 && !ids.contains(&asus::OMNI) && !ids.contains(&0x1b63) && !ids.contains(&0x1b65));
        for k in LIBRARY.iter() {
            let [least, most, step] = k.dpi;
            assert!(step == 0 && most == 0 || [50, 100].contains(&step) && least >= step && most <= 42_000 && most.is_multiple_of(step), "{}", k.name);
            assert!(k.stages <= 4 && (k.rates.is_empty() || matches!(k.stages, 2 | 4)) && matches!(k.at, 9 | 10) && (1..=5).contains(&k.profiles) && k.buttons <= 8);
            assert!(k.rates.iter().all(|r| RATES.contains(r)) && k.has.chars().all(|c| "xcfstdlLmzbqQa".contains(c)) && matches!(k.bright, 0 | 4 | 100));
            assert!(k.effects.is_empty() == (k.bright == 0) && k.effects.iter().all(|e| e.1 <= 6 || e.0 == "Off") && !k.has.contains('t') | (k.stages == 4));
            let link = link(k, 0, false);
            let (device, c) = (link.model.device("x".into(), 1), read(&link));
            assert!(link.pipe.told.borrow().is_empty());
            assert_eq!(device.limits.more.len(), EXTRAS.iter().filter(|e| k.has.contains(e.has)).count(), "{}", k.name);
            assert_eq!((device.capabilities.contains(&"lighting"), device.limits.buttons.len(), c.bindings.len()), (!k.effects.is_empty(), k.buttons, k.buttons));
            if let Some(mouse) = &c.mouse {
                assert_eq!(mouse.dpi, if step > 0 { (1..=k.stages as u32).map(|i| 800 * i).collect() } else { vec![] }, "{}", k.name);
                assert_eq!((mouse.polling, mouse.active), (if k.rates.is_empty() { 0 } else { 1000 }, if step > 0 { 2 } else { 0 }));
            }
            assert!(c.bindings.iter().all(|(a, b)| b == match &a[..] { "Left button" => "Left click", "Right button" => "Right click", "Middle button" => "Middle click", "Back button" => "Back", "Forward button" => "Forward", "DPI button" => "DPI switch", "Wheel up" => "Scroll up", _ => "Scroll down" }));
            if device.capabilities.contains(&"battery") {
                assert_eq!(link.battery().unwrap(), (Some(75), !k.has.contains('Q')));
            }
        }
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        // The booster belongs to the Omni receiver.
        for (k, fast) in LIBRARY.iter().flat_map(|k| [(k, false), (k, k.id != HARPE_II)]) {
            let link = link(k, if fast { OMNI } else { 0 }, fast);
            let m = &link.model;
            let device = m.device("x".into(), 1);
            let step = |change: &dyn Fn(&mut Config), count: usize| {
                let old = read(&link);
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                link.verify(&old, &new).unwrap_or_else(|e| panic!("{e} {} {new:?} {:?} {:02x?}", k.name, read(&link), link.pipe.told.borrow()));
                assert!(link.pipe.told.borrow().len() == count && link.pipe.saved.get(), "{} {new:?} {:02x?}", k.name, link.pipe.told.borrow());
                assert_eq!(read(&link), new, "{}", k.name);
            };
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            step(&|_| {}, 0);
            if device.capabilities.contains(&"dpi") {
                step(&|c| mouse(c, &|m| m.dpi[1] = 1200), 1);
                step(&|c| mouse(c, &|m| m.dpi[0] = k.dpi[1]), 1);
                step(&|c| mouse(c, &|m| m.active = 1), 1);
            }
            if k.has.contains('f') {
                step(&|c| mouse(c, &|m| { m.dpi.truncate(2); }), 3);
                step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![400, 800, 1600], 3)), 5);
            }
            for rate in &device.limits.rates {
                if device.capabilities.contains(&"polling") && read(&link).mouse.unwrap().polling != *rate {
                    step(&|c| mouse(c, &|m| m.polling = *rate), 1);
                }
            }
            if device.capabilities.contains(&"polling") {
                step(&|c| mouse(c, &|m| m.polling = 500), 1);
            }
            for e in &device.limits.more {
                for to in if e.names.is_empty() { vec![e.range[1], e.range[0]] } else { (0..e.names.len() as i32).rev().collect() } {
                    step(&|c| { c.more.insert(e.id.into(), to); }, usize::from(read(&link).more[e.id] != to));
                }
            }
            for effect in device.limits.effects.iter().rev() {
                step(&|c| c.light.as_mut().unwrap().effect = effect.clone(), usize::from(read(&link).light.unwrap().effect != *effect));
                step(&|c| c.light.as_mut().unwrap().color[1] ^= 1, 1);
            }
            if m.light {
                step(&|c| c.light.as_mut().unwrap().brightness = 25, 1);
            }
            if !m.buttons.is_empty() {
                step(&|c| { c.bindings.insert("Back button".into(), "F13".into()); c.bindings.insert("Right button".into(), "Volume up".into()); }, 2);
                step(&|c| { c.bindings.insert("Back button".into(), "Left click".into()); c.bindings.insert("Left button".into(), "Nothing".into()); }, 2);
            }
            if k.profiles > 1 {
                step(&|c| c.profile = 1, 0);
            }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for k in LIBRARY.iter() {
            let link = link(k, 0, false);
            let old = read(&link);
            let with = |change: &dyn Fn(&mut Config)| {
                let mut c = old.clone();
                change(&mut c);
                c
            };
            let mouse = |change: &dyn Fn(&mut Mouse)| with(&|c| if let Some(m) = &mut c.mouse { change(m) } else { c.sleep = 3 });
            let light = |change: &dyn Fn(&mut Light)| with(&|c| if let Some(l) = &mut c.light { change(l) } else { c.sleep = 3 });
            for wrong in [
                mouse(&|m| m.dpi = vec![800; 5]), mouse(&|m| m.dpi = vec![75, 800, 800, 800]), mouse(&|m| m.dpi = vec![42_050; 4]), mouse(&|m| m.active = 5), mouse(&|m| m.polling = 333), mouse(&|m| m.lift = 1),
                light(&|l| l.effect = "Party".into()), light(&|l| l.brightness = 101), light(&|l| l.speed = 2), with(&|c| { c.more.insert("party".into(), 1); }), with(&|c| { c.more.insert("snap".into(), 2); }),
                with(&|c| { c.more.insert("debounce".into(), 13); }), with(&|c| { c.more.insert("turn".into(), 21); }), with(&|c| { c.more.insert("sleep".into(), 6); }),
                with(&|c| { c.bindings.insert("Left button".into(), "Nothing".into()); }), with(&|c| { c.bindings.insert("Right button".into(), "Ctrl+C".into()); }), with(&|c| c.profile = 5),
                with(&|c| (c.profile, c.sleep) = (1, 5)),
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{} {wrong:?}", k.name);
            }
            link.pipe.online.set(false);
            assert!(link.held().is_err() && link.battery().is_err() && link.pipe.told.borrow().is_empty());
        }
        // A receiver answers for a mouse that is not there.
        let k = library(0x1a94).unwrap();
        let away = fake(k);
        *away.power.borrow_mut() = [0; 64];
        assert_eq!(Link::know(away, k, 0, true).err().unwrap(), OFFLINE);
        // One with values nobody knows only shows what is sure.
        let odd = fake(k);
        odd.state.borrow_mut()[k.at] = 200;
        assert_eq!(Link::know(odd, k, 0, true).unwrap().model.device("x".into(), 1).capabilities, ["battery"]);
        let odd = fake(k);
        odd.settings.borrow_mut()[14] = 0;
        odd.lift.set(9);
        odd.light.set([9, 200, 0, 0, 0]);
        let link = Link::know(odd, k, 0, true).unwrap();
        assert!(!link.model.light && !link.model.extras.contains(&Delay) && !link.model.extras.contains(&Lift) && link.model.extras.contains(&Snap) && link.model.mouse);
    }

    #[test]
    fn names_lead_back_to_what_they_mean() {
        for n in DOES.iter().chain(&MEDIA).map(|d| d.1).chain(["A", "F13", "Enter"]) {
            assert_eq!(does(code(n).unwrap()), n);
        }
        assert_eq!((does(0), does(0xf2), does(0x1c0), code("Ctrl+C"), code("Next track")), ("Nothing".into(), "Other 00F2".into(), "Other 01C0".into(), None, None));
    }
}
