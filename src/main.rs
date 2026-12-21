#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod pages;
mod storage;
mod tab;
mod util;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 880.0])
            .with_min_inner_size([720.0, 480.0])
            .with_title("cbrowser")
            .with_app_id("cbrowser"),
        ..Default::default()
    };
    eframe::run_native(
        "cbrowser",
        options,
        Box::new(|cc| Ok(Box::new(app::BrowserApp::new(cc)))),
    )
}
