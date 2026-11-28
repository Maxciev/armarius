// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // started by Armarius itself to enlarge a cover, apart from the window (folder/ncnn.rs)
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = armarius_lib::folder::ncnn::worker(&args) {
        std::process::exit(code);
    }
    armarius_lib::run()
}
