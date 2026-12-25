//! Firmware version and links to the manufacturer's official pages for this exact model.
use windows::core::{w, PCWSTR};
use windows::Win32::System::Registry::*;

fn bios_value(name: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 128];
    let mut len = 256u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    }
    .ok()
    .ok()?;
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]).trim().to_string())
}

pub fn bios() -> Option<String> {
    bios_value(w!("BIOSVersion"))
}
pub fn is_asus() -> bool {
    bios_value(w!("BaseBoardManufacturer"))
        .is_some_and(|s| s.to_ascii_uppercase().starts_with("ASUS"))
}
pub fn bios_date() -> Option<String> {
    bios_value(w!("BIOSReleaseDate"))
}
/// Model code such as "G713PV"; letters and digits only, so it is safe in a URL.
pub fn code() -> Option<String> {
    bios_value(w!("BaseBoardProduct"))
        .filter(|c| !c.is_empty() && c.chars().all(|ch| ch.is_ascii_alphanumeric()))
}

/// The user's Downloads folder, wherever they moved it.
pub fn downloads() -> Option<std::path::PathBuf> {
    use windows::Win32::{System::Com::CoTaskMemFree, UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KF_FLAG_DEFAULT}};
    unsafe {
        let raw = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        path.map(Into::into)
    }
}

/// Opens a fixed settings page or official support page; never an arbitrary URL.
pub fn open(page: &str) -> Result<(), String> {
    let target = match page {
        "bluetooth" => "ms-settings:bluetooth".to_string(),
        "sound" => "ms-settings:sound".to_string(),
        "windows-update" => "ms-settings:windowsupdate-optionalupdates".to_string(),
        "razer" => "https://dl.razerzone.com/master-guides/HammerheadHyperSpeedforPS/RazerHammerheadHyperSpeedforPS-en.pdf".to_string(),
        "via" => "https://usevia.app".to_string(),
        "ghub" => "https://www.logitechg.com/innovation/g-hub.html".to_string(),
        "options" => "https://www.logitech.com/software/logi-options-plus.html".to_string(),
        "synapse" => "https://www.razer.com/synapse".to_string(),
        _ => {
    let code = code().ok_or("Model code not found.")?;
    let section = match page { "bios" => "HelpDesk_BIOS", "drivers" => "HelpDesk_Download", _ => return Err("Unknown page.".into()) };
    format!("https://www.asus.com/supportonly/{code}/{section}/")
        }
    };
    let url: Vec<u16> = target.encode_utf16().chain(Some(0)).collect();
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(url.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if r.0 as isize > 32 {
        Ok(())
    } else {
        Err("Could not open the browser.".into())
    }
}

pub fn restart(confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Restart needs confirmation.".into());
    }
    std::process::Command::new("shutdown").args(["/r", "/t", "0"]).spawn().map(|_| ()).map_err(|e| e.to_string())
}
