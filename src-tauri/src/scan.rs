//! Running a scan: the engine runs in-process on its own thread, and every message it produces is shaped for the page
//! (applications merged in, file identities stamped on the final rows) and sent as an event.
use crate::paths::{directory_in, resolve, within};
use crate::state::{tree_paths, App, FileRec, Ident};
use crate::winfs;
use drivescope_scan::engine::{self, Controls, Request};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{mpsc, Arc};

const LIMIT: u64 = 2000;

/// Stamps the identity of each retained file row with an attribute-only query. A listing can lag behind a file that
/// is still being written: such a row stays unidentified, and the cleanup check refuses it until the next scan.
pub fn stamp(rows: &mut [Value]) -> HashMap<String, Ident> {
    let per = rows.len().div_ceil(8).max(1);
    let mut all = HashMap::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = rows.chunks_mut(per).map(|chunk| s.spawn(move || stamp_chunk(chunk))).collect();
        for h in handles {
            if let Ok(found) = h.join() {
                all.extend(found);
            }
        }
    });
    all
}
fn stamp_chunk(chunk: &mut [Value]) -> Vec<(String, Ident)> {
    let mut found = Vec::new();
    for row in chunk {
        if row["itemType"] != "file" {
            continue;
        }
        let (Some(path), Some(size), Some(modified)) = (row["path"].as_str().map(str::to_owned), row["size"].as_u64(), row["modified"].as_i64()) else { continue };
        let Ok(m) = winfs::lstat(&path) else { continue };
        if m.is_file && !m.is_link && m.size == size && m.modified == modified {
            row["identity"] = json!({"dev": m.dev.to_string(), "ino": m.ino.to_string(), "birthtime": winfs::ticks_to_ms(m.birth_ticks)});
            if m.links > 1 {
                row["links"] = json!(m.links);
            }
            found.push((path, Ident { dev: m.dev, ino: m.ino, birth: m.birth_ticks }));
        }
    }
    found
}

pub struct Ctx {
    pub scope: String,
    pub mode: String,
    pub exclusions: Vec<String>,
    pub min_size: u64,
    pub folder_min_size: u64,
    pub applications: Vec<Value>,
}

/// The engine's message in the shape the page has always received.
fn shape(msg: &Value, ctx: &Ctx, controls: &Controls) -> Value {
    let mut out: Map<String, Value> = msg.as_object().cloned().unwrap_or_default();
    for k in ["t", "measured"] {
        out.remove(k);
    }
    let light = out.remove("light") == Some(Value::Bool(true));
    let cancelled = msg["cancelled"] == true || controls.cancelled.load(Relaxed);
    out.insert("engine".into(), json!("native"));
    out.insert("engineNote".into(), json!(""));
    out.insert("scope".into(), json!(ctx.scope));
    out.insert("mode".into(), json!(ctx.mode));
    out.insert("exclusions".into(), json!(ctx.exclusions));
    out.insert("cancelled".into(), json!(cancelled));
    out.insert("limit".into(), json!(LIMIT));
    out.insert("minSize".into(), json!(ctx.min_size));
    out.insert("folderMinSize".into(), json!(ctx.folder_min_size));
    if light {
        out.insert("light".into(), json!(true));
        return Value::Object(out);
    }
    let measured = msg["measured"].as_array().cloned().unwrap_or_default();
    let merged = crate::apps::merge_measured(&ctx.applications, &measured);
    let (drivers, apps): (Vec<Value>, Vec<Value>) = merged.into_iter().partition(|a| a["isDriver"] == true);
    out.insert("applications".into(), json!(apps));
    out.insert("drivers".into(), json!(drivers));
    Value::Object(out)
}

