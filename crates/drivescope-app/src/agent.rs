//! `DriveScope.exe --mcp`: what DriveScope knows, for AI assistants, over the Model Context Protocol (JSON-RPC, one message
//! a line, on standard input and output). It opens no window and no connection. Every tool only reads: nothing here can
//! move, delete or change a file, and it writes no file of its own either, not even scan history.
//! What an assistant is told about using it is `skills/drivescope/SKILL.md`.
use crate::drives::{self, Drive};
use crate::explain::{self, Finding, Found};
use crate::facts::{self, Bin, Stats};
use crate::history::{self, Moved};
use crate::paths::{self, resolve, within};
use crate::protect::protected_reason;
use crate::rows::{Item, Row};
use crate::state::App;
use crate::tree::{BigFile, Kind, Tree};
use crate::{actions, bin, format, scan, usage, when};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const GUIDE: &str = include_str!("../../../skills/drivescope/SKILL.md");
/// The versions of the protocol this speaks; what is used here is the same in all of them.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// Assistants give up on a tool that takes a minute, so a longer scan is answered in parts.
const PATIENCE: Duration = Duration::from_secs(40);
const MONTH_MOST: u64 = 1200;

type Answer = Result<Value, String>;

/// A finished scan, as the tools read it.
struct Report {
    path: String,
    full: bool,
    at: i64,
    drive: Drive,
    stats: Stats,
    tree: Option<Tree>,
    files: Vec<Row>,
    folders: Vec<Row>,
    apps: Vec<Row>,
    drivers: Vec<Row>,
    unlocated: u64,
    inventory_error: String,
    findings: Vec<Finding>,
    tags: HashMap<String, usize>,
    changes: Value,
}
#[derive(Default)]
struct Work {
    /// The scan that is running: its folder, whether it is a full one, and the request that waits for it.
    running: Option<(String, bool, Value)>,
    files: u64,
    current: String,
    failed: Option<String>,
    report: Option<Arc<Report>>,
}
struct Server {
    app: Arc<App>,
    work: Mutex<Work>,
    news: Condvar,
    out: Mutex<Box<dyn Write + Send>>,
}

// ---------- making way for an update ----------
const EVENT: &str = "Local\\DriveScope.Agents";
/// Ends this process when setup or an update asks for it: it would keep DriveScope.exe from being replaced.
fn leave_when_asked() {
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    std::thread::spawn(|| unsafe {
        let event = CreateEventW(std::ptr::null(), 1, 0, crate::winfs::wide(EVENT).as_ptr());
        if !event.is_null() && WaitForSingleObject(event, INFINITE) == 0 {
            std::process::exit(0);
        }
    });
}
/// Asks every copy that serves an assistant to end (setup does the same, in DriveScope.nsi).
pub fn make_way() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, crate::winfs::wide(EVENT).as_ptr());
        if !event.is_null() {
            SetEvent(event);
            CloseHandle(event);
        }
    }
}

