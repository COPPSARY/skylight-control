//! Corsair's mice and keyboards since 2019, on a cable or behind a receiver. All of them speak one
//! language: numbered values that can be asked for and set, and small files for the stored profiles.
//! Facts from OpenLinkHub, ckb-next, OpenRGB and the recordings of OpenMouse.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::sync::LazyLock;

const INVALID: &str = "This model cannot do that.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const CORSAIR: u16 = 0x1b1c;
const RECEIVERS: [u16; 9] = [0x1b62, 0x1b65, 0x1b66, 0x1b7f, 0x1b81, 0x1ba6, 0x1bdc, 0x2b00, 0x1b51];

/// The numbered values.
const POLLING: u8 = 1;
const BRIGHT: u8 = 2;
const MODE: u8 = 3;
const LIFT: u8 = 6;
const SNAP: u8 = 7;
const LEVEL: u8 = 0x0f;
const POWER: u8 = 0x10;
const MAKER: u8 = 0x11;
const PRODUCT: u8 = 0x12;
const MASK: u16 = 0x1f;
const LIVE: u8 = 0x21;
const PAIRED: u8 = 0x36;
const COARSE: u8 = 0x44;
const STAGE: u8 = 0x4f;
/// It works by what it has stored, or a program drives it.
const BY_ITSELF: u16 = 1;
const DRIVEN: u16 = 2;
/// What a mouse says while a file or a value is closed in the state it is in.
const REFUSED: u8 = 3;
const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];

struct Kind {
    products: Vec<u16>,
    mouse: bool,
    name: String,
    dpi: [u32; 2],
    fastest: usize,
}
static KINDS: LazyLock<Vec<Kind>> = LazyLock::new(|| {
    let line = |l: &str| {
        let f: Vec<&str> = l.split('|').collect();
        let mut dpi = f[3].split(' ').filter_map(|n| n.parse().ok());
        Kind {
            products: f[0].split(' ').map(|p| u16::from_str_radix(p, 16).unwrap()).collect(),
            mouse: f[1] == "m",
            name: format!("Corsair {}", f[2]),
            dpi: [dpi.next().unwrap_or(0), dpi.next().unwrap_or(0)],
            fastest: f[4].trim().parse().unwrap(),
        }
    };
    include_str!("../../data/corsair.txt").lines().filter(|l| !l.starts_with('#')).map(line).collect()
});
fn library(product: u16) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.products.contains(&product))
}

/// Why something was not done.
#[derive(Debug, PartialEq)]
enum Fault {
    Refused(u8),
    Silent,
    Other(String),
}
impl From<Fault> for String {
    fn from(f: Fault) -> String {
        match f {
            Fault::Refused(_) => "It did not accept this. Nothing else was changed.".into(),
            Fault::Silent => OFFLINE.into(),
            Fault::Other(why) => why,
        }
    }
}
type Answer<T> = std::result::Result<T, Fault>;

trait Pipe {
    /// How long one message is.
    fn size(&self) -> usize;
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>>;
    fn wait(&self, ms: u64);
}

fn word(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |w| u16::from_le_bytes([w[0], w[1]]))
}

/// The settings of a stored profile: numbers, each with what it holds.
#[derive(Clone, Debug, PartialEq)]
struct Table(Vec<(u16, u32)>);
impl Table {
    fn of(b: &[u8]) -> Option<Self> {
        let rows = b.get(4..)?;
        if b[..2] != [0x3d, 0xd4] || rows.len() != word(b, 2) as usize * 6 {
            return None;
        }
        Some(Self(rows.as_chunks::<6>().0.iter().map(|r| (word(r, 0), u32::from_le_bytes([r[2], r[3], r[4], r[5]]))).collect()))
    }
    fn bytes(&self) -> Vec<u8> {
        let mut b = vec![0x3d, 0xd4];
        b.extend((self.0.len() as u16).to_le_bytes());
        for (id, value) in &self.0 {
            b.extend(id.to_le_bytes());
            b.extend(value.to_le_bytes());
        }
        b
    }
    fn get(&self, id: u16) -> Option<u32> {
        self.0.iter().find(|r| r.0 == id).map(|r| r.1)
    }
    fn set(&mut self, id: u16, to: u32) {
        self.0.iter_mut().filter(|r| r.0 == id).for_each(|r| r.1 = to);
    }
    /// Where the speeds of a stage are: older ones hold both ways, newer ones one for both.
    fn stage(&self, i: u16) -> Option<Vec<u16>> {
        let ids = if self.get(0x23).is_some() { vec![0x23 + i * 2, 0x24 + i * 2] } else { vec![0x18 + i] };
        ids.iter().all(|id| self.get(*id).is_some()).then_some(ids)
    }
    /// The stages in use.
    fn used(&self) -> Vec<u16> {
        let mask = self.get(MASK).unwrap_or(0);
        (0..5).filter(|i| mask >> i & 1 == 1).collect()
    }
    fn speed(&self, i: u16) -> u32 {
        self.stage(i).and_then(|ids| self.get(ids[0])).unwrap_or(0)
    }
    /// Whether all of it is understood.
    fn good(&self, [least, most]: [u32; 2]) -> bool {
        let used = self.used();
        !used.is_empty() && used.iter().all(|i| (least..=most).contains(&self.speed(*i)))
    }
    /// How many stages there is room for, or none where some are left out in between.
    fn room(&self) -> u16 {
        let used = self.used();
        if used.iter().enumerate().any(|(i, s)| i != *s as usize) {
            return 0;
        }
        (0..5).take_while(|i| self.stage(*i).is_some()).count() as u16
    }
}

/// A stored light, for some of its parts.
#[derive(Clone, Debug, PartialEq)]
enum Lamp {
    Static(u8, Rgb, Vec<u8>),
    Cycle(u8, u8, Vec<u8>),
}
impl Lamp {
    fn of(b: &[u8]) -> Option<Self> {
        let lamp = match *b {
            [0x7e, 0x20, 1, 0, 0, 0, 1, full, b, g, r, _, ref parts @ ..] => Self::Static(full, [r, g, b], parts.to_vec()),
            [0x02, 0xa4, speed @ 1..=3, way, 0, 0, 0, _, ref parts @ ..] => Self::Cycle(speed, way, parts.to_vec()),
            _ => return None,
        };
        // Nothing in it that would be lost.
        (lamp.bytes() == b).then_some(lamp)
    }
    fn bytes(&self) -> Vec<u8> {
        let (mut b, parts) = match self {
            Self::Static(full, [r, g, b], parts) => (vec![0x7e, 0x20, 1, 0, 0, 0, 1, *full, *b, *g, *r], parts),
            Self::Cycle(speed, way, parts) => (vec![0x02, 0xa4, *speed, *way, 0, 0, 0], parts),
        };
        b.push(parts.len() as u8);
        b.extend(parts);
        b
    }
}

