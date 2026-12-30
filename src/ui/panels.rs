use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, Vec2};

use crate::config::{
    MouseButton, Profile, ScrollDirection, TriggerAction, WorkMode, MAX_PULSE_MS,
    MAX_REPEAT_HOLD_MS, MIN_PULSE_MS,
};
use crate::engine::pulse_rate_hz;
use crate::ui::widgets::{
    card, chip, hint, int_slider_row, segmented, small_accent_button, small_button,
    small_danger_button, speed_row, C_ACCENT, C_CHIP, C_HOVER, C_MUTED, C_RED, C_RED_BG, C_TEXT,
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

const PULSE_PRESETS: &[(u32, u32, &str)] = &[
    (60, 60, "60/60 蹲起"),
    (100, 100, "100/100"),
    (300, 60, "300/60 蓄力"),
    (500, 100, "500/100"),
];

pub fn render_mode_card(ui: &mut Ui, profile: &mut Profile, locked: bool) -> bool {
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
            !locked,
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
    locked: bool,
) -> (bool, bool) {
    let mut changed = false;
    let mut reset_counter = false;

    match profile.mode {
        WorkMode::Click => {
            card(ui, "点击设置", |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("触发方式").size(13.0).color(C_TEXT));
                    ui.add_space(6.0);
                    if segmented(
                        ui,
                        &mut profile.click.action,
                        &[
                            (TriggerAction::Repeat, TriggerAction::Repeat.click_label()),
                            (TriggerAction::Pulse, TriggerAction::Pulse.click_label()),
                            (TriggerAction::Hold, TriggerAction::Hold.click_label()),
                        ],
                        !locked,
                    ) {
                        changed = true;
                        reset_counter = true;
                    }
                });

                ui.add_space(8.0);
                match profile.click.action {
                    TriggerAction::Repeat => {
                        if speed_row(ui, "CPS", &mut profile.click.cps, CLICK_PRESETS, !locked) {
                            changed = true;
                        }
                        ui.add_space(6.0);
                        if int_slider_row(
                            ui,
                            "按住",
                            " ms",
                            &mut profile.click.hold_ms,
                            0..=MAX_REPEAT_HOLD_MS,
                            !locked,
                        ) {
                            changed = true;
                        }
                    }
                    TriggerAction::Pulse => {
                        if render_pulse_controls(
                            ui,
                            &mut profile.click.press_ms,
                            &mut profile.click.release_ms,
                            !locked,
                        ) {
                            changed = true;
                        }
                    }
                    TriggerAction::Hold => {
                        render_hold_notice(
                            ui,
                            "开启后持续按住当前鼠标按键不松手，再按热键或停止即松开。",
                            "适合 MC 挂机挖矿、右键持续放置 / 蓄力等场景（推荐用全局热键 F6 启停）。",
                        );
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("鼠标按键").size(13.0).color(C_TEXT));
                    ui.add_space(4.0);
                    chip(ui, profile.click.button.label(), 54.0);
                });
                ui.add_space(5.0);
                ui.add_enabled_ui(!locked, |ui| {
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

                match profile.click.action {
                    TriggerAction::Repeat => {
                        hint(
                            ui,
                            "游戏/侧键无反应时可适当加大「按住」时长，或切换脉冲模式",
                        );
                    }
                    TriggerAction::Pulse => {
                        hint(
                            ui,
                            "按住与松开时长各自独立控制；MC 20 TPS 连续动作建议 60/60 ms",
                        );
                    }
                    TriggerAction::Hold => {}
                }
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
                        !locked,
                    ) {
                        changed = true;
                    }
                });

                ui.add_space(8.0);
                if speed_row(ui, "SPS", &mut profile.scroll.sps, RATE_PRESETS, !locked) {
                    changed = true;
                }

                ui.add_space(8.0);
                if int_slider_row(
                    ui,
                    "每次行数",
                    " 行",
                    &mut profile.scroll.lines_per_tick,
                    1..=20,
                    !locked,
                ) {
                    changed = true;
                }

                hint(ui, "原生 Win32 SendInput 发送标准滚轮增量 (+上 / -下)");
            });
        }
        WorkMode::Keyboard => {
            card(ui, "键盘设置", |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("触发方式").size(13.0).color(C_TEXT));
                    ui.add_space(6.0);
                    if segmented(
                        ui,
                        &mut profile.keyboard.action,
                        &[
                            (
                                TriggerAction::Repeat,
                                TriggerAction::Repeat.keyboard_label(),
                            ),
                            (TriggerAction::Pulse, TriggerAction::Pulse.keyboard_label()),
                            (TriggerAction::Hold, TriggerAction::Hold.keyboard_label()),
                        ],
                        !locked,
                    ) {
                        changed = true;
                        reset_counter = true;
                    }
                });

                ui.add_space(7.0);
                let is_capturing_key = *capturing == Some(CaptureTarget::KeyboardKey);
                let key_text = if is_capturing_key {
                    "请按任意键 (Esc 取消)...".to_owned()
                } else {
                    profile.keyboard.key.display_label()
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("目标按键").size(13.0).color(C_TEXT));
                    ui.add_space(4.0);
                    chip(ui, &key_text, 96.0);
                });

                ui.add_space(5.0);
                ui.add_enabled_ui(!locked, |ui| {
                    ui.columns(4, |cols| {
                        let presets = [
                            (KeyBinding::space(), "空格"),
                            (KeyBinding::enter(), "回车"),
                            (KeyBinding::lshift(), "LShift"),
                        ];
                        for (idx, (preset, label)) in presets.into_iter().enumerate() {
                            let selected = !is_capturing_key && profile.keyboard.key == preset;
                            let (fill, fg) = if selected {
                                (C_ACCENT, Color32::WHITE)
                            } else {
                                (C_HOVER, C_TEXT)
                            };
                            let btn = egui::Button::new(RichText::new(label).size(11.5).color(fg))
                                .fill(fill)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(5));
                            if cols[idx]
                                .add_sized(Vec2::new(cols[idx].available_width(), 25.0), btn)
                                .clicked()
                            {
                                profile.keyboard.key = preset;
                                *capturing = None;
                                changed = true;
                            }
                        }

                        let (custom_label, custom_fill, custom_fg) = if is_capturing_key {
                            ("取消", C_RED_BG, C_RED)
                        } else {
                            ("自定义…", C_HOVER, C_ACCENT)
                        };
                        let custom_btn = egui::Button::new(
                            RichText::new(custom_label).size(11.5).color(custom_fg),
                        )
                        .fill(custom_fill)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(5));
                        if cols[3]
                            .add_sized(Vec2::new(cols[3].available_width(), 25.0), custom_btn)
                            .clicked()
                        {
                            *capturing = if is_capturing_key {
                                None
                            } else {
                                Some(CaptureTarget::KeyboardKey)
                            };
                        }
                    });
                });

                ui.add_space(8.0);
                match profile.keyboard.action {
                    TriggerAction::Repeat => {
                        if speed_row(ui, "KPS", &mut profile.keyboard.kps, RATE_PRESETS, !locked) {
                            changed = true;
                        }
                        ui.add_space(6.0);
                        if int_slider_row(
                            ui,
                            "按住",
                            " ms",
                            &mut profile.keyboard.hold_ms,
                            0..=MAX_REPEAT_HOLD_MS,
                            !locked,
                        ) {
                            changed = true;
                        }
                    }
                    TriggerAction::Pulse => {
                        if render_pulse_controls(
                            ui,
                            &mut profile.keyboard.press_ms,
                            &mut profile.keyboard.release_ms,
                            !locked,
                        ) {
                            changed = true;
                        }
                    }
                    TriggerAction::Hold => {
                        render_hold_notice(
                            ui,
                            "开启后持续按住目标按键不松手，再按热键或停止即松开。",
                            "适合自动奔跑（W）、持续潜行（LShift）等需要一直按住的按键。",
                        );
                    }
                }

                ui.add_space(7.0);
                ui.add_enabled_ui(!locked, |ui| {
                    if ui
                        .checkbox(
                            &mut profile.keyboard.use_scancode,
                            RichText::new("扫描码模式 (游戏 / DirectInput 兼容)")
                                .size(12.5)
                                .color(C_TEXT),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });
            });
        }
    }

    (changed, reset_counter)
}

