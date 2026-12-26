//! Redragon mice with a chip of Holtek, some of which carry other names.
//!
//! Their settings are a memory with addresses that all of them share. So only the bytes that are
//! meant are written. The facts come from mouse_m908 (GPL-3.0) and OpenRGB (GPL-2.0-or-later),
//! which agree. Before anything is offered, the memory has to look the way it should.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Redragon;
const VENDOR: u16 = 0x04d9;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";

/// Hundreds of DPI from the first on. Beyond the last it counts double, with a mark.
pub(super) type Table = (u32, &'static [u8]);
pub(super) const LOWER: Table = (100, &[
    2, 4, 6, 8, 11, 13, 15, 18, 20, 22, 25, 27, 29, 32, 34, 36, 39, 41, 43, 46, 48, 50, 52, 55, 57, 59, 62, 64, 66, 69, 71, 73, 76, 78, 80, 83, 85, 87, 90, 92,
    94, 97, 99, 101, 104, 106, 108, 111, 113, 115,
]);
const HIGHER: Table = (200, &[
    4, 6, 9, 11, 13, 15, 18, 20, 22, 24, 27, 29, 31, 33, 36, 38, 40, 43, 45, 47, 49, 52, 54, 56, 58, 61, 63, 65, 67, 70, 72, 74, 77, 79, 81, 83, 86, 88, 90, 92,
    95, 97, 99, 102, 104, 106, 108, 111, 113, 115, 117, 120, 122, 124, 127, 129, 131, 133, 135, 138, 140,
]);

struct Model {
    id: u16,
    name: &'static str,
    /// The most it can do. Without a table its numbers are not known.
    dpi: Option<(Table, u32)>,
    /// Where each button is, and its name.
    buttons: &'static [(u8, &'static str)],
}
const fn plain(id: u16, name: &'static str) -> Model {
    Model { id, name, dpi: None, buttons: &[] }
}
const SIX: &[(u8, &str)] = &[(0, "Left"), (1, "Right"), (2, "Middle"), (6, "Forward"), (7, "Back"), (4, "DPI")];
const EIGHT: &[(u8, &str)] = &[(0, "Left"), (1, "Right"), (2, "Middle"), (5, "Fire"), (3, "Forward"), (4, "Back"), (6, "Light"), (7, "DPI")];
const MODELS: [Model; 22] = [
    Model { id: 0xfc38, name: "M602 / M607 Griffin", dpi: Some((LOWER, 7200)),
        buttons: &[(0, "Left"), (1, "Right"), (2, "Middle"), (3, "Forward"), (4, "Back"), (5, "DPI"), (7, "Light")] },
    Model { id: 0xfc2a, name: "M709 Tiger", dpi: None, buttons: SIX },
    Model { id: 0xfc30, name: "M711 Cobra", dpi: Some((LOWER, 10_000)),
        buttons: &[(0, "Left"), (1, "Right"), (2, "Middle"), (3, "Forward"), (4, "Back"), (5, "DPI +"), (6, "DPI -"), (7, "Light")] },
    Model { id: 0xfc39, name: "M715 Dagger", dpi: None, buttons: SIX },
    Model { id: 0xfc4f, name: "M719 Invader", dpi: Some((LOWER, 10_000)), buttons: EIGHT },
    Model { id: 0xfc5c, name: "M721 Pro Lonewolf 2", dpi: Some((LOWER, 10_000)), buttons: EIGHT },
    Model { id: 0xfc4d, name: "M908 Impact", dpi: Some((HIGHER, 12_400)), buttons: &[
        (0, "Left"), (1, "Right"), (2, "Middle"), (3, "Fire"), (4, "DPI +"), (5, "DPI -"), (6, "Side 1"), (7, "Side 2"), (8, "Side 3"), (9, "Side 4"),
        (10, "Side 5"), (11, "Side 6"), (12, "Side 7"), (13, "Side 8"), (14, "Side 9"), (15, "Side 10"), (16, "Side 11"), (17, "Side 12"),
    ] },
    Model { id: 0xfc41, name: "M990 Legend", dpi: None, buttons: &[
        (0, "Left"), (1, "Right"), (2, "Middle"), (3, "Fire"), (4, "DPI +"), (5, "DPI -"), (6, "Mode"), (8, "Side 1"), (9, "Side 2"), (10, "Side 3"),
        (11, "Side 4"), (12, "Side 5"), (13, "Side 6"), (14, "Side 7"), (15, "Side 8"), (16, "Side 9"), (17, "Side 10"), (18, "Side 11"), (19, "Side 12"),
        (20, "Side 13"), (21, "Side 14"), (22, "Side 15"), (23, "Side 16"),
    ] },
    // Their memory is the same, but nobody has written down their buttons.
    plain(0xfc2f, "M702 Phoenix"), plain(0xfc3a, "M716 Inquisitor"), plain(0xfc3f, "Gaming mouse"), plain(0xfc40, "M901 Perdition / M921 Azzinoth"),
    plain(0xfc42, "M802 Titanoboa 2 / M909 Emperor"), plain(0xfc49, "M910 Ranger"), plain(0xfc56, "M801 Mammoth"), plain(0xfc58, "M801 Sniper"),
    plain(0xfc5e, "M901 Perdition 4"), plain(0xfc5f, "M808 Storm / M998"), plain(0xfc61, "M612 Predator"), plain(0xfc62, "M711 Cobra FPS"),
    plain(0xfc69, "M987 Reaping"), plain(0xfa7e, "M810 Taipan"),
];

