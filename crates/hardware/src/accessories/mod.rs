//! The tray owns discovery, HID serialization and rules, even without a webview.
mod asus;
mod atk;
mod beken;
mod compx;
mod corsair;
mod dms;
mod gearhub;
mod hyperx;
mod endgame;
mod incott;
mod glorious;
mod model_i;
mod pulsar;
mod roccat;
mod roccat_air;
mod royuan;
mod keychron;
mod logitech;
mod mchose;
mod ninjutso;
mod rapoo;
mod rog;
mod razer;
mod redragon;
mod sinowealth;
mod steelseries;
mod via;
mod xvi;
use crate::device;
use control_core::{
    event, paths,
    settings::{self, Rules},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::CString,
    sync::{mpsc, Arc, LazyLock, Mutex, OnceLock},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, String>;
type Rgb = [u8; 3];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Light {
    effect: String,
    color: Rgb,
    speed: u8,
    brightness: u8,
    keys: Vec<Rgb>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Mouse {
    dpi: Vec<u32>,
    active: u8,
    polling: u16,
    lift: u8,
    snapping: bool,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    profile: u8,
    sleep: u8,
    low: Option<u8>,
    light: Option<Light>,
    mouse: Option<Mouse>,
    bindings: BTreeMap<String, String>,
    oled: Option<bool>,
    oled_brightness: Option<u8>,
    animation: Option<u8>,
    /// What only some have, by the name of the choice.
    #[serde(default)]
    more: BTreeMap<String, i32>,
}

/// What this very model can be set to.
#[derive(Clone, Default, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
struct Limits {
    /// Lowest, highest and one step.
    dpi: [u32; 3],
    /// How many speeds it may hold to switch between.
    stages: Vec<u8>,
    rates: Vec<u16>,
    effects: Vec<String>,
    /// The maker's own program: its page and its name.
    tool: Option<(&'static str, &'static str)>,
    /// For one whose keys can all be changed: how many layers, where its keys are in eighths of
    /// one, and what they can do.
    layers: u8,
    keys: Vec<[u16; 4]>,
    actions: Vec<(&'static str, Vec<String>)>,
    /// Those that can do something else.
    buttons: Vec<String>,
    more: Vec<Choice>,
}
/// One more thing that can be set: one of some names, or a number.
#[derive(Clone, Serialize, PartialEq, Eq, Debug)]
struct Choice {
    id: &'static str,
    name: &'static str,
    note: &'static str,
    names: Vec<&'static str>,
    /// Lowest, highest and one step.
    range: [i32; 3],
    unit: &'static str,
}
/// The same for as long as it stays where it is.
fn named(maker: &str, d: &hidapi::DeviceInfo) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(d.path().to_bytes());
    hash.iter().fold(format!("{maker}-"), |id, b| id + &format!("{b:02x}"))
}

/// Which of the parts Windows shows belong together: the same path without what counts them.
fn family(d: &hidapi::DeviceInfo) -> String {
    let path = d.path().to_string_lossy().to_lowercase();
    let mut parts = path.split('#');
    let (_, hardware, instance) = (parts.next(), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let hardware = hardware.split('&').filter(|p| !p.starts_with("col")).collect::<Vec<_>>().join("&");
    format!("{hardware}#{}", instance.rsplit_once('&').map_or(instance, |p| p.0))
}
/// Feature reports, the first byte of which is their number.
trait Features {
    fn put(&self, b: &[u8]) -> Result<()>;
    fn get(&self, report: u8) -> Result<Vec<u8>>;
}
impl Features for hidapi::HidDevice {
    fn put(&self, b: &[u8]) -> Result<()> {
        self.send_feature_report(b).map_err(|_| OFFLINE.into())
    }
    fn get(&self, report: u8) -> Result<Vec<u8>> {
        // Windows wants room for the longest one, whichever it is.
        let mut b = vec![0; 1025];
        b[0] = report;
        let n = self.get_feature_report(&mut b).map_err(|_| OFFLINE)?;
        b.truncate(n);
        Ok(b)
    }
}

const CLICKS: [&str; 5] = ["Left click", "Right click", "Middle click", "Back", "Forward"];
fn keeps_a_click(old: &Config, new: &Config) -> Result<()> {
    let clicks = |c: &Config| c.bindings.values().any(|v| v == CLICKS[0]);
    if clicks(old) && !clicks(new) {
        return Err("One button has to stay the left click.".into());
    }
    Ok(())
}
/// What a button can do, in groups. Of the keys only those that the mouse can press.
fn grouped(mouse: Vec<String>, media: Vec<String>, can: impl Fn(&str) -> bool) -> Vec<(&'static str, Vec<String>)> {
    let keys = via::typed().into_iter().map(|(title, names)| (title, names.into_iter().filter(|n| can(n)).collect::<Vec<_>>()));
    let all = [("", vec!["Nothing".to_string()]), ("Mouse", mouse), ("Media", media)];
    all.into_iter().chain(keys).filter(|g| !g.1.is_empty()).collect()
}
/// The numbers of its feature reports, and of those it is told with. Asks Windows only, not the device.
fn reports(d: &hidapi::DeviceInfo) -> Vec<u8> {
    numbers(d, true)
}
fn outputs(d: &hidapi::DeviceInfo) -> Vec<u8> {
    numbers(d, false)
}
/// How many bytes one message to it has, without its number.
fn length(d: &hidapi::DeviceInfo) -> usize {
    described(d, |_, caps| caps.OutputReportByteLength.saturating_sub(1) as usize).unwrap_or(0)
}
fn numbers(d: &hidapi::DeviceInfo, feature: bool) -> Vec<u8> {
    use windows::Win32::Devices::HumanInterfaceDevice::*;
    let all = described(d, |data, caps| {
        let (kind, mut n, mut m) = if feature {
            (HidP_Feature, caps.NumberFeatureValueCaps, caps.NumberFeatureButtonCaps)
        } else {
            (HidP_Output, caps.NumberOutputValueCaps, caps.NumberOutputButtonCaps)
        };
        let mut all = vec![];
        let mut values = vec![HIDP_VALUE_CAPS::default(); n as usize];
        let mut buttons = vec![HIDP_BUTTON_CAPS::default(); m as usize];
        unsafe {
            if n > 0 && HidP_GetValueCaps(kind, values.as_mut_ptr(), &mut n, data).is_ok() {
                all.extend(values.iter().take(n as usize).map(|v| v.ReportID));
            }
            if m > 0 && HidP_GetButtonCaps(kind, buttons.as_mut_ptr(), &mut m, data).is_ok() {
                all.extend(buttons.iter().take(m as usize).map(|v| v.ReportID));
            }
        }
        all
    });
    let mut all = all.unwrap_or_default();
    all.sort_unstable();
    all.dedup();
    all
}
/// What Windows knows of its messages.
fn described<T>(
    d: &hidapi::DeviceInfo,
    look: impl FnOnce(windows::Win32::Devices::HumanInterfaceDevice::PHIDP_PREPARSED_DATA, &windows::Win32::Devices::HumanInterfaceDevice::HIDP_CAPS) -> T,
) -> Option<T> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{Devices::HumanInterfaceDevice::*, Foundation::HANDLE};
    let file = std::fs::OpenOptions::new().access_mode(0).open(d.path().to_string_lossy().as_ref()).ok()?;
    let mut data = PHIDP_PREPARSED_DATA::default();
    let mut caps = HIDP_CAPS::default();
    unsafe {
        if HidD_GetPreparsedData(HANDLE(file.as_raw_handle()), &mut data) == 0 {
            return None;
        }
        let told = HidP_GetCaps(data, &mut caps).is_ok().then(|| look(data, &caps));
        HidD_FreePreparsedData(data);
        told
    }
}

#[derive(Clone, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    id: String,
    model: String,
    kind: &'static str,
    connection: &'static str,
    revision: String,
    battery: Option<u8>,
    charging: bool,
    capabilities: Vec<&'static str>,
    limits: Limits,
    profiles: u8,
    rules: Rules,
    error: Option<String>,
}

#[derive(Clone)]
struct Target {
    device: Device,
    path: CString,
    physical: String,
    report: u8,
    receiver: Option<CString>,
    provider: &'static dyn Provider,
}

trait Provider: Sync + Send {
    fn discover(&'static self, api: &hidapi::HidApi) -> Vec<Target>;
    /// How full, as far as it knows, and whether it charges.
    fn battery(&self, t: &Target) -> Result<(Option<u8>, bool)>;
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config>;
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()>;
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()>;
}

const PROVIDERS: &[&dyn Provider] = &[&asus::Asus, &razer::Razer, &logitech::Logitech, &via::Via, &sinowealth::SinoWealth, &redragon::Redragon, &compx::Compx, &atk::Atk, &beken::Beken, &rapoo::Rapoo, &mchose::Mchose, &xvi::Xvi, &dms::Dms, &keychron::Keychron, &gearhub::GearHub, &ninjutso::Ninjutso, &rog::Rog, &steelseries::SteelSeries, &corsair::Corsair, &hyperx::HyperX, &roccat::Roccat, &roccat_air::Air, &incott::Incott, &endgame::Endgame, &pulsar::Pulsar, &glorious::Glorious, &model_i::ModelI, &royuan::Royuan];
const OFFLINE: &str = "Device disconnected or asleep. Reconnect it and try again.";
#[derive(Default)]
struct Manager {
    devices: Mutex<BTreeMap<String, Target>>,
    gates: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}
static MANAGER: LazyLock<Manager> = LazyLock::new(Manager::default);
fn gate(key: &str) -> Arc<Mutex<()>> {
    MANAGER
        .gates
        .lock()
        .unwrap()
        .entry(key.into())
        .or_default()
        .clone()
}
fn target(id: &str) -> Result<Target> {
    MANAGER
        .devices
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or_else(|| OFFLINE.into())
}
fn with_device<T>(id: &str, action: impl FnOnce(&Target) -> Result<T>) -> Result<T> {
    let key = target(id)?.physical;
    let gate = gate(&key);
    let _exclusive = gate.lock().map_err(|_| OFFLINE)?;
    let t = target(id)?;
    if t.physical != key || t.device.capabilities.is_empty() {
        return Err("Configuration unavailable on this connection.".into());
    }
    action(&t)
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Profiles {
    saved: BTreeMap<u8, Config>,
    backup: BTreeMap<u8, Config>,
}
fn path(t: &Target) -> Result<std::path::PathBuf> {
    Ok(paths::local()
        .ok_or("Profile folder unavailable.")?
        .join("profiles")
        .join(format!("{}.json", t.device.id)))
}
fn profiles(t: &Target) -> Result<Profiles> {
    match std::fs::read(path(t)?) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| "Cannot read saved profiles.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Profiles::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn change(t: &Target, old: &Config, new: &Config) -> Result<()> {
    if old == new {
        return Ok(());
    }
    t.provider.apply(t, old, new)?;
    t.provider.verify(t, old, new)?;
    event::news("device-configuration", &t.device.id);
    Ok(())
}

pub fn list_devices() -> Vec<Device> {
    MANAGER
        .devices
        .lock()
        .unwrap()
        .values()
        .map(|t| t.device.clone())
        .collect()
}
pub fn read_device(id: String) -> Result<Config> {
    with_device(&id, |t| t.provider.read(t, &profiles(t)?.saved))
}
pub fn apply_device(id: String, config: Config, base: Config) -> Result<Config> {
    with_device(&id, |t| {
        let mut p = profiles(t)?;
        let old = t.provider.read(t, &p.saved)?;
        if old != base {
            return Err("Settings changed on the device. Reload before saving.".into());
        }
        // The way it was before anything was changed here.
        p.backup.entry(old.profile).or_insert_with(|| old.clone());
        change(t, &old, &config)?;
        if old.profile == config.profile {
            p.saved.insert(config.profile, config.clone());
            settings::save(&path(t)?, &p)?;
        }
        let current = t.provider.read(t, &p.saved)?;
        wake();
        Ok(current)
    })
}
pub fn backup_profile(id: String) -> Result<u8> {
    with_device(&id, |t| {
        let mut p = profiles(t)?;
        let c = t.provider.read(t, &p.saved)?;
        let slot = c.profile;
        p.backup.insert(slot, c);
        settings::save(&path(t)?, &p)?;
        Ok(slot)
    })
}
pub fn load_profile(id: String, slot: u8) -> Result<Config> {
    with_device(&id, |t| {
        profiles(t)?
            .backup
            .remove(&slot)
            .ok_or_else(|| "No backup for this profile.".into())
    })
}
pub fn set_device_rules(id: String, rules: Rules) -> Result<Rules> {
    with_device(&id, |t| {
        let has = |what| t.device.capabilities.contains(&what);
        if (rules.sync && !has("sync")) || (rules.dim && !(has("sync") && has("brightness"))) {
            return Err("This model cannot do that.".into());
        }
        if rules.profile.is_some_and(|v| v >= t.device.profiles) {
            return Err("Invalid profile.".into());
        }
        if rules.dim
            && !rules.sync
            && t.provider.read(t, &profiles(t)?.saved)?.light.is_none()
        {
            return Err("Save a lighting preset before enabling dimming.".into());
        }
        settings::try_update(|s| {
            s.accessories.insert(id.clone(), rules.clone());
        })?;
        if let Some(d) = MANAGER.devices.lock().unwrap().get_mut(&id) {
            d.device.rules = rules.clone()
        }
        wake();
        Ok(rules)
    })
}

#[derive(Default)]
struct Session {
    low: bool,
    // Remember the user's light while a rule temporarily changes it.
    original: Option<Light>,
    /// What a rule asked for, and how the device tells that. Some round it, some only remember.
    wanted: Option<Light>,
    seen: Option<Light>,
    profile: Option<u8>,
}
impl Session {
    /// Someone else changed it, so that is the user's light now.
    fn observe(&mut self, c: &Config) {
        if self.profile != Some(c.profile) || c.light != self.seen {
            self.profile = Some(c.profile);
            self.original = c.light.clone();
            self.seen = c.light.clone();
            self.wanted = None;
        }
    }
}

#[cfg(test)]
#[test]
fn only_what_is_new_is_told() {
    let one = |id: &str, connection| Device {
        id: id.into(), model: id.into(), kind: "mouse", connection, revision: String::new(), battery: None, charging: false, capabilities: vec![],
        limits: Limits::default(), profiles: 1, rules: Rules::default(), error: None,
    };
    let (usb, air) = (one("usb", "USB"), one("air", "2.4 GHz"));
    let tooth = one("tooth", "Bluetooth");
    assert!(told(&tooth, || true) && !told(&tooth, || false), "Skylight tells of it, if it is there");
    assert!(!told(&usb, || true) && !told(&air, || true), "Skylight does not know these");
    let full = Device { battery: Some(73), ..air.clone() };
    assert_eq!(greeting(&[]), None);
    assert_eq!(greeting(&[&usb]), Some(("usb \u{b7} Connected".into(), 1)));
    assert_eq!(greeting(&[&full]), Some(("air \u{b7} 73%".into(), 1)));
    assert_eq!(greeting(&[&usb, &full]), Some(("2 devices \u{b7} usb, air".into(), 0)));
    let mut g = Greeter::default();
    let start = Instant::now();
    let mut at = |s: u64, all: &[&Device]| {
        let all: Vec<Device> = all.iter().map(|d| (*d).clone()).collect();
        g.news(&all, start + Duration::from_secs(s)).iter().map(|d| d.id.clone()).collect::<Vec<_>>()
    };
    assert!(at(0, &[&usb]).is_empty(), "there from the start");
    assert_eq!(at(60, &[&usb, &air]), ["air"]);
    assert!(at(120, &[&usb, &air]).is_empty());
    assert!(at(180, &[&air]).is_empty());
    assert!(at(185, &[&usb, &air]).is_empty(), "only a loose cable");
    assert!(at(300, &[]).is_empty());
    assert_eq!(at(600, &[&usb, &air]), ["usb"], "the other one only slept");
    assert!(at(700, &[&usb]).is_empty());
    for s in (1000..4700).step_by(300) {
        assert!(at(s, &[&usb]).is_empty());
    }
    assert_eq!(at(4900, &[&usb, &air]), ["air"], "away for more than an hour");
    // The computer sleeps for a night and finds them one after the other.
    assert!(at(5000, &[]).is_empty());
    assert!(at(40_000, &[&air]).is_empty());
    assert!(at(40_005, &[&usb, &air]).is_empty());
}
#[cfg(test)]
#[test]
fn a_rule_does_not_repeat_itself() {
    let light = |brightness| Some(Light { color: [1, 2, 3], brightness, effect: "Static".into(), speed: 1, keys: vec![] });
    // One that cannot tell its light, and one that rounds it.
    for (before, after) in [(None, None), (light(75), light(19))] {
        let mut s = Session::default();
        let mut c = Config { light: before.clone(), ..Default::default() };
        s.observe(&c);
        (s.wanted, s.seen) = (light(20), after.clone());
        c.light = after;
        s.observe(&c);
        assert_eq!((&s.wanted, &s.original), (&light(20), &before));
        c.light = light(50);
        s.observe(&c);
        assert_eq!((&s.wanted, &s.original), (&None, &light(50)), "the user changed it");
    }
}
fn automate(
    t: &Target,
    s: &mut Session,
    connected: bool,
    prefs: &settings::Settings,
) -> Result<()> {
    let d = &t.device;
    let r = &d.rules;
    let low = d.battery.is_some_and(|v| v <= 20) && !d.charging && r.notify;
    if low && !s.low {
        event::notice(
            "low",
            format!(
                "{} {}%",
                d.model.trim_start_matches("ROG "),
                d.battery.unwrap()
            ),
            0,
        )
    }
    s.low = low;
    let connect = r.profile.filter(|_| connected);
    let restore_keys = connected && d.capabilities.contains(&"perKey");
    // Some forget it when they are turned off.
    let remind = connected && d.capabilities.contains(&"kept");
    if connect.is_none() && !r.sync && !r.dim && s.wanted.is_none() && !restore_keys && !remind {
        return Ok(());
    }
    let p = profiles(t)?;
    if connect.is_none()
        && !r.sync
        && !r.dim
        && s.wanted.is_none()
        && !(remind && !p.saved.is_empty())
        && !p
            .saved
            .values()
            .any(|c| c.light.as_ref().is_some_and(|l| !l.keys.is_empty()))
    {
        return Ok(());
    }
    let mut c = t.provider.read(t, &p.saved)?;
    if let Some(slot) = connect.filter(|slot| *slot != c.profile) {
        let next = Config {
            profile: slot,
            ..c.clone()
        };
        change(t, &c, &next)?;
        c = t.provider.read(t, &p.saved)?;
    }
    if let Some(last) = p.saved.get(&c.profile).filter(|last| remind && **last != c) {
        change(t, &c, last)?;
        c = t.provider.read(t, &p.saved)?;
    }
    s.observe(&c);
    if restore_keys && c.light.as_ref().is_some_and(|l| !l.keys.is_empty()) {
        // Direct-mode colors are volatile, so the previous local preset cannot
        // be treated as a readback after a disconnect.
        c.light = None;
    }
    let mut wanted = s.original.clone();
    if let Some(l) = prefs.lighting.filter(|_| r.sync) {
        let rainbow = if d.kind == "mouse" { "Cycle" } else { "Wave" };
        let effect = ["Static", "Breathing", "Cycle", rainbow].get(l.effect as usize).copied().unwrap_or("Static");
        wanted = Some(Light {
            effect: if d.limits.effects.iter().any(|e| e == effect) { effect.to_string() } else { "Static".into() },
            color: l.color,
            speed: if d.capabilities.contains(&"speed") { l.speed } else { 1 },
            brightness: wanted.as_ref().map_or(75, |l| l.brightness),
            keys: vec![],
        });
    }
    if let Some(l) = &mut wanted {
        if r.dim && device::ac() == Some(false) {
            l.brightness = l.brightness.min(20)
        }
    }
    // What it had at first was never known, so there is nothing to go back to.
    let lost = |l: &Light| l.effect == "Unchanged" && s.wanted.as_ref().is_some_and(|w| w.effect != l.effect);
    if wanted != s.wanted && wanted.as_ref().is_some_and(|l| !lost(l)) {
        if let Some(prev) = s.wanted.take() {
            c.light = Some(prev)
        }
        let next = Config {
            light: wanted.clone(),
            ..c.clone()
        };
        change(t, &c, &next)?;
        s.wanted = wanted;
        s.seen = t.provider.read(t, &p.saved)?.light;
    }
    if !r.sync && !r.dim {
        s.original = None;
        s.wanted = None;
        s.profile = None;
    }
    Ok(())
}

/// Remembers who was here, so that only what is really new is told.
#[derive(Default)]
struct Greeter {
    here: HashSet<String>,
    left: HashMap<String, Instant>,
    last: Option<Instant>,
}
impl Greeter {
    fn news<'a>(&mut self, all: &'a [Device], now: Instant) -> Vec<&'a Device> {
        // Longer than any round. The computer slept, and what it had then is no news.
        let slept = self.last.is_some_and(|l| now.duration_since(l) > Duration::from_secs(400));
        // What was there from the start is no news either.
        let started = self.last.replace(now).is_some();
        if slept {
            self.left.values_mut().for_each(|t| *t = now);
        }
        let new = |d: &&Device| {
            // One without a cable goes whenever it sleeps, and comes back when it is touched.
            let short = Duration::from_secs(if d.connection == "USB" { 10 } else { 3600 });
            let back = self.left.remove(&d.id).is_some_and(|t| now.duration_since(t) <= short);
            started && !back && !self.here.contains(&d.id) && d.connection != "Built in"
        };
        let new = all.iter().filter(new).collect();
        let before = std::mem::replace(&mut self.here, all.iter().map(|d| d.id.clone()).collect());
        self.left.extend(before.into_iter().filter(|id| !self.here.contains(id)).map(|id| (id, now)));
        new
    }
}
/// Skylight says it on its own when a Bluetooth device connects. Once is enough.
fn told(d: &Device, skylight: fn() -> bool) -> bool {
    d.connection == "Bluetooth" && skylight()
}
fn skylight() -> bool {
    use windows::{core::w, Win32::UI::WindowsAndMessaging::FindWindowW};
    // Its settings stay when it is closed.
    unsafe { FindWindowW(w!("SkylightInput"), None) }.is_ok() && control_core::skylight::tells_bluetooth()
}
/// One message for all that came at once, as with a dock. The next would take its place.
fn greeting(new: &[&Device]) -> Option<(String, u32)> {
    let [d] = new else {
        let names: Vec<_> = new.iter().map(|d| d.model.as_str()).collect();
        return (!new.is_empty()).then(|| (format!("{} devices \u{b7} {}", new.len(), names.join(", ")), 0));
    };
    let value = match d.kind { "mouse" => 1, "keyboard" => 2, "headset" => 3, "controller" => 4, _ => 0 };
    let how = d.battery.map_or("Connected".into(), |b| format!("{b}%"));
    Some((format!("{} \u{b7} {how}", d.model), value))
}

static WAKE: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();
pub fn wake() {
    if let Some(tx) = WAKE.get() {
        let _ = tx.try_send(());
    }
}

fn watch() -> bool {
    use windows::Win32::Devices::DeviceAndDriverInstallation::*;
    unsafe extern "system" fn changed(
        _: HCMNOTIFICATION,
        _: *const std::ffi::c_void,
        _: CM_NOTIFY_ACTION,
        _: *const CM_NOTIFY_EVENT_DATA,
        _: u32,
    ) -> u32 {
        wake();
        0
    }
    let mut filter = CM_NOTIFY_FILTER {
        cbSize: std::mem::size_of::<CM_NOTIFY_FILTER>() as u32,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        ..Default::default()
    };
    filter.u.DeviceInterface.ClassGuid =
        windows::core::GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);
    let mut handle = HCMNOTIFICATION::default();
    unsafe { CM_Register_Notification(&filter, None, Some(changed), &mut handle) == CR_SUCCESS }
}

