//! Tells playing from working, for the fan and the power mode.

use crate::game::GameState;
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

/// A short look at another window should not change the fan and the power mode.
const BACKGROUND_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    Playing,
    Working,
}

/// Calls `changed` when the game comes to the front, and when it closes or has been
/// in the background for a while. Starts out as working.
#[cfg(windows)]
pub fn follow(games: &Receiver<GameState>, changed: impl FnMut(Activity)) {
    follow_with(games, BACKGROUND_DELAY, changed);
}

fn follow_with(
    games: &Receiver<GameState>,
    delay: Duration,
    mut changed: impl FnMut(Activity),
) {
    let mut game = GameState::default();
    let mut activity = Activity::Working;
    loop {
        let next = if activity == Activity::Playing && !game.in_front {
            games.recv_timeout(delay)
        } else {
            games.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let waited = match next {
            Ok(new) => {
                // `changed` can take seconds, so only the newest state counts.
                game = games.try_iter().last().unwrap_or(new);
                false
            }
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let new_activity = if game.in_front {
            Activity::Playing
        } else if !game.running || waited {
            Activity::Working
        } else {
            activity
        };
        if new_activity != activity {
            activity = new_activity;
            changed(activity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc::channel, thread::sleep};

    const PLAYING: GameState = GameState { running: true, in_front: true };
    const TABBED_OUT: GameState = GameState { running: true, in_front: false };
    const CLOSED: GameState = GameState { running: false, in_front: false };

    /// Sends the first state, then one more after each change.
    fn activities(delay: Duration, states: &[GameState]) -> Vec<Activity> {
        let (sender, games) = channel();
        let mut states = states.iter();
        sender.send(*states.next().unwrap()).unwrap();
        let mut sender = Some(sender);
        let mut activities = Vec::new();
        follow_with(&games, delay, |activity| {
            activities.push(activity);
            match states.next() {
                Some(state) => sender.as_ref().unwrap().send(*state).unwrap(),
                None => drop(sender.take()),
            }
        });
        activities
    }

    #[test]
    fn a_game_left_in_the_background_counts_as_working_until_it_is_played_again() {
        let activities = activities(Duration::from_millis(20), &[PLAYING, TABBED_OUT, PLAYING]);
        assert_eq!(activities, [Activity::Playing, Activity::Working, Activity::Playing]);
    }

    #[test]
    fn closing_the_game_counts_as_working_without_the_delay() {
        let start = std::time::Instant::now();
        let activities = activities(Duration::from_secs(60), &[PLAYING, CLOSED]);
        assert_eq!(activities, [Activity::Playing, Activity::Working]);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_short_look_at_another_window_still_counts_as_playing() {
        let (sender, games) = channel();
        let mut activities = Vec::new();
        let sending = std::thread::spawn(move || {
            for state in [PLAYING, TABBED_OUT, PLAYING] {
                sender.send(state).unwrap();
                sleep(Duration::from_millis(50));
            }
        });
        follow_with(&games, Duration::from_secs(60), |activity| activities.push(activity));
        sending.join().unwrap();
        assert_eq!(activities, [Activity::Playing]);
    }
}
