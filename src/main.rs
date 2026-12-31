#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod cover_cache;
mod genius;
mod service;
mod time;
mod timeline;
mod ui;
mod update;
mod worker;

use std::time::Duration;

use eframe::egui;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|s| s == "--update-prompt")
    {
        update::prompt();
        return Ok(());
    }
    let worker = worker::Worker::new()?;
    let cover_client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(ui::window_icon())
            .with_inner_size([1080.0, 710.0])
            .with_min_inner_size([840.0, 520.0]),
        vsync: true,
        ..Default::default()
    };
    eframe::run_native(
        "RUSTEX MUSIC",
        options,
        Box::new(move |creation| {
            ui::setup(&creation.egui_ctx);
            update::check(&worker, creation.egui_ctx.clone());
            Ok(Box::new(app::App::new(
                creation.egui_ctx.clone(),
                worker,
                cover_client,
            )))
        }),
    )?;
    Ok(())
}
