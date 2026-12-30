pub mod hotkey;
pub mod input;
pub mod keys;
pub mod timer;

#[cfg(windows)]
use std::ffi::{OsStr, OsString};
#[cfg(windows)]
use std::os::windows::ffi::{OsStrExt, OsStringExt};
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::ptr;

#[cfg(windows)]
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, BOOL, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE, HWND,
    LPARAM, POINT,
};
#[cfg(windows)]
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, SetForegroundWindow, ShowWindow, WindowFromPoint,
    SW_RESTORE, SW_SHOWNORMAL,
};

use crate::config::{MouseButton, WorkMode};

pub const APP_WINDOW_TITLE: &str = "PulseClicker · 连点器";
const MUTEX_NAME: &str = "Local\\PulseClicker_SingleInstance_Mutex";

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: HANDLE,
}

impl SingleInstanceGuard {
    /// Acquire the single-instance mutex. Returns `None` if another instance (normal OR elevated)
    /// is already running, after attempting to focus the existing window.
    pub fn acquire_or_focus_existing() -> Option<Self> {
        #[cfg(windows)]
        {
            let name = to_wide(MUTEX_NAME);
            // SAFETY: Valid null-terminated UTF-16 string passed to CreateMutexW.
            let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
            // SAFETY: Immediate GetLastError check after CreateMutexW.
            let last_err = unsafe { GetLastError() };

            if handle.is_null() {
                if last_err == ERROR_ACCESS_DENIED {
                    // An elevated (Administrator) instance owns this named mutex with an admin-only
                    // DACL. Focus that window and exit rather than spawning a duplicate instance.
                    focus_existing_window(APP_WINDOW_TITLE);
                    return None;
                }
                // Unknown restricted error -> fail open so the user isn't permanently locked out.
                return Some(Self {
                    handle: ptr::null_mut(),
                });
            }

            if last_err == ERROR_ALREADY_EXISTS {
                unsafe {
                    CloseHandle(handle);
                }
                focus_existing_window(APP_WINDOW_TITLE);
                return None;
            }
            Some(Self { handle })
        }

        #[cfg(not(windows))]
        {
            Some(Self {})
        }
    }

    /// Release the mutex handle early (e.g., right before launching an elevated replacement).
    pub fn release(&mut self) {
        #[cfg(windows)]
        if !self.handle.is_null() {
            // SAFETY: Valid mutex handle owned by this guard.
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }

    /// Re-acquire the mutex after a cancelled UAC elevation attempt.
    /// Returns `false` if another instance took ownership in the meantime.
    pub fn reacquire(&mut self) -> bool {
        #[cfg(windows)]
        {
            if !self.handle.is_null() {
                return true;
            }
            let name = to_wide(MUTEX_NAME);
            let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
            let last_err = unsafe { GetLastError() };
            if handle.is_null() {
                return last_err != ERROR_ACCESS_DENIED;
            }
            if last_err == ERROR_ALREADY_EXISTS {
                unsafe {
                    CloseHandle(handle);
                }
                return false;
            }
            self.handle = handle;
            true
        }

        #[cfg(not(windows))]
        {
            true
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(windows)]
struct FocusSearch {
    target_title: String,
    self_exe_name: Option<String>,
    found: HWND,
}

#[cfg(windows)]
fn process_exe_filename(pid: u32) -> Option<String> {
    // SAFETY: Queries read-only process image path (succeeds across elevation via LIMITED_INFORMATION).
    unsafe {
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_handle.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(proc_handle);
        if ok == 0 || len == 0 {
            return None;
        }
        let path = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
        path.file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_ascii_lowercase())
    }
}

#[cfg(windows)]
unsafe extern "system" fn enum_focus_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = unsafe { &mut *(lparam as *mut FocusSearch) };
    let mut title_buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32) };
    if len <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&title_buf[..len as usize]);
    if title != ctx.target_title {
        return 1;
    }

    // Avoid falsely activating Explorer folders or browser tabs that happen to share the title.
    let mut cls_buf = [0u16; 128];
    let cls_len = unsafe { GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32) };
    if cls_len > 0 {
        let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
        if matches!(
            cls.as_str(),
            "CabinetWClass" | "Chrome_WidgetWin_1" | "MozillaWindowClass"
        ) {
            return 1;
        }
    }

    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if let (Some(expected), Some(actual)) = (&ctx.self_exe_name, process_exe_filename(pid)) {
        if &actual != expected {
            return 1;
        }
    }

    ctx.found = hwnd;
    0
}

#[cfg(windows)]
pub fn focus_existing_window(title: &str) {
    let self_exe_name = std::env::current_exe().ok().and_then(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
    });

    let mut search = FocusSearch {
        target_title: title.to_owned(),
        self_exe_name,
        found: ptr::null_mut(),
    };
    // SAFETY: `search` outlives the synchronous `EnumWindows` traversal.
    unsafe {
        EnumWindows(
            Some(enum_focus_window_proc),
            (&mut search as *mut FocusSearch) as LPARAM,
        );
        if !search.found.is_null() {
            // Only restore if minimized so we never un-maximize an already maximized window.
            if IsIconic(search.found) != 0 {
                ShowWindow(search.found, SW_RESTORE);
            }
            SetForegroundWindow(search.found);
        }
    }
}

