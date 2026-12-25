//! What Windows offers on every computer: its own power mode, and the boost of the processor.
use super::{system, Has, Laptop, Sensors};
use control_core::{settings, state::{BALANCED, SILENT, TURBO}};
use windows::core::{s, w, GUID};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::*;

const EFFICIENT: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const FAST: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);
/// The only plan that has power modes.
const PLAN: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
const BOOST: GUID = GUID::from_u128(0xbe337238_0d82_4146_a960_4f3749d470c7);
/// How Windows comes: boosts as much as it likes.
const USUAL: u32 = 2;

/// For a computer without a provider of its own.
pub struct Any;

impl Laptop for Any {
    fn sensors(&self) -> Sensors {
        let card = system::graphics();
        Sensors { gpu_temp: card.0, gpu_fan: card.1, ..Default::default() }
    }
    fn has(&self) -> Has {
        Has { mode: power_mode().is_some(), ..Default::default() }
    }
    fn mode(&self) -> Option<u32> {
        power_mode()
    }
    fn remembers(&self) -> bool {
        true
    }
    fn set_mode(&self, mode: u32) -> Result<(), String> {
        set_power_mode(mode)?;
        if power_mode() == Some(mode) { Ok(()) } else { Err("Windows did not change its power mode.".into()) }
    }
}

fn plan() -> Option<GUID> {
    unsafe {
        let mut at = std::ptr::null_mut();
        PowerGetActiveScheme(None, &mut at).ok().ok()?;
        let plan = at.as_ref().copied();
        LocalFree(Some(HLOCAL(at.cast())));
        plan
    }
}

/// Neither is in the documentation, but the settings of Windows use them.
fn overlay(name: windows::core::PCSTR) -> Option<unsafe extern "system" fn(*mut GUID) -> u32> {
    unsafe {
        let lib = LoadLibraryW(w!("powrprof.dll")).ok()?;
        GetProcAddress(lib, name).map(|f| std::mem::transmute(f))
    }
}

fn mode_of(g: GUID) -> u32 {
    match g {
        EFFICIENT => SILENT,
        FAST => TURBO,
        _ => BALANCED,
    }
}

/// None where the plan has no modes.
fn power_mode() -> Option<u32> {
    let get = overlay(s!("PowerGetActualOverlayScheme")).filter(|_| plan() == Some(PLAN))?;
    let mut now = GUID::zeroed();
    (unsafe { get(&mut now) } == 0).then(|| mode_of(now))
}

pub fn set_power_mode(mode: u32) -> Result<(), String> {
    let mut to = match mode {
        TURBO => FAST,
        SILENT => EFFICIENT,
        BALANCED => GUID::zeroed(),
        _ => return Err("Unknown mode.".into()),
    };
    let set = overlay(s!("PowerSetActiveOverlayScheme")).ok_or("This Windows has no power modes.")?;
    match unsafe { set(&mut to) } {
        0 => Ok(()),
        code => Err(format!("Windows refused the power mode (code {code}).")),
    }
}

/// Whether the processor may go faster than its base speed. None if Windows does not say.
pub fn boost() -> Option<bool> {
    read_boost().map(|v| v != 0)
}

fn read_boost() -> Option<u32> {
    let (plan, mut now) = (plan()?, 0);
    unsafe { PowerReadACValueIndex(None, Some(&plan), Some(&PROCESSOR), Some(&BOOST), &mut now) }.ok().ok()?;
    Some(now)
}

pub fn set_boost(on: bool) -> Result<(), String> {
    let now = read_boost().ok_or("Windows doesn't offer the processor boost here.")?;
    if (now != 0) == on {
        return Ok(());
    }
    // There are several kinds of on. The one that was there comes back.
    if !on {
        settings::try_update(|s| s.boost = Some(now))?;
    }
    write_boost(if on { settings::load().boost.filter(|b| (1..=6).contains(b)).unwrap_or(USUAL) } else { 0 })?;
    if boost() == Some(on) { Ok(()) } else { Err("The processor boost did not change.".into()) }
}

fn write_boost(to: u32) -> Result<(), String> {
    let plan = plan().ok_or("No power plan is active.")?;
    let why = |e: windows::core::Error| format!("Windows refused the processor boost: {}", e.message());
    unsafe {
        PowerWriteACValueIndex(None, &plan, Some(&PROCESSOR), Some(&BOOST), to).ok().map_err(why)?;
        if PowerWriteDCValueIndex(None, &plan, Some(&PROCESSOR), Some(&BOOST), to) != 0 {
            return Err("Windows refused the processor boost on battery.".into());
        }
        // Only then does it count.
        PowerSetActiveScheme(None, Some(&plan)).ok().map_err(why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_of_windows() {
        assert_eq!((mode_of(EFFICIENT), mode_of(FAST), mode_of(GUID::zeroed())), (SILENT, TURBO, BALANCED));
        assert!(set_power_mode(3).is_err());
    }
    #[test]
    #[ignore = "Writes this computer's own values back"]
    fn windows_takes_what_it_has() {
        let (mode, boost) = (power_mode(), read_boost());
        println!("{mode:?} {boost:?} {:?} {:?}", system::graphics(), system::memory());
        if let Some(m) = mode {
            Any.set_mode(m).unwrap();
        }
        write_boost(boost.unwrap()).unwrap();
        assert_eq!((power_mode(), read_boost()), (mode, boost));
    }
}
