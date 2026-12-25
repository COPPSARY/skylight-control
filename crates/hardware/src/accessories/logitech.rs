//! Everything of Logitech that speaks HID++. A device tells its name, its kind and what it can do,
//! so there is no list of models here. The facts about the messages come from libratbag and Solaar.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::{cell::Cell, time::Instant};

pub struct Logitech;
const VENDOR: u16 = 0x046d;
const BUSY: &str = "It did not confirm the change. Close Logitech G HUB or Options+ and try again.";
const INVALID: &str = "This model cannot do that.";
const REFUSED: &str = "The device refused this.";
const UNCHANGED: &str = "Unchanged";
/// Not through a receiver.
const DIRECT: u8 = 0xff;

// What a device can have, by its number.
const ABOUT: u16 = 0x0003;
const NAME: u16 = 0x0005;
const LEVEL: u16 = 0x1000;
const VOLTAGE: u16 = 0x1001;
const UNIFIED: u16 = 0x1004;
const MEASURED: u16 = 0x1f20;
const DPI: u16 = 0x2201;
const DPI_NEW: u16 = 0x2202;
const RATE: u16 = 0x8060;
const COLOURS: u16 = 0x8070;
const RGB: u16 = 0x8071;
const MEMORY: u16 = 0x8100;
const KEYLIGHT: u16 = 0x1982;
const POINTER: u16 = 0x2205;
const FN_HOST: u16 = 0x40a3;

