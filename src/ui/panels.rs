use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Ui, Vec2};

use crate::config::{ClickMode, MouseButton, Profile, ScrollDirection, WorkMode};
use crate::ui::widgets::{
    card, chip, hint, int_slider_row, segmented, small_accent_button, small_button, speed_row,
    C_ACCENT, C_HOVER, C_MUTED, C_TEXT,
};
use crate::win32::keys::KeyBinding;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureTarget {
    ToggleHotkey,
    ModeHotkey,
    KeyboardKey,
}

const CLICK_PRESETS: &[(f64, &str)] = &[
    (50.0, "50"),
    (100.0, "100"),
    (250.0, "250"),
    (500.0, "500"),
    (1000.0, "1K"),
    (2000.0, "2K"),
];

const RATE_PRESETS: &[(f64, &str)] = &[
    (50.0, "50/s"),
    (100.0, "100/s"),
    (250.0, "250/s"),
    (500.0, "500/s"),
    (1000.0, "1K/s"),
];

pub fn render_mode_card(ui: &mut Ui, profile: &mut Profile, running: bool) -> bool {
    let mut changed = false;
    card(ui, "模式", |ui| {
        if segmented(
            ui,
            &mut profile.mode,
            &[
                (WorkMode::Click, WorkMode::Click.label()),
                (WorkMode::Scroll, WorkMode::Scroll.label()),
                (WorkMode::Keyboard, WorkMode::Keyboard.label()),
            ],
            !running,
        ) {
            changed = true;
        }
    });
    changed
}

pub fn render_settings_card(
    ui: &mut Ui,
    profile: &mut Profile,
    capturing: &mut Option<CaptureTarget>,
    running: bool,
) -> (bool, bool) {
    let mut changed = false;
    let mut reset_counter = false;

    match profile.mode {
        WorkMode::Click => {
            card(ui, "点击设置", |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("点击方式").size(13.0).color(C_TEXT));
                    ui.add_space(6.0);
                    if segmented(
                        ui,
                        &mut profile.click.click_mode,
                        &[
                            (ClickMode::Single, ClickMode::Single.label()),
                            (ClickMode::Hold, ClickMode::Hold.label()),
                        ],
                        !running,
                    ) {
                        changed = true;
                        reset_counter = true;
                    }
                });

                ui.add_space(8.0);
                match profile.click.click_mode {
                    ClickMode::Single => {
                        if speed_row(ui, "CPS", &mut profile.click.cps, CLICK_PRESETS, !running) {
                            changed = true;
                        }
                        ui.add_space(6.0);
                        if int_slider_row(
                            ui,
                            "按住",
                            " ms",
                            &mut profile.click.hold_ms,
                            0..=100,
                            !running,
                        ) {
                            changed = true;
                        }
                    }
                    ClickMode::Hold => {
                        if int_slider_row(
                            ui,
                            "长按",
                            " ms",
                            &mut profile.click.press_ms,
                            10..=2000,
                            !running,
                        ) {
                            changed = true;
                        }
                        ui.add_space(6.0);
                        if int_slider_row(
                            ui,
                            "松开",
                            " ms",
                            &mut profile.click.release_ms,
                            5..=500,
                            !running,
                        ) {
                            changed = true;
                        }
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("鼠标按键").size(13.0).color(C_TEXT));
                    ui.add_space(4.0);
                    chip(ui, profile.click.button.label(), 54.0);
                });
                ui.add_space(5.0);
                ui.add_enabled_ui(!running, |ui| {
                    ui.columns(MouseButton::ALL.len(), |cols| {
                        for (col, &btn_kind) in cols.iter_mut().zip(MouseButton::ALL.iter()) {
                            let selected = profile.click.button == btn_kind;
                            let (fill, fg) = if selected {
                                (C_ACCENT, Color32::WHITE)
                            } else {
                                (C_HOVER, C_TEXT)
                            };
                            let btn = egui::Button::new(
                                RichText::new(btn_kind.short_label()).size(11.5).color(fg),
                            )
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(5));
                            if col
                                .add_sized(Vec2::new(col.available_width(), 26.0), btn)
                                .clicked()
                                && !selected
                            {
                                profile.click.button = btn_kind;
                                changed = true;
                            }
                        }
                    });
                });

                hint(ui, "游戏/侧键无反应时可加大「按住」时长，或切换长按模式");
            });
        }
        WorkMode::Scroll => {
            card(ui, "滚轮设置", |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("方向").size(13.0).color(C_TEXT));
                    ui.add_space(6.0);
                    if segmented(
                        ui,
                        &mut profile.scroll.direction,
                        &[
                            (ScrollDirection::Up, ScrollDirection::Up.label()),
                            (ScrollDirection::Down, ScrollDirection::Down.label()),
                        ],
                        !running,
                    ) {
                        changed = true;
                    }
                });

                ui.add_space(8.0);
                if speed_row(ui, "SPS", &mut profile.scroll.sps, RATE_PRESETS, !running) {
                    changed = true;
                }

                ui.add_space(8.0);
                if int_slider_row(
                    ui,
                    "每次行数",
                    " 行",
                    &mut profile.scroll.lines_per_tick,
                    1..=20,
                    !running,
                ) {
                    changed = true;
                }

                hint(ui, "原生 Win32 SendInput 发送标准滚轮增量 (+上 / -下)");
            });
        }
        WorkMode::Keyboard => {
            card(ui, "键盘设置", |ui| {
                let key_text = if *capturing == Some(CaptureTarget::KeyboardKey) {
                    "请按任意键 (Esc 取消)...".to_owned()
                } else {
                    profile.keyboard.key.display_label()
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("按键").size(13.0).color(C_TEXT));
                    ui.add_space(4.0);
                    chip(ui, &key_text, 108.0);
                });

                ui.add_space(6.0);
                ui.add_enabled_ui(!running, |ui| {
                    ui.columns(3, |cols| {
                        let presets =
                            [(KeyBinding::space(), "空格"), (KeyBinding::enter(), "回车")];
                        for (idx, (preset, label)) in presets.into_iter().enumerate() {
                            let selected = profile.keyboard.key == preset;
                            let (fill, fg) = if selected {
                                (C_ACCENT, Color32::WHITE)
                            } else {
                                (C_HOVER, C_TEXT)
                            };
                            let btn = egui::Button::new(RichText::new(label).size(12.0).color(fg))
                                .fill(fill)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(5));
                            if cols[idx]
                                .add_sized(Vec2::new(cols[idx].available_width(), 26.0), btn)
                                .clicked()
                            {
                                profile.keyboard.key = preset;
                                *capturing = None;
                                changed = true;
                            }
                        }

                        let custom_btn =
                            egui::Button::new(RichText::new("自定义…").size(12.0).color(C_ACCENT))
                                .fill(C_HOVER)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(5));
                        if cols[2]
                            .add_sized(Vec2::new(cols[2].available_width(), 26.0), custom_btn)
                            .clicked()
                        {
                            *capturing = Some(CaptureTarget::KeyboardKey);
                        }
                    });
                });

                ui.add_space(8.0);
                if speed_row(ui, "KPS", &mut profile.keyboard.kps, RATE_PRESETS, !running) {
                    changed = true;
                }

                ui.add_space(8.0);
                ui.add_enabled_ui(!running, |ui| {
                    if ui
                        .checkbox(
                            &mut profile.keyboard.use_scancode,
                            RichText::new("扫描码模式 (游戏 / DirectInput 兼容)")
                                .size(13.0)
                                .color(C_TEXT),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });

                hint(ui, "默认保持勾选；极少数窗口收不到按键时可尝试取消");
            });
        }
    }

    (changed, reset_counter)
}

