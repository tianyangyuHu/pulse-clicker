pub mod panels;
pub mod profiles;
pub mod widgets;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame, Margin, RichText,
    Stroke, Vec2,
};

use crate::config::{AppConfig, ConfigStore, LoadReport, TriggerAction, WorkMode};
use crate::engine::Engine;
use crate::ui::panels::{
    render_hotkey_card, render_mode_card, render_settings_card, CaptureTarget,
};
use crate::ui::profiles::{render_profiles_card, ProfilePanelState};
use crate::ui::widgets::{
    badge, small_accent_button, C_ACCENT, C_AMBER, C_AMBER_BG, C_BG, C_GREEN, C_GREEN_BG, C_MUTED,
    C_RED, C_RED_BG, C_TEXT,
};
use crate::win32::hotkey::GlobalHotkeyHook;
use crate::win32::keys::{KeyBinding, VK_ESCAPE};
use crate::win32::{is_elevated, restart_as_admin, SingleInstanceGuard};

const TOAST_TTL: Duration = Duration::from_secs(4);
const UI_CLICK_START_DELAY: Duration = Duration::from_millis(1500);

struct Toast {
    short_text: String,
    full_text: String,
    is_error: bool,
    created: Instant,
}

impl Toast {
    fn new(msg: impl Into<String>, is_error: bool) -> Self {
        let full_text = msg.into();
        let single_line = full_text.split_whitespace().collect::<Vec<_>>().join(" ");
        let short_text = truncate_chars(&single_line, 28);
        Self {
            short_text,
            full_text,
            is_error,
            created: Instant::now(),
        }
    }

