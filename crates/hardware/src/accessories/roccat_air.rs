//! The Roccat Kone Pro Air, by cable and with its receiver.
//!
//! It speaks a language of its own: messages of 64 bytes with what to do, about what, how long and which
//! part. Found out by konectl (GPL-3.0), Eruption and OpenMouse. Messages 10 08,
//! 10 09, 10 15 and 10 62 measure the pad, pair it and bring the factory settings back. None is ever sent.
use super::*;
use compx::{Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Air;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const REFUSED: &str = "The mouse did not take it. Try again.";
const UNCHANGED: &str = "Unchanged";
const MAKER: u16 = 0x1e7d;
const RECEIVER: u16 = 0x2c8e;
const CABLE: u16 = 0x2c92;
const PROFILES: usize = 5;
const STAGES: usize = 5;
const RATES: [u16; 4] = [1000, 500, 250, 125];
const RANGE: [u32; 3] = [50, 19000, 50];
const SNAP: &str = "snap";
const LIFT: &str = "lift";
const DELAY: &str = "debounce";
/// 8 is what its maker measured on the pad.
const LIFTS: Names = &[(6, "Very low"), (7, "Low")];
const MOST: i32 = 10;
/// With 9 its maker's program draws, and with 10 it shows its battery. Then it tells what it shows, not what is saved.
const EFFECTS: Names = &[(0, "Off"), (1, "Static"), (2, "Breathing"), (5, "Heartbeat"), (6, "Wave"), (8, "Blinking")];
/// In the order it keeps them.
const BUTTONS: [&str; 8] = ["Left button", "Right button", "Middle button", "Back button", "Forward button", LAST, "Wheel up", "Wheel down"];
const LAST: &str = "Profile button";
const DEFAULTS: [&str; 8] = [CLICKS[0], CLICKS[1], CLICKS[2], CLICKS[3], CLICKS[4], "Profile switch", "Scroll up", "Scroll down"];

/// What a button does: a number, and three bytes when that is 40.
type Act = [u8; 4];
const DOES: &[(Act, &str)] = &[
    ([0x40, 0, 1, 0], CLICKS[0]), ([0x40, 0, 2, 0], CLICKS[1]), ([0x40, 0, 3, 0], CLICKS[2]), ([0x40, 0, 4, 0], CLICKS[3]), ([0x40, 0, 5, 0], CLICKS[4]), ([0x40, 0, 6, 0], "Double click"),
    ([0x40, 0, 7, 0], "Scroll up"), ([0x40, 0, 8, 0], "Scroll down"), ([0x42, 0, 0, 0], "DPI switch"), ([0x52, 0, 0, 0], "DPI up"), ([0x53, 0, 0, 0], "DPI down"), ([0x41, 0, 0, 0], "Profile switch"),
    ([0x46, 0, 0, 0], "Next profile"), ([0x47, 0, 0, 0], "Previous profile"), ([0x45, 0, 0, 0], "Easy-Shift"), ([0, 0, 0, 0], "Nothing"),
];
const MEDIA: &[(Act, &str)] = &[
    ([0x40, 2, 0xcd, 0], "Play / pause"), ([0x40, 2, 0xe2, 0], "Mute"), ([0x40, 2, 0xe9, 0], "Volume up"), ([0x40, 2, 0xea, 0], "Volume down"), ([0x40, 2, 0xb5, 0], "Next track"),
    ([0x40, 2, 0xb6, 0], "Previous track"),
];
fn act(name: &str) -> Option<Act> {
    let key = || match via::code(name, 0)? {
        c @ 4..=0x73 => Some([0x40, 1, 0, c as u8]),
        c @ 0x0104..=0x011d => Some([0x40, 1, 1, c as u8]),
        _ => None,
    };
    DOES.iter().chain(MEDIA).find(|d| d.1 == name).map(|d| d.0).or_else(key)
}
fn does(a: Act, button: usize) -> String {
    // After a reset it says nothing, and does what it always did.
    if a[0] == 0xff {
        return DEFAULTS[button].into();
    }
    let key = || (a[..2] == [0x40, 1]).then(|| via::name(u16::from(a[3]) | if a[2] == 1 { 0x100 } else { 0 }, 0)).filter(|n| act(n) == Some(a));
    DOES.iter().chain(MEDIA).find(|d| d.0 == a).map(|d| d.1.into()).or_else(key).unwrap_or_else(|| format!("Other {:02X}{:02X}{:02X}{:02X}", a[0], a[1], a[2], a[3]))
}
/// Its last button can only switch, and holding one for the second layer is not for it nor for the wheel.
fn allowed(button: &str, name: &str) -> bool {
    match act(name) {
        None => false,
        Some(a) if button == LAST => matches!(a[0], 0x41 | 0x42 | 0x46 | 0x47 | 0x52 | 0x53) || name == "Nothing",
        Some(a) => a[0] != 0x45 || !button.starts_with("Wheel"),
    }
}

/// The profile in use.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    /// Of all profiles: whether they are in use, and their colours.
    table: [[u8; 5]; PROFILES],
    main: [u8; 20],
    light: [u8; 11],
    what: [u8; 28],
    keys: [u8; 24],
}
impl Held {
    fn profile(&self) -> usize {
        usize::from(self.main[0]) - 1
    }
    fn used(&self, profile: usize) -> bool {
        self.table.get(profile).is_some_and(|e| e[0] > 0)
    }
    fn dpi(&self) -> [u32; STAGES] {
        std::array::from_fn(|i| u32::from(u16::from_le_bytes([self.main[4 + 2 * i], self.main[5 + 2 * i]])) * 50)
    }
    fn act(&self, i: usize) -> Act {
        [self.what[i], self.keys[3 * i], self.keys[3 * i + 1], self.keys[3 * i + 2]]
    }
    fn config(&self) -> Result<Config> {
        let (m, l, all) = (&self.main, &self.light, self.dpi());
        if usize::from(m[3]) >= STAGES || all.iter().any(|d| *d > RANGE[1]) || all == [0; STAGES] || l[3] > 100 {
            return Err(STRANGE.into());
        }
        let on: Vec<usize> = (0..STAGES).filter(|i| all[*i] > 0).collect();
        let light = match EFFECTS.iter().find(|e| e.0 == l[0]) {
            Some(e) => Light { effect: e.1.into(), color: [l[5], l[6], l[7]], speed: match l[4] { 0..=4 => 0, 5..=8 => 1, _ => 2 }, brightness: l[3], keys: vec![] },
            None => Light { effect: UNCHANGED.into(), color: [255; 3], speed: 1, brightness: 100, keys: vec![] },
        };
        let lift = LIFTS.iter().position(|n| n.0 == m[14]).map_or(-1, |i| i as i32);
        Ok(Config {
            profile: self.profile() as u8, light: Some(light), bindings: BUTTONS.iter().enumerate().map(|(i, n)| (n.to_string(), does(self.act(i), i))).collect(),
            mouse: Some(Mouse {
                active: on.iter().position(|i| *i == usize::from(m[3])).map_or(1, |i| i as u8 + 1), dpi: on.iter().map(|i| all[*i]).collect(),
                polling: RATES.get(usize::from(m[1])).copied().unwrap_or(0), lift: 0, snapping: false,
            }),
            more: [(SNAP, (m[2] & 1).into()), (LIFT, lift), (DELAY, m[19].into())].map(|(k, v)| (k.to_string(), v)).into(), ..Default::default()
        })
    }
    fn edit(&self, old: &Config, new: &Config) -> Held {
        let mut h = self.clone();
        let b = &mut h.main;
        if let (Some(a), Some(m)) = (&old.mouse, &new.mouse) {
            if (&a.dpi, a.active) != (&m.dpi, m.active) {
                let all = self.dpi();
                // Those that are switched off stay where they are, unless there are more or fewer now.
                let on: Vec<usize> = if a.dpi.len() == m.dpi.len() { (0..STAGES).filter(|i| all[*i] > 0).collect() } else { (0..m.dpi.len()).collect() };
                for i in (0..STAGES).filter(|i| !on.contains(i)) {
                    b[4 + 2 * i..6 + 2 * i].fill(0);
                    b[15] &= !(1 << i);
                }
                for (d, i) in m.dpi.iter().zip(&on) {
                    b[4 + 2 * i..6 + 2 * i].copy_from_slice(&((d / 50) as u16).to_le_bytes());
                }
                b[3] = on[usize::from(m.active) - 1] as u8;
            }
            if a.polling != m.polling {
                b[1] = RATES.iter().position(|r| *r == m.polling).unwrap_or(0) as u8;
            }
        }
        for (k, v) in new.more.iter().filter(|(k, v)| old.more.get(*k) != Some(*v)) {
            match &k[..] {
                SNAP => b[2] = *v as u8,
                LIFT => b[14] = LIFTS[*v as usize].0,
                _ => b[19] = *v as u8,
            }
        }
        if let (Some(was), Some(l)) = (&old.light, &new.light) {
            // What it said while something else was drawing is not what was saved.
            let all = was.effect == UNCHANGED && l.effect != UNCHANGED;
            let b = &mut h.light;
            if let Some(e) = EFFECTS.iter().find(|e| e.1 == l.effect && was.effect != l.effect) {
                b[0] = e.0;
            }
            if all || was.brightness != l.brightness {
                b[3] = l.brightness;
            }
            if all || was.speed != l.speed {
                b[4] = [3, 6, 10][usize::from(l.speed)];
            }
            if all || was.color != l.color {
                (b[1], b[2]) = (100, 100);
                b[5..8].copy_from_slice(&l.color);
                b[8..].copy_from_slice(&l.color);
            }
        }
        for (i, n) in BUTTONS.iter().enumerate().filter(|(_, n)| old.bindings.get(**n) != new.bindings.get(**n)) {
            if let Some(a) = new.bindings.get(*n).and_then(|v| act(v)) {
                h.what[i] = a[0];
                h.keys[3 * i..3 * i + 3].copy_from_slice(&a[1..]);
            }
        }
        h
    }
}
fn check(old: &Config, new: &Config) -> Result<()> {
    keeps_a_click(old, new)?;
    let (Some(a), Some(b), Some(was), Some(light)) = (&old.mouse, &new.mouse, &old.light, &new.light) else { return Err(INVALID.into()) };
    let same = Config { mouse: old.mouse.clone(), light: old.light.clone(), bindings: old.bindings.clone(), more: old.more.clone(), ..new.clone() };
    if same != *old || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) {
        return Err(INVALID.into());
    }
    let mut ok = (1..=STAGES).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&b.active.into());
    ok &= b.dpi.iter().all(|d| (RANGE[0]..=RANGE[1]).contains(d) && d.is_multiple_of(RANGE[2])) && (b.polling == a.polling || RATES.contains(&b.polling));
    ok &= b.lift == a.lift && b.snapping == a.snapping && (light == was || EFFECTS.iter().any(|e| e.1 == light.effect));
    ok &= light.speed <= 2 && light.brightness <= 100 && light.keys.is_empty();
    ok &= new.more.iter().all(|(k, v)| old.more.get(k) == Some(v) || (0..=if k == DELAY { MOST } else { 1 }).contains(v));
    let wrong = new.bindings.iter().find(|(k, v)| old.bindings.get(*k) != Some(*v) && !allowed(k, v));
    match wrong {
        Some((k, v)) if k == LAST && act(v).is_some() => Err("The profile button can only switch the DPI or the profile.".into()),
        None if ok => Ok(()),
        _ => Err(INVALID.into()),
    }
}

