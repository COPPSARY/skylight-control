//! Mice with a chip of SinoWealth, which many makers put their own name on.
//!
//! Such a mouse hands over all its settings as one block, which is changed where it has to be and
//! sent back whole. What is not known stays as it was. The facts come from libratbag (MIT),
//! MouseFlash (MIT) and Wyrm (MIT), which looked at different ones and agree.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct SinoWealth;
const VENDORS: [u16; 2] = [0x258a, 0x3794];
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";

/// Longer than any of the blocks. The first byte is the number of the report.
const REPORT: usize = 520;
const COMMAND: u8 = 5;
const FIRMWARE: u8 = 1;
const LINK: u8 = 0x80;
const BATTERY: u8 = 0x90;
/// Never sent. It would wait for new firmware.
const UPDATE: u8 = 0x75;

/// Order of the three colours in the memory. Some have the last two the other way round.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Leds { Dark, Plain, Swapped }
use Leds::*;

/// Product, firmware ("" for any other), name, buttons and light. The first that fits counts.
const MODELS: &[(u16, &str, &str, usize, Leds)] = &[
    (0x0027, "3106", "Dream Machines DM5 Blink", 8, Plain),
    (0x0027, "3110", "Genesis Xenon 770", 14, Plain),
    (0x0027, "V102", "Glorious Model O", 6, Swapped),
    (0x0027, "V161", "G-Wolves Hati HT-M", 6, Dark),
    (0x0029, "V127", "Machenike M620", 6, Plain),
    (0x0029, "V287", "Mad Dog GM905", 14, Plain),
    (0x0033, "", "Glorious Model D", 6, Swapped),
    (0x0036, "", "Glorious Model O", 6, Swapped),
    (0x0051, "2642", "T-Dagger Imperial", 8, Plain),
    (0x0051, "2732", "T-Dagger Lieutenant", 8, Plain),
    (0x1007, "9677", "Marvo Scorpion G961", 6, Plain),
    (0xa000, "", "Glorious Model O Eternal", 6, Swapped),
];
/// Without a cable. All of them tell their battery. Only for this model is the rest known.
const WIRELESS: [u16; 2] = [0x002e, 0x002f];
const M811: u8 = 0x17;

/// Its number, the most it can do and what is added to the number of hundreds.
const SENSORS: [(u8, u32, u32); 5] = [(6, 12_000, 1), (8, 7200, 0), (11, 8000, 0), (14, 10_200, 1), (15, 16_000, 0)];
const RATES: [u16; 4] = [125, 250, 500, 1000];

/// Effect, name, where its speed and brightness are, whether each means anything, and its colour.
const EFFECTS: [(u8, &str, usize, bool, bool, usize); 7] = [
    (0, "Off", 0, false, false, 0), (2, "Static", 56, false, true, 57), (10, "Breathing", 125, true, false, 126),
    (5, "Cycle", 84, true, false, 0), (9, "Wave", 124, true, true, 0), (1, "Rainbow", 54, true, false, 0), (4, "Tail", 83, true, true, 0),
];
const UNCHANGED: &str = "Unchanged";

const SENSOR: usize = 9;
const RATE: usize = 10;
const STAGES: usize = 11;
const SKIPPED: usize = 12;
const SPEEDS: usize = 13;
const EFFECT: usize = 53;
const BUTTONS: usize = 8;
const SLOTS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
struct Model {
    name: &'static str,
    buttons: usize,
    leds: Leds,
    /// Has no cable, or could do without.
    air: bool,
    /// Over its receiver now.
    receiver: bool,
    /// Lowest, highest, one step. None if only its battery is known.
    dpi: Option<[u32; 3]>,
    /// What is added to the number in the memory.
    plus: u32,
    report: u8,
}

trait Wire {
    fn put(&self, b: &[u8]) -> Result<()>;
    /// Windows wants room for the longest report, whichever it is.
    fn get(&self, report: u8) -> Result<Vec<u8>>;
}
/// Windows shows the short commands and the long blocks as two parts, or as one.
struct Pipe {
    short: HidDevice,
    long: Option<HidDevice>,
}
impl Pipe {
    fn part(&self, report: u8) -> &HidDevice {
        self.long.as_ref().filter(|_| report != COMMAND).unwrap_or(&self.short)
    }
}
impl Wire for Pipe {
    fn put(&self, b: &[u8]) -> Result<()> {
        self.part(b[0]).send_feature_report(b).map_err(|_| OFFLINE.into())
    }
    fn get(&self, report: u8) -> Result<Vec<u8>> {
        let mut b = vec![0; REPORT];
        b[0] = report;
        let n = self.part(report).get_feature_report(&mut b).map_err(|_| OFFLINE)?;
        b.truncate(n);
        Ok(b)
    }
}

