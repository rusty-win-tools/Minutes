#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod analysis;
mod app;
mod editor;
mod notes;
#[cfg(test)]
mod tests;
mod transcript;

fn main() {
    pulse_ui::run("Minutes", app::Minutes::new);
}
