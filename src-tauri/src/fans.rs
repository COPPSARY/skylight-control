//! Custom fan curves per mode, with guardrails taken from the laptop's own firmware.
//!
//! Firmware curve buffer: 8 temperatures (°C, ascending) then 8 fan speeds (%).
//! The firmware restores its factory curve whenever the mode changes, so custom
//! curves are re-sent after every mode change and at startup.
use crate::{acpi::*, settings};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Custom curves use one fixed temperature grid so points line up across fans and modes.
pub const GRID: [u8; 8] = [30, 40, 50, 60, 70, 80, 90, 100];

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Custom {
    pub cpu: [u8; 8],
    pub gpu: [u8; 8],
}
pub type Saved = BTreeMap<String, Custom>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fan {
    /// Factory curve resampled onto GRID.
    pub factory: [u8; 8],
    /// Lowest allowed speed at each grid point: the factory Silent curve.
    pub min: [u8; 8],
    pub custom: Option<[u8; 8]>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Curves {
    pub mode: u32,
    pub grid: [u8; 8],
    pub cpu: Fan,
    pub gpu: Fan,
}

/// Our modes are 0 Balanced, 1 Turbo, 2 Silent; the firmware's curve table swaps the last two.
fn firmware_index(mode: u32) -> u32 {
    match mode { 1 => 2, 2 => 1, _ => 0 }
}

/// Speed of a firmware curve at `t` °C, linearly interpolated (flat beyond its ends).
fn speed_at(buf: &[u8; 16], t: u8) -> u8 {
    let (temps, speeds) = (&buf[..8], &buf[8..]);
    if t <= temps[0] {
        return if t < temps[0] { 0 } else { speeds[0] };
    }
    for i in 1..8 {
        if t <= temps[i] {
            let (t0, t1) = (temps[i - 1] as f32, temps[i] as f32);
            if t1 <= t0 {
                return speeds[i];
            }
            let f = (t as f32 - t0) / (t1 - t0);
            return (speeds[i - 1] as f32 + f * (speeds[i] as f32 - speeds[i - 1] as f32)).round() as u8;
        }
    }
    speeds[7]
}
fn resample(buf: &[u8; 16]) -> [u8; 8] {
    GRID.map(|t| speed_at(buf, t).min(100))
}
fn to_buffer(speeds: &[u8; 8]) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&GRID);
    b[8..].copy_from_slice(speeds);
    b
}

/// Rejects curves that fall below the factory Silent curve or ever slow down as it gets hotter.
pub fn validate(speeds: &[u8; 8], min: &[u8; 8]) -> Result<(), String> {
    for i in 0..8 {
        if speeds[i] > 100 {
            return Err("Fan speed can't exceed 100%.".into());
        }
        if speeds[i] < min[i] {
            return Err(format!("At {} °C the fan can't be slower than {}%, the laptop's own Silent curve.", GRID[i], min[i]));
        }
        if i > 0 && speeds[i] < speeds[i - 1] {
            return Err("Fans can't slow down as temperature rises.".into());
        }
    }
    Ok(())
}

#[cfg(windows)]
fn factory(acpi: &Acpi, id: u32, mode: u32) -> Result<[u8; 16], String> {
    acpi.get_buffer(id, firmware_index(mode)).filter(|b| b[..8].iter().any(|t| *t > 0)).ok_or_else(|| "This laptop doesn't expose fan curves.".into())
}

#[cfg(windows)]
pub fn curves(mode: u32) -> Result<Curves, String> {
    let acpi = Acpi::open()?;
    let saved = settings::load().fan_curves.get(&mode.to_string()).cloned();
    let fan = |id, custom: Option<[u8; 8]>| -> Result<Fan, String> {
        Ok(Fan { factory: resample(&factory(&acpi, id, mode)?), min: resample(&factory(&acpi, id, 2)?), custom })
    };
    Ok(Curves { mode, grid: GRID, cpu: fan(CPU_CURVE, saved.as_ref().map(|c| c.cpu))?, gpu: fan(GPU_CURVE, saved.map(|c| c.gpu))? })
}

