//! Mice with a chip of Compx or Areson, which dozens of makers put their name on.
//!
//! They answer questions about a memory that is laid out the same way in all of them. Each value
//! in it carries its own check, so one that is meant can be changed alone, and one that is missing
//! is noticed. The mouse tells its maker and model as two numbers, which `data/compx.txt` knows.
//! The facts come from drivers for VGN and Lamzu mice (MIT, Apache-2.0), mouse_m908 (GPL-3.0),
//! OpenRGB (GPL-2.0-or-later) and the notes of OpenMouse, and where they disagree, the value is left out.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Compx;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";

/// Its questions. Two more would forget all settings or wait for a new firmware, so they are never sent.
mod ask {
    pub const WHO: u8 = 1;
    pub const AWAKE: u8 = 3;
    pub const BATTERY: u8 = 4;
    pub const WRITE: u8 = 7;
    pub const READ: u8 = 8;
    pub const PROFILE: u8 = 14;
    pub const CHOOSE: u8 = 15;
}
const RATE: u16 = 0;
const COUNT: u16 = 2;
const ACTIVE: u16 = 4;
const LIFT: u16 = 10;
const STAGES: u16 = 12;
const BUTTONS: u16 = 96;
const LIGHT: u16 = 0xa0;
const DEBOUNCE: u16 = 169;
const SYNC: u16 = 171;
const SLEEP: u16 = 173;
const SNAP: u16 = 175;
const RIPPLE: u16 = 177;
const EAGER: u16 = 181;
/// What each button types, when it does.
const TYPED: u16 = 0x100;
/// Newer sensors keep their stages elsewhere, with more room.
const WIDE: u16 = 0x1b00;

const POLLING: [(u8, u16); 7] = [(8, 125), (4, 250), (2, 500), (1, 1000), (0x10, 2000), (0x20, 4000), (0x40, 8000)];
/// How often it can report, by the kind of its connection. The third and fourth are cables.
const RATES: [u16; 6] = [1000, 4000, 1000, 8000, 2000, 8000];

/// How a number of DPI is written down.
#[derive(Clone, Copy, Debug)]
enum Speed {
    /// In fifties. Beyond the second one it counts double.
    Fifties(u32, u32),
    /// In tens up to 10000, then in fifties, and double beyond 30000.
    Tens(u32),
    /// From 200 on in hundreds.
    Hundreds(u32),
    /// One by one, double beyond 42000.
    Ones(u32),
    /// By the place in a table. One step, the most, and the mark for double.
    Table(fn() -> &'static [u8], u32, u32, u8),
}
/// Its numbers skip one now and then.
pub(super) fn fine() -> &'static [u8] {
    static ALL: LazyLock<Vec<u8>> = LazyLock::new(|| (1..=235).filter(|c| *c != 7 && !(2..36).any(|k| k * 20 / 3 == u32::from(*c))).collect());
    &ALL
}
fn rough() -> &'static [u8] {
    redragon::LOWER.1
}
fn long() -> &'static [u8] {
    &[
        0, 2, 3, 4, 5, 6, 7, 9, 10, 11, 12, 13, 14, 16, 17, 18, 19, 20, 22, 23, 24, 25, 26, 27, 29, 30, 31, 32, 33, 35, 37, 38, 39, 40, 41, 42, 44, 45, 46, 47, 48, 50,
        51, 52, 53, 54, 56, 57, 58, 59, 60, 62, 63, 64, 65, 66, 68, 69, 70, 71, 73, 74, 75, 76, 77, 79, 80, 81, 82, 83, 85, 86, 87, 88, 89, 91, 92, 93, 94, 95, 97, 98,
        99, 100, 101, 103, 104, 105, 106, 107, 109, 110, 111, 112, 113, 115, 116, 117, 118, 119, 121, 122, 123, 124, 125, 127, 128, 129, 130, 131, 133, 134, 135, 136,
        137, 139, 140, 141, 142, 143, 145, 146, 147, 148, 149, 151, 152, 153, 154, 155, 157, 158, 159, 160, 161, 163, 164, 165, 166, 167, 168, 170, 171, 172, 173, 174,
        176, 177, 178, 179, 180, 181, 182, 183, 184, 185, 186, 187, 188, 189,
    ]
}
impl Speed {
    /// Lowest, highest and one step, as they are offered.
    fn limits(self) -> [u32; 3] {
        match self {
            Self::Fifties(most, _) | Self::Tens(most) | Self::Ones(most) => [50, most, 50],
            Self::Hundreds(most) => [200, most, 100],
            Self::Table(_, step, most, _) => [200, most, step],
        }
    }
    /// The nearest it can be, and its mark.
    fn raw(self, dpi: u32) -> Option<(u32, u8)> {
        let [least, most, _] = self.limits();
        if !(least..=most).contains(&dpi) {
            return None;
        }
        let near = |step: u32| (dpi + step / 2) / step;
        Some(match self {
            Self::Fifties(_, single) if dpi > single => (near(100) - 1, 1),
            Self::Fifties(..) => (near(50) - 1, 0),
            Self::Tens(_) if dpi > 30_000 => (near(100) - 201, 3),
            Self::Tens(_) if dpi > 10_000 => (near(50).max(201) - 201, 2),
            Self::Tens(_) => (near(10) - 1, 0),
            Self::Hundreds(_) => (near(100) - 2, 0),
            Self::Ones(_) if dpi > 42_000 => (near(2) - 1, 1),
            Self::Ones(_) => (dpi - 1, 0),
            Self::Table(table, step, _, mark) => {
                let single = dpi <= step * table().len() as u32;
                let at = if single { near(step) } else { near(2 * step) };
                (u32::from(*table().get(at as usize - 1)?), if single { 0 } else { mark })
            }
        })
    }
    fn number(self, (raw, mark): (u32, u8)) -> Option<u32> {
        let twice = |known: u8| match mark {
            0 => Some(1),
            m if m == known => Some(2),
            _ => None,
        };
        let dpi = match self {
            Self::Fifties(..) => (raw + 1) * 50 * twice(1)?,
            Self::Tens(_) if mark & 2 > 0 => (raw + 201) * 50 * (1 + u32::from(mark & 1)),
            Self::Tens(_) => (raw + 1) * 10 * twice(1)?,
            Self::Hundreds(_) if mark == 0 => (raw + 2) * 100,
            Self::Hundreds(_) => return None,
            Self::Ones(_) => (raw + 1) * twice(1)?,
            Self::Table(table, step, _, known) => (table().iter().position(|c| u32::from(*c) == raw)? as u32 + 1) * step * twice(known)?,
        };
        // It may have been set lower than what is offered here.
        (1..=self.limits()[1]).contains(&dpi).then_some(dpi)
    }

    fn size(self) -> usize {
        if matches!(self, Self::Ones(_)) { 6 } else { 4 }
    }
    fn at(self, stage: usize) -> u16 {
        (if matches!(self, Self::Ones(_)) { WIDE } else { STAGES }) + (self.size() * stage) as u16
    }
    /// The same across and down.
    fn write(self, dpi: u32) -> Option<Vec<u8>> {
        let (raw, mark) = self.raw(dpi)?;
        let bytes = raw.to_le_bytes();
        Some(sealed(&if matches!(self, Self::Ones(_)) {
            vec![bytes[0], bytes[1], bytes[0], bytes[1], (bytes[2] << 2 | mark) * 0x11]
        } else {
            vec![bytes[0], bytes[0], (bytes[1] << 2 | mark) * 0x11]
        }))
    }
    fn read(self, b: &[u8]) -> Option<u32> {
        let (low, marks) = if matches!(self, Self::Ones(_)) { (u32::from(b[0]) | u32::from(b[1]) << 8, b[4]) } else { (u32::from(b[0]), b[2]) };
        let high = u32::from(marks >> 2 & 3) << (4 * (self.size() - 2));
        whole(b).then(|| self.number((low | high, marks & 3)))?
    }
}

