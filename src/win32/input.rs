use crate::config::{MouseButton, ScrollDirection};
use crate::win32::keys::{is_extended_vk, scancode_uses_extended_flag, vk_to_scancode, KeyBinding};

#[cfg(windows)]
use std::mem::size_of;
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
};
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{WHEEL_DELTA, XBUTTON1, XBUTTON2};

pub const STANDARD_WHEEL_DELTA: i32 = 120;

const FLAG_EXTENDEDKEY: u32 = 0x0001;
const FLAG_KEYUP: u32 = 0x0002;
const FLAG_SCANCODE: u32 = 0x0008;

/// Compute Windows `MOUSEEVENTF_WHEEL` signed delta:
/// positive scrolls UP (away from user), negative scrolls DOWN (toward user).
pub fn scroll_wheel_delta(direction: ScrollDirection, lines: u32) -> i32 {
    let magnitude = (lines.clamp(1, 20) as i32) * STANDARD_WHEEL_DELTA;
    match direction {
        ScrollDirection::Up => magnitude,
        ScrollDirection::Down => -magnitude,
    }
}

/// Pure testable encoding of `(wVk, wScan, dwFlags)` for `KEYBDINPUT`.
pub fn build_keybd_fields(key: &KeyBinding, key_up: bool, use_scancode: bool) -> (u16, u16, u32) {
    let scan = key.scan.unwrap_or_else(|| vk_to_scancode(key.vk));
    let (w_vk, w_scan, mut flags) = if use_scancode && scan != 0 {
        let mut f = FLAG_SCANCODE;
        if scancode_uses_extended_flag(key.vk, key.extended) {
            f |= FLAG_EXTENDEDKEY;
        }
        (0u16, scan, f)
    } else {
        let mut f = 0u32;
        if key.extended || is_extended_vk(key.vk) {
            f |= FLAG_EXTENDEDKEY;
        }
        // Populate `wScan` alongside `wVk` so Win32 apps inspecting lParam scan bits work too.
        (key.vk, scan, f)
    };

    if key_up {
        flags |= FLAG_KEYUP;
    }
    (w_vk, w_scan, flags)
}

#[cfg(windows)]
pub fn send_mouse_button(button: MouseButton, down: bool) -> bool {
    let (flags, mouse_data) = match (button, down) {
        (MouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0u32),
        (MouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0u32),
        (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0u32),
        (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0u32),
        (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0u32),
        (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0u32),
        (MouseButton::X1, true) => (MOUSEEVENTF_XDOWN, u32::from(XBUTTON1)),
        (MouseButton::X1, false) => (MOUSEEVENTF_XUP, u32::from(XBUTTON1)),
        (MouseButton::X2, true) => (MOUSEEVENTF_XDOWN, u32::from(XBUTTON2)),
        (MouseButton::X2, false) => (MOUSEEVENTF_XUP, u32::from(XBUTTON2)),
    };
    send_mouse_raw(flags, mouse_data)
}

#[cfg(not(windows))]
pub fn send_mouse_button(_button: MouseButton, _down: bool) -> bool {
    true
}

#[cfg(windows)]
pub fn send_scroll(direction: ScrollDirection, lines: u32) -> bool {
    debug_assert_eq!(WHEEL_DELTA as i32, STANDARD_WHEEL_DELTA);
    let delta = scroll_wheel_delta(direction, lines);
    send_mouse_raw(MOUSEEVENTF_WHEEL, delta as u32)
}

#[cfg(not(windows))]
pub fn send_scroll(_direction: ScrollDirection, _lines: u32) -> bool {
    true
}

#[cfg(windows)]
fn send_mouse_raw(flags: u32, mouse_data: u32) -> bool {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: mouse_data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: `input` is a valid initialized Win32 INPUT struct.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
}

#[cfg(windows)]
pub fn send_key(key: &KeyBinding, key_up: bool, use_scancode: bool) -> bool {
    debug_assert_eq!(KEYEVENTF_EXTENDEDKEY, FLAG_EXTENDEDKEY);
    debug_assert_eq!(KEYEVENTF_KEYUP, FLAG_KEYUP);
    debug_assert_eq!(KEYEVENTF_SCANCODE, FLAG_SCANCODE);

    let (w_vk, w_scan, flags) = build_keybd_fields(key, key_up, use_scancode);
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: w_vk,
                wScan: w_scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: `input` is a valid initialized Win32 INPUT struct.
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) == 1 }
}

#[cfg(not(windows))]
pub fn send_key(_key: &KeyBinding, _key_up: bool, _use_scancode: bool) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win32::keys::VK_RSHIFT;

    #[test]
    fn scroll_delta_follows_windows_standard() {
        assert_eq!(scroll_wheel_delta(ScrollDirection::Up, 1), 120);
        assert_eq!(scroll_wheel_delta(ScrollDirection::Up, 3), 360);
        assert_eq!(scroll_wheel_delta(ScrollDirection::Down, 1), -120);
        assert_eq!(scroll_wheel_delta(ScrollDirection::Down, 3), -360);
        assert_eq!(scroll_wheel_delta(ScrollDirection::Up, 0), 120);
        assert_eq!(scroll_wheel_delta(ScrollDirection::Down, 50), -2400);
    }

    #[test]
    fn keybd_fields_handle_rshift_and_vk_mode_scancode() {
        let rshift = KeyBinding {
            vk: VK_RSHIFT,
            scan: Some(0x36),
            extended: true, // even if loaded from an older config with extended=true
            label: "RSHIFT".to_owned(),
        };
        let (vk, scan, flags) = build_keybd_fields(&rshift, false, true);
        assert_eq!(vk, 0);
        assert_eq!(scan, 0x36);
        assert_eq!(flags, FLAG_SCANCODE);

        // Non-scancode mode still populates wScan alongside wVk.
        let space = KeyBinding::space();
        let (vk2, scan2, flags2) = build_keybd_fields(&space, true, false);
        assert_eq!(vk2, space.vk);
        assert_eq!(scan2, 0x39);
        assert_eq!(flags2, FLAG_KEYUP);
    }
}