// ---------- the protocol ----------
pub fn serve(app: Arc<App>) {
    leave_when_asked();
    let server = Arc::new(Server { app, work: Mutex::default(), news: Condvar::new(), out: Mutex::new(Box::new(std::io::stdout())) });
    let busy = Arc::new(AtomicUsize::new(0));
    for line in std::io::stdin().lock().split(b'\n') {
        let Ok(line) = line else { break };
        // Programs made with .NET can begin with a byte order mark.
        let line = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&line);
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            server.send(&json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Not JSON."}}));
            continue;
        };
        if message["method"] == "tools/call" && message.get("id").is_some() {
            // On its own thread, so a long scan does not hold up a question about it or a request to stop it.
            busy.fetch_add(1, Relaxed);
            let (server, busy) = (server.clone(), busy.clone());
            std::thread::spawn(move || {
                let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| server.hear(&message)));
                if let Some(answer) = answer.unwrap_or_else(|_| Some(json!({"jsonrpc": "2.0", "id": message["id"], "error": {"code": -32603, "message": "DriveScope could not answer this."}}))) {
                    server.send(&answer);
                }
                busy.fetch_sub(1, Relaxed);
            });
        } else if let Some(answer) = server.hear(&message) {
            server.send(&answer);
        }
    }
    // The assistant has gone: stop a scan nobody waits for.
    server.stop();
    let end = Instant::now();
    while busy.load(Relaxed) > 0 && end.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Server {
    fn send(&self, message: &Value) {
        let mut out = lock(&self.out);
        let _ = writeln!(out, "{message}").and_then(|()| out.flush());
    }
    fn stop(&self) {
        if let Some(job) = &self.app.lock().active {
            job.controls.cancelled.store(true, Relaxed);
        }
    }
    /// The answer to one message; a notification gets none.
    fn hear(self: &Arc<Self>, m: &Value) -> Option<Value> {
        let p = &m["params"];
        let Some(id) = m.get("id") else {
            if m["method"] == "notifications/cancelled" && lock(&self.work).running.as_ref().is_some_and(|r| r.2 == p["requestId"]) {
                self.stop();
            }
            return None;
        };
        let result = match m["method"].as_str() {
            Some("initialize") => {
                let asked = p["protocolVersion"].as_str().unwrap_or("");
                Ok(json!({
                    "protocolVersion": PROTOCOLS.iter().find(|v| **v == asked).unwrap_or(&PROTOCOLS[0]),
                    "capabilities": {"tools": {}, "prompts": {}},
                    "serverInfo": {"name": "drivescope", "title": "DriveScope", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": guide(),
                }))
            }
            Some("ping") => Ok(json!({})),
            Some("tools/list") => Ok(json!({"tools": tools()})),
            Some("tools/call") => {
                let args = if p["arguments"].is_object() { p["arguments"].clone() } else { json!({}) };
                let answer = match p["name"].as_str() {
                    Some("list_drives") => self.list_drives(),
                    Some("scan") => self.scan(&args, id, &p["_meta"]["progressToken"]),
                    Some("explained") => self.report().and_then(|r| r.explained(&args)),
                    Some("folder") => self.report().and_then(|r| self.folder(&r, &args)),
                    Some("large_files") => self.report().and_then(|r| r.large_files(&args)),
                    Some("applications") => self.applications(&args),
                    _ => return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32602, "message": "There is no such tool."}})),
                };
                // What went wrong is for the assistant to read, so it is an answer and not a protocol error.
                Ok(match answer {
                    Ok(v) => json!({"content": [{"type": "text", "text": v.to_string()}]}),
                    Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                })
            }
            Some("prompts/list") => Ok(json!({"prompts": [{"name": "check_space", "title": "What can I clean up?", "description": "Looks at a drive or folder and explains what fills it and what could go.", "arguments": [{"name": "path", "description": "A drive or folder, such as C:\\. Left out, the fullest drive.", "required": false}]}]})),
            Some("prompts/get") if p["name"] == "check_space" => {
                let place = p["arguments"]["path"].as_str().filter(|p| !p.trim().is_empty()).map_or("the drive with the least free space".to_owned(), str::to_owned);
                Ok(json!({"messages": [{"role": "user", "content": {"type": "text", "text": format!("Check {place} with DriveScope. Tell me what takes up the space, what each thing is, what I can clean up and how, and what to leave alone.\n\n{}", guide())}}]}))
            }
            _ => Err((-32601, "DriveScope does not know this request.")),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
        })
    }
}

/// The skill without the lines at its top that only skill readers need.
fn guide() -> &'static str {
    GUIDE.splitn(3, "---").nth(2).unwrap_or(GUIDE).trim()
}