/// All that it holds and that is understood.
#[derive(Clone, Debug, Default, PartialEq)]
struct Held {
    values: BTreeMap<u8, u16>,
    /// The first page of the profile and its settings, each with its number.
    head: Option<(u16, Vec<u8>)>,
    table: Option<(u16, Table)>,
    lamps: Vec<(u16, Lamp)>,
}
#[derive(Clone, Debug, PartialEq)]
enum Step {
    Set(u8, u16),
    File(u16, Vec<u8>),
}

#[derive(Clone)]
struct Model {
    kind: &'static Kind,
    air: bool,
    /// Its files open only while it is driven.
    closed: bool,
    first: Held,
}
impl Model {
    fn rates(&self) -> Vec<u16> {
        let known = !self.air && self.first.values.get(&POLLING).is_some_and(|v| (1..=self.kind.fastest as u16).contains(v));
        if known { RATES[..self.kind.fastest].to_vec() } else { vec![] }
    }
    fn lifts(&self) -> bool {
        self.first.values.get(&LIFT).is_some_and(|v| (2..=6).contains(v))
    }
    fn snaps(&self) -> bool {
        self.first.values.get(&SNAP).is_some_and(|v| *v < 2)
    }
    /// Which of the two ways to say how bright it is, and its highest number.
    fn bright(&self) -> Option<(u8, u32)> {
        [(BRIGHT, 1000), (COARSE, 3)].into_iter().find(|(id, most)| self.first.values.get(id).is_some_and(|v| *v as u32 <= *most))
    }
    fn staged(&self) -> bool {
        self.first.table.is_some() && self.first.values.contains_key(&STAGE)
    }

    fn device(&self, id: String, revision: u16) -> Device {
        let (dpi, lamps, bright) = (self.first.table.is_some(), !self.first.lamps.is_empty(), self.bright().is_some());
        let rates = self.rates();
        let choice = |id, name, note, names: &[&'static str]| Choice { id, name, note, names: names.to_vec(), range: [0; 3], unit: "" };
        let more: Vec<Choice> = [
            self.lifts().then(|| choice("lift", "Lift-off distance", "How high it can be lifted and still move the pointer.", &["Low", "Medium", "High"])),
            self.snaps().then(|| choice("snap", "Angle snapping", "Straightens lines that are almost straight.", &["Off", "On"])),
        ].into_iter().flatten().collect();
        let capabilities = [
            ("battery", self.first.values.contains_key(&LEVEL)), ("dpi", dpi), ("polling", !rates.is_empty()), ("lighting", lamps || bright), ("brightness", bright),
            ("speed", lamps), ("plain", !lamps), ("more", !more.is_empty()),
        ];
        let some = dpi || bright || lamps || !rates.is_empty() || !more.is_empty();
        let room = self.first.table.as_ref().map_or(0, |t| t.1.room() as u8);
        Device {
            id, model: self.kind.name.clone(), kind: if self.kind.mouse { "mouse" } else { "keyboard" }, connection: if self.air { "2.4 GHz" } else { "USB" },
            revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1 && (some || c.0 == "battery")).map(|c| c.0).collect(),
            limits: Limits {
                dpi: [self.kind.dpi[0], self.kind.dpi[1], 50], stages: (1..=room).collect(), rates,
                effects: if lamps { vec!["Static".into(), "Cycle".into()] } else { vec![] }, more, ..Default::default()
            },
            profiles: 1, rules: Rules::default(), error: None,
        }
    }

    fn config(&self, held: &Held) -> Config {
        let stored = |id: u8| held.table.as_ref().and_then(|t| t.1.get(id as u16)).or(held.values.get(&id).map(|v| *v as u32)).unwrap_or(0) as i32;
        let mut more = BTreeMap::new();
        if self.lifts() {
            more.insert("lift".to_string(), if (2..=4).contains(&stored(LIFT)) { stored(LIFT) - 2 } else { -1 });
        }
        if self.snaps() {
            more.insert("snap".to_string(), stored(SNAP));
        }
        let table = held.table.as_ref().map(|t| &t.1);
        let used = table.map(Table::used).unwrap_or_default();
        let stage = held.values.get(&STAGE).and_then(|s| used.iter().position(|u| u == s)).unwrap_or(0);
        let rates = self.rates();
        let mouse = (table.is_some() || !rates.is_empty()).then(|| Mouse {
            dpi: used.iter().filter_map(|i| table.map(|t| t.speed(*i))).collect(),
            active: stage as u8 + 1,
            polling: held.values.get(&POLLING).and_then(|v| rates.get((*v as usize).wrapping_sub(1))).copied().unwrap_or(0),
            lift: 0,
            snapping: false,
        });
        let brightness = self.bright().map_or(100, |(id, most)| ((held.values.get(&id).copied().unwrap_or(0) as u32 * 100 + most / 2) / most).min(100) as u8);
        let look = |l: &Lamp| match l {
            Lamp::Static(_, color, _) => ("Static", *color, 1),
            Lamp::Cycle(speed, ..) => ("Cycle", [255; 3], speed - 1),
        };
        let light = match held.lamps.first() {
            None => ("Unchanged", [255; 3], 1),
            // Its parts have their own.
            Some((_, l)) if held.lamps.iter().any(|(_, o)| look(o) != look(l)) => ("Unchanged", look(l).1, 1),
            Some((_, l)) => look(l),
        };
        let light = (self.bright().is_some() || !held.lamps.is_empty()).then(|| Light { effect: light.0.into(), color: light.1, speed: light.2, brightness, keys: vec![] });
        Config { mouse, light, more, ..Default::default() }
    }

