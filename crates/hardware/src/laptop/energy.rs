//! The driver of Lenovo's power management, which comes with the laptop. Only its battery part is used.
use super::lenovo::Energy;
use std::os::windows::io::AsRawHandle;
use windows::Win32::{Foundation::HANDLE, System::IO::DeviceIoControl};

const CHARGING: u32 = 0x8310_20F8;
/// Asks for the state in place of changing it.
const STATE: u32 = 0xFF;
/// One of the two is always set where the battery can be cared for.
const KNOWN: u32 = 1 << 9 | 1 << 5;

pub struct Driver(std::fs::File);

impl Driver {
    pub fn open() -> Option<Self> {
        std::fs::OpenOptions::new().read(true).write(true).open(r"\\.\EnergyDrv").ok().map(Self)
    }
    fn call(&self, value: u32) -> Option<u32> {
        let (mut out, mut got) = (0u32, 0);
        unsafe {
            DeviceIoControl(
                HANDLE(self.0.as_raw_handle()), CHARGING, Some((&raw const value).cast()), 4, Some((&raw mut out).cast()), 4, Some(&mut got), None,
            )
        }
        .ok()?;
        (got == 4).then_some(out)
    }
}

impl Energy for Driver {
    fn state(&self) -> Option<u32> {
        self.call(STATE).filter(|s| s & KNOWN != 0)
    }
    fn send(&self, command: u8) -> Result<(), String> {
        self.call(command.into()).map(|_| ()).ok_or("The battery driver refused the change.".into())
    }
}
