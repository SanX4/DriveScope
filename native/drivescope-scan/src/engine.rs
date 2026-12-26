//! Scan engine. Produces the same measurements and the same partial/complete rules as the
//! JavaScript scanner (`src/scanner.js`); `test/engine.test.js` runs both on identical fixtures.
//! It reads only directory listings (see `winfs.rs`) and never touches file contents.
use crate::winfs::{Dir, Entry};
use serde_json::{json, Map, Value};
use std::cmp::{Ordering as Cmp, Reverse};
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const LIMIT: usize = 2000;
/// Distinct file IDs remembered to count hardlinks once; past this, names are counted normally. Each one, with
/// the folder nodes the scan keeps for it, costs roughly 100 bytes, so this bounds the helper near 400 MB.
const ID_CAP: usize = 4_000_000;
const EXTENSION_CAP: usize = 5000;
const SHARDS: usize = 64;
const LIGHT_MS: u128 = 700;
const FULL_MS: u128 = 3000;
const KINDS: [&str; 5] = ["Video", "Archives", "Images", "Audio", "Other"];
/// The folder tree sent with a finished full scan (see `build_tree`): at most this many folders, each at least
/// TREE_FLOOR bytes. Same numbers and rules as `src/scanner.js`.
const TREE_CAP: usize = 20_000;
const TREE_FLOOR: u64 = 1024 * 1024;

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
    /// Send the pruned folder tree with the final message (full scans only).
    pub tree: bool,
    /// Overrides the tree's size floor (tests keep every folder with 0).
    pub tree_min_size: Option<u64>,
    /// Overrides the tree's folder cap (tests use a handful instead of TREE_CAP).
    pub tree_cap: usize,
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
            tree: v.get("tree").and_then(Value::as_bool).unwrap_or(false) && mode == "full",
            tree_min_size: v.get("treeMinSize").and_then(Value::as_f64).map(|n| n.max(0.0) as u64),
            tree_cap: number("treeCap", TREE_CAP as u64).max(1) as usize,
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
    fn remove_where(&mut self, doomed: impl Fn(&T) -> bool) {
        let kept: Vec<Reverse<Ranked<T>>> = std::mem::take(&mut self.heap).into_iter().filter(|r| !doomed(&r.0.item)).collect();
        self.heap = BinaryHeap::from(kept);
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
    /// File ID (0 when file IDs are not tracked): lets a hardlinked file's row move to the name that should carry it.
    id: u128,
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
type IdMap<V> = HashMap<u128, V, BuildHasherDefault<IdHasher>>;

/// One name of a hardlinked file, kept when it should carry the file's bytes instead of the name met first.
struct Sighting {
    node: Arc<Node>,
    name: String,
    size: u64,
    allocated: u64,
    modified_ms: i64,
}

/// A file with several names is counted once. The bytes go to the name in the folder whose path sorts first
/// (see `path_cmp`; inside one folder, the name listed first), whichever name a worker happens to meet first.
/// Workers attribute the bytes to the first name met, which keeps the live counters moving; `better` records
/// every later name that sorts ahead, and `resolve_hardlinks` moves the bytes once the scan is complete.
#[derive(Default)]
struct IdShard {
    /// File ID -> the folder currently carrying the bytes, and the size counted there.
    first: IdMap<(Arc<Node>, u64)>,
    better: IdMap<Sighting>,
}

/// Order of folder paths used to pick the name that carries a hardlinked file's bytes: case-insensitive,
/// then exact, comparing UTF-16 code units so the JavaScript scanner (string comparison) agrees.
fn path_cmp(a: &str, b: &str) -> Cmp {
    a.to_lowercase().encode_utf16().cmp(b.to_lowercase().encode_utf16()).then_with(|| a.encode_utf16().cmp(b.encode_utf16()))
}

// ---------- per-directory tree node ----------
struct Node {
    path: String,
    /// The folder's NTFS file ID, or 0 where folders can only be opened by path.
    id: u64,
    parent: Option<Arc<Node>>,
    /// Bytes of the whole subtree once the folder is finished.
    size: AtomicU64,
    /// Bytes of the folder's own files (not its subfolders'); moves with hardlink attribution like `size` does.
    direct: AtomicU64,
    files: AtomicU64,
    /// One for the node's own listing plus one per unfinished child directory.
    pending: AtomicUsize,
    incomplete: AtomicBool,
    shallow: bool,
    is_root: bool,
}
impl Node {
    fn new(path: String, id: u64, parent: Option<Arc<Node>>, shallow: bool, is_root: bool) -> Arc<Node> {
        Arc::new(Node { path, id, parent, size: AtomicU64::new(0), direct: AtomicU64::new(0), files: AtomicU64::new(0), pending: AtomicUsize::new(1), incomplete: AtomicBool::new(shallow), shallow, is_root })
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
    waiting: VecDeque<Arc<Node>>,
    outstanding: usize,
}

struct Shared {
    req: Request,
    controls: Arc<Controls>,
    root_lower: String,
    actual_root_lower: Option<String>,
    dedupe: bool,
    /// The scan root, kept open on an NTFS volume: folders are opened by file ID through it.
    volume: Option<Dir>,
    queue: Mutex<Queue>,
    wake: Condvar,
    files: AtomicU64,
    folders: AtomicU64,
    bytes: AtomicU64,
    skipped: AtomicU64,
    links: AtomicU64,
    excluded: AtomicU64,
    /// How many of the excluded folders are container copies of WinSxS (see `is_container_store`).
    containers: AtomicU64,
    hardlinks: AtomicU64,
    hardlink_bytes: AtomicU64,
    hardlinks_unchecked: AtomicBool,
    large_count: AtomicU64,
    large_bytes: AtomicU64,
    cloud_files: AtomicU64,
    cloud_bytes: AtomicU64,
    allocated_bytes: AtomicU64,
    folder_count: AtomicU64,
    child_file_count: AtomicU64,
    child_folder_count: AtomicU64,
    ids: Vec<Mutex<IdShard>>,
    id_count: AtomicUsize,
    /// Every folder node, kept (only where file IDs are tracked) so folder sizes can be corrected at the end.
    nodes: Mutex<Vec<Arc<Node>>>,
    top_files: Mutex<TopN<FileRow>>,
    top_folders: Mutex<TopN<FolderRow>>,
    /// Browse mode: direct children of the scan root. Files and folders are kept apart so the folder rows can be
    /// rebuilt exactly after hardlink attribution; they are merged when the result is sent.
    children_files: Mutex<TopN<Value>>,
    children_folders: Mutex<TopN<Value>>,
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
    /// Opens a folder of the scan by its file ID, where the scan can do that.
    fn open_id(&self, node: &Node) -> Option<Dir> {
        self.volume.as_ref().filter(|_| node.id != 0)?.open_id(node.id).ok()
    }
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
    /// True the first time a file identity is seen; repeated identities are extra hardlink names. A repeated
    /// name that sorts ahead of the one carrying the bytes is remembered for `resolve_hardlinks`.
    fn first_sight(&self, node: &Arc<Node>, e: &Entry) -> bool {
        let id = e.file_id;
        if !self.dedupe || id == 0 {
            return true;
        }
        let shard = &self.ids[(((id as u64) ^ ((id >> 64) as u64)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 58) as usize % SHARDS];
        let mut guard = shard.lock().unwrap_or_else(|x| x.into_inner());
        let IdShard { first, better } = &mut *guard;
        match first.get(&id) {
            None => {
                if self.id_count.load(Relaxed) >= ID_CAP {
                    self.hardlinks_unchecked.store(true, Relaxed);
                    return true;
                }
                first.insert(id, (node.clone(), e.size));
                self.id_count.fetch_add(1, Relaxed);
                true
            }
            Some((owner, _)) => {
                let carrier = better.get(&id).map_or(owner, |b| &b.node);
                // Two names in one folder: the one listed first (already counted) keeps the bytes.
                if !Arc::ptr_eq(carrier, node) && path_cmp(&node.path, &carrier.path) == Cmp::Less {
                    better.insert(id, Sighting { node: node.clone(), name: e.name.clone(), size: e.size, allocated: e.allocated, modified_ms: e.modified_ms });
                }
                false
            }
        }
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
            self.children_folders.lock().unwrap_or_else(|e| e.into_inner()).add(size, row.path.clone(), row.json());
            self.child_folder_count.fetch_add(1, Relaxed);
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

/// The copy of WinSxS inside a Windows container layer. Windows' container driver (wcifs) keeps a file open for every
/// folder there that any program so much as asks about, and does not let go of it: each scan of one such copy took
/// hundreds of megabytes of Windows' own memory until the next restart, and minutes of time. So a scan does not go in,
/// unless it was started inside.
fn is_container_store(parent_lower: &str, name: &str) -> bool {
    const LAYERS: &str = "\\programdata\\microsoft\\windows\\containers\\layers\\";
    name.eq_ignore_ascii_case("WinSxS")
        && parent_lower.find(LAYERS).and_then(|at| parent_lower[at + LAYERS.len()..].split_once('\\')).is_some_and(|(_, rest)| rest == "files\\windows")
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
    // A folder (or one of its ancestors) may have been replaced by a link after it was queued.
    let is_linked = |dir: &Dir| match (dir.is_link(), dir.final_path(), &sh.actual_root_lower) {
        (Ok(false), Ok(real), Some(actual)) => {
            let expected = format!("{}{}", trim_root(actual), &lower[trim_root(&sh.root_lower).len()..]);
            Some(trim_root(&real.to_lowercase()) != trim_root(&expected))
        }
        (Ok(true), _, _) | (_, _, None) => Some(true),
        _ => None,
    };
    // What opens by file ID counts only as the folder at the expected path; anything else is judged by its path.
    let opened = sh.open_id(node).filter(|dir| is_linked(dir) == Some(false)).map(|dir| (dir, Some(false)));
    let opened = opened.or_else(|| Dir::open(&node.path).ok().map(|dir| {
        let linked = is_linked(&dir);
        (dir, linked)
    }));
    let Some((dir, Some(linked))) = opened else {
        sh.skipped.fetch_add(1, Relaxed);
        node.mark();
        return kids;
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
    let mut dirs: Vec<(u64, String)> = Vec::new();
    let in_container = lower.ends_with("\\files\\windows");
    let result = dir.list(|e: Entry| {
        if sh.cancelled() {
            return false;
        }
        if e.is_dir() {
            if in_container && is_container_store(&lower, &e.name) {
                excluded += 1;
                sh.containers.fetch_add(1, Relaxed);
                node.mark();
                return true;
            }
            let child = join(&node.path, &e.name);
            if sh.req.exclusions.is_empty() || !sh.is_excluded(&child.to_lowercase()) {
                if e.is_link() {
                    links += 1;
                    node.mark();
                } else if !node.shallow {
                    dirs.push((u64::try_from(e.file_id).unwrap_or(0), child));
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
        let repeated = !cloud && !sh.first_sight(node, &e);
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
            let row = FileRow { path: join(&node.path, &e.name), name: e.name, size: e.size, modified: e.modified_ms, kind: KINDS[kind], cloud, allocated: e.allocated, id: if sh.dedupe { e.file_id } else { 0 } };
            if in_children {
                sh.children_files.lock().unwrap_or_else(|x| x.into_inner()).add(row.size, row.path.clone(), row.json(scope));
                sh.child_file_count.fetch_add(1, Relaxed);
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
    node.direct.fetch_add(bytes, Relaxed);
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
        for (id, path) in dirs {
            node.pending.fetch_add(1, Relaxed);
            kids.push(Node::new(path, id, Some(node.clone()), false, false));
        }
    }
    kids
}

/// Half of the workers take the newest folder and half the oldest, so they are spread over the drive. One place that
/// Windows reads slowly (it opens the folders there one after another) then does not hold up every worker.
fn worker(sh: &Shared, newest: bool) {
    let mut local = Local::default();
    let mut retained: Vec<Arc<Node>> = Vec::new();
    let mut flushed = Instant::now();
    loop {
        let node = {
            let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(n) = if newest { q.waiting.pop_back() } else { q.waiting.pop_front() } {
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
        if keeps_nodes(sh) {
            retained.extend(kids.iter().cloned());
        }
        if !kids.is_empty() {
            let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
            q.outstanding += kids.len();
            q.waiting.extend(kids);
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
    if !retained.is_empty() {
        sh.nodes.lock().unwrap_or_else(|e| e.into_inner()).extend(retained);
    }
}

// ---------- hardlink attribution ----------
fn add_to_chain(node: &Arc<Node>, bytes: u64) {
    let mut at = Some(node);
    while let Some(n) = at {
        n.size.fetch_add(bytes, Relaxed);
        at = n.parent.as_ref();
    }
}
// The helpers below run after every worker has finished, so plain load-then-store is race-free.
fn saturating_sub(counter: &AtomicU64, bytes: u64) {
    counter.store(counter.load(Relaxed).saturating_sub(bytes), Relaxed);
}
fn remove_from_chain(node: &Arc<Node>, bytes: u64) {
    let mut at = Some(node);
    while let Some(n) = at {
        saturating_sub(&n.size, bytes);
        at = n.parent.as_ref();
    }
}
/// Replaces `from` with `to` in a total.
fn shift(counter: &AtomicU64, from: u64, to: u64) {
    if to >= from {
        counter.fetch_add(to - from, Relaxed);
    } else {
        saturating_sub(counter, from - to);
    }
}
/// Category index and extension bucket for a file name, as `process` computes them.
fn name_kind(name: &str) -> (usize, String) {
    let lowered = extension(name).to_lowercase();
    let kind = kind_index(&lowered);
    (kind, if lowered.is_empty() { "(none)".to_owned() } else { lowered })
}
/// Moves the bytes of hardlinked files from the name a worker met first to the name that sorts first, so the
/// result does not depend on scan order. Runs once, after every worker has finished.
fn resolve_hardlinks(sh: &Shared) {
    if !sh.dedupe || sh.cancelled() {
        return;
    }
    struct Move {
        id: u128,
        from: Arc<Node>,
        counted: u64,
        to: Sighting,
    }
    let mut moves: Vec<Move> = Vec::new();
    for shard in &sh.ids {
        let mut guard = shard.lock().unwrap_or_else(|e| e.into_inner());
        let IdShard { first, better } = &mut *guard;
        for (id, to) in better.drain() {
            if let Some((from, counted)) = first.get(&id) {
                moves.push(Move { id, from: from.clone(), counted: *counted, to });
            }
        }
    }
    if moves.is_empty() {
        return;
    }
    // Read each affected folder once more to learn the name the bytes were first counted under.
    let mut by_folder: HashMap<*const Node, (Arc<Node>, Vec<usize>)> = HashMap::new();
    for (i, m) in moves.iter().enumerate() {
        by_folder.entry(Arc::as_ptr(&m.from)).or_insert_with(|| (m.from.clone(), Vec::new())).1.push(i);
    }
    // (name, allocated) of the first name listed for each file ID, per move.
    let mut previous: Vec<Option<(String, u64)>> = (0..moves.len()).map(|_| None).collect();
    for (folder, wanted) in by_folder.values() {
        let Some(dir) = sh.open_id(folder).or_else(|| Dir::open(&folder.path).ok()) else { continue };
        let ids: HashMap<u128, usize> = wanted.iter().map(|&i| (moves[i].id, i)).collect();
        let mut left = ids.len();
        let _ = dir.list(|e: Entry| {
            if e.is_dir() || e.is_link() || e.is_cloud() {
                return true;
            }
            if let Some(&i) = ids.get(&e.file_id) {
                if previous[i].is_none() && e.size == moves[i].counted {
                    previous[i] = Some((e.name, e.allocated));
                    left -= 1;
                }
            }
            left > 0
        });
    }
    let mut moved_ids: HashSet<u128> = HashSet::new();
    let mut new_rows: Vec<FileRow> = Vec::new();
    {
        let mut global = sh.global.lock().unwrap_or_else(|e| e.into_inner());
        for (m, was) in moves.iter().zip(previous) {
            // A file that changed or vanished since it was counted keeps its first attribution.
            let Some((old_name, old_allocated)) = was else { continue };
            let (old_kind, old_ext) = name_kind(&old_name);
            let (new_kind, new_ext) = name_kind(&m.to.name);
            let (s0, sc) = (m.counted, m.to.size);
            remove_from_chain(&m.from, s0);
            add_to_chain(&m.to.node, sc);
            saturating_sub(&m.from.direct, s0);
            m.to.node.direct.fetch_add(sc, Relaxed);
            shift(&sh.bytes, s0, sc);
            shift(&sh.hardlink_bytes, sc, s0);
            shift(&sh.allocated_bytes, old_allocated, m.to.allocated);
            global.categories[old_kind] = global.categories[old_kind].saturating_sub(s0);
            global.categories[new_kind] += sc;
            let bucket = |map: &HashMap<String, (u64, u64)>, key: &str| if map.contains_key(key) { key.to_owned() } else { "(other)".to_owned() };
            let old_bucket = bucket(&global.extensions, &old_ext);
            if let Some(entry) = global.extensions.get_mut(&old_bucket) {
                entry.0 = entry.0.saturating_sub(s0);
            }
            let new_bucket = bucket(&global.extensions, &new_ext);
            global.extensions.entry(new_bucket).or_insert((0, 0)).0 += sc;
            if s0 >= sh.req.min_size {
                shift(&sh.large_count, 1, 0);
                shift(&sh.large_bytes, s0, 0);
            }
            if sc >= sh.req.min_size {
                sh.large_count.fetch_add(1, Relaxed);
                sh.large_bytes.fetch_add(sc, Relaxed);
                new_rows.push(FileRow { path: join(&m.to.node.path, &m.to.name), name: m.to.name.clone(), size: sc, modified: m.to.modified_ms, kind: KINDS[new_kind], cloud: false, allocated: m.to.allocated, id: m.id });
            }
            moved_ids.insert(m.id);
        }
    }
    if moved_ids.is_empty() {
        return;
    }
    {
        let mut top = sh.top_files.lock().unwrap_or_else(|e| e.into_inner());
        top.remove_where(|row| row.id != 0 && moved_ids.contains(&row.id));
        for row in new_rows {
            top.add(row.size, row.path.clone(), row);
        }
    }
    // Folder sizes changed along the old and new paths: rebuild every folder row from the corrected nodes.
    *sh.top_folders.lock().unwrap_or_else(|e| e.into_inner()) = TopN::new(LIMIT);
    *sh.children_folders.lock().unwrap_or_else(|e| e.into_inner()) = TopN::new(LIMIT);
    sh.measured.lock().unwrap_or_else(|e| e.into_inner()).clear();
    sh.folder_count.store(0, Relaxed);
    sh.child_folder_count.store(0, Relaxed);
    for node in sh.nodes.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        sh.record(node);
    }
}

/// Folder nodes are kept until the end where file IDs are tracked (hardlink attribution) and when the folder tree was asked for.
fn keeps_nodes(sh: &Shared) -> bool {
    sh.dedupe || sh.req.tree
}

// ---------- folder tree ----------
/// The pruned folder tree, as flat rows `[parent index, name, size, files, own-files bytes, partial (0/1)]` (row 0 is the
/// scan root, named by its full path; parents come before children). It keeps folders of at least TREE_FLOOR bytes, at
/// most TREE_CAP of them. When the cap bites, only folders strictly larger
/// than the first one that did not fit are kept: that needs no tie-break between equal sizes, so this and the JavaScript
/// scanner keep the same folders, and a kept folder's parents (never smaller than it) are always kept as well.
fn build_tree(sh: &Shared) -> Value {
    let nodes = sh.nodes.lock().unwrap_or_else(|e| e.into_inner());
    let Some(top) = nodes.iter().find(|n| n.is_root) else { return Value::Null };
    let floor = sh.req.tree_min_size.unwrap_or(TREE_FLOOR);
    let candidates: Vec<&Arc<Node>> = nodes.iter().filter(|n| !n.is_root && n.size.load(Relaxed) >= floor).collect();
    let mut cut: Option<u64> = None;
    let cap = sh.req.tree_cap;
    if candidates.len() + 1 > cap {
        let mut sizes: Vec<u64> = candidates.iter().map(|n| n.size.load(Relaxed)).collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        cut = Some(sizes[cap - 1]);
    }
    let mut kept: Vec<&Arc<Node>> = candidates.into_iter().filter(|n| cut.map_or(true, |c| n.size.load(Relaxed) > c)).collect();
    // A folder's path is always longer than its parent's, so this puts parents first.
    kept.sort_by(|a, b| a.path.len().cmp(&b.path.len()).then_with(|| a.path.cmp(&b.path)));
    let row = |parent: i64, name: String, n: &Arc<Node>| json!([parent, name, n.size.load(Relaxed), n.files.load(Relaxed), n.direct.load(Relaxed), u8::from(n.incomplete.load(Relaxed))]);
    let mut index: HashMap<*const Node, usize> = HashMap::new();
    index.insert(Arc::as_ptr(top), 0);
    let mut rows = vec![row(-1, top.path.clone(), top)];
    for n in kept {
        let Some(&parent) = n.parent.as_ref().and_then(|p| index.get(&Arc::as_ptr(p))) else { continue };
        index.insert(Arc::as_ptr(n), rows.len());
        rows.push(row(parent as i64, basename(&n.path), n));
    }
    json!({"nodes": rows, "minSize": floor, "folders": nodes.len()})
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
        "containers": sh.containers.load(Relaxed),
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
        if sh.req.tree {
            object.insert("tree".into(), build_tree(sh));
        }
        if sh.req.browse {
            // Each heap holds the largest rows of its kind, so the largest of the union come from their union.
            let mut merged: TopN<Value> = TopN::new(LIMIT);
            for heap in [&sh.children_files, &sh.children_folders] {
                for item in heap.lock().unwrap_or_else(|e| e.into_inner()).sorted() {
                    let (size, path) = (item["size"].as_u64().unwrap_or(0), item["path"].as_str().unwrap_or_default().to_owned());
                    merged.add(size, path, item);
                }
            }
            object.insert("children".into(), Value::Array(merged.sorted()));
            object.insert("childCount".into(), json!(sh.child_file_count.load(Relaxed) + sh.child_folder_count.load(Relaxed)));
        }
    }
    out
}

/// Writes one message as a JSON line to stdout (the helper's protocol). False when the parent went away.
pub fn stdout_sink(value: &Value) -> bool {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, value).is_ok() && out.write_all(b"\n").is_ok() && out.flush().is_ok()
}

/// Runs the scan to completion, printing messages to stdout. Returns the process exit code.
pub fn run(req: Request, controls: Arc<Controls>) -> i32 {
    run_with(req, controls, stdout_sink)
}

/// Everything the workers of one scan share, before the first folder is queued.
fn shared(req: Request, controls: Arc<Controls>) -> Shared {
    let root = req.root.clone();
    let root_dir = Dir::open(&root).ok();
    let actual_root = root_dir.as_ref().and_then(|d| d.final_path().ok());
    let letter = actual_root.as_ref().filter(|p| p.len() >= 3 && p.as_bytes()[1] == b':').map(|p| format!("{}\\", &p[..2]));
    // Ask the opened folder itself, so a network path (\\server\share) or a folder mounted without a drive letter is
    // judged by its own file system; the drive-letter lookup is only the fallback.
    let local = letter.is_some();
    let fs_name = root_dir.as_ref().and_then(|d| d.filesystem_name()).or_else(|| letter.and_then(|l| crate::winfs::filesystem_name(&l)));
    // Not over a network, where a server may refuse file IDs and each refusal costs a round trip.
    let by_id = local && fs_name.as_ref().is_some_and(|f| f.eq_ignore_ascii_case("NTFS"));
    let dedupe = fs_name.is_some_and(|f| f.eq_ignore_ascii_case("NTFS") || f.eq_ignore_ascii_case("ReFS"));
    Shared {
        root_lower: root.to_lowercase(),
        actual_root_lower: actual_root.map(|p| p.to_lowercase()),
        dedupe,
        volume: root_dir.filter(|_| by_id),
        controls,
        queue: Mutex::new(Queue { waiting: VecDeque::new(), outstanding: 0 }),
        wake: Condvar::new(),
        files: AtomicU64::new(0),
        folders: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        skipped: AtomicU64::new(0),
        links: AtomicU64::new(0),
        excluded: AtomicU64::new(0),
        containers: AtomicU64::new(0),
        hardlinks: AtomicU64::new(0),
        hardlink_bytes: AtomicU64::new(0),
        hardlinks_unchecked: AtomicBool::new(false),
        large_count: AtomicU64::new(0),
        large_bytes: AtomicU64::new(0),
        cloud_files: AtomicU64::new(0),
        cloud_bytes: AtomicU64::new(0),
        allocated_bytes: AtomicU64::new(0),
        folder_count: AtomicU64::new(0),
        child_file_count: AtomicU64::new(0),
        child_folder_count: AtomicU64::new(0),
        ids: (0..SHARDS).map(|_| Mutex::new(IdShard::default())).collect(),
        id_count: AtomicUsize::new(0),
        nodes: Mutex::new(Vec::new()),
        top_files: Mutex::new(TopN::new(LIMIT)),
        top_folders: Mutex::new(TopN::new(LIMIT)),
        children_files: Mutex::new(TopN::new(LIMIT)),
        children_folders: Mutex::new(TopN::new(LIMIT)),
        measured: Mutex::new(Vec::new()),
        global: Mutex::new(Local::default()),
        current: Mutex::new(root),
        req,
    }
}

/// Runs the scan to completion, handing every message to `sink`. A sink that returns false (nobody is listening any
/// more) stops the scan instead of leaving it running unobserved. Returns 0.
pub fn run_with(req: Request, controls: Arc<Controls>, mut sink: impl FnMut(&Value) -> bool) -> i32 {
    let mut emit = |value: &Value, controls: &Controls| {
        if !sink(value) {
            controls.cancelled.store(true, Relaxed);
        }
    };
    let (root, threads) = (req.root.clone(), req.threads);
    let sh = shared(req, controls.clone());
    let mut seeds: Vec<Arc<Node>> = vec![Node::new(root.clone(), 0, None, sh.req.quick, true)];
    if sh.req.quick {
        for dir in quick_roots(&sh) {
            seeds.push(Node::new(dir, 0, None, false, false));
        }
    }
    if keeps_nodes(&sh) {
        sh.nodes.lock().unwrap_or_else(|e| e.into_inner()).extend(seeds.iter().cloned());
    }
    {
        let mut q = sh.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.outstanding = seeds.len();
        // Popped last-first, so the drive root (pushed first) is listed first.
        seeds.reverse();
        q.waiting = seeds.into();
    }
    let started = Instant::now();
    let (mut paused_total, mut pause_began): (Duration, Option<Instant>) = (Duration::ZERO, None);
    // `Instant - Duration` can underflow just after boot, so step back defensively.
    let long_ago = Instant::now().checked_sub(Duration::from_secs(60)).unwrap_or_else(Instant::now);
    let (mut last_light, mut last_full) = (Instant::now(), long_ago);
    std::thread::scope(|scope| {
        for i in 0..threads {
            let sh = &sh;
            scope.spawn(move || worker(sh, i % 2 == 0));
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
    resolve_hardlinks(&sh);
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
    fn only_the_winsxs_copy_of_a_container_layer_is_left_out() {
        let windows = r"c:\programdata\microsoft\windows\containers\layers\862b3a2d\files\windows";
        assert!(is_container_store(windows, "WinSxS") && is_container_store(windows, "winsxs"));
        assert!(!is_container_store(windows, "System32"));
        assert!(!is_container_store(r"c:\windows", "WinSxS"));
        assert!(!is_container_store(r"c:\work\files\windows", "WinSxS"));
        assert!(!is_container_store(r"c:\programdata\microsoft\windows\containers\layers\862b3a2d\files\windows\temp", "WinSxS"));
    }
    /// Folders are queued, then something else is put in their place before they are read.
    #[test]
    fn a_folder_replaced_after_it_was_queued_is_never_read_through_a_link() {
        use std::fs;
        let base = std::env::temp_dir().join(format!("ds-replaced-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (root, outside) = (base.join("root"), base.join("outside"));
        for dir in ["root/linked", "root/parent/child", "root/swapped", "root/gone", "root/kept", "outside/child"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        for file in ["root/linked/a", "root/parent/child/a", "root/swapped/a", "root/kept/a"] {
            fs::write(base.join(file), [0; 10]).unwrap();
        }
        for file in ["outside/secret", "outside/child/secret"] {
            fs::write(base.join(file), [0; 7000]).unwrap();
        }
        let junction = |at: &std::path::Path| {
            assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(&outside).output().unwrap().status.success());
        };
        let req = Request::from_json(&json!({"root": root.to_str().unwrap(), "mode": "full"})).unwrap();
        let sh = shared(req, Arc::default());
        let mut local = Local::default();
        let top = Node::new(sh.req.root.clone(), 0, None, false, true);
        let kids = process(&sh, &top, &mut local);
        assert_eq!(kids.len(), 5);
        if sh.volume.is_some() {
            assert!(kids.iter().all(|k| k.id != 0), "this test is about folders opened by file ID");
        }
        let kid = |name: &str| kids.iter().find(|k| k.path.ends_with(name)).unwrap();
        let below = process(&sh, kid("parent"), &mut local);
        // Each original folder still exists elsewhere, so its file ID still opens.
        for name in ["linked", "parent", "swapped"] {
            fs::rename(root.join(name), base.join(format!("{name}-moved"))).unwrap();
        }
        junction(&root.join("linked"));
        junction(&root.join("parent"));
        fs::create_dir(root.join("swapped")).unwrap();
        fs::write(root.join("swapped/new"), [0; 25]).unwrap();
        fs::remove_dir(root.join("gone")).unwrap();
        let mut read = |node: &Arc<Node>| {
            let before = (sh.bytes.load(Relaxed), sh.links.load(Relaxed), sh.skipped.load(Relaxed));
            assert!(process(&sh, node, &mut local).is_empty());
            (sh.bytes.load(Relaxed) - before.0, sh.links.load(Relaxed) - before.1, sh.skipped.load(Relaxed) - before.2)
        };
        assert_eq!(read(kid("linked")), (0, 1, 0), "a link in its place is counted as a link");
        assert_eq!(read(&below[0]), (0, 1, 0), "so is a folder whose parent became a link");
        assert_eq!(read(kid("swapped")), (25, 0, 0), "another real folder in its place is read as it is now");
        assert_eq!(read(kid("gone")), (0, 0, 1), "a deleted folder is counted as not read");
        assert_eq!(read(kid("kept")), (10, 0, 0));
        assert!(kid("linked").incomplete.load(Relaxed) && below[0].incomplete.load(Relaxed) && kid("gone").incomplete.load(Relaxed));
        drop(sh);
        fs::remove_dir(root.join("linked")).unwrap();
        fs::remove_dir(root.join("parent")).unwrap();
        fs::remove_dir_all(&base).unwrap();
    }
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