/// With its check: together they make 0x55.
fn sealed(b: &[u8]) -> Vec<u8> {
    let sum = b.iter().fold(0u8, |s, b| s.wrapping_add(*b));
    [b, &[0x55u8.wrapping_sub(sum)]].concat()
}
fn whole(b: &[u8]) -> bool {
    b.iter().fold(0u8, |s, b| s.wrapping_add(*b)) == 0x55
}

pub(super) type Names = &'static [(u8, &'static str)];
pub(super) const LOW_HIGH: Names = &[(1, "1 mm"), (2, "2 mm")];
const THREE: Names = &[(3, "0.7 mm"), (1, "1 mm"), (2, "2 mm")];
pub(super) const ELEVEN: Names = &[
    (1, "0.7 mm"), (2, "0.8 mm"), (3, "0.9 mm"), (4, "1 mm"), (5, "1.1 mm"), (6, "1.2 mm"), (7, "1.3 mm"), (8, "1.4 mm"), (9, "1.5 mm"), (10, "1.6 mm"), (11, "1.7 mm"),
];
pub(super) const SWITCH: Names = &[(0, "Off"), (1, "On")];

/// One more value: where it is, and what its numbers mean. Without names it is the number itself.
#[derive(Clone, Copy)]
struct Extra { at: u16, id: &'static str, name: &'static str, note: &'static str, names: Names }
const EXTRAS: [Extra; 7] = [
    Extra { at: LIFT, id: "lift", name: "Lift-off distance", note: "How high it can be lifted and still move the pointer.", names: &[] },
    Extra { at: SYNC, id: "motion", name: "Motion sync", note: "Measures in step with its reports.", names: SWITCH },
    Extra { at: SNAP, id: "snap", name: "Angle snapping", note: "Straightens lines that are almost straight.", names: SWITCH },
    Extra { at: RIPPLE, id: "ripple", name: "Ripple control", note: "Smooths small waves at a high DPI.", names: SWITCH },
    Extra { at: EAGER, id: "eager", name: "Highest performance", note: "Follows closer, and uses more battery.", names: SWITCH },
    Extra { at: SLEEP, id: "sleep", name: "Sleeps after", note: "", names: &[(3, "30 s"), (6, "1 min"), (12, "2 min"), (30, "5 min"), (60, "10 min")] },
    Extra { at: DEBOUNCE, id: "debounce", name: "Click delay", note: "", names: &[] },
];
const DELAY: [i32; 3] = [1, 15, 1];
impl Extra {
    fn number(&self, raw: u8) -> i32 {
        if self.names.is_empty() { raw.into() } else { self.names.iter().position(|n| n.0 == raw).map_or(-1, |i| i as i32) }
    }
    fn raw(&self, n: i32) -> Option<u8> {
        if self.names.is_empty() {
            return (DELAY[0]..=DELAY[1]).contains(&n).then_some(n as u8);
        }
        self.names.get(usize::try_from(n).ok()?).map(|n| n.0)
    }
}

type Buttons = &'static [(u8, &'static str)];
const SIX: Buttons = &[(0, "Left"), (1, "Right"), (2, "Middle"), (4, "Forward"), (3, "Back"), (5, "DPI")];
/// These have the last one too, but it is not known to take anything else.
const PAWS: Buttons = &[(0, "Left"), (1, "Right"), (2, "Middle"), (4, "Forward"), (3, "Back")];
const TURNED: Buttons = &[(0, "Left"), (1, "Right"), (2, "Middle"), (3, "Forward"), (4, "Back"), (5, "DPI")];
const M719: Buttons = &[(0, "Left"), (1, "Right"), (2, "Middle"), (8, "Fire"), (4, "Forward"), (3, "Back"), (10, "DPI +"), (11, "DPI -")];
const M686: Buttons = &[(0, "Left"), (1, "Right"), (2, "Middle"), (4, "Side 1"), (8, "Side 2"), (5, "Side 3"), (10, "DPI +"), (11, "DPI -")];

const FIVE: Names = &[(4, "Off"), (2, "Static"), (1, "Breathing"), (3, "Cycle"), (0, "Wave")];
const FOUR: Names = &[(4, "Off"), (2, "Static"), (1, "Breathing"), (0, "Cycle")];
/// Slow, normal and fast. The first effect counts otherwise.
const PACE: [[u8; 3]; 2] = [[0x28, 0x13, 0x05], [0xe6, 0x96, 0x46]];
const SHINE: [u8; 10] = [0x19, 0x32, 0x4b, 0x64, 0x7d, 0x96, 0xaf, 0xc8, 0xe1, 0xff];

