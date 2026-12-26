//! Wireless and newer Glorious mice. They take settings but cannot tell them, so what was last saved here
//! is remembered. Those of the first kind say at least how full they are and whether they took something.
//!
//! The facts are from mxw, glorious-ctl, gloriousctl-linux and OpenMouse, one part of them recorded from a
//! real Model O 2 Pro. The Model I is in `model_i`, the older ones with a cable in `sinowealth`.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Glorious;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const REFUSED: &str = "The mouse did not take it. Try again.";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Older,
    /// With 4000 and 8000 Hz.
    Newer,
    /// Only its light and click delay are known.
    Third,
    /// With a chip by another maker: everything at once, in parts, and no answer at all.
    Parts,
}
use Kind::*;
#[derive(Debug, PartialEq)]
struct Model { maker: u16, id: u16, name: &'static str, far: bool, kind: Kind, lit: bool }
const fn older(id: u16, name: &'static str, far: bool, lit: bool) -> Model {
    Model { maker: 0x258a, id, name, far, kind: Older, lit }
}
const fn newer(id: u16, name: &'static str, far: bool) -> Model {
    Model { maker: 0x258a, id, name, far, kind: Newer, lit: false }
}
const fn parts(id: u16, name: &'static str, far: bool) -> Model {
    Model { maker: 0x093a, id, name, far, kind: Parts, lit: true }
}
static MICE: [Model; 37] = [
    older(0x2011, "Model O Wireless", false, true), older(0x2022, "Model O Wireless", true, true), older(0x2012, "Model D Wireless", false, true), older(0x2023, "Model D Wireless", true, true),
    older(0x2013, "Model O- Wireless", false, true), older(0x2024, "Model O- Wireless", true, true), older(0x2014, "Model D- Wireless", false, true), older(0x2025, "Model D- Wireless", true, true),
    older(0x2015, "Model O Pro", false, false), older(0x2027, "Model O Pro", true, false), older(0x2018, "Series One Pro", false, false), older(0x2031, "Series One Pro", true, false),
    older(0x2019, "Model O 2 Pro", false, false), older(0x2033, "Model O 2 Pro", true, false), older(0x201a, "Model D 2 Pro", false, false), older(0x2034, "Model D 2 Pro", true, false),
    older(0x201d, "Series 2 Pro", false, false), older(0x2039, "Series 2 Pro", true, false),
    newer(0x201b, "Model O 2 Pro 4K/8K", false), newer(0x2035, "Model O 2 Pro 4K/8K", true), newer(0x201c, "Model D 2 Pro 4K/8K", false), newer(0x2036, "Model D 2 Pro 4K/8K", true),
    Model { maker: 0x3794, id: 0xa312, name: "Model O3 Wireless", far: false, kind: Third, lit: true }, Model { maker: 0x3794, id: 0xa300, name: "Model O3 Wireless", far: true, kind: Third, lit: true },
    parts(0x821d, "Model I 2 Wireless", true), parts(0x822a, "Model O 2 Wireless", false), parts(0x822d, "Model O 2 Wireless", true), parts(0x824a, "Model D 2 Wireless", false), parts(0x824d, "Model D 2 Wireless", true),
    parts(0x825a, "Model D 2", false), parts(0x826a, "Model O 2 Mini Wireless", false), parts(0x826d, "Model O 2 Mini Wireless", true), parts(0x827a, "Model O 2 Mini", false), parts(0x832a, "Model D- 2", false),
    // The same ones over Bluetooth.
    parts(0x821b, "Model I 2 Wireless", true), parts(0x822b, "Model O 2 Wireless", true), parts(0x824b, "Model D 2 Wireless", true),
];

const EFFECTS: [(&str, u8); 7] = [("Off", 0), ("Static", 4), ("Breathing", 5), ("Cycle", 2), ("Rainbow", 1), ("Tail", 6), ("Wave", 8)];
/// The colours it comes with.
const RAINBOW: [[u8; 3]; 7] = [[255, 0, 0], [255, 127, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255], [0x4b, 0, 0x82], [0x94, 0, 0xd3]];
const STAGES: [[u8; 3]; 6] = [[255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 0], [255, 0, 255], [0, 255, 255]];
/// The first place is what it comes with.
const FACTORY: [u32; 4] = [400, 800, 1600, 3200];
const DELAY: [&str; 2] = ["Click delay", "Lower is faster, higher stops double clicks."];

impl Model {
    fn rates(&self) -> &'static [u16] {
        match (self.kind, self.far) {
            (Third, _) => &[],
            (Newer, false) => &[125, 250, 500, 1000, 2000, 4000, 8000],
            (Newer, true) => &[125, 250, 500, 1000, 2000, 4000],
            _ => &[125, 250, 500, 1000],
        }
    }
    fn stages(&self) -> std::ops::RangeInclusive<u8> {
        match self.kind {
            Newer => 1..=6,
            Parts => 4..=6,
            _ => 4..=4,
        }
    }
    fn most(&self) -> u32 {
        if self.kind == Older { 19_000 } else { 26_000 }
    }
    fn delays(&self) -> [i32; 3] {
        [if self.kind == Newer { 4 } else { 0 }, 16, 2]
    }
    fn choices(&self) -> Vec<Choice> {
        let mut all = vec![Choice { id: "debounce", name: DELAY[0], note: DELAY[1], names: vec![], range: self.delays(), unit: "ms" }];
        let mut names = |id, name, note, names: &[&'static str]| all.push(Choice { id, name, note, names: names.into(), range: [0; 3], unit: "" });
        match self.kind {
            Older | Parts => names("lift", "Lift-off distance", "How high it still moves the pointer.", &["1 mm", "2 mm"]),
            Newer => names("motion", "Motion sync", "Reads the sensor in step with the reports. Better off at 8000 Hz.", &["Off", "On"]),
            Third => {}
        }
        all
    }
    /// How it comes, as far as is known.
    fn factory(&self) -> Config {
        let more = self.choices().iter().map(|c| (c.id.to_string(), match c.id { "debounce" => 10, "motion" => 1, _ => 0 })).collect();
        let light = self.lit.then(|| Light { effect: "Rainbow".into(), color: [255, 0, 0], speed: 1, brightness: 100, keys: vec![] });
        Config { mouse: (self.kind != Third).then(|| Mouse { dpi: FACTORY.into(), active: 1, polling: 1000, lift: 0, snapping: false }), light, more, ..Default::default() }
    }
    fn fits(&self, c: &Config) -> bool {
        let plain = Config { mouse: c.mouse.clone(), light: c.light.clone(), more: c.more.clone(), ..Default::default() };
        let mouse = |m: &Mouse| {
            let n = m.dpi.len() as u8;
            let fine = m.dpi.iter().all(|d| (100..=self.most()).contains(d) && d.is_multiple_of(50));
            self.stages().contains(&n) && fine && (1..=n).contains(&m.active) && self.rates().contains(&m.polling) && m.lift == 0 && !m.snapping
        };
        let light = |l: &Light| {
            EFFECTS.iter().any(|e| e.0 == l.effect) && l.speed <= 2 && l.brightness <= 100 && l.keys.is_empty()
        };
        let choices = self.choices();
        let more = choices.len() == c.more.len() && choices.iter().all(|o| {
            let v = c.more.get(o.id).copied().unwrap_or(-1);
            if o.names.is_empty() { (o.range[0]..=o.range[1]).contains(&v) && v % o.range[2] == 0 } else { (0..o.names.len() as i32).contains(&v) }
        });
        plain == *c && more && c.mouse.is_some() == (self.kind != Third) && c.light.is_some() == self.lit && c.mouse.as_ref().is_none_or(mouse) && c.light.as_ref().is_none_or(light)
    }
    fn recall(&self, saved: Option<&Config>) -> Config {
        saved.filter(|c| self.fits(c)).cloned().unwrap_or_else(|| self.factory())
    }

    /// The messages that lead from one to the other.
    fn changes(&self, old: &Config, new: &Config) -> Result<Vec<Vec<u8>>> {
        if !self.fits(old) || !self.fits(new) {
            return Err(INVALID.into());
        }
        let mut all = vec![];
        let differs = |id: &str| old.more.get(id) != new.more.get(id);
        let v = |id: &str| new.more.get(id).map_or(0, |v| *v as u8);
        if self.kind == Parts {
            if old.mouse != new.mouse || old.more != new.more {
                all.extend(settings(new.mouse.as_ref().ok_or(INVALID)?, v("lift") + 1, v("debounce")));
            }
            if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
                all.extend(shine(l));
            }
            return Ok(all);
        }
        if let (Some(a), Some(m)) = (&old.mouse, &new.mouse) {
            if m.dpi != a.dpi {
                let mut data = vec![FIRST, m.dpi.len() as u8];
                m.dpi.iter().for_each(|d| data.extend([(*d as u16).to_be_bytes(); 2].as_flattened()));
                all.push(frame(1, 1, &data));
            }
            if m.dpi != a.dpi || m.active != a.active {
                all.push(frame(1, 2, &[FIRST, m.active]));
            }
            if m.polling != a.polling {
                all.push(if self.kind == Newer { frame(1, 10, &[FIRST, code(m.polling), code(m.polling.min(4000))]) } else { frame(1, 0, &[(1000 / m.polling) as u8]) });
            }
        }
        if differs("lift") {
            all.push(frame(1, 7, &[v("lift")]));
        }
        if differs("debounce") {
            let mut b = frame(0, 8, &[FIRST, v("debounce")]);
            // The older ones are told a length of one here.
            b[4] = if self.kind == Newer { 7 } else { 1 };
            all.push(b);
        }
        if differs("motion") {
            all.push(frame(1, 9, &[FIRST, v("motion")]));
        }
        if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
            let effect = EFFECTS.iter().find(|e| e.0 == l.effect).ok_or(INVALID)?.1;
            // How long each step takes.
            let slow = 105 - [20, 50, 80][usize::from(l.speed)];
            let slow = match effect { 0 | 4 => 0, 8 => slow * 2, _ => slow / 5 };
            let mut data = vec![FIRST, 255, effect, 0, slow];
            if matches!(effect, 4 | 5) {
                data.extend(l.color);
            }
            all.push(frame(2, 0, &data));
        }
        Ok(all)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let mouse = self.kind != Third;
        let effects = if self.lit { EFFECTS.iter().map(|e| e.0.into()).collect() } else { vec![] };
        let limits = Limits { dpi: [100, self.most(), 50], stages: self.stages().collect(), rates: self.rates().into(), effects, more: self.choices(), ..Default::default() };
        let capabilities = [
            ("battery", self.kind != Parts), ("dpi", mouse), ("polling", mouse), ("lighting", self.lit), ("speed", self.lit), ("brightness", self.lit && self.kind == Parts), ("recalled", self.lit), ("more", true),
            ("remembered", true),
        ];
        Device {
            id, model: format!("Glorious {}", self.name), kind: "mouse", connection: match self.id { 0x821b | 0x822b | 0x824b => "Bluetooth", _ if self.far => "2.4 GHz", _ => "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}
/// Everything is told to the first of its three profiles.
const FIRST: u8 = 1;
fn code(rate: u16) -> u8 {
    match rate { 125 => 8, 250 => 4, 500 => 2, 2000 => 32, 4000 => 64, 8000 => 128, _ => 1 }
}
/// One message, with its number in front: for the mouse, how long, which group, which value.
fn frame(group: u8, what: u8, data: &[u8]) -> Vec<u8> {
    let mut b = [&[0, 0, 0, 2, data.len() as u8, group, what], data].concat();
    b.resize(65, 0);
    b
}
fn piece(what: u8, i: u8, data: &[u8]) -> Vec<u8> {
    let mut b = [&[3, what, 0xfb, i, 1], data].concat();
    b.resize(64, 0);
    b
}
fn settings(m: &Mouse, lift: u8, delay: u8) -> Vec<Vec<u8>> {
    let stage = |i: usize| {
        let [low, high] = m.dpi.get(i).map_or([0; 2], |d| ((d / 50) as u16).to_le_bytes());
        [&[low, high], &STAGES[i][..]].concat()
    };
    let rate = match m.polling { 125 => 2, 250 => 3, 500 => 4, _ => 1 };
    let first = [&[m.active - 1, m.dpi.len() as u8, lift, delay, rate, 0], &stage(0)[..]].concat();
    vec![piece(4, 0, &first), piece(4, 1, &[stage(1), stage(2)].concat()), piece(4, 2, &[stage(3), stage(4)].concat()), piece(4, 3, &stage(5))]
}
fn shine(l: &Light) -> Vec<Vec<u8>> {
    let effect = EFFECTS.iter().find(|e| e.0 == l.effect).map_or(0, |e| e.1);
    let single = matches!(effect, 0 | 4 | 5);
    let bright = ((u16::from(l.brightness) * 4 + 50) / 100 * 5) as u8;
    let first = [&[effect, bright, bright, if single { 1 } else { 7 }, [5, 10, 20][usize::from(l.speed)], 20], &(if single { l.color } else { RAINBOW[0] })[..]].concat();
    vec![piece(2, 0, &first), piece(2, 1, &[&[effect], RAINBOW[1..].as_flattened()].concat()), piece(2, 2, &[effect])]
}

trait Pipe {
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self) -> Result<Vec<u8>>;
    fn wait(&self, ms: u64);
}
struct Link<P: Pipe> { pipe: P, model: &'static Model }
impl<P: Pipe> Link<P> {
    /// Tells it something and waits until it says that it has it.
    fn ask(&self, b: &[u8]) -> Result<Vec<u8>> {
        self.pipe.put(b)?;
        for _ in 0..12 {
            self.pipe.wait(60);
            let a = self.pipe.get()?;
            match a.get(1) {
                Some(0xa1) if a.len() >= 65 && a[5..7] == b[5..7] => return Ok(a),
                Some(0xa2 | 0xa3) => return Err(REFUSED.into()),
                // It is still at it, or the mouse is away for a moment.
                Some(0xa0 | 0xa4) => {}
                _ => return Err(STRANGE.into()),
            }
        }
        Err(OFFLINE.into())
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        if self.model.kind == Parts {
            return Err(INVALID.into());
        }
        let mut b = frame(0, 0x83, &[]);
        b[4] = 2;
        let a = self.ask(&b)?;
        // None at all is shown as almost none by its maker.
        Ok((Some(a[8].max(1)).filter(|l| *l <= 100), a[7] == 1))
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let all = self.model.changes(old, new)?;
        if all.is_empty() {
            return Ok(());
        }
        if self.model.kind == Parts {
            return all.iter().try_for_each(|b| {
                self.pipe.put(b)?;
                self.pipe.wait(20);
                Ok(())
            });
        }
        // It has to be awake, and to use the profile that is changed.
        self.battery()?;
        self.ask(&frame(0, 5, &[FIRST]))?;
        self.pipe.wait(120);
        all.iter().try_for_each(|b| self.ask(b).map(|_| ()))
    }
}

struct Wire { device: HidDevice, report: u8 }
impl Pipe for Wire {
    fn put(&self, b: &[u8]) -> Result<()> {
        Features::put(&self.device, b)
    }
    fn get(&self) -> Result<Vec<u8>> {
        Features::get(&self.device, self.report)
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> Option<&'static Model> {
    let m = MICE.iter().find(|m| (m.maker, m.id) == (d.vendor_id(), d.product_id()))?;
    let (pages, report): (&[u16], _) = if m.kind == Parts { (&[0xff00], 3) } else { (&[0xff00, 0xff01, 0xffff], 0) };
    // One that looks the same but has other lengths speaks another language.
    let long = || described(d, |_, caps| caps.FeatureReportByteLength).unwrap_or(0);
    (pages.contains(&d.usage_page()) && reports(d).contains(&report) && if m.kind == Parts { long() >= 64 } else { long() == 65 }).then_some(m)
}
/// A receiver is there even when its mouse is not.
pub(super) fn ours(d: &DeviceInfo) -> bool {
    MICE.iter().any(|m| m.far && m.kind != Parts && (m.maker, m.id) == (d.vendor_id(), d.product_id()))
}
fn link(api: &HidApi, d: &DeviceInfo, model: &'static Model) -> Result<Link<Wire>> {
    Ok(Link { pipe: Wire { device: d.open_device(api).map_err(|_| BUSY)?, report: if model.kind == Parts { 3 } else { 0 } }, model })
}
/// Those that gave a sensible answer once.
static KNOWN: LazyLock<Mutex<HashSet<CString>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<Link<Wire>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let (d, m) = api.device_list().filter(|d| d.path() == t.path.as_c_str()).find_map(|d| Some((d, part(d)?))).ok_or(OFFLINE)?;
    link(&api, d, m)
}
impl Provider for Glorious {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for (d, m) in api.device_list().filter_map(|d| Some((d, part(d)?))) {
            let known = m.kind == Parts || KNOWN.lock().unwrap().contains(d.path());
            if !known && link(api, d, m).and_then(|l| l.battery()).is_err() {
                continue;
            }
            KNOWN.lock().unwrap().insert(d.path().into());
            let id = named("glorious", d);
            found.push(Target { device: m.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver: m.far.then(|| d.path().into()), provider: self });
        }
        KNOWN.lock().unwrap().retain(|path| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        Ok(open(t)?.model.recall(saved.get(&0)))
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, _: &Config, _: &Config) -> Result<()> {
        // It cannot tell what it took, only that it is still there.
        let link = open(t)?;
        if link.model.kind == Parts { Ok(()) } else { link.battery().map(|_| ()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Clone, Copy, PartialEq)]
    enum Mood { Fine, Asleep, Refuses, Mad }
    struct Fake {
        told: RefCell<Vec<Vec<u8>>>,
        last: RefCell<Vec<u8>>,
        busy: Cell<u8>,
        level: Cell<u8>,
        mood: Cell<Mood>,
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            // These would start its update program or part it from its receiver.
            assert!(b[0] == 3 || b.len() == 65 && b[3] == 2 && !(b[5] == 0 && matches!(b[6], 0 | 10)), "{b:02x?}");
            let mut a = b.to_vec();
            if a[0] == 0 && a[5..7] == [0, 0x83] {
                a[7..9].copy_from_slice(&[0, self.level.get()]);
            } else {
                self.told.borrow_mut().push(a.clone());
            }
            *self.last.borrow_mut() = a;
            self.busy.set(2);
            Ok(())
        }
        fn get(&self) -> Result<Vec<u8>> {
            let mut a = self.last.borrow().clone();
            a[1] = match self.mood.get() { Mood::Asleep => 0xa4, Mood::Refuses if self.busy.get() == 0 && a[6] != 0x83 => 0xa2, Mood::Mad => 7, _ if self.busy.get() > 0 => 0xa0, _ => 0xa1 };
            self.busy.set(self.busy.get().saturating_sub(1));
            Ok(a)
        }
        fn wait(&self, _: u64) {}
    }
    fn fake(model: &'static Model) -> Link<Fake> {
        Link { pipe: Fake { told: vec![].into(), last: vec![0; 65].into(), busy: 0.into(), level: 64.into(), mood: Mood::Fine.into() }, model }
    }
    fn of(id: u16) -> Link<Fake> {
        fake(MICE.iter().find(|m| m.id == id).unwrap())
    }
    fn mouse(change: impl Fn(&mut Mouse)) -> impl Fn(&mut Config) {
        move |c| change(c.mouse.as_mut().unwrap())
    }
    fn more(id: &'static str, v: i32) -> impl Fn(&mut Config) {
        move |c| { c.more.insert(id.into(), v); }
    }
    fn light(effect: &'static str, color: [u8; 3], speed: u8, brightness: u8) -> impl Fn(&mut Config) {
        move |c| c.light = Some(Light { effect: effect.into(), color, speed, brightness, keys: vec![] })
    }
    /// What is told, after its profile was chosen.
    fn told(link: &Link<Fake>, change: &dyn Fn(&mut Config)) -> Vec<Vec<u8>> {
        let old = link.model.factory();
        let mut new = old.clone();
        change(&mut new);
        link.pipe.told.borrow_mut().clear();
        link.apply(&old, &new).unwrap();
        let mut told = link.pipe.told.take();
        if link.model.kind != Parts && !told.is_empty() {
            assert_eq!(told.remove(0), frame(0, 5, &[1]));
        }
        assert_eq!(link.model.recall(Some(&new)), new);
        told
    }
    fn long(start: &[u8], n: usize) -> Vec<u8> {
        let mut b = start.to_vec();
        b.resize(n, 0);
        b
    }

    #[test]
    fn every_one_can_be_told_what_it_offers() {
        let mut seen = HashSet::new();
        for m in &MICE {
            let (link, d) = (fake(m), m.device("x".into(), 1));
            let c = m.factory();
            assert!(seen.insert((m.maker, m.id)) && m.fits(&c) && c.mouse.is_some() == d.capabilities.contains(&"dpi"), "{}", m.name);
            assert_eq!(link.battery().ok(), (m.kind != Parts).then_some((Some(64), false)));
            assert!(told(&link, &|_| {}).is_empty());
            for o in &d.limits.more {
                let all: Vec<i32> = if o.names.is_empty() { (o.range[0]..=o.range[1]).step_by(o.range[2] as usize).collect() } else { (0..o.names.len() as i32).collect() };
                all.into_iter().for_each(|v| assert_eq!(told(&link, &more(o.id, v)).is_empty(), c.more[o.id] == v));
            }
            for r in &d.limits.rates {
                assert_eq!(told(&link, &mouse(|m| m.polling = *r)).is_empty(), *r == 1000);
            }
            for e in EFFECTS.iter().filter(|_| m.lit) {
                assert_eq!(told(&link, &light(e.0, [1, 2, 3], 2, 100)).len(), if m.kind == Parts { 3 } else { 1 });
            }
        }
        let empty = of(0x2022);
        empty.pipe.level.set(0);
        assert_eq!(empty.battery().unwrap(), (Some(1), false));
    }

    #[test]
    fn the_words_are_those_of_real_ones() {
        // Recorded from the maker's program with a Model O 2 Pro 4K/8K, there with its second profile.
        let link = of(0x201b);
        let is = |change: &dyn Fn(&mut Config), start: &[u8]| assert_eq!(told(&link, change), [long(&[&[0, 0, 0, 2], start].concat(), 65)]);
        is(&mouse(|m| m.polling = 125), &[3, 1, 10, 1, 8, 8]);
        is(&mouse(|m| m.polling = 2000), &[3, 1, 10, 1, 0x20, 0x20]);
        is(&mouse(|m| m.polling = 8000), &[3, 1, 10, 1, 0x80, 0x40]);
        is(&mouse(|m| m.active = 3), &[2, 1, 2, 1, 3]);
        is(&more("debounce", 4), &[7, 0, 8, 1, 4]);
        is(&more("motion", 0), &[2, 1, 9, 1, 0]);
        let all = told(&link, &mouse(|m| m.dpi[1] = 850));
        assert_eq!(all, [long(&[0, 0, 0, 2, 0x12, 1, 1, 1, 4, 1, 0x90, 1, 0x90, 3, 0x52, 3, 0x52, 6, 0x40, 6, 0x40, 12, 0x80, 12, 0x80], 65), long(&[0, 0, 0, 2, 2, 1, 2, 1, 1], 65)]);

        let link = of(0x2022);
        let is = |change: &dyn Fn(&mut Config), start: &[u8]| assert_eq!(told(&link, change), [long(&[&[0, 0, 0, 2], start].concat(), 65)]);
        is(&mouse(|m| m.polling = 250), &[1, 1, 0, 4]);
        is(&more("lift", 1), &[1, 1, 7, 1]);
        is(&more("debounce", 8), &[1, 0, 8, 1, 8]);
        is(&light("Static", [1, 2, 3], 1, 100), &[8, 2, 0, 1, 255, 4, 0, 0, 1, 2, 3]);
        is(&light("Breathing", [1, 2, 3], 1, 100), &[8, 2, 0, 1, 255, 5, 0, 11, 1, 2, 3]);
        is(&light("Wave", [1, 2, 3], 1, 100), &[5, 2, 0, 1, 255, 8, 0, 110]);
        is(&light("Off", [1, 2, 3], 1, 100), &[5, 2, 0, 1, 255, 0]);

        let link = of(0x822d);
        let all = told(&link, &mouse(|m| (m.polling, m.active) = (500, 2)));
        assert_eq!(all[0], long(&[3, 4, 0xfb, 0, 1, 1, 4, 1, 10, 4, 0, 8, 0, 255, 0, 0], 64));
        assert_eq!(all[1], long(&[3, 4, 0xfb, 1, 1, 16, 0, 0, 0, 255, 32, 0, 0, 255, 0], 64));
        assert_eq!((all.len(), all[3][..7].to_vec()), (4, vec![3, 4, 0xfb, 3, 1, 0, 0]));
        let all = told(&link, &light("Static", [9, 8, 7], 0, 50));
        assert_eq!(all[0], long(&[3, 2, 0xfb, 0, 1, 4, 10, 10, 1, 5, 20, 9, 8, 7], 64));
        assert_eq!((all[1][..9].to_vec(), &all[2]), (vec![3, 2, 0xfb, 1, 1, 4, 255, 127, 0], &long(&[3, 2, 0xfb, 2, 1, 4], 64)));
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for m in &MICE {
            let link = fake(m);
            let old = m.factory();
            let with = |change: &dyn Fn(&mut Config)| { let mut c = old.clone(); change(&mut c); c };
            let mut bad = vec![with(&more("party", 1)), with(&more("debounce", 3)), with(&more("debounce", 18)), with(&more("debounce", -2)), with(&|c| c.sleep = 5), with(&|c| c.profile = 1), with(&|c| c.more.clear())];
            if m.kind != Third {
                bad.extend([
                    with(&mouse(|m| m.dpi = vec![])), with(&mouse(|m| m.dpi = vec![800; 7])), with(&mouse(|m| m.dpi[0] = 50)), with(&mouse(|m| m.dpi[0] = 27_000)), with(&mouse(|m| m.dpi[0] = 801)),
                    with(&mouse(|m| m.active = 0)), with(&mouse(|m| m.active = 5)), with(&mouse(|m| m.polling = 1)), with(&mouse(|m| m.lift = 1)), with(&|c| c.mouse = None),
                ]);
            }
            if m.lit {
                bad.extend([with(&light("Disco", [0; 3], 1, 100)), with(&light("Static", [0; 3], 3, 100)), with(&light("Static", [0; 3], 1, 101)), with(&|c| c.light = None)]);
            }
            for b in &bad {
                assert!(link.apply(&old, b).is_err(), "{} {b:?}", m.name);
                assert_eq!(m.recall(Some(b)), old);
            }
            assert!(m.recall(None) == old && link.pipe.told.borrow().is_empty());
            if m.kind == Parts {
                continue;
            }
            let good = with(&more("debounce", 8));
            for (mood, says) in [(Mood::Asleep, OFFLINE), (Mood::Mad, STRANGE)] {
                link.pipe.mood.set(mood);
                assert_eq!((link.battery().unwrap_err(), link.apply(&old, &good).unwrap_err()), (says.to_string(), says.to_string()));
            }
            assert!(link.pipe.told.borrow().is_empty());
            link.pipe.mood.set(Mood::Refuses);
            assert_eq!(link.apply(&old, &good).unwrap_err(), REFUSED);
        }
    }
}