/// The way there: messages of 64 bytes, and what comes back.
trait Pipe {
    fn put(&self, b: &[u8; 64]) -> Result<()>;
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>>;
    fn wait(&self, ms: u64);
}
struct Link<P: Pipe> {
    pipe: P,
}
impl<P: Pipe> Link<P> {
    /// It drops one now and then right after it changed something, so it is asked again. That does no harm.
    fn say(&self, head: [u8; 2], part: u8, data: &[u8]) -> Result<Vec<u8>> {
        let mut b = [0; 64];
        (b[0], b[1], b[2], b[3]) = (head[0], head[1], data.len() as u8, part);
        b[4..4 + data.len()].copy_from_slice(data);
        for _ in 0..3 {
            while self.pipe.get(0)?.is_some() {}
            self.pipe.put(&b)?;
            for _ in 0..25 {
                match self.pipe.get(20)? {
                    // It also tells about its buttons.
                    Some(a) if a.len() >= 45 && a[..2] == head => return Ok(a),
                    _ => {}
                }
            }
        }
        Err(OFFLINE.into())
    }
    fn ask(&self, what: u8, data: &[u8], size: usize) -> Result<Vec<u8>> {
        let a = self.say([0x90, what], 0, data)?;
        match (usize::from(a[2]), &a[4..7]) {
            (n, _) if n == size => Ok(a[4..].to_vec()),
            // It sleeps, or the cable has no such thing.
            (0x39, _) | (3, [0xec, 0xfa, 0x0d]) => Err(OFFLINE.into()),
            _ => Err(STRANGE.into()),
        }
    }
    fn tell(&self, what: u8, part: u8, data: &[u8]) -> Result<()> {
        let a = self.say([0x10, what], part, data)?;
        self.pipe.wait(40);
        if a[4..6] == [0xec, 0xac] { Ok(()) } else { Err(REFUSED.into()) }
    }

