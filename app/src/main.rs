//! DriveScope with a native window drawn by Slint. Prototype: the drive list, a full scan (pause, stop) and the
//! sunburst map. It only reads: nothing is saved, moved or sent, and exclusions saved by the released app are honoured.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chart;
mod explain;
mod facts;
mod format;
mod history;
mod rows;
mod sunburst;
mod tree;
mod treemap;
#[cfg(test)]
mod vectors;
mod when;

/// Shared with the Tauri window, unchanged: everything that touches the disk or Windows, and every safety rule.
macro_rules! shared {
    ($($(#[$on:meta])* $name:ident $file:literal),* $(,)?) => {$(
        $(#[$on])*
        #[allow(dead_code)]
        #[path = $file]
        mod $name;
    )*};
}
shared! {
    actions "../../src-tauri/src/actions.rs",
    apps "../../src-tauri/src/apps.rs",
    bin "../../src-tauri/src/bin.rs",
    drives "../../src-tauri/src/drives.rs",
    #[cfg(feature = "verify-hooks")] hooks "../../src-tauri/src/hooks.rs",
    journal "../../src-tauri/src/journal.rs",
    paths "../../src-tauri/src/paths.rs",
    protect "../../src-tauri/src/protect.rs",
    report "../../src-tauri/src/report.rs",
    safety "../../src-tauri/src/safety.rs",
    scan "../../src-tauri/src/scan.rs",
    settings "../../src-tauri/src/settings.rs",
    shell "../../src-tauri/src/shell.rs",
    state "../../src-tauri/src/state.rs",
    winfs "../../src-tauri/src/winfs.rs",
}

use chart::{Frame, Lens};
use drivescope_scan::engine::{self, Controls, Request};
use slint::{ComponentHandle, Image, ModelRc, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc as Shared;
use std::time::{Duration, Instant};
use sunburst::{Arc, Move, Radii};
use tree::{BigFile, Kind, Tree};

slint::include_modules!();

const RINGS: usize = 3;
const MIN_ARC_PX: f64 = 9.0;

/// What a finished scan leaves for the window.
struct Scan {
    tree: Tree,
    files: Vec<BigFile>,
}
struct Progress {
    files: u64,
    folders: u64,
    bytes: u64,
    skipped: u64,
    elapsed: u64,
    current: String,
    paused: bool,
    cancelled: bool,
    done: bool,
    scan: Option<Scan>,
    error: Option<String>,
}

enum Motion {
    /// The gauge moving to another value.
    Gauge { from: f64, to: f64 },
    Reveal,
    /// `old` gives way to the current arcs. `span` is where one sits inside the other (start, end, ring); `into` says
    /// the new folder was an arc of the old map, otherwise the old folder is an arc of the new one.
    Open { old: Vec<Arc>, span: Option<(f64, f64, f64)>, into: bool },
}
struct Anim {
    motion: Motion,
    started: Instant,
    length: Duration,
}

#[derive(Default)]
struct View {
    drives: Vec<drives::Drive>,
    drive: Option<usize>,
    scan: Option<Scan>,
    folder: usize,
    arcs: Vec<Arc>,
    lit: Option<usize>,
    focus: Option<usize>,
    keyboard: bool,
    gauge: f64,
    anim: Option<Anim>,
    controls: Option<Shared<Controls>>,
    run: u64,
}

struct Window {
    ui: slint::Weak<Main>,
    view: RefCell<View>,
    timer: Timer,
    still: Cell<bool>,
}
thread_local!(static APP: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) });

fn colour(c: chart::Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(c[0], c[1], c[2])
}
fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}
/// Windows' "Animation effects" setting.
fn animations_on() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
    let mut on = 1i32;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
    on != 0
}

impl Window {
    fn ui(&self) -> Main {
        self.ui.unwrap()
    }

