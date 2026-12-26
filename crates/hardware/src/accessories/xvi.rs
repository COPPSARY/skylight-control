//! Mice of many brands with one way of being spoken to: G-Wolves, Hitscan, Pwnage, WLmouse, Lamzu,
//! Vancer, LunaFury, CRDRAKO, RAWM and the newest of Attack Shark. Each setting has a place of its
//! own, an answer repeats what was asked and says whether it worked.
//!
//! The facts come from the notes and recordings of OpenMouse, of which those of Lamzu, Vancer,
//! WLmouse and G-Wolves were made with real mice, and from ClickSync.
use super::*;
use compx::{LOW_HIGH, Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Xvi;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The mouse does not answer. Move it, then try again.";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// The older G-Wolves, most of which is asked in a shorter way.
    Older,
    /// The newer G-Wolves.
    Newer,
    Hitscan,
    Pwnage,
    WLmouse,
    Lamzu,
    /// The same, but its maker does not offer the high speed of its sensor.
    Vancer,
    /// Can be told everything and asked nothing but how full it is.
    Glorious,
}
use Kind::*;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    kind: Kind,
    air: bool,
    dpi: u32,
    stages: u8,
    lift: u8,
    rates: [u16; 2],
    name: &'static str,
}
fn library(vendor: u16, id: u16) -> Option<Known> {
    let key = format!("{vendor:04x} {id:04x} ");
    let line = include_str!("../../data/xvi.txt").lines().find_map(|l| l.strip_prefix(&key))?;
    let mut parts = line.splitn(8, ' ');
    let mut next = || parts.next();
    let kind = match next()? {
        "o" => Older,
        "n" => Newer,
        "h" => Hitscan,
        "p" => Pwnage,
        "w" => WLmouse,
        "l" => Lamzu,
        "v" => Vancer,
        _ => Glorious,
    };
    let air = next()? == "1";
    let mut number = || next()?.parse::<u32>().ok();
    let (dpi, stages, lift, least, most) = (number()?, number()? as u8, number()? as u8, number()? as u16, number()? as u16);
    Some(Known { kind, air, dpi, stages, lift, rates: [least, most], name: next()? })
}
/// Receivers for several mice, which say which one it is.
const SHARED: [(u16, u16); 7] = [(0x37b0, 1), (0x37b0, 3), (0x37b0, 0x2e), (0x37b0, 0x36), (0x37b0, 0x48), (0x36a7, 0xa882), (0x3770, 0x0300)];

const RATES: [(u8, u16); 8] = [(8, 125), (4, 250), (2, 500), (1, 1000), (0x20, 2000), (0x40, 4000), (0x80, 8000), (0x10, 1000)];
const STEPS: Names = &[(0x87, "0.7 mm"), (1, "1 mm"), (2, "2 mm")];
const PLAIN: Names = &[(7, "0.7 mm"), (1, "1 mm"), (2, "2 mm")];
const LEVELS: Names = &[(0, "Low"), (1, "Medium"), (2, "High")];
/// Ten seconds each.
const NAPS: Names = &[(3, "30 s"), (6, "1 min"), (12, "2 min"), (18, "3 min"), (30, "5 min"), (60, "10 min")];

