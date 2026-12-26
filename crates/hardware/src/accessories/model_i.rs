//! The Glorious Model I with a cable. It tells and takes everything but its buttons.
//!
//! Found out by OpenMouse on a real one, which now and then forgets half of what it was just told. Then
//! it is told once more, as nothing here depends on what was before.
use super::*;
use hidapi::{DeviceInfo, HidApi, HidDevice};

pub struct ModelI;
const INVALID: &str = "This model cannot do that.";
const STRANGE: &str = "It gave an answer that is not understood, so nothing is changed on it.";
const BUSY: &str = "Another program is using it. Close the program of its maker and try again.";
const REFUSED: &str = "The mouse did not take it. Try again.";
const SHORT: u8 = 0xa1;
const LONG: u8 = 0xa0;
const SIZE: usize = 1041;

/// Where things stand in what it holds.
const PROFILE: usize = 16;
const RATE: usize = 17;
const DELAY: usize = 18;
const SNAP: usize = 19;
const LIFT: usize = 20;
const COUNT: usize = 21;
const ACTIVE: usize = 22;
const DPI: usize = 23;
const COLOURS: usize = 48;
/// It sometimes writes the click delay here too.
const ECHO: usize = 69;
const LIGHT: usize = 147;
const SLOTS: usize = 6;
const PROFILES: u8 = 3;
const MOST: u32 = 19_000;
const RATES: [u16; 4] = [125, 250, 500, 1000];

const EFFECTS: [(&str, u8); 6] = [("Off", 0), ("Static", 1), ("Breathing", 4), ("Rainbow", 16), ("Tail", 17), ("Wave", 2)];
const UNCHANGED: &str = "Unchanged";
const RAINBOW: [[u8; 3]; 7] = [[255, 0, 0], [255, 127, 0], [255, 255, 0], [0, 255, 0], [0, 0, 255], [0x4b, 0, 0x82], [0x94, 0, 0xd3]];
/// Within the part for the light.
const BRIGHT: usize = LIGHT + 40;
const SPEED: usize = LIGHT + 42;
const PAINTS: usize = LIGHT + 44;
const SPEEDS: [u8; 3] = [20, 60, 100];

