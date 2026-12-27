//! Colors the Apex Pro Mini by on-board profile while SteelSeries GG is closed.
//!
//! The keyboard switches profiles itself (SteelSeries + Z) and reports the new
//! slot. This app sleeps until that report arrives, then sends one color frame.
#![windows_subsystem = "windows"]

#[cfg(any(windows, test))]
mod protocol;
#[cfg(windows)]
mod keyboard;

#[cfg(windows)]
fn main() {
    keyboard::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("gg-mini only runs on Windows");
}
