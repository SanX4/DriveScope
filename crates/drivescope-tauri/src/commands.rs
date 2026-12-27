//! The commands the page may call (see `ui/bridge.js`). The checks are in `actions.rs` and `scan.rs`; the page never
//! supplies a path that was not in a scan result.
use crate::actions::{self, R};
use crate::state::{tree_paths, App};
use crate::{bin, drives, scan, shell, ui};
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State, WebviewWindow};

type S<'a> = State<'a, Arc<App>>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn drives(state: S<'_>) -> R<Vec<Value>> {
    let state = state.inner().clone();
    blocking(move || {
        let list = drives::list();
        let out = list.iter().map(|d| d.json()).collect();
        state.lock().drives = list;
        Ok(out)
    })
    .await
}

/// The drives Windows lists now, without touching the list the rest of the app has checked paths against.
#[tauri::command]
pub async fn list_drives() -> R<Vec<Value>> {
    blocking(|| Ok(drives::list().iter().map(|d| d.json()).collect())).await
}

/// The list the app last accepted (after `drives`): what every path check is made against.
#[tauri::command]
pub fn known_drives(state: S<'_>) -> Vec<Value> {
    state.lock().drives.iter().map(|d| d.json()).collect()
}

#[tauri::command]
pub async fn applications(state: S<'_>, root: String) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || state.applications_for(&root)).await
}

#[tauri::command]
pub fn manage_apps() {
    shell::explorer_open("ms-settings:appsfeatures");
}

#[tauri::command]
pub async fn settings(state: S<'_>, root: String) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || Ok(json!({"exclusions": state.exclusions(&root)?}))).await
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, state: S<'_>, root: String) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || {
        actions::pick_folder(&state, &root, |title, dir| ui::pick_folder(&app, title, dir)).map(|p| p.map_or(Value::Null, Value::from))
    })
    .await
}

#[tauri::command]
pub async fn save_exclusions(state: S<'_>, config: Value) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || {
        let root = config["root"].as_str().unwrap_or("").to_owned();
        Ok(json!({"exclusions": actions::save_exclusions(&state, &root, &config["exclusions"])?}))
    })
    .await
}

#[tauri::command]
pub async fn start(app: AppHandle, state: S<'_>, config: Value, job: Option<u64>) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || scan::start(move |name, data| app.emit(name, data).is_ok(), state, config, job.unwrap_or(0))).await
}

#[tauri::command]
pub async fn browse(app: AppHandle, state: S<'_>, path: Value, job: Option<u64>) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || scan::browse(move |name, data| app.emit(name, data).is_ok(), state, path, job.unwrap_or(0))).await
}

#[tauri::command]
pub fn cancel(state: S<'_>, job: Option<u64>) {
    actions::cancel(&state, job.unwrap_or(0));
}
#[tauri::command]
pub fn pause(state: S<'_>, paused: bool) {
    actions::pause(&state, paused);
}

#[tauri::command]
pub async fn reveal(state: S<'_>, path: String) -> R<bool> {
    let state = state.inner().clone();
    blocking(move || actions::reveal(&state, &path).map(|_| true)).await
}

#[tauri::command]
pub async fn trash(app: AppHandle, state: S<'_>, paths: Value) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || actions::trash_files(state, paths, |title, question, detail| ui::confirm_move(&app, title, question, detail))).await
}

#[tauri::command]
pub async fn export(app: AppHandle, state: S<'_>, request: Value) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || actions::export_rows(state, request, |title, name| ui::save_file(&app, title, name))).await
}

#[tauri::command]
pub async fn bin_info(state: S<'_>, root: String) -> R<Value> {
    let state = state.inner().clone();
    blocking(move || {
        state.available(&root)?;
        Ok(bin::info(&root).unwrap_or(Value::Null))
    })
    .await
}

#[tauri::command]
pub fn open_recycle_bin() -> bool {
    shell::explorer_open("shell:RecycleBinFolder");
    true
}

#[tauri::command]
pub fn show_cleanup_log(state: S<'_>) -> R<bool> {
    actions::show_cleanup_log(&state).map(|_| true)
}
#[tauri::command]
pub fn open_tool(id: String) -> R<bool> {
    actions::open_tool(&id).map(|_| true)
}

/// What the Space Explainer needs from the current scan (the matching itself runs in the page).
#[tauri::command]
pub fn explain_input(state: S<'_>) -> Value {
    let g = state.lock();
    match &g.snapshot {
        None => json!({"tree": null, "folders": [], "files": [], "mode": null}),
        Some(s) => json!({"tree": s.get("tree").filter(|t| !tree_paths(t).is_empty()), "folders": s["folderResults"], "files": s["results"], "mode": s["mode"]}),
    }
}

#[tauri::command]
pub async fn markers_present(state: S<'_>, paths: Vec<String>) -> R<Vec<String>> {
    let state = state.inner().clone();
    blocking(move || actions::markers_present(&state, paths)).await
}

// Scan history: the page keeps the logic (history-store.js).
#[tauri::command]
pub fn history_read(state: S<'_>) -> R<Value> {
    actions::history_read(&state).map(|t| t.map_or(Value::Null, Value::from))
}
#[tauri::command]
pub fn history_write(state: S<'_>, text: String) -> R<()> {
    actions::history_write(&state, &text)
}
#[tauri::command]
pub fn history_aside(state: S<'_>) -> R<()> {
    actions::history_aside(&state)
}

#[tauri::command]
pub fn set_zoom(window: WebviewWindow, factor: f64) -> R<()> {
    if !(0.5..=3.0).contains(&factor) {
        return Err("Unsupported zoom.".into());
    }
    window.set_zoom(factor).map_err(|e| e.to_string())
}

#[cfg(not(feature = "verify-hooks"))]
pub fn focus_main(app: &AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}