fn dpi(b: &[u8], i: usize) -> u32 {
    u16::from_le_bytes([b[DPI + 4 * i], b[DPI + 4 * i + 1]]).into()
}
fn fine(b: &[u8]) -> bool {
    let n = usize::from(b[COUNT]);
    let speeds = || (0..n).all(|i| (50..=MOST).contains(&dpi(b, i)));
    (1..=PROFILES).contains(&b[PROFILE]) && matches!(b[RATE], 1 | 2 | 4 | 8) && b[DELAY] <= 16 && b[SNAP] <= 1 && b[LIFT] <= 1 && (1..=SLOTS).contains(&n) && usize::from(b[ACTIVE]) <= n && speeds()
}
fn light(b: &[u8]) -> Light {
    let effect = EFFECTS.iter().find(|e| e.1 == b[LIGHT]).map_or(UNCHANGED, |e| e.0);
    let speed = if b[SPEED] < 40 { 0 } else if b[SPEED] < 80 { 1 } else { 2 };
    Light { effect: effect.into(), color: [b[LIGHT + 1], b[LIGHT + 2], b[LIGHT + 3]], speed, brightness: b[BRIGHT].min(100), keys: vec![] }
}
fn config(b: &[u8]) -> Config {
    let mouse = Mouse { dpi: (0..b[COUNT].into()).map(|i| dpi(b, i)).collect(), active: b[ACTIVE], polling: 1000 / u16::from(b[RATE]), lift: 0, snapping: false };
    let more = [("debounce", b[DELAY]), ("lift", b[LIFT])];
    Config { profile: b[PROFILE] - 1, mouse: Some(mouse), light: Some(light(b)), more: more.map(|m| (m.0.to_string(), m.1.into())).into(), ..Default::default() }
}
/// What it should hold then. Only what differs is touched.
fn edit(was: &[u8], old: &Config, new: &Config) -> Result<Vec<u8>> {
    let same = Config { mouse: old.mouse.clone(), light: old.light.clone(), more: old.more.clone(), ..new.clone() };
    let (Some(a), Some(m), Some(l)) = (&old.mouse, &new.mouse, &new.light) else { return Err(INVALID.into()) };
    let n = m.dpi.len();
    let mut ok = same == *old && old.more.keys().eq(new.more.keys()) && (1..=SLOTS).contains(&n) && (m.lift, m.snapping) == (a.lift, a.snapping) && RATES.contains(&m.polling);
    ok &= m.active == a.active && usize::from(m.active) <= n || (1..=n).contains(&m.active.into());
    ok &= m.dpi.iter().enumerate().all(|(i, d)| a.dpi.get(i) == Some(d) || (100..=MOST).contains(d) && d.is_multiple_of(50));
    let (delay, lift) = (new.more.get("debounce").copied().unwrap_or(-1), new.more.get("lift").copied().unwrap_or(-1));
    ok &= (delay == i32::from(was[DELAY]) || (0..=16).contains(&delay) && delay % 2 == 0) && (0..=1).contains(&lift);
    if !ok {
        return Err(INVALID.into());
    }
    let mut b = was.to_vec();
    (b[RATE], b[DELAY], b[LIFT], b[COUNT]) = ((1000 / m.polling) as u8, delay as u8, lift as u8, n as u8);
    for (i, d) in m.dpi.iter().enumerate().filter(|(i, d)| dpi(was, *i) != **d) {
        let [low, high] = (*d as u16).to_le_bytes();
        b[DPI + 4 * i..DPI + 4 * i + 4].copy_from_slice(&[low, high, low, high]);
    }
    // It does not always say which one is in use, but has to be told.
    b[ACTIVE] = if b[RATE..DPI + 4 * SLOTS] == was[RATE..DPI + 4 * SLOTS] { m.active } else { m.active.max(1) };
    if Some(l) != old.light.as_ref() {
        let was = old.light.as_ref().ok_or(INVALID)?;
        if l.speed > 2 || l.brightness > 100 || l.keys != was.keys {
            return Err(INVALID.into());
        }
        if l.effect != was.effect {
            b[LIGHT] = EFFECTS.iter().find(|e| e.0 == l.effect).ok_or(INVALID)?.1;
            // Without any it would stay dark.
            if l.effect == "Rainbow" {
                b[LIGHT + 1..LIGHT + 22].copy_from_slice(RAINBOW.as_flattened());
                b[PAINTS] = 7;
            }
        }
        if matches!(&l.effect[..], "Static" | "Breathing") {
            b[LIGHT + 1..LIGHT + 4].copy_from_slice(&l.color);
        }
        if l.speed != was.speed {
            b[SPEED] = SPEEDS[usize::from(l.speed)];
        }
        if l.brightness != was.brightness {
            b[BRIGHT] = l.brightness;
        }
    }
    Ok(b)
}
/// Speed and all that goes with it is one message, the light another.
fn sensor(b: &[u8]) -> Vec<u8> {
    let mut f = vec![0; SIZE];
    (f[0], f[1], f[2], f[5]) = (LONG, 0x0d, 0x1f, b[PROFILE]);
    f[16..46].copy_from_slice(&b[RATE..DPI + 4 * SLOTS]);
    for i in 0..SLOTS {
        f[50 + 5 * i..53 + 5 * i].copy_from_slice(&b[COLOURS + 3 * i..COLOURS + 3 * i + 3]);
        (f[53 + 5 * i], f[54 + 5 * i]) = (1, i as u8 + 1);
    }
    f
}
fn shine(b: &[u8]) -> Vec<u8> {
    let mut f = vec![0; 64];
    (f[0], f[1], f[5]) = (SHORT, 0x0c, b[PROFILE]);
    f[16..61].copy_from_slice(&b[LIGHT..=PAINTS]);
    f
}