    // ---------- geometry ----------
    /// The chart in window units, and its scale to screen pixels.
    fn radii(&self) -> (f64, f64, Radii) {
        let ui = self.ui();
        let (w, h) = (ui.get_chart_width() as f64, ui.get_chart_height() as f64);
        (w, h, sunburst::radii(w.min(h), RINGS, 4.0, 0.26, 38.0))
    }
    fn layout(&self, v: &View, folder: usize) -> Vec<Arc> {
        let Some(scan) = &v.scan else { return vec![] };
        let (_, _, r) = self.radii();
        let min: Vec<f64> = (1..=RINGS).map(|ring| sunburst::MIN_ANGLE.max(MIN_ARC_PX / r.mid(ring).max(1.0))).collect();
        sunburst::arcs(&scan.tree, folder, &files_in(scan, folder), &min)
    }

    // ---------- drawing ----------
    fn draw(&self) {
        let ui = self.ui();
        let v = self.view.borrow();
        let (w, h, r) = self.radii();
        let scale = ui.window().scale_factor() as f64;
        let (pw, ph) = ((w * scale).round() as u32, (h * scale).round() as u32);
        let Some(mut pm) = tiny_skia::Pixmap::new(pw, ph) else { return };
        let frame = Frame { cx: pw as f64 / 2.0, cy: ph as f64 / 2.0, r: Radii { outer: r.outer * scale, centre: r.centre * scale, width: r.width * scale, ..r }, scale };
        let t = v.anim.as_ref().map_or(1.0, |a| (a.started.elapsed().as_secs_f64() / a.length.as_secs_f64()).min(1.0));
        let t = 1.0 - (1.0 - t).powi(3);
        match v.anim.as_ref().map(|a| &a.motion) {
            Some(Motion::Gauge { from, to }) => chart::gauge(&mut pm, &frame, from + (to - from) * t, [90, 138, 232]),
            None if v.scan.is_none() => chart::gauge(&mut pm, &frame, v.gauge, [90, 138, 232]),
            Some(Motion::Reveal) => chart::map(&mut pm, &frame, &v.arcs, Lens::Sweep(t), 1.0, None, None),
            Some(Motion::Open { old, span, into }) => {
                let (before, after) = match span {
                    Some((start, end, ring)) if *into => (Lens::Into { start: *start, end: *end, ring: *ring, t }, Lens::From { start: *start, end: *end, ring: *ring, t }),
                    Some((start, end, ring)) => (Lens::From { start: *start, end: *end, ring: *ring, t: 1.0 - t }, Lens::Into { start: *start, end: *end, ring: *ring, t: 1.0 - t }),
                    None => (Lens::Still, Lens::Still),
                };
                chart::map(&mut pm, &frame, old, before, 1.0 - t as f32, None, None);
                chart::map(&mut pm, &frame, &v.arcs, after, t as f32, None, None);
            }
            None => chart::map(&mut pm, &frame, &v.arcs, Lens::Still, 1.0, v.lit, v.focus.filter(|_| v.keyboard)),
        }
        ui.set_chart(Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(pm.data(), pw, ph)));
    }
    fn animate(self: &Rc<Self>, motion: Motion, ms: u64) {
        if self.still.get() {
            self.view.borrow_mut().anim = None;
            self.ui().set_labels_on(true);
            return self.draw();
        }
        self.view.borrow_mut().anim = Some(Anim { motion, started: Instant::now(), length: Duration::from_millis(ms) });
        self.ui().set_labels_on(false);
        let app = self.clone();
        self.timer.start(TimerMode::Repeated, Duration::from_millis(12), move || {
            let over = app.view.borrow().anim.as_ref().map_or(true, |a| a.started.elapsed() >= a.length);
            if over {
                app.view.borrow_mut().anim = None;
                app.timer.stop();
                app.ui().set_labels_on(true);
            }
            app.draw();
        });
        self.draw();
    }

    // ---------- what the window says ----------
    fn labels(&self) {
        let v = self.view.borrow();
        let (w, h, r) = self.radii();
        let labels: Vec<Label> = v.arcs.iter().filter(|a| a.tile.kind != Kind::More).filter_map(|a| {
            let text = if a.tile.kind == Kind::Files { "Files" } else { a.tile.name.as_str() };
            let want = text.chars().count() as f64 * 7.4 + 8.0;
            let fit = chart::label_width(a, &r, want, 15.0)?;
            let (angle, d) = ((a.start + a.end) / 2.0, r.mid(a.ring));
            Some(Label { x: (w / 2.0 + d * angle.sin() - fit / 2.0) as f32, y: (h / 2.0 - d * angle.cos() - 9.0) as f32, w: fit as f32, text: text.into() })
        }).collect();
        self.ui().set_labels(model(labels));
    }
    fn centre(&self) {
        let (ui, v) = (self.ui(), self.view.borrow());
        let (_, _, r) = self.radii();
        let shown = v.lit.or(v.focus.filter(|_| v.keyboard)).and_then(|i| v.arcs.get(i));
        let (name, size, hint, width) = match (&v.scan, shown) {
            (Some(_), Some(a)) => (a.tile.name.clone(), format::size(a.tile.size), format!("{} of this folder", format::percent(a.share)), r.centre * 1.6),
            (Some(s), None) => {
                let node = &s.tree.nodes[v.folder];
                let hint = node.parent.map_or(String::new(), |p| format!("Up to {}", s.tree.nodes[p as usize].name));
                (node.name.to_string(), format::size(node.size), hint, r.centre * 1.6)
            }
            (None, _) => (String::new(), String::new(), String::new(), r.outer * 1.2),
        };
        if v.scan.is_some() {
            ui.set_centre_name(name.into());
            ui.set_centre_size(size.into());
            ui.set_centre_hint(hint.into());
        }
        ui.set_centre_width(width as f32);
        ui.set_lit(v.lit.map_or(-1, |i| i as i32));
    }
    fn rows(&self) {
        let (ui, v) = (self.ui(), self.view.borrow());
        let Some(scan) = &v.scan else {
            ui.set_rows(model(vec![]));
            ui.set_crumbs(model(vec![]));
            return;
        };
        // Ring 1 is exactly this folder, so the list and the map always agree.
        let first: Vec<(usize, &Arc)> = v.arcs.iter().enumerate().filter(|(_, a)| a.ring == 1).collect();
        let most = first.iter().map(|(_, a)| a.share).fold(0.0, f64::max).max(1e-9);
        ui.set_rows(model(first.into_iter().map(|(i, a)| {
            let (size, share) = (format::size(a.tile.size), format::percent(a.share));
            let does = match a.tile.kind { Kind::Folder => ". Opens the folder", Kind::File => ". Shows the file in Explorer", _ => "" };
            Row {
                arc: i as i32,
                spoken: format!("{}, {size}, {share}{}{does}", a.tile.name, if a.tile.partial { ", partial contents" } else { "" }).into(),
                name: a.tile.name.as_str().into(), size: size.into(), share: share.into(), part: (a.share / most) as f32,
                colour: colour(chart::hue(a.tile.kind, a.branch)), opens: a.can_act(), partial: a.tile.partial,
            }
        }).collect()));
        ui.set_crumbs(model(short_trail(&scan.tree.trail(v.folder)).into_iter().map(|(i, whole)| {
            let name = &*scan.tree.nodes[i].name;
            Crumb { index: i as i32, name: if whole { name } else { "…" }.into(), spoken: name.into() }
        }).collect()));
        ui.set_any_partial(v.arcs.iter().any(|a| a.tile.partial));
        let node = &scan.tree.nodes[v.folder];
        ui.set_chart_spoken(format!("Folder map of {}, {}, {} files. Use the arrow keys to move, Enter to open, Escape to go up.", scan.tree.path(v.folder), format::size(node.size), format::count(node.files)).into());
    }

    // ---------- the map ----------
    fn open(self: &Rc<Self>, folder: usize) {
        let motion = {
            let mut v = self.view.borrow_mut();
            if v.scan.is_none() || folder == v.folder {
                return;
            }
            let arcs = self.layout(&v, folder);
            let find = |list: &[Arc], which: usize| list.iter().find(|a| a.tile.kind == Kind::Folder && a.tile.index == which).map(|a| (a.start, a.end, a.ring as f64));
            let (inward, outward) = (find(&v.arcs, folder), find(&arcs, v.folder));
            let old = std::mem::replace(&mut v.arcs, arcs);
            // With the keyboard, going up lands on the folder just left, and going in on its largest folder.
            let left = v.folder;
            v.focus = if v.keyboard { arcs_focus(&v.arcs, left) } else { None };
            v.folder = folder;
            v.lit = None;
            Motion::Open { old, span: inward.or(outward), into: inward.is_some() }
        };
        self.labels();
        self.rows();
        self.centre();
        self.animate(motion, 340);
    }
    fn act(self: &Rc<Self>, arc: usize) {
        let target = {
            let v = self.view.borrow();
            let Some(a) = v.arcs.get(arc) else { return };
            match a.tile.kind {
                Kind::Folder => Ok(a.tile.index),
                Kind::File => Err(a.tile.path.clone()),
                _ => return,
            }
        };
        match target {
            Ok(folder) => self.open(folder),
            Err(path) => {
                use std::os::windows::process::CommandExt;
                // By its full path: Windows would otherwise look beside this program first.
                let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
                let _ = std::process::Command::new(format!("{root}\\explorer.exe")).raw_arg(format!("/select,\"{path}\"")).spawn();
            }
        }
    }
    fn up(self: &Rc<Self>) -> bool {
        let parent = {
            let v = self.view.borrow();
            v.scan.as_ref().and_then(|s| s.tree.nodes[v.folder].parent)
        };
        if let Some(p) = parent {
            self.open(p as usize);
        }
        parent.is_some()
    }
    fn light(&self, arc: Option<usize>) {
        {
            let mut v = self.view.borrow_mut();
            if v.lit == arc || v.anim.is_some() {
                return;
            }
            v.lit = arc;
        }
        self.centre();
        self.draw();
    }
    /// The arc under a point of the chart; `Err(true)` for the centre.
    fn at(&self, x: f32, y: f32) -> Result<usize, bool> {
        let (w, h, r) = self.radii();
        let (dx, dy) = (x as f64 - w / 2.0, y as f64 - h / 2.0);
        sunburst::hit(&self.view.borrow().arcs, &r, dx, dy).ok_or(dx.hypot(dy) < r.centre)
    }
    fn key(self: &Rc<Self>, key: &str) -> bool {
        if key == "up" {
            return self.up();
        }
        let next = {
            let v = self.view.borrow();
            let Some(at) = v.focus else {
                drop(v);
                self.focus(true);
                return true;
            };
            let step = match key {
                "left" => Move::Left,
                "right" => Move::Right,
                "in" => Move::In,
                "out" => Move::Out,
                "home" => Move::Home,
                "end" => Move::End,
                _ => {
                    drop(v);
                    self.act(at);
                    return true;
                }
            };
            sunburst::neighbour(&v.arcs, at, step)
        };
        let Some(next) = next else { return false };
        {
            let mut v = self.view.borrow_mut();
            v.focus = Some(next);
            v.keyboard = true;
            v.lit = None;
        }
        self.centre();
        self.draw();
        true
    }
    fn focus(&self, on: bool) {
        {
            let mut v = self.view.borrow_mut();
            v.keyboard = on;
            if on && v.focus.is_none() {
                v.focus = v.arcs.iter().position(Arc::can_act);
            }
        }
        self.centre();
        self.draw();
    }
    fn resized(&self) {
        {
            let mut v = self.view.borrow_mut();
            if v.scan.is_some() {
                v.arcs = self.layout(&v, v.folder);
                v.lit = None;
                v.focus = None;
            }
        }
        self.labels();
        self.rows();
        self.centre();
        self.draw();
    }

    // ---------- drives ----------
    fn list_drives(self: &Rc<Self>) {
        let list = drives::list();
        let ui = self.ui();
        let keep = {
            let v = self.view.borrow();
            v.drive.map(|i| v.drives[i].root.clone())
        };
        ui.set_drives(model(list.iter().map(|d| {
            let (used, letter) = (d.total.saturating_sub(d.free) as f64 / d.total as f64, &d.root[..2]);
            let free = format!("{} free of {}", format::size(d.free), format::size(d.total));
            DriveItem { spoken: format!("{letter} {}, {free}", d.label).into(), root: d.root.as_str().into(), letter: letter.into(), label: d.label.as_str().into(), free: free.into(), used: used as f32 }
        }).collect()));
        let at = keep.and_then(|k| list.iter().position(|d| d.root == k));
        self.view.borrow_mut().drives = list;
        match at {
            Some(i) => {
                self.view.borrow_mut().drive = Some(i);
                ui.set_selected(i as i32);
                self.describe();
            }
            None => self.choose(0),
        }
    }
    fn describe(&self) {
        let (ui, v) = (self.ui(), self.view.borrow());
        let Some(d) = v.drive.and_then(|i| v.drives.get(i)) else { return };
        ui.set_heading(format!("{} ({})", d.label, &d.root[..2]).into());
        ui.set_summary(format!("{} used of {} · {} free", format::size(d.total.saturating_sub(d.free)), format::size(d.total), format::size(d.free)).into());
        if v.scan.is_none() && v.controls.is_none() {
            let used = d.total.saturating_sub(d.free) as f64 / d.total as f64;
            ui.set_centre_size(format::percent(used).into());
            ui.set_centre_name("used".into());
            ui.set_centre_hint(SharedString::new());
        }
    }
    fn choose(self: &Rc<Self>, i: usize) {
        let ui = self.ui();
        let (from, to) = {
            let mut v = self.view.borrow_mut();
            let Some(d) = v.drives.get(i) else {
                v.drive = None;
                return ui.set_selected(-1);
            };
            let to = d.total.saturating_sub(d.free) as f64 / d.total as f64;
            v.drive = Some(i);
            v.scan = None;
            v.arcs.clear();
            v.folder = 0;
            (std::mem::replace(&mut v.gauge, to), to)
        };
        ui.set_selected(i as i32);
        ui.set_has_map(false);
        ui.set_status("Scan this drive to see which folders fill it.".into());
        ui.set_current(SharedString::new());
        ui.set_notice(SharedString::new());
        ui.set_chart_spoken("Drive usage".into());
        self.describe();
        self.labels();
        self.rows();
        self.centre();
        self.animate(Motion::Gauge { from, to }, 420);
    }

    // ---------- scanning ----------
    fn scan(self: &Rc<Self>) {
        let Some(at) = self.view.borrow().drive.filter(|_| self.view.borrow().controls.is_none()) else { return };
        self.choose(at);
        let drive = self.view.borrow().drives[at].clone();
        let ui = self.ui();
        // Exclusions saved by the released app are honoured; this prototype never writes that file.
        let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let excluded = match settings::load(&base.join("DriveScope").join("scan-settings.json")) {
            Ok(prefs) => settings::read_exclusions(&prefs, &drive),
            Err(e) => return ui.set_notice(format!("Your saved exclusions could not be read, so nothing was scanned: {e}").into()),
        };
        let request = serde_json::json!({"root": drive.root, "mode": "full", "tree": true, "exclusions": excluded.iter().map(|e| paths::resolve(e)).collect::<Vec<_>>()});
        let request = match Request::from_json(&request) {
            Ok(r) => r,
            Err(e) => return ui.set_notice(e.into()),
        };
        let controls = Shared::new(Controls::default());
        let run = {
            let mut v = self.view.borrow_mut();
            v.controls = Some(controls.clone());
            v.run += 1;
            v.gauge = 0.0;
            v.anim = None;
            v.run
        };
        ui.set_scanning(true);
        ui.set_paused(false);
        ui.set_centre_size("0".into());
        ui.set_centre_name("files".into());
        ui.set_status("Starting the scan…".into());
        self.draw();
        let started = std::thread::Builder::new().name("drivescope-scan".into()).spawn(move || {
            let ended = Cell::new(false);
            let sink = |msg: &serde_json::Value| {
                let p = progress(msg);
                ended.set(ended.get() || p.done);
                tell(run, p)
            };
            let ran = catch_unwind(AssertUnwindSafe(|| engine::run_with(request, controls, sink)));
            if ran.is_err() || !ended.get() {
                tell(run, Progress { done: true, error: Some("The scan stopped unexpectedly. Nothing was changed.".into()), ..progress(&serde_json::Value::Null) });
            }
            // The scan's working memory is free by now; give it back to Windows.
            unsafe { windows_sys::Win32::System::Memory::HeapCompact(windows_sys::Win32::System::Memory::GetProcessHeap(), 0) };
        });
        if let Err(e) = started {
            self.view.borrow_mut().controls = None;
            ui.set_scanning(false);
            ui.set_notice(format!("Could not start the scan: {e}").into());
        }
    }
    fn heard(self: &Rc<Self>, run: u64, p: Progress) {
        let ui = self.ui();
        if self.view.borrow().run != run {
            return;
        }
        let counts = format!("{} files · {} folders · {} · {}", format::count(p.files), format::count(p.folders), format::size(p.bytes), format::seconds(p.elapsed));
        if !p.done {
            ui.set_status(format!("{} {counts}", if p.paused { "Paused." } else { "Scanning…" }).into());
            ui.set_current(p.current.into());
            ui.set_paused(p.paused);
            ui.set_centre_size(format::count(p.files).into());
            let (from, to) = {
                let mut v = self.view.borrow_mut();
                // Bytes found against bytes in use: an honest estimate, so it never claims to be finished.
                let used = v.drive.map_or(1, |i| v.drives[i].total.saturating_sub(v.drives[i].free)).max(1);
                let to = (p.bytes as f64 / used as f64).min(0.98).max(v.gauge);
                (std::mem::replace(&mut v.gauge, to), to)
            };
            return self.animate(Motion::Gauge { from, to }, 600);
        }
        {
            let mut v = self.view.borrow_mut();
            v.controls = None;
            v.folder = 0;
            v.scan = p.scan;
            v.arcs = self.layout(&v, 0);
        }
        ui.set_scanning(false);
        ui.set_paused(false);
        let has_map = self.view.borrow().scan.is_some();
        ui.set_has_map(has_map);
        let mut line = format!("{} {counts}", if p.cancelled { "Stopped, so these results are partial." } else { "Scan finished." });
        if p.skipped > 0 {
            line += &format!(" · {} could not be read", format::count(p.skipped));
        }
        ui.set_status(line.into());
        ui.set_current(SharedString::new());
        match p.error {
            Some(e) => ui.set_notice(e.into()),
            None if !has_map => ui.set_notice("The scan gave no folder map.".into()),
            None => {}
        }
        if has_map {
            // The list takes room from the chart; lay both out before the first frame of the map.
            self.resized();
            self.animate(Motion::Reveal, 620);
        } else {
            let at = self.view.borrow().drive.unwrap_or(0);
            let notice = ui.get_notice();
            self.choose(at);
            ui.set_notice(notice);
        }
    }
}

