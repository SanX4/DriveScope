//! What the engine tests share: folders to scan, the engine's answer, and a plain walk of the same folders to compare it
//! with. The walk uses only the standard library and reads one entry at a time, so it shares no code with the engine.
#![allow(dead_code)]
use drivescope_scan::engine::{run_with, Controls, Request};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// A folder of its own for one test, removed at the end.
pub struct Folder(pub PathBuf);
impl Folder {
    pub fn new(files: &[(&str, usize)]) -> Folder {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("ds-engine-{}-{}", std::process::id(), COUNT.fetch_add(1, Relaxed)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let folder = Folder(dir);
        fill(&folder.0, files);
        folder
    }
    pub fn at(&self, path: &str) -> PathBuf {
        path.split('/').fold(self.0.clone(), |p, part| p.join(part))
    }
    pub fn text(&self, path: &str) -> String {
        if path.is_empty() { self.0.to_str().unwrap().into() } else { self.at(path).to_str().unwrap().into() }
    }
    /// A file of this size that takes no space.
    pub fn sparse(&self, path: &str, size: u64) {
        fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        fs::File::create(self.at(path)).unwrap().set_len(size).unwrap();
    }
    pub fn hardlink(&self, from: &str, to: &str) {
        fs::create_dir_all(self.at(to).parent().unwrap()).unwrap();
        fs::hard_link(self.at(from), self.at(to)).unwrap();
    }
    pub fn junction(&self, at: &str, to: &str) {
        assert!(Command::new("cmd").args(["/c", "mklink", "/J"]).arg(self.at(at)).arg(self.at(to)).output().unwrap().status.success());
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub fn fill(root: &Path, files: &[(&str, usize)]) {
    for (name, size) in files {
        let at = name.split('/').fold(root.to_path_buf(), |p, part| p.join(part));
        if at.parent() != Some(root) {
            fs::create_dir_all(at.parent().unwrap()).unwrap();
        }
        fs::write(at, vec![5u8; *size]).unwrap();
    }
}

/// Runs the engine and gives its last message. Fields of `more` go into the request.
pub fn scan(root: &str, more: Value) -> Value {
    scan_with(root, more, Arc::default(), |_, _| {})
}
pub fn scan_with(root: &str, more: Value, controls: Arc<Controls>, mut heard: impl FnMut(&Value, &Controls)) -> Value {
    let mut request = json!({"root": root, "mode": "full", "minSize": 1, "folderMinSize": 1});
    for (key, value) in more.as_object().unwrap() {
        request[key] = value.clone();
    }
    let (mut last, its) = (Value::Null, controls.clone());
    run_with(Request::from_json(&request).unwrap(), controls, |message| {
        heard(message, &its);
        last = message.clone();
        true
    });
    assert_eq!(last["done"], true, "the last message says that the scan is done");
    last
}

pub type Folders = BTreeMap<String, (u64, u64)>;
#[derive(Default, Debug, PartialEq)]
pub struct Facts {
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub links: u64,
    pub excluded: u64,
    pub hardlinks: u64,
    /// Path: size and time in milliseconds.
    pub rows: BTreeMap<String, (u64, i64)>,
    /// Path: bytes and files below it, for folders that hold any bytes.
    pub sizes: Folders,
    /// Extension: bytes and files.
    pub extensions: BTreeMap<String, (u64, u64)>,
}
const EPOCH_GAP: i64 = 11_644_473_600_000;

/// The plain walk. A file with several names is counted at the name in the folder whose path sorts first, and there at the
/// first name.
pub fn walk(root: &str, exclusions: &[String]) -> Facts {
    let mut out = Facts::default();
    let mut named: BTreeMap<Vec<u8>, Vec<(String, PathBuf)>> = BTreeMap::new();
    let mut found: Vec<(PathBuf, u64, i64)> = vec![];
    let mut todo = vec![PathBuf::from(root)];
    let left_out = |p: &Path| exclusions.iter().any(|e| p.to_str().unwrap().eq_ignore_ascii_case(e));
    while let Some(dir) = todo.pop() {
        out.folders += 1;
        for entry in fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let (path, meta) = (entry.path(), entry.metadata().unwrap());
            if left_out(&path) {
                out.excluded += 1;
            } else if meta.file_attributes() & 0x400 != 0 {
                out.links += 1;
            } else if meta.is_dir() {
                todo.push(path);
            } else {
                // A handle for the attributes, so a file with several names shows its present size and time.
                let meta = fs::metadata(&path).unwrap();
                out.files += 1;
                found.push((path, meta.file_size(), (meta.last_write_time() / 10_000) as i64 - EPOCH_GAP));
            }
        }
    }
    // The names of one file, from Windows' own tool.
    for (path, _, _) in &found {
        let list = Command::new("fsutil").args(["hardlink", "list"]).arg(path).output().unwrap();
        let names = if list.status.success() { list.stdout } else { vec![] };
        if names.iter().filter(|b| **b == b'\n').count() > 1 {
            let mut lines: Vec<&[u8]> = names.split(|b| *b == b'\n').filter(|l| !l.is_empty()).collect();
            lines.sort();
            named.entry(lines.concat()).or_default().push((path.parent().unwrap().to_str().unwrap().to_lowercase(), path.clone()));
        }
    }
    let mut extra = std::collections::BTreeSet::new();
    for names in named.values_mut() {
        names.sort();
        extra.extend(names.iter().skip(1).map(|(_, p)| p.clone()));
    }
    out.hardlinks = extra.len() as u64;
    for (path, size, time) in found {
        let counted = if extra.contains(&path) { 0 } else { size };
        let extension = path.extension().map_or("(none)".into(), |e| format!(".{}", e.to_str().unwrap().to_lowercase()));
        let e = out.extensions.entry(extension).or_default();
        *e = (e.0 + counted, e.1 + 1);
        out.bytes += counted;
        for above in path.ancestors().skip(1).take_while(|p| *p != Path::new(root)) {
            let s = out.sizes.entry(above.to_str().unwrap().into()).or_default();
            *s = (s.0 + counted, s.1 + 1);
        }
        if counted > 0 {
            out.rows.insert(path.to_str().unwrap().into(), (size, time));
        }
    }
    out.sizes.retain(|_, s| s.0 > 0);
    out
}
/// The same facts from the engine's last message.
pub fn facts(m: &Value) -> Facts {
    let n = |k: &str| m[k].as_u64().unwrap_or_else(|| panic!("{k} is missing"));
    let list = |k: &str| m[k].as_array().unwrap().iter();
    let text = |v: &Value| v.as_str().unwrap().to_owned();
    Facts {
        files: n("files"),
        folders: n("folders"),
        bytes: n("bytes"),
        links: n("links"),
        excluded: n("excluded"),
        hardlinks: n("hardlinks"),
        rows: list("results").map(|r| (text(&r["path"]), (r["size"].as_u64().unwrap(), r["modified"].as_f64().unwrap() as i64))).collect(),
        sizes: list("folderResults").map(|r| (text(&r["path"]), (r["size"].as_u64().unwrap(), r["files"].as_u64().unwrap()))).collect(),
        extensions: list("extensions").map(|r| (text(&r["ext"]), (r["bytes"].as_u64().unwrap(), r["count"].as_u64().unwrap()))).collect(),
    }
}
#[track_caller]
pub fn row<'a>(m: &'a Value, list: &str, path: &str) -> &'a Value {
    m[list].as_array().unwrap().iter().find(|r| r["path"] == path || r["name"] == path).unwrap_or_else(|| panic!("{path} is not in {list}"))
}
