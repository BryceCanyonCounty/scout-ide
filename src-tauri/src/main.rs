#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(|s| s.to_str())
    {
        Some("--scout-plugin-worker") => return scout_ide_lib::plugins::worker_main(),
        Some("--scout-plugin-inspect") => return scout_ide_lib::plugins::inspect_main(),
        _ => {}
    }
    scout_ide_lib::run()
}
