//! Readings every Windows gives, for computers whose own sensors nobody can ask yet.
use std::sync::Mutex;
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_PowerData;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::{SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX}, Threading::GetSystemTimes};

/// Part of the processor that was idle, and all of it, up to now.
type Times = (u64, u64);
static BEFORE: Mutex<(Times, Option<u32>)> = Mutex::new(((0, 0), None));

fn times() -> Option<Times> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
    let all = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    // The time of the kernel has the idle time in it.
    Some((all(idle), all(kernel) + all(user)))
}

fn share(before: Times, now: Times) -> Option<u32> {
    let (idle, all) = (now.0.checked_sub(before.0)?, now.1.checked_sub(before.1)?);
    (all > 0).then(|| 100 - (idle.min(all) * 100 / all) as u32)
}

/// How busy the processor was since the last time this was asked, in percent.
pub fn load() -> Option<u32> {
    let now = times()?;
    let mut last = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    // Two questions right after each other would measure nothing. In units of 100 ns, of all cores.
    if now.1.saturating_sub(last.0.1) > 5_000_000 {
        *last = (now, share(last.0, now));
    }
    last.1
}

/// Memory in use, in percent.
pub fn memory() -> Option<u32> {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.ok()?;
    Some(m.dwMemoryLoad.min(100))
}

/// Something that is carried around, so it has a battery.
pub fn portable() -> bool {
    crate::device::power().0.is_some()
}

/// Whether one of the graphics cards sleeps. Asking it anything would wake it up.
fn card_sleeps() -> bool {
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(Some(&GUID_DEVCLASS_DISPLAY), windows::core::PCWSTR::null(), None, DIGCF_PRESENT) else { return true };
        let mut one = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
        let (mut i, mut sleeps) = (0, false);
        while SetupDiEnumDeviceInfo(set, i, &mut one).is_ok() {
            let (mut kind, mut data) = (Default::default(), [0u8; 64]);
            let read = SetupDiGetDevicePropertyW(set, &one, &DEVPKEY_Device_PowerData, &mut kind, Some(&mut data), None, 0);
            // After its size comes the state: 1 is awake, 0 is unknown.
            sleeps |= read.is_ok() && u32::from_le_bytes([data[4], data[5], data[6], data[7]]) > 1;
            i += 1;
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
        sleeps
    }
}

fn sensible(tenths: u32, rpm: u32) -> (Option<u32>, Option<u32>) {
    (Some(tenths / 10).filter(|t| (1..=110).contains(t)), Some(rpm).filter(|r| (1..=20_000).contains(r)))
}

/// Temperature and fan of the warmest graphics card, from where the task manager has them.
pub fn graphics() -> (Option<u32>, Option<u32>) {
    // Even a question now and then could keep a card awake, which costs battery.
    if crate::device::ac() == Some(false) || card_sleeps() {
        return (None, None);
    }
    let mut all = [D3DKMT_ADAPTERINFO::default(); 16];
    let mut list = D3DKMT_ENUMADAPTERS2 { NumAdapters: all.len() as u32, pAdapters: all.as_mut_ptr() };
    if unsafe { D3DKMTEnumAdapters2(&mut list) }.is_err() {
        return (None, None);
    }
    let mut best = (None, None);
    for one in &all[..(list.NumAdapters as usize).min(all.len())] {
        let mut data = D3DKMT_ADAPTER_PERFDATA::default();
        let mut ask = D3DKMT_QUERYADAPTERINFO {
            hAdapter: one.hAdapter, Type: KMTQAITYPE_ADAPTERPERFDATA, pPrivateDriverData: std::ptr::from_mut(&mut data).cast(),
            PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        unsafe {
            if D3DKMTQueryAdapterInfo(&mut ask).is_ok() {
                let read = sensible(data.Temperature, data.FanRPM);
                if read.0 > best.0 {
                    best = read;
                }
            }
            let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: one.hAdapter });
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn load_is_a_share_of_the_time_between() {
        assert_eq!(share((100, 200), (150, 300)), Some(50));
        assert_eq!(share((0, 0), (0, 100)), Some(100));
        assert_eq!(share((0, 5), (0, 5)), None, "no time went by");
        assert_eq!(share((9, 9), (1, 1)), None, "after sleep it may start again");
        assert!(memory().is_some_and(|m| m <= 100));
    }
    #[test]
    fn nonsense_is_not_shown() {
        assert_eq!(sensible(473, 2100), (Some(47), Some(2100)));
        assert_eq!(sensible(0, 0), (None, None));
        assert_eq!(sensible(u32::MAX, u32::MAX), (None, None));
    }
}