#[cfg(not(windows))]
pub fn focus_existing_window(_title: &str) {}

/// Check whether the current process is running with Administrator elevation.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        // SAFETY: Queries TokenElevation on the current process token.
        unsafe {
            let mut token: HANDLE = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
            let mut ret_len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                (&mut elevation as *mut TOKEN_ELEVATION).cast(),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            );
            CloseHandle(token);
            ok != 0 && elevation.TokenIsElevated != 0
        }
    }

    #[cfg(not(windows))]
    {
        false
    }
}

/// Relaunch the current executable with UAC elevation (`runas`).
pub fn restart_as_admin() -> Result<(), String> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径: {e}"))?;
        let verb = to_wide("runas");
        let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let dir: Option<Vec<u16>> = exe
            .parent()
            .map(|p| p.as_os_str().encode_wide().chain(Some(0)).collect());
        let dir_ptr = dir.as_ref().map_or(ptr::null(), |d| d.as_ptr());

        // SAFETY: Valid null-terminated UTF-16 buffers passed to ShellExecuteW.
        let res = unsafe {
            ShellExecuteW(
                ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                ptr::null(),
                dir_ptr,
                SW_SHOWNORMAL,
            )
        };
        if (res as isize) <= 32 {
            return Err("已取消管理员提权或启动失败".to_owned());
        }
        Ok(())
    }

    #[cfg(not(windows))]
    {
        Err("仅支持 Windows 平台提权".to_owned())
    }
}

/// Pure decision rule for suspending injection while PulseClicker itself is targeted:
/// - All modes suspend when PulseClicker is the active foreground window.
/// - Pointer modes (Click / Scroll) also suspend when the cursor hovers over PulseClicker
///   (important when Always-On-Top is enabled so the user can always reach the Stop button).
pub fn should_suspend_for_self_window(
    mode: WorkMode,
    self_foreground: bool,
    cursor_over_self: bool,
) -> bool {
    match mode {
        WorkMode::Click | WorkMode::Scroll => self_foreground || cursor_over_self,
        WorkMode::Keyboard => self_foreground,
    }
}

/// Check live whether injection should currently pause because PulseClicker is foreground or hovered.
pub fn is_self_window_active_for_mode(mode: WorkMode) -> bool {
    let fg = is_self_foreground();
    if fg {
        return true;
    }
    let hovered = matches!(mode, WorkMode::Click | WorkMode::Scroll) && is_cursor_over_self();
    should_suspend_for_self_window(mode, fg, hovered)
}

#[cfg(windows)]
pub fn is_self_foreground() -> bool {
    // SAFETY: Standard read-only Win32 foreground window PID lookup.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid == std::process::id()
    }
}

#[cfg(not(windows))]
pub fn is_self_foreground() -> bool {
    false
}

#[cfg(windows)]
pub fn is_cursor_over_self() -> bool {
    // SAFETY: Standard read-only Win32 cursor hit-test against our own process PID.
    unsafe {
        let mut pt = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut pt) == 0 {
            return false;
        }
        let hwnd = WindowFromPoint(pt);
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid == std::process::id()
    }
}

#[cfg(not(windows))]
pub fn is_cursor_over_self() -> bool {
    false
}

#[cfg(windows)]
pub fn is_mouse_button_physically_down(button: MouseButton) -> bool {
    let vk = match button {
        MouseButton::Left => VK_LBUTTON,
        MouseButton::Right => VK_RBUTTON,
        MouseButton::Middle => VK_MBUTTON,
        MouseButton::X1 => VK_XBUTTON1,
        MouseButton::X2 => VK_XBUTTON2,
    };
    // SAFETY: Read-only Win32 key state query.
    unsafe { (GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
pub fn is_mouse_button_physically_down(_button: MouseButton) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_window_suspend_rules_handle_foreground_and_hover() {
        // Any mode suspends when PulseClicker itself is the active foreground window.
        assert!(should_suspend_for_self_window(WorkMode::Click, true, false));
        assert!(should_suspend_for_self_window(
            WorkMode::Scroll,
            true,
            false
        ));
        assert!(should_suspend_for_self_window(
            WorkMode::Keyboard,
            true,
            false
        ));

        // Pointer modes also suspend when cursor hovers over an Always-On-Top PulseClicker window.
        assert!(should_suspend_for_self_window(WorkMode::Click, false, true));
        assert!(should_suspend_for_self_window(
            WorkMode::Scroll,
            false,
            true
        ));
        // Keyboard mode still runs when target game is foreground even if mouse hovers PulseClicker.
        assert!(!should_suspend_for_self_window(
            WorkMode::Keyboard,
            false,
            true
        ));

        // All modes run normally when target app is foreground and pointer is outside PulseClicker.
        assert!(!should_suspend_for_self_window(
            WorkMode::Click,
            false,
            false
        ));
        assert!(!should_suspend_for_self_window(
            WorkMode::Scroll,
            false,
            false
        ));
        assert!(!should_suspend_for_self_window(
            WorkMode::Keyboard,
            false,
            false
        ));
    }
}
