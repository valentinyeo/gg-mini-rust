//! Leaves the fan to the BIOS while Fortnite is played, by closing TPFanControl when
//! the game comes to the front. Opens it again, in its Quiet mode, when the game
//! closes or stays in the background.
//!
//! TPFanControl is only ever asked to end itself. Its "End program" command gives
//! the fan back to the BIOS first and stays open if that fails. Killing it could
//! leave the fan stuck at its last speed.

use crate::{
    activity::Activity,
    log::Log,
    windows::{announce_taskbar, find_process, launch, send_menu_command},
};
use std::{io, path::Path, thread::sleep, time::Duration};

const FAN_CONTROL: &str = "TPFanControl.exe";
const FAN_CONTROL_PATH: &str = "C:\\Program Files\\TPFanControl\\TPFanControl.exe";
/// "End program" in TPFanControl's menu (approot.cpp and fancontrol.cpp).
const END_PROGRAM: usize = 5020;
/// Its second smart mode, labelled "Quiet" in this laptop's TPFanControl.ini.
/// TPFanControl always starts in the first one and has no setting to change that.
const QUIET_MODE: usize = 5004;
/// TPFanControl may finish a 5 second fan cycle before it closes.
const CLOSE_CHECKS: u32 = 20;
/// TPFanControl needs a moment after launch before it has a window, and longer
/// while Windows is still signing in.
const WINDOW_CHECKS: u32 = 60;

/// Arguments that make this app send TPFanControl one command and exit.
/// TPFanControl runs as administrator, so only an administrator process may
/// send it commands.
const CLOSE_ARGUMENT: &str = "--close-fan-control";
const QUIET_ARGUMENT: &str = "--quiet-fan-control";
const STARTUP_ARGUMENT: &str = "--set-up-fan-control";

pub fn hand_over(activity: Activity, log: &Log) {
    if !Path::new(FAN_CONTROL_PATH).exists() {
        return;
    }
    match activity {
        Activity::Playing => log.outcome("fan to BIOS", close()),
        Activity::Working => log.outcome("fan to TPFanControl", open()),
    }
}

/// Repairs what goes wrong when TPFanControl starts at sign-in: it is in its other
/// smart mode, and has no tray icon if it started before the taskbar. Does not open
/// TPFanControl, only waits for it, in the administrator copy.
pub fn set_up(log: &Log) {
    if Path::new(FAN_CONTROL_PATH).exists() {
        let result = launch_as_administrator(STARTUP_ARGUMENT);
        log.outcome("fan at startup", result.map(|()| "Quiet mode and tray icon requested"));
    }
}

/// Runs in the administrator copy of this app. Returns false if `argument` is
/// not one of the fan commands.
pub fn send_command(argument: &str) -> bool {
    match argument {
        CLOSE_ARGUMENT => {
            send(END_PROGRAM);
        }
        QUIET_ARGUMENT => {
            select_quiet_mode();
        }
        STARTUP_ARGUMENT => {
            if select_quiet_mode() {
                if let Ok(Some(process)) = find_process(FAN_CONTROL) {
                    announce_taskbar(process);
                }
            }
        }
        _ => return false,
    }
    true
}

/// Waits for TPFanControl's window. Returns false if it never appears.
fn select_quiet_mode() -> bool {
    for _ in 0..WINDOW_CHECKS {
        if send(QUIET_MODE) {
            return true;
        }
        sleep(Duration::from_secs(1));
    }
    false
}

fn send(command: usize) -> bool {
    match find_process(FAN_CONTROL) {
        Ok(Some(process)) => send_menu_command(process, command) > 0,
        _ => false,
    }
}

fn launch_as_administrator(argument: &str) -> io::Result<()> {
    let own_path = std::env::current_exe()?;
    launch("runas", &own_path.to_string_lossy(), argument)
}

fn close() -> io::Result<&'static str> {
    if find_process(FAN_CONTROL)?.is_none() {
        return Ok("TPFanControl was not running");
    }
    launch_as_administrator(CLOSE_ARGUMENT)?;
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
    launch_as_administrator(QUIET_ARGUMENT)?;
    Ok("TPFanControl opened, Quiet mode requested")
}
