use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub model: String,
    pub battery: Option<u8>,
    pub ac: Option<bool>,
    pub cpu_temp: Option<u32>,
    pub gpu_temp: Option<u32>,
    pub cpu_fan: Option<u32>,
    pub gpu_fan: Option<u32>,
    pub mode: Option<u32>,
    pub charge_limit: Option<u32>,
    pub writable: bool,
    pub reason: String,
}

pub fn validate(kind: &str, value: u32, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Confirmation is required for every hardware change.".into());
    }
    match (kind, value) {
        ("mode", 0..=2) | ("charge", 60 | 80 | 100) => Ok(()),
        _ => Err("Unsupported setting or value. No change was made.".into()),
    }
}

// DSTS responses use bit 16 to indicate that a device endpoint is present.
fn decode(raw: u32) -> Option<u32> {
    if raw == u32::MAX || raw & 0x10000 == 0 || raw & 0x80000 != 0 {
        None
    } else {
        Some(raw & 0xffff)
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use windows::core::w;
    use windows::Win32::System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
    };
    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            security: *const c_void,
            creation: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn DeviceIoControl(
            handle: Handle,
            code: u32,
            input: *const c_void,
            input_size: u32,
            output: *mut c_void,
            output_size: u32,
            returned: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    struct Firmware(Handle);
    impl Drop for Firmware {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    impl Firmware {
        fn open() -> Result<Self, String> {
            let name: Vec<u16> = "\\\\.\\ATKACPI\0".encode_utf16().collect();
            // Opens the installed vendor driver. Merely opening it does not alter settings.
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    0xc0000000,
                    3,
                    std::ptr::null(),
                    3,
                    0x80,
                    std::ptr::null_mut(),
                )
            };
            if handle as isize == -1 {
                Err(format!("Firmware connection unavailable ({}). Check the ASUS System Control Interface driver; no settings were changed.", std::io::Error::last_os_error()))
            } else {
                Ok(Self(handle))
            }
        }
        fn call(&self, method: u32, endpoint: u32, value: u32) -> Result<u32, String> {
            let mut input = [0u8; 16];
            for (i, word) in [method, 8, endpoint, value].iter().enumerate() {
                input[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
            }
            let mut output = [0u8; 16];
            let mut returned = 0;
            let result = unsafe {
                DeviceIoControl(
                    self.0,
                    0x22240c,
                    input.as_ptr().cast(),
                    16,
                    output.as_mut_ptr().cast(),
                    16,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            };
            if result == 0 || returned < 4 {
                return Err(format!(
                    "Firmware request failed: {}",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(u32::from_le_bytes(output[..4].try_into().unwrap()))
        }
        fn read(&self, endpoint: u32) -> Option<u32> {
            self.call(0x53545344, endpoint, 0).ok().and_then(decode)
        }
    }
    fn model() -> String {
        let mut buffer = [0u16; 256];
        let mut bytes = (buffer.len() * 2) as u32;
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("HARDWARE\\DESCRIPTION\\System\\BIOS"),
                w!("SystemProductName"),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if result.is_ok() {
            String::from_utf16_lossy(
                &buffer[..buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len())],
            )
        } else {
            "Unknown laptop".into()
        }
    }
    pub fn snapshot() -> Snapshot {
        let mut power = SYSTEM_POWER_STATUS::default();
        let power_ok = unsafe { GetSystemPowerStatus(&mut power).is_ok() };
        let mut s = Snapshot {
            model: model(),
            battery: if power_ok && power.BatteryLifePercent <= 100 && power.BatteryFlag & 128 == 0
            {
                Some(power.BatteryLifePercent)
            } else {
                None
            },
            ac: if power_ok && power.ACLineStatus <= 1 {
                Some(power.ACLineStatus == 1)
            } else {
                None
            },
            cpu_temp: None,
            gpu_temp: None,
            cpu_fan: None,
            gpu_fan: None,
            mode: None,
            charge_limit: None,
            writable: false,
            reason: String::new(),
        };
        match Firmware::open() {
            Err(reason) => s.reason = reason,
            Ok(f) => {
                s.cpu_temp = f.read(0x00120094).filter(|x| (1..=120).contains(x));
                s.gpu_temp = f.read(0x00120097).filter(|x| (1..=120).contains(x));
                s.cpu_fan = f.read(0x00110013).filter(|x| *x <= 120).map(|x| x * 100);
                s.gpu_fan = f.read(0x00110014).filter(|x| *x <= 120).map(|x| x * 100);
                s.mode = f.read(0x00120075).filter(|x| *x <= 2);
                s.charge_limit = f.read(0x00120057).filter(|x| (40..=100).contains(x));
                // Initial write allowlist. Other models can expose read-only telemetry.
                s.writable = s.model.contains("GU604VI");
                s.reason=if s.writable {"Experimental firmware adapter. Physical write validation is pending. Each change requires confirmation; other control utilities may override it."}else{"Read-only device connection. Firmware writes require a validated adapter for this exact model."}.into();
            }
        }
        s
    }
    pub fn apply(kind: &str, value: u32, confirmed: bool) -> Result<(), String> {
        validate(kind, value, confirmed)?;
        let s = snapshot();
        if !s.writable {
            return Err(s.reason);
        }
        if kind == "mode" && value == 1 && s.ac != Some(true) {
            return Err("Turbo requires AC power. No change was made.".into());
        }
        let (endpoint, current) = if kind == "mode" {
            (0x00120075, s.mode)
        } else {
            (0x00120057, s.charge_limit)
        };
        if current.is_none() {
            return Err("This firmware endpoint is unavailable. No change was made.".into());
        }
        let f = Firmware::open()?;
        if f.call(0x53564544, endpoint, value)? != 1 {
            return Err(
                "The firmware rejected the change. Refresh to check its current state.".into(),
            );
        }
        if f.read(endpoint) != Some(value) {
            return Err("The request was sent, but readback did not confirm it. Check the current setting before retrying; another service may have overridden it.".into());
        }
        Ok(())
    }
}
#[cfg(windows)]
pub use platform::{apply, snapshot};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_or_error_endpoints_are_not_values() {
        assert_eq!(decode(0), None);
        assert_eq!(decode(u32::MAX), None);
        assert_eq!(decode(0x90000), None);
        assert_eq!(decode(0x10000 | 80), Some(80));
    }
    #[test]
    fn every_change_requires_confirmation() {
        assert!(validate("mode", 0, false).is_err());
        assert!(validate("charge", 80, false).is_err());
    }
    #[test]
    fn rejects_unbounded_or_unknown_commands() {
        assert!(validate("charge", 101, true).is_err());
        assert!(validate("mode", 3, true).is_err());
        assert!(validate("raw", 1, true).is_err());
        assert!(validate("charge", 80, true).is_ok());
    }
}
