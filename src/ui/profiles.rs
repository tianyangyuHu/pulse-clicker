use std::fs;
use std::path::PathBuf;

use eframe::egui::{self, RichText, Ui};

use crate::config::{deserialize_profile, serialize_profile, AppConfig};
use crate::ui::widgets::{
    card, small_accent_button, small_button, small_danger_button, C_MUTED, C_TEXT,
};

#[derive(Default)]
pub struct ProfilePanelState {
    pub renaming: bool,
    pub just_started_rename: bool,
    pub rename_buf: String,
}

pub struct ProfileActionResult {
    pub changed: bool,
    pub reset_counter: bool,
    pub clear_capture: bool,
    pub used_modal_dialog: bool,
    pub status_msg: Option<(String, bool)>,
}

pub fn render_profiles_card(
    ui: &mut Ui,
    config: &mut AppConfig,
    state: &mut ProfilePanelState,
    locked: bool,
) -> ProfileActionResult {
    let mut res = ProfileActionResult {
        changed: false,
        reset_counter: false,
        clear_capture: false,
        used_modal_dialog: false,
        status_msg: None,
    };
    let editable = !locked;

    card(ui, "方案预设 (Profiles)", |ui| {
        if state.renaming && editable {
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut state.rename_buf)
                    .desired_width((ui.available_width() - 108.0).max(120.0))
                    .hint_text("输入新方案名");
                let resp = ui.add(edit);
                if state.just_started_rename {
                    resp.request_focus();
                    state.just_started_rename = false;
                }
                let enter_pressed =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if small_accent_button(ui, "确定", true).clicked() || enter_pressed {
                    match config.rename_active_profile(&state.rename_buf) {
                        Ok(name) => {
                            state.renaming = false;
                            res.changed = true;
                            res.status_msg = Some((format!("已重命名为「{name}」"), false));
                        }
                        Err(err) => {
                            res.status_msg = Some((err, true));
                        }
                    }
                }
                if small_button(ui, "取消", true).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    state.renaming = false;
                }
            });
            return;
        }

        if locked {
            state.renaming = false;
            state.just_started_rename = false;
        }

        ui.horizontal(|ui| {
            ui.add_enabled_ui(editable, |ui| {
                let current_name = config.active_profile.clone();
                let mut selected = current_name.clone();
                egui::ComboBox::from_id_salt("profile_selector")
                    .selected_text(RichText::new(&selected).size(13.0).color(C_TEXT))
                    .width((ui.available_width() - 196.0).max(130.0))
                    .show_ui(ui, |ui| {
                        for profile in &config.profiles {
                            ui.selectable_value(&mut selected, profile.name.clone(), &profile.name);
                        }
                    });
                if selected != current_name && config.select_profile(&selected) {
                    res.changed = true;
                    res.reset_counter = true;
                    res.clear_capture = true;
                    res.status_msg = Some((format!("已切换方案「{selected}」"), false));
                }
            });

            if small_accent_button(ui, "新建", editable).clicked() {
                let name = config.create_profile("新方案", false);
                res.changed = true;
                res.reset_counter = true;
                res.clear_capture = true;
                res.status_msg = Some((format!("已新建方案「{name}」"), false));
            }
            if small_button(ui, "复制", editable).clicked() {
                let base = format!("{} 副本", config.active_profile);
                let name = config.create_profile(&base, true);
                res.changed = true;
                res.reset_counter = true;
                res.clear_capture = true;
                res.status_msg = Some((format!("已复制为「{name}」"), false));
            }
            if small_button(ui, "改名", editable).clicked() {
                state.rename_buf = config.active_profile.clone();
                state.renaming = true;
                state.just_started_rename = true;
                res.clear_capture = true;
            }
            let can_delete = editable && config.profiles.len() > 1;
            if small_danger_button(ui, "删除", can_delete).clicked() {
                match config.delete_active_profile() {
                    Ok(removed) => {
                        res.changed = true;
                        res.reset_counter = true;
                        res.clear_capture = true;
                        res.status_msg = Some((format!("已删除方案「{removed}」"), false));
                    }
                    Err(err) => {
                        res.status_msg = Some((err, true));
                    }
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("共 {} 套方案 · 自动保存", config.profiles.len()))
                    .size(11.5)
                    .color(C_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_button(ui, "导出 JSON", editable).clicked() {
                    res.clear_capture = true;
                    res.used_modal_dialog = true;
                    res.status_msg = Some(export_active_profile(config, true));
                }
                if small_button(ui, "导出 TOML", editable).clicked() {
                    res.clear_capture = true;
                    res.used_modal_dialog = true;
                    res.status_msg = Some(export_active_profile(config, false));
                }
                if small_button(ui, "导入", editable).clicked() {
                    res.clear_capture = true;
                    res.used_modal_dialog = true;
                    match import_profile_dialog(config) {
                        Ok(Some(name)) => {
                            res.changed = true;
                            res.reset_counter = true;
                            res.status_msg = Some((format!("已导入方案「{name}」"), false));
                        }
                        Ok(None) => {}
                        Err(err) => {
                            res.status_msg = Some((err, true));
                        }
                    }
                }
            });
        });
    });

    res
}