/// A block, and how much of it counts.
#[derive(Clone, Debug, PartialEq)]
struct Block {
    data: Vec<u8>,
    size: usize,
}

struct Link<W> {
    wire: W,
    model: Arc<Model>,
}
impl<W: Wire> Link<W> {
    fn command(wire: &W, air: bool, what: u8) -> Result<()> {
        assert_ne!(what, UPDATE);
        let mut b = vec![0; if air { 8 } else { 6 }];
        (b[0], b[1]) = (COMMAND, what);
        wire.put(&b)?;
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 0 } else { 10 }));
        Ok(())
    }
    fn short(wire: &W, air: bool, what: u8) -> Result<Vec<u8>> {
        Self::command(wire, air, what)?;
        let got = wire.get(COMMAND)?;
        if got.len() < 6 || got[..2] != [COMMAND, what] { Err(STRANGE.into()) } else { Ok(got) }
    }

    /// Finds out what it is by asking. Nothing is ever taken for granted from the number alone.
    fn know(wire: W, product: u16, report: u8) -> Result<Self> {
        let air = WIRELESS.contains(&product);
        let version = Self::short(&wire, air, FIRMWARE)?;
        let version = String::from_utf8_lossy(&version[2..6]).to_string();
        let row = MODELS.iter().find(|m| m.0 == product && (m.1.is_empty() || m.1 == version));
        let (name, buttons, leds) = match row {
            Some(m) => (m.2, m.3, m.4),
            None => ("Gaming mouse", if air { 0 } else { 5 }, Dark),
        };
        let model = Model { name, buttons, leds, air, receiver: product == 0x002f, dpi: None, plus: 0, report };
        let mut link = Self { wire, model: model.into() };
        // It may be asleep. Then it is asked again when it is back.
        let block = link.block(false)?;
        let mut model = (*link.model).clone();
        if air {
            if block.data[SENSOR] == M811 {
                (model.name, model.buttons, model.dpi, model.plus) = ("Redragon M811 PRO", 16, Some([50, 26_000, 50]), 1);
            }
        } else if let Some((_, most, plus)) = SENSORS.iter().find(|s| s.0 == block.data[SENSOR]) {
            (model.dpi, model.plus) = (Some([100, *most, 100]), *plus);
        }
        link.model = model.into();
        Ok(link)
    }

    fn kind(&self, buttons: bool) -> u8 {
        (if self.model.receiver { 0x21 } else { 0x11 }) + buttons as u8
    }
    fn block(&self, buttons: bool) -> Result<Block> {
        if self.model.receiver && Self::short(&self.wire, true, LINK)?[2] != 1 {
            return Err(OFFLINE.into());
        }
        let what = self.kind(buttons);
        Self::command(&self.wire, self.model.air, what)?;
        let mut data = self.wire.get(self.model.report)?;
        let usual = match (buttons, self.model.air, self.model.report) { (true, ..) => 88, (_, true, _) => 154, (_, _, 6) => 167, _ => 131 };
        let sizes = if buttons { 88..=88 } else if self.model.air { 154..=154 } else { 123..=167 };
        // Windows may hand over the whole report, whatever is in it.
        let size = if sizes.contains(&data.len()) { data.len() } else { usual };
        if data.len() < size || data[..2] != [self.model.report, what] {
            return Err(STRANGE.into());
        }
        data.resize(REPORT, 0);
        Ok(Block { data, size })
    }
    fn write(&self, mut b: Block) -> Result<()> {
        b.data[3] = (b.size - 8) as u8;
        if self.model.air && b.data[1] == self.kind(true) {
            // Only what comes before this mark is taken.
            b.data[b.size] = 0xa5;
        }
        self.wire.put(&b.data)?;
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 0 } else { 50 }));
        Ok(())
    }

    fn read(&self) -> Result<Config> {
        let Some(limits) = self.model.dpi else { return Err(INVALID.into()) };
        let b = self.block(false)?;
        let mouse = self.model.mouse(&b.data);
        if !(1..=SLOTS).contains(&mouse.dpi.len()) || mouse.dpi.iter().any(|d| !(limits[0]..=limits[1]).contains(d)) || mouse.polling == 0 && !self.model.air {
            return Err(STRANGE.into());
        }
        let bindings = if self.model.buttons == 0 { BTreeMap::new() } else {
            let b = self.block(true)?;
            (0..self.model.buttons).map(|i| (self.model.button(i), does(slot(&b.data, i)))).collect()
        };
        Ok(Config { light: self.model.light(&b.data), mouse: Some(mouse), bindings, ..Default::default() })
    }

    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        self.model.check(old, new)?;
        if old.mouse != new.mouse || old.light != new.light {
            let mut b = self.block(false)?;
            self.model.edit(&mut b.data, old, new)?;
            self.write(b)?;
        }
        if old.bindings != new.bindings {
            let mut b = self.block(true)?;
            for i in 0..self.model.buttons {
                let name = self.model.button(i);
                if let Some(to) = new.bindings.get(&name).filter(|v| old.bindings.get(&name) != Some(*v)) {
                    b.data[BUTTONS + 4 * i..][..4].copy_from_slice(&code(to).ok_or(INVALID)?);
                }
            }
            self.write(b)?;
        }
        Ok(())
    }

    fn battery(&self) -> Result<(Option<u8>, bool)> {
        if self.model.receiver && Self::short(&self.wire, true, LINK)?[2] != 1 {
            return Err(OFFLINE.into());
        }
        let b = Self::short(&self.wire, true, BATTERY)?;
        Ok(match b[2] {
            0x11 if b[3] <= 100 => (Some(b[3]), false),
            // At its cable it only tells whether it is done.
            0x10 => (None, b[3] == 1),
            _ => return Err(STRANGE.into()),
        })
    }
}

