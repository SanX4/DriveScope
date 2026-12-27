//! What the app remembers between commands. The window can only name files and folders the current scan produced:
//! every command looks them up here, never in what the window sends.
use crate::apps;
use crate::drives::Drive;
use crate::paths::{is_absolute, resolve, within};
use crate::settings;
use drivescope_scan::engine::Controls;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard};

/// A file's identity as it was when the scan's rows were stamped. Compared exactly before anything is recycled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ident {
    pub dev: u32,
    pub ino: u64,
    pub birth: u64,
}
#[derive(Clone)]
pub struct FileRec {
    pub row: Value,
    pub ident: Option<Ident>,
}
pub struct Job {
    pub controls: Arc<Controls>,
    /// The main scan (it can be paused); a folder review is not.
    pub scan: bool,
}

#[derive(Default)]
pub struct Inner {
    pub drives: Vec<Drive>,
    pub files: HashMap<String, FileRec>,
    pub folders: HashSet<String>,
    /// The install folders Windows lists, per drive root: a drive that was looked at before may be on view again.
    pub app_folders: HashMap<String, HashSet<String>>,
    pub detail_files: HashMap<String, FileRec>,
    pub detail_folders: HashSet<String>,
    pub snapshot: Option<Value>,
    pub detail: Option<Value>,
    pub active: Option<Job>,
    /// The newest scan or folder review a Stop was meant for (numbered by the window). Calls can arrive out of order,
    /// so a Stop can come before the job it stops has started; that job then starts already cancelled.
    pub cancelled_job: u64,
    pub busy: bool,
    pub prefs: Option<Value>,
    pub inventory: Option<Vec<Value>>,
    pub test_apps: HashMap<String, Vec<Value>>,
}

pub struct App {
    pub inner: Mutex<Inner>,
    pub data_dir: PathBuf,
    pub seq: AtomicU64,
}

impl Inner {
    /// Makes `controls` the running job. `job` is the window's number for it (0 when it gave none).
    pub fn begin(&mut self, controls: &Arc<Controls>, scan: bool, job: u64) {
        if job != 0 && job <= self.cancelled_job {
            controls.cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.active = Some(Job { controls: controls.clone(), scan });
    }
}

pub struct BusyGuard(Arc<App>);
impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.0.lock().busy = false;
    }
}

impl App {
    pub fn new(data_dir: PathBuf) -> Arc<App> {
        Arc::new(App { inner: Mutex::new(Inner::default()), data_dir, seq: AtomicU64::new(0) })
    }
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn available(&self, root: &str) -> Result<Drive, String> {
        self.lock().drives.iter().find(|d| d.root == root).cloned().ok_or_else(|| "Choose an available drive.".to_owned())
    }
    /// Marks the app busy for one operation (a dialog, a cleanup); refused while a scan or another operation runs.
    pub fn begin_busy(self: &Arc<Self>, refusal: &str) -> Result<BusyGuard, String> {
        let mut g = self.lock();
        if g.active.is_some() || g.busy {
            return Err(refusal.to_owned());
        }
        g.busy = true;
        Ok(BusyGuard(self.clone()))
    }
    fn settings_file(&self) -> PathBuf {
        self.data_dir.join("scan-settings.json")
    }
    fn prefs(&self) -> Result<Value, String> {
        if let Some(p) = self.lock().prefs.clone() {
            return Ok(p);
        }
        let loaded = settings::load(&self.settings_file()).map_err(|e| e.to_string())?;
        self.lock().prefs = Some(loaded.clone());
        Ok(loaded)
    }
    pub fn exclusions(&self, root: &str) -> Result<Vec<String>, String> {
        let drive = self.available(root)?;
        Ok(settings::read_exclusions(&self.prefs()?, &drive))
    }
    pub fn save_exclusions(&self, root: &str, exclusions: &[String]) -> Result<(), String> {
        let drive = self.available(root)?;
        let next = settings::with_exclusions(&self.prefs()?, &drive, exclusions);
        let text = serde_json::to_string_pretty(&next).map_err(|e| e.to_string())?;
        settings::write_atomic(&self.settings_file(), &text).map_err(|e| e.to_string())?;
        self.lock().prefs = Some(next);
        Ok(())
    }
    /// The registered applications and drivers on one drive (the inventory is read once per run of the app).
    pub fn applications_for(&self, root: &str) -> Result<Value, String> {
        self.available(root)?;
        let (all, cached) = {
            let g = self.lock();
            match g.test_apps.get(root) {
                Some(t) => (Some(t.clone()), true),
                None => (g.inventory.clone(), false),
            }
        };
        let all = match all {
            Some(a) => a,
            None => {
                let list = apps::inventory()?;
                self.lock().inventory = Some(list.clone());
                list
            }
        };
        let _ = cached;
        let on = apps::mark_missing(apps::on_drive(&all, root));
        let folders = on.iter().filter_map(|a| a["path"].as_str().map(str::to_owned)).collect();
        self.lock().app_folders.insert(root.to_owned(), folders);
        let is_driver = |a: &Value| a["isDriver"] == true;
        let unlocated = |driver: bool| all.iter().filter(|a| a["path"].as_str().unwrap_or("").is_empty() && is_driver(a) == driver).count();
        Ok(json!({"apps": on.iter().filter(|a| !is_driver(a)).collect::<Vec<_>>(), "drivers": on.iter().filter(|a| is_driver(a)).collect::<Vec<_>>(), "unlocated": unlocated(false), "unlocatedDrivers": unlocated(true)}))
    }
    #[cfg(feature = "verify-hooks")]
    pub fn add_test_drive(&self, root: String, apps: Vec<Value>) -> Value {
        let drive = Drive { root: root.clone(), label: "Test fixture".into(), serial: String::new(), total: 1 << 30, free: 1 << 30 };
        let json = drive.json();
        let mut g = self.lock();
        g.drives.push(drive);
        g.test_apps.insert(root, apps);
        json
    }
}

