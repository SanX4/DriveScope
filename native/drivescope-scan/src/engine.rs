//! Scan engine. Produces the same measurements and the same partial/complete rules as the
//! JavaScript scanner (`src/scanner.js`); `test/engine.test.js` runs both on identical fixtures.
//! It reads only directory listings (see `winfs.rs`) and never touches file contents.
use crate::winfs::{Dir, Entry};
use serde_json::{json, Map, Value};
use std::cmp::{Ordering as Cmp, Reverse};
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const LIMIT: usize = 2000;
/// Distinct file IDs remembered to count hardlinks once; past this, names are counted normally.
const ID_CAP: usize = 6_000_000;
const EXTENSION_CAP: usize = 5000;
const SHARDS: usize = 64;
const LIGHT_MS: u128 = 700;
const FULL_MS: u128 = 3000;
const KINDS: [&str; 5] = ["Video", "Archives", "Images", "Audio", "Other"];

#[derive(Default)]
pub struct Controls {
    pub cancelled: AtomicBool,
    pub paused: AtomicBool,
}

pub struct Request {
    pub root: String,
    pub quick: bool,
    pub home: Option<String>,
    pub quick_roots: Vec<String>,
    pub exclusions: Vec<String>,
    pub app_paths: HashSet<String>,
    pub browse: bool,
    pub min_size: u64,
    pub folder_min_size: u64,
    pub threads: usize,
}

impl Request {
    pub fn from_json(v: &Value) -> Result<Request, String> {
        let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        let list = |key: &str| -> Vec<String> {
            v.get(key)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
                .unwrap_or_default()
        };
        let number = |key: &str, default: u64| v.get(key).and_then(Value::as_f64).map(|n| n.max(0.0) as u64).unwrap_or(default);
        let root = text("root").ok_or("missing root")?;
        let mode = text("mode").ok_or("missing mode")?;
        if mode != "quick" && mode != "full" {
            return Err("Unknown scan mode".into());
        }
        let cpus = std::thread::available_parallelism().map_or(8, |n| n.get());
        Ok(Request {
            root,
            quick: mode == "quick",
            home: text("home"),
            quick_roots: list("quickRoots"),
            exclusions: list("exclusions").into_iter().map(|e| e.to_lowercase()).collect(),
            app_paths: list("appPaths").into_iter().map(|e| e.to_lowercase()).collect(),
            browse: v.get("browse").and_then(Value::as_bool).unwrap_or(false),
            min_size: number("minSize", 200 * 1024 * 1024 + 1),
            folder_min_size: number("folderMinSize", 10 * 1024 * 1024),
            threads: number("threads", (cpus * 2).clamp(8, 16) as u64).clamp(1, 64) as usize,
        })
    }
}

// ---------- bounded "largest N" list ----------
struct Ranked<T> {
    size: u64,
    path: String,
    item: T,
}
impl<T> PartialEq for Ranked<T> {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Cmp::Equal
    }
}
impl<T> Eq for Ranked<T> {}
impl<T> PartialOrd for Ranked<T> {
    fn partial_cmp(&self, o: &Self) -> Option<Cmp> {
        Some(self.cmp(o))
    }
}
impl<T> Ord for Ranked<T> {
    fn cmp(&self, o: &Self) -> Cmp {
        self.size.cmp(&o.size).then_with(|| o.path.cmp(&self.path))
    }
}
struct TopN<T> {
    heap: BinaryHeap<Reverse<Ranked<T>>>,
    limit: usize,
}
impl<T: Clone> TopN<T> {
    fn new(limit: usize) -> Self {
        TopN { heap: BinaryHeap::new(), limit }
    }
    fn add(&mut self, size: u64, path: String, item: T) {
        if self.heap.len() == self.limit {
            if size <= self.heap.peek().map_or(0, |r| r.0.size) {
                return;
            }
            self.heap.pop();
        }
        self.heap.push(Reverse(Ranked { size, path, item }));
    }
    fn sorted(&self) -> Vec<T> {
        let mut rows: Vec<&Ranked<T>> = self.heap.iter().map(|r| &r.0).collect();
        rows.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
        rows.into_iter().map(|r| r.item.clone()).collect()
    }
}

