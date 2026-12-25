#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// Linux has no window for these yet.
#[cfg_attr(not(windows), allow(dead_code))]
mod control;
#[cfg_attr(not(windows), allow(dead_code))]
mod desk;
#[cfg(any(test, feature = "preview"))]
mod pretend;
#[cfg_attr(not(windows), allow(dead_code))]
mod scene;
#[cfg(feature = "preview")]
mod shot;
#[cfg_attr(not(windows), allow(dead_code))]
mod view;
#[cfg(windows)]
mod windows;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(feature = "preview")]
    if args.first().is_some_and(|a| a == "--shot") {
        if let Err(why) = shot::run(args.into_iter().skip(1)) {
            eprintln!("{why}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    if let Err(why) = windows::run(&args) {
        eprintln!("{why}");
        std::process::exit(1);
    }
    #[cfg(not(windows))]
    let _ = args;
}
