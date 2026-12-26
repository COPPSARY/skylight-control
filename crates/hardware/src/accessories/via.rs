//! Every keyboard whose firmware talks VIA, which most made with QMK and Vial do. The messages are
//! those of QMK's via.c. Names, key positions and effects come from the device library, which was
//! made from the definitions of VIA. A keyboard that is not in it still gets its light.
mod vial;
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Via;
const SIZE: usize = 32;
const INVALID: &str = "This keyboard cannot do that.";
const SILENT: &str = "It does not answer. Close other programs that set it up and try again.";
const UNKNOWN: u8 = 0xff;
/// The layer keys moved to where they are now with this version.
const MOVED: u16 = 11;

/// Where a key is, in eighths of one, and its place in the wiring.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key { place: [u16; 4], row: u8, column: u8 }
#[derive(Clone, Debug, PartialEq)]
struct Board {
    name: Option<String>,
    rows: u8,
    columns: u8,
    keys: Vec<Key>,
    /// Lists of effects for light per key, light below, and either of them in older firmware.
    effects: [Option<Vec<(u8, String)>>; 3],
}
struct Library(String);
impl Library {
    fn open() -> Self {
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(include_bytes!("../../data/via.z"));
        Self(raw.ok().and_then(|r| String::from_utf8(r).ok()).unwrap_or_default())
    }
    fn effects(&self, i: usize) -> Option<Vec<(u8, String)>> {
        let names = self.0.lines().nth(i)?.strip_prefix('@')?.split('|').enumerate();
        Some(names.map(|(i, n)| match n.split_once('=') {
            Some((v, n)) => (v.parse().unwrap_or(i as u8), n.into()),
            None => (i as u8, n.into()),
        }).collect())
    }
    fn board(&self, line: &str) -> Option<Board> {
        let mut cells = line.split('\t').skip(1);
        let name = cells.next()?;
        let lists = [cells.next()?, cells.next()?, cells.next()?];
        let (rows, columns) = cells.next()?.split_once(',')?;
        let keys = cells.next()?.split(';').filter_map(|k| {
            let n: Vec<u16> = k.split(',').filter_map(|n| n.parse().ok()).collect();
            let [x, y, w, h, row, column] = n.try_into().ok()?;
            Some(Key { place: [x, y, w, h], row: row as u8, column: column as u8 })
        });
        Some(Board {
            name: Some(name.into()), rows: rows.parse().ok()?, columns: columns.parse().ok()?, keys: keys.collect(),
            effects: lists.map(|l| self.effects(l.parse().ok()?)),
        })
    }
    fn find(&self, vendor: u16, product: u16) -> Option<Board> {
        let id = format!("{vendor:04x}{product:04x}\t");
        self.board(self.0.lines().find(|l| l.starts_with(&id))?)
    }
}

/// How it wants to be asked about its light.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// 1 is a plain light, 2 below the keys, 3 one per key, 5 the same in one colour.
    Channel(u8),
    Older,
    OlderPlain,
    /// All in one message, and how bright it may get.
    Vial(u8),
}
#[derive(Clone, Copy)]
enum What { Brightness, Effect, Speed, Colour }
impl Way {
    fn ask(self, command: u8, what: What) -> Vec<u8> {
        match self {
            Self::Channel(c) => vec![command, c, 1 + what as u8],
            Self::Older => vec![command, 0x80 + what as u8],
            Self::OlderPlain => vec![command, 9 + what as u8],
            Self::Vial(_) => vec![command, 0x41],
        }
    }
    fn save(self) -> Vec<u8> {
        match self {
            Self::Channel(c) => vec![9, c],
            _ => vec![9],
        }
    }
    fn coloured(self) -> bool {
        matches!(self, Self::Channel(2 | 3) | Self::Older | Self::Vial(_))
    }
    fn speedy(self) -> bool {
        matches!(self, Self::Channel(3 | 5) | Self::Vial(_))
    }
}

/// What is known about one that is connected.
#[derive(Debug)]
struct Known {
    board: Board,
    /// Which numbers its keys have.
    version: u16,
    layers: u8,
    way: Option<Way>,
    effects: Vec<(u8, String)>,
    vial: bool,
}
static KNOWN: LazyLock<Mutex<HashMap<CString, Arc<Known>>>> = LazyLock::new(Mutex::default);

trait Wire {
    fn put(&self, b: &[u8; SIZE]) -> Result<()>;
    /// None when nothing came.
    fn get(&self) -> Result<Option<[u8; SIZE]>>;
}
impl Wire for HidDevice {
    fn put(&self, b: &[u8; SIZE]) -> Result<()> {
        let mut out = [0; SIZE + 1];
        out[1..].copy_from_slice(b);
        self.write(&out).map(drop).map_err(|_| OFFLINE.into())
    }
    fn get(&self) -> Result<Option<[u8; SIZE]>> {
        let mut b = [0; SIZE];
        let n = self.read_timeout(&mut b, 300).map_err(|_| OFFLINE)?;
        Ok((n == SIZE).then_some(b))
    }
}