/// It has four steps. The light goes out with its own effect.
fn steps(l: &Light) -> u8 {
    l.brightness.div_ceil(25).max(1)
}
fn slot(b: &[u8], i: usize) -> [u8; 4] {
    b[BUTTONS + 4 * i..][..4].try_into().unwrap()
}

impl Model {
    /// The stages that are on, by their place.
    fn on(&self, b: &[u8]) -> Vec<usize> {
        // The wireless one says how many there are, and has no list of its own that is proven.
        let count = if self.air { (b[STAGES] & 15) as usize } else { SLOTS };
        (0..count.min(SLOTS)).filter(|i| b[SKIPPED] >> i & 1 == 0).collect()
    }
    /// Each axis can have its own speed.
    fn split(&self, b: &[u8]) -> bool {
        !self.air && b[RATE] & 0x80 != 0
    }
    fn speed(&self, b: &[u8], i: usize) -> u32 {
        if self.air {
            return (u32::from(u16::from_le_bytes([b[SPEEDS + 2 * i], b[SPEEDS + 2 * i + 1]])) + self.plus) * 50;
        }
        (u32::from(b[SPEEDS + if self.split(b) { 2 * i } else { i }]) + self.plus) * 100
    }
    fn mouse(&self, b: &[u8]) -> Mouse {
        let on = self.on(b);
        let polling = if self.air { 0 } else { RATES.get(((b[RATE] & 15) as usize).wrapping_sub(1)).copied().unwrap_or(0) };
        let active = (b[STAGES] >> 4).clamp(1, on.len().max(1) as u8);
        Mouse { dpi: on.iter().map(|i| self.speed(b, *i)).collect(), active, polling, lift: 0, snapping: false }
    }
    fn light(&self, b: &[u8]) -> Option<Light> {
        if self.leds == Dark || self.air {
            return None;
        }
        let mut light = Light { effect: UNCHANGED.into(), color: [74, 164, 255], speed: 1, brightness: 100, keys: vec![] };
        if let Some((_, name, at, speed, level, color)) = EFFECTS.iter().find(|e| e.0 == b[EFFECT]) {
            light.effect = name.to_string();
            if *speed {
                light.speed = (b[*at] & 15).clamp(1, 3) - 1;
            }
            if *level {
                light.brightness = (b[*at] >> 4).min(4) * 25;
            }
            if *color > 0 {
                light.color = self.order([b[*color], b[color + 1], b[color + 2]]);
            }
        }
        Some(light)
    }
    fn order(&self, [r, x, y]: Rgb) -> Rgb {
        if self.leds == Swapped { [r, y, x] } else { [r, x, y] }
    }

