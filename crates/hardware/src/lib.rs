//! Everything that touches the laptop, its accessories or the system. It has no
//! window of its own: requests come in through `requests::call`, and news goes
//! out through `control_core::event`.
#![cfg(windows)]

pub mod accessories;
mod acpi;
mod audio;
pub mod automation;
mod battery;
pub mod brightness;
pub mod device;
mod display;
pub mod downloads;
mod fans;
mod keyboard;
pub mod keys;
#[cfg(debug_assertions)]
pub mod keyscan;
mod mic;
pub mod requests;
pub mod services;
pub mod startup;
mod support;

/// Starts everything that works in the background.
pub fn start() {
    downloads::start();
    accessories::start();
    std::thread::spawn(device::reapply_saved);
    std::thread::spawn(control_core::skylight::renew);
    keys::start();
    automation::start();
}