trait Pipe {
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, id: u8) -> Result<Vec<u8>>;
    fn wait(&self, ms: u64);
}
struct Link<P: Pipe>(P);
impl<P: Pipe> Link<P> {
    fn ask(&self, b: &[u8], id: u8) -> Result<Vec<u8>> {
        self.0.put(b)?;
        self.0.wait(80);
        for _ in 0..4 {
            let a = self.0.get(id)?;
            match a.get(1) {
                Some(1) if a.len() >= if id == LONG { SIZE } else { 64 } => return Ok(a),
                Some(3 | 4) => self.0.wait(50),
                _ => return Err(STRANGE.into()),
            }
        }
        Err(OFFLINE.into())
    }
    fn short(&self, what: u8, profile: u8) -> Vec<u8> {
        let mut f = vec![0; 64];
        (f[0], f[1], f[2], f[5]) = (SHORT, 0x0b, what, profile);
        f
    }
    fn active(&self) -> Result<u8> {
        let p = self.ask(&self.short(3, 0), SHORT)?[PROFILE];
        if (1..=PROFILES).contains(&p) { Ok(p) } else { Err(STRANGE.into()) }
    }
    fn held(&self) -> Result<Vec<u8>> {
        let p = self.active()?;
        for ms in [0, 100, 250, 500] {
            self.0.wait(ms);
            let b = self.ask(&self.short(7, p), LONG)?;
            if b[PROFILE] == p && fine(&b) {
                return Ok(b[..SIZE].to_vec());
            }
        }
        Err(STRANGE.into())
    }
    fn apply(&self, old: &Config, new: &Config) -> Result<()> {
        let was = self.held()?;
        if config(&was) != *old {
            return Err("Something was changed on it meanwhile. Try again.".into());
        }
        if old.profile != new.profile {
            if new.profile >= PROFILES || *new != (Config { profile: new.profile, ..old.clone() }) {
                return Err("Switch profiles separately.".into());
            }
            return self.ask(&self.short(4, new.profile + 1), SHORT).map(|_| ());
        }
        let to = edit(&was, old, new)?;
        for (part, message) in [(RATE..LIGHT, sensor(&to)), (LIGHT..PAINTS + 1, shine(&to))] {
            if to[part.clone()] != was[part.clone()] {
                self.tell(&message, &to, part)?;
            }
        }
        Ok(())
    }
    fn tell(&self, message: &[u8], to: &[u8], part: std::ops::Range<usize>) -> Result<()> {
        for _ in 0..3 {
            let heard = self.ask(message, message[0]).map(|_| ());
            if heard.as_ref().is_err_and(|e| e == OFFLINE) {
                return heard;
            }
            let took = |b: &[u8]| part.clone().all(|i| b[i] == to[i] || i == ECHO && b[i] == to[DELAY]);
            if self.held().is_ok_and(|b| took(&b)) {
                return Ok(());
            }
            self.0.wait(500);
        }
        Err(REFUSED.into())
    }
    fn verify(&self, old: &Config, new: &Config) -> Result<()> {
        if old.profile != new.profile {
            return if self.active()? == new.profile + 1 { Ok(()) } else { Err(REFUSED.into()) };
        }
        let now = config(&self.held()?);
        let mut meant = new.clone();
        if let (Some(m), Some(n)) = (&mut meant.mouse, &now.mouse) {
            if m.active == 0 {
                m.active = n.active;
            }
        }
        // Some effects bring their own colour.
        if let (Some(l), Some(n)) = (&mut meant.light, &now.light) {
            if !matches!(&l.effect[..], "Static" | "Breathing") {
                l.color = n.color;
            }
        }
        if now == meant { Ok(()) } else { Err("It holds something else than what was saved. Try again.".into()) }
    }
}

