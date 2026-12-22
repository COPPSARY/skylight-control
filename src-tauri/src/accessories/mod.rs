//! The tray owns discovery, HID serialization and rules, even without a webview.
mod asus;
mod razer;
use crate::{device, osd, settings};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::CString,
    sync::{mpsc, Arc, Mutex, OnceLock},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};

type Result<T> = std::result::Result<T, String>;
type Rgb = [u8; 3];

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rules {
    pub sync: bool,
    pub dim: bool,
    pub notify: bool,
    pub profile: Option<u8>,
}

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
    fn discover(&'static self, app: &AppHandle, api: &hidapi::HidApi) -> Vec<Target>;
    fn battery(&self, t: &Target) -> Result<(u8, bool)>;
    fn read(&self, t: &Target, saved: &BTreeMap<u8, Config>) -> Result<Config>;
    fn apply(&self, t: &Target, old: &Config, new: &Config) -> Result<()>;
    fn verify(&self, t: &Target, old: &Config, new: &Config) -> Result<()>;
}

const PROVIDERS: &[&dyn Provider] = &[&asus::Asus, &razer::Razer];
const OFFLINE: &str = "Device disconnected or asleep. Reconnect it and try again.";
#[derive(Default)]
struct ManagerState {
    devices: Mutex<BTreeMap<String, Target>>,
    gates: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}
fn gate(app: &AppHandle, key: &str) -> Arc<Mutex<()>> {
    app.state::<ManagerState>()
        .gates
        .lock()
        .unwrap()
        .entry(key.into())
        .or_default()
        .clone()
}
fn target(app: &AppHandle, id: &str) -> Result<Target> {
    app.state::<ManagerState>()
        .devices
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or_else(|| OFFLINE.into())
}
fn with_device<T>(
    app: &AppHandle,
    id: &str,
    action: impl FnOnce(&Target) -> Result<T>,
) -> Result<T> {
    let key = target(app, id)?.physical;
    let gate = gate(app, &key);
    let _exclusive = gate.lock().map_err(|_| OFFLINE)?;
    let t = target(app, id)?;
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
fn path(app: &AppHandle, t: &Target) -> Result<std::path::PathBuf> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("profiles")
        .join(format!("{}.json", t.device.id)))
}
fn profiles(app: &AppHandle, t: &Target) -> Result<Profiles> {
    match std::fs::read(path(app, t)?) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| "Cannot read saved profiles.".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Profiles::default()),
        Err(e) => Err(e.to_string()),
    }
}
fn change(app: &AppHandle, t: &Target, old: &Config, new: &Config) -> Result<()> {
    if old == new {
        return Ok(());
    }
    t.provider.apply(t, old, new)?;
    t.provider.verify(t, old, new)?;
    let _ = app.emit_to("main", "device-configuration", &t.device.id);
    Ok(())
}