/// Settings of their own, each with the number of what it belongs to.
struct Extra { feature: u16, id: &'static str, name: &'static str, note: &'static str, names: &'static [&'static str], range: [i32; 3], unit: &'static str }
const fn pick(feature: u16, id: &'static str, name: &'static str, note: &'static str, names: &'static [&'static str]) -> Extra {
    Extra { feature, id, name, note, names, range: [0; 3], unit: "" }
}
const SWITCH: &[&str] = &["Off", "On"];
const WHEEL: &[&str] = &["Free", "In steps", "Both"];
const EXTRAS: [Extra; 10] = [
    pick(0x2110, "wheel", "Scroll wheel", "Both: in steps, and free as soon as it is turned fast.", WHEEL),
    pick(0x2111, "wheel", "Scroll wheel", "Both: in steps, and free as soon as it is turned fast.", WHEEL),
    pick(0x2121, "reverse", "Scroll the other way round", "", SWITCH),
    pick(0x2150, "thumb", "Turn the thumb wheel the other way round", "", SWITCH),
    pick(0x40a0, "row", "Top row without Fn", "", &["F1 to F12", "Media keys"]),
    pick(0x40a2, "row", "Top row without Fn", "", &["F1 to F12", "Media keys"]),
    pick(FN_HOST, "row", "Top row without Fn", "", &["F1 to F12", "Media keys"]),
    pick(KEYLIGHT, "keylight", "Key light", "", SWITCH),
    Extra { feature: POINTER, id: "pointer", name: "Pointer speed", note: "", names: &[], range: [20, 195, 5], unit: "%" },
    Extra { feature: 0x8300, id: "sidetone", name: "Hear your own voice", note: "", names: &[], range: [0, 100, 5], unit: "%" },
];

/// What is known about one of them, asked once each time it connects.
struct Known {
    name: String,
    kind: &'static str,
    /// The same in every place it can be connected to.
    unit: Option<[u8; 4]>,
    features: BTreeMap<u16, u8>,
    /// Lowest, highest and one step of each part.
    dpi: Vec<[u32; 3]>,
    /// How long it waits between two reports, in milliseconds.
    rates: Vec<u8>,
    memory: Option<Memory>,
    zones: Vec<Zone>,
    extras: Vec<&'static Extra>,
    /// Register and the older way to tell its battery.
    register: Option<u8>,
    profiles: u8,
}
#[derive(Clone, Copy)]
struct Memory { count: u8, buttons: u8, size: usize }
/// Its effects, in the order it counts them.
struct Zone { effects: Vec<u16> }
/// By its path and its place behind a receiver.
type All = HashMap<(CString, u8), Arc<Known>>;
static KNOWN: LazyLock<Mutex<All>> = LazyLock::new(Mutex::default);

trait Wire {
    fn put(&self, b: &[u8]) -> Result<()>;
    /// None when nothing came for a moment.
    fn get(&self) -> Result<Option<Vec<u8>>>;
}
/// Windows shows short and long messages as two devices.
struct Pipe { long: HidDevice, short: Option<HidDevice> }
impl Wire for Pipe {
    fn put(&self, b: &[u8]) -> Result<()> {
        let to = if b[0] == 0x10 { self.short.as_ref().ok_or(OFFLINE)? } else { &self.long };
        to.write(b).map(drop).map_err(|_| OFFLINE.into())
    }
    fn get(&self) -> Result<Option<Vec<u8>>> {
        let mut b = [0; 64];
        for d in [Some(&self.long), self.short.as_ref()].into_iter().flatten() {
            let n = d.read_timeout(&mut b, 4).map_err(|_| OFFLINE)?;
            if n >= 6 {
                return Ok(Some(b[..n].to_vec()));
            }
        }
        Ok(None)
    }
}
struct Link<W> { wire: W, index: u8, short: bool, turn: Cell<u8> }

impl<W: Wire> Link<W> {
    fn new(wire: W, index: u8, short: bool) -> Self {
        Self { wire, index, short, turn: Cell::new(8) }
    }
    /// Both bytes come back with the answer.
    fn ask(&self, to: u8, [a, b]: [u8; 2], args: &[u8], wait: u64) -> Result<[u8; 16]> {
        let long = !self.short || args.len() > 3;
        let mut m = vec![0; if long { 20 } else { 7 }];
        m[..4].copy_from_slice(&[if long { 0x11 } else { 0x10 }, to, a, b]);
        m[4..4 + args.len()].copy_from_slice(args);
        self.wire.put(&m)?;
        let end = Instant::now() + Duration::from_millis(wait);
        while Instant::now() < end {
            let Some(r) = self.wire.get()? else { continue };
            // Over Bluetooth it may call itself zero.
            if r[1] != to && r[1] != to ^ 0xff {
                continue;
            }
            match r[2] {
                // The receiver, or an old device.
                0x8f if r[3..5] == [a, b] => return Err(if r[5] == 1 { REFUSED } else { OFFLINE }.into()),
                0xff if r[3..5] == [a, b] => return Err(if r[5] == 8 { BUSY } else { REFUSED }.into()),
                _ if r[2..4] == [a, b] => {
                    let mut out = [0; 16];
                    let n = (r.len() - 4).min(16);
                    out[..n].copy_from_slice(&r[4..4 + n]);
                    return Ok(out);
                }
                _ => {}
            }
        }
        Err(OFFLINE.into())
    }
    /// Programs tell their own answers by a number they choose.
    fn turn(&self) -> u8 {
        self.turn.set(if self.turn.get() >= 15 { 8 } else { self.turn.get() + 1 });
        self.turn.get()
    }
    fn at(&self, index: u8, function: u8, args: &[u8]) -> Result<[u8; 16]> {
        self.ask(self.index, [index, function << 4 | self.turn()], args, 1000)
    }
    /// The first number of its protocol. None when nothing is there.
    fn there(&self) -> Option<u8> {
        match self.ask(self.index, [0, 0x10 | self.turn()], &[0, 0, 0x5a], 400) {
            Ok(r) => (r[2] == 0x5a).then_some(r[0]),
            Err(e) => (e == REFUSED).then_some(1),
        }
    }
    fn register(&self, to: u8, register: u8, args: &[u8]) -> Result<[u8; 16]> {
        self.ask(to, [if register == 0xb5 { 0x83 } else { 0x81 }, register], args, 500)
    }
}

fn number(b: &[u8]) -> u32 {
    b.iter().fold(0, |n, b| n << 8 | u32::from(*b))
}
/// Each part of what it can be set to: single values, or from, to and the step between them.
fn parts(list: &[u8]) -> Vec<[u32; 3]> {
    let mut all: Vec<[u32; 3]> = vec![];
    let mut values = list.as_chunks::<2>().0.iter().map(|b| number(b));
    while let Some(v) = values.next().filter(|v| *v > 0) {
        if v >= 0xe000 {
            let (Some(last), Some(to)) = (all.last_mut(), values.next()) else { return vec![] };
            if v == 0xe000 || to <= last[1] {
                return vec![];
            }
            // It goes on where the one before ended.
            let from = last[1];
            if last[0] == last[1] { *last = [from, to, v - 0xe000] } else { all.push([from, to, v - 0xe000]) }
        } else {
            all.push([v, v, 1]);
        }
    }
    all
}
/// The nearest it can really do.
fn snap(parts: &[[u32; 3]], v: u32) -> u32 {
    let near = |[a, b, step]: &[u32; 3]| {
        let v = v.clamp(*a, *b);
        (a + (v - a + step / 2) / step * step).min(*b)
    };
    parts.iter().map(near).min_by_key(|n| n.abs_diff(v)).unwrap_or(v)
}
/// Percent for a battery that only tells its voltage.
fn charge(mv: u32) -> u8 {
    const TABLE: [(u32, u32); 13] = [
        (3500, 0), (3579, 2), (3646, 5), (3671, 10), (3717, 20), (3751, 30), (3778, 40), (3811, 50), (3859, 60), (3922, 70), (3989, 80),
        (4067, 90), (4186, 100),
    ];
    let mv = mv.clamp(TABLE[0].0, TABLE[12].0);
    let i = TABLE.iter().position(|t| mv <= t.0).unwrap_or(12).max(1);
    let ((a, low), (b, high)) = (TABLE[i - 1], TABLE[i]);
    (low + (high - low) * (mv - a) / (b - a)) as u8
}

impl<W: Wire> Link<W> {
    fn know(&self, version: u8) -> Result<Known> {
        let mut k = Known {
            name: String::new(), kind: "mouse", unit: None, features: BTreeMap::new(), dpi: vec![], rates: vec![], memory: None, zones: vec![],
            extras: vec![], register: None, profiles: 1,
        };
        if version < 2 {
            // Older ones tell their battery at most, and the receiver knows their name.
            k.register = [0x0d, 0x07].into_iter().find(|r| self.register(self.index, *r, &[]).is_ok());
            if self.index != DIRECT {
                if let Ok(r) = self.register(DIRECT, 0xb5, &[0x3f + self.index]) {
                    k.name = text(&r[2..2 + r[1].min(14) as usize]);
                }
                if let Ok(r) = self.register(DIRECT, 0xb5, &[0x1f + self.index]) {
                    k.kind = if matches!(r[7] & 15, 1 | 3) { "keyboard" } else { "mouse" };
                }
            }
            return Ok(k);
        }
        let mut wanted = vec![ABOUT, NAME, LEVEL, VOLTAGE, UNIFIED, MEASURED, DPI, DPI_NEW, RATE, COLOURS, RGB, MEMORY];
        wanted.extend(EXTRAS.iter().map(|e| e.feature));
        for f in wanted {
            match self.at(0, 0, &f.to_be_bytes())?[0] {
                0 => {}
                i => drop(k.features.insert(f, i)),
            }
        }
        if k.features.contains_key(&ABOUT) {
            let r = self.call(&k, ABOUT, 0, &[])?;
            k.unit = Some([r[1], r[2], r[3], r[4]]).filter(|u| *u != [0; 4] && *u != [0xff; 4]);
        }
        if k.features.contains_key(&NAME) {
            let n = self.call(&k, NAME, 0, &[])?[0] as usize;
            let mut name = vec![];
            while name.len() < n.min(64) {
                name.extend(self.call(&k, NAME, 1, &[name.len() as u8])?);
            }
            k.name = text(&name[..n.min(name.len())]);
            k.kind = match self.call(&k, NAME, 2, &[])?[0] {
                0 | 2 => "keyboard",
                3..=5 => "mouse",
                8 => "headset",
                12 => "controller",
                _ => "other",
            };
        }
        k.dpi = self.speeds(&k).unwrap_or_default();
        if k.features.contains_key(&RATE) && k.kind == "mouse" {
            let flags = self.call(&k, RATE, 0, &[])?[0];
            k.rates = [8, 4, 2, 1].into_iter().filter(|ms| flags >> (ms - 1) & 1 == 1).collect();
        }
        k.zones = self.zones(&k).unwrap_or_default();
        if k.features.contains_key(&MEMORY) {
            let r = self.call(&k, MEMORY, 0, &[])?;
            let m = Memory { count: r[3], buttons: r[5].min(16), size: number(&r[7..9]) as usize };
            // Only the kinds whose places are known, and only if what is in it makes sense.
            if r[0] == 1 && (1..=5).contains(&r[1]) && (1..=16).contains(&m.count) && (254..=1024).contains(&m.size) {
                k.memory = Some(m);
                match self.sheet(&k, m, None).and_then(|s| self.config(&k, &s).map(|_| s.all.len())) {
                    Ok(n) => k.profiles = n.max(1) as u8,
                    Err(e) if e == OFFLINE => return Err(e),
                    Err(_) => k.memory = None,
                }
            }
            if k.memory.is_none() {
                // Its own profile would overrule what is set directly.
                k.dpi.clear();
                k.rates.clear();
                k.zones.clear();
            }
        } else if !k.features.contains_key(&COLOURS) {
            k.zones.clear();
        }
        if k.dpi.is_empty() {
            k.rates.clear();
        }
        let fits = |e: &&Extra| k.features.contains_key(&e.feature) && (e.feature != POINTER || k.dpi.is_empty()) && self.extra(&k, e).is_ok();
        k.extras = EXTRAS.iter().filter(fits).collect();
        Ok(k)
    }
    fn call(&self, k: &Known, feature: u16, function: u8, args: &[u8]) -> Result<[u8; 16]> {
        self.at(*k.features.get(&feature).ok_or(INVALID)?, function, args)
    }
    fn speeds(&self, k: &Known) -> Result<Vec<[u32; 3]>> {
        if k.features.contains_key(&DPI) {
            return Ok(parts(&self.call(k, DPI, 1, &[0])?[1..15]));
        }
        let mut list = vec![];
        for page in 0..16 {
            list.extend(&self.call(k, DPI_NEW, 2, &[0, 0, page])?[3..]);
            if list.ends_with(&[0, 0]) {
                break;
            }
        }
        Ok(parts(&list))
    }
    fn zones(&self, k: &Known) -> Result<Vec<Zone>> {
        let new = !k.features.contains_key(&COLOURS);
        let feature = if new { RGB } else { COLOURS };
        let count = if new { self.call(k, feature, 0, &[0xff, 0xff, 0])?[2] } else { self.call(k, feature, 0, &[])?[0] };
        (0..count.min(8)).map(|zone| {
            let n = if new { self.call(k, feature, 0, &[zone, 0xff, 0])?[4] } else { self.call(k, feature, 1, &[zone, 0xff, 0])?[3] };
            let one = |e| self.call(k, feature, if new { 0 } else { 2 }, &[zone, e, 0]).map(|r| number(&r[2..4]) as u16);
            Ok(Zone { effects: (0..n.min(24)).map(one).collect::<Result<_>>()? })
        }).collect()
    }
    fn battery(&self, k: &Known) -> Result<(Option<u8>, bool)> {
        let has = |f| k.features.contains_key(&f);
        if has(UNIFIED) {
            let r = self.call(k, UNIFIED, 1, &[])?;
            let rough = match r[1] { 8 => 90, 4 => 50, 2 => 20, 1 => 5, _ => 0 };
            let level = Some(if r[0] > 0 { r[0].min(100) } else { rough }).filter(|l| *l > 0);
            return Ok((level, matches!(r[2], 1..=3)));
        }
        if has(LEVEL) {
            let r = self.call(k, LEVEL, 0, &[])?;
            // While it charges it may not know.
            return Ok((Some(r[0].min(100)).filter(|l| *l > 0), matches!(r[2], 1..=4)));
        }
        if has(VOLTAGE) {
            let r = self.call(k, VOLTAGE, 0, &[])?;
            return Ok((Some(charge(number(&r[..2]))), r[2] & 0x80 != 0));
        }
        if has(MEASURED) {
            let r = self.call(k, MEASURED, 0, &[])?;
            // The part in the computer answers for a headset that is off.
            return if r[2] & 1 == 0 { Err(OFFLINE.into()) } else { Ok((Some(charge(number(&r[..2]))), r[2] & 2 != 0)) };
        }
        let register = k.register.ok_or(INVALID)?;
        let r = self.register(self.index, register, &[])?;
        Ok(if register == 0x0d {
            (Some(r[0].min(100)).filter(|l| *l > 0), r[2] & 0xf0 == 0x50)
        } else {
            (match r[0] { 7 => Some(90), 5 => Some(50), 3 => Some(20), 1 => Some(5), _ => None }, r[1] & 0x21 == 0x21)
        })
    }

    fn extra(&self, k: &Known, e: &Extra) -> Result<i32> {
        let ask = |function, args: &[u8]| self.call(k, e.feature, function, args);
        Ok(match e.id {
            "wheel" => {
                let r = ask((e.feature == 0x2111) as u8, &[])?;
                match (r[0], r[1]) { (1, _) => 0, (2, 50..) => 1, (2, _) => 2, _ => return Err(INVALID.into()) }
            }
            // Not every wheel can be turned round.
            "reverse" if ask(0, &[])?[1] & 8 == 0 => return Err(INVALID.into()),
            "reverse" => (ask(1, &[])?[0] >> 2 & 1).into(),
            "thumb" => (ask(1, &[])?[1] & 1).into(),
            "row" if e.feature == FN_HOST => (ask(0, &[0xff])?[1] & 1).into(),
            "row" | "keylight" => (ask(0, &[])?[0] & 1).into(),
            "pointer" => ((number(&ask(0, &[])?[..2]) * 100 + 128) / 256) as i32,
            _ => ask(0, &[])?[0].into(),
        })
    }
    fn set_extra(&self, k: &Known, e: &Extra, to: i32) -> Result<()> {
        let ask = |function, args: &[u8]| self.call(k, e.feature, function, args);
        let v = to as u8;
        match e.id {
            "wheel" => {
                let new = (e.feature == 0x2111) as u8;
                let r = ask(new, &[])?;
                let fast = if (1..50).contains(&r[2]) { r[2] } else { 10 };
                ask(new + 1, &match v { 0 => [1, 0, 0], 1 => [2, 0xff, 0], _ => [2, fast, 0] })
            }
            "reverse" => ask(1, &[]).and_then(|r| ask(2, &[r[0] & !4 | v << 2])),
            "thumb" => ask(1, &[]).and_then(|r| ask(2, &[r[0], v])),
            "row" if e.feature == FN_HOST => ask(1, &[0xff, v]),
            "row" => ask(1, &[v]),
            "keylight" => ask(0, &[]).and_then(|r| {
                // All the rest goes back as it was.
                let level = if r[1] >> 3 & 3 == 3 { r[5] } else { 0 };
                ask(1, &[v, r[1], 0xff, level, r[6], r[7], r[8], r[9], r[10], r[11]])
            }),
            "pointer" => ask(1, &((to as u32 * 256 / 100) as u16).to_be_bytes()),
            _ => ask(1, &[v]),
        }.map(drop)
    }

    // What it keeps for the time without this computer: a list of its profiles, then one part for each.
    fn part(&self, k: &Known, m: Memory, part: u16) -> Result<Vec<u8>> {
        let mut all = vec![0; m.size];
        let mut at = 0;
        while at < m.size {
            // It does not answer beyond its end.
            at = at.min(m.size - 16);
            let [[a, b], [c, d]] = [part, at as u16].map(u16::to_be_bytes);
            all[at..at + 16].copy_from_slice(&self.call(k, MEMORY, 5, &[a, b, c, d])?);
            at += 16;
        }
        Ok(all)
    }
    fn write(&self, k: &Known, m: Memory, part: u16, mut all: Vec<u8>) -> Result<()> {
        let sum = checksum(&all[..m.size - 2]).to_be_bytes();
        all[m.size - 2..].copy_from_slice(&sum);
        let [[a, b], [c, d]] = [part, m.size as u16].map(u16::to_be_bytes);
        self.call(k, MEMORY, 6, &[a, b, 0, 0, c, d])?;
        for some in all.chunks(16) {
            let mut b = [0xff; 16];
            b[..some.len()].copy_from_slice(some);
            self.call(k, MEMORY, 7, &b)?;
        }
        self.call(k, MEMORY, 8, &[])?;
        if self.part(k, m, part)? != all { Err(BUSY.into()) } else { Ok(()) }
    }
    /// The profile in use, or one of the others.
    fn sheet(&self, k: &Known, m: Memory, slot: Option<u8>) -> Result<Sheet> {
        let whole = |part| match self.part(k, m, part) {
            Ok(b) => Ok(Some(b).filter(|b| intact(b))),
            // Some refuse to show what was never written.
            Err(e) if e == REFUSED => Ok(None),
            Err(e) => Err(e),
        };
        let all: Vec<u16> = whole(0)?.map_or(vec![], |b| {
            b.as_chunks::<4>().0.iter().take(m.count as usize).take_while(|e| e[..2] != [0xff; 2]).filter(|e| e[2] == 1).map(|e| number(&e[..2]) as u16).collect()
        });
        let now = number(&self.call(k, MEMORY, 4, &[])?[..2]) as u16;
        let slot = slot.map(usize::from).or(all.iter().position(|p| *p == now)).unwrap_or(0);
        let own = match all.get(slot) {
            Some(p) if *p < 0x100 => whole(*p)?,
            _ => None,
        };
        let data = match own {
            Some(b) => b,
            // What it came with.
            None => self.part(k, m, 0x0101)?,
        };
        Ok(Sheet { slot: slot as u8, all, data })
    }
    fn config(&self, k: &Known, s: &Sheet) -> Result<Config> {
        let m = k.memory.ok_or(INVALID)?;
        let d = &s.data;
        let mouse = if k.dpi.is_empty() { None } else {
            let dpi: Vec<u32> = d[3..13].chunks(2).map(|b| u32::from(b[0]) | u32::from(b[1]) << 8).take_while(|v| *v > 0 && *v < 0xffff).collect();
            let [least, most] = [k.dpi[0][0], k.dpi[k.dpi.len() - 1][1]];
            if dpi.is_empty() || dpi.iter().any(|v| !(least..=most).contains(v)) || d[1] as usize >= dpi.len() || !(1..=8).contains(&d[0]) {
                return Err("Its profile could not be read.".into());
            }
            let polling = if k.rates.is_empty() { 0 } else { 1000 / u16::from(d[0]) };
            Some(Mouse { active: d[1] + 1, dpi, polling, lift: 0, snapping: false })
        };
        let light = (!k.zones.is_empty()).then(|| light(&d[LIGHTS..LIGHTS + 11]));
        let bindings = if k.dpi.is_empty() { BTreeMap::new() } else {
            (0..m.buttons as usize).map(|i| (button(i), does(d[KEYS + i * 4..KEYS + 4 + i * 4].try_into().unwrap()))).collect()
        };
        Ok(Config { profile: s.slot, mouse, light, bindings, ..Default::default() })
    }

    fn read(&self, k: &Known, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let mut c = match k.memory {
            Some(m) => self.sheet(k, m, None).and_then(|s| self.config(k, &s))?,
            None => Config {
                mouse: self.speed(k)?,
                light: (!k.zones.is_empty()).then(|| {
                    let last = saved.get(&0).and_then(|c| c.light.clone());
                    last.unwrap_or(Light { effect: UNCHANGED.into(), color: [74, 164, 255], speed: 1, brightness: 100, keys: vec![] })
                }),
                ..Default::default()
            },
        };
        for e in &k.extras {
            c.more.insert(e.id.into(), self.extra(k, e)?);
        }
        // Nothing above asked it for anything.
        if k.memory.is_none() && c.mouse.is_none() && c.more.is_empty() && self.there().is_none() {
            return Err(OFFLINE.into());
        }
        Ok(c)
    }
    fn speed(&self, k: &Known) -> Result<Option<Mouse>> {
        if k.dpi.is_empty() {
            return Ok(None);
        }
        let old = k.features.contains_key(&DPI);
        let r = self.call(k, if old { DPI } else { DPI_NEW }, if old { 2 } else { 5 }, &[0])?;
        let dpi = Some(number(&r[1..3])).filter(|d| *d > 0).unwrap_or(number(&r[3..5]));
        let polling = if k.rates.is_empty() { 0 } else { 1000 / u16::from(self.call(k, RATE, 1, &[])?[0].max(1)) };
        Ok(Some(Mouse { dpi: vec![dpi], active: 0, polling, lift: 0, snapping: false }))
    }

    fn apply(&self, k: &Known, old: &Config, new: &Config) -> Result<()> {
        check(k, old, new)?;
        let new = &settled(k, new);
        if let Some(m) = k.memory {
            let turn = |slot: u8, all: &[u16]| {
                let part = all.get(slot as usize).copied().unwrap_or(1).to_be_bytes();
                // Otherwise it waits for a program to tell it everything.
                self.call(k, MEMORY, 1, &[1]).and_then(|_| self.call(k, MEMORY, 3, &part)).map(drop)
            };
            let mut s = self.sheet(k, m, Some(old.profile))?;
            if old.profile != new.profile {
                return turn(new.profile, &s.all);
            }
            let before = s.data.clone();
            edit(k, &mut s.data, old, new)?;
            if s.data != before {
                let part = s.all.get(s.slot as usize).copied().filter(|p| *p < 0x100).unwrap_or(1);
                self.write(k, m, part, s.data)?;
                if s.all.is_empty() {
                    let mut list = vec![0xff; m.size];
                    for i in 0..m.count {
                        list[i as usize * 4..][..4].copy_from_slice(&[0, i + 1, (i == 0) as u8, 0]);
                    }
                    list[m.count as usize * 4..][..4].copy_from_slice(&[0xff, 0xff, 0, 0]);
                    self.write(k, m, 0, list)?;
                }
                turn(s.slot, &s.all)?;
                if let Some(v) = &new.mouse {
                    // The older ones only do this by their button.
                    let _ = self.call(k, MEMORY, 12, &[v.active - 1]);
                }
            }
        } else {
            if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
                if a.dpi != b.dpi {
                    let [hi, lo] = (b.dpi[0] as u16).to_be_bytes();
                    if k.features.contains_key(&DPI) {
                        self.call(k, DPI, 3, &[0, hi, lo])?;
                    } else {
                        // Both directions, and how high it can be lifted stays.
                        let r = self.call(k, DPI_NEW, 5, &[0])?;
                        let both = number(&r[5..7]) > 0 || number(&r[7..9]) > 0;
                        let up = if both { [hi, lo] } else { [0, 0] };
                        self.call(k, DPI_NEW, 6, &[0, hi, lo, up[0], up[1], r[9]])?;
                    }
                }
                if a.polling != b.polling {
                    self.call(k, RATE, 2, &[(1000 / b.polling) as u8])?;
                }
            }
            if let Some(l) = new.light.as_ref().filter(|l| old.light.as_ref() != Some(*l)) {
                for (i, z) in k.zones.iter().enumerate() {
                    let mut b = [0; 13];
                    let shape = shape(l)?;
                    let Some(at) = z.effects.iter().position(|e| *e == u16::from(shape[0])) else { continue };
                    (b[0], b[1], b[12]) = (i as u8, at as u8, 1);
                    b[2..12].copy_from_slice(&shape[1..]);
                    self.call(k, COLOURS, 3, &b)?;
                }
            }
        }
        for e in &k.extras {
            if let Some(v) = new.more.get(e.id).filter(|v| old.more.get(e.id) != Some(*v)) {
                self.set_extra(k, e, *v)?;
            }
        }
        Ok(())
    }
    fn verify(&self, k: &Known, new: &Config) -> Result<()> {
        let mut now = self.read(k, &BTreeMap::new())?;
        let new = settled(k, new);
        if k.memory.is_none() {
            // It cannot tell its light.
            now.light = new.light.clone();
        } else if now.profile != new.profile {
            return Err(BUSY.into());
        }
        if now != new { Err("It holds something else than what was saved. Try again.".into()) } else { Ok(()) }
    }
}
struct Sheet { slot: u8, all: Vec<u16>, data: Vec<u8> }
const KEYS: usize = 32;
const LIGHTS: usize = 208;

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string()
}
fn checksum(b: &[u8]) -> u16 {
    b.iter().fold(0xffff, |sum: u16, b| {
        (0..8).fold(sum ^ u16::from(*b) << 8, |s, _| if s & 0x8000 != 0 { s << 1 ^ 0x1021 } else { s << 1 })
    })
}
fn intact(b: &[u8]) -> bool {
    let (data, sum) = b.split_at(b.len() - 2);
    checksum(data).to_be_bytes() == sum
}