/// Older ones do not tell their model, so their number has to do.
struct Old { vendor: u16, id: u16, name: &'static str, air: bool, speed: Option<Speed>, buttons: Buttons, light: Names }
const fn old(id: u16, name: &'static str, air: bool, speed: Option<Speed>, buttons: Buttons, light: Names) -> Old {
    Old { vendor: 0x25a7, id, name, air, speed, buttons, light }
}
const fn endgame(id: u16, name: &'static str, air: bool) -> Old {
    Old { vendor: ENDGAME, id, name, air, speed: Some(Speed::Fifties(12_800, u32::MAX)), buttons: &[], light: &[] }
}
const ENDGAME: u16 = 0x3367;
const PAW3325: Option<Speed> = Some(Speed::Table(rough, 100, 10_000, 1));
const PAW3335: Option<Speed> = Some(Speed::Table(long, 100, 16_000, 1));
const OLD: [Old; 22] = [
    old(0xfa7e, "Redragon M719 Pro", true, PAW3325, M719, FOUR), old(0xfab0, "Redragon M719 Pro", false, PAW3325, M719, FOUR),
    old(0xfa34, "Redragon M686", true, PAW3335, M686, &[]), old(0xfa35, "Redragon M686", false, PAW3335, M686, &[]),
    old(0xfa0b, "AQIRYS Polaris", true, PAW3335, &[], FOUR), old(0xfa0f, "AQIRYS Polaris", true, PAW3335, &[], FOUR),
    old(0xfa0c, "AQIRYS Polaris", false, PAW3335, &[], FOUR),
    old(0xfa3f, "ZET Gaming Edge Air Pro", true, None, &[], FIVE), old(0xfa40, "ZET Gaming Edge Air Pro", false, None, &[], FIVE),
    old(0xfa48, "ZET Gaming Edge Air Elit", true, None, &[], FIVE), old(0xfa49, "ZET Gaming Edge Air Elit", false, None, &[], FIVE),
    // M901P, M913 and M991 share their numbers, but not what they mean by a DPI. So do M914 and others.
    old(0xfa07, "Redragon wireless mouse", true, None, &[], FIVE), old(0xfa08, "Redragon wireless mouse", false, None, &[], FIVE),
    old(0xfa7c, "Wireless gaming mouse", true, None, &[], FIVE), old(0xfa7b, "Wireless gaming mouse", false, None, &[], FIVE),
    endgame(0x1962, "Endgame Gear OP1we", false), endgame(0x1972, "Endgame Gear OP1we", false),
    endgame(0x1961, "Endgame Gear wireless mouse", true), endgame(0x1970, "Endgame Gear wireless mouse", true),
    endgame(0x1960, "Endgame Gear XM2we", true), endgame(0x1968, "Endgame Gear XM2we", true), endgame(0x1982, "Endgame Gear XM2we", true),
];
/// Compx itself, ATK and VXE, Pulsar, VGN, one more that borrowed it, and the two below.
const NEW: [u16; 7] = [0x3554, 0x373b, 0x3710, 0x391d, 0x379a, WOLVES, HITSCAN];
/// G-Wolves has other mice too, which do not have this report.
const WOLVES: u16 = 0x33e4;
/// One receiver for all of them. By cable each has its own number.
const DEN: u16 = 0x3854;
const PACK: [(u16, u8); 12] = [
    (0x5418, 2), (0x4718, 4), (0x5618, 5), (0x4719, 6), (0x5619, 7), (0x5419, 8), (0x3619, 9), (0x2719, 10), (0x5219, 11), (0x4219, 12), (0x2619, 13), (0x3519, 17),
];
/// By cable, by receiver, and by the faster one.
const HITSCAN: u16 = 0x3770;
const HITS: [(u16, u16); 3] = [(0x0100, 4000), (0x0200, 4000), (0x0300, 8000)];
/// Keyboards under the same number, and a receiver that keeps its settings otherwise.
const KEYBOARDS: [u16; 2] = [0xfa09, 0xfb40];
const LIVE: (u16, u16) = (0x373b, 0x1085);

/// By maker, brand and model: how it writes a DPI, what its lift-off means, and its name. A model
/// of 0 stands for all of that brand.
fn library(vendor: u16, who: [u8; 2]) -> Option<(&'static str, Option<Speed>, Names)> {
    // One maker moved to a number of its own and took the models along.
    let vendor = if vendor == 0x391d { 0x3554 } else { vendor };
    let line = |model: u8| {
        let key = format!("{vendor:04x} {} {model} ", who[0]);
        include_str!("../../data/compx.txt").lines().find_map(|l| l.strip_prefix(&key))
    };
    let (sensor, name) = line(who[1]).or_else(|| line(0))?.split_once(' ')?;
    let single = u32::MAX;
    let (speed, lift): (_, Names) = match sensor {
        "3395" if vendor == WOLVES => (Speed::Fifties(26_000, single), THREE),
        "3395" if vendor == HITSCAN => (Speed::Fifties(26_000, 4050), LOW_HIGH),
        "3395" if vendor == 0x373b => (Speed::Fifties(30_000, single), &[]),
        "3395" => (Speed::Fifties(26_000, single), LOW_HIGH),
        "3395+" => (Speed::Fifties(36_000, 26_000), LOW_HIGH),
        "3395SE" => (Speed::Table(fine, 50, 18_000, 2), &[]),
        "3311V" => (Speed::Table(fine, 50, 12_000, 2), &[]),
        "3311" => (Speed::Hundreds(15_000), &[]),
        "3315" => (Speed::Hundreds(16_000), &[]),
        "26K" => (Speed::Fifties(26_000, single), &[]),
        "3950" => (Speed::Fifties(36_000, 30_000), &[]),
        "3950G" => (Speed::Fifties(32_000, 30_000), THREE),
        "3950T" => (Speed::Fifties(42_000, 30_000), THREE),
        "3950V" => (Speed::Fifties(42_000, single), THREE),
        "3950U" => (Speed::Tens(42_000), ELEVEN),
        "XS1" => (Speed::Tens(32_000), &[]),
        "3955" => (Speed::Ones(40_000), ELEVEN),
        "3955V" => (Speed::Ones(50_000), ELEVEN),
        "3955S" => (Speed::Ones(50_000), &[]),
        _ => return Some((name, None, &[])),
    };
    Some((name, Some(speed), lift))
}

#[derive(Clone)]
struct Model {
    name: String,
    /// The older ones answer in another report and count their battery in tenths.
    old: Option<u16>,
    who: [u8; 2],
    air: bool,
    speed: Option<Speed>,
    stages: u8,
    rate: u16,
    buttons: Buttons,
    light: Names,
    extras: Vec<Extra>,
    profiles: u8,
}
struct Link<P> {
    pipe: P,
    model: Model,
}
/// Whole messages, there and back.
trait Pipe {
    fn send(&self, b: &[u8; 17]) -> Result<()>;
    /// The next one that comes in, if there is any in time.
    fn next(&self, until: Instant) -> Option<Vec<u8>>;
}

/// What a button does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Own([u8; 3]),
    /// Keys that are held along with one, and that one.
    Key(u8, u8),
    Media(u16),
}
const TYPES: [u8; 3] = [5, 0, 0];

struct Sheet {
    slot: u8,
    rate: u8,
    count: u8,
    active: u8,
    stages: Vec<Vec<u8>>,
    buttons: Vec<Act>,
    extras: Vec<u8>,
    light: Option<Vec<u8>>,
}

fn question(what: u8, at: u16, size: u8, data: &[u8]) -> [u8; 17] {
    let [hi, lo] = at.to_be_bytes();
    let mut b = vec![8, what, 0, hi, lo, size];
    b.extend(data);
    b.resize(16, 0);
    sealed(&b).try_into().unwrap()
}
impl<P: Pipe> Link<P> {
    /// Ten bytes of answer.
    fn ask(&self, what: u8, at: u16, size: u8, data: &[u8]) -> Result<Vec<u8>> {
        let q = question(what, at, size, data);
        for _ in 0..5 {
            self.pipe.send(&q)?;
            let until = Instant::now() + Duration::from_millis(400);
            let answer = loop {
                let b = self.pipe.next(until).ok_or(OFFLINE)?;
                // It also tells on its own when something changes, and an answer may come late.
                if b.len() >= 17 && matches!(b[0], 8 | 9) && b[1] == what && (what != ask::READ || b[2] != 0 || b[3..6] == q[3..6]) {
                    break b;
                }
            };
            match answer[2] {
                0 => return Ok(answer[6..16].to_vec()),
                // It is still busy with the one before.
                1 if what == ask::WRITE => std::thread::sleep(Duration::from_millis(20)),
                _ => return Err(INVALID.into()),
            }
        }
        Err(OFFLINE.into())
    }
    fn memory(&self, at: u16, size: usize) -> Result<Vec<u8>> {
        let mut all = vec![];
        while all.len() < size {
            let part = (size - all.len()).min(10);
            all.extend(&self.ask(ask::READ, at + all.len() as u16, part as u8, &[])?[..part]);
        }
        Ok(all)
    }
    fn write(&self, at: u16, data: &[u8]) -> Result<()> {
        // Some take no more than eight at once.
        data.chunks(8).enumerate().try_for_each(|(i, part)| self.ask(ask::WRITE, at + 8 * i as u16, part.len() as u8, part).map(|_| ()))
    }
    fn who(&self) -> Result<[u8; 3]> {
        // It mixes the first four into its answer, and then says who it is.
        Ok(self.ask(ask::WHO, 0, 8, &[1, 2, 3, 4, 0, 0, 0, 0])?[4..7].try_into().unwrap())
    }
    fn awake(&self) -> Result<()> {
        if self.ask(ask::AWAKE, 0, 0, &[])?[0] == 0 { Err(OFFLINE.into()) } else { Ok(()) }
    }

