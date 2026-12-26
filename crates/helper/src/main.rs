//! Runs as a service. See `control_hardware::helper` for what it does and what it refuses.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    std::process::exit(control_hardware::helper::main(std::env::args().nth(1).as_deref()));
}
