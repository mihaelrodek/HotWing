#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod airfoils;
mod app;
mod cnc;
mod config;
mod cut;
mod delta;
mod dialogs;
mod i18n;
mod i18n_de;
mod i18n_es;
mod i18n_fr;
mod i18n_hr;
mod i18n_it;
mod i18n_pl;
mod i18n_sl;
mod icons;
mod lightening;
mod mass;
mod model;
mod onboarding;
mod profile;
#[cfg(test)]
mod tests;
mod theme;
mod update;
mod views;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    let mut screenshot: Option<PathBuf> = None;
    let mut open: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--screenshot" {
            screenshot = args.next().map(PathBuf::from);
        } else if a == "--lang" {
            std::env::set_var("HOTWING_LANG", args.next().unwrap_or_default());
        } else if a == "--ui" {
            std::env::set_var("HOTWING_UI", args.next().unwrap_or_default());
        } else if a == "--dialog" {
            std::env::set_var("HOTWING_DIALOG", args.next().unwrap_or_default());
        } else if !a.starts_with("--") {
            open = Some(PathBuf::from(a));
        }
    }
    let shot = screenshot.is_some();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("HotWing")
        .with_inner_size([1200.0, 800.0])
        .with_min_inner_size([800.0, 500.0])
        .with_icon(std::sync::Arc::new(icons::window_icon()));
    if shot {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, persist_window: !shot, ..Default::default() };
    #[cfg(target_os = "macos")]
    if shot {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    options.run_and_return = true;
    eframe::run_native("HotWing", options, Box::new(move |cc| Ok(Box::new(app::HotWingApp::new(cc, screenshot, open)))))
}
