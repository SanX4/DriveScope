//! The window: what it remembers, and the work behind its drive list, scans and settings. Everything slow runs on
//! another thread (`work`) and comes back to the window's own.
use crate::facts::{Bin, Stats};
use crate::format::{self, plural};
use crate::history;
use crate::keep::Kept;
use crate::prefs::Prefs;
use crate::rows::Row;
use crate::tree::Tree;
use crate::treemap::Rect;
use crate::state::{FileRec, Inner};
use crate::{actions, drives, explain, scan, settings, state, system};
use crate::{Crumb, DriveItem, FactsOfScan, Findings, Label, Listing, Main, MapRow};
use serde_json::{json, Value};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub const MAP: usize = 0;
pub const OVERVIEW: usize = 1;
pub const FILES: usize = 2;
pub const FOLDERS: usize = 3;
pub const APPS: usize = 4;
pub const DRIVERS: usize = 5;
pub const EXPLAINED: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Busy {
    #[default]
    No,
    Scan,
    /// Reading one folder in full.
    Browse,
    /// A dialog, an export or a change of settings.
    Work,
    Clean,
}
/// One folder read in full, with every file in it.
pub struct Detail {
    pub stats: Stats,
    pub rows: Vec<Row>,
    pub found: u64,
    pub partial: bool,
    pub least: usize,
    pub sort: usize,
}
pub struct View {
    pub drives: Vec<drives::Drive>,
    pub drive: Option<usize>,
    /// The volume this view is of (`settings::key`), or empty.
    pub key: String,
    pub tab: usize,
    pub full: bool,
    pub scope: Option<String>,
    pub exclusions: Vec<String>,
    pub busy: Busy,
    pub stopping: bool,
    pub paused: bool,
    /// Numbers each scan and folder review, so Stop names the one it is for.
    pub job: u64,
    /// The job that made these results, and how often they were searched for familiar things: a late answer is only
    /// taken by the view that asked for it.
    pub made: u64,
    pub looks: u64,
    pub stats: Option<Stats>,
    pub tree: Option<Tree>,
    /// The tree folder the map and the Folders tab show; None for the scan root and the list of the largest folders.
    pub node: Option<usize>,
    pub results: Vec<Row>,
    pub folders: Vec<Row>,
    pub apps: Vec<Row>,
    pub drivers: Vec<Row>,
    pub apps_loading: bool,
    pub apps_error: String,
    pub unlocated: u64,
    pub unlocated_drivers: u64,
    pub detail: Option<Detail>,
    pub trail: Vec<String>,
    pub selected: HashSet<String>,
    pub page: usize,
    /// The rows of the page on screen.
    pub on_page: Vec<Row>,
    pub query: String,
    pub kind: usize,
    pub age: usize,
    pub least: [usize; 7],
    pub sort: [usize; 7],
    pub bin: Option<Bin>,
    pub history: Option<history::Overview>,
    pub all_changes: bool,
    pub all_past: bool,
    pub clearing: bool,
    pub findings: Option<Vec<explain::Finding>>,
    /// Path key to the finding's place in the catalogue.
    pub tags: HashMap<String, usize>,
    pub open: HashSet<usize>,
    pub open_places: HashSet<usize>,
    pub sunburst: bool,
    pub rings: usize,
    pub arcs: Vec<crate::sunburst::Arc>,
    pub rects: Vec<Rect>,
    pub lit: Option<usize>,
    /// How far each arc is lit, on its way to what `lit` asks, and when that was last moved on.
    pub glow: Vec<crate::morph::Glow>,
    pub lit_at: Option<std::time::Instant>,
    /// The map's room changed while it moved, so it is laid out again when it stops.
    pub stale: bool,
    pub focus: Option<usize>,
    pub keyboard: bool,
    pub gauge: f64,
    pub anim: Option<crate::map::Anim>,
}
impl Default for View {
    fn default() -> View {
        View {
            drives: vec![], drive: None, key: String::new(), tab: MAP, full: true, scope: None, exclusions: vec![], busy: Busy::No, stopping: false, paused: false, job: 0, made: 0, looks: 0,
            stats: None, tree: None, node: None, results: vec![], folders: vec![], apps: vec![], drivers: vec![], apps_loading: false, apps_error: String::new(), unlocated: 0, unlocated_drivers: 0,
            detail: None, trail: vec![], selected: HashSet::new(), page: 0, on_page: vec![], query: String::new(), kind: 0, age: 0,
            least: [0, 0, 3, 1, 0, 0, 0], sort: [0; 7],
            bin: None, history: None, all_changes: false, all_past: false, clearing: false, findings: None, tags: HashMap::new(), open: HashSet::new(), open_places: HashSet::new(),
            sunburst: true, rings: 3, arcs: vec![], rects: vec![], lit: None, glow: vec![], lit_at: None, stale: false, focus: None, keyboard: false, gauge: 0.0, anim: None,
        }
    }
}
impl View {
    pub fn drive(&self) -> Option<&drives::Drive> {
        self.drive.and_then(|i| self.drives.get(i))
    }
    /// The finished scan's figures.
    pub fn done(&self) -> Option<&Stats> {
        self.stats.as_ref().filter(|s| s.done)
    }
    /// Forgets everything the last scan found.
    fn forget(&mut self) {
        let keep = std::mem::take(self);
        *self = View {
            drives: keep.drives, drive: keep.drive, key: keep.key, tab: keep.tab, full: keep.full, scope: keep.scope, exclusions: keep.exclusions, job: keep.job,
            apps: keep.apps, drivers: keep.drivers, apps_loading: keep.apps_loading, apps_error: keep.apps_error, unlocated: keep.unlocated, unlocated_drivers: keep.unlocated_drivers,
            query: keep.query, kind: keep.kind, age: keep.age, least: keep.least, sort: keep.sort, open: keep.open, sunburst: keep.sunburst, rings: keep.rings, gauge: keep.gauge, ..View::default()
        };
    }
    /// What a drive's results are left with while another drive is on view: everything the scan found and the folder
    /// shown, but nothing chosen and nothing that moves.
    fn rest(&mut self) {
        (self.detail, self.lit, self.lit_at, self.focus, self.anim, self.clearing) = (None, None, None, None, None, false);
        self.trail.clear();
        self.selected.clear();
        self.on_page.clear();
        self.arcs.clear();
        self.rects.clear();
        self.glow.clear();
        self.page = 0;
    }
    /// Takes over what belongs to the window and not to one drive.
    fn follow(&mut self, last: &mut View) {
        self.drives = std::mem::take(&mut last.drives);
        self.query = std::mem::take(&mut last.query);
        (self.tab, self.full, self.job, self.kind, self.age, self.least, self.sort) = (last.tab, last.full, last.job, last.kind, last.age, last.least, last.sort);
        (self.sunburst, self.rings, self.gauge, self.keyboard) = (last.sunburst, last.rings, last.gauge, last.keyboard);
    }
}

