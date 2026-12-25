//! Everything of Razer that takes 90 byte messages. What each model understands comes from the
//! device library, which was made from the facts in OpenRazer. No kernel driver required.
use super::*;
use hidapi::{BusType, DeviceInfo, HidApi, HidDevice};
use sha2::{Digest, Sha256};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows::Win32::{Devices::HumanInterfaceDevice::*, Foundation::HANDLE};

pub struct Razer;
const VENDOR: u16 = 0x1532;
const BUSY: &str = "It did not confirm the change. Close Razer Synapse and try again.";
const INVALID: &str = "This model cannot do that.";
const UNCHANGED: &str = "Unchanged";

struct Speed { most: u32, tid: u8 }
struct Polling { newer: bool, tid: u8, again: Option<u8>, rates: Vec<u16> }
struct Shine { family: u8, tid: u8, effects: Vec<&'static str>, zones: Vec<u8> }
struct Model {
    name: &'static str,
    kind: &'static str,
    speed: Option<Speed>,
    polling: Option<Polling>,
    light: Option<Shine>,
    /// Its messages and their transaction.
    brightness: Option<(u8, u8)>,
    battery: Option<u8>,
}

fn row(line: &'static str) -> Option<(u16, Model)> {
    let hex = |s: &str| u8::from_str_radix(s, 16).ok();
    let mut cells = line.split('\t');
    let mut next = || cells.next();
    let id = u16::from_str_radix(next()?, 16).ok()?;
    let kind = match next()? { "m" => "mouse", "k" => "keyboard", _ => "light" };
    let name = next()?;
    let some = |s: &'static str| (s != "-").then(|| s.split(':').collect::<Vec<_>>());
    let speed = some(next()?).and_then(|v| Some(Speed { most: v[0].parse().ok()?, tid: hex(v[1])? }));
    let polling = some(next()?).and_then(|v| Some(Polling {
        newer: v[0] == "2",
        tid: hex(v[1])?,
        again: hex(v[2]).filter(|t| *t != 0),
        rates: v[3].split(',').filter_map(|r| r.parse().ok()).collect(),
    }));
    let light = some(next()?).and_then(|v| Some(Shine {
        family: v[0].as_bytes()[0],
        tid: hex(v[1])?,
        effects: v[2].chars().filter_map(|c| Some(match c {
            'S' => "Static", 'C' => "Cycle", 'W' => "Wave", 'B' => "Breathing", 'O' => "Off", _ => return None,
        })).collect(),
        zones: v[3].split(',').filter_map(|z| z.parse().ok()).collect(),
    }));
    let brightness = some(next()?).and_then(|v| Some((v[0].as_bytes()[0], hex(v[1])?)));
    let battery = some(next()?).and_then(|v| hex(v[0]));
    Some((id, Model { name, kind, speed, polling, light, brightness, battery }))
}
static MODELS: LazyLock<BTreeMap<u16, Model>> =
    LazyLock::new(|| include_str!("../../data/razer.tsv").lines().filter(|l| !l.starts_with('#')).filter_map(row).collect());

// Do not probe the keyboard and mouse input collections with output packets.
fn control_collection(d: &DeviceInfo) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().access_mode(0).open(d.path().to_string_lossy().as_ref()) else {
        return false;
    };
    let mut data = PHIDP_PREPARSED_DATA::default();
    let mut caps = HIDP_CAPS::default();
    unsafe {
        if HidD_GetPreparsedData(HANDLE(file.as_raw_handle()), &mut data) == 0 {
            return false;
        }
        let ok = HidP_GetCaps(data, &mut caps).is_ok();
        HidD_FreePreparsedData(data);
        ok && caps.FeatureReportByteLength == 91
    }
}

/// Transaction, class, command and arguments.
type Message = (u8, u8, u8, Vec<u8>);
fn report((tid, class, command, args): &Message) -> [u8; 91] {
    let mut b = [0; 91];
    b[2] = *tid;
    b[6] = args.len() as u8;
    b[7] = *class;
    b[8] = *command;
    b[9..9 + args.len()].copy_from_slice(args);
    b[89] = b[3..89].iter().fold(0, |x, y| x ^ y);
    b
}
/// None while it is still working on it.
fn answer(request: &[u8; 91], b: &[u8; 91]) -> Option<Result<[u8; 80]>> {
    if b[7..9] != request[7..9] {
        return None;
    }
    match b[1] {
        2 => Some(Ok(b[9..89].try_into().unwrap())),
        // The receiver is there, but not what belongs to it.
        4 => Some(Err(OFFLINE.into())),
        3 | 5 => Some(Err(BUSY.into())),
        _ => None,
    }
}

