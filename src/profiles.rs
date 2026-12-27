//! Picks the profile: a Fortnite one while the game is in front, Office otherwise.

use crate::{game::GameState, protocol::Slot};

pub struct Profiles {
    game: GameState,
    /// The Fortnite profile to return to after tabbing out.
    game_slot: Slot,
}

impl Profiles {
    pub fn new() -> Profiles {
        Profiles { game: GameState::default(), game_slot: Slot::FnBuild }
    }

    /// Returns the profile to select if the game came to the front or left it.
    pub fn game_changed(&mut self, game: GameState) -> Option<Slot> {
        let before = std::mem::replace(&mut self.game, game);
        if game.running && !before.running {
            self.game_slot = Slot::FnBuild;
        }
        if game.in_front == before.in_front {
            return None;
        }
        Some(if game.in_front { self.game_slot } else { Slot::Office })
    }

    /// Notes a profile picked on the keyboard. SteelSeries + Z also steps through
    /// the office profiles, so only a Fortnite profile picked in the game counts.
    pub fn picked(&mut self, slot: Slot) {
        if self.game.in_front && matches!(slot, Slot::FnBuild | Slot::FnNoBuild) {
            self.game_slot = slot;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYING: GameState = GameState { running: true, in_front: true };
    const TABBED_OUT: GameState = GameState { running: true, in_front: false };
    const CLOSED: GameState = GameState { running: false, in_front: false };

    #[test]
    fn tabbing_out_selects_office_and_tabbing_in_returns_to_the_last_game_profile() {
        let mut profiles = Profiles::new();
        assert_eq!(profiles.game_changed(PLAYING), Some(Slot::FnBuild));
        profiles.picked(Slot::FnNoBuild);
        assert_eq!(profiles.game_changed(TABBED_OUT), Some(Slot::Office));
        assert_eq!(profiles.game_changed(PLAYING), Some(Slot::FnNoBuild));
    }

    #[test]
    fn office_profiles_and_picks_outside_the_game_are_not_remembered() {
        let mut profiles = Profiles::new();
        profiles.game_changed(TABBED_OUT);
        profiles.picked(Slot::FnNoBuild);
        assert_eq!(profiles.game_changed(PLAYING), Some(Slot::FnBuild));
        profiles.picked(Slot::OfficeB);
        profiles.game_changed(TABBED_OUT);
        assert_eq!(profiles.game_changed(PLAYING), Some(Slot::FnBuild));
    }

    #[test]
    fn a_new_game_starts_on_build_again() {
        let mut profiles = Profiles::new();
        profiles.game_changed(PLAYING);
        profiles.picked(Slot::FnNoBuild);
        assert_eq!(profiles.game_changed(CLOSED), Some(Slot::Office));
        assert_eq!(profiles.game_changed(PLAYING), Some(Slot::FnBuild));
    }

    #[test]
    fn closing_the_game_from_outside_keeps_the_current_profile() {
        let mut profiles = Profiles::new();
        profiles.game_changed(TABBED_OUT);
        assert_eq!(profiles.game_changed(CLOSED), None);
    }
}