    /// Asks it what it is, and leaves out everything that does not look the way it should.
    fn know(pipe: P, vendor: u16, id: u16, called: &str) -> Result<Self> {
        let nobody = |name: &str| if called.is_empty() || ["receiver", "dongle", "2.4g"].iter().any(|w| called.to_lowercase().contains(w)) { name.to_string() } else { called.to_string() };
        let mut model = Model {
            name: String::new(), old: None, who: [0; 2], air: false, speed: None, stages: 5, rate: 1000, buttons: &[], light: &[], extras: vec![], profiles: 1,
        };
        if let Some(o) = OLD.iter().find(|o| (o.vendor, o.id) == (vendor, id)) {
            let name = if o.speed.is_some() && vendor != ENDGAME { o.name.to_string() } else { nobody(o.name) };
            let extras = EXTRAS.iter().filter(|e| e.at == LIFT && vendor == ENDGAME).map(|e| Extra { names: LOW_HIGH, ..*e }).collect();
            model = Model { name, old: Some(vendor), air: o.air, speed: o.speed, buttons: o.buttons, light: o.light, extras, ..model };
        }
        let mut link = Link { pipe, model };
        if link.model.old.is_none() {
            let [brand, number, way] = link.who()?;
            if [brand, number] == [0, 0] && vendor != WOLVES {
                return Err(OFFLINE.into());
            }
            let m = &mut link.model;
            (m.who, m.air) = ([brand, number], !matches!(way, 2 | 3));
            let mut who = m.who;
            if let Some((_, rate)) = HITS.iter().find(|h| (HITSCAN, h.0) == (vendor, id)) {
                (m.air, m.rate, m.buttons) = (id != HITS[0].0, *rate, TURNED);
            } else if vendor == WOLVES {
                (m.air, m.rate, m.buttons) = (id == DEN, 8000, PAWS);
                // The first of them says nothing.
                let number = if number == 0 { PACK[0].1 } else { number };
                who = [0, PACK.iter().find(|p| p.0 == id).map_or(number, |p| p.1)];
            } else if (vendor, id) != LIVE {
                (m.rate, m.buttons) = (*RATES.get(way as usize).unwrap_or(&1000), SIX);
            }
            if let Some((name, speed, lift)) = library(vendor, who) {
                // Its maker does not say which of its mice this is.
                (m.name, m.speed) = (if vendor == HITSCAN { nobody(name) } else { name.into() }, speed);
                // Some of them mean something else at these places.
                let fits = |e: &&Extra| match e.at {
                    LIFT => !lift.is_empty(),
                    EAGER | SLEEP if vendor == HITSCAN => false,
                    SNAP | EAGER => vendor != 0x373b && brand != 7,
                    SLEEP => brand != 7,
                    _ => true,
                };
                m.extras = EXTRAS.iter().filter(fits).map(|e| if e.at == LIFT { Extra { names: lift, ..*e } } else { *e }).collect();
                if matches!(speed, Some(Speed::Table(_, _, 12_000, _))) {
                    m.rate = m.rate.min(1000);
                }
                // Only these are known to hold several.
                if vendor != 0x373b && ["VGN", "VXE R1"].iter().any(|b| name.starts_with(b)) {
                    m.profiles = 4;
                }
                if name.starts_with("Teevolution") || vendor == HITSCAN {
                    m.stages = 4;
                }
            } else {
                m.name = nobody("Gaming mouse");
            }
        }
        if link.model.air {
            link.awake()?;
        }
        link.settle()?;
        Ok(link)
    }
    fn settle(&mut self) -> Result<()> {
        let head = self.memory(RATE, 6)?;
        let fine = |b: &[u8], ok: &dyn Fn(u8) -> bool| whole(b) && ok(b[0]);
        if !fine(&head[..2], &|r| POLLING.iter().any(|p| p.0 == r)) {
            self.model.rate = 0;
        }
        if !fine(&head[2..4], &|n| (1..=8).contains(&n)) || !fine(&head[4..], &|n| n < head[2]) {
            self.model.speed = None;
        }
        if let Some(s) = self.model.speed {
            for i in 0..head[2] as usize {
                if (s.size() == 6 && i > 5) || s.read(&self.memory(s.at(i), s.size())?).is_none() {
                    self.model.speed = None;
                    break;
                }
            }
            self.model.stages = self.model.stages.max(head[2]);
        }
        if self.buttons().ok().is_none_or(|b| !b.contains(&Act::Own(LEFT))) {
            self.model.buttons = &[];
        }
        let mut extras = std::mem::take(&mut self.model.extras);
        extras.retain(|e| self.memory(e.at, 2).is_ok_and(|b| fine(&b, &|v| if e.names == SWITCH { v < 2 } else { v < 0xf0 })));
        self.model.extras = extras;
        if !self.model.light.is_empty() && !whole(&self.memory(LIGHT, 7)?) {
            self.model.light = &[];
        }
        if self.model.profiles > 1 && !self.ask(ask::PROFILE, 0, 0, &[]).is_ok_and(|b| b[0] < self.model.profiles) {
            self.model.profiles = 1;
        }
        // Another mouse of the same maker has the same number and speaks otherwise.
        if self.model.old == Some(ENDGAME) && self.model.speed.is_none() { Err(STRANGE.into()) } else { Ok(()) }
    }

    fn buttons(&self) -> Result<Vec<Act>> {
        let Some(last) = self.model.buttons.iter().map(|b| b.0).max() else { return Ok(vec![]) };
        let all = self.memory(BUTTONS, 4 * (last as usize + 1))?;
        self.model.buttons.iter().map(|(slot, _)| {
            let b = &all[4 * *slot as usize..][..4];
            let own = [b[0], b[1], b[2]];
            if !whole(b) {
                Err(STRANGE.into())
            } else if b[0] == TYPES[0] {
                Ok(self.typed(TYPED + 32 * u16::from(*slot))?.unwrap_or(Act::Own(own)))
            } else {
                Ok(Act::Own(own))
            }
        }).collect()
    }
    fn typed(&self, at: u16) -> Result<Option<Act>> {
        let count = self.memory(at, 1)?[0] as usize;
        if !(2..=10).contains(&count) || !count.is_multiple_of(2) {
            return Ok(None);
        }
        Ok(typed(&self.memory(at, 2 + 3 * count)?))
    }
    fn sheet(&self) -> Result<Sheet> {
        let m = &self.model;
        let head = self.memory(RATE, 6)?;
        let known = |b: &[u8], used: bool| !used || whole(b);
        if !known(&head[..2], m.rate > 0) || !known(&head[2..4], m.speed.is_some()) || !known(&head[4..], m.speed.is_some()) {
            return Err(STRANGE.into());
        }
        let stages = m.speed.map_or(Ok(vec![]), |s| (0..head[2].min(8) as usize).map(|i| self.memory(s.at(i), s.size())).collect())?;
        let extra = |e: &Extra| self.memory(e.at, 2).and_then(|b| if whole(&b) { Ok(b[0]) } else { Err(STRANGE.into()) });
        Ok(Sheet {
            slot: if m.profiles > 1 { self.ask(ask::PROFILE, 0, 0, &[])?[0] } else { 0 },
            rate: head[0], count: head[2], active: head[4], stages, buttons: self.buttons()?,
            extras: m.extras.iter().map(extra).collect::<Result<_>>()?,
            light: if m.light.is_empty() { None } else { Some(self.memory(LIGHT, 7)?) },
        })
    }
    fn read(&self) -> Result<Config> {
        self.model.config(&self.sheet()?)
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        self.model.check(old, new)?;
        if old == new {
            return Ok(());
        }
        if old.profile != new.profile {
            return self.ask(ask::CHOOSE, 0, 1, &[new.profile]).map(|_| ());
        }
        let sheet = self.sheet()?;
        // A rule may have lit it otherwise for a while.
        if (Config { light: old.light.clone(), ..self.model.config(&sheet)? }) != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        self.model.edit(&sheet, old, new)?.iter().try_for_each(|(at, data)| self.write(*at, data))
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        if self.model.air {
            self.awake()?;
        }
        let b = self.ask(ask::BATTERY, 0, 0, &[])?;
        // These count in tenths.
        let (most, step) = if self.model.old == Some(0x25a7) { (10, 10) } else { (100, 1) };
        Ok((Some(b[0]).filter(|v| *v <= most).map(|v| v * step), b[1] == 1))
    }
}

