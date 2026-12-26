//! Alienware and the Dell G series, through the class their firmware has for Alienware Command Center.
//!
//! The firmware lists what it has: first the fans, then the sensors, then the modes.
use super::firmware::Firmware;
use super::{Has, Laptop, Sensors};
use control_core::state::{BALANCED, SILENT, TURBO};

pub const CLASS: &str = "AWCCWmiMethodFunction";

const DESCRIPTION: u32 = 2;
const RESOURCE: u32 = 3;
const TEMPERATURE: u32 = 4;
const FAN: u32 = 5;
const MODE_NOW: u32 = 0x0B;

const CPU: u32 = 1;
const GPU: u32 = 6;
const CPU_FAN: u32 = 0x32;
const GPU_FAN: u32 = 0x33;
/// What the G key turns on. Not every firmware lists it.
const G_MODE: u32 = 0xAB;

/// Best first. A firmware has only one of the two families.
const QUIET: [u32; 4] = [0xA3, 0x96, 0xA5, 0xA2];
const EVEN: [u32; 2] = [0xA0, 0x97];
const FAST: [u32; 5] = [0xA4, 0x99, G_MODE, 0xA1, 0x98];

pub struct Dell<F> {
    pub firmware: F,
    modes: [Option<u32>; 3],
}

impl<F: Firmware> Dell<F> {
    pub fn new(firmware: F, model: &str) -> Self {
        let mut me = Self { firmware, modes: [None; 3] };
        let mut listed = me.listed();
        if !listed.is_empty() && has_g_mode(model) {
            listed.push(G_MODE);
        }
        let first = |of: &[u32]| of.iter().copied().find(|m| listed.contains(m));
        // Numbered as ours: balanced, turbo, silent.
        me.modes = [first(&EVEN), first(&FAST), first(&QUIET)];
        me
    }

    fn call(&self, method: &str, operation: u32, a: u32) -> Option<u32> {
        // Two numbers mean that it failed.
        self.firmware.number(CLASS, method, &[("arg2", operation | a << 8)], "argr").filter(|n| *n < 0xFFFF_FFFE)
    }
    fn info(&self, operation: u32, a: u32) -> Option<u32> {
        self.call("Thermal_Information", operation, a)
    }
    fn listed(&self) -> Vec<u32> {
        let Some(counts) = self.info(DESCRIPTION, 0) else { return vec![] };
        let counts = counts.to_le_bytes().map(u32::from);
        if counts.iter().any(|c| *c > 16) {
            return vec![];
        }
        let before = counts[0] + counts[1] + counts[2];
        // Some count more modes than they have.
        (before..before + counts[3]).map_while(|i| self.info(RESOURCE, i)).map(|id| id & 0xFF).collect()
    }
}

/// These have it without listing it. From the Linux driver.
fn has_g_mode(model: &str) -> bool {
    const MODELS: [&str; 11] = [
        "Alienware 16 Area-51", "Alienware 16X Aurora", "Alienware 18 Area-51", "Alienware 16 Aurora", "Alienware m16 R1", "Alienware m18",
        "Alienware x16", "Dell G15", "Dell G16", "G3 ", "G5 ",
    ];
    MODELS.iter().any(|m| model.starts_with(m)) && !model.starts_with("Alienware m16 R1 AMD")
}

impl<F: Firmware> Laptop for Dell<F> {
    fn sensors(&self) -> Sensors {
        let temp = |id| self.info(TEMPERATURE, id).filter(|t| (1..=110).contains(t));
        let fan = |id| self.info(FAN, id).filter(|r| *r < 15_000);
        Sensors { cpu_temp: temp(CPU), gpu_temp: temp(GPU), cpu_fan: fan(CPU_FAN), gpu_fan: fan(GPU_FAN) }
    }

    fn has(&self) -> Has {
        Has { mode: self.modes.iter().flatten().count() > 1, lacks: self.modes.map(|m| m.is_none()), ..Default::default() }
    }

    fn mode(&self) -> Option<u32> {
        let now = self.info(MODE_NOW, 0)?;
        [(BALANCED, &EVEN[..]), (TURBO, &FAST), (SILENT, &QUIET)].into_iter().find(|(_, all)| all.contains(&now)).map(|m| m.0)
    }

