//! Battery details straight from the Windows battery driver (same source as `powercfg /batteryreport`).
use serde::Serialize;

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    /// Positive while charging, negative while discharging (mW).
    pub rate_mw: Option<i32>,
    pub charging: bool,
    pub remaining_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub design_mwh: Option<u32>,
    pub cycles: Option<u32>,
    /// Full charge capacity as a share of design capacity.
    pub health: Option<u32>,
}

#[cfg(windows)]
mod imp {
    use super::Battery;
    use std::ffi::c_void;
    use windows::core::{GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::*;

    const BATTERY_INTERFACE: GUID = GUID::from_u128(0x72631e54_78a4_11d0_bcf7_00aa00b7b32a);
    const QUERY_TAG: u32 = 0x0029_4040;
    const QUERY_INFORMATION: u32 = 0x0029_4044;
    const QUERY_STATUS: u32 = 0x0029_404C;
    const UNKNOWN: u32 = 0xFFFF_FFFF;

    #[repr(C)]
    #[derive(Default)]
    struct QueryInfo { tag: u32, level: i32, at_rate: i32 }
    #[repr(C)]
    #[derive(Default)]
    struct Info { caps: u32, tech: u8, _r: [u8; 3], chem: [u8; 4], designed: u32, full: u32, alert1: u32, alert2: u32, bias: u32, cycles: u32 }
    #[repr(C)]
    #[derive(Default)]
    struct WaitStatus { tag: u32, timeout: u32, power_state: u32, low: u32, high: u32 }
    #[repr(C)]
    #[derive(Default)]
    struct Status { power_state: u32, capacity: u32, voltage: u32, rate: i32 }

    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(n: *const u16, a: u32, s: u32, sec: *const c_void, c: u32, f: u32, t: Handle) -> Handle;
        fn DeviceIoControl(h: Handle, code: u32, i: *const c_void, il: u32, o: *mut c_void, ol: u32, r: *mut u32, ov: *mut c_void) -> i32;
        fn CloseHandle(h: Handle) -> i32;
    }
    fn ioctl<I, O>(h: Handle, code: u32, input: &I, out: &mut O) -> bool {
        let mut got = 0;
        unsafe { DeviceIoControl(h, code, (input as *const I).cast(), size_of::<I>() as u32, (out as *mut O).cast(), size_of::<O>() as u32, &mut got, std::ptr::null_mut()) != 0 }
    }
    fn known(v: u32) -> Option<u32> { (v != UNKNOWN && v != 0).then_some(v) }

    /// Path of the first battery device, e.g. \\?\acpi#pnp0c0a#1#{...}
    fn battery_path() -> Option<Vec<u16>> {
        unsafe {
            let set = SetupDiGetClassDevsW(Some(&BATTERY_INTERFACE), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
            let mut iface = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            let mut path = None;
            if SetupDiEnumDeviceInterfaces(set, None, &BATTERY_INTERFACE, 0, &mut iface).is_ok() {
                let mut need = 0u32;
                let _ = SetupDiGetDeviceInterfaceDetailW(set, &iface, None, 0, Some(&mut need), None);
                // Buffer of u32 keeps the detail struct aligned.
                let mut buf = vec![0u32; (need as usize).div_ceil(4) + 1];
                let detail = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(set, &iface, Some(detail), need, None, None).is_ok() {
                    let start = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
                    let mut len = 0;
                    while *start.add(len) != 0 { len += 1; }
                    let mut v = std::slice::from_raw_parts(start, len).to_vec();
                    v.push(0);
                    path = Some(v);
                }
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
            path
        }
    }

    pub fn read() -> Option<Battery> {
        let path = battery_path()?;
        let h = unsafe { CreateFileW(path.as_ptr(), 0xC000_0000, 3, std::ptr::null(), 3, 0x80, std::ptr::null_mut()) };
        if h as isize == -1 { return None; }
        let mut b = Battery::default();
        let wait = 0u32;
        let mut tag = 0u32;
        if ioctl(h, QUERY_TAG, &wait, &mut tag) && tag != 0 {
            let mut info = Info::default();
            if ioctl(h, QUERY_INFORMATION, &QueryInfo { tag, ..Default::default() }, &mut info) {
                b.design_mwh = known(info.designed);
                b.full_mwh = known(info.full);
                b.cycles = known(info.cycles);
            }
            let mut st = Status::default();
            if ioctl(h, QUERY_STATUS, &WaitStatus { tag, ..Default::default() }, &mut st) {
                b.charging = st.power_state & 4 != 0;
                b.remaining_mwh = (st.capacity != UNKNOWN).then_some(st.capacity);
                // 0x80000000 = BATTERY_UNKNOWN_RATE
                b.rate_mw = (st.rate != i32::MIN).then_some(st.rate);
            }
        }
        unsafe { CloseHandle(h) };
        if let (Some(full), Some(design)) = (b.full_mwh, b.design_mwh) {
            b.health = Some(((full as u64 * 100) / design as u64).min(100) as u32);
        }
        Some(b)
    }
}
#[cfg(windows)]
pub use imp::read;