#[tauri::command]
pub fn list_devices(app: AppHandle) -> Vec<Device> {
    app.state::<ManagerState>()
        .devices
        .lock()
        .unwrap()
        .values()
        .map(|t| t.device.clone())
        .collect()
}
#[tauri::command]
pub async fn read_device(app: AppHandle, id: String) -> Result<Config> {
    crate::blocking(move || {
        with_device(&app, &id, |t| t.provider.read(t, &profiles(&app, t)?.saved))
    })
    .await
}
#[tauri::command]
pub async fn apply_device(
    app: AppHandle,
    id: String,
    config: Config,
    base: Config,
) -> Result<Config> {
    crate::blocking(move || {
        with_device(&app, &id, |t| {
            let mut p = profiles(&app, t)?;
            let old = t.provider.read(t, &p.saved)?;
            if old != base {
                return Err("Settings changed on the device. Reload before saving.".into());
            }
            change(&app, t, &old, &config)?;
            if old.profile == config.profile {
                p.saved.insert(config.profile, config.clone());
                settings::save(&path(&app, t)?, &p)?;
            }
            let current = t.provider.read(t, &p.saved)?;
            wake();
            Ok(current)
        })
    })
    .await
}
#[tauri::command]
pub async fn backup_profile(app: AppHandle, id: String) -> Result<u8> {
    crate::blocking(move || {
        with_device(&app, &id, |t| {
            let mut p = profiles(&app, t)?;
            let c = t.provider.read(t, &p.saved)?;
            let slot = c.profile;
            p.backup.insert(slot, c);
            settings::save(&path(&app, t)?, &p)?;
            Ok(slot)
        })
    })
    .await
}
#[tauri::command]
pub async fn load_profile(app: AppHandle, id: String, slot: u8) -> Result<Config> {
    crate::blocking(move || {
        with_device(&app, &id, |t| {
            profiles(&app, t)?
                .backup
                .remove(&slot)
                .ok_or_else(|| "No backup for this profile.".into())
        })
    })
    .await
}
#[tauri::command]
pub async fn set_device_rules(app: AppHandle, id: String, rules: Rules) -> Result<Rules> {
    crate::blocking(move || {
        with_device(&app, &id, |t| {
            if t.device.capabilities.contains(&"razer")
                && (rules.profile.is_some() || rules.sync || rules.dim)
            {
                return Err("Only battery alerts are available on this model.".into());
            }
            if rules.profile.is_some_and(|v| v >= t.device.profiles) {
                return Err("Invalid profile.".into());
            }
            if rules.dim
                && !rules.sync
                && t.device.kind == "keyboard"
                && !profiles(&app, t)?.saved.values().any(|c| c.light.is_some())
            {
                return Err("Save a lighting preset before enabling dimming.".into());
            }
            settings::try_update(|s| {
                s.accessories.insert(id.clone(), rules.clone());
            })?;
            if let Some(d) = app
                .state::<ManagerState>()
                .devices
                .lock()
                .unwrap()
                .get_mut(&id)
            {
                d.device.rules = rules.clone()
            }
            wake();
            Ok(rules)
        })
    })
    .await
}

#[derive(Default)]
struct Session {
    low: bool,
    // Remember the user's light while a power rule temporarily dims it.
    original: Option<Light>,
    applied: Option<Light>,
    profile: Option<u8>,
}
impl Session {
    fn observe(&mut self, c: &Config, mouse: bool) {
        // On a keyboard the last preset is a local value, not readback.
        // None is a valid original state, including on the first sync.
        if self.profile != Some(c.profile)
            || (mouse && c.light != self.applied)
            || (!mouse && c.light != self.original)
        {
            self.profile = Some(c.profile);
            self.original = c.light.clone();
            self.applied = None;
        }
    }
}

