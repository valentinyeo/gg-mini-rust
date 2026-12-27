//! Notices when Fortnite starts and closes, and when its window is in front.

use crate::protocol::Slot;
use std::time::{Duration, Instant};

/// The game itself. Its launcher and anti-cheat run under other names.
#[cfg(windows)]
const GAME: &str = "FortniteClient-Win64-Shipping.exe";

pub const CHECK_INTERVAL: Duration = Duration::from_secs(3);
/// How often to ask which window is in front, only while the game runs.
const FRONT_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Started,
    Closed,
}

/// Remembers whether the game was running at the last check.
#[derive(Default)]
pub struct Watch {
    running: bool,
}

impl Watch {
    /// Reports a change once. A failed check counts as no change.
    #[cfg(windows)]
    pub fn check(&mut self) -> Option<Change> {
        let running = crate::windows::find_process(GAME).ok()?.is_some();
        self.update(running)
    }

    fn update(&mut self, running: bool) -> Option<Change> {
        let was_running = std::mem::replace(&mut self.running, running);
        match (was_running, running) {
            (false, true) => Some(Change::Started),
            (true, false) => Some(Change::Closed),
            _ => None,
        }
    }
}

/// Picks the profile: a Fortnite one while the game's window is in front, Office
/// otherwise.
pub struct Focus {
    game: Option<u32>,
    in_front: bool,
    /// The Fortnite profile to return to after tabbing out.
    game_slot: Slot,
    next_scan: Instant,
}

impl Focus {
    pub fn new() -> Focus {
        Focus { game: None, in_front: false, game_slot: Slot::FnBuild, next_scan: Instant::now() }
    }

    /// Returns the profile to select if the game came to the front or left it.
    #[cfg(windows)]
    pub fn check(&mut self) -> Option<Slot> {
        let mut game = self.game;
        if Instant::now() >= self.next_scan {
            self.next_scan = Instant::now() + CHECK_INTERVAL;
            game = crate::windows::find_process(GAME).unwrap_or(game);
        }
        let front = game.and_then(|_| crate::windows::front_process());
        self.update(game, front)
    }

    /// How long to wait before the next check.
    pub fn interval(&self) -> Duration {
        if self.game.is_some() {
            FRONT_INTERVAL
        } else {
            CHECK_INTERVAL
        }
    }

    /// Notes a profile picked on the keyboard. SteelSeries + Z also steps through
    /// the office profiles, so only a Fortnite profile picked in the game counts.
    pub fn picked(&mut self, slot: Slot) {
        if self.in_front && matches!(slot, Slot::FnBuild | Slot::FnNoBuild) {
            self.game_slot = slot;
        }
    }

    fn update(&mut self, game: Option<u32>, front: Option<u32>) -> Option<Slot> {
        if self.game.is_none() && game.is_some() {
            self.game_slot = Slot::FnBuild;
        }
        self.game = game;
        let in_front = match (game, front) {
            (None, _) => false,
            // Windows names no front window for a moment while switching.
            (Some(_), None) => self.in_front,
            (Some(game), Some(front)) => game == front,
        };
        if std::mem::replace(&mut self.in_front, in_front) == in_front {
            return None;
        }
        Some(if in_front { self.game_slot } else { Slot::Office })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_start_and_close_is_reported_once() {
        let mut watch = Watch::default();
        let changes = [false, true, true, false, false].map(|running| watch.update(running));
        assert_eq!(changes, [None, Some(Change::Started), None, Some(Change::Closed), None]);
    }

    const GAME_ID: Option<u32> = Some(7);
    const OTHER_ID: Option<u32> = Some(8);

    #[test]
    fn tabbing_out_selects_office_and_tabbing_in_returns_to_the_last_game_profile() {
        let mut focus = Focus::new();
        assert_eq!(focus.update(GAME_ID, GAME_ID), Some(Slot::FnBuild));
        focus.picked(Slot::FnNoBuild);
        assert_eq!(focus.update(GAME_ID, OTHER_ID), Some(Slot::Office));
        assert_eq!(focus.update(GAME_ID, OTHER_ID), None);
        assert_eq!(focus.update(GAME_ID, GAME_ID), Some(Slot::FnNoBuild));
    }

    #[test]
    fn profiles_stepped_through_outside_the_game_are_not_remembered() {
        let mut focus = Focus::new();
        focus.update(GAME_ID, OTHER_ID);
        focus.picked(Slot::FnNoBuild);
        assert_eq!(focus.update(GAME_ID, GAME_ID), Some(Slot::FnBuild));
        focus.picked(Slot::OfficeB);
        focus.update(GAME_ID, OTHER_ID);
        assert_eq!(focus.update(GAME_ID, GAME_ID), Some(Slot::FnBuild));
    }

    #[test]
    fn a_new_game_starts_on_build_again() {
        let mut focus = Focus::new();
        focus.update(GAME_ID, GAME_ID);
        focus.picked(Slot::FnNoBuild);
        assert_eq!(focus.update(None, None), Some(Slot::Office));
        assert_eq!(focus.update(GAME_ID, GAME_ID), Some(Slot::FnBuild));
    }

    #[test]
    fn a_moment_without_a_front_window_changes_nothing() {
        let mut focus = Focus::new();
        focus.update(GAME_ID, GAME_ID);
        assert_eq!(focus.update(GAME_ID, None), None);
    }

    #[test]
    fn closing_the_game_from_outside_keeps_the_current_profile() {
        let mut focus = Focus::new();
        focus.update(GAME_ID, OTHER_ID);
        assert_eq!(focus.update(None, None), None);
    }
}