/// The folders to show above the map, and whether each shows its name. A long path keeps its drive and its last two
/// folders; "…" opens the folder just above those.
fn short_trail(trail: &[usize]) -> Vec<(usize, bool)> {
    let n = trail.len();
    if n <= 4 {
        return trail.iter().map(|&i| (i, true)).collect();
    }
    vec![(trail[0], true), (trail[n - 3], false), (trail[n - 2], true), (trail[n - 1], true)]
}

/// The arc of the folder `was`, or the first one that can be opened.
fn arcs_focus(arcs: &[Arc], was: usize) -> Option<usize> {
    arcs.iter().position(|a| a.tile.kind == Kind::Folder && a.tile.index == was).or_else(|| arcs.iter().position(Arc::can_act))
}

/// The scan's largest files that sit directly in `folder`.
fn files_in(scan: &Scan, folder: usize) -> Vec<BigFile> {
    let here = paths::key(&scan.tree.path(folder));
    scan.files.iter().filter(|f| paths::key(&paths::parent(&f.path)) == here).cloned().collect()
}

fn progress(m: &serde_json::Value) -> Progress {
    let n = |k: &str| m[k].as_u64().unwrap_or(0);
    let done = m["done"] == true;
    let scan = done.then(|| Tree::read(&m["tree"])).flatten().map(|tree| Scan {
        tree,
        files: m["results"].as_array().into_iter().flatten().filter_map(|r| Some(BigFile { name: r["name"].as_str()?.into(), path: r["path"].as_str()?.into(), size: r["size"].as_u64()? })).collect(),
    });
    Progress { files: n("files"), folders: n("folders"), bytes: n("bytes"), skipped: n("skipped"), elapsed: n("elapsed"), current: m["current"].as_str().unwrap_or("").into(), paused: m["paused"] == true, cancelled: m["cancelled"] == true, done, scan, error: m["error"].as_str().map(str::to_owned) }
}
/// Hands a scan message to the window's thread. False when the window is gone, which stops the scan.
fn tell(run: u64, p: Progress) -> bool {
    slint::invoke_from_event_loop(move || {
        if let Some(app) = APP.with(|a| a.borrow().clone()) {
            app.heard(run, p);
        }
    })
    .is_ok()
}