    fn set_mode(&self, mode: u32) -> Result<(), String> {
        let to = self.modes.get(mode as usize).copied().flatten().ok_or("This laptop doesn't have that mode.")?;
        // The G key keeps a state of its own, which has to follow.
        let key = |operation| self.call("GameShiftStatus", operation, 0);
        if key(2).is_some_and(|on| (on == 1) != (to == G_MODE)) {
            key(1);
        }
        self.call("Thermal_Control", 1, to).ok_or("The laptop refused the mode.")?;
        // Older ones cannot tell.
        match self.info(MODE_NOW, 0) {
            Some(now) if now != to => Err("The laptop did not change its mode.".into()),
            _ => Ok(()),
        }
    }

    fn probe(&self) {
        println!("description {:x?}, modes {:x?}, now {:x?}", self.info(DESCRIPTION, 0), self.listed(), self.info(MODE_NOW, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::super::firmware::{fake::Fake, Value};
    use super::*;
    use std::cell::Cell;

    fn laptop(description: u32, list: &'static [u32], reads: bool, key: bool, model: &str) -> Dell<Fake> {
        let (now, shift) = (Cell::new(list[4]), Cell::new(0));
        let firmware = Fake::new(&[CLASS], move |name, input| {
            let arg = input[0].1.number()? as u32;
            let (op, a) = (arg & 0xFF, arg >> 8 & 0xFF);
            Some(vec![Value::from(match (name.split('.').next_back()?, op) {
                ("Thermal_Information", DESCRIPTION) => description,
                ("Thermal_Information", RESOURCE) => *list.get(a as usize).unwrap_or(&u32::MAX),
                ("Thermal_Information", TEMPERATURE) if a == CPU => 52,
                ("Thermal_Information", FAN) if a == CPU_FAN => 2300,
                ("Thermal_Information", MODE_NOW) if reads => now.get(),
                ("Thermal_Control", 1) => {
                    now.set(a);
                    0
                }
                ("GameShiftStatus", 2) if key => shift.get(),
                ("GameShiftStatus", 1) if key => {
                    shift.set(shift.get() ^ 1);
                    shift.get()
                }
                _ => u32::MAX,
            })])
        });
        Dell::new(firmware, model)
    }

    #[test]
    fn an_older_one_lists_its_modes() {
        // As in the firmware of an Alienware 17 R5.
        let l = laptop(0x0400_0202, &[0x32, 0x33, 0x101, 0x106, 0x96, 0x97, 0x98, 0x99], false, false, "Alienware 17 R5");
        assert_eq!(l.modes, [Some(0x97), Some(0x99), Some(0x96)]);
        assert_eq!(l.sensors(), Sensors { cpu_temp: Some(52), gpu_temp: None, cpu_fan: Some(2300), gpu_fan: None });
        assert_eq!((l.has().mode, l.has().lacks, l.mode()), (true, [false; 3], None));
        assert!(l.set_mode(SILENT).is_ok() && l.set_mode(3).is_err());
    }

    #[test]
    fn the_g_key_follows() {
        let l = laptop(0x0300_0202, &[0x32, 0x33, 0x101, 0x106, 0xA0, 0xA1, 0xA3], true, true, "Dell G15 5520");
        assert_eq!((l.modes, l.mode()), ([Some(0xA0), Some(G_MODE), Some(0xA3)], Some(BALANCED)));
        for mode in [TURBO, SILENT, TURBO, BALANCED] {
            l.set_mode(mode).unwrap();
            assert_eq!((l.mode(), l.call("GameShiftStatus", 2, 0)), (Some(mode), Some((mode == TURBO) as u32)));
        }
    }

    #[test]
    fn nonsense_is_not_believed() {
        assert!(!laptop(u32::MAX, &[0; 5], true, false, "Dell G15 5510").has().mode);
        assert!(!laptop(0x04FF_0202, &[0x97; 9], true, false, "G5 5590").has().mode);
        // One that counts more than it has.
        let l = laptop(0x0900_0202, &[0x32, 0x33, 0x101, 0x106, 0xA0, 0xA1], true, false, "Alienware m15 R6");
        assert_eq!((l.modes, l.has().lacks), ([Some(0xA0), Some(0xA1), None], [false, false, true]));
        assert!(l.set_mode(SILENT).is_err());
        assert!(!has_g_mode("Alienware m16 R1 AMD") && has_g_mode("Alienware m16 R1") && !has_g_mode("XPS 15"));
    }
}
