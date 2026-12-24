//! Custom fan curves per mode. The firmware restores its factory curve whenever the
//! mode changes, so they are sent again after every mode change and at startup.
use crate::acpi::*;
use armourless_core::{fans::*, settings};

/// Our modes are 0 Balanced, 1 Turbo, 2 Silent; the firmware's curve table swaps the last two.
fn firmware_index(mode: u32) -> u32 {
    match mode { 1 => 2, 2 => 1, _ => 0 }
}

fn factory(acpi: &Acpi, id: u32, mode: u32) -> Result<[u8; 16], String> {
    acpi.get_buffer(id, firmware_index(mode)).filter(|b| b[..8].iter().any(|t| *t > 0)).ok_or_else(|| "This laptop doesn't expose fan curves.".into())
}

pub fn curves(mode: u32) -> Result<Curves, String> {
    let acpi = Acpi::open()?;
    let saved = settings::load().fan_curves.get(&mode.to_string()).cloned();
    let fan = |id, custom: Option<[u8; 8]>| -> Result<Fan, String> {
        Ok(Fan { factory: resample(&factory(&acpi, id, mode)?), min: resample(&factory(&acpi, id, 2)?), custom })
    };
    Ok(Curves { mode, grid: GRID, cpu: fan(CPU_CURVE, saved.as_ref().map(|c| c.cpu))?, gpu: fan(GPU_CURVE, saved.map(|c| c.gpu))? })
}

/// Sends the saved custom curve for `mode`, if any. Called right after the mode is applied.
pub fn apply_saved(acpi: &Acpi, mode: u32) {
    if let Some(c) = settings::load().fan_curves.get(&mode.to_string()) {
        let _ = acpi.set_buffer(CPU_CURVE, &to_buffer(&c.cpu));
        let _ = acpi.set_buffer(GPU_CURVE, &to_buffer(&c.gpu));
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

pub fn apply_power_cap(acpi: &Acpi, mode: u32) {
    if let Some(w) = settings::load().power_caps.get(&mode.to_string()) {
        let _ = acpi.set(PPT_SUSTAINED, *w);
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
    #[test]
    fn firmware_swaps_turbo_and_silent() {
        assert_eq!(firmware_index(0), 0);
        assert_eq!(firmware_index(1), 2);
        assert_eq!(firmware_index(2), 1);
    }
}
