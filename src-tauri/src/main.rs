#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 && (args[1] == "--scan" || args[1] == "-s") {
        let dir = args.get(2).cloned().unwrap_or_default();
        pal_save_editor_lib::cli_scan(&dir);
        return;
    }
    if args.len() >= 7 && args[1] == "--patch" {
        let offset: usize = args[3].parse().unwrap_or(0);
        let old: i32 = args[4].parse().unwrap_or(0);
        let new: i32 = args[5].parse().unwrap_or(0);
        pal_save_editor_lib::cli_patch(&args[2], offset, old, new, &args[6]);
        return;
    }
    pal_save_editor_lib::run();
}
