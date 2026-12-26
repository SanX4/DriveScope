//! What the window may ask for, apart from scanning: every request is checked here against what the current scan
//! produced. Nothing in this file knows which window is asking; dialogs come in as functions.
use crate::paths::{self, directory_in, resolve, within, DirError};
use crate::safety::{refusal_reason, validate, Item};
use crate::state::{exclusion_list, App, FileRec};
use crate::{bin, journal, report, settings, shell, winfs};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

pub type R<T> = Result<T, String>;

/// `ask` shows a folder dialog (title, first folder) and gives the choice, or None when it was cancelled.
pub fn pick_folder(state: &Arc<App>, root: &str, ask: impl FnOnce(&str, &str) -> Option<String>) -> R<Option<String>> {
    state.available(root)?;
    let _busy = state.begin_busy("Wait for the current operation to finish.")?;
    let Some(chosen) = ask(&format!("Choose a folder on {root}"), root) else { return Ok(None) };
    directory_in(root, &chosen).map(Some).map_err(DirError::message)
}

pub fn save_exclusions(state: &Arc<App>, root: &str, exclusions: &Value) -> R<Vec<String>> {
    state.available(root)?;
    let _busy = state.begin_busy("Wait for the current operation to finish.")?;
    let list = exclusion_list(root, exclusions)?;
    for p in &list {
        match directory_in(root, p) {
            Ok(_) | Err(DirError::Missing) => {}
            Err(e) => return Err(e.message()),
        }
    }
    let mut unique: Vec<String> = Vec::new();
    for p in list.iter().map(|p| resolve(p)) {
        if !unique.contains(&p) {
            unique.push(p);
        }
    }
    state.save_exclusions(root, &unique)?;
    Ok(unique)
}

