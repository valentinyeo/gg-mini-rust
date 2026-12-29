//! Colors the Apex Pro Mini by on-board profile while SteelSeries GG is closed.
//!
//! The keyboard switches profiles itself (SteelSeries + Z) and reports the new
//! slot, and this app answers with one color frame. It also selects a
//! Fortnite profile while the game is in front, and changes the laptop's
//! fan control and power mode between playing and working.
#![windows_subsystem = "windows"]

#[cfg(any(windows, test))]
mod activity;
#[cfg(windows)]
mod fan;
#[cfg(any(windows, test))]
mod game;
#[cfg(windows)]
mod keyboard;
#[cfg(windows)]
mod log;
#[cfg(any(windows, test))]
mod profiles;
#[cfg(any(windows, test))]
mod protocol;
#[cfg(windows)]
mod windows;

#[cfg(windows)]
use std::{sync::mpsc::channel, thread::spawn};

#[cfg(windows)]
fn main() {
    if std::env::args().nth(1).is_some_and(|argument| fan::send_command(&argument)) {
        return;
    }
    // Two copies would fight over the keyboard.
    if windows::tray_window_exists() {
        return;
    }
    let log = log::Log::open();
    let tray_log = log.clone();
    spawn(move || {
        if let Err(error) = windows::show_tray_icon() {
            tray_log.line(&format!("no tray icon: {error}"));
        }
    });
    let (front_sender, fronts) = channel();
    let (activity_sender, activity_games) = channel();
    let (sender, messages) = channel();

    let front_log = log.clone();
    spawn(move || {
        let result = windows::follow_front_window(|process| {
            // Fails only if the game thread is gone, and then nobody needs it.
            let _ = front_sender.send(process);
        });
        if let Err(error) = result {
            front_log.line(&format!("not following Fortnite: {error}"));
        }
    });
    let game_sender = sender.clone();
    spawn(move || {
        game::follow(&fronts, |state| {
            // Both receivers live as long as the program.
            let _ = activity_sender.send(state);
            let _ = game_sender.send(keyboard::Message::Game(state));
        });
    });
    let activity_log = log.clone();
    spawn(move || {
        fan::set_up(&activity_log);
        activity::follow(&activity_games, |activity| {
            // Closing TPFanControl can take seconds, so the power mode goes first.
            windows::set_power_mode(activity, &activity_log);
            fan::hand_over(activity, &activity_log);
        });
    });
    keyboard::run(&sender, &messages, &log);
}

#[cfg(not(windows))]
fn main() {
    eprintln!("gg-mini only runs on Windows");
}