const PROFILE: u16 = 0x2c;
/// Of each profile: how often it reports, its light, and its stages with the buttons behind them.
const RATES: [u16; 5] = [0x32, 0x34, 0x36, 0x38, 0x3a];
const LIGHTS: [u16; 5] = [0x449, 0x451, 0x459, 0x461, 0x469];
const STAGES: [u16; 5] = [0x42, 0x102, 0x1b2, 0x262, 0x312];
const BUTTONS: u16 = 0x40;
/// After the number of the one in use, six bytes each: on, across and down.
const STAGE: usize = 6;
const LEFT: [u8; 4] = [0x81, 0, 0, 0];

const POLLING: [(u8, u16); 4] = [(8, 125), (4, 250), (2, 500), (1, 1000)];
const EFFECTS: [([u8; 2], &str); 6] =
    [([0, 0], "Off"), ([1, 2], "Static"), ([1, 4], "Breathing"), ([1, 8], "Cycle"), ([2, 0], "Wave"), ([7, 0], "Reactive")];

struct Link<W> {
    wire: W,
    model: &'static Model,
}
/// What one profile holds.
#[derive(Clone, Debug, PartialEq)]
struct Sheet {
    slot: u8,
    rate: u8,
    light: Vec<u8>,
    stages: Vec<u8>,
    buttons: Vec<[u8; 4]>,
}

fn message(what: u8, at: u16, size: usize, data: &[u8]) -> Vec<u8> {
    // Longer answers have a longer report.
    let (report, room) = if size > 8 { (3, 64) } else { (2, 16) };
    let [lo, hi] = at.to_le_bytes();
    let mut b = vec![report, what, lo, hi, size as u8, 0, 0, 0];
    b.extend(data);
    b.resize(room, 0);
    b
}

impl<W: Features> Link<W> {
    fn ask(&self, at: u16, size: usize) -> Result<Vec<u8>> {
        let question = message(0xf2, at, size, &[]);
        self.wire.put(&question)?;
        let got = self.wire.get(question[0])?;
        got.get(8..8 + size).map(<[u8]>::to_vec).ok_or_else(|| STRANGE.into())
    }
    fn tell(&self, at: u16, data: &[u8]) -> Result<()> {
        self.wire.put(&message(0xf3, at, data.len(), data))
    }
    /// It listens between these two, and is always let go again.
    fn talk<T>(&self, what: impl FnOnce() -> Result<T>) -> Result<T> {
        let gate = |last: u8| {
            let mut b = vec![2, 0xf5, last];
            b.resize(16, 0);
            self.wire.put(&b)
        };
        gate(0)?;
        let done = what();
        let closed = gate(1);
        done.and_then(|v| closed.map(|()| v))
    }

