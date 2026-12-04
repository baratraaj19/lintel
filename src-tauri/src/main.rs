// Lintel — a dynamic-island style notch hub for Windows and macOS.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod activity;
mod app;
mod cli;
mod commands;
mod modules;
mod platform;
mod runtime;
mod settings;

fn main() {
    let args = cli::parse();
    if let Some(command) = args.command {
        cli::console_attach();
        std::process::exit(cli::run(command));
    }

    if let Err(err) = app::run(args.demo) {
        log::error!("Lintel could not start: {err:#}");
        eprintln!("lintel: {err:#}");
        std::process::exit(1);
    }
}
