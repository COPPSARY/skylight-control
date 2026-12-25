//! Custom fan curves per mode. The firmware restores its factory curve whenever the
//! mode changes, so they are sent again after every mode change and at startup.
use crate::laptop::{self, Laptop};
use control_core::{fans::*, settings};

pub fn curves(mode: u32) -> Result<Curves, String> {
    let laptop = laptop::open().laptop;
    let saved = settings::load().fan_curves.get(&mode.to_string()).cloned();
    let ([cpu, gpu], quiet) = (laptop.curves(mode)?, laptop.curves(2)?);
    let fan = |came, quiet, custom| Fan { factory: resample(came), min: resample(quiet), custom };
    Ok(Curves {
        mode, grid: GRID, cpu: fan(&cpu, &quiet[0], saved.as_ref().map(|c| c.cpu)), gpu: fan(&gpu, &quiet[1], saved.map(|c| c.gpu)),
    })
}

/// Sends the saved custom curve for `mode`, if any. Called right after the mode is applied.
pub fn apply_saved(laptop: &dyn Laptop, mode: u32) {
    if let Some(c) = settings::load().fan_curves.get(&mode.to_string()) {
        let _ = laptop.set_curves(&[to_buffer(&c.cpu), to_buffer(&c.gpu)]);
    }
}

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

pub fn apply_power_cap(laptop: &dyn Laptop, mode: u32) {
    if let Some(w) = settings::load().power_caps.get(&mode.to_string()) {
        let _ = laptop.set_cap(*w);
    }
}

pub fn set_power_cap(mode: u32, watts: Option<u32>, confirmed: bool) -> Result<(), String> {
    if mode > 2 {
        return Err("Unknown mode.".into());
    }
    match watts {
        Some(w) if !POWER_CAPS.contains(&w) => return Err("Unsupported power cap.".into()),
        Some(_) if !confirmed => return Err("Power caps need confirmation.".into()),
        _ => {}
    }
    if !laptop::open().laptop.has().cap {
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