    fn sheet(&self) -> Result<Sheet> {
        let slot = self.ask(PROFILE, 1)?[0];
        let at = slot as usize;
        if at >= RATES.len() {
            return Err(STRANGE.into());
        }
        let buttons = self.model.buttons.iter().map(|b| {
            Ok(self.ask(STAGES[at] + BUTTONS + 4 * u16::from(b.0), 4)?.try_into().unwrap())
        });
        let sheet = Sheet { slot, rate: self.ask(RATES[at], 1)?[0], light: self.ask(LIGHTS[at], 7)?, stages: self.ask(STAGES[at], 32)?, buttons: buttons.collect::<Result<_>>()? };
        let first = self.ask(STAGES[at] + BUTTONS, 4)?;
        // Nothing else looks like this by chance.
        let ok = POLLING.iter().any(|p| p.0 == sheet.rate)
            && sheet.stages[0] < 5
            && (0..5).all(|i| sheet.stages[2 + STAGE * i] < 2)
            && (0..5).any(|i| sheet.stages[2 + STAGE * i] == 1)
            && (first == LEFT || sheet.buttons.contains(&LEFT))
            && sheet.light[3] < 0x20;
        if ok { Ok(sheet) } else { Err(STRANGE.into()) }
    }
    fn read(&self) -> Result<Config> {
        self.talk(|| Ok(self.model.config(&self.sheet()?)))
    }

    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        self.model.check(old, new)?;
        if old == new {
            return Ok(());
        }
        self.talk(|| {
            if old.profile != new.profile {
                self.tell(PROFILE, &[new.profile, 0])?;
            } else {
                let sheet = self.sheet()?;
                if sheet.slot != new.profile {
                    return Err("Its profile was changed meanwhile. Try again.".into());
                }
                self.model.edit(&sheet, old, new)?.iter().try_for_each(|(at, data)| self.tell(*at, data))?;
            }
            // Stages, their speed, buttons, profile, light and rate, as the program of its maker does it.
            [2, 0x10, 4, 1, 2, 8].iter().try_for_each(|part| self.wire.put(&message(0xf1, 0x02 | part << 8, 0, &[])))
        })
    }
}

impl Model {
    fn number(&self, raw: [u8; 2]) -> Option<u32> {
        let ((first, table), most) = self.dpi?;
        let near = (0..table.len()).min_by_key(|i| table[*i].abs_diff(raw[0]))? as u32;
        Some(((first + 100 * near) * if raw[1] > 0 { 2 } else { 1 }).min(most))
    }
    fn raw(&self, dpi: u32) -> Option<[u8; 2]> {
        let ((first, table), most) = self.dpi?;
        let at = |dpi: u32| table.get((dpi.checked_sub(first)? / 100) as usize).copied();
        if dpi > most || !dpi.is_multiple_of(100) {
            return None;
        }
        at(dpi).map(|v| [v, 0]).or_else(|| at(dpi / 200 * 100).map(|v| [v, 1]))
    }
    fn on(stages: &[u8]) -> Vec<usize> {
        (0..5).filter(|i| stages[2 + STAGE * i] == 1).collect()
    }
    fn mouse(&self, s: &Sheet) -> Mouse {
        let on = Self::on(&s.stages);
        let polling = POLLING.iter().find(|p| p.0 == s.rate).map_or(0, |p| p.1);
        let dpi: Vec<u32> = on.iter().filter_map(|i| self.number([s.stages[3 + STAGE * i], s.stages[4 + STAGE * i]])).collect();
        let active = on.iter().position(|i| *i == s.stages[0] as usize).map_or(1, |i| i as u8 + 1);
        Mouse { active: if dpi.is_empty() { 0 } else { active }, dpi, polling, lift: 0, snapping: false }
    }
    fn config(&self, s: &Sheet) -> Config {
        let effect = EFFECTS.iter().find(|e| e.0 == [s.light[3], s.light[5]]).map_or("Unchanged", |e| e.1);
        let brightness = [33, 67, 100][(s.light[6].clamp(1, 3) - 1) as usize];
        Config {
            profile: s.slot,
            mouse: Some(self.mouse(s)),
            light: Some(Light { effect: effect.into(), color: [s.light[0], s.light[1], s.light[2]], brightness, speed: 1, keys: vec![] }),
            bindings: self.buttons.iter().zip(&s.buttons).map(|(b, v)| (button(b.1), does(*v))).collect(),
            ..Default::default()
        }
    }

