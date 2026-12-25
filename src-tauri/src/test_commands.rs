//! The commands `npm run verify-ui` uses to script the test hooks. Only in the test build, like `hooks.rs`.
use crate::hooks;
use crate::state::App;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::State;

#[tauri::command]
pub fn test_script(script: Value) {
    hooks::set(&script);
}
#[tauri::command]
pub fn test_seen() -> Value {
    hooks::seen()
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
