use serde::{Deserialize, Serialize};

#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_VSC};

pub const VK_BACK: u16 = 0x08;
pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_SPACE: u16 = 0x20;
pub const VK_F6: u16 = 0x75;
pub const VK_F7: u16 = 0x76;
pub const VK_F8: u16 = 0x77;
pub const VK_LSHIFT: u16 = 0xA0;
pub const VK_RSHIFT: u16 = 0xA1;

/// Virtual keys that require `KEYEVENTF_EXTENDEDKEY` (E0 prefix) for DirectInput compatibility.
pub fn is_extended_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x28 // PgUp, PgDn, End, Home, Left, Up, Right, Down
        | 0x2C..=0x2E // PrintScreen, Insert, Delete
        | 0x5B..=0x5D // LWin, RWin, Apps
        | 0x6F        // Numpad /
        | 0x90        // NumLock
        | 0xA3        // RControl
        | 0xA5        // RMenu (Right Alt)
    )
}

/// Whether `KEYEVENTF_EXTENDEDKEY` should be set when injecting via `KEYEVENTF_SCANCODE`.
///
/// Windows `WH_KEYBOARD_LL` sets `LLKHF_EXTENDED` for `VK_RSHIFT`, but in PS/2 Set 1 and
/// DirectInput `DIK_RSHIFT` is pure scan code `0x36` WITHOUT an `E0` prefix.
pub fn scancode_uses_extended_flag(vk: u16, extended: bool) -> bool {
    if vk == VK_RSHIFT {
        return false;
    }
    extended || is_extended_vk(vk)
}

#[cfg(windows)]
pub fn vk_to_scancode(vk: u16) -> u16 {
    // SAFETY: MapVirtualKeyW is a pure table lookup in user32.
    unsafe { (MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) & 0xFF) as u16 }
}

#[cfg(not(windows))]
pub fn vk_to_scancode(_vk: u16) -> u16 {
    0
}

#[derive(Debug, Clone, Eq, Serialize, Deserialize)]
pub struct KeyBinding {
    pub vk: u16,
    #[serde(default)]
    pub scan: Option<u16>,
    #[serde(default)]
    pub extended: bool,
    #[serde(default)]
    pub label: String,
}

impl PartialEq for KeyBinding {
    fn eq(&self, other: &Self) -> bool {
        self.vk == other.vk && self.extended == other.extended
    }
}

impl KeyBinding {
    pub fn from_hook(vk: u16, scan: u16, extended: bool) -> Self {
        let ext = if vk == VK_RSHIFT {
            false
        } else {
            extended || is_extended_vk(vk)
        };
        let effective_scan = if scan != 0 {
            Some(scan & 0xFF)
        } else {
            let mapped = vk_to_scancode(vk);
            (mapped != 0).then_some(mapped)
        };
        Self {
            vk,
            scan: effective_scan,
            extended: ext,
            label: vk_display_name(vk, ext),
        }
    }

    pub fn display_label(&self) -> String {
        if !self.label.is_empty() {
            self.label.clone()
        } else {
            vk_display_name(self.vk, self.extended)
        }
    }

    pub fn matches_hotkey(&self, vk: u16, extended: bool) -> bool {
        if self.vk != vk {
            return false;
        }
        // Distinguish Enter vs Numpad Enter when VK_RETURN is bound, otherwise match by VK.
        if vk == VK_RETURN {
            self.extended == extended
        } else {
            true
        }
    }

    pub fn f6() -> Self {
        Self {
            vk: VK_F6,
            scan: Some(0x40),
            extended: false,
            label: "F6".to_owned(),
        }
    }

    pub fn f7() -> Self {
        Self {
            vk: VK_F7,
            scan: Some(0x41),
            extended: false,
            label: "F7".to_owned(),
        }
    }

    pub fn f8() -> Self {
        Self {
            vk: VK_F8,
            scan: Some(0x42),
            extended: false,
            label: "F8".to_owned(),
        }
    }

    pub fn space() -> Self {
        Self {
            vk: VK_SPACE,
            scan: Some(0x39),
            extended: false,
            label: "空格 SPACE".to_owned(),
        }
    }

    pub fn enter() -> Self {
        Self {
            vk: VK_RETURN,
            scan: Some(0x1C),
            extended: false,
            label: "回车 ENTER".to_owned(),
        }
    }

    pub fn lshift() -> Self {
        Self {
            vk: VK_LSHIFT,
            scan: Some(0x2A),
            extended: false,
            label: "LSHIFT".to_owned(),
        }
    }
}