const EFFECTS: [(u8, &str); 4] = [(0, "Off"), (1, "Static"), (3, "Cycle"), (10, "Breathing")];
/// Milliseconds for one round.
const ROUNDS: [u16; 3] = [10_000, 5000, 2500];
fn light(b: &[u8]) -> Light {
    let effect = EFFECTS.iter().find(|e| e.0 == b[0]).map_or(UNCHANGED, |e| e.1);
    let round = match b[0] { 3 => number(&b[6..8]), 10 => number(&b[4..6]), _ => 5000 };
    let speed = (0..3).min_by_key(|i| u32::from(ROUNDS[*i]).abs_diff(round)).unwrap_or(1) as u8;
    let color = if matches!(b[0], 1 | 10) { [b[1], b[2], b[3]] } else { [255; 3] };
    Light { effect: effect.into(), color, speed, brightness: 100, keys: vec![] }
}
fn shape(l: &Light) -> Result<[u8; 11]> {
    let id = EFFECTS.iter().find(|e| e.1 == l.effect).ok_or("Choose an effect first.")?.0;
    let [r, g, b] = l.color;
    let [hi, lo] = ROUNDS[l.speed.min(2) as usize].to_be_bytes();
    Ok(match id {
        1 => [1, r, g, b, 0, 0, 0, 0, 0, 0, 0],
        3 => [3, 0, 0, 0, 0, 0, hi, lo, 100, 0, 0],
        10 => [10, r, g, b, hi, lo, 0, 100, 0, 0, 0],
        _ => [0; 11],
    })
}
/// As it will tell it afterwards.
fn settled(k: &Known, c: &Config) -> Config {
    let mut c = c.clone();
    if let Some(m) = &mut c.mouse {
        m.dpi.iter_mut().for_each(|d| *d = snap(&k.dpi, *d));
    }
    if let Some(l) = c.light.as_mut().filter(|l| k.memory.is_some() && l.effect != UNCHANGED) {
        if let Ok(b) = shape(l) {
            *l = light(&b);
        }
    }
    c
}