/// None when the firmware does not know the question.
fn ask<W: Wire>(wire: &W, question: &[u8]) -> Result<Option<[u8; SIZE]>> {
    ask_by(wire, question, question.len())
}
/// The answer repeats only the first few of the question.
fn ask_by<W: Wire>(wire: &W, question: &[u8], first: usize) -> Result<Option<[u8; SIZE]>> {
    // What it leaves as it was, it did not answer.
    let mut b = [0xee; SIZE];
    b[..question.len()].copy_from_slice(question);
    wire.put(&b)?;
    for _ in 0..8 {
        let Some(a) = wire.get()? else { break };
        // It may also tell other things by itself in between.
        let same = a[1..first] == question[1..first];
        if a[0] == question[0] && (same || question.len() == 1) {
            return Ok(Some(a));
        }
        if a[0] == UNKNOWN && same {
            return Ok(None);
        }
    }
    Err(SILENT.into())
}
fn tell<W: Wire>(wire: &W, message: &[u8]) -> Result<()> {
    ask(wire, message)?.map(drop).ok_or_else(|| INVALID.into())
}
/// Asks for a light value. None when there is no such light.
fn value<W: Wire>(wire: &W, way: Way, what: What) -> Result<Option<[u8; 2]>> {
    let question = way.ask(8, what);
    let at = question.len();
    Ok(ask(wire, &question)?.map(|a| [a[at], a[at + 1]]).filter(|v| *v != [0xee; 2]))
}

fn know<W: Wire>(wire: &W, board: Option<Board>, generic: impl Fn(usize) -> Option<Vec<(u8, String)>>) -> Result<Known> {
    let a = ask(wire, &[1])?.ok_or(INVALID)?;
    let version = u16::from_be_bytes([a[1], a[2]]);
    // Anything else on this interface is not VIA.
    if !(7..=99).contains(&version) {
        return Err(INVALID.into());
    }
    // Vial always says that it is this one.
    let told = if version == 9 { vial::ask_all(wire).unwrap_or_default() } else { None };
    let vial = told.is_some();
    let (board, codes, lamp) = match told {
        Some(t) => (Some(t.board), t.version, t.light),
        None => (board, version, None),
    };
    let mut board = board.unwrap_or(Board { name: None, rows: 0, columns: 0, keys: vec![], effects: [const { None }; 3] });
    let layers = if version < 8 { 4 } else { ask(wire, &[0x11])?.map_or(0, |a| a[1]) };
    // Where a key is has to fit into its message.
    let size = layers as usize * board.rows as usize * board.columns as usize * 2;
    let layers = if board.keys.is_empty() || layers > 32 || size > 0xffff { 0 } else { layers };
    if let Some((most, effects)) = lamp {
        return Ok(Known { board, version: codes, layers, way: Some(Way::Vial(most)), effects, vial });
    }
    let ways: &[Way] = if version < 11 {
        &[Way::Older, Way::OlderPlain]
    } else {
        &[Way::Channel(3), Way::Channel(2), Way::Channel(5), Way::Channel(1)]
    };
    let mut way = None;
    for w in ways {
        if value(wire, *w, What::Brightness)?.is_some() && value(wire, *w, What::Effect)?.is_some() {
            way = Some(*w);
            break;
        }
    }
    let plain = || vec![(0, "Off".to_string()), (1, "Static".to_string())];
    let [per_key, below, older] = std::mem::take(&mut board.effects);
    let effects = match way {
        None => vec![],
        Some(Way::Channel(3)) => per_key.or_else(|| generic(if version < 13 { 0 } else { 1 })).unwrap_or_else(plain),
        Some(Way::Channel(2)) => below.or_else(|| generic(2)).unwrap_or_else(plain),
        Some(Way::Older) => older.or_else(|| generic(2)).unwrap_or_else(plain),
        Some(Way::Channel(1) | Way::OlderPlain) => vec![(0, "Static".into()), (1, "Breathing".into())],
        Some(_) => plain(),
    };
    Ok(Known { board, version: codes, layers, way, effects, vial })
}

// ---------- What a key does ----------