/// Where something is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    /// In one of the profiles.
    Page(u8, u8),
    /// For all of them.
    Bare(u8, u8),
    Short(u8),
}
use At::*;
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Pick(Names),
    Nap,
    Number([i32; 3], &'static str),
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Extra {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    at: At,
    /// How much there is of it at most. What is not known of it stays as it is.
    size: u8,
    how: How,
}
impl Extra {
    fn number(&self, raw: &[u8]) -> Option<i32> {
        let pick = |names: Names, b: u8| names.iter().position(|n| n.0 == b).map_or(-1, |i| i as i32);
        Some(match self.how {
            How::Pick(names) => pick(names, *raw.first()?),
            How::Nap => {
                let s = u16::from_be_bytes([*raw.first()?, *raw.get(1)?]);
                if s.is_multiple_of(10) { u8::try_from(s / 10).map_or(-1, |s| pick(NAPS, s)) } else { -1 }
            }
            How::Number([least, ..], _) if least < 0 => (*raw.first()? as i8).into(),
            How::Number(..) => (*raw.first()?).into(),
        })
    }
    fn write(&self, raw: &[u8], n: i32) -> Result<Vec<u8>> {
        let pick = |names: Names| usize::try_from(n).ok().and_then(|n| names.get(n)).map(|n| n.0).ok_or(INVALID);
        let mut raw = raw.to_vec();
        match self.how {
            How::Pick(names) => raw[0] = pick(names)?,
            How::Nap => raw[..2].copy_from_slice(&(10 * u16::from(pick(NAPS)?)).to_be_bytes()),
            How::Number([least, most, _], _) if (least..=most).contains(&n) => raw[0] = n as u8,
            _ => return Err(INVALID.into()),
        }
        Ok(raw)
    }
    /// Whether it looks the way it should. A time or height of its own is fine.
    fn fits(&self, raw: &[u8]) -> bool {
        let steps = matches!(raw.first(), Some(0x88 | 0x89 | 0x11..=0x19)) && self.how == How::Pick(STEPS);
        self.number(raw).is_some_and(|n| match self.how {
            How::Nap => true,
            How::Pick(_) => n >= 0 || steps,
            How::Number([least, most, _], _) => (least..=most).contains(&n),
        })
    }
}
fn extras(k: &Known) -> Vec<Extra> {
    let extra = |id, name, note, at, size, how| Extra { id, name, note, at, size, how };
    let switch = |id, name, note, at| extra(id, name, note, at, 1, How::Pick(SWITCH));
    let old = k.kind == Older;
    let at = |short, what| if old { Short(short) } else { Page(1, what) };
    let steps: Names = match k.kind {
        _ if k.lift == 2 => LOW_HIGH,
        Older => PLAIN,
        Pwnage => LEVELS,
        _ => STEPS,
    };
    let mut all = vec![
        extra("lift", "Lift-off distance", "How high it can be lifted and still move the pointer.", at(6, 8), if k.kind == WLmouse { 2 } else { 1 }, How::Pick(steps)),
        switch("motion", "Motion sync", "Measures in step with its reports.", at(0x11, 9)),
        switch("snap", "Angle snapping", "Straightens lines that are almost straight.", at(7, 4)),
    ];
    if !matches!(k.kind, Older | Newer | Hitscan) {
        all.push(switch("ripple", "Ripple control", "Smooths small waves at a high DPI.", at(0, 0x0a)));
    }
    if matches!(k.kind, WLmouse | Lamzu | Hitscan) {
        all.push(switch("performance", "High speed mode", "Follows faster and needs more battery.", at(0, 0x0b)));
    }
    if matches!(k.kind, WLmouse | Lamzu | Vancer | Hitscan) {
        all.push(switch("scan", "Competitive mode", "The sensor measures as often as it can. Needs more battery.", at(0, 0x13)));
    }
    if matches!(k.kind, WLmouse | Lamzu | Hitscan) {
        all.push(extra("angle", "Sensor angle", "Turns the direction to how you hold it.", at(0, 0x14), 1, How::Number([-30, 30, 1], "°")));
    }
    all.push(extra("sleep", "Sleeps after", "", if old { Bare(0, 7) } else { Page(0, 7) }, 2, How::Nap));
    // Of several times it is the first, the one before a click counts.
    let (size, most) = match k.kind {
        Older => (4, 80),
        Hitscan => (5, 50),
        Pwnage => (1, 30),
        _ => (1, 15),
    };
    // What the newer ones keep there is not certain.
    if k.kind != Newer {
        all.push(extra("debounce", "Click delay", "", if old { Short(5) } else { Page(0, 8) }, size, How::Number([0, most, 1], " ms")));
    }
    all
}

const BUTTONS: [&str; 5] = ["Left button", "Right button", "Middle button", "Back button", "Forward button"];
const OWN: [(&[u8], &str); 11] = [
    (&[1, 1], CLICKS[0]), (&[1, 2], CLICKS[1]), (&[1, 3], CLICKS[2]), (&[1, 4], CLICKS[3]), (&[1, 5], CLICKS[4]), (&[1, 16], "Scroll up"), (&[1, 17], "Scroll down"),
    (&[7, 6], "DPI switch"), (&[7, 1], "DPI up"), (&[7, 2], "DPI down"), (&[0], "Nothing"),
];
/// One bit for each here.
const NEWER: [(&[u8], &str); 6] =
    [(&[1, 1], CLICKS[0]), (&[1, 2], CLICKS[1]), (&[1, 4], CLICKS[2]), (&[1, 8], CLICKS[3]), (&[1, 16], CLICKS[4]), (&[0], "Nothing")];
const OLDER: [(&[u8], &str); 9] = [
    (&[1, 1], CLICKS[0]), (&[2, 1], CLICKS[1]), (&[3, 1], CLICKS[2]), (&[4, 1], CLICKS[3]), (&[5, 1], CLICKS[4]), (&[11, 1], "DPI switch"), (&[9, 1], "DPI up"),
    (&[10, 1], "DPI down"), (&[8, 1], "Nothing"),
];
const MEDIA: [(u16, &str); 7] = [
    (0xcd, "Play / pause"), (0xe2, "Mute"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track"), (0xb7, "Stop"),
];
impl Kind {
    fn own(self) -> &'static [(&'static [u8], &'static str)] {
        match self {
            Older => &OLDER,
            Newer => &NEWER,
            _ => &OWN,
        }
    }
    fn more(self) -> bool {
        matches!(self, Hitscan | WLmouse | Lamzu | Vancer)
    }
    fn code(self, name: &str) -> Option<Vec<u8>> {
        let own = self.own().iter().find(|o| o.1 == name).map(|o| o.0.to_vec());
        own.or_else(|| {
            if !self.more() {
                return None;
            }
            if let Some(m) = MEDIA.iter().find(|m| m.1 == name) {
                let [high, low] = m.0.to_be_bytes();
                return Some(vec![5, high, low]);
            }
            match via::code(name, 0)?.to_be_bytes() {
                [held @ 0..=15, key @ 4..=255] => Some(vec![4, held, key]),
                _ => None,
            }
        })
    }
    fn does(self, b: &[u8]) -> String {
        // The rest of the older ones belongs to a macro.
        let b = if self == Older { &b[..2.min(b.len())] } else { b };
        let known = match b {
            [4, held, key] if self.more() => Some(via::name(u16::from_be_bytes([*held, *key]), 0)),
            [5, high, low] if self.more() => MEDIA.iter().find(|m| m.0 == u16::from_be_bytes([*high, *low])).map(|m| m.1.into()),
            _ => self.own().iter().find(|o| o.0 == b).map(|o| o.1.into()),
        };
        known.filter(|n| self.code(n).as_deref() == Some(b)).unwrap_or_else(|| b.iter().fold("Other ".to_string(), |s, b| s + &format!("{b:02X}")))
    }
    fn choices(self) -> Vec<(&'static str, Vec<String>)> {
        let media = if self.more() { MEDIA.iter().map(|o| o.1.into()).collect() } else { vec![] };
        grouped(self.own().iter().filter(|o| o.1 != "Nothing").map(|o| o.1.into()).collect(), media, |n| self.code(n).is_some())
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Model {
    known: Known,
    /// Which mouse it was, for a receiver that may have another one.
    pair: Option<(u16, u16)>,
    extras: Vec<Extra>,
    buttons: bool,
    settings: bool,
}
/// What it holds.
#[derive(Clone, Debug, PartialEq)]
struct Sheet {
    profile: u8,
    rate: u8,
    /// Across and down.
    stages: Vec<[u16; 2]>,
    active: u8,
    extras: Vec<Vec<u8>>,
    buttons: Vec<Vec<u8>>,
}
impl Model {
    fn rates(&self) -> Vec<u16> {
        let [least, most] = self.known.rates;
        RATES[..7].iter().map(|r| r.1).filter(|r| (least..=most).contains(r)).collect()
    }
    fn dpi(&self) -> [u32; 3] {
        [50, self.known.dpi, 50]
    }
    fn config(&self, s: &Sheet) -> Result<Config> {
        let rate = RATES.iter().find(|r| r.0 == s.rate).ok_or(STRANGE)?.1;
        // It may hold what was chosen for a faster receiver, and does as much as this one can.
        let polling = rate.min(self.known.rates[1]);
        let mouse = Mouse { dpi: s.stages.iter().map(|d| d[0].into()).collect(), active: s.active, polling, lift: 0, snapping: false };
        Ok(Config {
            profile: s.profile - 1,
            mouse: Some(mouse),
            bindings: BUTTONS.iter().zip(&s.buttons).map(|(n, b)| (n.to_string(), self.known.kind.does(b))).collect(),
            more: self.extras.iter().zip(&s.extras).filter_map(|(e, b)| Some((e.id.into(), e.number(b)?))).collect(),
            ..Default::default()
        })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Sheet> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: new.mouse.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        let mut ok = same == *new && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys());
        ok &= b.lift == 0 && !b.snapping && (1..=a.dpi.len().max(self.known.stages.into())).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&b.active.into());
        let [least, most, step] = self.dpi();
        ok &= b.dpi.iter().all(|d| a.dpi.contains(d) || (least..=most).contains(d) && d.is_multiple_of(step));
        ok &= a.polling == b.polling || self.rates().contains(&b.polling);
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let mut out = s.clone();
        if a.polling != b.polling {
            out.rate = RATES.iter().find(|r| r.1 == b.polling).ok_or(INVALID)?.0;
        }
        out.active = b.active;
        out.stages.truncate(b.dpi.len());
        for (i, dpi) in b.dpi.iter().enumerate() {
            let dpi = *dpi as u16;
            match out.stages.get_mut(i) {
                // Down follows as long as it was the same as across.
                Some([x, y]) if *x != dpi => {
                    if x == y {
                        *y = dpi;
                    }
                    *x = dpi;
                }
                Some(_) => {}
                None => out.stages.push([dpi, dpi]),
            }
        }
        for (e, b) in self.extras.iter().zip(&mut out.extras).filter(|(e, _)| old.more.get(e.id) != new.more.get(e.id)) {
            *b = e.write(b, *new.more.get(e.id).ok_or(INVALID)?)?;
        }
        for (name, b) in BUTTONS.iter().zip(&mut out.buttons) {
            if let Some(to) = new.bindings.get(*name).filter(|v| old.bindings.get(*name) != Some(*v)) {
                let code = self.known.kind.code(to).ok_or(INVALID)?;
                if self.known.kind == Older {
                    b[..2].copy_from_slice(&code);
                } else {
                    *b = code;
                }
            }
        }
        Ok(out)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let choice = |e: &Extra| {
            let (names, range, unit) = match e.how {
                How::Pick(n) => (n, [0; 3], ""),
                How::Nap => (NAPS, [0; 3], ""),
                How::Number(range, unit) => (&[] as Names, range, unit),
            };
            Choice { id: e.id, name: e.name, note: e.note, names: names.iter().map(|n| n.1).collect(), range, unit }
        };
        let limits = Limits {
            dpi: self.dpi(), stages: (1..=self.known.stages).collect(), rates: self.rates(), more: self.extras.iter().map(choice).collect(),
            buttons: BUTTONS.iter().filter(|_| self.buttons).map(|b| b.to_string()).collect(), actions: if self.buttons { self.known.kind.choices() } else { vec![] },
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

/// Feature reports of 64 bytes without a number.
trait Pipe {
    fn put(&self, b: &[u8; 65]) -> Result<()>;
    fn get(&self) -> Result<Vec<u8>>;
    fn pause(&self, ms: u64);
}
struct Link<P> {
    pipe: P,
    model: Model,
}
const MOUSE: u8 = 2;
const READ: u8 = 0x80;
impl<P: Pipe> Link<P> {
    fn put(&self, target: u8, at: At, size: usize, data: &[u8]) -> Result<Vec<u8>> {
        let mut b = [0; 65];
        let (start, place) = match at {
            Page(page, what) | Bare(page, what) => {
                b[3..7].copy_from_slice(&[target, size as u8, page, what]);
                (7, 4..6)
            }
            Short(what) => {
                b[2..5].copy_from_slice(&[size as u8, what, self.model.known.air.into()]);
                (5, 2..3)
            }
        };
        b[start..start + data.len()].copy_from_slice(data);
        for _ in 0..3 {
            self.pipe.put(&b)?;
            for _ in 0..15 {
                self.pipe.pause(20);
                // The number of the report, which it does not have, comes first.
                let a = self.pipe.get()?.split_off(1);
                if a.len() < 64 || a[place.clone()] != b[1..][place.clone()] {
                    continue;
                }
                match a[0] {
                    0xa1 => {
                        let size = match at {
                            // How many there are says how long it is.
                            Page(1, 0x81) => 58,
                            Short(_) => size.min(60),
                            _ => (a[3] as usize).min(58),
                        };
                        return Ok(a[start - 1..][..size].to_vec());
                    }
                    // One maker says this when all is well.
                    2 if self.model.known.kind == WLmouse => return Ok(a[6..][..(a[3] as usize).min(58)].to_vec()),
                    2 | 0xa4 => return Err(ASLEEP.into()),
                    0xa2 => return Err(INVALID.into()),
                    // Not there yet.
                    0 | 0xa0 | 0xa3 => {}
                    _ => break,
                }
            }
        }
        Err(ASLEEP.into())
    }
    fn ask(&self, profile: u8, at: At, size: usize, more: &[u8]) -> Result<Vec<u8>> {
        match at {
            Page(page, what) => {
                let mut b = self.put(MOUSE, Page(page, what | READ), size, &[&[profile], more].concat())?;
                if b.first() != Some(&profile) {
                    return Err(STRANGE.into());
                }
                Ok(b.split_off(1))
            }
            Bare(page, what) => self.put(MOUSE, Bare(page, what | READ), size, more),
            Short(what) => self.put(MOUSE, Short(what | READ), size, more),
        }
    }
    fn tell(&self, profile: u8, at: At, size: usize, data: &[u8]) -> Result<()> {
        let data = if matches!(at, Page(..)) { [&[profile], data].concat() } else { data.to_vec() };
        self.put(MOUSE, at, size.max(data.len()), &data).map(|_| ())
    }

    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let b = if self.model.known.kind == Older { self.ask(0, Short(0x0f), 2, &[])? } else { self.ask(0, Bare(0, 3), 2, &[])? };
        let [charging, level] = b[..] else { return Err(STRANGE.into()) };
        // None at all is shown as almost none by its maker.
        let level = if self.model.known.kind == Glorious { level.max(1) } else { level };
        Ok((Some(level).filter(|l| *l <= 100), charging == 1))
    }
    /// The maker and number of the mouse that the receiver has.
    fn paired(&self) -> Option<(u16, u16)> {
        let b = self.put(1, Bare(0, 0x8b), 6, &[2]).ok().filter(|b| b.len() >= 6)?;
        let word = |i| u16::from_be_bytes([b[i], b[i + 1]]);
        Some((word(2), word(4)))
    }
    fn profile(&self) -> Result<u8> {
        if matches!(self.model.known.kind, Older | Newer | Pwnage) {
            return Ok(1);
        }
        let b = self.put(MOUSE, Bare(0, 0x85), 1, &[])?;
        b.first().copied().filter(|p| (1..=10).contains(p)).ok_or(STRANGE.into())
    }
    fn extra(&self, profile: u8, e: &Extra) -> Result<Vec<u8>> {
        // Some want to hear how much they are asked for.
        let head = usize::from(matches!(e.at, Page(..)));
        let size = match (e.id, self.model.known.kind) {
            ("debounce", Older) => 5,
            ("debounce", Hitscan) => 6,
            _ => e.size as usize + head,
        };
        let mut b = self.ask(profile, e.at, size, &[])?;
        b.truncate(e.size.into());
        if e.number(&b).is_none() { Err(STRANGE.into()) } else { Ok(b) }
    }
    fn button(&self, profile: u8, i: usize) -> Result<Vec<u8>> {
        let id = i as u8 + 1;
        let b = self.ask(profile, Page(3, 0), 15, &[id, 0, 255, 10])?;
        let size = *b.get(3).ok_or(STRANGE)? as usize;
        if b[0] != id || b.len() < 4 + size || size > 10 {
            return Err(STRANGE.into());
        }
        Ok([&[b[2]], &b[4..4 + size]].concat())
    }
    fn buttons(&self, profile: u8) -> Result<Vec<Vec<u8>>> {
        if self.model.known.kind == Older {
            let mut b = self.ask(0, Short(4), 36, &[])?;
            // An empty kind is a plain one.
            b.iter_mut().skip(1).step_by(6).filter(|b| **b == 0).for_each(|b| *b = 1);
            return Ok(b.chunks(6).map(<[u8]>::to_vec).collect());
        }
        (0..BUTTONS.len()).map(|i| self.button(profile, i)).collect()
    }
    fn sheet(&self) -> Result<Sheet> {
        let profile = self.profile()?;
        let k = &self.model.known;
        let rate = if k.kind == Older { self.ask(0, Short(2), 2, &[])?[0] } else { *self.ask(profile, Page(1, 0), 2, &[])?.first().ok_or(STRANGE)? };
        let table = if k.kind == Pwnage { self.ask(profile, Page(1, 1), 2, &[])? } else { self.ask(profile, Page(1, 1), 10, &[k.stages])? };
        let count = *table.first().ok_or(STRANGE)? as usize;
        let stages: Vec<_> = table[1..].as_chunks::<4>().0.iter().take(count).map(|b| [u16::from_be_bytes([b[0], b[1]]), u16::from_be_bytes([b[2], b[3]])]).collect();
        let active = *self.ask(profile, Page(1, 2), 2, &[])?.first().ok_or(STRANGE)?;
        if !(1..=8).contains(&count) || stages.len() != count || !(1..=count).contains(&active.into()) || stages.iter().any(|d| d[0] < 50) {
            return Err(STRANGE.into());
        }
        Ok(Sheet {
            profile, rate, stages, active, extras: self.model.extras.iter().map(|e| self.extra(profile, e)).collect::<Result<_>>()?,
            buttons: if self.model.buttons { self.buttons(profile)? } else { vec![] },
        })
    }
    fn config(&self) -> Result<Config> {
        self.model.config(&self.sheet()?)
    }

    /// Asks it what it can do, and leaves out everything that does not look the way it should.
    fn know(pipe: P, vendor: u16, id: u16) -> Result<Self> {
        let known = library(vendor, id).ok_or(INVALID)?;
        let mut link = Link { pipe, model: Model { known, pair: None, extras: vec![], buttons: false, settings: false } };
        link.battery()?;
        if known.kind == Glorious {
            return Ok(link);
        }
        if SHARED.contains(&(vendor, id)) {
            link.model.pair = link.paired();
            if let Some(k) = link.model.pair.and_then(|p| library(p.0, p.1)).filter(|k| k.kind == known.kind) {
                link.model.known = Known { name: k.name, dpi: k.dpi, stages: k.stages, lift: k.lift, ..known };
            }
        }
        match link.config() {
            Ok(_) => link.model.settings = true,
            Err(e) if e == STRANGE || e == INVALID => return Ok(link),
            Err(e) => return Err(e),
        }
        let profile = link.profile()?;
        let own = extras(&link.model.known);
        link.model.extras = own.into_iter().filter(|e| link.extra(profile, e).is_ok_and(|b| e.fits(&b))).collect();
        // One of them is a left click, and no click has a number that it does not have.
        let left = |b: &Vec<u8>| link.model.known.kind.does(b) == CLICKS[0];
        let odd = |b: &Vec<u8>| known.kind != Older && b[0] == 1 && link.model.known.kind.does(b).starts_with("Other");
        link.model.buttons = known.kind != Pwnage && link.buttons(profile).is_ok_and(|all| all.iter().any(left) && !all.iter().any(odd));
        Ok(link)
    }
    fn write(&self, old: &Sheet, new: &Sheet) -> Result<()> {
        let p = new.profile;
        let old_one = self.model.known.kind == Older;
        let gone = usize::from(old.active) > new.stages.len();
        if old.rate != new.rate {
            let at = if old_one { Short(2) } else { Page(1, 0) };
            self.tell(p, at, 2, &[new.rate])?;
        }
        if old.stages != new.stages {
            // The one in use is there at any time.
            if gone {
                self.tell(p, Page(1, 2), 2, &[new.active])?;
            }
            let mut b = vec![new.stages.len() as u8];
            b.extend(new.stages.iter().flatten().flat_map(|d| d.to_be_bytes()));
            let size = match self.model.known.kind {
                Older | Newer => 30,
                Hitscan => 26,
                _ => 0,
            };
            self.tell(p, Page(1, 1), size, &b)?;
        }
        if old.active != new.active && !gone {
            self.tell(p, Page(1, 2), 2, &[new.active])?;
        }
        for (i, e) in self.model.extras.iter().enumerate().filter(|(i, _)| old.extras[*i] != new.extras[*i]) {
            // One more than there is, as their makers do.
            let size = match (e.id, self.model.known.kind) {
                ("debounce", Older) => 5,
                ("sleep", Older) | ("debounce", Pwnage) => 3,
                _ => 0,
            };
            self.tell(p, e.at, size, &new.extras[i])?;
        }
        if old_one && old.buttons != new.buttons {
            self.tell(p, Short(4), 36, &new.buttons.concat())?;
        } else {
            for (i, b) in new.buttons.iter().enumerate().filter(|(i, b)| old.buttons[*i] != **b) {
                self.tell(p, Page(3, 0), 0, &[&[i as u8 + 1, 0, b[0], b.len() as u8 - 1], &b[1..]].concat())?;
            }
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

struct Wire(HidDevice);
impl Pipe for Wire {
    fn put(&self, b: &[u8; 65]) -> Result<()> {
        Features::put(&self.0, b)
    }
    fn get(&self) -> Result<Vec<u8>> {
        Features::get(&self.0, 0)
    }
    fn pause(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> Option<Known> {
    if d.usage_page() < 0xff00 {
        return None;
    }
    library(d.vendor_id(), d.product_id())
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d).is_some_and(|k| k.air)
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
    Ok(Link { pipe: wire(&api, d)?, model })
}
impl Provider for Xvi {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        let mut seen = HashSet::new();
        for d in api.device_list().filter(|d| part(d).is_some()) {
            if seen.contains(&family(d)) {
                continue;
            }
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let Ok(link) = wire(api, d).and_then(|w| Link::know(w, d.vendor_id(), d.product_id())) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            seen.insert(family(d));
            let id = named("xvi", d);
            let receiver = model.known.air.then(|| d.path().into());
            found.push(Target { device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let link = open(t)?;
        let level = link.battery()?;
        if link.model.pair.is_some() && link.paired().is_some_and(|p| Some(p) != link.model.pair) {
            // Another mouse on the same receiver.
            KNOWN.lock().unwrap().remove(&t.path);
            return Err(OFFLINE.into());
        }
        Ok(level)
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

    struct Fake {
        kind: Kind,
        air: bool,
        profile: u8,
        pair: (u16, u16),
        /// By where it is, without the profile.
        held: RefCell<HashMap<Vec<u8>, Vec<u8>>>,
        answer: RefCell<Vec<u8>>,
        /// How often it is not there yet.
        late: Cell<u8>,
        awake: Cell<bool>,
        told: RefCell<Vec<Vec<u8>>>,
    }
    fn sheet(kind: Kind) -> HashMap<Vec<u8>, Vec<u8>> {
        let page = |page, what: u8| vec![page, what];
        let mut all: HashMap<Vec<u8>, Vec<u8>> = [
            (page(0, 3), vec![0, 100]),
            (page(0, 5), vec![2]),
            // As a real one answered.
            (page(1, 1), vec![5, 1, 0x90, 1, 0x90, 7, 0xd0, 7, 0xd0, 6, 0x40, 6, 0x40, 0xc, 0x80, 0xc, 0x80, 0x19, 0, 0x19, 0]),
            (page(1, 2), vec![2]),
        ]
        .into();
        if kind == Older {
            all.extend([
                (vec![0x0f], vec![1, 77]), (vec![2], vec![0x40, 0]), (vec![6], vec![1]), (vec![0x11], vec![1]), (vec![7], vec![0]), (vec![5], vec![8, 1, 2, 3, 0]), (page(0, 7), vec![0, 60, 0]),
                (vec![4], [[1u8, 1, 0, 0, 0, 0], [2, 1, 0, 0, 0, 0], [3, 0, 0, 0, 0, 0], [4, 1, 0, 0, 0, 0], [6, 2, 9, 9, 9, 9], [11, 1, 0, 0, 0, 0]].concat()),
            ]);
            return all;
        }
        let lift = match kind {
            Pwnage => vec![2],
            WLmouse => vec![0x13, 3],
            _ => vec![0x87],
        };
        all.extend([(page(1, 0), vec![0x40]), (page(1, 8), lift), (page(1, 9), vec![1]), (page(1, 4), vec![0]), (page(1, 0x0a), vec![1]), (page(1, 0x13), vec![1]), (page(1, 0x14), vec![0xfe]), (page(0, 7), vec![1, 0x2c])]);
        all.insert(page(0, 8), if kind == Hitscan { vec![4, 1, 2, 3, 3] } else { vec![12] });
        if kind != Lamzu {
            all.insert(page(1, 0x0b), vec![0]);
        }
        if kind != Pwnage {
            let clicks: [u8; 5] = if kind == Newer { [1, 2, 4, 8, 16] } else { [1, 2, 3, 4, 5] };
            all.extend(clicks.iter().enumerate().map(|(i, c)| (vec![3, 0, i as u8 + 1], vec![0, 1, 1, *c])));
            if kind != Newer {
                all.insert(vec![3, 0, 5], vec![0, 16, 3, 0, 1, 2]);
            }
        }
        all
    }
    fn fake(vendor: u16, id: u16) -> Link<Fake> {
        let k = library(vendor, id).unwrap();
        let profile = if matches!(k.kind, Older | Newer | Pwnage) { 1 } else { 2 };
        let pipe = Fake {
            kind: k.kind, air: k.air, profile, pair: (0x37b0, 0x0042), held: sheet(k.kind).into(), answer: vec![0; 65].into(), late: 0.into(), awake: true.into(), told: vec![].into(),
        };
        Link::know(pipe, vendor, id).unwrap()
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8; 65]) -> Result<()> {
            assert_eq!(b[0], 0);
            let b = &b[1..];
            let mut held = self.held.borrow_mut();
            let mut a = b.to_vec();
            self.late.set(2);
            let short = b[1] > 0;
            let (mut at, size, mut data) = if short { (vec![b[2]], b[1] as usize, b[4..].to_vec()) } else { (b[4..6].to_vec(), b[3] as usize, b[6..].to_vec()) };
            assert!(size > 0);
            if short {
                assert!(self.kind == Older && b[3] == u8::from(self.air));
            }
            let read = *at.last().unwrap() & READ > 0;
            *at.last_mut().unwrap() &= !READ;
            a[0] = 0xa1;
            if b[2] == 1 && !short {
                assert_eq!((&at[..], data[0]), (&[0, 0x0b][..], 2));
                a[6..12].copy_from_slice(&[&[0, 0], &self.pair.0.to_be_bytes()[..], &self.pair.1.to_be_bytes()].concat());
                *self.answer.borrow_mut() = a;
                return Ok(());
            }
            if !self.awake.get() {
                a[0] = 0xa0;
                *self.answer.borrow_mut() = a;
                return Ok(());
            }
            assert!(short || b[2] == 2);
            let own = !short && !matches!(at[..], [0, 3 | 5]) && !(self.kind == Older && at[0] == 0);
            if own {
                assert_eq!(data.remove(0), self.profile);
            }
            if at == [3, 0] {
                at.push(data.remove(0));
            }
            let place = if short { 4 } else { 6 };
            if read {
                match held.get(&at) {
                    Some(v) => {
                        let mut v = v.clone();
                        if at[0] == 3 && at.len() == 3 {
                            v.insert(0, at[2]);
                        }
                        if own {
                            v.insert(0, self.profile);
                        }
                        a[place..].fill(0);
                        a[place..place + v.len()].copy_from_slice(&v);
                        if !short {
                            a[3] = v.len() as u8;
                        }
                    }
                    None => a[0] = 0xa2,
                }
            } else {
                self.told.borrow_mut().push(at.clone());
                let was = held.get_mut(&at).unwrap();
                let size = if at.len() == 3 { 3 + data[2] as usize } else if at == [1, 1] { 1 + 4 * data[0] as usize } else { was.len() };
                *was = data[..size].to_vec();
            }
            *self.answer.borrow_mut() = a;
            Ok(())
        }
        fn get(&self) -> Result<Vec<u8>> {
            let mut b = self.answer.borrow().clone();
            if self.late.get() > 0 {
                self.late.set(self.late.get() - 1);
                b[0] = 0;
            }
            b.insert(0, 0);
            Ok(b)
        }
        fn pause(&self, _: u64) {}
    }
    const EACH: [(u16, u16); 14] = [
        (0x33e4, 0x3517), (0x33e4, 0x5808), (0x33e4, 0x3617), (0x3770, 0x0136), (0x3770, 0x0300), (0x3662, 0x2004), (0x36a7, 0xa856), (0x36a7, 0xa882), (0x373e, 0x0067),
        (0x373e, 0x0047), (0x373e, 0x0009), (0x37b0, 0x0010), (0x37b0, 0x0009), (0x37b0, 0x0048),
    ];

    #[test]
    fn it_reads_what_real_ones_say() {
        let link = fake(0x37b0, 0x0010);
        assert_eq!(link.battery().unwrap(), (Some(100), false));
        let c = link.config().unwrap();
        let mouse = c.mouse.unwrap();
        assert_eq!((c.profile, mouse.dpi, mouse.active, mouse.polling), (1, vec![400, 2000, 1600, 3200, 6400], 2, 4000));
        // It has no high speed mode, so there is none to choose.
        let more = [("angle", -2), ("debounce", 12), ("lift", 0), ("motion", 1), ("ripple", 1), ("scan", 1), ("sleep", 4), ("snap", 0)];
        assert_eq!(c.more, more.map(|(k, v)| (k.into(), v)).into());
        assert_eq!(BUTTONS.map(|b| c.bindings[b].clone()), ["Left click", "Right click", "Middle click", "Back", "Other 10000102"]);
        let c = fake(0x33e4, 0x5808).config().unwrap();
        // The cable does no more than this.
        assert_eq!((c.mouse.unwrap().polling, c.more["sleep"], c.more["debounce"], &c.bindings["Middle button"][..], &c.bindings["Forward button"][..]), (1000, 1, 8, "Middle click", "Other 0602"));
        assert_eq!(fake(0x33e4, 0x3517).battery().unwrap(), (Some(77), true));
        assert_eq!(fake(0x37b0, 0x0048).model.known.name, "Lamzu Orcus");
        for (v, id) in EACH {
            let link = fake(v, id);
            let (device, c) = (link.model.device("x".into(), 1), link.config().unwrap());
            assert!(link.model.settings && link.pipe.told.borrow().is_empty());
            assert!(device.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>() == c.more.keys().map(|k| &k[..]).collect(), "{id:x} {:?}", c.more);
            assert!(device.limits.rates.contains(&c.mouse.unwrap().polling), "{id:x}");
            assert_eq!((device.limits.buttons.len(), link.model.buttons), (c.bindings.len(), v != 0x3662));
            // It says 0.7 mm, which one model is not known to have, so that is not offered there.
            assert_eq!((c.more.contains_key("sleep"), c.more.contains_key("lift"), c.more.contains_key("motion")), (true, (v, id) != (0x373e, 0x0009), true));
        }
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for (v, id) in EACH {
            let link = fake(v, id);
            let old_one = link.model.known.kind == Older;
            let device = link.model.device("x".into(), 1);
            let step = |change: &dyn Fn(&mut Config), told: &[&[u8]]| {
                let old = link.config().unwrap();
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                assert_eq!(*link.pipe.told.borrow(), told, "{id:x} {new:?}");
                assert_eq!(link.config().unwrap(), new);
            };
            step(&|_| {}, &[]);
            step(&|c| c.mouse.as_mut().unwrap().polling = 500, &[if old_one { &[2] } else { &[1, 0] }]);
            step(&|c| c.mouse.as_mut().unwrap().dpi[1] = 950, &[&[1, 1]]);
            step(&|c| c.mouse.as_mut().unwrap().active = 4, &[&[1, 2]]);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.truncate(2); m.active = 1; }, &[&[1, 2], &[1, 1]]);
            step(&|c| { let m = c.mouse.as_mut().unwrap(); m.dpi.push(26_000); m.active = 3; }, &[&[1, 1], &[1, 2]]);
            assert_eq!(link.sheet().unwrap().stages, [[400; 2], [950; 2], [26_000; 2]]);
            for (m, e) in device.limits.more.iter().zip(&link.model.extras) {
                let at = match e.at { Page(a, b) | Bare(a, b) => vec![a, b], Short(a) => vec![a] };
                for to in if m.names.is_empty() { vec![m.range[1], m.range[0]] } else { vec![0, m.names.len() as i32 - 1] } {
                    if link.config().unwrap().more[m.id] != to {
                        step(&|c| { c.more.insert(m.id.into(), to); }, &[&at]);
                    }
                }
            }
            if link.model.buttons {
                step(&|c| { c.bindings.insert("Back button".into(), "Nothing".into()); }, &[if old_one { &[4] } else { &[3, 0, 4] }]);
            }
            if link.model.known.kind.more() {
                step(&|c| { c.bindings.insert("Back button".into(), "Ctrl+C".into()); c.bindings.insert("Middle button".into(), "Mute".into()); }, &[&[3, 0, 3], &[3, 0, 4]]);
            }
            // What is not shown of it is still there.
            let held = link.pipe.held.borrow();
            match link.model.known.kind {
                Older => assert_eq!((&held[&vec![5]][1..4], &held[&vec![4]][24..30]), (&[1, 2, 3][..], &[6, 2, 9, 9, 9, 9][..])),
                Hitscan => assert_eq!(held[&vec![0, 8]][1..], [1, 2, 3, 3]),
                WLmouse => assert_eq!(held[&vec![1, 8]][1], 3),
                _ => {}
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
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 8]), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 50_050), mouse(&|m| m.dpi[0] = 410), mouse(&|m| m.active = 0),
                mouse(&|m| m.active = 6), mouse(&|m| m.polling = 3000), mouse(&|m| m.lift = 1), more("sleep", 6), more("sleep", -1), more("snap", 2), more("party", 1), more("motion", -1), odd,
                Config { profile: 5, ..old.clone() }, Config { mouse: None, ..old.clone() }, Config { low: Some(3), ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{id:x} {wrong:?}");
            }
            link.pipe.awake.set(false);
            assert_eq!((link.battery().unwrap_err(), link.config().unwrap_err()), (ASLEEP.to_string(), ASLEEP.to_string()));
            assert!(link.apply(&old, &mouse(&|m| m.active = 1)).is_err() && link.pipe.told.borrow().is_empty());
        }
        // One that uses other numbers for its clicks keeps its buttons to itself.
        let link = fake(0x33e4, 0x3617);
        link.pipe.held.borrow_mut().insert(vec![3, 0, 3], vec![0, 1, 1, 3]);
        assert!(!Link::know(link.pipe, 0x33e4, 0x3617).unwrap().model.buttons);
        // Told only what it holds is not known, there is still its battery.
        let link = fake(0x37b0, 0x0010);
        link.pipe.held.borrow_mut().insert(vec![1, 1], vec![0]);
        let link = Link::know(link.pipe, 0x37b0, 0x0010).unwrap();
        assert!(!link.model.settings && link.model.device("x".into(), 1).capabilities == ["battery"]);
        assert_eq!(fake_glorious().battery().unwrap(), (Some(1), false));
    }
    fn fake_glorious() -> Link<Fake> {
        let link = fake(0x37b0, 0x0010);
        link.pipe.held.borrow_mut().insert(vec![0, 3], vec![0, 0]);
        Link::know(link.pipe, 0x258a, 0x2035).unwrap()
    }

    #[test]
    fn every_line_of_the_list_is_good() {
        let mut seen = HashSet::new();
        for l in include_str!("../../data/xvi.txt").lines().skip(1) {
            let hex = |i: usize| u16::from_str_radix(l.split(' ').nth(i).unwrap(), 16).unwrap();
            let k = library(hex(0), hex(1)).unwrap();
            assert!(seen.insert((hex(0), hex(1))) && k.name.len() > 6 && !k.name.ends_with(' '), "{l}");
            assert!(k.kind == Glorious || (4..=7).contains(&k.stages) && k.dpi.is_multiple_of(50) && matches!(k.lift, 2 | 3) && RATES.iter().any(|r| r.1 == k.rates[1]), "{l}");
        }
        assert!(SHARED.iter().all(|s| seen.contains(s)));
        for kind in [Older, Newer, Lamzu] {
            for n in kind.choices().into_iter().flat_map(|g| g.1) {
                assert_eq!(kind.does(&kind.code(&n).unwrap()), n);
            }
        }
    }
}