/// The results of a drive that is not on view: what the window shows, and what every command is checked against. The two
/// always move together, so a file can only be chosen from the scan that is on screen.
struct Shelf {
    view: View,
    files: HashMap<String, FileRec>,
    folders: HashSet<String>,
    snapshot: Option<Value>,
}

/// Puts the results on view away and brings up what is kept of drive `i`. True when there was something.
fn swap(v: &mut View, shelf: &mut HashMap<String, Shelf>, g: &mut Inner, i: usize) -> bool {
    let key = v.drives.get(i).map_or(String::new(), settings::key);
    let next = shelf.remove(&key);
    let back = next.is_some();
    let next = next.unwrap_or_else(|| Shelf { view: View::default(), files: HashMap::new(), folders: HashSet::new(), snapshot: None });
    let mut last = std::mem::replace(v, next.view);
    v.follow(&mut last);
    v.drive = (i < v.drives.len()).then_some(i);
    v.key = key;
    let (files, folders, snapshot) = (std::mem::replace(&mut g.files, next.files), std::mem::replace(&mut g.folders, next.folders), std::mem::replace(&mut g.snapshot, next.snapshot));
    // One folder read in full belongs to the view that was left.
    g.detail_files.clear();
    g.detail_folders.clear();
    g.detail = None;
    if last.done().is_some() && !last.key.is_empty() {
        last.rest();
        shelf.insert(std::mem::take(&mut last.key), Shelf { view: last, files, folders, snapshot });
    }
    back
}

/// The lists on screen. They are changed in place, so the keyboard keeps its row when one line changes.
#[derive(Default)]
pub struct Models {
    pub drives: Rc<VecModel<DriveItem>>,
    pub crumbs: Rc<VecModel<Crumb>>,
    pub rows: Rc<VecModel<MapRow>>,
    pub labels: Rc<VecModel<Label>>,
    pub exclusions: Rc<VecModel<SharedString>>,
    pub lines: Rc<VecModel<crate::Line>>,
    pub account: Rc<VecModel<crate::Fact>>,
    pub reasons: Rc<VecModel<SharedString>>,
    pub types: Rc<VecModel<crate::TypeLine>>,
    pub grew: Rc<VecModel<crate::ChangeLine>>,
    pub shrank: Rc<VecModel<crate::ChangeLine>>,
    pub details: Rc<VecModel<crate::Fact>>,
    pub past: Rc<VecModel<crate::PastLine>>,
    pub result: Rc<VecModel<crate::Fact>>,
    pub findings: Rc<VecModel<crate::FindingLine>>,
}
impl Models {
    fn show(&self, ui: &Main) {
        fn on<T: Clone + 'static>(m: &Rc<VecModel<T>>) -> ModelRc<T> {
            ModelRc::from(m.clone())
        }
        ui.set_drives(on(&self.drives));
        ui.set_crumbs(on(&self.crumbs));
        ui.set_rows(on(&self.rows));
        ui.set_labels(on(&self.labels));
        ui.set_exclusions(on(&self.exclusions));
        ui.set_result_facts(on(&self.result));
        ui.global::<Listing>().set_lines(on(&self.lines));
        ui.global::<Findings>().set_list(on(&self.findings));
        let f = ui.global::<FactsOfScan>();
        f.set_account(on(&self.account));
        f.set_reasons(on(&self.reasons));
        f.set_types(on(&self.types));
        f.set_grew(on(&self.grew));
        f.set_shrank(on(&self.shrank));
        f.set_details(on(&self.details));
        f.set_past(on(&self.past));
    }
}
/// Makes `model` hold `new`, touching only the rows that differ.
pub fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, new: Vec<T>) {
    if new.is_empty() || model.row_count() == 0 {
        if new.len() != model.row_count() {
            model.set_vec(new);
        }
        return;
    }
    let len = new.len();
    for (i, row) in new.into_iter().enumerate() {
        if i >= model.row_count() {
            model.push(row);
        } else if model.row_data(i).as_ref() != Some(&row) {
            model.set_row_data(i, row);
        }
    }
    while model.row_count() > len {
        model.remove(model.row_count() - 1);
    }
}

pub struct Window {
    ui: slint::Weak<Main>,
    pub view: RefCell<View>,
    /// The other drives scanned since the window opened, by volume.
    shelf: RefCell<HashMap<String, Shelf>>,
    pub prefs: Cell<Prefs>,
    /// The first drive list has been shown.
    opened: Cell<bool>,
    pub models: Models,
    pub app: Arc<state::App>,
    /// Runs the map's animation.
    pub timer: Timer,
    pub clear_timer: Timer,
    /// The picture a moving map shows and the one before it, to draw the next into.
    pub frames: Cell<(Option<crate::map::Picture>, Option<crate::map::Picture>)>,
    /// The kind of map and its rings, for the next run.
    pub look_file: Kept,
    /// The size and scale the map was last laid out for.
    pub drawn: Cell<(f32, f32, f32)>,
    pub still: Cell<bool>,
    pub palette: RefCell<crate::chart::Palette>,
    pub zoom: Cell<f32>,
    pub update: RefCell<crate::news::Update>,
    pub update_timer: Timer,
}
thread_local!(static WINDOW: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) });

/// Runs `f` on the window's thread. False when the window is gone.
pub fn tell(f: impl FnOnce(&Rc<Window>) + Send + 'static) -> bool {
    slint::invoke_from_event_loop(move || {
        if let Some(w) = WINDOW.with(|w| w.borrow().clone()) {
            f(&w);
        }
    })
    .is_ok()
}

/// What a scan message holds, read on the scan's thread.
struct Heard {
    stats: Stats,
    light: bool,
    paused: bool,
    current: String,
    lists: Option<Lists>,
    tree: Option<Tree>,
}
struct Lists {
    results: Vec<Row>,
    folders: Vec<Row>,
    apps: Vec<Row>,
    drivers: Vec<Row>,
    unlocated: u64,
    unlocated_drivers: u64,
    error: String,
}
fn read(m: &Value) -> Heard {
    let light = m["light"] == true;
    Heard {
        stats: Stats::read(m),
        light,
        paused: m["paused"] == true,
        current: m["current"].as_str().unwrap_or("").into(),
        lists: (!light).then(|| Lists {
            results: Row::list(&m["results"]),
            folders: Row::list(&m["folderResults"]),
            apps: Row::list(&m["applications"]),
            drivers: Row::list(&m["drivers"]),
            unlocated: m["unlocated"].as_u64().unwrap_or(0),
            unlocated_drivers: m["unlocatedDrivers"].as_u64().unwrap_or(0),
            error: m["inventoryError"].as_str().unwrap_or("").into(),
        }),
        tree: Tree::read(&m["tree"]),
    }
}