fn tools() -> Value {
    let tool = |name: &str, title: &str, about: &str, properties: Value, required: &[&str]| {
        json!({"name": name, "title": title, "description": about, "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false}, "annotations": {"title": title, "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}})
    };
    let limit = json!({"type": "integer", "minimum": 1, "maximum": 200, "description": "How many to give, largest first."});
    let offset = json!({"type": "integer", "minimum": 0, "description": "How many to pass over, for the next page."});
    json!([
        tool("list_drives", "List drives", "The drives of this PC with their size, free space and Recycle Bin.", json!({}), &[]),
        tool("scan", "Scan a drive or folder", "Reads the names, sizes and dates in a drive or folder (never what is inside a file) and says what fills it. The other tools answer about the latest scan. If the status is \"running\", call it again with the same path. A finished scan is kept; refresh reads again.", json!({
            "path": {"type": "string", "description": "A full Windows path, such as C:\\ or D:\\Games."},
            "mode": {"type": "string", "enum": ["full", "quick"], "description": "full (usual) reads everything; quick only the personal folders."},
            "refresh": {"type": "boolean", "description": "Scan again although a finished scan of this path is there."}
        }), &["path"]),
        tool("explained", "Explain known space users", "Caches, build output, virtual disks and Windows leftovers in the scan: what each is, its size, whether it can go, and the official steps.", json!({"id": {"type": "string", "description": "Only this one, with more of its places."}}), &[]),
        tool("folder", "Look into a folder", "What is in one folder of the scan, largest first.", json!({
            "path": {"type": "string", "description": "A folder inside the scanned drive or folder."},
            "every_file": {"type": "boolean", "description": "List small files too. Reads that folder again."},
            "limit": limit, "offset": offset
        }), &["path"]),
        tool("large_files", "List large files", "Files over 200 MB in the scan, with their date of last change.", json!({
            "under": {"type": "string", "description": "Only inside this folder."},
            "older_than_months": {"type": "integer", "minimum": 1, "maximum": MONTH_MOST, "description": "Only files not changed for this long."},
            "limit": limit, "offset": offset
        }), &[]),
        tool("applications", "List applications", "Installed programs on a drive: size, publisher, and when Windows last saw them opened. Sizes are measured after a full scan of the drive, otherwise estimates.", json!({
            "drive": {"type": "string", "description": "Such as C:\\. Left out: the scanned drive, or the one Windows is on."},
            "search": {"type": "string", "description": "Part of a name or publisher."},
            "sort": {"type": "string", "enum": ["size", "last_opened"], "description": "last_opened: longest ago first, those without a record at the end."},
            "drivers": {"type": "boolean", "description": "Driver packages instead of programs."},
            "limit": limit, "offset": offset
        }), &[]),
    ])
}

// ---------- arguments ----------
fn page(args: &Value, usual: usize) -> (usize, usize) {
    (args["offset"].as_u64().unwrap_or(0) as usize, args["limit"].as_u64().map_or(usual, |n| n.clamp(1, 200) as usize))
}
fn full_path(v: &Value) -> Result<String, String> {
    let p = v.as_str().unwrap_or("").trim().trim_matches('"');
    let b = p.as_bytes();
    // "C:" means the drive here, as people write it.
    if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' || (b.len() > 2 && !paths::is_absolute(p)) {
        return Err("Give a full path on a drive of this PC, such as C:\\ or D:\\Games.".into());
    }
    let p = resolve(p);
    Ok(format!("{}{}", p[..1].to_uppercase(), &p[1..]))
}
/// A size for people, and the bytes to reckon with.
fn sized(out: &mut Map<String, Value>, bytes: u64) {
    out.insert("size".into(), json!(format::size(bytes)));
    out.insert("bytes".into(), json!(bytes));
}
fn object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}
fn listed(key: &str, all: usize, (from, limit): (usize, usize), rows: Vec<Value>) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("total".into(), json!(all));
    if from + rows.len() < all && limit > 0 {
        out.insert("nextOffset".into(), json!(from + rows.len()));
    }
    out.insert(key.into(), json!(rows));
    out
}

