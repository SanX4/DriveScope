//! Everything that talks to the person or to Windows' shell: dialogs, the Recycle Bin, Explorer. One place, so the
//! test build (feature `verify-hooks`) can answer scripted instead, and the shipped build has no such door.
// The test build answers dialogs from its script, which leaves parts of this file unused there.
#![cfg_attr(feature = "verify-hooks", allow(dead_code, unused_variables, unused_imports))]
use std::os::windows::process::CommandExt;
use std::process::Command;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

#[cfg(feature = "verify-hooks")]
use crate::hooks;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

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

/// The cleanup confirmation. Cancel is the default button; closing the box or any failure counts as Cancel.
pub fn confirm_move(app: &AppHandle, title: &str, instruction: &str, detail: &str) -> bool {
    #[cfg(feature = "verify-hooks")]
    if !hooks::real_confirm() {
        return hooks::confirm(title, instruction, detail);
    }
    system_confirm(app, title, instruction, detail)
}

fn system_confirm(app: &AppHandle, title: &str, instruction: &str, detail: &str) -> bool {
    use crate::winfs::wide;
    use windows_sys::Win32::UI::Controls::*;
    const CANCEL: i32 = 100;
    const MOVE: i32 = 101;
    let (t, i, d) = (wide(title), wide(instruction), wide(detail));
    let (cancel, mv) = (wide("Cancel"), wide("Move to Recycle Bin"));
    let buttons = [TASKDIALOG_BUTTON { nButtonID: CANCEL, pszButtonText: cancel.as_ptr() }, TASKDIALOG_BUTTON { nButtonID: MOVE, pszButtonText: mv.as_ptr() }];
    let mut config: TASKDIALOGCONFIG = unsafe { std::mem::zeroed() };
    config.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
    config.hwndParent = main_hwnd(app);
    config.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT;
    config.pszWindowTitle = t.as_ptr();
    config.Anonymous1.pszMainIcon = 0xFFFFusize as *const u16; // TD_WARNING_ICON
    config.pszMainInstruction = i.as_ptr();
    config.pszContent = d.as_ptr();
    config.cButtons = 2;
    config.pButtons = buttons.as_ptr();
    config.nDefaultButton = CANCEL;
    let mut pressed = 0i32;
    let hr = unsafe { TaskDialogIndirect(&config, &mut pressed, std::ptr::null_mut(), std::ptr::null_mut()) };
    hr == 0 && pressed == MOVE
}

/// Moves one file to the Recycle Bin. `trash` recycles through `ITransferSource::RecycleItem`, which only recycles:
/// where Windows cannot (no bin on the drive, file too large) it fails and the file stays where it is.
pub fn recycle(path: &str) -> Result<(), String> {
    #[cfg(feature = "verify-hooks")]
    if let Some(result) = hooks::recycle(path) {
        return result;
    }
    trash::delete(path).map_err(|e| e.to_string())
}

fn spawn(cmd: &mut Command) {
    let _ = cmd.creation_flags(CREATE_NO_WINDOW).spawn();
}

/// Opens an Explorer window on a folder, or a fixed Windows page (`shell:` and `ms-settings:` addresses).
pub fn explorer_open(target: &str) {
    #[cfg(feature = "verify-hooks")]
    if hooks::launched(format!("open {target}")) {
        return;
    }
    // Explorer is shown, so no CREATE_NO_WINDOW.
    let _ = Command::new("explorer.exe").arg(target).spawn();
}
pub fn explorer_select(path: &str) {
    #[cfg(feature = "verify-hooks")]
    if hooks::launched(format!("select {path}")) {
        return;
    }
    let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
}
/// A fixed program from System32.
pub fn run_system_tool(exe: &str) {
    #[cfg(feature = "verify-hooks")]
    if hooks::launched(format!("run {exe}")) {
        return;
    }
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    spawn(&mut Command::new(format!("{root}\\System32\\{exe}")));
}
