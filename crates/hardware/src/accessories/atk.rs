//! The newest mice of ATK and VXE. Unlike the ones before, they are asked for each setting by name.
//!
//! The facts come from atkctl (MIT), which was tried on a real one, and the notes of OpenMouse.
//! Neither knows how the buttons are kept, so those are not offered.
use super::*;
use compx::{ELEVEN, LOW_HIGH, Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Atk;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";

/// What it is asked or told, and how long that is. It refuses any other length.
type Ask = (u8, u8);
const RATE: Ask = (0x01, 1);
const STAGE: Ask = (0x02, 10);
const LIFT: Ask = (0x03, 2);
const BATTERY: Ask = (0x07, 1);
const SETTINGS: Ask = (0x09, 17);
const SNAP: Ask = (0x0b, 1);
const RIPPLE: Ask = (0x0c, 1);
const SYNC: Ask = (0x0d, 1);
const CHARGING: Ask = (0x0f, 1);
const SLEEP: Ask = (0x15, 2);
const DEBOUNCE: Ask = (0x16, 1);
const MEMORY: Ask = (0x17, 13);
const KIND: Ask = (0x1a, 1);
const WHO: Ask = (0x4a, 6);
const LINKED: Ask = (0x81, 1);
const GUEST: Ask = (0x89, 6);

/// By its code.
const POLLING: [u16; 7] = [1000, 500, 250, 125, 8000, 4000, 2000];
/// Whether it is a receiver, and how often it can report.
const KINDS: [(bool, u16); 8] = [(true, 1000), (true, 4000), (false, 1000), (false, 8000), (true, 2000), (true, 8000), (false, 2000), (false, 4000)];
const NAPS: [(u16, &str); 6] = [(30, "30 s"), (60, "1 min"), (120, "2 min"), (300, "5 min"), (600, "10 min"), (1800, "30 min")];
const DELAY: [i32; 3] = [1, 15, 1];

/// The lowest, the highest and one step. Above a number it only knows whole hundreds.
struct Sensor { dpi: [u32; 3], coarse: u32, lift: Names }
fn sensor(name: &str) -> Option<Sensor> {
    let (least, most, step, coarse, lift): (_, _, _, _, Names) = match name {
        "3950U" => (50, 42_000, 50, 30_000, ELEVEN),
        "3955" => (50, 50_000, 50, 40_000, ELEVEN),
        "3950" => (50, 36_000, 50, u32::MAX, &[]),
        "3395" => (100, 30_000, 50, u32::MAX, &[]),
        "26K" => (50, 26_000, 50, 10_000, &[]),
        "3395SE" => (200, 18_000, 50, u32::MAX, LOW_HIGH),
        "3315" => (200, 16_000, 100, u32::MAX, &[]),
        "3311" => (200, 15_000, 100, u32::MAX, &[]),
        _ => return None,
    };
    Some(Sensor { dpi: [least, most, step], coarse, lift })
}
impl Sensor {
    fn near(&self, dpi: u32) -> u32 {
        if dpi > self.coarse { (dpi + 50) / 100 * 100 } else { dpi }
    }
}
fn library(who: [u8; 2]) -> Option<(&'static str, Sensor)> {
    let key = format!("{} {} ", who[0], who[1]);
    let (kind, name) = include_str!("../../data/atk.txt").lines().find_map(|l| l.strip_prefix(&key))?.split_once(' ')?;
    Some((name, sensor(kind)?))
}

#[derive(Clone)]
struct Model {
    name: String,
    who: [u8; 2],
    /// Behind a receiver.
    air: bool,
    rate: u16,
    dpi: bool,
}
struct Link<P> {
    pipe: P,
    model: Model,
}
trait Pipe {
    fn send(&self, b: &[u8; 64]) -> Result<()>;
    /// The next one that comes in, if there is any in time.
    fn next(&self, until: Instant) -> Option<Vec<u8>>;
}

/// Eight stages, each across, down and its colour. The unused ones are zero.
#[derive(Clone, PartialEq, Debug)]
struct Sheet {
    set: Vec<u8>,
    active: u8,
    stages: Vec<[u8; 8]>,
}
fn across(s: &[u8; 8]) -> u32 {
    u16::from_le_bytes([s[0], s[1]]).into()
}

fn question((what, size): Ask, air: bool, data: &[u8]) -> [u8; 64] {
    // As its own program says it, which follows no rule.
    let long = match what {
        0x07 | 0x0f | 0x1a => 2,
        0x15 => 5,
        0x17 => 10,
        0x01 | 0x0b | 0x0c | 0x0d | 0x16 | 0x81 => 3,
        _ => size + 2,
    };
    let mut b = [0; 64];
    b[0] = 8;
    b[2..8].copy_from_slice(&[0x72, long, 0, air as u8, what, size]);
    b[8..8 + data.len()].copy_from_slice(data);
    b[1] = b[2..].iter().fold(0, |s, b| s.wrapping_add(*b));
    b
}
impl<P: Pipe> Link<P> {
    fn say(&self, what: Ask, air: bool, data: &[u8]) -> Result<Vec<u8>> {
        for _ in 0..3 {
            self.pipe.send(&question(what, air, data))?;
            let until = Instant::now() + Duration::from_millis(500);
            while let Some(b) = self.pipe.next(until) {
                // Its answers have no sum, and it also tells on its own when a button changed something.
                if b.len() < 24 || b[0] != 8 || b[1] != 0x72 || b[5] != what.0 {
                    continue;
                }
                if b[2] == 0xff {
                    return Err(INVALID.into());
                }
                // Part of the memory comes with its place, so a late answer is noticed.
                if what != MEMORY || b[7..10] == *data {
                    return Ok(b[7..24].to_vec());
                }
            }
        }
        Err(OFFLINE.into())
    }
    fn ask(&self, what: Ask, data: &[u8]) -> Result<Vec<u8>> {
        self.say(what, self.model.air, data)
    }
    fn who(&self) -> Result<[u8; 2]> {
        let b = self.ask(WHO, &[0]).or_else(|e| if self.model.air { self.say(GUEST, false, &[0]) } else { Err(e) })?;
        // The model has room for more than there are.
        if b[3..6] == [0; 3] { Ok([b[1], b[2]]) } else { Err(STRANGE.into()) }
    }
    fn know(pipe: P) -> Result<Self> {
        let mut link = Link { pipe, model: Model { name: "ATK mouse".into(), who: [0; 2], air: false, rate: 0, dpi: false } };
        let kind = link.say(KIND, false, &[])?[0];
        (link.model.air, link.model.rate) = *KINDS.get(kind as usize).ok_or(STRANGE)?;
        link.awake()?;
        link.model.who = link.who()?;
        if let Some((name, _)) = library(link.model.who) {
            (link.model.name, link.model.dpi) = (name.into(), true);
        }
        let sheet = link.sheet()?;
        if link.model.config(&sheet).is_err() {
            link.model.dpi = false;
            link.model.config(&sheet)?;
        }
        Ok(link)
    }
    fn awake(&self) -> Result<()> {
        if self.model.air && self.say(LINKED, false, &[])?[0] != 1 { Err(OFFLINE.into()) } else { Ok(()) }
    }

    fn sheet(&self) -> Result<Sheet> {
        let set = self.ask(SETTINGS, &[])?[..12].to_vec();
        let mut table = vec![];
        if self.model.dpi {
            for part in 0..7u8 {
                table.extend(&self.ask(MEMORY, &[1 + 10 * part, 0, 10])?[3..13]);
            }
        }
        let stages = table.get(2..66).unwrap_or(&[]).chunks(8).map(|c| c.try_into().unwrap()).take_while(|s| across(s) > 0).collect();
        Ok(Sheet { set, active: table.first().copied().unwrap_or(0), stages })
    }
    fn read(&self) -> Result<Config> {
        self.model.config(&self.sheet()?)
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        self.model.check(old, new)?;
        if old == new {
            return Ok(());
        }
        let sheet = self.sheet()?;
        if self.model.config(&sheet)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        self.model.edit(&sheet, old, new)?.iter().try_for_each(|(what, data)| self.ask(*what, data).map(|_| ()))
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        self.awake()?;
        let level = self.ask(BATTERY, &[])?[0];
        Ok((Some(level).filter(|l| *l <= 100), self.ask(CHARGING, &[])?[0] == 1))
    }
}

const FLAGS: [(usize, &str, &str, &str, Ask); 3] = [
    (6, "motion", "Motion sync", "Measures in step with its reports.", SYNC),
    (7, "snap", "Angle snapping", "Straightens lines that are almost straight.", SNAP),
    (8, "ripple", "Ripple control", "Smooths small waves at a high DPI.", RIPPLE),
];
impl Model {
    fn sensor(&self) -> Option<Sensor> {
        library(self.who).filter(|_| self.dpi).map(|l| l.1)
    }
    fn lift(&self) -> Names {
        self.sensor().map_or(&[], |s| s.lift)
    }
    fn config(&self, s: &Sheet) -> Result<Config> {
        let b = &s.set;
        let polling = *POLLING.get(b[2] as usize).ok_or(STRANGE)?;
        if b[6..9].iter().any(|f| *f > 1) {
            return Err(STRANGE.into());
        }
        let mut mouse = Mouse { dpi: vec![], active: 0, polling, lift: 0, snapping: false };
        if let Some(sensor) = self.sensor() {
            mouse.dpi = s.stages.iter().map(across).collect();
            mouse.active = s.active.saturating_add(1);
            if mouse.dpi.iter().any(|d| *d > sensor.dpi[1]) || !(1..=mouse.dpi.len()).contains(&(mouse.active as usize)) {
                return Err(STRANGE.into());
            }
        }
        let place = |at: Option<usize>| at.map_or(-1, |i| i as i32);
        let mut more: BTreeMap<String, i32> = FLAGS.iter().map(|f| (f.1.into(), b[f.0].into())).collect();
        more.insert("sleep".into(), place(NAPS.iter().position(|n| n.0 == u16::from_le_bytes([b[9], b[10]]))));
        more.insert("debounce".into(), b[11].into());
        if !self.lift().is_empty() {
            more.insert("lift".into(), place(self.lift().iter().position(|l| b[5].checked_add(1) == Some(l.0))));
        }
        Ok(Config { profile: 0, mouse: Some(mouse), more, ..Default::default() })
    }
    fn check(&self, old: &Config, new: &Config) -> Result<()> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let mut ok = *new == Config { mouse: new.mouse.clone(), more: new.more.clone(), ..Default::default() } && old.more.keys().eq(new.more.keys());
        ok &= a.polling == b.polling || self.rates().contains(&b.polling);
        // How many there are is only known to its own program.
        ok &= a.dpi.len() == b.dpi.len() && b.lift == 0 && !b.snapping;
        ok &= match self.sensor().map(|s| s.dpi) {
            Some([least, most, step]) => {
                (1..=b.dpi.len()).contains(&(b.active as usize))
                    && a.dpi.iter().zip(&b.dpi).all(|(a, b)| a == b || ((least..=most).contains(b) && b.is_multiple_of(step)))
            }
            None => (&a.dpi, a.active) == (&b.dpi, b.active),
        };
        for (id, v) in new.more.iter().filter(|(id, v)| old.more.get(*id) != Some(*v)) {
            let most = match id.as_str() {
                "debounce" => DELAY[1],
                "sleep" => NAPS.len() as i32 - 1,
                "lift" => self.lift().len() as i32 - 1,
                _ => 1,
            };
            ok &= (if id == "debounce" { DELAY[0] } else { 0 }..=most).contains(v);
        }
        if ok { Ok(()) } else { Err(INVALID.into()) }
    }
    /// What it is told, one after the other.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Vec<(Ask, Vec<u8>)>> {
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let mut out = vec![];
        if a.polling != b.polling {
            out.push((RATE, vec![POLLING.iter().position(|p| *p == b.polling).ok_or(INVALID)? as u8]));
        }
        if let Some(sensor) = self.sensor() {
            for (i, stage) in s.stages.iter().enumerate() {
                let (mut stage, mut changed) = (*stage, false);
                if a.dpi[i] != b.dpi[i] {
                    let [low, high] = (sensor.near(b.dpi[i]) as u16).to_le_bytes();
                    stage[..4].copy_from_slice(&[low, high, low, high]);
                    changed = true;
                }
                let active = i + 1 == b.active as usize;
                if changed || (active && a.active != b.active) {
                    out.push((STAGE, [&[i as u8], &stage[..7], &[0, active as u8]].concat()));
                }
            }
        }
        for (id, v) in new.more.iter().filter(|(id, v)| old.more.get(*id) != Some(*v)) {
            out.push(match id.as_str() {
                "debounce" => (DEBOUNCE, vec![*v as u8]),
                "sleep" => (SLEEP, NAPS[*v as usize].0.to_le_bytes().to_vec()),
                "lift" => (LIFT, vec![0, self.lift()[*v as usize].0 - 1]),
                flag => (FLAGS.iter().find(|f| f.1 == flag).ok_or(INVALID)?.4, vec![*v as u8]),
            });
        }
        Ok(out)
    }
    fn settled(&self, old: &Config, c: &Config) -> Config {
        let mut c = c.clone();
        if let (Some(s), Some(a), Some(m)) = (self.sensor(), &old.mouse, &mut c.mouse) {
            m.dpi.iter_mut().zip(&a.dpi).filter(|(d, a)| d != a).for_each(|(d, _)| *d = s.near(*d));
        }
        c
    }
    fn rates(&self) -> Vec<u16> {
        [125, 250, 500, 1000, 2000, 4000, 8000].into_iter().filter(|r| *r <= self.rate).collect()
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let names = |n: Names| n.iter().map(|n| n.1).collect();
        let choice = |id, name, note, names| Choice { id, name, note, names, range: DELAY, unit: " ms" };
        let mut more = vec![];
        if !self.lift().is_empty() {
            more.push(choice("lift", "Lift-off distance", "How high it can be lifted and still move the pointer.", names(self.lift())));
        }
        more.extend(FLAGS.iter().map(|f| choice(f.1, f.2, f.3, names(SWITCH))));
        more.push(choice("sleep", "Sleeps after", "", NAPS.iter().map(|n| n.1).collect()));
        more.push(choice("debounce", "Click delay", "", vec![]));
        Device {
            id, model: self.name.clone(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None,
            charging: false, capabilities: [Some("battery"), self.dpi.then_some("dpi"), Some("polling"), Some("more")].into_iter().flatten().collect(),
            // Set to the number of stages it has, once that is read.
            limits: Limits { dpi: self.sensor().map_or([0; 3], |s| s.dpi), rates: self.rates(), more, ..Default::default() }, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn send(&self, b: &[u8; 64]) -> Result<()> {
        self.0.write(b).map(|_| ()).map_err(|_| OFFLINE.into())
    }
    fn next(&self, until: Instant) -> Option<Vec<u8>> {
        let mut b = [0; 65];
        let left = until.saturating_duration_since(Instant::now()).as_millis() as i32;
        let n = self.0.read_timeout(&mut b, left).ok()?;
        (n > 0).then(|| b[..n].to_vec())
    }
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    (d.vendor_id(), d.usage_page(), d.usage()) == (0x373b, 0xff05, 1)
}
/// Those that answered once, and how many stages they have.
static KNOWN: LazyLock<Mutex<HashMap<CString, (Model, u8)>>> = LazyLock::new(Mutex::default);
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    if !outputs(d).contains(&8) {
        return Err(INVALID.into());
    }
    Ok(Wire(d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?))
}
fn open(t: &Target) -> Result<Link<Wire>> {
    let model = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?.0;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    let link = Link { pipe: wire(&api, d)?, model };
    link.awake()?;
    // A receiver may have another mouse by now.
    if link.who()? != link.model.who {
        KNOWN.lock().unwrap().remove(&t.path);
        return Err(OFFLINE.into());
    }
    Ok(link)
}

impl Provider for Atk {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| ours(d)) {
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let (model, stages) = match known {
                Some(m) => m,
                None => {
                    let Ok(link) = wire(api, d).and_then(Link::know) else { continue };
                    let stages = link.sheet().map_or(0, |s| s.stages.len() as u8);
                    KNOWN.lock().unwrap().insert(d.path().into(), (link.model.clone(), stages));
                    (link.model, stages)
                }
            };
            let id = named("atk", d);
            let mut device = model.device(id.clone(), d.release_number());
            device.limits.stages = vec![stages];
            found.push(Target { device, path: d.path().into(), physical: id, report: 8, receiver: model.air.then(|| d.path().into()), provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        open(t)?.read()
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if link.read()? != link.model.settled(old, new) {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::{BTreeSet, VecDeque}};

    struct Fake {
        set: RefCell<[u8; 12]>,
        table: RefCell<[u8; 70]>,
        who: [u8; 2],
        kind: u8,
        linked: bool,
        answers: RefCell<VecDeque<Vec<u8>>>,
        told: RefCell<Vec<u8>>,
    }
    fn fake(who: [u8; 2], kind: u8) -> Fake {
        let mut table = [0; 70];
        table[..2].copy_from_slice(&[1, 8]);
        for (i, dpi) in [400u16, 800, 1600, 3200].into_iter().enumerate() {
            let [low, high] = dpi.to_le_bytes();
            table[2 + 8 * i..][..8].copy_from_slice(&[low, high, low, high, 1, 2, 3, 0]);
        }
        // What is left of an old one keeps its colour.
        table[2 + 8 * 4 + 5] = 77;
        let set = [0, 1, 0, 0, 0, 1, 1, 0, 0, 60, 0, 8];
        Fake { set: set.into(), table: table.into(), who, kind, linked: true, answers: VecDeque::new().into(), told: vec![].into() }
    }
    impl Pipe for Fake {
        fn send(&self, b: &[u8; 64]) -> Result<()> {
            assert_eq!((b[0], b[2], b[4]), (8, 0x72, 0));
            assert_eq!(b[1], b[2..].iter().fold(0u8, |s, b| s.wrapping_add(*b)));
            let receiver = KINDS[self.kind as usize].0;
            let behind = !matches!(b[6], 0x1a | 0x81 | 0x89);
            assert_eq!(b[5] == 1, receiver && behind, "{:x}", b[6]);
            let lengths = [(1, 3, 1), (2, 12, 10), (3, 4, 2), (7, 2, 1), (9, 19, 17), (11, 3, 1), (12, 3, 1), (13, 3, 1), (15, 2, 1), (0x15, 5, 2), (0x16, 3, 1), (0x17, 10, 13), (0x1a, 2, 1), (0x4a, 8, 6), (0x81, 3, 1)];
            assert!(lengths.contains(&(b[6], b[3], b[7])), "{:x?}", &b[..8]);
            let mut a = vec![0; 64];
            a[..7].copy_from_slice(&[8, 0x72, 0, 0x3a, b[5], b[6], b[7]]);
            let (set, d) = (&mut *self.set.borrow_mut(), &b[8..]);
            if !matches!(b[6], 7 | 9 | 15 | 0x17 | 0x1a | 0x4a | 0x81) {
                self.told.borrow_mut().push(b[6]);
            }
            match b[6] {
                1 => set[2] = d[0],
                2 => {
                    let at = 2 + 8 * d[0] as usize;
                    self.table.borrow_mut()[at..at + 8].copy_from_slice(&d[1..9]);
                    if d[9] == 1 {
                        self.table.borrow_mut()[0] = d[0];
                    }
                }
                3 => (set[4], set[5]) = (d[0], d[1]),
                7 => a[7] = 64,
                9 => a[7..19].copy_from_slice(set),
                11 => set[7] = d[0],
                12 => set[8] = d[0],
                13 => set[6] = d[0],
                15 => a[7] = 0,
                0x15 => set[9..11].copy_from_slice(&d[..2]),
                0x16 => set[11] = d[0],
                0x17 => {
                    a[7..10].copy_from_slice(&d[..3]);
                    a[10..20].copy_from_slice(&self.table.borrow()[d[0] as usize - 1..][..10]);
                    let mut late = a.clone();
                    late[7] ^= 1;
                    self.answers.borrow_mut().push_back(late);
                }
                0x1a => a[7] = self.kind,
                0x4a => a[8..10].copy_from_slice(&self.who),
                _ => a[7] = self.linked as u8,
            }
            let mut all = self.answers.borrow_mut();
            // As it was heard when its DPI button was pressed.
            let mut own = vec![8, 0x91, 0x73, 1, 5, 0, 0x80, 0x0c, 0x80, 0x0c];
            own.resize(64, 0);
            all.extend([own, a]);
            Ok(())
        }
        fn next(&self, _: Instant) -> Option<Vec<u8>> {
            self.answers.borrow_mut().pop_front()
        }
    }

    #[test]
    fn every_model_changes_only_what_is_meant() {
        let mut count = 0;
        for l in include_str!("../../data/atk.txt").lines().skip(1) {
            let p: Vec<_> = l.splitn(4, ' ').collect();
            let link = Link::know(fake([p[0].parse().unwrap(), p[1].parse().unwrap()], count as u8 % 8)).unwrap();
            count += 1;
            assert_eq!((link.model.name.as_str(), link.model.dpi), (p[3], true));
            assert_eq!((link.model.air, link.model.rate), KINDS[(count - 1) % 8]);
            assert_eq!(link.battery().unwrap(), (Some(64), false));
            let (device, now) = (link.model.device("x".into(), 1), link.read().unwrap());
            let mouse = now.mouse.clone().unwrap();
            assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![400, 800, 1600, 3200], 2, 1000));
            assert_eq!(device.limits.more.iter().map(|c| c.id).collect::<BTreeSet<_>>(), now.more.keys().map(String::as_str).collect());
            let before = link.sheet().unwrap();
            link.apply(&now, &now).unwrap();
            assert!(link.pipe.told.borrow().is_empty());

            // One at a time tells it one thing.
            for c in &device.limits.more {
                let old = link.read().unwrap();
                let mut new = old.clone();
                new.more.insert(c.id.into(), if c.names.is_empty() { 15 } else { (old.more[c.id] + 1) % c.names.len() as i32 });
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                assert_eq!((link.read().unwrap(), link.pipe.told.borrow().len()), (new, 1), "{}", c.id);
            }
            for polling in &device.limits.rates {
                let old = link.read().unwrap();
                let mut new = old.clone();
                new.mouse.as_mut().unwrap().polling = *polling;
                link.apply(&old, &new).unwrap();
                assert_eq!(link.read().unwrap(), new);
            }
            let old = link.read().unwrap();
            let [least, most, step] = device.limits.dpi;
            let mut new = old.clone();
            (new.mouse.as_mut().unwrap().dpi, new.mouse.as_mut().unwrap().active) = (vec![least, most, 1600, most - step], 3);
            link.apply(&old, &new).unwrap();
            assert_eq!(link.read().unwrap(), link.model.settled(&old, &new));
            let after = link.sheet().unwrap();
            assert!(after.stages[2] == before.stages[2] && after.stages.iter().all(|s| s[4..] == [1, 2, 3, 0]));
            assert_eq!(link.pipe.table.borrow()[34..], fake([1, 1], 0).table.borrow()[34..]);
        }
        assert!(count > 80);
    }

    #[test]
    fn it_does_not_guess() {
        // One that nobody knows has everything but DPI.
        let link = Link::know(fake([9, 9], 5)).unwrap();
        assert_eq!((link.model.dpi, link.read().unwrap().mouse.unwrap().dpi.len(), link.read().unwrap().more.len()), (false, 0, 5));
        assert_eq!(Link::know(Fake { linked: false, ..fake([1, 1], 5) }).err().unwrap(), OFFLINE);
        assert!(Link::know(fake([1, 1], 3)).unwrap().model.dpi);
        for (at, value) in [(0, 4), (3, 0xff)] {
            let odd = fake([1, 1], 3);
            odd.table.borrow_mut()[at] = value;
            assert!(!Link::know(odd).unwrap().model.dpi);
        }
        for (at, value) in [(2, 7), (6, 2)] {
            let odd = fake([1, 1], 3);
            odd.set.borrow_mut()[at] = value;
            assert!(Link::know(odd).is_err());
        }
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let link = Link::know(fake([2, 13], 0)).unwrap();
        let old = link.read().unwrap();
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
        for wrong in [
            with(&|m| m.dpi.truncate(3)), with(&|m| m.dpi[0] = 0), with(&|m| m.dpi[0] = 430), with(&|m| m.dpi[0] = 42_050), with(&|m| m.active = 0),
            with(&|m| m.active = 5), with(&|m| m.polling = 2000), with(&|m| m.lift = 1), more("lift", 11), more("debounce", 0), more("debounce", 16), more("sleep", -1),
            more("motion", 2), more("party", 1), Config { profile: 1, ..old.clone() }, Config { mouse: None, ..old.clone() }, Config { sleep: 1, ..old.clone() },
        ] {
            assert!(link.apply(&old, &wrong).is_err(), "{wrong:?}");
        }
        // Somebody pressed its DPI button meanwhile.
        link.pipe.table.borrow_mut()[0] = 3;
        assert!(link.apply(&old, &more("ripple", 1)).is_err() && link.pipe.told.borrow().is_empty());
    }
}