fn records(rows: &[Value], idents: &HashMap<String, Ident>, only_files: bool) -> HashMap<String, FileRec> {
    rows.iter()
        .filter(|r| !only_files || r["itemType"] == "file")
        .filter_map(|r| {
            let p = r["path"].as_str()?;
            Some((p.to_owned(), FileRec { row: r.clone(), ident: idents.get(p).cloned() }))
        })
        .collect()
}
fn paths_of(rows: &[Value]) -> HashSet<String> {
    rows.iter().filter_map(|r| r["path"].as_str().map(str::to_owned)).collect()
}
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// Starts a scan; returns as soon as the engine thread is running. Progress goes to `emit` as `progress` messages;
/// it answers false when the window is gone, which stops the scan.
pub fn start(emit: impl Fn(&str, &Value) -> bool + Send + 'static, state: Arc<App>, config: Value, job: u64) -> Result<Value, String> {
    let controls = Arc::new(Controls::default());
    {
        let mut g = state.lock();
        if g.active.is_some() || g.busy {
            return Err("A scan or cleanup is already running.".into());
        }
        g.begin(&controls, true, job);
    }
    let fail = |e: String| {
        state.lock().active = None;
        Err(e)
    };
    let (root, mode) = (config["root"].as_str().unwrap_or("").to_owned(), config["mode"].as_str().unwrap_or("").to_owned());
    if !state.lock().drives.iter().any(|d| d.root == root) || !["quick", "full"].contains(&mode.as_str()) {
        return fail("Choose an available drive and scan mode.".into());
    }
    let wanted = config["scope"].as_str().filter(|s| !s.is_empty()).unwrap_or(&root).to_owned();
    let scope = match directory_in(&root, &wanted) {
        Ok(s) => s,
        Err(e) => return fail(e.message()),
    };
    let exclusions = match state.exclusions(&root) {
        Ok(e) => e,
        Err(e) => return fail(e),
    };
    if exclusions.iter().any(|e| within(e, &scope)) {
        return fail("This scan folder is excluded. Remove its exclusion first.".into());
    }
    {
        let mut g = state.lock();
        g.files.clear();
        g.folders.clear();
        g.detail_files.clear();
        g.detail_folders.clear();
        g.detail = None;
        g.snapshot = None;
    }
    let (mut applications, mut inventory_error, mut unlocated, mut unlocated_drivers) = (Vec::<Value>::new(), String::new(), 0u64, 0u64);
    match state.applications_for(&root) {
        Ok(data) => {
            applications = list(&data, "apps").iter().chain(list(&data, "drivers")).cloned().collect();
            unlocated = data["unlocated"].as_u64().unwrap_or(0);
            unlocated_drivers = data["unlocatedDrivers"].as_u64().unwrap_or(0);
        }
        Err(e) => inventory_error = format!("Application inventory unavailable: {e}"),
    }
    applications.retain(|a| a["path"].as_str().is_some_and(|p| !p.is_empty() && within(&scope, p) && !exclusions.iter().any(|e| within(e, p))));
    let whole = scope == resolve(&root);
    let home = whole.then(|| std::env::var("USERPROFILE").ok()).flatten();
    let request = json!({
        "root": scope, "mode": mode, "tree": mode == "full", "home": home,
        "quickRoots": if whole { crate::drives::known_folders() } else { vec![] },
        "exclusions": exclusions.iter().map(|e| resolve(e)).collect::<Vec<_>>(),
        "appPaths": applications.iter().filter_map(|a| a["path"].as_str()).map(resolve).collect::<Vec<_>>(),
    });
    let req = match Request::from_json(&request) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let ctx = Ctx { scope: scope.clone(), mode: mode.clone(), exclusions, min_size: req.min_size, folder_min_size: req.folder_min_size, applications };
    let extra = json!({"unlocated": unlocated, "unlocatedDrivers": unlocated_drivers, "inventoryError": inventory_error});
    state.seq.fetch_add(1, Relaxed);
    std::thread::Builder::new()
        .name("drivescope-scan".into())
        .spawn(move || {
            let finished = std::cell::Cell::new(false);
            let sink = |msg: &Value| {
                let mut data = shape(msg, &ctx, &controls);
                if let Some(o) = data.as_object_mut() {
                    o.insert("unlocated".into(), extra["unlocated"].clone());
                    o.insert("unlocatedDrivers".into(), extra["unlocatedDrivers"].clone());
                    if extra["inventoryError"] != "" {
                        o.insert("inventoryError".into(), extra["inventoryError"].clone());
                    }
                }
                let done = data["done"] == true;
                if data["light"] != true {
                    let mut rows: Vec<Value> = list(&data, "results").to_vec();
                    let idents = if done { stamp(&mut rows) } else { HashMap::new() };
                    data["results"] = json!(rows);
                    let folders = list(&data, "folderResults").to_vec();
                    let mut known = paths_of(&folders);
                    if let Some(tree) = data.get("tree") {
                        known.extend(tree_paths(tree));
                    }
                    let mut snapshot = data.clone();
                    snapshot["drive"] = json!(root);
                    let mut g = state.lock();
                    g.files = records(&rows, &idents, false);
                    g.folders = known;
                    g.snapshot = Some(snapshot);
                }
                if done {
                    finished.set(true);
                    state.lock().active = None;
                }
                emit("progress", &data)
            };
            let result = catch_unwind(AssertUnwindSafe(|| engine::run_with(req, controls.clone(), sink)));
            if !finished.get() {
                state.lock().active = None;
                let why = if result.is_err() { "The scanner stopped unexpectedly." } else { "The scanner ended without a result." };
                emit("progress", &json!({"error": why, "done": true, "engine": "native"}));
            }
        })
        .map_err(|e| format!("Could not start the scan: {e}"))?;
    Ok(json!({"started": true}))
}

