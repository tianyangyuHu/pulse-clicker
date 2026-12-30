pub mod panels;
pub mod profiles;
pub mod widgets;

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, RichText, Stroke, Vec2,
};

use crate::config::{AppConfig, ConfigStore, TriggerAction, WorkMode};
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

pub struct PulseClickerApp {
    store: ConfigStore,
    config: AppConfig,
    engine: Engine,
    hotkey_hook: Option<GlobalHotkeyHook>,
    single_instance: SingleInstanceGuard,
    profile_ui: ProfilePanelState,
    capturing: Option<CaptureTarget>,
    elevated: bool,
    applied_topmost: bool,
    dirty_since: Option<Instant>,
    toast: Option<(String, Instant)>,
}

impl PulseClickerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut store: ConfigStore,
        config: AppConfig,
        single_instance: SingleInstanceGuard,
    ) -> Self {
        configure_fonts_and_style(&cc.egui_ctx);

        let repaint_ctx = cc.egui_ctx.clone();
        let hook = GlobalHotkeyHook::start(Some(Arc::new(move || {
            repaint_ctx.request_repaint();
        })));
        let (hotkey_hook, mut init_toast) = match hook {
            Ok(h) => (Some(h), None),
            Err(err) => (None, Some((err, Instant::now()))),
        };

        let topmost = config.topmost;
        cc.egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::WindowLevel(if topmost {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));

        if !store.storage_mode().path().exists() {
            if let Err(err) = store.save(&config) {
                #[cfg(debug_assertions)]
                eprintln!(
                    "[pulse-clicker] init save failed ({:?}): {err}",
                    store.storage_mode()
                );
                init_toast = Some((err, Instant::now()));
            }
        }

        Self {
            store,
            config,
            engine: Engine::new(),
            hotkey_hook,
            single_instance,
            profile_ui: ProfilePanelState::default(),
            capturing: None,
            elevated: is_elevated(),
            applied_topmost: topmost,
            dirty_since: None,
            toast: init_toast,
        }
    }

    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn mark_dirty(&mut self) {
        self.dirty_since = Some(Instant::now());
    }

    fn save_now(&mut self) {
        self.dirty_since = None;
        if let Err(err) = self.store.save(&self.config) {
            self.set_toast(err);
        }
    }

    fn flush_debounced_save(&mut self) {
        if let Some(since) = self.dirty_since {
            if since.elapsed() >= Duration::from_millis(350) {
                self.save_now();
            }
        }
    }

    fn start_engine(&mut self) {
        if self.engine.is_running() {
            return;
        }
        self.capturing = None;
        self.profile_ui.renaming = false;
        let profile = self.config.active().clone();
        self.engine.start(&profile);
    }

    fn stop_engine(&mut self) {
        self.engine.stop();
    }

    fn toggle_engine(&mut self) {
        if self.engine.is_running() {
            self.stop_engine();
        } else {
            self.start_engine();
        }
    }

    fn cycle_mode(&mut self) {
        if self.engine.is_running() {
            return;
        }
        let next = self.config.active().mode.next();
        self.config.active_mut().mode = next;
        self.engine.reset_count();
        self.save_now();
    }

    fn process_hotkeys(&mut self) {
        let mut events = Vec::new();
        if let Some(hook) = &self.hotkey_hook {
            while let Some(ev) = hook.try_recv() {
                events.push(ev);
            }
        }

        for ev in events {
            if let Some(target) = self.capturing {
                self.capturing = None;
                if ev.vk == VK_ESCAPE {
                    self.set_toast("已取消按键捕获");
                    continue;
                }
                let binding = KeyBinding::from_hook(ev.vk, ev.scan, ev.extended);
                let label = binding.display_label();
                match target {
                    CaptureTarget::ToggleHotkey => {
                        self.config.active_mut().hotkeys.toggle = binding;
                        self.set_toast(format!("开始/停止热键已设为 {label}"));
                    }
                    CaptureTarget::ModeHotkey => {
                        self.config.active_mut().hotkeys.switch_mode = binding;
                        self.set_toast(format!("切换模式热键已设为 {label}"));
                    }
                    CaptureTarget::KeyboardKey => {
                        self.config.active_mut().keyboard.key = binding;
                        self.set_toast(format!("连发按键已设为 {label}"));
                    }
                }
                self.save_now();
                continue;
            }

            let hotkeys = &self.config.active().hotkeys;
            if hotkeys.toggle.matches_hotkey(ev.vk, ev.extended) {
                self.toggle_engine();
            } else if hotkeys.switch_mode.matches_hotkey(ev.vk, ev.extended) {
                self.cycle_mode();
            }
        }
    }

    fn request_admin_restart(&mut self, ctx: &egui::Context) {
        self.stop_engine();
        self.save_now();
        self.single_instance.release();
        match restart_as_admin() {
            Ok(()) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                self.single_instance.reacquire();
                self.set_toast(err);
            }
        }
    }

    fn counter_text(&self) -> String {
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

    fn status_pill(&self) -> (&'static str, Color32, Color32) {
        if !self.engine.is_running() {
            return ("已停止", C_RED_BG, C_RED);
        }
        let text = match (self.engine.active_mode(), self.engine.active_action()) {
            (WorkMode::Scroll, _) => "滚轮中",
            (_, TriggerAction::Hold) => "按住中",
            (_, TriggerAction::Pulse) => "脉冲中",
            (WorkMode::Keyboard, TriggerAction::Repeat) => "连按中",
            (WorkMode::Click, TriggerAction::Repeat) => "连点中",
        };
        (text, C_GREEN_BG, C_GREEN)
    }
}

