//! Keyboards of ROYUAN, which Akko, MonsGeek, Epomaker, Attack Shark, Keydous, YUNZII and some 200
//! other brands put their name on.
//!
//! There are two kinds, whose messages have the same numbers for different things. Which one it is
//! comes from the device library, by the number that a keyboard says it has. One that is not in it
//! is told apart by its answers. Its receiver passes nothing on by itself, see `gearhub`.
//! The facts and the library come from sharkfin (GPL-3.0), which has them from real keyboards and
//! from their firmware.
use super::*;
use compx::{Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;

pub struct Royuan;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const ASLEEP: &str = "The keyboard does not answer. Press a key on it, then try again.";
const REFUSED: &str = "The keyboard did not take it. Try again.";
const SIZE: usize = 64;
/// Places for keys in one layer.
const PLACES: usize = 128;

type Code = [u8; 4];
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    First,
    Second,
}
use Kind::*;
impl Kind {
    /// The numbers of its messages: profile, keys, delay, sleep.
    fn profile(self) -> u8 {
        if self == First { 0x05 } else { 0x04 }
    }
    fn delay(self) -> u8 {
        if self == First { 0x11 } else { 0x06 }
    }
    fn nap(self) -> u8 {
        if self == First { 0x12 } else { 0x11 }
    }
}
/// To ask for something is the same number with this.
const ASK: u8 = 0x80;
const LIGHT: u8 = 0x07;
const EDGE: u8 = 0x08;
const OPTIONS: u8 = 0x06;
const WHO: u8 = 0x0f;
const HELD: u8 = 0x10;
const SWITCHES: u8 = 0x65;

// ---------- The library ----------

/// Where a key is, what it does from the factory, and its place in the wiring if that is known.
#[derive(Clone, Debug, PartialEq)]
struct Spot {
    place: [u16; 4],
    code: Code,
    slot: Option<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Effect {
    mode: u8,
    coloured: bool,
    way: u8,
}
#[derive(Clone, Debug, PartialEq)]
struct Board {
    id: u32,
    name: String,
    kind: Option<Kind>,
    flags: String,
    /// How bright it gets, and its effects.
    most: u8,
    effects: Vec<Effect>,
    spots: Vec<Spot>,
    wiring: Vec<Code>,
    profiles: u8,
    /// Some keep colours smaller than they were sent.
    scale: u16,
}
impl Board {
    fn has(&self, flag: char) -> bool {
        self.flags.contains(flag)
    }
}
struct Library(String);
impl Library {
    fn open() -> Self {
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(include_bytes!("../../data/royuan.z"));
        Self(raw.ok().and_then(|r| String::from_utf8(r).ok()).unwrap_or_default())
    }
    fn makers(&self) -> impl Iterator<Item = u16> + '_ {
        self.0.lines().next().unwrap_or("").trim_start_matches('@').split(',').filter_map(|v| u16::from_str_radix(v, 16).ok())
    }
    fn table(&self, kind: char, i: &str) -> Option<&str> {
        self.0.lines().filter_map(|l| l.strip_prefix(kind)).nth(i.parse().ok()?)
    }
    fn spots(text: &str) -> Vec<Spot> {
        text.split(';').filter_map(|k| {
            let n: Vec<&str> = k.split(',').collect();
            let [x, y, w, h, code, slot] = n[..] else { return None };
            let n = |s: &str| s.parse::<u16>().ok();
            Some(Spot { place: [n(x)?, n(y)?, n(w)?, n(h)?], code: u32::from_str_radix(code, 16).ok()?.to_be_bytes(), slot: slot.parse().ok() })
        }).collect()
    }
    fn board(&self, line: &str) -> Option<Board> {
        let cells: Vec<&str> = line.split('\t').collect();
        let [id, name, kind, flags, light, layout, wiring, profiles, scale] = cells[..] else { return None };
        let mut most = 4;
        let mut effects = vec![];
        if let Some((bright, all)) = self.table('*', light).and_then(|t| t.split_once('|')) {
            most = bright.parse().ok()?;
            effects = all.split('|').filter_map(|e| {
                let at = e.find(['r', 'n'])?;
                Some(Effect { mode: e[..at].parse().ok()?, coloured: &e[at..=at] == "r", way: e[at + 1..].parse().ok()? })
            }).collect();
        }
        let digits = self.table('=', wiring).unwrap_or("").as_bytes();
        let digit = |i: usize| digits.get(i).and_then(|d| (*d as char).to_digit(16)).unwrap_or(0) as u8;
        let byte = |i: usize| digit(2 * i) << 4 | digit(2 * i + 1);
        Some(Board {
            id: id.parse().ok()?, name: name.trim().into(), flags: flags.into(), most, effects,
            kind: match kind { "y" => Some(First), "g" => Some(Second), _ => None },
            spots: self.table('#', layout).map(Self::spots).unwrap_or_default(),
            wiring: if digits.is_empty() { vec![] } else { (0..PLACES).map(|i| std::array::from_fn(|b| byte(4 * i + b))).collect() },
            profiles: profiles.parse().ok()?, scale: scale.parse().ok()?,
        })
    }
    fn find(&self, id: u32) -> Option<Board> {
        let start = format!("{id}\t");
        self.board(self.0.lines().find(|l| l.starts_with(&start))?)
    }
    /// For one without a picture: the one with the most keys, all but two of which are on it.
    fn guess(&self, map: &[Code]) -> Vec<Spot> {
        let count = |all: &mut dyn Iterator<Item = Code>| all.fold(HashMap::<Code, usize>::new(), |mut n, c| {
            *n.entry(c).or_default() += 1;
            n
        });
        let there = count(&mut map.iter().copied().filter(|c| *c != [0; 4]));
        let all: usize = there.values().sum();
        let (mut best, mut most) = (vec![], 0);
        for spots in self.0.lines().filter_map(|l| l.strip_prefix('#')).map(Self::spots) {
            let wants = count(&mut spots.iter().map(|s| s.code));
            // It may have a few that only other countries get.
            let missing: usize = wants.iter().map(|(c, n)| n.saturating_sub(there.get(c).copied().unwrap_or(0))).sum();
            let fits = spots.len() as i32 - 3 * missing as i32;
            if missing <= 2 && spots.len() + 8 >= all && fits > most {
                (best, most) = (spots, fits);
            }
        }
        best
    }
}

/// Which place each key has. `maps` are the layers for typing, as they are now.
fn places(board: &Board, maps: &[Vec<Code>]) -> Vec<Option<u8>> {
    let fits = |pairs: &mut dyn Iterator<Item = (usize, Code)>| {
        let (mut all, mut same) = (0, 0);
        for (slot, code) in pairs {
            all += 1;
            same += usize::from(maps.iter().any(|m| m.get(slot) == Some(&code)));
        }
        all > 0 && same * 10 >= all * 8
    };
    let given = fits(&mut board.spots.iter().filter_map(|s| Some((s.slot?.into(), s.code))));
    let wired = fits(&mut board.wiring.iter().copied().enumerate().filter(|w| w.1 != [0; 4]));
    let mut order: Vec<usize> = (0..board.spots.len()).collect();
    // The wiring goes down each column, from the left to the right.
    order.sort_by_key(|i| (board.spots[*i].place[0], board.spots[*i].place[1]));
    let mut out = vec![None; board.spots.len()];
    let mut taken = HashSet::new();
    let mut done = HashSet::new();
    let mut give = |i: usize, slot: usize, out: &mut Vec<Option<u8>>| {
        if taken.insert(slot) {
            out[i] = Some(slot as u8);
        }
    };
    for &i in &order {
        let s = &board.spots[i];
        if let Some(slot) = s.slot.filter(|_| given) {
            give(i, slot.into(), &mut out);
            continue;
        }
        if !done.insert(s.code) {
            continue;
        }
        let same: Vec<usize> = order.iter().copied().filter(|o| board.spots[*o].code == s.code).collect();
        let held = |m: &[Code]| Some((0..m.len()).filter(|n| m[*n] == s.code).collect::<Vec<_>>()).filter(|h| h.len() == same.len());
        let known = wired.then(|| held(&board.wiring)).flatten().or_else(|| {
            // What most profiles say. Somebody may have changed one of them.
            let votes: Vec<_> = maps.iter().filter_map(|m| held(m)).collect();
            let most = votes.iter().map(|v| votes.iter().filter(|o| *o == v).count()).max()?;
            votes.iter().find(|v| votes.iter().filter(|o| o == v).count() == most).cloned()
        });
        for (i, slot) in same.into_iter().zip(known.unwrap_or_default()) {
            give(i, slot, &mut out);
        }
    }
    // The last one that is left can only be there.
    let open: Vec<usize> = (0..out.len()).filter(|i| out[*i].is_none()).collect();
    let left: Vec<usize> = maps.first().map_or(vec![], |m| (0..m.len()).filter(|s| m[*s] != [0; 4] && !taken.contains(s)).collect());
    if let ([i], [slot]) = (&open[..], &left[..]) {
        out[*i] = Some(*slot as u8);
    }
    let found = out.iter().flatten().count();
    if found * 10 < out.len() * 6 { vec![] } else { out }
}

// ---------- What a key does ----------