    /// What has to be told so that it holds the new settings and all else stays as it is.
    fn steps(&self, held: &Held, new: &Config) -> Result<Vec<Step>> {
        let now = self.config(held);
        let same = Config { mouse: new.mouse.clone(), light: new.light.clone(), more: new.more.clone(), ..now.clone() };
        if same != *new || new.mouse.is_some() != now.mouse.is_some() || new.light.is_some() != now.light.is_some() || !new.more.keys().eq(now.more.keys()) {
            return Err(INVALID.into());
        }
        let (mut values, mut files, mut last) = (vec![], vec![], vec![]);
        let mut table = held.table.clone();
        for (name, id, first, most) in [("lift", LIFT, 2, 2), ("snap", SNAP, 0, 1)] {
            let Some(to) = new.more.get(name).filter(|to| now.more.get(name) != Some(*to)) else { continue };
            if !(0..=most).contains(to) {
                return Err(INVALID.into());
            }
            values.push(Step::Set(id, (to + first) as u16));
            if let Some((_, t)) = &mut table {
                t.set(id as u16, (to + first) as u32);
            }
        }
        if let (Some(m), Some(was)) = (&new.mouse, &now.mouse) {
            if (m.lift, m.snapping) != (0, false) || m.active == 0 || m.active as usize > m.dpi.len().max(1) {
                return Err(INVALID.into());
            }
            if m.polling != was.polling {
                let at = self.rates().iter().position(|r| *r == m.polling).ok_or(INVALID)?;
                last.push(Step::Set(POLLING, at as u16 + 1));
            }
            let mut stages = vec![];
            if let Some((_, t)) = &mut table {
                stages = t.used();
                if m.dpi.len() != stages.len() {
                    if m.dpi.is_empty() || m.dpi.len() > t.room() as usize {
                        return Err(INVALID.into());
                    }
                    stages = (0..m.dpi.len() as u16).collect();
                    let mask = t.get(MASK).unwrap_or(0);
                    t.set(MASK, mask & !0x1f | ((1 << m.dpi.len()) - 1));
                }
                for (i, dpi) in stages.iter().zip(&m.dpi).filter(|(i, d)| t.speed(**i) != **d).map(|(i, d)| (*i, *d)).collect::<Vec<_>>() {
                    if !(self.kind.dpi[0]..=self.kind.dpi[1]).contains(&dpi) {
                        return Err(INVALID.into());
                    }
                    t.stage(i).ok_or(INVALID)?.into_iter().for_each(|id| t.set(id, dpi));
                }
            } else if !m.dpi.is_empty() {
                return Err(INVALID.into());
            }
            if m.active != was.active && !self.staged() {
                return Err(INVALID.into());
            }
            // A new speed counts only once its stage is chosen again.
            if self.staged() && (m.active != was.active || table != held.table) {
                last.insert(0, Step::Set(STAGE, stages[m.active as usize - 1]));
            }
        }
        if let (Some((id, t)), Some((page, head)), true) = (&table, &held.head, table != held.table) {
            files.push(Step::File(*id, t.bytes()));
            // It takes the settings over when the profile has a new number.
            let mut head = head.clone();
            let number = (word(head.as_slice(), 2) % 0xffff + 1).to_le_bytes();
            head[2..4].copy_from_slice(&number);
            files.push(Step::File(*page, head));
        }
        if let (Some(l), Some(was)) = (&new.light, &now.light) {
            if l.brightness > 100 || l.speed > 2 || !l.keys.is_empty() {
                return Err(INVALID.into());
            }
            if l.brightness != was.brightness {
                let (id, most) = self.bright().ok_or(INVALID)?;
                let to = ((l.brightness as u32 * most + 50) / 100) as u16;
                // Some have only few steps.
                if held.values.get(&id) != Some(&to) {
                    values.push(Step::Set(id, to));
                }
            }
            if (&l.effect, l.color, l.speed) != (&was.effect, was.color, was.speed) {
                if held.lamps.is_empty() {
                    return Err(INVALID.into());
                }
                for (id, lamp) in &held.lamps {
                    let (full, way, parts) = match lamp {
                        Lamp::Static(full, _, parts) => (if *full == 0 { 100 } else { *full }, 4, parts),
                        Lamp::Cycle(_, way, parts) => (100, *way, parts),
                    };
                    let to = match l.effect.as_str() {
                        "Static" => Lamp::Static(full, l.color, parts.clone()),
                        "Cycle" => Lamp::Cycle(l.speed + 1, way, parts.clone()),
                        _ => return Err(if l.effect == "Unchanged" { "Choose an effect first." } else { INVALID }.into()),
                    };
                    if to != *lamp {
                        files.push(Step::File(*id, to.bytes()));
                    }
                }
            }
        }
        // It may leave for a moment after a new polling rate.
        Ok(values.into_iter().chain(files).chain(last).collect())
    }
}

/// Its path, and 0 for what the cable leads to or a place behind a receiver.
type Place = (CString, u8);
/// Those that are still driven because the way back failed.
static OWED: LazyLock<Mutex<HashSet<Place>>> = LazyLock::new(Mutex::default);

struct Link<P> {
    pipe: P,
    slot: u8,
    name: Place,
}
impl<P: Pipe> Link<P> {
    fn ask(&self, body: &[u8]) -> Answer<Vec<u8>> {
        let other = Fault::Other;
        while self.pipe.get(0).map_err(other)?.is_some() {}
        let mut b = vec![8 | self.slot];
        b.extend(body);
        b.resize(self.pipe.size(), 0);
        self.pipe.put(&b).map_err(other)?;
        let until = Instant::now() + Duration::from_millis(900);
        while let Some(r) = self.pipe.get(until.saturating_duration_since(Instant::now()).as_millis() as i32).map_err(other)? {
            if r.len() > 8 && r[0] & 7 == self.slot && r[1] == body[0] {
                return if r[2] == 0 { Ok(r) } else { Err(Fault::Refused(r[2])) };
            }
        }
        Err(Fault::Silent)
    }
    fn value(&self, id: u8) -> Answer<u16> {
        self.ask(&[2, id, 0]).map(|r| word(&r, 3))
    }
    fn set(&self, id: u8, to: u16) -> Answer<()> {
        let [low, high] = to.to_le_bytes();
        self.ask(&[1, id, 0, low, high]).map(drop)
    }

