//! Hardware catalog state belongs to the tray process, independent of signed app updates.
mod catalog;
pub mod drivers;
mod network;

use crate::{osd, settings};
use catalog::{Entry, Package, System};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{mpsc, Mutex, OnceLock},
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    automatic: bool,
    notify: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            automatic: true,
            notify: true,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Cache {
    system: System,
    checked: u64,
    entries: Vec<Entry>,
}
#[derive(Default)]
struct State {
    cache: Option<Cache>,
    checking: bool,
    error: Option<String>,
    last_attempt: u64,
}
impl State {
    fn begin(&mut self, manual: bool, automatic: bool, time: u64) -> bool {
        if self.checking {
            return false;
        }
        let retry =
            self.last_attempt != 0 && time >= self.last_attempt && time - self.last_attempt < 1800;
        if !manual && (!automatic || retry || !due(self.cache.as_ref().map(|c| c.checked), time)) {
            return false;
        }
        self.checking = true;
        self.error = None;
        self.last_attempt = time;
        true
    }
    fn finish(&mut self, result: Result<Cache, String>) -> usize {
        self.checking = false;
        match result {
            Err(e) => {
                self.error = Some(e);
                0
            }
            Ok(cache) => {
                let count = cache
                    .entries
                    .iter()
                    .filter(|e| {
                        e.package.recommended
                            && !self.cache.iter().any(|c| {
                                c.entries.iter().any(|old| {
                                    old.package.recommended
                                        && old.package.id == e.package.id
                                        && old.package.version == e.package.version
                                })
                            })
                    })
                    .count();
                self.cache = Some(cache);
                count
            }
        }
    }
}
#[derive(Default)]
struct Service(Mutex<State>);
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    system: Option<System>,
    checked: Option<u64>,
    checking: bool,
    error: Option<String>,
    preferences: Preferences,
    packages: Vec<Package>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_local_data_dir()
        .map(|p| p.join("asus-v1.json"))
        .map_err(|e| e.to_string())
}
fn state(app: &AppHandle) -> std::sync::MutexGuard<'_, State> {
    app.state::<Service>()
        .inner()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
fn due(checked: Option<u64>, now: u64) -> bool {
    checked.is_none_or(|t| t > now || now - t >= 86400)
}
#[tauri::command]
pub fn hardware_updates(app: AppHandle) -> Report {
    let system = System::detect();
    let s = state(&app);
    Report {
        system: system.clone().ok(),
        checked: s.cache.as_ref().map(|c| c.checked),
        checking: s.checking,
        preferences: settings::load().hardware_updates,
        error: s.error.clone().or(system.err()),
        packages: s
            .cache
            .iter()
            .flat_map(|c| c.entries.iter().map(|e| e.package.clone()))
            .collect(),
    }
}
fn emit(app: &AppHandle) {
    let _ = app.emit_to("main", "hardware-updates", hardware_updates(app.clone()));
}

fn check(app: &AppHandle, manual: bool) {
    if !state(app).begin(manual, settings::load().hardware_updates.automatic, now()) {
        return;
    }
    emit(app);
    let result = System::detect().and_then(|system| {
        Ok(Cache {
            entries: network::fetch(&system)?,
            system,
            checked: now(),
        })
    });
    let failed_save = result
        .as_ref()
        .is_ok_and(|cache| path(app).and_then(|p| settings::save(&p, cache)).is_err());
    let count = {
        let mut s = state(app);
        let count = s.finish(result);
        if failed_save {
            s.error = Some("Could not save this check for offline use.".into());
        }
        count
    };
    if !manual && count > 0 && settings::load().hardware_updates.notify {
        osd::show(
            app,
            osd::Osd {
                kind: "updates".into(),
                label: format!(
                    "{count} new {}",
                    if count == 1 { "update" } else { "updates" }
                ),
                value: count as u32,
            },
        );
    }
    emit(app);
}