const NOTHING: &str = "Nothing";
const BELOW: &str = "Same as the layer below";
const HOLD: &str = "Hold for layer 2";
const FN: Code = [10, 1, 0, 0];
const MEDIA: Names =
    &[(0xcd, "Play / pause"), (0xb7, "Stop"), (0xe2, "Mute"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track")];
const CLICKED: [(u8, &str); 5] = [(0xf0, CLICKS[0]), (0xf1, CLICKS[1]), (0xf2, CLICKS[2]), (0xf3, CLICKS[3]), (0xf4, CLICKS[4])];
fn does(c: Code, layer: usize) -> String {
    let named = match c {
        [0, 0, 0, 0] => Some(if layer > 0 { BELOW } else { NOTHING }.into()),
        FN => Some(HOLD.into()),
        [0, 0, key, 0] => Some(via::name(key.into(), 0)),
        [0, held @ 0xe0..=0xe3, key, 0] => Some(via::name(u16::from_be_bytes([1 << (held - 0xe0), key]), 0)),
        [1, 0, button, 0] => CLICKED.iter().find(|b| b.0 == button).map(|b| b.1.into()),
        [3, 0, key, 0] => MEDIA.iter().find(|m| m.0 == key).map(|m| m.1.into()),
        _ => None,
    };
    named.filter(|n| code(n, layer) == Some(c)).unwrap_or_else(|| format!("0x{:08X}", u32::from_be_bytes(c)))
}
fn code(name: &str, layer: usize) -> Option<Code> {
    match name {
        NOTHING => return (layer == 0).then_some([0; 4]),
        BELOW => return (layer > 0).then_some([0; 4]),
        HOLD => return Some(FN),
        _ => {}
    }
    if let Some(m) = MEDIA.iter().find(|m| m.1 == name) {
        return Some([3, 0, m.0, 0]);
    }
    if let Some(b) = CLICKED.iter().find(|b| b.1 == name) {
        return Some([1, 0, b.0, 0]);
    }
    // A copy may bring back something that has only a number here.
    if let Some(n) = name.strip_prefix("0x").filter(|n| n.len() == 8).and_then(|n| u32::from_str_radix(n, 16).ok()) {
        return Some(n.to_be_bytes());
    }
    match via::code(name, 0)?.to_be_bytes() {
        [0, key @ (4..=0xa4 | 0xe0..=0xe7)] => Some([0, 0, key, 0]),
        [held @ (1 | 2 | 4 | 8), key @ 4..=0xa4] => Some([0, 0xe0 + held.trailing_zeros() as u8, key, 0]),
        _ => None,
    }
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    let mut all = vec![("", vec![NOTHING.to_string(), BELOW.into(), HOLD.into()])];
    all.extend(via::typed());
    all.push(("Media", MEDIA.iter().map(|m| m.1.into()).collect()));
    all.push(("Mouse", CLICKED.iter().map(|b| b.1.into()).collect()));
    all.iter_mut().for_each(|g| g.1.retain(|n| code(n, 0).or_else(|| code(n, 1)).is_some()));
    all
}

// ---------- Light ----------

const OFF: &str = "Off";
const UNCHANGED: &str = "Unchanged";
const EFFECTS: Names = &[
    (1, "Static"), (2, "Breathing"), (3, "Cycle"), (4, "Waves"), (5, "Ripple"), (6, "Stars"), (7, "Flow"), (8, "Reactive"), (9, "Layers"), (10, "Sine wave"),
    (11, "Spring"), (12, "Neon"), (14, "Radiant"), (15, "Loop"), (16, "Colour grid"), (17, "Snowfall"), (18, "Meteor"), (19, "Silent snow"), (23, "Train"), (24, "Endless"),
];
/// Every one of them knows these.
const USUAL: [Effect; 3] = [Effect { mode: 1, coloured: true, way: 0 }, Effect { mode: 2, coloured: true, way: 0 }, Effect { mode: 3, coloured: false, way: 0 }];
const EDGES: [&str; 6] = [OFF, "Static", "Breathing", "Cycle", "Wave", "Snake"];
/// The colours that have a number, for those with one and with the other meaning of 7 and 8.
const GIVEN: [[Rgb; 7]; 2] = [
    [[255, 0, 0], [255, 128, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255]],
    [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 85, 0], [255, 0, 255], [255, 187, 0], [255, 255, 221]],
];
/// Darker than this is no light, and full white has another meaning.
fn sent(c: Rgb) -> Rgb {
    match c {
        [255, 255, 255] => [250; 3],
        c if c.iter().all(|v| *v < 8) => [8; 3],
        c => c,
    }
}
impl Board {
    fn kept(&self, c: Rgb) -> Rgb {
        sent(c).map(|v| if self.scale < 255 { (u16::from(v) * self.scale / 255) as u8 } else { v })
    }
    /// 7 and 8 are one colour and all of them, or the other way round.
    fn plain(&self) -> u8 {
        if self.has('s') { 8 } else { 7 }
    }
    fn mixed(&self) -> u8 {
        15 - self.plain()
    }
    fn colour(&self, b: &[u8]) -> Rgb {
        let number = b[4] & 15;
        if let Some(c) = GIVEN[usize::from(self.has('s'))].get(usize::from(number)) {
            return *c;
        }
        let c: Rgb = [b[5], b[6], b[7]].map(|v| if self.scale < 255 { (u16::from(v) * 255).div_ceil(self.scale).min(255) as u8 } else { v });
        if c == [250; 3] { [255; 3] } else { c }
    }
    fn effects(&self) -> &[Effect] {
        if self.effects.is_empty() { &USUAL } else { &self.effects }
    }
    fn slowest(&self) -> u8 {
        if self.kind == Some(First) { 5 } else { 4 }
    }
    fn level(&self, percent: u8) -> u8 {
        ((u16::from(percent) * u16::from(self.most) + 50) / 100).clamp(1, self.most.into()) as u8
    }
    fn light(&self, s: &Sheet, saved: Option<&Light>) -> Light {
        let b = &s.light;
        let named = |m: u8| self.effects().iter().find(|e| e.mode == m).and_then(|e| EFFECTS.iter().find(|n| n.0 == e.mode));
        let dark = b[3] == 0 || s.dark();
        let color = saved.map(|l| l.color).filter(|c| b[4] & 15 > 6 && self.kept(*c) == [b[5], b[6], b[7]]).unwrap_or_else(|| self.colour(b));
        Light {
            effect: if dark { OFF.into() } else { named(b[1]).map_or(UNCHANGED, |n| n.1).into() },
            color,
            speed: match self.slowest().saturating_sub(b[2]) { 0 | 1 => 0, 2 => 1, _ => 2 },
            // While it is off, it does not tell how bright it was.
            brightness: if b[3] == 0 { saved.map_or(100, |l| l.brightness) } else { (u16::from(b[3].min(self.most)) * 100 / u16::from(self.most)) as u8 },
            keys: vec![],
        }
    }
}

// ---------- Everything it holds ----------

#[derive(Clone, Debug, Default, PartialEq)]
struct Sheet {
    profile: u8,
    light: Vec<u8>,
    edge: Vec<u8>,
    options: Vec<u8>,
    delay: Vec<u8>,
    nap: Vec<u8>,
    /// For typing, and while Fn is held.
    layers: [Vec<Code>; 2],
    /// How far each key has to go, what it is, and how far to press and to lift it again.
    travel: [Vec<u16>; 4],
}
const COLUMNS: [u8; 4] = [0, 7, 2, 3];
const RAPID: u16 = 0x80;
const UNLIT: u8 = 16;
/// Set while it is used with a Mac. Then it is not sure what the others mean.
const MAC: u8 = 6;
impl Sheet {
    fn dark(&self) -> bool {
        self.options.get(2).is_some_and(|o| o & UNLIT > 0)
    }
    fn nap(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.nap[at], self.nap[at + 1]])
    }
}
const NAPS: [(u16, &str); 8] = [(60, "1 min"), (120, "2 min"), (180, "3 min"), (300, "5 min"), (600, "10 min"), (900, "15 min"), (1800, "30 min"), (3600, "1 hour")];
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Rainbow,
    Edge,
    Delay,
    Nap,
    Lock,
    Depth,
    Rapid,
    Step,
}
use What::*;
const EXTRAS: [(What, &str, &str, &str); 8] = [
    (Rainbow, "rainbow", "All colours", "Uses many colours in place of one."),
    (Edge, "edge", "Light around it", "In the same colour as the keys."),
    (Delay, "debounce", "Key delay", "Lower is faster, higher stops double letters."),
    (Nap, "sleep", "Sleeps after", "While it is used without its cable."),
    (Lock, "lock", "Lock the Windows key", ""),
    (Depth, "depth", "Keys react at", "How far a key has to go down. For all keys."),
    (Rapid, "rapid", "Rapid trigger", "A key is ready again as soon as it goes up a little."),
    (Step, "step", "Rapid trigger distance", "How little is enough for that."),
];