    fn check(&self, old: &Config, new: &Config) -> Result<()> {
        let plain = Config { mouse: new.mouse.clone(), light: new.light.clone(), bindings: new.bindings.clone(), ..Default::default() };
        let mut ok = *new == plain && old.light.is_some() == new.light.is_some() && old.bindings.keys().eq(new.bindings.keys());
        let (Some(limits), Some(a), Some(b)) = (self.dpi, &old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        ok &= self.stages().contains(&(b.dpi.len() as u8)) && (1..=b.dpi.len() as u8).contains(&b.active);
        ok &= b.dpi.iter().all(|d| (limits[0]..=limits[1]).contains(d) && d % limits[2] == 0);
        ok &= a.polling == b.polling || !self.air && RATES.contains(&b.polling);
        ok &= b.lift == 0 && !b.snapping;
        // A light that shows something of its own is only touched when it is changed.
        if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
            EFFECTS.iter().find(|e| e.1 == l.effect).ok_or("Choose an effect first.")?;
            ok &= l.keys.is_empty() && l.speed < 3 && l.brightness <= 100;
        }
        ok &= new.bindings.iter().all(|(name, v)| old.bindings.get(name) == Some(v) || code(v).is_some());
        if !ok {
            return Err(INVALID.into());
        }
        let clicks = |c: &Config| c.bindings.values().any(|v| v == CLICKS[0]);
        if clicks(old) && !clicks(new) {
            return Err("One button has to stay the left click.".into());
        }
        Ok(())
    }

    fn edit(&self, b: &mut [u8], old: &Config, new: &Config) -> Result<()> {
        if let Some(m) = new.mouse.as_ref().filter(|_| old.mouse != new.mouse) {
            let mut on = self.on(b);
            // More stages take the next free places, so that the others keep their colour.
            on.extend((0..SLOTS).filter(|i| !self.on(b).contains(i)));
            on.truncate(m.dpi.len());
            on.sort_unstable();
            let split = self.split(b);
            for (i, dpi) in on.iter().zip(&m.dpi) {
                if self.speed(b, *i) == *dpi {
                    continue;
                }
                if self.air {
                    b[SPEEDS + 2 * i..][..2].copy_from_slice(&((dpi / 50 - self.plus) as u16).to_le_bytes());
                } else {
                    let raw = (dpi / 100 - self.plus) as u8;
                    if split { b[SPEEDS + 2 * i..][..2].fill(raw) } else { b[SPEEDS + i] = raw }
                }
            }
            b[SKIPPED] = on.iter().fold(if self.air { b[SKIPPED] } else { 0xff }, |all, i| all & !(1 << i));
            b[STAGES] = m.active << 4 | m.dpi.len() as u8;
            if let Some(i) = RATES.iter().position(|r| *r == m.polling && !self.air) {
                b[RATE] = b[RATE] & 0xf0 | (i as u8 + 1);
            }
        }
        if let Some(l) = new.light.as_ref().filter(|_| old.light != new.light) {
            let (id, _, at, speed, level, color) = EFFECTS.iter().find(|e| e.1 == l.effect).ok_or(INVALID)?;
            b[EFFECT] = *id;
            if *speed {
                b[*at] = b[*at] & 0xf0 | (l.speed + 1);
            }
            if *level {
                b[*at] = b[*at] & 15 | steps(l) << 4;
            }
            if *color > 0 {
                b[*color..color + 3].copy_from_slice(&self.order(l.color));
            }
        }
        Ok(())
    }
    /// What it will hold. Its brightness has four steps.
    fn settled(&self, c: &Config) -> Config {
        let mut c = c.clone();
        if let Some(l) = &mut c.light {
            let known = EFFECTS.iter().find(|e| e.1 == l.effect);
            l.brightness = if known.is_some_and(|e| e.4) { steps(l) * 25 } else { 100 };
            if !known.is_some_and(|e| e.3) {
                l.speed = 1;
            }
            if known.is_none_or(|e| e.5 == 0) {
                l.color = [74, 164, 255];
            }
        }
        c
    }
    fn button(&self, i: usize) -> String {
        let last: &[&str] = if self.air { &["DPI +", "DPI -", "Profile"] } else { &["DPI"] };
        match ["Left", "Right", "Middle", "Back", "Forward"].iter().chain(last).nth(i) {
            Some(name) => format!("{name} button"),
            None if self.air => format!("Side button {}", i - 7),
            None => format!("Button {}", i + 1),
        }
    }
    fn stages(&self) -> Vec<u8> {
        // How the wireless one leaves a stage out is not proven.
        if self.dpi.is_none() { vec![] } else if self.air { vec![5] } else { (1..=SLOTS as u8).collect() }
    }