    /// Of the profile that is chosen for reading.
    fn main(&self) -> Result<[u8; 20]> {
        let a = self.ask(0, &[0x18, 0x25, 0x51, 0x32], 0x26)?;
        let mut m = [0; 20];
        m[..19].copy_from_slice(&a[6..25]);
        m[19] = a[37];
        if (1..=PROFILES as u8).contains(&m[0]) { Ok(m) } else { Err(STRANGE.into()) }
    }
    /// It answers this with an error, so that the next answer cannot be taken for another.
    fn greet(&self) -> Result<()> {
        self.say([0x90, 0], 0, &[]).map(drop)
    }
    fn held(&self) -> Result<Held> {
        self.greet()?;
        self.part()
    }
    fn part(&self) -> Result<Held> {
        let main = self.main()?;
        let mut h = Held { table: [[0; 5]; PROFILES], main, light: [0; 11], what: [0; 28], keys: [0; 24] };
        let table = self.ask(0x11, &[], 25)?;
        for (to, from) in h.table.iter_mut().zip(table.as_chunks::<5>().0) {
            *to = *from;
        }
        h.light.copy_from_slice(&self.ask(1, &[], 11)?[..11]);
        h.what.copy_from_slice(&self.ask(2, &[], 28)?[..28]);
        h.keys.copy_from_slice(&self.ask(4, &[], 24)?[..24]);
        // Someone may have pressed its profile button meanwhile.
        if h.used(h.profile()) && self.main()?[0] == main[0] { Ok(h) } else { Err(STRANGE.into()) }
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let a = self.ask(10, &[], 4)?;
        Ok((Some(a[6]).filter(|p| (1..=100).contains(p)), a[2] == 1))
    }

    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let now = self.held()?;
        if now.config()? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        if old.profile != new.profile {
            if *new != (Config { profile: new.profile, ..old.clone() }) {
                return Err("Switch profiles separately.".into());
            }
            return if now.used(new.profile.into()) { self.tell(3, 0, &[new.profile + 1]) } else { Err("This profile is not in use.".into()) };
        }
        check(old, new)?;
        let mut to = now.edit(old, new);
        if to == now {
            return Ok(());
        }
        // What follows goes to the profile that this one names, so it always comes first.
        to.main[16] &= 0x7f;
        let mut entry = vec![to.main[0]];
        entry.extend(to.table[to.profile()]);
        self.tell(0x11, 0, &entry)?;
        self.tell(0x50, 0, &to.main)?;
        for (part, b, was) in [(1, &to.light[..], &now.light[..]), (2, &to.what, &now.what), (3, &to.keys, &now.keys)] {
            if b != was {
                self.tell(0x50, part, b)?;
            }
        }
        Ok(())
    }
    fn verify(&self, old: &Config, new: &Config) -> Result<()> {
        let now = self.held()?.config()?;
        if if old.profile != new.profile { now.profile == new.profile } else { now == *new } { Ok(()) } else { Err("It holds something else than what was saved. Try again.".into()) }
    }
}