    fn check(&self, old: &Config, new: &Config) -> Result<()> {
        let plain = Config { profile: new.profile, mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), ..Default::default() };
        let mut ok = *new == plain && new.profile < 5 && old.bindings.keys().eq(new.bindings.keys());
        // Another profile has its own settings, so it is one or the other.
        ok &= old.profile == new.profile || *old == Config { profile: old.profile, ..new.clone() };
        let (Some(a), Some(b), Some(l)) = (&old.mouse, &new.mouse, &new.light) else { return Err(INVALID.into()) };
        ok &= a.polling == b.polling || POLLING.iter().any(|p| p.1 == b.polling);
        ok &= b.lift == 0 && !b.snapping;
        ok &= if self.dpi.is_some() {
            (1..=5).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&(b.active as usize)) && b.dpi.iter().all(|d| self.raw(*d).is_some())
        } else {
            a.dpi == b.dpi && a.active == b.active
        };
        if old.light != new.light {
            EFFECTS.iter().find(|e| e.1 == l.effect).ok_or("Choose an effect first.")?;
            ok &= l.keys.is_empty() && l.speed == 1 && l.brightness <= 100;
        }
        ok &= new.bindings.iter().all(|(name, v)| old.bindings.get(name) == Some(v) || code(v).is_some());
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)
    }

    /// The bytes that change, and where they go.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Vec<(u16, Vec<u8>)>> {
        let at = s.slot as usize;
        let mut out = vec![];
        if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
            let [a, b] = EFFECTS.iter().find(|e| e.1 == l.effect).ok_or(INVALID)?.0;
            let ([r, g, blue], speed) = (l.color, s.light[4].clamp(1, 8));
            out.push((LIGHTS[at], vec![r, g, blue, a, speed, b]));
            if old.light.as_ref().map(|o| o.brightness) != Some(l.brightness) {
                out.push((LIGHTS[at] + 6, vec![steps(l)]));
            }
        }
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        if a.polling != b.polling {
            out.push((RATES[at], vec![POLLING.iter().find(|p| p.1 == b.polling).ok_or(INVALID)?.0]));
        }
        if (&a.dpi, a.active) != (&b.dpi, b.active) {
            let mut on = Self::on(&s.stages);
            on.extend((0..5).filter(|i| s.stages[2 + STAGE * i] == 0));
            on.truncate(b.dpi.len());
            on.sort_unstable();
            // Some have a speed of their own for up and down. Without it they only move sideways.
            let both = (0..5).any(|i| s.stages[5 + STAGE * i..7 + STAGE * i] != [0, 0]);
            for i in 0..5 {
                let now = &s.stages[2 + STAGE * i..7 + STAGE * i];
                let mut stage = now.to_vec();
                let place = on.iter().position(|o| *o == i);
                stage[0] = place.is_some() as u8;
                if let Some(dpi) = place.map(|p| b.dpi[p]).filter(|d| self.number([now[1], now[2]]) != Some(*d) || now[0] == 0) {
                    let raw = self.raw(dpi).ok_or(INVALID)?;
                    stage[1..3].copy_from_slice(&raw);
                    if both {
                        stage[3..].copy_from_slice(&raw);
                    }
                }
                if stage != now {
                    out.push((STAGES[at] + 2 + (STAGE * i) as u16, stage));
                }
            }
            let active = on[b.active as usize - 1] as u8;
            if active != s.stages[0] {
                out.push((STAGES[at], vec![active]));
            }
        }
        for (place, name) in self.buttons {
            let name = button(name);
            if let Some(to) = new.bindings.get(&name).filter(|v| old.bindings.get(&name) != Some(*v)) {
                out.push((STAGES[at] + BUTTONS + 4 * u16::from(*place), code(to).ok_or(INVALID)?.into()));
            }
        }
        Ok(out)
    }
    /// What it will hold. Its brightness has three steps.
    fn settled(&self, c: &Config) -> Config {
        let mut c = c.clone();
        if let Some(l) = &mut c.light {
            l.brightness = [33, 67, 100][(steps(l) - 1) as usize];
        }
        if let Some(m) = &mut c.mouse {
            m.dpi.iter_mut().for_each(|d| *d = self.raw(*d).and_then(|r| self.number(r)).unwrap_or(*d));
        }
        c
    }

    fn device(&self, id: String, revision: u16) -> Device {
        let known = !self.buttons.is_empty();
        let capabilities = [("dpi", self.dpi.is_some()), ("polling", true), ("lighting", true), ("brightness", true), ("buttons", known), ("profiles", true)];
        Device {
            id, model: format!("Redragon {}", self.name), kind: "mouse", connection: "USB", revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(),
            limits: Limits {
                dpi: self.dpi.map_or([0; 3], |((first, _), most)| [first, most, 100]), stages: if self.dpi.is_some() { (1..=5).collect() } else { vec![] },
                rates: POLLING.iter().map(|p| p.1).collect(), effects: EFFECTS.iter().map(|e| e.1.into()).collect(),
                buttons: self.buttons.iter().map(|b| button(b.1)).collect(), actions: if known { choices() } else { vec![] },
                ..Default::default()
            },
            profiles: 5, rules: Rules::default(), error: None,
        }
    }
}

