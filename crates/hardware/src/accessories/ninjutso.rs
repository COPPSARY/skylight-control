//! Ninjutso mice: Sora V3, TEN and TEN AIR, which are asked for one value after the other, and the
//! older Sora V2, which tells all it holds at once and is told one by one.
//!
//! The facts come from the notes of OpenMouse and from ninjutso-rs (GPL-3.0), the latter tried on a
//! real TEN.
use super::*;
use compx::{Names, SWITCH};
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct Ninjutso;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const PIXART: u16 = 0x093a;
const NORDIC: u16 = 0x1915;
/// Their receivers. The mice behind them have a number of their own.
const RECEIVERS: [(u16, u16); 5] = [(PIXART, 0xeb01), (PIXART, 0xeb02), (NORDIC, 0xae1c), (NORDIC, 0xae8c), (NORDIC, 0xae8a)];
const MICE: [(u16, u16, &str); 9] = [
    (PIXART, 0xe010, "Ninjutso Sora V3"), (PIXART, 0xe020, "Ninjutso TEN"), (PIXART, 0xea01, "Ninjutso TEN"), (NORDIC, 0xae11, V2), (NORDIC, 0xae12, V2), (NORDIC, 0xae13, V2),
    (NORDIC, 0xae14, V2), (NORDIC, 0xae15, V2), (NORDIC, 0xae16, V2),
];
const V2: &str = "Ninjutso Sora V2";
const RATES: [u16; 4] = [1000, 2000, 4000, 8000];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    Lift,
    Motion,
    Mode,
    Hyper,
    Slam,
    Optics,
    Sleep,
}
use What::*;
/// What it is called, how to ask for it, and for the older one where it stands and how to change it.
#[derive(Debug, PartialEq)]
struct Extra { what: What, id: &'static str, name: &'static str, note: &'static str, ask: u8, old: Option<(usize, u8)> }
const EXTRAS: [Extra; 7] = [
    Extra { what: Lift, id: "lift", name: "Lift-off distance", note: "How high it can be lifted and still move the pointer.", ask: 8, old: Some((22, 11)) },
    Extra { what: Motion, id: "motion", name: "Motion sync", note: "Reads the sensor in step with the reports.", ask: 14, old: Some((23, 6)) },
    Extra { what: Mode, id: "mode", name: "Sensor mode", note: "Faster ones use more battery.", ask: 12, old: Some((21, 23)) },
    Extra { what: Hyper, id: "hyper", name: "HyperClick", note: "", ask: 23, old: None },
    Extra { what: Slam, id: "slam", name: "Slam-Click filter", note: "Ignores clicks that come from setting it down.", ask: 42, old: Some((25, 36)) },
    Extra { what: Optics, id: "optics", name: "Optical engine", note: "", ask: 50, old: None },
    Extra { what: Sleep, id: "sleep", name: "Sleeps after", note: "", ask: 25, old: None },
];
const LEVELS: Names = &[(0, "Low"), (1, "Medium"), (2, "High")];
const MODES: Names = &[(0, "High speed"), (1, "Competitive"), (2, "Ultra")];
/// The older one counts from one.
const MODES_V2: Names = &[(1, "High speed"), (2, "Competitive")];
const OPTICS: Names = &[(0, "Standard"), (1, "Burst")];
const NAP: [i32; 3] = [1, 15, 1];

/// The light of the receiver: how to ask for each part of it.
const LIT: u8 = 38;
const EFFECT: u8 = 32;
const COLOR: u8 = 34;
const SPEED: u8 = 40;
const BRIGHT: u8 = 48;
const EFFECTS: [&str; 4] = ["Off", "Static", "Cycle", "Wave"];
/// Less is faster, out of 20.
const SPEEDS: [u8; 3] = [16, 10, 4];
#[derive(Clone, Debug, PartialEq)]
struct Lamp { lit: u8, effect: u8, color: Rgb, speed: u8, bright: Option<u8> }

const PROFILE: u8 = 16;
const CHARGING: u8 = 17;
const LEVEL: u8 = 18;
const ONLINE: u8 = 19;
const PAIRED: u8 = 167;
const ACTIVE: u8 = 28;
const COUNT: u8 = 30;
const DPI: u8 = 4;
const RATE: u8 = 6;
/// Those that are the same for all profiles.
const COMMON: [u8; 5] = [PROFILE, CHARGING, LEVEL, ONLINE, PAIRED];

/// What it holds, as it came.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    profile: u8,
    active: u8,
    dpi: Vec<[u8; 3]>,
    rate: u8,
    more: BTreeMap<What, u8>,
    lamp: Option<Lamp>,
}
#[derive(Clone, Debug, PartialEq)]
struct Model {
    product: u16,
    name: &'static str,
    air: bool,
    older: bool,
    rates: Vec<u16>,
    stages: Vec<u8>,
    extras: Vec<What>,
    lamp: bool,
    /// It tells only a short part of what it holds.
    short: bool,
    settings: bool,
}
impl Model {
    /// It takes every single number.
    fn fine(&self) -> bool {
        self.product == 0xe010
    }
    fn most(&self) -> u32 {
        if self.fine() { 45_000 } else { 30_000 }
    }
    fn speed(&self, raw: [u8; 3]) -> u32 {
        let n = u32::from(u16::from_le_bytes([raw[0], raw[1]]));
        if self.fine() { n } else { (n + 1) * 50 }
    }
    fn raw(&self, dpi: u32) -> [u8; 3] {
        let [low, high] = (if self.fine() { dpi } else { dpi / 50 - 1 } as u16).to_le_bytes();
        [low, high, 0]
    }
    fn names(&self, what: What) -> Names {
        match what {
            Motion | Hyper => SWITCH,
            // Only the ones with the newer sensor have the lowest.
            Lift if self.older && self.product < 0xae14 => &LEVELS[1..],
            Lift | Slam => LEVELS,
            Mode if self.older => MODES_V2,
            Mode if self.fine() => MODES,
            Mode => &MODES[..2],
            Optics => OPTICS,
            Sleep => &[],
        }
    }
    /// Less than zero for something that has no name here.
    fn number(&self, what: What, raw: u8) -> i32 {
        if what == Sleep {
            return raw.into();
        }
        self.names(what).iter().position(|n| n.0 == raw).map_or(-1, |i| i as i32)
    }
    fn effects(&self) -> Vec<&'static str> {
        EFFECTS.into_iter().filter(|e| !self.fine() || *e != "Cycle").collect()
    }
    fn light(&self, l: &Lamp) -> Option<Light> {
        let effect = if l.lit == 0 { "Off" } else { EFFECTS.get(usize::from(l.effect)).filter(|_| l.effect > 0)? };
        let bright = l.bright.unwrap_or(4);
        (self.effects().contains(&effect) && l.lit < 2 && l.speed <= 20 && bright <= 4).then(|| Light {
            effect: effect.into(), color: l.color, speed: match l.speed { 0..=6 => 2, 7..=13 => 1, _ => 0 }, brightness: bright * 25, keys: vec![],
        })
    }
    fn config(&self, h: &Held) -> Result<Config> {
        let dpi: Vec<u32> = h.dpi.iter().map(|d| self.speed(*d)).collect();
        if !(1..=4).contains(&dpi.len()) || usize::from(h.active) >= dpi.len() || dpi.iter().any(|d| !(1..=self.most()).contains(d)) {
            return Err(STRANGE.into());
        }
        Ok(Config {
            mouse: Some(Mouse { dpi, active: h.active + 1, polling: *RATES.get(usize::from(h.rate)).ok_or(STRANGE)?, lift: 0, snapping: false }),
            light: h.lamp.as_ref().filter(|_| self.lamp).and_then(|l| self.light(l)),
            more: EXTRAS.iter().filter(|e| self.extras.contains(&e.what)).filter_map(|e| Some((e.id.into(), self.number(e.what, *h.more.get(&e.what)?)))).collect(),
            ..Default::default()
        })
    }
    /// What it will hold. Fails for anything it cannot do.
    fn edit(&self, h: &Held, new: &Config) -> Result<Held> {
        let old = self.config(h)?;
        let (Some(a), Some(b)) = (&old.mouse, &new.mouse) else { return Err(INVALID.into()) };
        let same = Config { mouse: new.mouse.clone(), more: new.more.clone(), light: new.light.clone(), ..old.clone() };
        let mut ok = same == *new && old.more.keys().eq(new.more.keys()) && old.light.is_some() == new.light.is_some() && b.lift == 0 && !b.snapping;
        ok &= (b.dpi.len() == a.dpi.len() || self.stages.contains(&(b.dpi.len() as u8))) && (1..=b.dpi.len()).contains(&b.active.into());
        ok &= b.dpi.iter().enumerate().all(|(i, d)| a.dpi.get(i) == Some(d) || (50..=self.most()).contains(d) && d.is_multiple_of(50));
        ok &= a.polling == b.polling || self.rates.contains(&b.polling);
        if !ok {
            return Err(INVALID.into());
        }
        let mut out = h.clone();
        out.dpi = b.dpi.iter().enumerate().map(|(i, d)| if a.dpi.get(i) == Some(d) { h.dpi[i] } else { self.raw(*d) }).collect();
        out.active = b.active - 1;
        out.rate = RATES.iter().position(|r| *r == b.polling).ok_or(INVALID)? as u8;
        for e in EXTRAS.iter().filter(|e| old.more.get(e.id) != new.more.get(e.id)) {
            let n = *new.more.get(e.id).ok_or(INVALID)?;
            let raw = if e.what == Sleep { u8::try_from(n).ok().filter(|_| (NAP[0]..=NAP[1]).contains(&n)) } else { usize::try_from(n).ok().and_then(|n| self.names(e.what).get(n)).map(|n| n.0) };
            out.more.insert(e.what, raw.ok_or(INVALID)?);
        }
        if let (Some(a), Some(b), Some(l)) = (&old.light, &new.light, &mut out.lamp) {
            let effect = EFFECTS.iter().position(|e| *e == b.effect).filter(|_| self.effects().contains(&&b.effect[..])).ok_or(INVALID)? as u8;
            let level = b.brightness != a.brightness;
            if b.speed > 2 || b.brightness > 100 || !b.keys.is_empty() || level && l.bright.is_none() {
                return Err(INVALID.into());
            }
            l.lit = (effect > 0).into();
            // One that is off keeps the rest for later.
            if effect > 0 {
                l.effect = effect;
                l.color = b.color;
                if a.speed != b.speed {
                    l.speed = SPEEDS[usize::from(b.speed)];
                }
                if level {
                    l.bright = Some(((b.brightness + 12) / 25).clamp(1, 4));
                }
            }
        }
        Ok(out)
    }
    fn device(&self, id: String, revision: u16) -> Device {
        let choice = |e: &Extra| Choice {
            id: e.id, name: e.name, note: e.note, names: self.names(e.what).iter().map(|n| n.1).collect(), range: if e.what == Sleep { NAP } else { [0; 3] }, unit: if e.what == Sleep { " min" } else { "" },
        };
        let limits = Limits {
            dpi: [50, self.most(), 50], stages: self.stages.clone(), rates: self.rates.clone(), effects: if self.lamp { self.effects().into_iter().map(Into::into).collect() } else { vec![] },
            more: EXTRAS.iter().filter(|e| self.extras.contains(&e.what)).map(choice).collect(), ..Default::default()
        };
        let bright = self.lamp && self.fine();
        let capabilities = [
            ("battery", self.air || !self.older), ("dpi", self.settings), ("polling", self.settings), ("lighting", self.lamp), ("speed", self.lamp), ("brightness", bright),
            ("more", !self.extras.is_empty()),
        ];
        Device {
            id, model: self.name.into(), kind: "mouse", connection: if self.air { "2.4 GHz" } else { "USB" }, revision: format!("{revision:04X}"), battery: None, charging: false,
            capabilities: capabilities.into_iter().filter(|c| c.1).map(|c| c.0).collect(), limits: if self.settings { limits } else { Limits::default() }, profiles: 1,
            rules: Rules::default(), error: None,
        }
    }
}