    fn remaining(&self) -> Option<Duration> {
        TOAST_TTL.checked_sub(self.created.elapsed())
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

pub struct PulseClickerApp {
    store: ConfigStore,
    config: AppConfig,
    engine: Engine,
    hotkey_hook: Option<GlobalHotkeyHook>,
    single_instance: SingleInstanceGuard,
    profile_ui: ProfilePanelState,
    capturing: Option<CaptureTarget>,
    pending_start_until: Option<Instant>,
    elevated: bool,
    applied_topmost: bool,
    dirty_since: Option<Instant>,
    skip_exit_save: bool,
    toast: Option<Toast>,
}

impl PulseClickerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut store: ConfigStore,
        load_report: LoadReport,
        single_instance: SingleInstanceGuard,
    ) -> Self {
        configure_fonts_and_style(&cc.egui_ctx);

        let config = load_report.config;
        let toggle_vk = config.active().hotkeys.toggle.vk;
        let mode_vk = config.active().hotkeys.switch_mode.vk;

        let repaint_ctx = cc.egui_ctx.clone();
        let hook = GlobalHotkeyHook::start(
            toggle_vk,
            mode_vk,
            Some(Arc::new(move || {
                repaint_ctx.request_repaint();
            })),
        );
        let (hotkey_hook, mut init_toast) = match hook {
            Ok(h) => (Some(h), None),
            Err(err) => (None, Some(Toast::new(err, true))),
        };

        if let Some(warn) = load_report.warning {
            init_toast = Some(Toast::new(warn, true));
        } else if !store.storage_mode().path().exists() {
            match store.save(&config) {
                Ok(outcome) if outcome.fell_back_to_portable => {
                    init_toast = Some(Toast::new("AppData 不可写，已切换为同目录便携模式", false));
                }
                Ok(_) => {}
                Err(err) => {
                    #[cfg(debug_assertions)]
                    eprintln!(
                        "[pulse-clicker] init save failed ({:?}): {err}",
                        store.storage_mode()
                    );
                    init_toast = Some(Toast::new(err, true));
                }
            }
        }

        let topmost = config.topmost;
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::WindowLevel(if topmost {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));

        Self {
            store,
            config,
            engine: Engine::new(),
            hotkey_hook,
            single_instance,
            profile_ui: ProfilePanelState::default(),
            capturing: None,
            pending_start_until: None,
            elevated: is_elevated(),
            applied_topmost: topmost,
            dirty_since: None,
            skip_exit_save: false,
            toast: init_toast,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(Toast::new(msg, is_error));
    }

    fn mark_dirty(&mut self) {
        self.dirty_since = Some(Instant::now());
    }

    fn sync_hotkey_filter(&self) {
        if let Some(hook) = &self.hotkey_hook {
            let hk = &self.config.active().hotkeys;
            hook.set_filter(hk.toggle.vk, hk.switch_mode.vk, self.capturing.is_some());
        }
    }

    fn save_now(&mut self) {
        self.dirty_since = None;
        match self.store.save(&self.config) {
            Ok(outcome) if outcome.fell_back_to_portable => {
                self.set_toast("AppData 不可写，已自动切换为同目录便携模式", false);
            }
            Ok(_) => {}
            Err(err) => {
                self.set_toast(err, true);
            }
        }
    }

    fn flush_debounced_save(&mut self) {
        if let Some(since) = self.dirty_since {
            if since.elapsed() >= Duration::from_millis(350) {
                self.save_now();
            }
        }
    }

    fn is_busy(&self) -> bool {
        self.engine.is_running() || self.pending_start_until.is_some()
    }

    fn start_engine_now(&mut self) {
        if self.engine.is_running() {
            return;
        }
        self.pending_start_until = None;
        self.capturing = None;
        self.profile_ui.renaming = false;
        self.profile_ui.just_started_rename = false;
        self.sync_hotkey_filter();
        let profile = self.config.active().clone();
        self.engine.start(&profile);
    }

    fn start_from_ui_button(&mut self) {
        if self.is_busy() {
            return;
        }
        self.capturing = None;
        self.profile_ui.renaming = false;
        self.sync_hotkey_filter();
        // Give the user 1.5s to move the pointer off PulseClicker before injecting mouse clicks,
        // preventing accidental self-clicking or trapping Hold-mode mouse capture on our own window.
        if self.config.active().mode == WorkMode::Click {
            self.pending_start_until = Some(Instant::now() + UI_CLICK_START_DELAY);
            self.set_toast("请在 1.5 秒内将鼠标移至目标窗口（用 F6 可即时启停）", false);
        } else {
            self.start_engine_now();
        }
    }

    fn stop_all(&mut self) {
        if self.pending_start_until.take().is_some() {
            self.set_toast("已取消启动倒计时", false);
        }
        self.engine.stop();
    }

    fn toggle_from_hotkey(&mut self) {
        if self.is_busy() {
            self.stop_all();
        } else {
            self.start_engine_now();
        }
    }

    fn cycle_mode(&mut self) {
        if self.is_busy() {
            return;
        }
        let next = self.config.active().mode.next();
        self.config.active_mut().mode = next;
        self.engine.reset_count();
        self.save_now();
    }

    fn process_hotkeys(&mut self, ctx: &egui::Context) {
        let mut events = Vec::new();
        if let Some(hook) = &self.hotkey_hook {
            while let Some(ev) = hook.try_recv() {
                events.push(ev);
            }
        }
        if events.is_empty() {
            return;
        }

        let typing_in_ui = !self.is_busy()
            && self.capturing.is_none()
            && (self.profile_ui.renaming || ctx.wants_keyboard_input());

        for ev in events {
            if let Some(target) = self.capturing {
                self.capturing = None;
                if ev.vk == VK_ESCAPE {
                    self.set_toast("已取消按键捕获", false);
                    self.sync_hotkey_filter();
                    continue;
                }
                let binding = KeyBinding::from_hook(ev.vk, ev.scan, ev.extended);
                let label = binding.display_label();
                match target {
                    CaptureTarget::ToggleHotkey => {
                        let hk = &mut self.config.active_mut().hotkeys;
                        if hk.switch_mode.matches_hotkey(binding.vk, binding.extended) {
                            let prev_toggle = hk.toggle.clone();
                            hk.toggle = binding;
                            hk.switch_mode = prev_toggle;
                            self.set_toast(
                                format!("热键冲突，已与切换模式互换（开始/停止: {label}）"),
                                false,
                            );
                        } else {
                            hk.toggle = binding;
                            self.set_toast(format!("开始/停止热键已设为 {label}"), false);
                        }
                    }
                    CaptureTarget::ModeHotkey => {
                        let hk = &mut self.config.active_mut().hotkeys;
                        if hk.toggle.matches_hotkey(binding.vk, binding.extended) {
                            let prev_mode = hk.switch_mode.clone();
                            hk.switch_mode = binding;
                            hk.toggle = prev_mode;
                            self.set_toast(
                                format!("热键冲突，已与开始/停止互换（切换模式: {label}）"),
                                false,
                            );
                        } else {
                            hk.switch_mode = binding;
                            self.set_toast(format!("切换模式热键已设为 {label}"), false);
                        }
                    }
                    CaptureTarget::KeyboardKey => {
                        self.config.active_mut().keyboard.key = binding;
                        self.set_toast(format!("连发按键已设为 {label}"), false);
                    }
                }
                self.sync_hotkey_filter();
                self.save_now();
                continue;
            }

            if typing_in_ui {
                continue;
            }

            let hotkeys = &self.config.active().hotkeys;
            if hotkeys.toggle.matches_hotkey(ev.vk, ev.extended) {
                self.toggle_from_hotkey();
            } else if hotkeys.switch_mode.matches_hotkey(ev.vk, ev.extended) {
                self.cycle_mode();
            }
        }
    }

    fn request_admin_restart(&mut self, ctx: &egui::Context) {
        self.stop_all();
        if self.dirty_since.is_some() {
            self.save_now();
        }
        self.single_instance.release();
        match restart_as_admin() {
            Ok(()) => {
                // Prevent old process from racing with the newly elevated instance on config.toml.
                self.skip_exit_save = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                if !self.single_instance.reacquire() {
                    self.set_toast("已有其他实例正在运行", true);
                } else {
                    self.set_toast(err, true);
                }
            }
        }
    }

    fn counter_text(&self) -> String {
        if let Some(until) = self.pending_start_until {
            let secs = until
                .checked_duration_since(Instant::now())
                .map_or(0.0, |d| d.as_secs_f64());
            return format!("即将开始: {secs:.1} 秒（请移至目标窗口）");
        }
        let mode = if self.engine.is_running() {
            self.engine.active_mode()
        } else {
            self.config.active().mode
        };
        let action = if self.engine.is_running() {
            self.engine.active_action()
        } else {
            match mode {
                WorkMode::Click => self.config.active().click.action,
                WorkMode::Keyboard => self.config.active().keyboard.action,
                WorkMode::Scroll => TriggerAction::Repeat,
            }
        };
        match (mode, action) {
            (WorkMode::Click | WorkMode::Keyboard, TriggerAction::Hold) => {
                if self.engine.is_running() {
                    format!("持续按住: {:.1} 秒", self.engine.elapsed_secs())
                } else {
                    "持续按住: 待机".to_owned()
                }
            }
            (WorkMode::Click | WorkMode::Keyboard, TriggerAction::Pulse) => {
                format!("脉冲次数: {}", self.engine.count())
            }
            (WorkMode::Scroll, _) => format!("滚动次数: {}", self.engine.count()),
            (WorkMode::Keyboard, TriggerAction::Repeat) => {
                format!("按键次数: {}", self.engine.count())
            }
            (WorkMode::Click, TriggerAction::Repeat) => {
                format!("点击次数: {}", self.engine.count())
            }
        }
    }

    fn status_pill(&self) -> (String, Color32, Color32) {
        if let Some(until) = self.pending_start_until {
            let secs = until
                .checked_duration_since(Instant::now())
                .map_or(0.0, |d| d.as_secs_f64());
            return (format!("准备 {secs:.1}s"), C_AMBER_BG, C_AMBER);
        }
        if !self.engine.is_running() {
            return ("已停止".to_owned(), C_RED_BG, C_RED);
        }
        let text = match (self.engine.active_mode(), self.engine.active_action()) {
            (WorkMode::Scroll, _) => "滚轮中",
            (_, TriggerAction::Hold) => "按住中",
            (_, TriggerAction::Pulse) => "脉冲中",
            (WorkMode::Keyboard, TriggerAction::Repeat) => "连按中",
            (WorkMode::Click, TriggerAction::Repeat) => "连点中",
        };
        (text.to_owned(), C_GREEN_BG, C_GREEN)
    }
}

impl Drop for PulseClickerApp {
    fn drop(&mut self) {
        self.engine.stop();
        if !self.skip_exit_save && self.dirty_since.is_some() {
            let _ = self.store.save(&self.config);
        }
    }
}

impl eframe::App for PulseClickerApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_all();
        if !self.skip_exit_save && self.dirty_since.is_some() {
            self.save_now();
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_hotkeys(ctx);
        self.flush_debounced_save();

        // Advance UI button start countdown if active.
        if let Some(until) = self.pending_start_until {
            if Instant::now() >= until {
                self.start_engine_now();
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }

        if self.engine.is_running() {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if self.dirty_since.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        if let Some(toast) = &self.toast {
            if let Some(rem) = toast.remaining() {
                ctx.request_repaint_after(rem);
            } else {
                self.toast = None;
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            self.stop_all();
            if !self.skip_exit_save && self.dirty_since.is_some() {
                self.save_now();
            }
        }

        let locked = self.is_busy();

        // Bottom fixed action bar
        egui::TopBottomPanel::bottom("action_bar")
            .frame(
                egui::Frame::new()
                    .fill(C_BG)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!locked, |ui| {
                        if ui
                            .checkbox(
                                &mut self.config.topmost,
                                RichText::new("窗口置顶").size(12.5).color(C_TEXT),
                            )
                            .changed()
                        {
                            self.mark_dirty();
                        }
                    });
                    if self.config.topmost != self.applied_topmost {
                        self.applied_topmost = self.config.topmost;
                        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                            if self.config.topmost {
                                egui::WindowLevel::AlwaysOnTop
                            } else {
                                egui::WindowLevel::Normal
                            },
                        ));
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(toast) = &self.toast {
                            let color = if toast.is_error { C_RED } else { C_ACCENT };
                            ui.label(RichText::new(&toast.short_text).size(11.5).color(color))
                                .on_hover_text(&toast.full_text);
                        } else {
                            let storage = self.store.storage_mode().label();
                            ui.label(
                                RichText::new(format!("存储: {storage}"))
                                    .size(11.5)
                                    .color(C_MUTED),
                            )
                            .on_hover_text(self.store.storage_mode().path().display().to_string());
                        }
                    });
                });

                ui.add_space(8.0);
                ui.columns(2, |cols| {
                    let start_btn = egui::Button::new(
                        RichText::new("▶  开 始")
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(if locked {
                        Color32::from_rgb(0x94, 0xd3, 0xa8)
                    } else {
                        C_GREEN
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(8));
                    let start_w = cols[0].available_width();
                    if cols[0]
                        .add_enabled_ui(!locked, |ui| {
                            ui.add_sized(Vec2::new(start_w, 42.0), start_btn)
                        })
                        .inner
                        .clicked()
                    {
                        self.start_from_ui_button();
                    }

                    let stop_label = if self.pending_start_until.is_some() {
                        "✕  取 消"
                    } else {
                        "⏹  停 止"
                    };
                    let stop_btn = egui::Button::new(
                        RichText::new(stop_label)
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(if locked {
                        C_RED
                    } else {
                        Color32::from_rgb(0xf4, 0xa5, 0xa5)
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(8));
                    let stop_w = cols[1].available_width();
                    if cols[1]
                        .add_enabled_ui(locked, |ui| {
                            ui.add_sized(Vec2::new(stop_w, 42.0), stop_btn)
                        })
                        .inner
                        .clicked()
                    {
                        self.stop_all();
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(C_BG).inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 4,
            }))
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.label(RichText::new("●").size(16.0).color(C_ACCENT));
                    ui.label(
                        RichText::new("PulseClicker")
                            .size(18.0)
                            .strong()
                            .color(C_TEXT),
                    );
                    ui.label(RichText::new("连点器").size(13.0).color(C_MUTED));

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (pill_text, pill_bg, pill_fg) = self.status_pill();
                        badge(ui, &pill_text, pill_bg, pill_fg);

                        if self.elevated {
                            badge(ui, "管理员", C_GREEN_BG, C_GREEN);
                        } else if small_accent_button(ui, "以管理员重启", !locked)
                            .on_hover_text("部分以管理员权限运行的游戏需要提权后才能接收输入")
                            .clicked()
                        {
                            self.request_admin_restart(ctx);
                        }
                    });
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(self.counter_text()).size(13.0).color(C_MUTED));
                    if !self.elevated {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            badge(ui, "普通权限", C_AMBER_BG, C_AMBER);
                        });
                    }
                });

                if self.engine.is_running() && self.engine.is_uipi_blocked() && !self.elevated {
                    ui.add_space(6.0);
                    Frame::new()
                        .fill(C_RED_BG)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(
                                    "⚠ 输入被当前管理员窗口拦截，请停止后点击「以管理员重启」",
                                )
                                .size(11.5)
                                .color(C_RED),
                            );
                        });
                }

                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let prev_capturing = self.capturing;

                        let prof_res = render_profiles_card(
                            ui,
                            &mut self.config,
                            &mut self.profile_ui,
                            locked,
                        );
                        if prof_res.clear_capture {
                            self.capturing = None;
                        }
                        if prof_res.used_modal_dialog {
                            if let Some(hook) = &self.hotkey_hook {
                                hook.drain();
                            }
                        }
                        if prof_res.changed {
                            self.sync_hotkey_filter();
                            self.save_now();
                        }
                        if prof_res.reset_counter {
                            self.engine.reset_count();
                        }
                        if let Some((msg, is_err)) = prof_res.status_msg {
                            self.set_toast(msg, is_err);
                        }

                        if render_mode_card(ui, self.config.active_mut(), locked) {
                            self.capturing = None;
                            self.engine.reset_count();
                            self.mark_dirty();
                        }

                        let (settings_changed, reset_counter) = render_settings_card(
                            ui,
                            self.config.active_mut(),
                            &mut self.capturing,
                            locked,
                        );
                        if settings_changed {
                            self.mark_dirty();
                        }
                        if reset_counter {
                            self.engine.reset_count();
                        }

                        if render_hotkey_card(
                            ui,
                            self.config.active_mut(),
                            &mut self.capturing,
                            locked,
                        ) {
                            self.sync_hotkey_filter();
                            self.save_now();
                        }

                        if self.capturing != prev_capturing {
                            self.sync_hotkey_filter();
                        }
                    });
            });
    }
}

fn configure_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let fonts_dir = windir.join("Fonts");
    let font_candidates = [
        "msyh.ttc",
        "msyh.ttf",
        "simhei.ttf",
        "simsun.ttc",
        "Deng.ttf",
    ];
    for name in font_candidates {
        if let Ok(bytes) = fs::read(fonts_dir.join(name)) {
            fonts
                .font_data
                .insert("cjk".to_owned(), Arc::new(FontData::from_owned(bytes)));
            if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
                family.insert(0, "cjk".to_owned());
            }
            if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
                family.insert(0, "cjk".to_owned());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = C_BG;
    visuals.window_fill = C_BG;
    visuals.selection.bg_fill = C_ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(0xe6, 0xea, 0xf3);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    ctx.set_visuals(visuals);
}
