//! The computer itself. Each maker has its own way to talk to its firmware, and each way is a
//! provider here. Where there is none, Windows still offers something on every computer.
mod acer;
mod acpi;
mod asus;
mod dell;
mod energy;
mod firmware;
mod hp;
mod lenovo;
pub mod system;
pub mod windows;

use control_core::state::Gpu;
use serde::{Deserialize, Serialize};

/// Eight temperatures, then eight fan speeds.
pub type Curve = [u8; 16];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sensors {
    pub cpu_temp: Option<u32>,
    pub gpu_temp: Option<u32>,
    pub cpu_fan: Option<u32>,
    pub gpu_fan: Option<u32>,
}

/// What this one really has. A control is only shown if it is in here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Has {
    pub mode: bool,
    /// Modes that are missing here, by their number: Balanced, Turbo, Silent.
    pub lacks: [bool; 3],
    pub curves: bool,
    pub charge: bool,
    /// Charging only knows to stop early or not. The maker decides where.
    pub care: bool,
    /// The limit that is set, where that can be read.
    pub limit: Option<u32>,
    pub cap: bool,
    pub overdrive: Option<bool>,
    pub gpu: Option<Gpu>,
    /// Graphics modes that are missing here: Eco, Standard, Ultimate.
    pub gpu_lacks: [bool; 3],
    /// The graphics mode changes with the next restart.
    pub restart: bool,
}

const NOT_HERE: &str = "This computer doesn't offer that.";

/// A connection to the firmware, open for one request.
pub trait Laptop {
    fn sensors(&self) -> Sensors;
    fn has(&self) -> Has;
    /// The mode it is in, where that can be read.
    fn mode(&self) -> Option<u32> {
        None
    }
    /// It keeps the mode by itself, apart for battery and charger, and over a restart.
    fn remembers(&self) -> bool {
        false
    }
    /// Also brings back the maker's own fan curves and power limit for that mode.
    fn set_mode(&self, mode: u32) -> Result<(), String>;
    /// How the fans came, processor and graphics.
    fn curves(&self, _mode: u32) -> Result<[Curve; 2], String> {
        Err("This laptop doesn't expose fan curves.".into())
    }
    fn set_curves(&self, _curves: &[Curve; 2]) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    fn set_cap(&self, _watts: u32) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    fn set_charge(&self, _limit: u32) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    fn set_overdrive(&self, _on: bool) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    /// True when a restart is needed to finish.
    fn set_gpu(&self, _to: Gpu) -> Result<bool, String> {
        Err(NOT_HERE.into())
    }
    fn probe(&self) {}
}

pub struct Provider {
    /// As the firmware names the maker, in capitals. It only has to start like this.
    makers: &'static [&'static str],
    name: &'static str,
    /// The class in its firmware, if that only listens to an administrator. Then the helper asks it.
    class: Option<&'static str>,
    open: fn() -> Result<Box<dyn Laptop>, String>,
}

const PROVIDERS: &[Provider] = &[
    Provider { makers: &["ACER"], name: "Acer", class: Some(acer::CLASS), open: || Ok(Box::new(acer::Acer(firmware::Wmi::open()?))) },
    Provider { makers: &["ALIENWARE"], name: "Alienware", class: Some(dell::CLASS), open: open_dell },
    Provider { makers: &["ASUS"], name: "ASUS", class: None, open: asus::open },
    Provider { makers: &["DELL"], name: "Dell", class: Some(dell::CLASS), open: open_dell },
    Provider { makers: &["HP", "HEWLETT-PACKARD"], name: "HP", class: Some(hp::CLASS), open: || {
        Ok(Box::new(hp::Hp::new(firmware::Wmi::open()?, &crate::support::board().unwrap_or_default())))
    } },
    Provider { makers: &["LENOVO"], name: "Lenovo", class: Some(lenovo::CLASS), open: || {
        let energy = energy::Driver::open().map(|d| Box::new(d) as Box<dyn lenovo::Energy>);
        Ok(Box::new(lenovo::Lenovo { firmware: firmware::Wmi::open()?, energy }))
    } },
];