const LAST: [&str; 5] = ["Letters", "Numbers", "Keys", "Media", "Layers"];
const NAMED: [(u16, &str); 87] = [
    (0x28, "Enter"), (0x29, "Esc"), (0x2a, "Bksp"), (0x2b, "Tab"), (0x2c, "Space"), (0x2d, "-"), (0x2e, "="), (0x2f, "["), (0x30, "]"),
    (0x31, "\\"), (0x32, "#"), (0x33, ";"), (0x34, "'"), (0x35, "`"), (0x36, ","), (0x37, "."), (0x38, "/"), (0x39, "Caps"),
    (0x3a, "F1"), (0x3b, "F2"), (0x3c, "F3"), (0x3d, "F4"), (0x3e, "F5"), (0x3f, "F6"), (0x40, "F7"), (0x41, "F8"), (0x42, "F9"),
    (0x43, "F10"), (0x44, "F11"), (0x45, "F12"), (0x46, "PrtSc"), (0x47, "ScrLk"), (0x48, "Pause"), (0x49, "Ins"), (0x4a, "Home"),
    (0x4b, "PgUp"), (0x4c, "Del"), (0x4d, "End"), (0x4e, "PgDn"), (0x4f, "\u{2192}"), (0x50, "\u{2190}"), (0x51, "\u{2193}"), (0x52, "\u{2191}"),
    (0x53, "NumLk"), (0x54, "Num /"), (0x55, "Num *"), (0x56, "Num -"), (0x57, "Num +"), (0x58, "Num Enter"), (0x59, "Num 1"), (0x5a, "Num 2"),
    (0x5b, "Num 3"), (0x5c, "Num 4"), (0x5d, "Num 5"), (0x5e, "Num 6"), (0x5f, "Num 7"), (0x60, "Num 8"), (0x61, "Num 9"), (0x62, "Num 0"),
    (0x63, "Num ."), (0x64, "< >"), (0x65, "Menu"), (0x68, "F13"), (0x69, "F14"), (0x6a, "F15"), (0x6b, "F16"), (0x6c, "F17"), (0x6d, "F18"),
    (0x6e, "F19"), (0x6f, "F20"), (0xa8, "Mute"), (0xa9, "Volume up"), (0xaa, "Volume down"), (0xab, "Next track"), (0xac, "Previous track"),
    (0xad, "Stop"), (0xae, "Play / pause"), (0xb2, "Calculator"), (0xbd, "Screen brighter"), (0xbe, "Screen darker"),
    (0xe0, "Ctrl"), (0xe1, "Shift"), (0xe2, "Alt"), (0xe3, "Win"), (0xe4, "RCtrl"), (0xe5, "RShift"), (0xe6, "RAlt"),
];
const NOTHING: &str = "Nothing";
const BELOW: &str = "Same as the layer below";
const HOLD: &str = "Hold for layer ";
const CTRL: &str = "Ctrl+";
fn hold(version: u16) -> u16 {
    if version < MOVED { 0x5100 } else { 0x5220 }
}
/// Its name, or its number when it is something that has none here.
pub(super) fn name(code: u16, version: u16) -> String {
    let layer = code.wrapping_sub(hold(version));
    match code {
        0 => NOTHING.into(),
        1 => BELOW.into(),
        0x04..=0x1d => ((b'A' + (code - 4) as u8) as char).into(),
        0x1e..=0x26 => (code - 0x1d).to_string(),
        0x27 => "0".into(),
        0xe7 => "RWin".into(),
        0x0104..=0x011d => format!("{CTRL}{}", name(code & 0xff, version)),
        _ if layer < 32 => format!("{HOLD}{}", layer + 1),
        _ => NAMED.iter().find(|n| n.0 == code).map_or_else(|| format!("0x{code:04X}"), |n| n.1.into()),
    }
}
pub(super) fn code(name: &str, version: u16) -> Option<u16> {
    let letter = |s: &str| s.bytes().next().filter(|b| s.len() == 1 && b.is_ascii_uppercase()).map(|b| (b - b'A') as u16 + 4);
    match name {
        NOTHING => return Some(0),
        BELOW => return Some(1),
        "0" => return Some(0x27),
        "RWin" => return Some(0xe7),
        _ => {}
    }
    if let Some(n) = NAMED.iter().find(|n| n.1 == name) {
        return Some(n.0);
    }
    if let Some(n) = name.strip_prefix(HOLD).and_then(|n| n.parse::<u16>().ok()) {
        return (1..=32).contains(&n).then(|| hold(version) + n - 1);
    }
    if let Some(c) = name.strip_prefix(CTRL) {
        return letter(c).map(|c| 0x0100 | c);
    }
    letter(name).or_else(|| name.parse::<u16>().ok().filter(|n| name.len() == 1 && *n > 0).map(|n| 0x1d + n))
}
/// What every keyboard can type, in groups.
pub(super) fn typed() -> Vec<(&'static str, Vec<String>)> {
    let names = |codes: &mut dyn Iterator<Item = u16>| codes.map(|c| name(c, 0)).collect();
    let keys = NAMED.iter().map(|n| n.0).filter(|c| !(0xa8..0xbf).contains(c));
    vec![
        (LAST[0], names(&mut (0x04..=0x1d))),
        (LAST[1], names(&mut (0x1e..=0x27))),
        (LAST[2], names(&mut keys.chain([0xe7]))),
        ("Shortcuts", ["C", "V", "X", "Z", "A", "S"].map(|c| format!("{CTRL}{c}")).into()),
    ]
}
fn choices(k: &Known) -> Vec<(&'static str, Vec<String>)> {
    let names = |codes: &mut dyn Iterator<Item = u16>| codes.map(|c| name(c, k.version)).collect();
    let mut all = vec![("", vec![NOTHING.to_string()])];
    all.extend(typed());
    all.insert(4, (LAST[3], names(&mut NAMED.iter().map(|n| n.0).filter(|c| (0xa8..0xbf).contains(c)))));
    if k.layers > 1 {
        all[0].1.push(BELOW.into());
        all.push((LAST[4], names(&mut (1..k.layers.min(16) as u16).map(|l| hold(k.version) + l))));
    }
    all
}