    fn file(&self, id: u16, driven: bool) -> Answer<Vec<u8>> {
        let place = u8::from(!driven);
        self.within(id, place, || {
            let r = self.ask(&[9, place])?;
            let size = u32::from_le_bytes([r[5], r[6], r[7], r[8]]) as usize;
            if !(1..=4096).contains(&size) {
                return Err(Fault::Other("It gave an answer that is not understood, so nothing is changed on it.".into()));
            }
            let mut all = vec![];
            while all.len() < size {
                all.extend(&self.ask(&[8, place])?[3..]);
            }
            all.truncate(size);
            Ok(all)
        })
    }
    fn write(&self, id: u16, bytes: &[u8]) -> Answer<()> {
        self.within(id, 1, || {
            let size = self.pipe.size();
            let mut first = vec![6, 1];
            first.extend((bytes.len() as u32).to_le_bytes());
            let (now, then) = bytes.split_at(bytes.len().min(size - 7));
            first.extend(now);
            self.ask(&first)?;
            for part in then.chunks(size - 3) {
                self.ask(&[&[7, 1], part].concat())?;
            }
            Ok(())
        })
    }
    fn within<T>(&self, id: u16, place: u8, work: impl FnOnce() -> Answer<T>) -> Answer<T> {
        let [low, high] = id.to_le_bytes();
        self.ask(&[0x0d, place, low, high])?;
        let done = work();
        let shut = self.ask(&[5, 1, place]);
        let done = done?;
        shut?;
        Ok(done)
    }

    /// For what it takes only from a program that drives it. It never stays that way.
    fn driven<T>(&self, work: impl FnOnce() -> Answer<T>) -> Answer<T> {
        OWED.lock().unwrap().insert(self.name.clone());
        let done = self.set(MODE, DRIVEN).and_then(|()| work());
        let back = self.release();
        let done = done?;
        back?;
        Ok(done)
    }
    fn release(&self) -> Answer<()> {
        for _ in 0..5 {
            let _ = self.set(MODE, BY_ITSELF);
            if self.value(MODE) == Ok(BY_ITSELF) {
                OWED.lock().unwrap().remove(&self.name);
                return Ok(());
            }
            self.pipe.wait(100);
        }
        Err(Fault::Silent)
    }
    /// Whether nothing else drives it.
    fn free(&self) -> Answer<bool> {
        let mode = match self.value(MODE) {
            // One without the two states takes everything as it is.
            Err(Fault::Refused(_)) => return Ok(true),
            mode => mode?,
        };
        if mode != BY_ITSELF && OWED.lock().unwrap().contains(&self.name) {
            self.release()?;
            return Ok(true);
        }
        Ok(mode == BY_ITSELF)
    }

