#![windows_subsystem = "windows"]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod i18n;
#[cfg(windows)]
mod settings_view;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod worker;

fn main() {
    #[cfg(windows)]
    app::main();
    #[cfg(not(windows))]
    eprintln!("For now the program only works on Windows.");
}
