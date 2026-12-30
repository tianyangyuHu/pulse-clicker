#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine;
mod ui;
mod win32;

use std::sync::Arc;

use eframe::egui;

use crate::config::ConfigStore;
use crate::ui::PulseClickerApp;
use crate::win32::{SingleInstanceGuard, APP_WINDOW_TITLE};

const APP_ICON_RGBA: &[u8] = include_bytes!("../assets/app_icon_64.rgba");

fn load_window_icon() -> egui::IconData {
    egui::IconData {
        rgba: APP_ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    }
}

fn main() -> eframe::Result<()> {
    let Some(single_instance) = SingleInstanceGuard::acquire_or_focus_existing() else {
        return Ok(());
    };

    let store = ConfigStore::discover();
    let load_report = store.load_with_report();
    let initial_topmost = load_report.config.topmost;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_WINDOW_TITLE)
        .with_inner_size([436.0, 790.0])
        .with_min_inner_size([400.0, 660.0])
        .with_icon(Arc::new(load_window_icon()));
    if initial_topmost {
        viewport = viewport.with_always_on_top();
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_WINDOW_TITLE,
        options,
        Box::new(move |cc| {
            Ok(Box::new(PulseClickerApp::new(
                cc,
                store,
                load_report,
                single_instance,
            )))
        }),
    )
}
