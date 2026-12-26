//! Most makers' firmware only listens to an administrator. The program itself never runs as one.
//! What needs it is done by a service with a short, fixed list of requests, which is installed
//! once, if the user wants it, starts when it is asked, and ends when nobody needs it.
mod client;
mod server;
mod service;

use crate::laptop::{Curve, Has, Laptop, Sensors};
use control_core::state::Gpu;
use serde::{Deserialize, Serialize};

pub use client::{open, set_up, there, useless};
pub use service::{main, FILE, NAME};

/// Goes up when an installed helper is too old for something new. Every step means that
/// Windows asks the user once more, so it only does when there is a reason.
pub const VERSION: u32 = 1;

const PIPE: &str = r"\\.\pipe\SkylightControlHelper";
/// Nothing that is asked or answered is longer.
const LONGEST: usize = 4096;

/// All that can be asked for. There is no way to pass anything on to the firmware as it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Ask {
    Look,
    Mode(u32),
    Curves(u32),
    SetCurves([Curve; 2]),
    Cap(u32),
    Charge(u32),
    Overdrive(bool),
    Gpu(Gpu),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Look {
    version: u32,
    sensors: Sensors,
    has: Has,
    mode: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Answer {
    Look(Look),
    Curves([Curve; 2]),
    Restart(bool),
    Done,
    Failed(String),
}

/// Checks everything again. Whoever asks may be any program of the user.
fn answer(laptop: &dyn Laptop, ask: Ask) -> Answer {
    let has = || laptop.has();
    let no = || Err("This computer doesn't offer that.".to_string());
    let done = match ask {
        Ask::Look => return Answer::Look(Look { version: VERSION, sensors: laptop.sensors(), has: has(), mode: laptop.mode() }),
        Ask::Curves(mode) if mode < 3 => laptop.curves(mode).map(Answer::Curves),
        Ask::Gpu(to) => match has() {
            Has { gpu: Some(_), gpu_lacks, .. } if !gpu_lacks[to as usize] => laptop.set_gpu(to).map(Answer::Restart),
            _ => no(),
        },
        ask => match ask {
            Ask::Mode(mode) if mode < 3 && has().mode && !has().lacks[mode as usize] => laptop.set_mode(mode),
            Ask::Charge(limit) if (50..=100).contains(&limit) && has().charge => laptop.set_charge(limit),
            Ask::Overdrive(on) if has().overdrive.is_some() => laptop.set_overdrive(on),
            Ask::Cap(watts) if control_core::fans::POWER_CAPS.contains(&watts) && has().cap => laptop.set_cap(watts),
            Ask::SetCurves(curves) if has().curves => safe(laptop, &curves).and_then(|_| laptop.set_curves(&curves)),
            _ => return Answer::Failed("This computer doesn't offer that.".into()),
        }
        .map(|_| Answer::Done),
    };
    done.unwrap_or_else(Answer::Failed)
}

/// No fan may turn slower than in the maker's own quiet mode.
fn safe(laptop: &dyn Laptop, curves: &[Curve; 2]) -> Result<(), String> {
    use control_core::fans::{resample, validate};
    let quiet = laptop.curves(control_core::state::SILENT)?;
    for (new, quiet) in curves.iter().zip(&quiet) {
        validate(&resample(new), &resample(quiet))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Pretend {
        pub has: Has,
        pub told: RefCell<Vec<String>>,
    }
    impl Pretend {
        fn note(&self, what: String) -> Result<(), String> {
            self.told.borrow_mut().push(what);
            Ok(())
        }
    }
    impl Laptop for Pretend {
        fn sensors(&self) -> Sensors {
            Sensors { cpu_temp: Some(50), ..Default::default() }
        }
        fn has(&self) -> Has {
            self.has
        }
        fn mode(&self) -> Option<u32> {
            Some(2)
        }
        fn set_mode(&self, mode: u32) -> Result<(), String> {
            self.note(format!("mode {mode}"))
        }
        fn set_charge(&self, limit: u32) -> Result<(), String> {
            self.note(format!("charge {limit}"))
        }
        fn set_gpu(&self, to: Gpu) -> Result<bool, String> {
            self.note(format!("{to:?}")).map(|_| true)
        }
        fn set_overdrive(&self, on: bool) -> Result<(), String> {
            self.note(format!("overdrive {on}"))
        }
        fn curves(&self, _: u32) -> Result<[Curve; 2], String> {
            Ok([[30, 40, 50, 60, 70, 80, 90, 100, 0, 10, 20, 30, 40, 50, 60, 70]; 2])
        }
        fn set_curves(&self, _: &[Curve; 2]) -> Result<(), String> {
            self.note("curves".into())
        }
    }

    #[test]
    fn only_what_is_there_and_makes_sense() {
        let none = Pretend::default();
        let refused = |l: &Pretend, ask| matches!(answer(l, ask), Answer::Failed(_));
        for ask in [Ask::Mode(0), Ask::Charge(80), Ask::Overdrive(true), Ask::Gpu(Gpu::Eco), Ask::Cap(45), Ask::SetCurves([[0; 16]; 2])] {
            assert!(refused(&none, ask.clone()), "{ask:?}");
        }
        assert!(none.told.borrow().is_empty());

        let has = Has { mode: true, charge: true, curves: true, overdrive: Some(false), gpu: Some(Gpu::Standard), ..Default::default() };
        let l = Pretend { has: Has { lacks: [false, false, true], gpu_lacks: [true, false, false], ..has }, ..Default::default() };
        for ask in [Ask::Mode(2), Ask::Mode(3), Ask::Mode(u32::MAX), Ask::Charge(0), Ask::Charge(49), Ask::Charge(101), Ask::Gpu(Gpu::Eco), Ask::Curves(3)] {
            assert!(refused(&l, ask.clone()), "{ask:?}");
        }
        let quiet = l.curves(2).unwrap();
        let mut slow = quiet;
        slow[1][15] = 60;
        assert!(refused(&l, Ask::SetCurves(slow)));
        assert!(l.told.borrow().is_empty());
        for ask in [Ask::Mode(1), Ask::Charge(80), Ask::Overdrive(true), Ask::SetCurves(quiet)] {
            assert_eq!(answer(&l, ask), Answer::Done);
        }
        assert_eq!(answer(&l, Ask::Gpu(Gpu::Ultimate)), Answer::Restart(true));
        assert_eq!(*l.told.borrow(), ["mode 1", "charge 80", "overdrive true", "curves", "Ultimate"]);
        let Answer::Look(look) = answer(&l, Ask::Look) else { panic!() };
        assert_eq!((look.version, look.mode, look.has), (VERSION, Some(2), l.has));
    }

    #[test]
    fn an_older_helper_is_still_understood() {
        let old: Answer = serde_json::from_str(r#"{"look":{"version":0,"has":{"mode":true}}}"#).unwrap();
        assert!(matches!(old, Answer::Look(l) if l.has.mode && l.has.lacks == [false; 3]));
        assert!(serde_json::from_str::<Ask>(r#"{"run":"calc.exe"}"#).is_err());
    }
}
