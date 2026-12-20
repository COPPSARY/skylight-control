//! Firmware version and links to the manufacturer's official pages for this exact model.
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

fn bios_value(name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 128];
    let mut len = 256u32;
    unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("HARDWARE\\DESCRIPTION\\System\\BIOS"), name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }.ok().ok()?;
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]).trim().to_string())
}

pub fn bios() -> Option<String> { bios_value(w!("BIOSVersion")) }
pub fn bios_date() -> Option<String> { bios_value(w!("BIOSReleaseDate")) }
/// Model code such as "GU604VI"; letters and digits only, so it is safe in a URL.
pub fn code() -> Option<String> {
    bios_value(w!("BaseBoardProduct")).filter(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphanumeric()))
}

/// Opens one of two fixed official pages; never an arbitrary URL.
pub fn open(page: &str) -> Result<(), String> {
    let code = code().ok_or("Model code not found.")?;
    let section = match page { "bios" => "HelpDesk_BIOS", "drivers" => "HelpDesk_Download", _ => return Err("Unknown page.".into()) };
    let url: Vec<u16> = format!("https://www.asus.com/supportonly/{code}/{section}/").encode_utf16().chain(Some(0)).collect();
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let r = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(url.as_ptr()), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err("Could not open the browser.".into()) }
}