/// The drives Windows lists now, which every later check of a path is made against.
fn list_drives(app: &Arc<state::App>) -> Vec<drives::Drive> {
    #[cfg(feature = "verify-hooks")]
    if let Ok(root) = std::env::var("DRIVESCOPE_TEST_ROOT") {
        app.lock().drives.clear();
        let apps = std::env::var("DRIVESCOPE_TEST_APPS").ok().and_then(|t| serde_json::from_str::<Vec<Value>>(&t).ok()).unwrap_or_default();
        app.add_test_drive(root, apps);
        let mut g = app.lock();
        // What the drive is called and how full it is: `{"label", "total", "free"}`, for the pictures in the README.
        let says = std::env::var("DRIVESCOPE_TEST_DRIVE").ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or_default();
        g.drives[0].total = says["total"].as_u64().unwrap_or(4 << 30);
        g.drives[0].free = says["free"].as_u64().unwrap_or(3 << 30);
        if let Some(label) = says["label"].as_str() {
            g.drives[0].label = label.into();
        }
        return g.drives.clone();
    }
    let list = drives::list();
    app.lock().drives = list.clone();
    list
}

impl Window {
    pub fn new(ui: &Main, app: Arc<state::App>) -> Rc<Window> {
        let look_file = Kept::new(app.data_dir.join("view-settings.json"));
        let w = Rc::new(Window {
            ui: ui.as_weak(), view: RefCell::default(), shelf: RefCell::default(), prefs: Cell::default(), opened: Cell::new(false), models: Models::default(), app, timer: Timer::default(), clear_timer: Timer::default(),
            look_file, frames: Cell::default(), drawn: Cell::default(), still: Cell::new(!system::animations_on()), palette: RefCell::default(), zoom: Cell::new(1.0),
            update: RefCell::default(), update_timer: Timer::default(),
        });
        w.models.show(ui);
        WINDOW.with(|a| *a.borrow_mut() = Some(w.clone()));
        w
    }
    pub fn ui(&self) -> Main {
        self.ui.unwrap()
    }
    /// Runs `f` on a thread of its own and `then` with its answer on this one.
    pub fn work<T: Send + 'static>(self: &Rc<Self>, f: impl FnOnce(&Arc<state::App>) -> Result<T, String> + Send + 'static, then: impl FnOnce(&Rc<Window>, Result<T, String>) + Send + 'static) {
        let app = self.app.clone();
        std::thread::spawn(move || {
            let answer = catch_unwind(AssertUnwindSafe(|| f(&app))).unwrap_or_else(|_| Err("The operation stopped unexpectedly.".into()));
            tell(move |w| then(w, answer));
        });
    }
    pub fn notice(&self, text: impl Into<SharedString>) {
        self.ui().set_notice(text.into());
    }

    /// Everything the window shows, except the drive list, brought up to date.
    pub fn show(self: &Rc<Self>) {
        self.controls();
        self.kept();
        self.crumbs();
        let tab = self.view.borrow().tab;
        if tab == MAP {
            self.map();
        } else if (FILES..=DRIVERS).contains(&tab) {
            self.list();
        }
        self.overview();
        self.explained();
    }
    /// The buttons and the lines of text around the views.
    pub fn controls(&self) {
        let (ui, v) = (self.ui(), self.view.borrow());
        let busy = v.busy != Busy::No;
        ui.set_busy(busy);
        ui.set_scanning(v.busy == Busy::Scan);
        ui.set_paused(v.paused);
        ui.set_stopping(v.stopping);
        ui.set_full(v.full);
        ui.set_tab(v.tab as i32);
        ui.set_selected(v.drive.map_or(-1, |i| i as i32));
        ui.set_can_scan(v.drive.is_some() && !matches!(v.busy, Busy::Work | Busy::Clean) && !v.stopping);
        ui.set_scan_text(match v.busy {
            Busy::Scan | Busy::Browse if v.stopping => "Stopping…",
            Busy::Scan => "Stop scan",
            Busy::Browse => "Stop folder scan",
            _ if v.scope.is_some() => "Scan folder",
            _ => "Scan drive",
        }.into());
        let n = |rows: usize| -> SharedString { if rows == 0 { SharedString::new() } else { format::count(rows as u64).into() } };
        ui.set_n_files(n(v.results.len()));
        ui.set_n_folders(n(v.folders.len()));
        ui.set_n_apps(n(v.apps.len()));
        ui.set_n_drivers(n(v.drivers.len()));
        ui.set_n_found(n(v.findings.as_ref().map_or(0, Vec::len)));
        ui.set_scoped(v.scope.is_some());
        ui.set_scope_text(v.scope.as_deref().unwrap_or("Entire selected drive").into());
        ui.set_mode_note(match (v.full, v.scope.is_some()) {
            (false, true) => "Quick scan: this folder's direct files and the standard personal folders in it. Full scan reads every accessible subfolder.",
            (false, false) => "Quick scan: your personal folders and the drive root. Full scan reads every accessible folder.",
            (true, true) => "Full scan: every accessible folder in this location.",
            (true, false) => "Full scan: every accessible folder on this drive.",
        }.into());
        sync(&self.models.exclusions, v.exclusions.iter().map(|e| e.as_str().into()).collect());
        if let Some(d) = v.drive() {
            ui.set_heading(format::name(&format!("{} ({})", d.label, &d.root[..2])));
            ui.set_summary(format!("{} used of {} · {} free", format::size(d.total.saturating_sub(d.free)), format::size(d.total), format::size(d.free)).into());
        }
        if v.busy != Busy::Scan && v.busy != Busy::Browse {
            ui.set_progress(-1.0);
            ui.set_detail_line(self.place_line(&v).into());
        }
    }
    /// The quiet line at the bottom: the folder on the map, otherwise what was scanned.
    fn place_line(&self, v: &View) -> String {
        if v.tab == MAP {
            if let Some(t) = &v.tree {
                let at = v.node.unwrap_or(0);
                return format!("{} · {}", t.path(at), crate::lists::node_summary(t, at));
            }
        }
        v.stats.as_ref().map_or(String::new(), |s| {
            let out = s.exclusions.len() as u64;
            format!("{} scan of {}{}", if s.full { "Full" } else { "Quick" }, s.scope, if out > 0 { format!(" · {} excluded", plural(out, "folder")) } else { String::new() })
        })
    }

    // ---------- drives ----------
    pub fn refresh(self: &Rc<Self>) {
        if self.view.borrow().busy != Busy::No {
            return;
        }
        if self.view.borrow().drives.is_empty() {
            self.ui().set_no_drives("Loading drives…".into());
        }
        self.work(|app| Ok(list_drives(app)), |w, list| {
            let list = list.unwrap_or_default();
            let keep = w.view.borrow().key.clone();
            w.ui().set_no_drives(if list.is_empty() { "No local drives available." } else { "" }.into());
            let at = list.iter().position(|d| settings::key(d) == keep);
            let letter = |d: &drives::Drive| d.root.chars().next();
            let first = w.prefs.get().drive.filter(|_| w.prefs.get().last).and_then(|c| list.iter().position(|d| letter(d) == Some(c))).unwrap_or(0);
            w.take_drives(list);
            match at {
                Some(i) => {
                    w.view.borrow_mut().drive = Some(i);
                    w.controls();
                    w.idle_gauge();
                }
                None => {
                    // The drive that was on view is gone, or none was yet.
                    w.view.borrow_mut().drive = None;
                    w.choose(first);
                }
            }
            if !w.opened.replace(true) && w.prefs.get().auto {
                w.scan();
            }
        });
    }
    fn take_drives(&self, list: Vec<drives::Drive>) {
        self.view.borrow_mut().drives = list;
        self.cards();
    }
    /// The drive list, with a mark on the drives whose results are at hand.
    fn cards(&self) {
        let (v, shelf) = (self.view.borrow(), self.shelf.borrow());
        sync(&self.models.drives, v.drives.iter().map(|d| {
            let key = settings::key(d);
            let scanned = if key == v.key { v.stats.as_ref().is_some_and(|s| s.done) } else { shelf.contains_key(&key) };
            let (used, letter) = (d.total.saturating_sub(d.free) as f64 / d.total.max(1) as f64, &d.root[..2]);
            let free = format!("{} free of {}", format::size(d.free), format::size(d.total));
            DriveItem { spoken: format!("{letter} {}, {free}{}", d.label, if scanned { ", scanned" } else { "" }).into(), scanned, root: d.root.as_str().into(), letter: letter.into(), label: format::name(&d.label), free: free.into(), used: used as f32 }
        }).collect());
    }
    /// Another drive. The results of the one left are kept, and come back when it is chosen again.
    pub fn choose(self: &Rc<Self>, i: usize) {
        let ui = self.ui();
        {
            let v = self.view.borrow();
            if v.busy != Busy::No || (v.drive == Some(i) && i < v.drives.len()) {
                return;
            }
        }
        self.halt();
        let back = swap(&mut self.view.borrow_mut(), &mut self.shelf.borrow_mut(), &mut self.app.lock(), i);
        ui.set_result_open(false);
        let Some(drive) = self.view.borrow().drive().cloned() else {
            ui.set_elapsed(SharedString::new());
            ui.set_heading("Choose a drive".into());
            ui.set_summary(SharedString::new());
            return self.show();
        };
        match self.app.exclusions(&drive.root) {
            Ok(list) => self.view.borrow_mut().exclusions = list,
            Err(e) => self.notice(format!("Could not load exclusions: {e}")),
        }
        let last = drive.root.chars().next();
        if self.prefs.get().drive != last {
            self.prefer(|p| p.drive = last);
        }
        ui.global::<Listing>().set_top(0.0);
        ui.global::<Findings>().set_top(0.0);
        if back {
            let (line, elapsed, looked) = {
                let v = self.view.borrow();
                let s = v.stats.as_ref();
                (s.map_or(String::new(), ended), s.map_or(0, |s| s.elapsed), v.findings.is_some())
            };
            ui.set_status(line.into());
            ui.set_elapsed(format::seconds(elapsed).into());
            self.show();
            self.return_map();
            self.play();
            if !looked {
                self.find_familiar();
            }
            return;
        }
        ui.set_elapsed(SharedString::new());
        ui.set_status(format!("Ready to scan {}", drive.root).into());
        self.view.borrow_mut().apps_loading = true;
        self.show();
        self.idle_gauge();
        let root = drive.root.clone();
        self.work(
            move |app| app.applications_for(&root).map(|data| (Row::list(&data["apps"]), Row::list(&data["drivers"]), data["unlocated"].as_u64().unwrap_or(0), data["unlocatedDrivers"].as_u64().unwrap_or(0))),
            move |w, answer| {
                {
                    let mut v = w.view.borrow_mut();
                    // Another drive, or a scan whose own list is newer.
                    if v.drive().is_none_or(|d| d.root != drive.root) || v.busy == Busy::Scan || v.stats.is_some() {
                        return;
                    }
                    v.apps_loading = false;
                    match answer {
                        Ok((apps, drivers, unlocated, unlocated_drivers)) => (v.apps, v.drivers, v.unlocated, v.unlocated_drivers) = (apps, drivers, unlocated, unlocated_drivers),
                        Err(e) => v.apps_error = format!("Application inventory unavailable. {e}"),
                    }
                }
                w.show();
            },
        );
    }

    /// Changes the view a scan's results are in, wherever it is now. False when they are gone.
    fn with_results(&self, key: &str, made: u64, f: impl FnOnce(&mut View)) -> bool {
        let good = |v: &View| v.key == key && v.made == made && v.stats.is_some();
        let mut v = self.view.borrow_mut();
        if good(&v) {
            f(&mut v);
            return true;
        }
        match self.shelf.borrow_mut().get_mut(key) {
            Some(s) if s.view.made == made => f(&mut s.view),
            _ => return false,
        }
        true
    }

    // ---------- scanning ----------
    pub fn set_full(self: &Rc<Self>, full: bool) {
        self.view.borrow_mut().full = full;
        self.save_view();
        self.controls();
    }
    /// The main button: starts a scan, or stops what is running.
    pub fn scan(self: &Rc<Self>) {
        let busy = self.view.borrow().busy;
        if matches!(busy, Busy::Scan | Busy::Browse) {
            let job = {
                let mut v = self.view.borrow_mut();
                v.stopping = true;
                v.job
            };
            actions::cancel(&self.app, job);
            return self.controls();
        }
        if busy != Busy::No {
            return;
        }
        let Some(root) = self.view.borrow().drive().map(|d| d.root.clone()) else { return };
        let (job, key, config, full) = {
            let mut v = self.view.borrow_mut();
            let scope = v.scope.clone();
            v.forget();
            v.busy = Busy::Scan;
            v.job += 1;
            v.made = v.job;
            v.gauge = 0.0;
            (v.job, v.key.clone(), json!({"root": root, "scope": scope.unwrap_or_else(|| root.clone()), "mode": if v.full { "full" } else { "quick" }}), v.full)
        };
        let ui = self.ui();
        ui.set_result_open(false);
        ui.set_notice(SharedString::new());
        ui.set_elapsed(SharedString::new());
        ui.set_detail_line(SharedString::new());
        ui.set_status(format!("Starting {} scan…", if full { "full" } else { "quick" }).into());
        self.cards();
        self.show();
        self.counting(0);
        let app = self.app.clone();
        self.work(
            move |state| scan::start(move |_, message| heard(&app, &root, &key, job, message), state.clone(), config, job),
            move |w, answer| {
                if let Err(e) = answer {
                    if w.view.borrow().job == job {
                        w.failed(&e);
                    }
                }
            },
        );
    }
    pub fn pause(self: &Rc<Self>) {
        let on = {
            let mut v = self.view.borrow_mut();
            if v.busy != Busy::Scan {
                return;
            }
            v.paused = !v.paused;
            v.paused
        };
        actions::pause(&self.app, on);
        if on {
            self.ui().set_status("Pausing…".into());
        }
        self.controls();
    }
    fn failed(self: &Rc<Self>, why: &str) {
        {
            let mut v = self.view.borrow_mut();
            (v.busy, v.stopping, v.paused) = (Busy::No, false, false);
        }
        self.ui().set_status("Scan failed".into());
        self.notice(why);
        self.show();
        self.idle_gauge();
    }
    fn progress(self: &Rc<Self>, h: Heard) {
        let ui = self.ui();
        let (done, stats, current) = {
            let mut v = self.view.borrow_mut();
            let mut stats = h.stats;
            if h.light {
                // Only counters: keep the lists of the last full message.
                if let Some(old) = v.stats.take() {
                    (stats.types, stats.type_count, stats.folder_count) = (old.types, old.type_count, old.folder_count);
                }
            }
            if let Some(l) = h.lists {
                (v.results, v.folders, v.apps, v.drivers) = (l.results, l.folders, l.apps, l.drivers);
                (v.unlocated, v.unlocated_drivers, v.apps_error, v.apps_loading) = (l.unlocated, l.unlocated_drivers, l.error, false);
            }
            if let Some(t) = h.tree {
                (v.tree, v.node) = (Some(t), None);
            }
            v.paused = h.paused && !stats.done;
            v.stats = Some(stats.clone());
            if stats.done {
                (v.busy, v.stopping) = (Busy::No, false);
                // A Quick scan has no map to show.
                if v.tab == MAP && v.tree.is_none() {
                    v.tab = FILES;
                }
            }
            (stats.done, stats, h.current)
        };
        ui.set_elapsed(format::seconds(stats.elapsed).into());
        if !done {
            let counts = format!("{} · {} · {}", plural(stats.files, "file"), plural(stats.folders, "folder"), format::size(stats.bytes));
            let paused = self.view.borrow().paused;
            ui.set_status(format!("{} {counts}", if paused { "Paused ·" } else { "Scanning ·" }).into());
            ui.set_detail_line(current.into());
            self.counting(stats.files);
            if h.light {
                return self.controls();
            }
            return self.show();
        }
        ui.set_status(ended(&stats).into());
        self.cards();
        self.show();
        // The page asked for in the settings; a stopped scan stays where the person is.
        let then = match self.prefs.get().after {
            _ if stats.cancelled => None,
            1 if self.view.borrow().tree.is_some() => Some(MAP),
            2 => Some(OVERVIEW),
            _ => None,
        };
        if let Some(tab) = then.filter(|t| *t != self.view.borrow().tab) {
            self.go(tab);
        }
        self.reveal_map();
        self.find_familiar();
        // The scan's working memory is free by then; give it back to Windows. Not under a next scan, which would wait for
        // it: its own end comes here again.
        let w = self.clone();
        Timer::single_shot(Duration::from_millis(1500), move || {
            if w.view.borrow().busy != Busy::Scan {
                system::trim_memory();
            }
        });
    }

    /// Looks for familiar space users in the finished scan.
    pub fn find_familiar(self: &Rc<Self>) {
        let (list, made, look) = {
            let mut v = self.view.borrow_mut();
            v.looks += 1;
            let folder = |path: String, size: u64, partial: bool| explain::Found { path, size, folder: true, partial };
            let mut list: Vec<explain::Found> = match &v.tree {
                Some(t) => (0..t.nodes.len()).map(|i| folder(t.path(i), t.nodes[i].size, t.nodes[i].partial)).collect(),
                None => v.folders.iter().map(|f| folder(f.path.clone(), f.size.unwrap_or(0), f.partial)).collect(),
            };
            list.extend(v.results.iter().filter(|f| !f.cloud).map(|f| explain::Found { path: f.path.clone(), size: f.size.unwrap_or(0), folder: false, partial: false }));
            (list, v.made, v.looks)
        };
        self.work(
            move |app| {
                let need = explain::markers_needed(&list);
                let there = if need.is_empty() { vec![] } else { actions::markers_present(app, need)? };
                Ok(explain::explain(&list, &there))
            },
            move |w, answer| {
                {
                    let mut v = w.view.borrow_mut();
                    if v.made != made || v.looks != look || v.stats.is_none() {
                        return;
                    }
                    let found = answer.unwrap_or_default();
                    v.tags = found.iter().flat_map(|f| f.places.iter().map(|p| (explain::key(&p.path), f.signature))).collect();
                    v.findings = Some(found);
                }
                w.show();
            },
        );
    }

    // ---------- one folder in full ----------
    /// Reads one folder of the scan on its own, with every file in it.
    pub fn explore(self: &Rc<Self>, path: String) {
        let job = {
            let mut v = self.view.borrow_mut();
            if v.busy != Busy::No {
                return;
            }
            (v.busy, v.stopping) = (Busy::Browse, false);
            v.selected.clear();
            v.job += 1;
            v.job
        };
        self.ui().set_status("Reviewing folder…".into());
        self.ui().set_hint(SharedString::new());
        self.show();
        self.work(
            move |app| {
                let emit = |_: &str, m: &Value| {
                    let current = m["current"].as_str().unwrap_or("").to_owned();
                    tell(move |w| {
                        if w.view.borrow().busy == Busy::Browse {
                            w.ui().set_detail_line(current.into());
                        }
                    })
                };
                let data = scan::browse(emit, app.clone(), json!(path), job)?;
                let stats = Stats::read(&data);
                Ok(Detail { partial: stats.cancelled || stats.skipped > 0 || stats.links > 0 || stats.excluded > 0, rows: Row::list(&data["children"]), found: data["childCount"].as_u64().unwrap_or(0), stats, least: 0, sort: 0 })
            },
            |w, answer| {
                {
                    let mut v = w.view.borrow_mut();
                    (v.busy, v.stopping) = (Busy::No, false);
                    if let Ok(d) = &answer {
                        // Back along the trail when the folder is already on it.
                        let on = if v.detail.is_some() { v.trail.iter().position(|p| *p == d.stats.scope) } else { v.trail.clear(); None };
                        match on {
                            Some(i) => v.trail.truncate(i + 1),
                            None => v.trail.push(d.stats.scope.clone()),
                        }
                        (v.page, v.age) = (0, 0);
                        v.query.clear();
                    }
                }
                w.ui().set_hint(SharedString::new());
                match answer {
                    Ok(d) => {
                        w.ui().set_status(if d.stats.cancelled { "Folder scan stopped · partial contents" } else { "Folder review complete" }.into());
                        w.view.borrow_mut().detail = Some(d);
                        w.ui().global::<Listing>().set_top(0.0);
                    }
                    Err(e) => {
                        w.notice(format!("Could not review folder: {e}"));
                        w.ui().set_status("Folder review failed".into());
                    }
                }
                w.show();
            },
        );
    }

    // ---------- scan options ----------
    /// Runs `f` while the window waits, then `then`.
    pub fn busy_with<T: Send + 'static>(self: &Rc<Self>, busy: Busy, f: impl FnOnce(&Arc<state::App>) -> Result<T, String> + Send + 'static, then: impl FnOnce(&Rc<Window>, Result<T, String>) + Send + 'static) {
        if self.view.borrow().busy != Busy::No {
            return;
        }
        self.view.borrow_mut().busy = busy;
        self.show();
        self.work(f, move |w, answer| {
            w.view.borrow_mut().busy = Busy::No;
            then(w, answer);
            w.show();
        });
    }
    pub fn owner(&self) -> system::Owner {
        system::Owner(system::hwnd(&self.ui()).map_or(0, |h| h as isize))
    }
    /// Asks for a folder on the drive: the new scan location, or one more folder to leave out.
    pub fn pick(self: &Rc<Self>, exclude: bool) {
        let (Some(root), owner) = (self.view.borrow().drive().map(|d| d.root.clone()), self.owner()) else { return };
        self.ui().set_options_notice(SharedString::new());
        self.busy_with(Busy::Work, move |app| actions::pick_folder(app, &root, |title, dir| owner.pick_folder(title, dir)), move |w, answer| match answer {
            Ok(Some(p)) if exclude => {
                let mut list = w.view.borrow().exclusions.clone();
                if !list.contains(&p) {
                    list.push(p);
                }
                w.exclude(list);
            }
            Ok(Some(p)) => w.view.borrow_mut().scope = Some(p),
            Ok(None) => {}
            Err(e) => w.ui().set_options_notice(e.into()),
        });
    }
    pub fn exclude(self: &Rc<Self>, list: Vec<String>) {
        let Some(root) = self.view.borrow().drive().map(|d| d.root.clone()) else { return };
        match actions::save_exclusions(&self.app, &root, &json!(list)) {
            Ok(saved) => {
                self.view.borrow_mut().exclusions = saved;
                self.ui().set_options_notice("Exclusions saved. They apply to the next scan.".into());
            }
            Err(e) => self.ui().set_options_notice(format!("Could not save exclusions: {e}").into()),
        }
        self.controls();
    }
    pub fn unexclude(self: &Rc<Self>, i: usize) {
        let mut list = self.view.borrow().exclusions.clone();
        if i < list.len() && self.view.borrow().busy == Busy::No {
            list.remove(i);
            self.exclude(list);
        }
    }
    pub fn entire_drive(self: &Rc<Self>) {
        self.view.borrow_mut().scope = None;
        self.controls();
    }
    pub fn remember(self: &Rc<Self>, on: bool) {
        self.work(move |app| history::set_enabled(app, on), move |w, answer| {
            match answer {
                Ok(()) => w.ui().set_remember(on),
                Err(e) => w.ui().set_options_notice(format!("Could not change this setting: {e}").into()),
            }
            if let Some(h) = &mut w.view.borrow_mut().history {
                h.enabled = w.ui().get_remember();
            }
            w.overview();
        });
    }

    // ---------- cleanup and reports ----------
    /// Moves the selected files to the Recycle Bin, after Windows' own question.
    pub fn trash(self: &Rc<Self>) {
        let paths: Vec<String> = {
            let v = self.view.borrow();
            crate::lists::source(&v).iter().filter(|r| v.selected.contains(&r.path)).map(|r| r.path.clone()).collect()
        };
        let owner = self.owner();
        self.busy_with(
            Busy::Clean,
            move |app| {
                let result = actions::trash_files(app.clone(), json!(paths), |title, question, detail| owner.confirm_move(title, question, detail))?;
                let drives = if result["cancelled"] == true { None } else { Some(list_drives(app)) };
                Ok((result, drives))
            },
            |w, answer| match answer {
                Err(e) => w.notice(e),
                Ok((_, None)) => {}
                Ok((result, Some(drives))) => w.cleaned(&result, drives),
            },
        );
    }
    fn cleaned(self: &Rc<Self>, result: &Value, drives: Vec<drives::Drive>) {
        {
            let mut v = self.view.borrow_mut();
            let removed: HashSet<String> = result["removed"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
            let gone: Vec<u64> = v.results.iter().filter(|f| removed.contains(&f.path)).map(|f| f.size.unwrap_or(0)).collect();
            v.results.retain(|f| !removed.contains(&f.path));
            v.selected.retain(|p| !removed.contains(p));
            if let Some(d) = v.detail.as_mut() {
                d.rows.retain(|f| !removed.contains(&f.path));
                if !removed.is_empty() {
                    d.rows.iter_mut().filter(|f| f.item == crate::rows::Item::Folder).for_each(|f| f.partial = true);
                    d.partial = true;
                }
            }
            if let Some(s) = v.stats.as_mut() {
                s.large_bytes = s.large_bytes.saturating_sub(gone.iter().sum());
                s.large_count = s.large_count.saturating_sub(gone.len() as u64);
            }
            // The bin keeps the bytes on the drive, so measured sizes stay as the scan found them, marked as such.
            if !removed.is_empty() {
                v.folders.iter_mut().for_each(|f| f.partial = true);
                if let Some(t) = v.tree.as_mut() {
                    t.nodes.iter_mut().for_each(|n| n.partial = true);
                }
                v.apps.iter_mut().filter(|a| a.source == "Scanned folder").for_each(|a| a.source = "Previous scan".into());
            }
            if let Some(b) = Bin::read(&result["summary"]["after"]["bin"]) {
                v.bin = Some(b);
            }
        }
        let keep = self.view.borrow().drive().map(|d| d.root.clone());
        if let Some(i) = drives.iter().position(|d| Some(&d.root) == keep.as_ref()) {
            self.take_drives(drives);
            self.view.borrow_mut().drive = Some(i);
        }
        self.result(result);
        self.find_familiar();
    }
    pub fn reveal(self: &Rc<Self>, path: String) {
        self.work(move |app| actions::reveal(app, &path), |w, answer| {
            if let Err(e) = answer {
                w.notice(format!("Could not open folder: {e}"));
            }
        });
    }
    /// Writes the rows on view, or the selected ones, to a CSV file.
    pub fn export(self: &Rc<Self>) {
        let request = {
            let v = self.view.borrow();
            let rows = crate::lists::source(&v);
            let mut out: Vec<&Row> = rows.iter().filter(|r| v.selected.contains(&r.path)).collect();
            if out.is_empty() {
                out = crate::lists::passing(&v, &rows).into_iter().map(|i| &rows[i]).collect();
            }
            let view = if v.detail.is_some() && v.tab == FOLDERS { "contents" } else { ["", "", "files", "folders", "applications", "drivers", ""][v.tab] };
            json!({"view": view, "paths": out.iter().map(|r| &r.path).collect::<Vec<_>>(), "names": out.iter().map(|r| &r.name).collect::<Vec<_>>()})
        };
        let owner = self.owner();
        self.busy_with(Busy::Work, move |app| actions::export_rows(app.clone(), request, |title, name| owner.save_file(title, name)), |w, answer| match answer {
            Ok(r) if r["cancelled"] == true => {}
            Ok(r) => w.notice(format!("Exported {} rows to {}", r["count"], r["path"].as_str().unwrap_or(""))),
            Err(e) => w.notice(format!("Could not export report: {e}")),
        });
    }

    // ---------- how the window looks ----------
    pub fn start(self: &Rc<Self>) {
        let (seen, known) = self.last_used();
        let file = self.app.data_dir.join("view-settings.json");
        if let Ok(p) = settings::load(&file) {
            let mut v = self.view.borrow_mut();
            v.sunburst = p["map"] != "treemap";
            v.rings = p["rings"].as_u64().map_or(3, |n| n.clamp(1, crate::sunburst::MAX_DEPTH as u64)) as usize;
            v.full = p["mode"] != "quick";
            let prefs = Prefs::read(&p);
            self.prefs.set(prefs);
            self.zoom.set(prefs.zoom);
        }
        self.look();
        self.show_prefs();
        self.show();
        self.refresh();
        self.work(|app| Ok(history::enabled(app)), |w, on| w.ui().set_remember(on.unwrap_or(true)));
        if seen.as_deref() != Some(crate::update::NOW) {
            self.save_view();
        }
        self.start_updates(seen.as_deref(), known);
    }
    pub fn save_view(self: &Rc<Self>) {
        let v = self.view.borrow();
        let mut all = json!({"map": if v.sunburst { "sunburst" } else { "treemap" }, "rings": v.rings, "mode": if v.full { "full" } else { "quick" }, "version": crate::update::NOW});
        self.prefs.get().write(&mut all);
        self.look_file.save(all.to_string());
    }
    /// Changes a preference, keeps it, and has the window follow.
    pub fn prefer(self: &Rc<Self>, change: impl FnOnce(&mut Prefs)) {
        let mut p = self.prefs.get();
        change(&mut p);
        self.prefs.set(p);
        self.save_view();
        self.show_prefs();
    }
    pub fn show_prefs(&self) {
        let (ui, p) = (self.ui(), self.prefs.get());
        let s = ui.global::<crate::Settings>();
        s.set_auto(p.auto);
        s.set_last(p.last);
        s.set_after(p.after as i32);
        s.set_calm(p.calm);
        s.set_tint(p.tint as i32);
        ui.global::<crate::Updates>().set_auto(p.updates);
        s.set_size(format!("{}%", (self.zoom.get() * 100.0).round()).into());
        s.set_larger(self.zoom.get() < 1.99);
        s.set_smaller(self.zoom.get() > 0.76);
    }
    /// The look and behaviour as they come. What is kept about drives (exclusions, history), and whether DriveScope may ask for
    /// new versions, is left alone.
    pub fn default_prefs(self: &Rc<Self>) {
        self.prefer(|p| *p = Prefs { drive: p.drive, updates: p.updates, ..Prefs::default() });
        self.view.borrow_mut().full = true;
        self.set_sunburst(true);
        self.set_rings(3);
        self.zoom.set(1.0);
        self.save_view();
        self.apply_zoom();
        self.look();
        self.show_prefs();
        self.controls();
    }
    /// Colours and movement as Windows' settings ask.
    pub fn look(self: &Rc<Self>) {
        let ui = self.ui();
        let t = ui.global::<crate::T>();
        self.still.set(self.prefs.get().calm || !system::animations_on());
        t.set_tint(self.prefs.get().tint as i32);
        t.set_still(self.still.get());
        let contrast = system::contrast();
        t.set_strong(contrast.is_some());
        if let Some(c) = contrast {
            t.set_sys_back(rgb(c.back));
            t.set_sys_text(rgb(c.text));
            t.set_sys_high(rgb(c.high));
            t.set_sys_on_high(rgb(c.high_text));
            t.set_sys_dim(rgb(c.dim));
        }
        let of = |c: slint::Color| [c.red(), c.green(), c.blue()];
        *self.palette.borrow_mut() = crate::chart::Palette {
            hues: t.get_hues().iter().map(of).collect(), rings: t.get_rings().iter().collect(), file: of(t.get_file()), files: of(t.get_files()), rest: of(t.get_rest()),
            back: of(t.get_island()), track: of(t.get_track()), accent: of(t.get_accent()), mark: of(t.get_accent_text()), gauge: t.get_gauge() as f64, contrast,
        };
        if let Some(hwnd) = system::hwnd(&ui) {
            system::title_bar(hwnd, contrast.is_none().then(|| of(t.get_desk())));
        }
        self.draw();
    }
    /// One step larger (1), smaller (-1) or back to normal (0).
    pub fn step_zoom(self: &Rc<Self>, way: i32) {
        const LEVELS: [f32; 8] = crate::prefs::ZOOMS;
        let now = self.zoom.get();
        let next = match way {
            0 => Some(1.0),
            1 => LEVELS.into_iter().find(|n| *n > now + 0.01),
            _ => LEVELS.into_iter().rev().find(|n| *n < now - 0.01),
        };
        if let Some(z) = next {
            self.zoom.set(z);
            self.apply_zoom();
            self.prefer(|p| p.zoom = z);
        }
    }
    /// Zoom is a larger scale for the whole window. Moving to another display resets it, so this is checked on every resize.
    pub fn apply_zoom(self: &Rc<Self>) {
        let ui = self.ui();
        let Some(hwnd) = system::hwnd(&ui) else { return };
        let want = system::display_scale(hwnd) * self.zoom.get();
        ui.set_least_width(760.0 / self.zoom.get());
        ui.set_least_height(560.0 / self.zoom.get());
        if (ui.window().scale_factor() - want).abs() < 0.001 {
            return;
        }
        let size = ui.window().size();
        ui.window().dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: want });
        ui.window().dispatch_event(slint::platform::WindowEvent::Resized { size: size.to_logical(want) });
    }
}
/// What the bottom line says about a scan that has ended.
fn ended(s: &Stats) -> String {
    let mut line = format!("{} · {} · {} could not be read · {} skipped", if s.cancelled { "Stopped · partial results" } else { "Scan complete" }, plural(s.files, "file"), plural(s.skipped, "item"), plural(s.links, "link"));
    if s.containers > 0 {
        line += " · Windows' container copy left out";
    }
    if s.hardlinks > 0 {
        line += &format!(" · {} counted once", plural(s.hardlinks, "hardlink name"));
    }
    line
}
pub fn rgb(c: crate::chart::Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(c[0], c[1], c[2])
}

