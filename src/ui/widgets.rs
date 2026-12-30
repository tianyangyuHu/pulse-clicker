use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui, Vec2};

pub const C_BG: Color32 = Color32::from_rgb(0xee, 0xf1, 0xf6);
pub const C_CARD: Color32 = Color32::WHITE;
pub const C_BORDER: Color32 = Color32::from_rgb(0xdf, 0xe4, 0xee);
pub const C_TEXT: Color32 = Color32::from_rgb(0x20, 0x29, 0x3a);
pub const C_MUTED: Color32 = Color32::from_rgb(0x7c, 0x88, 0x99);
pub const C_ACCENT: Color32 = Color32::from_rgb(0x4f, 0x6e, 0xf7);
pub const C_CHIP: Color32 = Color32::from_rgb(0xee, 0xf2, 0xff);
pub const C_HOVER: Color32 = Color32::from_rgb(0xf0, 0xf3, 0xfa);
pub const C_GREEN: Color32 = Color32::from_rgb(0x16, 0xa3, 0x4a);
pub const C_GREEN_BG: Color32 = Color32::from_rgb(0xe8, 0xf8, 0xee);
pub const C_RED: Color32 = Color32::from_rgb(0xef, 0x44, 0x44);
pub const C_RED_BG: Color32 = Color32::from_rgb(0xfd, 0xec, 0xed);
pub const C_AMBER: Color32 = Color32::from_rgb(0xb4, 0x53, 0x09);
pub const C_AMBER_BG: Color32 = Color32::from_rgb(0xfe, 0xf3, 0xc7);

pub fn card(ui: &mut Ui, title: &str, add_contents: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(C_CARD)
        .stroke(Stroke::new(1.0_f32, C_BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(11.5).color(C_MUTED));
            ui.add_space(5.0);
            add_contents(ui);
        });
    ui.add_space(6.0);
}

pub fn badge(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.0).strong().color(fg));
        });
}

pub fn chip(ui: &mut Ui, text: &str, min_width: f32) {
    let btn = egui::Button::new(RichText::new(text).size(12.5).strong().color(C_ACCENT))
        .fill(C_CHIP)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .sense(egui::Sense::hover())
        .min_size(Vec2::new(min_width, 24.0));
    ui.add(btn);
}

pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    options: &[(T, &str)],
    enabled: bool,
) -> bool {
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for &(value, label) in options {
                let selected = *current == value;
                let (fill, fg) = if selected {
                    (C_ACCENT, Color32::WHITE)
                } else {
                    (C_HOVER, C_TEXT)
                };
                let btn = egui::Button::new(RichText::new(label).size(13.0).color(fg))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(6));
                if ui.add_sized(Vec2::new(64.0, 28.0), btn).clicked() && !selected {
                    *current = value;
                    changed = true;
                }
            }
        });
    });
    changed
}

pub fn small_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    small_colored_button(ui, text, C_HOVER, C_TEXT, enabled)
}

pub fn small_accent_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    small_colored_button(ui, text, C_CHIP, C_ACCENT, enabled)
}

pub fn small_danger_button(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    small_colored_button(ui, text, C_RED_BG, C_RED, enabled)
}

fn small_colored_button(
    ui: &mut Ui,
    text: &str,
    fill: Color32,
    fg: Color32,
    enabled: bool,
) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).size(12.0).color(fg))
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(0.0, 24.0));
    ui.add_enabled(enabled, btn)
}

pub fn speed_row(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    presets: &[(f64, &str)],
    enabled: bool,
) -> bool {
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(13.0).color(C_TEXT));
            let dv = egui::DragValue::new(value)
                .range(1.0..=2000.0)
                .speed(1.0)
                .fixed_decimals(1);
            if ui.add_sized([64.0, 24.0], dv).changed() {
                changed = true;
            }
            let slider_width = (ui.available_width() - 4.0).max(80.0);
            ui.spacing_mut().slider_width = slider_width;
            if ui
                .add(egui::Slider::new(value, 1.0..=2000.0).show_value(false))
                .changed()
            {
                changed = true;
            }
        });
        ui.add_space(5.0);
        ui.columns(presets.len(), |cols| {
            for (col, &(preset_val, preset_label)) in cols.iter_mut().zip(presets.iter()) {
                let is_active = (*value - preset_val).abs() < 0.05;
                let (fill, fg) = if is_active {
                    (C_ACCENT, Color32::WHITE)
                } else {
                    (C_HOVER, C_TEXT)
                };
                let btn = egui::Button::new(RichText::new(preset_label).size(11.5).color(fg))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(5));
                if col
                    .add_sized(Vec2::new(col.available_width(), 24.0), btn)
                    .clicked()
                {
                    *value = preset_val;
                    changed = true;
                }
            }
        });
    });
    changed
}

pub fn int_slider_row(
    ui: &mut Ui,
    label: &str,
    suffix: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    enabled: bool,
) -> bool {
    let mut changed = false;
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(13.0).color(C_TEXT));
            let dv = egui::DragValue::new(value)
                .range(range.clone())
                .speed(1.0)
                .suffix(suffix);
            if ui.add_sized([68.0, 24.0], dv).changed() {
                changed = true;
            }
            let slider_width = (ui.available_width() - 4.0).max(80.0);
            ui.spacing_mut().slider_width = slider_width;
            if ui
                .add(egui::Slider::new(value, range).show_value(false))
                .changed()
            {
                changed = true;
            }
        });
    });
    changed
}

pub fn hint(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).size(11.5).color(C_MUTED));
}