impl Model {
    fn config(&self, s: &Sheet) -> Result<Config> {
        let dpi = self.speed.map_or(Ok(vec![]), |v| s.stages.iter().map(|b| v.read(b).ok_or_else(|| STRANGE.to_string())).collect::<Result<Vec<_>>>())?;
        let polling = POLLING.iter().find(|p| p.0 == s.rate).map_or(0, |p| p.1);
        let mouse = Mouse { active: if dpi.is_empty() { 0 } else { s.active.min(s.count - 1) + 1 }, dpi, polling: if self.rate > 0 { polling } else { 0 }, lift: 0, snapping: false };
        Ok(Config {
            profile: s.slot,
            mouse: (self.rate > 0 || self.speed.is_some()).then_some(mouse),
            light: s.light.as_ref().map(|b| self.shown(b)),
            bindings: self.buttons.iter().zip(&s.buttons).map(|(b, a)| (button(b.1), does(*a))).collect(),
            more: self.extras.iter().zip(&s.extras).map(|(e, v)| (e.id.into(), e.number(*v))).collect(),
            ..Default::default()
        })
    }
    fn shown(&self, b: &[u8]) -> Light {
        let effect = self.light.iter().find(|e| e.0 == b[0]).map_or("Unchanged", |e| e.1);
        let near = |all: &[u8], v: u8| all.iter().enumerate().min_by_key(|a| a.1.abs_diff(v)).map_or(0, |a| a.0) as u8;
        // Without light it has neither.
        let speed = if b[4] == 0 { 1 } else { near(&PACE[(b[0] > 0) as usize], b[4]) };
        let brightness = if b[5] == 0 { 100 } else { 10 * (near(&SHINE, b[5]) + 1) };
        Light { effect: effect.into(), color: [b[1], b[2], b[3]], speed, brightness, keys: vec![] }
    }
    fn glow(&self, l: &Light) -> Option<Vec<u8>> {
        let effect = self.light.iter().find(|e| e.1 == l.effect)?.0;
        let (speed, shine) = if effect == 4 { (0, 0) } else { (*PACE[(effect > 0) as usize].get(l.speed as usize)?, SHINE[(l.brightness.clamp(1, 100) as usize - 1) / 10]) };
        Some(sealed(&[effect, l.color[0], l.color[1], l.color[2], speed, shine]))
    }

    fn check(&self, old: &Config, new: &Config) -> Result<()> {
        let plain = Config {
            profile: new.profile, mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), more: new.more.clone(), ..Default::default()
        };
        let mut ok = *new == plain && new.profile < self.profiles && old.bindings.keys().eq(new.bindings.keys()) && old.more.keys().eq(new.more.keys());
        // Another profile has its own settings, so it is one or the other.
        ok &= old.profile == new.profile || *old == Config { profile: old.profile, ..new.clone() };
        ok &= (old.mouse.is_some(), old.light.is_some()) == (new.mouse.is_some(), new.light.is_some());
        if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
            ok &= a.polling == b.polling || self.rates().contains(&b.polling);
            ok &= b.lift == 0 && !b.snapping;
            ok &= match self.speed {
                Some(s) => {
                    let [_, _, step] = s.limits();
                    let fits = |d: &u32| a.dpi.contains(d) || (s.raw(*d).is_some() && d.is_multiple_of(step));
                    (1..=self.stages as usize).contains(&b.dpi.len()) && (1..=b.dpi.len()).contains(&(b.active as usize)) && b.dpi.iter().all(fits)
                }
                None => (&a.dpi, a.active) == (&b.dpi, b.active),
            };
        }
        if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
            if l.effect == "Unchanged" {
                return Err("Choose an effect first.".into());
            }
            ok &= l.keys.is_empty() && l.brightness <= 100 && self.glow(l).is_some();
        }
        ok &= new.bindings.iter().all(|(name, v)| old.bindings.get(name) == Some(v) || code(v).is_some());
        ok &= new.more.iter().all(|(id, v)| old.more.get(id) == Some(v) || self.extras.iter().any(|e| e.id == id && e.raw(*v).is_some()));
        if !ok {
            return Err(INVALID.into());
        }
        keeps_a_click(old, new)
    }

    /// The bytes that change, and where they go.
    fn edit(&self, s: &Sheet, old: &Config, new: &Config) -> Result<Vec<(u16, Vec<u8>)>> {
        let mut out = vec![];
        if let (Some(a), Some(b)) = (&old.mouse, &new.mouse) {
            if a.polling != b.polling {
                out.push((RATE, sealed(&[POLLING.iter().find(|p| p.1 == b.polling).ok_or(INVALID)?.0])));
            }
            if let Some(speed) = self.speed {
                for (i, dpi) in b.dpi.iter().enumerate().filter(|(i, d)| a.dpi.get(*i) != Some(*d)) {
                    let same = a.dpi.iter().position(|d| d == dpi).and_then(|p| s.stages.get(p));
                    out.push((speed.at(i), speed.write(*dpi).or_else(|| same.cloned()).ok_or(INVALID)?));
                }
                let count = (COUNT, sealed(&[b.dpi.len() as u8]), a.dpi.len() != b.dpi.len());
                let active = (ACTIVE, sealed(&[b.active - 1]), s.active != b.active - 1);
                // The one in use is there at any time.
                let order = if b.dpi.len() < a.dpi.len() { [active, count] } else { [count, active] };
                out.extend(order.into_iter().filter(|o| o.2).map(|o| (o.0, o.1)));
            }
        }
        if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
            out.push((LIGHT, self.glow(l).ok_or(INVALID)?));
        }
        for e in self.extras.iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            out.push((e.at, sealed(&[new.more.get(e.id).and_then(|v| e.raw(*v)).ok_or(INVALID)?])));
        }
        for (slot, name) in self.buttons {
            let (name, slot) = (button(name), u16::from(*slot));
            if let Some(to) = new.bindings.get(&name).filter(|v| old.bindings.get(&name) != Some(*v)) {
                let own = match code(to).ok_or(INVALID)? {
                    Act::Own(own) => own,
                    act => {
                        out.push((TYPED + 32 * slot, events(act)));
                        TYPES
                    }
                };
                out.push((BUTTONS + 4 * slot, sealed(&own)));
            }
        }
        Ok(out)
    }
    /// What it will hold, as some numbers are rounded.
    fn settled(&self, c: &Config) -> Config {
        let mut c = c.clone();
        if let (Some(s), Some(m)) = (self.speed, &mut c.mouse) {
            m.dpi.iter_mut().for_each(|d| *d = s.raw(*d).and_then(|r| s.number(r)).unwrap_or(*d));
        }
        if let Some(b) = c.light.as_ref().and_then(|l| self.glow(l)) {
            c.light = Some(self.shown(&b));
        }
        c
    }
    fn rates(&self) -> Vec<u16> {
        POLLING.iter().map(|p| p.1).filter(|r| *r <= self.rate).collect()
    }

    fn device(&self, id: String, revision: u16) -> Device {
        let capabilities = [
            ("battery", true), ("dpi", self.speed.is_some()), ("polling", self.rate > 0), ("lighting", !self.light.is_empty()), ("brightness", !self.light.is_empty()),
            ("speed", !self.light.is_empty()), ("buttons", !self.buttons.is_empty()), ("more", !self.extras.is_empty()), ("profiles", self.profiles > 1),
        ];
        let names = |e: &Extra| e.names.iter().map(|n| n.1).collect();
        Device {
            id, model: self.name.clone(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None,
            charging: false, capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(),
            limits: Limits {
                dpi: self.speed.map_or([0; 3], Speed::limits), stages: if self.speed.is_some() { (1..=self.stages).collect() } else { vec![] }, rates: self.rates(),
                effects: self.light.iter().map(|e| e.1.into()).collect(), buttons: self.buttons.iter().map(|b| button(b.1)).collect(),
                actions: if self.buttons.is_empty() { vec![] } else { choices() },
                more: self.extras.iter().map(|e| Choice { id: e.id, name: e.name, note: e.note, names: names(e), range: DELAY, unit: " ms" }).collect(),
                ..Default::default()
            },
            profiles: self.profiles, rules: Rules::default(), error: None,
        }
    }
}