fn render_pulse_controls(
    ui: &mut Ui,
    press_ms: &mut u32,
    release_ms: &mut u32,
    enabled: bool,
) -> bool {
    let mut changed = false;
    if int_slider_row(
        ui,
        "按下",
        " ms",
        press_ms,
        MIN_PULSE_MS..=MAX_PULSE_MS,
        enabled,
    ) {
        changed = true;
    }
    ui.add_space(5.0);
    if int_slider_row(
        ui,
        "松开",
        " ms",
        release_ms,
        MIN_PULSE_MS..=MAX_PULSE_MS,
        enabled,
    ) {
        changed = true;
    }
    ui.add_space(6.0);
    ui.add_enabled_ui(enabled, |ui| {
        ui.columns(PULSE_PRESETS.len(), |cols| {
            for (col, &(p, r, label)) in cols.iter_mut().zip(PULSE_PRESETS.iter()) {
                let selected = *press_ms == p && *release_ms == r;
                let (fill, fg) = if selected {
                    (C_ACCENT, Color32::WHITE)
                } else {
                    (C_HOVER, C_TEXT)
                };
                let btn = egui::Button::new(RichText::new(label).size(11.0).color(fg))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(5));
                if col
                    .add_sized(Vec2::new(col.available_width(), 24.0), btn)
                    .clicked()
                {
                    *press_ms = p;
                    *release_ms = r;
                    changed = true;
                }
            }
        });
    });

    ui.add_space(5.0);
    let total_ms = u64::from(*press_ms) + u64::from(*release_ms);
    let hz = pulse_rate_hz(*press_ms, *release_ms);
    ui.label(
        RichText::new(format!(
            "单次周期: {total_ms} ms · 等效速率 ≈ {hz:.1} 次/秒"
        ))
        .size(11.5)
        .color(C_ACCENT),
    );
    changed
}

