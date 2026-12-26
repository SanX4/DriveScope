//! The dialogs that belong to the Tauri window. The rest of what the app asks of Windows is in `shell.rs`.
// The test build answers dialogs from its script, which leaves parts of this file unused there.
#![cfg_attr(feature = "verify-hooks", allow(dead_code, unused_variables, unused_imports))]
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

#[cfg(feature = "verify-hooks")]
use crate::hooks;

fn main_hwnd(app: &AppHandle) -> *mut core::ffi::c_void {
    app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(std::ptr::null_mut(), |h| h.0)
}

pub fn pick_folder(app: &AppHandle, title: &str, dir: &str) -> Option<String> {
    #[cfg(feature = "verify-hooks")]
    if let Some(answer) = hooks::next_folder() {
        return answer;
    }
    #[cfg(feature = "verify-hooks")]
    return None;
    #[cfg(not(feature = "verify-hooks"))]
    {
        let picked = app.dialog().file().set_title(title).set_directory(dir).blocking_pick_folder()?;
        picked.into_path().ok().map(|p| p.to_string_lossy().into_owned())
    }
}

pub fn save_file(app: &AppHandle, title: &str, name: &str) -> Option<String> {
    #[cfg(feature = "verify-hooks")]
    if let Some(answer) = hooks::next_save() {
        return answer;
    }
    #[cfg(feature = "verify-hooks")]
    return None;
    #[cfg(not(feature = "verify-hooks"))]
    {
        let picked = app.dialog().file().set_title(title).set_file_name(name).add_filter("CSV report", &["csv"]).blocking_save_file()?;
        picked.into_path().ok().map(|p| p.to_string_lossy().into_owned())
    }
}


/// The cleanup confirmation, over the main window.
pub fn confirm_move(app: &AppHandle, title: &str, instruction: &str, detail: &str) -> bool {
    crate::shell::confirm_move(main_hwnd(app), title, instruction, detail)
}
