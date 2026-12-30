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
    let config = store.load();
    let initial_topmost = config.topmost;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_WINDOW_TITLE)
        .with_inner_size([432.0, 760.0])
        .with_min_inner_size([396.0, 640.0])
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
                config,
                single_instance,
            )))
        }),
    )
}
