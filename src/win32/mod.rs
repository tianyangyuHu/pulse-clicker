pub mod hotkey;
pub mod input;
pub mod keys;
pub mod timer;

#[cfg(windows)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::ptr;

#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
#[cfg(windows)]
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, OpenProcessToken};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOWNORMAL,
};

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
    /// Acquire the single-instance mutex. Returns `None` if another instance is already running
    /// (after attempting to focus the existing window).
    pub fn acquire_or_focus_existing() -> Option<Self> {
        #[cfg(windows)]
        {
            let name = to_wide(MUTEX_NAME);
            // SAFETY: Valid null-terminated UTF-16 string passed to CreateMutexW.
            let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
            if handle.is_null() {
                // Fail open so security software restrictions don't prevent launching.
                return Some(Self {
                    handle: ptr::null_mut(),
                });
            }
            // SAFETY: Immediate GetLastError check after CreateMutexW.
            let last_err = unsafe { GetLastError() };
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
    pub fn reacquire(&mut self) {
        #[cfg(windows)]
        if self.handle.is_null() {
            let name = to_wide(MUTEX_NAME);
            let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
            if !handle.is_null() {
                self.handle = handle;
            }
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(windows)]
pub fn focus_existing_window(title: &str) {
    let title_w = to_wide(title);
    // SAFETY: Standard Win32 window lookup and activation.
    unsafe {
        let hwnd = FindWindowW(ptr::null(), title_w.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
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
