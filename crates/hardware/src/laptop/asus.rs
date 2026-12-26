//! ASUS laptops, through the driver of their System Control Interface.
use super::{acpi::*, Curve, Has, Laptop, Sensors};
use control_core::state::Gpu;
use std::sync::OnceLock;

/// Of the switch between the cards, seen first. A different one now means a restart is pending.
static BOOT_MUX: OnceLock<Option<u32>> = OnceLock::new();
/// Whether it tells its fan curves does not change.
static CURVES: OnceLock<bool> = OnceLock::new();

pub fn open() -> Result<Box<dyn Laptop>, String> {
    Ok(Box::new(Asus(Acpi::open()?)))
}

struct Asus(Acpi);

fn gpu_mode(eco: Option<u32>, mux: Option<u32>) -> Option<Gpu> {
    match (mux, eco) {
        (Some(0), _) => Some(Gpu::Ultimate),
        (_, Some(1)) => Some(Gpu::Eco),
        (_, Some(_)) | (Some(_), None) => Some(Gpu::Standard),
        _ => None,
    }
}

/// Our modes are 0 Balanced, 1 Turbo, 2 Silent; the firmware's curve table swaps the last two.
fn firmware_index(mode: u32) -> u32 {
    match mode { 1 => 2, 2 => 1, _ => 0 }
}

impl Asus {
    fn curve(&self, id: u32, mode: u32) -> Option<Curve> {
        self.0.get_buffer(id, firmware_index(mode)).filter(|b| b[..8].iter().any(|t| *t > 0))
    }
}

impl Laptop for Asus {
    fn sensors(&self) -> Sensors {
        let temp = |id| value(self.0.get(id)).filter(|t| (1..=110).contains(t));
        let fan = |id| value(self.0.get(id)).map(|v| v * 100);
        Sensors { cpu_temp: temp(CPU_TEMP), gpu_temp: temp(GPU_TEMP), cpu_fan: fan(CPU_FAN), gpu_fan: fan(GPU_FAN) }
    }

    fn has(&self) -> Has {
        let (eco, mux) = (value(self.0.get(GPU_ECO)), value(self.0.get(GPU_MUX)));
        let boot = *BOOT_MUX.get_or_init(|| mux);
        Has {
            mode: present(self.0.get(PERF_MODE)),
            curves: *CURVES.get_or_init(|| self.curve(CPU_CURVE, 0).is_some() && self.curve(GPU_CURVE, 0).is_some()),
            charge: present(self.0.get(CHARGE_LIMIT)),
            cap: present(self.0.get(PPT_SUSTAINED)),
            overdrive: value(self.0.get(OVERDRIVE)).map(|v| v == 1),
            gpu: gpu_mode(eco, mux),
            gpu_lacks: [eco.is_none(), false, mux.is_none()],
            restart: mux.is_some() && boot != mux,
            ..Default::default()
        }
    }

    fn set_mode(&self, mode: u32) -> Result<(), String> {
        self.0.set(PERF_MODE, mode)
    }

    fn curves(&self, mode: u32) -> Result<[Curve; 2], String> {
        let read = |id| self.curve(id, mode).ok_or("This laptop doesn't expose fan curves.");
        Ok([read(CPU_CURVE)?, read(GPU_CURVE)?])
    }
    fn set_curves(&self, curves: &[Curve; 2]) -> Result<(), String> {
        let cpu = self.0.set_buffer(CPU_CURVE, &curves[0]);
        self.0.set_buffer(GPU_CURVE, &curves[1]).and(cpu)
    }
    fn set_cap(&self, watts: u32) -> Result<(), String> {
        self.0.set(PPT_SUSTAINED, watts)
    }
    fn set_charge(&self, limit: u32) -> Result<(), String> {
        self.0.set(CHARGE_LIMIT, limit)
    }

    fn set_overdrive(&self, on: bool) -> Result<(), String> {
        self.0.set(OVERDRIVE, on as u32)?;
        match value(self.0.get(OVERDRIVE)) {
            Some(v) if v == on as u32 => Ok(()),
            _ => Err("Overdrive did not change.".into()),
        }
    }

    fn set_gpu(&self, target: Gpu) -> Result<bool, String> {
        let acpi = &self.0;
        let eco = value(acpi.get(GPU_ECO));
        let mux = value(acpi.get(GPU_MUX));
        match target {
            Gpu::Eco => {
                if mux == Some(0) {
                    return Err("Switch to Standard and restart before using Eco.".into());
                }
                acpi.set(GPU_ECO, 1)?;
                Ok(false)
            }
            Gpu::Standard => {
                if eco == Some(1) {
                    acpi.set(GPU_ECO, 0)?;
                }
                if mux == Some(0) {
                    acpi.set(GPU_MUX, 1)?;
                    return Ok(true);
                }
                Ok(false)
            }
            Gpu::Ultimate => {
                if mux.is_none() {
                    return Err("This laptop has no MUX switch.".into());
                }
                if eco == Some(1) {
                    acpi.set(GPU_ECO, 0)?;
                }
                acpi.set(GPU_MUX, 0)?;
                Ok(true)
            }
        }
    }

    fn probe(&self) {
        let acpi = &self.0;
        for (n, id) in [("perf", PERF_MODE), ("gpu_eco", GPU_ECO), ("gpu_mux", GPU_MUX), ("charge", CHARGE_LIMIT), ("overdrive", OVERDRIVE), ("cpu_fan", CPU_FAN), ("gpu_fan", GPU_FAN), ("cpu_temp", CPU_TEMP), ("gpu_temp", GPU_TEMP)] {
            println!("{n:10} {id:#010x} -> {:#010x}", acpi.get(id));
        }
        for (n, id) in [("fn_lock", 0x0010_0023u32), ("ppt_a0", 0x0012_00A0), ("ppt_a1", 0x0012_00A1), ("ppt_b0", 0x0012_00B0), ("ppt_b1", 0x0012_00B1), ("ppt_c0", 0x0012_00C0), ("ppt_c1", 0x0012_00C1), ("ppt_c2", 0x0012_00C2), ("nv_boost", 0x0012_00C0)] {
            println!("{n:10} {id:#010x} -> {:#010x}", acpi.get(id));
        }
        for (n, id) in [("cpu_curve", CPU_CURVE), ("gpu_curve", GPU_CURVE), ("mid_curve", MID_CURVE)] {
            for (label, arg) in [("balanced", 0), ("turbo(2)", 2), ("silent(1)", 1)] {
                println!("{n:10} {label:10} -> {:?}", acpi.get_buffer(id, arg));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gpu_modes() {
        assert_eq!(gpu_mode(Some(0), Some(1)), Some(Gpu::Standard));
        assert_eq!(gpu_mode(Some(1), Some(1)), Some(Gpu::Eco));
        assert_eq!(gpu_mode(Some(0), Some(0)), Some(Gpu::Ultimate));
        assert_eq!(gpu_mode(None, None), None);
    }
    #[test]
    fn firmware_swaps_turbo_and_silent() {
        assert_eq!([0, 1, 2].map(firmware_index), [0, 2, 1]);
    }
}
