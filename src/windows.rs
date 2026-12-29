//! The few Windows calls the app needs. All unsafe code lives here.
#![allow(unsafe_code)]

use crate::{activity::Activity, log::Log};
use std::{io, mem, ptr};
use windows_sys::core::GUID;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, POINT, WPARAM},
    System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    },
    UI::{
        Accessibility::{SetWinEventHook, HWINEVENTHOOK},
        Shell::{
            ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
            NOTIFYICONDATAW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
            DestroyMenu, DispatchMessageW, FindWindowExW, GetCursorPos, GetForegroundWindow,
            GetMessageW, GetWindowThreadProcessId, PostMessageW, RegisterClassW,
            RegisterWindowMessageW, SetForegroundWindow, TrackPopupMenu, EVENT_SYSTEM_FOREGROUND,
            MF_STRING, MSG, SW_SHOWNORMAL, TPM_RETURNCMD, WINEVENT_OUTOFCONTEXT, WM_APP,
            WM_COMMAND, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW, WS_POPUP,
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
    post_to_dialogs(process, WM_COMMAND, command)
}

/// Tells a process that the taskbar is ready, so it adds its tray icon again.
/// Windows' own announcement does not reach programs that run as administrator.
pub fn announce_taskbar(process: u32) {
    post_to_dialogs(process, taskbar_created(), 0);
}

/// The message Windows sends to all windows when the taskbar starts, at sign-in or
/// after Explorer restarts.
fn taskbar_created() -> u32 {
    // SAFETY: the name is null-terminated and outlives the call.
    unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) }
}

fn post_to_dialogs(process: u32, message: u32, wparam: WPARAM) -> usize {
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
            if owner == process && PostMessageW(window, message, wparam, 0) != 0 {
                accepted += 1;
            }
        }
    }
}

const TRAY_CLASS: &str = "gg-mini tray";
/// Windows sends this to the tray window when the mouse is used on the icon.
const TRAY_CLICKED: u32 = WM_APP;
const QUIT: usize = 1;

/// True if another copy of this app is running.
pub fn tray_window_exists() -> bool {
    let class = wide(TRAY_CLASS);
    // SAFETY: the class name is null-terminated and outlives the call.
    let window =
        unsafe { FindWindowExW(ptr::null_mut(), ptr::null_mut(), class.as_ptr(), ptr::null()) };
    !window.is_null()
}

/// Shows the icon and answers clicks on it. Sleeps in between, and only returns
/// if it fails.
pub fn show_tray_icon() -> io::Result<()> {
    let class_name = wide(TRAY_CLASS);
    // SAFETY: the window procedure has the required signature, the class name
    // outlives every use, and `message` is writable.
    unsafe {
        let mut class: WNDCLASSW = mem::zeroed();
        class.lpfnWndProc = Some(tray_message);
        class.lpszClassName = class_name.as_ptr();
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        // Never shown. It is a normal window because Windows does not announce a
        // new taskbar to message-only windows.
        let window = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        );
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        // Fails if the taskbar is not there yet. Windows announces it later.
        add_tray_icon(window);
        let mut message: MSG = mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
    Err(io::Error::other("Windows closed the tray window"))
}

unsafe extern "system" fn tray_message(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows passes a valid window and message.
    unsafe {
        if message == TRAY_CLICKED {
            if matches!(lparam as u32, WM_LBUTTONUP | WM_RBUTTONUP) && quit_chosen(window) {
                Shell_NotifyIconW(NIM_DELETE, &tray_icon(window));
                std::process::exit(0);
            }
            return 0;
        }
        if message == taskbar_created() {
            add_tray_icon(window);
            return 0;
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

/// Opens the icon's menu at the mouse and waits for a choice.
fn quit_chosen(window: HWND) -> bool {
    let label = wide("Quit gg-mini");
    let mut mouse = POINT { x: 0, y: 0 };
    // SAFETY: the menu is destroyed once, after its last use, and all pointers
    // outlive their calls.
    unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, QUIT, label.as_ptr());
        GetCursorPos(&mut mouse);
        // Without this the menu stays open when the user clicks elsewhere.
        SetForegroundWindow(window);
        let choice =
            TrackPopupMenu(menu, TPM_RETURNCMD, mouse.x, mouse.y, 0, window, ptr::null());
        DestroyMenu(menu);
        choice as usize == QUIT
    }
}

fn add_tray_icon(window: HWND) {
    let mut icon = tray_icon(window);
    icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    icon.uCallbackMessage = TRAY_CLICKED;
    for (target, unit) in icon.szTip.iter_mut().zip(wide("gg-mini")) {
        *target = unit;
    }
    // Windows takes transparency from the picture, so no pixel is masked here.
    let mask = [0u8; ICON_SIZE * ICON_SIZE / 8];
    let pixels = keyboard_picture();
    let size = ICON_SIZE as i32;
    // SAFETY: both buffers hold ICON_SIZE rows in the stated format, and the
    // taskbar keeps its own copy of the icon.
    unsafe {
        icon.hIcon =
            CreateIcon(ptr::null_mut(), size, size, 1, 32, mask.as_ptr(), pixels.as_ptr());
        Shell_NotifyIconW(NIM_ADD, &icon);
        DestroyIcon(icon.hIcon);
    }
}

fn tray_icon(window: HWND) -> NOTIFYICONDATAW {
    // SAFETY: every field is a number, a buffer or a nullable handle.
    let mut icon: NOTIFYICONDATAW = unsafe { mem::zeroed() };
    icon.cbSize = mem::size_of::<NOTIFYICONDATAW>() as u32;
    icon.hWnd = window;
    icon
}

const ICON_SIZE: usize = 32;

/// An orange keyboard with two rows of keys and a space bar, as blue, green, red
/// and opacity bytes.
fn keyboard_picture() -> Vec<u8> {
    let mut pixels = Vec::with_capacity(ICON_SIZE * ICON_SIZE * 4);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let body = (2..29).contains(&x) && (7..26).contains(&y);
            let key = (4..27).contains(&x) && (x - 4) % 5 < 3;
            let key = key && ((10..13).contains(&y) || (15..18).contains(&y));
            let space_bar = (9..22).contains(&x) && (20..23).contains(&y);
            pixels.extend(match (body, key || space_bar) {
                (false, _) => [0, 0, 0, 0],
                (true, false) => [0, 110, 255, 255],
                (true, true) => [30, 30, 30, 255],
            });
        }
    }
    pixels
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
    fn a_second_copy_can_tell_that_the_first_is_running() {
        assert!(!tray_window_exists());
        std::thread::spawn(show_tray_icon);
        let start = std::time::Instant::now();
        while !tray_window_exists() {
            assert!(start.elapsed().as_secs() < 10, "the tray window never appeared");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn launching_a_missing_program_is_an_error() {
        assert!(launch("open", "C:\\no-such-folder\\nothing.exe", "").is_err());
    }
}
