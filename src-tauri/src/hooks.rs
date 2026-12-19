//! Test hooks for `npm run verify-ui`. Compiled only with the cargo feature `verify-hooks`, which a shipped build
//! never enables: there the dialogs are Windows' own, the recycle is real and no command below exists.
use crate::state::App;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tauri::State;

#[derive(Default)]
struct Script {
    folders: VecDeque<Option<String>>,
    saves: VecDeque<Option<String>>,
    confirms: VecDeque<bool>,
    confirm_seen: Vec<Value>,
    /// "real" | "fail" (Windows refuses, as when the bin is off) | "delete" (recycle simulated by deleting the file)
    recycle: String,
    recycled: Vec<String>,
    launched: Vec<String>,
    /// Show Windows' own confirmation instead of answering from the script (for checking the dialog itself).
    real_confirm: bool,
}
static SCRIPT: Mutex<Option<Script>> = Mutex::new(None);
fn with<T>(f: impl FnOnce(&mut Script) -> T) -> T {
    let mut g = SCRIPT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Script::default))
}

pub fn next_folder() -> Option<Option<String>> {
    with(|s| s.folders.pop_front())
}
pub fn next_save() -> Option<Option<String>> {
    with(|s| s.saves.pop_front())
}
pub fn real_confirm() -> bool {
    with(|s| s.real_confirm)
}
pub fn confirm(title: &str, instruction: &str, detail: &str) -> bool {
    with(|s| {
        s.confirm_seen.push(json!({"title": title, "instruction": instruction, "detail": detail}));
        s.confirms.pop_front().unwrap_or(false)
    })
}
pub fn recycle(path: &str) -> Option<Result<(), String>> {
    with(|s| match s.recycle.as_str() {
        "fail" => Some(Err("Operation was aborted".to_owned())),
        "delete" => {
            s.recycled.push(path.to_owned());
            Some(std::fs::remove_file(path).map_err(|e| e.to_string()))
        }
        _ => None,
    })
}
pub fn launched(what: String) -> bool {
    with(|s| s.launched.push(what));
    true
}

/// Replaces the script. Fields: folders[], saves[] (a path or null = cancelled), confirms[] (bool), recycle.
#[tauri::command]
pub fn test_script(script: Value) {
    with(|s| {
        let list = |k: &str| script[k].as_array().cloned().unwrap_or_default();
        s.folders = list("folders").iter().map(|v| v.as_str().map(str::to_owned)).collect();
        s.saves = list("saves").iter().map(|v| v.as_str().map(str::to_owned)).collect();
        s.confirms = list("confirms").iter().map(|v| v.as_bool().unwrap_or(false)).collect();
        s.recycle = script["recycle"].as_str().unwrap_or("real").to_owned();
        s.real_confirm = script["realConfirm"] == true;
        s.confirm_seen.clear();
        s.recycled.clear();
        s.launched.clear();
    });
}
#[tauri::command]
pub fn test_seen() -> Value {
    with(|s| json!({"confirms": s.confirm_seen, "recycled": s.recycled, "launched": s.launched}))
}
/// Adds a fixture folder as a drive (the real drives are never touched by the tests) with a fixed application list.
#[tauri::command]
pub fn test_add_drive(state: State<'_, Arc<App>>, root: String, apps: Vec<Value>) -> Value {
    state.add_test_drive(root, apps)
}
#[tauri::command]
pub fn test_env(name: String, value: Option<String>) {
    match value {
        Some(v) => std::env::set_var(name, v),
        None => std::env::remove_var(name),
    }
}
/// Sets the free space Windows "reports" for a fixture drive.
#[tauri::command]
pub fn test_set_free(state: State<'_, Arc<App>>, root: String, free: u64) {
    for d in state.lock().drives.iter_mut().filter(|d| d.root == root) {
        d.free = free;
    }
}