const CLICKS: [&str; 5] = ["Left click", "Right click", "Middle click", "Back", "Forward"];
const MEDIA: [(u16, &str); 6] = [
    (0xcd, "Play / pause"), (0xe2, "Mute"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track"),
];
const OWN: [(u8, &str); 14] = [
    (1, "Scroll left"), (2, "Scroll right"), (3, "DPI up"), (4, "DPI down"), (5, "DPI switch"), (6, "Usual DPI"), (7, "DPI while held"),
    (8, "Next profile"), (9, "Previous profile"), (10, "Profile switch"), (11, "Second layer while held"), (12, "Show battery"),
    (16, "Scroll down"), (17, "Scroll up"),
];
const NOTHING: &str = "Nothing";
fn button(i: usize) -> String {
    format!("Button {}", i + 1)
}
/// What a button is set to, in words that lead back to it.
fn does(b: [u8; 4]) -> String {
    let known = match b {
        [0x80, 1, 0, v] if v.is_power_of_two() => CLICKS.get(v.trailing_zeros() as usize).map(|n| n.to_string()),
        [0x80, 2, 0, key @ 4..=255] => Some(via::name(key.into(), 0)),
        [0x80, 2, 1, key @ 4..=0x1d] => Some(via::name(0x100 | u16::from(key), 0)),
        [0x80, 3, hi, lo] => MEDIA.iter().find(|m| m.0.to_be_bytes() == [hi, lo]).map(|m| m.1.into()),
        [0x90, v, 0, 0] => OWN.iter().find(|o| o.0 == v).map(|o| o.1.into()),
        [0xff, 0xff, 0xff, 0xff] => Some(NOTHING.into()),
        [0, page, 0, at] => Some(format!("Macro {page:02X}{at:02X}")),
        _ => None,
    };
    known.filter(|n| code(n) == Some(b)).unwrap_or_else(|| format!("Other {:08X}", u32::from_be_bytes(b)))
}
fn code(name: &str) -> Option<[u8; 4]> {
    if name == NOTHING {
        return Some([0xff; 4]);
    }
    if let Some(i) = CLICKS.iter().position(|c| *c == name) {
        return Some([0x80, 1, 0, 1 << i]);
    }
    if let Some(m) = MEDIA.iter().find(|m| m.1 == name) {
        let [hi, lo] = m.0.to_be_bytes();
        return Some([0x80, 3, hi, lo]);
    }
    if let Some(o) = OWN.iter().find(|o| o.1 == name) {
        return Some([0x90, o.0, 0, 0]);
    }
    if let Some(n) = name.strip_prefix("Macro ").and_then(|n| u16::from_str_radix(n, 16).ok()) {
        let [page, at] = n.to_be_bytes();
        return Some([0, page, 0, at]);
    }
    if let Some(n) = name.strip_prefix("Other ").and_then(|n| u32::from_str_radix(n, 16).ok()) {
        return Some(n.to_be_bytes());
    }
    // Keys have the numbers they have everywhere, as far as they are keys.
    match via::code(name, 0)?.to_be_bytes() {
        [0, key @ (4..=0xa4 | 0xe0..=0xe7)] => Some([0x80, 2, 0, key]),
        [1, key] => Some([0x80, 2, 1, key]),
        _ => None,
    }
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    let keys = |codes: &mut dyn Iterator<Item = u8>| codes.map(|c| does([0x80, 2, 0, c])).filter(|n| !n.starts_with("Other")).collect();
    vec![
        ("", vec![NOTHING.into()]),
        ("Mouse", CLICKS.iter().copied().chain(OWN.iter().map(|o| o.1)).map(String::from).collect()),
        ("Media", MEDIA.iter().map(|m| m.1.into()).collect()),
        ("Shortcuts", ["C", "V", "X", "Z", "A", "S"].map(|c| format!("Ctrl+{c}")).into()),
        ("Letters", keys(&mut (0x04..=0x1d))),
        ("Numbers", keys(&mut (0x1e..=0x27))),
        ("Keys", keys(&mut (0x28..=0xa4).chain(0xe0..=0xe7))),
    ]
}

/// All of it, before any of it is sent.
fn check(k: &Known, old: &Config, new: &Config) -> Result<()> {
    let same = Config { profile: new.profile, mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..Default::default() };
    let kinds = |c: &Config| (c.mouse.is_some(), c.light.is_some(), c.bindings.keys().cloned().collect::<Vec<_>>(), c.more.keys().cloned().collect::<Vec<_>>());
    let mut ok = *new == same && kinds(old) == kinds(new) && new.profile < k.profiles;
    // Only one thing at a time, so that it is clear which profile is meant.
    ok &= old.profile == new.profile || *old == Config { profile: old.profile, ..new.clone() };
    if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
        let [least, most] = [k.dpi[0][0], k.dpi[k.dpi.len() - 1][1]];
        let stages = if k.memory.is_some() { 1..=5 } else { 1..=1 };
        let active = if k.memory.is_some() { 1..=b.dpi.len() as u8 } else { 0..=0 };
        ok &= stages.contains(&b.dpi.len()) && active.contains(&b.active) && b.dpi.iter().all(|d| (least..=most).contains(d));
        ok &= a.polling == b.polling || k.rates.iter().any(|ms| 1000 / u16::from(*ms) == b.polling);
        ok &= b.lift == 0 && !b.snapping;
    }
    if let Some(b) = new.light.as_ref().filter(|b| old.light.as_ref() != Some(*b)) {
        ok &= b.keys.is_empty() && b.speed < 3 && b.brightness == 100;
        shape(b)?;
        ok &= k.effects().contains(&b.effect);
    }
    ok &= new.bindings.values().all(|v| code(v).is_some());
    ok &= new.more.iter().all(|(id, v)| k.extras.iter().find(|e| e.id == id).is_some_and(|e| {
        old.more.get(id) == Some(v) || if e.names.is_empty() { (e.range[0]..=e.range[1]).contains(v) } else { (0..e.names.len() as i32).contains(v) }
    }));
    if !ok {
        return Err(INVALID.into());
    }
    let clicks = |c: &Config| c.bindings.values().any(|v| v == CLICKS[0]);
    if clicks(old) && !clicks(new) {
        return Err("One button has to stay the left click.".into());
    }
    Ok(())
}
/// Changes nothing but what is meant. Everything else stays as it is.
fn edit(k: &Known, d: &mut [u8], old: &Config, new: &Config) -> Result<()> {
    if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
        if a.dpi != b.dpi {
            for i in 0..5 {
                let v = b.dpi.get(i).map_or(0, |v| *v as u16);
                d[3 + i * 2..5 + i * 2].copy_from_slice(&v.to_le_bytes());
            }
            if d[2] != 0xff {
                d[2] = d[2].min(b.dpi.len() as u8 - 1);
            }
        }
        d[1] = b.active - 1;
        if a.polling != b.polling {
            d[0] = (1000 / b.polling) as u8;
        }
    }
    for (i, name) in (0..16).map(|i| (i, button(i))) {
        if let Some(v) = new.bindings.get(&name).filter(|v| old.bindings.get(&name) != Some(*v)) {
            d[KEYS + i * 4..KEYS + 4 + i * 4].copy_from_slice(&code(v).ok_or(INVALID)?);
        }
    }
    if let Some(l) = new.light.as_ref().filter(|l| old.light.as_ref() != Some(*l)) {
        let shape = shape(l)?;
        for i in 0..4 {
            let at = LIGHTS + i * 11;
            // The second two are for while it rests. Those that are not there stay empty.
            if i % 2 < k.zones.len() || d[at] != 0xff {
                d[at..at + 11].copy_from_slice(&shape);
            }
        }
        // One of its own pictures would cover it.
        if k.features.contains_key(&RGB) && d[LIGHTS + 44] != 0xff {
            d[LIGHTS + 44] = 0;
        }
    }
    Ok(())
}