fn render_hold_notice(ui: &mut Ui, primary: &str, tip: &str) {
    Frame::new()
        .fill(C_CHIP)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(primary).size(12.5).color(C_TEXT));
            ui.add_space(3.0);
            ui.label(RichText::new(tip).size(11.5).color(C_MUTED));
        });
}

pub fn render_hotkey_card(
    ui: &mut Ui,
    profile: &mut Profile,
    capturing: &mut Option<CaptureTarget>,
    locked: bool,
) -> bool {
    let mut changed = false;

    card(ui, "全局热键 (任意窗口生效)", |ui| {
        let cap_toggle = *capturing == Some(CaptureTarget::ToggleHotkey);
        let toggle_label = if cap_toggle {
            "请按任意键...".to_owned()
        } else {
            profile.hotkeys.toggle.display_label()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("开始 / 停止").size(13.0).color(C_TEXT));
            ui.add_space(6.0);
            chip(ui, &toggle_label, 96.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clicked = if cap_toggle {
                    small_danger_button(ui, "取消", !locked).clicked()
                } else {
                    small_accent_button(ui, "设置", !locked).clicked()
                };
                if clicked {
                    *capturing = if cap_toggle {
                        None
                    } else {
                        Some(CaptureTarget::ToggleHotkey)
                    };
                }
            });
        });

        ui.add_space(6.0);
        let cap_mode = *capturing == Some(CaptureTarget::ModeHotkey);
        let mode_label = if cap_mode {
            "请按任意键...".to_owned()
        } else {
            profile.hotkeys.switch_mode.display_label()
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("切换模式").size(13.0).color(C_TEXT));
            ui.add_space(19.0);
            chip(ui, &mode_label, 96.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clicked = if cap_mode {
                    small_danger_button(ui, "取消", !locked).clicked()
                } else {
                    small_accent_button(ui, "设置", !locked).clicked()
                };
                if clicked {
                    *capturing = if cap_mode {
                        None
                    } else {
                        Some(CaptureTarget::ModeHotkey)
                    };
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("点「设置」后按任意键绑定，按 Esc 或再点取消")
                    .size(11.5)
                    .color(C_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if small_button(ui, "恢复默认", !locked).clicked() {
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