trait Wire {
    fn put(&self, b: &[u8; 91]) -> Result<()>;
    fn get(&self) -> Result<[u8; 91]>;
}
impl Wire for HidDevice {
    fn put(&self, b: &[u8; 91]) -> Result<()> {
        self.send_feature_report(b).map_err(|_| OFFLINE.into())
    }
    fn get(&self) -> Result<[u8; 91]> {
        let mut b = [0; 91];
        let n = self.get_feature_report(&mut b).map_err(|_| OFFLINE)?;
        (n >= 90).then_some(b).ok_or_else(|| OFFLINE.into())
    }
}
struct Link<W> {
    wire: W,
    model: &'static Model,
}
fn open(t: &Target) -> Result<Link<HidDevice>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.vendor_id() == VENDOR && d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    let model = MODELS.get(&d.product_id()).filter(|_| control_collection(d)).ok_or(OFFLINE)?;
    let wire = d.open_device(&api).map_err(|_| "Another program is using it. Close Razer Synapse and try again.")?;
    Ok(Link { wire, model })
}

const NAME: [u8; 2] = [0, 0x81];
impl<W: Wire> Link<W> {
    fn send(&self, m: &Message) -> Result<[u8; 80]> {
        let request = report(m);
        self.wire.put(&request)?;
        // By cable it takes a moment, through a receiver up to half a second.
        for wait in [2, 5, 10, 20, 40, 60, 100, 200, 200] {
            std::thread::sleep(Duration::from_millis(wait));
            if let Some(done) = answer(&request, &self.wire.get()?) {
                return done;
            }
        }
        Err(BUSY.into())
    }
    fn mouse(&self) -> Result<Option<Mouse>> {
        let Some(s) = &self.model.speed else { return Ok(None) };
        let a = self.send(&(s.tid, 4, 0x85, vec![0; 7]))?;
        let dpi: Vec<u32> = [1, 3].map(|i| u16::from_be_bytes([a[i], a[i + 1]]) as u32).into();
        if dpi.iter().any(|d| !(50..=50_000).contains(d)) {
            return Err("Its speed could not be read.".into());
        }
        let polling = match &self.model.polling {
            None => 0,
            Some(p) => {
                let (command, most, at) = if p.newer { (0xc0, 8000, 1) } else { (0x85, 1000, 0) };
                let code = self.send(&(p.tid, 0, command, vec![0]))?[at] as u16;
                (code != 0).then(|| most / code).ok_or("Its polling rate could not be read.")?
            }
        };
        Ok(Some(Mouse { dpi, active: 0, polling, lift: 0, snapping: false }))
    }
    /// Newer ones have several profiles, and the light belongs to the one in use.
    fn storage(&self, family: u8, tid: u8) -> Result<u8> {
        if family == b'a' { Ok(self.send(&(tid, 5, 0x84, vec![0]))?[0].max(1)) } else { Ok(1) }
    }
    fn brightness(&self) -> Result<Option<u8>> {
        let (Some((family, tid)), Some(l)) = (self.model.brightness, &self.model.light) else { return Ok(None) };
        let zone = l.zones[0];
        let store = self.storage(family, tid)?;
        let b = match family {
            b'b' => self.send(&(tid, 14, 0x84, vec![1, 0]))?[1],
            b's' => self.send(&(tid, 3, 0x83, vec![1, zone, 0]))?[2],
            _ => self.send(&(tid, 15, 0x84, vec![store, zone, 0]))?[2],
        };
        Ok(Some(((u16::from(b) * 100 + 127) / 255) as u8))
    }
    fn read(&self, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let mouse = self.mouse()?;
        let brightness = self.brightness()?;
        let light = self.model.light.as_ref().map(|l| {
            let last = saved.get(&0).and_then(|c| c.light.as_ref());
            Light {
                effect: last.map_or(UNCHANGED.into(), |v| v.effect.clone()),
                color: last.map_or([74, 164, 255], |v| v.color),
                brightness: brightness.unwrap_or(100),
                speed: 1,
                keys: vec![],
            }
            // Asks something, so that it is known to be there.
            .also(|| (mouse.is_none() && brightness.is_none()).then(|| self.send(&(l.tid, NAME[0], NAME[1], vec![0; 2]))))
        });
        Ok(Config { mouse, light: light.transpose()?, ..Default::default() })
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        // All of it is checked before any of it is sent.
        let store = match &self.model.light {
            Some(l) if old.light != new.light => self.storage(l.family, l.tid)?,
            _ => 1,
        };
        commands(self.model, store, old, new)?.iter().try_for_each(|m| self.send(m).map(drop))
    }
}
trait Also: Sized {
    fn also<T>(self, check: impl FnOnce() -> Option<Result<T>>) -> Result<Self> {
        check().transpose().map(|_| self)
    }
}
impl Also for Light {}

