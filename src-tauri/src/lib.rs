pub(crate) mod types;
#[cfg(target_os = "windows")]
pub(crate) mod winapi;
pub(crate) mod commands;
pub(crate) mod cli;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::Emitter;

use types::{IsoProgressEvent, IsoCancellationState};

pub(crate) fn normalize_drive_letter(input: &str) -> Result<String, String> {
    let trimmed = input.trim().trim_end_matches('\\').to_uppercase();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() == 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        Ok(trimmed)
    } else {
        Err("ドライブ指定が不正です。例: D:".to_string())
    }
}

pub(crate) fn emit_progress(app: &tauri::AppHandle, event: IsoProgressEvent) {
    let _ = app.emit("iso-progress", event);
}

pub(crate) fn operation_cancel_flag(
    operation: &str,
    state: &tauri::State<IsoCancellationState>,
) -> Result<Arc<AtomicBool>, String> {
    match operation {
        "drive" => Ok(state.drive.clone()),
        _ => Err(format!("未対応の操作です（driveのみ対応）: {operation}")),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(IsoCancellationState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::list_optical_drives,
            commands::get_drive_volume_label,
            commands::create_iso_from_drive,
            commands::cancel_iso_operation
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

pub fn run_cli_if_requested(args: &[String]) -> Option<i32> {
    cli::run_cli_if_requested(args)
}
