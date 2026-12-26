//! Incott mice: Ghero, G23, G24, G23 V2, Zero 29, Zero 39 and their Pro models.
//!
//! They are asked for one value after the other, and told one by one. Found out by IncottHIDApp (MIT),
//! IncottHub and OpenMouse, who tried reading and writing on real ones.
use super::*;
use compx::SWITCH;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Incott;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const REFUSED: &str = "The mouse did not take it. Try again.";
const PIXART: u16 = 0x093a;
const RECEIVER: u16 = 0x522c;
const CABLE: u16 = 0x622c;
const REPORT: u8 = 9;
const STAGES: usize = 6;
/// As it counts them. Those from 2000 on need the receiver.
const RATES: [u16; 7] = [1000, 500, 250, 125, 8000, 4000, 2000];
/// To ask instead of to tell.
const ASK: u8 = 0x80;
const POLLING: u8 = 1;
const DPI: u8 = 2;
const CYCLE: u8 = 3;
const SENSOR: u8 = 4;
const TIMING: u8 = 5;
const BUTTON: u8 = 6;
const LAMP: u8 = 8;
const WHO: u8 = 15;

/// One more value: what it is called, where it is, and what its numbers mean.
struct Extra {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    what: u8,
    part: u8,
    names: &'static [(u16, &'static str)],
}
const ON: &[(u16, &str)] = &[(0, SWITCH[0].1), (1, SWITCH[1].1)];
const DELAY: &str = "debounce";
const LIGHT: &str = "receiver";
const MOST: i32 = 30;
const EXTRAS: [Extra; 8] = [
    Extra { id: "lift", name: "Lift-off distance", note: "How high it still moves the pointer.", what: SENSOR, part: 1, names: &[(2, "0.7 mm"), (0, "1 mm"), (1, "2 mm")] },
    Extra { id: "motion", name: "Motion sync", note: "Reads the sensor in step with the reports.", what: SENSOR, part: 4, names: ON },
    Extra { id: "ripple", name: "Ripple control", note: "Smooths out shaking at high DPI.", what: SENSOR, part: 2, names: ON },
    Extra { id: "snap", name: "Angle snapping", note: "Straightens almost straight lines.", what: SENSOR, part: 3, names: ON },
    Extra { id: "mode", name: "Sensor mode", note: "Faster ones use more battery.", what: SENSOR, part: 5, names: &[(0, "Low power"), (2, "High performance"), (1, "Corded")] },
    Extra { id: DELAY, name: "Click delay", note: "", what: TIMING, part: 1, names: &[] },
    Extra {
        id: "sleep", name: "Sleeps after", note: "", what: TIMING, part: 3,
        names: &[(10, "10 s"), (30, "30 s"), (60, "1 min"), (120, "2 min"), (300, "5 min"), (600, "10 min"), (900, "15 min")],
    },
    Extra { id: LIGHT, name: "Receiver light", note: "What it shows.", what: LAMP, part: 0, names: &[(0, "Connection and polling"), (1, "Battery"), (2, "Low battery")] },
];
/// The name, and the number it has for it.
const BUTTONS: [(&str, u8); 6] = [("Left button", 0), ("Right button", 1), ("Middle button", 2), ("Back button", 3), ("Forward button", 4), ("DPI button", 5)];
const DOES: &[(u32, &str)] = &[
    (0xf0_0001, CLICKS[0]), (0xf1_0001, CLICKS[1]), (0xf2_0001, CLICKS[2]), (0xf3_0001, CLICKS[3]), (0xf4_0001, CLICKS[4]), (0x3_0007, "DPI switch"), (0x1_0007, "DPI up"), (0x2_0007, "DPI down"), (0, "Nothing"),
];
const MEDIA: &[(u32, &str)] = &[
    (0xcd_0003, "Play / pause"), (0xe2_0003, "Mute"), (0xe9_0003, "Volume up"), (0xea_0003, "Volume down"), (0xb5_0003, "Next track"), (0xb6_0003, "Previous track"), (0x192_0003, "Calculator"),
];
fn act(name: &str) -> Option<u32> {
    let key = || match via::code(name, 0)? {
        c @ 4..=0x73 => Some(u32::from(c) << 8 | 0x80),
        c @ 0x0104..=0x011d => Some(u32::from(c & 0xff) << 16 | 0x100),
        _ => None,
    };
    DOES.iter().chain(MEDIA).find(|d| d.1 == name).map(|d| d.0).or_else(key)
}
fn does(a: u32) -> String {
    let code = if a & 0xff == 0x80 { a >> 8 } else { a >> 16 | 0x100 };
    let key = || u16::try_from(code).ok().map(|c| via::name(c, 0)).filter(|n| act(n) == Some(a));
    DOES.iter().chain(MEDIA).find(|d| d.0 == a).map(|d| d.1.into()).or_else(key).unwrap_or_else(|| format!("Other {a:08X}"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Model {
    name: &'static str,
    /// With the PAW3950, which goes further.
    pro: bool,
    air: bool,
}
impl Model {
    fn of(who: &[u8], air: bool) -> Result<Model> {
        let name = match who[1] {
            _ if who[0] != 1 => return Err(STRANGE.into()),
            1 => "Ghero",
            2 => "G23",
            3 => "G24",
            6 => "Zero 29",
            8 | 14 => "G23 V2",
            9 => "Zero 39",
            _ => "mouse",
        };
        Ok(Model { name, pro: who[3] == 0xf1 || who[4] == 0xf1, air })
    }
    fn range(&self) -> [u32; 3] {
        [50, if self.pro { 45000 } else { 32000 }, 50]
    }
    fn rates(&self) -> Vec<u16> {
        let mut all: Vec<u16> = RATES.into_iter().filter(|r| self.air || *r <= 1000).collect();
        all.sort_unstable();
        all
    }
    fn extras(&self) -> impl Iterator<Item = (usize, &'static Extra, &'static [(u16, &'static str)])> + '_ {
        // The older sensor has no 0.7 mm.
        let names = |e: &'static Extra| if e.id == "lift" && !self.pro { &e.names[1..] } else { e.names };
        EXTRAS.iter().enumerate().filter(|(_, e)| self.air || e.id != LIGHT).map(move |(i, e)| (i, e, names(e)))
    }
    fn config(&self, h: &Held) -> Config {
        let value = |n: Names16, v: u16| if n.is_empty() { v.into() } else { n.iter().position(|n| n.0 == v).map_or(-1, |i| i as i32) };
        Config {
            mouse: Some(Mouse {
                dpi: h.dpi[..usize::from(h.count)].iter().map(|d| (u32::from(*d) + 1) * 50).collect(), active: h.active + 1, polling: RATES.get(usize::from(h.polling)).copied().unwrap_or(0), lift: 0, snapping: false,
            }),
            bindings: BUTTONS.iter().zip(&h.keys).map(|(b, a)| (b.0.to_string(), does(*a))).collect(), more: self.extras().map(|(i, e, n)| (e.id.to_string(), value(n, h.more[i]))).collect(), ..Default::default()
        }
    }
    fn edit(&self, h: &Held, old: &Config, new: &Config) -> Result<Held> {
        keeps_a_click(old, new)?;
        let (Some(a), Some(m)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: old.mouse.clone(), bindings: old.bindings.clone(), more: old.more.clone(), ..new.clone() };
        if same != *old || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) {
            return Err(INVALID.into());
        }
        let ([low, high, step], n) = (self.range(), m.dpi.len());
        let mut ok = (1..=STAGES).contains(&n) && (1..=n).contains(&m.active.into()) && m.lift == a.lift && m.snapping == a.snapping;
        ok &= m.dpi.iter().enumerate().all(|(i, d)| a.dpi.get(i) == Some(d) || (low..=high).contains(d) && d.is_multiple_of(step));
        ok &= m.polling == a.polling || self.rates().contains(&m.polling);
        if !ok {
            return Err(INVALID.into());
        }
        let mut h = h.clone();
        (h.count, h.active) = (n as u8, m.active - 1);
        for (to, d) in h.dpi.iter_mut().zip(&m.dpi) {
            *to = (d / 50 - 1) as u16;
        }
        if m.polling != a.polling {
            h.polling = RATES.iter().position(|r| *r == m.polling).unwrap_or(0) as u8;
        }
        for (i, (name, _)) in BUTTONS.iter().enumerate().filter(|(_, b)| old.bindings.get(b.0) != new.bindings.get(b.0)) {
            h.keys[i] = new.bindings.get(*name).and_then(|v| act(v)).ok_or(INVALID)?;
        }
        for (i, e, names) in self.extras().filter(|(_, e, _)| old.more.get(e.id) != new.more.get(e.id)) {
            let v = *new.more.get(e.id).ok_or(INVALID)?;
            let named = || names.get(usize::try_from(v).ok()?).map(|n| n.0);
            h.more[i] = if names.is_empty() { Some(v).filter(|v| (0..=MOST).contains(v)).map(|v| v as u16) } else { named() }.ok_or(INVALID)?;
        }
        Ok(h)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let more = self.extras().map(|(_, e, n)| Choice {
            id: e.id, name: e.name, note: e.note, names: n.iter().map(|n| n.1).collect(), range: if n.is_empty() { [0, MOST, 1] } else { [0; 3] }, unit: if n.is_empty() { "ms" } else { "" },
        });
        let names = |all: &[(u32, &str)]| all.iter().filter(|d| d.0 > 0).map(|d| d.1.to_string()).collect();
        let limits = Limits {
            dpi: self.range(), stages: (1..=STAGES as u8).collect(), rates: self.rates(), buttons: BUTTONS.iter().map(|b| b.0.into()).collect(),
            actions: grouped(names(DOES), names(MEDIA), |n| act(n).is_some()), more: more.collect(), ..Default::default()
        };
        Device {
            id, model: format!("Incott {}{}", self.name, if self.pro && self.name != "mouse" { " Pro" } else { "" }), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" },
            revision: format!("{revision:04X}"), battery: None, charging: false, capabilities: vec!["battery", "dpi", "polling", "buttons", "more"], limits, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}
type Names16 = &'static [(u16, &'static str)];

/// All it holds, in its own numbers.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    polling: u8,
    count: u8,
    active: u8,
    dpi: [u16; STAGES],
    keys: [u32; 6],
    more: [u16; EXTRAS.len()],
}
/// The way there.
trait Pipe {
    fn put(&self, b: &[u8; 9]) -> Result<()>;
    fn get(&self) -> Result<Vec<u8>>;
    /// What it tells on its own while it is moved: battery first.
    fn heard(&self, ms: i32) -> Option<u8>;
    fn wait(&self, ms: u64);
}
struct Link<P: Pipe> {
    pipe: P,
    air: bool,
}
impl<P: Pipe> Link<P> {
    /// It keeps the last answer until the next is there, so what it is about has to fit.
    fn ask(&self, what: u8, part: Option<u8>) -> Result<Vec<u8>> {
        self.pipe.put(&[REPORT, what | ASK, part.unwrap_or(0), 0, 0, 0, 0, 0, 0])?;
        for _ in 0..40 {
            self.pipe.wait(12);
            let a = self.pipe.get()?;
            if a.len() >= 9 && a[..2] == [REPORT, what | ASK] && part.is_none_or(|p| a[2] == p) {
                return Ok(a[if part.is_some() { 3 } else { 2 }..].to_vec());
            }
        }
        Err(OFFLINE.into())
    }
    fn tell(&self, b: &[u8]) -> Result<()> {
        let mut all = [0; 9];
        all[0] = REPORT;
        all[1..=b.len()].copy_from_slice(b);
        self.pipe.put(&all)?;
        self.pipe.wait(50);
        Ok(())
    }
    fn model(&self) -> Result<Model> {
        Model::of(&self.ask(WHO, None)?, self.air)
    }
    fn held(&self, m: &Model) -> Result<Held> {
        let cycle = self.ask(CYCLE, None)?;
        let mut h = Held { polling: self.ask(POLLING, None)?[0], count: cycle[0], active: cycle[1], dpi: [0; STAGES], keys: [0; 6], more: [0; EXTRAS.len()] };
        for (i, d) in h.dpi.iter_mut().enumerate() {
            let a = self.ask(DPI, Some(i as u8))?;
            *d = u16::from_le_bytes([a[0], a[1]]);
        }
        for (a, b) in h.keys.iter_mut().zip(BUTTONS) {
            *a = u32::from_le_bytes(*self.ask(BUTTON, Some(b.1))?.first_chunk().ok_or(STRANGE)?);
        }
        for (i, e, _) in m.extras() {
            let a = self.ask(e.what, (e.part > 0).then_some(e.part))?;
            // Only the time to sleep needs two bytes, and only there the second one belongs to it.
            h.more[i] = u16::from_le_bytes([a[0], if e.id == "sleep" { a[1] } else { 0 }]);
        }
        let fine = (1..=STAGES as u8).contains(&h.count) && h.active < h.count && h.dpi.iter().all(|d| *d < 900);
        if fine { Ok(h) } else { Err(STRANGE.into()) }
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let m = self.model()?;
        let now = self.held(&m)?;
        if m.config(&now) != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let to = m.edit(&now, old, new)?;
        for (i, d) in to.dpi.iter().enumerate().filter(|(i, d)| now.dpi[*i] != **d) {
            let [low, high] = d.to_le_bytes();
            self.tell(&[DPI, i as u8, low, high])?;
        }
        if (to.count, to.active) != (now.count, now.active) {
            self.tell(&[CYCLE, to.count, to.active])?;
        }
        if to.polling != now.polling {
            self.tell(&[POLLING, to.polling])?;
        }
        for (i, a) in to.keys.iter().enumerate().filter(|(i, a)| now.keys[*i] != **a) {
            self.tell(&[&[BUTTON, BUTTONS[i].1][..], &a.to_le_bytes()].concat())?;
        }
        for (e, v) in EXTRAS.iter().zip(to.more).enumerate().filter(|(i, (_, v))| now.more[*i] != *v).map(|e| e.1) {
            let [low, high] = v.to_le_bytes();
            self.tell(&if e.part == 0 { [e.what, low, 0, 0] } else { [e.what, e.part, low, high] })?;
        }
        if self.held(&m)? == to { Ok(()) } else { Err(REFUSED.into()) }
    }
    fn verify(&self, new: &Config) -> Result<()> {
        let m = self.model()?;
        if m.config(&self.held(&m)?) == *new { Ok(()) } else { Err("It holds something else than what was saved. Try again.".into()) }
    }
    /// It only tells while it is moved.
    fn battery(&self, ms: i32) -> Option<(u8, bool)> {
        let v = std::iter::from_fn(|| self.pipe.heard(ms)).take(16).last()?;
        let charging = v > 100;
        Some((if charging { v.checked_sub(128)? } else { v }, charging)).filter(|v| (1..=100).contains(&v.0))
    }
}

struct Wire {
    device: HidDevice,
}
impl Pipe for Wire {
    fn put(&self, b: &[u8; 9]) -> Result<()> {
        self.device.send_feature_report(b).map_err(|_| OFFLINE.into())
    }
    fn get(&self) -> Result<Vec<u8>> {
        let mut b = vec![0; 256];
        b[0] = REPORT;
        self.device.get_feature_report(&mut b).map_err(|_| OFFLINE)?;
        Ok(b)
    }
    fn heard(&self, ms: i32) -> Option<u8> {
        let mut b = [0; 65];
        let n = self.device.read_timeout(&mut b, ms).ok()?;
        (n >= 3 && b[0] == REPORT).then_some(b[1])
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> bool {
    d.vendor_id() == PIXART && matches!(d.product_id(), RECEIVER | CABLE) && d.usage_page() == 0xff05 && reports(d).contains(&REPORT)
}
/// A receiver is there even when its mouse is not.
pub(super) fn ours(d: &DeviceInfo) -> bool {
    d.product_id() == RECEIVER && part(d)
}
fn link(api: &HidApi, d: &DeviceInfo) -> Result<Link<Wire>> {
    Ok(Link { pipe: Wire { device: d.open_device(api).map_err(|_| BUSY)? }, air: d.product_id() == RECEIVER })
}
fn open(t: &Target) -> Result<Link<Wire>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| part(d) && d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    link(&api, d)
}
/// Those that gave a sensible answer once, and the battery they told last.
static KNOWN: LazyLock<Mutex<BTreeMap<CString, Model>>> = LazyLock::new(Mutex::default);
static LEVELS: LazyLock<Mutex<BTreeMap<CString, (u8, bool)>>> = LazyLock::new(Mutex::default);
fn listen(t: &Target, link: &Link<Wire>, ms: i32) {
    if let Some(level) = link.battery(ms) {
        LEVELS.lock().unwrap().insert(t.path.clone(), level);
    }
}
impl Provider for Incott {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d)) {
            let before = KNOWN.lock().unwrap().get(d.path()).copied();
            // By cable there is a second one that looks the same and never answers.
            let ask = || link(api, d).and_then(|l| { let m = l.model()?; l.held(&m).map(|_| m) }).ok();
            let Some(m) = before.or_else(ask) else { continue };
            KNOWN.lock().unwrap().insert(d.path().into(), m);
            let id = named("incott", d);
            let receiver = m.air.then(|| d.path().into());
            found.push(Target { device: m.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        LEVELS.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let link = open(t)?;
        link.model()?;
        listen(t, &link, 150);
        Ok(LEVELS.lock().unwrap().get(&t.path).map_or((None, false), |l| (Some(l.0), l.1)))
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = open(t)?;
        let m = link.model()?;
        let config = m.config(&link.held(&m)?);
        listen(t, &link, 0);
        Ok(config)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        open(t)?.verify(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// What real ones say they are: with the receiver, and by cable.
    const G23: [u8; 7] = [1, 14, 2, 0xf0, 0xf1, 0, 255];
    const WIRED: [u8; 7] = [1, 14, 0, 0xf1, 0, 0, 0];
    #[derive(Clone, Copy, PartialEq)]
    enum Mood {
        Fine,
        Silent,
        Mad,
        Stubborn,
    }
    struct Fake {
        who: [u8; 7],
        /// By what it is about and which part.
        holds: RefCell<BTreeMap<[u8; 2], [u8; 4]>>,
        last: RefCell<Vec<u8>>,
        before: RefCell<Vec<u8>>,
        /// How often the old answer is still there.
        late: Cell<u8>,
        told: RefCell<Vec<[u8; 2]>>,
        heard: RefCell<Vec<u8>>,
        mood: Cell<Mood>,
    }
    fn fake(who: [u8; 7], air: bool) -> Link<Fake> {
        // As it was read from a real one.
        let mut holds: BTreeMap<[u8; 2], [u8; 4]> = [7u8, 15, 31, 47, 63, 127].iter().enumerate().map(|(i, d)| ([DPI, i as u8], [*d, 0, 0, 0])).collect();
        holds.extend([([CYCLE, 0], [6, 1, 0, 0]), ([POLLING, 0], [0; 4]), ([LAMP, 0], [0; 4]), ([SENSOR, 1], [0; 4]), ([SENSOR, 2], [0, 0, 15, 15]), ([SENSOR, 3], [0, 0, 15, 15])]);
        holds.extend([([SENSOR, 4], [1, 0, 0, 0]), ([SENSOR, 5], [2, 0, 0, 0]), ([TIMING, 1], [4, 0, 15, 15]), ([TIMING, 3], [60, 0, 15, 15])]);
        holds.extend((0..5).map(|i| ([BUTTON, i], [1, 0, 0xf0 + i, 0])).chain([([BUTTON, 5], [7, 0, 3, 0])]));
        Link { pipe: Fake { who, holds: holds.into(), last: vec![9, 0x89, 0, 0, 0, 0, 0, 0, 0x5a].into(), before: vec![].into(), late: 0.into(), told: vec![].into(), heard: vec![].into(), mood: Mood::Fine.into() }, air }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8; 9]) -> Result<()> {
            assert_eq!(b[0], REPORT);
            let whole = |what| matches!(what, CYCLE | POLLING | LAMP);
            if self.mood.get() == Mood::Silent {
                return Ok(());
            }
            if b[1] & ASK > 0 {
                let what = b[1] & !ASK;
                let mut a = vec![REPORT, b[1]];
                match what {
                    WHO => a.extend(self.who),
                    _ => {
                        if !whole(what) {
                            a.push(b[2]);
                        }
                        a.extend(self.holds.borrow().get(&[what, if whole(what) { 0 } else { b[2] }]).unwrap_or_else(|| panic!("{b:02x?} is not there")));
                    }
                }
                if self.mood.get() == Mood::Mad {
                    a[if whole(what) || what == WHO { 2 } else { 3 }..].fill(0xa5);
                }
                a.resize(64, 0);
                *self.before.borrow_mut() = self.last.replace(a);
                self.late.set(2);
                return Ok(());
            }
            let (key, value) = if whole(b[1]) { ([b[1], 0], [b[2], b[3], 0, 0]) } else { ([b[1], b[2]], [b[3], b[4], b[5], b[6]]) };
            self.told.borrow_mut().push(key);
            if self.mood.get() != Mood::Stubborn {
                *self.holds.borrow_mut().get_mut(&key).unwrap_or_else(|| panic!("{b:02x?} is not there")) = value;
            }
            Ok(())
        }
        fn get(&self) -> Result<Vec<u8>> {
            if self.late.get() > 0 {
                self.late.set(self.late.get() - 1);
                return Ok(self.before.borrow().clone());
            }
            Ok(self.last.borrow().clone())
        }
        fn heard(&self, _: i32) -> Option<u8> {
            self.heard.borrow_mut().pop()
        }
        fn wait(&self, _: u64) {}
    }
    fn read(link: &Link<Fake>) -> Config {
        let m = link.model().unwrap();
        m.config(&link.held(&m).unwrap())
    }

    #[test]
    fn every_one_is_read() {
        for (who, air, name, most) in [(G23, true, "Incott G23 V2 Pro", 45000), (WIRED, false, "Incott G23 V2 Pro", 45000), ([1, 2, 0, 0, 0, 0, 0], true, "Incott G23", 32000), ([1, 77, 0, 0xf1, 0, 0, 0], false, "Incott mouse", 45000)] {
            let link = fake(who, air);
            let (d, c) = (link.model().unwrap().device("x".into(), 1), read(&link));
            assert_eq!((&d.model[..], d.limits.dpi[1], d.limits.rates.last()), (name, most, Some(if air { &8000 } else { &1000 })));
            assert_eq!(c.mouse, Some(Mouse { dpi: vec![400, 800, 1600, 2400, 3200, 6400], active: 2, polling: 1000, lift: 0, snapping: false }));
            assert_eq!(c.bindings.values().collect::<Vec<_>>(), ["Back", "DPI switch", "Forward", "Left click", "Middle click", "Right click"]);
            assert_eq!(d.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert_eq!((c.more["sleep"], c.more[DELAY], c.more["mode"], c.more["lift"]), (2, 4, 1, if most > 32000 { 1 } else { 0 }));
            assert!(d.limits.actions.iter().flat_map(|a| &a.1).all(|n| act(n).is_some_and(|a| does(a) == *n)));
            assert!(link.pipe.told.borrow().is_empty());
        }
        assert_eq!((act("F5"), act("Ctrl+C"), does(0x0218_f00a)), (Some(0x3e80), Some(0x06_0100), "Other 0218F00A".into()));
        let link = fake(G23, true);
        assert_eq!(link.battery(0), None);
        for (said, is) in [(vec![60, 97], Some((60, false))), (vec![188], Some((60, true))), (vec![120], None), (vec![0], None)] {
            *link.pipe.heard.borrow_mut() = said;
            assert_eq!(link.battery(0), is);
        }
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for (who, air) in [(G23, true), (WIRED, false)] {
            let link = fake(who, air);
            let step = |change: &dyn Fn(&mut Config), told: &[[u8; 2]]| {
                let old = read(&link);
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap_or_else(|e| panic!("{e} {new:?}"));
                assert_eq!(*link.pipe.told.borrow(), told);
                link.verify(&new).unwrap();
            };
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            step(&|_| {}, &[]);
            step(&|c| mouse(c, &|m| m.dpi[2] = 25000), &[[DPI, 2]]);
            assert_eq!(link.pipe.holds.borrow()[&[DPI, 2]], [0xf3, 1, 0, 0]);
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![50, 800, 45000], 3)), &[[DPI, 0], [DPI, 2], [CYCLE, 0]]);
            step(&|c| mouse(c, &|m| m.polling = 500), &[[POLLING, 0]]);
            step(&|c| { c.bindings.insert("Back button".into(), "Ctrl+C".into()); }, &[[BUTTON, 3]]);
            step(&|c| { c.bindings.insert("DPI button".into(), "Mute".into()); }, &[[BUTTON, 5]]);
            for (_, e, names) in link.model().unwrap().extras() {
                for v in 0..if names.is_empty() { MOST + 1 } else { names.len() as i32 } {
                    let same = read(&link).more[e.id] == v;
                    step(&|c| { c.more.insert(e.id.into(), v); }, if same { &[] } else { std::slice::from_ref(&[e.what, e.part]).to_vec().leak() });
                }
            }
            assert_eq!(link.pipe.holds.borrow()[&[TIMING, 3]][..2], [0x84, 3]);
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        let link = fake(WIRED, false);
        let old = read(&link);
        let with = |change: &dyn Fn(&mut Config)| { let mut c = old.clone(); change(&mut c); c };
        let mouse = |change: &dyn Fn(&mut Mouse)| with(&|c| change(c.mouse.as_mut().unwrap()));
        let more = |k: &str, v: i32| with(&|c| { c.more.insert(k.into(), v); });
        let bind = |b: &str, v: &str| with(&|c| { c.bindings.insert(b.into(), v.into()); });
        let bad = [
            mouse(&|m| m.dpi = vec![]), mouse(&|m| m.dpi = vec![800; 7]), mouse(&|m| m.active = 7), mouse(&|m| m.active = 0), mouse(&|m| m.dpi[0] = 45050), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 801),
            mouse(&|m| m.polling = 8000), mouse(&|m| m.lift = 1), with(&|c| c.mouse = None), with(&|c| c.sleep = 5), with(&|c| c.profile = 1), more("party", 1), more(LIGHT, 1), more("snap", 2), more("lift", -1),
            more(DELAY, 31), bind("Left button", "Nothing"), bind("Middle button", "Dance"), bind("Fifth", "F1"),
        ];
        bad.iter().for_each(|b| assert!(link.apply(&old, b).is_err(), "{b:?}"));
        let good = mouse(&|m| m.polling = 125);
        assert!(link.apply(&good, &old).is_err() && link.verify(&good).is_err());
        for (mood, says) in [(Mood::Silent, OFFLINE), (Mood::Mad, STRANGE)] {
            link.pipe.mood.set(mood);
            assert_eq!(link.model().unwrap_err(), says);
            assert!(link.held(&Model { name: "", pro: true, air: false }).is_err() && link.apply(&old, &good).is_err());
        }
        assert!(link.pipe.told.borrow().is_empty());
        link.pipe.mood.set(Mood::Stubborn);
        link.pipe.last.borrow_mut().clear();
        assert_eq!(link.apply(&old, &good).unwrap_err(), REFUSED);
    }
}