struct Wire {
    device: HidDevice,
}
impl Pipe for Wire {
    fn put(&self, b: &[u8; 64]) -> Result<()> {
        self.device.write(&[&[0], &b[..]].concat()).map(drop).map_err(|_| OFFLINE.into())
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
fn part(d: &DeviceInfo) -> bool {
    d.vendor_id() == MAKER && matches!((d.product_id(), d.usage_page()), (RECEIVER, 0xff00) | (CABLE, 0xff13))
}
/// A receiver is there even when its mouse is not.
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d) && d.product_id() == RECEIVER
}
fn open(t: &Target) -> Result<Link<Wire>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| part(d) && d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    Ok(Link { pipe: Wire { device: d.open_device(&api).map_err(|_| BUSY)? } })
}
fn device(id: String, air: bool, profiles: u8, revision: u16) -> Device {
    let choice = |id, name, note, names: Names, range, unit| Choice { id, name, note, names: names.iter().map(|n| n.1).collect(), range, unit };
    let more = vec![
        choice(SNAP, "Angle snapping", "Straightens almost straight lines.", SWITCH, [0; 3], ""),
        choice(LIFT, "Lift-off distance", "How high it still moves the pointer.", LIFTS, [0; 3], ""),
        choice(DELAY, "Click delay", "", &[], [0, MOST, 1], "ms"),
    ];
    let names = |all: &[(Act, &str)]| all.iter().filter(|d| !matches!(d.0[0], 0 | 0x45)).map(|d| d.1.to_string()).collect();
    let limits = Limits {
        dpi: RANGE, stages: (1..=STAGES as u8).collect(), rates: RATES.iter().rev().copied().collect(), effects: EFFECTS.iter().map(|e| e.1.into()).collect(),
        buttons: BUTTONS.iter().map(|b| b.to_string()).collect(), actions: grouped(names(DOES), names(MEDIA), |n| act(n).is_some()), more, ..Default::default()
    };
    let mut capabilities = vec!["battery", "dpi", "polling", "lighting", "brightness", "speed", "buttons", "more"];
    if profiles > 1 {
        capabilities.push("profiles");
    }
    Device {
        id, model: "Roccat Kone Pro Air".into(), kind: "mouse", connection: if air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false, capabilities, limits, profiles,
        rules: Rules::default(), error: None,
    }
}
/// Those that gave a sensible answer once, and how many profiles are in use there.
static KNOWN: LazyLock<Mutex<BTreeMap<CString, u8>>> = LazyLock::new(Mutex::default);
impl Provider for Air {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d)) {
            let before = KNOWN.lock().unwrap().get(d.path()).copied();
            let ask = || {
                let h = Link { pipe: Wire { device: d.open_device(api).ok()? } }.held().ok()?;
                h.config().ok()?;
                Some((0..PROFILES).filter(|i| h.used(*i)).count() as u8)
            };
            let Some(profiles) = before.or_else(ask) else { continue };
            KNOWN.lock().unwrap().insert(d.path().into(), profiles);
            let (id, air) = (named("roccat", d), d.product_id() == RECEIVER);
            let receiver = air.then(|| d.path().into());
            found.push(Target { device: device(id.clone(), air, profiles, d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        open(t)?.held()?.config()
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

    /// What a real one answered.
    const INFO: [u8; 42] = [
        0x90, 0, 0x26, 0, 0, 4, 0x20, 0, 0x92, 0x2c, 1, 0, 0, 1, 0, 0, 0x0c, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0x86, 0x0f, 0, 0, 4, 0x13, 0, 0, 1, 4, 0, 0, 1, 2, 0, 2,
    ];
    const LIGHT: [u8; 11] = [6, 100, 100, 0x46, 4, 0, 255, 0, 0, 255, 100];
    const WHAT: [u8; 16] = [0x40, 0x40, 0x40, 0x40, 0x45, 0x46, 0x40, 0x40, 0x40, 0x40, 0x40, 0, 0, 0, 0x40, 0x40];
    const KEYS: [u8; 24] = [0, 1, 0, 0, 2, 0, 0, 3, 0, 1, 0, 0x34, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 8, 0];
    #[derive(Clone, Copy, PartialEq)]
    enum Mood {
        Fine,
        Sleeping,
        Silent,
        Mad,
    }
    struct Fake {
        all: RefCell<Vec<Held>>,
        table: Cell<[[u8; 5]; 5]>,
        active: Cell<usize>,
        /// Where the parts go.
        named: Cell<usize>,
        told: RefCell<Vec<[u8; 2]>>,
        out: RefCell<VecDeque<Vec<u8>>>,
        mood: Cell<Mood>,
        /// It drops the next one.
        deaf: Cell<bool>,
        info: Cell<[u8; 42]>,
    }
    fn fake() -> Link<Fake> {
        let mut main = [0; 20];
        main[..19].copy_from_slice(&INFO[10..29]);
        main[19] = INFO[41];
        let mut what = [0; 28];
        what[..16].copy_from_slice(&WHAT);
        let mut table = [[1, 100, 0, 0, 0]; 5];
        (table[3], table[4]) = ([0; 5], [0, 100, 0xf6, 255, 0x39]);
        let all = (1..=5).map(|p| { let mut main = main; main[0] = p; Held { table, main, light: LIGHT, what, keys: KEYS } }).collect::<Vec<_>>();
        Link {
            pipe: Fake {
                all: all.into(), table: table.into(), active: 0.into(), named: 4.into(), told: vec![].into(), out: VecDeque::new().into(), mood: Mood::Fine.into(), deaf: false.into(), info: INFO.into(),
            },
        }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8; 64]) -> Result<()> {
            if self.deaf.take() || self.mood.get() == Mood::Silent {
                return Ok(());
            }
            let say = |what: &[u8]| {
                let mut a = vec![b[0], b[1], what.len() as u8, 0];
                a.extend(what);
                a.resize(64, 0);
                self.out.borrow_mut().extend([[&[0x90, 7, 4, 0, 0x46, 0, 0, 6][..], &[0; 56]].concat(), a]);
            };
            let mut all = self.all.borrow_mut();
            let (n, data) = (usize::from(b[2]), &b[4..]);
            if self.mood.get() == Mood::Mad {
                say(&[0xa5; 38]);
            } else if self.mood.get() == Mood::Sleeping {
                say(if b[1] == 0 { &[0; 0x39] } else { &[0xec, 0xfa, 0x0d] });
            } else if b[0] == 0x90 {
                let h = &all[self.active.get()];
                match b[1] {
                    0 if n == 0 => say(&[0xec, 0xfa, 3]),
                    0 => {
                        assert_eq!(data[..4], [0x18, 0x25, 0x51, 0x32]);
                        let mut a = self.info.get();
                        a[10..29].copy_from_slice(&h.main[..19]);
                        a[41] = h.main[19];
                        say(&a[4..]);
                    }
                    1 => say(&h.light),
                    2 => say(&h.what),
                    4 => say(&h.keys),
                    10 => say(&[0, 0x32, 0, 0, 0xe4, 0x0a, 0x36][..4]),
                    0x11 => say(&self.table.get().concat()),
                    n => panic!("{n:02x} is not asked"),
                }
                if b[1] == 10 {
                    self.out.borrow_mut().back_mut().unwrap()[8..11].copy_from_slice(&[0xe4, 0x0a, 0x36]);
                }
            } else {
                self.told.borrow_mut().push([b[1], b[3]]);
                match (b[1], b[3], n) {
                    (3, 0, 1) => self.active.set(usize::from(data[0]) - 1),
                    (0x11, 0, 6) => assert_eq!(data[1..6], self.table.get()[usize::from(data[0]) - 1]),
                    (0x50, 0, 20) => {
                        assert_eq!(data[16] & 0x80, 0);
                        self.named.set(usize::from(data[0]) - 1);
                        all[self.named.get()].main.copy_from_slice(&data[..20]);
                    }
                    (0x50, 1, 11) => all[self.named.get()].light.copy_from_slice(&data[..11]),
                    (0x50, 2, 28) => all[self.named.get()].what.copy_from_slice(&data[..28]),
                    (0x50, 3, 24) => all[self.named.get()].keys.copy_from_slice(&data[..24]),
                    other => panic!("{other:02x?} must never be sent"),
                }
                say(&[0xec, 0xac]);
                self.deaf.set(true);
            }
            Ok(())
        }
        fn get(&self, _: i32) -> Result<Option<Vec<u8>>> {
            Ok(self.out.borrow_mut().pop_front())
        }
        fn wait(&self, _: u64) {}
    }
    fn read(link: &Link<Fake>) -> Config {
        link.held().unwrap().config().unwrap()
    }

    #[test]
    fn it_is_read() {
        let link = fake();
        let c = read(&link);
        assert_eq!(c.mouse, Some(Mouse { dpi: vec![600], active: 1, polling: 1000, lift: 0, snapping: false }));
        assert_eq!(c.light, Some(Light { effect: "Wave".into(), color: [0, 255, 0], speed: 0, brightness: 70, keys: vec![] }));
        assert_eq!((c.more[SNAP], c.more[LIFT], c.more[DELAY], link.battery()), (0, 1, 2, Ok((Some(54), false))));
        let does = ["Left click", "Right click", "Middle click", "'", "Easy-Shift", "Next profile", "Scroll up", "Scroll down"];
        assert_eq!(BUTTONS.map(|b| &c.bindings[b][..]), does);
        assert!(link.pipe.told.borrow().is_empty());
        let d = device("x".into(), true, 3, 1);
        assert!(d.limits.actions.iter().flat_map(|a| &a.1).all(|n| does_as(n)) && d.limits.more.len() == c.more.len());
        // After a reset, and with its maker's program drawing.
        let mut all = link.pipe.all.borrow_mut();
        (all[0].what, all[0].keys, all[0].light[0]) = ([255; 28], [255; 24], 9);
        drop(all);
        let c = read(&link);
        assert_eq!((BUTTONS.map(|b| &c.bindings[b][..]), &c.light.unwrap().effect[..]), (DEFAULTS, UNCHANGED));
    }
    fn does_as(name: &str) -> bool {
        act(name).is_some_and(|a| does(a, 0) == name)
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        let link = fake();
        let first = link.pipe.all.borrow().clone();
        let step = |change: &dyn Fn(&mut Config), parts: &[u8]| {
            let old = read(&link);
            let mut new = old.clone();
            change(&mut new);
            link.pipe.told.borrow_mut().clear();
            link.apply(&old, &new).unwrap_or_else(|e| panic!("{e} {new:?}"));
            let all: Vec<[u8; 2]> = if parts.is_empty() { vec![] } else { [[0x11, 0]].into_iter().chain(parts.iter().map(|p| [0x50, *p])).collect() };
            assert_eq!(*link.pipe.told.borrow(), all);
            link.verify(&old, &new).unwrap();
        };
        let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
        let light = |c: &mut Config, change: &dyn Fn(&mut Light)| change(c.light.as_mut().unwrap());
        step(&|_| {}, &[]);
        step(&|c| mouse(c, &|m| m.dpi = vec![800]), &[0]);
        assert_eq!(link.held().unwrap().dpi(), [0, 800, 0, 0, 0]);
        step(&|c| mouse(c, &|m| (m.dpi, m.active, m.polling) = (vec![50, 1600, 19000], 3, 250)), &[0]);
        for (k, v) in [(SNAP, 1), (LIFT, 0), (DELAY, 10)] {
            step(&|c| { c.more.insert(k.into(), v); }, &[0]);
        }
        for e in EFFECTS {
            step(&|c| light(c, &|l| l.effect = e.1.into()), &[0, 1]);
        }
        step(&|c| light(c, &|l| (l.color, l.speed, l.brightness) = ([1, 2, 3], 2, 40)), &[0, 1]);
        assert_eq!(link.held().unwrap().light, [8, 100, 100, 40, 10, 1, 2, 3, 1, 2, 3]);
        step(&|c| { c.bindings.insert("Back button".into(), "Ctrl+C".into()); }, &[0, 3]);
        step(&|c| { c.bindings.insert("Back button".into(), "Nothing".into()); }, &[0, 2, 3]);
        step(&|c| { c.bindings.insert(LAST.into(), "DPI switch".into()); }, &[0, 2]);
        step(&|c| { c.bindings.insert("Wheel up".into(), "Volume up".into()); }, &[0, 3]);
        step(&|c| { c.bindings.insert("Left button".into(), "Right click".into()); c.bindings.insert("Right button".into(), "Left click".into()); }, &[0, 3]);
        // The second layer is as it was.
        assert_eq!(link.held().unwrap().what[8..], first[0].what[8..]);
        // Coming from what another program draws, everything is written.
        link.pipe.all.borrow_mut()[0].light = [9, 100, 100, 7, 7, 7, 7, 7, 7, 7, 7];
        step(&|c| light(c, &|l| l.effect = "Static".into()), &[0, 1]);
        assert_eq!(link.held().unwrap().light, [1, 100, 100, 100, 6, 255, 255, 255, 255, 255, 255]);
        let old = read(&link);
        let new = Config { profile: 2, ..old.clone() };
        link.pipe.told.borrow_mut().clear();
        link.apply(&old, &new).unwrap();
        link.verify(&old, &new).unwrap();
        assert_eq!(*link.pipe.told.borrow(), [[3, 0]]);
        assert!(link.pipe.all.borrow()[1..] == first[1..]);
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        let link = fake();
        let old = read(&link);
        let with = |change: &dyn Fn(&mut Config)| { let mut c = old.clone(); change(&mut c); c };
        let mouse = |change: &dyn Fn(&mut Mouse)| with(&|c| change(c.mouse.as_mut().unwrap()));
        let light = |change: &dyn Fn(&mut Light)| with(&|c| change(c.light.as_mut().unwrap()));
        let bind = |b: &str, v: &str| with(&|c| { c.bindings.insert(b.into(), v.into()); });
        let more = |k: &str, v: i32| with(&|c| { c.more.insert(k.into(), v); });
        let bad = [
            mouse(&|m| m.dpi = vec![]), mouse(&|m| m.dpi = vec![800; 6]), mouse(&|m| m.active = 2), mouse(&|m| m.active = 0), mouse(&|m| m.dpi[0] = 19050), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 801),
            mouse(&|m| m.polling = 8000), mouse(&|m| m.lift = 1), light(&|l| l.effect = "Party".into()), light(&|l| l.effect = UNCHANGED.into()), light(&|l| l.speed = 3), light(&|l| l.brightness = 101),
            with(&|c| c.light = None), with(&|c| c.mouse = None), with(&|c| c.sleep = 5), more("party", 1), more(SNAP, 2), more(LIFT, 2), more(LIFT, -1), more(DELAY, 11), bind("Left button", "Nothing"),
            bind(LAST, "Volume up"), bind("Wheel up", "Easy-Shift"), bind("Middle button", "Dance"), bind("Fifth", "F1"), with(&|c| c.profile = 3), with(&|c| c.profile = 200),
            with(&|c| (c.profile, c.mouse.as_mut().unwrap().polling) = (1, 125)),
        ];
        bad.iter().for_each(|b| assert!(link.apply(&old, b).is_err(), "{b:?}"));
        let good = mouse(&|m| m.polling = 125);
        assert!(link.apply(&good, &old).is_err() && link.verify(&old, &good).is_err());
        for (mood, says) in [(Mood::Sleeping, OFFLINE), (Mood::Silent, OFFLINE), (Mood::Mad, STRANGE)] {
            link.pipe.mood.set(mood);
            assert_eq!(link.held().unwrap_err(), says);
            assert!(link.apply(&old, &good).is_err() && link.battery().is_err());
        }
        assert!(link.pipe.told.borrow().is_empty());
    }
}