// ---------- Colours ----------

/// Hue and saturation, each over all of a byte.
fn shade([r, g, b]: Rgb) -> [u8; 2] {
    let [r, g, b] = [r, g, b].map(f32::from);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let span = most - least;
    if span == 0.0 {
        return [0, 0];
    }
    let sixth = if most == r { ((g - b) / span).rem_euclid(6.0) } else if most == g { (b - r) / span + 2.0 } else { (r - g) / span + 4.0 };
    [((sixth / 6.0 * 255.0).round() as i32 % 256) as u8, (span / most * 255.0).round() as u8]
}
fn colour([hue, full]: [u8; 2]) -> Rgb {
    let (h, s) = (hue as f32 / 255.0 * 6.0, full as f32 / 255.0);
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h).rem_euclid(6.0);
        ((1.0 - s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    })
}
const SPEEDS: [u8; 3] = [64, 128, 200];
fn part(v: u8) -> u8 {
    ((u16::from(v) * 100 + 127) / 255) as u8
}

struct Link<W> { wire: W, known: Arc<Known> }
fn link(t: &Target) -> Result<Link<HidDevice>> {
    let known = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    Ok(Link { wire: api.open_path(&t.path).map_err(|_| OFFLINE)?, known })
}
impl<W: Wire> Link<W> {
    fn light(&self, saved: Option<&Light>) -> Result<Option<Light>> {
        let Some(way) = self.known.way else { return Ok(None) };
        // The very one that was chosen, as long as it is still that one.
        let kept = |now| saved.map(|l| l.color).filter(|c| shade(*c) == now).unwrap_or_else(|| colour(now));
        let pace = |speed| match speed { 0..=95 => 0, 96..=163 => 1, _ => 2 };
        let called = |n: u16| self.known.effects.iter().find(|e| u16::from(e.0) == n).map_or_else(|| format!("Effect {n}"), |e| e.1.clone());
        if let Way::Vial(most) = way {
            let a = ask(&self.wire, &way.ask(8, What::Effect))?.ok_or(INVALID)?;
            let level = (u16::from(a[7]) * 100 + u16::from(most) / 2) / u16::from(most);
            return Ok(Some(Light {
                effect: called(u16::from_le_bytes([a[2], a[3]])), color: kept([a[5], a[6]]), speed: pace(a[4]), brightness: level.min(100) as u8, keys: vec![],
            }));
        }
        let get = |what| value(&self.wire, way, what)?.ok_or_else(|| INVALID.to_string());
        let effect = called(get(What::Effect)?[0].into());
        let color = if way.coloured() { kept(get(What::Colour)?) } else { [255; 3] };
        let speed = pace(if way.speedy() { get(What::Speed)?[0] } else { 128 });
        Ok(Some(Light { effect, color, speed, brightness: part(get(What::Brightness)?[0]), keys: vec![] }))
    }
    fn keys(&self) -> Result<BTreeMap<String, String>> {
        let (k, b) = (&self.known, &self.known.board);
        let size = k.layers as usize * b.rows as usize * b.columns as usize * 2;
        let mut all = Vec::with_capacity(size);
        while all.len() < size {
            let count = (size - all.len()).min(SIZE - 4);
            let [high, low] = (all.len() as u16).to_be_bytes();
            let a = ask(&self.wire, &[0x12, high, low, count as u8])?.ok_or(INVALID)?;
            all.extend_from_slice(&a[4..4 + count]);
        }
        let layer = b.rows as usize * b.columns as usize * 2;
        Ok((0..k.layers as usize).flat_map(|l| b.keys.iter().enumerate().map(move |(i, key)| (l, i, key))).map(|(l, i, key)| {
            let at = l * layer + (key.row as usize * b.columns as usize + key.column as usize) * 2;
            (format!("{l}.{i}"), name(u16::from_be_bytes([all[at], all[at + 1]]), k.version))
        }).collect())
    }
    fn read(&self, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        let light = self.light(saved.get(&0).and_then(|c| c.light.as_ref()))?;
        Ok(Config { light, bindings: self.keys()?, ..Default::default() })
    }
    fn verify(&self, new: &Config) -> Result<()> {
        let now = self.read(&BTreeMap::new())?;
        let light = match (&now.light, &new.light) {
            // Most limit how bright it gets, so what they tell is rounded.
            // While it is off they keep what they had.
            (Some(a), Some(b)) => a.effect == b.effect && a.speed == b.speed && (b.effect == "Off" || a.brightness.abs_diff(b.brightness) < 4),
            (a, b) => a == b,
        };
        if !light || now.bindings != new.bindings {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

fn commands(k: &Known, old: &Config, new: &Config) -> Result<Vec<Vec<u8>>> {
    let mut out = vec![];
    if new != &(Config { light: new.light.clone(), bindings: new.bindings.clone(), ..Default::default() }) {
        return Err(INVALID.into());
    }
    if old.light != new.light {
        let (Some(a), Some(b), Some(way)) = (&old.light, &new.light, k.way) else { return Err(INVALID.into()) };
        if !b.keys.is_empty() || b.brightness > 100 || b.speed > 2 || !way.speedy() && a.speed != b.speed {
            return Err(INVALID.into());
        }
        let mut set = |what, value: &[u8]| out.push([way.ask(7, what), value.to_vec()].concat());
        if let Way::Vial(most) = way {
            let effect = k.effects.iter().find(|e| e.1 == b.effect).ok_or(INVALID)?.0;
            let [hue, full] = shade(b.color);
            let level = (u16::from(b.brightness) * u16::from(most) + 50) / 100;
            set(What::Effect, &[effect, 0, SPEEDS[b.speed as usize], hue, full, level as u8]);
            out.push(way.save());
            return keymap(k, old, new, out);
        }
        if a.effect != b.effect {
            // Off and static are the same in all of them, whatever their list says.
            let fixed = [(0, "Off"), (1, "Static")].into_iter().find(|e| e.1 == b.effect && way.coloured()).map(|e| e.0);
            let listed = k.effects.iter().find(|e| e.1 == b.effect).map(|e| e.0);
            set(What::Effect, &[listed.or(fixed).ok_or(INVALID)?]);
        }
        if a.color != b.color {
            if !way.coloured() {
                return Err(INVALID.into());
            }
            set(What::Colour, &shade(b.color));
        }
        if a.speed != b.speed {
            set(What::Speed, &[SPEEDS[b.speed as usize]]);
        }
        if a.brightness != b.brightness {
            set(What::Brightness, &[((u16::from(b.brightness) * 255 + 50) / 100) as u8]);
        }
        out.push(way.save());
    }
    keymap(k, old, new, out)
}
fn keymap(k: &Known, old: &Config, new: &Config, mut out: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
    if !old.bindings.keys().eq(new.bindings.keys()) {
        return Err(INVALID.into());
    }
    for ((id, a), b) in old.bindings.iter().zip(new.bindings.values()).filter(|((_, a), b)| a != b) {
        let (layer, i) = id.split_once('.').ok_or(INVALID)?;
        let layer: u8 = layer.parse().ok().filter(|l| *l < k.layers).ok_or(INVALID)?;
        let key = i.parse::<usize>().ok().and_then(|i| k.board.keys.get(i)).ok_or(INVALID)?;
        // A copy may bring back something that has no name here, and only a number.
        let number = || b.strip_prefix("0x").and_then(|h| u16::from_str_radix(h, 16).ok());
        let new = code(b, k.version).or_else(number).ok_or_else(|| format!("{a} cannot become {b}."))?;
        // Vial would make it a key that does nothing, unless it is unlocked by hand.
        if k.vial && new == if k.version < MOVED { 0x5c00 } else { 0x7c00 } {
            return Err("Only Vial itself can bring back the key that restarts the keyboard.".into());
        }
        let [high, low] = new.to_be_bytes();
        out.push(vec![5, layer, key.row, key.column, high, low]);
    }
    Ok(out)
}

impl Known {
    fn device(&self, id: String, d: Option<&DeviceInfo>) -> Device {
        let told = || {
            let d = d?;
            let (maker, product) = (d.manufacturer_string().unwrap_or("").trim(), d.product_string()?.trim());
            let same = product.to_lowercase().starts_with(&maker.to_lowercase());
            Some(if same { product.into() } else { format!("{maker} {product}") })
        };
        let mut capabilities = vec![];
        let mut can = |what, does: bool| if does { capabilities.push(what) };
        can("lighting", self.way.is_some());
        can("sync", self.way.is_some_and(Way::coloured));
        can("plain", !self.way.is_some_and(Way::coloured));
        can("brightness", self.way.is_some());
        can("speed", self.way.is_some_and(Way::speedy));
        can("keymap", self.layers > 0);
        Device {
            id,
            model: self.board.name.clone().or_else(told).unwrap_or_else(|| "Keyboard".into()),
            kind: "keyboard",
            connection: "USB",
            revision: format!("{:04X}", d.map_or(0, |d| d.release_number())),
            battery: None,
            charging: false,
            capabilities,
            limits: Limits {
                effects: self.effects.iter().map(|e| e.1.clone()).collect(),
                tool: Some(if self.vial { ("vial", "Vial") } else { ("via", "VIA") }),
                layers: self.layers,
                keys: if self.layers > 0 { self.board.keys.iter().map(|k| k.place).collect() } else { vec![] },
                actions: if self.layers > 0 { choices(self) } else { vec![] },
                ..Default::default()
            },
            profiles: 1,
            rules: Rules::default(),
            error: None,
        }
    }
}

impl Provider for Via {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut library = None;
        let found: Vec<_> = api.device_list().filter(|d| d.usage_page() == 0xff60 && d.usage() == 0x61).collect();
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|d| d.path() == path.as_c_str()));
        found.into_iter().filter_map(|d| {
            let id = named("via", d);
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let known = match known {
                Some(k) => k,
                None => {
                    let lock = gate(&id);
                    let _guard = lock.lock().unwrap();
                    let library = library.get_or_insert_with(Library::open);
                    let wire = d.open_device(api).ok()?;
                    let k = Arc::new(know(&wire, library.find(d.vendor_id(), d.product_id()), |i| library.effects(i)).ok()?);
                    KNOWN.lock().unwrap().insert(d.path().into(), k.clone());
                    k
                }
            };
            Some(Target {
                physical: id.clone(), path: d.path().into(), report: 0, receiver: None, provider: self, device: known.device(id, Some(d)),
            })
        }).collect()
    }
    fn battery(&self, _: &Target) -> Result<(Option<u8>, bool)> {
        Err(INVALID.into())
    }
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config> {
        link(t)?.read(saved)
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = link(t)?;
        commands(&link.known, old, new)?.iter().try_for_each(|m| tell(&link.wire, m))
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        link(t)?.verify(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Does what via.c does.
    struct Fake { version: u16, lights: Vec<u8>, kept: RefCell<Kept>, vial: Option<Vial> }
    /// Its version, its description and how bright its light gets.
    struct Vial { version: u8, text: Vec<u8>, most: u8 }
    #[derive(Default)]
    struct Kept { keys: Vec<u8>, light: HashMap<(u8, u8), [u8; 2]>, out: Vec<[u8; SIZE]>, saved: bool, shine: [u8; 6], columns: usize, rows: usize }
    impl Wire for Fake {
        fn put(&self, b: &[u8; SIZE]) -> Result<()> {
            let mut k = self.kept.borrow_mut();
            let mut a = *b;
            let old = self.version < 11;
            if let (Some(v), 0xfe | 2 | 7 | 8) = (&self.vial, b[0]) {
                match b[..2] {
                    [0xfe, 0] => {
                        a = [0; SIZE];
                        a[0] = v.version;
                    }
                    [0xfe, 1] => a[..4].copy_from_slice(&(v.text.len() as u32).to_le_bytes()),
                    [0xfe, 2] => {
                        let part = v.text.chunks(SIZE).nth(u16::from_le_bytes([b[2], b[3]]) as usize).unwrap();
                        a[..part.len()].copy_from_slice(part);
                    }
                    [2, 2] => a[2..6].copy_from_slice(&[0, 0, 0, 1]),
                    [8, 0x40] => a[2..5].copy_from_slice(&[1, 0, v.most]),
                    [8, 0x41] => a[2..8].copy_from_slice(&k.shine),
                    [8, 0x42] => {
                        a[2..].fill(0xff);
                        let from = u16::from_le_bytes([b[2], b[3]]);
                        for (a, n) in a[2..].as_chunks_mut::<2>().0.iter_mut().zip((1..45u16).filter(|n| *n > from)) {
                            a.copy_from_slice(&n.to_le_bytes());
                        }
                    }
                    [7, 0x41] => {
                        // Nothing but its speed is kept while it is off.
                        let end = if b[2] == 0 { 5 } else { 8 };
                        k.shine[..end - 2].copy_from_slice(&b[2..end]);
                        k.shine[5] = k.shine[5].min(v.most);
                        k.saved = false;
                    }
                    _ => a[0] = UNKNOWN,
                }
                k.out = vec![a];
                return Ok(());
            }
            let (channel, id, at) = if old { (if b[1] < 0x80 { 1 } else { 2 }, if b[1] < 0x80 { b[1].wrapping_sub(8) } else { b[1] & 0x7f }, 2) } else { (b[1], b[2], 3) };
            match b[0] {
                0xfe | 2 => a[0] = UNKNOWN,
                1 => a[1..3].copy_from_slice(&self.version.to_be_bytes()),
                0x11 => a[1] = 4,
                7 | 8 if !self.lights.contains(&channel) => a[0] = UNKNOWN,
                7 => {
                    let mut v = [b[at], b[at + 1]];
                    // Some allow only a part of the brightness.
                    if (channel, id) == (3, 1) {
                        v[0] = (v[0] as u16 * 150 / 256) as u8;
                    }
                    k.light.insert((channel, id), v);
                    k.saved = false;
                }
                8 => {
                    let v = k.light.get(&(channel, id)).copied().unwrap_or([1, 0]);
                    a[at] = if (channel, id) == (3, 1) { (v[0] as u16 * 255 / 150) as u8 } else { v[0] };
                    if id == 4 || old && id == 3 {
                        a[at + 1] = v[1];
                    }
                }
                9 => k.saved = true,
                0x12 => {
                    let from = u16::from_be_bytes([b[1], b[2]]) as usize;
                    assert!(b[3] <= 28 && from + b[3] as usize <= k.keys.len());
                    a[4..4 + b[3] as usize].copy_from_slice(&k.keys[from..from + b[3] as usize]);
                }
                5 => {
                    assert!((b[2] as usize) < k.rows && (b[3] as usize) < k.columns);
                    let at = ((b[1] as usize * k.rows + b[2] as usize) * k.columns + b[3] as usize) * 2;
                    k.keys[at..at + 2].copy_from_slice(&b[4..6]);
                }
                c => panic!("never asked: {c:#x}"),
            }
            // It tells something by itself first.
            k.out = vec![a, [0x44; SIZE]];
            Ok(())
        }
        fn get(&self) -> Result<Option<[u8; SIZE]>> {
            Ok(self.kept.borrow_mut().out.pop())
        }
    }
    fn connect(library: &Library, board: Option<Board>, version: u16, lights: &[u8]) -> Link<Fake> {
        connect_as(library, board, version, lights, None)
    }
    fn connect_as(library: &Library, board: Option<Board>, version: u16, lights: &[u8], vial: Option<(Vial, usize, usize)>) -> Link<Fake> {
        let (rows, columns) = board.as_ref().map_or((0, 0), |b| (b.rows as usize, b.columns as usize));
        let (vial, rows, columns) = vial.map_or((None, rows, columns), |v| (Some(v.0), v.1, v.2));
        let keys = (0..4 * rows * columns).flat_map(|i| [0, 4 + (i % 200) as u8]).collect();
        let wire = Fake { version, vial, lights: lights.into(), kept: Kept { keys, rows, columns, ..Default::default() }.into() };
        let known = know(&wire, board, |i| library.effects(i)).unwrap();
        Link { wire, known: known.into() }
    }
    fn change(l: &Link<Fake>, old: &Config, new: &Config) {
        commands(&l.known, old, new).unwrap().iter().for_each(|m| tell(&l.wire, m).unwrap());
        l.verify(new).unwrap();
    }

    #[test]
    fn every_keyboard_takes_a_new_key_and_light() {
        let library = Library::open();
        let boards: Vec<_> = library.0.lines().filter(|l| !l.starts_with('@')).collect();
        assert!(boards.len() > 2000);
        std::thread::scope(|s| {
            for (n, some) in boards.chunks(boards.len() / 12 + 1).enumerate() {
                let library = &library;
                s.spawn(move || for (i, line) in some.iter().enumerate() {
                    let b = library.board(line).unwrap();
                    assert!(b.keys.iter().all(|k| k.row < b.rows && k.column < b.columns), "{line}");
                    let version = [9, 10, 11, 12, 13][(i + n) % 5];
                    works(connect(library, Some(b), version, [&[3][..], &[2, 1], &[1], &[2]][i % 4]));
                });
            }
        });
        assert_eq!(library.find(0x3434, 0x0100).unwrap().name.unwrap(), "Keychron Q1V1 ANSI");
        assert!(library.find(1, 2).is_none());
    }
    fn works(l: Link<Fake>) {
        let old = l.read(&BTreeMap::new()).unwrap();
        let mut new = old.clone();
        if let Some(b) = &mut new.light {
            let way = l.known.way.unwrap();
            b.effect = l.known.effects.last().unwrap().1.clone();
            b.brightness = 40;
            if way.coloured() {
                b.color = [0, 113, 227];
            }
            if way.speedy() {
                b.speed = 2;
            }
        }
        if let Some(last) = new.bindings.values_mut().last() {
            *last = "Volume up".into();
        }
        change(&l, &old, &new);
        assert_eq!(l.wire.kept.borrow().saved, new.light.is_some());
        let now = l.read(&BTreeMap::from([(0, new.clone())])).unwrap();
        assert_eq!(now.light.as_ref().map(|l| l.color), new.light.as_ref().map(|l| l.color));
        // What a copy brings back.
        change(&l, &now, &Config { light: now.light.clone(), ..old.clone() });
        let wrong = [
            Config { sleep: 1, ..old.clone() },
            Config { bindings: BTreeMap::from([("9.0".into(), "A".into())]), ..old.clone() },
            Config { light: old.light.clone().map(|l| Light { effect: "Party".into(), ..l }), sleep: 0, ..old.clone() },
        ];
        assert!(wrong.iter().filter(|w| **w != old).all(|w| commands(&l.known, &old, w).is_err()));
    }

    #[test]
    fn one_that_is_not_in_the_library_has_its_light() {
        let library = Library::open();
        let l = connect(&library, None, 12, &[3]);
        assert_eq!((l.known.way, l.known.layers, l.known.effects.len()), (Some(Way::Channel(3)), 0, 45));
        works(l);
        assert_eq!(connect(&library, None, 13, &[3]).known.effects.len(), 51);
        assert_eq!(connect(&library, None, 9, &[1]).known.way, Some(Way::OlderPlain));
        assert_eq!(connect(&library, None, 12, &[]).known.way, None);
    }

    #[test]
    fn one_with_vial_tells_everything_itself() {
        let library = Library::open();
        let one = |version| {
            let text = vial::tests::SMALL.to_vec();
            // Something else is in the library for it, and does not count.
            connect_as(&library, library.find(0x3434, 0x0100), 9, &[], Some((Vial { version, text, most: 150 }, 2, 4)))
        };
        for (version, layer) in [(4, 0x5101), (6, 0x5221)] {
            let l = one(version);
            let k = &l.known;
            assert_eq!((k.board.name.as_deref(), k.board.keys.len(), k.layers, k.way), (Some("Small Board"), 6, 4, Some(Way::Vial(150))));
            assert_eq!((k.effects.len(), k.effects.last().unwrap()), (44, &(44, "Pixel fractal".to_string())));
            assert_eq!(code("Hold for layer 2", k.version), Some(layer));
            assert_eq!(k.device("x".into(), None).limits.tool.unwrap().0, "vial");
            // It starts with the light off, and takes no colour like that.
            let old = l.read(&BTreeMap::new()).unwrap();
            assert_eq!(old.light.as_ref().unwrap().effect, "Off");
            let mut on = old.clone();
            on.light = Some(Light { effect: "Static".into(), color: [0, 113, 227], speed: 1, brightness: 100, keys: vec![] });
            change(&l, &old, &on);
            assert_eq!(l.wire.kept.borrow().shine[5], 150);
            assert_eq!(l.read(&BTreeMap::from([(0, on.clone())])).unwrap(), on);
            let mut off = on.clone();
            off.light = Some(Light { effect: "Off".into(), brightness: 30, ..on.light.clone().unwrap() });
            change(&l, &on, &off);
            let restart = Config { bindings: BTreeMap::from_iter(old.bindings.keys().map(|id| (id.clone(), if version < 6 { "0x5C00" } else { "0x7C00" }.into()))), ..on.clone() };
            assert!(commands(k, &on, &restart).is_err());
            works(one(version));
        }
    }

    /// VIAL names a folder with descriptions, each packed the way the firmware has it.
    #[test]
    #[ignore = "needs a folder with descriptions"]
    fn every_vial_keyboard_works() {
        let library = Library::open();
        let files: Vec<_> = std::fs::read_dir(std::env::var("VIAL").unwrap()).unwrap().map(|f| f.unwrap().path()).collect();
        let bare = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for some in files.chunks(files.len() / 12 + 1) {
                let (library, bare) = (&library, &bare);
                s.spawn(move || for f in some {
                    let text = std::fs::read(f).unwrap();
                    let [rows, columns] = ["rows", "cols"].map(|of| vial::unpack(&text).unwrap()["matrix"][of].as_u64().unwrap() as usize);
                    let l = connect_as(library, None, 9, &[2], Some((Vial { version: 6, text, most: 200 }, rows, columns)));
                    assert!(l.known.vial, "{f:?}");
                    if l.known.board.keys.is_empty() {
                        println!("no keys: {f:?}");
                        bare.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    works(l);
                });
            }
        });
        println!("{} keyboards, {bare:?} without keys", files.len());
    }

    #[test]
    fn names_and_codes_belong_together() {
        for version in [9, 12] {
            let k = Known { board: Board { name: None, rows: 1, columns: 1, keys: vec![], effects: [const { None }; 3] }, version, layers: 4, way: None, effects: vec![], vial: false };
            for (group, all) in choices(&k) {
                assert!(!all.is_empty());
                for n in all {
                    let c = code(&n, version).unwrap_or_else(|| panic!("{group} {n}"));
                    assert_eq!(name(c, version), n);
                }
            }
        }
        assert_eq!((code("Hold for layer 2", 10), code("Hold for layer 2", 12)), (Some(0x5101), Some(0x5221)));
        assert_eq!((name(0x7e40, 12).as_str(), code("Hold for layer 99", 12), code("AB", 12)), ("0x7E40", None, None));
    }

    #[test]
    fn colours_survive() {
        for c in [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255], [255; 3], [255, 128, 0]] {
            let back = colour(shade(c));
            assert!(c.iter().zip(back).all(|(a, b)| a.abs_diff(b) < 5), "{c:?} {back:?}");
        }
    }
}
