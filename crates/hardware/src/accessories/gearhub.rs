//! Mice of RongYuan, which AJAZZ, Attack Shark, Lingbao, Xinmeng and others put their name on.
//!
//! They hold their answer ready to be fetched. A receiver passes nothing on by itself: it is told
//! whom to ask, says when it is ready, and hands the answer over when it is asked for it.
//! The facts come from the notes of OpenMouse, with answers of real ones, and from sharkfin and
//! ajazz-control-center (both GPL-3.0). Where they disagree, the value is left out.
use super::*;
use compx::{Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::cell::Cell;

pub struct GearHub;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The mouse does not answer. Move it, then try again.";
const RONGYUAN: u16 = 0x3151;
/// Whether it is a receiver, of the newer kind, and how often it can report.
const PRODUCTS: [(u16, bool, bool, u16); 6] = [
    (0x4026, false, false, 1000), (0x402d, true, false, 8000), (0x5007, true, false, 8000), (0x4027, true, false, 1000), (0x5043, false, true, 1000), (0x5045, true, true, 1000),
];

/// Its number, its name, its most DPI, how many steps to be lifted, whether the two buttons at the
/// side are the other way round, and whether unused stages are zero.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Known { id: u32, name: &'static str, dpi: u32, lift: usize, turned: bool, zeros: bool }
const fn known(id: u32, name: &'static str, dpi: u32, lift: usize, turned: bool) -> Known {
    Known { id, name, dpi, lift, turned, zeros: turned }
}
const MODELS: [Known; 12] = [
    known(1643, "Attack Shark R3", 26_000, 2, false), known(3485, "Attack Shark R3", 26_000, 2, false), known(3309, "Attack Shark R3", 42_000, 3, false),
    known(3310, "Attack Shark R3", 42_000, 3, false), known(1893, "Attack Shark R2", 42_000, 3, false), known(3009, "Attack Shark R2", 42_000, 3, false),
    known(1660, "Attack Shark X3 Pro", 26_000, 2, false), known(2285, "Lingbao M5 Pro", 26_000, 2, false), known(1755, "AJAZZ AJ159 Apex", 42_000, 3, true),
    known(2349, "AJAZZ AJ159 Apex", 42_000, 3, true), known(1851, "AJAZZ AJ179 Pro", 26_000, 2, true), known(3854, "Xinmeng M3", 24_000, 0, true),
];
/// What every one of them can do at least.
const LEAST: u32 = 12_000;

const RATES: [(u8, u16); 7] = [(8, 125), (4, 250), (2, 500), (1, 1000), (132, 2000), (130, 4000), (129, 8000)];
const NAPS: [(u16, &str); 9] =
    [(0, "Never"), (15, "15 s"), (20, "20 s"), (30, "30 s"), (60, "1 min"), (120, "2 min"), (300, "5 min"), (600, "10 min"), (1800, "30 min")];
const HEIGHTS: [&[&str]; 4] = [&[], &[], &["Low", "High"], &["Low", "Medium", "High"]];

type Code = [u8; 4];
const DOES: [(Code, &str); 10] = [
    ([1, 0, 0xf0, 0], CLICKS[0]), ([1, 0, 0xf1, 0], CLICKS[1]), ([1, 0, 0xf2, 0], CLICKS[2]), ([1, 0, 0xf3, 0], CLICKS[3]), ([1, 0, 0xf4, 0], CLICKS[4]),
    ([1, 0, 0xf9, 1], "Scroll up"), ([1, 0, 0xf9, 0xff], "Scroll down"), ([20, 0, 0, 0], "DPI switch"), ([20, 0, 1, 0], "DPI up"), ([0; 4], "Nothing"),
];
const MEDIA: Names = &[(0xcd, "Play / pause"), (0xe2, "Mute"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track")];
fn code(name: &str) -> Option<Code> {
    let own = DOES.iter().find(|d| d.1 == name).map(|d| d.0);
    let media = || MEDIA.iter().find(|m| m.1 == name).map(|m| [3, 0, m.0, 0]);
    // One key can be held along, not two.
    let key = || match via::code(name, 0)?.to_be_bytes() {
        [0, key @ (4..=0xa4 | 0xe0..=0xe7)] => Some([0, 0, key, 0]),
        [held @ (1 | 2 | 4 | 8), key @ 4..=0xa4] => Some([0, 0xe0 + held.trailing_zeros() as u8, key, 0]),
        _ => None,
    };
    own.or_else(media).or_else(key)
}
fn does(c: Code) -> String {
    let own = DOES.iter().find(|d| d.0 == c).map(|d| d.1.to_string());
    let media = || MEDIA.iter().find(|m| [3, 0, m.0, 0] == c).map(|m| m.1.to_string());
    let key = || match c {
        [0, 0, key, 0] => Some(via::name(key.into(), 0)),
        [0, held @ 0xe0..=0xe3, key, 0] => Some(via::name(u16::from_be_bytes([1 << (held - 0xe0), key]), 0)),
        _ => None,
    };
    own.or_else(media).or_else(key).filter(|n| code(n) == Some(c)).unwrap_or_else(|| c.iter().fold("Other ".into(), |s, b| s + &format!("{b:02X}")))
}
const SIDES: [&str; 6] = ["Left button", "Right button", "Middle button", "Back button", "Forward button", "DPI button"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Lift,
    Snap,
    Ripple,
    Sleep,
    Delay,
}
use What::*;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extra { id: &'static str, name: &'static str, note: &'static str, what: What }
const EXTRAS: [Extra; 5] = [
    Extra { id: "lift", name: "Lift-off distance", note: "How high it can be lifted and still move the pointer.", what: Lift },
    Extra { id: "snap", name: "Angle snapping", note: "Straightens lines that are almost straight.", what: Snap },
    Extra { id: "ripple", name: "Ripple control", note: "Smooths small waves at a high DPI.", what: Ripple },
    Extra { id: "sleep", name: "Sleeps after", note: "", what: Sleep },
    Extra { id: "debounce", name: "Click delay", note: "", what: Delay },
];

#[derive(Clone, Debug, PartialEq)]
struct Model {
    id: u32,
    known: Option<Known>,
    name: String,
    air: bool,
    newer: bool,
    dpi: u32,
    rates: Vec<u16>,
    extras: Vec<Extra>,
    buttons: bool,
    settings: bool,
}
/// What it holds, as it came.
#[derive(Clone, Debug, Default, PartialEq)]
struct Sheet {
    options: Vec<u8>,
    dpi: Vec<u8>,
    keys: Vec<u8>,
}
const PROFILE: usize = 8;
const ACROSS: usize = 8;
const DOWN: usize = 24;
const COLORS: usize = 40;
const WAVE: u8 = 4;
fn word(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn put(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}
impl Model {
    fn at(&self, what: What) -> usize {
        match (what, self.newer) {
            (Lift, false) => 52,
            (Lift, true) => 16,
            (Snap, false) => 53,
            (Snap, true) => 17,
            (Ripple, false) => 12,
            (Ripple, true) => 18,
            (Sleep, false) => 44,
            (Sleep, true) => 11,
            (Delay, false) => 10,
            (Delay, true) => 9,
        }
    }
    fn rate_at(&self) -> usize {
        if self.newer { 15 } else { 9 }
    }
    fn names(&self, what: What) -> Vec<&'static str> {
        match what {
            Lift => HEIGHTS[self.known.map_or(0, |k| k.lift)].to_vec(),
            Snap | Ripple => SWITCH.iter().map(|n| n.1).collect(),
            Sleep => NAPS.iter().map(|n| n.1).collect(),
            Delay => vec![],
        }
    }
    /// The newer ones ignore a delay of nothing.
    fn range(&self) -> [i32; 3] {
        [self.newer.into(), 10, 1]
    }
    /// Less than zero for something that has no name here.
    fn number(&self, what: What, s: &Sheet) -> i32 {
        let (b, at) = (&s.options, self.at(what));
        let pick = |n: usize| if n < self.names(what).len() { n as i32 } else { -1 };
        match what {
            Lift | Snap => pick(b[at].into()),
            Ripple if self.newer => pick(b[at].into()),
            Ripple => (b[at] & WAVE > 0).into(),
            Sleep => NAPS.iter().position(|n| n.0 == word(b, at)).map_or(-1, |i| i as i32),
            Delay => b[at].into(),
        }
    }
    fn write(&self, what: What, b: &mut [u8], n: i32) -> Result<()> {
        let at = self.at(what);
        let count = self.names(what).len() as i32;
        if !(if count > 0 { 0..=count - 1 } else { self.range()[0]..=self.range()[1] }).contains(&n) {
            return Err(INVALID.into());
        }
        match what {
            Ripple if !self.newer => b[at] = b[at] & !WAVE | if n > 0 { WAVE } else { 0 },
            Sleep => {
                put(b, at, NAPS[n as usize].0);
                // The same without its receiver.
                put(b, if self.newer { at + 2 } else { at - 4 }, NAPS[n as usize].0);
            }
            _ => b[at] = n as u8,
        }
        Ok(())
    }
    /// The places that hold a stage. Others are zero.
    fn slots(s: &Sheet) -> Vec<usize> {
        (0..usize::from(s.dpi[3]).min(8)).filter(|i| word(&s.dpi, ACROSS + 2 * i) > 0 || word(&s.dpi, DOWN + 2 * i) > 0).collect()
    }
    fn key(s: &Sheet, slot: usize) -> Code {
        s.keys[4 * slot..][..4].try_into().unwrap()
    }
    fn sides(&self) -> impl Iterator<Item = (usize, &'static str)> + '_ {
        let turned = self.known.is_some_and(|k| k.turned);
        SIDES.iter().enumerate().filter(|_| self.buttons).map(move |(i, n)| (if turned && matches!(i, 3 | 4) { 7 - i } else { i }, *n))
    }
    fn config(&self, s: &Sheet) -> Result<Config> {
        let slots = Self::slots(s);
        let polling = RATES.iter().find(|r| r.0 == s.options[self.rate_at()]).ok_or(STRANGE)?.1;
        let dpi: Vec<u32> = slots.iter().map(|i| word(&s.dpi, ACROSS + 2 * i).into()).collect();
        if s.options[PROFILE] > 7 || !(1..=8).contains(&s.dpi[3]) || dpi.is_empty() || dpi.iter().any(|d| !(50..=50_000).contains(d)) {
            return Err(STRANGE.into());
        }
        let active = slots.iter().position(|i| *i == usize::from(s.dpi[2])).ok_or(STRANGE)? as u8 + 1;
        Ok(Config {
            mouse: Some(Mouse { dpi, active, polling, lift: 0, snapping: false }),
            bindings: self.sides().map(|(slot, name)| (name.into(), does(Self::key(s, slot)))).collect(),
            more: self.extras.iter().map(|e| (e.id.into(), self.number(e.what, s))).collect(),
            ..Default::default()
        })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Sheet> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: new.mouse.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let mut ok = same == *new && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys()) && b.lift == 0 && !b.snapping;
        ok &= (1..=8).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&b.active.into());
        ok &= b.dpi.iter().all(|d| a.dpi.contains(d) || (50..=self.dpi).contains(d) && d.is_multiple_of(50));
        ok &= a.polling == b.polling || self.rates.contains(&b.polling);
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let mut out = s.clone();
        let mut slots = Self::slots(s);
        if a.dpi.len() != b.dpi.len() {
            // All in a row, each with its colour.
            let zeros = self.known.is_some_and(|k| k.zeros) || slots.len() < usize::from(s.dpi[3]);
            let order: Vec<usize> = slots.iter().copied().chain((0..8).filter(|i| !slots.contains(i))).collect();
            for (to, from) in order.into_iter().enumerate() {
                for (at, size) in [(ACROSS, 2), (DOWN, 2), (COLORS, 3)] {
                    out.dpi[at + size * to..][..size].copy_from_slice(&s.dpi[at + size * from..][..size]);
                }
                if to >= b.dpi.len() && zeros {
                    put(&mut out.dpi, ACROSS + 2 * to, 0);
                    put(&mut out.dpi, DOWN + 2 * to, 0);
                }
            }
            if !zeros {
                out.dpi[3] = b.dpi.len() as u8;
            }
            slots = (0..b.dpi.len()).collect();
        }
        for (i, (slot, dpi)) in slots.iter().zip(&b.dpi).enumerate() {
            let (x, y) = (ACROSS + 2 * slot, DOWN + 2 * slot);
            // Down follows as long as it was the same as across.
            if i >= a.dpi.len() || a.dpi[i] != *dpi && out.dpi[x..x + 2] == out.dpi[y..y + 2] {
                put(&mut out.dpi, y, *dpi as u16);
            }
            put(&mut out.dpi, x, *dpi as u16);
        }
        out.dpi[2] = slots[usize::from(b.active) - 1] as u8;
        if a.polling != b.polling {
            out.options[self.rate_at()] = RATES.iter().find(|r| r.1 == b.polling).ok_or(INVALID)?.0;
        }
        for e in self.extras.iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            self.write(e.what, &mut out.options, *new.more.get(e.id).ok_or(INVALID)?)?;
        }
        for (slot, name) in self.sides() {
            if let Some(to) = new.bindings.get(name).filter(|v| old.bindings.get(name) != Some(*v)) {
                out.keys[4 * slot..][..4].copy_from_slice(&code(to).ok_or(INVALID)?);
            }
        }
        Ok(out)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let choice = |e: &Extra| Choice { id: e.id, name: e.name, note: e.note, names: self.names(e.what), range: if e.what == Delay { self.range() } else { [0; 3] }, unit: if e.what == Delay { " ms" } else { "" } };
        let actions = || grouped(DOES[..9].iter().map(|d| d.1.into()).collect(), MEDIA.iter().map(|m| m.1.into()).collect(), |n| code(n).is_some());
        let limits = Limits {
            dpi: [50, self.dpi, 50], stages: (1..=8).collect(), rates: self.rates.clone(), buttons: self.sides().map(|b| b.1.into()).collect(),
            actions: if self.buttons { actions() } else { vec![] }, more: self.extras.iter().map(choice).collect(), ..Default::default()
        };
        // It says nothing about its battery by cable.
        let capabilities = [("battery", self.air), ("dpi", self.settings), ("polling", self.settings), ("buttons", self.buttons), ("more", !self.extras.is_empty())];
        Device {
            id, model: self.name.clone(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits: if self.settings { limits } else { Limits::default() }, profiles: 1,
            rules: Rules::default(), error: None,
        }
    }
}

/// The way there: 64 bytes at once, and what is ready to be fetched.
trait Pipe {
    fn put(&self, b: [u8; 64]) -> Result<()>;
    fn get(&self) -> Result<Vec<u8>>;
    fn wait(&self, ms: u64);
}
struct Link<P> {
    pipe: P,
    model: Model,
    /// Whether the receiver knows whom to ask.
    chosen: Cell<bool>,
}
/// What the receiver does itself.
const CHOOSE: u8 = 0xf6;
const READY: u8 = 0xf7;
const FETCH: u8 = 0xfc;
const MOUSE: u8 = 5;
const WHO: u8 = 0x8f;
fn padded(b: &[u8]) -> [u8; 64] {
    let mut out = [0; 64];
    out[..b.len()].copy_from_slice(b);
    out
}
/// With its check, without which it says nothing.
fn sealed(b: &[u8]) -> [u8; 64] {
    let mut out = padded(b);
    out[7] = 255 - out[..7].iter().fold(0u8, |s, b| s.wrapping_add(*b));
    out
}
impl<P: Pipe> Link<P> {
    fn new(pipe: P, model: Model) -> Self {
        Link { pipe, model, chosen: false.into() }
    }
    fn state(&self) -> Result<Vec<u8>> {
        self.pipe.put(padded(&[READY]))?;
        self.pipe.wait(10);
        self.pipe.get()
    }
    /// Until there is an answer, or it takes another question.
    fn ready(&self, at: usize) -> Result<bool> {
        for _ in 0..16 {
            if self.state()?[at] == 1 {
                return Ok(true);
            }
            self.pipe.wait(50);
        }
        Ok(false)
    }
    fn tell(&self, b: &[u8]) -> Result<()> {
        if self.model.air {
            if !self.chosen.get() {
                self.pipe.put(padded(&[CHOOSE, MOUSE]))?;
                self.pipe.wait(50);
                self.chosen.set(true);
            }
            if !self.ready(5)? {
                return Err(ASLEEP.into());
            }
        }
        self.pipe.put(sealed(b))?;
        self.pipe.wait(if self.model.air { 50 } else { 25 });
        Ok(())
    }
    /// Most answers start with what was asked. The buttons come as they are.
    fn ask(&self, b: &[u8], plain: bool) -> Result<Vec<u8>> {
        for _ in 0..3 {
            self.tell(b)?;
            if self.model.air {
                if !self.ready(0)? {
                    self.pipe.put(padded(&[CHOOSE, 0]))?;
                    self.chosen.set(false);
                    self.pipe.wait(50);
                    continue;
                }
                self.pipe.put(padded(&[FETCH]))?;
                self.pipe.wait(10);
            }
            let a = self.pipe.get()?;
            let fits = if plain { a[0] < 0x80 && a.iter().any(|v| *v > 0) } else { a[0] == b[0] };
            // One that does not know the question gives it back.
            if fits && a[..] != sealed(b) {
                return Ok(a);
            }
            self.pipe.wait(50);
        }
        Err(ASLEEP.into())
    }
    fn who(&self) -> Result<u32> {
        let b = self.ask(&[WHO], false)?;
        Ok(u32::from_le_bytes([b[1], b[2], b[3], b[4]]))
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        if !self.model.air {
            return Err(INVALID.into());
        }
        let b = self.state()?;
        if b[4] != 0 || b.iter().all(|v| *v == 0) {
            return Err(OFFLINE.into());
        }
        Ok((Some(b[2]).filter(|v| (1..=100).contains(v)), false))
    }
    fn sheet(&self) -> Result<Sheet> {
        let newer = self.model.newer;
        let options = self.ask(&[if newer { 0x9f } else { 0xd3 }], false)?;
        let profile = options[PROFILE];
        let dpi = self.ask(&[if newer { 0x90 } else { 0xd4 }, profile], false)?;
        let keys = if self.model.buttons { self.keys(profile)? } else { vec![] };
        Ok(Sheet { options, dpi, keys })
    }
    fn keys(&self, profile: u8) -> Result<Vec<u8>> {
        if self.model.newer { self.ask(&[0x81, profile, 1], true) } else { self.ask(&[0xd0, profile], true) }
    }

    fn know(pipe: P, product: u16, called: &str) -> Result<Self> {
        let (_, air, newer, rate) = *PRODUCTS.iter().find(|p| p.0 == product).ok_or(INVALID)?;
        let model = Model { id: 0, known: None, name: String::new(), air, newer, dpi: LEAST, rates: vec![], extras: vec![], buttons: false, settings: false };
        let mut link = Link::new(pipe, model);
        if air {
            link.battery()?;
        }
        let id = link.who()?;
        // Some that speak otherwise answer with nonsense.
        if !(1..=0xffff).contains(&id) {
            return Err(INVALID.into());
        }
        let m = &mut link.model;
        (m.id, m.known) = (id, MODELS.iter().find(|k| k.id == id).copied());
        let vague = called.is_empty() || ["receiver", "dongle", "2.4g"].iter().any(|w| called.to_lowercase().contains(w));
        m.name = m.known.map_or(if vague { "Gaming mouse" } else { called }, |k| k.name).into();
        m.dpi = m.known.map_or(LEAST, |k| k.dpi);
        let now = match link.sheet() {
            Ok(s) if link.model.config(&s).is_ok() => s,
            // Without its battery there is nothing to show.
            _ if !air => return Err(INVALID.into()),
            Err(e) if e == OFFLINE => return Err(e),
            _ => return Ok(link),
        };
        let m = &mut link.model;
        m.settings = true;
        let held = m.config(&now)?.mouse.map_or(0, |m| m.polling);
        m.rates = RATES.iter().map(|r| r.1).filter(|r| *r == held || *r <= if m.known.is_some() { rate } else { rate.min(1000) }).collect();
        let fits = |e: &&Extra| match e.what {
            Lift => m.known.is_some_and(|k| k.lift > 0) && m.number(Lift, &now) >= 0,
            Delay => (m.range()[0]..=m.range()[1]).contains(&m.number(Delay, &now)),
            Sleep => true,
            _ => m.number(e.what, &now) >= 0,
        };
        m.extras = EXTRAS.iter().filter(fits).copied().collect();
        // One of them is a left click.
        let left = |k: Vec<u8>| (0..6).any(|i| k[4 * i..][..4] == DOES[0].0);
        link.model.buttons = link.model.known.is_some() && link.keys(now.options[PROFILE]).is_ok_and(left);
        Ok(link)
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let m = &self.model;
        let now = self.sheet()?;
        if m.config(&now)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let edited = m.edit(&now, old, new)?;
        if edited == now {
            return Ok(());
        }
        let profile = now.options[PROFILE];
        if now.options != edited.options {
            let b = &edited.options;
            if m.newer {
                // Each on its own.
                let changed = |at: usize, size: usize| now.options[at..at + size] != b[at..at + size];
                for (what, at, size) in [(0x08, 15, 1), (0x04, 9, 1), (0x06, 11, 2), (0x07, 13, 2), (0x12, 17, 1), (0x13, 18, 1)] {
                    if changed(at, size) {
                        self.tell(&[&[what], &b[at..at + size]].concat())?;
                    }
                }
            } else {
                let mut all = b.clone();
                all[..8].copy_from_slice(&[0x53, 0, 0, 0, 0, 0, 0, 0]);
                // As its own program does.
                (all[17], all[18]) = (255, 8);
                self.tell(&all)?;
            }
        }
        if now.dpi != edited.dpi {
            let mut all = edited.dpi.clone();
            (all[0], all[1]) = (if m.newer { 0x10 } else { 0x54 }, profile);
            all[4..8].fill(0);
            self.tell(&all)?;
        }
        for (slot, _) in m.sides() {
            let to = Model::key(&edited, slot);
            if to != Model::key(&now, slot) {
                let head = if m.newer { [0, slot as u8, 0, 0, 0, 0, 0, 0] } else { [0x50, profile, slot as u8, 0, 0, 0, 0, 0] };
                self.tell(&[&head[..], &to].concat())?;
            }
        }
        for _ in 0..4 {
            self.pipe.wait(50);
            if self.sheet().and_then(|s| m.config(&s)).is_ok_and(|c| c == *new) {
                return Ok(());
            }
        }
        Err("The mouse did not take it. Try again.".into())
    }
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn put(&self, b: [u8; 64]) -> Result<()> {
        Features::put(&self.0, &[&[0], &b[..]].concat())
    }
    fn get(&self) -> Result<Vec<u8>> {
        let mut b = Features::get(&self.0, 0)?;
        b.resize(65, 0);
        Ok(b.split_off(1))
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
pub(super) fn part(d: &DeviceInfo) -> Option<bool> {
    let fits = (d.vendor_id(), d.usage_page(), d.usage()) == (RONGYUAN, 0xffff, 2);
    PRODUCTS.iter().find(|p| fits && p.0 == d.product_id()).map(|p| p.1)
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d) == Some(true)
}
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    if reports(d) != [0] {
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
    Ok(Link::new(wire(&api, d)?, model))
}
/// The same, sure that it is still the same mouse.
fn sure(t: &Target) -> Result<Link<Wire>> {
    let link = open(t)?;
    if link.model.air && link.who()? != link.model.id {
        KNOWN.lock().unwrap().remove(&t.path);
        return Err(OFFLINE.into());
    }
    Ok(link)
}
impl Provider for GearHub {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d).is_some()) {
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let called = d.product_string().unwrap_or_default().trim();
                    let Ok(link) = wire(api, d).and_then(|w| Link::know(w, d.product_id(), called)) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            let id = named("gearhub", d);
            let receiver = model.air.then(|| d.path().into());
            found.push(Target { device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let level = open(t)?.battery();
        if level.as_ref().is_err_and(|e| e == OFFLINE) {
            // It may come back as another one.
            KNOWN.lock().unwrap().remove(&t.path);
        }
        level
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = sure(t)?;
        if link.model.settings { link.model.config(&link.sheet()?) } else { Ok(Config::default()) }
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = sure(t)?;
        if link.model.settings { link.apply(old, new) } else { Err(INVALID.into()) }
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if link.model.config(&link.sheet()?)? != *new {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        air: bool,
        newer: bool,
        id: u32,
        held: RefCell<Sheet>,
        ready: RefCell<[u8; 64]>,
        /// An answer that waits in the receiver.
        waits: RefCell<Option<[u8; 64]>>,
        /// How often it still says that it is busy.
        busy: Cell<u8>,
        chosen: Cell<u8>,
        online: Cell<bool>,
        told: RefCell<Vec<u8>>,
    }
    fn bytes(s: &str) -> Vec<u8> {
        let mut b: Vec<u8> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect();
        b.resize(64, 0);
        b
    }
    /// What real ones answered: an AJAZZ AJ179 Pro and an AJ159 Apex through their receivers, and a Xinmeng M3.
    const AJ179: [&str; 2] = [
        "d30000000000002c0001020000000c01010000000000000003030407000000000000000000000000140000001400000000006464010000000000000000000000",
        "d40002080000002b58022003e803b004dc0500000000000058022003e803b004dc05000000000000ff000000ff000000ffbd10e0ffff00ff00ffff00ffffffff",
    ];
    const AJ159: [&str; 2] = [
        "d30000000000002c0081020000000101010000000000000003030407000000000000000000000000140000001400000000006464020000000000000000000000",
        "d40004080000002b00000000000040066009800c6810000000000000000040066009800c68100000ff000000ff000000ff9013feffff00d0021bff00ffffffff",
    ];
    const M3: [&str; 2] = [
        "9f000000000000600006031e001e000100000001010101010101010100",
        "900000080000006f2003000000000000000000000000000020030000000000000000000000000000ff000000ff000000ffffff0000ffffff00ffff80ffffffff",
    ];
    const KEYS: &str = "0100f0000100f1000100f2000100f4000100f300140000000a05000000000000000000000000000000000000000000000100f9010100f9ff0100f5010100f5ff";
    fn pipe(product: u16, id: u32, held: [&str; 2]) -> Fake {
        let (_, air, newer, _) = *PRODUCTS.iter().find(|p| p.0 == product).unwrap();
        let mut keys = bytes(KEYS);
        if !MODELS.iter().any(|m| m.id == id && m.turned) {
            (keys[14], keys[18]) = (keys[18], keys[14]);
        }
        Fake {
            air, newer, id, held: Sheet { options: bytes(held[0]), dpi: bytes(held[1]), keys }.into(), ready: [0; 64].into(), waits: None.into(), busy: 0.into(), chosen: 0.into(),
            online: true.into(), told: vec![].into(),
        }
    }
    impl Pipe for Fake {
        fn wait(&self, _: u64) {}
        fn get(&self) -> Result<Vec<u8>> {
            Ok(self.ready.borrow().to_vec())
        }
        fn put(&self, b: [u8; 64]) -> Result<()> {
            if self.air && matches!(b[0], CHOOSE | READY | FETCH) {
                match b[0] {
                    CHOOSE => self.chosen.set(b[1]),
                    READY => {
                        let free = self.busy.get() == 0;
                        self.busy.set(self.busy.get().saturating_sub(1));
                        *self.ready.borrow_mut() = padded(&[(free && self.waits.borrow().is_some()).into(), 0, 85, 1, (!self.online.get()).into(), free.into(), 2]);
                    }
                    _ => *self.ready.borrow_mut() = self.waits.borrow_mut().take().unwrap_or([0; 64]),
                }
                return Ok(());
            }
            if self.air && (self.chosen.get() != MOUSE || self.busy.get() > 0 || !self.online.get()) {
                return Ok(());
            }
            self.busy.set(2);
            let mut held = self.held.borrow_mut();
            assert_eq!(sealed(&b), b);
            let answer = match (b[0], self.newer) {
                (WHO, _) => padded(&[&[WHO], &self.id.to_le_bytes()[..]].concat()),
                (0xd3, false) | (0x9f, true) => padded(&held.options),
                (0xd4, false) | (0x90, true) => padded(&held.dpi),
                (0xd0, false) => padded(&held.keys),
                (0x81, true) if b[2] == 1 => padded(&held.keys),
                // It does not know this one.
                (0x80.., _) => b,
                (what, newer) => {
                    self.told.borrow_mut().push(what);
                    match (what, newer) {
                        (0x53, false) => {
                            assert_eq!((b[17], b[18]), (255, 8));
                            held.options[8..].copy_from_slice(&b[8..]);
                            // It does not say these.
                            held.options[17..19].fill(0);
                        }
                        (0x54, false) | (0x10, true) => {
                            held.dpi[2..4].copy_from_slice(&b[2..4]);
                            held.dpi[8..].copy_from_slice(&b[8..]);
                        }
                        (0x50, false) => held.keys[4 * b[2] as usize..][..4].copy_from_slice(&b[8..12]),
                        (0, true) => held.keys[4 * b[1] as usize..][..4].copy_from_slice(&b[8..12]),
                        (0x08, true) => held.options[15] = b[1],
                        (0x04, true) if b[1] > 0 => held.options[9] = b[1],
                        (0x06, true) => held.options[11..13].copy_from_slice(&b[1..3]),
                        (0x07, true) => held.options[13..15].copy_from_slice(&b[1..3]),
                        (0x12, true) => held.options[17] = b[1],
                        (0x13, true) => held.options[18] = b[1],
                        _ => panic!("{b:02x?}"),
                    }
                    return Ok(());
                }
            };
            if self.air { *self.waits.borrow_mut() = Some(answer) } else { *self.ready.borrow_mut() = answer }
            Ok(())
        }
    }
    fn each() -> Vec<Link<Fake>> {
        // Stages that are counted, as this one does it.
        let mut shark = pipe(0x402d, 1893, AJ179);
        shark.held.get_mut().dpi[3] = 5;
        [pipe(0x402d, 1851, AJ179), pipe(0x4026, 1851, AJ179), pipe(0x5007, 1755, AJ159), shark, pipe(0x5043, 3854, M3), pipe(0x5045, 3854, M3), pipe(0x402d, 4321, AJ179)]
            .into_iter()
            .zip([0x402d, 0x4026, 0x5007, 0x402d, 0x5043, 0x5045, 0x402d])
            .map(|(f, id)| Link::know(f, id, "2.4G Wireless").unwrap())
            .collect()
    }
    fn read(link: &Link<Fake>) -> Config {
        link.model.config(&link.sheet().unwrap()).unwrap()
    }

    #[test]
    fn it_reads_what_real_ones_say() {
        let all = each();
        let of = |i: usize| (all[i].model.name.clone(), read(&all[i]));
        let (name, c) = of(0);
        let mouse = c.mouse.unwrap();
        assert_eq!((name.as_str(), mouse.dpi, mouse.active, mouse.polling), ("AJAZZ AJ179 Pro", vec![600, 800, 1000, 1200, 1500], 3, 1000));
        assert_eq!(c.more, [("debounce", 2), ("lift", 1), ("ripple", 0), ("sleep", 2), ("snap", 0)].map(|(k, v)| (k.into(), v)).into());
        assert_eq!(all[0].battery().unwrap(), (Some(85), false));
        let (name, c) = of(2);
        let mouse = c.mouse.unwrap();
        // The first three of its places are not used.
        assert_eq!((name.as_str(), mouse.dpi, mouse.active, mouse.polling), ("AJAZZ AJ159 Apex", vec![1600, 2400, 3200, 4200], 2, 8000));
        let (name, c) = of(5);
        let mouse = c.mouse.unwrap();
        assert_eq!((name.as_str(), mouse.dpi, mouse.active, mouse.polling), ("Xinmeng M3", vec![800], 1, 1000));
        assert_eq!(c.more, [("debounce", 6), ("ripple", 0), ("sleep", 3), ("snap", 0)].map(|(k, v)| (k.into(), v)).into());
        for link in &all {
            let (device, c) = (link.model.device("x".into(), 1), read(link));
            assert!(link.pipe.told.borrow().is_empty() && device.limits.rates.contains(&c.mouse.unwrap().polling));
            assert_eq!(device.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            if link.model.known.is_some() {
                let own = [("Back button", "Back"), ("DPI button", "DPI switch"), ("Forward button", "Forward"), ("Left button", "Left click"), ("Middle button", "Middle click"), ("Right button", "Right click")];
                assert_eq!(c.bindings, own.map(|(a, b)| (a.into(), b.into())).into());
            }
        }
        // One that nobody knows gets what all of them have.
        assert_eq!((all[6].model.name.as_str(), all[6].model.dpi, all[6].model.rates.last(), all[6].model.buttons), ("Gaming mouse", 12_000, Some(&1000), false));
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for link in each() {
            let m = &link.model;
            let device = m.device("x".into(), 1);
            let step = |change: &dyn Fn(&mut Config), told: &[u8]| {
                let old = read(&link);
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                assert_eq!(*link.pipe.told.borrow(), told, "{} {new:?}", m.name);
            };
            let what = |older, newer| [if m.newer { newer } else { older }];
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            step(&|_| {}, &[]);
            step(&|c| mouse(c, &|m| m.polling = 500), &what(0x53, 8));
            step(&|c| mouse(c, &|m| m.dpi[0] = 950), &what(0x54, 0x10));
            let colors = link.pipe.held.borrow().dpi[COLORS..].to_vec();
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![400, 800, 1600, 3200, 6400, 12_000, 450, 500], 8)), &what(0x54, 0x10));
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![400, 800], 2)), &what(0x54, 0x10));
            step(&|c| mouse(c, &|m| m.dpi.push(1000)), &what(0x54, 0x10));
            {
                // No colour is lost, and what is not used is zero or not counted.
                let mut now = link.pipe.held.borrow().dpi[COLORS..].to_vec();
                let mut before = colors.clone();
                now.sort_unstable();
                before.sort_unstable();
                assert_eq!(now, before);
                let held = link.pipe.held.borrow();
                assert!(held.dpi[3] == 3 || held.dpi[3] == 8 && held.dpi[ACROSS + 6..DOWN] == [0; 10]);
                assert_eq!(held.dpi[ACROSS..ACROSS + 6], held.dpi[DOWN..DOWN + 6]);
            }
            for e in &device.limits.more {
                for to in if e.names.is_empty() { vec![e.range[1], e.range[0]] } else { vec![e.names.len() as i32 - 1, 0] } {
                    if read(&link).more[e.id] != to {
                        let told: &[u8] = match e.id {
                            _ if !m.newer => &[0x53],
                            "debounce" => &[4],
                            "sleep" => &[6, 7],
                            "snap" => &[0x12],
                            _ => &[0x13],
                        };
                        step(&|c| { c.more.insert(e.id.into(), to); }, told);
                    }
                }
            }
            if m.buttons {
                let before = link.pipe.held.borrow().keys.clone();
                step(&|c| { c.bindings.insert("Back button".into(), "Ctrl+C".into()); c.bindings.insert("Right button".into(), "Volume up".into()); }, &[what(0x50, 0)[0]; 2]);
                let after = link.pipe.held.borrow().keys.clone();
                let back = if m.known.unwrap().turned { 16 } else { 12 };
                assert_eq!((&after[back..back + 4], &after[4..8]), (&[0, 0xe0, 6, 0][..], &[3, 0, 0xe9, 0][..]));
                assert!((0..64).all(|i| after[i] == before[i] || (4..8).contains(&i) || (back..back + 4).contains(&i)));
            }
        }
        // What it holds down the page stays as it is when it differs.
        let link = each().remove(0);
        put(&mut link.pipe.held.borrow_mut().dpi, DOWN, 650);
        let old = read(&link);
        let mut new = old.clone();
        new.mouse.as_mut().unwrap().dpi[0] = 700;
        link.apply(&old, &new).unwrap();
        assert_eq!((word(&link.pipe.held.borrow().dpi, ACROSS), word(&link.pipe.held.borrow().dpi, DOWN)), (700, 650));
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for link in each() {
            let old = read(&link);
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
            for wrong in [
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 9]), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 42_050), mouse(&|m| m.dpi[0] = 415), mouse(&|m| m.active = 0),
                mouse(&|m| m.active = 9), mouse(&|m| m.polling = 333), mouse(&|m| m.lift = 1), more("sleep", 9), more("snap", 2), more("party", 1), more("debounce", 11), more("debounce", -1),
                bound("Left button", "Nothing"), bound("Right button", "Hold for layer 2"), bound("Fifth button", "Back"), Config { profile: 3, ..old.clone() }, Config { mouse: None, ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{} {wrong:?}", link.model.name);
            }
            assert!(link.pipe.told.borrow().is_empty());
            if link.model.air {
                link.pipe.online.set(false);
                assert_eq!(link.battery().unwrap_err(), OFFLINE);
                assert!(link.sheet().is_err() && link.apply(&old, &mouse(&|m| m.polling = 125)).is_err() && link.pipe.told.borrow().is_empty());
            }
        }
        let asleep = pipe(0x402d, 1851, AJ179);
        asleep.online.set(false);
        assert_eq!(Link::know(asleep, 0x402d, "").err().unwrap(), OFFLINE);
        // A keyboard that says something else, by cable and through the receiver.
        assert!(Link::know(pipe(0x4026, 0xff_0000, AJ179), 0x4026, "").is_err());
        assert!(Link::know(pipe(0x4026, 700, M3), 0x4026, "").is_err());
        let link = Link::know(pipe(0x402d, 700, M3), 0x402d, "").unwrap();
        assert_eq!(link.model.device("x".into(), 1).capabilities, ["battery"]);
    }

    #[test]
    fn names_lead_back_to_what_they_mean() {
        for n in grouped(DOES.iter().map(|d| d.1.into()).collect(), MEDIA.iter().map(|m| m.1.into()).collect(), |n| code(n).is_some()).into_iter().flat_map(|g| g.1) {
            assert_eq!(does(code(&n).unwrap()), n);
        }
        assert_eq!((does([10, 5, 0, 0]), code("Ctrl+Shift+T")), ("Other 0A050000".into(), None));
        let ids: HashSet<_> = MODELS.iter().map(|m| m.id).collect();
        assert_eq!(ids.len(), MODELS.len());
    }
}
