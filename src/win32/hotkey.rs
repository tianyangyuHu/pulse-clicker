use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

#[cfg(windows)]
use std::ptr;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, MSG,
    PM_NOREMOVE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyEvent {
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
}

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

struct HookChannel {
    tx: Sender<HotkeyEvent>,
    wake: Option<WakeCallback>,
}

static HOOK_CHANNEL: Mutex<Option<HookChannel>> = Mutex::new(None);
static FILTER_TOGGLE_VK: AtomicU16 = AtomicU16::new(0);
static FILTER_MODE_VK: AtomicU16 = AtomicU16::new(0);
static FILTER_CAPTURE_ALL: AtomicBool = AtomicBool::new(false);

/// Lock-free 256-bit table tracking physical key-down state for VK 0..255.
static PRESSED_BITS: [AtomicU64; 4] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];

fn set_pressed(vk: u16, down: bool) -> bool {
    if vk >= 256 {
        return false;
    }
    let word = (vk / 64) as usize;
    let mask = 1u64 << (vk % 64);
    if down {
        (PRESSED_BITS[word].fetch_or(mask, Ordering::Relaxed) & mask) != 0
    } else {
        (PRESSED_BITS[word].fetch_and(!mask, Ordering::Relaxed) & mask) != 0
    }
}

fn clear_all_pressed() {
    for word in &PRESSED_BITS {
        word.store(0, Ordering::Relaxed);
    }
}

#[cfg(windows)]
unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && lparam != 0 {
        let kbd = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        // Ignore synthetic keystrokes injected by SendInput (prevents self-triggering).
        if (kbd.flags & LLKHF_INJECTED) == 0 {
            let vk = (kbd.vkCode & 0xFFFF) as u16;
            let scan = (kbd.scanCode & 0xFFFF) as u16;
            let extended = (kbd.flags & LLKHF_EXTENDED) != 0;
            let msg = wparam as u32;

            match msg {
                WM_KEYUP | WM_SYSKEYUP => {
                    // Always clear pressed bit lock-free so state never lags across mode changes.
                    set_pressed(vk, false);
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    let capture_all = FILTER_CAPTURE_ALL.load(Ordering::Relaxed);
                    let relevant = capture_all
                        || vk == FILTER_TOGGLE_VK.load(Ordering::Relaxed)
                        || vk == FILTER_MODE_VK.load(Ordering::Relaxed);

                    if relevant {
                        let mut already_down = set_pressed(vk, true);
                        // Cross-check against OS key state in case a prior WM_KEYUP was lost
                        // across UIPI/UAC or Win+L secure desktop switches.
                        if already_down {
                            let still_physically_down =
                                (unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000) != 0;
                            if !still_physically_down {
                                already_down = false;
                            }
                        }

                        if !already_down {
                            let wake_to_call = if let Ok(guard) = HOOK_CHANNEL.try_lock() {
                                if let Some(ch) = guard.as_ref() {
                                    let _ = ch.tx.send(HotkeyEvent { vk, scan, extended });
                                    ch.wake.clone()
                                } else {
                                    None
                                }
                            } else {
                                None
                            };
                            // Always invoke GUI wake strictly OUTSIDE `HOOK_CHANNEL` lock.
                            if let Some(wake) = wake_to_call {
                                wake();
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

pub struct GlobalHotkeyHook {
    rx: Receiver<HotkeyEvent>,
    #[cfg(windows)]
    thread_id: u32,
    handle: Option<JoinHandle<()>>,
}

impl GlobalHotkeyHook {
    pub fn start(toggle_vk: u16, mode_vk: u16, wake: Option<WakeCallback>) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        clear_all_pressed();
        FILTER_TOGGLE_VK.store(toggle_vk, Ordering::Relaxed);
        FILTER_MODE_VK.store(mode_vk, Ordering::Relaxed);
        FILTER_CAPTURE_ALL.store(false, Ordering::Relaxed);

        {
            let mut guard = HOOK_CHANNEL
                .lock()
                .map_err(|_| "热键状态锁初始化失败".to_owned())?;
            *guard = Some(HookChannel { tx, wake });
        }

        #[cfg(windows)]
        {
            let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<u32, String>>(1);
            let handle = thread::Builder::new()
                .name("pulse-hotkey-hook".to_owned())
                .spawn(move || {
                    // SAFETY: Standard Win32 low-level keyboard hook + dedicated message loop.
                    unsafe {
                        let tid = GetCurrentThreadId();
                        // Force creation of the thread message queue BEFORE signalling `ready_tx`
                        // so a fast `Drop` calling `PostThreadMessageW(WM_QUIT)` never races.
                        let mut msg: MSG = std::mem::zeroed();
                        PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);

                        let hmod = GetModuleHandleW(ptr::null());
                        let hook =
                            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), hmod, 0);
                        if hook.is_null() {
                            let _ = ready_tx.send(Err("安装全局键盘钩子失败".to_owned()));
                            return;
                        }
                        let _ = ready_tx.send(Ok(tid));

                        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {}

                        UnhookWindowsHookEx(hook);
                    }
                })
                .map_err(|e| format!("启动热键线程失败: {e}"))?;

            match ready_rx.recv() {
                Ok(Ok(thread_id)) => Ok(Self {
                    rx,
                    thread_id,
                    handle: Some(handle),
                }),
                Ok(Err(err)) => {
                    let _ = handle.join();
                    if let Ok(mut guard) = HOOK_CHANNEL.lock() {
                        *guard = None;
                    }
                    Err(err)
                }
                Err(_) => {
                    let _ = handle.join();
                    if let Ok(mut guard) = HOOK_CHANNEL.lock() {
                        *guard = None;
                    }
                    Err("热键监听线程意外退出".to_owned())
                }
            }
        }

        #[cfg(not(windows))]
        {
            Ok(Self { rx, handle: None })
        }
    }

    /// Update the lock-free VK filter so only bound hotkeys (or all keys when capturing) wake the UI.
    pub fn set_filter(&self, toggle_vk: u16, mode_vk: u16, capture_all: bool) {
        FILTER_TOGGLE_VK.store(toggle_vk, Ordering::Relaxed);
        FILTER_MODE_VK.store(mode_vk, Ordering::Relaxed);
        FILTER_CAPTURE_ALL.store(capture_all, Ordering::Relaxed);
    }

    pub fn try_recv(&self) -> Option<HotkeyEvent> {
        self.rx.try_recv().ok()
    }

    /// Discard all buffered hotkey events (e.g., accumulated while a modal file dialog blocked UI).
    pub fn drain(&self) {
        while self.rx.try_recv().is_ok() {}
    }
}

impl Drop for GlobalHotkeyHook {
    fn drop(&mut self) {
        FILTER_CAPTURE_ALL.store(false, Ordering::Relaxed);
        FILTER_TOGGLE_VK.store(0, Ordering::Relaxed);
        FILTER_MODE_VK.store(0, Ordering::Relaxed);
        #[cfg(windows)]
        if self.thread_id != 0 {
            // SAFETY: Sends WM_QUIT to our dedicated hook thread's pre-created message queue.
            unsafe {
                PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        if let Ok(mut guard) = HOOK_CHANNEL.lock() {
            *guard = None;
        }
        clear_all_pressed();
    }
}
