//! Thin wrapper around the ASUS ATKACPI driver (installed with the vendor
//! "System Control Interface" package). DSTS reads a device status, DEVS sets it.

pub const PERF_MODE: u32 = 0x0012_0075;
pub const GPU_ECO: u32 = 0x0009_0020;
pub const GPU_MUX: u32 = 0x0009_0016;
pub const CHARGE_LIMIT: u32 = 0x0012_0057;
pub const OVERDRIVE: u32 = 0x0005_0019;
pub const CPU_FAN: u32 = 0x0011_0013;
pub const GPU_FAN: u32 = 0x0011_0014;
pub const CPU_TEMP: u32 = 0x0012_0094;
pub const GPU_TEMP: u32 = 0x0012_0097;
pub const CPU_CURVE: u32 = 0x0011_0024;
pub const GPU_CURVE: u32 = 0x0011_0025;
pub const MID_CURVE: u32 = 0x0011_0032;
/// Sustained power limit (W). Write-only.
pub const PPT_SUSTAINED: u32 = 0x0012_00A0;

const DSTS: u32 = 0x5354_5344;
const DEVS: u32 = 0x5356_4544;
const PRESENT: u32 = 0x0001_0000;

/// Some endpoints (performance mode, charge limit) are write-only: firmware
/// reports presence but never the current value.
pub fn present(raw: u32) -> bool {
    raw != u32::MAX && raw != 0xFFFF_FFFE && raw & PRESENT != 0
}
pub fn value(raw: u32) -> Option<u32> {
    present(raw).then_some(raw & 0xFFFF)
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(n: *const u16, a: u32, s: u32, sec: *const c_void, c: u32, f: u32, t: Handle) -> Handle;
        fn DeviceIoControl(h: Handle, code: u32, i: *const c_void, il: u32, o: *mut c_void, ol: u32, r: *mut u32, ov: *mut c_void) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }
    pub struct Acpi(Handle);
    unsafe impl Send for Acpi {}
    impl Drop for Acpi {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
    impl Acpi {
        pub fn open() -> Result<Self, String> {
            let name: Vec<u16> = "\\\\.\\ATKACPI\0".encode_utf16().collect();
            let h = unsafe { CreateFileW(name.as_ptr(), 0xC000_0000, 3, std::ptr::null(), 3, 0x80, std::ptr::null_mut()) };
            if h as isize == -1 {
                Err("ASUS System Control Interface driver not found. Install it from the ASUS support page for your model.".into())
            } else {
                Ok(Self(h))
            }
        }
        /// Raw method call: [method][args length][args...] in, up to 16 bytes out.
        fn raw(&self, method: u32, args: &[u8]) -> Result<([u8; 16], u32), String> {
            let mut input = Vec::with_capacity(8 + args.len());
            input.extend_from_slice(&method.to_le_bytes());
            input.extend_from_slice(&(args.len() as u32).to_le_bytes());
            input.extend_from_slice(args);
            let mut out = [0u8; 16];
            let mut got = 0;
            let ok = unsafe { DeviceIoControl(self.0, 0x0022_240C, input.as_ptr().cast(), input.len() as u32, out.as_mut_ptr().cast(), 16, &mut got, std::ptr::null_mut()) };
            if ok == 0 || got < 4 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok((out, got))
        }
        fn call(&self, method: u32, id: u32, arg: u32) -> Result<u32, String> {
            let mut args = [0u8; 8];
            args[..4].copy_from_slice(&id.to_le_bytes());
            args[4..].copy_from_slice(&arg.to_le_bytes());
            let (out, _) = self.raw(method, &args)?;
            Ok(u32::from_le_bytes(out[..4].try_into().unwrap()))
        }
        /// DSTS returning a 16-byte buffer (fan curves: 8 temperatures, then 8 speeds).
        pub fn get_buffer(&self, id: u32, arg: u32) -> Option<[u8; 16]> {
            let mut args = [0u8; 8];
            args[..4].copy_from_slice(&id.to_le_bytes());
            args[4..].copy_from_slice(&arg.to_le_bytes());
            self.raw(super::DSTS, &args).ok().filter(|(_, got)| *got >= 16).map(|(b, _)| b)
        }
        /// DEVS with a byte payload (fan curves). Ok only when firmware reports success.
        pub fn set_buffer(&self, id: u32, data: &[u8; 16]) -> Result<(), String> {
            let mut args = id.to_le_bytes().to_vec();
            args.extend_from_slice(data);
            let (out, _) = self.raw(super::DEVS, &args)?;
            match u32::from_le_bytes(out[..4].try_into().unwrap()) {
                1 => Ok(()),
                r => Err(format!("Firmware rejected the fan curve (code {r:#x}).")),
            }
        }
        pub fn get(&self, id: u32) -> u32 {
            self.call(super::DSTS, id, 0).unwrap_or(u32::MAX)
        }
        /// Returns Ok only when firmware reports success (1).
        pub fn set(&self, id: u32, arg: u32) -> Result<(), String> {
            match self.call(super::DEVS, id, arg)? {
                1 => Ok(()),
                r => Err(format!("Firmware rejected the change (code {r:#x}).")),
            }
        }
    }
}
#[cfg(windows)]
pub use imp::Acpi;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_status() {
        assert_eq!(value(0x0001_0021), Some(0x21));
        assert_eq!(value(0x0089_0000), Some(0)); // charge limit on GU604VI: present, write-only
        assert_eq!(value(0), None);
        assert_eq!(value(u32::MAX), None);
        assert_eq!(value(0xFFFF_FFFE), None);
    }
}
