//! Leaves the fan to the BIOS while Fortnite is played, by closing TPFanControl when
//! the game comes to the front. Opens it again, in its Quiet mode, when the game
//! closes or stays in the background.
//!
//! TPFanControl is only ever asked to end itself. Its "End program" command gives
//! the fan back to the BIOS first and stays open if that fails. Killing it could
//! leave the fan stuck at its last speed.

use crate::{
    game::GameState,
    log::Log,
    windows::{find_process, launch, send_menu_command},
};
use std::{
    io,
    path::Path,
    sync::mpsc::{Receiver, RecvTimeoutError},
    thread::sleep,
    time::Duration,
};

/// A short look at another window should not close and open TPFanControl.
const BACKGROUND_DELAY: Duration = Duration::from_secs(30);

const FAN_CONTROL: &str = "TPFanControl.exe";
const FAN_CONTROL_PATH: &str = "C:\\Program Files\\TPFanControl\\TPFanControl.exe";
/// "End program" in TPFanControl's menu (approot.cpp and fancontrol.cpp).
const END_PROGRAM: usize = 5020;
/// Its second smart mode, labelled "Quiet" in this laptop's TPFanControl.ini.
/// TPFanControl always starts in the first one and has no setting to change that.
const QUIET_MODE: usize = 5004;
/// TPFanControl may finish a 5 second fan cycle before it closes.
const CLOSE_CHECKS: u32 = 20;
/// TPFanControl needs a moment after launch before it has a window.
const WINDOW_CHECKS: u32 = 20;

/// Arguments that make this app send TPFanControl one command and exit.
/// TPFanControl runs as administrator, so only an administrator process may
/// send it commands.
const CLOSE_ARGUMENT: &str = "--close-fan-control";
const QUIET_ARGUMENT: &str = "--quiet-fan-control";

pub fn run(games: &Receiver<GameState>, log: &Log) {
    if !Path::new(FAN_CONTROL_PATH).exists() {
        return;
    }
    follow(games, BACKGROUND_DELAY, |owner| match owner {
        Owner::Bios => report(log, "fan to BIOS", close()),
        Owner::FanControl => report(log, "fan to TPFanControl", open()),
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Bios,
    FanControl,
}

/// Calls `give_to` whenever the fan should change hands.
fn follow(games: &Receiver<GameState>, delay: Duration, mut give_to: impl FnMut(Owner)) {
    let mut game = GameState::default();
    let mut owner = Owner::FanControl;
    loop {
        let next = if owner == Owner::Bios && !game.in_front {
            games.recv_timeout(delay)
        } else {
            games.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let waited = match next {
            Ok(new) => {
                // Closing TPFanControl takes seconds, so only the newest state counts.
                game = games.try_iter().last().unwrap_or(new);
                false
            }
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let new_owner = if game.in_front {
            Owner::Bios
        } else if !game.running || waited {
            Owner::FanControl
        } else {
            owner
        };
        if new_owner != owner {
            owner = new_owner;
            give_to(owner);
        }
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
            for _ in 0..WINDOW_CHECKS {
                if send(QUIET_MODE) {
                    break;
                }
                sleep(Duration::from_secs(1));
            }
        }
        _ => return false,
    }
    true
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

fn report(log: &Log, action: &str, result: io::Result<&str>) {
    match result {
        Ok(outcome) => log.line(&format!("{action}: {outcome}")),
        Err(error) => log.line(&format!("{action} FAILED: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    const PLAYING: GameState = GameState { running: true, in_front: true };
    const TABBED_OUT: GameState = GameState { running: true, in_front: false };
    const CLOSED: GameState = GameState { running: false, in_front: false };

    /// Sends the first state, then one more after each handover.
    fn owners(delay: Duration, states: &[GameState]) -> Vec<Owner> {
        let (sender, games) = channel();
        let mut states = states.iter();
        sender.send(*states.next().unwrap()).unwrap();
        let mut sender = Some(sender);
        let mut owners = Vec::new();
        follow(&games, delay, |owner| {
            owners.push(owner);
            match states.next() {
                Some(state) => sender.as_ref().unwrap().send(*state).unwrap(),
                None => drop(sender.take()),
            }
        });
        owners
    }

    #[test]
    fn a_game_left_in_the_background_returns_the_fan_until_it_is_played_again() {
        let owners = owners(Duration::from_millis(20), &[PLAYING, TABBED_OUT, PLAYING]);
        assert_eq!(owners, [Owner::Bios, Owner::FanControl, Owner::Bios]);
    }

    #[test]
    fn closing_the_game_returns_the_fan_without_the_delay() {
        let start = std::time::Instant::now();
        let owners = owners(Duration::from_secs(60), &[PLAYING, CLOSED]);
        assert_eq!(owners, [Owner::Bios, Owner::FanControl]);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_short_look_at_another_window_does_not_move_the_fan() {
        let (sender, games) = channel();
        let mut owners = Vec::new();
        let sending = std::thread::spawn(move || {
            for state in [PLAYING, TABBED_OUT, PLAYING] {
                sender.send(state).unwrap();
                sleep(Duration::from_millis(50));
            }
        });
        follow(&games, Duration::from_secs(60), |owner| owners.push(owner));
        sending.join().unwrap();
        assert_eq!(owners, [Owner::Bios]);
    }
}