// ---------- scanning ----------
impl Server {
    /// Windows' list of drives as it is now; every path is checked against it.
    fn drives(&self) -> Vec<Drive> {
        let list = drives::list();
        self.app.lock().drives = list.clone();
        list
    }
    fn report(&self) -> Result<Arc<Report>, String> {
        let w = lock(&self.work);
        match (&w.report, &w.running) {
            (Some(r), _) => Ok(r.clone()),
            (None, Some(r)) => Err(format!("The scan of {} is still running. Call scan with this path to wait for it.", r.0)),
            _ => Err("Nothing is scanned yet. Call scan with a drive or folder first.".into()),
        }
    }
    fn list_drives(&self) -> Answer {
        Ok(json!({"drives": self.drives().iter().map(|d| {
            let past = history::past(&self.app, d);
            json!({
                "path": d.root, "name": d.label, "total": format::size(d.total), "used": format::size(d.total.saturating_sub(d.free)), "free": format::size(d.free), "freeBytes": d.free,
                "recycleBin": bin::info(&d.root).and_then(|b| b["bytes"].as_u64()).map(format::size),
                "lastScanInDriveScope": past.first().map(|e| when::date(e.at)),
            })
        }).collect::<Vec<_>>(), "notes": ["Network drives are not listed."]}))
    }
    fn scan(self: &Arc<Self>, args: &Value, id: &Value, token: &Value) -> Answer {
        let began = Instant::now();
        let path = full_path(&args["path"])?;
        let full = match args["mode"].as_str() {
            None | Some("full") => true,
            Some("quick") => false,
            _ => return Err("The mode is full or quick.".into()),
        };
        let same = |p: &str, f: bool| f == full && p.eq_ignore_ascii_case(&path);
        let start = {
            let mut w = lock(&self.work);
            if let Some((p, f, asked)) = &mut w.running {
                if !same(p, *f) {
                    return Err(format!("A scan of {p} is running. Call scan with this path to wait for it, then scan the next one."));
                }
                *asked = id.clone();
                false
            } else if args["refresh"] != true && w.report.as_ref().is_some_and(|r| same(&r.path, r.full) && !r.stats.cancelled) {
                return Ok(w.report.as_ref().map_or(Value::Null, |r| r.summary()));
            } else {
                w.running = Some((path.clone(), full, id.clone()));
                (w.files, w.current, w.failed) = (0, String::new(), None);
                true
            }
        };
        if start {
            if let Err(e) = self.start(&path, full) {
                lock(&self.work).running = None;
                return Err(e);
            }
        }
        let mut told = Instant::now();
        let mut w = lock(&self.work);
        while w.running.is_some() {
            if began.elapsed() >= PATIENCE {
                return Ok(json!({"status": "running", "path": path, "filesSoFar": w.files, "next": "Call scan again with the same path to wait for the result."}));
            }
            w = self.news.wait_timeout(w, Duration::from_millis(250)).unwrap_or_else(|e| e.into_inner()).0;
            if !token.is_null() && told.elapsed() > Duration::from_secs(1) {
                told = Instant::now();
                self.send(&json!({"jsonrpc": "2.0", "method": "notifications/progress", "params": {"progressToken": token, "progress": w.files, "message": format!("{} files, now in {}", format::count(w.files), w.current)}}));
            }
        }
        match (&w.failed, &w.report) {
            (Some(e), _) => Err(e.clone()),
            (None, Some(r)) => Ok(r.summary()),
            _ => Err("The scan ended without a result.".into()),
        }
    }
    fn start(self: &Arc<Self>, path: &str, full: bool) -> Result<(), String> {
        let root = format!("{}\\", &path[..2]);
        let drive = self.drives().into_iter().find(|d| d.root == root).ok_or_else(|| format!("{root} is not a local drive of this PC. Network drives cannot be scanned."))?;
        if std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
            return Err("This is a file. Give the folder it is in.".into());
        }
        let me = self.clone();
        let (scope, mode) = (path.to_owned(), if full { "full" } else { "quick" });
        let heard = move |_: &str, m: &Value| {
            if m["done"] == true {
                let made = if let Some(e) = m["error"].as_str() { Err(e.to_owned()) } else { Ok(Arc::new(me.read(&scope, full, &drive, m))) };
                let mut w = lock(&me.work);
                match made {
                    Ok(r) => w.report = Some(r),
                    Err(e) => w.failed = Some(e),
                }
                w.running = None;
                drop(w);
                me.news.notify_all();
                crate::system::trim_memory();
            } else {
                let mut w = lock(&me.work);
                w.files = m["files"].as_u64().unwrap_or(0);
                w.current = m["current"].as_str().unwrap_or("").to_owned();
            }
            true
        };
        scan::start(heard, self.app.clone(), json!({"root": root, "scope": path, "mode": mode}), 0).map(|_| ())
    }
    /// Turns the engine's last message into a report.
    fn read(&self, path: &str, full: bool, drive: &Drive, m: &Value) -> Report {
        let at = when::now();
        let drive = drives::list().into_iter().find(|d| d.root == drive.root).unwrap_or_else(|| drive.clone());
        let (tree, files, folders) = (Tree::read(&m["tree"]), Row::list(&m["results"]), Row::list(&m["folderResults"]));
        let place = |path: String, size: u64, partial: bool| Found { path, size, folder: true, partial };
        let mut list: Vec<Found> = match &tree {
            Some(t) => (0..t.nodes.len()).map(|i| place(t.path(i), t.nodes[i].size, t.nodes[i].partial)).collect(),
            None => folders.iter().map(|f| place(f.path.clone(), f.size.unwrap_or(0), f.partial)).collect(),
        };
        list.extend(files.iter().filter(|f| !f.cloud).map(|f| Found { path: f.path.clone(), size: f.size.unwrap_or(0), folder: false, partial: false }));
        let markers = actions::markers_present(&self.app, explain::markers_needed(&list)).unwrap_or_default();
        let findings = explain::explain(&list, &markers);
        let tags = findings.iter().flat_map(|f| f.places.iter().map(|p| (explain::key(&p.path), f.signature))).collect();
        let changes = history::summarize(m, Some((&drive.root, drive.total, drive.free)), at).and_then(|now| {
            let past = history::past(&self.app, &drive);
            let before = history::previous_for(&past, &now)?;
            let c = history::compare(before, &now)?;
            let rows = |l: &[Moved]| l.iter().take(5).map(|r| json!({"path": r.path, "change": r.describe()})).collect::<Vec<_>>();
            Some(json!({"since": when::date(before.at), "found": history::amount(c.bytes, false), "driveUsed": c.used.filter(|_| now.whole).map(|n| history::amount(n, false)), "grew": rows(&c.growing), "shrank": rows(&c.shrinking), "sameExclusions": c.same_exclusions}))
        });
        Report {
            path: path.into(), full, at, drive, tree, files, folders, findings, tags,
            stats: Stats::read(m),
            apps: Row::list(&m["applications"]),
            drivers: Row::list(&m["drivers"]),
            unlocated: m["unlocated"].as_u64().unwrap_or(0),
            inventory_error: m["inventoryError"].as_str().unwrap_or("").into(),
            changes: changes.unwrap_or(Value::Null),
        }
    }
}