#[derive(Clone, Debug, PartialEq)]
struct Known {
    board: Board,
    kind: Kind,
    air: bool,
    version: u16,
    slots: Vec<Option<u8>>,
    extras: Vec<What>,
}
impl Known {
    fn names(&self, what: What) -> Vec<&'static str> {
        match what {
            Rainbow | Lock | Rapid => SWITCH.iter().map(|n| n.1).collect(),
            Edge => EDGES.to_vec(),
            Delay => vec![],
            Nap => NAPS.iter().map(|n| n.1).collect(),
            Depth | Step => vec![],
        }
    }
    /// Of those without names, and what it is counted in: hundredths of a millimetre.
    fn range(&self, what: What) -> ([i32; 3], &'static str) {
        match what {
            Delay => ([1, 10, 1], " ms"),
            Depth => ([20, 330, 10], "/100 mm"),
            // The first kind takes anything less for that.
            Step => ([if self.kind == First { 30 } else { 10 }, 200, 10], "/100 mm"),
            _ => ([0; 3], ""),
        }
    }
    /// How far one count is, in thousandths of a millimetre.
    fn unit(&self) -> u32 {
        match (self.kind, self.version) {
            (First, _) | (Second, ..0x0300) => 100,
            (Second, ..0x0500) => 10,
            _ => 5,
        }
    }
    /// The first kind counts one less than it means.
    fn counts(&self, hundredths: i32) -> u16 {
        (hundredths as u32 * 10 / self.unit()) as u16 - u16::from(self.kind == First)
    }
    fn hundredths(&self, counts: u16) -> i32 {
        ((u32::from(counts) + u32::from(self.kind == First)) * self.unit() / 10) as i32
    }
    /// Where there are keys.
    fn keyed<'a>(&self, s: &'a Sheet) -> impl Iterator<Item = usize> + 'a {
        let most = self.width();
        s.layers[0].iter().enumerate().filter(move |(i, c)| *i < most && **c != [0; 4]).map(|(i, _)| i)
    }
    fn width(&self) -> usize {
        if self.kind == First { 126 } else { PLACES }
    }
    /// Less than zero for something that has no name here.
    fn number(&self, what: What, s: &Sheet) -> i32 {
        let find = |n: Option<usize>| n.map_or(-1, |n| n as i32);
        // Less than zero as well where not all keys are the same.
        let far = |columns: &[usize]| {
            let mut all = columns.iter().flat_map(|c| self.keyed(s).map(|k| s.travel[*c][k]));
            let first = all.next();
            first.filter(|f| all.all(|v| v == *f)).map_or(-1, |f| self.hundredths(f))
        };
        let every = |column: usize, wants: &dyn Fn(u16) -> bool| self.keyed(s).all(|k| wants(s.travel[column][k]));
        match what {
            Rainbow => (s.light[4] & 15 == self.board.mixed()).into(),
            Edge => find(Some(usize::from(s.edge[1])).filter(|n| *n < EDGES.len())),
            Delay => s.delay[if self.kind == First { 2 } else { 1 }].into(),
            Nap => find(NAPS.iter().position(|n| n.0 == s.nap(self.nap_at() + 2))),
            Lock => (s.options[2] & 1).into(),
            Depth => far(&[0]),
            Rapid if every(1, &|v| v & RAPID > 0) => 1,
            Rapid if every(1, &|v| v & RAPID == 0) => 0,
            Rapid => -1,
            Step => far(&[2, 3]),
        }
    }
    fn nap_at(&self) -> usize {
        if self.kind == First { 1 } else { 8 }
    }
    fn config(&self, s: &Sheet, saved: Option<&Light>) -> Config {
        let bindings = self.slots.iter().enumerate().filter_map(|(i, slot)| Some((i, (*slot)?))).flat_map(|(i, slot)| {
            [0, 1].map(|l| (format!("{l}.{i}"), does(s.layers[l][usize::from(slot)], l)))
        });
        Config {
            profile: s.profile,
            light: Some(self.board.light(s, saved)),
            bindings: bindings.collect(),
            more: self.extras.iter().map(|w| (EXTRAS.iter().find(|e| e.0 == *w).unwrap().1.into(), self.number(*w, s))).collect(),
            ..Default::default()
        }
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Sheet> {
        let (Some(a), Some(b)) = (&old.light, &new.light) else { return Err(INVALID.into()) };
        let same = Config { light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..old.clone() };
        if same != *new || !old.bindings.keys().eq(new.bindings.keys()) || !old.more.keys().eq(new.more.keys()) || b.speed > 2 || b.brightness > 100 || !b.keys.is_empty() {
            return Err(INVALID.into());
        }
        let mut out = s.clone();
        let board = &self.board;
        let changed = |w: What| {
            let id = EXTRAS.iter().find(|e| e.0 == w).unwrap().1;
            new.more.get(id).copied().filter(|n| old.more.get(id) != Some(n) && *n != -1)
        };
        for w in &self.extras {
            let count = self.names(*w).len() as i32;
            let [least, most, _] = if count > 0 { [0, count - 1, 1] } else { self.range(*w).0 };
            // A copy may bring back what its own program had set.
            let least = if matches!(w, Depth | Step) { if self.kind == First { 10 } else { 1 } } else { least };
            if changed(*w).is_some_and(|n| !(least..=most.max(if *w == Depth { 400 } else { most })).contains(&n)) {
                return Err(INVALID.into());
            }
        }

        if a != b {
            let l = &mut out.light;
            if b.effect == OFF {
                l[3] = 0;
            } else {
                if a.effect != b.effect && b.effect != UNCHANGED {
                    let e = board.effects().iter().find(|e| EFFECTS.iter().any(|n| n.0 == e.mode && n.1 == b.effect)).ok_or(INVALID)?;
                    if l[1] != e.mode {
                        (l[1], l[4]) = (e.mode, e.way << 4 | l[4] & 15);
                    }
                }
                if a.brightness != b.brightness || a.effect == OFF {
                    l[3] = board.level(b.brightness);
                }
            }
            if a.speed != b.speed {
                l[2] = board.slowest() - [0, 2, 4][usize::from(b.speed)];
            }
            if a.color != b.color {
                l[5..8].copy_from_slice(&sent(b.color));
                l[4] = l[4] & 0xf0 | board.plain();
            }
            if s.dark() && b.effect != OFF {
                if s.options[2] & MAC > 0 {
                    return Err("Its light was turned off on the keyboard. Turn it on there first.".into());
                }
                out.options[2] &= !UNLIT;
            }
        }
        if let Some(n) = changed(Rainbow) {
            // A colour with a number becomes that colour.
            let c = sent(board.colour(&out.light));
            out.light[5..8].copy_from_slice(&c);
            out.light[4] = out.light[4] & 0xf0 | if n > 0 { board.mixed() } else { board.plain() };
        }
        if out.light != s.light && board.scale < 255 && a.color == b.color && out.light[4] & 15 > 6 {
            // It makes them smaller each time.
            out.light[5..8].copy_from_slice(&sent(b.color));
        }
        if self.extras.contains(&Edge) && (changed(Edge).is_some() || a.color != b.color) {
            let e = &mut out.edge;
            if let Some(n) = changed(Edge) {
                e[1] = n as u8;
                if e[3] == 0 {
                    e[3] = 4;
                }
            }
            e[4] = e[4] & 0xf0 | if e[1] == 3 { board.mixed() } else { board.plain() };
            e[5..8].copy_from_slice(&sent(b.color));
        }
        if let Some(n) = changed(Delay) {
            out.delay[if self.kind == First { 2 } else { 1 }] = n as u8;
        }
        if let Some(n) = changed(Nap) {
            let to = NAPS[n as usize].0;
            for i in 0..4 {
                let at = self.nap_at() + 2 * i;
                // The deep sleep comes after the light one.
                let to = if i < 2 { to } else { s.nap(at).max(to).max(600) };
                out.nap[at..at + 2].copy_from_slice(&to.to_le_bytes());
            }
        }
        if let Some(n) = changed(Lock) {
            if s.options[2] & MAC > 0 {
                return Err("This works only while the keyboard is set to Windows.".into());
            }
            out.options[2] = out.options[2] & !1 | n as u8;
        }
        for (id, name) in new.bindings.iter().filter(|(id, name)| old.bindings.get(*id) != Some(*name)) {
            let (layer, i) = id.split_once('.').and_then(|(l, i)| Some((l.parse::<usize>().ok()?, i.parse::<usize>().ok()?))).ok_or(INVALID)?;
            let slot = self.slots.get(i).copied().flatten().ok_or(INVALID)?;
            let to = code(name, layer).ok_or_else(|| match name.as_str() {
                NOTHING => "On layer 2 a key without anything does the same as on layer 1.".to_string(),
                BELOW => "There is no layer below the first one.".into(),
                _ => INVALID.into(),
            })?;
            *out.layers.get_mut(layer).and_then(|l| l.get_mut(usize::from(slot))).ok_or(INVALID)? = to;
        }
        let keys: Vec<usize> = self.keyed(s).collect();
        if let Some(n) = changed(Depth) {
            keys.iter().for_each(|k| out.travel[0][*k] = self.counts(n));
        }
        if let Some(n) = changed(Rapid) {
            keys.iter().for_each(|k| out.travel[1][*k] = s.travel[1][*k] & !RAPID | if n > 0 { RAPID } else { 0 });
        }
        if let Some(n) = changed(Step) {
            keys.iter().for_each(|k| (out.travel[2][*k], out.travel[3][*k]) = (self.counts(n), self.counts(n)));
        }
        Ok(out)
    }
    /// A colour ends using all of them, and what has no value in a copy stays as it is.
    fn meant(&self, old: &Config, new: &Config) -> Config {
        let color = |c: &Config| c.light.as_ref().map(|l| l.color);
        let mut out = new.clone();
        if color(old) != color(new) && old.more.get("rainbow") == new.more.get("rainbow") {
            out.more.entry("rainbow".into()).and_modify(|n| *n = 0);
        }
        for (id, n) in out.more.iter_mut().filter(|m| *m.1 == -1) {
            *n = old.more.get(id).copied().unwrap_or(-1);
        }
        out
    }
    /// Whether it holds what was meant. It rounds how bright it is and some colours.
    fn agrees(&self, now: &Config, new: &Config) -> bool {
        let (Some(a), Some(b)) = (&now.light, &new.light) else { return false };
        let light = a.effect == b.effect && a.speed == b.speed && self.board.kept(a.color) == self.board.kept(b.color)
            && (b.effect == OFF || self.board.level(a.brightness) == self.board.level(b.brightness));
        light && Config { light: None, ..now.clone() } == Config { light: None, ..new.clone() }
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let more = self.extras.iter().map(|w| {
            let (_, id, name, note) = *EXTRAS.iter().find(|e| e.0 == *w).unwrap();
            Choice { id, name, note, names: self.names(*w), range: self.range(*w).0, unit: self.range(*w).1 }
        });
        let mapped = self.slots.iter().any(Option::is_some);
        let effects = self.board.effects().iter().filter_map(|e| EFFECTS.iter().find(|n| n.0 == e.mode)).map(|n| n.1.to_string());
        let limits = Limits {
            effects: [OFF.to_string()].into_iter().chain(effects).collect(), layers: if mapped { 2 } else { 0 },
            keys: if mapped { self.board.spots.iter().map(|s| s.place).collect() } else { vec![] }, actions: if mapped { choices() } else { vec![] },
            more: more.collect(), ..Default::default()
        };
        let capabilities = [
            ("battery", self.air), ("lighting", true), ("sync", true), ("brightness", true), ("speed", true), ("keymap", mapped), ("more", !self.extras.is_empty()), ("profiles", self.board.profiles > 1),
        ];
        Device {
            id, model: self.board.name.clone(), kind: "keyboard", connection: if self.air { "2.4 GHz" } else { "USB" },
            revision: format!("{:04X}", if self.version > 0 { self.version } else { revision }), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits, profiles: self.board.profiles.max(1), rules: Rules::default(), error: None,
        }
    }
}

