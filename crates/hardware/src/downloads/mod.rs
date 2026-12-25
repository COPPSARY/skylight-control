//! Hardware catalog state belongs to the tray process, independent of signed app updates.
mod catalog;
pub mod drivers;
mod network;
pub mod upgrade;

use control_core::{
    event, paths,
    settings::{self, Checks as Preferences},
};
use catalog::{Entry, Package, System};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{mpsc, LazyLock, Mutex, OnceLock},
    time::{Duration, SystemTime},
};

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
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    system: Option<System>,
    checked: Option<u64>,
    checking: bool,
    /// This maker has no list that can be asked, only a page for people. Its name, if there is one.
    nowhere: bool,
    maker: Option<&'static str>,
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
fn path() -> Option<PathBuf> {
    paths::local().map(|p| p.join("asus-v1.json"))
}
fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}
fn due(checked: Option<u64>, now: u64) -> bool {
    checked.is_none_or(|t| t > now || now - t >= 86400)
}
pub fn hardware_updates() -> Report {
    let nowhere = !crate::support::is_asus();
    let system = System::detect();
    let s = state();
    Report {
        nowhere,
        maker: crate::support::page().map(|p| p.0),
        system: system.clone().ok(),
        checked: s.cache.as_ref().map(|c| c.checked),
        checking: s.checking,
        preferences: settings::load().hardware_updates,
        error: s.error.clone().or(system.err()).filter(|_| !nowhere),
        packages: s
            .cache
            .iter()
            .flat_map(|c| c.entries.iter().map(|e| e.package.clone()))
            .collect(),
    }
}
fn emit() {
    event::news("hardware-updates", hardware_updates());
}

fn check(manual: bool) {
    if !crate::support::is_asus() || !state().begin(manual, settings::load().hardware_updates.automatic, now()) {
        return;
    }
    emit();
    let result = System::detect().and_then(|system| {
        Ok(Cache {
            entries: network::fetch(&system)?,
            system,
            checked: now(),
        })
    });
    let failed_save = result
        .as_ref()
        .is_ok_and(|cache| path().is_none_or(|p| settings::save(&p, cache).is_err()));
    let count = {
        let mut s = state();
        let count = s.finish(result);
        if failed_save {
            s.error = Some("Could not save this check for offline use.".into());
        }
        count
    };
    if !manual && count > 0 && settings::load().hardware_updates.notify {
        event::notice(
            "updates",
            format!(
                "{count} new {}",
                if count == 1 { "update" } else { "updates" }
            ),
            count as u32,
        );
    }
    emit();
}

static WAKE: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();
pub fn wake() {
    if let Some(tx) = WAKE.get() {
        let _ = tx.try_send(());
    }
}
pub fn start() {
    let cache = path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
        .filter(|c| Some(&c.system) == System::detect().ok().as_ref());
    state().cache = cache;
    let (tx, rx) = mpsc::sync_channel(1);
    let _ = WAKE.set(tx);
    std::thread::spawn(move || loop {
        check(false);
        let next = state()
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
pub fn check_hardware_updates() -> Report {
    check(true);
    wake();
    hardware_updates()
}
pub fn set_hardware_preferences(preferences: Preferences) -> Result<Report, String> {
    settings::try_update(|s| s.hardware_updates = preferences)?;
    wake();
    Ok(hardware_updates())
}

pub fn download_hardware_update(id: String) -> Result<String, String> {
    let sys = System::detect()?;
    let e = state()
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
        &crate::support::downloads().ok_or("Downloads folder unavailable.")?,
        &sys,
        e,
    )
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