/// The folder paths in a finished scan's tree (rows: [parent, name, size, files, direct, partial]; row 0 is the scan
/// root named by its full path). A malformed tree gives none: there is then no instant drill-down either.
pub fn tree_paths(tree: &Value) -> Vec<String> {
    let Some(rows) = tree["nodes"].as_array().filter(|r| !r.is_empty() && r.len() <= 25_000) else { return vec![] };
    let mut paths: Vec<String> = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let Some(r) = row.as_array().filter(|r| r.len() >= 6) else { return vec![] };
        let parent = r[0].as_i64();
        let Some(name) = r[1].as_str().filter(|n| !n.is_empty()) else { return vec![] };
        let path = if i == 0 {
            if parent != Some(-1) {
                return vec![];
            }
            name.to_owned()
        } else {
            let Some(p) = parent.filter(|p| *p >= 0 && (*p as usize) < i) else { return vec![] };
            if name.contains(['\\', '/']) {
                return vec![];
            }
            let base = &paths[p as usize];
            if base.ends_with(['\\', '/']) { format!("{base}{name}") } else { format!("{base}\\{name}") }
        };
        paths.push(path);
    }
    paths
}

/// Checks the list sent with "save exclusions" (the caller adds the per-folder checks).
pub fn exclusion_list(root: &str, value: &Value) -> Result<Vec<String>, String> {
    let bad = || "Choose up to 100 folders within this drive; the whole drive cannot be excluded.".to_owned();
    let list = value.as_array().filter(|a| a.len() <= 100).ok_or_else(bad)?;
    let mut out = Vec::new();
    for item in list {
        let p = item.as_str().filter(|p| is_absolute(p) && within(root, p) && resolve(p) != resolve(root)).ok_or_else(bad)?;
        out.push(p.to_owned());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_rows_become_paths() {
        let tree = json!({"nodes": [[-1, "C:\\", 9, 1, 0, 0], [0, "Users", 5, 1, 0, 0], [1, "Bob", 3, 1, 3, 0]]});
        assert_eq!(tree_paths(&tree), vec!["C:\\", "C:\\Users", "C:\\Users\\Bob"]);
        assert!(tree_paths(&json!({"nodes": [[-1, "C:\\", 1, 1, 0, 0], [5, "x", 1, 1, 0, 0]]})).is_empty());
        assert!(tree_paths(&json!({"nodes": [[-1, "C:\\", 1, 1, 0, 0], [0, "a\\b", 1, 1, 0, 0]]})).is_empty());
    }
    #[test]
    fn exclusion_lists_are_checked() {
        assert!(exclusion_list("D:\\", &json!(["D:\\a", "d:\\b\\c"])).is_ok());
        assert!(exclusion_list("D:\\", &json!(["D:\\"])).is_err());
        assert!(exclusion_list("D:\\", &json!(["E:\\a"])).is_err());
        assert!(exclusion_list("D:\\", &json!(["rel"])).is_err());
        assert!(exclusion_list("D:\\", &json!("x")).is_err());
    }
}

#[cfg(test)]
mod job_tests {
    use super::*;
    use std::sync::atomic::Ordering::Relaxed;

    #[test]
    fn a_stop_that_arrives_first_still_stops_its_job_but_not_later_ones() {
        let mut g = Inner::default();
        g.cancelled_job = 3; // Stop for job 3 arrived before job 3 began
        let early = Arc::new(Controls::default());
        g.begin(&early, false, 3);
        assert!(early.cancelled.load(Relaxed));
        let later = Arc::new(Controls::default());
        g.begin(&later, true, 4);
        assert!(!later.cancelled.load(Relaxed));
        let unnumbered = Arc::new(Controls::default());
        g.begin(&unnumbered, true, 0);
        assert!(!unnumbered.cancelled.load(Relaxed));
    }
}
