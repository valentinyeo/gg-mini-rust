//! Colors the Apex Pro Mini by on-board profile while SteelSeries GG is closed.
//!
//! The keyboard switches profiles itself (SteelSeries + Z) and reports the new
//! slot, and this app answers with one color frame. It also selects FN Build when
//! Fortnite starts and Office when it closes.
#![windows_subsystem = "windows"]

#[cfg(any(windows, test))]
mod game;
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
