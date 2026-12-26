//! Newer Pulsar mice: X3, X2A v3, CrazyLight 8K, Pro and ZywOo The Chosen. The older ones are in `compx`.
//!
//! There are two languages, and in both every setting is asked for and told by itself. The facts are from
//! OpenMouse. How the first kind is told its polling rate is not known, so that stays out.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Pulsar;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const REFUSED: &str = "The mouse did not take it. Try again.";
const MAKER: u16 = 0x3710;
const SIZE: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Model {
    id: u16,
    name: &'static str,
    /// Through a receiver.
    far: bool,
    pro: bool,
}
const fn model(id: u16, name: &'static str, far: bool, pro: bool) -> Model {
    Model { id, name, far, pro }
}
const MICE: [Model; 8] = [
    model(0x3404, "X2A v3", false, false), model(0x3409, "", false, false), model(0x3410, "", false, false), model(0x5402, "X3", true, false), model(0x5403, "", true, false),
    model(0x5406, "CrazyLight", true, false), model(0x5405, "Pro", true, true), model(0x7401, "ZywOo The Chosen", false, true),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Names(compx::Names),
    /// Lowest and highest.
    Number(i32, i32, &'static str),
    /// Seconds, that are told in thousandths.
    Seconds(&'static [(u32, &'static str)]),
}
use Kind::*;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    kind: Kind,
    /// Its number, and in the first language also its group and length.
    at: [u8; 3],
}
const fn item(id: &'static str, name: &'static str, note: &'static str, kind: Kind, at: [u8; 3]) -> Item {
    Item { id, name, note, kind, at }
}
const SWITCH: Kind = Names(compx::SWITCH);
const MOTION: [&str; 2] = ["Motion sync", "Reads the sensor in step with the reports."];
const RIPPLE: [&str; 2] = ["Ripple control", "Smooths out shaking at high DPI."];
const SNAP: [&str; 2] = ["Angle snapping", "Straightens almost straight lines."];
const LIFT: [&str; 2] = ["Lift-off distance", "How high it still moves the pointer."];
const DELAY: [&str; 2] = ["Click delay", "Lower is faster, higher stops double clicks."];
const TIMES: &[(u32, &str)] = &[(10, "10 s"), (30, "30 s"), (60, "1 min"), (120, "2 min"), (300, "5 min"), (600, "10 min"), (1800, "30 min")];
const FIRST: &[Item] = &[
    item("motion", MOTION[0], MOTION[1], SWITCH, [5, 7, 2]), item("ripple", RIPPLE[0], RIPPLE[1], SWITCH, [3, 7, 2]), item("snap", SNAP[0], SNAP[1], SWITCH, [4, 7, 2]),
    item("lift", LIFT[0], LIFT[1], Names(&[(7, "Low"), (10, "Medium"), (20, "High")]), [2, 7, 3]), item("debounce", DELAY[0], DELAY[1], Number(0, 15, "ms"), [3, 4, 3]),
];
const PRO: &[Item] = &[
    item("motion", MOTION[0], MOTION[1], SWITCH, [0xb5, 0, 0]), item("ripple", RIPPLE[0], RIPPLE[1], SWITCH, [0xb6, 0, 0]), item("snap", SNAP[0], SNAP[1], SWITCH, [0xb7, 0, 0]),
    item("lift", LIFT[0], LIFT[1], Names(&[(1, "Low"), (2, "Medium"), (3, "High")]), [0xb3, 0, 0]), item("debounce", DELAY[0], DELAY[1], Number(0, 15, "ms"), [0xc5, 0, 0]),
    item("tilt", "Sensor angle", "For a hand that holds it turned.", Number(-30, 30, "\u{b0}"), [0xb8, 0, 0]),
    item("fps", "Highest sensor speed", "Follows faster and uses more battery.", SWITCH, [0xc4, 0, 0]), item("sleep", "Sleeps after", "", Seconds(TIMES), [0xc2, 0, 0]),
];
impl Item {
    /// From what it says to what is shown.
    fn shown(&self, b: [u8; 4]) -> i32 {
        let place = |i: Option<usize>| i.map_or(-1, |i| i as i32);
        match self.kind {
            Names(n) => place(n.iter().position(|n| n.0 == b[0])),
            Number(low, ..) if low < 0 => (b[0] as i8).into(),
            Number(..) => b[0].into(),
            Seconds(n) => place(n.iter().position(|n| n.0 * 1000 == u32::from_le_bytes(b))),
        }
    }
    fn told(&self, v: i32) -> Result<Vec<u8>> {
        let i = usize::try_from(v).ok();
        let told = match self.kind {
            Names(n) => i.and_then(|i| n.get(i)).map(|n| vec![n.0]),
            Number(low, high, _) => (low..=high).contains(&v).then_some(vec![v as i8 as u8]),
            Seconds(n) => i.and_then(|i| n.get(i)).map(|n| (n.0 * 1000).to_le_bytes().to_vec()),
        };
        told.ok_or_else(|| INVALID.into())
    }
    fn choice(&self) -> Choice {
        let (names, range, unit) = match self.kind {
            Names(n) => (n.iter().map(|n| n.1).collect(), [0; 3], ""),
            Number(low, high, unit) => (vec![], [low, high, 1], unit),
            Seconds(n) => (n.iter().map(|n| n.1).collect(), [0; 3], ""),
        };
        Choice { id: self.id, name: self.name, note: self.note, names, range, unit }
    }
}

