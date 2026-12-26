//! Acer's gaming laptops: Predator and Nitro.
//!
//! Every answer has a status in its lowest byte. Older models have the class too, but answer
//! that they do not know the modes.
use super::firmware::{Firmware, Value};
use super::{Has, Laptop, Sensors};
use control_core::state::{BALANCED, SILENT, TURBO};

pub const CLASS: &str = "AcerGamingFunction";

const MODES: u32 = 0x0A;
const MODE: u32 = 0x0B;

const CPU_TEMP: u32 = 1;
const CPU_FAN: u32 = 2;
const GPU_FAN: u32 = 6;
const GPU_TEMP: u32 = 0x0A;

/// As the firmware numbers them.
const QUIET: u32 = 0;
const EVEN: u32 = 1;
const PERFORMANCE: u32 = 4;
const FASTEST: u32 = 5;
const ECO: u32 = 6;

pub struct Acer<F>(pub F);

impl<F: Firmware> Acer<F> {
    /// What follows the status, if that is good.
    fn get(&self, method: &str, what: u32) -> Option<u64> {
        let gave = self.0.call(CLASS, method, &[("gmInput", what.into())], &["gmOutput"]).ok()?.first()?.number()?;
        (gave & 0xFF == 0).then_some(gave >> 8)
    }
    fn setting(&self, what: u32) -> Option<u32> {
        self.get("GetGamingMiscSetting", what).map(|v| v as u32 & 0xFF)
    }
    fn sensor(&self, which: u32) -> Option<u32> {
        // Which ones there are comes after 16 bits that mean nothing here.
        let there = self.get("GetGamingSysInfo", 0)? >> 16;
        (there >> (which - 1) & 1 == 1).then(|| self.get("GetGamingSysInfo", 1 | which << 8))?.map(|v| v as u32 & 0xFFFF)
    }
    fn fast(&self) -> u32 {
        // Only a Predator knows the fastest. Where the list is missing, the other one is safe.
        if self.setting(MODES).is_some_and(|all| all >> FASTEST & 1 == 1) { FASTEST } else { PERFORMANCE }
    }
}

fn our_mode(mode: u32) -> Option<u32> {
    match mode {
        QUIET | ECO => Some(SILENT),
        EVEN => Some(BALANCED),
        PERFORMANCE | FASTEST => Some(TURBO),
        _ => None,
    }
}

impl<F: Firmware> Laptop for Acer<F> {
    fn sensors(&self) -> Sensors {
        let temp = |id| self.sensor(id).filter(|t| (1..=110).contains(t));
        let fan = |id| self.sensor(id).filter(|r| *r < 15_000);
        Sensors { cpu_temp: temp(CPU_TEMP), gpu_temp: temp(GPU_TEMP), cpu_fan: fan(CPU_FAN), gpu_fan: fan(GPU_FAN) }
    }

    fn has(&self) -> Has {
        Has { mode: self.mode().is_some(), ..Default::default() }
    }

    fn mode(&self) -> Option<u32> {
        self.setting(MODE).and_then(our_mode)
    }

    fn set_mode(&self, mode: u32) -> Result<(), String> {
        let to = match mode {
            SILENT => QUIET,
            BALANCED => EVEN,
            TURBO => self.fast(),
            _ => return Err("Unknown mode.".into()),
        };
        let now = self.setting(MODE).ok_or("This laptop has no modes that can be changed.")?;
        // Some count down with every quiet that is sent, so the same one is never sent twice.
        if now == to {
            return Ok(());
        }
        let gave = self.0.call(CLASS, "SetGamingMiscSetting", &[("gmInput", Value::from(MODE | to << 8))], &["gmOutput"])?;
        if gave[0].number().is_none_or(|n| n & 0xFF != 0) {
            return Err("The laptop refused the mode.".into());
        }
        match self.setting(MODE) {
            Some(now) if now == to => Ok(()),
            _ if mode == TURBO => Err("This laptop only allows Turbo with its charger plugged in.".into()),
            _ => Err("The laptop did not change its mode.".into()),
        }
    }

    fn probe(&self) {
        println!("mode {:?}, modes {:?}, sensors {:x?}", self.setting(MODE), self.setting(MODES), self.get("GetGamingSysInfo", 0));
    }
}

#[cfg(test)]
mod tests {
    use super::super::firmware::fake::Fake;
    use super::*;
    use std::cell::Cell;

    /// `modes` is what it lists, `None` for one that does not know them.
    fn laptop(modes: Option<u64>, charger: bool) -> Acer<Fake> {
        let now = Cell::new(EVEN as u64);
        Acer(Fake::new(&[CLASS], move |name, input| {
            let arg = input[0].1.number()?;
            let (what, value) = (arg & 0xFF, arg >> 8 & 0xFF);
            Some(vec![Value::Number(match (name.split('.').next_back()?, what as u32, modes) {
                // Just as in the firmware of a Nitro 5: sensors 1, 2, 3, 6 and 10.
                ("GetGamingSysInfo", 0, _) => 0x02_2700_0000,
                ("GetGamingSysInfo", 1, _) => match value as u32 { CPU_TEMP => 47 << 8, CPU_FAN => 2710 << 8, GPU_FAN => 0, GPU_TEMP => 40 << 8, _ => 2 },
                ("GetGamingMiscSetting", MODES, Some(all)) => all << 8,
                ("GetGamingMiscSetting", MODE, Some(_)) => now.get() << 8,
                ("SetGamingMiscSetting", MODE, Some(_)) => {
                    assert_ne!(now.get(), value, "sent twice");
                    if charger || value < 4 {
                        now.set(value);
                    }
                    0
                }
                _ => 3,
            })])
        }))
    }

    #[test]
    fn a_nitro() {
        let l = laptop(Some(0x13), true);
        assert_eq!(l.sensors(), Sensors { cpu_temp: Some(47), gpu_temp: Some(40), cpu_fan: Some(2710), gpu_fan: Some(0) });
        for mode in [TURBO, TURBO, SILENT, SILENT, BALANCED] {
            l.set_mode(mode).unwrap();
            assert_eq!(l.mode(), Some(mode));
        }
        assert_eq!((l.fast(), laptop(Some(0x33), true).fast()), (PERFORMANCE, FASTEST));
        assert!(l.set_mode(3).is_err() && l.has().mode);
    }

    #[test]
    fn older_or_on_battery() {
        let old = laptop(None, true);
        assert_eq!((old.has(), old.sensors().cpu_temp), (Has::default(), Some(47)));
        assert!(old.set_mode(SILENT).is_err());
        let l = laptop(Some(0x13), false);
        assert!(l.set_mode(TURBO).unwrap_err().contains("charger"));
        assert_eq!(l.mode(), Some(BALANCED));
    }
}