#[derive(Clone)]
struct FileRow {
    path: String,
    name: String,
    size: u64,
    modified: i64,
    kind: &'static str,
    cloud: bool,
    allocated: u64,
}
impl FileRow {
    fn json(&self, scope: &str) -> Value {
        let mut row = json!({"path": self.path, "name": self.name, "size": self.size, "modified": self.modified, "kind": self.kind, "itemType": "file", "scope": scope, "allocated": self.allocated});
        if self.cloud {
            row["cloud"] = Value::Bool(true);
        }
        row
    }
}
#[derive(Clone)]
struct FolderRow {
    path: String,
    name: String,
    size: u64,
    files: u64,
    partial: bool,
}
impl FolderRow {
    fn json(&self) -> Value {
        json!({"path": self.path, "name": self.name, "size": self.size, "files": self.files, "kind": "Folder", "partial": self.partial, "itemType": "folder"})
    }
}

// ---------- hardlink tracking ----------
#[derive(Default)]
struct IdHasher(u64);
impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..chunk.len()].copy_from_slice(chunk);
            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
}
type IdSet = HashSet<u128, BuildHasherDefault<IdHasher>>;

// ---------- per-directory tree node ----------
struct Node {
    path: String,
    parent: Option<Arc<Node>>,
    size: AtomicU64,
    files: AtomicU64,
    /// One for the node's own listing plus one per unfinished child directory.
    pending: AtomicUsize,
    incomplete: AtomicBool,
    shallow: bool,
    is_root: bool,
}
impl Node {
    fn new(path: String, parent: Option<Arc<Node>>, shallow: bool, is_root: bool) -> Arc<Node> {
        Arc::new(Node { path, parent, size: AtomicU64::new(0), files: AtomicU64::new(0), pending: AtomicUsize::new(1), incomplete: AtomicBool::new(shallow), shallow, is_root })
    }
    fn mark(&self) {
        self.incomplete.store(true, Relaxed);
    }
}

#[derive(Default, Clone)]
struct Local {
    categories: [u64; 5],
    extensions: HashMap<String, (u64, u64)>,
}
impl Local {
    fn merge(&mut self, other: &mut Local) {
        for (a, b) in self.categories.iter_mut().zip(other.categories.iter_mut()) {
            *a += std::mem::take(b);
        }
        for (key, (bytes, count)) in other.extensions.drain() {
            let entry = self.extensions.entry(key).or_insert((0, 0));
            entry.0 += bytes;
            entry.1 += count;
        }
    }
}

struct Queue {
    stack: Vec<Arc<Node>>,
    outstanding: usize,
}

struct Shared {
    req: Request,
    controls: Arc<Controls>,
    root_lower: String,
    actual_root_lower: Option<String>,
    dedupe: bool,
    queue: Mutex<Queue>,
    wake: Condvar,
    files: AtomicU64,
    folders: AtomicU64,
    bytes: AtomicU64,
    skipped: AtomicU64,
    links: AtomicU64,
    excluded: AtomicU64,
    hardlinks: AtomicU64,
    hardlink_bytes: AtomicU64,
    hardlinks_unchecked: AtomicBool,
    large_count: AtomicU64,
    large_bytes: AtomicU64,
    cloud_files: AtomicU64,
    cloud_bytes: AtomicU64,
    allocated_bytes: AtomicU64,
    folder_count: AtomicU64,
    child_count: AtomicU64,
    ids: Vec<Mutex<IdSet>>,
    id_count: AtomicUsize,
    top_files: Mutex<TopN<FileRow>>,
    top_folders: Mutex<TopN<FolderRow>>,
    children: Mutex<TopN<Value>>,
    measured: Mutex<Vec<Value>>,
    global: Mutex<Local>,
    current: Mutex<String>,
}