// ---------- answers about a scan ----------
impl Report {
    fn whole(&self) -> bool {
        self.path.eq_ignore_ascii_case(&self.drive.root)
    }
    /// What DriveScope knows about a place: the catalogue's words, or why it is protected.
    fn about(&self, out: &mut Map<String, Value>, path: &str, folder: bool) {
        let mut at = explain::key(path);
        loop {
            if let Some(&s) = self.tags.get(&at) {
                let s = &explain::catalog()[s];
                out.insert("explained".into(), json!(s.title));
                out.insert("advice".into(), json!(s.badge));
                return;
            }
            let up = paths::parent(&at);
            if up.len() >= at.len() {
                break;
            }
            at = up;
        }
        // The rule is about files, so for a folder it is asked about a file in it.
        let file = if folder { format!("{}\\x", path.trim_end_matches('\\')) } else { path.to_owned() };
        if folder && file.matches('\\').count() < 2 {
            return;
        }
        if let Some(why) = protected_reason(&file) {
            out.insert("protected".into(), json!(why));
        }
    }
    fn place(&self, path: &str, size: u64, folder: bool, partial: bool) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("path".into(), json!(path));
        sized(&mut out, size);
        if partial {
            out.insert("partial".into(), json!(true));
        }
        self.about(&mut out, path, folder);
        out
    }
    fn file(&self, f: &Row) -> Value {
        let mut out = self.place(&f.path, f.size.unwrap_or(0), false, false);
        out.insert("changed".into(), json!(f.modified.map(when::date)));
        if f.cloud {
            out.insert("cloudOnly".into(), json!(true));
        }
        Value::Object(out)
    }
    fn notes(&self) -> Vec<String> {
        let mut notes = facts::reasons(&self.stats, false);
        if self.stats.cancelled {
            notes.insert(0, "The scan was stopped, so all sizes are partial.".into());
        }
        if !self.full {
            notes.push("A quick scan covers only personal folders.".into());
        }
        if !self.stats.exclusions.is_empty() {
            notes.push(format!("The user left these folders out in DriveScope's settings: {}", self.stats.exclusions.join(", ")));
        }
        notes
    }
    /// The largest folders, each with the largest inside it.
    fn largest(&self) -> Vec<Value> {
        let Some(t) = &self.tree else {
            return self.folders.iter().take(15).map(|f| Value::Object(self.place(&f.path, f.size.unwrap_or(0), true, f.partial))).collect();
        };
        let one = |i: u32| {
            let n = &t.nodes[i as usize];
            self.place(&t.path(i as usize), n.size, true, n.partial)
        };
        t.nodes[0].children.iter().take(10).map(|&i| {
            let mut out = one(i);
            let inside: Vec<Value> = t.nodes[i as usize].children.iter().take(4).map(|&c| Value::Object(one(c))).collect();
            if !inside.is_empty() {
                out.insert("inside".into(), json!(inside));
            }
            Value::Object(out)
        }).collect()
    }
    fn summary(&self) -> Value {
        let s = &self.stats;
        let (d, bin) = (&self.drive, bin::info(&self.drive.root).as_ref().and_then(Bin::read));
        let account = facts::reconcile(&d.root, d.total, d.free, s, bin);
        json!({
            "status": if s.cancelled { "stopped" } else { "finished" },
            "path": self.path,
            "mode": if self.full { "full" } else { "quick" },
            "scannedAt": when::full(self.at),
            "drive": {"total": format::size(d.total), "used": format::size(d.total.saturating_sub(d.free)), "free": format::size(d.free), "recycleBin": bin.map(|b| format::size(b.bytes))},
            "found": {"size": format::size(s.bytes), "bytes": s.bytes, "files": s.files, "folders": s.folders},
            "shareOfUsedSpaceFound": account.map(|a| format::percent(a.share)),
            "largestFolders": self.largest(),
            "explained": self.findings.iter().take(12).map(|f| { let g = &explain::catalog()[f.signature]; json!({"id": g.id, "title": g.title, "size": format::size(f.total), "advice": g.badge}) }).collect::<Vec<_>>(),
            "largestFiles": self.files.iter().take(8).map(|f| self.file(f)).collect::<Vec<_>>(),
            "largeFiles": s.large_count,
            "applications": self.apps.len(),
            "changes": self.changes,
            "notes": self.notes(),
            "next": "Call explained for what can be cleaned up and how, folder to look into a folder, large_files and applications for the rest.",
        })
    }
    fn explained(&self, args: &Value) -> Answer {
        let one = args["id"].as_str();
        let list: Vec<&Finding> = self.findings.iter().filter(|f| one.is_none_or(|id| explain::catalog()[f.signature].id == id)).collect();
        if one.is_some() && list.is_empty() {
            return Err("The scan found nothing with this id. Call explained without an id for the list.".into());
        }
        let most = if one.is_some() { 100 } else { 5 };
        let rows: Vec<Value> = list.iter().map(|f| {
            let s = &explain::catalog()[f.signature];
            let mut out = object(json!({
                "id": s.id, "title": s.title, "group": s.group, "what": s.what, "advice": s.badge, "hint": s.hint, "partial": f.partial, "places": f.count,
                "largestPlaces": f.places.iter().take(most).map(|p| json!({"path": p.path, "size": format::size(p.size)})).collect::<Vec<_>>(),
                "steps": s.steps.iter().map(|t| { let mut o = object(json!({"text": t.text})); if !t.command.is_empty() { o.insert("command".into(), json!(t.command)); } if let Some((_, label)) = &t.tool { o.insert("buttonInDriveScope".into(), json!(label)); } Value::Object(o) }).collect::<Vec<_>>(),
            }));
            sized(&mut out, f.total);
            Value::Object(out)
        }).collect();
        Ok(json!({"scan": self.path, "found": rows, "notes": ["Only well-known places are recognised, so other things can be useless too: look at folder, large_files and applications.", "Commands are for the user to run or approve."]}))
    }
    fn large_files(&self, args: &Value) -> Answer {
        let under = if args["under"].is_null() { None } else { Some(full_path(&args["under"])?) };
        if let Some(u) = under.as_ref().filter(|u| !within(&self.path, u)) {
            return Err(format!("{u} is not in the latest scan ({}).", self.path));
        }
        let before = args["older_than_months"].as_u64().map(|n| when::months_before(when::now(), n.clamp(1, MONTH_MOST) as u32));
        let rows: Vec<&Row> = self.files.iter().filter(|f| under.as_ref().is_none_or(|u| within(u, &f.path)) && before.is_none_or(|b| f.modified.is_some_and(|m| m < b))).collect();
        let p = page(args, 25);
        let mut out = listed("files", rows.len(), p, rows.iter().skip(p.0).take(p.1).map(|f| self.file(f)).collect());
        out.insert("together".into(), json!(format::size(rows.iter().filter(|f| !f.cloud).filter_map(|f| f.size).sum())));
        out.insert("notes".into(), json!(["Only files over 200 MB, at most the 2,000 largest. \"changed\" is the last change, not the last use."]));
        Ok(Value::Object(out))
    }
}

