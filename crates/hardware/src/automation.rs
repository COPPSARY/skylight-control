//! Plugged in / on battery rules: per-source mode, auto refresh rate, Optimized GPU.
use crate::{device, display};
use armourless_core::{event::{self, Event}, settings, state::{mode_name, Gpu}};
use serde_json::Value;
use std::{sync::{mpsc::{channel, Receiver, Sender}, OnceLock}, time::Duration};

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

/// Something Windows told us about, in place of asking it again and again.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wake {
    /// The screen came on or the laptop woke up, and firmware may have forgotten things.
    Up,
    /// The charger was plugged in or pulled out.
    Power,
}
static WAKE: OnceLock<Sender<Wake>> = OnceLock::new();

/// Tells about both for as long as the process lives, and about the state now right away.
fn watch() {
    use std::ffi::c_void;
    use windows::core::GUID;
    use windows::Win32::{Foundation::HANDLE, System::Power::*, UI::WindowsAndMessaging::*};
    const DISPLAY: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
    const SOURCE: GUID = GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
    unsafe extern "system" fn notify(_: *const c_void, event: u32, data: *const c_void) -> u32 {
        let wake = match event {
            PBT_APMRESUMEAUTOMATIC => Some(Wake::Up),
            PBT_POWERSETTINGCHANGE if !data.is_null() => {
                let setting = unsafe { &*data.cast::<POWERBROADCAST_SETTING>() };
                match setting.PowerSetting {
                    SOURCE => Some(Wake::Power),
                    DISPLAY if setting.DataLength >= 4 && setting.Data[0] == 1 => Some(Wake::Up),
                    _ => None,
                }
            }
            _ => None,
        };
        if let (Some(wake), Some(tx)) = (wake, WAKE.get()) {
            let _ = tx.send(wake);
        }
        0
    }
    let params = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(notify), Context: std::ptr::null_mut() }));
    let recipient = HANDLE(std::ptr::from_mut(params).cast());
    let mut handle = std::ptr::null_mut();
    unsafe {
        for setting in [DISPLAY, SOURCE] {
            let _ = PowerSettingRegisterNotification(&setting, DEVICE_NOTIFY_CALLBACK, recipient, &mut handle);
        }
        let _ = PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, recipient, &mut handle);
    }
}

/// A charger that is only half plugged in comes and goes. Waits until it is quiet
/// and says whether the laptop also woke up.
fn settle(first: Wake, rx: &Receiver<Wake>, quiet: Duration) -> bool {
    let mut up = first == Wake::Up;
    while let Ok(next) = rx.recv_timeout(quiet) {
        up |= next == Wake::Up;
    }
    up
}

pub fn start() {
    let (tx, rx) = channel();
    let _ = WAKE.set(tx);
    std::thread::spawn(move || {
        let mut last = device::ac();
        watch();
        while let Ok(first) = rx.recv() {
            if settle(first, &rx, Duration::from_millis(1500)) {
                crate::downloads::wake();
                crate::accessories::wake();
            }
            let now = device::ac();
            if let Some(ac) = now.filter(|_| now != last) {
                last = now;
                on_change(ac);
            }
            // The panel may need a moment before it takes the setting.
            for _ in 0..3 {
                if device::restore_overdrive().is_ok() {
                    event::post(Event::Changed);
                    break;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_loose_plug_is_one_change() {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for wake in [Wake::Power, Wake::Power, Wake::Up, Wake::Power] {
                std::thread::sleep(Duration::from_millis(10));
                let _ = tx.send(wake);
            }
        });
        assert!(settle(Wake::Power, &rx, Duration::from_millis(200)));
        assert!(rx.try_recv().is_err(), "nothing is left over");
        assert!(!settle(Wake::Power, &rx, Duration::from_millis(1)));
    }
    #[test]
    #[ignore = "Listens to this computer's power state"]
    fn windows_tells_by_itself() {
        let (tx, rx) = channel();
        WAKE.set(tx).unwrap();
        watch();
        let told: Vec<_> = std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(1)).ok()).collect();
        println!("{told:?}");
        assert!(told.contains(&Wake::Power) && told.contains(&Wake::Up));
    }
}