// ---------- The way there ----------

trait Pipe {
    fn put(&self, b: &[u8; SIZE]) -> Result<()>;
    fn get(&self) -> Result<[u8; SIZE]>;
    fn wait(&self, ms: u64);
}
/// With its check: after seven bytes, or for light after eight.
fn sealed(b: &[u8], at: usize) -> [u8; SIZE] {
    let mut out = [0; SIZE];
    out[..b.len()].copy_from_slice(b);
    out[at] = 255 - out[..at].iter().fold(0u8, |s, b| s.wrapping_add(*b));
    out
}
const CHOOSE: u8 = 0xf6;
const READY: u8 = 0xf7;
const FETCH: u8 = 0xfc;
const KEYBOARD: u8 = 10;
struct Air<P> {
    pipe: P,
    /// Through a receiver, and whether that knows whom to ask.
    air: Cell<bool>,
    chosen: Cell<bool>,
    last: RefCell<[u8; SIZE]>,
}
impl<P: Pipe> Air<P> {
    fn new(pipe: P, air: bool) -> Self {
        Air { pipe, air: air.into(), chosen: false.into(), last: [0; SIZE].into() }
    }
    /// None when it is no receiver of a keyboard.
    fn state(&self) -> Result<Option<[u8; SIZE]>> {
        self.pipe.put(&sealed(&[READY], 7))?;
        self.pipe.wait(10);
        Ok(Some(self.pipe.get()?).filter(|b| matches!(b[6], 1 | 3) && b[..6].iter().enumerate().all(|(i, v)| *v < 2 || matches!(i, 1 | 2))))
    }
    fn online(b: &[u8; SIZE]) -> bool {
        b[3] == 0
    }
    fn ready(&self, at: usize) -> Result<bool> {
        for _ in 0..40 {
            match self.state()? {
                Some(b) if !Self::online(&b) => return Err(OFFLINE.into()),
                Some(b) if b[at] == 1 => return Ok(true),
                _ => self.pipe.wait(10),
            }
        }
        Ok(false)
    }
    fn tell(&self, b: [u8; SIZE]) -> Result<()> {
        if self.air.get() {
            if !self.ready(5)? {
                self.chosen.set(false);
                return Err(ASLEEP.into());
            }
            if !self.chosen.get() {
                self.pipe.put(&sealed(&[CHOOSE, KEYBOARD], 7))?;
                self.pipe.wait(10);
                self.chosen.set(true);
            }
        }
        self.pipe.put(&b)?;
        self.pipe.wait(15);
        Ok(())
    }
    fn hear(&self) -> Result<[u8; SIZE]> {
        if self.air.get() {
            if !self.ready(0)? {
                self.chosen.set(false);
                return Err(ASLEEP.into());
            }
            self.pipe.put(&sealed(&[FETCH], 7))?;
            self.pipe.wait(10);
        }
        self.pipe.get()
    }
    /// The answer starts with the same number.
    fn ask(&self, b: &[u8]) -> Result<[u8; SIZE]> {
        self.tell(sealed(b, 7))?;
        for n in 1..=5 {
            let a = self.hear()?;
            if a[0] == b[0] {
                *self.last.borrow_mut() = a;
                return Ok(a);
            }
            self.pipe.wait(10 * n);
        }
        Err(ASLEEP.into())
    }
    /// The answer is only what it holds. What came before may still be there.
    fn page(&self, b: &[u8]) -> Result<[u8; SIZE]> {
        self.tell(sealed(b, 7))?;
        let before = *self.last.borrow();
        let mut a = self.hear()?;
        if a == before && a != [0; SIZE] && !self.air.get() {
            self.pipe.wait(20);
            a = self.hear()?;
        }
        *self.last.borrow_mut() = a;
        Ok(a)
    }
    fn who(&self) -> Result<[u8; SIZE]> {
        let b = [ASK | WHO];
        for _ in 0..3 {
            let a = self.ask(&b)?;
            // Some give the question back, with or without this.
            let mut no = sealed(&b, 7);
            let id = u32::from_le_bytes([a[1], a[2], a[3], a[4]]);
            if a != no && (1..=0xffff).contains(&id) {
                // What is left from before starts with that number too.
                self.ask(&[ASK | LIGHT])?;
                return Ok(a);
            }
            no[3] = 255;
            if a == no {
                break;
            }
        }
        Err(INVALID.into())
    }
}

struct Link<P: Pipe> {
    way: Air<P>,
    known: Arc<Known>,
}
fn layer<P: Pipe>(way: &Air<P>, kind: Kind, profile: u8, held: bool) -> Result<Vec<Code>> {
    let mut all = Vec::with_capacity(PLACES);
    for page in 0..8 {
        let b = match (kind, held) {
            (First, false) => way.page(&[0x89, profile, page]),
            (First, true) => way.page(&[ASK | HELD, profile, page]),
            (Second, false) => way.page(&[0x8a, profile, 255, page, 0]),
            (Second, true) => way.page(&[ASK | HELD, 0, profile, 255, page]),
        }?;
        all.extend_from_slice(b.as_chunks::<4>().0);
    }
    Ok(all)
}
fn typing(all: &[Code]) -> usize {
    all.iter().filter(|c| matches!(c, [0, 0, 4..=0xe7, 0])).count()
}
/// Which kind it is, when nobody knows. Each answers the other's question with nonsense.
fn told<P: Pipe>(way: &Air<P>) -> Result<Kind> {
    let (a, b) = (way.page(&[0x89, 0, 0])?, way.page(&[0x8a, 0, 255, 0, 0])?);
    let keys = |b: &[u8; SIZE]| typing(b.as_chunks::<4>().0) >= 8;
    let naps = |b: &[u8; SIZE], at: usize| b[at..at + 8].as_chunks::<2>().0.iter().all(|n| (30..=36_000).contains(&u16::from_le_bytes(*n)));
    let (c, d) = (way.page(&[0x91])?, way.page(&[0x92])?);
    match (keys(&a) && b == [255; SIZE], keys(&b) && !keys(&a) && a[0] == 0x89) {
        (true, false) if !naps(&c, 8) => Ok(First),
        (false, true) if !naps(&d, 1) => Ok(Second),
        _ => Err(INVALID.into()),
    }
}

