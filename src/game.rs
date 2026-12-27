//! Notices when Fortnite starts and closes.

use std::time::Duration;

/// The game itself. Its launcher and anti-cheat run under other names.
#[cfg(windows)]
const GAME: &str = "FortniteClient-Win64-Shipping.exe";

pub const CHECK_INTERVAL: Duration = Duration::from_secs(3);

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_start_and_close_is_reported_once() {
        let mut watch = Watch::default();
        let changes = [false, true, true, false, false].map(|running| watch.update(running));
        assert_eq!(changes, [None, Some(Change::Started), None, Some(Change::Closed), None]);
    }
}