fn button(name: &str) -> String {
    format!("{name} button")
}
const LEFT: [u8; 3] = [1, 1, 0];
const OWN: [([u8; 3], &str); 14] = [
    (LEFT, CLICKS[0]), ([1, 2, 0], CLICKS[1]), ([1, 4, 0], CLICKS[2]), ([1, 8, 0], CLICKS[3]), ([1, 16, 0], CLICKS[4]), ([11, 1, 0], "Scroll up"),
    ([11, 2, 0], "Scroll down"), ([3, 1, 0], "Scroll left"), ([3, 2, 0], "Scroll right"), ([2, 2, 0], "DPI up"), ([2, 3, 0], "DPI down"), ([2, 1, 0], "DPI switch"),
    ([7, 0, 0], "Next polling rate"), ([0; 3], "Nothing"),
];
const MEDIA: [(u16, &str); 6] =
    [(0xcd, "Play / pause"), (0xe2, "Mute"), (0xe9, "Volume up"), (0xea, "Volume down"), (0xb5, "Next track"), (0xb6, "Previous track")];
fn does(a: Act) -> String {
    let known = match a {
        Act::Own(b) => OWN.iter().find(|o| o.0 == b).map(|o| o.1.into()),
        Act::Key(held, key) => Some(via::name(u16::from_be_bytes([held, key]), 0)),
        Act::Media(m) => MEDIA.iter().find(|o| o.0 == m).map(|o| o.1.into()),
    };
    known.filter(|n| code(n) == Some(a)).unwrap_or_else(|| match a {
        Act::Own([a, b, c]) => format!("Other {a:02X}{b:02X}{c:02X}"),
        Act::Key(held, key) => format!("Other key {held:02X}{key:02X}"),
        Act::Media(m) => format!("Other media key {m:04X}"),
    })
}
fn code(name: &str) -> Option<Act> {
    let own = OWN.iter().find(|o| o.1 == name).map(|o| Act::Own(o.0));
    let media = || MEDIA.iter().find(|o| o.1 == name).map(|o| Act::Media(o.0));
    let key = || match via::code(name, 0)?.to_be_bytes() {
        [held @ 0..=15, key @ (4..=0xa4 | 0xe0..=0xe7)] => Some(Act::Key(held, key)),
        _ => None,
    };
    own.or_else(media).or_else(key)
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    grouped(OWN[..13].iter().map(|o| o.1.into()).collect(), MEDIA.iter().map(|o| o.1.into()).collect(), |n| code(n).is_some())
}
/// Pressed one after the other, and let go the other way round.
fn events(a: Act) -> Vec<u8> {
    let presses: Vec<(u8, u16)> = match a {
        Act::Media(m) => vec![(2, m)],
        Act::Key(_, key @ 0xe0..) => vec![(0, 1 << (key - 0xe0))],
        Act::Key(held, key) => (0..8).filter(|i| held & 1 << i > 0).map(|i| (0, 1 << i)).chain([(1, key.into())]).collect(),
        Act::Own(_) => vec![],
    };
    let mut b = vec![2 * presses.len() as u8];
    for (down, (kind, what)) in presses.iter().map(|p| (0x80, p)).chain(presses.iter().rev().map(|p| (0x40, p))) {
        b.extend([down | kind, *what as u8, (what >> 8) as u8]);
    }
    sealed(&b)
}
fn typed(b: &[u8]) -> Option<Act> {
    let downs = &b[1..1 + 3 * (b[0] as usize / 2)];
    let (mut held, mut key, mut media) = (0, 0, 0);
    for d in downs.chunks(3) {
        match d[0] {
            0x80 => held |= d[1],
            0x81 => key = d[1],
            0x82 => media = u16::from_le_bytes([d[1], d[2]]),
            _ => return None,
        }
    }
    let act = match (held, key, media) {
        (0, 0, m) if m > 0 => Act::Media(m),
        (h, 0, 0) if h.is_power_of_two() => Act::Key(0, 0xe0 + h.trailing_zeros() as u8),
        (h, k, 0) if k > 0 => Act::Key(h, k),
        _ => return None,
    };
    // Written any other way it is something of its own.
    (events(act) == b).then_some(act)
}

struct Wire {
    /// The first one takes the questions. Some answer on another one.
    parts: Vec<HidDevice>,
    feature: bool,
}
impl Pipe for Wire {
    fn send(&self, b: &[u8; 17]) -> Result<()> {
        let sent = if self.feature { self.parts[0].send_feature_report(b) } else { self.parts[0].write(b).map(|_| ()) };
        sent.map_err(|_| OFFLINE.into())
    }
    fn next(&self, until: Instant) -> Option<Vec<u8>> {
        let mut b = [0; 65];
        while Instant::now() < until {
            for part in &self.parts {
                let left = until.saturating_duration_since(Instant::now()).as_millis().max(1) as i32;
                let n = part.read_timeout(&mut b, if self.parts.len() > 1 { left.min(4) } else { left }).ok()?;
                if n > 0 {
                    return Some(b[..n].to_vec());
                }
            }
        }
        None
    }
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    let (vendor, id) = (d.vendor_id(), d.product_id());
    let new = NEW.contains(&vendor) && !(vendor == 0x3554 && KEYBOARDS.contains(&id));
    let old = OLD.iter().any(|o| (o.vendor, o.id) == (vendor, id));
    let keyboard = d.product_string().is_some_and(|n| n.to_lowercase().contains("keyboard"));
    (matches!(d.usage_page(), 0xff02 | 0xff04) || vendor == ENDGAME && d.usage_page() >= 0xff00) && (new || old) && !keyboard
}
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    let feature = reports(d).contains(&8);
    if !feature && !outputs(d).contains(&8) {
        return Err(INVALID.into());
    }
    let mut parts = vec![d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?];
    // The older ones may answer on another interface.
    let near = |o: &DeviceInfo| if NEW.contains(&d.vendor_id()) { family(o) == family(d) } else { (o.vendor_id(), o.product_id()) == (d.vendor_id(), d.product_id()) };
    let others = api.device_list().filter(|o| o.usage_page() >= 0xff00 && o.path() != d.path() && near(o));
    parts.extend(others.filter_map(|o| o.open_device(api).ok()));
    Ok(Wire { parts, feature })
}
/// Those that answered once.
static KNOWN: LazyLock<Mutex<HashMap<CString, Model>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<Link<Wire>> {
    let model = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    let link = Link { pipe: wire(&api, d)?, model };
    // A receiver may have another mouse by now.
    if link.model.old.is_none() && link.who()?[..2] != link.model.who {
        KNOWN.lock().unwrap().remove(&t.path);
        return Err(OFFLINE.into());
    }
    Ok(link)
}

