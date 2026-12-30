use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::win32::keys::KeyBinding;

pub const CONFIG_VERSION: u32 = 1;
pub const DEFAULT_PROFILE_NAME: &str = "默认方案";
pub const MIN_RATE: f64 = 1.0;
pub const MAX_RATE: f64 = 2000.0;
pub const MAX_REPEAT_HOLD_MS: u32 = 200;
pub const MIN_PULSE_MS: u32 = 5;
pub const MAX_PULSE_MS: u32 = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkMode {
    Click,
    Scroll,
    Keyboard,
}

impl WorkMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Click => "点击",
            Self::Scroll => "滚轮",
            Self::Keyboard => "键盘",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Click => Self::Scroll,
            Self::Scroll => Self::Keyboard,
            Self::Keyboard => Self::Click,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TriggerAction {
    /// Repeated taps controlled by rate (CPS/KPS) + hold_ms.
    #[default]
    #[serde(alias = "single")]
    Repeat,
    /// Periodic press/release pulse controlled directly by press_ms + release_ms.
    Pulse,
    /// Continuous hold-down: presses once on start and releases on stop.
    Hold,
}

impl TriggerAction {
    pub fn click_label(self) -> &'static str {
        match self {
            Self::Repeat => "连点",
            Self::Pulse => "脉冲",
            Self::Hold => "按住",
        }
    }

    pub fn keyboard_label(self) -> &'static str {
        match self {
            Self::Repeat => "连按",
            Self::Pulse => "脉冲",
            Self::Hold => "按住",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

impl MouseButton {
    pub const ALL: [Self; 5] = [Self::Left, Self::Right, Self::Middle, Self::X1, Self::X2];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "左键",
            Self::Right => "右键",
            Self::Middle => "中键",
            Self::X1 => "侧键 1",
            Self::X2 => "侧键 2",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Left => "左键",
            Self::Right => "右键",
            Self::Middle => "中键",
            Self::X1 => "侧键1",
            Self::X2 => "侧键2",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollDirection {
    Up,
    Down,
}

impl ScrollDirection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Up => "⬆ 向上",
            Self::Down => "⬇ 向下",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClickSettings {
    #[serde(alias = "click_mode")]
    pub action: TriggerAction,
    pub button: MouseButton,
    pub cps: f64,
    pub hold_ms: u32,
    pub press_ms: u32,
    pub release_ms: u32,
}

impl Default for ClickSettings {
    fn default() -> Self {
        Self {
            action: TriggerAction::Repeat,
            button: MouseButton::Left,
            cps: 50.0,
            hold_ms: 20,
            press_ms: 60,
            release_ms: 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrollSettings {
    pub direction: ScrollDirection,
    pub sps: f64,
    pub lines_per_tick: u32,
}

impl Default for ScrollSettings {
    fn default() -> Self {
        Self {
            direction: ScrollDirection::Down,
            sps: 50.0,
            lines_per_tick: 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardSettings {
    pub action: TriggerAction,
    pub key: KeyBinding,
    pub kps: f64,
    pub hold_ms: u32,
    pub press_ms: u32,
    pub release_ms: u32,
    pub use_scancode: bool,
}

impl Default for KeyboardSettings {
    fn default() -> Self {
        Self {
            action: TriggerAction::Repeat,
            key: KeyBinding::space(),
            kps: 50.0,
            hold_ms: 5,
            press_ms: 60,
            release_ms: 60,
            use_scancode: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeySettings {
    pub toggle: KeyBinding,
    pub switch_mode: KeyBinding,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            toggle: KeyBinding::f6(),
            switch_mode: KeyBinding::f7(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub mode: WorkMode,
    pub click: ClickSettings,
    pub scroll: ScrollSettings,
    pub keyboard: KeyboardSettings,
    pub hotkeys: HotkeySettings,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: DEFAULT_PROFILE_NAME.to_owned(),
            mode: WorkMode::Click,
            click: ClickSettings::default(),
            scroll: ScrollSettings::default(),
            keyboard: KeyboardSettings::default(),
            hotkeys: HotkeySettings::default(),
        }
    }
}

impl Profile {
    pub fn sanitize(&mut self) {
        if self.name.trim().is_empty() {
            self.name = DEFAULT_PROFILE_NAME.to_owned();
        } else {
            self.name = self.name.trim().to_owned();
        }

        self.click.cps = clamp_rate(self.click.cps);
        self.click.hold_ms = self.click.hold_ms.min(MAX_REPEAT_HOLD_MS);
        self.click.press_ms = self.click.press_ms.clamp(MIN_PULSE_MS, MAX_PULSE_MS);
        self.click.release_ms = self.click.release_ms.clamp(MIN_PULSE_MS, MAX_PULSE_MS);

        self.scroll.sps = clamp_rate(self.scroll.sps);
        self.scroll.lines_per_tick = self.scroll.lines_per_tick.clamp(1, 20);

        self.keyboard.kps = clamp_rate(self.keyboard.kps);
        self.keyboard.hold_ms = self.keyboard.hold_ms.min(MAX_REPEAT_HOLD_MS);
        self.keyboard.press_ms = self.keyboard.press_ms.clamp(MIN_PULSE_MS, MAX_PULSE_MS);
        self.keyboard.release_ms = self.keyboard.release_ms.clamp(MIN_PULSE_MS, MAX_PULSE_MS);

        if self.keyboard.key.vk == 0 {
            self.keyboard.key = KeyBinding::space();
        }
        if self.hotkeys.toggle.vk == 0 {
            self.hotkeys.toggle = KeyBinding::f6();
        }
        if self.hotkeys.switch_mode.vk == 0 {
            self.hotkeys.switch_mode = KeyBinding::f7();
        }
        // Resolve duplicate toggle / switch_mode hotkey collision so both remain reachable.
        if self.hotkeys.toggle.matches_hotkey(
            self.hotkeys.switch_mode.vk,
            self.hotkeys.switch_mode.extended,
        ) {
            self.hotkeys.switch_mode = if self.hotkeys.toggle.vk != KeyBinding::f7().vk {
                KeyBinding::f7()
            } else {
                KeyBinding::f8()
            };
        }
    }
}

fn clamp_rate(v: f64) -> f64 {
    if !v.is_finite() {
        return 50.0;
    }
    v.clamp(MIN_RATE, MAX_RATE)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub version: u32,
    pub active_profile: String,
    pub topmost: bool,
    pub profiles: Vec<Profile>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            active_profile: DEFAULT_PROFILE_NAME.to_owned(),
            topmost: true,
            profiles: vec![Profile::default()],
        }
    }
}

impl AppConfig {
    pub fn sanitize(&mut self) {
        self.version = CONFIG_VERSION;
        if self.profiles.is_empty() {
            self.profiles.push(Profile::default());
        }
        let mut seen = Vec::with_capacity(self.profiles.len());
        for p in &mut self.profiles {
            p.sanitize();
            let unique = make_unique_name(&p.name, &seen);
            p.name = unique.clone();
            seen.push(unique);
        }
        if !self.profiles.iter().any(|p| p.name == self.active_profile) {
            self.active_profile = self.profiles[0].name.clone();
        }
    }

    pub fn active_profile_index(&self) -> usize {
        self.profiles
            .iter()
            .position(|p| p.name == self.active_profile)
            .unwrap_or(0)
    }

    pub fn active(&self) -> &Profile {
        let idx = self.active_profile_index();
        &self.profiles[idx]
    }

    pub fn active_mut(&mut self) -> &mut Profile {
        let idx = self.active_profile_index();
        &mut self.profiles[idx]
    }

    pub fn select_profile(&mut self, name: &str) -> bool {
        if self.profiles.iter().any(|p| p.name == name) {
            self.active_profile = name.to_owned();
            true
        } else {
            false
        }
    }

    pub fn create_profile(&mut self, base_name: &str, clone_current: bool) -> String {
        let existing: Vec<String> = self.profiles.iter().map(|p| p.name.clone()).collect();
        let trimmed = if base_name.trim().is_empty() {
            "新方案"
        } else {
            base_name.trim()
        };
        let unique = make_unique_name(trimmed, &existing);
        let mut profile = if clone_current {
            self.active().clone()
        } else {
            Profile::default()
        };
        profile.name = unique.clone();
        profile.sanitize();
        self.profiles.push(profile);
        self.active_profile = unique.clone();
        unique
    }

    pub fn rename_active_profile(&mut self, new_name: &str) -> Result<String, String> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err("方案名称不能为空".to_owned());
        }
        let idx = self.active_profile_index();
        if self.profiles[idx].name == trimmed {
            return Ok(trimmed.to_owned());
        }
        if self
            .profiles
            .iter()
            .enumerate()
            .any(|(i, p)| i != idx && p.name == trimmed)
        {
            return Err(format!("已存在同名方案「{trimmed}」"));
        }
        self.profiles[idx].name = trimmed.to_owned();
        self.active_profile = trimmed.to_owned();
        Ok(trimmed.to_owned())
    }

    pub fn delete_active_profile(&mut self) -> Result<String, String> {
        if self.profiles.len() <= 1 {
            return Err("至少需要保留一个方案".to_owned());
        }
        let idx = self.active_profile_index();
        let removed = self.profiles.remove(idx).name;
        let next_idx = idx.min(self.profiles.len() - 1);
        self.active_profile = self.profiles[next_idx].name.clone();
        Ok(removed)
    }

    pub fn import_profile(&mut self, mut profile: Profile) -> String {
        profile.sanitize();
        let existing: Vec<String> = self.profiles.iter().map(|p| p.name.clone()).collect();
        let unique = make_unique_name(&profile.name, &existing);
        profile.name = unique.clone();
        self.profiles.push(profile);
        self.active_profile = unique.clone();
        unique
    }
}

fn make_unique_name(base: &str, existing: &[String]) -> String {
    if !existing.iter().any(|n| n == base) {
        return base.to_owned();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base} {n}");
        if !existing.iter().any(|name| name == &candidate) {
            return candidate;
        }
        n += 1;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageMode {
    AppData(PathBuf),
    Portable(PathBuf),
}

impl StorageMode {
    pub fn path(&self) -> &Path {
        match self {
            Self::AppData(p) | Self::Portable(p) => p,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::AppData(_) => "AppData",
            Self::Portable(_) => "便携模式",
        }
    }
}

pub fn resolve_storage_mode(exe_dir: &Path, appdata_dir: Option<&Path>) -> StorageMode {
    let local_cfg = exe_dir.join("config.toml");
    let portable_marker = exe_dir.join(".portable");
    if local_cfg.exists() || portable_marker.exists() {
        return StorageMode::Portable(local_cfg);
    }
    if let Some(appdata) = appdata_dir {
        return StorageMode::AppData(appdata.join("pulse-clicker").join("config.toml"));
    }
    StorageMode::Portable(local_cfg)
}

#[derive(Debug)]
pub struct LoadReport {
    pub config: AppConfig,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveOutcome {
    pub fell_back_to_portable: bool,
}

#[derive(Debug, Clone)]
pub struct ConfigStore {
    exe_dir: PathBuf,
    mode: StorageMode,
}

impl ConfigStore {
    pub fn discover() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
        let mode = resolve_storage_mode(&exe_dir, appdata.as_deref());
        Self { exe_dir, mode }
    }

    pub fn storage_mode(&self) -> &StorageMode {
        &self.mode
    }

    pub fn load_with_report(&self) -> LoadReport {
        let path = self.mode.path();
        if !path.exists() {
            return LoadReport {
                config: AppConfig::default(),
                warning: None,
            };
        }
        let raw = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                return LoadReport {
                    config: AppConfig::default(),
                    warning: Some(format!("读取配置失败，已临时使用默认设置: {err}")),
                };
            }
        };
        match toml::from_str::<AppConfig>(&raw) {
            Ok(mut cfg) => {
                cfg.sanitize();
                LoadReport {
                    config: cfg,
                    warning: None,
                }
            }
            Err(err) => {
                let backup = path.with_extension("toml.corrupt.bak");
                let backup_note = match fs::copy(path, &backup) {
                    Ok(_) => format!(
                        "配置格式损坏，已备份为 {} 并恢复默认 ({err})",
                        backup
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("config.toml.corrupt.bak")
                    ),
                    Err(_) => format!("配置格式损坏，已恢复默认设置 ({err})"),
                };
                LoadReport {
                    config: AppConfig::default(),
                    warning: Some(backup_note),
                }
            }
        }
    }

    pub fn save(&mut self, config: &AppConfig) -> Result<SaveOutcome, String> {
        let content = toml::to_string_pretty(config).map_err(|e| format!("序列化配置失败: {e}"))?;
        match write_config_atomic(self.mode.path(), &content) {
            Ok(()) => Ok(SaveOutcome {
                fell_back_to_portable: false,
            }),
            Err((kind, primary_err))
                if matches!(self.mode, StorageMode::AppData(_))
                    && matches!(
                        kind,
                        io::ErrorKind::PermissionDenied
                            | io::ErrorKind::NotFound
                            | io::ErrorKind::AlreadyExists
                    ) =>
            {
                let fallback = self.exe_dir.join("config.toml");
                match write_config_atomic(&fallback, &content) {
                    Ok(()) => {
                        self.mode = StorageMode::Portable(fallback);
                        Ok(SaveOutcome {
                            fell_back_to_portable: true,
                        })
                    }
                    Err(_) => Err(primary_err),
                }
            }
            Err((_, err)) => Err(err),
        }
    }
}

fn write_config_atomic(path: &Path, content: &str) -> Result<(), (io::ErrorKind, String)> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| (e.kind(), format!("创建配置目录失败: {e}")))?;
    }
    let tmp_path = path.with_extension("toml.tmp");
    let write_res = (|| -> io::Result<()> {
        let mut file = File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err((err.kind(), format!("写入临时配置失败: {err}")));
    }
    // Directly rename without removing target first: Rust's `fs::rename` on Windows uses
    // `MoveFileExW(..., MOVEFILE_REPLACE_EXISTING)` atomically.
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err((err.kind(), format!("替换配置文件失败: {err}")));
    }
    Ok(())
}

pub fn serialize_profile(profile: &Profile, as_json: bool) -> Result<String, String> {
    if as_json {
        serde_json::to_string_pretty(profile).map_err(|e| format!("导出 JSON 失败: {e}"))
    } else {
        toml::to_string_pretty(profile).map_err(|e| format!("导出 TOML 失败: {e}"))
    }
}

pub fn deserialize_profile(raw: &str, ext_hint: Option<&str>) -> Result<Profile, String> {
    let mut profile: Profile = match ext_hint.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("json") => {
            serde_json::from_str(raw).map_err(|e| format!("解析 JSON 方案失败: {e}"))?
        }
        Some("toml") => toml::from_str(raw).map_err(|e| format!("解析 TOML 方案失败: {e}"))?,
        _ => toml::from_str(raw)
            .or_else(|_| serde_json::from_str(raw))
            .map_err(|e| format!("无法解析方案文件 (支持 TOML / JSON): {e}"))?,
    };
    profile.sanitize();
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid() {
        let mut cfg = AppConfig::default();
        cfg.sanitize();
        assert_eq!(cfg.profiles.len(), 1);
        assert_eq!(cfg.active().name, DEFAULT_PROFILE_NAME);
        assert_eq!(cfg.active().click.action, TriggerAction::Repeat);
        assert_eq!(cfg.active().keyboard.action, TriggerAction::Repeat);
        assert_eq!(cfg.active().hotkeys.toggle.vk, 0x75);
        assert_eq!(cfg.active().hotkeys.switch_mode.vk, 0x76);
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut profile = Profile {
            name: "   ".to_owned(),
            click: ClickSettings {
                cps: 99999.0,
                hold_ms: 500,
                press_ms: 1,
                release_ms: 9999,
                ..Default::default()
            },
            scroll: ScrollSettings {
                sps: -5.0,
                lines_per_tick: 0,
                ..Default::default()
            },
            keyboard: KeyboardSettings {
                kps: f64::NAN,
                hold_ms: 999,
                press_ms: 0,
                release_ms: 8888,
                ..Default::default()
            },
            ..Default::default()
        };
        profile.sanitize();

        assert_eq!(profile.name, DEFAULT_PROFILE_NAME);
        assert_eq!(profile.click.cps, MAX_RATE);
        assert_eq!(profile.click.hold_ms, MAX_REPEAT_HOLD_MS);
        assert_eq!(profile.click.press_ms, MIN_PULSE_MS);
        assert_eq!(profile.click.release_ms, MAX_PULSE_MS);
        assert_eq!(profile.scroll.sps, MIN_RATE);
        assert_eq!(profile.scroll.lines_per_tick, 1);
        assert_eq!(profile.keyboard.kps, 50.0);
        assert_eq!(profile.keyboard.hold_ms, MAX_REPEAT_HOLD_MS);
        assert_eq!(profile.keyboard.press_ms, MIN_PULSE_MS);
        assert_eq!(profile.keyboard.release_ms, MAX_PULSE_MS);
    }

    #[test]
    fn sanitize_resolves_duplicate_hotkeys() {
        let mut profile = Profile {
            hotkeys: HotkeySettings {
                toggle: KeyBinding::f6(),
                switch_mode: KeyBinding::f6(),
            },
            ..Default::default()
        };
        profile.sanitize();
        assert_eq!(profile.hotkeys.toggle, KeyBinding::f6());
        assert_eq!(profile.hotkeys.switch_mode, KeyBinding::f7());

        let mut profile2 = Profile {
            hotkeys: HotkeySettings {
                toggle: KeyBinding::f7(),
                switch_mode: KeyBinding::f7(),
            },
            ..Default::default()
        };
        profile2.sanitize();
        assert_eq!(profile2.hotkeys.toggle, KeyBinding::f7());
        assert_eq!(profile2.hotkeys.switch_mode, KeyBinding::f8());
    }

    #[test]
    fn legacy_single_click_mode_alias_deserializes_to_repeat() {
        let raw = r#"
name = "旧方案"
mode = "click"

[click]
click_mode = "single"
button = "left"
cps = 25.0
"#;
        let profile = deserialize_profile(raw, Some("toml")).unwrap();
        assert_eq!(profile.click.action, TriggerAction::Repeat);
        assert_eq!(profile.click.cps, 25.0);
    }

    #[test]
    fn profile_crud_and_deduplication() {
        let mut cfg = AppConfig::default();
        assert!(cfg.delete_active_profile().is_err());

        let p2 = cfg.create_profile("MC 蹲起", true);
        assert_eq!(p2, "MC 蹲起");
        assert_eq!(cfg.active().name, "MC 蹲起");

        let p3 = cfg.create_profile("MC 蹲起", false);
        assert_eq!(p3, "MC 蹲起 2");
        assert_eq!(cfg.profiles.len(), 3);

        assert!(cfg.rename_active_profile("MC 蹲起").is_err());
        assert_eq!(cfg.rename_active_profile("视觉小说").unwrap(), "视觉小说");
        assert_eq!(cfg.active().name, "视觉小说");

        let deleted = cfg.delete_active_profile().unwrap();
        assert_eq!(deleted, "视觉小说");
        assert_eq!(cfg.profiles.len(), 2);
    }

    #[test]
    fn profile_toml_and_json_roundtrip() {
        let profile = Profile {
            name: "MC 蹲起催熟".to_owned(),
            mode: WorkMode::Keyboard,
            keyboard: KeyboardSettings {
                action: TriggerAction::Pulse,
                key: KeyBinding::lshift(),
                kps: 120.5,
                hold_ms: 60,
                press_ms: 60,
                release_ms: 60,
                use_scancode: true,
            },
            scroll: ScrollSettings {
                direction: ScrollDirection::Up,
                ..Default::default()
            },
            ..Default::default()
        };

        let toml_str = serialize_profile(&profile, false).unwrap();
        let from_toml = deserialize_profile(&toml_str, Some("toml")).unwrap();
        assert_eq!(from_toml, profile);

        let json_str = serialize_profile(&profile, true).unwrap();
        let from_json = deserialize_profile(&json_str, Some("json")).unwrap();
        assert_eq!(from_json, profile);
    }

    #[test]
    fn corrupt_config_is_backed_up_and_warns() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("test_corrupt_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let cfg_path = base.join("config.toml");
        fs::write(&cfg_path, "this = [unclosed").unwrap();

        let store = ConfigStore {
            exe_dir: base.clone(),
            mode: StorageMode::Portable(cfg_path.clone()),
        };
        let report = store.load_with_report();
        assert!(report.warning.is_some());
        assert_eq!(report.config, AppConfig::default());
        assert!(base.join("config.toml.corrupt.bak").exists());
        assert_eq!(fs::read_to_string(&cfg_path).unwrap(), "this = [unclosed");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn resolve_storage_prefers_portable_when_marker_or_config_exists() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("test_tmp_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let exe_dir = base.join("exe");
        let appdata = base.join("appdata");
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&appdata).unwrap();

        let mode1 = resolve_storage_mode(&exe_dir, Some(&appdata));
        assert_eq!(
            mode1,
            StorageMode::AppData(appdata.join("pulse-clicker").join("config.toml"))
        );

        fs::write(exe_dir.join(".portable"), "").unwrap();
        let mode2 = resolve_storage_mode(&exe_dir, Some(&appdata));
        assert_eq!(mode2, StorageMode::Portable(exe_dir.join("config.toml")));

        let mut store = ConfigStore {
            exe_dir: exe_dir.clone(),
            mode: mode2,
        };
        let mut cfg = AppConfig::default();
        cfg.create_profile("便携测试", true);
        let outcome = store.save(&cfg).unwrap();
        assert!(!outcome.fell_back_to_portable);
        let loaded = store.load_with_report().config;
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn appdata_save_falls_back_to_portable_when_unwritable() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("test_fallback_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let exe_dir = base.join("exe");
        fs::create_dir_all(&exe_dir).unwrap();
        let blocking_file = base.join("blocked_appdata");
        fs::write(&blocking_file, "x").unwrap();

        let mut store = ConfigStore {
            exe_dir: exe_dir.clone(),
            mode: StorageMode::AppData(blocking_file.join("pulse-clicker").join("config.toml")),
        };
        let cfg = AppConfig::default();
        let outcome = store.save(&cfg).unwrap();
        assert!(outcome.fell_back_to_portable);
        assert_eq!(
            store.storage_mode(),
            &StorageMode::Portable(exe_dir.join("config.toml"))
        );
        assert!(exe_dir.join("config.toml").exists());

        let _ = fs::remove_dir_all(&base);
    }
}