struct Wire(HidDevice);
impl Pipe for Wire {
    fn put(&self, b: &[u8]) -> Result<()> {
        Features::put(&self.0, b)
    }
    fn get(&self, id: u8) -> Result<Vec<u8>> {
        // Its longest message is longer than what others need.
        let mut b = vec![0; 1100];
        b[0] = id;
        self.0.get_feature_report(&mut b).map_err(|_| OFFLINE)?;
        Ok(b)
    }
    fn wait(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
fn part(d: &DeviceInfo) -> bool {
    (d.vendor_id(), d.product_id(), d.usage_page(), d.usage()) == (0x22d4, 0x1503, 0xff01, 2) && [LONG, SHORT].iter().all(|n| reports(d).contains(n))
}
fn open(t: &Target) -> Result<Link<Wire>> {
    let api = HidApi::new().map_err(|_| OFFLINE)?;
    let d = api.device_list().find(|d| part(d) && d.path() == t.path.as_c_str()).ok_or(OFFLINE)?;
    Ok(Link(Wire(d.open_device(&api).map_err(|_| BUSY)?)))
}
fn device(id: String, revision: u16) -> Device {
    let choice = |id, name, note, names: &[&'static str], range, unit| Choice { id, name, note, names: names.into(), range, unit };
    let more = vec![
        choice("debounce", "Click delay", "Lower is faster, higher stops double clicks.", &[], [0, 16, 2], "ms"),
        choice("lift", "Lift-off distance", "How high it still moves the pointer.", &["1 mm", "2 mm"], [0; 3], ""),
    ];
    let limits = Limits { dpi: [100, MOST, 50], stages: (1..=SLOTS as u8).collect(), rates: RATES.into(), effects: EFFECTS.iter().map(|e| e.0.into()).collect(), more, ..Default::default() };
    Device {
        id, model: "Glorious Model I".into(), kind: "mouse", connection: "USB", revision: format!("{revision:04X}"), battery: None, charging: false,
        capabilities: vec!["dpi", "polling", "lighting", "brightness", "speed", "more", "profiles"], limits, profiles: PROFILES, rules: Rules::default(), error: None,
    }
}
/// Those that gave a sensible answer once.
static KNOWN: LazyLock<Mutex<HashSet<CString>>> = LazyLock::new(Mutex::default);
impl Provider for ModelI {
    fn discover(&'static self, api: &HidApi) -> Vec<Target> {
        let mut found: Vec<Target> = vec![];
        for d in api.device_list().filter(|d| part(d)) {
            let known = KNOWN.lock().unwrap().contains(d.path());
            if !known && !d.open_device(api).is_ok_and(|w| Link(Wire(w)).held().is_ok()) {
                continue;
            }
            KNOWN.lock().unwrap().insert(d.path().into());
            let id = named("model-i", d);
            found.push(Target { device: device(id.clone(), d.release_number()), path: d.path().into(), physical: id, report: 0, receiver: None, provider: self });
        }
        KNOWN.lock().unwrap().retain(|path| found.iter().any(|t| t.path == *path));
        found
    }
    fn battery(&self, _: &Target) -> Result<(Option<u8>, bool)> {
        Err(INVALID.into())
    }
    fn read(&self, t: &Target, _: &BTreeMap<u8, Config>) -> Result<Config> {
        Ok(config(&open(t)?.held()?))
    }
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.apply(old, new)
    }
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()> {
        open(t)?.verify(old, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// What a real one gave, and what it was told and gave then.
    const BEFORE: &str = "a001000000000000000000000000000001010000000402900190012003200340064006800c800c000001030000788500ffff000000ffff000000ff0000000034003c00000000000000000000000000000000010000000000000200000000000004000000000002004a00000000001000000000000008000000000008f3000000000008f100000000000c01900190010000000001ff000000000000000000000000000000000000000000000000000000000000000000000000000064003cff";
    const AFTER: &str = "a001000000000000000000000000000001010400000402900190012003200340064006800c800c0000010300007885000000ff0000ff00003400000000000000000000000004000000000000000000000000010000000000000200000000000004000000000002004a00000000001000000000000008000000000008f3000000000008f100000000000c01900190010000000001ff000000000000000000000000000000000000000000000000000000000000000000000000000064003cff";
    fn real(s: &str) -> Vec<u8> {
        let mut b: Vec<u8> = (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect();
        b.resize(SIZE, 0);
        b
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Mood { Fine, Silent, Mad, Stubborn }
    struct Fake {
        all: RefCell<Vec<Vec<u8>>>,
        active: Cell<usize>,
        answer: RefCell<Vec<u8>>,
        busy: Cell<u8>,
        /// How often it still forgets what it was told.
        slips: Cell<u8>,
        blank: Cell<bool>,
        told: Cell<u8>,
        mood: Cell<Mood>,
    }
    impl Pipe for Fake {
        fn put(&self, b: &[u8]) -> Result<()> {
            assert_eq!(b.len(), if b[0] == LONG { SIZE } else { 64 });
            let mut all = self.all.borrow_mut();
            let mut a = [&[LONG, 1][..], &[0; SIZE - 2]].concat();
            let now = self.active.get();
            let writes = !(b[1] == 0x0b && matches!(b[2], 3 | 7));
            self.told.set(self.told.get() + u8::from(writes));
            let keeps = self.mood.get() != Mood::Stubborn;
            match (b[0], b[1], b[2]) {
                (SHORT, 0x0b, 3) => a[PROFILE] = now as u8 + 1,
                (SHORT, 0x0b, 4) => self.active.set(if keeps { usize::from(b[5]) - 1 } else { now }),
                (SHORT, 0x0b, 7) => {
                    a = all[now].clone();
                    if self.blank.get() {
                        a[17..81].fill(0);
                    }
                }
                (LONG, 0x0d, 0x1f) => {
                    assert_eq!(usize::from(b[5]), now + 1);
                    self.blank.set(self.slips.get() > 0);
                    self.slips.set(self.slips.get().saturating_sub(1));
                    if keeps {
                        let held = &mut all[now];
                        held[17..47].copy_from_slice(&b[16..46]);
                        held[ECHO] = b[17];
                        (0..6).for_each(|i| held[48 + 3 * i..51 + 3 * i].copy_from_slice(&b[50 + 5 * i..53 + 5 * i]));
                        assert!((0..6).all(|i| b[53 + 5 * i..55 + 5 * i] == [1, i as u8 + 1]));
                    }
                }
                (SHORT, 0x0c, 0) if keeps => all[now][147..192].copy_from_slice(&b[16..61]),
                (SHORT, 0x0c, 0) => {}
                _ => panic!("{b:02x?}"),
            }
            *self.answer.borrow_mut() = a;
            self.busy.set(2);
            Ok(())
        }
        fn get(&self, id: u8) -> Result<Vec<u8>> {
            let mut a = self.answer.borrow().clone();
            a.truncate(if id == LONG { SIZE } else { 64 });
            match self.mood.get() {
                Mood::Silent => return Err(OFFLINE.into()),
                Mood::Mad => a[16..].fill(0xa5),
                _ => {}
            }
            if self.busy.get() > 0 {
                self.busy.set(self.busy.get() - 1);
                a[1] = 3;
            }
            Ok(a)
        }
        fn wait(&self, _: u64) {}
    }
    fn fake() -> Link<Fake> {
        let all = (1..=3).map(|p| { let mut b = real(BEFORE); b[PROFILE] = p; b }).collect::<Vec<_>>();
        Link(Fake { all: all.into(), active: 0.into(), answer: vec![].into(), busy: 0.into(), slips: 0.into(), blank: false.into(), told: 0.into(), mood: Mood::Fine.into() })
    }
    fn read(link: &Link<Fake>) -> Config {
        config(&link.held().unwrap())
    }

    #[test]
    fn a_real_one_is_read() {
        let (c, d) = (read(&fake()), device("x".into(), 1));
        assert_eq!(c.mouse, Some(Mouse { dpi: vec![400, 800, 1600, 3200], active: 2, polling: 1000, lift: 0, snapping: false }));
        assert_eq!(c.light, Some(Light { effect: "Static".into(), color: [255, 0, 0], speed: 1, brightness: 100, keys: vec![] }));
        assert_eq!((c.more["debounce"], c.more["lift"], config(&real(AFTER)).more["debounce"]), (0, 0, 4));
        assert_eq!(d.limits.more.iter().map(|m| m.id).collect::<HashSet<_>>(), c.more.keys().map(|k| &k[..]).collect());
        // The colours of the stages stand apart in what it is told.
        let f = sensor(&real(AFTER));
        assert_eq!((&f[..6], &f[16..24]), (&[0xa0, 0x0d, 0x1f, 0, 0, 1][..], &[1, 4, 0, 0, 4, 2, 0x90, 1][..]));
        assert_eq!(f[50..60], [0, 0, 255, 1, 1, 0, 0, 255, 1, 2]);
    }

    #[test]
    fn it_changes_only_what_is_meant() {
        for slips in 0..3 {
            let link = fake();
            // Which bytes may differ then.
            let step = |change: &dyn Fn(&mut Config), part: std::ops::Range<usize>, times: u8| {
                let was = link.held().unwrap();
                let old = config(&was);
                let mut new = old.clone();
                change(&mut new);
                link.0.told.set(0);
                link.0.slips.set(slips);
                link.apply(&old, &new).unwrap();
                link.verify(&old, &new).unwrap();
                let now = link.held().unwrap();
                assert!((0..SIZE).all(|i| now[i] == was[i] || part.contains(&i) || i == ECHO), "{new:?}");
                assert_eq!(link.0.told.get(), if times > 0 && part.start < LIGHT { times + slips } else { times }, "{new:?}");
            };
            let mouse = |c: &mut Config, change: &dyn Fn(&mut Mouse)| change(c.mouse.as_mut().unwrap());
            let light = |c: &mut Config, change: &dyn Fn(&mut Light)| change(c.light.as_mut().unwrap());
            step(&|_| {}, 0..0, 0);
            step(&|c| mouse(c, &|m| m.dpi[1] = 850), 27..31, 1);
            step(&|c| mouse(c, &|m| m.active = 4), 22..23, 1);
            step(&|c| mouse(c, &|m| (m.dpi, m.active) = (vec![400, 850], 1)), 21..23, 1);
            step(&|c| mouse(c, &|m| m.dpi.extend([1600, 3200, 6400, 19_000])), 21..47, 1);
            step(&|c| mouse(c, &|m| m.polling = 125), 17..18, 1);
            step(&|c| { c.more.insert("debounce".into(), 10); }, 18..19, 1);
            step(&|c| { c.more.insert("lift".into(), 1); }, 20..21, 1);
            step(&|c| light(c, &|l| l.color = [1, 2, 3]), 148..151, 1);
            step(&|c| light(c, &|l| l.effect = "Rainbow".into()), 147..192, 1);
            step(&|c| light(c, &|l| (l.speed, l.brightness) = (2, 40)), 187..190, 1);
            for e in EFFECTS {
                step(&|c| light(c, &|l| l.effect = e.0.into()), 147..192, 1);
            }
            step(&|c| { mouse(c, &|m| m.polling = 500); light(c, &|l| l.effect = "Off".into()); }, 17..192, 2);
            // Another profile is only chosen.
            let old = read(&link);
            let new = Config { profile: 2, ..old.clone() };
            link.apply(&old, &new).unwrap();
            link.verify(&old, &new).unwrap();
            assert_eq!((read(&link).profile, read(&link).mouse.unwrap().polling), (2, 1000));
        }
    }

    #[test]
    fn silence_and_nonsense_change_nothing() {
        let link = fake();
        let old = read(&link);
        let with = |change: &dyn Fn(&mut Config)| { let mut c = old.clone(); change(&mut c); c };
        let mouse = |change: &dyn Fn(&mut Mouse)| with(&|c| change(c.mouse.as_mut().unwrap()));
        let light = |change: &dyn Fn(&mut Light)| with(&|c| change(c.light.as_mut().unwrap()));
        let more = |id: &str, v: i32| with(&|c| { c.more.insert(id.into(), v); });
        let bad = [
            mouse(&|m| m.dpi = vec![]), mouse(&|m| m.dpi = vec![800; 7]), mouse(&|m| m.dpi[0] = 50), mouse(&|m| m.dpi[0] = 19_050), mouse(&|m| m.dpi[0] = 801), mouse(&|m| m.active = 0), mouse(&|m| m.active = 5),
            mouse(&|m| m.polling = 2000), mouse(&|m| m.lift = 1), with(&|c| c.mouse = None), with(&|c| c.light = None), light(&|l| l.effect = "Disco".into()), light(&|l| l.speed = 3), light(&|l| l.brightness = 101),
            more("party", 1), more("debounce", 3), more("debounce", 18), more("lift", 2), with(&|c| c.sleep = 1), with(&|c| c.profile = 3), with(&|c| { c.profile = 1; c.mouse = None; }),
        ];
        bad.iter().for_each(|b| assert!(link.apply(&old, b).is_err(), "{b:?}"));
        let good = more("lift", 1);
        assert!(link.apply(&good, &old).is_err() && link.verify(&old, &good).is_err());
        for (mood, says) in [(Mood::Silent, OFFLINE), (Mood::Mad, STRANGE)] {
            link.0.mood.set(mood);
            assert_eq!((link.held().unwrap_err(), link.apply(&old, &good).unwrap_err()), (says.to_string(), says.to_string()));
        }
        link.0.mood.set(Mood::Fine);
        assert_eq!((read(&link), link.0.told.get()), (old.clone(), 0));
        link.0.mood.set(Mood::Stubborn);
        assert_eq!(link.apply(&old, &good).unwrap_err(), REFUSED);
        // One that stopped telling what it holds is not changed.
        link.0.mood.set(Mood::Fine);
        link.0.blank.set(true);
        assert_eq!(link.apply(&old, &good).unwrap_err(), STRANGE);
    }
}
