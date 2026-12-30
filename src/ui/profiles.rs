use std::fs;

use eframe::egui::{self, RichText, Ui};

use crate::config::{deserialize_profile, serialize_profile, AppConfig};
use crate::ui::widgets::{
    card, small_accent_button, small_button, small_danger_button, C_MUTED, C_TEXT,
};

#[derive(Default)]
pub struct ProfilePanelState {
    pub renaming: bool,
    pub rename_buf: String,
}

pub struct ProfileActionResult {
    pub changed: bool,
    pub reset_counter: bool,
    pub status_msg: Option<String>,
}

pub fn render_profiles_card(
    ui: &mut Ui,
    config: &mut AppConfig,
    state: &mut ProfilePanelState,
    running: bool,
) -> ProfileActionResult {
    let mut res = ProfileActionResult {
        changed: false,
        reset_counter: false,
        status_msg: None,
    };
    let editable = !running;

    card(ui, "方案预设 (Profiles)", |ui| {
        if state.renaming && editable {
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut state.rename_buf)
                    .desired_width((ui.available_width() - 108.0).max(120.0))
                    .hint_text("输入新方案名");
                let resp = ui.add(edit);
                let enter_pressed =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if small_accent_button(ui, "确定", true).clicked() || enter_pressed {
                    match config.rename_active_profile(&state.rename_buf) {
                        Ok(name) => {
                            state.renaming = false;
                            res.changed = true;
                            res.status_msg = Some(format!("已重命名为「{name}」"));
                        }
                        Err(err) => {
                            res.status_msg = Some(err);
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

        if running {
            state.renaming = false;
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
                    res.status_msg = Some(format!("已切换方案「{selected}」"));
                }
            });

            if small_accent_button(ui, "新建", editable).clicked() {
                let name = config.create_profile("新方案", false);
                res.changed = true;
                res.reset_counter = true;
                res.status_msg = Some(format!("已新建方案「{name}」"));
            }
            if small_button(ui, "复制", editable).clicked() {
                let base = format!("{} 副本", config.active_profile);
                let name = config.create_profile(&base, true);
                res.changed = true;
                res.reset_counter = true;
                res.status_msg = Some(format!("已复制为「{name}」"));
            }
            if small_button(ui, "改名", editable).clicked() {
                state.rename_buf = config.active_profile.clone();
                state.renaming = true;
            }
            let can_delete = editable && config.profiles.len() > 1;
            if small_danger_button(ui, "删除", can_delete).clicked() {
                match config.delete_active_profile() {
                    Ok(removed) => {
                        res.changed = true;
                        res.reset_counter = true;
                        res.status_msg = Some(format!("已删除方案「{removed}」"));
                    }
                    Err(err) => {
                        res.status_msg = Some(err);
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
                if small_button(ui, "导出", editable).clicked() {
                    res.status_msg = Some(export_active_profile(config));
                }
                if small_button(ui, "导入", editable).clicked() {
                    match import_profile_dialog(config) {
                        Ok(Some(name)) => {
                            res.changed = true;
                            res.reset_counter = true;
                            res.status_msg = Some(format!("已导入方案「{name}」"));
                        }
                        Ok(None) => {}
                        Err(err) => {
                            res.status_msg = Some(err);
                        }
                    }
                }
            });
        });
    });

    res
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "profile".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn export_active_profile(config: &AppConfig) -> String {
    let profile = config.active();
    let default_file = format!("{}.toml", sanitize_filename(&profile.name));
    let Some(path) = rfd::FileDialog::new()
        .set_title("导出方案预设")
        .set_file_name(&default_file)
        .add_filter("TOML 方案 (*.toml)", &["toml"])
        .add_filter("JSON 方案 (*.json)", &["json"])
        .save_file()
    else {
        return "已取消导出".to_owned();
    };

    let as_json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    match serialize_profile(profile, as_json)
        .and_then(|data| fs::write(&path, data).map_err(|e| format!("写入文件失败: {e}")))
    {
        Ok(()) => format!(
            "已导出到 {}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("方案文件")
        ),
        Err(err) => err,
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
