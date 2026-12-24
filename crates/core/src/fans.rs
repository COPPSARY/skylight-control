//! Fan curves and their guardrails, taken from the laptop's own firmware.
//!
//! Firmware curve buffer: 8 temperatures (°C, ascending) then 8 fan speeds (%).
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Custom curves use one fixed temperature grid so points line up across fans and modes.
pub const GRID: [u8; 8] = [30, 40, 50, 60, 70, 80, 90, 100];

/// Power caps only ever lower the limit, so they can make the laptop slower but never hotter.
pub const POWER_CAPS: [u32; 3] = [45, 35, 25];

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Custom {
    pub cpu: [u8; 8],
    pub gpu: [u8; 8],
}
pub type Saved = BTreeMap<String, Custom>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Fan {
    /// Factory curve resampled onto GRID.
    pub factory: [u8; 8],
    /// Lowest allowed speed at each grid point: the factory Silent curve.
    pub min: [u8; 8],
    pub custom: Option<[u8; 8]>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Curves {
    pub mode: u32,
    pub grid: [u8; 8],
    pub cpu: Fan,
    pub gpu: Fan,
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
pub fn resample(buf: &[u8; 16]) -> [u8; 8] {
    GRID.map(|t| speed_at(buf, t).min(100))
}
pub fn to_buffer(speeds: &[u8; 8]) -> [u8; 16] {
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
}