fn commands(model: &Model, store: u8, old: &Config, new: &Config) -> Result<Vec<Message>> {
    let mut out: Vec<Message> = vec![];
    if new != &(Config { mouse: new.mouse.clone(), light: new.light.clone(), ..Default::default() }) {
        return Err(INVALID.into());
    }
    if old.mouse != new.mouse {
        let (a, b, s) = match (&old.mouse, &new.mouse, &model.speed) {
            (Some(a), Some(b), Some(s)) => (a, b, s),
            _ => return Err(INVALID.into()),
        };
        if b != &(Mouse { dpi: b.dpi.clone(), polling: b.polling, ..a.clone() }) || b.dpi.len() != 2 {
            return Err(INVALID.into());
        }
        if a.dpi != b.dpi {
            if b.dpi.iter().any(|d| !(100..=s.most).contains(d)) {
                return Err(INVALID.into());
            }
            let [[a, b], [c, d]] = [b.dpi[0], b.dpi[1]].map(|d| (d as u16).to_be_bytes());
            out.push((s.tid, 4, 5, vec![1, a, b, c, d, 0, 0]));
        }
        if a.polling != b.polling {
            let p = model.polling.as_ref().filter(|p| p.rates.contains(&b.polling)).ok_or(INVALID)?;
            if p.newer {
                let code = (8000 / b.polling) as u8;
                out.push((p.tid, 0, 0x40, vec![0, code]));
                out.extend(p.again.map(|tid| (tid, 0, 0x40, vec![1, code])));
            } else {
                out.push((p.tid, 0, 5, vec![(1000 / b.polling) as u8]));
            }
        }
    }
    if old.light != new.light {
        let (Some(a), Some(b), Some(s)) = (&old.light, &new.light, &model.light) else { return Err(INVALID.into()) };
        if !b.keys.is_empty() || b.brightness > 100 || b.speed != 1 {
            return Err(INVALID.into());
        }
        if a.effect != b.effect || a.color != b.color {
            let effect = s.effects.iter().find(|e| **e == b.effect).ok_or("Choose an effect first.")?;
            let [r, g, blue] = b.color;
            if s.family == b'm' {
                out.push((s.tid, 3, 10, match *effect {
                    "Static" => vec![6, r, g, blue],
                    "Cycle" => vec![4],
                    "Wave" => vec![1, 1],
                    "Breathing" => vec![3, 1, r, g, blue, 0, 0, 0],
                    _ => vec![0],
                }));
            } else {
                for &z in &s.zones {
                    out.push((s.tid, 15, 2, match *effect {
                        "Static" => vec![store, z, 1, 0, 0, 1, r, g, blue],
                        "Cycle" => vec![store, z, 3, 0, 0, 0],
                        "Wave" => vec![store, z, 4, 1, 0x28, 0],
                        "Breathing" => vec![store, z, 2, 1, 0, 1, r, g, blue],
                        _ => vec![store, z, 0, 0, 0, 0],
                    }));
                }
            }
        }
        if a.brightness != b.brightness {
            let (family, tid) = model.brightness.ok_or(INVALID)?;
            let level = ((u16::from(b.brightness) * 255 + 50) / 100) as u8;
            if family == b'b' {
                out.push((tid, 14, 4, vec![1, level]));
            } else {
                let class = if family == b's' { 3 } else { 15 };
                let command = if family == b's' { 3 } else { 4 };
                out.extend(s.zones.iter().map(|&z| (tid, class, command, vec![store, z, level])));
            }
        }
    }
    Ok(out)
}

