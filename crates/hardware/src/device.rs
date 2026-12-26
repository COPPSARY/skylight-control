//! Laptop state and controls. Every write goes through here, serialized by LOCK.
use crate::laptop::{self, windows as system_mode, Laptop};
use control_core::{settings, state::{Gpu, State}};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

pub fn model() -> String {
    crate::support::model()
}

pub fn ac() -> Option<bool> {
    power().1
}

pub fn power() -> (Option<u8>, Option<bool>) {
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
    s.support = crate::support::page().map(|p| p.0.into());
    s.power_cap = saved.mode.and_then(|m| saved.power_caps.get(&m.to_string()).copied());
    s.boost = system_mode::boost();
    let laptop::Open { laptop, own, trouble, offer } = laptop::open();
    (s.own, s.driver, s.offer) = (own, trouble, offer.map(Into::into));
    let (read, has) = (laptop.sensors(), laptop.has());
    s.sensors = read != laptop::Sensors::default();
    if !own || !s.sensors {
        s.sensors = false;
        (s.load, s.memory) = (laptop::system::load(), laptop::system::memory());
    }
    (s.cpu_temp, s.gpu_temp, s.cpu_fan, s.gpu_fan) = (read.cpu_temp, read.gpu_temp, read.cpu_fan, read.gpu_fan);
    if own && (s.gpu_temp, s.gpu_fan) == (None, None) {
        // Not every maker tells about the graphics card, but its own driver does.
        (s.gpu_temp, s.gpu_fan) = laptop::system::graphics();
    }
    s.mode_supported = has.mode;
    s.mode = laptop.mode().or(saved.mode).filter(|_| has.mode);
    s.curves_supported = has.curves;
    s.custom_fans &= has.curves;
    (s.mode_lacks, s.gpu_lacks) = (has.lacks, has.gpu_lacks);
    (s.charge_supported, s.charge_care) = (has.charge, has.care);
    s.charge_limit = has.limit.or(saved.charge_limit).filter(|_| has.charge);
    s.overdrive = has.overdrive;
    s.power_cap_supported = has.cap;
    (s.gpu, s.gpu_restart_pending) = (has.gpu, has.restart);
    s
}

/// Sends a mode, and on top of it what the user made of it. The firmware just restored its own.
fn send_mode(laptop: &dyn Laptop, own: bool, mode: u32) -> Result<(), String> {
    laptop.set_mode(mode)?;
    if own {
        crate::fans::apply_saved(laptop, mode);
        crate::fans::apply_power_cap(laptop, mode);
        // Keeps the Windows power mode in step. Not every plan has one.
        let _ = system_mode::set_power_mode(mode);
    }
    Ok(())
}

pub fn apply_mode(mode: u32) -> Result<(), String> {
    if mode > 2 {
        return Err("Unknown mode.".into());
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let open = laptop::open();
    send_mode(&*open.laptop, open.own, mode)?;
    settings::update(|s| s.mode = Some(mode));
    Ok(())
}

/// The mode for this power source, unless the computer changes to it by itself.
pub fn mode_for(ac: bool) -> Option<u32> {
    let saved = settings::load();
    let mode = if ac { saved.mode_ac } else { saved.mode_battery }?;
    (!laptop::open().laptop.remembers()).then_some(mode)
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

/// The mode it is in now, and which ones it lacks, for the keys that go on from there.
pub fn mode_now() -> (u32, [bool; 3]) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let laptop = laptop::open().laptop;
    (laptop.mode().or(settings::load().mode).unwrap_or(0), laptop.has().lacks)
}

pub fn set_boost(on: bool) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    system_mode::set_boost(on)
}

/// Current GPU mode without the rest of the state.
pub fn gpu_now() -> Option<Gpu> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    laptop::open().laptop.has().gpu
}

pub fn set_charge_limit(limit: u32) -> Result<(), String> {
    if !(50..=100).contains(&limit) {
        return Err("Charge limit must be between 50% and 100%.".into());
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    laptop::open().laptop.set_charge(limit)?;
    settings::update(|s| s.charge_limit = Some(limit));
    Ok(())
}

pub fn set_overdrive(on: bool) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    laptop::open().laptop.set_overdrive(on)?;
    settings::update(|s| s.overdrive = Some(on));
    Ok(())
}

pub fn restore_overdrive() -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(on) = settings::load().overdrive else { return Ok(()) };
    let laptop = laptop::open().laptop;
    match laptop.has().overdrive {
        Some(now) if now == on => Ok(()),
        Some(_) => laptop.set_overdrive(on),
        None => Err("Panel overdrive unavailable.".into()),
    }
}

/// Returns true when a restart is needed to finish the switch.
pub fn set_gpu(target: Gpu, confirmed: bool) -> Result<bool, String> {
    if !confirmed {
        return Err("GPU changes need confirmation.".into());
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    laptop::open().laptop.set_gpu(target)
}

/// Firmware forgets write-only values on some models after a restart; re-send what the user chose.
pub fn reapply_saved() {
    let saved = settings::load();
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let laptop::Open { laptop, own, .. } = laptop::open();
    if own {
        let source_mode = match ac() {
            Some(true) => saved.mode_ac,
            Some(false) => saved.mode_battery,
            None => None,
        };
        if let Some(m) = source_mode.or(saved.mode).filter(|_| !laptop.remembers()) {
            settings::update(|s| s.mode = Some(m));
            let _ = send_mode(&*laptop, own, m);
        }
        if let Some(c) = saved.charge_limit {
            let _ = laptop.set_charge(c);
        }
    }
    drop(laptop);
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
    let open = laptop::open();
    if let Some(why) = open.trouble {
        println!("{why}");
    }
    println!("{:?}\n{:?}", open.laptop.sensors(), open.laptop.has());
    open.laptop.probe();
}