pub fn render_hotkey_card(
    ui: &mut Ui,
    profile: &mut Profile,
    capturing: &mut Option<CaptureTarget>,
    running: bool,
) -> bool {
    let mut changed = false;

    card(ui, "全局热键 (任意窗口生效)", |ui| {
        let toggle_label = if *capturing == Some(CaptureTarget::ToggleHotkey) {
            "请按任意键...".to_owned()
        } else {
            profile.hotkeys.toggle.display_label()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("开始 / 停止").size(13.0).color(C_TEXT));
            ui.add_space(6.0);
            chip(ui, &toggle_label, 96.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_accent_button(ui, "设置", !running).clicked() {
                    *capturing = Some(CaptureTarget::ToggleHotkey);
                }
            });
        });

        ui.add_space(6.0);
        let mode_label = if *capturing == Some(CaptureTarget::ModeHotkey) {
            "请按任意键...".to_owned()
        } else {
            profile.hotkeys.switch_mode.display_label()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("切换模式").size(13.0).color(C_TEXT));
            ui.add_space(19.0);
            chip(ui, &mode_label, 96.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_accent_button(ui, "设置", !running).clicked() {
                    *capturing = Some(CaptureTarget::ModeHotkey);
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("点「设置」后按任意键绑定，按 Esc 取消")
                    .size(11.5)
                    .color(C_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_button(ui, "恢复默认", !running).clicked() {
                    profile.hotkeys.toggle = KeyBinding::f6();
                    profile.hotkeys.switch_mode = KeyBinding::f7();
                    *capturing = None;
                    changed = true;
                }
            });
        });
    });

    changed
}
