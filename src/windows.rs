//! The few Windows calls the app needs. All unsafe code lives here.
#![allow(unsafe_code)]

use crate::{activity::Activity, log::Log};
use std::{io, mem, ptr};
use windows_sys::core::GUID;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    },
    UI::{
        Accessibility::{SetWinEventHook, HWINEVENTHOOK},
        Shell::ShellExecuteW,
        WindowsAndMessaging::{
            FindWindowExW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId,
            PostMessageW, EVENT_SYSTEM_FOREGROUND, MSG, SW_SHOWNORMAL, WINEVENT_OUTOFCONTEXT,
            WM_APP, WM_COMMAND,
        },
    },
};

/// Looks a program up by file name in the process list, without opening it.
pub fn find_process(name: &str) -> io::Result<Option<u32>> {
    // SAFETY: `entry` is a writable PROCESSENTRY32W with `dwSize` set, as both
    // Process32 calls require, and the snapshot handle is closed exactly once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut entry: PROCESSENTRY32W = mem::zeroed();
        entry.dwSize = mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = Ok(None);
        if Process32FirstW(snapshot, &mut entry) == 0 {
            found = Err(io::Error::last_os_error());
        } else {
            loop {
                if text(&entry.szExeFile).eq_ignore_ascii_case(name) {
                    found = Ok(Some(entry.th32ProcessID));
                    break;
                }
                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
        found
    }
}

/// "Balanced" in Windows' power settings.
const BALANCED: GUID = GUID::from_u128(0);
/// "Best power efficiency" in Windows' power settings.
const BEST_EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);

#[link(name = "powrprof", kind = "raw-dylib")]
extern "system" {
    fn PowerSetUserConfiguredACPowerMode(mode: *const GUID) -> u32;
}

/// Sets the power mode for when the laptop is plugged in. The one for battery
/// stays as it is.
pub fn set_power_mode(activity: Activity, log: &Log) {
    let (mode, name) = match activity {
        Activity::Playing => (BALANCED, "Balanced"),
        Activity::Working => (BEST_EFFICIENCY, "Best power efficiency"),
    };
    // SAFETY: `mode` is a valid GUID that outlives the call.
    let result = match unsafe { PowerSetUserConfiguredACPowerMode(&mode) } {
        0 => Ok(name),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    };
    log.outcome("plugged-in power mode", result);
}

/// Calls `on_front` with the process that owns the window in front, now and after
/// every switch. Sleeps in between. Windows delivers the switches to this process,
/// so nothing is loaded into any other program.
pub fn follow_front_window(mut on_front: impl FnMut(u32)) -> io::Result<()> {
    // SAFETY: the callback has the required signature and lives as long as the
    // program, and `message` is writable.
    unsafe {
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            ptr::null_mut(),
            Some(front_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.is_null() {
            return Err(io::Error::other("Windows refused to report window switches"));
        }
        on_front(window_process(GetForegroundWindow()));
        let mut message: MSG = mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            if message.message == FRONT_CHANGED {
                on_front(message.wParam as u32);
            }
        }
    }
    Err(io::Error::other("Windows stopped reporting window switches"))
}

const FRONT_CHANGED: u32 = WM_APP;

/// Windows calls this inside GetMessageW, which only returns for posted messages,
/// so it posts one to its own thread.
unsafe extern "system" fn front_changed(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    // SAFETY: a null window posts to the current thread.
    unsafe { PostMessageW(ptr::null_mut(), FRONT_CHANGED, window_process(window) as usize, 0) };
}

/// Only asks Windows about the window, never the process. 0 if there is none.
fn window_process(window: HWND) -> u32 {
    let mut owner = 0;
    // SAFETY: `owner` is writable, and a null or stale window leaves it at 0.
    unsafe { GetWindowThreadProcessId(window, &mut owner) };
    owner
}

/// Starts a program the way a double-click does. `verb` is "open" or "runas".
pub fn launch(verb: &str, program: &str, arguments: &str) -> io::Result<()> {
    let (verb, program, arguments) = (wide(verb), wide(program), wide(arguments));
    // SAFETY: all strings are null-terminated and outlive the call.
    let code = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            program.as_ptr(),
            arguments.as_ptr(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    } as usize;
    // ShellExecuteW reports success as any value above 32.
    if code > 32 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Sends a menu command to every dialog window of a process. Returns how many
/// windows accepted it.
pub fn send_menu_command(process: u32, command: usize) -> usize {
    let dialog_class = wide("#32770");
    let mut window = ptr::null_mut();
    let mut accepted = 0;
    loop {
        // SAFETY: the class name is null-terminated, and `window` is null or the
        // handle returned by the previous call. Stale handles only end the search.
        unsafe {
            window = FindWindowExW(ptr::null_mut(), window, dialog_class.as_ptr(), ptr::null());
            if window.is_null() {
                return accepted;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if owner == process && PostMessageW(window, WM_COMMAND, command, 0) != 0 {
                accepted += 1;
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn text(buffer: &[u16]) -> String {
    String::from_utf16_lossy(buffer.split(|unit| *unit == 0).next().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_running_program_by_its_exact_name() {
        let own = std::env::current_exe().unwrap();
        let own = own.file_name().unwrap().to_str().unwrap();
        assert_eq!(find_process(own).unwrap(), Some(std::process::id()));
        assert_eq!(find_process(own.trim_end_matches(".exe")).unwrap(), None);
    }

    #[test]
    fn launching_a_missing_program_is_an_error() {
        assert!(launch("open", "C:\\no-such-folder\\nothing.exe", "").is_err());
    }
}
