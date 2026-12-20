#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod clock;
#[cfg(windows)]
mod event;
#[cfg(windows)]
mod face;
#[cfg(any(windows, test))]
mod geometry;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod runtime;
#[cfg(any(windows, test))]
mod settings;
#[cfg(any(windows, test))]
mod shortcut;
#[cfg(windows)]
mod ui;

#[cfg(not(windows))]
fn main() {
    eprintln!("This is the Windows build of Always On Clock.");
    std::process::exit(1);
}
#[cfg(windows)]
fn main() {
    if let Err(e) = runtime::run() {
        native::alert(&format!("Could not start Always On Clock.\n\n{e:#}"));
        std::process::exit(1);
    }
}
