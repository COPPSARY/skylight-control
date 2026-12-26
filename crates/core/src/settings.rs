//! Small persisted settings. Needed because some firmware values are write-only.
use crate::{fans, paths, state::Lighting};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub mode: Option<u32>,
    pub charge_limit: Option<u32>,
    pub keyboard: Option<u32>,
    pub overdrive: Option<bool>,
    /// Mode remembered for each power source.
    pub mode_ac: Option<u32>,
    pub mode_battery: Option<u32>,
    /// 60 Hz on battery, highest rate plugged in.
    pub auto_hz: bool,
    /// "Optimized": Eco on battery (asks first), Standard plugged in.
    pub auto_gpu: bool,
    /// Custom fan curves keyed by mode ("0" Balanced, "1" Turbo, "2" Silent).
    pub fan_curves: fans::Saved,
    pub lighting: Option<Lighting>,
    /// Sustained power cap in watts, keyed by mode. Only ever lower than the firmware's own.
    pub power_caps: BTreeMap<String, u32>,
    pub fn_lock: Option<bool>,
    /// How the processor boosted before it was turned off here.
    pub boost: Option<u32>,
    pub hardware_updates: Checks,
    pub accessories: BTreeMap<String, Rules>,
    /// From 0, clear glass, to 1, black.
    pub black: Option<f32>,
    /// Whether it shows itself in Skylight. None until that was decided, by itself or by the user.
    pub skylight: Option<bool>,
    /// No message when something is connected.
    pub quiet: bool,
    /// The version whose helper found nothing to do on this computer.
    pub no_helper: Option<String>,
    /// The panel shows up in screenshots.
    pub seen: bool,
}

/// Looking for the manufacturer's drivers and firmware.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Checks {
    pub automatic: bool,
    pub notify: bool,
}
impl Default for Checks {
    fn default() -> Self {
        Self { automatic: true, notify: true }
    }
}

/// What to do by itself with one accessory.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rules {
    pub sync: bool,
    pub dim: bool,
    pub notify: bool,
    pub profile: Option<u8>,
}

fn path() -> Option<PathBuf> {
    paths::config().map(|d| d.join("settings.json"))
}

pub fn load() -> Settings {
    path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn update(change: impl FnOnce(&mut Settings)) {
    let _ = try_update(change);
}

pub fn try_update(change: impl FnOnce(&mut Settings)) -> Result<(), String> {
    static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load();
    change(&mut s);
    save(&path().ok_or("Settings folder unavailable.")?, &s)
}

pub fn save(p: &std::path::Path, data: &impl Serialize) -> Result<(), String> {
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // Write-then-rename so a crash never leaves a half-written file.
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec(data).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overdrive_preference_survives_restart_and_defaults_to_unmanaged() {
        let mut saved: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(saved.overdrive, None);
        for on in [true, false] {
            saved.overdrive = Some(on);
            let json = serde_json::to_vec(&saved).unwrap();
            let loaded: Settings = serde_json::from_slice(&json).unwrap();
            assert_eq!(loaded.overdrive, Some(on));
        }
    }
    #[test]
    fn older_files_keep_their_values() {
        let old: Settings = serde_json::from_str(r#"{"chargeLimit":80}"#).unwrap();
        assert_eq!(old.charge_limit, Some(80));
        assert!(old.hardware_updates.automatic && old.hardware_updates.notify);
    }
}