impl Model {
    fn wireless(&self) -> bool {
        self.battery.is_some() && !self.name.ends_with("(Wired)")
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let mut capabilities = vec![];
        let mut can = |what, does: bool| if does { capabilities.push(what) };
        can("dpi", self.speed.is_some());
        can("axes", self.speed.is_some());
        can("polling", self.polling.is_some());
        can("lighting", self.light.is_some());
        can("sync", self.light.is_some());
        can("recalled", self.light.is_some());
        can("brightness", self.brightness.is_some());
        can("battery", self.battery.is_some());
        let name = ["(Wired)", "(Wireless)", "(Receiver)"].iter().fold(self.name, |n, s| n.trim_end_matches(s)).trim();
        let built_in = name.starts_with("Blade") || name.starts_with("Book");
        Device {
            id,
            model: format!("Razer {name}"),
            kind: self.kind,
            connection: if built_in { "Built in" } else if self.wireless() { "2.4 GHz" } else { "USB" },
            revision: format!("{revision:04X}"),
            battery: None,
            charging: false,
            capabilities,
            limits: Limits {
                dpi: self.speed.as_ref().map_or([0; 3], |s| [100, s.most, 50]),
                stages: vec![],
                rates: self.polling.as_ref().map_or(vec![], |p| p.rates.clone()),
                effects: self.light.as_ref().map_or(vec![], |l| l.effects.clone()),
                tool: Some(("synapse", "Razer Synapse")),
            },
            profiles: 1,
            rules: Rules::default(),
            error: None,
        }
    }
}