fn steps(l: &Light) -> u8 {
    (l.brightness.min(100) as u16 * 3).div_ceil(101).max(1) as u8
}
fn button(name: &str) -> String {
    format!("{name} button")
}

const OWN: [([u8; 4], &str); 21] = [
    (LEFT, CLICKS[0]), ([0x82, 0, 0, 0], CLICKS[1]), ([0x83, 0, 0, 0], CLICKS[2]), ([0x84, 0, 0, 0], CLICKS[3]), ([0x85, 0, 0, 0], CLICKS[4]),
    ([0x8b, 0, 0, 0], "Scroll up"), ([0x8c, 0, 0, 0], "Scroll down"), ([0x8a, 0, 0, 0], "DPI up"), ([0x89, 0, 0, 0], "DPI down"), ([0x88, 0, 0, 0], "DPI switch"),
    ([0x8d, 0, 0, 0], "Profile switch"), ([0x94, 0, 0, 0], "Next profile"), ([0x95, 0, 0, 0], "Previous profile"), ([0x9b, 4, 0, 0], "Next light effect"),
    ([0x8e, 1, 0xcd, 0], "Play / pause"), ([0x8e, 1, 0xe2, 0], "Mute"), ([0x8e, 1, 0xe9, 0], "Volume up"), ([0x8e, 1, 0xea, 0], "Volume down"),
    ([0x8e, 1, 0xb5, 0], "Next track"), ([0x8e, 1, 0xb6, 0], "Previous track"), ([0; 4], "Nothing"),
];
fn does(b: [u8; 4]) -> String {
    let known = match b {
        [0x90, held, key @ 4..=255, 0] => Some(via::name(u16::from_be_bytes([held, key]), 0)),
        _ => OWN.iter().find(|o| o.0 == b).map(|o| o.1.into()),
    };
    known.filter(|n| code(n) == Some(b)).unwrap_or_else(|| format!("Other {:08X}", u32::from_be_bytes(b)))
}
fn code(name: &str) -> Option<[u8; 4]> {
    if let Some(o) = OWN.iter().find(|o| o.1 == name) {
        return Some(o.0);
    }
    if let Some(n) = name.strip_prefix("Other ").and_then(|n| u32::from_str_radix(n, 16).ok()) {
        return Some(n.to_be_bytes());
    }
    match via::code(name, 0)?.to_be_bytes() {
        [held @ 0..=15, key @ (4..=0xa4 | 0xe0..=0xe7)] => Some([0x90, held, key, 0]),
        _ => None,
    }
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    let own = |some: std::ops::Range<usize>| OWN[some].iter().map(|o| o.1.to_string()).collect::<Vec<_>>();
    grouped(own(0..14), own(14..20), |n| code(n).is_some())
}