/// What one said that it can do.
#[derive(Clone, Debug)]
struct Known { model: Model, items: Vec<Item>, stages: u8 }
impl Known {
    fn most(&self) -> u32 {
        if self.model.pro { 32_000 } else { 26_000 }
    }
    fn rates(&self) -> Vec<u16> {
        if self.model.pro { vec![125, 250, 500, 1000, 2000, 4000, 8000] } else { vec![] }
    }
    fn device(&self, id: String, name: &str, revision: u16) -> Device {
        let limits = Limits { dpi: [50, self.most(), 50], stages: vec![self.stages], rates: self.rates(), more: self.items.iter().map(Item::choice).collect(), ..Default::default() };
        let capabilities = [("battery", true), ("dpi", true), ("polling", self.model.pro), ("more", !self.items.is_empty())];
        Device {
            id, model: name.into(), kind: "mouse", connection: if self.model.far { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}
/// The name it is shown with. A receiver does not say which mouse it belongs to.
fn title(m: &Model, says: &str) -> String {
    let says = says.trim();
    match m.name {
        "" if says.starts_with("Pulsar ") && !says.to_lowercase().contains("dongle") => says.into(),
        "" => "Pulsar mouse".into(),
        n => format!("Pulsar {n}"),
    }
}

/// The way there: 64 bytes each time.
trait Pipe {
    fn put(&self, b: &[u8; SIZE]) -> Result<()>;
    /// Nothing when it said nothing for that long.
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>>;
    fn wait(&self, ms: u64);
}
struct Link<P: Pipe> { pipe: P, model: Model }
const DPI: [u8; 3] = [2, 5, 5];
const LEVEL: [u8; 3] = [1, 8, 1];
/// The same in the other language.
const SPEEDS: u8 = 0xb1;
const RATE: u8 = 0xb2;
const POWER: u8 = 0xb4;
const KEEP: u8 = 0xc3;
fn two(b: &[u8], at: usize) -> u32 {
    u16::from_le_bytes([b[at], b[at + 1]]).into()
}
impl<P: Pipe> Link<P> {
    fn send(&self, data: &[u8]) -> Result<()> {
        let mut b = [0; SIZE];
        b[..data.len()].copy_from_slice(data);
        if !self.model.pro {
            let sum: u16 = b.iter().map(|b| u16::from(*b)).sum();
            b[SIZE - 2..].copy_from_slice(&sum.to_le_bytes());
        }
        self.pipe.put(&b)
    }
    /// Asks in the first language.
    fn ask(&self, [what, group, size]: [u8; 3]) -> Result<Vec<u8>> {
        for _ in 0..5 {
            self.send(&[0, group, what | 0x80, size])?;
            self.pipe.wait(25);
            // Another answer may still be there.
            if let Some(b) = self.pipe.get(0)?.filter(|b| b.len() == SIZE && b[1..3] == [group, what | 0x80]) {
                return Ok(b);
            }
        }
        Err(INVALID.into())
    }
    /// Asks or tells in the second.
    fn say(&self, data: &[u8]) -> Result<Vec<u8>> {
        for _ in 0..8 {
            self.send(data)?;
            let mut busy = false;
            for _ in 0..8 {
                let Some(b) = self.pipe.get(1000)? else { return Err(OFFLINE.into()) };
                match b.first() {
                    Some(0xa6) => return Err(INVALID.into()),
                    Some(0xa7) => busy = true,
                    Some(c) if *c == data[0] && b.len() == SIZE => return Ok(b),
                    _ => continue,
                }
                break;
            }
            if !busy {
                return Err(STRANGE.into());
            }
            self.pipe.wait(50);
        }
        Err(OFFLINE.into())
    }
    fn value(&self, i: &Item) -> Result<i32> {
        let four = |b: &[u8], at: usize| i.shown([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        if self.model.pro {
            return Ok(four(&self.say(&[i.at[0], 0])?, 2));
        }
        Ok(four(&self.ask(i.at)?, if i.id == "lift" { 8 } else { 7 }))
    }
    fn tell(&self, i: &Item, v: i32) -> Result<()> {
        let told = i.told(v)?;
        if self.model.pro {
            return self.keep(&[&[i.at[0], 1], &told[..]].concat());
        }
        let [what, group, size] = i.at;
        let more: &[u8] = if i.id == "lift" { &[2] } else { &[] };
        self.send(&[&[0, group, what, size, 0, 0, 1], more, &told].concat())?;
        self.pipe.wait(25);
        Ok(())
    }
    /// Tells in the second language. A receiver has to be told to pass it on.
    fn keep(&self, data: &[u8]) -> Result<()> {
        let refused = |e: String| if e == INVALID { REFUSED.to_string() } else { e };
        self.say(data).map_err(refused)?;
        if self.model.far {
            self.say(&[KEEP, 1]).map_err(refused)?;
        }
        Ok(())
    }
    /// The speeds as it holds them, two numbers each, and which is in use.
    fn speeds(&self) -> Result<(Vec<u8>, u8)> {
        let (data, active) = if self.model.pro {
            let b = self.say(&[SPEEDS, 0])?;
            let n = usize::from(b[2]);
            if !(1..=6).contains(&n) || usize::from(b[3]) >= n {
                return Err(STRANGE.into());
            }
            (b[4..4 + 4 * n].to_vec(), b[3] + 1)
        } else {
            (self.ask(DPI)?[7..11].to_vec(), 1)
        };
        let fine = data.as_chunks::<4>().0.iter().all(|s| (10..=40_000).contains(&two(s, 0)) && (10..=40_000).contains(&two(s, 2)));
        if fine { Ok((data, active)) } else { Err(STRANGE.into()) }
    }
    fn know(&self) -> Result<Known> {
        let stages = (self.speeds()?.0.len() / 4) as u8;
        let mut items = vec![];
        for i in if self.model.pro { PRO } else { FIRST } {
            match self.value(i) {
                Ok(_) => items.push(*i),
                // Not every one has all of them.
                Err(e) if e == INVALID => {}
                Err(e) => return Err(e),
            }
        }
        Ok(Known { model: self.model, items, stages })
    }
    fn read(&self, k: &Known) -> Result<Config> {
        let (data, active) = self.speeds()?;
        let rate = if self.model.pro { Some(two(&self.say(&[RATE, 0])?, 2) as u16).filter(|r| k.rates().contains(r)) } else { None };
        let dpi = data.as_chunks::<4>().0.iter().map(|s| two(s, 0)).collect();
        let more = k.items.iter().map(|i| Ok((i.id.to_string(), self.value(i)?))).collect::<Result<_>>()?;
        Ok(Config { mouse: Some(Mouse { dpi, active, polling: rate.unwrap_or(0), lift: 0, snapping: false }), more, ..Default::default() })
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let (level, charging) = if self.model.pro {
            let b = self.say(&[POWER, 0])?;
            (b[1], b[6] == 1)
        } else {
            (self.ask(LEVEL)?[6], false)
        };
        Ok((Some(level).filter(|l| (1..=100).contains(l)), charging))
    }
    fn apply(&self, k: &Known, old: &Config, new: &Config) -> Result<()> {
        let same = Config { mouse: old.mouse.clone(), more: old.more.clone(), ..new.clone() };
        let (Some(a), Some(m)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let mut ok = same == *old && old.more.keys().eq(new.more.keys()) && a.dpi.len() == m.dpi.len() && (m.lift, m.snapping) == (a.lift, a.snapping);
        ok &= (1..=m.dpi.len()).contains(&m.active.into()) && (m.polling == a.polling || k.rates().contains(&m.polling));
        ok &= m.dpi.iter().zip(&a.dpi).all(|(d, was)| d == was || (50..=k.most()).contains(d) && d.is_multiple_of(50));
        let changed: Vec<_> = k.items.iter().filter(|i| old.more.get(i.id) != new.more.get(i.id)).collect();
        // Everything is looked at before anything is told.
        for i in &changed {
            i.told(*new.more.get(i.id).ok_or(INVALID)?)?;
        }
        if !ok || k.model != self.model {
            return Err(INVALID.into());
        }
        if self.read(k)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        if (&m.dpi, m.active) != (&a.dpi, a.active) {
            let (mut data, _) = self.speeds()?;
            for (i, d) in m.dpi.iter().enumerate().filter(|(i, d)| a.dpi[*i] != **d) {
                let [low, high] = (*d as u16).to_le_bytes();
                data[4 * i..4 * i + 4].copy_from_slice(&[low, high, low, high]);
            }
            if self.model.pro {
                self.keep(&[&[SPEEDS, 1, m.dpi.len() as u8, m.active - 1], &data[..]].concat())?;
            } else {
                self.send(&[&[0, DPI[1], DPI[0], DPI[2], 0, 0, 1], &data[..]].concat())?;
                self.pipe.wait(25);
            }
        }
        if m.polling != a.polling {
            let [low, high] = m.polling.to_le_bytes();
            self.keep(&[RATE, 1, low, high])?;
        }
        changed.into_iter().try_for_each(|i| self.tell(i, new.more[i.id]))
    }
    fn verify(&self, k: &Known, new: &Config) -> Result<()> {
        for _ in 0..3 {
            if self.read(k)? == *new {
                return Ok(());
            }
            self.pipe.wait(100);
        }
        Err("It holds something else than what was saved. Try again.".into())
    }
}

struct Wire { device: HidDevice, pro: bool }
impl Pipe for Wire {
    fn put(&self, b: &[u8; SIZE]) -> Result<()> {
        // The number of the message is 0.
        let all = [&[0], &b[..]].concat();
        if self.pro { self.device.write(&all).map(|_| ()).map_err(|_| OFFLINE.into()) } else { Features::put(&self.device, &all) }
    }
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>> {
        if !self.pro {
            return Ok(Features::get(&self.device, 0)?.get(1..SIZE + 1).map(<[u8]>::to_vec));
        }
        let mut b = [0; SIZE + 1];
        let n = self.device.read_timeout(&mut b, ms).map_err(|_| OFFLINE)?;
        Ok((n > 0).then(|| b[..n].to_vec()))
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> Option<Model> {
    let m = MICE.into_iter().find(|m| d.vendor_id() == MAKER && m.id == d.product_id())?;
    let fits = if m.pro {
        (!m.far || (d.usage_page(), d.usage()) == (1, 0)) && outputs(d) == [0] && length(d) == SIZE
    } else {
        (d.usage_page(), d.usage()) == (0xffff, 1) && reports(d).contains(&0) && !outputs(d).contains(&8)
    };
    fits.then_some(m)
}
/// A receiver is there even when its mouse is not.
pub(super) fn ours(d: &DeviceInfo) -> bool {
    d.vendor_id() == MAKER && MICE.iter().any(|m| m.far && m.id == d.product_id())
}
fn link(api: &HidApi, d: &DeviceInfo, model: Model) -> Result<Link<Wire>> {
    Ok(Link { pipe: Wire { device: d.open_device(api).map_err(|_| BUSY)?, pro: model.pro }, model })
}
/// Those that gave a sensible answer once.
static KNOWN: LazyLock<Mutex<BTreeMap<CString, Known>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<(Link<Wire>, Known)> {
    let known = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str() && part(d) == Some(known.model)).ok_or(OFFLINE)?;
    Ok((link(&api, d, known.model)?, known))
}
impl Provider for Pulsar {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list() {
            let Some(m) = part(d) else { continue };
            let before = KNOWN.lock().unwrap().get(d.path()).filter(|k| k.model == m).cloned();
            let Some(k) = before.or_else(|| link(api, d, m).and_then(|l| l.know()).ok()) else { continue };
            KNOWN.lock().unwrap().insert(d.path().into(), k.clone());
            let id = named("pulsar", d);
            let device = k.device(id.clone(), &title(&m, d.product_string().unwrap_or_default()), d.release_number());
            found.push(Target { device, path: d.path().into(), physical: id, report: 0, receiver: m.far.then(|| d.path().into()), provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.0.battery()
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let (link, k) = open(t)?;
        link.read(&k)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let (link, k) = open(t)?;
        link.apply(&k, old, new)
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        let (link, k) = open(t)?;
        link.verify(&k, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    #[derive(Clone, Copy, PartialEq)]
    enum Mood { Fine, Silent, Mad, Stubborn }
    struct Fake {
        model: Model,
        /// What it holds, by number, and in the first language by group too.
        held: RefCell<BTreeMap<[u8; 2], Vec<u8>>>,
        answers: RefCell<VecDeque<Vec<u8>>>,
        told: RefCell<Vec<Vec<u8>>>,
        busy: Cell<bool>,
        mood: Cell<Mood>,
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8; SIZE]) -> Result<()> {
            let mut held = self.held.borrow_mut();
            let mut answers = self.answers.borrow_mut();
            let keeps = self.mood.get() != Mood::Stubborn;
            let mut a = vec![0; SIZE];
            if self.model.pro {
                if self.busy.replace(!self.busy.get()) {
                    answers.push_back([&[0xa7][..], &[0; SIZE - 1]].concat());
                    return Ok(());
                }
                // Something it says by itself comes first.
                answers.push_back(vec![0xd0; SIZE]);
                let known = held.contains_key(&[b[0], 0]);
                if b[1] == 1 {
                    self.told.borrow_mut().push(b.to_vec());
                    assert!(known || b[0] == KEEP);
                    if keeps && known {
                        let n = held[&[b[0], 0]].len();
                        held.insert([b[0], 0], b[2..2 + n].to_vec());
                    }
                }
                a[0] = if known || b[0] == KEEP { b[0] } else { 0xa6 };
                if let Some(v) = held.get(&[b[0], 0]) {
                    let at = if b[0] == POWER { 1 } else { 2 };
                    a[at..at + v.len()].copy_from_slice(v);
                }
            } else {
                let sum: u16 = b[..SIZE - 2].iter().map(|b| u16::from(*b)).sum();
                assert_eq!((b[0], two(b, SIZE - 2)), (0, sum.into()));
                let key = [b[1], b[2] & 0x7f];
                if b[2] & 0x80 == 0 {
                    self.told.borrow_mut().push(b.to_vec());
                    assert_eq!(b[4..7], [0, 0, 1]);
                    let n = held[&key].len();
                    if keeps {
                        held.insert(key, b[6..6 + n].to_vec());
                    }
                    return Ok(());
                }
                let Some(v) = held.get(&key) else { return Ok(()) };
                a[1..4].copy_from_slice(&b[1..4]);
                a[6..6 + v.len()].copy_from_slice(v);
                answers.clear();
            }
            if self.mood.get() == Mood::Mad {
                a[2 + if self.model.pro { 0 } else { 4 }..].fill(0xff);
            }
            answers.push_back(a);
            Ok(())
        }
        fn get(&self, _: i32) -> Result<Option<Vec<u8>>> {
            let mut all = self.answers.borrow_mut();
            match self.mood.get() {
                Mood::Silent => {
                    all.clear();
                    if self.model.pro { Ok(None) } else { Err(OFFLINE.into()) }
                }
                _ if self.model.pro => Ok(all.pop_front()),
                // It stays there until the next one.
                _ => Ok(all.back().cloned()),
            }
        }
        fn wait(&self, _: u64) {}
    }
    /// What stands in the messages that were recorded.
    const SPEEDS_HELD: [u8; 26] = [6, 2, 0x90, 1, 0x90, 1, 0x20, 3, 0x20, 3, 0x40, 6, 0x40, 6, 0x80, 0xc, 0x80, 0xc, 0, 0x19, 0, 0x19, 0, 0x32, 0, 0x32];
    fn fake(model: Model) -> Link<Fake> {
        let held: Vec<([u8; 2], Vec<u8>)> = if model.pro {
            vec![
                ([SPEEDS, 0], SPEEDS_HELD.to_vec()), ([RATE, 0], vec![0xe8, 3]), ([0xb3, 0], vec![1]), ([POWER, 0], vec![80, 0, 0, 0, 0, 1]), ([0xb5, 0], vec![1]), ([0xb6, 0], vec![0]), ([0xb7, 0], vec![0]),
                ([0xb8, 0], vec![0xf6]), ([0xc4, 0], vec![1]), ([0xc2, 0], 60_000u32.to_le_bytes().to_vec()),
            ]
        } else {
            vec![
                ([5, 2], vec![1, 0x40, 6, 0x40, 6]), ([7, 5], vec![1, 1]), ([7, 3], vec![1, 0]), ([7, 4], vec![1, 0]), ([7, 2], vec![1, 2, 10]), ([4, 3], vec![1, 3]), ([8, 1], vec![80]),
            ]
        };
        let pipe = Fake { model, held: held.into_iter().collect::<BTreeMap<_, _>>().into(), answers: Default::default(), told: vec![].into(), busy: false.into(), mood: Mood::Fine.into() };
        Link { pipe, model }
    }

    #[test]
    fn every_one_is_read() {
        for m in MICE {
            let link = fake(m);
            let k = link.know().unwrap();
            let (d, c) = (k.device("x".into(), &title(&m, "Pulsar X3 Medium 1K Dongle"), 1), link.read(&k).unwrap());
            let mouse = c.mouse.unwrap();
            assert_eq!(d.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert_eq!((c.more["motion"], c.more["ripple"], c.more["snap"]), (1, 0, 0));
            if m.pro {
                assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![400, 800, 1600, 3200, 6400, 12800], 3, 1000));
                assert_eq!((c.more["lift"], c.more["tilt"], c.more["sleep"], c.more["fps"], c.more.get("debounce")), (0, -10, 2, 1, None));
                assert_eq!((link.battery().unwrap(), &d.limits.stages[..]), ((Some(80), true), &[6][..]));
            } else {
                assert_eq!((mouse.dpi, mouse.active, mouse.polling), (vec![1600], 1, 0));
                assert_eq!((c.more["lift"], c.more["debounce"], link.battery().unwrap()), (1, 3, (Some(80), false)));
                assert!(!d.capabilities.contains(&"polling"));
            }
            assert!(link.pipe.told.borrow().is_empty());
        }
        assert_eq!((title(&MICE[1], "Pulsar X2H v3"), title(&MICE[4], "Pulsar 8K Dongle"), title(&MICE[3], "")), ("Pulsar X2H v3".into(), "Pulsar mouse".into(), "Pulsar X3".into()));
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for m in MICE {
            let link = fake(m);
            let k = link.know().unwrap();
            // The start of each message, without the one that makes a receiver pass it on.
            let step = |change: &dyn Fn(&mut Config), meant: &[&[u8]]| {
                let old = link.read(&k).unwrap();
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&k, &old, &new).unwrap();
                link.verify(&k, &new).unwrap();
                let told = link.pipe.told.borrow();
                let own: Vec<_> = told.iter().filter(|t| !m.pro || t[0] != KEEP).collect();
                assert_eq!(own.len(), meant.len(), "{new:?}");
                own.iter().zip(meant).for_each(|(t, m)| assert!(t.starts_with(m), "{t:02x?} {m:02x?}"));
                assert_eq!(told.len() - own.len(), if m.pro && m.far { own.len() } else { 0 });
            };
            let more = |id: &'static str, v: i32| move |c: &mut Config| { c.more.insert(id.into(), v); };
            step(&|_| {}, &[]);
            if m.pro {
                step(&|c| c.mouse.as_mut().unwrap().polling = 500, &[&[0xb2, 1, 0xf4, 1, 0]]);
                step(&|c| c.mouse.as_mut().unwrap().polling = 8000, &[&[0xb2, 1, 0x40, 0x1f, 0]]);
                step(&|c| c.mouse.as_mut().unwrap().active = 2, &[&[0xb1, 1, 6, 1, 0x90, 1, 0x90, 1, 0x20, 3]]);
                step(&|c| c.mouse.as_mut().unwrap().dpi[0] = 1000, &[&[0xb1, 1, 6, 1, 0xe8, 3, 0xe8, 3, 0x20, 3]]);
                step(&more("motion", 0), &[&[0xb5, 1, 0, 0]]);
                step(&more("sleep", 0), &[&[0xc2, 1, 0x10, 0x27, 0, 0]]);
                step(&more("tilt", -30), &[&[0xb8, 1, 0xe2, 0]]);
                step(&|c| { more("lift", 2)(c); more("fps", 0)(c); }, &[&[0xb3, 1, 3, 0], &[0xc4, 1, 0, 0]]);
            } else {
                step(&|c| c.mouse.as_mut().unwrap().dpi[0] = 800, &[&[0, 5, 2, 5, 0, 0, 1, 0x20, 3, 0x20, 3, 0]]);
                step(&more("motion", 0), &[&[0, 7, 5, 2, 0, 0, 1, 0, 0]]);
                step(&more("lift", 2), &[&[0, 7, 2, 3, 0, 0, 1, 2, 20, 0]]);
                step(&more("debounce", 15), &[&[0, 4, 3, 3, 0, 0, 1, 15, 0]]);
                step(&|c| { more("ripple", 1)(c); more("snap", 1)(c); }, &[&[0, 7, 3, 2, 0, 0, 1, 1], &[0, 7, 4, 2, 0, 0, 1, 1]]);
            }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for m in MICE {
            let link = fake(m);
            let k = link.know().unwrap();
            let old = link.read(&k).unwrap();
            let with = |change: &dyn Fn(&mut Config)| { let mut c = old.clone(); change(&mut c); c };
            let mouse = |change: &dyn Fn(&mut Mouse)| with(&|c| change(c.mouse.as_mut().unwrap()));
            let more = |id: &str, v: i32| with(&|c| { c.more.insert(id.into(), v); });
            let bad = [
                mouse(&|m| m.dpi = vec![]), mouse(&|m| m.dpi.push(800)), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 33_000), mouse(&|m| m.dpi[0] = 801), mouse(&|m| m.active = 0), mouse(&|m| m.active = 7),
                mouse(&|m| m.polling = 1), mouse(&|m| m.lift = 1), mouse(&|m| m.snapping = true), with(&|c| c.mouse = None), with(&|c| c.sleep = 5), with(&|c| c.profile = 1), more("party", 1), more("motion", 2),
                more("lift", 3), more("snap", -1), with(&|c| { c.more.remove("motion"); }), with(&|c| { c.bindings.insert("Left button".into(), "Nothing".into()); }),
            ];
            bad.iter().for_each(|b| assert!(link.apply(&k, &old, b).is_err(), "{b:?}"));
            let good = more("motion", 0);
            assert!(link.apply(&k, &good, &old).is_err() && link.verify(&k, &good).is_err());
            for (mood, says) in [(Mood::Silent, OFFLINE), (Mood::Mad, STRANGE)] {
                link.pipe.mood.set(mood);
                assert_eq!((link.know().unwrap_err(), link.apply(&k, &old, &good).unwrap_err()), (says.to_string(), says.to_string()));
            }
            link.pipe.mood.set(Mood::Fine);
            assert_eq!(link.read(&k).unwrap(), old);
            assert!(link.pipe.told.borrow().is_empty());
            link.pipe.mood.set(Mood::Stubborn);
            link.apply(&k, &old, &good).unwrap();
            assert!(link.verify(&k, &good).is_err());
        }
    }
}
