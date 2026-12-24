//! Plugged in / on battery rules: per-source mode, auto refresh rate, Optimized GPU.
use crate::{device, display};
use armourless_core::{event::{self, Event}, settings, state::{mode_name, Gpu}};
use serde_json::Value;

/// Refresh rate that suits the power source: lowest on battery, highest plugged in.
pub fn rate_for(ac: bool) -> Option<u32> {
    let d = display::current()?;
    if ac { d.rates.last().copied() } else { d.rates.first().copied() }
}

/// Applies the refresh rule now (used when Auto is switched on).
pub fn apply_auto_hz() -> Result<(), String> {
    let ac = device::ac().ok_or("Power source unknown.")?;
    let hz = rate_for(ac).ok_or("Built-in display is not active.")?;
    if display::current().is_some_and(|d| d.hz == hz) { Ok(()) } else { display::set_hz(hz) }
}

use std::sync::atomic::{AtomicBool, Ordering};
static DISPLAY_WOKE: AtomicBool = AtomicBool::new(false);

// Process-lifetime subscriptions also work while the panel window is closed.
fn watch_display() {
    use std::ffi::c_void;
    use windows::Win32::{Foundation::HANDLE, System::Power::*, UI::WindowsAndMessaging::*};
    unsafe extern "system" fn notify(_: *const c_void, event: u32, data: *const c_void) -> u32 {
        let display_on = event == PBT_POWERSETTINGCHANGE && !data.is_null() && {
            let setting = &*data.cast::<POWERBROADCAST_SETTING>();
            setting.DataLength >= 4 && setting.Data[0] == 1
        };
        if display_on || event == PBT_APMRESUMEAUTOMATIC {
            DISPLAY_WOKE.store(true, Ordering::Release);
        }
        0
    }
    let params = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(notify), Context: std::ptr::null_mut(),
    }));
    let recipient = HANDLE(std::ptr::from_mut(params).cast());
    let display = windows::core::GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
    unsafe {
        let mut handle = std::ptr::null_mut();
        let _ = PowerSettingRegisterNotification(&display, DEVICE_NOTIFY_CALLBACK, recipient, &mut handle);
        let _ = PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, recipient, &mut handle);
    }
}

pub fn start() {
    std::thread::spawn(move || {
        watch_display();
        let mut retries = 0;
        let mut last = device::ac();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if DISPLAY_WOKE.swap(false, Ordering::AcqRel) {
                crate::downloads::wake();
                crate::accessories::wake();
                retries = 3;
            }
            if retries > 0 {
                retries -= 1;
                if device::restore_overdrive().is_ok() {
                    retries = 0;
                    event::post(Event::Changed);
                }
            }
            let now = device::ac();
            if now.is_none() || now == last {
                continue;
            }
            // Ignore a charger that is only half plugged in: require the new state to hold.
            std::thread::sleep(std::time::Duration::from_millis(1500));
            if device::ac() != now {
                continue;
            }
            last = now;
            on_change(now.unwrap());
            retries = 3;
        }
    });
}

fn on_change(ac: bool) {
    crate::accessories::wake();
    let s = settings::load();
    let mut parts = vec![if ac { "Plugged in" } else { "On battery" }.to_string()];

    if let Some(m) = if ac { s.mode_ac } else { s.mode_battery } {
        if device::apply_mode(m).is_ok() {
            parts.push(mode_name(m).into());
        }
    }
    if s.auto_hz {
        if let Some(hz) = rate_for(ac) {
            if display::current().is_some_and(|d| d.hz != hz) && display::set_hz(hz).is_ok() {
                parts.push(format!("{hz} Hz"));
            }
        }
    }
    let mut ask_eco = false;
    if s.auto_gpu {
        match (ac, device::gpu_now()) {
            // Turning the GPU on is safe: do it silently.
            (true, Some(Gpu::Eco)) => {
                if device::set_gpu(Gpu::Standard, true).is_ok() {
                    parts.push("GPU on".into());
                }
            }
            // Turning it off can close apps using it: ask in the panel.
            (false, Some(Gpu::Standard)) => ask_eco = true,
            _ => {}
        }
    }

    event::feedback("power", parts.join(" · "), ac as u32);
    if ask_eco {
        event::post(Event::Ask("gpu-auto-eco", Value::Null));
    }
}

pub fn set_auto_hz(on: bool) -> Result<(), String> {
    settings::update(|s| s.auto_hz = on);
    if on { apply_auto_hz() } else { Ok(()) }
}

/// Turning Auto on applies it right away. The panel confirms before calling with `confirmed`.
pub fn set_auto_gpu(on: bool, confirmed: bool) -> Result<(), String> {
    if !on {
        settings::update(|s| s.auto_gpu = false);
        return Ok(());
    }
    if !confirmed {
        return Err("Auto GPU needs confirmation.".into());
    }
    let gpu = device::gpu_now();
    if gpu == Some(Gpu::Ultimate) {
        return Err("Switch to Standard and restart first, then choose Auto.".into());
    }
    settings::update(|s| s.auto_gpu = true);
    match (device::ac(), gpu) {
        (Some(true), Some(Gpu::Eco)) => device::set_gpu(Gpu::Standard, true).map(|_| ()),
        (Some(false), Some(Gpu::Standard)) => device::set_gpu(Gpu::Eco, true).map(|_| ()),
        _ => Ok(()),
    }
}
