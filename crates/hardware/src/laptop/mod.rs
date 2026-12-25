//! The computer itself. Each maker has its own way to talk to its firmware, and each way is a
//! provider here. Where there is none, Windows still offers something on every computer.
mod acpi;
mod asus;
pub mod system;
pub mod windows;

use control_core::state::Gpu;

/// Eight temperatures, then eight fan speeds.
pub type Curve = [u8; 16];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sensors {
    pub cpu_temp: Option<u32>,
    pub gpu_temp: Option<u32>,
    pub cpu_fan: Option<u32>,
    pub gpu_fan: Option<u32>,
}

/// What this one really has. A control is only shown if it is in here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Has {
    pub mode: bool,
    pub curves: bool,
    pub charge: bool,
    pub cap: bool,
    pub overdrive: Option<bool>,
    pub gpu: Option<Gpu>,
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
    open: fn() -> Result<Box<dyn Laptop>, String>,
}

const PROVIDERS: &[Provider] = &[Provider { makers: &["ASUS"], open: asus::open }];

fn provider(maker: &str) -> Option<&'static Provider> {
    let maker = maker.trim().to_uppercase();
    PROVIDERS.iter().find(|p| p.makers.iter().any(|m| maker.starts_with(m)))
}

pub struct Open {
    pub laptop: Box<dyn Laptop>,
    /// The firmware of the maker answers, and not only Windows.
    pub own: bool,
    /// Why it does not, although it should.
    pub trouble: Option<String>,
}

pub fn open() -> Open {
    let answer = crate::support::maker().and_then(|m| provider(&m)).map(|p| (p.open)());
    match answer {
        Some(Ok(laptop)) => Open { laptop, own: true, trouble: None },
        // A desktop with a board from the same maker lacks nothing.
        Some(Err(why)) => Open { laptop: Box::new(windows::Any), own: false, trouble: system::portable().then_some(why) },
        None => Open { laptop: Box::new(windows::Any), own: false, trouble: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_maker_itself_gets_its_commands() {
        assert!(provider("ASUSTeK COMPUTER INC.").is_some());
        for other in ["LENOVO", "HP", "Dell Inc.", "Acer", "Micro-Star International Co., Ltd.", "Razer", "", "Not ASUS"] {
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
