//! Laptop state and controls. Every write goes through here, serialized by LOCK.
use crate::acpi::*;
use control_core::{settings, state::{Gpu, State, SILENT, TURBO}};
use std::sync::{Mutex, OnceLock};

static LOCK: Mutex<()> = Mutex::new(());
/// MUX value seen when Skylight Control started; a different current value means a restart is pending.
static BOOT_MUX: OnceLock<Option<u32>> = OnceLock::new();

pub fn model() -> String {
        {
        use windows::{core::w, Win32::System::Registry::*};
        let mut buf = [0u16; 256];
        let mut len = 512u32;
        let ok = unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, w!("HARDWARE\\DESCRIPTION\\System\\BIOS"), w!("SystemProductName"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
        };
        if ok.is_ok() {
            let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
            let name = String::from_utf16_lossy(&buf[..end]);
            // Some makers repeat the code: "ROG Strix G713PV_G713PV" -> "ROG Strix G713PV"
            return name.split('_').next().unwrap_or(&name).trim().to_string();
        }
    }
    "Unknown laptop".into()
}

fn gpu_mode(eco: Option<u32>, mux: Option<u32>) -> Option<Gpu> {
    match (mux, eco) {
        (Some(0), _) => Some(Gpu::Ultimate),
        (_, Some(1)) => Some(Gpu::Eco),
        (_, Some(_)) | (Some(_), None) => Some(Gpu::Standard),
        _ => None,
    }
}

pub fn ac() -> Option<bool> {
    power().1
}

fn power() -> (Option<u8>, Option<bool>) {
    use windows::Win32::System::Power::*;
    let mut p = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut p) }.is_err() {
        return (None, None);
    }
    let battery = (p.BatteryLifePercent <= 100 && p.BatteryFlag & 128 == 0).then_some(p.BatteryLifePercent);
    let ac = (p.ACLineStatus <= 1).then_some(p.ACLineStatus == 1);
    (battery, ac)
}

pub fn state() -> State {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let saved = settings::load();
    let (battery, ac) = power();
    let mut s = State { model: model(), battery, ac, display: crate::display::current(), power: crate::battery::read(), autostart: crate::startup::enabled(), skylight: control_core::skylight::added(), ..Default::default() };
    s.greet = !saved.quiet;
    s.auto_hz = saved.auto_hz;
    s.auto_gpu = saved.auto_gpu;
    s.custom_fans = saved.mode.is_some_and(|m| saved.fan_curves.contains_key(&m.to_string()));
    s.keyboard_supported = crate::keyboard::available();
    s.keyboard = saved.keyboard.filter(|_| s.keyboard_supported);
    s.lighting = saved.lighting.filter(|_| s.keyboard_supported);
    s.fn_lock = saved.fn_lock.filter(|_| s.keyboard_supported);
    s.mic_muted = crate::mic::muted();
    s.bios = crate::support::bios();
    s.bios_date = crate::support::bios_date();
    s.model_code = crate::support::code();
    s.power_cap = saved.mode.and_then(|m| saved.power_caps.get(&m.to_string()).copied());
    let acpi = match Acpi::open() {
        Ok(a) => a,
        Err(e) => {
            s.driver = Some(e);
            return s;
        }
    };
    let temp = |id| value(acpi.get(id)).filter(|t| (1..=110).contains(t));
    let fan = |id| value(acpi.get(id)).map(|v| v * 100);
    s.cpu_temp = temp(CPU_TEMP);
    s.gpu_temp = temp(GPU_TEMP);
    s.cpu_fan = fan(CPU_FAN);
    s.gpu_fan = fan(GPU_FAN);
    s.mode_supported = present(acpi.get(PERF_MODE));
    s.mode = saved.mode.filter(|_| s.mode_supported);
    s.charge_supported = present(acpi.get(CHARGE_LIMIT));
    s.charge_limit = saved.charge_limit.filter(|_| s.charge_supported);
    s.overdrive = value(acpi.get(OVERDRIVE)).map(|v| v == 1);
    s.power_cap_supported = present(acpi.get(PPT_SUSTAINED));
    let mux = value(acpi.get(GPU_MUX));
    let boot = *BOOT_MUX.get_or_init(|| mux);
    s.gpu = gpu_mode(value(acpi.get(GPU_ECO)), mux);
    s.gpu_restart_pending = mux.is_some() && boot != mux;
    s
}

