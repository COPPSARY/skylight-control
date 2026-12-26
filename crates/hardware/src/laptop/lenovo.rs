//! Lenovo's gaming laptops: Legion, LOQ, IdeaPad Gaming and Slim Pro X.
//!
//! Every one of them has the class `LENOVO_GAMEZONE_DATA`. Newer ones have more classes for the
//! sensors, and three generations of those are out there, so each is asked in turn.
use super::firmware::{Firmware, Value};
use super::{Has, Laptop, Sensors};
use control_core::state::{Gpu, BALANCED, SILENT, TURBO};

pub const CLASS: &str = "LENOVO_GAMEZONE_DATA";
const FANS: &str = "LENOVO_FAN_METHOD";
const OTHER: &str = "LENOVO_OTHER_METHOD";

const CPU_FAN: u32 = 0x0403_0001;
const GPU_FAN: u32 = 0x0403_0002;
const CPU_TEMP: u32 = 0x0504_0000;
const GPU_TEMP: u32 = 0x0505_0000;

/// The one the user makes with Lenovo's own program. Its fans can be anything.
const CUSTOM: u32 = 0xFF;
const EXTREME: u32 = 0xE0;

pub struct Lenovo<F> {
    pub firmware: F,
    pub energy: Option<Box<dyn Energy>>,
}

/// Charging goes through the driver of Lenovo's power management, not through the firmware's classes.
pub trait Energy {
    /// The state of charging, as the firmware tells it.
    fn state(&self) -> Option<u32>;
    fn send(&self, command: u8) -> Result<(), String>;
}
/// Bits of the state, and the commands. The same ones that Linux uses.
const CARE: u32 = 1 << 5;
const RAPID: u32 = 1 << 2;
const CARE_ON: u8 = 3;
const CARE_OFF: u8 = 5;
const RAPID_OFF: u8 = 8;

fn firmware_mode(mode: u32) -> Option<u32> {
    match mode {
        SILENT => Some(1),
        BALANCED => Some(2),
        TURBO => Some(3),
        _ => None,
    }
}
fn our_mode(mode: u32) -> Option<u32> {
    match mode {
        1 => Some(SILENT),
        2 => Some(BALANCED),
        3 | EXTREME => Some(TURBO),
        _ => None,
    }
}

/// Some count in hundreds, some do not. No fan turns this slowly.
fn turns(n: u32) -> Option<u32> {
    match n {
        0..100 => Some(n * 100),
        100..15_000 => Some(n),
        _ => None,
    }
}

impl<F: Firmware> Lenovo<F> {
    fn ask(&self, method: &str) -> Option<u32> {
        self.firmware.number(CLASS, method, &[], "Data")
    }
    fn tell(&self, method: &str, n: u32) -> Result<(), String> {
        self.firmware.call(CLASS, method, &[("Data", n.into())], &[]).map(|_| ())
    }
    fn feature(&self, id: u32) -> Option<u32> {
        self.firmware.number(OTHER, "GetFeatureValue", &[("IDs", id)], "value")
    }
    fn temp(&self, id: u32, sensor: u32, old: &str) -> Option<u32> {
        let real = |t: &u32| (1..=110).contains(t);
        let middle = || self.firmware.number(FANS, "Fan_GetCurrentSensorTemperature", &[("SensorID", sensor)], "CurrentSensorTemperature");
        self.feature(id).filter(real).or_else(|| middle().filter(real)).or_else(|| self.ask(old).filter(real))
    }
    fn fan(&self, id: u32, fan: u32, old: &str) -> Option<u32> {
        let middle = || self.firmware.number(FANS, "Fan_GetCurrentFanSpeed", &[("FanID", fan)], "CurrentFanSpeed");
        self.feature(id).or_else(middle).or_else(|| self.ask(old)).and_then(turns)
    }
    /// Switched to the graphics card alone.
    fn direct(&self) -> Option<bool> {
        self.ask("IsSupportGSync").filter(|n| *n > 0)?;
        Some(self.ask("GetGSyncStatus")? == 1)
    }
    /// 0 lets the card sleep, 1 takes it off, 2 decides by the charger.
    fn without_card(&self) -> Option<u32> {
        self.ask("IsSupportIGPUMode").filter(|n| *n > 0)?;
        self.ask("GetIGPUModeStatus")
    }
}

impl<F: Firmware> Laptop for Lenovo<F> {
    fn sensors(&self) -> Sensors {
        Sensors {
            cpu_temp: self.temp(CPU_TEMP, 3, "GetCPUTemp"),
            gpu_temp: self.temp(GPU_TEMP, 4, "GetGPUTemp"),
            cpu_fan: self.fan(CPU_FAN, 0, "GetFan1Speed"),
            gpu_fan: self.fan(GPU_FAN, 1, "GetFan2Speed"),
        }
    }