/// A message from the scan, on the scan's thread. False when the window is gone, which stops the scan.
fn heard(app: &Arc<state::App>, root: &str, key: &str, job: u64, m: &Value) -> bool {
    if let Some(e) = m["error"].as_str().map(str::to_owned) {
        return tell(move |w| if w.view.borrow().job == job { w.failed(&e) });
    }
    let h = read(m);
    let finished = h.stats.done && !h.stats.cancelled;
    if h.stats.done {
        // The window has its own copy of the folder tree now, and the paths are kept apart for the checks.
        if let Some(s) = app.lock().snapshot.as_mut().and_then(Value::as_object_mut) {
            s.remove("tree");
        }
    }
    let there = tell(move |w| if w.view.borrow().job == job { w.progress(h) });
    if finished && there {
        // Free space as it is at the end of this scan: the list on screen may be old.
        let known = app.lock().drives.iter().find(|d| d.root == root).cloned();
        let now = drives::list().into_iter().find(|d| d.root == root).or(known);
        let over = now.map(|d| history::finish(app, m, &d));
        let bin = crate::bin::info(root).as_ref().and_then(Bin::read);
        let key = key.to_owned();
        tell(move |w| {
            // The person may have gone on to another drive by now.
            if w.with_results(&key, job, |v| (v.bin, v.history, v.all_changes, v.all_past) = (bin, over, false, false)) && w.view.borrow().key == key {
                w.show();
                w.play();
            }
        });
    }
    there
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scanned(v: &mut View, g: &mut Inner, file: &str, done: bool) {
        v.stats = Some(Stats { done, ..Stats::default() });
        v.selected.insert(file.into());
        g.files = HashMap::from([(file.to_string(), FileRec { row: Value::Null, ident: None })]);
        g.folders = HashSet::from([format!("folder of {file}")]);
        g.snapshot = Some(Value::from(file));
        g.detail_files = g.files.clone();
    }
    fn two_drives() -> (View, HashMap<String, Shelf>, Inner) {
        let d = |root: &str, serial: &str| drives::Drive { root: root.into(), label: String::new(), serial: serial.into(), total: 1, free: 0 };
        let mut v = View { drives: vec![d("C:\\", "a"), d("E:\\", "b")], ..View::default() };
        let (mut shelf, mut g) = (HashMap::new(), Inner::default());
        assert!(!swap(&mut v, &mut shelf, &mut g, 0));
        (v, shelf, g)
    }

    #[test]
    fn results_come_back_with_their_drive() {
        let (mut v, mut shelf, mut g) = two_drives();
        scanned(&mut v, &mut g, "c.bin", true);
        assert!(!swap(&mut v, &mut shelf, &mut g, 1));
        // Nothing of C: can be chosen, shown or exported while E: is on view.
        assert!(v.stats.is_none() && g.files.is_empty() && g.folders.is_empty() && g.snapshot.is_none() && g.detail_files.is_empty());
        scanned(&mut v, &mut g, "e.bin", true);
        v.tab = FILES;
        assert!(swap(&mut v, &mut shelf, &mut g, 0));
        assert!(v.done().is_some() && v.drive == Some(0) && v.drives.len() == 2);
        assert!(g.files.contains_key("c.bin") && g.files.len() == 1 && g.folders.contains("folder of c.bin") && g.snapshot == Some(Value::from("c.bin")));
        // The page stays, but nothing is still chosen for the Recycle Bin.
        assert!(v.tab == FILES && v.selected.is_empty() && g.detail_files.is_empty());
        assert!(swap(&mut v, &mut shelf, &mut g, 1) && g.files.contains_key("e.bin"));
    }
    #[test]
    fn a_scan_that_did_not_end_is_not_kept() {
        let (mut v, mut shelf, mut g) = two_drives();
        scanned(&mut v, &mut g, "c.bin", false);
        swap(&mut v, &mut shelf, &mut g, 1);
        assert!(shelf.is_empty() && !swap(&mut v, &mut shelf, &mut g, 0) && g.files.is_empty());
    }
    #[test]
    fn another_disk_with_the_same_letter_is_another_drive() {
        let (mut v, mut shelf, mut g) = two_drives();
        scanned(&mut v, &mut g, "c.bin", true);
        swap(&mut v, &mut shelf, &mut g, 1);
        v.drives[0].serial = "other".into();
        assert!(!swap(&mut v, &mut shelf, &mut g, 0) && g.files.is_empty());
    }
}