pub fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "profile".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn ensure_extension(mut path: PathBuf, ext: &str) -> PathBuf {
    let matches = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext));
    if !matches {
        path.set_extension(ext);
    }
    path
}

fn export_active_profile(config: &AppConfig, as_json: bool) -> (String, bool) {
    let profile = config.active();
    let (ext, filter_label) = if as_json {
        ("json", "JSON 方案 (*.json)")
    } else {
        ("toml", "TOML 方案 (*.toml)")
    };
    let default_file = format!("{}.{ext}", sanitize_filename(&profile.name));
    let Some(raw_path) = rfd::FileDialog::new()
        .set_title("导出方案预设")
        .set_file_name(&default_file)
        .add_filter(filter_label, &[ext])
        .save_file()
    else {
        return ("已取消导出".to_owned(), false);
    };

    let path = ensure_extension(raw_path, ext);
    match serialize_profile(profile, as_json)
        .and_then(|data| fs::write(&path, data).map_err(|e| format!("写入文件失败: {e}")))
    {
        Ok(()) => (
            format!(
                "已导出到 {}",
                path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("方案文件")
            ),
            false,
        ),
        Err(err) => (err, true),
    }
}

fn import_profile_dialog(config: &mut AppConfig) -> Result<Option<String>, String> {
    let Some(path) = rfd::FileDialog::new()
        .set_title("导入方案预设")
        .add_filter("方案文件 (*.toml, *.json)", &["toml", "json"])
        .pick_file()
    else {
        return Ok(None);
    };
    let raw = fs::read_to_string(&path).map_err(|e| format!("读取文件失败: {e}"))?;
    let ext = path.extension().and_then(|e| e.to_str());
    let profile = deserialize_profile(&raw, ext)?;
    let imported_name = config.import_profile(profile);
    Ok(Some(imported_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_filename_strips_windows_reserved_chars() {
        assert_eq!(sanitize_filename("MC:蹲起/催熟*"), "MC_蹲起_催熟_");
        assert_eq!(sanitize_filename("  ...  "), "profile");
        assert_eq!(sanitize_filename("FPS 连点"), "FPS 连点");
    }

    #[test]
    fn ensure_extension_normalizes_export_suffix() {
        assert_eq!(
            ensure_extension(PathBuf::from("test"), "json"),
            PathBuf::from("test.json")
        );
        assert_eq!(
            ensure_extension(PathBuf::from("test.toml"), "json"),
            PathBuf::from("test.json")
        );
        assert_eq!(
            ensure_extension(PathBuf::from("test.JSON"), "json"),
            PathBuf::from("test.JSON")
        );
    }
}