fn open_dell() -> Result<Box<dyn Laptop>, String> {
    Ok(Box::new(dell::Dell::new(firmware::Wmi::open()?, &crate::support::model())))
}

fn provider(maker: &str) -> Option<&'static Provider> {
    let maker = maker.trim().to_uppercase();
    // A whole word, or more of the same one at ASUSTeK. Never another maker that starts the same.
    let is = |m: &str| maker.strip_prefix(m).is_some_and(|rest| m == "ASUS" || !rest.starts_with(|c: char| c.is_alphanumeric()));
    PROVIDERS.iter().find(|p| p.makers.iter().any(|m| is(m)))
}

/// It has anything to show or to set.
pub fn useful(laptop: &dyn Laptop) -> bool {
    laptop.has() != Has::default() || laptop.sensors() != Sensors::default()
}

/// For the helper: the firmware without a detour. It works out itself what it runs on.
pub fn firmware_itself() -> Result<Box<dyn Laptop>, String> {
    match ours() {
        Some(p) if p.class.is_some() => (p.open)(),
        _ => Err("The helper is not needed on this computer.".into()),
    }
}

/// The provider for this computer, if its firmware has what the provider needs. That never changes.
fn ours() -> Option<&'static Provider> {
    static OURS: std::sync::OnceLock<Option<&'static Provider>> = std::sync::OnceLock::new();
    *OURS.get_or_init(|| {
        crate::support::maker().and_then(|m| provider(&m)).filter(|p| p.class.is_none_or(firmware::offers))
    })
}

pub struct Open {
    pub laptop: Box<dyn Laptop>,
    /// The firmware of the maker answers, and not only Windows.
    pub own: bool,
    /// Why it does not, although it should.
    pub trouble: Option<String>,
    /// The maker whose controls are there as soon as the user lets the helper in.
    pub offer: Option<&'static str>,
}

pub fn open() -> Open {
    let any = |trouble, offer| Open { laptop: Box::new(windows::Any), own: false, trouble, offer };
    let Some(p) = ours() else { return any(None, None) };
    if p.class.is_none() {
        return match (p.open)() {
            Ok(laptop) => Open { laptop, own: true, trouble: None, offer: None },
            // A desktop with a board from the same maker lacks nothing.
            Err(why) => any(system::portable().then_some(why), None),
        };
    }
    if !crate::helper::there() {
        return any(None, (!crate::helper::useless()).then_some(p.name));
    }
    match crate::helper::open() {
        // It has the class, and nothing that is known here. Windows still offers its own.
        Ok(Some(laptop)) if !useful(&*laptop) => any(None, None),
        Ok(Some(laptop)) => Open { laptop, own: true, trouble: None, offer: None },
        Ok(None) => any(None, Some(p.name)),
        Err(why) => any(Some(why), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_maker_itself_gets_its_commands() {
        assert!(provider("ASUSTeK COMPUTER INC.").is_some());
        for (maker, name) in [
            ("LENOVO", "Lenovo"), ("HP", "HP"), ("Hewlett-Packard", "HP"), ("Dell Inc.", "Dell"), ("Alienware", "Alienware"), ("Acer", "Acer"),
        ] {
            assert_eq!(provider(maker).map(|p| p.name), Some(name));
        }
        for other in ["Micro-Star International Co., Ltd.", "Razer", "", "Not ASUS", "HPE", "Acerola", "Dellinger"] {
            assert!(provider(other).is_none(), "{other}");
        }
    }
    #[test]
    fn what_a_computer_lacks_is_refused() {
        let any = windows::Any;
        assert!(any.set_charge(80).is_err() && any.set_cap(45).is_err() && any.set_overdrive(true).is_err());
        assert!(any.set_gpu(Gpu::Eco).is_err() && any.curves(0).is_err() && any.set_curves(&[[0; 16]; 2]).is_err());
        assert!(any.set_mode(3).is_err());
    }
}
