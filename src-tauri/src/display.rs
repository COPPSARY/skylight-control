//! Refresh rate of the built-in panel (never touches external monitors).
use serde::Serialize;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub hz: u32,
    pub rates: Vec<u32>,
}

#[cfg(windows)]
mod imp {
    use super::Display;
    use windows::core::PCWSTR;
    use windows::Win32::Devices::Display::*;
    use windows::Win32::Foundation::*;
    use windows::Win32::Graphics::Gdi::*;

    /// GDI name (e.g. \\.\DISPLAY1) of the laptop's internal panel, if it is active.
    fn internal_name() -> Option<Vec<u16>> {
        unsafe {
            let (mut np, mut nm) = (0u32, 0u32);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
                return None;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None) != ERROR_SUCCESS {
                return None;
            }
            for p in &paths[..np as usize] {
                let tech = p.targetInfo.outputTechnology;
                if tech != DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
                    && tech != DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
                    && tech != DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
                {
                    continue;
                }
                let mut src = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
                src.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
                src.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
                src.header.adapterId = p.sourceInfo.adapterId;
                src.header.id = p.sourceInfo.id;
                if DisplayConfigGetDeviceInfo(&mut src.header) == 0 {
                    let n = &src.viewGdiDeviceName;
                    let end = n.iter().position(|c| *c == 0).unwrap_or(n.len());
                    let mut v = n[..end].to_vec();
                    v.push(0);
                    return Some(v);
                }
            }
            None
        }
    }

    fn mode(name: &[u16], index: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
        let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), index, &mut dm) }.as_bool().then_some(dm)
    }

    pub fn current() -> Option<Display> {
        let name = internal_name()?;
        let cur = mode(&name, ENUM_CURRENT_SETTINGS)?;
        let mut rates = Vec::new();
        let mut i = 0;
        while let Some(m) = mode(&name, ENUM_DISPLAY_SETTINGS_MODE(i)) {
            if m.dmPelsWidth == cur.dmPelsWidth && m.dmPelsHeight == cur.dmPelsHeight && m.dmBitsPerPel == cur.dmBitsPerPel && m.dmDisplayFrequency > 1 && !rates.contains(&m.dmDisplayFrequency) {
                rates.push(m.dmDisplayFrequency);
            }
            i += 1;
        }
        rates.sort_unstable();
        Some(Display { hz: cur.dmDisplayFrequency, rates })
    }

    pub fn set_hz(hz: u32) -> Result<(), String> {
        let name = internal_name().ok_or("Built-in display is not active.")?;
        let d = current().ok_or("Built-in display is not active.")?;
        if !d.rates.contains(&hz) {
            return Err(format!("{hz} Hz is not offered by this display."));
        }
        let mut dm = mode(&name, ENUM_CURRENT_SETTINGS).ok_or("Could not read display mode.")?;
        dm.dmDisplayFrequency = hz;
        dm.dmFields = DM_DISPLAYFREQUENCY;
        let r = unsafe { ChangeDisplaySettingsExW(PCWSTR(name.as_ptr()), Some(&dm), None, CDS_UPDATEREGISTRY, None) };
        if r == DISP_CHANGE_SUCCESSFUL { Ok(()) } else { Err(format!("Windows refused the refresh rate (code {}).", r.0)) }
    }
}
#[cfg(windows)]
pub use imp::{current, set_hz};
