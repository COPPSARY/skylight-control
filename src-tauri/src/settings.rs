//! Small persisted settings. Needed because some firmware values are write-only.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
    pub fan_curves: crate::fans::Saved,
    pub lighting: Option<crate::keyboard::Lighting>,
    /// Sustained power cap in watts, keyed by mode. Only ever lower than the firmware's own.
    pub power_caps: std::collections::BTreeMap<String, u32>,
    pub fn_lock: Option<bool>,
    pub hardware_updates: crate::hardware::Preferences,
    pub accessories: std::collections::BTreeMap<String, crate::accessories::Rules>,
}

fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Armourless").join("settings.json"))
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
