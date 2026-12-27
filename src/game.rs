//! Tells whether Fortnite is running, from the names in the Windows process
//! list. It never opens the game's process.

use crate::protocol::Slot;

const GAME: &str = "FortniteClient-Win64-Shipping.exe";

/// The slot to select when the game has just started or just closed.
pub fn slot_on_change(was_running: bool, is_running: bool) -> Option<Slot> {
    match (was_running, is_running) {
        (false, true) => Some(Slot::FnBuild),
        (true, false) => Some(Slot::Office),
        _ => None,
    }
}

fn is_game(name: &[u16]) -> bool {
    let name = name.split(|unit| *unit == 0).next().unwrap_or_default();
    String::from_utf16_lossy(name).eq_ignore_ascii_case(GAME)
}

/// `None` when Windows could not list the processes.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn is_running() -> Option<bool> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
    };

    // SAFETY: `entry` is a valid, writable PROCESSENTRY32W with `dwSize` set, as
    // both Process32 calls require, and the snapshot handle is closed once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let listed = Process32FirstW(snapshot, &mut entry) != 0;
        let mut found = false;
        let mut more = listed;
        while more && !found {
            found = is_game(&entry.szExeFile);
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        listed.then_some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().chain([0, 0x41]).collect()
    }

    #[test]
    fn starting_the_game_selects_build_and_closing_it_selects_office() {
        assert_eq!(slot_on_change(false, true), Some(Slot::FnBuild));
        assert_eq!(slot_on_change(true, false), Some(Slot::Office));
    }

    #[test]
    fn a_manual_switch_is_kept_while_the_game_state_stays_the_same() {
        assert_eq!(slot_on_change(true, true), None);
        assert_eq!(slot_on_change(false, false), None);
    }

    #[test]
    fn only_the_game_itself_counts() {
        assert!(is_game(&wide("FortniteClient-Win64-Shipping.exe")));
        assert!(!is_game(&wide("FortniteClient-Win64-Shipping_EAC_EOS.exe")));
        assert!(!is_game(&wide("FortniteLauncher.exe")));
    }

    #[cfg(windows)]
    #[test]
    fn windows_lists_processes_without_the_game() {
        assert_eq!(is_running(), Some(false));
    }
}