/// The way there. Each report starts with its number.
trait Pipe {
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, report: u8) -> Result<Vec<u8>>;
    fn wait(&self, ms: u64);
}
struct Link<P> {
    pipe: P,
    model: Model,
}
const NEW: u8 = 6;
const OLD: u8 = 5;
const ALL: u8 = 4;
const EVERYTHING: u8 = 38;
fn newer(what: u8, profile: u8, args: &[u8]) -> Vec<u8> {
    let mut b = [&[NEW, what, 0, 0, 1, 0, args.len() as u8, profile], args].concat();
    b.resize(16, 0);
    b
}
fn older(what: u8, profile: u8, kind: u8, args: &[u8]) -> Vec<u8> {
    let mut b = [&[OLD, what, 0, 0, 1, 0, profile, kind, 0], args].concat();
    b.resize(32, 0);
    b
}
impl<P: Pipe> Link<P> {
    /// It takes a while after some changes, and does not answer what it does not know.
    fn asked(&self, what: u8, profile: u8, args: &[u8], times: u8) -> Result<[u8; 3]> {
        let profile = if COMMON.contains(&what) { 0 } else { profile };
        for i in 0..times {
            self.pipe.put(&newer(what, profile, args))?;
            self.pipe.wait(if i == 0 { 30 } else { 60 });
            let b = self.pipe.get(NEW)?;
            if b.len() >= 11 && b[..2] == [NEW, what] {
                return Ok([b[8], b[9], b[10]]);
            }
        }
        Err(OFFLINE.into())
    }
    fn ask(&self, what: u8, profile: u8, args: &[u8]) -> Result<[u8; 3]> {
        self.asked(what, profile, args, 12)
    }
    fn old(&self, what: u8, kind: u8) -> Result<[u8; 2]> {
        for _ in 0..3 {
            self.pipe.put(&older(what, 0, kind, &[]))?;
            self.pipe.wait(15);
            let b = self.pipe.get(OLD)?;
            if b.len() >= 11 && b[..2] == [OLD, what] && b[9] > 0 {
                return Ok([b[9], b[10]]);
            }
        }
        Err(OFFLINE.into())
    }
    /// All the older one holds, from where it starts.
    fn everything(&self) -> Result<(u8, Vec<u8>)> {
        let profile = self.old(13, 22)?[0];
        let (end, at) = if self.model.short { (71, 72) } else { (701, 702) };
        for _ in 0..2 {
            let mut b = vec![ALL, EVERYTHING, 0, 0, 1, 0, profile];
            b.resize(at + 2, 0);
            self.pipe.put(&b)?;
            self.pipe.wait(90);
            let b = self.pipe.get(ALL)?;
            if b.len() >= at + 2 && b[..2] == [ALL, EVERYTHING] && b[..end].iter().map(|v| u16::from(*v)).fold(0, u16::wrapping_add) == u16::from_le_bytes([b[at], b[at + 1]]) {
                return Ok((profile, b[9..end].to_vec()));
            }
        }
        Err(OFFLINE.into())
    }
    fn battery(&self) -> Result<(Option<u8>, bool)> {
        let known = |v: u8| Some(v).filter(|v| (1..=100).contains(v));
        if self.model.older {
            if !self.model.air {
                return Err(INVALID.into());
            }
            let (_, b) = self.everything()?;
            return Ok((known(b[7]), b[8] == 1));
        }
        self.awake()?;
        Ok((known(self.asked(LEVEL, 0, &[], 3)?[0]), self.asked(CHARGING, 0, &[], 3).is_ok_and(|v| v[0] == 1)))
    }
    fn awake(&self) -> Result<()> {
        // The receiver answers this itself.
        if self.model.air && self.asked(ONLINE, 0, &[], 3)?[0] == 0 {
            return Err(OFFLINE.into());
        }
        Ok(())
    }
    /// Which mouse it is. A receiver remembers the one it belongs to.
    fn paired(&self, product: u16) -> Result<u16> {
        if !self.model.air {
            return Ok(product);
        }
        let id = if self.model.older { self.old(40, 2)? } else { self.ask(PAIRED, 0, &[])?[..2].try_into().unwrap() };
        Ok(u16::from_le_bytes(id))
    }
    fn held(&self) -> Result<Held> {
        let m = &self.model;
        if m.older {
            let (profile, b) = self.everything()?;
            let count = usize::from(b[11]).min(5);
            return Ok(Held {
                profile, active: b[20], dpi: (0..count).map(|i| [b[12 + 2 * i], b[13 + 2 * i], 0]).collect(),
                // By cable it is always the same.
                rate: if m.rates.len() > 1 { b[24] } else { 0 },
                more: EXTRAS.iter().filter(|e| m.extras.contains(&e.what)).filter_map(|e| Some((e.what, b[e.old?.0]))).collect(), lamp: None,
            });
        }
        self.awake()?;
        let profile = self.ask(PROFILE, 0, &[])?[0].max(1);
        let ask = |what| self.ask(what, profile, &[]).map(|v| v[0]);
        let count = ask(COUNT)?.min(5);
        let more = EXTRAS.iter().filter(|e| m.extras.contains(&e.what)).map(|e| Ok((e.what, ask(e.ask)?))).collect::<Result<_>>()?;
        Ok(Held {
            profile, active: ask(ACTIVE)?, dpi: (0..count).map(|i| self.ask(DPI, profile, &[i])).collect::<Result<_>>()?, rate: ask(RATE)?.wrapping_sub(1), more,
            lamp: if m.lamp {
                Some(Lamp { lit: ask(LIT)?, effect: ask(EFFECT)?, color: self.ask(COLOR, profile, &[])?, speed: ask(SPEED)?, bright: if m.fine() { Some(ask(BRIGHT)?) } else { None } })
            } else {
                None
            },
        })
    }