impl Server {
    fn folder(&self, r: &Report, args: &Value) -> Answer {
        let path = full_path(&args["path"])?;
        if !within(&r.path, &path) {
            return Err(format!("{path} is not in the latest scan ({}). Scan it first.", r.path));
        }
        let p = page(args, 30);
        let at = r.tree.as_ref().and_then(|t| t.lookup(&path));
        if let (Some(t), Some(i)) = (&r.tree, at) {
            if args["every_file"] != true {
                let here = |f: &&Row| !f.cloud && paths::key(&paths::parent(&f.path)) == paths::key(&path);
                let files: Vec<BigFile> = r.files.iter().filter(here).map(|f| BigFile { name: f.name.clone(), path: f.path.clone(), size: f.size.unwrap_or(0) }).collect();
                let tiles = t.tiles(i, &files);
                let rows = tiles.iter().skip(p.0).take(p.1).map(|k| match k.kind {
                    Kind::Folder => Value::Object(r.place(&t.path(k.index), k.size, true, k.partial)),
                    Kind::File => r.files.iter().find(|f| f.path == k.path).map_or(Value::Null, |f| r.file(f)),
                    _ => json!({"together": k.name, "size": format::size(k.size), "bytes": k.size}),
                }).collect();
                let mut out = r.place(&t.path(i), t.nodes[i].size, true, t.nodes[i].partial);
                out.insert("files".into(), json!(t.nodes[i].files));
                out.extend(listed("contents", tiles.len(), p, rows));
                return Ok(Value::Object(out));
            }
        }
        // Not in the kept tree (small, or no full scan), or every file is wanted: read this folder now.
        let known = match (&r.tree, at) {
            (Some(t), Some(i)) => t.path(i),
            (Some(_), None) => return Err("This folder is not in the scan: it is smaller than 1 MB, was left out, or could not be read.".into()),
            _ => r.folders.iter().find(|f| f.path.eq_ignore_ascii_case(&path)).map(|f| f.path.clone()).ok_or("Only the large folders of a quick scan can be opened. Run a full scan for the others.")?,
        };
        let data = scan::browse(|_, _| true, self.app.clone(), json!(known), 0)?;
        let children = Row::list(&data["children"]);
        let rows = children.iter().skip(p.0).take(p.1).map(|c| if c.item == Item::File { r.file(c) } else { Value::Object(r.place(&c.path, c.size.unwrap_or(0), true, c.partial)) }).collect();
        let mut out = r.place(&known, data["bytes"].as_u64().unwrap_or(0), true, data["skipped"].as_u64().unwrap_or(0) > 0);
        out.insert("files".into(), data["files"].clone());
        out.extend(listed("contents", children.len(), p, rows));
        Ok(Value::Object(out))
    }
    fn applications(&self, args: &Value) -> Answer {
        let report = lock(&self.work).report.clone();
        let root = match args["drive"].as_str() {
            Some(_) => format!("{}\\", &full_path(&args["drive"])?[..2]),
            None => report.as_ref().map_or_else(|| format!("{}\\", std::env::var("SystemDrive").unwrap_or("C:".into())), |r| r.drive.root.clone()),
        };
        let drivers = args["drivers"] == true;
        let (mut rows, unlocated, measured) = match report.filter(|r| r.whole() && r.drive.root == root && r.inventory_error.is_empty()) {
            Some(r) => (if drivers { r.drivers.clone() } else { r.apps.clone() }, r.unlocated, r.full),
            None => {
                self.drives();
                let all = self.app.applications_for(&root)?;
                let mut rows = Row::list(&all[if drivers { "drivers" } else { "apps" }]);
                rows.sort_by_key(|a| std::cmp::Reverse(a.size));
                (rows, all["unlocated"].as_u64().unwrap_or(0), false)
            }
        };
        if let Some(find) = args["search"].as_str().map(str::to_lowercase) {
            rows.retain(|a| a.name.to_lowercase().contains(&find) || a.publisher.to_lowercase().contains(&find));
        }
        let starts = usage::starts();
        let mut rows: Vec<(Row, Option<usage::Use>)> = rows.into_iter().map(|a| { let u = usage::of(&a.name, &a.path, &starts); (a, u) }).collect();
        if args["sort"] == "last_opened" {
            rows.sort_by_key(|(_, u)| u.as_ref().map_or(i64::MAX, |u| u.last));
        }
        let p = page(args, 40);
        let shown = rows.iter().skip(p.0).take(p.1).map(|(a, u)| {
            let mut out = object(json!({"name": a.name, "publisher": a.publisher, "version": a.version, "kind": a.kind, "folder": a.path, "size": a.size.map(format::size), "bytes": a.size, "sizeFrom": a.source, "lastOpened": u.as_ref().map(|u| when::date(u.last))}));
            // Windows keeps a date without a count for some.
            if let Some(u) = u.as_ref().filter(|u| u.times > 0) {
                out.insert("timesOpened".into(), json!(u.times));
            }
            if a.missing {
                out.insert("folderNotFound".into(), json!(true));
            }
            Value::Object(out)
        }).collect();
        let mut out = listed(if drivers { "drivers" } else { "applications" }, rows.len(), p, shown);
        let mut notes = vec!["lastOpened comes from the record Windows keeps of programs started from the Start menu, taskbar, desktop or File Explorer. null means no record, not that it is unused: games started by a launcher and background programs have none.".to_owned(), "Programs can share a folder, so do not add up their sizes. A size covers the install folder only.".to_owned()];
        if !measured {
            notes.push("Sizes are estimates by the installers. A full scan of the drive measures them.".into());
        }
        if unlocated > 0 && !drivers {
            notes.push(format!("{unlocated} more programs do not say where they are installed."));
        }
        out.insert("drive".into(), json!(root));
        out.insert("notes".into(), json!(notes));
        Ok(Value::Object(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assistants_get_the_guide_whole() {
        assert!(guide().starts_with("DriveScope reads"));
        // Some assistants cut a longer text off.
        assert!(guide().len() <= 2048, "{}", guide().len());
        for t in tools().as_array().unwrap() {
            assert_eq!((&t["annotations"]["readOnlyHint"], &t["annotations"]["destructiveHint"]), (&json!(true), &json!(false)));
        }
    }
    #[test]
    fn paths_are_full_ones_on_a_drive() {
        let p = |s: &str| full_path(&json!(s));
        assert_eq!((p("c:").unwrap(), p("d:/Games/../Films\\").unwrap(), p(" \"C:\\\" ").unwrap()), ("C:\\".into(), "D:\\Films".into(), "C:\\".into()));
        for odd in ["", "C", "Games", "\\\\server\\share", "C:x", "é:\\"] {
            assert!(p(odd).is_err(), "{odd}");
        }
    }
    /// This module must stay unable to change anything.
    #[test]
    fn nothing_here_writes_or_removes() {
        let code = include_str!("agent.rs").split("#[cfg(test)]").next().unwrap();
        for call in ["fs::write", "fs::remove", "fs::rename", "fs::copy", "File::create", "trash", "recycle_files", "history::finish", "history::clear", "save_exclusions", "Command::new", "open_tool", "explorer_open"] {
            assert!(!code.contains(call), "{call}");
        }
    }
}