fn join(base: &str, name: &str) -> String {
    if base.ends_with('\\') {
        format!("{base}{name}")
    } else {
        format!("{base}\\{name}")
    }
}
fn basename(path: &str) -> String {
    let trimmed = path.trim_end_matches('\\');
    let name = trimmed.rsplit('\\').next().unwrap_or("");
    // Like Node's path.win32.basename: a bare drive ("C:" or "C:\") has no base name.
    let bytes = name.as_bytes();
    if trimmed.len() == name.len() && bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return String::new();
    }
    name.to_owned()
}
fn extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[i..],
        _ => "",
    }
}
fn kind_index(ext: &str) -> usize {
    match ext {
        ".mp4" | ".mkv" | ".mov" | ".avi" | ".webm" | ".m4v" => 0,
        ".zip" | ".rar" | ".7z" | ".tar" | ".gz" | ".iso" => 1,
        ".jpg" | ".jpeg" | ".png" | ".webp" | ".gif" | ".heic" | ".raw" | ".psd" => 2,
        ".mp3" | ".wav" | ".flac" | ".aac" | ".m4a" => 3,
        _ => 4,
    }
}
fn trim_root(s: &str) -> &str {
    s.trim_end_matches('\\')
}

impl Shared {
    fn cancelled(&self) -> bool {
        self.controls.cancelled.load(Relaxed)
    }
    /// Blocks while paused. Returns false if the scan was cancelled.
    fn wait_if_paused(&self) -> bool {
        while self.controls.paused.load(Relaxed) && !self.cancelled() {
            std::thread::sleep(Duration::from_millis(40));
        }
        !self.cancelled()
    }
    fn is_excluded(&self, lower: &str) -> bool {
        self.req.exclusions.iter().any(|e| {
            lower == e
                || lower.strip_prefix(e.as_str()).is_some_and(|rest| e.ends_with('\\') || rest.starts_with('\\'))
        })
    }
    /// True the first time a file identity is seen; repeated identities are extra hardlink names.
    fn first_sight(&self, id: u128) -> bool {
        if !self.dedupe || id == 0 {
            return true;
        }
        let shard = &self.ids[(((id as u64) ^ ((id >> 64) as u64)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize % SHARDS];
        let mut set = shard.lock().unwrap_or_else(|e| e.into_inner());
        if set.contains(&id) {
            return false;
        }
        if self.id_count.load(Relaxed) >= ID_CAP {
            self.hardlinks_unchecked.store(true, Relaxed);
            return true;
        }
        set.insert(id);
        self.id_count.fetch_add(1, Relaxed);
        true
    }
    fn settle(&self, node: &Arc<Node>) {
        if node.pending.fetch_sub(1, AcqRel) == 1 {
            self.finalize(node.clone());
        }
    }
    fn finalize(&self, mut node: Arc<Node>) {
        loop {
            self.record(&node);
            let Some(parent) = node.parent.clone() else { break };
            parent.size.fetch_add(node.size.load(Relaxed), Relaxed);
            parent.files.fetch_add(node.files.load(Relaxed), Relaxed);
            if node.incomplete.load(Relaxed) {
                parent.mark();
            }
            if parent.pending.fetch_sub(1, AcqRel) == 1 {
                node = parent;
            } else {
                break;
            }
        }
    }
    fn record(&self, node: &Arc<Node>) {
        let (size, files, partial) = (node.size.load(Relaxed), node.files.load(Relaxed), node.incomplete.load(Relaxed));
        let row = FolderRow { path: node.path.clone(), name: basename(&node.path), size, files, partial };
        if self.req.browse && node.parent.as_ref().is_some_and(|p| p.is_root) {
            self.children.lock().unwrap_or_else(|e| e.into_inner()).add(size, row.path.clone(), row.json());
            self.child_count.fetch_add(1, Relaxed);
        }
        if !node.is_root && size >= self.req.folder_min_size {
            self.top_folders.lock().unwrap_or_else(|e| e.into_inner()).add(size, row.path.clone(), row);
            self.folder_count.fetch_add(1, Relaxed);
        }
        if !self.req.app_paths.is_empty() {
            let key = node.path.to_lowercase();
            if self.req.app_paths.contains(&key) {
                self.measured.lock().unwrap_or_else(|e| e.into_inner()).push(json!({"path": key, "size": size, "files": files, "partial": partial}));
            }
        }
    }
}

/// Lists one directory and returns its child directories, or marks the node incomplete.
fn process(sh: &Shared, node: &Arc<Node>, local: &mut Local) -> Vec<Arc<Node>> {
    let mut kids: Vec<Arc<Node>> = Vec::new();
    if !sh.wait_if_paused() {
        node.mark();
        return kids;
    }
    *sh.current.lock().unwrap_or_else(|e| e.into_inner()) = node.path.clone();
    let lower = node.path.to_lowercase();
    if sh.is_excluded(&lower) || !lower.starts_with(trim_root(&sh.root_lower)) {
        sh.excluded.fetch_add(1, Relaxed);
        node.mark();
        return kids;
    }
    let dir = match Dir::open(&node.path) {
        Ok(d) => d,
        Err(_) => {
            sh.skipped.fetch_add(1, Relaxed);
            node.mark();
            return kids;
        }
    };
    // A folder (or one of its ancestors) may have been replaced by a link after it was queued.
    let real = dir.final_path();
    let linked = match (&dir.is_link(), &real, &sh.actual_root_lower) {
        (Ok(false), Ok(real), Some(actual)) => {
            let expected = format!("{}{}", trim_root(actual), &lower[trim_root(&sh.root_lower).len()..]);
            trim_root(&real.to_lowercase()) != trim_root(&expected)
        }
        (Ok(true), _, _) | (_, _, None) => true,
        _ => {
            sh.skipped.fetch_add(1, Relaxed);
            node.mark();
            return kids;
        }
    };
    if linked {
        sh.links.fetch_add(1, Relaxed);
        node.mark();
        return kids;
    }
    let scope = sh.req.root.as_str();
    let (mut files, mut bytes, mut large_count, mut large_bytes) = (0u64, 0u64, 0u64, 0u64);
    let (mut hardlinks, mut hardlink_bytes, mut cloud_files, mut cloud_bytes, mut allocated) = (0u64, 0u64, 0u64, 0u64, 0u64);
    let (mut links, mut excluded) = (0u64, 0u64);
    let mut dirs: Vec<String> = Vec::new();
    let result = dir.list(|e: Entry| {
        if sh.cancelled() {
            return false;
        }
        if e.is_dir() {
            let child = join(&node.path, &e.name);
            if sh.req.exclusions.is_empty() || !sh.is_excluded(&child.to_lowercase()) {
                if e.is_link() {
                    links += 1;
                    node.mark();
                } else if !node.shallow {
                    dirs.push(child);
                }
            } else {
                excluded += 1;
                node.mark();
            }
            return true;
        }
        if e.is_link() {
            links += 1;
            node.mark();
            return true;
        }
        let cloud = e.is_cloud();
        let repeated = !cloud && !sh.first_sight(e.file_id);
        let counted = if repeated || cloud { 0 } else { e.size };
        files += 1;
        bytes += counted;
        if repeated {
            hardlinks += 1;
            hardlink_bytes += e.size;
        }
        if cloud {
            cloud_files += 1;
            cloud_bytes += e.size;
        } else if !repeated {
            allocated += e.allocated;
        }
        let raw = extension(&e.name);
        let lowered;
        let ext: &str = if raw.bytes().any(|b| b.is_ascii_uppercase()) || !raw.is_ascii() {
            lowered = raw.to_lowercase();
            &lowered
        } else {
            raw
        };
        let kind = kind_index(ext);
        local.categories[kind] += counted;
        let key = if ext.is_empty() { "(none)" } else { ext };
        if let Some(entry) = local.extensions.get_mut(key) {
            entry.0 += counted;
            entry.1 += 1;
        } else {
            let slot = if local.extensions.len() >= EXTENSION_CAP { "(other)" } else { key };
            let entry = local.extensions.entry(slot.to_owned()).or_insert((0, 0));
            entry.0 += counted;
            entry.1 += 1;
        }
        let wanted = e.size >= sh.req.min_size && !repeated;
        let in_children = sh.req.browse && node.is_root;
        if wanted || in_children {
            let row = FileRow { path: join(&node.path, &e.name), name: e.name, size: e.size, modified: e.modified_ms, kind: KINDS[kind], cloud, allocated: e.allocated };
            if in_children {
                sh.children.lock().unwrap_or_else(|x| x.into_inner()).add(row.size, row.path.clone(), row.json(scope));
                sh.child_count.fetch_add(1, Relaxed);
            }
            if wanted {
                if !cloud {
                    large_count += 1;
                    large_bytes += e.size;
                }
                sh.top_files.lock().unwrap_or_else(|x| x.into_inner()).add(row.size, row.path.clone(), row);
            }
        }
        true
    });
    match result {
        Ok(()) => {
            sh.folders.fetch_add(1, Relaxed);
        }
        Err(_) => {
            sh.skipped.fetch_add(1, Relaxed);
            node.mark();
        }
    }
    node.files.fetch_add(files, Relaxed);
    node.size.fetch_add(bytes, Relaxed);
    sh.files.fetch_add(files, Relaxed);
    sh.bytes.fetch_add(bytes, Relaxed);
    sh.large_count.fetch_add(large_count, Relaxed);
    sh.large_bytes.fetch_add(large_bytes, Relaxed);
    sh.hardlinks.fetch_add(hardlinks, Relaxed);
    sh.hardlink_bytes.fetch_add(hardlink_bytes, Relaxed);
    sh.cloud_files.fetch_add(cloud_files, Relaxed);
    sh.cloud_bytes.fetch_add(cloud_bytes, Relaxed);
    sh.allocated_bytes.fetch_add(allocated, Relaxed);
    sh.links.fetch_add(links, Relaxed);
    sh.excluded.fetch_add(excluded, Relaxed);
    if sh.cancelled() {
        node.mark();
    } else {
        for path in dirs {
            node.pending.fetch_add(1, Relaxed);
            kids.push(Node::new(path, Some(node.clone()), false, false));
        }
    }
    kids
}

fn worker(sh: &Shared) {
    let mut local = Local::default();
    let mut flushed = Instant::now();
    loop {
        let node = {
            let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(n) = q.stack.pop() {
                    break Some(n);
                }
                if q.outstanding == 0 {
                    break None;
                }
                q = sh.wake.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        let Some(node) = node else { break };
        let kids = process(sh, &node, &mut local);
        if !kids.is_empty() {
            let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.outstanding += kids.len();
            q.stack.extend(kids);
            drop(q);
            sh.wake.notify_all();
        }
        sh.settle(&node);
        {
            let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.outstanding -= 1;
            if q.outstanding == 0 {
                sh.wake.notify_all();
            }
        }
        if flushed.elapsed() > Duration::from_millis(250) {
            sh.global.lock().unwrap_or_else(|e| e.into_inner()).merge(&mut local);
            flushed = Instant::now();
        }
    }
    sh.global.lock().unwrap_or_else(|e| e.into_inner()).merge(&mut local);
}

// ---------- progress output ----------
fn top_extensions(local: &Local) -> (Vec<Value>, usize) {
    let mut list: Vec<(&String, &(u64, u64))> = local.extensions.iter().collect();
    list.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then_with(|| a.0.cmp(b.0)));
    (list.into_iter().take(50).map(|(ext, (bytes, count))| json!({"ext": ext, "bytes": bytes, "count": count})).collect(), local.extensions.len())
}

fn message(sh: &Shared, elapsed_ms: u128, paused: bool, done: bool, light: bool) -> Value {
    let mut out = json!({
        "t": "p",
        "light": light,
        "done": done,
        "files": sh.files.load(Relaxed),
        "folders": sh.folders.load(Relaxed),
        "bytes": sh.bytes.load(Relaxed),
        "skipped": sh.skipped.load(Relaxed),
        "links": sh.links.load(Relaxed),
        "excluded": sh.excluded.load(Relaxed),
        "hardlinks": sh.hardlinks.load(Relaxed),
        "hardlinkBytes": sh.hardlink_bytes.load(Relaxed),
        "hardlinksUnchecked": sh.hardlinks_unchecked.load(Relaxed),
        "largeCount": sh.large_count.load(Relaxed),
        "largeBytes": sh.large_bytes.load(Relaxed),
        "cloudFiles": sh.cloud_files.load(Relaxed),
        "cloudBytes": sh.cloud_bytes.load(Relaxed),
        "allocatedBytes": sh.allocated_bytes.load(Relaxed),
        "current": sh.current.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        "elapsed": elapsed_ms as u64,
        "paused": paused && !done,
        "cancelled": sh.cancelled(),
    });
    if light {
        return out;
    }
    let local = sh.global.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let mut categories = Map::new();
    for (i, name) in KINDS.iter().enumerate() {
        if local.categories[i] > 0 {
            categories.insert((*name).to_owned(), json!(local.categories[i]));
        }
    }
    let scope = sh.req.root.as_str();
    let results: Vec<Value> = sh.top_files.lock().unwrap_or_else(|e| e.into_inner()).sorted().iter().map(|r| r.json(scope)).collect();
    let folders: Vec<Value> = sh.top_folders.lock().unwrap_or_else(|e| e.into_inner()).sorted().iter().map(FolderRow::json).collect();
    let measured: Vec<Value> = sh.measured.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(object) = out.as_object_mut() else { return out };
    object.insert("categories".into(), Value::Object(categories));
    object.insert("results".into(), Value::Array(results));
    object.insert("folderResults".into(), Value::Array(folders));
    object.insert("folderCount".into(), json!(sh.folder_count.load(Relaxed)));
    object.insert("measured".into(), Value::Array(measured));
    if done {
        let (extensions, distinct) = top_extensions(&local);
        object.insert("extensions".into(), Value::Array(extensions));
        object.insert("extensionCount".into(), json!(distinct));
        if sh.req.browse {
            let children = sh.children.lock().unwrap_or_else(|e| e.into_inner()).sorted();
            object.insert("children".into(), Value::Array(children));
            object.insert("childCount".into(), json!(sh.child_count.load(Relaxed)));
        }
    }
    out
}

fn emit(value: &Value, controls: &Controls) {
    let mut out = std::io::stdout().lock();
    if serde_json::to_writer(&mut out, value).is_err() || out.write_all(b"\n").is_err() || out.flush().is_err() {
        // The parent went away: stop scanning instead of running unobserved.
        controls.cancelled.store(true, Relaxed);
    }
}

/// Runs the scan to completion. Returns the process exit code.
pub fn run(req: Request, controls: Arc<Controls>) -> i32 {
    let root = req.root.clone();
    let root_dir = Dir::open(&root).ok();
    let actual_root = root_dir.as_ref().and_then(|d| d.final_path().ok());
    let letter = actual_root.as_ref().filter(|p| p.len() >= 3 && p.as_bytes()[1] == b':').map(|p| format!("{}\\", &p[..2]));
    let dedupe = letter.and_then(|l| crate::winfs::filesystem_name(&l)).is_some_and(|f| f.eq_ignore_ascii_case("NTFS") || f.eq_ignore_ascii_case("ReFS"));
    drop(root_dir);
    let threads = req.threads;
    let sh = Shared {
        root_lower: root.to_lowercase(),
        actual_root_lower: actual_root.map(|p| p.to_lowercase()),
        dedupe,
        controls: controls.clone(),
        queue: Mutex::new(Queue { stack: Vec::new(), outstanding: 0 }),
        wake: Condvar::new(),
        files: AtomicU64::new(0),
        folders: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        skipped: AtomicU64::new(0),
        links: AtomicU64::new(0),
        excluded: AtomicU64::new(0),
        hardlinks: AtomicU64::new(0),
        hardlink_bytes: AtomicU64::new(0),
        hardlinks_unchecked: AtomicBool::new(false),
        large_count: AtomicU64::new(0),
        large_bytes: AtomicU64::new(0),
        cloud_files: AtomicU64::new(0),
        cloud_bytes: AtomicU64::new(0),
        allocated_bytes: AtomicU64::new(0),
        folder_count: AtomicU64::new(0),
        child_count: AtomicU64::new(0),
        ids: (0..SHARDS).map(|_| Mutex::new(IdSet::default())).collect(),
        id_count: AtomicUsize::new(0),
        top_files: Mutex::new(TopN::new(LIMIT)),
        top_folders: Mutex::new(TopN::new(LIMIT)),
        children: Mutex::new(TopN::new(LIMIT)),
        measured: Mutex::new(Vec::new()),
        global: Mutex::new(Local::default()),
        current: Mutex::new(root.clone()),
        req,
    };
    let mut seeds: Vec<Arc<Node>> = vec![Node::new(root.clone(), None, sh.req.quick, true)];
    if sh.req.quick {
        for dir in quick_roots(&sh) {
            seeds.push(Node::new(dir, None, false, false));
        }
    }
    {
        let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.outstanding = seeds.len();
        // Popped last-first, so the drive root (pushed first) is listed first.
        seeds.reverse();
        q.stack = seeds;
    }
    let started = Instant::now();
    let (mut paused_total, mut pause_began): (Duration, Option<Instant>) = (Duration::ZERO, None);
    // `Instant - Duration` can underflow just after boot, so step back defensively.
    let long_ago = Instant::now().checked_sub(Duration::from_secs(60)).unwrap_or_else(Instant::now);
    let (mut last_light, mut last_full) = (Instant::now(), long_ago);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| worker(&sh));
        }
        loop {
            std::thread::sleep(Duration::from_millis(40));
            let paused_now = controls.paused.load(Relaxed) && !sh.cancelled();
            let mut force = false;
            match (paused_now, pause_began) {
                (true, None) => {
                    pause_began = Some(Instant::now());
                    force = true;
                }
                (false, Some(since)) => {
                    paused_total += since.elapsed();
                    pause_began = None;
                }
                _ => {}
            }
            if sh.queue.lock().unwrap_or_else(|e| e.into_inner()).outstanding == 0 {
                break;
            }
            let held = paused_total + pause_began.map_or(Duration::ZERO, |s| s.elapsed());
            let elapsed = started.elapsed().saturating_sub(held).as_millis();
            if force || last_full.elapsed().as_millis() >= FULL_MS {
                emit(&message(&sh, elapsed, paused_now, false, false), &controls);
                last_full = Instant::now();
                last_light = Instant::now();
            } else if last_light.elapsed().as_millis() >= LIGHT_MS {
                emit(&message(&sh, elapsed, paused_now, false, true), &controls);
                last_light = Instant::now();
            }
        }
    });
    let elapsed = started.elapsed().saturating_sub(paused_total).as_millis();
    emit(&message(&sh, elapsed, false, true, false), &controls);
    0
}