/// Sends the saved custom curve for `mode`, if any. Called right after the mode is applied.
#[cfg(windows)]
pub fn apply_saved(acpi: &Acpi, mode: u32) {
    if let Some(c) = settings::load().fan_curves.get(&mode.to_string()) {
        let _ = acpi.set_buffer(CPU_CURVE, &to_buffer(&c.cpu));
        let _ = acpi.set_buffer(GPU_CURVE, &to_buffer(&c.gpu));
    }
}

#[cfg(windows)]
pub fn set(mode: u32, cpu: [u8; 8], gpu: [u8; 8], confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Fan curves need confirmation.".into());
    }
    if mode > 2 {
        return Err("Unknown mode.".into());
    }
    let c = curves(mode)?;
    validate(&cpu, &c.cpu.min)?;
    validate(&gpu, &c.gpu.min)?;
    settings::update(|s| {
        s.fan_curves.insert(mode.to_string(), Custom { cpu, gpu });
    });
    // Only the active mode's curve can be sent now; others are sent when that mode is chosen.
    if settings::load().mode == Some(mode) {
        crate::device::apply_mode(mode)?;
    }
    Ok(())
}

#[cfg(windows)]
pub fn reset(mode: u32) -> Result<(), String> {
    settings::update(|s| {
        s.fan_curves.remove(&mode.to_string());
    });
    // Re-applying the mode makes the firmware restore its factory curve.
    if settings::load().mode == Some(mode) {
        crate::device::apply_mode(mode)?;
    }
    Ok(())
}

/// Power caps only ever lower the limit, so they can make the laptop slower but never hotter.
pub const POWER_CAPS: [u32; 3] = [45, 35, 25];

#[cfg(windows)]
pub fn apply_power_cap(acpi: &Acpi, mode: u32) {
    if let Some(w) = settings::load().power_caps.get(&mode.to_string()) {
        let _ = acpi.set(PPT_SUSTAINED, *w);
    }
}

#[cfg(windows)]
pub fn set_power_cap(mode: u32, watts: Option<u32>, confirmed: bool) -> Result<(), String> {
    if mode > 2 {
        return Err("Unknown mode.".into());
    }
    match watts {
        Some(w) if !POWER_CAPS.contains(&w) => return Err("Unsupported power cap.".into()),
        Some(_) if !confirmed => return Err("Power caps need confirmation.".into()),
        _ => {}
    }
    if !present(Acpi::open()?.get(PPT_SUSTAINED)) {
        return Err("This laptop doesn't expose a power limit.".into());
    }
    settings::update(|s| match watts {
        Some(w) => { s.power_caps.insert(mode.to_string(), w); }
        None => { s.power_caps.remove(&mode.to_string()); }
    });
    // Re-applying the mode restores the firmware's limit, then sends the cap if one is set.
    if settings::load().mode == Some(mode) {
        crate::device::apply_mode(mode)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const SILENT: [u8; 16] = [65, 68, 71, 75, 80, 80, 80, 80, 1, 10, 18, 24, 31, 31, 31, 31];
    const BALANCED: [u8; 16] = [30, 62, 66, 70, 74, 78, 78, 78, 10, 18, 24, 31, 46, 54, 54, 54];

    #[test]
    fn resamples_firmware_curves() {
        assert_eq!(resample(&SILENT), [0, 0, 0, 0, 15, 31, 31, 31]);
        let b = resample(&BALANCED);
        assert_eq!(b[0], 10);
        assert_eq!(b[7], 54);
        assert!(b.windows(2).all(|w| w[0] <= w[1]));
    }
    #[test]
    fn guardrails() {
        let min = resample(&SILENT);
        assert!(validate(&resample(&BALANCED), &min).is_ok());
        assert!(validate(&[0, 0, 0, 0, 0, 20, 31, 31], &min).is_err(), "below Silent at 80 °C");
        assert!(validate(&[10, 20, 30, 40, 50, 60, 50, 60], &min).is_err(), "slows down while heating");
        assert!(validate(&[10, 20, 30, 40, 50, 60, 70, 101], &min).is_err());
    }
    #[test]
    fn firmware_swaps_turbo_and_silent() {
        assert_eq!(firmware_index(0), 0);
        assert_eq!(firmware_index(1), 2);
        assert_eq!(firmware_index(2), 1);
    }
}