#[cfg(test)]
#[test]
fn sync_without_saved_preset_does_not_repeat_writes() {
    let mut s = Session::default();
    let mut c = Config::default();
    s.observe(&c, false);
    s.applied = Some(Light {
        color: [1, 2, 3],
        brightness: 20,
        effect: "Static".into(),
        speed: 1,
        keys: vec![],
    });
    s.observe(&c, false);
    assert!(s.applied.is_some());
    c.profile = 1;
    s.observe(&c, false);
    assert!(s.applied.is_none());
}
fn automate(
    app: &AppHandle,
    t: &Target,
    s: &mut Session,
    connected: bool,
    prefs: &settings::Settings,
) -> Result<()> {
    let d = &t.device;
    let r = &d.rules;
    let low = d.battery.is_some_and(|v| v <= 20) && !d.charging && r.notify;
    if low && !s.low {
        osd::show(
            app,
            osd::Osd {
                kind: "low".into(),
                label: format!(
                    "{} {}%",
                    d.model.trim_start_matches("ROG "),
                    d.battery.unwrap()
                ),
                value: 0,
            },
        )
    }
    s.low = low;
    let connect = r.profile.filter(|_| connected);
    let restore_keys = connected && d.capabilities.contains(&"perKey");
    if connect.is_none() && !r.sync && !r.dim && s.applied.is_none() && !restore_keys {
        return Ok(());
    }
    let p = profiles(app, t)?;
    if connect.is_none()
        && !r.sync
        && !r.dim
        && s.applied.is_none()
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
        change(app, t, &c, &next)?;
        c = t.provider.read(t, &p.saved)?;
    }
    s.observe(&c, d.kind == "mouse");
    if restore_keys && c.light.as_ref().is_some_and(|l| !l.keys.is_empty()) {
        // Direct-mode colors are volatile, so the previous local preset cannot
        // be treated as a readback after a disconnect.
        c.light = None;
    }
    let mut wanted = s.original.clone();
    if let Some(l) = prefs.lighting.filter(|_| r.sync) {
        let mouse = d.kind == "mouse";
        let rainbow = if mouse { "Cycle" } else { "Wave" };
        wanted = Some(Light {
            effect: ["Static", "Breathing", "Cycle", rainbow]
                .get(l.effect as usize)
                .unwrap_or(&"Static")
                .to_string(),
            color: l.color,
            speed: if mouse { 1 } else { l.speed },
            brightness: wanted.as_ref().map_or(75, |l| l.brightness),
            keys: vec![],
        });
    }
    if let Some(l) = &mut wanted {
        if r.dim && device::ac() == Some(false) {
            l.brightness = l.brightness.min(20)
        }
    }
    if wanted.is_some() && wanted != s.applied {
        if let Some(prev) = s.applied.clone().filter(|_| d.kind == "keyboard") {
            c.light = Some(prev)
        }
        let next = Config {
            light: wanted.clone(),
            ..c.clone()
        };
        change(app, t, &c, &next)?;
        s.applied = wanted;
    }
    if !r.sync && !r.dim {
        s.original = None;
        s.applied = None;
    }
    Ok(())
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

pub fn start(app: &AppHandle) {
    app.manage(ManagerState::default());
    let (tx, rx) = mpsc::sync_channel(1);
    let _ = WAKE.set(tx);
    let app = app.clone();
    std::thread::spawn(move || {
        let watching = watch();
        let mut sessions: HashMap<String, Session> = HashMap::new();
        loop {
            let mut interval = if watching { 300 } else { 10 };
            if let Ok(api) = hidapi::HidApi::new() {
                let before = list_devices(app.clone());
                let mut found = BTreeMap::new();
                let prefs = settings::load();
                // Pair changes behind a receiver do not generate USB arrival events.
                if api
                    .device_list()
                    .any(|d| d.vendor_id() == 0x0b05 && d.product_id() == 0x1ace)
                {
                    interval = 15;
                }
                for mut t in PROVIDERS.iter().flat_map(|p| p.discover(&app, &api)) {
                    let id = t.device.id.clone();
                    let gate = gate(&app, &t.physical);
                    let _guard = gate.lock().unwrap();
                    t.device.rules = prefs.accessories.get(&id).cloned().unwrap_or_default();
                    if !t.device.capabilities.is_empty() {
                        interval = interval.min(if t.device.connection == "USB" { 60 } else { 15 });
                        if t.device.capabilities.contains(&"battery") {
                            match t.provider.battery(&t) {
                                Ok((percent, charging)) => {
                                    t.device.battery = Some(percent);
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
                                &app,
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
                *app.state::<ManagerState>().devices.lock().unwrap() = found;
                let after = list_devices(app.clone());
                if before != after {
                    let event = if before.iter().map(|d| &d.id).eq(after.iter().map(|d| &d.id)) {
                        "device-battery"
                    } else {
                        "device-connection"
                    };
                    let _ = app.emit_to("main", event, &after);
                }
            }
            if rx.recv_timeout(Duration::from_secs(interval)).is_ok() {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    });
}