    fn has(&self) -> Has {
        let (direct, off) = (self.direct(), self.without_card());
        let gpu = match (direct, off) {
            (Some(true), _) => Some(Gpu::Ultimate),
            (_, Some(1)) => Some(Gpu::Eco),
            (Some(false), _) | (None, Some(_)) => Some(Gpu::Standard),
            (None, None) => None,
        };
        let charging = self.energy.as_ref().and_then(|e| e.state());
        Has {
            mode: self.ask("IsSupportSmartFan").is_some_and(|n| (1..100).contains(&n)),
            overdrive: self.ask("IsSupportOD").filter(|n| *n > 0).and_then(|_| self.ask("GetODStatus")).map(|n| n == 1),
            gpu,
            gpu_lacks: [off.is_none(), false, direct.is_none()],
            charge: charging.is_some(),
            care: charging.is_some(),
            limit: charging.map(|s| if s & CARE != 0 { 80 } else { 100 }),
            ..Default::default()
        }
    }

    fn mode(&self) -> Option<u32> {
        self.ask("GetSmartFanMode").and_then(our_mode)
    }

    fn set_mode(&self, mode: u32) -> Result<(), String> {
        let to = firmware_mode(mode).ok_or("Unknown mode.")?;
        self.tell("SetSmartFanMode", to)?;
        match self.ask("GetSmartFanMode") {
            Some(now) if now == to => Ok(()),
            // Some models take the fast mode only with their own charger, and say nothing.
            Some(_) if mode == TURBO => Err("This laptop only allows Turbo with its own charger plugged in.".into()),
            Some(CUSTOM) => Err("The laptop stayed in its custom mode.".into()),
            _ => Err("The laptop did not change its mode.".into()),
        }
    }

    fn set_charge(&self, limit: u32) -> Result<(), String> {
        let energy = self.energy.as_ref().ok_or("This computer doesn't offer that.")?;
        let now = energy.state().ok_or("The battery did not answer.")?;
        let care = limit < 100;
        // The two exclude each other.
        if care && now & RAPID != 0 {
            energy.send(RAPID_OFF)?;
        }
        energy.send(if care { CARE_ON } else { CARE_OFF })?;
        match energy.state() {
            Some(now) if (now & CARE != 0) == care => Ok(()),
            _ => Err("The charge limit did not change.".into()),
        }
    }

    fn set_overdrive(&self, on: bool) -> Result<(), String> {
        self.tell("SetODStatus", on.into())?;
        if self.ask("GetODStatus") == Some(on.into()) { Ok(()) } else { Err("Overdrive did not change.".into()) }
    }

    fn set_gpu(&self, to: Gpu) -> Result<bool, String> {
        let (direct, off) = (self.direct(), self.without_card());
        let card = |mode: u32| -> Result<(), String> {
            self.firmware.call(CLASS, "SetIGPUModeStatus", &[("mode", Value::from(mode))], &[])?;
            if self.without_card() == Some(mode) { Ok(()) } else { Err("The graphics mode did not change.".into()) }
        };
        match to {
            Gpu::Eco if off.is_none() => Err("This laptop can't turn its graphics card off.".into()),
            Gpu::Eco if direct == Some(true) => Err("Switch to Standard and restart before using Eco.".into()),
            Gpu::Eco => card(1).map(|_| false),
            Gpu::Ultimate if direct.is_none() => Err("This laptop has no MUX switch.".into()),
            Gpu::Ultimate | Gpu::Standard => {
                if off.is_some_and(|m| m != 0) {
                    card(0)?;
                }
                let want = to == Gpu::Ultimate;
                if direct.is_some_and(|now| now != want) {
                    // It tells the new state only after the restart.
                    self.tell("SetGSyncStatus", want.into())?;
                    return Ok(true);
                }
                Ok(false)
            }
        }
    }