/// A black title bar (Windows 11; earlier versions keep theirs) and a place in the middle of the screen.
/// False while there is no window yet.
fn dress(ui: &Main) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::{Dwm::*, Gdi::*};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let holder = ui.window().window_handle();
    let Ok(RawWindowHandle::Win32(w)) = holder.window_handle().map(|h| h.as_raw()) else { return false };
    let hwnd = w.hwnd.get() as *mut core::ffi::c_void;
    let set = |what: i32, value: u32| unsafe { DwmSetWindowAttribute(hwnd, what as u32, (&value as *const u32).cast(), 4) };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);
    set(DWMWA_CAPTION_COLOR, 0);
    unsafe {
        let mut screen: MONITORINFO = std::mem::zeroed();
        screen.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let mut at: RECT = std::mem::zeroed();
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut screen) == 0 || GetWindowRect(hwnd, &mut at) == 0 {
            return true;
        }
        let area = screen.rcWork;
        let (w, h) = ((at.right - at.left).min(area.right - area.left), (at.bottom - at.top).min(area.bottom - area.top));
        SetWindowPos(hwnd, std::ptr::null_mut(), area.left + (area.right - area.left - w) / 2, area.top + (area.bottom - area.top - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    true
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = Main::new()?;
    let app = Rc::new(Window { ui: ui.as_weak(), view: RefCell::default(), timer: Timer::default(), still: Cell::new(!animations_on()) });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));

    macro_rules! on {
        ($set:ident, |$a:ident $(, $arg:ident)*| $body:expr) => {{
            let $a = app.clone();
            ui.$set(move |$($arg),*| $body);
        }};
    }
    on!(on_choose, |a, i| a.choose(i as usize));
    on!(on_refresh, |a| a.list_drives());
    on!(on_scan, |a| a.scan());
    on!(on_stop, |a| if let Some(c) = &a.view.borrow().controls { c.cancelled.store(true, Relaxed) });
    on!(on_pause, |a| if let Some(c) = &a.view.borrow().controls { c.paused.fetch_xor(true, Relaxed); });
    on!(on_chart_resized, |a| a.resized());
    on!(on_chart_hover, |a, x, y| a.light(a.at(x, y).ok().filter(|&i| a.view.borrow().arcs[i].ring > 0)));
    on!(on_chart_leave, |a| a.light(None));
    on!(on_chart_click, |a, x, y| match a.at(x, y) {
        Ok(i) => a.act(i),
        Err(true) => { a.up(); }
        Err(false) => {}
    });
    on!(on_chart_key, |a, k| a.key(&k));
    on!(on_chart_focus, |a, on| a.focus(on));
    on!(on_open_arc, |a, i| a.act(i as usize));
    on!(on_hover_arc, |a, i, on| if on { a.light(Some(i as usize)) } else if a.view.borrow().lit == Some(i as usize) { a.light(None) });
    on!(on_open_crumb, |a, i| a.open(i as usize));

    app.list_drives();
    let window = ui.as_weak();
    // The window exists only once the event loop has made it.
    let dresser = Rc::new(Timer::default());
    let again = Rc::downgrade(&dresser);
    dresser.start(TimerMode::Repeated, Duration::from_millis(5), move || {
        if window.upgrade().is_none_or(|ui| dress(&ui)) {
            if let Some(t) = again.upgrade() {
                t.stop();
            }
        }
    });
    let result = ui.run();
    // Closing the window stops a scan that is still running: nothing is left working in the background.
    if let Some(c) = &app.view.borrow().controls {
        c.cancelled.store(true, Relaxed);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::short_trail;

    #[test]
    fn long_paths_keep_the_drive_and_the_last_two_folders() {
        assert_eq!(short_trail(&[0, 3, 7, 9]), [(0, true), (3, true), (7, true), (9, true)]);
        assert_eq!(short_trail(&[0, 3, 7, 9, 12, 15]), [(0, true), (9, false), (12, true), (15, true)]);
        assert!(short_trail(&[]).is_empty());
    }
}