impl Drop for PulseClickerApp {
    fn drop(&mut self) {
        self.engine.stop();
        if self.dirty_since.is_some() {
            let _ = self.store.save(&self.config);
        }
    }
}

impl eframe::App for PulseClickerApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.stop_engine();
        self.save_now();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_hotkeys();
        self.flush_debounced_save();

        if self.engine.is_running() {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if self.dirty_since.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        if let Some((_, ts)) = &self.toast {
            if ts.elapsed() > Duration::from_secs(4) {
                self.toast = None;
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            self.stop_engine();
            self.save_now();
        }

        let running = self.engine.is_running();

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
                    if ui
                        .checkbox(
                            &mut self.config.topmost,
                            RichText::new("窗口置顶").size(12.5).color(C_TEXT),
                        )
                        .changed()
                    {
                        self.mark_dirty();
                    }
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
                        if let Some((msg, _)) = &self.toast {
                            ui.label(RichText::new(msg).size(11.5).color(C_ACCENT));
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
                    .fill(if running {
                        Color32::from_rgb(0x94, 0xd3, 0xa8)
                    } else {
                        C_GREEN
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(8));
                    let start_w = cols[0].available_width();
                    if cols[0]
                        .add_enabled_ui(!running, |ui| {
                            ui.add_sized(Vec2::new(start_w, 42.0), start_btn)
                        })
                        .inner
                        .clicked()
                    {
                        self.start_engine();
                    }

                    let stop_btn = egui::Button::new(
                        RichText::new("⏹  停 止")
                            .size(15.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(if running {
                        C_RED
                    } else {
                        Color32::from_rgb(0xf4, 0xa5, 0xa5)
                    })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(8));
                    let stop_w = cols[1].available_width();
                    if cols[1]
                        .add_enabled_ui(running, |ui| {
                            ui.add_sized(Vec2::new(stop_w, 42.0), stop_btn)
                        })
                        .inner
                        .clicked()
                    {
                        self.stop_engine();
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
                        badge(ui, pill_text, pill_bg, pill_fg);

                        if self.elevated {
                            badge(ui, "管理员", C_GREEN_BG, C_GREEN);
                        } else if small_accent_button(ui, "以管理员重启", !running)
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

                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let prof_res = render_profiles_card(
                            ui,
                            &mut self.config,
                            &mut self.profile_ui,
                            running,
                        );
                        if prof_res.changed {
                            self.save_now();
                        }
                        if prof_res.reset_counter {
                            self.engine.reset_count();
                        }
                        if let Some(msg) = prof_res.status_msg {
                            self.set_toast(msg);
                        }

                        if render_mode_card(ui, self.config.active_mut(), running) {
                            self.engine.reset_count();
                            self.mark_dirty();
                        }

                        let (settings_changed, reset_counter) = render_settings_card(
                            ui,
                            self.config.active_mut(),
                            &mut self.capturing,
                            running,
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
                            running,
                        ) {
                            self.save_now();
                        }
                    });
            });
    }
}

fn configure_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let font_candidates = [
        r"C:\Windows\Fonts\msyh.ttc",
        r"C:\Windows\Fonts\msyh.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
    ];
    for path in font_candidates {
        if let Ok(bytes) = fs::read(path) {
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