    fn probe(&self) {
        for method in [
            "IsSupportSmartFan", "GetSmartFanMode", "GetThermalMode", "IsSupportOD", "GetODStatus", "IsSupportGSync", "GetGSyncStatus",
            "IsSupportIGPUMode", "GetIGPUModeStatus", "GetCPUTemp", "GetGPUTemp", "GetFan1Speed", "GetFan2Speed",
        ] {
            println!("{method:20} -> {:?}", self.ask(method));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::firmware::fake::Fake;
    use super::*;
    use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc};

    /// Keeps what it is told, like the real one.
    fn laptop(classes: &'static [&'static str], start: &[(&'static str, u32)], charger: bool) -> Lenovo<Fake> {
        let kept: RefCell<HashMap<String, u32>> = RefCell::new(start.iter().map(|(k, v)| (k.to_string(), *v)).collect());
        let firmware = Fake::new(classes, move |name, input| {
            let method = name.split('.').next_back().unwrap();
            let given = input.first().and_then(|i| i.1.number()).unwrap_or(0) as u32;
            let mut kept = kept.borrow_mut();
            if let Some(what) = method.strip_prefix("Set") {
                if charger || (what, given) != ("SmartFanMode", 3) {
                    kept.insert(format!("Get{what}"), given);
                }
                return Some(vec![Value::from(0)]);
            }
            let key = if input.is_empty() { method.to_string() } else { format!("{method}:{given:x}") };
            kept.get(&key).map(|n| vec![Value::from(*n)])
        });
        Lenovo { firmware, energy: None }
    }
    const NEW: &[(&str, u32)] = &[
        ("IsSupportSmartFan", 6), ("GetSmartFanMode", 2), ("IsSupportOD", 1), ("GetODStatus", 0), ("IsSupportGSync", 2), ("GetGSyncStatus", 0),
        ("IsSupportIGPUMode", 3), ("GetIGPUModeStatus", 0), ("GetFeatureValue:4030001", 2400), ("GetFeatureValue:4030002", 0),
        ("GetFeatureValue:5040000", 61), ("GetFeatureValue:5050000", 0), ("GetGPUTemp", 48), ("GetFan1Speed", 9999),
    ];

    #[test]
    fn a_new_one_has_everything() {
        let l = laptop(&[CLASS, OTHER, FANS], NEW, true);
        assert_eq!(l.sensors(), Sensors { cpu_temp: Some(61), gpu_temp: Some(48), cpu_fan: Some(2400), gpu_fan: Some(0) });
        let has = l.has();
        assert_eq!((has.mode, has.overdrive, has.gpu, has.gpu_lacks, has.charge), (true, Some(false), Some(Gpu::Standard), [false; 3], false));
        for mode in [SILENT, BALANCED, TURBO] {
            l.set_mode(mode).unwrap();
            assert_eq!(l.mode(), Some(mode));
        }
        assert!(l.set_mode(3).is_err());
        l.set_overdrive(true).unwrap();
        assert_eq!(l.has().overdrive, Some(true));
    }

    #[test]
    fn older_ones_use_what_they_have() {
        let middle = laptop(&[CLASS, FANS], &[
            ("IsSupportSmartFan", 4), ("GetSmartFanMode", 255), ("Fan_GetCurrentFanSpeed:0", 21), ("Fan_GetCurrentFanSpeed:1", 2000),
            ("Fan_GetCurrentSensorTemperature:3", 55), ("Fan_GetCurrentSensorTemperature:4", 200), ("GetGPUTemp", 0),
        ], true);
        assert_eq!(middle.sensors(), Sensors { cpu_temp: Some(55), gpu_temp: None, cpu_fan: Some(2100), gpu_fan: Some(2000) });
        assert_eq!((middle.has().gpu, middle.mode()), (None, None));
        let old = laptop(&[CLASS], &[("IsSupportSmartFan", 1), ("GetSmartFanMode", 1), ("GetFan1Speed", 3100), ("IsSupportGSync", 1), ("GetGSyncStatus", 1)], true);
        assert_eq!((old.sensors().cpu_fan, old.mode(), old.has().overdrive), (Some(3100), Some(SILENT), None));
        assert_eq!((old.has().gpu, old.has().gpu_lacks), (Some(Gpu::Ultimate), [true, false, false]));
        assert!(old.set_gpu(Gpu::Eco).is_err());
        // The first Legions have the class, but no modes.
        assert!(!laptop(&[CLASS], &[("GetSmartFanMode", 0)], true).has().mode);
    }

    #[test]
    fn a_mode_that_was_ignored_is_no_success() {
        let l = laptop(&[CLASS, OTHER], NEW, false);
        assert!(l.set_mode(TURBO).unwrap_err().contains("charger"));
        assert_eq!(l.mode(), Some(BALANCED));
    }

    #[test]
    fn graphics() {
        let l = laptop(&[CLASS, OTHER], NEW, true);
        assert_eq!(l.set_gpu(Gpu::Eco), Ok(false));
        assert_eq!(l.has().gpu, Some(Gpu::Eco));
        assert_eq!(l.set_gpu(Gpu::Ultimate), Ok(true));
        assert_eq!(l.has().gpu, Some(Gpu::Ultimate));
        assert!(l.set_gpu(Gpu::Eco).unwrap_err().contains("Standard"));
        assert_eq!((l.set_gpu(Gpu::Standard), l.has().gpu), (Ok(true), Some(Gpu::Standard)));
        assert_eq!(l.set_gpu(Gpu::Standard), Ok(false));
    }

    #[test]
    fn care_for_the_battery() {
        struct Driver(Rc<Cell<u32>>, bool);
        impl Energy for Driver {
            fn state(&self) -> Option<u32> {
                Some(self.0.get())
            }
            fn send(&self, command: u8) -> Result<(), String> {
                let now = self.0.get();
                if self.1 {
                    self.0.set(match command { CARE_ON => now | CARE, CARE_OFF => now & !CARE, RAPID_OFF => now & !RAPID, _ => panic!("{command}") });
                }
                Ok(())
            }
        }
        let state = Rc::new(Cell::new(RAPID | 1 << 17));
        let mut l = laptop(&[CLASS], NEW, true);
        l.energy = Some(Box::new(Driver(state.clone(), true)));
        assert_eq!((l.has().charge, l.has().care, l.has().limit), (true, true, Some(100)));
        l.set_charge(80).unwrap();
        assert_eq!((state.get(), l.has().limit), (CARE | 1 << 17, Some(80)));
        l.set_charge(100).unwrap();
        assert_eq!(l.has().limit, Some(100));
        l.energy = Some(Box::new(Driver(state, false)));
        assert!(l.set_charge(80).is_err());
    }
}
