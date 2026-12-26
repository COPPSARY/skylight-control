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
    maker().is_some_and(|s| s.to_ascii_uppercase().starts_with("ASUS"))
}
/// Who built it. On a desktop put together from parts, that is the maker of its board.
pub fn maker() -> Option<String> {
    [w!("SystemManufacturer"), w!("BaseBoardManufacturer")].into_iter().filter_map(bios_value).find(|m| named(m))
}

/// What some makers leave in the firmware instead of a name.
fn named(s: &str) -> bool {
    let s = s.to_lowercase();
    !s.is_empty() && !["o.e.m", "default string", "system product name", "system manufacturer", "system version", "not applicable", "undefined", "invalid"].iter().any(|no| s.contains(no))
}

fn tidy(maker: &str, family: Option<String>, version: Option<String>, product: Option<String>, board: Option<String>) -> String {
    // The product is only a code at Lenovo. The name is where others have a version.
    let first = if maker.to_uppercase().starts_with("LENOVO") { version.or(family) } else { None };
    let name = [first, product, board].into_iter().flatten().find(|n| named(n));
    // Some repeat the code: "ROG Strix G713PV_G713PV" -> "ROG Strix G713PV"
    name.and_then(|n| n.split('_').next().map(|n| n.trim().to_string())).unwrap_or_else(|| "This computer".into())
}
pub fn model() -> String {
    let get = bios_value;
    tidy(
        &maker().unwrap_or_default(), get(w!("SystemFamily")), get(w!("SystemVersion")), get(w!("SystemProductName")), get(w!("BaseBoardProduct")),
    )
}

/// Makers without a page for each model here: how the firmware starts their name, how they call themselves, and where they help.
const PAGES: &[(&str, &str, &str)] = &[
    ("ACER", "Acer", "https://www.acer.com/support"),
    ("ALIENWARE", "Alienware", "https://www.dell.com/support/home"),
    ("ASROCK", "ASRock", "https://www.asrock.com/support/index.asp"),
    ("AYANEO", "AYANEO", "https://www.ayaneo.com"),
    ("DELL", "Dell", "https://www.dell.com/support/home"),
    ("DYNABOOK", "Dynabook", "https://support.dynabook.com"),
    ("ELUKTRONICS", "Eluktronics", "https://www.eluktronics.com"),
    ("FRAMEWORK", "Framework", "https://frame.work/support"),
    ("FUJITSU", "Fujitsu", "https://www.fujitsu.com/global/support/"),
    ("GIGABYTE", "Gigabyte", "https://www.gigabyte.com/Support"),
    ("GPD", "GPD", "https://www.gpd.hk"),
    ("HEWLETT-PACKARD", "HP", "https://support.hp.com/drivers"),
    ("HONOR", "Honor", "https://www.honor.com/global/support/"),
    ("HP", "HP", "https://support.hp.com/drivers"),
    ("HUAWEI", "Huawei", "https://consumer.huawei.com/en/support/"),
    ("LENOVO", "Lenovo", "https://pcsupport.lenovo.com"),
    ("LG ELECTRONICS", "LG", "https://www.lg.com/support"),
    ("MICRO-STAR", "MSI", "https://www.msi.com/support"),
    ("MICROSOFT", "Microsoft", "https://support.microsoft.com/surface"),
    ("MSI", "MSI", "https://www.msi.com/support"),
    ("NOVACUSTOM", "NovaCustom", "https://novacustom.com/support/"),
    ("PANASONIC", "Panasonic", "https://na.panasonic.com/us/support"),
    ("PC SPECIALIST", "PCSpecialist", "https://www.pcspecialist.co.uk/support/"),
    ("PCSPECIALIST", "PCSpecialist", "https://www.pcspecialist.co.uk/support/"),
    ("RAZER", "Razer", "https://mysupport.razer.com"),
    ("SAMSUNG", "Samsung", "https://www.samsung.com/support"),
    ("SCHENKER", "Schenker", "https://www.xmg.gg/en/support/"),
    ("STAR LABS", "Star Labs", "https://support.starlabs.systems"),
    ("SYSTEM76", "System76", "https://support.system76.com"),
    ("TIMI", "Xiaomi", "https://www.mi.com/global/support"),
    ("TOSHIBA", "Dynabook", "https://support.dynabook.com"),
    ("TUXEDO", "TUXEDO", "https://www.tuxedocomputers.com"),
    ("VAIO", "VAIO", "https://vaio.com/support"),
    ("XIAOMI", "Xiaomi", "https://www.mi.com/global/support"),
    ("XMG", "XMG", "https://www.xmg.gg/en/support/"),
];

fn page_of(maker: &str) -> Option<(&'static str, &'static str)> {
    let maker = maker.trim().to_uppercase();
    PAGES.iter().find(|p| maker.strip_prefix(p.0).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))).map(|p| (p.1, p.2))
}
/// The maker and its support page, if it is known here.
pub fn page() -> Option<(&'static str, &'static str)> {
    page_of(&maker()?)
}
pub fn bios_date() -> Option<String> {
    bios_value(w!("BIOSReleaseDate"))
}
/// The number of the board. HP's gaming laptops are told apart by it.
pub fn board() -> Option<String> {
    bios_value(w!("BaseBoardProduct"))
}
/// Model code such as "G713PV"; letters and digits only, so it is safe in a URL. Only ASUS has pages for them.
pub fn code() -> Option<String> {
    if !is_asus() {
        return None;
    }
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
        "maker" => self::page().ok_or("The maker of this computer has no page here.")?.1.to_string(),
        "via" => "https://usevia.app".to_string(),
        "vial" => "https://get.vial.today".to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_maker_leads_to_its_own_page() {
        for (firmware, name) in [
            ("LENOVO", "Lenovo"), ("HP", "HP"), ("Dell Inc.", "Dell"), ("Acer", "Acer"), ("Micro-Star International Co., Ltd.", "MSI"),
            ("Razer", "Razer"), ("SAMSUNG ELECTRONICS CO., LTD.", "Samsung"), ("GIGABYTE", "Gigabyte"), ("Microsoft Corporation", "Microsoft"),
        ] {
            assert_eq!(page_of(firmware).map(|p| p.0), Some(name), "{firmware}");
        }
        assert_eq!((page_of("HPE Something"), page_of("Nobody")), (None, None));
        assert!(PAGES.iter().all(|p| p.2.starts_with("https://") && p.0 == p.0.to_uppercase()));
    }
    #[test]
    fn a_name_people_know() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(tidy("LENOVO", None, some("Legion 5 Pro 16ACH6H"), some("82JQ"), None), "Legion 5 Pro 16ACH6H");
        assert_eq!(tidy("ASUSTeK COMPUTER INC.", None, some("1.0"), some("ROG Strix G713PV_G713PV"), None), "ROG Strix G713PV");
        assert_eq!(tidy("", None, None, some("System Product Name"), some("B650 AORUS ELITE")), "B650 AORUS ELITE");
        assert_eq!(tidy("", None, None, some("To Be Filled By O.E.M."), some("Default string")), "This computer");
    }
}