    fn files(&self, kind: &Kind, driven: bool) -> Answer<Held> {
        let mut held = Held::default();
        let list = match self.file(0x0f, driven) {
            // Older ones have one profile and no list.
            Err(Fault::Refused(_)) if driven => vec![7],
            list => list?[4..].as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p)).filter(|p| *p != 0).collect(),
        };
        let live = self.value(LIVE).ok().map(u32::from);
        let stage = self.value(STAGE).unwrap_or(0);
        for page in list.into_iter().take(5) {
            let head = self.file(page, driven)?;
            if head.len() < 32 || head[..2] != [0x1e, 0xf1] {
                continue;
            }
            let (settings, lights) = (word(&head, 8), word(&head, 12));
            let table = if settings == 0 { None } else { Table::of(&self.file(settings, driven)?) };
            let table = table.filter(|t| t.good(kind.dpi) && t.used().contains(&stage));
            // With more than one, the one in use is the one whose speed it has now.
            let mine = table.as_ref().is_some_and(|t| live.is_none_or(|l| l == t.speed(stage)));
            if held.head.is_some() && !mine {
                continue;
            }
            held.lamps = self.lamps(lights, driven)?;
            held.table = table.map(|t| (settings, t));
            held.head = Some((page, head));
            if mine {
                break;
            }
        }
        Ok(held)
    }
    fn lamps(&self, list: u16, driven: bool) -> Answer<Vec<(u16, Lamp)>> {
        if list == 0 {
            return Ok(vec![]);
        }
        let list = self.file(list, driven)?;
        if list.len() < 4 || list[..2] != [0x69, 0x6c] || list.len() != 4 + word(&list, 2) as usize * 4 {
            return Ok(vec![]);
        }
        let mut lamps = vec![];
        for entry in list[4..].as_chunks::<4>().0.iter().take(8) {
            let id = word(entry, 2);
            // One that is not understood keeps all of them out.
            let Some(lamp) = Lamp::of(&self.file(id, driven)?) else { return Ok(vec![]) };
            lamps.push((id, lamp));
        }
        Ok(lamps)
    }
    fn values(&self) -> Answer<BTreeMap<u8, u16>> {
        let mut values = BTreeMap::new();
        for id in [POLLING, BRIGHT, LIFT, SNAP, LEVEL, STAGE, COARSE] {
            match self.value(id) {
                Ok(v) => {
                    values.insert(id, v);
                }
                Err(Fault::Refused(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(values)
    }
    fn held(&self, model: &Model) -> Answer<Held> {
        if !self.free()? {
            return Err(Fault::Other(BUSY.into()));
        }
        let read = || if model.first.head.is_some() { self.files(model.kind, model.closed) } else { Ok(Held::default()) };
        let files = if model.closed { self.driven(read)? } else { read()? };
        let held = Held { values: self.values()?, ..files };
        // It has to be the profile that was understood before.
        if held.table.is_some() != model.first.table.is_some() || held.lamps.len() != model.first.lamps.len() {
            return Err(Fault::Other("It uses another profile now. Reload to see its settings.".into()));
        }
        Ok(held)
    }

    /// Which one is there, and what can be set on it. Nothing where another program drives it.
    fn know(&self, product: u16) -> Answer<Option<Model>> {
        let Some(kind) = library(product) else { return Ok(None) };
        let mut model = Model { kind, air: self.slot != 0, closed: false, first: Held { values: self.values()?, ..Default::default() } };
        if !self.free()? {
            model.first.values.retain(|id, _| *id == LEVEL);
            return Ok(Some(model));
        }
        if kind.mouse {
            let mut files = self.files(kind, false);
            if files == Err(Fault::Refused(REFUSED)) {
                model.closed = true;
                files = self.driven(|| self.files(kind, true));
            }
            match files {
                Ok(files) => model.first = Held { values: model.first.values, ..files },
                // Without stored profiles there is still the rest.
                Err(Fault::Refused(_)) => model.closed = false,
                Err(e) => return Err(e),
            }
        }
        Ok(Some(model))
    }
    fn battery(&self) -> Answer<(Option<u8>, bool)> {
        let level = self.value(LEVEL)?;
        let power = self.value(POWER).unwrap_or(0);
        Ok(((level <= 1000).then_some(((level + 5) / 10) as u8), power == 1))
    }

    fn step(&self, step: &Step) -> Answer<()> {
        match step {
            Step::Set(id, to) => self.set(*id, *to),
            Step::File(id, bytes) => self.write(*id, bytes),
        }
    }
    fn apply(&self, model: &Model, old: &Config, new: &Config) -> Result<()> {
        let held = self.held(model)?;
        if model.config(&held) != *old {
            return Err("It was changed elsewhere. Reload to see its settings.".into());
        }
        let mut steps = model.steps(&held, new)?;
        let polling = steps.pop_if(|s| matches!(s, Step::Set(POLLING, _)));
        let mut left = &steps[..];
        while let Some((step, rest)) = left.split_first() {
            match self.step(step) {
                Err(Fault::Refused(REFUSED)) => break,
                done => done?,
            }
            left = rest;
        }
        // Coming back from being driven it also reads its files again.
        if !left.is_empty() || steps.iter().any(|s| matches!(s, Step::File(..))) {
            self.driven(|| left.iter().try_for_each(|s| self.step(s)))?;
        }
        if let Some(step) = polling {
            // It connects anew, some before they answer. Reading it again shows what became of it.
            match self.step(&step) {
                Err(Fault::Refused(REFUSED)) => match self.driven(|| self.step(&step)) {
                    Err(Fault::Refused(n)) => return Err(Fault::Refused(n).into()),
                    _ => self.pipe.wait(300),
                },
                Err(Fault::Refused(n)) => return Err(Fault::Refused(n).into()),
                _ => self.pipe.wait(300),
            }
        }
        Ok(())
    }
}

struct Wire {
    device: HidDevice,
    size: usize,
}
impl Pipe for Wire {
    fn size(&self) -> usize {
        self.size
    }
    fn put(&self, b: &[u8]) -> Result<()> {
        self.device.write(&[&[0], b].concat()).map(drop).map_err(|_| OFFLINE.into())
    }
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>> {
        let mut b = vec![0; self.size + 1];
        let n = self.device.read_timeout(&mut b, ms.max(0)).map_err(|_| OFFLINE)?;
        b.truncate(n);
        Ok((n > 0).then_some(b))
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
/// The one port that takes these messages. The others must never get one.
fn part(d: &DeviceInfo) -> bool {
    d.vendor_id() == CORSAIR && (d.usage_page(), d.usage()) == (0xff42, 1) && (RECEIVERS.contains(&d.product_id()) || library(d.product_id()).is_some())
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d) && RECEIVERS.contains(&d.product_id())
}
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    let size = length(d);
    if outputs(d) != [0] || !(64..=1024).contains(&size) {
        return Err(INVALID.into());
    }
    Ok(Wire { device: d.open_device(api).map_err(|_| BUSY)?, size })
}

/// Those that answered once.
static KNOWN: LazyLock<Mutex<HashMap<Place, (u16, Model)>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<(Link<Wire>, Model)> {
    let name = (t.path.clone(), t.report);
    let (product, model) = KNOWN.lock().unwrap().get(&name).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    let link = Link { pipe: wire(&api, d)?, slot: t.report, name };
    // Another one may be paired by now.
    if model.air && link.value(PRODUCT)? != product {
        KNOWN.lock().unwrap().remove(&link.name);
        return Err(OFFLINE.into());
    }
    Ok((link, model))
}

pub struct Corsair;
impl Provider for Corsair {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d)) {
            let receiver = ours(d);
            let known = |slot| KNOWN.lock().unwrap().get(&(d.path().into(), slot)).cloned();
            let physical = named("corsair", d);
            let mut show = |slot: u8, model: &Model, error: Option<String>| {
                let id = if slot == 0 { physical.clone() } else { format!("{physical}-{slot}") };
                let device = Device { error, ..model.device(id, d.release_number()) };
                found.push(Target { device, path: d.path().into(), physical: physical.clone(), report: slot, receiver: receiver.then(|| d.path().into()), provider: self });
            };
            if let (false, Some((_, model))) = (receiver, known(0)) {
                show(0, &model, None);
                continue;
            }
            let Ok(pipe) = wire(api, d) else { continue };
            let mut link = Link { pipe, slot: 0, name: (d.path().into(), 0) };
            // Those without a list of what is there have one place.
            let slots = if receiver { link.value(PAIRED).unwrap_or(2) } else { 1 };
            for slot in (0..8).filter(|s| slots >> s & 1 == 1 && (*s > 0) == receiver) {
                (link.slot, link.name.1) = (slot, slot);
                let product = if receiver {
                    match (link.value(MAKER), link.value(PRODUCT)) {
                        (Ok(CORSAIR), Ok(p)) => p,
                        _ => continue,
                    }
                } else {
                    d.product_id()
                };
                if let Some((_, model)) = known(slot).filter(|k| k.0 == product) {
                    show(slot, &model, None);
                    continue;
                }
                let Ok(Some(model)) = link.know(product) else { continue };
                let free = link.free() == Ok(true);
                show(slot, &model, (!free).then(|| BUSY.into()));
                if free {
                    KNOWN.lock().unwrap().insert(link.name.clone(), (product, model));
                }
            }
        }
        KNOWN.lock().unwrap().retain(|(path, _), _| api.device_list().any(|d| d.path() == path.as_c_str()));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let api = HidApi::new().map_err(|_| OFFLINE)?;
        let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
        Ok(Link { pipe: wire(&api, d)?, slot: t.report, name: (t.path.clone(), t.report) }.battery()?)
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let (link, model) = open(t)?;
        Ok(model.config(&link.held(&model)?))
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let (link, model) = open(t)?;
        link.apply(&model, old, new)
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let rate = |c: &Config| c.mouse.as_ref().map(|m| m.polling);
        let until = Instant::now() + Duration::from_secs(if rate(old) == rate(new) { 0 } else { 6 });
        let (held, model) = loop {
            let held = open(t).and_then(|(link, model)| Ok((link.held(&model)?, model)));
            match held {
                Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(250)),
                held => break held?,
            }
        };
        if model.steps(&held, new)?.is_empty() { Ok(()) } else { Err("It holds something else than what was saved. Try again.".into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }
    /// Read from real ones by OpenMouse: a Scimitar RGB Elite, a Scimitar Elite Wireless SE and an Ironclaw RGB Wireless.
    const ELITE: &str = "3d d4 16 00 07 00 00 00 00 00 08 00 00 00 00 00 49 00 00 00 ff 00 23 00 20 03 00 00 24 00 20 03 00 00 2f 00 00 00 ff 00 25 00 4c 04 00 00 26 00 4c 04 00 00 30 00 1c 1c 1c 00 27 00 b8 0b 00 00 28 00 b8 0b 00 00 31 00 00 ff 00 00 29 00 70 17 00 00 2a 00 70 17 00 00 32 00 80 00 80 00 2b 00 28 23 00 00 2c 00 28 23 00 00 33 00 ff bf 00 00 2d 00 90 01 00 00 2e 00 90 01 00 00 34 00 00 ff ff 00 1f 00 1f 00 00 80";
    const ELITE_HEAD: &str = "1e f1 7e 01 00 00 70 6d 9a 6d 61 6d 99 6d 71 6d 00 00 00 00 00 00 00 00 00 00 00 00 00 00 16 00 53 63 69 6d 69 74 61 72 20 52 47 42 20 45 4c 49 54 45 20 48 57 31 00 00 00 00 00 00 00 00 00";
    const SE: &str = "3d d4 11 00 07 00 00 00 00 00 08 00 00 00 00 00 06 00 02 00 00 00 49 00 00 00 ff 00 18 00 d0 07 00 00 2f 00 00 00 ff 00 19 00 20 03 00 00 30 00 ff ff ff 00 1a 00 b0 04 00 00 31 00 00 ff 00 00 1b 00 40 06 00 00 32 00 80 00 80 00 1c 00 80 0c 00 00 33 00 ff bf 00 00 1d 00 90 01 00 00 34 00 00 ff ff 00 1f 00 01 00 00 80";
    const SE_HEAD: &str = "1e f1 40 d1 18 6b 71 6d 76 6d 62 6d 75 6d 72 6d 00 00 00 00 00 00 00 00 00 00 00 00 00 00 26 00 53 43 49 4d 49 54 41 52 20 45 4c 49 54 45 20 57 4c 20 53 45 20 44 65 66 61 75 6c 74 20 50 72 6f 66 69 6c 65 20 31 00 00 00 00 00 00 00 00 00";
    const IRON: &str = "3d d4 10 00 07 00 00 00 00 00 08 00 00 00 00 00 49 00 00 00 ff 00 23 00 d2 04 00 00 24 00 d2 04 00 00 2f 00 ff ff ff 00 25 00 dc 05 00 00 26 00 dc 05 00 00 30 00 ff ff ff 00 27 00 b8 0b 00 00 28 00 b8 0b 00 00 31 00 ff ff ff 00 2d 00 90 01 00 00 2e 00 90 01 00 00 34 00 00 ff ff 00 1f 00 07 00 00 80";
    const IRON_HEAD: &str = "1e f1 6a 00 00 00 67 6d 6b 6d 61 6d 6a 6d 68 6d 00 00 00 00 00 00 00 00 00 00 00 00 00 00 0f 00 44 65 66 61 75 6c 74 20 50 72 6f 66 69 6c 65 00 00 00 00 00";

    /// One that behaves like those that were watched.
    #[derive(Default)]
    struct Fake {
        size: usize,
        slot: u8,
        values: RefCell<BTreeMap<u8, u16>>,
        files: RefCell<BTreeMap<u16, Vec<u8>>>,
        /// It takes changes and opens files only while it is driven.
        closed: bool,
        asleep: Cell<bool>,
        open: Cell<Option<(u16, usize, usize)>>,
        out: RefCell<VecDeque<Vec<u8>>>,
        told: RefCell<Vec<String>>,
    }
    impl Fake {
        fn answer(&self, b: &[u8]) -> std::result::Result<Vec<u8>, u8> {
            let driven = self.values.borrow()[&MODE] == DRIVEN;
            let shut = self.closed && !driven;
            let mut files = self.files.borrow_mut();
            match b[1] {
                2 => self.values.borrow().get(&b[2]).map(|v| v.to_le_bytes().to_vec()).ok_or(5),
                1 => {
                    let (id, to) = (b[2], word(b, 4));
                    if !self.values.borrow().contains_key(&id) {
                        return Err(5);
                    }
                    if shut && id != MODE {
                        return Err(REFUSED);
                    }
                    if id != MODE {
                        self.told.borrow_mut().push(format!("{id:02x}={to}"));
                    }
                    self.values.borrow_mut().insert(id, to);
                    Ok(vec![])
                }
                0x0d => {
                    let id = word(b, 3);
                    if shut || self.open.get().is_some() || !files.contains_key(&id) {
                        return Err(REFUSED);
                    }
                    self.open.set(Some((id, 0, 0)));
                    Ok(vec![])
                }
                5 if self.open.take().is_some() => Ok(vec![]),
                9 => Ok([vec![0, 0], (files[&self.open.get().unwrap().0].len() as u32).to_le_bytes().to_vec()].concat()),
                8 => {
                    let (id, at, _) = self.open.get().unwrap();
                    let rest = &files[&id][at..];
                    let part = rest[..rest.len().min(self.size - 3)].to_vec();
                    self.open.set(Some((id, at + part.len(), 0)));
                    Ok(part)
                }
                6 | 7 => {
                    let (id, _, mut left) = self.open.get().unwrap();
                    let file = files.get_mut(&id).unwrap();
                    let part = if b[1] == 6 {
                        left = u32::from_le_bytes([b[3], b[4], b[5], b[6]]) as usize;
                        file.clear();
                        &b[7..]
                    } else {
                        &b[3..]
                    };
                    let part = &part[..left.min(part.len())];
                    file.extend(part);
                    left -= part.len();
                    if left == 0 {
                        self.told.borrow_mut().push(format!("file {id:04x}"));
                    }
                    self.open.set(Some((id, 0, left)));
                    Ok(vec![])
                }
                _ => Err(5),
            }
        }
    }
    impl Pipe for Fake {
        fn size(&self) -> usize {
            self.size
        }
        fn put(&self, b: &[u8]) -> Result<()> {
            assert!(b.len() == self.size && b[0] == 8 | self.slot);
            if self.asleep.get() {
                return Ok(());
            }
            let (state, rest) = self.answer(b).map_or_else(|e| (e, vec![]), |r| (0, r));
            // Something of another one comes first.
            let mut r = [vec![self.slot, b[1], state], rest].concat();
            r.resize(self.size, 0);
            self.out.borrow_mut().extend([[&[self.slot ^ 3], &r[1..]].concat(), r]);
            Ok(())
        }
        fn get(&self, _: i32) -> Result<Option<Vec<u8>>> {
            Ok(self.out.borrow_mut().pop_front())
        }
        fn wait(&self, _: u64) {}
    }

    fn link(name: &str, slot: u8, size: usize, closed: bool, values: &[(u8, u16)], files: &[(u16, &str)]) -> Link<Fake> {
        let pipe = Fake {
            size, slot, closed, values: RefCell::new(values.iter().copied().chain([(MODE, BY_ITSELF)]).collect()),
            files: RefCell::new(files.iter().map(|(id, f)| (*id, hex(f))).collect()), ..Default::default()
        };
        Link { pipe, slot, name: (CString::new(name).unwrap(), slot) }
    }
    fn elite(name: &str) -> (Link<Fake>, Model) {
        let files = [
            (0x0f, "13 00 03 00 07 00 08 00 09 00"), (7, ELITE_HEAD), (0x6d9a, ELITE), (0x6d99, "69 6c 01 00 08 00 72 6d"),
            (0x6d72, "7e 20 01 00 00 00 01 3d ff ff ff 04 02 00 01 03"), (8, ELITE_HEAD), (9, ELITE_HEAD),
        ];
        let l = link(name, 0, 128, false, &[(1, 4), (2, 330), (6, 2), (7, 0), (0x21, 1100), (0x22, 1100), (0x4f, 1)], &files);
        let m = l.know(0x1be3).unwrap().unwrap();
        (l, m)
    }
    fn iron(name: &str) -> (Link<Fake>, Model) {
        let values = [(1, 4), (2, 1000), (6, 1), (7, 0), (0x0f, 804), (0x10, 1), (0x21, 1234), (0x4f, 0)];
        let l = link(name, 0, 64, true, &values, &[(7, IRON_HEAD), (0x6d6b, IRON), (0x6d6a, "69 6c 00 00")]);
        let m = l.know(0x1b4c).unwrap().unwrap();
        (l, m)
    }
    fn after(l: &Link<Fake>, m: &Model, change: impl Fn(&mut Config)) -> Vec<String> {
        let old = m.config(&l.held(m).unwrap());
        let mut new = old.clone();
        change(&mut new);
        l.pipe.told.take();
        l.apply(m, &old, &new).unwrap();
        let held = l.held(m).unwrap();
        assert_eq!(m.steps(&held, &new).unwrap(), []);
        assert_eq!(l.pipe.values.borrow()[&MODE], BY_ITSELF);
        assert!(l.pipe.open.get().is_none());
        l.pipe.told.take()
    }
    fn mouse(change: impl Fn(&mut Mouse)) -> impl Fn(&mut Config) {
        move |c| change(c.mouse.as_mut().unwrap())
    }
    fn light(change: impl Fn(&mut Light)) -> impl Fn(&mut Config) {
        move |c| change(c.light.as_mut().unwrap())
    }

    #[test]
    fn it_reads_what_real_ones_hold() {
        let (l, m) = elite("read");
        let c = m.config(&l.held(&m).unwrap());
        assert_eq!(c.mouse, Some(Mouse { dpi: vec![800, 1100, 3000, 6000, 9000], active: 2, polling: 1000, lift: 0, snapping: false }));
        assert_eq!(c.light, Some(Light { effect: "Static".into(), color: [255; 3], speed: 1, brightness: 33, keys: vec![] }));
        assert_eq!(c.more, [("lift".to_string(), 0), ("snap".to_string(), 0)].into());
        let d = m.device("x".into(), 0);
        assert_eq!(d.capabilities, ["dpi", "polling", "lighting", "brightness", "speed", "more"]);
        assert_eq!((d.limits.stages.len(), d.limits.rates.len()), (5, 4));
        let (l, m) = iron("read");
        let c = m.config(&l.held(&m).unwrap());
        assert!(m.closed && l.battery() == Ok((Some(80), true)));
        assert_eq!(c.mouse.unwrap().dpi, [1234, 1500, 3000]);
        // Its lift is not one of the known steps, and there is room for three.
        let d = m.device("x".into(), 0);
        assert_eq!((d.capabilities, d.limits.stages), (vec!["battery", "dpi", "polling", "lighting", "brightness", "plain", "more"], vec![1, 2, 3]));
        assert_eq!(c.more.keys().collect::<Vec<_>>(), ["snap"]);
        // A newer one behind its receiver, with one speed for both ways.
        let files = [(0x0f, "13 00 05 00 60 6d 00 00 00 00 00 00 00 00"), (0x6d60, SE_HEAD), (0x6d76, SE), (0x6d75, "69 6c 01 00 08 00 70 6d"), (0x6d70, "11 22 33 44")];
        let l = link("read", 1, 64, true, &[(1, 4), (2, 300), (6, 2), (7, 0), (0x0f, 1000), (0x10, 2), (0x4f, 0)], &files);
        let m = l.know(0x2b22).unwrap().unwrap();
        let c = m.config(&l.held(&m).unwrap());
        assert_eq!(c.mouse, Some(Mouse { dpi: vec![2000], active: 1, polling: 0, lift: 0, snapping: false }));
        let d = m.device("x".into(), 0);
        assert_eq!((d.connection, d.limits.stages.len(), d.capabilities), ("2.4 GHz", 5, vec!["battery", "dpi", "lighting", "brightness", "plain", "more"]));
        // More of its stages are used.
        assert_eq!(after(&l, &m, mouse(|m| m.dpi = vec![2000, 900])), ["file 6d76", "file 6d60", "4f=0"]);
        let t = Table::of(&l.pipe.files.borrow()[&0x6d76]).unwrap();
        assert_eq!((t.get(MASK), t.get(0x18), t.get(0x19), t.get(0x1a)), (Some(0x8000_0003), Some(2000), Some(900), Some(1200)));
        assert_eq!(l.pipe.files.borrow()[&0x6d60][..5], hex("1e f1 41 d1 18"));
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        let (l, m) = iron("change");
        assert_eq!(after(&l, &m, |_| {}), [""; 0]);
        // As the maker's program saves it: the settings, then the profile with its next number.
        assert_eq!(after(&l, &m, mouse(|m| m.dpi[1] = 1600)), ["file 6d6b", "file 0007", "4f=0"]);
        let files = l.pipe.files.borrow().clone();
        assert_eq!(files[&0x6d6b], hex(&IRON.replace("25 00 dc 05 00 00 26 00 dc 05", "25 00 40 06 00 00 26 00 40 06")));
        assert_eq!(files[&7], hex(&IRON_HEAD.replace("f1 6a", "f1 6b")));
        assert_eq!(after(&l, &m, mouse(|m| m.active = 3)), ["4f=2"]);
        assert_eq!(after(&l, &m, mouse(|m| m.polling = 500)), ["01=3"]);
        assert_eq!(after(&l, &m, light(|l| l.brightness = 40)), ["02=400"]);
        assert_eq!(after(&l, &m, |c| *c.more.get_mut("snap").unwrap() = 1), ["07=1", "file 6d6b", "file 0007", "4f=2"]);

        let (l, m) = elite("change");
        assert_eq!(after(&l, &m, |c| *c.more.get_mut("lift").unwrap() = 2), ["06=4"]);
        assert_eq!(after(&l, &m, light(|l| l.color = [0, 0, 255])), ["file 6d72"]);
        assert_eq!(l.pipe.files.borrow()[&0x6d72], hex("7e 20 01 00 00 00 01 3d ff 00 00 04 02 00 01 03"));
        assert_eq!(after(&l, &m, light(|l| (l.effect, l.speed) = ("Cycle".into(), 1))), ["file 6d72"]);
        assert_eq!(l.pipe.files.borrow()[&0x6d72], hex("02 a4 02 04 00 00 00 04 02 00 01 03"));
        assert_eq!(after(&l, &m, light(|l| l.speed = 2)), ["file 6d72"]);
        assert_eq!(after(&l, &m, light(|l| (l.effect, l.color) = ("Static".into(), [1, 2, 3]))), ["file 6d72"]);
        // Everything at once, over more than one message.
        let all = after(&l, &m, |c| {
            mouse(|m| (m.dpi, m.active, m.polling) = (vec![100, 18000, 450], 3, 125))(c);
            light(|l| l.brightness = 100)(c);
        });
        assert_eq!(all, ["02=1000", "file 6d9a", "file 0007", "4f=2", "01=1"]);
    }

    #[test]
    fn keyboards_have_their_brightness_and_polling() {
        let l = link("keys", 0, 1024, false, &[(1, 7), (2, 500)], &[]);
        let m = l.know(0x1b7c).unwrap().unwrap();
        let d = m.device("x".into(), 0);
        assert_eq!((d.kind, d.capabilities, d.limits.rates.len()), ("keyboard", vec!["polling", "lighting", "brightness", "plain"], 7));
        assert_eq!(after(&l, &m, mouse(|m| m.polling = 1000)), ["01=4"]);
        // An older one with few steps, asleep only for a while.
        let l = link("keys", 1, 64, true, &[(1, 4), (0x44, 1), (0x0f, 400)], &[]);
        let m = l.know(0x1b6e).unwrap().unwrap();
        assert_eq!(m.device("x".into(), 0).capabilities, ["battery", "lighting", "brightness", "plain"]);
        assert_eq!(m.config(&l.held(&m).unwrap()).light.unwrap().brightness, 33);
        assert_eq!(after(&l, &m, light(|l| l.brightness = 60)), ["44=2"]);
        assert_eq!(after(&l, &m, light(|l| l.brightness = 70)), [""; 0]);
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        let (l, m) = elite("wrong");
        let old = m.config(&l.held(&m).unwrap());
        let wrong = |change: &dyn Fn(&mut Config)| {
            let mut new = old.clone();
            change(&mut new);
            assert!(l.apply(&m, &old, &new).is_err() && l.pipe.told.borrow().is_empty(), "{new:?}");
        };
        wrong(&mouse(|m| m.dpi[0] = 99));
        wrong(&mouse(|m| m.dpi[4] = 18_001));
        wrong(&mouse(|m| m.dpi.clear()));
        wrong(&mouse(|m| m.dpi.push(800)));
        wrong(&mouse(|m| m.active = 6));
        wrong(&mouse(|m| m.active = 0));
        wrong(&mouse(|m| m.polling = 2000));
        wrong(&mouse(|m| m.snapping = true));
        wrong(&light(|l| l.effect = "Party".into()));
        wrong(&light(|l| l.brightness = 101));
        wrong(&light(|l| (l.effect, l.speed) = ("Cycle".into(), 3)));
        wrong(&|c| *c.more.get_mut("lift").unwrap() = 3);
        wrong(&|c| *c.more.get_mut("snap").unwrap() = -1);
        wrong(&|c| c.more.clear());
        wrong(&|c| c.mouse = None);
        wrong(&|c| c.sleep = 1);
        // Another program drives it.
        l.pipe.values.borrow_mut().insert(MODE, DRIVEN);
        wrong(&mouse(|m| m.dpi[0] = 900));
        assert_eq!(l.know(0x1be3).unwrap().unwrap().device("x".into(), 0).capabilities, [""; 0]);
        assert_eq!(l.pipe.values.borrow()[&MODE], DRIVEN);
        // What this app left driven it takes back.
        OWED.lock().unwrap().insert(l.name.clone());
        assert_eq!(l.free(), Ok(true));
        l.pipe.asleep.set(true);
        wrong(&mouse(|m| m.dpi[0] = 900));
        assert!(l.battery() == Err(Fault::Silent) && l.know(0x1be3).is_err());
        // Files that are not understood keep only their own part out.
        for (file, with) in [(0x6d9a, "3d d4 02 00 07 00"), (0x6d9a, "3d d4 01 00 1f 00 1f 00 00 00"), (7, "00 11"), (0x6d72, "7e 20 01 00 00 00 01 3d ff ff ff 05 02 00 01 03"), (0x6d99, "69 6c 09 00")] {
            let (l, _) = elite("odd");
            l.pipe.files.borrow_mut().insert(file, hex(with));
            [8, 9].iter().for_each(|p| drop(l.pipe.files.borrow_mut().insert(*p, vec![0; 40])));
            let m = l.know(0x1be3).unwrap().unwrap();
            let d = m.device("x".into(), 0);
            assert_eq!((d.capabilities.contains(&"dpi"), d.capabilities.contains(&"speed")), (file > 0x6d00 && file != 0x6d9a, file == 0x6d9a), "{file:04x}");
            m.config(&l.held(&m).unwrap());
        }
    }

    #[test]
    fn every_line_of_the_list_is_good() {
        let all: Vec<u16> = KINDS.iter().flat_map(|k| k.products.clone()).collect();
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        assert!(all.iter().all(|p| !RECEIVERS.contains(p)));
        for k in KINDS.iter() {
            assert!([0, 4, 7].contains(&k.fastest) && k.mouse == (k.dpi[0] >= 100 && k.dpi[1] >= 10_000), "{}", k.name);
        }
    }
}