fn set_windows_power_mode(mode: u32) {
    // Keep the Windows power-mode slider in step with the firmware preset.
    use windows::{core::{s, w}, Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW}};
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    type SetOverlay = unsafe extern "system" fn(*const Guid) -> u32;
    let g = match mode {
        TURBO => Guid(0xded574b5, 0x45a0, 0x4f42, [0x87, 0x37, 0x46, 0x34, 0x5c, 0x09, 0xc2, 0x38]), // best performance
        SILENT => Guid(0x961cc777, 0x2547, 0x4f9d, [0x81, 0x74, 0x7d, 0x86, 0x18, 0x1b, 0x8a, 0x7a]), // best efficiency
        _ => Guid(0, 0, 0, [0; 8]),                                                                  // balanced
    };
    unsafe {
        let Ok(lib) = LoadLibraryW(w!("powrprof.dll")) else { return };
        if let Some(f) = GetProcAddress(lib, s!("PowerSetActiveOverlayScheme")) {
            let f: SetOverlay = std::mem::transmute(f);
            f(&g);
        }
    }
}

pub fn apply_mode(mode: u32) -> Result<(), String> {
    if mode > 2 {
        return Err("Unknown mode.".into());
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let acpi = Acpi::open()?;
    acpi.set(PERF_MODE, mode)?;
    // The firmware just restored its own curve for this mode; send ours on top.
    crate::fans::apply_saved(&acpi, mode);
    crate::fans::apply_power_cap(&acpi, mode);
    set_windows_power_mode(mode);
    settings::update(|s| s.mode = Some(mode));
    Ok(())
}

/// A mode the user picked: also remembered for the current power source.
pub fn set_mode(mode: u32) -> Result<(), String> {
    apply_mode(mode)?;
    let ac = ac();
    settings::update(|s| match ac {
        Some(true) => s.mode_ac = Some(mode),
        Some(false) => s.mode_battery = Some(mode),
        None => {}
    });
    Ok(())
}

/// Current GPU mode without the rest of the state.
pub fn gpu_now() -> Option<Gpu> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let acpi = Acpi::open().ok()?;
    gpu_mode(value(acpi.get(GPU_ECO)), value(acpi.get(GPU_MUX)))
}

pub fn set_charge_limit(limit: u32) -> Result<(), String> {
    if !(50..=100).contains(&limit) {
        return Err("Charge limit must be between 50% and 100%.".into());
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    Acpi::open()?.set(CHARGE_LIMIT, limit)?;
    settings::update(|s| s.charge_limit = Some(limit));
    Ok(())
}

pub fn set_overdrive(on: bool) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let acpi = Acpi::open()?;
    write_overdrive(&acpi, on)?;
    settings::update(|s| s.overdrive = Some(on));
    Ok(())
}

fn write_overdrive(acpi: &Acpi, on: bool) -> Result<(), String> {
    acpi.set(OVERDRIVE, on as u32)?;
    match value(acpi.get(OVERDRIVE)) {
        Some(v) if v == on as u32 => Ok(()),
        _ => Err("Overdrive did not change.".into()),
    }
}

pub fn restore_overdrive() -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(on) = settings::load().overdrive else { return Ok(()) };
    let acpi = Acpi::open()?;
    match value(acpi.get(OVERDRIVE)) {
        Some(v) if v == on as u32 => Ok(()),
        Some(0 | 1) => write_overdrive(&acpi, on),
        _ => Err("Panel overdrive unavailable.".into()),
    }
}