impl Provider for Razer {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut seen = HashMap::new();
        let mut found: Vec<_> = api
            .device_list()
            .filter(|d| d.vendor_id() == VENDOR && !matches!(d.bus_type(), BusType::Bluetooth))
            .filter_map(|d| Some((d, MODELS.get(&d.product_id())?)))
            .filter(|(d, _)| control_collection(d))
            .collect();
        found.sort_by_key(|(d, _)| d.interface_number());
        // One device may offer this on several interfaces. The first one is enough.
        found.retain(|(d, _)| *seen.entry(d.product_id()).or_insert(d.interface_number()) == d.interface_number());
        found
            .into_iter()
            .map(|(d, model)| {
                let hash: String = Sha256::digest(d.path().to_bytes()).iter().map(|b| format!("{b:02x}")).collect();
                let id = format!("razer-{hash}");
                Target {
                    physical: id.clone(),
                    path: d.path().into(),
                    report: 0,
                    receiver: None,
                    provider: self,
                    device: model.device(id, d.release_number()),
                }
            })
            .collect()
    }
    fn battery(&self, t: &Target) -> Result<(u8, bool)> {
        let link = open(t)?;
        let tid = link.model.battery.ok_or(INVALID)?;
        let [level, charging] = [link.send(&(tid, 7, 0x80, vec![0, 0]))?[1], link.send(&(tid, 7, 0x84, vec![0, 0]))?[1]];
        Ok((((u16::from(level) * 100 + 127) / 255) as u8, charging == 1))
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        open(t)?.read(saved)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        open(t)?.verify(new)
    }
}
impl<W: Wire> Link<W> {
    fn verify(&self, new: &Config) -> Result<()> {
        let level = self.brightness()?;
        if self.mouse()? != new.mouse || level.is_some() && level != new.light.as_ref().map(|l| l.brightness) {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Keeps what it is told, one value for each command and zone, and only knows its own messages.
    struct Fake {
        model: &'static Model,
        kept: RefCell<HashMap<(u8, u8, u8), Vec<u8>>>,
        last: RefCell<([u8; 91], u8)>,
        silent: bool,
    }
    impl Wire for Fake {
        fn put(&self, b: &[u8; 91]) -> Result<()> {
            assert_eq!(b[89], b[3..89].iter().fold(0, |x, y| x ^ y));
            *self.last.borrow_mut() = (*b, 0);
            Ok(())
        }
        fn get(&self) -> Result<[u8; 91]> {
            let mut last = self.last.borrow_mut();
            let mut b = last.0;
            last.1 += 1;
            // Every answer takes a second look.
            if last.1 < 2 || self.silent {
                b[1] = if self.silent { 4 } else { 1 };
                return Ok(b);
            }
            let (class, command) = (b[7], b[8]);
            let zoned = class == 15 || class == 3 && command & 0x7f == 3;
            let key = (class, command & 0x7f, if zoned { b[10] } else { 0 });
            let mut kept = self.kept.borrow_mut();
            if command & 0x80 == 0 {
                kept.insert(key, b[9..89].to_vec());
            } else if let Some(v) = kept.get(&key) {
                b[9..89].copy_from_slice(v);
            }
            b[1] = 2;
            Ok(b)
        }
    }
    fn fake(model: &'static Model) -> Link<Fake> {
        let mut kept = HashMap::from([((4, 5, 0), vec![1, 3, 32, 3, 32]), ((0, 5, 0), vec![1]), ((0, 0x40, 0), vec![0, 8]), ((5, 4, 0), vec![2])]);
        kept.values_mut().for_each(|v| v.resize(80, 0));
        Link { model, wire: Fake { model, kept: kept.into(), last: ([0; 91], 0).into(), silent: false } }
    }

    #[test]
    fn every_model_keeps_what_it_is_told() {
        assert!(MODELS.len() > 200);
        std::thread::scope(|s| {
            let all: Vec<_> = MODELS.iter().collect();
            for some in all.chunks(all.len() / 12 + 1) {
                let some = some.to_vec();
                s.spawn(move || some.into_iter().for_each(|(id, m)| works(*id, m)));
            }
        });
    }
    fn works(id: u16, m: &'static Model) {
        let link = fake(m);
        assert_eq!(link.wire.model.name, m.name);
        let d = m.device("x".into(), 0);
        assert!(!d.model.contains("(Wire"), "{}", d.model);
        let old = link.read(&BTreeMap::new()).unwrap();
        assert_eq!((old.mouse.is_some(), old.light.is_some()), (m.speed.is_some(), m.light.is_some()), "{id:04x}");
        let mut new = old.clone();
        if let Some(v) = &mut new.mouse {
            v.dpi = vec![m.speed.as_ref().unwrap().most, 450];
            v.polling = d.limits.rates.last().copied().unwrap_or(0);
        }
        for effect in &d.limits.effects {
            if let Some(l) = &mut new.light {
                (l.effect, l.color) = (effect.to_string(), [1, 2, 3]);
                l.brightness = if m.brightness.is_some() { 40 } else { 100 };
            }
            link.apply(&old, &new).unwrap_or_else(|e| panic!("{id:04x} {effect} {e}"));
            link.verify(&new).unwrap_or_else(|e| panic!("{id:04x} {effect} {e}"));
        }
        if d.limits.effects.is_empty() {
            link.apply(&old, &new).unwrap();
            link.verify(&new).unwrap();
        }
        // Nothing beyond its limits is ever sent.
        let sent = *link.wire.last.borrow();
        let mut wrong = vec![Config { sleep: 5, ..new.clone() }, Config { profile: 1, ..new.clone() }];
        wrong.extend(new.mouse.iter().flat_map(|v| {
            let with = |dpi: u32, polling| Mouse { dpi: vec![dpi, 800], polling, ..v.clone() };
            [with(50, v.polling), with(d.limits.dpi[1] + 1, v.polling), with(800, 333), Mouse { lift: 1, ..v.clone() }]
        }.map(|v| Config { mouse: Some(v), ..new.clone() })));
        wrong.extend(new.light.iter().flat_map(|l| {
            [Light { effect: "Party".into(), ..l.clone() }, Light { brightness: 101, ..l.clone() }, Light { keys: vec![[0; 3]], ..l.clone() }]
        }.map(|l| Config { light: Some(l), ..new.clone() })));
        assert!(wrong.iter().all(|w| commands(m, 1, &new, w).is_err()), "{id:04x}");
        assert_eq!(sent, *link.wire.last.borrow());
    }

    #[test]
    fn one_that_sleeps_is_offline() {
        let mut link = fake(&MODELS[&0x007b]);
        link.wire.silent = true;
        assert_eq!(link.read(&BTreeMap::new()).unwrap_err(), OFFLINE);
    }

    #[test]
    fn known_messages_stay_as_they_were() {
        let m = &MODELS[&0x0084];
        assert_eq!((m.name, m.speed.as_ref().unwrap().tid), ("DeathAdder V2", 0x3f));
        assert_eq!(report(&(0x3f, 4, 5, vec![1, 3, 32, 3, 32, 0, 0]))[89], 7);
        assert!(!MODELS.contains_key(&0x1234));
        let mut b = report(&(0x3f, 4, 5, vec![0; 7]));
        let request = b;
        assert!(answer(&request, &b).is_none(), "not done yet");
        b[1] = 2;
        assert!(answer(&request, &b).unwrap().is_ok());
        b[8] = 0;
        assert!(answer(&request, &b).is_none(), "about something else");
    }
}