impl Known {
    fn effects(&self) -> Vec<String> {
        let can = |id: u8| id == 0 || self.zones.iter().any(|z| z.effects.contains(&id.into()));
        if self.zones.is_empty() { vec![] } else { EFFECTS.iter().filter(|e| can(e.0)).map(|e| e.1.to_string()).collect() }
    }
    fn device(&self, id: String, connection: &'static str, revision: u16) -> Device {
        let effects = self.effects();
        let lit = effects.len() > 1;
        let memory = self.memory.is_some();
        let powered = self.register.is_some() || [UNIFIED, LEVEL, VOLTAGE, MEASURED].iter().any(|f| self.features.contains_key(f));
        let can = [
            ("dpi", !self.dpi.is_empty()),
            ("polling", !self.rates.is_empty()),
            ("lighting", lit),
            ("sync", lit),
            ("speed", lit && (effects.iter().any(|e| e == "Cycle" || e == "Breathing"))),
            ("recalled", lit && !memory),
            ("profiles", memory && self.profiles > 1),
            ("buttons", memory && !self.dpi.is_empty()),
            ("more", !self.extras.is_empty()),
            ("battery", powered),
            ("kept", !memory && !(self.extras.is_empty() && self.dpi.is_empty() && !lit)),
        ];
        let name = self.name.trim_start_matches("Logitech ").trim();
        let short = |n: &str| ["Wireless Mouse", "Gaming Mouse", "Wireless Gaming Mouse"].contains(&n);
        Device {
            id,
            model: if name.is_empty() || short(name) { format!("Logitech {}", if name.is_empty() { self.kind } else { name }) } else { format!("Logitech {name}") },
            kind: self.kind,
            connection,
            revision: format!("{revision:04X}"),
            battery: None,
            charging: false,
            capabilities: can.into_iter().filter_map(|(c, has)| has.then_some(c)).collect(),
            limits: Limits {
                dpi: match (self.dpi.first(), self.dpi.last()) {
                    (Some(a), Some(b)) => [a[0], b[1], self.dpi.iter().map(|p| p[2]).max().unwrap_or(1).max(if self.dpi.len() > 1 { 50 } else { 1 })],
                    _ => [0; 3],
                },
                stages: if memory && !self.dpi.is_empty() { (1..=5).collect() } else { vec![] },
                rates: self.rates.iter().map(|ms| 1000 / u16::from(*ms)).collect(),
                effects,
                tool: Some(if memory || lit || self.kind == "headset" { ("ghub", "Logitech G HUB") } else { ("options", "Logi Options+") }),
                buttons: self.memory.filter(|_| !self.dpi.is_empty()).map_or(vec![], |m| (0..m.buttons as usize).map(button).collect()),
                actions: if memory && !self.dpi.is_empty() { choices() } else { vec![] },
                more: self.extras.iter().map(|e| Choice {
                    id: e.id, name: e.name, note: e.note, names: e.names.to_vec(), range: e.range, unit: e.unit,
                }).collect(),
                ..Default::default()
            },
            profiles: self.profiles,
            rules: Rules::default(),
            error: None,
        }
    }
}