impl<P: Pipe> Link<P> {
    /// Its number of a profile in messages about keys.
    fn turned(k: &Known, profile: u8) -> u8 {
        if k.kind == First && k.board.has('m') { profile * 4 } else { profile }
    }
    fn know(pipe: P, library: &Library, called: &str) -> Result<Self> {
        let way = Air::new(pipe, false);
        let who = match way.who() {
            Ok(a) => a,
            Err(e) if e == OFFLINE => return Err(e),
            Err(_) => {
                let state = way.state()?.ok_or(INVALID)?;
                if !Air::<P>::online(&state) {
                    return Err(ASLEEP.into());
                }
                way.air.set(true);
                way.who()?
            }
        };
        let id = u32::from_le_bytes([who[1], who[2], who[3], who[4]]);
        let mut board = library.find(id).unwrap_or_else(|| Board {
            id, name: if called.is_empty() { "Keyboard".into() } else { called.into() }, kind: None, flags: String::new(), most: 4, effects: vec![], spots: vec![], wiring: vec![], profiles: 1, scale: 255,
        });
        let kind = match board.kind {
            Some(k) => k,
            None => told(&way)?,
        };
        board.kind = Some(kind);
        let word = |b: &[u8], at: usize| u16::from_be_bytes([b[at + 1], b[at]]);
        let mut version = way.ask(&[ASK]).map_or(0, |b| word(&b, 1));
        if version == 0 && kind == Second {
            version = word(&who, 7);
        }
        let mut k = Known { board, kind, air: way.air.get(), version, slots: vec![], extras: vec![] };
        let profile = way.ask(&[ASK | kind.profile()])?[1] / if Self::turned(&k, 1) == 4 { 4 } else { 1 };
        if profile >= 16 || k.board.most == 0 {
            return Err(STRANGE.into());
        }
        // It may have more than the library says.
        k.board.profiles = k.board.profiles.max(profile + 1);
        // The one in use first. By air it takes longer.
        let others = (0..k.board.profiles.min(4)).filter(|p| *p != profile).take(if k.air { 1 } else { 3 });
        let mut maps = vec![];
        for p in [profile].into_iter().chain(others) {
            maps.push(layer(&way, kind, Self::turned(&k, p), false)?);
        }
        maps.retain(|m| typing(m) >= 8);
        if let Some(first) = maps.first() {
            if k.board.spots.is_empty() {
                k.board.spots = library.guess(first);
            }
            k.slots = places(&k.board, &maps);
        }
        let mut link = Link { way, known: k.into() };
        let now = link.sheet()?;
        let mut k = (*link.known).clone();
        // Those whose answer makes sense.
        k.extras = EXTRAS.iter().map(|e| e.0).filter(|w| match w {
            // Of some it is not known which number means that.
            Rainbow => k.board.has('c') && k.board.effects().iter().any(|e| e.coloured),
            Edge => k.board.has('e') && usize::from(now.edge[1]) < EDGES.len(),
            Delay => k.board.has('d') && (1..=10).contains(&k.number(Delay, &now)),
            Nap => k.board.has('n') && (0..4).all(|i| (30..=36_000).contains(&now.nap(k.nap_at() + 2 * i))),
            Lock => kind == First && now.options[2] & MAC == 0,
            Depth | Rapid | Step => {
                let deep = |v: u16| u32::from(v) * k.unit() <= 4000;
                Self::tuned(&k) && !maps.is_empty() && k.keyed(&now).all(|i| [0, 2, 3].iter().all(|c| deep(now.travel[*c][i])) && now.travel[1][i] & !RAPID <= 7)
            }
        }).collect();
        link.known = k.into();
        Ok(link)
    }
    /// Whether its magnetic switches can be set, which was only tried with a cable.
    fn tuned(k: &Known) -> bool {
        k.board.has('w') && !k.air && k.version > 0 && (k.kind == Second || k.version >= 0x0200)
    }
    fn sheet(&self) -> Result<Sheet> {
        let (k, way) = (&self.known, &self.way);
        let ask = |b: &[u8]| way.ask(b).map(|a| a.to_vec());
        let raw = way.ask(&[ASK | k.kind.profile()])?[1];
        let profile = if Self::turned(k, 1) == 4 { raw / 4 } else { raw };
        let light = ask(&[ASK | LIGHT])?;
        if profile >= 16 || light[1] > 31 || light[2] > 15 {
            return Err(STRANGE.into());
        }
        let mapped = k.slots.iter().any(Option::is_some);
        let base = if mapped || Self::tuned(k) { layer(way, k.kind, Self::turned(k, profile), false)? } else { vec![] };
        let held = if mapped { layer(way, k.kind, profile, true)? } else { vec![] };
        if mapped && typing(&base) < 4 {
            return Err(STRANGE.into());
        }
        let mut travel = [const { vec![] }; 4];
        if Self::tuned(k) {
            for (t, column) in travel.iter_mut().zip(COLUMNS) {
                let wide = k.kind == Second && column != 7;
                for page in 0..if wide { 4 } else { 2 } {
                    let b = way.page(&[ASK | SWITCHES, column, 1, page])?;
                    if wide {
                        t.extend(b.as_chunks::<2>().0.iter().map(|v| u16::from_le_bytes(*v)));
                    } else {
                        t.extend(b.map(u16::from));
                    }
                }
            }
        }
        Ok(Sheet {
            profile, light,
            edge: if k.board.has('e') { ask(&[ASK | EDGE])? } else { vec![] },
            options: if k.kind == First { ask(&[ASK | OPTIONS])? } else { vec![] },
            delay: if k.board.has('d') { ask(&[ASK | k.kind.delay()])? } else { vec![] },
            nap: if k.board.has('n') { ask(&[ASK | k.kind.nap()])? } else { vec![] },
            layers: [base, held], travel,
        })
    }
    fn read(&self, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let s = self.sheet()?;
        Ok(self.known.config(&s, saved.get(&s.profile).and_then(|c| c.light.as_ref())))
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let k = &self.known;
        let now = self.sheet()?;
        if old.profile != new.profile {
            if *new != (Config { profile: new.profile, ..old.clone() }) {
                return Err("Switch profiles separately.".into());
            }
            if new.profile >= k.board.profiles {
                return Err(INVALID.into());
            }
            self.way.tell(sealed(&[k.kind.profile(), Self::turned(k, new.profile)], 7))?;
            self.way.pipe.wait(100);
            return Ok(());
        }
        if !k.agrees(&k.config(&now, old.light.as_ref()), old) {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let to = k.edit(&now, old, new)?;
        let tell = |b: &[u8], at| self.way.tell(sealed(b, at));
        if to.options != now.options {
            tell(&[OPTIONS, 0, to.options[2], to.options[3], to.options[4]], 7)?;
        }
        if to.light != now.light {
            tell(&[&[LIGHT], &to.light[1..8]].concat(), 8)?;
        }
        if to.edge != now.edge {
            tell(&[&[EDGE], &to.edge[1..8]].concat(), 8)?;
        }
        if to.delay != now.delay {
            tell(&if k.kind == First { vec![k.kind.delay(), 0, to.delay[2]] } else { vec![k.kind.delay(), to.delay[1]] }, 7)?;
        }
        if to.nap != now.nap {
            let mut b = sealed(&[k.kind.nap()], 7);
            b[8..16].copy_from_slice(&to.nap[k.nap_at()..][..8]);
            self.way.tell(b)?;
        }
        for (held, (a, b)) in now.layers.iter().zip(&to.layers).enumerate() {
            if a != b {
                self.keys(now.profile, held > 0, a, b)?;
            }
        }
        self.switches(&now, &to)
    }
    fn keys(&self, profile: u8, held: bool, a: &[Code], b: &[Code]) -> Result<()> {
        let k = &self.known;
        let turned = if held { profile } else { Self::turned(k, profile) };
        let whole = k.kind == First && !k.board.has('m') && (0..PLACES).all(|i| i < 126 || a[i] == b[i]);
        if !(whole && k.board.has('b')) {
            for (slot, to) in b.iter().enumerate().filter(|(i, to)| a[*i] != **to) {
                let slot = slot as u8;
                let mut m = match (k.kind, held) {
                    (First, false) => sealed(&[0x13, turned, slot], 7),
                    (First, true) => sealed(&[0x15, turned, slot], 7),
                    (Second, false) => sealed(&[0x0a, turned, slot, 0, 0, 1, 0], 7),
                    (Second, true) => sealed(&[HELD, 0, turned, slot], 7),
                };
                m[8..12].copy_from_slice(to);
                self.way.tell(m)?;
            }
            for ms in [20, 60, 200] {
                self.way.pipe.wait(ms);
                let now = layer(&self.way, k.kind, turned, held)?;
                if now == b {
                    return Ok(());
                }
                if now != a && ms == 200 || !whole && ms == 200 {
                    return Err(REFUSED.into());
                }
            }
        }
        // Older ones do not know the message for a single key, only the one for all of them.
        let bytes: Vec<u8> = b.concat();
        for (page, part) in bytes[..504].chunks(56).enumerate() {
            let mut m = sealed(&[if held { HELD } else { 0x09 }, turned, 0xf8, 1, page as u8], 7);
            m[8..].copy_from_slice(part);
            self.way.tell(m)?;
            self.way.pipe.wait(100);
        }
        self.way.pipe.wait(2000);
        if layer(&self.way, k.kind, turned, held)? == b { Ok(()) } else { Err(REFUSED.into()) }
    }
    fn switches(&self, now: &Sheet, to: &Sheet) -> Result<()> {
        let k = &self.known;
        let mut all = vec![];
        for (i, column) in COLUMNS.iter().enumerate().filter(|(i, _)| now.travel[*i] != to.travel[*i]) {
            let values = &to.travel[i][..k.width()];
            let bytes: Vec<u8> = if k.kind == Second && *column != 7 { values.iter().flat_map(|v| v.to_le_bytes()).collect() } else { values.iter().map(|v| *v as u8).collect() };
            for (page, part) in bytes.chunks(56).enumerate() {
                all.push((*column, page as u8, part.to_vec()));
            }
        }
        let count = all.len();
        for (i, (column, page, part)) in all.into_iter().enumerate() {
            // It keeps them all with the last one.
            let mut m = sealed(&[SWITCHES, column, 1, page, (i + 1 == count).into()], 7);
            m[8..8 + part.len()].copy_from_slice(&part);
            self.way.tell(m)?;
        }
        if count > 0 {
            self.way.pipe.wait(2000);
        }
        Ok(())
    }
    fn verify(&self, old: &Config, new: &Config) -> Result<()> {
        for ms in [0, 100, 300] {
            self.way.pipe.wait(ms);
            let s = self.sheet()?;
            let now = self.known.config(&s, new.light.as_ref());
            if if old.profile != new.profile { now.profile == new.profile } else { self.known.agrees(&now, &self.known.meant(old, new)) } {
                return Ok(());
            }
        }
        Err("It holds something else than what was saved. Try again.".into())
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        if !self.known.air {
            return Err(INVALID.into());
        }
        let b = self.way.state()?.filter(Air::<P>::online).ok_or(OFFLINE)?;
        Ok((Some(b[1]).filter(|v| (1..=100).contains(v)), false))
    }
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn put(&self, b: &[u8; SIZE]) -> Result<()> {
        Features::put(&self.0, &[&[0], &b[..]].concat())
    }
    fn get(&self) -> Result<[u8; SIZE]> {
        let mut b = Features::get(&self.0, 0)?;
        b.resize(SIZE + 1, 0);
        b[1..].try_into().map_err(|_| OFFLINE.into())
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
static MAKERS: LazyLock<Vec<u16>> = LazyLock::new(|| Library::open().makers().collect());
fn part(d: &DeviceInfo) -> bool {
    let (id, usage) = ((d.vendor_id(), d.product_id()), (d.usage_page(), d.usage()));
    // Three have no part of their own for this. They listen where they type.
    let typed = matches!(id, (0x3151, 0x4002 | 0x4003) | (0x05ac, 0x024f)) && usage == (1, 6) && d.interface_number() <= 0;
    (typed || matches!(usage, (0xffff, 1 | 2)) && MAKERS.contains(&id.0)) && gearhub::part(d).is_none() && reports(d) == [0]
}
/// Those that answered, receivers whose keyboard sleeps, and those that speak another language.
static KNOWN: LazyLock<Mutex<HashMap<CString, Arc<Known>>>> = LazyLock::new(Mutex::default);
static SLEEPS: LazyLock<Mutex<HashSet<CString>>> = LazyLock::new(Mutex::default);
static OTHERS: LazyLock<Mutex<HashSet<CString>>> = LazyLock::new(Mutex::default);
pub(super) fn ours(d: &DeviceInfo) -> bool {
    SLEEPS.lock().unwrap().contains(d.path()) || KNOWN.lock().unwrap().get(d.path()).is_some_and(|k| k.air)
}
fn link(t: &Target) -> Result<Link<Wire>> {
    let known = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let wire = Wire(api.open_path(&t.path).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?);
    let link = Link { way: Air::new(wire, known.air), known };
    // Behind a receiver there may be another one by now.
    if link.known.air {
        let a = link.way.who()?;
        if u32::from_le_bytes([a[1], a[2], a[3], a[4]]) != link.known.board.id {
            KNOWN.lock().unwrap().remove(&t.path);
            return Err(OFFLINE.into());
        }
    }
    Ok(link)
}

impl Provider for Royuan {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut library = None;
        let there: Vec<_> = api.device_list().filter(|d| part(d)).collect();
        KNOWN.lock().unwrap().retain(|p, _| there.iter().any(|d| d.path() == p.as_c_str()));
        for all in [&SLEEPS, &OTHERS] {
            all.lock().unwrap().retain(|p| there.iter().any(|d| d.path() == p.as_c_str()));
        }
        there.into_iter().filter_map(|d| {
            let id = named("royuan", d);
            let path: CString = d.path().into();
            let known = KNOWN.lock().unwrap().get(&path).cloned();
            let known = match known {
                Some(k) => k,
                None if OTHERS.lock().unwrap().contains(&path) => return None,
                None => {
                    let lock = gate(&id);
                    let _guard = lock.lock().unwrap();
                    let library = library.get_or_insert_with(Library::open);
                    let found = Link::know(Wire(d.open_device(api).ok()?), library, d.product_string().unwrap_or_default().trim());
                    SLEEPS.lock().unwrap().remove(&path);
                    match found {
                        Ok(l) => {
                            KNOWN.lock().unwrap().insert(path.clone(), l.known.clone());
                            l.known
                        }
                        Err(e) => {
                            if e == ASLEEP {
                                SLEEPS.lock().unwrap().insert(path);
                            } else if e == INVALID {
                                OTHERS.lock().unwrap().insert(path);
                            }
                            return None;
                        }
                    }
                }
            };
            Some(Target { device: known.device(id.clone(), d.release_number()), physical: id, report: 0, receiver: known.air.then(|| path.clone()), path, provider: self })
        }).collect()
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        let known = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
        let api = HidApi::new().map_err(|_| OFFLINE)?;
        let level = Link { way: Air::new(Wire(api.open_path(&t.path).map_err(|_| OFFLINE)?), known.air), known }.battery();
        if level.as_ref().is_err_and(|e| e == OFFLINE) {
            // It may come back as another one.
            KNOWN.lock().unwrap().remove(&t.path);
            SLEEPS.lock().unwrap().insert(t.path.clone());
        }
        level
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        link(t)?.read(saved)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        link(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        link(t)?.verify(old, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Does what the firmware does.
    struct Fake {
        kind: Kind,
        id: u32,
        version: u16,
        magnetic: bool,
        scale: u16,
        /// Whether it takes a single key.
        single: bool,
        air: bool,
        online: Cell<bool>,
        chosen: Cell<u8>,
        held: RefCell<Held>,
    }
    #[derive(Clone, Default)]
    struct Held {
        profile: u8,
        light: [u8; 7],
        edge: [u8; 7],
        options: [u8; 3],
        delay: u8,
        nap: [u8; 8],
        /// By profile, for typing and with Fn.
        keys: Vec<[Vec<u8>; 2]>,
        travel: BTreeMap<u8, Vec<u8>>,
        saved: bool,
        /// What can be fetched, and what waits in the receiver.
        ready: Vec<u8>,
        waits: Option<Vec<u8>>,
        told: usize,
    }
    impl Fake {
        fn new(b: &Board, kind: Kind, map: &[Code]) -> Self {
            let profiles = b.profiles.max(1);
            let mut fnkeys = vec![0; 512];
            fnkeys[..4].copy_from_slice(&[3, 0, 0xe9, 0]);
            let wide = |v: u16| [v.to_le_bytes(); 128].concat();
            let travel = match kind {
                First => [(0, vec![18; 128]), (2, vec![2; 128]), (3, vec![2; 128])].into(),
                Second => [(0, wide(200)), (2, wide(50)), (3, wide(50))].into(),
            };
            let mut held = Held {
                light: [1, if kind == First { 3 } else { 2 }, b.most, b.plain(), 255, 0, 0], edge: [1, 2, 4, b.plain(), 0, 0, 255], options: [0, 1, 0], delay: 5, keys: vec![[map.concat(), fnkeys]; profiles.into()],
                travel, ..Default::default()
            };
            held.travel.insert(7, vec![0; 128]);
            for (n, v) in held.nap.as_chunks_mut::<2>().0.iter_mut().zip([120u16, 120, 1680, 1680]) {
                *n = v.to_le_bytes();
            }
            Fake { kind, id: b.id, version: 0x0321, magnetic: b.has('m'), scale: b.scale, single: true, air: false, online: true.into(), chosen: 0.into(), held: held.into() }
        }
        fn turned(&self, p: u8) -> usize {
            if self.kind == First && self.magnetic {
                assert_eq!(p % 4, 0);
                (p / 4).into()
            } else {
                p.into()
            }
        }
        fn answer(&self, b: &[u8; SIZE]) -> Option<Vec<u8>> {
            let h = &mut *self.held.borrow_mut();
            h.told += 1;
            let at = if matches!(b[0], LIGHT | EDGE) { 8 } else { 7 };
            assert_eq!(b[at], 255 - b[..at].iter().fold(0u8, |s, b| s.wrapping_add(*b)), "{b:02x?}");
            let page = |keys: &[u8], n: u8| Some(keys[usize::from(n) * 64..][..64].to_vec());
            let first = self.kind == First;
            let say = |v: &[u8]| Some([&[b[0]], v].concat());
            match b[0] {
                0x8f => {
                    let mut a = [&[0x8f], &self.id.to_le_bytes()[..], &[0, 0, 0, 0]].concat();
                    a[7..9].copy_from_slice(&self.version.to_le_bytes());
                    Some(a)
                }
                0x80 if first => say(&self.version.to_le_bytes()),
                0x80 => say(&[0, 0]),
                0x87 => say(&h.light),
                0x88 => say(&h.edge),
                LIGHT => {
                    assert!(b[1] <= 31);
                    h.light.copy_from_slice(&b[1..8]);
                    if self.scale < 255 {
                        h.light[4..].iter_mut().for_each(|v| *v = (u16::from(*v) * self.scale / 255) as u8);
                    }
                    None
                }
                EDGE => {
                    h.edge.copy_from_slice(&b[1..8]);
                    None
                }
                0x85 | 0x84 if (b[0] == 0x85) == first => say(&[if first && self.magnetic { h.profile * 4 } else { h.profile }]),
                0x05 | 0x04 if (b[0] == 0x05) == first => {
                    h.profile = self.turned(b[1]) as u8;
                    None
                }
                0x89 if first => page(&h.keys[self.turned(b[1])][0], b[2]),
                0x89 => say(&[]),
                0x8a if first => Some(vec![255; 64]),
                0x8a => {
                    assert_eq!((b[2], b[4]), (255, 0));
                    page(&h.keys[usize::from(b[1])][0], b[3])
                }
                0x90 if first => page(&h.keys[usize::from(b[1])][1], b[2]),
                0x90 => {
                    assert_eq!((b[1], b[3]), (0, 255));
                    page(&h.keys[usize::from(b[2])][1], b[4])
                }
                0x86 if first => say(&[&[0], &h.options[..]].concat()),
                0x86 => say(&[h.delay]),
                0x06 if first => {
                    h.options.copy_from_slice(&b[2..5]);
                    None
                }
                0x91 if first => say(&[0, h.delay]),
                0x91 => say(&[&[0; 7], &h.nap[..]].concat()),
                0x92 if first => say(&h.nap),
                0x92 => say(&[]),
                0x06 | 0x11 if (b[0] == 0x11) == first => {
                    let v = if first { b[2] } else { b[1] };
                    assert!((1..=10).contains(&v));
                    h.delay = v;
                    None
                }
                0x12 | 0x11 if (b[0] == 0x12) == first => {
                    h.nap.copy_from_slice(&b[8..16]);
                    None
                }
                0x13 | 0x15 if first => {
                    if self.single {
                        let (p, l) = if b[0] == 0x13 { (self.turned(b[1]), 0) } else { (b[1].into(), 1) };
                        h.keys[p][l][usize::from(b[2]) * 4..][..4].copy_from_slice(&b[8..12]);
                    }
                    None
                }
                0x09 | 0x10 if first => {
                    assert!(b[2..4] == [0xf8, 1] && b[4] < 9 && !self.magnetic);
                    h.keys[usize::from(b[1])][usize::from(b[0] == 0x10)][usize::from(b[4]) * 56..][..56].copy_from_slice(&b[8..]);
                    None
                }
                0x0a => {
                    assert!(b[2] < 128 && b[3..7] == [0, 0, 1, 0]);
                    h.keys[usize::from(b[1])][0][usize::from(b[2]) * 4..][..4].copy_from_slice(&b[8..12]);
                    None
                }
                0x10 => {
                    assert!(b[1] == 0 && b[3] < 128);
                    h.keys[usize::from(b[2])][1][usize::from(b[3]) * 4..][..4].copy_from_slice(&b[8..12]);
                    None
                }
                0xe5 => page(&h.travel[&b[1]], b[3]),
                0x65 => {
                    let t = h.travel.get_mut(&b[1]).unwrap();
                    let all = if first { 126 } else { t.len() };
                    let from = usize::from(b[3]) * 56;
                    let end = (from + 56).min(all);
                    t[from..end].copy_from_slice(&b[8..8 + end - from]);
                    h.saved = b[4] == 1;
                    None
                }
                n => panic!("never asked: {n:#x}"),
            }
        }
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8; SIZE]) -> Result<()> {
            if !self.air {
                let a = self.answer(b);
                self.held.borrow_mut().ready = a.unwrap_or_else(|| b.to_vec());
                return Ok(());
            }
            match b[0] {
                READY => {
                    let waits = self.held.borrow().waits.is_some();
                    self.held.borrow_mut().ready = vec![waits.into(), 83, 0, (!self.online.get()).into(), 1, 1, 1, 0, 0];
                }
                CHOOSE => self.chosen.set(b[1]),
                FETCH => {
                    let mut h = self.held.borrow_mut();
                    h.ready = h.waits.take().unwrap();
                }
                _ if self.chosen.get() == KEYBOARD => {
                    let a = self.answer(b);
                    self.held.borrow_mut().waits = a;
                }
                // Nobody hears it.
                _ => {}
            }
            Ok(())
        }
        fn get(&self) -> Result<[u8; SIZE]> {
            let mut b = self.held.borrow().ready.clone();
            b.resize(SIZE, 0);
            Ok(b.try_into().unwrap())
        }
        fn wait(&self, _: u64) {}
    }
    /// How it leaves the factory: by the wiring that is known, or down each column.
    fn factory(b: &Board) -> Vec<Code> {
        let mut map = b.wiring.clone();
        map.resize(PLACES, [0; 4]);
        if b.wiring.is_empty() || b.spots.iter().all(|s| s.slot.is_some()) {
            map.fill([0; 4]);
            let mut order: Vec<_> = b.spots.iter().collect();
            order.sort_by_key(|s| (s.place[0], s.place[1]));
            for (i, s) in order.into_iter().enumerate() {
                map[s.slot.map_or(i, usize::from)] = s.code;
            }
        }
        if typing(&map) < 8 {
            (0..60).for_each(|i| map[i] = [0, 0, 4 + i as u8, 0]);
        }
        map
    }
    fn link(library: &Library, fake: Fake) -> Link<Fake> {
        Link::know(fake, library, "Mystery 75").unwrap()
    }
    fn read(l: &Link<Fake>) -> Config {
        l.read(&BTreeMap::new()).unwrap()
    }
    fn change(l: &Link<Fake>, old: &Config, new: &Config) -> Config {
        l.apply(old, new).unwrap_or_else(|e| panic!("{} {e}", l.known.board.name));
        l.verify(old, new).unwrap_or_else(|e| {
            let now = read(l);
            let keys: Vec<_> = now.bindings.iter().filter(|b| new.bindings.get(b.0) != Some(b.1)).collect();
            panic!("{} {e} {:?} {:?} {:?} {keys:?}", l.known.board.name, (l.known.board.id, &l.known.board.flags), (&now.light, &new.light), (&now.more, &new.more))
        });
        read(l)
    }
    fn fake(library: &Library, id: u32) -> Fake {
        let b = library.find(id).unwrap();
        Fake::new(&b, b.kind.unwrap(), &factory(&b))
    }
    fn works(l: &Link<Fake>) {
        let k = l.known.clone();
        let old = read(l);
        let before = l.way.pipe.held.borrow().clone();
        let mut new = old.clone();
        let effect = k.device(String::new(), 0).limits.effects.last().unwrap().clone();
        new.light = Some(Light { effect, color: [0, 113, 227], speed: 2, brightness: 50, keys: vec![] });
        for w in &k.extras {
            let id = EXTRAS.iter().find(|e| e.0 == *w).unwrap().1;
            new.more.insert(id.into(), match w { Delay => 3, Depth => 120, Step => 40, _ => 1 });
        }
        let first = new.bindings.keys().next().cloned();
        if let Some(id) = &first {
            new.bindings.insert(id.clone(), "Ctrl+C".into());
            new.bindings.insert(id.replacen("0.", "1.", 1), "Mute".into());
        }
        let now = change(l, &old, &new);
        assert_eq!((&now.bindings, &now.more), (&new.bindings, &new.more));
        let after = l.way.pipe.held.borrow().clone();
        // Only what was meant.
        for p in 0..before.keys.len() {
            for l in 0..2 {
                let changed = (0..PLACES).filter(|i| before.keys[p][l][i * 4..][..4] != after.keys[p][l][i * 4..][..4]).count();
                assert_eq!(changed, usize::from(p == usize::from(before.profile) && first.is_some()));
            }
        }
        // What a copy brings back.
        let now = change(l, &now, &Config { light: old.light.clone(), ..old.clone() });
        assert_eq!(now, old);
        assert_eq!(l.way.pipe.held.borrow().keys, before.keys);
        let wrong = [
            Config { sleep: 1, ..old.clone() }, Config { light: None, ..old.clone() }, Config { more: BTreeMap::new(), sleep: 2, ..old.clone() },
            Config { bindings: BTreeMap::from([("9.0".into(), "A".into())]), ..old.clone() }, Config { light: old.light.clone().map(|l| Light { effect: "Party".into(), ..l }), ..old.clone() },
            Config { profile: 99, ..old.clone() },
        ];
        let told = l.way.pipe.held.borrow().clone();
        assert!(wrong.iter().all(|w| l.apply(&old, w).is_err()));
        assert_eq!((told.keys, told.light, told.profile), (before.keys, l.way.pipe.held.borrow().light, before.profile));
    }

    #[test]
    fn every_keyboard_in_the_library_works() {
        let library = Library::open();
        let boards: Vec<_> = library.0.lines().filter(|l| l.starts_with(|c: char| c.is_ascii_digit())).collect();
        assert!(boards.len() > 1500);
        let mapped = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for some in boards.chunks(boards.len() / 12 + 1) {
                let (library, mapped) = (&library, &mapped);
                s.spawn(move || for line in some {
                    let b = library.board(line).unwrap_or_else(|| panic!("{line}"));
                    assert!(!b.name.is_empty() && b.most > 0 && b.effects().iter().all(|e| e.mode < 32), "{line}");
                    let kind = b.kind.unwrap_or(if b.id % 2 == 0 { First } else { Second });
                    let l = link(library, Fake::new(&b, kind, &factory(&b)));
                    assert_eq!((l.known.kind, l.known.air), (kind, false));
                    mapped.fetch_add(usize::from(l.known.slots.iter().any(Option::is_some)), std::sync::atomic::Ordering::Relaxed);
                    works(&l);
                });
            }
        });
        assert!(mapped.load(std::sync::atomic::Ordering::Relaxed) > 1280, "{mapped:?}");
    }

    #[test]
    fn a_changed_key_is_still_found() {
        let library = Library::open();
        let f = fake(&library, 1967);
        let caps = factory(&library.find(1967).unwrap()).iter().position(|c| *c == [0, 0, 0x39, 0]).unwrap();
        // Caps types Esc in the profile in use, so there are two of that.
        f.held.borrow_mut().keys[0][0][caps * 4 + 2] = 0x29;
        let l = link(&library, f);
        let i = l.known.board.spots.iter().position(|s| s.code == [0, 0, 0x39, 0]).unwrap();
        assert_eq!((l.known.slots[i], read(&l).bindings[&format!("0.{i}")].as_str()), (Some(caps as u8), "Esc"));
        works(&l);
    }

    #[test]
    fn one_that_nobody_knows_tells_what_it_is() {
        let library = Library::open();
        for (id, kind) in [(1967, First), (3813, Second)] {
            let b = library.find(id).unwrap();
            let unknown = Board { id: 60_000, ..b.clone() };
            let l = link(&library, Fake::new(&unknown, kind, &factory(&b)));
            assert_eq!((l.known.kind, l.known.board.name.as_str(), l.known.board.profiles), (kind, "Mystery 75", 1));
            assert!(l.known.slots.iter().flatten().count() > 60);
            assert_eq!(l.known.device("x".into(), 0).limits.effects, ["Off", "Static", "Breathing", "Cycle"]);
            works(&l);
        }
    }

    #[test]
    fn a_receiver_passes_everything_on() {
        let library = Library::open();
        let mut f = fake(&library, 1967);
        f.air = true;
        f.held.borrow_mut().ready = vec![0; 64];
        let l = link(&library, f);
        assert!(l.known.air && l.known.device("x".into(), 0).capabilities.contains(&"battery"));
        assert_eq!(l.battery().unwrap(), (Some(83), false));
        works(&l);
        l.way.pipe.online.set(false);
        assert!(l.battery().is_err() && l.read(&BTreeMap::new()).is_err());
        let mut f = fake(&library, 1967);
        (f.air, f.online) = (true, false.into());
        assert_eq!(Link::know(f, &library, "").err().unwrap(), ASLEEP);
    }

    #[test]
    fn older_ones_take_all_keys_at_once() {
        let library = Library::open();
        for id in [1967, 69, 594] {
            let mut f = fake(&library, id);
            f.single = false;
            works(&link(&library, f));
        }
    }

    #[test]
    fn profiles_and_light_are_what_was_chosen() {
        let library = Library::open();
        let l = link(&library, fake(&library, 1967));
        let old = read(&l);
        let now = change(&l, &old, &Config { profile: 2, ..old.clone() });
        assert_eq!((now.profile, l.way.pipe.held.borrow().profile), (2, 2));
        let lit = |c: &Config, light: Light, rainbow: i32| {
            let mut c = Config { light: Some(light), ..c.clone() };
            c.more.insert("rainbow".into(), rainbow);
            c
        };
        let first = now.light.clone().unwrap();
        assert_eq!((first.effect.as_str(), first.color, first.brightness), ("Static", [255, 0, 0], 100));
        let mixed = change(&l, &now, &lit(&now, Light { effect: "Waves".into(), ..first.clone() }, 1));
        assert_eq!(l.way.pipe.held.borrow().light, [4, 3, 4, 8, 255, 0, 0]);
        // A colour is one again.
        let white = change(&l, &mixed, &lit(&mixed, Light { color: [255; 3], ..mixed.light.clone().unwrap() }, 1));
        assert_eq!((white.more["rainbow"], l.way.pipe.held.borrow().light), (0, [4, 3, 4, 7, 250, 250, 250]));
        let off = change(&l, &white, &lit(&white, Light { effect: OFF.into(), ..white.light.clone().unwrap() }, 0));
        assert_eq!((off.light.as_ref().unwrap().effect.as_str(), l.way.pipe.held.borrow().light[2]), (OFF, 0));
        let on = change(&l, &off, &lit(&off, Light { effect: "Waves".into(), ..off.light.clone().unwrap() }, 0));
        assert_eq!(on, white);
        // Turned off on the keyboard itself.
        l.way.pipe.held.borrow_mut().options[0] |= UNLIT;
        let dark = read(&l);
        assert_eq!(dark.light.as_ref().unwrap().effect, OFF);
        change(&l, &dark, &on);
        assert_eq!(l.way.pipe.held.borrow().options, [0, 1, 0]);
        // The other way round, a number for a colour, and colours that are kept smaller.
        let l = link(&library, fake(&library, 1042));
        l.way.pipe.held.borrow_mut().light[3] = 7;
        assert_eq!(read(&l).more["rainbow"], 1);
        l.way.pipe.held.borrow_mut().light[3] = 3;
        assert_eq!(read(&l).light.unwrap().color, [255, 85, 0]);
        let b = library.find(1151).unwrap();
        assert_eq!((b.scale, b.colour(&[0x87, 1, 3, 4, b.plain(), 102, 0, 9])), (102, [255, 0, 23]));
    }

    #[test]
    fn magnetic_keys_are_set_in_their_own_measure() {
        let library = Library::open();
        let id = |kind| library.0.lines().filter_map(|l| library.board(l)).find(|b| b.has('w') && b.kind == Some(kind) && b.spots.len() > 60).unwrap().id;
        for (kind, version, travel, step) in [(Second, 0x0309, 150, 40), (Second, 0x0507, 300, 80), (Second, 0x0201, 15, 4), (First, 0x0200, 14, 3)] {
            let mut f = fake(&library, id(kind));
            f.version = version;
            let start: u16 = if version == 0x0201 { 20 } else { 200 };
            if kind == Second {
                f.held.borrow_mut().travel.insert(0, [start.to_le_bytes(); 128].concat());
                for c in [2, 3] {
                    f.held.borrow_mut().travel.insert(c, [5u16.to_le_bytes(); 128].concat());
                }
            }
            f.held.borrow_mut().travel.get_mut(&7).unwrap()[0] = 2;
            let l = link(&library, f);
            let old = read(&l);
            assert_eq!(old.more["rapid"], 0, "{version:x}");
            let mut new = old.clone();
            new.more.extend([("depth".to_string(), 150), ("rapid".into(), 1), ("step".into(), 40)]);
            assert_eq!(change(&l, &old, &new), new);
            let h = l.way.pipe.held.borrow();
            let at = |c: u8, i: usize| if kind == Second { u16::from_le_bytes([h.travel[&c][2 * i], h.travel[&c][2 * i + 1]]) } else { h.travel[&c][i].into() };
            let slot = l.known.keyed(&l.sheet_of()).nth(1).unwrap();
            assert_eq!((at(0, slot), at(2, slot), at(3, slot), h.saved), (travel, step, step, true));
            assert!(h.travel[&7][0] == 2 || h.travel[&7][0] == 0x82);
            drop(h);
            // One key goes another way. A copy that says so leaves the rest as it is.
            l.way.pipe.held.borrow_mut().travel.get_mut(&0).unwrap()[slot * if kind == Second { 2 } else { 1 }] += 1;
            let mixed = read(&l);
            assert_eq!(mixed.more["depth"], -1);
            let mut one = mixed.clone();
            one.more.insert("depth".into(), 200);
            let now = change(&l, &mixed, &one);
            assert_eq!(change(&l, &now, &mixed).more["depth"], 200);
        }
        // Its older firmware cannot tell, so it is not offered.
        let mut f = fake(&library, id(First));
        f.version = 0x0107;
        assert!(!link(&library, f).known.extras.contains(&Depth));
    }
    impl Link<Fake> {
        fn sheet_of(&self) -> Sheet {
            let h = self.way.pipe.held.borrow();
            Sheet { layers: [h.keys[0][0].as_chunks::<4>().0.to_vec(), vec![]], ..Default::default() }
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        struct Echo(RefCell<[u8; SIZE]>, Option<u8>);
        impl Pipe for Echo {
            fn put(&self, b: &[u8; SIZE]) -> Result<()> {
                assert!(b[0] >= 0x80, "{b:02x?}");
                *self.0.borrow_mut() = *b;
                if let Some(v) = self.1 {
                    self.0.borrow_mut()[3] = v;
                }
                Ok(())
            }
            fn get(&self) -> Result<[u8; SIZE]> {
                Ok(*self.0.borrow())
            }
            fn wait(&self, _: u64) {}
        }
        let library = Library::open();
        for with in [None, Some(255), Some(0)] {
            assert_eq!(Link::know(Echo([0; SIZE].into(), with), &library, "").err().unwrap(), INVALID);
        }
        // It was changed on the keyboard in the meantime.
        let l = link(&library, fake(&library, 1967));
        let old = read(&l);
        l.way.pipe.held.borrow_mut().delay = 9;
        let mut new = old.clone();
        new.more.insert("debounce".into(), 2);
        assert!(l.apply(&old, &new).is_err() && l.way.pipe.held.borrow().delay == 9);
    }

    #[test]
    fn names_and_codes_belong_together() {
        for (group, names) in choices() {
            assert!(!names.is_empty(), "{group}");
            for n in names {
                let layer = usize::from(n == BELOW);
                assert_eq!(does(code(&n, layer).unwrap(), layer), n);
            }
        }
        assert_eq!((does([10, 12, 0, 0], 1).as_str(), code("0x0A0C0000", 0), code("Ctrl+Z", 0)), ("0x0A0C0000", Some([10, 12, 0, 0]), Some([0, 0xe0, 0x1d, 0])));
    }

    /// ROYUAN names a folder with the keys of real ones: their number, a space, and the bytes.
    #[test]
    #[ignore = "needs a folder with recorded keyboards"]
    fn recorded_keyboards_are_understood() {
        let library = Library::open();
        for f in std::fs::read_dir(std::env::var("ROYUAN").unwrap()).unwrap() {
            let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
            let mut parts = text.split_whitespace();
            let id: u32 = parts.next().unwrap().parse().unwrap();
            let bytes: Vec<u8> = parts.map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
            let mut map = bytes.as_chunks::<4>().0.to_vec();
            map.resize(PLACES, [0; 4]);
            let Some(mut b) = library.find(id) else {
                println!("{id} is not in the library");
                continue;
            };
            let picture = b.spots.len();
            let kind = b.kind.unwrap_or(First);
            if b.spots.is_empty() {
                b.spots = library.guess(&map);
            }
            let found = places(&b, &[map.clone()]);
            println!("{id} {} {kind:?}: {picture} keys, {} by itself, {} found, {} in its map", b.name, b.spots.len(), found.iter().flatten().count(), map.iter().filter(|c| **c != [0; 4]).count());
            works(&link(&library, Fake::new(&b, kind, &map)));
        }
    }
}
