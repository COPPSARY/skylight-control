//! "Start with Windows" via the per-user Run key. Starts hidden in the tray.
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const NAME: PCWSTR = w!("Armourless");

pub fn enabled() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn set(on: bool) -> Result<(), String> {
    let r = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd: Vec<u16> = format!("\"{}\" --hidden", exe.display()).encode_utf16().chain(Some(0)).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(cmd.as_ptr().cast()), (cmd.len() * 2) as u32) }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) }
    };
    if r.is_ok() || (!on && !enabled()) { Ok(()) } else { Err(format!("Could not update startup setting ({}).", r.0)) }
}
