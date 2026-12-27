//! Follows whether Fortnite runs and whether its window is in front.
//!
//! Sleeps until Windows reports another window in front. The one timed check is
//! while the game runs behind another window, because its closing is silent then.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

/// The game itself. Its launcher and anti-cheat run under other names.
#[cfg(windows)]
const GAME: &str = "FortniteClient-Win64-Shipping.exe";

const CLOSED_CHECK: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameState {
    pub running: bool,
    pub in_front: bool,
}

/// Calls `changed` for every new state. `fronts` delivers the process that owns
/// the window in front.
#[cfg(windows)]
pub fn follow(fronts: &Receiver<u32>, changed: impl FnMut(GameState)) {
    let mut last = None;
    let find_game = || {
        // A failed lookup counts as no change.
        last = crate::windows::find_process(GAME).unwrap_or(last);
        last
    };
    follow_with(fronts, find_game, changed);
}

fn follow_with(
    fronts: &Receiver<u32>,
    mut find_game: impl FnMut() -> Option<u32>,
    mut changed: impl FnMut(GameState),
) {
    let mut state = GameState::default();
    let mut game = None;
    let mut front = None;
    loop {
        let next = if state.running && !state.in_front {
            fronts.recv_timeout(CLOSED_CHECK)
        } else {
            fronts.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match next {
            Ok(process) => front = Some(process),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // The game in front is proof enough that it runs.
        if game.is_none() || front != game {
            game = find_game();
        }
        let new = GameState { running: game.is_some(), in_front: game.is_some() && front == game };
        if new != state {
            state = new;
            changed(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    const GAME_ID: u32 = 7;
    const OTHER_ID: u32 = 8;
    const PLAYING: GameState = GameState { running: true, in_front: true };
    const TABBED_OUT: GameState = GameState { running: true, in_front: false };
    const CLOSED: GameState = GameState { running: false, in_front: false };

    #[test]
    fn window_switches_are_reported_once_and_repeats_are_not() {
        let (sender, fronts) = channel();
        for front in [GAME_ID, GAME_ID, OTHER_ID, OTHER_ID, GAME_ID] {
            sender.send(front).unwrap();
        }
        drop(sender);
        let mut states = Vec::new();
        follow_with(&fronts, || Some(GAME_ID), |state| states.push(state));
        assert_eq!(states, [PLAYING, TABBED_OUT, PLAYING]);
    }

    #[test]
    fn closing_is_noticed_without_another_window_switch() {
        let (sender, fronts) = channel();
        sender.send(GAME_ID).unwrap();
        sender.send(OTHER_ID).unwrap();
        // The game takes a moment to exit after its window is gone.
        let mut lookups = [Some(GAME_ID), Some(GAME_ID), None].into_iter();
        let mut sender = Some(sender);
        let mut states = Vec::new();
        follow_with(
            &fronts,
            || lookups.next().unwrap(),
            |state| {
                states.push(state);
                if state == CLOSED {
                    sender.take();
                }
            },
        );
        assert_eq!(states, [PLAYING, TABBED_OUT, CLOSED]);
    }
}