pub fn start() {
    let (tx, rx) = mpsc::sync_channel(1);
    let _ = WAKE.set(tx);
    std::thread::spawn(move || {
        let watching = watch();
        let mut sessions: HashMap<String, Session> = HashMap::new();
        let mut greeter = Greeter::default();
        loop {
            let mut interval = if watching { 300 } else { 10 };
            if let Ok(api) = hidapi::HidApi::new() {
                let before = list_devices();
                let mut found = BTreeMap::new();
                let prefs = settings::load();
                // Pair changes behind a receiver do not generate USB arrival events.
                if api
                    .device_list()
                    .any(|d| matches!((d.vendor_id(), d.product_id()), (0x0b05, 0x1ace) | (0x046d, 0xc500..=0xc5ff) | (0x258a, 0x002f)) || compx::ours(d) || atk::ours(d) || beken::ours(d) || rapoo::ours(d) || mchose::ours(d) || xvi::ours(d) || dms::ours(d) || keychron::ours(d) || gearhub::ours(d) || ninjutso::ours(d) || rog::ours(d) || steelseries::ours(d) || corsair::ours(d) || hyperx::ours(d) || roccat::ours(d) || roccat_air::ours(d) || incott::ours(d) || endgame::ours(d) || pulsar::ours(d) || glorious::ours(d) || royuan::ours(d))
                {
                    interval = 15;
                }
                for mut t in PROVIDERS.iter().flat_map(|p| p.discover(&api)) {
                    let id = t.device.id.clone();
                    let gate = gate(&t.physical);
                    let _guard = gate.lock().unwrap();
                    t.device.rules = prefs.accessories.get(&id).cloned().unwrap_or_default();
                    if !t.device.capabilities.is_empty() {
                        interval = interval.min(if t.device.connection == "USB" { 60 } else { 15 });
                        if t.device.capabilities.contains(&"battery") {
                            match t.provider.battery(&t) {
                                Ok((percent, charging)) => {
                                    t.device.battery = percent;
                                    t.device.charging = charging
                                }
                                Err(_) if t.device.connection != "USB" => continue,
                                Err(e) => {
                                    t.device.error = Some(e);
                                    t.device.capabilities.clear();
                                }
                            }
                        }
                        if !t.device.capabilities.is_empty() {
                            let connected = !sessions.contains_key(&id);
                            if let Err(e) = automate(
                                &t,
                                sessions.entry(id.clone()).or_default(),
                                connected,
                                &prefs,
                            ) {
                                t.device.error = Some(e)
                            }
                        }
                    } else if t.receiver.is_some() {
                        interval = interval.min(15)
                    }
                    found.insert(id, t);
                }
                let ids: HashSet<_> = found.keys().cloned().collect();
                sessions.retain(|id, _| ids.contains(id));
                *MANAGER.devices.lock().unwrap() = found;
                let after = list_devices();
                let new = greeter.news(&after, Instant::now());
                if !prefs.quiet {
                    let new: Vec<_> = new.into_iter().filter(|d| !told(d, skylight)).collect();
                    if let Some((label, value)) = greeting(&new) {
                        // A click opens the first one.
                        event::news("device-arrived", &new[0].id);
                        event::notice("device", label, value);
                    }
                }
                if before != after {
                    let name = if before.iter().map(|d| &d.id).eq(after.iter().map(|d| &d.id)) {
                        "device-battery"
                    } else {
                        "device-connection"
                    };
                    event::news(name, &after);
                }
            }
            if rx.recv_timeout(Duration::from_secs(interval)).is_ok() {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    });
}