/// Returns true when a restart is needed to finish the switch.
pub fn set_gpu(target: Gpu, confirmed: bool) -> Result<bool, String> {
    if !confirmed {
        return Err("GPU changes need confirmation.".into());
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let acpi = Acpi::open()?;
    let eco = value(acpi.get(GPU_ECO));
    let mux = value(acpi.get(GPU_MUX));
    match target {
        Gpu::Eco => {
            if mux == Some(0) {
                return Err("Switch to Standard and restart before using Eco.".into());
            }
            acpi.set(GPU_ECO, 1)?;
            Ok(false)
        }
        Gpu::Standard => {
            if eco == Some(1) {
                acpi.set(GPU_ECO, 0)?;
            }
            if mux == Some(0) {
                acpi.set(GPU_MUX, 1)?;
                return Ok(true);
            }
            Ok(false)
        }
        Gpu::Ultimate => {
            if mux.is_none() {
                return Err("This laptop has no MUX switch.".into());
            }
            if eco == Some(1) {
                acpi.set(GPU_ECO, 0)?;
            }
            acpi.set(GPU_MUX, 0)?;
            Ok(true)
        }
    }
}

/// Firmware forgets write-only values on some models after a restart; re-send what the user chose.
pub fn reapply_saved() {
    let saved = settings::load();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(acpi) = Acpi::open() else { return };
    let source_mode = match ac() {
        Some(true) => saved.mode_ac,
        Some(false) => saved.mode_battery,
        None => None,
    };
    if let Some(m) = source_mode.or(saved.mode) {
        settings::update(|s| s.mode = Some(m));
        if acpi.set(PERF_MODE, m).is_ok() {
            crate::fans::apply_saved(&acpi, m);
            crate::fans::apply_power_cap(&acpi, m);
            set_windows_power_mode(m);
        }
    }
    if let Some(c) = saved.charge_limit {
        let _ = acpi.set(CHARGE_LIMIT, c);
    }
    drop(_g);
    if saved.auto_hz {
        let _ = crate::automation::apply_auto_hz();
    }
    let _ = restore_overdrive();
    if let Some(l) = saved.lighting {
        let _ = crate::keyboard::set_lighting(l);
    }
    if let Some(k) = saved.keyboard {
        let _ = crate::keyboard::set_brightness(k);
    }
}

pub fn probe() {
    let acpi = match Acpi::open() {
        Ok(a) => a,
        Err(e) => return println!("{e}"),
    };
    for (n, id) in [("perf", PERF_MODE), ("gpu_eco", GPU_ECO), ("gpu_mux", GPU_MUX), ("charge", CHARGE_LIMIT), ("overdrive", OVERDRIVE), ("cpu_fan", CPU_FAN), ("gpu_fan", GPU_FAN), ("cpu_temp", CPU_TEMP), ("gpu_temp", GPU_TEMP)] {
        println!("{n:10} {id:#010x} -> {:#010x}", acpi.get(id));
    }
    for (n, id) in [("fn_lock", 0x0010_0023u32), ("ppt_a0", 0x0012_00A0), ("ppt_a1", 0x0012_00A1), ("ppt_b0", 0x0012_00B0), ("ppt_b1", 0x0012_00B1), ("ppt_c0", 0x0012_00C0), ("ppt_c1", 0x0012_00C1), ("ppt_c2", 0x0012_00C2), ("nv_boost", 0x0012_00C0)] {
        println!("{n:10} {id:#010x} -> {:#010x}", acpi.get(id));
    }
    for (n, id) in [("cpu_curve", CPU_CURVE), ("gpu_curve", GPU_CURVE), ("mid_curve", MID_CURVE)] {
        for (label, arg) in [("balanced", 0), ("turbo(2)", 2), ("silent(1)", 1)] {
            println!("{n:10} {label:10} -> {:?}", acpi.get_buffer(id, arg));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gpu_modes() {
        assert_eq!(gpu_mode(Some(0), Some(1)), Some(Gpu::Standard));
        assert_eq!(gpu_mode(Some(1), Some(1)), Some(Gpu::Eco));
        assert_eq!(gpu_mode(Some(0), Some(0)), Some(Gpu::Ultimate));
        assert_eq!(gpu_mode(None, None), None);
    }
}
