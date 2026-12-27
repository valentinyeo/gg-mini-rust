//! Colors the Apex Pro Mini by on-board profile while SteelSeries GG is closed.
//!
//! The keyboard switches profiles itself (SteelSeries + Z) and reports the new
//! slot, and this app answers with one color frame. It also selects a
//! Fortnite profile while the game is in front, and leaves the laptop fan to the
//! BIOS while the game runs.
#![windows_subsystem = "windows"]

#[cfg(windows)]
mod fan;
#[cfg(any(windows, test))]
mod game;
#[cfg(windows)]
mod keyboard;
#[cfg(windows)]
mod log;
#[cfg(any(windows, test))]
mod protocol;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
fn main() {
    if std::env::args().nth(1).is_some_and(|argument| fan::send_command(&argument)) {
        return;
    }
    let log = log::Log::open();
    let fan_log = log.clone();
    std::thread::spawn(move || fan::run(fan_log));
    keyboard::run(log);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("gg-mini only runs on Windows");
}