/// Scans one folder of the current scan on its own (the exact list of everything in it).
pub fn browse(emit: impl Fn(&str, &Value) -> bool + Send + 'static, state: Arc<App>, p: Value, job: u64) -> Result<Value, String> {
    let controls = Arc::new(Controls::default());
    let (scope_root, exclusions) = {
        let mut g = state.lock();
        if g.active.is_some() || g.busy {
            return Err("Wait for the current scan or cleanup to finish.".into());
        }
        let snapshot = g.snapshot.clone().ok_or("Choose a folder from the current scan.")?;
        let p = p.as_str().ok_or("Choose a folder from the current scan.")?;
        let snap_scope = snapshot["scope"].as_str().unwrap_or("").to_owned();
        let known = g.folders.contains(p) || g.detail_folders.contains(p) || p == snap_scope || g.detail.as_ref().is_some_and(|d| within(&snap_scope, p) && within(p, d["scope"].as_str().unwrap_or("")));
        if !known {
            return Err("Choose a folder from the current scan.".into());
        }
        g.begin(&controls, false, job);
        (snap_scope, snapshot["exclusions"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect::<Vec<_>>()).unwrap_or_default())
    };
    let guard = ActiveGuard(state.clone());
    let target = p.as_str().unwrap_or("");
    let scope = directory_in(&scope_root, target).map_err(|e| e.message())?;
    if exclusions.iter().any(|e| within(e, &scope)) {
        return Err("This folder is excluded.".into());
    }
    let req = Request::from_json(&json!({"root": scope, "mode": "full", "exclusions": exclusions.iter().map(|e| resolve(e)).collect::<Vec<_>>(), "browse": true, "minSize": 0})).map_err(|e| e.to_string())?;
    let ctx = Ctx { scope: scope.clone(), mode: "full".into(), exclusions, min_size: 0, folder_min_size: req.folder_min_size, applications: vec![] };
    let (tx, rx) = mpsc::channel::<Value>();
    let worker_controls = controls.clone();
    std::thread::Builder::new()
        .name("drivescope-browse".into())
        .spawn(move || {
            let sink = |msg: &Value| {
                let data = shape(msg, &ctx, &worker_controls);
                if data["done"] == true {
                    tx.send(data).is_ok()
                } else {
                    emit("browse-progress", &json!({"current": data["current"], "files": data["files"]}));
                    true
                }
            };
            let _ = catch_unwind(AssertUnwindSafe(|| engine::run_with(req, worker_controls.clone(), sink)));
        })
        .map_err(|e| e.to_string())?;
    let mut data = rx.recv().map_err(|_| "Folder scan ended unexpectedly.".to_owned())?;
    let mut children: Vec<Value> = list(&data, "children").to_vec();
    let idents = stamp(&mut children);
    data["children"] = json!(children);
    {
        let mut g = state.lock();
        g.detail_files = records(&children, &idents, true);
        g.detail_folders = children.iter().filter(|c| c["itemType"] == "folder").filter_map(|c| c["path"].as_str().map(str::to_owned)).collect();
        g.detail = Some(data.clone());
    }
    drop(guard);
    Ok(data)
}

struct ActiveGuard(Arc<App>);
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        self.0.lock().active = None;
    }
}