/// Which of the parts Windows shows belong together: the same path without what counts them.
fn family(d: &DeviceInfo) -> String {
    let path = d.path().to_string_lossy().to_lowercase();
    let mut parts = path.split('#');
    let (_, hardware, instance) = (parts.next(), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let hardware = hardware.split('&').filter(|p| !p.starts_with("col")).collect::<Vec<_>>().join("&");
    format!("{hardware}#{}", instance.rsplit_once('&').map_or(instance, |p| p.0))
}
fn long(d: &DeviceInfo) -> bool {
    d.vendor_id() == VENDOR && matches!((d.usage_page(), d.usage() & 0xff), (0xff00 | 0xff43, 2)) && d.usage() != 0x0602
}
fn receiver(d: &DeviceInfo) -> bool {
    d.product_id() >> 8 == 0xc5
}
fn pipe(api: &HidApi, d: &DeviceInfo) -> Result<Pipe> {
    let mine = family(d);
    let short = api.device_list().find(|s| {
        s.vendor_id() == VENDOR && s.product_id() == d.product_id() && matches!((s.usage_page(), s.usage() & 0xff), (0xff00 | 0xff43, 1)) && family(s) == mine
    });
    Ok(Pipe { long: d.open_device(api).map_err(|_| OFFLINE)?, short: short.and_then(|s| s.open_device(api).ok()) })
}
fn open(t: &Target) -> Result<(Link<Pipe>, Arc<Known>)> {
    let known = KNOWN.lock().unwrap().get(&(t.path.clone(), t.report)).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| long(d) && d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    let pipe = pipe(&api, d)?;
    let short = pipe.short.is_some();
    Ok((Link::new(pipe, t.report, short), known))
}

impl Provider for Logitech {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        let mut there = HashSet::new();
        for d in api.device_list().filter(|d| long(d)) {
            let physical = named("logitech", d);
            let lock = gate(&physical);
            let _guard = lock.lock().unwrap();
            let Ok(pipe) = pipe(api, d) else { continue };
            let short = pipe.short.is_some();
            let mut link = Link::new(pipe, DIRECT, short);
            for index in if receiver(d) { 1..=6 } else { DIRECT..=DIRECT } {
                link.index = index;
                let Some(version) = link.there() else { continue };
                let key = (CString::from(d.path()), index);
                let known = KNOWN.lock().unwrap().get(&key).cloned();
                let Some(known) = known.or_else(|| link.know(version).ok().map(Arc::new)) else { continue };
                KNOWN.lock().unwrap().insert(key.clone(), known.clone());
                there.insert(key);
                let id = match known.unit {
                    Some(unit) => {
                        use sha2::{Digest, Sha256};
                        let hash = Sha256::digest([&unit[..], known.name.as_bytes()].concat());
                        hash.iter().take(16).fold("logitech-".to_string(), |id, b| id + &format!("{b:02x}"))
                    }
                    None => format!("{physical}-{index}"),
                };
                // With its cable it may be here twice.
                if found.iter().any(|t| t.device.id == id) {
                    continue;
                }
                let connection = match d.bus_type() {
                    hidapi::BusType::Bluetooth => "Bluetooth",
                    _ if receiver(d) => "2.4 GHz",
                    _ => "USB",
                };
                found.push(Target {
                    device: known.device(id, connection, d.release_number()), path: d.path().into(), physical: physical.clone(), report: index,
                    receiver: receiver(d).then(|| d.path().into()), provider: self,
                });
            }
        }
        // Another one may take its place, so it is asked again when it comes back.
        KNOWN.lock().unwrap().retain(|key, _| there.contains(key));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let (link, known) = open(t)?;
        link.battery(&known)
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let (link, known) = open(t)?;
        link.read(&known, saved)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let (link, known) = open(t)?;
        link.apply(&known, old, new)
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        let (link, known) = open(t)?;
        link.verify(&known, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// One of them, as far as its messages go.
    struct Fake {
        version: u8,
        name: &'static str,
        kind: u8,
        features: Vec<u16>,
        kept: RefCell<HashMap<(u16, u8), Vec<u8>>>,
        memory: RefCell<HashMap<u16, Vec<u8>>>,
        writing: RefCell<(u16, usize, Vec<u8>)>,
        said: RefCell<Vec<Vec<u8>>>,
        silent: Cell<bool>,
        writes: Cell<usize>,
    }
    const SIZE: usize = 255;
    impl Fake {
        fn answer(&self, feature: u16, f: u8, a: &[u8]) -> std::result::Result<Vec<u8>, u8> {
            let mut kept = self.kept.borrow_mut();
            let mut memory = self.memory.borrow_mut();
            let kept_at = |kept: &HashMap<(u16, u8), Vec<u8>>| kept.get(&(feature, a[0])).or(kept.get(&(feature, 0))).cloned().unwrap_or(vec![0; 16]);
            // Function that reads, function that writes, and whether the first byte says which one.
            let (get, set, which) = match feature {
                0x2110 | 0x40a2 | KEYLIGHT | POINTER | 0x8300 => (0, 1, false),
                0x2111 | 0x2121 | 0x2150 | RATE => (1, 2, false),
                DPI => (2, 3, true),
                DPI_NEW => (5, 6, true),
                FN_HOST => (0, 1, true),
                _ => (99, 99, false),
            };
            if f == set {
                let mut v = a.to_vec();
                if feature == KEYLIGHT {
                    // It tells more than it is told.
                    v = [&a[..2], &[0x38, 0, 0], &a[3..10], &[0; 4]].concat();
                }
                if feature == 0x2110 || feature == 0x2111 {
                    v[2] = 12;
                }
                kept.insert((feature, 0), v);
                return Ok(a.to_vec());
            }
            if f == get {
                return Ok(if which { kept_at(&kept) } else { kept.get(&(feature, 0)).cloned().unwrap_or(vec![0; 16]) });
            }
            Ok(match (feature, f) {
                (0, 0) => vec![self.features.iter().position(|v| *v == number(&a[..2]) as u16).map_or(0, |i| i as u8)],
                (0, 1) => vec![4, 2, a[2]],
                (ABOUT, 0) => vec![2, 9, 8, 7, 6],
                (NAME, 0) => vec![self.name.len() as u8],
                (NAME, 1) => self.name.bytes().skip(a[0] as usize).take(16).collect(),
                (NAME, 2) => vec![self.kind],
                (UNIFIED, 1) => vec![77, 8, 1],
                (LEVEL, 0) => vec![50, 30, 0],
                (VOLTAGE, 0) => [&3811u16.to_be_bytes()[..], &[0x80]].concat(),
                (MEASURED, 0) => [&4186u16.to_be_bytes()[..], &[1]].concat(),
                (DPI, 1) => vec![0, 0, 200, 0xe0, 50, 0x64, 0],
                (DPI_NEW, 2) => match a[2] {
                    0 => vec![0, 0, 0, 0, 100, 0xe0, 1, 0, 200, 0xe0, 10, 3, 0xe8, 0xe0, 50],
                    _ => vec![0, 0, a[2], 0, 0, 0],
                },
                (0x2121, 0) => vec![8, 0x0c],
                (0x2110 | 0x2111, _) => return Err(7),
                (RATE, 0) => vec![0x8b],
                (COLOURS, 0) => vec![2, 0, 0, 0, 1],
                (COLOURS, 1) => vec![a[0], 0, 1, 4],
                (COLOURS, 2) => vec![a[0], a[1], 0, [0, 1, 3, 10][a[1] as usize]],
                (COLOURS, 3) => { self.writes.set(self.writes.get() + 1); vec![] }
                (RGB, 0) if a[0] == 0xff => vec![0xff, 0xff, 1],
                (RGB, 0) if a[1] == 0xff => vec![a[0], 0xff, 0, 1, 3],
                (RGB, 0) => vec![a[0], a[1], 0, [0, 1, 10][a[1] as usize]],
                (MEMORY, 0) => vec![1, 3, 1, 5, 1, 6, 16, 0, SIZE as u8, 0],
                (MEMORY, 1) => vec![],
                (MEMORY, 3) => { kept.insert((MEMORY, 4), a[..2].to_vec()); vec![] }
                (MEMORY, 4) => kept.get(&(MEMORY, 4)).cloned().unwrap_or(vec![1, 1]),
                (MEMORY, 5) => {
                    let at = number(&a[2..4]) as usize;
                    let b = memory.get(&(number(&a[..2]) as u16)).ok_or(2)?;
                    if at + 16 > SIZE { return Err(2) }
                    b[at..at + 16].to_vec()
                }
                (MEMORY, 6) => { *self.writing.borrow_mut() = (number(&a[..2]) as u16, number(&a[4..6]) as usize, vec![]); vec![] }
                (MEMORY, 7) => { self.writing.borrow_mut().2.extend(&a[..16]); vec![] }
                (MEMORY, 8) => {
                    let (part, size, mut b) = self.writing.take();
                    assert!(part < 0x100 && b.len() >= size, "only its own part");
                    b.truncate(size);
                    assert!(intact(&b));
                    memory.insert(part, b);
                    self.writes.set(self.writes.get() + 1);
                    vec![]
                }
                (MEMORY, 12) => vec![],
                _ => return Err(7),
            })
        }
    }
    impl Wire for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            assert_eq!(b.len(), if b[0] == 0x10 { 7 } else { 20 });
            if self.silent.get() {
                self.said.borrow_mut().push(vec![0x10, b[1], 0x8f, b[2], b[3], 9, 0]);
                return Ok(());
            }
            let mut said = self.said.borrow_mut();
            // Something nobody asked for comes in between.
            said.push(vec![0x11, b[1], 5, 0, 1, 2, 3]);
            let mut a = b[4..].to_vec();
            a.resize(16, 0);
            if self.version < 2 {
                said.push(match (b[2], b[3], b[4]) {
                    (0x81, 0x07, _) => vec![0x10, b[1], 0x81, 0x07, 5, 0, 0],
                    (0x83, 0xb5, 0x41) => [&[0x11, 0xff, 0x83, 0xb5, 0x41, 4][..], b"M310", &[0; 10]].concat(),
                    _ => vec![0x10, b[1], 0x8f, b[2], b[3], 1, 0],
                });
                return Ok(());
            }
            let known = self.features.get(b[2] as usize).copied();
            said.push(match known.ok_or(6).and_then(|f| self.answer(f, b[3] >> 4, &a)) {
                Ok(mut v) => { v.resize(16, 0); [&[0x11, b[1], b[2], b[3]][..], &v].concat() }
                Err(why) => { let mut v = vec![0x11, b[1], 0xff, b[2], b[3], why]; v.resize(20, 0); v }
            });
            Ok(())
        }
        fn get(&self) -> Result<Option<Vec<u8>>> {
            let mut said = self.said.borrow_mut();
            Ok((!said.is_empty()).then(|| said.remove(0)))
        }
    }
    fn fake(name: &'static str, kind: u8, features: &[u16]) -> Link<Fake> {
        let mut rom = vec![0xff; SIZE];
        rom[..3].copy_from_slice(&[1, 1, 0]);
        for (i, v) in [400u16, 800, 1600, 3200, 0].iter().enumerate() {
            rom[3 + i * 2..5 + i * 2].copy_from_slice(&v.to_le_bytes());
        }
        let keys = [[0x80, 1, 0, 1], [0x80, 1, 0, 2], [0x80, 1, 0, 4], [0x80, 1, 0, 8], [0, 3, 0, 8], [0x90, 5, 0, 0]];
        rom[KEYS..KEYS + 24].copy_from_slice(&keys.concat());
        rom[LIGHTS..LIGHTS + 11].copy_from_slice(&[3, 0, 0, 0, 0, 0, 0x13, 0x88, 100, 0, 0]);
        let kept = [
            ((DPI, 0), vec![0, 3, 32, 3, 32]), ((DPI_NEW, 0), vec![0, 3, 32, 3, 32, 3, 32, 3, 32, 2]), ((RATE, 0), vec![1]), ((0x2110, 0), vec![2, 12, 12]),
            ((KEYLIGHT, 0), vec![1, 0x18, 0x38, 0, 0, 4, 1, 0, 2, 0, 3, 0]), ((POINTER, 0), vec![1, 0]), ((0x2121, 0), vec![2]), ((0x2150, 0), vec![0, 0]),
        ];
        let all = [&[0, 1, ABOUT, NAME][..], features].concat();
        Link::new(Fake {
            version: 4, name, kind, features: all, kept: RefCell::new(kept.into()), memory: RefCell::new(HashMap::from([(0x0101, rom)])),
            writing: Default::default(), said: Default::default(), silent: Cell::new(false), writes: Cell::new(0),
        }, 1, true)
    }
    fn mouse() -> Link<Fake> {
        fake("G Wireless Gaming Mouse", 3, &[VOLTAGE, COLOURS, MEMORY, RATE, DPI])
    }
    fn all() -> Vec<Link<Fake>> {
        vec![
            mouse(),
            fake("G502 Something", 3, &[UNIFIED, DPI, 0x2121, RGB, MEMORY, RATE]),
            fake("MX Office Mouse 3", 3, &[UNIFIED, DPI, 0x2110, 0x2121, 0x2150]),
            fake("New one without memory", 3, &[UNIFIED, DPI_NEW, RATE]),
            fake("Keys Keyboard", 0, &[LEVEL, KEYLIGHT, FN_HOST]),
            fake("Lit Keyboard", 0, &[COLOURS, 0x40a2]),
            fake("Lit Keyboard with G keys", 0, &[UNIFIED, RGB, MEMORY, RATE]),
            fake("PRO Headset", 8, &[MEASURED, 0x8300]),
            fake("Small mouse", 3, &[LEVEL, POINTER]),
        ]
    }

    #[test]
    fn each_kind_keeps_what_it_is_told() {
        for l in all() {
            let k = l.know(l.there().unwrap()).unwrap();
            let d = k.device("x".into(), "USB", 0);
            assert!(d.model.starts_with("Logitech ") && d.model.contains(l.wire.name), "{}", d.model);
            let old = l.read(&k, &BTreeMap::new()).unwrap();
            assert_eq!(l.wire.writes.get(), 0, "looking changes nothing");
            assert_eq!((old.mouse.is_some(), old.light.is_some(), !old.more.is_empty()), (d.capabilities.contains(&"dpi"), d.capabilities.contains(&"lighting"), d.capabilities.contains(&"more")), "{}", d.model);
            let try_it = |old: &Config, new: &Config| {
                l.apply(&k, old, new).and_then(|_| l.verify(&k, new)).unwrap_or_else(|e| panic!("{} {e} {new:?}", d.model));
                l.read(&k, &BTreeMap::from([(new.profile, new.clone())])).unwrap()
            };
            let mut now = old.clone();
            for e in &d.limits.effects {
                let mut new = now.clone();
                new.light = Some(Light { effect: e.clone(), color: [1, 2, 3], speed: 2, brightness: 100, keys: vec![] });
                now = try_it(&now, &new);
                assert_eq!(&now.light.as_ref().unwrap().effect, e);
            }
            if let Some(m) = &now.mouse {
                let mut new = now.clone();
                new.mouse = Some(Mouse { dpi: m.dpi.iter().map(|_| d.limits.dpi[1]).collect(), polling: d.limits.rates.first().copied().unwrap_or(0), ..m.clone() });
                now = try_it(&now, &new);
                // Between two steps it takes the nearest.
                let mut new = now.clone();
                new.mouse.as_mut().unwrap().dpi[0] = 1226;
                now = try_it(&now, &new);
                assert!([1230, 1250].contains(&now.mouse.as_ref().unwrap().dpi[0]));
            }
            for e in &d.limits.more {
                let values = if e.names.is_empty() { vec![e.range[0], e.range[1]] } else { (0..e.names.len() as i32).collect() };
                for v in values {
                    let mut new = now.clone();
                    new.more.insert(e.id.into(), v);
                    now = try_it(&now, &new);
                    assert_eq!(now.more[e.id], v);
                }
                let mut wrong = now.clone();
                wrong.more.insert(e.id.into(), 500);
                assert!(l.apply(&k, &now, &wrong).is_err());
            }
            let wrong = |c: &Config| l.apply(&k, &now, c).is_err();
            assert!(wrong(&Config { sleep: 1, ..now.clone() }) && wrong(&Config { profile: 9, ..now.clone() }));
            assert!(wrong(&Config { more: BTreeMap::from([("nothing".into(), 1)]), ..now.clone() }));
            l.wire.silent.set(true);
            assert!(l.there().is_none(), "{}", d.model);
            assert!(l.read(&k, &BTreeMap::new()).is_err(), "{} {:?}", d.model, k.features);
        }
    }

    #[test]
    fn its_memory_changes_only_where_it_should() {
        let l = mouse();
        let k = l.know(4).unwrap();
        let old = l.read(&k, &BTreeMap::new()).unwrap();
        let m = old.mouse.as_ref().unwrap();
        assert_eq!((&m.dpi, m.active, m.polling), (&vec![400, 800, 1600, 3200], 2, 1000));
        assert_eq!((old.bindings["Button 4"].as_str(), old.bindings["Button 5"].as_str(), old.bindings["Button 6"].as_str()), ("Back", "Macro 0308", "DPI switch"));
        let mut new = old.clone();
        new.bindings.insert("Button 4".into(), "Ctrl+C".into());
        l.apply(&k, &old, &new).unwrap();
        l.verify(&k, &new).unwrap();
        let memory = l.wire.memory.borrow();
        let (rom, own, list) = (&memory[&0x0101], &memory[&1], &memory[&0]);
        let changed: Vec<_> = (0..SIZE - 2).filter(|i| rom[*i] != own[*i]).collect();
        assert_eq!(changed, [KEYS + 13, KEYS + 14, KEYS + 15]);
        assert_eq!(list[..8], [0, 1, 1, 0, 0, 2, 0, 0]);
        drop(memory);
        // Nothing new, nothing written.
        let writes = l.wire.writes.get();
        let now = l.read(&k, &BTreeMap::new()).unwrap();
        l.apply(&k, &now, &now).unwrap();
        assert_eq!(writes, l.wire.writes.get());
        // One can always click.
        let mut none = now.clone();
        none.bindings.insert("Button 1".into(), "Nothing".into());
        assert!(l.apply(&k, &now, &none).unwrap_err().contains("left click"));
        none.bindings.insert("Button 2".into(), "Left click".into());
        l.apply(&k, &now, &none).unwrap();
        // Fewer speeds than before, and the one while held is one of them.
        let now = l.read(&k, &BTreeMap::new()).unwrap();
        let mut few = now.clone();
        few.mouse = Some(Mouse { dpi: vec![800], active: 1, ..now.mouse.clone().unwrap() });
        l.apply(&k, &now, &few).unwrap();
        l.verify(&k, &few).unwrap();
    }

    #[test]
    fn a_memory_that_makes_no_sense_is_left_alone() {
        let l = mouse();
        l.wire.memory.borrow_mut().get_mut(&0x0101).unwrap()[3..13].fill(0xee);
        let k = l.know(4).unwrap();
        assert!(k.memory.is_none() && k.device("x".into(), "USB", 0).capabilities == ["battery"]);
    }

    #[test]
    fn batteries() {
        let level = |l: &Link<Fake>| l.battery(&l.know(l.there().unwrap()).unwrap()).unwrap();
        assert_eq!(all().iter().filter(|l| l.wire.name != "Lit Keyboard").map(level).collect::<Vec<_>>(), [
            (Some(50), true), (Some(77), true), (Some(77), true), (Some(77), true), (Some(50), false), (Some(77), true), (Some(100), false), (Some(50), false),
        ]);
        assert_eq!([3000, 3500, 3751, 4000, 4300].map(charge), [0, 0, 30, 81, 100]);
        let mut old = fake("", 3, &[]);
        old.wire.version = 1;
        old.index = 2;
        let k = old.know(old.there().unwrap()).unwrap();
        assert_eq!((k.name.as_str(), old.battery(&k)), ("M310", Ok((Some(50), false))));
        old.read(&k, &BTreeMap::new()).unwrap();
    }

    #[test]
    fn names_lead_back_to_what_they_mean() {
        for (_, names) in choices() {
            for n in names {
                assert_eq!(does(code(&n).unwrap()), n);
            }
        }
        for b in [[0, 1, 0, 9], [0x80, 1, 0, 3], [0x80, 2, 5, 4], [0x90, 13, 0, 2], [0xff, 0, 0, 0], [0x80, 2, 0, 0xa8], [1, 2, 3, 4], [0x80, 1, 1, 0]] {
            assert_eq!(code(&does(b)), Some(b));
        }
        assert_eq!(checksum(b"123456789"), 0x29b1);
        assert_eq!(parts(&[1, 144, 3, 32, 6, 64, 0, 0]), [[400, 400, 1], [800, 800, 1], [1600, 1600, 1]]);
    }
}