static WAKE: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();
pub fn wake() {
    if let Some(tx) = WAKE.get() {
        let _ = tx.try_send(());
    }
}
pub fn start(app: &AppHandle) {
    let cache = path(app)
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
        .filter(|c| Some(&c.system) == System::detect().ok().as_ref());
    app.manage(Service(Mutex::new(State {
        cache,
        ..Default::default()
    })));
    let (tx, rx) = mpsc::sync_channel(1);
    let _ = WAKE.set(tx);
    let app = app.clone();
    std::thread::spawn(move || loop {
        check(&app, false);
        let next = state(&app)
            .cache
            .as_ref()
            .map_or(0, |c| c.checked.saturating_add(86400));
        let wait = match next.saturating_sub(now()) {
            1..=86400 => next.saturating_sub(now()),
            _ => 1800,
        };
        let _ = rx.recv_timeout(Duration::from_secs(wait.max(1)));
    });
}
#[tauri::command]
pub async fn check_hardware_updates(app: AppHandle) -> Result<Report, String> {
    crate::blocking(move || {
        check(&app, true);
        wake();
        Ok(hardware_updates(app))
    })
    .await
}
#[tauri::command]
pub fn set_hardware_preferences(
    app: AppHandle,
    preferences: Preferences,
) -> Result<Report, String> {
    settings::try_update(|s| s.hardware_updates = preferences)?;
    wake();
    Ok(hardware_updates(app))
}

#[tauri::command]
pub async fn download_hardware_update(app: AppHandle, id: String) -> Result<String, String> {
    crate::blocking(move || {
        let sys = System::detect()?;
        let e = state(&app)
            .cache
            .as_ref()
            .filter(|c| c.system == sys)
            .and_then(|c| {
                c.entries.iter().find(|e| {
                    e.package.id == id
                        && e.package.download
                        && e.package.status != catalog::Status::Incompatible
                })
            })
            .cloned()
            .ok_or("Download unavailable. Check again.")?;
        network::download(
            &app.path().download_dir().map_err(|e| e.to_string())?,
            &sys,
            e,
        )
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_cache_and_new_notifications() {
        let system = System {
            model: "GU604VI".into(),
            bios: Some("GU604VI.313".into()),
            build: 26100,
        };
        let entries = catalog::parse(
            include_bytes!("../../fixtures/GetPDBIOS.json"),
            true,
            &system,
            &catalog::Inventory::new(),
        )
        .unwrap();
        let cache = Cache {
            system,
            checked: 100,
            entries,
        };
        let json = serde_json::to_vec(&cache).unwrap();
        let mut s = State::default();
        assert!(!s.begin(false, false, 100));
        assert!(s.begin(true, false, 100));
        assert!(!s.begin(true, true, 101));
        assert_eq!(s.finish(Ok(cache)), 1);
        assert!(!s.begin(false, true, 86499));
        assert!(s.begin(false, true, 86500));
        assert_eq!(s.finish(Err("offline".into())), 0);
        assert!(!s.begin(false, true, 86501));
        assert_eq!(s.cache.as_ref().unwrap().checked, 100);
        assert!(s.begin(true, true, 86501));
        assert_eq!(s.finish(Ok(serde_json::from_slice(&json).unwrap())), 0);
        assert!(s.error.is_none());
    }
    #[test]
    fn schedule_and_migration() {
        assert!(due(None, 100));
        assert!(due(Some(1), 86401));
        assert!(!due(Some(1), 86400));
        assert!(due(Some(12), 10));
        let old: settings::Settings = serde_json::from_str(r#"{"chargeLimit":80}"#).unwrap();
        assert_eq!(old.charge_limit, Some(80));
        assert!(old.hardware_updates.automatic && old.hardware_updates.notify);
    }
    #[test]
    #[ignore = "requires an ASUS PC and public ASUS service"]
    fn live_catalog() {
        let sys = System::detect().unwrap();
        let items = network::fetch(&sys).unwrap();
        println!("{sys:?}, {} files", items.len());
        for e in items
            .iter()
            .filter(|e| e.package.recommended || e.package.installed.is_some())
        {
            let p = &e.package;
            println!(
                "{} {:?} -> {} {:?} recommended={}",
                p.title, p.installed, p.version, p.status, p.recommended
            );
        }
        assert!(items.iter().any(|e| e.package.firmware));
        assert!(items.iter().any(|e| !e.package.firmware));
    }
}
