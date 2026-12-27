//! Leaves the fan to the BIOS while Fortnite runs, by closing TPFanControl when
//! the game starts and opening it again when the game closes.
//!
//! TPFanControl is only ever asked to end itself. Its "End program" command gives
//! the fan back to the BIOS first and stays open if that fails. Killing it could
//! leave the fan stuck at its last speed.

use crate::{
    game::{Change, Watch, CHECK_INTERVAL},
    log::Log,
    windows::{find_process, launch, send_menu_command},
};
use std::{io, path::Path, thread::sleep, time::Duration};

const FAN_CONTROL: &str = "TPFanControl.exe";
const FAN_CONTROL_PATH: &str = "C:\\Program Files\\TPFanControl\\TPFanControl.exe";
/// "End program" in TPFanControl's menu (approot.cpp and fancontrol.cpp).
const END_PROGRAM: usize = 5020;
/// TPFanControl may finish a 5 second fan cycle before it closes.
const CLOSE_CHECKS: u32 = 20;

/// Argument that makes this app close TPFanControl and exit. TPFanControl runs
/// as administrator, so only an administrator process may send it commands.
pub const CLOSE_ARGUMENT: &str = "--close-fan-control";

pub fn run(log: Log) {
    if !Path::new(FAN_CONTROL_PATH).exists() {
        return;
    }
    let mut watch = Watch::default();
    loop {
        match watch.check() {
            Some(Change::Started) => report(&log, "fan to BIOS", close()),
            Some(Change::Closed) => report(&log, "fan to TPFanControl", open()),
            None => {}
        }
        sleep(CHECK_INTERVAL);
    }
}

/// Runs in the administrator copy of this app.
pub fn send_close_command() {
    if let Ok(Some(process)) = find_process(FAN_CONTROL) {
        send_menu_command(process, END_PROGRAM);
    }
}

fn close() -> io::Result<&'static str> {
    if find_process(FAN_CONTROL)?.is_none() {
        return Ok("TPFanControl was not running");
    }
    let own_path = std::env::current_exe()?;
    launch("runas", &own_path.to_string_lossy(), CLOSE_ARGUMENT)?;
    for _ in 0..CLOSE_CHECKS {
        sleep(Duration::from_secs(1));
        if find_process(FAN_CONTROL)?.is_none() {
            return Ok("TPFanControl closed");
        }
    }
    Err(io::Error::other("TPFanControl is still running"))
}

fn open() -> io::Result<&'static str> {
    if find_process(FAN_CONTROL)?.is_some() {
        return Ok("TPFanControl was already running");
    }
    launch("open", FAN_CONTROL_PATH, "")?;
    Ok("TPFanControl opened")
}

fn report(log: &Log, action: &str, result: io::Result<&str>) {
    match result {
        Ok(outcome) => log.line(&format!("{action}: {outcome}")),
        Err(error) => log.line(&format!("{action} FAILED: {error}")),
    }
}