impl Provider for Compx {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        let mut seen = HashSet::new();
        for d in api.device_list().filter(|d| ours(d)) {
            if seen.contains(&family(d)) {
                continue;
            }
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let called = d.product_string().unwrap_or_default().trim();
                    let Ok(link) = wire(api, d).and_then(|w| Link::know(w, d.vendor_id(), d.product_id(), called)) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            seen.insert(family(d));
            let id = named("compx", d);
            found.push(Target {
                device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 8, receiver: model.air.then(|| d.path().into()),
                provider: self,
            });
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
    use std::{cell::RefCell, collections::VecDeque};

    struct Fake {
        memory: RefCell<Vec<u8>>,
        who: [u8; 3],
        profile: RefCell<u8>,
        answers: RefCell<VecDeque<Vec<u8>>>,
        written: RefCell<Vec<u16>>,
        /// How often it still has to be told.
        busy: RefCell<u8>,
        awake: bool,
        old: bool,
    }
    impl Pipe for Fake {
        fn send(&self, b: &[u8; 17]) -> Result<()> {
            assert!(b[0] == 8 && whole(b), "{b:x?}");
            let (at, size) = (u16::from_be_bytes([b[3], b[4]]), b[5] as usize);
            let mut a = b.to_vec();
            a[0] = if self.old { 9 } else { 8 };
            match b[1] {
                ask::WHO if !self.old => a[10..13].copy_from_slice(&self.who),
                ask::AWAKE => a[6] = self.awake as u8,
                ask::BATTERY => a[6..8].copy_from_slice(&[if self.old { 7 } else { 73 }, 1]),
                ask::PROFILE => a[6] = *self.profile.borrow(),
                ask::CHOOSE => *self.profile.borrow_mut() = b[6],
                ask::READ => a[6..6 + size].copy_from_slice(&self.memory.borrow()[at as usize..][..size]),
                ask::WRITE if *self.busy.borrow() > 0 => {
                    *self.busy.borrow_mut() -= 1;
                    a[2] = 1;
                }
                ask::WRITE => {
                    assert!((1..=8).contains(&size));
                    self.memory.borrow_mut()[at as usize..][..size].copy_from_slice(&b[6..6 + size]);
                    self.written.borrow_mut().extend(at..at + size as u16);
                }
                other => panic!("never asked: {other}"),
            }
            // It says things on its own, and an older answer comes late.
            let mut late = a.clone();
            late[4] ^= 0x40;
            let mut all = self.answers.borrow_mut();
            all.extend([vec![8, 10, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], vec![1, 2, 3]]);
            if b[1] == ask::READ {
                all.push_back(late);
            }
            all.push_back(a);
            Ok(())
        }
        fn next(&self, _: Instant) -> Option<Vec<u8>> {
            self.answers.borrow_mut().pop_front()
        }
    }
    fn fake(who: [u8; 3], speed: Option<Speed>, old: bool) -> Fake {
        let mut m = vec![0xff; 0x1c00];
        let mut put = |at: u16, b: &[u8]| m[at as usize..][..b.len() + 1].copy_from_slice(&sealed(b));
        for (at, v) in [(RATE, 2), (COUNT, 3), (ACTIVE, 1), (LIFT, 1), (DEBOUNCE, 4), (SYNC, 1), (SLEEP, 6), (SNAP, 0), (RIPPLE, 1), (EAGER, 0)] {
            put(at, &[v]);
        }
        if let Some(s) = speed {
            for (i, dpi) in [400, 800, 1600].into_iter().enumerate() {
                let b = s.write(dpi).unwrap();
                put(s.at(i), &b[..b.len() - 1]);
            }
        }
        for slot in 0..16u16 {
            put(BUTTONS + 4 * slot, &[[1, 1, 0], [1, 2, 0], [1, 4, 0], [1, 8, 0], [1, 16, 0], TYPES, [6, 1, 3]][(slot as usize).min(6)]);
        }
        let act = events(Act::Key(1, 6));
        put(TYPED + 32 * 5, &act[..act.len() - 1]);
        put(LIGHT, &[2, 255, 0, 9, 0x96, 0xc8]);
        Fake { memory: m.into(), who, profile: 2.into(), answers: VecDeque::new().into(), written: vec![].into(), busy: 0.into(), awake: true, old }
    }
    /// Every model there is, new and old.
    fn all() -> Vec<(u16, u16, [u8; 3], Option<Speed>)> {
        let mut all: Vec<_> = include_str!("../../data/compx.txt").lines().skip(1).enumerate().map(|(i, l)| {
            let mut p = l.split(' ');
            let vendor = u16::from_str_radix(p.next().unwrap(), 16).unwrap();
            let who = [p.next().unwrap().parse().unwrap(), p.next().unwrap().parse().unwrap(), i as u8 % 6];
            (vendor, 0xf500, who, library(vendor, [who[0], who[1]]).unwrap().1)
        }).collect();
        all.extend(OLD.iter().map(|o| (o.vendor, o.id, [0; 3], o.speed)));
        all
    }

    #[test]
    fn every_model_changes_only_what_is_meant() {
        let models = all();
        assert!(models.len() > 500);
        for (i, (vendor, id, who, speed)) in models.into_iter().enumerate() {
            let old = OLD.iter().any(|o| (o.vendor, o.id) == (vendor, id));
            let link = Link::know(fake(who, speed, old), vendor, id, "2.4G Receiver").unwrap();
            let m = &link.model;
            assert!(!m.name.is_empty() && !m.name.contains("2.4G"));
            assert_eq!((m.speed.is_some(), m.rate > 0), (speed.is_some(), true), "{}", m.name);
            let device = m.device("x".into(), 1);
            let before = link.pipe.memory.borrow().clone();
            let now = link.read().unwrap();
            let mouse = now.mouse.clone().unwrap();
            assert_eq!((mouse.polling, mouse.dpi.len()), (500, if speed.is_some() { 3 } else { 0 }));
            link.apply(&now, &now).unwrap();
            assert!(link.pipe.written.borrow().is_empty());

            let mut new = now.clone();
            let mouse = new.mouse.as_mut().unwrap();
            mouse.polling = *device.limits.rates.last().unwrap();
            if let Some(s) = speed {
                let [least, most, step] = s.limits();
                (mouse.dpi, mouse.active) = (vec![least, most, least + 7 * step, 1600], 4);
            }
            for (name, to) in [("Forward button", "Ctrl+C"), ("Back button", "Volume up"), ("DPI button", "Shift"), ("DPI + button", "Nothing"), ("Right button", "F5")] {
                new.bindings.entry(name.into()).and_modify(|b| *b = to.into());
            }
            for e in &device.limits.more {
                new.more.insert(e.id.into(), if e.names.is_empty() { e.range[1] } else { e.names.len() as i32 - 1 });
            }
            if let Some(l) = &mut new.light {
                (l.effect, l.color, l.brightness, l.speed) = ("Breathing".into(), [1, 2, 3], 55, 2);
            }
            // It waits a little each time, so not with all of them.
            *link.pipe.busy.borrow_mut() = if i % 64 == 0 { 2 } else { 0 };
            link.apply(&now, &new).unwrap();
            assert_eq!(link.read().unwrap(), m.settled(&new), "{}", m.name);
            // Fewer again, and the one in use is still there.
            if speed.is_some() {
                let last = link.read().unwrap();
                let mut fewer = last.clone();
                let mouse = fewer.mouse.as_mut().unwrap();
                (mouse.active, _) = (1, mouse.dpi.truncate(1));
                link.apply(&last, &fewer).unwrap();
                assert_eq!(link.read().unwrap(), fewer);
            }
            for effect in device.limits.effects {
                let last = link.read().unwrap();
                let light = Light { effect, color: [9, 8, 7], brightness: 100, speed: 0, keys: vec![] };
                let new = Config { light: Some(light), ..last.clone() };
                link.apply(&last, &new).unwrap();
                assert_eq!(link.read().unwrap(), m.settled(&new));
            }
            let after = link.pipe.memory.borrow();
            let written: HashSet<u16> = link.pipe.written.borrow().iter().copied().collect();
            assert!((0..after.len()).all(|at| after[at] == before[at] || written.contains(&(at as u16))));
            // Left stays, and nothing of the colours or the macros behind the stages is touched.
            assert!(after[96..100] == before[96..100] && after[44..96] == before[44..96] && after[0x300..WIDE as usize] == before[0x300..WIDE as usize]);
        }
    }

    #[test]
    fn numbers_lead_back() {
        for (_, _, who, speed) in all() {
            let Some(s) = speed else { continue };
            let [least, most, step] = s.limits();
            for dpi in (least..=most).step_by(step as usize) {
                let near = s.read(&s.write(dpi).unwrap()).unwrap();
                assert!(near.abs_diff(dpi) <= step && s.read(&s.write(near).unwrap()) == Some(near), "{who:?} {dpi} {near}");
            }
            assert!(s.write(most + 1).is_none() && s.write(least - 1).is_none());
        }
        // As their own programs write them.
        let ultra = Speed::Tens(42_000);
        assert_eq!((ultra.write(800).unwrap(), ultra.write(42_000).unwrap()[..3].to_vec()), (vec![79, 79, 0, 0xb7], vec![219, 219, 0x33]));
        assert_eq!((fine().len(), &fine()[..13]), (200, &[1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 14, 15][..]));
        assert_eq!((long().len(), PAW3335.unwrap().raw(800), PAW3325.unwrap().raw(6000)), (160, Some((9, 0)), Some((0x45, 1))));
        assert_eq!(Speed::Ones(50_000).write(1600).unwrap(), sealed(&[0x3f, 6, 0x3f, 6, 0]));
        assert_eq!(Speed::Fifties(26_000, u32::MAX).write(26_000).unwrap()[..3], [7, 7, 0x88]);
        for n in choices().into_iter().flat_map(|g| g.1) {
            assert_eq!(does(code(&n).unwrap()), n);
        }
        assert_eq!(events(Act::Key(0, 0x21)), [2, 0x81, 0x21, 0, 0x41, 0x21, 0, 0x4f]);
        assert_eq!(does(Act::Own([4, 20, 3])), "Other 041403");
    }

    #[test]
    fn it_knows_who_it_is() {
        let know = |who, vendor| Link::know(fake(who, library(vendor, [who[0], who[1]]).and_then(|l| l.1), false), vendor, 0xf500, "USB Gaming Mouse");
        let link = know([2, 8, 1], 0x3554).unwrap();
        assert_eq!((link.model.name.as_str(), link.model.rate, link.model.profiles, link.model.air), ("VXE R1 Pro", 4000, 4, true));
        assert_eq!(link.battery().unwrap(), (Some(73), true));
        // The same two numbers are something else at another maker.
        assert_eq!(know([2, 36, 2], 0x373b).unwrap().model.name, "ATK F1 Pro");
        assert_eq!(know([14, 200, 3], 0x3554).unwrap().model.name, "Teevolution Terra Pro");
        // By cable this maker's mice are told apart by their number, through the receiver by their answer.
        let wolf = |who, id| Link::know(fake(who, library(WOLVES, [0, 5]).unwrap().1, false), WOLVES, id, "").unwrap().model;
        let named = [([9, 0, 0], DEN), ([0, 0, 0], DEN), ([9, 11, 0], DEN), ([9, 2, 0], 0x3519)].map(|(who, id)| (wolf(who, id).name, wolf(who, id).air));
        let expected = [("G-Wolves HTS Plus", true), ("G-Wolves HTS Plus", true), ("G-Wolves HTS Plus Pro", true), ("G-Wolves Fenrir Asym", false)];
        assert_eq!(named.each_ref().map(|(n, a)| (n.as_str(), *a)), expected);
        let speed = library(HITSCAN, [50, 1]).unwrap().1;
        for (id, rate, air) in [(0x0100, 4000, false), (0x0200, 4000, true), (0x0300, 8000, true)] {
            let m = Link::know(fake([50, 1, 0], speed, false), HITSCAN, id, "Hyperlight").unwrap().model;
            assert_eq!((m.name.as_str(), m.rate, m.air, m.stages, m.extras.iter().any(|e| [SLEEP, EAGER].contains(&e.at))), ("Hyperlight", rate, air, 4, false));
        }
        // As its own program writes it: in hundreds beyond 4050.
        assert_eq!([4050, 4100, 26_000].map(|d| speed.unwrap().write(d).unwrap()[..3].to_vec()), [[80, 80, 0], [40, 40, 0x11], [3, 3, 0x55]]);
        // One that nobody knows keeps its name and gets no DPI.
        let link = know([99, 1, 0], 0x3554).unwrap();
        assert_eq!((link.model.name.as_str(), link.model.speed.is_none(), link.model.extras.len(), link.model.buttons.len()), ("USB Gaming Mouse", true, 0, 6));
        assert!(know([0, 0, 1], 0x3554).is_err(), "a receiver without a mouse");
        let asleep = Fake { awake: false, ..fake([2, 8, 1], None, false) };
        assert_eq!(Link::know(asleep, 0x3554, 0xf58a, "").err().unwrap(), OFFLINE);
        let old = Link::know(fake([0; 3], PAW3325, true), 0x25a7, 0xfa7e, "").unwrap();
        assert_eq!(old.battery().unwrap(), (Some(70), true));
    }

    #[test]
    fn what_looks_different_is_left_out() {
        let speed = library(0x3554, [2, 8]).unwrap().1;
        let with = |at: u16| {
            let f = fake([2, 8, 2], speed, false);
            f.memory.borrow_mut()[at as usize] ^= 0x10;
            Link::know(f, 0x3554, 0xf58c, "").unwrap()
        };
        let has = |l: &Link<Fake>| (l.model.rate > 0, l.model.speed.is_some(), l.model.buttons.len(), l.model.extras.len());
        assert_eq!(has(&with(0x500)), (true, true, 6, 7));
        assert_eq!(has(&with(RATE)), (false, true, 6, 7));
        for at in [COUNT, ACTIVE, STAGES + 5] {
            assert_eq!(has(&with(at)), (true, false, 6, 7));
        }
        assert_eq!(has(&with(BUTTONS + 9)), (true, true, 0, 7));
        assert_eq!(has(&with(SYNC)), (true, true, 6, 6));
        // When it breaks later, nothing is read and nothing is written.
        let link = with(0x500);
        let now = link.read().unwrap();
        link.pipe.memory.borrow_mut()[STAGES as usize] ^= 1;
        let mut new = now.clone();
        new.mouse.as_mut().unwrap().polling = 125;
        assert!(link.read().is_err() && link.apply(&now, &new).is_err() && link.pipe.written.borrow().is_empty());
        assert!(Link::know(fake([0; 3], None, true), ENDGAME, 0x1970, "").is_err());
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let link = Link::know(fake([2, 8, 2], library(0x3554, [2, 8]).unwrap().1, false), 0x3554, 0xf58c, "").unwrap();
        let old = link.read().unwrap();
        assert_eq!(old.bindings["DPI button"], "Ctrl+C");
        let with = |change: &dyn Fn(&mut Mouse)| {
            let mut c = old.clone();
            change(c.mouse.as_mut().unwrap());
            c
        };
        let bound = |name: &str, to: &str| {
            let mut c = old.clone();
            c.bindings.insert(name.into(), to.into());
            c
        };
        let more = |id: &str, v| {
            let mut c = old.clone();
            c.more.insert(id.into(), v);
            c
        };
        for wrong in [
            with(&|m| m.dpi.clear()), with(&|m| m.dpi = vec![800; 6]), with(&|m| m.dpi[0] = 0), with(&|m| m.dpi[0] = 830), with(&|m| m.dpi[0] = 26_050),
            with(&|m| m.active = 0), with(&|m| m.active = 4), with(&|m| m.polling = 2000), with(&|m| m.lift = 1), bound("Left button", "Nothing"),
            bound("Back button", "Fire everything"), bound("Back button", "Other 060103"), bound("Side button", "Back"), more("lift", 2), more("debounce", 0),
            more("motion", -1), more("party", 1), Config { profile: 4, ..old.clone() }, Config { profile: 1, ..with(&|m| m.polling = 125) },
            Config { sleep: 1, ..old.clone() }, Config { mouse: None, ..old.clone() }, Config { light: Some(Light { effect: "Static".into(), color: [0; 3], speed: 1, brightness: 1, keys: vec![] }), ..old.clone() },
        ] {
            assert!(link.apply(&old, &wrong).is_err(), "{wrong:?}");
        }
        assert!(link.pipe.written.borrow().is_empty());
        link.apply(&old, &Config { profile: 3, ..old.clone() }).unwrap();
        assert_eq!((link.read().unwrap().profile, link.pipe.written.borrow().len()), (3, 0));
        // Meant for the one before.
        assert!(link.apply(&old, &with(&|m| m.polling = 125)).is_err());
    }
}
