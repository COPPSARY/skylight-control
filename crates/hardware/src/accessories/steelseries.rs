//! SteelSeries mice: Aerox, Prime, Rival, Sensei, Kana and Kinzu.
//!
//! They can be told everything and asked almost nothing, so what was last saved here is remembered.
//! `data/steelseries.txt` holds their finished messages, made from rivalcfg (WTFPL). The wireless ones
//! say yes to each, as OpenMouse found out with a real one.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct SteelSeries;
const INVALID: &str = "This model cannot do that.";
const MAKER: u16 = 0x1038;
/// What it does before anything was chosen here.
const UNCHANGED: &str = "Unchanged";
const RATES: [u16; 4] = [125, 250, 500, 1000];
const SPEED: u8 = 0x30;

const DOES: [(u8, &str); 12] = [
    (1, CLICKS[0]), (2, CLICKS[1]), (3, CLICKS[2]), (4, CLICKS[3]), (5, CLICKS[4]), (0x31, "Scroll up"), (0x32, "Scroll down"), (SPEED, "DPI switch"),
    (0x33, "Scroll left"), (0x34, "Scroll right"), (6, "Button 6"), (7, "Button 7"),
];
const LAST: (u8, &str) = (8, "Button 8");
const MEDIA: [(u8, &str); 6] = [(0xcd, "Play / pause"), (0xe2, "Mute"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track")];
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Does(u8),
    Media(u8),
    Key(u8),
}
fn act(name: &str) -> Option<Act> {
    let find = |all: &[(u8, &str)]| all.iter().find(|d| d.1 == name).map(|d| d.0);
    let key = || via::code(name, 0).and_then(|c| u8::try_from(c).ok()).filter(|c| matches!(c, 4..=0x73 | 0xe0..=0xe7)).map(Act::Key);
    if name == "Nothing" {
        return Some(Act::Does(0));
    }
    find(&DOES).or_else(|| find(&[LAST])).map(Act::Does).or_else(|| find(&MEDIA).map(Act::Media)).or_else(key)
}
fn called(a: Act) -> String {
    let find = |all: &[(u8, &str)], c| all.iter().find(|d| d.0 == c).map_or_else(|| "Nothing".into(), |d| d.1.into());
    match a {
        Act::Does(8) => LAST.1.into(),
        Act::Does(c) => find(&DOES, c),
        Act::Media(c) => find(&MEDIA, c),
        Act::Key(c) => via::name(c.into(), 0),
    }
}

/// One message with places for what is only known later.
#[derive(Clone, Debug, PartialEq)]
struct Text {
    feature: bool,
    words: Vec<&'static str>,
}
#[derive(Clone, Copy, Default)]
struct Values {
    color: Rgb,
    percent: u8,
    /// Reports a second, or a speed.
    raw: u8,
}
fn text(s: &'static str) -> Text {
    let mut words: Vec<_> = s.split(' ').collect();
    let feature = words[0] == "f";
    words.drain(..usize::from(feature));
    Text { feature, words }
}
fn texts(s: &'static str) -> Vec<Text> {
    s.split(',').filter(|t| !t.is_empty()).map(text).collect()
}
impl Text {
    fn told(&self, v: Values) -> (bool, Vec<u8>) {
        let [r, g, b] = v.color;
        let (low, high) = (|c: u8| c << 4, |c: u8| c >> 4);
        let percent = u16::from(v.percent);
        let mut out = vec![];
        for w in &self.words {
            match *w {
                "R" => out.push(r),
                "G" => out.push(g),
                "B" => out.push(b),
                "Rl" => out.push(low(r)),
                "Rh" => out.push(high(r)),
                "Gl" => out.push(low(g)),
                "Gh" => out.push(high(g)),
                "Bl" => out.push(low(b)),
                "Bh" => out.push(high(b)),
                "P" | "D" => out.push(v.raw),
                // Brightness: as it is, of 256, one of four, and one of five.
                "V" => out.push(v.percent),
                "W" => out.extend((percent * 64 / 25).to_le_bytes()),
                "Q" => out.push(1 + v.percent.div_ceil(34)),
                "F" => out.push([0, 12, 25, 50, 100][usize::from((percent + 12) / 25)]),
                w if w.starts_with('z') => out.resize(out.len() + w[1..].parse::<usize>().unwrap(), 0),
                w => out.push(u8::from_str_radix(w, 16).unwrap()),
            }
        }
        (self.feature, out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Order {
    Plain,
    Pairs,
    Halves,
}
#[derive(Debug, PartialEq)]
enum Way {
    /// Both speeds on their own. Which one is in use only its button decides.
    Each(Vec<Text>),
    All { command: Text, first: u8, most: usize, long: bool, flags: bool, order: Order },
}
#[derive(Debug, PartialEq)]
struct Slot {
    name: &'static str,
    at: usize,
    came: Act,
}
#[derive(Debug, PartialEq)]
struct Buttons {
    command: Text,
    long: usize,
    key: u8,
    media: u8,
    slots: Vec<Slot>,
}
#[derive(Debug, PartialEq)]
struct Extra {
    id: &'static str,
    choices: Vec<(&'static str, Text)>,
}
#[derive(Debug, PartialEq)]
struct Kind {
    /// The number, the name, and whether that is the receiver.
    models: Vec<(u16, &'static str, bool)>,
    part: i32,
    answers: bool,
    range: [u32; 3],
    speeds: Vec<(u32, u16)>,
    way: Way,
    dpi: Vec<u32>,
    rate: Text,
    rates: [u8; 4],
    effects: Vec<(&'static str, Vec<Text>)>,
    bright: Option<Text>,
    more: Vec<Extra>,
    buttons: Option<Buttons>,
    battery: Vec<u8>,
    save: Text,
}
/// What the choices are called, and what is said about them.
const CALLED: [(&str, &str, &str); 7] = [
    ("start", "Light when it starts", "Some models forget a chosen colour when they are turned off."),
    ("sleep", "Sleeps after", ""),
    ("dim", "Light goes dark after", ""),
    ("lift", "Lift-off distance", "How high it can be lifted and still move the pointer."),
    ("sixth", "The button behind the wheel", ""),
    ("first", "Light at the first speed", ""),
    ("second", "Light at the second speed", ""),
];

static KINDS: LazyLock<Vec<Kind>> = LazyLock::new(|| {
    let lines = || include_str!("../../data/steelseries.txt").lines().filter(|l| !l.starts_with('#'));
    let tables: HashMap<&str, &str> = lines().filter_map(|l| l.strip_prefix('@')?.split_once(' ')).collect();
    lines().filter(|l| !l.starts_with('@')).map(|l| kind(l, &tables)).collect()
});
fn hex(s: &str) -> u8 {
    u8::from_str_radix(s, 16).unwrap()
}
fn kind(l: &'static str, tables: &HashMap<&str, &str>) -> Kind {
    let p: Vec<&'static str> = l.split('|').collect();
    let model = |m: &'static str| {
        let (id, name) = m.split_once('=').unwrap();
        (u16::from_str_radix(id.trim_end_matches('~'), 16).unwrap(), name, id.ends_with('~'))
    };
    let d: Vec<&'static str> = p[3].split(';').collect();
    let mut numbers = d[0].splitn(4, ' ');
    let range = [(); 3].map(|_| numbers.next().unwrap().parse::<u32>().unwrap());
    let steps = || (range[0]..=range[1]).step_by(range[2] as usize);
    let raw = numbers.next().unwrap();
    let speeds = if let Some(name) = raw.strip_prefix('@') {
        steps().zip(tables[name].split(' ').map(|v| v.parse().unwrap())).collect()
    } else if let Some(first) = raw.strip_prefix('#') {
        steps().zip(first.parse().unwrap()..).collect()
    } else {
        raw.split(' ').map(|v| v.split_once(':').unwrap()).map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).collect()
    };
    let way = if d[1] == "each" {
        Way::Each(texts(d[2]))
    } else {
        let w: Vec<&str> = d[1].split(' ').collect();
        let order = match w[5] {
            "pairs" => Order::Pairs,
            "halves" => Order::Halves,
            _ => Order::Plain,
        };
        Way::All { command: text(d[2]), first: w[1].parse().unwrap(), most: w[2].parse().unwrap(), long: w[3] == "2", flags: w[4] == "flag", order }
    };
    let (rate, rates) = p[4].split_once(';').unwrap();
    let mut each = rates.split(' ').map(hex);
    let extra = |e: &'static str| {
        let (id, all) = e.split_once('=').unwrap();
        Extra { id, choices: all.split(';').map(|c| c.split_once('>').unwrap()).map(|(n, t)| (n, text(t))).collect() }
    };
    let buttons = |b: &'static str| {
        let b: Vec<&'static str> = b.split(';').collect();
        let sizes: Vec<&str> = b[1].split(' ').collect();
        let slot = |s: &'static str| {
            let s: Vec<&'static str> = s.split('=').collect();
            let came = hex(&s[2][1..]);
            Slot { name: s[0], at: s[1].split_once('@').unwrap().1.parse().unwrap(), came: if s[2].starts_with('k') { Act::Key(came) } else { Act::Does(came) } }
        };
        Buttons { command: text(b[0]), long: sizes[0].parse().unwrap(), key: hex(sizes[2]), media: hex(sizes[3]), slots: b[2..].iter().map(|s| slot(s)).collect() }
    };
    Kind {
        models: p[0].split(';').map(model).collect(), part: p[1].parse().unwrap(), answers: p[2] == "a", range, speeds, way, dpi: d[3].split(' ').map(|v| v.parse().unwrap()).collect(),
        rate: text(rate), rates: [(); 4].map(|_| each.next().unwrap()), effects: p[5].split(';').filter_map(|e| e.split_once('=')).map(|(n, t)| (n, texts(t))).collect(),
        bright: texts(p[6]).pop(), more: p[7].split('/').filter(|e| !e.is_empty()).map(extra).collect(), buttons: Some(p[8]).filter(|b| !b.is_empty()).map(buttons),
        battery: p[9].split(' ').filter(|b| !b.is_empty()).map(hex).collect(), save: text(p[10]),
    }
}
fn library(id: u16) -> Option<(&'static Kind, &'static str, bool)> {
    KINDS.iter().find_map(|k| k.models.iter().find(|m| m.0 == id).map(|m| (k, m.1, m.2)))
}

type Told = (bool, Vec<u8>);
impl Kind {
    fn near(&self, dpi: u32) -> (u32, u16) {
        *self.speeds.iter().min_by_key(|s| s.0.abs_diff(dpi)).unwrap()
    }
    /// How many speeds it can hold.
    fn counts(&self) -> std::ops::RangeInclusive<usize> {
        match self.way {
            Way::Each(_) => 2..=2,
            Way::All { most, .. } => 1..=most,
        }
    }
    /// As it left the factory, as far as that is known. The rest is not guessed.
    fn fresh(&self) -> Config {
        let slots = self.buttons.iter().flat_map(|b| &b.slots);
        Config {
            mouse: Some(Mouse { dpi: self.dpi.clone(), active: 1, polling: 0, lift: 0, snapping: false }),
            light: (!self.effects.is_empty()).then(|| Light { effect: UNCHANGED.into(), color: [255; 3], speed: 1, brightness: 100, keys: vec![] }),
            bindings: slots.map(|s| (s.name.into(), called(s.came))).collect(),
            more: self.more.iter().map(|e| (e.id.into(), -1)).collect(),
            ..Default::default()
        }
    }
    /// What was last saved, without anything that does not belong to it.
    fn recall(&self, saved: Option<&Config>) -> Config {
        let mut c = self.fresh();
        let Some(s) = saved else { return c };
        if let Some(m) = s.mouse.as_ref().filter(|m| self.counts().contains(&m.dpi.len())) {
            let polling = if RATES.contains(&m.polling) { m.polling } else { 0 };
            c.mouse = Some(Mouse { dpi: m.dpi.iter().map(|d| self.near(*d).0).collect(), active: m.active.clamp(1, m.dpi.len() as u8), polling, lift: 0, snapping: false });
        }
        if let Some(l) = s.light.as_ref().filter(|l| self.effects.iter().any(|e| e.0 == l.effect) || l.effect == UNCHANGED && !self.effects.is_empty()) {
            c.light = Some(Light { speed: 1, brightness: l.brightness.min(100), keys: vec![], ..l.clone() });
        }
        for (name, to) in &mut c.bindings {
            if let Some(v) = s.bindings.get(name).filter(|v| act(v).is_some()) {
                to.clone_from(v);
            }
        }
        for e in &self.more {
            if let Some(v) = s.more.get(e.id).filter(|v| (0..e.choices.len() as i32).contains(v)) {
                c.more.insert(e.id.into(), *v);
            }
        }
        c
    }
    fn light(&self, old: &Light, new: &Light) -> Result<Vec<Told>> {
        if new.speed != 1 || new.brightness > 100 || !new.keys.is_empty() {
            return Err(INVALID.into());
        }
        let shine = self.bright.iter().map(|b| b.told(Values { percent: new.brightness, ..Default::default() }));
        if new.effect == UNCHANGED {
            let only = Light { brightness: new.brightness, ..old.clone() };
            return if only == *new && self.bright.is_some() { Ok(shine.collect()) } else { Err("Choose an effect first.".into()) };
        }
        let all = &self.effects.iter().find(|e| e.0 == new.effect).ok_or(INVALID)?.1;
        // Without a brightness of its own its colours get darker.
        let own = self.bright.is_some() || all.iter().any(|t| t.words.contains(&"V"));
        let color = if own { new.color } else { new.color.map(|c| (u16::from(c) * u16::from(new.brightness) / 100) as u8) };
        Ok(shine.chain(all.iter().map(|t| t.told(Values { color, percent: new.brightness, raw: 0 }))).collect())
    }
    fn speeds(&self, old: &Mouse, new: &Mouse) -> Vec<Told> {
        let raw: Vec<u16> = new.dpi.iter().map(|d| self.near(*d).1).collect();
        match &self.way {
            Way::Each(two) => {
                let changed = (0..2).filter(|i| old.dpi[*i] != new.dpi[*i]);
                changed.map(|i| two[i].told(Values { raw: raw[i] as u8, ..Default::default() })).collect()
            }
            Way::All { .. } if (&old.dpi, old.active) == (&new.dpi, new.active) => vec![],
            Way::All { command, first, most, long, flags, order } => {
                let (feature, mut b) = command.told(Values::default());
                let n = raw.len() as u8;
                b.extend([if *flags { 0xff >> (8 - n) } else { n }, new.active - 1 + first]);
                let mut one = |v: u16| b.extend(&v.to_le_bytes()[..if *long { 2 } else { 1 }]);
                match order {
                    Order::Plain => raw.iter().for_each(|v| one(*v)),
                    Order::Pairs => raw.iter().for_each(|v| [*v; 2].into_iter().for_each(&mut one)),
                    Order::Halves => {
                        let half = || raw.iter().copied().chain(std::iter::repeat(0)).take(*most);
                        half().chain(half()).for_each(one);
                    }
                }
                vec![(feature, b)]
            }
        }
    }
    /// What to tell it, one after the other. Fails for anything it cannot do.
    fn changes(&self, old: &Config, new: &Config) -> Result<Vec<Told>> {
        let same = Config { mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        if same != *new || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) || old.light.is_some() != new.light.is_some() {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)?;
        let (a, b) = (old.mouse.as_ref().ok_or(INVALID)?, new.mouse.as_ref().ok_or(INVALID)?);
        let [least, most, _] = self.range;
        let ok = self.counts().contains(&b.dpi.len()) && b.dpi.iter().all(|d| (least..=most).contains(d)) && (1..=b.dpi.len()).contains(&b.active.into()) && b.lift == 0 && !b.snapping;
        if !ok {
            return Err(INVALID.into());
        }
        let mut out = self.speeds(a, b);
        for e in self.more.iter().filter(|e| old.more[e.id] != new.more[e.id]) {
            let choice = usize::try_from(new.more[e.id]).ok().and_then(|i| e.choices.get(i)).ok_or(INVALID)?;
            out.push(choice.1.told(Values::default()));
        }
        if let (Some(all), true) = (&self.buttons, old.bindings != new.bindings) {
            let (feature, mut message) = all.command.told(Values::default());
            let mut fields = vec![0; all.long * all.slots.len()];
            for s in &all.slots {
                let to = act(&new.bindings[s.name]).filter(|a| new.bindings[s.name] == old.bindings[s.name] || self.can(*a)).ok_or(INVALID)?;
                let two = match to {
                    Act::Does(c) => [c, 0],
                    Act::Key(c) => [all.key, c],
                    Act::Media(c) => [all.media, c],
                };
                fields[s.at..s.at + 2].copy_from_slice(&two);
            }
            message.extend(fields);
            out.push((feature, message));
        }
        if let (Some(a), Some(b)) = (&old.light, &new.light) {
            if a != b {
                out.extend(self.light(a, b)?);
            }
        }
        // Last, as a wireless one is away for a moment after it.
        if a.polling != b.polling {
            let i = RATES.iter().position(|r| *r == b.polling).ok_or(INVALID)?;
            out.push(self.rate.told(Values { raw: self.rates[i], ..Default::default() }));
        }
        Ok(out)
    }
    fn can(&self, a: Act) -> bool {
        let Some(all) = &self.buttons else { return false };
        match a {
            Act::Does(0..=5 | SPEED) => true,
            // The oldest ones do not scroll with a button.
            Act::Does(0x31 | 0x32) => all.long > 3,
            _ if matches!(a, Act::Does(_)) => all.slots.iter().any(|s| s.came == a),
            _ => true,
        }
    }
    fn device(&self, id: String, name: &str, air: bool, revision: u16) -> Device {
        let more = |e: &Extra| {
            let c = CALLED.iter().find(|c| c.0 == e.id).unwrap();
            Choice { id: c.0, name: c.1, note: c.2, names: e.choices.iter().map(|c| c.0).collect(), range: [0; 3], unit: "" }
        };
        let can = |n: &str| act(n).is_some_and(|a| self.can(a));
        let does = DOES.iter().chain([&LAST]).map(|d| d.1.to_string()).filter(|n| can(n)).collect();
        let counts: Vec<u8> = self.counts().map(|n| n as u8).collect();
        let lit = !self.effects.is_empty();
        let painted = self.effects.iter().flat_map(|e| &e.1).any(|t| t.words.contains(&"R") || t.words.contains(&"Rl"));
        let limits = Limits {
            dpi: self.range, stages: counts, rates: RATES.to_vec(), effects: self.effects.iter().map(|e| e.0.into()).collect(),
            buttons: self.buttons.iter().flat_map(|b| &b.slots).map(|s| s.name.into()).collect(),
            actions: if self.buttons.is_some() { grouped(does, MEDIA.iter().map(|m| m.1.into()).collect(), can) } else { vec![] },
            more: self.more.iter().map(more).collect(), ..Default::default()
        };
        let capabilities = [
            ("battery", !self.battery.is_empty()), ("dpi", true), ("polling", true), ("lighting", lit), ("brightness", lit), ("recalled", lit), ("plain", lit && !painted),
            ("buttons", self.buttons.is_some()), ("more", !self.more.is_empty()), ("remembered", true), ("switched", matches!(self.way, Way::Each(_))),
        ];
        Device {
            id, model: format!("SteelSeries {name}"), kind: "mouse", connection: if air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits, profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

trait Pipe {
    fn put(&self, feature: bool, b: &[u8]) -> Result<()>;
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>>;
    fn wait(&self, ms: u64);
}
struct Link<P> {
    pipe: P,
    kind: &'static Kind,
    air: bool,
}
impl<P: Pipe> Link<P> {
    /// The answer that fits. Nothing at all is none, and one that sleeps is offline.
    fn ask(&self, b: &[u8], fits: impl Fn(&[u8]) -> bool) -> Result<Option<Vec<u8>>> {
        for _ in 0..5 {
            for _ in 0..8 {
                if self.pipe.get(0)?.is_none() {
                    break;
                }
            }
            self.pipe.put(false, b)?;
            let mut away = false;
            for _ in 0..4 {
                let Some(a) = self.pipe.get(200)? else { break };
                if a.len() > 2 && a[..3] == [0x40, 0xff, 1] {
                    away = true;
                    break;
                }
                if fits(&a) {
                    return Ok(Some(a));
                }
            }
            if !away {
                return Ok(None);
            }
            // The receiver says so also right after a change of how often it reports.
            self.pipe.wait(150);
        }
        Err(OFFLINE.into())
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let k = self.kind;
        let (level, charging) = match k.battery[..] {
            [] => return Err(INVALID.into()),
            [c] => {
                let a = self.ask(&k.battery, |a| a.len() > 1 && a[0] == c)?.ok_or(OFFLINE)?;
                ((a[1] & 0x7f).checked_sub(1).map(|v| u16::from(v) * 5), a[1] & 0x80 > 0)
            }
            _ => {
                let a = self.ask(&k.battery, |a| a.len() > 2 && a[0] <= 100 && a[2] < 2)?.ok_or(OFFLINE)?;
                (Some(a[0].into()), a[2] > 0)
            }
        };
        if self.air && !charging && level.is_none_or(|v| v == 0) {
            return Err(OFFLINE.into());
        }
        Ok((level.and_then(|v| u8::try_from(v).ok()).filter(|v| *v <= 100), charging))
    }
    fn tell(&self, (feature, b): &Told) -> Result<()> {
        if self.kind.answers && !feature {
            self.ask(b, |a| a.first() == b.first()).map(|_| ())
        } else {
            self.pipe.put(*feature, b)?;
            self.pipe.wait(50);
            Ok(())
        }
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let changes = self.kind.changes(old, new)?;
        if changes.is_empty() {
            return Ok(());
        }
        if !self.kind.battery.is_empty() {
            // It has to be awake.
            self.battery()?;
        }
        for b in &changes {
            self.tell(b)?;
        }
        self.tell(&self.kind.save.told(Values::default()))
    }
}

impl Pipe for HidDevice {
    fn put(&self, feature: bool, b: &[u8]) -> Result<()> {
        let all = [&[0], b].concat();
        if feature { self.send_feature_report(&all) } else { self.write(&all).map(|_| ()) }.map_err(|_| OFFLINE.into())
    }
    fn get(&self, ms: i32) -> Result<Option<Vec<u8>>> {
        let mut b = [0; 65];
        let n = self.read_timeout(&mut b, ms).map_err(|_| OFFLINE)?;
        Ok((n > 0).then(|| b[..n].to_vec()))
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn found(d: &DeviceInfo) -> Option<(&'static Kind, &'static str, bool)> {
    library(d.product_id()).filter(|k| d.vendor_id() == MAKER && d.usage_page() >= 0xff00 && d.interface_number() == k.0.part)
}
/// The receivers, which stay when the mouse goes to sleep.
pub(super) fn ours(d: &DeviceInfo) -> bool {
    found(d).is_some_and(|k| k.2)
}
impl Kind {
    fn features(&self) -> bool {
        self.effects.iter().flat_map(|e| &e.1).chain(self.buttons.iter().map(|b| &b.command)).any(|t| t.feature)
    }
}
fn kind_of(api: &HidApi, t: &Target) -> Result<(&'static Kind, bool)> {
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    found(d).map(|k| (k.0, k.2)).ok_or_else(|| OFFLINE.into())
}
fn open(t: &Target) -> Result<Link<HidDevice>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let (kind, air) = kind_of(&api, t)?;
    let pipe = api.open_path(&t.path).map_err(|_| "Another program is using this mouse. Close SteelSeries GG and try again.")?;
    Ok(Link { pipe, kind, air })
}
impl Provider for SteelSeries {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut seen = HashSet::new();
        let mut all = vec![];
        for (d, (k, name, air)) in api.device_list().filter_map(|d| Some((d, found(d)?))) {
            if !outputs(d).contains(&0) || k.features() && !reports(d).contains(&0) || !seen.insert(family(d)) {
                continue;
            }
            let id = named("steelseries", d);
            all.push(Target { device: k.device(id.clone(), name, air, d.release_number()), path: d.path().into(), physical: id, report: 0, receiver: air.then(|| d.path().into()), provider: self });
        }
        all
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let api = HidApi::new().map_err(|_| OFFLINE)?;
        Ok(kind_of(&api, t)?.0.recall(saved.get(&0)))
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, _: &Config, _: &Config) -> Result<()> {
        // It cannot tell what it took, only that it is still there.
        let link = open(t)?;
        if link.kind.battery.is_empty() { Ok(()) } else { link.battery().map(|_| ()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    struct Fake {
        kind: &'static Kind,
        told: RefCell<Vec<Told>>,
        out: RefCell<VecDeque<Vec<u8>>>,
        /// How often it still says that it sleeps, and whether it is there at all.
        sleepy: Cell<u8>,
        there: Cell<bool>,
        power: [u8; 3],
    }
    impl Pipe for Fake {
        fn put(&self, feature: bool, b: &[u8]) -> Result<()> {
            let mut out = self.out.borrow_mut();
            if !self.there.get() {
                return Ok(());
            }
            if self.sleepy.get() > 0 {
                self.sleepy.set(self.sleepy.get() - 1);
                out.push_back(vec![0x40, 0xff, 1]);
                return Ok(());
            }
            if b == self.kind.battery {
                out.push_back(if b.len() == 1 { vec![b[0], self.power[1]] } else { self.power.to_vec() });
                return Ok(());
            }
            self.told.borrow_mut().push((feature, b.to_vec()));
            if self.kind.answers {
                out.push_back(vec![b[0], 0]);
            }
            Ok(())
        }
        fn get(&self, _: i32) -> Result<Option<Vec<u8>>> {
            Ok(self.out.borrow_mut().pop_front())
        }
        fn wait(&self, _: u64) {}
    }
    fn link(kind: &'static Kind, air: bool) -> Link<Fake> {
        let power = if kind.battery.len() == 1 { [0, 16, 0] } else { [75, 0, 0] };
        Link { pipe: Fake { kind, told: vec![].into(), out: VecDeque::new().into(), sleepy: 0.into(), there: true.into(), power }, kind, air }
    }
    /// What it was told, without the order to keep it.
    fn told(id: u16, change: &dyn Fn(&mut Config)) -> Vec<String> {
        let (kind, _, air) = library(id).unwrap();
        let link = link(kind, air);
        let old = kind.recall(None);
        let mut new = old.clone();
        change(&mut new);
        link.apply(&old, &new).unwrap();
        // The next time it is known.
        assert_eq!(kind.recall(Some(&new)), new);
        let mut all = link.pipe.told.take();
        assert_eq!(all.pop().unwrap(), kind.save.told(Values::default()));
        all.iter().map(|(f, b)| b.iter().fold(if *f { "f".to_string() } else { String::new() }, |s, b| s + &format!("{b:02x}"))).collect()
    }
    fn mouse(change: impl Fn(&mut Mouse)) -> impl Fn(&mut Config) {
        move |c| change(c.mouse.as_mut().unwrap())
    }
    fn paint(effect: &'static str, color: Rgb, brightness: u8) -> impl Fn(&mut Config) {
        move |c| c.light = Some(Light { effect: effect.into(), color, speed: 1, brightness, keys: vec![] })
    }

    #[test]
    fn messages_are_those_of_the_source() {
        let speeds = |dpi: &'static [u32]| mouse(move |m| m.dpi = dpi.to_vec());
        // As the tests of rivalcfg expect them.
        assert_eq!(told(0x1700, &speeds(&[1000, 12000])), ["030001090042", "030002770042"]);
        assert_eq!(told(0x1852, &speeds(&[200, 400, 800, 1600])), ["6d040002040912"]);
        assert_eq!(told(0x1832, &speeds(&[200, 400, 800, 18000])), ["55000f0104000800100068"]
            .map(|s| s.to_string() + "01"));
        assert_eq!(told(0x1824, &speeds(&[200, 400, 800, 1600])), ["0b00040104081224"]);
        assert_eq!(told(0x1840, &mouse(|m| m.polling = 1000)), ["6b00"]);
        assert_eq!(told(0x1720, &mouse(|m| m.polling = 125)), ["540004"]);
        assert_eq!(told(0x1824, &paint("Disco", [0xab, 0xcd, 0xef], 100)), ["050001abcdef64", "050002abcdef64", "050003abcdef64", "050004abcdef64", "060006"]);
        assert_eq!(told(0x1852, &paint("Reactive", [0xff, 0x18, 2], 100)), ["660100ff1802"]);
        assert_eq!(told(0x1852, &|c| { c.more.insert("sleep".into(), 7); }), ["69804f12"]);
        let keys = told(0x1840, &|c| {
            c.bindings.insert("DPI button".into(), "Volume up".into());
            c.bindings.insert("Back button".into(), "A".into());
        });
        assert_eq!(keys, ["6a01000000000200000000030000000051040000000500000000".to_string() + "61e9000000" + "31000000003200000000"]);
        let old = told(0x1824, &|c| { c.bindings.insert("Wheel up".into(), "Nothing".into()); });
        assert_eq!(old, ["070001000200030004000500300000003200"]);
        // Both ways on their own, side by side or one after the other.
        assert_eq!(told(0x1870, &speeds(&[200, 400])), ["34020004040808"]);
        assert_eq!(told(0x1872, &speeds(&[100, 200])), ["2c02010002000000", "0002000000"].concat().split(' ').map(String::from).collect::<Vec<_>>());
    }

    #[test]
    fn long_messages_have_everything_in_its_place() {
        let red = told(0x1720, &paint("Static", [0x12, 0x34, 0x56], 100));
        assert_eq!(red[0], format!("f5b0000e803{}01{}0112345612345600", "00".repeat(14), "00".repeat(7)));
        assert_eq!(red.len(), 2);
        let long = told(0x1700, &paint("Static", [0x12, 0x34, 0x56], 100));
        assert_eq!(long[1], format!("f0500011d01023151ffc800{}200140036005ff00dc058a020000000001000000e803", "00".repeat(130)));
        // 0x05 0x00, 139 of its own, and the rest.
        assert_eq!((long[0].len() - 1) / 2, 2 + 139 + 6 + 2 + 4 + 6 + 2 + 2);
        // Darker, by its own means and by the colour.
        assert_eq!(told(0x182e, &paint("Static", [200, 100, 0], 50))[0], "5f8000");
        assert_eq!(told(0x1838, &paint("Static", [200, 100, 0], 50))[1], "610100643200");
        assert_eq!(told(0x1369, &paint("Breathing", [255; 3], 60)), ["050103", "070103"]);
        assert_eq!(told(0x183c, &paint("Rainbow", [255; 3], 75))[0], "2332");
    }

    #[test]
    fn every_line_of_the_list_is_good() {
        let ids: Vec<u16> = KINDS.iter().flat_map(|k| &k.models).map(|m| m.0).collect();
        assert!(ids.len() == 75 && ids.iter().collect::<HashSet<_>>().len() == 75);
        for k in KINDS.iter() {
            let air = k.models[0].2;
            let device = k.device("x".into(), k.models[0].1, air, 1);
            let old = k.recall(None);
            let has = |c: &str| device.capabilities.contains(&c);
            assert!(k.speeds[0].0 == k.range[0] && k.speeds.last().unwrap().0 == k.range[1] && k.speeds.windows(2).all(|w| w[0].0 < w[1].0) && matches!(k.part, 0 | 3));
            assert_eq!(k.dpi.iter().map(|d| k.near(*d).0).collect::<Vec<_>>(), k.dpi);
            assert!(old.bindings.is_empty() || old.bindings["Left button"] == CLICKS[0] && old.bindings.contains_key("DPI button"));
            let step = |change: &dyn Fn(&mut Config), count: usize| {
                let link = link(k, air);
                let mut new = old.clone();
                change(&mut new);
                link.apply(&old, &new).unwrap();
                assert_eq!(link.pipe.told.borrow().len(), if count > 0 { count + 1 } else { 0 }, "{} {new:?}", k.models[0].1);
                assert_eq!(k.recall(Some(&new)), new);
            };
            step(&|_| {}, 0);
            step(&mouse(|m| m.dpi[0] = k.range[1]), 1);
            // Where its button alone switches there is nothing to tell.
            step(&mouse(|m| m.active = 2), usize::from(!has("switched")));
            for r in RATES {
                step(&mouse(|m| m.polling = r), 1);
            }
            for e in &device.limits.more {
                (0..e.names.len() as i32).for_each(|i| step(&|c| { c.more.insert(e.id.into(), i); }, 1));
            }
            for (effect, all) in &k.effects {
                step(&paint(effect, [9; 3], 75), all.len() + usize::from(k.bright.is_some()));
            }
            for (_, names) in &device.limits.actions {
                for n in names {
                    assert_eq!(&called(act(n).unwrap()), n);
                    step(&|c| { c.bindings.insert("Right button".into(), n.clone()); }, usize::from(n != CLICKS[1]));
                }
            }
            if has("battery") {
                assert_eq!(link(k, air).battery().unwrap(), (Some(75), false));
            }
            assert_eq!(k.battery.is_empty(), !has("battery"));
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for k in KINDS.iter() {
            let link = link(k, k.models[0].2);
            let old = k.recall(None);
            let wrong = |change: &dyn Fn(&mut Config)| {
                let mut c = old.clone();
                change(&mut c);
                assert!(link.apply(&old, &c).is_err() && link.pipe.told.borrow().is_empty(), "{c:?}");
            };
            wrong(&mouse(|m| m.dpi = vec![800; 6]));
            wrong(&mouse(|m| m.dpi.clear()));
            wrong(&mouse(|m| m.dpi[0] = k.range[1] + 100));
            wrong(&mouse(|m| m.active = 9));
            wrong(&mouse(|m| m.polling = 2000));
            wrong(&mouse(|m| m.lift = 1));
            wrong(&|c| c.mouse = None);
            wrong(&|c| c.sleep = 1);
            wrong(&paint("Party", [1; 3], 50));
            wrong(&paint("Static", [1; 3], 101));
            wrong(&|c| { c.more.insert("sleep".into(), 99); });
            wrong(&|c| { c.bindings.insert("Left button".into(), "Nothing".into()); });
            wrong(&|c| { c.bindings.insert("Right button".into(), "Ctrl+C".into()); });
            // What was kept by something else is not taken over.
            let odd = Config { mouse: Some(Mouse { dpi: vec![1; 9], active: 0, polling: 7, lift: 3, snapping: true }), bindings: [("Left button".into(), "Party".into())].into(), more: [("sleep".into(), 99), ("x".into(), 1)].into(), ..Default::default() };
            assert_eq!(k.recall(Some(&odd)), old);
            if !k.battery.is_empty() {
                link.pipe.there.set(false);
                assert!(link.battery().is_err());
                wrong(&mouse(|m| m.polling = 500));
            }
        }
        // It wakes up when it is asked, or sleeps on.
        let k = library(0x1838).unwrap().0;
        let link = link(k, true);
        link.pipe.sleepy.set(2);
        assert_eq!(link.battery().unwrap(), (Some(75), false));
        link.pipe.sleepy.set(200);
        assert_eq!(link.battery().unwrap_err(), OFFLINE);
    }
}
