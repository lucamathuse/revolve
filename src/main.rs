#![windows_subsystem = "windows"]

mod actions;
mod app;
mod autostart;
mod config;
mod context;
mod diagnostics;
mod elevation;
mod fonts;
mod geometry;
mod hook;
mod icons;
mod keys;
mod render;
mod settings;
mod surface;
mod theme;
mod tray;

fn main() -> windows::core::Result<()> {
    diagnostics::log_panics();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--settings") => settings::run(),
        Some("--start") => {
            elevation::helper(&args[1..]);
            Ok(())
        }
        Some("--replace") => app::run(true),
        _ => app::run(false),
    }
}