fn ours(d: &DeviceInfo) -> Option<&'static Model> {
    MODELS.iter().find(|m| d.vendor_id() == VENDOR && d.usage_page() >= 0xff00 && m.id == d.product_id())
}
fn open(t: &Target) -> Result<Link<HidDevice>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    link(&api, d, ours(d).ok_or(OFFLINE)?)
}
fn link(api: &HidApi, d: &DeviceInfo, model: &'static Model) -> Result<Link<HidDevice>> {
    Ok(Link { wire: d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?, model })
}
/// Those whose memory was looked at once.
static KNOWN: LazyLock<Mutex<HashSet<CString>>> = LazyLock::new(Mutex::default);

impl Provider for Redragon {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found = vec![];
        for (d, model) in api.device_list().filter_map(|d| Some((d, ours(d)?))) {
            if !KNOWN.lock().unwrap().contains(d.path()) {
                if ![2, 3].iter().all(|r| reports(d).contains(r)) || !link(api, d, model).is_ok_and(|l| l.read().is_ok()) {
                    continue;
                }
                KNOWN.lock().unwrap().insert(d.path().into());
            }
            let id = named("redragon", d);
            found.push(Target {
                device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 2, receiver: None, provider: self,
            });
        }
        KNOWN.lock().unwrap().retain(|path| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, _: &Target) -> Result<(Option<u8>, bool)> {
        Err(INVALID.into())
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        open(t)?.read()
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        let now = link.read()?;
        // Another profile brings its own settings.
        if if old.profile == new.profile { now != link.model.settled(new) } else { now.profile != new.profile } {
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
        memory: RefCell<Vec<u8>>,
        asked: RefCell<Vec<u8>>,
        open: RefCell<bool>,
        written: RefCell<Vec<u16>>,
    }
    impl Features for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            assert_eq!(b.len(), if b[0] == 3 { 64 } else { 16 });
            let at = u16::from_le_bytes([b[2], b[3]]);
            match b[1] {
                0xf5 => *self.open.borrow_mut() = b[2] == 0,
                0xf1 => assert_eq!(b[2], 2),
                0xf2 => *self.asked.borrow_mut() = b.to_vec(),
                0xf3 => {
                    assert!(*self.open.borrow() && b[4] < 9);
                    for i in 0..u16::from(b[4]) {
                        self.memory.borrow_mut()[(at + i) as usize] = b[8 + i as usize];
                        self.written.borrow_mut().push(at + i);
                    }
                }
                other => panic!("{other:x}"),
            }
            Ok(())
        }
        fn get(&self, report: u8) -> Result<Vec<u8>> {
            let mut b = self.asked.borrow().clone();
            assert!(b[0] == report && *self.open.borrow());
            let (at, size) = (u16::from_le_bytes([b[2], b[3]]) as usize, b[4] as usize);
            b[8..8 + size].copy_from_slice(&self.memory.borrow()[at..at + size]);
            Ok(b)
        }
    }
    fn fake(model: &'static Model, down: bool) -> Link<Fake> {
        let mut m = vec![0x5a; 0x500];
        m[PROFILE as usize] = 1;
        for p in 0..5 {
            m[RATES[p] as usize] = 2;
            m[LIGHTS[p] as usize..][..7].copy_from_slice(&[255, 0, 9, 1, 8, 2, 2]);
            let s = STAGES[p] as usize;
            m[s] = 2;
            for (i, v) in [11u8, 22, 46, 73, 99].iter().enumerate() {
                let down = if down { [*v, 0] } else { [0, 0] };
                m[s + 2 + STAGE * i..][..5].copy_from_slice(&[(i > 0 && i < 4) as u8, *v, 0, down[0], down[1]]);
            }
            for i in 0..24 {
                let v = if i < 5 { [0x81 + i as u8, 0, 0, 0] } else { [0x90, 0, 0x1e + i as u8, 0] };
                m[s + BUTTONS as usize + 4 * i..][..4].copy_from_slice(&v);
            }
        }
        Link { model, wire: Fake { memory: m.into(), asked: vec![].into(), open: false.into(), written: vec![].into() } }
    }

    #[test]
    fn every_model_changes_only_what_is_meant() {
        for (model, down) in MODELS.iter().flat_map(|m| [(m, false), (m, true)]) {
            let link = fake(model, down);
            let before = link.wire.memory.borrow().clone();
            let old = link.read().unwrap();
            assert_eq!((old.profile, old.mouse.as_ref().unwrap().polling, old.bindings.len()), (1, 500, model.buttons.len()));
            link.apply(&old, &old).unwrap();
            assert!(link.wire.written.borrow().is_empty());

            let mut new = old.clone();
            let mouse = new.mouse.as_mut().unwrap();
            mouse.polling = 1000;
            if let Some((_, most)) = model.dpi {
                (mouse.dpi, mouse.active) = (vec![800, most, 1500, 3000], 4);
            }
            for name in [button("Forward"), button("Side 3")] {
                new.bindings.entry(name).and_modify(|b| *b = "Ctrl+C".into());
            }
            link.apply(&old, &new).unwrap();
            assert_eq!(link.read().unwrap(), model.settled(&new), "{}", model.name);
            for effect in EFFECTS {
                let last = link.read().unwrap();
                new.light = Some(Light { effect: effect.1.into(), color: [1, 2, 3], brightness: 100, speed: 1, keys: vec![] });
                link.apply(&last, &new).unwrap();
                assert_eq!(link.read().unwrap(), model.settled(&new));
            }
            // Never without a stage, and never without a way up and down.
            let after = link.wire.memory.borrow().clone();
            let s = &after[STAGES[1] as usize..][..32];
            for i in Model::on(s) {
                assert!(!down || s[3 + STAGE * i..5 + STAGE * i] == s[5 + STAGE * i..7 + STAGE * i], "{}", model.name);
            }
            // The other profiles, and everything that has no name here, stay as they were.
            let mine = |at: usize| {
                at == RATES[1] as usize || (LIGHTS[1] as usize..LIGHTS[1] as usize + 7).contains(&at) || (STAGES[1] as usize..STAGES[1] as usize + 0xa0).contains(&at)
            };
            assert!((0..after.len()).all(|at| mine(at) || after[at] == before[at]));
            assert!(!*link.wire.open.borrow(), "it is let go");
        }
    }

    #[test]
    fn another_profile_brings_its_own_settings() {
        let link = fake(&MODELS[4], false);
        let old = link.read().unwrap();
        link.apply(&old, &Config { profile: 3, ..old.clone() }).unwrap();
        assert_eq!((link.read().unwrap().profile, link.wire.written.borrow().clone()), (3, vec![PROFILE, PROFILE + 1]));
        // Settings meant for the one before do not land here.
        let mut late = old.clone();
        late.mouse.as_mut().unwrap().polling = 125;
        assert!(link.apply(&old, &late).is_err());
        assert_eq!(link.wire.written.borrow().len(), 2);
        assert!(!*link.wire.open.borrow());
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let link = fake(&MODELS[2], true);
        let old = link.read().unwrap();
        let with = |change: &dyn Fn(&mut Mouse)| {
            let mut c = old.clone();
            change(c.mouse.as_mut().unwrap());
            c
        };
        let light = |effect: &str, brightness| Config { light: Some(Light { effect: effect.into(), color: [0; 3], speed: 1, brightness, keys: vec![] }), ..old.clone() };
        let bound = |name: &str, to: &str| {
            let mut c = old.clone();
            c.bindings.insert(name.into(), to.into());
            c
        };
        for wrong in [
            with(&|m| m.dpi.clear()), with(&|m| m.dpi = vec![800; 6]), with(&|m| m.dpi[0] = 50), with(&|m| m.dpi[0] = 850), with(&|m| m.dpi[0] = 10_100),
            with(&|m| m.active = 0), with(&|m| m.active = 4), with(&|m| m.polling = 8000), with(&|m| m.snapping = true), light("Party", 100), light("Static", 101),
            bound("Left button", "Nothing"), bound("Back button", "Fire everything"), bound("Side 9 button", "Back"), Config { profile: 5, ..old.clone() },
            Config { profile: 2, ..with(&|m| m.polling = 125) }, Config { sleep: 1, ..old.clone() }, Config { mouse: None, ..old.clone() },
        ] {
            assert!(link.apply(&old, &wrong).is_err(), "{wrong:?}");
        }
        assert!(link.wire.written.borrow().is_empty());
        // Without a table there is no speed to set.
        let plain = fake(&MODELS[1], true);
        let old = plain.read().unwrap();
        let mut new = old.clone();
        new.mouse.as_mut().unwrap().dpi = vec![800];
        assert!(old.mouse.as_ref().unwrap().dpi.is_empty() && plain.apply(&old, &new).is_err());
    }

    #[test]
    fn a_memory_that_looks_different_is_left_alone() {
        let changes: [(u16, u8); 6] = [(PROFILE, 5), (RATES[1], 3), (STAGES[1], 5), (STAGES[1] + 8, 7), (STAGES[1] + BUTTONS, 0), (LIGHTS[1] + 3, 0xff)];
        for (at, v) in changes {
            let link = fake(&MODELS[0], false);
            link.wire.memory.borrow_mut()[at as usize] = v;
            assert_eq!(link.read().unwrap_err(), STRANGE, "{at:x}");
            assert!(!*link.wire.open.borrow());
        }
    }

    #[test]
    fn numbers_and_names_lead_back() {
        for m in MODELS.iter().filter(|m| m.dpi.is_some()) {
            let ((first, _), most) = m.dpi.unwrap();
            for dpi in (first..=most).step_by(100) {
                let near = m.number(m.raw(dpi).unwrap()).unwrap();
                assert!(near.abs_diff(dpi) <= 100 && m.number(m.raw(near).unwrap()) == Some(near), "{} {dpi}", m.name);
            }
        }
        // From what the program of the maker sends.
        assert_eq!((MODELS[6].raw(6200), MODELS[6].raw(12_000), MODELS[2].raw(10_000)), (Some([0x8c, 0]), Some([0x87, 1]), Some([0x73, 1])));
        for n in choices().into_iter().flat_map(|g| g.1) {
            assert_eq!(does(code(&n).unwrap()), n);
        }
        assert_eq!(does([0x99, 0x81, 3, 0]), "Other 99810300");
    }
}