/// Personal-folder roots for a Quick scan, mirroring `scanner.js`.
fn quick_roots(sh: &Shared) -> Vec<String> {
    const NAMES: [&str; 6] = ["Downloads", "Documents", "Desktop", "Videos", "Pictures", "Music"];
    let root = sh.req.root.as_str();
    let root_lower = trim_root(&sh.root_lower).to_owned();
    let within = |p: &str| {
        let l = p.to_lowercase();
        l == root_lower || l.strip_prefix(root_lower.as_str()).is_some_and(|r| r.starts_with('\\') || root_lower.ends_with('\\') || r.is_empty())
    };
    let mut roots: Vec<String> = NAMES.iter().map(|n| join(root, n)).collect();
    if let Some(home) = sh.req.home.as_deref().filter(|h| within(h)) {
        roots.extend(NAMES.iter().map(|n| join(home, n)));
        // Other profiles, without walking the whole Users folder.
        if let Ok(users) = Dir::open(&join(root, "Users")) {
            let mut profiles = Vec::new();
            let _ = users.list(|e| {
                if e.is_dir() && !e.is_link() {
                    profiles.push(e.name);
                }
                true
            });
            for profile in profiles {
                for n in NAMES {
                    roots.push(join(&join(&join(root, "Users"), &profile), n));
                }
            }
        }
    }
    roots.extend(sh.req.quick_roots.iter().filter(|p| p.contains(':') && within(p)).cloned());
    // Drop duplicates and any folder nested inside another quick root, so nothing is counted twice.
    let mut keyed: Vec<(String, String)> = roots.into_iter().map(|p| (p.trim_end_matches('\\').to_lowercase(), p)).collect();
    keyed.sort_by(|a, b| a.0.len().cmp(&b.0.len()));
    let mut chosen: Vec<(String, String)> = Vec::new();
    for (key, path) in keyed {
        if key == root_lower || chosen.iter().any(|(c, _)| key == *c || key.strip_prefix(c.as_str()).is_some_and(|r| r.starts_with('\\'))) {
            continue;
        }
        chosen.push((key, path));
    }
    let mut accepted = Vec::new();
    for (key, path) in chosen {
        if sh.is_excluded(&key) {
            sh.excluded.fetch_add(1, Relaxed);
            continue;
        }
        // Only real, ordinary folders are scanned; a missing or linked folder is quietly skipped.
        if matches!(Dir::open(&path).and_then(|d| d.is_link()), Ok(false)) {
            accepted.push(path);
        }
    }
    accepted
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extensions_follow_node_rules() {
        assert_eq!(extension("a.TXT"), ".TXT");
        assert_eq!(extension(".gitignore"), "");
        assert_eq!(extension("noext"), "");
        assert_eq!(extension("a.b.c"), ".c");
    }
    #[test]
    fn kinds_match_the_javascript_buckets() {
        assert_eq!(KINDS[kind_index(".mp4")], "Video");
        assert_eq!(KINDS[kind_index(".iso")], "Archives");
        assert_eq!(KINDS[kind_index(".png")], "Images");
        assert_eq!(KINDS[kind_index(".flac")], "Audio");
        assert_eq!(KINDS[kind_index(".dll")], "Other");
    }
    #[test]
    fn paths_join_and_name_like_node() {
        assert_eq!(join("C:\\", "a"), "C:\\a");
        assert_eq!(join("C:\\a", "b"), "C:\\a\\b");
        assert_eq!(basename("C:\\a\\b"), "b");
        assert_eq!(basename("C:\\"), "");
        assert_eq!(basename("C:"), "");
        assert_eq!(basename("\\\\srv\\share\\"), "share");
    }
    #[test]
    fn top_n_keeps_the_largest_in_order() {
        let mut top = TopN::new(3);
        for n in [7u64, 1, 9, 4, 12, 2] {
            top.add(n, n.to_string(), n);
        }
        assert_eq!(top.sorted(), vec![12, 9, 7]);
    }
    #[test]
    fn request_validates_mode_and_defaults() {
        assert!(Request::from_json(&json!({"root": "C:\\", "mode": "other"})).is_err());
        let r = Request::from_json(&json!({"root": "C:\\", "mode": "full", "exclusions": ["C:\\Keep"]})).unwrap();
        assert_eq!(r.min_size, 209_715_201);
        assert_eq!(r.exclusions, vec!["c:\\keep".to_owned()]);
    }
}
