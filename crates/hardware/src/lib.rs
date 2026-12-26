//! Everything that touches the laptop, its accessories or the system. It has no
//! window of its own: requests come in through `requests::call`, and news goes
//! out through `control_core::event`.
#![cfg(windows)]

pub mod accessories;
mod audio;
pub mod automation;
mod battery;
pub mod brightness;
pub mod device;
mod display;
pub mod downloads;
mod fans;
pub mod helper;
mod keyboard;
pub mod keys;
#[cfg(debug_assertions)]
pub mod keyscan;
mod laptop;
mod mic;
pub mod requests;
pub mod services;
pub mod startup;
mod support;

/// Starts everything that works in the background.
pub fn start() {
    // The first look has nothing to compare with.
    laptop::system::load();
    downloads::start();
    accessories::start();
    std::thread::spawn(device::reapply_saved);
    keys::start();
    automation::start();
}
