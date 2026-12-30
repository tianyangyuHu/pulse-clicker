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
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyEvent {
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
}

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

struct HookState {
    tx: Sender<HotkeyEvent>,
    wake: Option<WakeCallback>,
    pressed: [bool; 256],
}

static HOOK_STATE: Mutex<Option<HookState>> = Mutex::new(None);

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

            if let Ok(mut guard) = HOOK_STATE.try_lock() {
                if let Some(state) = guard.as_mut() {
                    match msg {
                        WM_KEYDOWN | WM_SYSKEYDOWN => {
                            let idx = vk as usize;
                            let already_down = idx < state.pressed.len() && state.pressed[idx];
                            if !already_down {
                                if idx < state.pressed.len() {
                                    state.pressed[idx] = true;
                                }
                                let _ = state.tx.send(HotkeyEvent { vk, scan, extended });
                                if let Some(wake) = &state.wake {
                                    wake();
                                }
                            }
                        }
                        WM_KEYUP | WM_SYSKEYUP => {
                            let idx = vk as usize;
                            if idx < state.pressed.len() {
                                state.pressed[idx] = false;
                            }
                        }
                        _ => {}
                    }
                }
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
    pub fn start(wake: Option<WakeCallback>) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        {
            let mut guard = HOOK_STATE
                .lock()
                .map_err(|_| "热键状态锁初始化失败".to_owned())?;
            *guard = Some(HookState {
                tx,
                wake,
                pressed: [false; 256],
            });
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
                        let hmod = GetModuleHandleW(ptr::null());
                        let hook =
                            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), hmod, 0);
                        if hook.is_null() {
                            let _ = ready_tx.send(Err("安装全局键盘钩子失败".to_owned()));
                            return;
                        }
                        let _ = ready_tx.send(Ok(tid));

                        let mut msg: MSG = std::mem::zeroed();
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
                    if let Ok(mut guard) = HOOK_STATE.lock() {
                        *guard = None;
                    }
                    Err(err)
                }
                Err(_) => {
                    let _ = handle.join();
                    if let Ok(mut guard) = HOOK_STATE.lock() {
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

    pub fn try_recv(&self) -> Option<HotkeyEvent> {
        self.rx.try_recv().ok()
    }
}

impl Drop for GlobalHotkeyHook {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.thread_id != 0 {
            // SAFETY: Sends WM_QUIT to our dedicated hook thread's message queue.
            unsafe {
                PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        if let Ok(mut guard) = HOOK_STATE.lock() {
            *guard = None;
        }
    }
}