    fn device(&self, id: String, revision: u16) -> Device {
        let known = self.dpi.is_some();
        let lit = known && self.leds != Dark && !self.air;
        let capabilities = [
            ("dpi", known), ("polling", known && !self.air), ("lighting", lit), ("brightness", lit), ("speed", lit),
            ("buttons", known && self.buttons > 0), ("battery", self.air),
        ];
        Device {
            id, model: self.name.into(), kind: "mouse", connection: if self.receiver { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"),
            battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(),
            limits: Limits {
                dpi: self.dpi.unwrap_or_default(), stages: self.stages(), rates: if known && !self.air { RATES.into() } else { vec![] },
                effects: if lit { EFFECTS.iter().map(|e| e.1.into()).collect() } else { vec![] },
                buttons: if known { (0..self.buttons).map(|i| self.button(i)).collect() } else { vec![] },
                actions: if known && self.buttons > 0 { choices() } else { vec![] },
                ..Default::default()
            },
            profiles: 1, rules: Rules::default(), error: None,
        }
    }
}

const CLICKS: [&str; 5] = ["Left click", "Right click", "Middle click", "Back", "Forward"];
/// One bit each, from the lowest.
const MEDIA: [(u32, &str); 6] =
    [(0x08_0000, "Play / pause"), (0x10_0000, "Mute"), (0x40_0000, "Volume up"), (0x80_0000, "Volume down"), (0x01_0000, "Next track"), (0x02_0000, "Previous track")];
const OWN: [([u8; 4], &str); 6] = [
    ([0x12, 1, 0, 0], "Scroll up"), ([0x12, 0xff, 0, 0], "Scroll down"), ([0x41, 1, 0, 0], "DPI up"), ([0x41, 2, 0, 0], "DPI down"),
    ([0x41, 0, 0, 0], "DPI switch"), ([0x50, 1, 0, 0], "Nothing"),
];

fn does(b: [u8; 4]) -> String {
    let known = match b {
        [0x11, v, 0, 0] if v.is_power_of_two() => CLICKS.get(v.trailing_zeros() as usize).map(|n| n.to_string()),
        [0x21, held, key @ 4..=255, 0] => Some(via::name(u16::from_be_bytes([held, key]), 0)),
        [0x22, x, y, z] => MEDIA.iter().find(|m| m.0 == u32::from_be_bytes([0, x, y, z])).map(|m| m.1.into()),
        _ => OWN.iter().find(|o| o.0 == b).map(|o| o.1.into()),
    };
    known.filter(|n| code(n) == Some(b)).unwrap_or_else(|| format!("Other {:08X}", u32::from_be_bytes(b)))
}
fn code(name: &str) -> Option<[u8; 4]> {
    if let Some(i) = CLICKS.iter().position(|c| *c == name) {
        return Some([0x11, 1 << i, 0, 0]);
    }
    if let Some(o) = OWN.iter().find(|o| o.1 == name) {
        return Some(o.0);
    }
    if let Some(m) = MEDIA.iter().find(|m| m.1 == name) {
        let [_, x, y, z] = m.0.to_be_bytes();
        return Some([0x22, x, y, z]);
    }
    if let Some(n) = name.strip_prefix("Other ").and_then(|n| u32::from_str_radix(n, 16).ok()) {
        return Some(n.to_be_bytes());
    }
    match via::code(name, 0)?.to_be_bytes() {
        // Only the keys on the left can be held along.
        [held @ 0..=15, key @ (4..=0xa4 | 0xe0..=0xe7)] => Some([0x21, held, key, 0]),
        _ => None,
    }
}
fn choices() -> Vec<(&'static str, Vec<String>)> {
    let own = |some: std::ops::Range<usize>| OWN[some].iter().map(|o| o.1.to_string());
    let mut all = vec![
        ("", own(5..6).collect()), ("Mouse", CLICKS.map(String::from).into_iter().chain(own(0..5)).collect()),
        ("Media", MEDIA.map(|m| m.1.to_string()).into()),
    ];
    all.extend(via::typed().into_iter().map(|(title, names)| (title, names.into_iter().filter(|n| code(n).is_some()).collect())));
    all.retain(|(_, names): &(_, Vec<_>)| !names.is_empty());
    all
}

type Known = HashMap<CString, Arc<Model>>;
static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

fn ours(d: &DeviceInfo) -> bool {
    VENDORS.contains(&d.vendor_id()) && d.usage_page() == 0xff00 && (WIRELESS.contains(&d.product_id()) || MODELS.iter().any(|m| m.0 == d.product_id()))
}
/// The part for the commands, and the one for the blocks with its report.
fn parts<'a>(api: &'a HidApi, d: &DeviceInfo) -> Option<(Option<&'a DeviceInfo>, u8)> {
    let air = WIRELESS.contains(&d.product_id());
    let (has, long) = (reports(d), if air { &[8][..] } else { &[4, 6] });
    // The long one is asked first, as it can only be right in one of them.
    let find = |of: &[u8]| -> Option<u8> { long.iter().rev().copied().find(|r| of.contains(r)) };
    if !has.contains(&COMMAND) {
        return None;
    }
    if let Some(report) = find(&has) {
        return Some((None, report));
    }
    let mine = family(d);
    let others = api.device_list().filter(|o| ours(o) && o.product_id() == d.product_id() && family(o) == mine);
    others.into_iter().find_map(|o| find(&reports(o)).map(|report| (Some(o), report)))
}
fn pipe(api: &HidApi, d: &DeviceInfo) -> Result<(Pipe, u8)> {
    let (long, report) = parts(api, d).ok_or(OFFLINE)?;
    let open = |d: &DeviceInfo| d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.");
    Ok((Pipe { short: open(d)?, long: long.map(open).transpose()? }, report))
}
fn open(t: &Target) -> Result<Link<Pipe>> {
    let model = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| ours(d) && d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    Ok(Link { wire: pipe(&api, d)?.0, model })
}