/// Stops the scan or folder review numbered `job` (or an earlier one), even if it has not started yet.
pub fn cancel(state: &App, job: u64) {
    let mut g = state.lock();
    g.cancelled_job = g.cancelled_job.max(job);
    if let Some(job) = &g.active {
        job.controls.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Pausing only applies to the main scan, not to a folder review.
pub fn pause(state: &App, paused: bool) {
    if let Some(job) = state.lock().active.as_ref().filter(|j| j.scan) {
        job.controls.paused.store(paused, std::sync::atomic::Ordering::Relaxed);
    }
}

fn allowed(state: &App, p: &str) -> R<FileRec> {
    let g = state.lock();
    g.detail_files.get(p).or_else(|| g.files.get(p)).cloned().ok_or_else(|| "Choose a file from the current scan.".to_owned())
}

/// Shows a folder of the current scan in Explorer, or a file selected in its folder.
pub fn reveal(state: &App, path: &str) -> R<()> {
    let known_folder = {
        let g = state.lock();
        g.folders.contains(path) || g.detail_folders.contains(path) || g.app_folders.values().any(|f| f.contains(path)) || g.detail.as_ref().is_some_and(|d| d["scope"].as_str() == Some(path))
    };
    if known_folder {
        let m = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        if !m.is_dir() {
            return Err("Folder is no longer available.".into());
        }
        shell::explorer_open(path);
    } else {
        allowed(state, path)?;
        std::fs::metadata(path).map_err(|e| e.to_string())?;
        shell::explorer_select(path);
    }
    Ok(())
}

fn human_size(n: u64) -> String {
    if n == 0 {
        return "0 B".into();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let i = (((n as f64).ln() / 1024f64.ln()).floor() as usize).min(4);
    format!("{:.*} {}", if i < 2 { 0 } else { 1 }, n as f64 / 1024f64.powi(i as i32), units[i])
}
fn one_drive_roots() -> Vec<String> {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"].iter().filter_map(|k| std::env::var(k).ok()).filter(|p| paths::is_absolute(p)).collect()
}
fn num(v: Option<u64>) -> Value {
    v.map_or(Value::Null, Value::from)
}

/// Moves the chosen files to the Recycle Bin. `confirm` asks the person (title, question, details); only a clear yes
/// goes on, and every file is checked again right before it is moved.
pub fn trash_files(state: Arc<App>, paths: Value, confirm: impl FnOnce(&str, &str, &str) -> bool) -> R<Value> {
    {
        let g = state.lock();
        if g.active.is_some() || g.busy {
            return Err("Wait for the scan to finish before cleaning up.".into());
        }
    }
    let list = paths.as_array().filter(|a| !a.is_empty() && a.len() <= 2000).ok_or("Select files first.")?;
    let mut ordered: Vec<String> = Vec::new();
    for p in list {
        let p = p.as_str().ok_or("Choose a file from the current scan.")?.to_owned();
        if !ordered.contains(&p) {
            ordered.push(p);
        }
    }
    let recs: Vec<FileRec> = ordered.iter().map(|p| allowed(&state, p)).collect::<R<_>>()?;
    let items: Vec<Item> = recs.iter().map(Item::from).collect();
    // Cloud-only files, hardlinked names and protected places can be inspected but never removed through this app.
    for item in &items {
        if let Some(why) = refusal_reason(item) {
            return Err(if items.len() > 1 { format!("{}: {why} Deselect it.", paths::file_name(&item.path)) } else { why });
        }
    }
    let _busy = state.begin_busy("Wait for the scan to finish before cleaning up.")?;
    let total: u64 = items.iter().map(|i| if i.size == u64::MAX { 0 } else { i.size }).sum();
    let in_one_drive = items.iter().filter(|i| one_drive_roots().iter().any(|r| within(r, &i.path))).count();
    let n = ordered.len();
    let mut detail = vec!["Only files you selected will be moved. Review them before continuing.".to_owned(), format!("Total size: {}", human_size(total))];
    if in_one_drive > 0 {
        let (is, it) = if in_one_drive == 1 { ("is", "it") } else { ("are", "them") };
        detail.push(format!("{in_one_drive} of these {is} in OneDrive: moving {it} to the Recycle Bin also removes {it} from OneDrive online."));
    }
    let shown = ordered.iter().take(5).cloned().collect::<Vec<_>>().join("\n");
    let text = format!("{}\n\n{shown}{}", detail.join("\n"), if n > 5 { "\n…" } else { "" });
    let message = format!("Move {n} selected file{} to the Recycle Bin?", if n == 1 { "" } else { "s" });
    if !confirm("Move selected files to the Recycle Bin?", &message, &text) {
        return Ok(json!({"cancelled": true, "removed": [], "failed": []}));
    }
    let root = state.lock().snapshot.as_ref().and_then(|s| s["drive"].as_str().map(str::to_owned)).unwrap_or_else(|| items[0].path.chars().take(3).collect());
    let before = (winfs::free_bytes(&root), bin::info(&root));
    let journal_path: PathBuf = state.data_dir.join("cleanup-journal.jsonl");
    // A journal that cannot be written (a full drive is when people clean up) must not stop the cleanup; say so instead.
    let (mut log, mut journal_error) = (None, String::new());
    match journal::open(&journal_path, journal::MAX_BYTES) {
        Ok(mut j) => match j.write(json!({"type": "batch-start", "count": items.len(), "bytes": total, "root": root}), true) {
            Ok(()) => log = Some(j),
            Err(e) => journal_error = e.to_string(),
        },
        Err(e) => journal_error = e.to_string(),
    }
    let mut note = |entry: Value| {
        if let Some(j) = log.as_mut() {
            let _ = j.write(entry, false);
        }
    };
    let (mut removed, mut failed, mut removed_bytes) = (Vec::<String>::new(), Vec::<Value>::new(), 0u64);
    for (item, rec) in items.iter().zip(&recs) {
        let record = json!({"type": "file", "path": item.path, "size": rec.row["size"], "identity": rec.row["identity"]});
        let with = |extra: Value| {
            let mut r = record.clone();
            if let (Some(o), Some(e)) = (r.as_object_mut(), extra.as_object()) {
                o.extend(e.clone());
            }
            r
        };
        if let Err(e) = validate(item) {
            failed.push(json!({"path": item.path, "error": e, "leftInPlace": true}));
            note(with(json!({"result": "refused", "error": e})));
            continue;
        }
        if let Err(e) = shell::recycle(&item.path) {
            let left = !matches!(std::fs::symlink_metadata(&item.path), Err(x) if x.kind() == std::io::ErrorKind::NotFound);
            let why = if e.to_lowercase().contains("abort") { "Windows would not move this file to the Recycle Bin (the bin may be turned off for this drive, or too small for the file).".to_owned() } else { e.clone() };
            let tail = if left { " It was left where it is." } else { " It is no longer at its original path: check the Recycle Bin." };
            failed.push(json!({"path": item.path, "leftInPlace": left, "error": format!("{why}{tail}")}));
            note(with(json!({"result": "failed", "error": e, "leftInPlace": left})));
            continue;
        }
        // Moved. What follows only updates this session's copy of the scan and must never turn a move into a failure.
        removed.push(item.path.clone());
        removed_bytes += if item.size == u64::MAX { 0 } else { item.size };
        note(with(json!({"result": "moved"})));
        forget(&state, &item.path);
    }
    note(json!({"type": "batch-end", "moved": removed.len(), "failed": failed.len()}));
    if let Some(j) = log.as_mut() {
        let _ = j.write(json!({"type": "closed"}), true);
    }
    let after = (winfs::free_bytes(&root), bin::info(&root));
    let check = bin::check(&before.1, &after.1, removed.len());
    let figures = |f: &(Option<u64>, Option<Value>)| json!({"free": num(f.0), "bin": f.1.clone().unwrap_or(Value::Null)});
    Ok(json!({"removed": removed, "failed": failed, "summary": {"root": root, "bytes": removed_bytes, "before": figures(&before), "after": figures(&after), "binCheck": check, "journal": if log.is_some() {json!(journal_path.to_string_lossy())} else {Value::Null}, "journalError": journal_error}}))
}

/// Removes a recycled file from this session's copy of the scan (the results shown are then marked partial).
fn forget(state: &App, path: &str) {
    let mut g = state.lock();
    g.files.remove(path);
    g.detail_files.remove(path);
    if let Some(s) = g.snapshot.as_mut() {
        if let Some(rows) = s["results"].as_array_mut() {
            rows.retain(|f| f["path"].as_str() != Some(path));
        }
        if let Some(rows) = s["folderResults"].as_array_mut() {
            rows.iter_mut().for_each(|f| f["partial"] = json!(true));
        }
        if let Some(rows) = s["applications"].as_array_mut() {
            for a in rows {
                if a["sizeSource"] == "Scanned folder" {
                    a["sizeSource"] = json!("Previous scan");
                }
            }
        }
    }
    if let Some(d) = g.detail.as_mut() {
        if let Some(rows) = d["children"].as_array_mut() {
            rows.retain(|f| f["path"].as_str() != Some(path));
            rows.iter_mut().for_each(|f| f["partial"] = json!(true));
        }
        d["cancelled"] = json!(true);
    }
}

/// Writes a CSV report of rows from the current scan. `ask` shows a save dialog (title, file name).
pub fn export_rows(state: Arc<App>, request: Value, ask: impl FnOnce(&str, &str) -> Option<String>) -> R<Value> {
    {
        let g = state.lock();
        if g.active.is_some() || g.busy {
            return Err("Wait for the scan to finish before exporting.".into());
        }
    }
    let view = request["view"].as_str().unwrap_or("");
    let inventory = ["applications", "drivers"].contains(&view);
    let wanted = request["paths"].as_array().filter(|p| !p.is_empty() && p.len() <= if inventory { 20000 } else { 2000 });
    let (true, Some(wanted)) = (["files", "folders", "applications", "drivers", "contents"].contains(&view), wanted) else { return Err("Choose results to export.".into()) };
    let data = {
        let g = state.lock();
        if view == "contents" { g.detail.clone() } else { g.snapshot.clone() }
    }
    .ok_or("Run a scan first.")?;
    let rows = data[match view {
        "contents" => "children",
        "files" => "results",
        "folders" => "folderResults",
        "drivers" => "drivers",
        _ => "applications",
    }]
    .as_array()
    .cloned()
    .unwrap_or_default();
    let names = request["names"].as_array();
    if inventory && !names.is_some_and(|n| n.len() == wanted.len() && n.iter().all(Value::is_string)) {
        return Err("Choose applications from the current view.".into());
    }
    let key = |f: &Value, name: Option<&Value>| match name {
        Some(n) if inventory => format!("{}\0{}", f.as_str().unwrap_or(""), n.as_str().unwrap_or("")),
        _ => f.as_str().unwrap_or("").to_owned(),
    };
    let map: std::collections::HashMap<String, &Value> = rows.iter().map(|f| (key(&f["path"], inventory.then_some(&f["name"])), f)).collect();
    let mut seen = HashSet::new();
    let mut selected: Vec<&Value> = Vec::new();
    for (i, p) in wanted.iter().enumerate() {
        let k = key(p, names.map(|n| &n[i]));
        if seen.insert(k.clone()) {
            selected.push(map.get(&k).ok_or("The results changed. Review the current view.")?);
        }
    }
    let limit = data["limit"].as_u64().unwrap_or(2000);
    let coverage = match view {
        "contents" => format!("Direct children, largest {limit} retained; {} found", data["childCount"]),
        _ if inventory => "Located Windows application/driver entries; estimates and shared install folders may overlap".to_owned(),
        _ => format!("Largest {limit} retained; files below {} bytes excluded from file list; nested folder totals overlap", data["minSize"]),
    };
    let mut context = data.clone();
    context["coverage"] = json!(coverage);
    let _busy = state.begin_busy("Wait for the scan to finish before exporting.")?;
    let Some(file) = ask("Export storage report", &format!("DriveScope-{view}.csv")) else { return Ok(json!({"cancelled": true})) };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    report::create(&file, &report::csv(&selected, &context, now))?;
    Ok(json!({"count": selected.len(), "path": file}))
}

pub fn show_cleanup_log(state: &App) -> R<()> {
    let file = state.data_dir.join("cleanup-journal.jsonl");
    if !file.exists() {
        return Err("No cleanup log has been written yet.".into());
    }
    shell::explorer_select(&file.to_string_lossy());
    Ok(())
}

/// Only the fixed Windows pages and programs below can be opened, and programs only from System32.
pub fn open_tool(id: &str) -> R<()> {
    match id {
        "recycle-bin" => shell::explorer_open("shell:RecycleBinFolder"),
        "storage" => shell::explorer_open("ms-settings:storagesense"),
        "storage-sense" => shell::explorer_open("ms-settings:storagepolicies"),
        "apps" => shell::explorer_open("ms-settings:appsfeatures"),
        "disk-cleanup" => shell::run_system_tool("cleanmgr.exe"),
        "system-protection" => shell::run_system_tool("SystemPropertiesProtection.exe"),
        _ => return Err("Choose a Windows page from the explanation.".into()),
    }
    Ok(())
}

/// Which of the marker files (Cargo.toml, pyvenv.cfg, ...) the explainer asks about exist. Only paths inside the
/// current scan are answered.
pub fn markers_present(state: &App, paths: Vec<String>) -> R<Vec<String>> {
    let scope = state.lock().snapshot.as_ref().and_then(|s| s["scope"].as_str().map(str::to_owned)).ok_or("Run a scan first.")?;
    if paths.len() > 4096 {
        return Err("Too many paths.".into());
    }
    Ok(paths.into_iter().filter(|p| paths::is_absolute(p) && within(&scope, p) && std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file())).collect())
}

// Scan history: these three only read and write the one fixed file.
pub fn history_read(state: &App) -> R<Option<String>> {
    match std::fs::read_to_string(state.data_dir.join("scan-history.json")) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}
pub fn history_write(state: &App, text: &str) -> R<()> {
    if text.len() > 32 * 1024 * 1024 {
        return Err("The history is too large.".into());
    }
    settings::write_atomic(&state.data_dir.join("scan-history.json"), text).map_err(|e| e.to_string())
}
pub fn history_aside(state: &App) -> R<()> {
    let file = state.data_dir.join("scan-history.json");
    std::fs::rename(&file, state.data_dir.join("scan-history.json.bad")).map_err(|e| e.to_string())
}