    fn know(pipe: P, vendor: u16, product: u16, called: &str) -> Result<Self> {
        let air = RECEIVERS.contains(&(vendor, product));
        let model = Model {
            product, name: "", air, older: vendor == NORDIC, rates: RATES.to_vec(), stages: vec![], extras: vec![], lamp: false, short: called.trim() == "Ninjutso Sora V2 8K", settings: false,
        };
        let mut link = Link { pipe, model };
        if !link.model.older {
            link.awake()?;
        }
        let mouse = link.paired(product)?;
        let m = &mut link.model;
        (m.product, m.name) = MICE.iter().find(|k| (k.0, k.1) == (vendor, mouse)).map(|k| (k.1, k.2)).ok_or(INVALID)?;
        if m.older {
            if !matches!(product, 0xae8c | 0xae8a) {
                m.rates = vec![1000];
            }
            m.stages = (1..=4).collect();
            m.extras = EXTRAS.iter().filter(|e| e.old.is_some()).map(|e| e.what).collect();
        } else {
            let profile = link.ask(PROFILE, 0, &[])?[0].max(1);
            let there = |what| link.asked(what, profile, &[], 2).is_ok();
            let fine = link.model.fine();
            let extras = EXTRAS.iter().filter(|e| (e.what != Optics || fine) && there(e.ask)).map(|e| e.what).collect();
            let lamp = air && [LIT, EFFECT, COLOR, SPEED].into_iter().all(there) && (!fine || there(BRIGHT));
            (link.model.extras, link.model.lamp) = (extras, lamp);
        }
        let now = match link.held() {
            Ok(h) if link.model.config(&h).is_ok() => h,
            Err(e) if link.model.older => return Err(e),
            // Its battery is still worth something.
            _ => {
                (link.model.extras, link.model.lamp) = (vec![], false);
                return Ok(link);
            }
        };
        let m = &mut link.model;
        m.settings = true;
        if !m.older {
            // How to change the number of them has not been seen.
            m.stages = vec![now.dpi.len() as u8];
        }
        let fits = |what: &What| now.more.get(what).is_some_and(|v| if *what == Sleep { (NAP[0]..=NAP[1]).contains(&i32::from(*v)) } else { m.number(*what, *v) >= 0 });
        m.extras = m.extras.iter().copied().filter(fits).collect();
        m.lamp = now.lamp.as_ref().is_some_and(|l| m.light(l).is_some());
        Ok(link)
    }
    /// Asking for something and changing it are neighbours.
    fn tell(&self, ask: u8, profile: u8, args: &[u8]) -> Result<()> {
        self.pipe.put(&newer(ask - 1, profile, args))?;
        self.pipe.wait(30);
        Ok(())
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let m = &self.model;
        let now = self.held()?;
        if m.config(&now)? != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        let to = m.edit(&now, new)?;
        if to == now {
            return Ok(());
        }
        let p = now.profile;
        let extras = EXTRAS.iter().filter(|e| now.more.get(&e.what) != to.more.get(&e.what)).filter_map(|e| Some((e, *to.more.get(&e.what)?)));
        if m.older {
            let tell = |what, kind, args: &[u8]| -> Result<()> {
                self.pipe.put(&older(what, p, kind, args))?;
                self.pipe.wait(30);
                Ok(())
            };
            if now.dpi != to.dpi {
                let speeds = to.dpi.iter().flat_map(|d| [d[0], d[1]]);
                tell(5, 22, &std::iter::once(to.dpi.len() as u8).chain(speeds).collect::<Vec<_>>())?;
            }
            if now.active != to.active || now.dpi.len() != to.dpi.len() {
                tell(14, 22, &[to.active])?;
            }
            for (e, v) in extras {
                tell(e.old.ok_or(INVALID)?.1, if e.what == Slam { 1 } else { 22 }, &[v])?;
            }
            if now.rate != to.rate {
                tell(10, 22, &[to.rate])?;
            }
        } else {
            for (i, d) in to.dpi.iter().enumerate().filter(|(i, d)| now.dpi[*i] != **d) {
                self.tell(DPI, p, &[i as u8, d[0], d[1], d[2]])?;
            }
            if now.active != to.active {
                self.tell(ACTIVE, p, &[to.active])?;
            }
            for (e, v) in extras {
                self.tell(e.ask, p, &[v])?;
            }
            if let (Some(a), Some(b)) = (&now.lamp, &to.lamp) {
                let parts: [(u8, Vec<u8>, Vec<u8>); 5] = [
                    (LIT, vec![a.lit], vec![b.lit]), (EFFECT, vec![a.effect], vec![b.effect]), (COLOR, a.color.into(), b.color.into()), (SPEED, vec![a.speed], vec![b.speed]),
                    (BRIGHT, a.bright.into_iter().collect(), b.bright.into_iter().collect()),
                ];
                for (what, _, v) in parts.into_iter().filter(|(_, a, b)| a != b) {
                    self.tell(what, p, &v)?;
                }
            }
            // The connection starts anew after this one.
            if now.rate != to.rate {
                self.tell(RATE, p, &[to.rate + 1])?;
            }
        }
        for _ in 0..4 {
            self.pipe.wait(60);
            if self.held().is_ok_and(|h| h == to) {
                return Ok(());
            }
        }
        Err("The mouse did not take it. Try again.".into())
    }
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn put(&self, b: &[u8]) -> Result<()> {
        Features::put(&self.0, b)
    }
    fn get(&self, report: u8) -> Result<Vec<u8>> {
        Features::get(&self.0, report)
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> bool {
    let id = (d.vendor_id(), d.product_id());
    // Windows shows the keyboard and the mouse in it as well.
    d.usage_page() >= 0xff00 && (RECEIVERS.contains(&id) || MICE.iter().any(|m| (m.0, m.1) == id))
}
pub(super) fn ours(d: &DeviceInfo) -> bool {
    part(d) && RECEIVERS.contains(&(d.vendor_id(), d.product_id()))
}
fn wire(api: &HidApi, d: &DeviceInfo) -> Result<Wire> {
    let need: &[u8] = if d.vendor_id() == NORDIC { &[OLD, ALL] } else { &[NEW] };
    let there = reports(d);
    if !need.iter().all(|r| there.contains(r)) {
        return Err(INVALID.into());
    }
    Ok(Wire(d.open_device(api).map_err(|_| "Another program is using it. Close the program of its maker and try again.")?))
}

/// Those that answered once.
static KNOWN: LazyLock<Mutex<HashMap<CString, Model>>> = LazyLock::new(Mutex::default);
fn open(t: &Target) -> Result<Link<Wire>> {
    let model = KNOWN.lock().unwrap().get(&t.path).cloned().ok_or(OFFLINE)?;
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    let link = Link { pipe: wire(&api, d)?, model };
    // Another mouse may belong to the receiver by now.
    if link.model.air && link.paired(d.product_id())? != link.model.product {
        KNOWN.lock().unwrap().remove(&t.path);
        return Err(OFFLINE.into());
    }
    Ok(link)
}
impl Provider for Ninjutso {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d)) {
            let known = KNOWN.lock().unwrap().get(d.path()).cloned();
            let model = match known {
                Some(m) => m,
                None => {
                    let called = d.product_string().unwrap_or_default();
                    let Ok(link) = wire(api, d).and_then(|w| Link::know(w, d.vendor_id(), d.product_id(), called)) else { continue };
                    KNOWN.lock().unwrap().insert(d.path().into(), link.model.clone());
                    link.model
                }
            };
            let id = named("ninjutso", d);
            let receiver = model.air.then(|| d.path().into());
            found.push(Target { device: model.device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path, _| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)> {
        open(t)?.battery()
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        let link = open(t)?;
        if link.model.settings { link.model.config(&link.held()?) } else { Ok(Config::default()) }
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        if link.model.settings { link.apply(old, new) } else { Err(INVALID.into()) }
    }
    fn verify(&self, t: &Target, _: &Config, new: &Config) -> Result<()> {
        let link = open(t)?;
        let now = link.held()?;
        // Nothing is left to be changed.
        if link.model.edit(&now, new)? != now {
            return Err("It holds something else than what was saved. Try again.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Fake {
        product: u16,
        older: bool,
        short: bool,
        /// What it answers, by what is asked for, and for a speed by its place too.
        held: RefCell<BTreeMap<(u8, u8), [u8; 3]>>,
        all: RefCell<Vec<u8>>,
        ready: RefCell<Vec<u8>>,
        online: Cell<bool>,
        /// How many questions it leaves unanswered after a new rate.
        busy: Cell<u8>,
        told: RefCell<Vec<u8>>,
    }
    fn fake(product: u16, older: bool) -> Fake {
        let one = [(PROFILE, 1), (CHARGING, 1), (LEVEL, 82), (ONLINE, 1), (ACTIVE, 1), (COUNT, 4), (RATE, 1), (8, 1), (10, 0), (14, 1), (12, 0), (23, 0), (42, 1), (25, 2), (LIT, 1), (EFFECT, 1), (SPEED, 10)];
        let mut held: BTreeMap<_, _> = one.map(|(k, v)| ((k, 0), [v, 0, 0])).into();
        held.insert((COLOR, 0), [0x36, 0xad, 0x6a]);
        held.insert((PAIRED, 0), [product as u8, (product >> 8) as u8, 0]);
        let fine = product == 0xe010;
        for (i, dpi) in [800u16, 1600, 2400, 3200].into_iter().enumerate() {
            let [low, high] = if fine { dpi + 1 } else { dpi / 50 - 1 }.to_le_bytes();
            held.insert((DPI, i as u8), [low, high, if fine { 5 } else { 0 }]);
        }
        if fine {
            held.extend([((50, 0), [0; 3]), ((BRIGHT, 0), [4, 0, 0])]);
        }
        let mut all = vec![0; 704];
        all[7..9].copy_from_slice(&[64, 1]);
        all[11..27].copy_from_slice(&[3, 15, 0, 31, 0, 63, 0, 0, 0, 1, 1, 2, 1, 2, 0, 0]);
        Fake { product, older, short: false, held: held.into(), all: all.into(), ready: vec![].into(), online: true.into(), busy: 0.into(), told: vec![].into() }
    }
    impl Pipe for Fake {
        fn wait(&self, _: u64) {}
        fn get(&self, report: u8) -> Result<Vec<u8>> {
            let mut b = self.ready.borrow().clone();
            b.resize(1025, 0);
            b[0] = report;
            Ok(b)
        }
        fn put(&self, b: &[u8]) -> Result<()> {
            let mut all = self.all.borrow_mut();
            let mut held = self.held.borrow_mut();
            let mut ready = self.ready.borrow_mut();
            if self.older {
                assert!((b[0], b.len()) == (OLD, 32) || (b[0], b.len()) == (ALL, if self.short { 74 } else { 704 }));
                if !self.online.get() {
                    ready.clear();
                } else if b[..2] == [ALL, EVERYTHING] && b[6] == 2 {
                    let (end, at) = if self.short { (71, 72) } else { (701, 702) };
                    let mut a = [&[ALL, EVERYTHING, 0, 0, 1, 0, 2, 0, 0][..], &all[..end - 9]].concat();
                    let sum: u16 = a.iter().map(|v| u16::from(*v)).sum();
                    a.resize(at, 0);
                    a.extend(sum.to_le_bytes());
                    *ready = a;
                } else if b[..2] == [OLD, 13] {
                    *ready = vec![OLD, 13, 0, 0, 0, 0, 0, 0, 0, 2, 0];
                } else if b[..2] == [OLD, 40] {
                    *ready = [&[OLD, 40, 0, 0, 0, 0, 0, 0, 0][..], &self.product.to_le_bytes()].concat();
                } else {
                    assert_eq!((b[0], b[6], b[8]), (OLD, 2, 0), "{b:?}");
                    self.told.borrow_mut().push(b[1]);
                    match (b[1], b[7]) {
                        (5, 22) => all[11..20].copy_from_slice(&b[9..18]),
                        (14, 22) => all[20] = b[9],
                        (23, 22) => all[21] = b[9],
                        (11, 22) => all[22] = b[9],
                        (6, 22) => all[23] = b[9],
                        (10, 22) => all[24] = b[9],
                        (36, 1) => all[25] = b[9],
                        _ => panic!("{b:?}"),
                    }
                }
                return Ok(());
            }
            assert_eq!((b[0], b.len(), &b[2..6]), (NEW, 16, &[0, 0, 1, 0][..]));
            assert_eq!(b[7], if COMMON.contains(&b[1]) { 0 } else { 1 });
            let place = if matches!(b[1], 3 | DPI) { b[8] } else { 0 };
            if let Some(v) = held.get(&(b[1], place)) {
                assert_eq!(b[6], if b[1] == DPI { 1 } else { 0 });
                let own = matches!(b[1], ONLINE | PAIRED);
                if self.busy.get() > 0 || !own && !self.online.get() {
                    self.busy.set(self.busy.get().saturating_sub(1));
                    return Ok(());
                }
                let v = if b[1] == ONLINE { [self.online.get().into(), 0, 0] } else { *v };
                *ready = [&b[..8], &v, &[0; 5]].concat();
            } else if let Some(v) = held.get_mut(&(b[1] + 1, place)).filter(|_| b[6] > 0) {
                self.told.borrow_mut().push(b[1]);
                let from = if b[1] == 3 { 9 } else { 8 };
                assert_eq!(b[6], match b[1] { 3 => 4, 33 => 3, _ => 1 });
                v.copy_from_slice(&b[from..from + 3]);
                if b[1] == 5 {
                    self.busy.set(5);
                }
            }
            Ok(())
        }
    }
    fn each() -> Vec<Link<Fake>> {
        let mut short = fake(0xae15, true);
        short.short = true;
        [
            (fake(0xe020, false), PIXART, 0xeb01, "Receiver"), (fake(0xe010, false), PIXART, 0xeb02, ""), (fake(0xe010, false), PIXART, 0xe010, ""), (fake(0xae12, true), NORDIC, 0xae1c, ""),
            (short, NORDIC, 0xae8c, "Ninjutso Sora V2 8K"), (fake(0xae16, true), NORDIC, 0xae16, ""),
        ]
        .into_iter()
        .map(|(f, vendor, id, called)| Link::know(f, vendor, id, called).unwrap())
        .collect()
    }
    fn read(link: &Link<Fake>) -> Config {
        link.model.config(&link.held().unwrap()).unwrap()
    }

    #[test]
    fn every_one_is_read() {
        let all = each();
        let names: Vec<_> = all.iter().map(|l| l.model.name).collect();
        assert_eq!(names, ["Ninjutso TEN", "Ninjutso Sora V3", "Ninjutso Sora V3", V2, V2, V2]);
        let c = read(&all[0]);
        assert_eq!(c.mouse.unwrap(), Mouse { dpi: vec![800, 1600, 2400, 3200], active: 2, polling: 1000, lift: 0, snapping: false });
        assert_eq!(c.light.unwrap(), Light { effect: "Static".into(), color: [0x36, 0xad, 0x6a], speed: 1, brightness: 100, keys: vec![] });
        assert_eq!(c.more, [("hyper", 0), ("lift", 1), ("mode", 0), ("motion", 1), ("slam", 1), ("sleep", 2)].map(|(k, v)| (k.into(), v)).into());
        assert_eq!(all[0].battery().unwrap(), (Some(82), true));
        assert_eq!(read(&all[1]).mouse.unwrap().dpi, [801, 1601, 2401, 3201]);
        assert!(read(&all[1]).more.contains_key("optics") && read(&all[2]).light.is_none());
        for (i, lift, rate) in [(3, 1, 1000), (4, 2, 4000), (5, 2, 1000)] {
            let c = read(&all[i]);
            assert_eq!(c.mouse.unwrap(), Mouse { dpi: vec![800, 1600, 3200], active: 2, polling: rate, lift: 0, snapping: false });
            assert_eq!(c.more, [("lift", lift), ("mode", 0), ("motion", 1), ("slam", 0)].map(|(k, v)| (k.into(), v)).into());
        }
        assert_eq!(all[3].battery().unwrap(), (Some(64), true));
        for link in &all {
            let (device, c) = (link.model.device("x".into(), 1), read(link));
            assert!(link.pipe.told.borrow().is_empty() && link.model.settings);
            assert_eq!(device.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
            assert_eq!(device.capabilities.contains(&"lighting"), c.light.is_some());
        }
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for link in each() {
            let m = &link.model;
            let step = |change: &dyn Fn(&mut Config), told: &[u8]| {
                let old = read(&link);
                let mut new = old.clone();
                change(&mut new);
                link.pipe.told.borrow_mut().clear();
                link.apply(&old, &new).unwrap();
                assert_eq!(*link.pipe.told.borrow(), told, "{} {new:?}", m.name);
                let now = link.held().unwrap();
                assert_eq!(m.edit(&now, &new).unwrap(), now);
            };
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            let what = |new: u8, old: u8| [if m.older { old } else { new }];
            step(&|_| {}, &[]);
            step(&|c| mouse(c, &|m| m.dpi[1] = m.dpi[1] / 50 * 50 + 50), &what(3, 5));
            step(&|c| mouse(c, &|m| m.active = 1), &what(27, 14));
            if m.rates.len() > 1 {
                step(&|c| mouse(c, &|m| m.polling = 8000), &what(5, 10));
                step(&|c| mouse(c, &|m| m.polling = 2000), &what(5, 10));
            }
            if m.older {
                step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![400, 800, 1600, 30_000], 4)), &[5, 14]);
                step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![50], 1)), &[5, 14]);
            }
            for e in &m.device("x".into(), 1).limits.more {
                let extra = EXTRAS.iter().find(|x| x.id == e.id).unwrap();
                for to in if e.names.is_empty() { vec![e.range[1], e.range[0]] } else { vec![e.names.len() as i32 - 1, 0] } {
                    if read(&link).more[e.id] != to {
                        step(&|c| { c.more.insert(e.id.into(), to); }, &what(extra.ask - 1, extra.old.map_or(0, |o| o.1)));
                    }
                }
            }
            if m.lamp {
                let light = |c: &mut Config, change: &dyn Fn(&mut Light)| change(c.light.as_mut().unwrap());
                step(&|c| light(c, &|l| (l.effect, l.speed) = ("Wave".into(), 2)), &[31, 39]);
                step(&|c| light(c, &|l| (l.effect, l.color) = ("Off".into(), [1, 2, 3])), &[37]);
                step(&|c| light(c, &|l| (l.effect, l.color) = ("Static".into(), [1, 2, 3])), &[37, 31, 33]);
                if m.fine() {
                    step(&|c| light(c, &|l| l.brightness = 60), &[47]);
                    assert_eq!(read(&link).light.unwrap().brightness, 50);
                }
            }
        }
        // What stands behind the point stays with those that are not changed.
        let link = each().remove(1);
        let old = read(&link);
        let mut new = old.clone();
        new.mouse.as_mut().unwrap().dpi[0] = 900;
        link.apply(&old, &new).unwrap();
        assert_eq!(link.held().unwrap().dpi[..2], [[132, 3, 0], [65, 6, 5]]);
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        for link in each() {
            let old = read(&link);
            let mouse = |change: &dyn Fn(&mut Mouse)| {
                let mut c = old.clone();
                change(c.mouse.as_mut().unwrap());
                c
            };
            let more = |id: &str, v| {
                let mut c = old.clone();
                c.more.insert(id.into(), v);
                c
            };
            let lit = |effect: &str, speed, brightness| Config { light: Some(Light { effect: effect.into(), color: [0; 3], speed, brightness, keys: vec![] }), ..old.clone() };
            for wrong in [
                mouse(&|m| m.dpi.clear()), mouse(&|m| m.dpi = vec![800; 5]), mouse(&|m| m.dpi[0] = 0), mouse(&|m| m.dpi[0] = 45_050), mouse(&|m| m.dpi[0] = 415), mouse(&|m| m.active = 0),
                mouse(&|m| m.active = 5), mouse(&|m| m.polling = 500), mouse(&|m| m.lift = 1), more("lift", 3), more("lift", -1), more("motion", 2), more("sleep", 16), more("sleep", 0), more("party", 1),
                lit("Party", 1, 100), lit("Static", 3, 100), lit("Static", 1, 101), Config { profile: 3, ..old.clone() }, Config { mouse: None, ..old.clone() },
            ] {
                assert!(link.apply(&old, &wrong).is_err(), "{} {wrong:?}", link.model.name);
            }
            link.pipe.online.set(false);
            if link.model.air || link.model.older {
                assert!(link.battery().is_err() && link.held().is_err() && link.apply(&old, &mouse(&|m| m.active = 1)).is_err());
            }
            assert!(link.pipe.told.borrow().is_empty());
        }
        for (f, vendor, id) in [(fake(0xe020, false), PIXART, 0xeb01), (fake(0xae12, true), NORDIC, 0xae1c)] {
            f.online.set(false);
            assert_eq!(Link::know(f, vendor, id, "").err().unwrap(), OFFLINE);
        }
        // Another mouse, and one that holds something strange.
        assert_eq!(Link::know(fake(0x1234, false), PIXART, 0xeb01, "").err().unwrap(), INVALID);
        let odd = fake(0xe020, false);
        odd.held.borrow_mut().insert((COUNT, 0), [9, 0, 0]);
        assert_eq!(Link::know(odd, PIXART, 0xeb01, "").unwrap().model.device("x".into(), 1).capabilities, ["battery"]);
        // One that does not know everything.
        let less = fake(0xe020, false);
        for what in [42, 25, SPEED] {
            less.held.borrow_mut().remove(&(what, 0));
        }
        let link = Link::know(less, PIXART, 0xeb01, "").unwrap();
        assert!(link.model.settings && !link.model.lamp && !link.model.extras.iter().any(|e| matches!(e, Slam | Sleep)));
    }
}
