//! What the panel shows. Every value the laptop does not have stays `None`.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Gpu {
    Eco,
    Standard,
    Ultimate,
}

/// Fan modes, numbered as in the ASUS firmware and in saved settings.
pub const BALANCED: u32 = 0;
pub const TURBO: u32 = 1;
pub const SILENT: u32 = 2;

pub fn mode_name(mode: u32) -> &'static str {
    match mode {
        TURBO => "Turbo",
        SILENT => "Silent",
        _ => "Balanced",
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Lighting {
    /// 0 Static, 1 Breathe, 2 Color cycle, 3 Rainbow
    pub effect: u8,
    pub color: [u8; 3],
    /// 0 slow, 1 medium, 2 fast
    pub speed: u8,
}

pub const EFFECTS: [&str; 4] = ["Static", "Breathe", "Color cycle", "Rainbow"];
pub const BACKLIGHT: [&str; 4] = ["Off", "Low", "Mid", "High"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub hz: u32,
    /// Ascending.
    pub rates: Vec<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    /// Positive while charging, negative while discharging (mW).
    pub rate_mw: Option<i32>,
    pub charging: bool,
    pub remaining_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub design_mwh: Option<u32>,
    pub cycles: Option<u32>,
    /// Full charge capacity as a share of design capacity.
    pub health: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub model: String,
    /// The firmware of the maker answers, and not only Windows.
    pub own: bool,
    /// Why it does not, although it should.
    pub driver: Option<String>,
    /// The maker whose controls are there as soon as the helper is installed.
    pub offer: Option<String>,
    /// The firmware tells temperatures and fans.
    pub sensors: bool,
    pub battery: Option<u8>,
    pub ac: Option<bool>,
    pub cpu_temp: Option<u32>,
    pub gpu_temp: Option<u32>,
    pub cpu_fan: Option<u32>,
    pub gpu_fan: Option<u32>,
    /// Write-only in some firmware, so there it is the last value Skylight Control set.
    pub mode: Option<u32>,
    pub mode_supported: bool,
    /// By number: Balanced, Turbo, Silent.
    pub mode_lacks: [bool; 3],
    pub curves_supported: bool,
    /// The processor may go faster than its base speed.
    pub boost: Option<bool>,
    /// How busy the processor is, and how much memory is used, in percent. Only without own sensors.
    pub load: Option<u32>,
    pub memory: Option<u32>,
    pub gpu: Option<Gpu>,
    /// Eco, Standard, Ultimate.
    pub gpu_lacks: [bool; 3],
    pub gpu_restart_pending: bool,
    pub charge_limit: Option<u32>,
    pub charge_supported: bool,
    /// It can only stop early or not, and the maker decides where.
    pub charge_care: bool,
    pub overdrive: Option<bool>,
    pub keyboard: Option<u32>,
    pub keyboard_supported: bool,
    pub display: Option<Display>,
    pub power: Option<Battery>,
    pub autostart: bool,
    /// Whether Skylight shows it as a plugin. None without Skylight.
    pub skylight: Option<bool>,
    /// Says so when something is connected.
    pub greet: bool,
    pub auto_hz: bool,
    pub auto_gpu: bool,
    /// The active mode uses a custom fan curve.
    pub custom_fans: bool,
    pub lighting: Option<Lighting>,
    pub power_cap: Option<u32>,
    pub power_cap_supported: bool,
    pub fn_lock: Option<bool>,
    pub mic_muted: Option<bool>,
    pub bios: Option<String>,
    pub bios_date: Option<String>,
    pub model_code: Option<String>,
    /// A maker whose support page can be opened.
    pub support: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_panel_reads_what_was_sent() {
        let s = State { model: "GL16".into(), gpu: Some(Gpu::Eco), charge_limit: Some(80), ..Default::default() };
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!((&json["gpu"], &json["chargeLimit"]), (&"eco".into(), &80.into()));
        assert_eq!(serde_json::from_value::<State>(json).unwrap(), s);
        // An older resident may not send everything.
        assert_eq!(serde_json::from_str::<State>("{}").unwrap(), State::default());
    }
}
