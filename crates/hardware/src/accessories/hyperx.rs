//! HyperX mice of two generations: Pulsefire Dart and Haste, and the numbered messages that came
//! with the Haste 2 and that all later ones share.
//!
//! What the Dart does with each message is known from its own firmware (pulsedart, MIT), the Haste
//! from recordings (open-pulsefire-haste, GPL-3.0), the later ones from ngenuity-linux-cli and
//! pulsefire-saga-pro-control (both MIT) and OpenMouse, all tried on real mice.
use super::*;
use compx::{Names, LOW_HIGH, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct HyperX;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const FIRST: &str = "Choose an effect first.";
const UNCHANGED: &str = "Unchanged";
const HP: u16 = 0x03f0;
const KINGSTON: u16 = 0x0951;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Dart,
    Haste,
    Later,
}
use Way::*;
#[derive(Clone, Debug, PartialEq)]
struct Known { vendor: u16, id: u16, name: &'static str, air: bool, way: Way, fastest: u16, effects: &'static [&'static str], motion: bool }
const fn known((vendor, id): (u16, u16), name: &'static str, air: bool, way: Way, fastest: u16, effects: &'static [&'static str], motion: bool) -> Known {
    Known { vendor, id, name, air, way, fastest, effects, motion }
}
const DART: &str = "HyperX Pulsefire Dart";
const HASTE: &str = "HyperX Pulsefire Haste";
const HASTE_AIR: &str = "HyperX Pulsefire Haste Wireless";
const HASTE_2S: &str = "HyperX Pulsefire Haste 2 S";
const HASTE_2W: &str = "HyperX Pulsefire Haste 2 Wireless";
const HASTE_2P: &str = "HyperX Pulsefire Haste 2 Pro";
const SAGA: &str = "HyperX Pulsefire Saga Pro";
const OLD_LIGHT: &[&str] = &["Off", "Static", "Breathing", "Cycle", "Reactive"];
const TABLE: &[&str] = &["Off", "Static", "Breathing", "Cycle"];
const MODES: &[&str] = &["Off", "Static", "Breathing", "Cycle", "Wave", "Reactive"];
/// The Haste 2 Wireless takes the wave for a cycle.
const FEWER: &[&str] = &["Off", "Static", "Breathing", "Cycle", "Reactive"];
const FRAMED: &[&str] = &["Off", "Static", "Cycle"];
const MICE: [Known; 16] = [
    known((KINGSTON, 0x16e1), DART, true, Dart, 1000, OLD_LIGHT, false), known((HP, 0x068e), DART, true, Dart, 1000, OLD_LIGHT, false),
    known((KINGSTON, 0x16e2), DART, false, Dart, 1000, OLD_LIGHT, false), known((HP, 0x088e), DART, false, Dart, 1000, OLD_LIGHT, false),
    // How the light of the wired one is stored has not been seen.
    known((KINGSTON, 0x1727), HASTE, false, Haste, 1000, &[], false), known((HP, 0x0f8f), HASTE, false, Haste, 1000, &[], false),
    known((HP, 0x028e), HASTE_AIR, true, Haste, 1000, TABLE, false), known((HP, 0x048e), HASTE_AIR, false, Haste, 1000, TABLE, false),
    known((HP, 0x0ab8), HASTE_2S, false, Later, 1000, MODES, true), known((HP, 0x0bb8), HASTE_2S, true, Later, 1000, MODES, true),
    known((HP, 0x0d97), HASTE_2W, false, Later, 1000, FEWER, false), known((HP, 0x0f98), HASTE_2W, true, Later, 1000, FEWER, false),
    known((HP, 0x0abd), HASTE_2P, false, Later, 1000, &[], false), known((HP, 0x0cbd), HASTE_2P, true, Later, 4000, &[], false),
    known((HP, 0x04bf), SAGA, false, Later, 1000, FRAMED, true), known((HP, 0x06bf), SAGA, true, Later, 4000, FRAMED, true),
];
/// What every one of the later ones answers with, as Windows tells it.
const NUMBERS: [u8; 5] = [0x10, 0x32, 0x36, 0x50, 0x52];

const STAGES: usize = 5;
const RATES: [(u8, u16); 7] = [(0x40, 125), (0x20, 250), (0x10, 500), (8, 1000), (4, 2000), (2, 4000), (1, 8000)];
const BUTTONS: [&str; 6] = ["Left button", "Right button", "Middle button", "Back button", "Forward button", "DPI button"];
type Act = [u8; 3];
const NOTHING: &str = "Nothing";
const DPI: &str = "DPI switch";
const OLD_DOES: &[(Act, &str)] = &[([1, 1, 0], CLICKS[0]), ([1, 2, 0], CLICKS[1]), ([1, 3, 0], CLICKS[2]), ([1, 4, 0], CLICKS[3]), ([1, 5, 0], CLICKS[4]), ([7, 8, 0], DPI), ([0; 3], NOTHING)];
const OLD_MEDIA: &[(Act, &str)] = &[
    ([3, 0, 0], "Play / pause"), ([3, 1, 0], "Stop"), ([3, 2, 0], "Previous track"), ([3, 3, 0], "Next track"), ([3, 4, 0], "Mute"), ([3, 5, 0], "Volume down"), ([3, 6, 0], "Volume up"),
];
/// Only the Haste.
const SHORTCUTS: [(Act, &str); 3] = [([5, 6, 0], "Ctrl+X"), ([5, 7, 0], "Ctrl+C"), ([5, 8, 0], "Ctrl+V")];
const NEW_DOES: &[(Act, &str)] = &[
    ([1, 1, 1], CLICKS[0]), ([1, 2, 1], CLICKS[1]), ([1, 4, 1], CLICKS[2]), ([1, 8, 1], CLICKS[3]), ([1, 16, 1], CLICKS[4]), ([1, 1, 2], "Double click"), ([1, 32, 1], DPI), ([4, 3, 0], "DPI up"),
    ([4, 4, 0], "DPI down"), ([4, 5, 0], "DPI while held"), ([4, 0, 0], NOTHING),
];
const NEW_MEDIA: &[(Act, &str)] = &[
    ([3, 205, 0], "Play / pause"), ([3, 183, 0], "Stop"), ([3, 182, 0], "Previous track"), ([3, 181, 0], "Next track"), ([3, 226, 0], "Mute"), ([3, 234, 0], "Volume down"), ([3, 233, 0], "Volume up"),
];
impl Way {
    fn own(self) -> impl Iterator<Item = &'static (Act, &'static str)> {
        let (does, media) = if self == Later { (NEW_DOES, NEW_MEDIA) } else { (OLD_DOES, OLD_MEDIA) };
        does.iter().chain(media).chain(if self == Haste { &SHORTCUTS[..] } else { &[] })
    }
    fn act(self, name: &str) -> Option<Act> {
        let key = || via::code(name, 0).filter(|c| (4..=0x73).contains(c)).map(|c| [2, c as u8, 0]);
        self.own().find(|d| d.1 == name).map(|d| d.0).or_else(key)
    }
    fn does(self, a: Act) -> String {
        let key = || (a[0] == 2 && a[2] == 0).then(|| via::name(a[1].into(), 0)).filter(|n| self.act(n) == Some(a));
        self.own().find(|d| d.0 == a).map(|d| d.1.into()).or_else(key).unwrap_or_else(|| format!("Other {:02X}{:02X}{:02X}", a[0], a[1], a[2]))
    }
    /// How it calls the button.
    fn button(self, i: usize) -> u8 {
        if self == Later { 1 << i } else { i as u8 }
    }
    fn speed(self, raw: u16) -> u32 {
        match self { Dart => u32::from(raw) * 50, Haste => u32::from(raw) * 100, Later => (u32::from(raw) + 1) * 50 }
    }
    fn raw(self, dpi: u32) -> u16 {
        (match self { Dart => dpi / 50, Haste => dpi / 100, Later => dpi / 50 - 1 }) as u16
    }
    fn dpi(self) -> [u32; 3] {
        match self { Dart => [100, 16_000, 50], Haste => [200, 16_000, 100], Later => [200, 26_000, 50] }
    }
}

const LIFT: &str = "lift";
const SNAP: &str = "snap";
const TURN: &str = "turn";
const MOTION: &str = "motion";
const ANGLE: i32 = 30;
/// The number each height has.
const HEIGHTS: [[u8; 2]; 2] = [[1, 2], [0, 2]];

/// What it holds, as it came.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    /// The speeds of a later one with their colours, all in one.
    table: Vec<u8>,
    /// Reports a second, or none where it did not say.
    rate: u16,
    on: u8,
    active: u8,
    dpi: [u16; STAGES],
    /// How the sensor works: only the height, or for later ones snapping, angle, whether it counts, height and sync.
    sensor: Vec<u8>,
    /// What kind, which button, and two more.
    keys: Option<Vec<[u8; 4]>>,
    light: Option<Vec<u8>>,
    bright: u8,
}
impl Held {
    fn stages(&self) -> Vec<usize> {
        (0..STAGES).filter(|i| self.on >> i & 1 == 1).collect()
    }
}
#[derive(Clone, Debug, PartialEq)]
struct Model {
    name: String,
    air: bool,
    way: Way,
    fastest: u16,
    effects: &'static [&'static str],
    motion: bool,
    /// Is one of ours, so that its light is known too.
    listed: bool,
    battery: bool,
    settings: bool,
    rated: bool,
    buttons: bool,
    lit: bool,
}
/// Fewer is faster for all of them.
fn pace(raw: u8) -> u8 {
    match raw { 0..=34 => 2, 35..=64 => 1, _ => 0 }
}
const PACES: [u8; 3] = [80, 50, 20];
/// As far as it can be told apart.
fn alike(a: &Light, b: &Light) -> bool {
    let colored = !matches!(&a.effect[..], "Off" | "Cycle" | "Wave" | UNCHANGED);
    let moving = !matches!(&a.effect[..], "Off" | "Static" | UNCHANGED);
    a.effect == b.effect && (a.brightness == b.brightness || a.effect == "Off") && (!colored || a.color == b.color) && (!moving || a.speed == b.speed)
}
/// The colours the Haste goes through on its own, as its maker's program works them out.
fn frames(l: &Light) -> Vec<Rgb> {
    const STOPS: [Rgb; 6] = [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255], [255, 0, 255], [255, 0, 0]];
    let speed = usize::from(l.speed);
    let dim = |c: [f64; 3]| c.map(|v| (v.floor() * f64::from(l.brightness) / 100.) as u8);
    match &l.effect[..] {
        "Breathing" => {
            let n = [120, 65, 30][speed];
            (0..n).map(|i| dim(l.color.map(|v| f64::from(v) * (std::f64::consts::PI * f64::from(i) / f64::from(n - 1)).sin() + 1e-9))).collect()
        }
        "Cycle" => {
            let n = [120, 100, 80][speed];
            let at = |i: usize| {
                let t = 5. * i as f64 / (n - 1) as f64;
                let k = (t as usize).min(4);
                dim([0, 1, 2].map(|c| f64::from(STOPS[k][c]) + (f64::from(STOPS[k + 1][c]) - f64::from(STOPS[k][c])) * (t - k as f64) + 1e-9))
            };
            (0..n).map(at).collect()
        }
        "Static" => vec![dim(l.color.map(f64::from))],
        _ => vec![[0; 3]],
    }
}
impl Model {
    fn recalled(&self) -> bool {
        self.effects == TABLE || self.effects == FRAMED
    }
    fn rates(&self) -> Vec<u16> {
        RATES.iter().map(|r| r.1).filter(|r| *r <= self.fastest).collect()
    }
    /// What it shows, where it tells. The rest only if it was saved here.
    fn light(&self, h: &Held, saved: Option<&Light>) -> Option<Light> {
        let b = h.light.as_ref()?;
        let percent = |raw: u8| ((u16::from(raw) * 200 + 255) / 510) as u8;
        let make = |effect: &str, color: &[u8], speed, brightness| Light { effect: effect.into(), color: [color[0], color[1], color[2]], speed, brightness, keys: vec![] };
        let kept = |shown: bool| saved.filter(|l| shown && self.effects.contains(&&l.effect[..])).cloned();
        let light = match self.way {
            Dart => {
                let effect = match b[..2] { _ if b[3] == 0 => "Off", [0, _] => "Static", [1, _] => "Cycle", [2, _] => "Breathing", [3, _] => "Reactive", _ => UNCHANGED };
                make(if b[..10] == b[10..] { effect } else { UNCHANGED }, &b[4..], pace(b[2]), if b[3] == 0 { 100 } else { b[3] })
            }
            // Its maker's program leaves this behind when it has stored one.
            Haste => kept(b[0] == 4).unwrap_or(make(UNCHANGED, &[255; 3], 1, 100)),
            Later => {
                let bright = percent(h.bright);
                let (effect, at) = match (b[0], b[14]) { (0, 0x80..) => ("Reactive", 14), (0, _) => ("Off", 0), (1, _) => ("Static", 0), (2, _) => ("Breathing", 0), (3, _) => ("Wave", 0), (4, _) => ("Cycle", 0), _ => (UNCHANGED, 0) };
                if b[0] == 6 && self.effects == FRAMED {
                    let l = kept(saved.is_some_and(|l| l.effect == "Static")).unwrap_or(make(UNCHANGED, &[255; 3], 1, 100));
                    return Some(Light { brightness: bright, ..l });
                }
                let effect = if self.effects.contains(&effect) { effect } else { UNCHANGED };
                make(effect, &b[at + 5..], pace(b[at + 1]), bright)
            }
        };
        Some(light)
    }
    fn keys(&self, h: &Held) -> BTreeMap<String, String> {
        let Some(all) = h.keys.as_ref().filter(|_| self.buttons) else { return BTreeMap::new() };
        let own = CLICKS.into_iter().chain([DPI]);
        // A later one only tells of those that were changed.
        let does = |i| all.iter().find(|k| k[1] == self.way.button(i)).map(|k| self.way.does([k[0], k[2], k[3]]));
        BUTTONS.iter().zip(own).enumerate().map(|(i, (name, usual))| (name.to_string(), does(i).unwrap_or(usual.into()))).collect()
    }
    fn more(&self, h: &Held) -> BTreeMap<String, i32> {
        let s = &h.sensor;
        let height = |raw: u8, all: [u8; 2]| all.iter().position(|v| *v == raw).map_or(-1, |i| i as i32);
        let all = match self.way {
            Dart => vec![],
            Haste => vec![(LIFT, height(s[0], HEIGHTS[0]))],
            Later => {
                let turn = if s[2] == 0 { 0 } else { i32::from(s[1] as i8) };
                [(LIFT, height(s[3], HEIGHTS[1])), (SNAP, i32::from(s[0] > 0)), (TURN, turn), (MOTION, i32::from(s[4] > 0))].into_iter().filter(|m| self.listed && (m.0 != MOTION || self.motion) || m.0 == LIFT).collect()
            }
        };
        all.into_iter().map(|(k, v)| (k.into(), v)).collect()
    }
    fn config(&self, h: &Held, saved: Option<&Light>) -> Result<Config> {
        let there = h.stages();
        let dpi: Vec<u32> = there.iter().map(|i| self.way.speed(h.dpi[*i])).collect();
        let active = there.iter().position(|i| *i == usize::from(h.active)).ok_or(STRANGE)?;
        if h.on >= 1 << STAGES || dpi.iter().any(|d| !(50..=self.way.dpi()[1]).contains(d)) {
            return Err(STRANGE.into());
        }
        Ok(Config {
            mouse: Some(Mouse { dpi, active: active as u8 + 1, polling: if self.rated { h.rate } else { 0 }, lift: 0, snapping: false }),
            light: if self.lit { self.light(h, saved) } else { None }, bindings: self.keys(h), more: self.more(h), ..Default::default()
        })
    }
    /// How it will be read afterwards. Fails for anything it cannot do.
    fn meant(&self, old: &Config, new: &Config) -> Result<Config> {
        let same = Config { mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        if same != *new || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) || old.light.is_some() != new.light.is_some() {
            return Err(INVALID.into());
        }
        let [low, high, step] = self.way.dpi();
        let mut ok = (1..=STAGES).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&b.active.into()) && b.lift == 0 && !b.snapping;
        ok &= b.dpi.iter().enumerate().all(|(i, d)| a.dpi.len() == b.dpi.len() && a.dpi[i] == *d || (low..=high).contains(d) && d.is_multiple_of(step));
        ok &= a.polling == b.polling || self.rated && self.rates().contains(&b.polling);
        ok &= new.bindings.iter().all(|(k, v)| old.bindings[k] == *v || self.way.act(v).is_some());
        ok &= new.more.iter().all(|(k, v)| old.more[k] == *v || if k == TURN { (-ANGLE..=ANGLE).contains(v) } else { (0..2).contains(v) });
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let mut out = new.clone();
        if let (Some(a), Some(b)) = (&old.light, &mut out.light) {
            if b == a {
                return Ok(out);
            }
            if b.speed > 2 || b.brightness > 100 || !b.keys.is_empty() || b.effect != UNCHANGED && !self.effects.contains(&&b.effect[..]) {
                return Err(INVALID.into());
            }
            if b.effect == UNCHANGED && (a.effect != UNCHANGED || self.way != Later || a.color != b.color || a.speed != b.speed) {
                return Err(FIRST.into());
            }
            // Without any it would be off.
            if self.way != Later {
                b.brightness = b.brightness.max(1);
            }
        }
        Ok(out)
    }
    /// The same as what is wanted, as far as it tells.
    fn holds(&self, h: &Held, new: &Config) -> bool {
        let Ok(now) = self.config(h, new.light.as_ref()) else { return false };
        let light = match (&now.light, &new.light) { (Some(a), Some(b)) => alike(a, b), (a, b) => a == b };
        light && Config { light: None, ..now } == Config { light: None, ..new.clone() }
    }
    /// Which stages are on, how fast each is and which one counts.
    fn plan(&self, h: &Held, m: &Mouse) -> (u8, u8, [u16; STAGES]) {
        let mut there = h.stages();
        let on = if there.len() == m.dpi.len() { h.on } else { (1 << m.dpi.len()) - 1 };
        if on != h.on {
            there = (0..m.dpi.len()).collect();
        }
        let mut all = h.dpi;
        for (i, dpi) in there.iter().zip(&m.dpi) {
            if self.way.speed(all[*i]) != *dpi {
                all[*i] = self.way.raw(*dpi);
            }
        }
        (on, there[usize::from(m.active) - 1] as u8, all)
    }

    /// What to tell the older ones.
    fn older(&self, h: &Held, old: &Config, new: &Config) -> Vec<Vec<u8>> {
        let mut all: Vec<Vec<u8>> = vec![];
        let Some(m) = &new.mouse else { return all };
        let (on, active, dpi) = self.plan(h, m);
        if on != h.on {
            all.push(vec![0xd3, 1, 0, 1, on]);
        }
        // One that is off cannot be told its speed.
        for i in (0..STAGES).filter(|i| on >> i & 1 == 1 && dpi[*i] != h.dpi[*i]) {
            let [low, high] = dpi[i].to_le_bytes();
            all.push(vec![0xd3, 2, i as u8, 2, low, high]);
        }
        if on != h.on || active != h.active {
            all.push(vec![0xd3, 0, 0, 1, active]);
        }
        if let Some(v) = new.more.get(LIFT).filter(|v| old.more.get(LIFT) != Some(*v)) {
            let v = HEIGHTS[0][*v as usize];
            all.push(vec![0xd3, 5, 0, 1, v, v]);
        }
        if self.rated && m.polling != h.rate {
            all.push(vec![0xd0, 0, 0, 1, RATES.iter().position(|r| r.1 == m.polling).unwrap_or(3) as u8]);
        }
        for (i, name) in BUTTONS.iter().enumerate().filter(|(_, n)| old.bindings.get(**n) != new.bindings.get(**n)) {
            if let Some([kind, a, _]) = new.bindings.get(*name).and_then(|v| self.way.act(v)) {
                all.push(vec![0xd4, i as u8, kind, 2, a, 0]);
            }
        }
        if let (Some(l), Some(b)) = (new.light.as_ref().filter(|_| old.light != new.light), &h.light) {
            if self.way == Dart {
                let kind = match &l.effect[..] { "Cycle" => 0x12, "Breathing" => 0x20, "Reactive" => 0x30, _ => 0 };
                let bright = if l.effect == "Off" { 0 } else { l.brightness };
                let speed = if pace(b[2]) == l.speed { b[2] } else { PACES[usize::from(l.speed)] };
                // Both at once would go wrong through the air.
                all.extend((0..2).map(|z| [&[0xd2, (z as u8) << 4, kind, 8][..], &l.color, &b[10 * z + 7..10 * z + 10], &[bright, speed]].concat()));
            } else {
                let colors = frames(l);
                let n = colors.len() as u8;
                let mut flat = colors.concat();
                flat.resize(360, 0);
                all.push(vec![0xd2, 0, 0x40, 8, 255, 255, 255, 0, 0, 0, 100, 0]);
                all.extend(flat.chunks(60).enumerate().map(|(i, part)| [&[0xda, n, i as u8, 60], part].concat()));
                all.push(vec![0xd9, 0, 0, 3, 0x55, n, 0x23]);
                all.push(vec![0xdb, 0x55]);
            }
        }
        if !all.is_empty() {
            all.push(vec![0xde, 0xff]);
        }
        all
    }
    /// What to tell a later one: first for now, then for good.
    fn later(&self, h: &Held, old: &Config, new: &Config) -> Vec<Vec<u8>> {
        let Some(m) = &new.mouse else { return vec![] };
        let (on, active, dpi) = self.plan(h, m);
        let mut table = h.table.clone();
        (table[1], table[2]) = (on, active);
        if m.polling != h.rate {
            table[0] = RATES.iter().find(|r| r.1 == m.polling).map_or(table[0], |r| r.0);
        }
        for (i, d) in dpi.iter().enumerate() {
            table[3 + 5 * i..5 + 5 * i].copy_from_slice(&d.to_le_bytes());
        }
        let mut sensor = h.sensor.clone();
        for (k, v) in new.more.iter().filter(|(k, v)| old.more.get(*k) != Some(*v)) {
            match &k[..] {
                SNAP => sensor[0] = *v as u8,
                TURN => (sensor[1], sensor[2]) = (*v as i8 as u8, u8::from(*v != 0)),
                LIFT => sensor[3] = HEIGHTS[1][*v as usize],
                _ => sensor[4] = *v as u8,
            }
        }
        let mut all = vec![];
        for slot in 0..2u8 {
            if table != h.table {
                all.push([&[0x32, 1, slot, 0][..], &table].concat());
            }
            if sensor != h.sensor {
                all.push([&[0x36, 1, slot, 0][..], &sensor].concat());
            }
            if let (Some(a), Some(b)) = (&old.light, &new.light) {
                if a.brightness != b.brightness {
                    all.push(vec![0x40, 1, slot, 0, ((u16::from(b.brightness) * 255 + 50) / 100) as u8]);
                }
                if !alike(&Light { brightness: b.brightness, ..a.clone() }, b) {
                    all.extend(self.shown(slot, b));
                }
            }
            if let (Some(keys), true) = (&h.keys, old.bindings != new.bindings) {
                let mut keys = keys.clone();
                for (i, name) in BUTTONS.iter().enumerate().filter(|(_, n)| old.bindings.get(**n) != new.bindings.get(**n)) {
                    let button = self.way.button(i);
                    keys.retain(|k| k[1] != button);
                    keys.extend(new.bindings.get(*name).and_then(|v| self.way.act(v)).map(|[kind, a, b]| [kind, button, a, b]));
                }
                // It only wants to hear of those that differ from the usual, after it forgot the others.
                keys.retain(|k| !(k[0] == 1 && k[1] == k[2] && k[3] == 1));
                all.push(vec![0x20, 5, slot, 0, slot]);
                if !keys.is_empty() {
                    let pages = keys.chunks(15);
                    all.push(vec![0x20, 1, slot, 0, pages.len() as u8, 1, keys.len() as u8]);
                    all.extend(pages.enumerate().map(|(i, page)| [&[0x20, 2, i as u8, 0][..], &page.concat()].concat()));
                }
            }
        }
        all
    }
    fn shown(&self, slot: u8, l: &Light) -> Vec<Vec<u8>> {
        let speed = [100, 50, 20][usize::from(l.speed)];
        let mut b = vec![0u8; 28];
        b[..4].copy_from_slice(&[0x42, 2, slot, 0]);
        let mut all = vec![];
        let color = |b: &mut Vec<u8>, at: usize| {
            b[at] = 1;
            b[at + 1..at + 4].copy_from_slice(&l.color);
        };
        match &l.effect[..] {
            "Static" if self.effects == FRAMED => {
                // A picture show with a single picture.
                all.push(vec![0x44, 3, 1, 1, 0, slot, 0, 0]);
                all.push([&[0x44, 4, 0, 0][..], &l.color].concat());
                (b[4], b[5]) = (6, 50);
            }
            "Static" => {
                b[4] = 1;
                color(&mut b, 8);
            }
            "Breathing" => {
                (b[4], b[5]) = (2, speed);
                color(&mut b, 8);
            }
            "Reactive" => {
                (b[18], b[19]) = (0x80, speed);
                color(&mut b, 22);
            }
            "Cycle" => (b[4], b[5], b[8]) = (4, speed, 0xfe),
            "Wave" => (b[4], b[5], b[8]) = (3, speed, 0xfe),
            _ => {}
        }
        all.push(b);
        all
    }

    fn device(&self, id: String, revision: u16) -> Device {
        let choice = |id, name, note, names: Names| Choice { id, name, note, names: names.iter().map(|n| n.1).collect(), range: if names.is_empty() { [-ANGLE, ANGLE, 1] } else { [0; 3] }, unit: if names.is_empty() { "\u{b0}" } else { "" } };
        let mut more = vec![];
        if self.way != Dart {
            more.push(choice(LIFT, "Lift-off distance", "How high it can be lifted and still move the pointer.", LOW_HIGH));
        }
        if self.way == Later && self.listed {
            more.push(choice(SNAP, "Angle snapping", "Straightens almost straight lines.", SWITCH));
            more.push(choice(TURN, "Sensor angle", "Turns the direction it moves in.", &[]));
        }
        if self.motion {
            more.push(choice(MOTION, "Motion sync", "Reads the sensor in step with the reports.", SWITCH));
        }
        let names = |all: &[(Act, &str)]| all.iter().filter(|d| d.1 != NOTHING).map(|d| d.1.to_string()).collect();
        let actions = || if self.way == Later { grouped(names(NEW_DOES), names(NEW_MEDIA), |n| self.way.act(n).is_some()) } else { grouped(names(OLD_DOES), names(OLD_MEDIA), |n| self.way.act(n).is_some()) };
        let limits = Limits {
            dpi: self.way.dpi(), stages: (1..=STAGES as u8).collect(), rates: if self.rated { self.rates() } else { vec![] },
            effects: if self.lit { self.effects.iter().map(|e| e.to_string()).collect() } else { vec![] }, buttons: if self.buttons { BUTTONS.map(Into::into).into() } else { vec![] },
            actions: if self.buttons { actions() } else { vec![] }, more: more.clone(), ..Default::default()
        };
        let s = self.settings;
        let painted = self.lit && !self.effects.is_empty();
        let capabilities = [
            ("battery", self.battery), ("dpi", s), ("polling", s && self.rated), ("lighting", self.lit), ("brightness", self.lit), ("speed", painted), ("plain", self.lit && !painted),
            ("recalled", self.lit && self.recalled()), ("buttons", s && self.buttons), ("more", s && !more.is_empty()),
        ];
        Device {
            id, model: self.name.clone(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits: if s { limits } else { Limits::default() }, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

/// The way there: messages of 64 bytes, for the later ones with their number in front.
trait Pipe {
    fn put(&self, b: &[u8; 64]) -> Result<()>;
    /// Nothing if it stays silent for that long.
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>>;
    fn wait(&self, ms: u64);
}
struct Link<P> {
    pipe: P,
    model: Model,
}
fn full(b: &[u8]) -> [u8; 64] {
    let mut all = [0; 64];
    all[..b.len()].copy_from_slice(b);
    all
}
impl<P: Pipe> Link<P> {
    fn put(&self, b: &[u8]) -> Result<()> {
        // What it said meanwhile is no answer.
        for _ in 0..32 {
            if self.pipe.get(0)?.is_none() {
                break;
            }
        }
        self.pipe.put(&full(b))
    }
    /// The first message that fits, out of what it has to say.
    fn heard(&self, tries: u8, ms: i32, fits: impl Fn(&[u8]) -> bool) -> Result<Option<Vec<u8>>> {
        for _ in 0..tries {
            match self.pipe.get(ms)? {
                Some(b) if b.len() == 64 && fits(&b) => return Ok(Some(b)),
                Some(_) => {}
                None => break,
            }
        }
        Ok(None)
    }
    fn ask(&self, b: &[u8]) -> Result<Vec<u8>> {
        let later = self.model.way == Later;
        let b = full(b);
        for _ in 0..3 {
            self.put(&b)?;
            let answer = self.heard(16, 400, |a| {
                if later {
                    // The Saga Pro answers one of them with another number.
                    a[1] == b[1] && (a[0] == b[0] + 1 || b[..2] == [0x42, 3] && a[0] == 0x41)
                } else {
                    a[..2] == b[..2]
                }
            })?;
            if let Some(a) = answer {
                return if !later && a[3..5] == [2, 0xec] { Err(INVALID.into()) } else { Ok(a) };
            }
        }
        Err(OFFLINE.into())
    }
    fn tell(&self, b: &[u8]) -> Result<()> {
        const REFUSED: &str = "The mouse did not take it. Try again.";
        if self.model.way != Later {
            self.put(b)?;
            // Not every one says yes, but one that says no is believed.
            let sent = full(b);
            let answer = self.heard(8, 120, |a| a[..3] == sent[..3])?;
            if answer.is_some_and(|a| a[..] != sent && a[3..5] == [2, 0xec]) {
                return Err(REFUSED.into());
            }
            self.pipe.wait(if b[0] == 0xde { 400 } else { 10 });
            return Ok(());
        }
        for _ in 0..2 {
            self.put(b)?;
            if let Some(a) = self.heard(8, 500, |a| a[..2] == [0xff, 1])? {
                if a[16] != 0 {
                    return Err(REFUSED.into());
                }
                // The receiver says yes at once. The mouse needs longer for these.
                if matches!((b[0], b[1]), (0x20, 2) | (0x42, 2) | (0x44, 4)) {
                    self.heard(8, 150, |a| a[0] == b[0] + 1 && a[1] == b[1])?;
                }
                self.pipe.wait(15);
                return Ok(());
            }
        }
        // Some take it without a word. Whether it did shows when it is read.
        Ok(())
    }

    fn awake(&self) -> Result<()> {
        let there = !self.model.air || if self.model.way == Later { self.ask(&[0x52, 1])?[2] == 1 } else { self.ask(&[0x46])?[3..5] == [1, 1] };
        if there { Ok(()) } else { Err(OFFLINE.into()) }
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        self.awake()?;
        let (b, at) = if self.model.way == Later { (self.ask(&[0x50, 2])?, 2) } else { (self.ask(&[0x51])?, 4) };
        Ok((Some(b[at]).filter(|v| (1..=100).contains(v)), b[at + 1] == 1))
    }
    fn held(&self) -> Result<Held> {
        self.awake()?;
        let m = &self.model;
        let words = |b: &[u8], step: usize| -> [u16; STAGES] { std::array::from_fn(|i| u16::from_le_bytes([b[step * i], b[step * i + 1]])) };
        if m.way != Later {
            let b = self.ask(&[0x53])?;
            let speeds = &b[12..22];
            // It tells the rest in one more. There the older one starts a byte earlier.
            let at = if m.way == Dart { 9 } else { 10 };
            let all = self.ask(&[0x50, 3]).ok().filter(|a| a[at..at + 10] == *speeds);
            let keys = all.as_ref().map(|a| (0..6).map(|i| [a[at + 25 + 3 * i], i as u8, a[at + 26 + 3 * i], 0]).collect());
            return Ok(Held {
                table: vec![], rate: all.and_then(|a| RATES[..4].get(usize::from(a[at + 43])).map(|r| r.1)).unwrap_or(0), on: b[5], active: b[4], dpi: words(speeds, 2),
                sensor: if m.way == Haste { vec![b[37]] } else { vec![] }, keys, light: if m.effects.is_empty() { None } else { Some(self.ask(&[0x52])?[4..24].to_vec()) }, bright: 0,
            });
        }
        let b = self.ask(&[0x32, 2, 0])?;
        let table = b[2..30].to_vec();
        let mut keys = None;
        if m.buttons {
            let pages = self.ask(&[0x20, 3, 0, 1])?[2];
            let mut all = vec![];
            for page in 0..pages.min(4) {
                let b = self.ask(&[0x20, 4, 0, page])?;
                all.extend(b[4..].as_chunks::<4>().0.iter().take_while(|k| k[0] > 0));
            }
            keys = Some(all);
        }
        Ok(Held {
            rate: RATES.iter().find(|r| r.0 == table[0]).map_or(0, |r| r.1), on: table[1], active: table[2], dpi: words(&table[3..], 5), sensor: self.ask(&[0x36, 2, 0])?[2..7].to_vec(), keys,
            light: if m.lit { Some(self.ask(&[0x42, 3, 0])?[2..26].to_vec()) } else { None }, bright: if m.lit { self.ask(&[0x40, 2, 0])?[2] } else { 0 }, table,
        })
    }

    fn know(pipe: P, vendor: u16, product: u16, called: &str) -> Result<Self> {
        let model = match MICE.iter().find(|k| (k.vendor, k.id) == (vendor, product)) {
            Some(k) => Model { name: k.name.into(), air: k.air, way: k.way, fastest: k.fastest, effects: k.effects, motion: k.motion, listed: true, battery: false, settings: false, rated: true, buttons: true, lit: k.way == Later || !k.effects.is_empty() },
            None => {
                let called = called.trim();
                let name = if called.is_empty() { "HyperX mouse".into() } else if called.starts_with("HyperX") { called.into() } else { format!("HyperX {called}") };
                let air = ["wireless", "receiver", "dongle", "2.4"].iter().any(|w| called.to_lowercase().contains(w));
                Model { name, air, way: Later, fastest: 1000, effects: &[], motion: false, listed: false, battery: false, settings: false, rated: true, buttons: true, lit: false }
            }
        };
        let mut link = Link { pipe, model };
        // A keyboard may speak the same language.
        if !link.model.listed && link.ask(&[0x10, 1])?[31] != 2 {
            return Err(INVALID.into());
        }
        link.awake()?;
        link.model.battery = link.battery().is_ok_and(|b| b.0.is_some());
        if link.model.way == Later {
            link.model.buttons = link.ask(&[0x20, 3, 0, 1]).is_ok_and(|b| b[2] <= 4);
            link.model.lit &= link.ask(&[0x42, 3, 0]).is_ok() && link.ask(&[0x40, 2, 0]).is_ok();
        }
        match link.held() {
            Ok(h) if link.model.config(&h, None).is_ok() => {
                let m = &mut link.model;
                m.settings = true;
                m.rated = h.rate > 0;
                m.buttons = h.keys.is_some();
            }
            // Its battery is still worth something.
            Ok(_) | Err(_) if link.model.battery => link.model.lit = false,
            Ok(_) => return Err(STRANGE.into()),
            Err(e) => return Err(e),
        }
        Ok(link)
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let m = &self.model;
        let now = self.held()?;
        if m.config(&now, old.light.as_ref())? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let new = m.meant(old, new)?;
        let all = if m.way == Later { m.later(&now, old, &new) } else { m.older(&now, old, &new) };
        for b in &all {
            self.tell(b)?;
        }
        for _ in 0..4 {
            if all.is_empty() || self.held().is_ok_and(|h| m.holds(&h, &new)) {
                return Ok(());
            }
            self.pipe.wait(150);
        }
        Err("The mouse did not take it. Try again.".into())
    }
}

struct Wire {
    device: HidDevice,
    numbered: bool,
}
impl Pipe for Wire {
    fn put(&self, b: &[u8; 64]) -> Result<()> {
        let sent = if self.numbered { self.device.write(b) } else { self.device.write(&[&[0], &b[..]].concat()) };
        sent.map(drop).map_err(|_| OFFLINE.into())
    }
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>> {
        let mut b = vec![0; 65];
        let n = self.device.read_timeout(&mut b, ms).map_err(|_| OFFLINE)?;
        b.resize(n.min(64), 0);
        Ok((n > 0).then_some(b))
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn listed(d: &DeviceInfo) -> Option<&'static Known> {
    MICE.iter().find(|k| (k.vendor, k.id) == (d.vendor_id(), d.product_id()))
}
/// Those that may take these messages. HP makes much else.
fn part(d: &DeviceInfo) -> bool {
    matches!(d.usage_page(), 0xff00 | 0xff13 | 0xff90) && (d.vendor_id() == HP || listed(d).is_some())
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d) && listed(d).map_or_else(|| KNOWN.lock().unwrap().get(d.path()).is_some_and(|m| m.air), |k| k.air)
}
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    let there = outputs(d);
    let numbered = listed(d).is_none_or(|k| k.way == Later);
    if !(if numbered { length(d) == 63 && NUMBERS.iter().all(|n| there.contains(n)) } else { length(d) == 64 && there == [0] }) {
        return Err(INVALID.into());
    }
    Ok(Wire { device: d.open_device(api).map_err(|_| BUSY)?, numbered })
}

/// Those that answered once.
static KNOWN: LazyLock<Mutex<HashMap<CString, Model>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<Link<Wire>> {
    let model = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    Ok(Link { pipe: wire(&api, d)?, model })
}
impl Provider for HyperX {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d)) {
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let Ok(link) = wire(api, d).and_then(|w| Link::know(w, d.vendor_id(), d.product_id(), d.product_string().unwrap_or_default())) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            let id = named("hyperx", d);
            let receiver = model.air.then(|| d.path().into());
            found.push(Target { device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let link = open(t)?;
        if link.model.battery { link.battery() } else { Err(INVALID.into()) }
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = open(t)?;
        if !link.model.settings {
            return Ok(Config::default());
        }
        link.model.config(&link.held()?, saved.get(&0).and_then(|c| c.light.as_ref()))
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if link.model.settings { link.apply(old, new) } else { Err(INVALID.into()) }
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if !link.model.holds(&link.held()?, &link.model.meant(old, new)?) {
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

    /// Behaves as their firmware was seen to.
    struct Fake {
        known: Known,
        /// For now, and for good.
        table: RefCell<[Vec<u8>; 2]>,
        sensor: RefCell<[Vec<u8>; 2]>,
        light: RefCell<[Vec<u8>; 2]>,
        bright: Cell<[u8; 2]>,
        keys: RefCell<[Vec<[u8; 4]>; 2]>,
        rate: Cell<u8>,
        /// Takes changes of speed and sensor only for good, as the Haste 2 S does.
        stubborn: bool,
        /// Says nothing when it is told something.
        quiet: bool,
        category: u8,
        online: Cell<bool>,
        ready: RefCell<VecDeque<Vec<u8>>>,
        told: RefCell<Vec<Vec<u8>>>,
    }
    fn fake(vendor: u16, id: u16) -> Fake {
        let known = MICE.iter().find(|k| (k.vendor, k.id) == (vendor, id)).cloned().unwrap_or(known((vendor, id), "", false, Later, 1000, &[], false));
        // The answer of a real Dart, of a real Haste 2 Wireless, and the notes of the Haste.
        let table = match known.way {
            Dart => vec![2, 7, 2, 0, 0x40, 1, 0x10, 0, 0x10, 0, 0x20, 0, 0x40, 0, 0x80, 0, 0x40, 1],
            Haste => vec![1, 15, 1, 0, 0xa0, 0, 0x10, 0, 4, 0, 8, 0, 16, 0, 32, 0, 160, 0],
            Later => vec![8, 0x1f, 2, 7, 0, 255, 0, 0, 15, 0, 0, 0, 255, 0x1f, 0, 255, 255, 0, 0x3f, 0, 0, 255, 0, 0x7f, 0, 255, 255, 255],
        };
        let light = match known.way {
            Dart => [1, 2, 0x20, 0x32, 255, 255, 255, 0, 0, 0].repeat(2),
            Haste => vec![0; 20],
            Later => [vec![6, 0x32], vec![0; 22]].concat(),
        };
        let keys = if known.way == Later { vec![] } else { (0..6).map(|i| if i == 5 { [7, 5, 8, 0] } else { [1, i, i + 1, 0] }).collect() };
        let two = |v: Vec<u8>| RefCell::new([v.clone(), v]);
        Fake {
            table: two(table), sensor: two(if known.way == Later { vec![0, 0, 0, 2, 0] } else { vec![1] }), light: two(light), bright: [255; 2].into(), keys: [keys.clone(), keys].into(), rate: 3.into(), stubborn: known.name == HASTE_2S,
            quiet: known.id == 0x0d97, category: 2, online: true.into(), ready: VecDeque::new().into(), told: vec![].into(), known,
        }
    }
    impl Fake {
        fn older(&self, b: &[u8; 64]) -> Option<Vec<u8>> {
            let dart = self.known.way == Dart;
            let mut a = *b;
            let mut put = |at: usize, v: &[u8]| a[at..at + v.len()].copy_from_slice(v);
            let no = |code| Some(full(&[b[0], b[1], b[2], 2, 0xec, code]).to_vec());
            let mut table = self.table.borrow_mut();
            let mut keys = self.keys.borrow_mut();
            let mut light = self.light.borrow_mut();
            let (table, keys, light) = (&mut table[0], &mut keys[0], &mut light[0]);
            match b[0] {
                0x46 if self.known.air => put(3, &[1, 1]),
                0x51 => put(3, &[3, 82, 1]),
                0x53 => {
                    put(4, table);
                    put(37, &self.sensor.borrow()[0]);
                }
                0x52 => put(4, light),
                0x50 if b[1] == 3 => {
                    let at = if dart { 9 } else { 10 };
                    put(at, &table[8..]);
                    keys.iter().enumerate().for_each(|(i, k)| put(at + 25 + 3 * i, &[k[0], k[2], if k[0] == 1 { 1 << (k[2] - 1) } else { k[2] }]));
                    put(at + 43, &[self.rate.get()]);
                }
                0xd0 if b[1..4] == [0, 0, 1] && b[4] < 4 => self.rate.set(b[4]),
                0xd3 => {
                    let on = |i: u8| i < 5 && table[1] >> i & 1 == 1;
                    match b[1] {
                        0 if on(b[4]) => table[0] = b[4],
                        1 if b[2] == 0 && (1..32).contains(&b[4]) => (table[0], table[1]) = (b[4].trailing_zeros() as u8, b[4]),
                        2 if on(b[2]) && b[3] == 2 => table[8 + 2 * usize::from(b[2])..10 + 2 * usize::from(b[2])].copy_from_slice(&b[4..6]),
                        5 if !dart && b[4] == b[5] => self.sensor.borrow_mut()[0] = vec![b[4]],
                        _ => return no(4),
                    }
                }
                0xd4 if b[1] < 6 && b[2] < 8 => keys[usize::from(b[1])] = [b[2], b[1], b[4], 0],
                0xd2 if dart => {
                    let at = 10 * usize::from(b[1] >> 4);
                    assert!(at < 20 && b[10] <= 100);
                    light[at..at + 10].copy_from_slice(&[&[b[2] >> 4, b[2] & 15, b[11], b[10]], &b[4..10]].concat());
                }
                0xd2 => light[0] = b[2] >> 4,
                0xd9..=0xdb if !dart => {}
                0xde => assert_eq!(b[1], 255),
                _ => return no(0),
            }
            // The Haste says nothing when it is told something.
            (dart || b[0] < 0xd0).then(|| a.to_vec())
        }
        fn later(&self, b: &[u8; 64]) -> Vec<Vec<u8>> {
            let slot = usize::from(b[2].min(1));
            let reply = |v: &[u8]| full(&[&[b[0] + 1, b[1]], v].concat()).to_vec();
            let yes = |no: u8| full(&[&[0xff, 1][..], &[7; 12], &[b[0], b[1], no]].concat()).to_vec();
            let both = |to: &RefCell<[Vec<u8>; 2]>, v: &[u8]| {
                if !self.stubborn || slot == 1 {
                    let mut to = to.borrow_mut();
                    to[slot] = v.to_vec();
                    if self.stubborn {
                        to[0] = v.to_vec();
                    }
                }
            };
            match (b[0], b[1]) {
                (0x52, 1) => return vec![reply(&[self.online.get().into()])],
                (0x10, 1) => return vec![reply(&[&[0; 29][..], &[self.category]].concat())],
                _ if !self.online.get() => return vec![yes(0)],
                (0x50, 2) => return vec![yes(0), reply(&[50, 0, 24, 0, 0x9e, 14, 1])],
                (0x32, 2) => return vec![yes(0), full(&[0xfb, 8, 1]).to_vec(), reply(&self.table.borrow()[slot])],
                (0x36, 2) => return vec![reply(&self.sensor.borrow()[slot])],
                (0x40, 2) => return vec![reply(&[self.bright.get()[0]])],
                (0x42, 3) => {
                    let mut a = reply(&self.light.borrow()[0]);
                    a[0] = if self.known.name == SAGA { 0x41 } else { 0x43 };
                    return vec![a];
                }
                (0x20, 3) => return vec![reply(&[u8::from(!self.keys.borrow()[slot].is_empty()), 1])],
                (0x20, 4) => return vec![reply(&[&[1, 0][..], &self.keys.borrow()[slot].concat()].concat())],
                (0x32, 1) => both(&self.table, &b[4..32]),
                (0x36, 1) => both(&self.sensor, &b[4..9]),
                (0x40, 1) => {
                    let mut all = self.bright.get();
                    all[slot] = b[4];
                    self.bright.set(all);
                }
                (0x42, 2) => {
                    self.light.borrow_mut()[slot] = b[4..28].to_vec();
                    return vec![yes(0), reply(&[])];
                }
                (0x44, 3) => assert_eq!(b[2..5], [1, 1, 0]),
                (0x44, 4) => return vec![yes(0), reply(&[0, 0])],
                (0x20, 5) => {
                    let mut keys = self.keys.borrow_mut();
                    keys[slot].clear();
                    if b[4] == 1 {
                        keys[0].clear();
                    }
                }
                (0x20, 1) => assert_eq!((b[4], b[5]), (1, 1)),
                (0x20, 2) => {
                    // It belongs to the one that was named before.
                    let slot = usize::from(self.told.borrow().iter().rev().find(|b| b[..2] == [0x20, 1]).unwrap()[2]);
                    let mut keys = self.keys.borrow_mut();
                    keys[slot] = b[4..].as_chunks::<4>().0.iter().take_while(|k| k[0] > 0).copied().collect();
                    if slot == 1 {
                        keys[0] = keys[1].clone();
                    }
                    return vec![yes(0), reply(&[])];
                }
                _ => return vec![yes(1)],
            }
            if self.quiet { vec![] } else { vec![yes(0)] }
        }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8; 64]) -> Result<()> {
            assert!(self.ready.borrow().is_empty());
            if self.known.way == Later {
                if matches!((b[0], b[1]), (0x32 | 0x36 | 0x40, 1) | (0x42, 2) | (0x44, 3..=4) | (0x20, 1 | 2 | 5)) {
                    self.told.borrow_mut().push(b.to_vec());
                }
                self.ready.borrow_mut().extend(self.later(b));
            } else {
                if b[0] >= 0xd0 {
                    self.told.borrow_mut().push(b.to_vec());
                }
                let answer = if self.online.get() { self.older(b) } else { (b[0] == 0x46).then(|| full(&[0x46, 0, 0, 1, 0]).to_vec()) };
                self.ready.borrow_mut().extend(answer);
            }
            Ok(())
        }
        fn get(&self, _: i32) -> Result<Option<Vec<u8>>> {
            Ok(self.ready.borrow_mut().pop_front())
        }
        fn wait(&self, _: u64) {}
    }
    fn each() -> Vec<Link<Fake>> {
        MICE.iter().map(|k| (k.vendor, k.id)).chain([(HP, 0x7777)]).map(|(v, id)| Link::know(fake(v, id), v, id, "HyperX Pulsefire Haste 9").unwrap()).collect()
    }
    fn read(link: &Link<Fake>, saved: Option<&Light>) -> Config {
        link.model.config(&link.held().unwrap(), saved).unwrap()
    }
    fn at(all: &[Link<Fake>], id: u16) -> &Link<Fake> {
        all.iter().find(|l| l.pipe.known.id == id).unwrap()
    }

    #[test]
    fn every_one_is_read() {
        let all = each();
        for link in &all {
            let (device, c, m) = (link.model.device("x".into(), 1), read(link, None), &link.model);
            assert!(m.settings && link.pipe.told.borrow().is_empty(), "{}", m.name);
            assert_eq!(c.bindings.values().map(|v| &v[..]).collect::<Vec<_>>(), ["Back", DPI, "Forward", "Left click", "Middle click", "Right click"]);
            assert_eq!(device.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert_eq!(device.capabilities.contains(&"lighting"), c.light.is_some());
            assert_eq!(device.limits.rates.last(), Some(&m.fastest));
            for d in m.way.own() {
                assert_eq!((m.way.act(d.1), m.way.does(d.0)), (Some(d.0), d.1.to_string()));
            }
            for (_, names) in &device.limits.actions {
                assert!(names.iter().all(|n| m.way.act(n).is_some_and(|a| m.way.does(a) == *n)));
            }
            let c = c.mouse.unwrap();
            let (dpi, active) = match m.way { Dart => (vec![800, 1600, 3200], 3), Haste => (vec![400, 800, 1600, 3200], 2), Later => (vec![400, 800, 1600, 3200, 6400], 3) };
            assert_eq!(c, Mouse { dpi, active, polling: 1000, lift: 0, snapping: false });
            assert_eq!(link.battery().unwrap(), if m.way == Later { (Some(50), false) } else { (Some(82), true) });
        }
        let light = |id| read(at(&all, id), None).light;
        assert_eq!(light(0x16e1).unwrap(), Light { effect: "Cycle".into(), color: [255; 3], speed: 2, brightness: 50, keys: vec![] });
        assert_eq!([0x028e, 0x0f98, 0x06bf, 0x0cbd].map(|id| light(id).unwrap().effect), [UNCHANGED; 4]);
        assert!(light(0x1727).is_none() && light(0x7777).is_none());
        let last = at(&all, 0x7777);
        assert_eq!((&last.model.name[..], last.model.device("x".into(), 1).capabilities), ("HyperX Pulsefire Haste 9", vec!["battery", "dpi", "polling", "buttons", "more"]));
        assert_eq!(read(last, None).more, [("lift".into(), 1)].into());
        let ids: HashSet<_> = MICE.iter().map(|k| (k.vendor, k.id)).collect();
        assert_eq!(ids.len(), MICE.len());
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for link in each() {
            let m = &link.model;
            let saved: RefCell<Option<Light>> = None.into();
            let before = link.held().unwrap();
            let step = |change: &dyn Fn(&mut Config), kinds: &[u8]| {
                let old = read(&link, saved.borrow().as_ref());
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap_or_else(|e| panic!("{} {e} {new:?}", m.name));
                let mut told: Vec<u8> = link.pipe.told.borrow().iter().map(|b| b[0]).collect();
                if m.way == Later {
                    // Twice, unless it says nothing. Then it is told once more.
                    let slots: HashSet<u8> = link.pipe.told.borrow().iter().filter(|b| b[0] != 0x44 && b[..2] != [0x20, 2]).map(|b| b[2]).collect();
                    assert!(slots.len() == 2 || told.is_empty());
                } else if !told.is_empty() {
                    assert_eq!(told.pop(), Some(0xde));
                }
                told.dedup();
                assert_eq!(told.into_iter().collect::<HashSet<_>>(), kinds.iter().copied().collect(), "{} {new:?}", m.name);
                *saved.borrow_mut() = new.light.clone();
                let now = read(&link, new.light.as_ref());
                assert!(m.holds(&link.held().unwrap(), &m.meant(&old, &new).unwrap()));
                assert_eq!((&now.mouse, &now.bindings, &now.more), (&new.mouse, &new.bindings, &new.more));
            };
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            let pick = |older: u8, later: u8| [if m.way == Later { later } else { older }];
            step(&|_| {}, &[]);
            step(&|c| mouse(c, &|m| m.dpi[1] = 11_800), &pick(0xd3, 0x32));
            step(&|c| mouse(c, &|m| m.active = 1), &pick(0xd3, 0x32));
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![400, 700, 1000, 2000, 16_000], 5)), &pick(0xd3, 0x32));
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![1200], 1)), &pick(0xd3, 0x32));
            for rate in m.rates() {
                step(&|c| mouse(c, &|m| m.polling = rate), if read(&link, None).mouse.unwrap().polling == rate { vec![] } else { pick(0xd0, 0x32).into() }.as_slice());
            }
            step(&|c| { c.bindings.insert("Back button".into(), "F13".into()); c.bindings.insert("DPI button".into(), "Volume up".into()); }, &pick(0xd4, 0x20));
            step(&|c| { c.bindings.insert("Back button".into(), "Left click".into()); c.bindings.insert("Left button".into(), NOTHING.into()); }, &pick(0xd4, 0x20));
            for (name, own) in BUTTONS.iter().zip(CLICKS.into_iter().chain([DPI])) {
                step(&|c| { c.bindings.insert(name.to_string(), own.into()); }, if read(&link, None).bindings[*name] == own { vec![] } else { pick(0xd4, 0x20).into() }.as_slice());
            }
            assert_eq!(link.held().unwrap().keys, before.keys);
            for id in read(&link, None).more.into_keys() {
                let ends = if id == TURN { [-30, 0] } else { [1, 0] };
                for to in ends.into_iter().chain([ends[0]]) {
                    if read(&link, None).more[&id] != to {
                        step(&|c| { c.more.insert(id.clone(), to); }, &pick(0xd3, 0x36));
                    }
                }
            }
            let kinds: &[u8] = match (m.way, m.effects == FRAMED) { (Dart, _) => &[0xd2], (Haste, _) => &[0xd2, 0xda, 0xd9, 0xdb], (_, true) => &[0x42, 0x44], _ => &[0x42] };
            for effect in m.effects {
                let kinds = if m.effects == FRAMED && *effect != "Static" { &[0x42] } else { kinds };
                step(&|c| { let l = c.light.as_mut().unwrap(); (l.effect, l.color, l.speed) = (effect.to_string(), [9, 99, 200], 0); }, kinds);
            }
            if m.lit && !m.effects.is_empty() {
                step(&|c| { let l = c.light.as_mut().unwrap(); (l.effect, l.color) = ("Static".into(), [1, 2, 3]); }, kinds);
                step(&|c| c.light.as_mut().unwrap().brightness = 0, if m.way == Later { &[0x40] } else { kinds });
                assert_eq!(read(&link, saved.borrow().as_ref()).light.unwrap().color, [1, 2, 3]);
            }
            if m.lit && m.way == Later {
                step(&|c| c.light.as_mut().unwrap().brightness = 33, &[0x40]);
                assert_eq!(link.pipe.bright.get(), [84; 2]);
            }
            if m.way == Later {
                let f = &link.pipe;
                assert_eq!((&f.table.borrow()[0], &f.sensor.borrow()[0], &f.light.borrow()[0]), (&f.table.borrow()[1], &f.sensor.borrow()[1], &f.light.borrow()[1]));
                // The colours of the stages stay, also of those that are off now.
                assert_eq!(f.table.borrow()[0][25..], [255; 3]);
            }
        }
    }

    #[test]
    fn it_speaks_as_was_recorded() {
        let bytes = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect::<Vec<_>>();
        let all = each();
        let haste = at(&all, 0x028e);
        let told = |effect: &str, color| {
            let old = read(haste, None);
            let new = Config { light: Some(Light { effect: effect.into(), color, speed: 1, brightness: 100, keys: vec![] }), ..old.clone() };
            haste.model.older(&haste.held().unwrap(), &old, &new)
        };
        let breath = told("Breathing", [255, 0, 0]);
        assert_eq!(breath[0], bytes("d2004008ffffff0000006400"));
        assert!(breath[1].starts_with(&bytes("da41003c0000000c00001800002500003100003d00004a00005500006100006d00007800008300008d0000970000a10000ab0000b40000bc0000c50000")));
        assert!(breath[2].starts_with(&bytes("da41013cd40000da0000e00000e60000eb0000f00000f40000f70000fa0000fc0000fd0000fe0000ff0000fe0000fd0000fc0000fa0000f70000f40000")));
        assert!(breath[4].starts_with(&bytes("da41033c3100002500001800000c0000000000000000000000000000")));
        assert_eq!(breath[7..], [bytes("d9000003554123"), bytes("db55"), bytes("deff")]);
        let cycle = told("Cycle", [0; 3]);
        assert!(cycle[1].starts_with(&bytes("da64003cff0000ff0c00ff1900ff2600ff3300ff4000ff4d00ff5a00ff6700ff7300ff8000ff8d00ff9a00ffa700ffb400ffc100ffce00ffda00ffe700")));
        assert!(cycle[3].starts_with(&bytes("da64023c00f90500ec1200e01e00d32b00c63800b94500ac52009f5f00926c008579007985006c92005f9f0052ac0045b90038c6002bd3001ee00012ec")));
        assert!(cycle[5].starts_with(&bytes("da64043cff00f4ff00e7ff00daff00ceff00c1ff00b4ff00a7ff009aff008dff0080ff0073ff0067ff005aff004dff0040ff0033ff0026ff0019ff000c")));
        assert_eq!(told("Static", [255, 0, 0])[1][..8], bytes("da01003cff000000"));

        // What its maker's program was seen to send to a later one.
        let link = at(&all, 0x0f98);
        let old = read(link, None);
        let mut new = old.clone();
        new.bindings.insert("Forward button".into(), "Back".into());
        let sent = link.model.later(&link.held().unwrap(), &old, &new);
        assert_eq!(sent, ["2005000000", "20010000010101", "2002000001100801", "2005010001", "20010100010101", "2002000001100801"].map(bytes));
        let mut new = old.clone();
        new.mouse.as_mut().unwrap().polling = 250;
        assert_eq!(link.model.later(&link.held().unwrap(), &old, &new)[1], bytes("32010100201f020700ff00000f000000ff1f00ffff003f0000ff007f00ffffff"));
        assert_eq!(at(&all, 0x06bf).model.shown(1, &Light { effect: "Static".into(), color: [255, 0, 255], speed: 1, brightness: 100, keys: vec![] })[..2], [bytes("4403010100010000"), bytes("44040000ff00ff")]);
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for link in each() {
            let m = &link.model;
            let old = read(&link, None);
            let mouse = |change: &dyn Fn(&mut Mouse)| {
                let mut c = old.clone();
                change(c.mouse.as_mut().unwrap());
                c
            };
            let key = |name: &str, does: &str| {
                let mut c = old.clone();
                c.bindings.insert(name.into(), does.into());
                c
            };
            let more = |id: &str, v| {
                let mut c = old.clone();
                c.more.insert(id.into(), v);
                c
            };
            let lit = |effect: &str, speed, brightness| Config { light: Some(Light { effect: effect.into(), color: [1; 3], speed, brightness, keys: vec![] }), ..old.clone() };
            for wrong in [
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 6]), mouse(&|m| m.dpi[0] = 50), mouse(&|m| m.dpi[0] = 26_050), mouse(&|m| m.dpi[0] = 815), mouse(&|m| m.active = 0), mouse(&|m| m.active = 6),
                mouse(&|m| m.polling = 8000), mouse(&|m| m.polling = 0), mouse(&|m| m.lift = 1), key("Left button", NOTHING), key("Right button", "Party"), key("Wheel", NOTHING), more(LIFT, 2), more(LIFT, -1), more(TURN, 31),
                more("party", 1), lit("Party", 1, 50), lit("Static", 3, 50), lit("Static", 1, 101), lit(UNCHANGED, 1, 50), Config { profile: 3, ..old.clone() }, Config { mouse: None, ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{} {wrong:?}", m.name);
            }
            link.pipe.online.set(false);
            if m.air || m.way != Later {
                assert!(link.battery().is_err() && link.held().is_err() && link.apply(&old, &mouse(&|m| m.active = 1)).is_err());
            }
            assert!(link.pipe.told.borrow().is_empty(), "{}", m.name);
        }
        for k in MICE.iter().filter(|k| k.air) {
            let f = fake(k.vendor, k.id);
            f.online.set(false);
            assert_eq!(Link::know(f, k.vendor, k.id, "").err().unwrap(), OFFLINE);
        }
        // A keyboard, and a mouse that holds something strange.
        let board = Fake { category: 1, ..fake(HP, 0x7777) };
        assert_eq!(Link::know(board, HP, 0x7777, "").err().unwrap(), INVALID);
        for (vendor, id, at, v) in [(HP, 0x0f98, 1, 0), (HP, 0x0f98, 2, 7), (HP, 0x0f98, 4, 99), (KINGSTON, 0x16e1, 0, 4), (HP, 0x028e, 9, 9)] {
            let odd = fake(vendor, id);
            odd.table.borrow_mut()[0][at] = v;
            assert_eq!(Link::know(odd, vendor, id, "").unwrap().model.device("x".into(), 1).capabilities, ["battery"]);
        }
        // One that cannot be told a thing says so.
        let link = at(&each(), 0x16e1).pipe.known.clone();
        let link = Link::know(fake(link.vendor, link.id), link.vendor, link.id, "").unwrap();
        assert!(link.tell(&[0xd9]).is_err() && link.tell(&[0xd3, 2, 0, 2, 0xec, 0]).is_ok());
        // Buttons of others are kept.
        let later = Link::know(fake(HP, 0x0bb8), HP, 0x0bb8, "").unwrap();
        later.pipe.keys.borrow_mut()[0] = vec![[5, 0x40, 1, 2], [3, 8, 36, 2]];
        let old = read(&later, None);
        assert_eq!(old.bindings["Back button"], "Other 032402");
        let mut new = old.clone();
        new.bindings.insert("Right button".into(), "A".into());
        later.apply(&old, &new).unwrap();
        assert_eq!(later.pipe.keys.borrow()[1], [[5, 0x40, 1, 2], [3, 8, 36, 2], [2, 2, 4, 0]]);
    }
}
