#![windows_subsystem = "windows"]

mod actions;
mod app;
mod config;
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
    if std::env::args().any(|arg| arg == "--settings") {
        settings::run()
    } else {
        app::run()
    }
}
