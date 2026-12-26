//! The side of the program, without any rights.
use super::{service, Answer, Ask, Look, LONGEST, PIPE, VERSION};
use crate::laptop::{Curve, Has, Laptop, Sensors};
use control_core::{settings, state::Gpu};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::time::{Duration, Instant};
use windows::Win32::{Foundation::{ERROR_PIPE_BUSY, HANDLE}, Storage::FileSystem::SECURITY_IDENTIFICATION, System::Pipes::GetNamedPipeServerProcessId};

const SILENT: &str = "The helper with administrator rights doesn't answer.";

/// Asks once. With `from`, only the process with this number is trusted to answer.
pub fn talk(pipe: &str, ask: &Ask, from: Option<u32>) -> Result<Answer, String> {
    let start = Instant::now();
    let mut file: File = loop {
        // It may learn who asks, but not act in their name.
        match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(pipe) {
            Ok(file) => break file,
            // Busy with somebody else.
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => return Err(SILENT.into()),
        }
    };
    if let Some(from) = from {
        let mut other = 0;
        unsafe { GetNamedPipeServerProcessId(HANDLE(file.as_raw_handle()), &mut other) }.map_err(|_| SILENT)?;
        if other != from {
            return Err("Another program took the place of the helper.".into());
        }
    }
    let mut text = serde_json::to_vec(ask).map_err(|e| e.to_string())?;
    text.push(b'\n');
    file.write_all(&text).map_err(|_| SILENT)?;
    let mut line = vec![];
    BufReader::new(file.take(LONGEST as u64)).read_until(b'\n', &mut line).map_err(|_| SILENT)?;
    serde_json::from_slice(&line).map_err(|_| SILENT.into())
}

fn ask(what: &Ask) -> Result<Answer, String> {
    // It ends by itself after a while. It may do so just now, so there is a second try.
    let mut last = SILENT.to_string();
    for _ in 0..2 {
        match service::start().and_then(|process| talk(PIPE, what, Some(process))) {
            Ok(Answer::Failed(why)) => return Err(why),
            Ok(gave) => return Ok(gave),
            Err(why) => last = why,
        }
    }
    Err(last)
}

pub fn there() -> bool {
    service::installed()
}

/// Whether it was tried with this version, and had nothing to offer.
pub fn useless() -> bool {
    settings::load().no_helper.as_deref() == Some(env!("CARGO_PKG_VERSION"))
}

/// Asks Windows for the rights, once, and installs it. False if this model has nothing it could be
/// used for. Then nothing was installed either.
pub fn set_up() -> Result<bool, String> {
    let file = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(super::FILE);
    if !file.is_file() {
        return Err("The helper is missing. Install Skylight Control again.".into());
    }
    match crate::services::elevate(&file, "--set-up", 60_000)? {
        0 => ask(&Ask::Look).map(|_| true),
        service::NOTHING => {
            // Not offered again until there is a version that may know more.
            settings::update(|s| s.no_helper = Some(env!("CARGO_PKG_VERSION").into()));
            Ok(false)
        }
        code => Err(format!("The helper could not be installed (code {code}).")),
    }
}

/// None if the one that is installed is too old for this program.
pub fn open() -> Result<Option<Box<dyn Laptop>>, String> {
    match ask(&Ask::Look)? {
        Answer::Look(look) if look.version < VERSION => Ok(None),
        Answer::Look(look) => Ok(Some(Box::new(Remote(look)))),
        _ => Err(SILENT.into()),
    }
}

/// The laptop as the helper saw it a moment ago.
struct Remote(Look);

fn done(what: Ask) -> Result<(), String> {
    ask(&what).map(|_| ())
}

impl Laptop for Remote {
    fn sensors(&self) -> Sensors {
        self.0.sensors
    }
    fn has(&self) -> Has {
        self.0.has
    }
    fn mode(&self) -> Option<u32> {
        self.0.mode
    }
    fn set_mode(&self, mode: u32) -> Result<(), String> {
        done(Ask::Mode(mode))
    }
    fn curves(&self, mode: u32) -> Result<[Curve; 2], String> {
        match ask(&Ask::Curves(mode))? {
            Answer::Curves(c) => Ok(c),
            _ => Err(SILENT.into()),
        }
    }
    fn set_curves(&self, curves: &[Curve; 2]) -> Result<(), String> {
        done(Ask::SetCurves(*curves))
    }
    fn set_cap(&self, watts: u32) -> Result<(), String> {
        done(Ask::Cap(watts))
    }
    fn set_charge(&self, limit: u32) -> Result<(), String> {
        done(Ask::Charge(limit))
    }
    fn set_overdrive(&self, on: bool) -> Result<(), String> {
        done(Ask::Overdrive(on))
    }
    fn set_gpu(&self, to: Gpu) -> Result<bool, String> {
        match ask(&Ask::Gpu(to))? {
            Answer::Restart(later) => Ok(later),
            _ => Err(SILENT.into()),
        }
    }
    fn probe(&self) {
        println!("{:#?}", self.0);
    }
}