pub fn vk_display_name(vk: u16, extended: bool) -> String {
    match vk {
        VK_BACK => "BACKSPACE".to_owned(),
        VK_TAB => "TAB".to_owned(),
        VK_RETURN if extended => "NUM ENTER".to_owned(),
        VK_RETURN => "回车 ENTER".to_owned(),
        VK_ESCAPE => "ESC".to_owned(),
        VK_SPACE => "空格 SPACE".to_owned(),
        0x10 => "SHIFT".to_owned(),
        0x11 => "CTRL".to_owned(),
        0x12 => "ALT".to_owned(),
        0x13 => "PAUSE".to_owned(),
        0x14 => "CAPS LOCK".to_owned(),
        0x21 => "PAGE UP".to_owned(),
        0x22 => "PAGE DOWN".to_owned(),
        0x23 => "END".to_owned(),
        0x24 => "HOME".to_owned(),
        0x25 => "LEFT".to_owned(),
        0x26 => "UP".to_owned(),
        0x27 => "RIGHT".to_owned(),
        0x28 => "DOWN".to_owned(),
        0x2C => "PRINT SCR".to_owned(),
        0x2D => "INSERT".to_owned(),
        0x2E => "DELETE".to_owned(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x5B => "LWIN".to_owned(),
        0x5C => "RWIN".to_owned(),
        0x5D => "MENU".to_owned(),
        0x60..=0x69 => format!("NUM {}", vk - 0x60),
        0x6A => "NUM *".to_owned(),
        0x6B => "NUM +".to_owned(),
        0x6D => "NUM -".to_owned(),
        0x6E => "NUM .".to_owned(),
        0x6F => "NUM /".to_owned(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x90 => "NUM LOCK".to_owned(),
        0x91 => "SCROLL LOCK".to_owned(),
        VK_LSHIFT => "LSHIFT".to_owned(),
        VK_RSHIFT => "RSHIFT".to_owned(),
        0xA2 => "LCTRL".to_owned(),
        0xA3 => "RCTRL".to_owned(),
        0xA4 => "LALT".to_owned(),
        0xA5 => "RALT".to_owned(),
        0xBA => ";".to_owned(),
        0xBB => "=".to_owned(),
        0xBC => ",".to_owned(),
        0xBD => "-".to_owned(),
        0xBE => ".".to_owned(),
        0xBF => "/".to_owned(),
        0xC0 => "`".to_owned(),
        0xDB => "[".to_owned(),
        0xDC => "\\".to_owned(),
        0xDD => "]".to_owned(),
        0xDE => "'".to_owned(),
        other => format!("VK 0x{other:02X}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_keys_classified_correctly() {
        assert!(is_extended_vk(0x25)); // Left arrow
        assert!(is_extended_vk(0x2E)); // Delete
        assert!(is_extended_vk(0xA3)); // Right Ctrl
        assert!(!is_extended_vk(VK_SPACE));
        assert!(!is_extended_vk(VK_F6));
        assert!(!is_extended_vk(VK_RSHIFT));
        assert!(!is_extended_vk(0x41)); // 'A'
    }

    #[test]
    fn rshift_never_sets_extended_flag_in_scancode_mode() {
        let captured = KeyBinding::from_hook(VK_RSHIFT, 0x36, true);
        assert!(!captured.extended);
        assert_eq!(captured.scan, Some(0x36));
        assert!(!scancode_uses_extended_flag(VK_RSHIFT, true));
        assert!(scancode_uses_extended_flag(0xA3, false)); // RCTRL still gets E0
    }

    #[test]
    fn vk_display_names_are_human_readable() {
        assert_eq!(vk_display_name(VK_F6, false), "F6");
        assert_eq!(vk_display_name(VK_F7, false), "F7");
        assert_eq!(vk_display_name(0x41, false), "A");
        assert_eq!(vk_display_name(0x35, false), "5");
        assert_eq!(vk_display_name(VK_SPACE, false), "空格 SPACE");
        assert_eq!(vk_display_name(VK_RETURN, false), "回车 ENTER");
        assert_eq!(vk_display_name(VK_RETURN, true), "NUM ENTER");
        assert_eq!(vk_display_name(VK_RSHIFT, false), "RSHIFT");
    }

    #[test]
    fn hotkey_matching_handles_enter_and_regular_keys() {
        let f6 = KeyBinding::f6();
        assert!(f6.matches_hotkey(VK_F6, false));
        assert!(!f6.matches_hotkey(VK_F7, false));

        let enter = KeyBinding::enter();
        assert!(enter.matches_hotkey(VK_RETURN, false));
        assert!(!enter.matches_hotkey(VK_RETURN, true));
    }
}