impl Provider for SinoWealth {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found = vec![];
        for d in api.device_list().filter(|d| ours(d)) {
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let Ok((pipe, report)) = pipe(api, d) else { continue };
                    let Ok(link) = Link::know(pipe, d.product_id(), report) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            let id = named("sinowealth", d);
            found.push(Target {
                device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: model.report,
                receiver: model.receiver.then(|| d.path().into()), provider: self,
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
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if link.read()? != link.model.settled(new) {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        firmware: &'static str,
        blocks: RefCell<HashMap<u8, Vec<u8>>>,
        asked: RefCell<u8>,
        /// Hands over more than there is, as Windows may.
        padded: bool,
        awake: bool,
    }
    impl Wire for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            assert_ne!(b[1], UPDATE);
            if b[0] == COMMAND {
                *self.asked.borrow_mut() = b[1];
                return Ok(());
            }
            let mut blocks = self.blocks.borrow_mut();
            let kept = blocks.get_mut(&b[1]).unwrap();
            // Without the right length it takes nothing.
            if b.len() == REPORT && b[3] as usize == kept.len() - 8 {
                let size = kept.len();
                kept.copy_from_slice(&b[..size]);
                kept[3] = 0;
            }
            Ok(())
        }
        fn get(&self, report: u8) -> Result<Vec<u8>> {
            let asked = *self.asked.borrow();
            if report == COMMAND {
                let mut b = vec![COMMAND, asked];
                b.extend(match asked { FIRMWARE => self.firmware.as_bytes().to_vec(), LINK => vec![self.awake as u8; 4], _ => vec![0x11, 63, 0, 0] });
                b.resize(if self.padded { REPORT } else { 6 }, 0);
                return Ok(b);
            }
            let mut b = self.blocks.borrow()[&asked].clone();
            if self.padded {
                b.resize(REPORT, 0);
            }
            Ok(b)
        }
    }
    fn fake(product: u16, firmware: &'static str, sensor: u8, padded: bool) -> Fake {
        let air = WIRELESS.contains(&product);
        let (report, kind) = (if air { 8 } else { 4 }, if product == 0x002f { 0x21 } else { 0x11 });
        let mut config = vec![0x33; if air { 154 } else { 131 }];
        config[..4].copy_from_slice(&[report, kind, 0, 0]);
        config[SENSOR..SPEEDS].copy_from_slice(&if air { [sensor, 4, 0x25, 0] } else { [sensor, 4, 0x24, 0xf0] });
        let speeds: Vec<u8> = if air { [15u16, 19, 31, 63, 519].iter().flat_map(|v| v.to_le_bytes()).collect() } else { vec![3, 7, 15, 31, 0, 0, 0, 0] };
        config[SPEEDS..][..speeds.len()].copy_from_slice(&speeds);
        config[EFFECT] = 1;
        let mut buttons = vec![0; 88];
        buttons[..4].copy_from_slice(&[report, kind + 1, 0, 0]);
        for (i, b) in [[0x11, 1, 0, 0], [0x11, 2, 0, 0], [0x11, 4, 0, 0], [0x11, 8, 0, 0], [0x11, 16, 0, 0], [0x41, 0, 0, 0], [0x70, 1, 1, 1]].iter().enumerate() {
            buttons[BUTTONS + 4 * i..][..4].copy_from_slice(b);
        }
        Fake { firmware, blocks: HashMap::from([(kind, config), (kind + 1, buttons)]).into(), asked: 0.into(), padded, awake: true }
    }

    #[test]
    fn it_keeps_what_it_is_told_and_nothing_else_changes() {
        for (product, firmware, sensor, padded) in [
            (0x0036, "V103", 6, false), (0x0036, "V103", 6, true), (0x0033, "V102", 15, false), (0x0027, "3106", 15, true), (0x0051, "2642", 14, false),
            (0x0029, "ABCD", 8, false), (0x0027, "V161", 6, false), (0x002f, "2911", M811, false), (0x002e, "2911", M811, true),
        ] {
            let link = Link::know(fake(product, firmware, sensor, padded), product, if WIRELESS.contains(&product) { 8 } else { 4 }).unwrap();
            let m = link.model.clone();
            let before = link.wire.blocks.borrow().clone();
            let old = link.read().unwrap();
            let device = m.device("x".into(), 0);
            assert_eq!(old.mouse.as_ref().unwrap().active, 2, "{firmware}");
            assert_eq!(old.light.is_some(), device.capabilities.contains(&"lighting"));
            link.apply(&old, &old).unwrap();
            assert_eq!(before, *link.wire.blocks.borrow(), "nothing to do");

            let mut new = old.clone();
            let mouse = new.mouse.as_mut().unwrap();
            mouse.dpi[1] = device.limits.dpi[1];
            mouse.active = 3;
            if !m.air {
                mouse.dpi.extend([1200, 1600]);
                mouse.polling = 500;
            }
            new.bindings.insert(m.button(3), "Ctrl+C".into());
            new.bindings.insert(m.button(4), "Volume up".into());
            link.apply(&old, &new).unwrap();
            assert_eq!(link.read().unwrap(), new, "{firmware}");
            for effect in &device.limits.effects {
                let last = link.read().unwrap();
                new.light = Some(Light { effect: effect.clone(), color: [1, 2, 3], speed: 2, brightness: 60, keys: vec![] });
                link.apply(&last, &new).unwrap();
                assert_eq!(link.read().unwrap(), m.settled(&new), "{firmware} {effect}");
            }
            // The way back leaves it as it was, but for what other effects remember.
            let now = link.read().unwrap();
            link.apply(&now, &Config { light: now.light.clone(), ..old.clone() }).unwrap();
            let after = link.wire.blocks.borrow();
            for (kind, b) in before.iter() {
                for (i, v) in b.iter().enumerate().filter(|(i, _)| kind & 1 == 0 || *i < EFFECT && !(SPEEDS..SPEEDS + 16).contains(i) || *i > 128) {
                    assert_eq!(after[kind][i], *v, "{firmware} {kind:x} {i}");
                }
            }
        }
    }

    #[test]
    fn two_axes_and_colours_in_their_order() {
        let link = Link::know(fake(0x0036, "V103", 6, false), 0x0036, 4).unwrap();
        link.wire.blocks.borrow_mut().get_mut(&0x11).unwrap()[RATE] = 0x84;
        let speeds: Vec<u8> = (0..8).flat_map(|i| [i * 2 + 1, i * 2 + 2]).collect();
        link.wire.blocks.borrow_mut().get_mut(&0x11).unwrap()[SPEEDS..SPEEDS + 16].copy_from_slice(&speeds);
        let old = link.read().unwrap();
        assert_eq!(old.mouse.as_ref().unwrap().dpi, [200, 400, 600, 800]);
        let mut new = old.clone();
        new.mouse.as_mut().unwrap().dpi[0] = 1000;
        new.light = Some(Light { effect: "Static".into(), color: [1, 2, 3], speed: 1, brightness: 100, keys: vec![] });
        link.apply(&old, &new).unwrap();
        let b = link.wire.blocks.borrow()[&0x11].clone();
        assert_eq!((&b[SPEEDS..SPEEDS + 4], b[RATE], &b[57..60]), (&[9, 9, 3, 4][..], 0x84, &[1, 3, 2][..]));
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let link = Link::know(fake(0x0036, "V103", 6, false), 0x0036, 4).unwrap();
        let old = link.read().unwrap();
        let before = link.wire.blocks.borrow().clone();
        let with = |change: &dyn Fn(&mut Mouse)| {
            let mut c = old.clone();
            change(c.mouse.as_mut().unwrap());
            c
        };
        let light = |effect: &str, speed, brightness| Config { light: Some(Light { effect: effect.into(), color: [0; 3], speed, brightness, keys: vec![] }), ..old.clone() };
        let bound = |name: &str, to: &str| {
            let mut c = old.clone();
            c.bindings.insert(name.into(), to.into());
            c
        };
        for wrong in [
            with(&|m| m.dpi[0] = 50), with(&|m| m.dpi[0] = 12_100), with(&|m| m.dpi[0] = 850), with(&|m| m.dpi.clear()), with(&|m| m.dpi = vec![800; 9]),
            with(&|m| m.active = 5), with(&|m| m.active = 0), with(&|m| m.polling = 8000), with(&|m| m.lift = 1), light("Party", 1, 100), light("Static", 3, 100),
            light("Static", 1, 101), bound("Left button", "Nothing"), bound("Back button", "Fire everything"), bound("Button 9", "Back"),
            Config { sleep: 3, ..old.clone() }, Config { profile: 1, ..old.clone() },
        ] {
            assert!(link.apply(&old, &wrong).is_err(), "{wrong:?}");
        }
        assert_eq!(before, *link.wire.blocks.borrow());
        // The left click may move to another button.
        let mut moved = bound("Left button", "Right click");
        moved.bindings.insert("Right button".into(), "Left click".into());
        assert!(link.apply(&old, &moved).is_ok());
    }

    #[test]
    fn unknown_sleeping_and_broken_ones() {
        // An unknown sensor, and a wireless one that is not known: nothing can be set.
        let odd = Link::know(fake(0x0027, "9999", 0x77, false), 0x0027, 4).unwrap();
        assert!(odd.read().is_err() && odd.model.device("x".into(), 0).capabilities.is_empty());
        let other = Link::know(fake(0x002f, "2945", 0x13, false), 0x002f, 8).unwrap();
        assert_eq!((other.model.device("x".into(), 0).capabilities, other.battery()), (vec!["battery"], Ok((Some(63), false))));
        let mut asleep = fake(0x002f, "2911", M811, false);
        asleep.awake = false;
        assert_eq!(Link::know(asleep, 0x002f, 8).err().unwrap(), OFFLINE);
        let broken = fake(0x0036, "V103", 6, false);
        broken.blocks.borrow_mut().get_mut(&0x11).unwrap()[1] = 0x12;
        assert_eq!(Link::know(broken, 0x0036, 4).err().unwrap(), STRANGE);
    }

    #[test]
    fn names_lead_back_to_what_they_mean() {
        for (_, names) in choices() {
            assert!(!names.is_empty());
            for n in names {
                assert_eq!(does(code(&n).unwrap()), n);
            }
        }
        assert_eq!(does([0x70, 1, 1, 1]), "Other 70010101");
        assert_eq!(code("Other 70010101"), Some([0x70, 1, 1, 1]));
        assert_eq!(does([0x21, 1, 6, 0]), "Ctrl+C");
    }
}
