//! The Overview and Explained tabs and the result of a cleanup, in words and figures.
use crate::format::{self, plural};
use crate::window::{sync, Window, EXPLAINED, OVERVIEW};
use crate::{actions, explain, facts, history, settings, system, when};
use crate::{ChangeLine, Fact, FactsOfScan, FindingLine, Findings, HistoryView, PastLine, PlaceLine, StepLine, TypeLine};
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::rc::Rc;
use std::time::Duration;

const CHANGES_SHOWN: usize = 3;
const PAST_SHOWN: usize = 4;

fn fact(label: impl Into<SharedString>, value: impl Into<SharedString>, warn: bool) -> Fact {
    Fact { label: label.into(), value: value.into(), warn }
}
fn signed(n: i64) -> String {
    if n == 0 { "no change".into() } else { history::amount(n, false) }
}
fn signed_count(n: i64) -> String {
    match n {
        0 => "no change".into(),
        n if n > 0 => format!("+{}", format::count(n as u64)),
        n => format!("−{}", format::count(n.unsigned_abs())),
    }
}
fn change(m: &history::Moved) -> ChangeLine {
    ChangeLine { name: format::name(m.name()), amount: history::amount(m.delta, m.bound()).into(), share: m.share() as f32, grew: m.delta > 0, bound: m.bound(), partial: m.partial, about: format::name(&m.describe()) }
}

impl Window {
    pub fn overview(self: &Rc<Self>) {
        let ui = self.ui();
        let f = ui.global::<FactsOfScan>();
        let v = self.view.borrow();
        if v.tab != OVERVIEW {
            return;
        }
        if let Some(d) = v.drive() {
            let used = d.total.saturating_sub(d.free);
            f.set_free(format::size(d.free).into());
            f.set_free_about(format!("{} used of {}", format::size(used), format::size(d.total)).into());
            f.set_used((used as f64 / d.total.max(1) as f64) as f32);
        }
        match &v.stats {
            Some(s) => {
                f.set_large(format::size(s.large_bytes).into());
                f.set_large_about(format!("{} over 200 MB", plural(s.large_count, "file")).into());
                f.set_scanned(format::count(s.files).into());
                f.set_scanned_about(format!("{} · {}", plural(s.folders, "folder"), format::size(s.bytes)).into());
            }
            None => {
                f.set_large("—".into());
                f.set_large_about("Files over 200 MB".into());
                f.set_scanned("—".into());
                f.set_scanned_about("No scan yet".into());
            }
        }
        f.set_empty(v.done().is_none());
        // Where the space went.
        let account = v.done().zip(v.drive()).and_then(|(s, d)| facts::reconcile(&d.root, d.total, d.free, s, v.bin).map(|a| (s, a)));
        let (mut rows, mut reasons, mut note) = (vec![], vec![], String::new());
        if let Some((s, a)) = &account {
            f.set_told(format!("{}% of the used space is accounted for", (a.share * 100.0).round()).into());
            f.set_told_share(a.share as f32);
            f.set_found(format::size(a.scanned).into());
            f.set_unknown_label(if a.gap >= 0 { "Not explained by the scan" } else { "More than Windows reports" }.into());
            f.set_unknown(format::size(a.gap.unsigned_abs()).into());
            f.set_in_bin(a.bin.map_or(SharedString::new(), |b| format::size(b.bytes).into()));
            rows.push(fact("Used on the drive (Windows)", format::size(a.used), false));
            rows.push(fact("Files found by this scan", format::size(a.scanned), false));
            if let Some(n) = s.allocated {
                rows.push(fact("Space those files occupy on disk", format::size(n), false));
            }
            rows.push(fact(if a.gap >= 0 { "Not explained by the scan" } else { "Scan is larger than Windows reports" }, format::size(a.gap.unsigned_abs()), true));
            if let Some(b) = a.bin {
                rows.push(fact("In the Recycle Bin (Windows)", format!("{} · {}", format::size(b.bytes), plural(b.items, "item")), false));
            }
            reasons = facts::reasons(s, a.bin.is_some());
            note = format!(
                "What is not explained is usually system data (restore points, the page and hibernation files, Windows update files), files this account cannot read{}.",
                if s.allocated.is_none() { ", and the difference between file length and space allocated on disk" } else { ", and space rounded up to whole allocation units" }
            );
        }
        sync(&self.models.account, rows);
        sync(&self.models.reasons, reasons.iter().map(|r| r.as_str().into()).collect());
        f.set_account_note(note.into());
        // File types.
        let shares = v.done().map_or(vec![], |s| facts::type_shares(&s.types, s.bytes));
        sync(&self.models.types, shares.iter().map(|t| TypeLine {
            name: t.kind.ext.as_str().into(), amount: format!("{} · {}%", format::size(t.kind.bytes), (t.share * 100.0).round()).into(), share: t.share as f32, rest: t.rest,
            about: if t.kind.count > 0 { format!("{} · {}", t.kind.ext, plural(t.kind.count, "file")) } else { t.kind.ext.clone() }.into(),
        }).collect());
        let kinds = v.done().map_or(0, |s| s.type_count);
        f.set_types_note(format!("By file extension, across every file the scan read, not only large files.{}", if kinds > 50 { format!(" The largest 50 of {} extensions are tracked.", format::count(kinds)) } else { String::new() }).into());
        self.history(&v, &f);
    }

    /// The line about this drive's history in the settings, which are open over any page.
    pub fn kept(&self) {
        let ui = self.ui();
        let (f, v) = (ui.global::<FactsOfScan>(), self.view.borrow());
        let n = v.history.as_ref().map(|h| h.entries.len());
        f.set_kept(match n {
            _ if v.clearing => "Click again to remove these summaries from this PC. This cannot be undone.".into(),
            Some(0) => "None.".into(),
            Some(n) => format!("{} on record.", plural(n as u64, "scan")),
            // They are read when a scan ends.
            None => "Removes the summaries of this drive's earlier scans.".into(),
        }.into());
        f.set_clear(if v.clearing { "Click again to clear" } else { "Clear history" }.into());
        f.set_can_clear(v.drive().is_some() && n != Some(0));
    }
    /// "Since the last scan" and the earlier scans.
    fn history(&self, v: &crate::window::View, f: &FactsOfScan) {
        let Some(h) = v.history.as_ref().filter(|h| h.current.is_some() || !h.entries.is_empty()) else {
            return f.set_history(HistoryView::default());
        };
        let mut out = HistoryView { shown: true, since: h.current.is_some(), ..Default::default() };
        let (mut grew, mut shrank, mut details, mut notes) = (vec![], vec![], vec![], vec![]);
        if let Some(now) = &h.current {
            let before = history::previous_for(&h.entries, now);
            let whole = now.total.zip(now.free).filter(|_| now.whole);
            match before.and_then(|b| history::compare(b, now).map(|c| (b, c))) {
                Some((b, c)) => {
                    let bar = history::capacity_bar(b, now, &c);
                    let since = when::since(b.at, now.at);
                    out.headline = if bar.delta == 0 { format!("No change {since}") } else { format!("{} {since}", history::amount(bar.delta, false)) }.into();
                    out.way = bar.delta.signum() as i32;
                    (out.bar, out.bar_spoken) = (true, bar.describe().into());
                    (out.from, out.kept, out.added, out.freed) = (bar.from as f32, bar.kept as f32, bar.added as f32, bar.freed as f32);
                    out.left = if bar.drive { format!("Used {} of {}", format::size(bar.used), format::size(bar.total)) } else { format!("{} found", format::size(bar.used)) }.into();
                    out.right = if bar.drive { format!("{} free", format::size(bar.free)).into() } else { SharedString::new() };
                    details.push(fact("Data found by the scan", format!("{} · now {}", signed(c.bytes), format::size(now.bytes)), false));
                    details.push(fact("Files", format!("{} · now {}", signed_count(c.files), format::count(now.files)), false));
                    if let Some(n) = c.allocated {
                        details.push(fact("Space those files occupy on disk", signed(n), false));
                    }
                    if let Some(n) = c.used {
                        details.push(fact("Used on the drive (Windows)", signed(n), false));
                    }
                    if let Some((n, free)) = c.free.zip(now.free) {
                        details.push(fact("Free space on the drive", format!("{} · now {}", signed(n), format::size(free)), false));
                    }
                    out.fine = format!("Compared with the {} of {}. Folder changes cover the 200 largest folders of each scan, and nested folders overlap. ≥ and ≤ mark a limit: that folder is among the largest in only one of the two scans, so it changed by at least that much. Names in italics were not fully read.", b.kind(), when::full(b.at)).into();
                    if c.growing.is_empty() && c.shrinking.is_empty() {
                        notes.push("No folder among the largest changed in size.".to_owned());
                    }
                    if !c.same_exclusions {
                        notes.push("The excluded folders are not the same as in that scan, which can change the figures.".into());
                    }
                    let extra = c.growing.len().saturating_sub(CHANGES_SHOWN) + c.shrinking.len().saturating_sub(CHANGES_SHOWN);
                    if extra > 0 {
                        out.changes_more = if v.all_changes { "Show fewer".into() } else { format!("Show {extra} more").into() };
                    }
                    let shown = if v.all_changes { usize::MAX } else { CHANGES_SHOWN };
                    grew = c.growing.iter().take(shown).map(change).collect();
                    shrank = c.shrinking.iter().take(shown).map(change).collect();
                }
                None => {
                    // The first scan of this kind: nothing to compare, but a whole drive still shows how full it is.
                    out.headline = format!("First {} scan{} on record", if now.full { "Full" } else { "Quick" }, if now.whole { String::new() } else { format!(" of {}", history::base_name(&now.scope)) }).into();
                    if let Some(((total, free), used)) = whole.zip(now.used_share()) {
                        out.left = format!("Used {} of {}", format::size(total.saturating_sub(free)), format::size(total)).into();
                        out.right = format!("{} free", format::size(free)).into();
                        (out.bar, out.bar_spoken, out.kept) = (true, out.left.clone(), used as f32);
                    }
                    notes.push(format!("Scan {} again later to see what changed.", if now.whole { "this drive" } else { "it" }));
                }
            }
            if !h.saved {
                notes.push(format!("This scan could not be added to the history{}, so the next scan cannot be compared with it.", if h.error.is_empty() { String::new() } else { format!(" ({})", h.error) }));
            }
        }
        out.note = notes.join(" ").into();
        let extra = h.entries.len().saturating_sub(PAST_SHOWN);
        if extra > 0 {
            out.past_more = if v.all_past { "Show fewer".into() } else { format!("Show all {}", h.entries.len()).into() };
        }
        let now = when::now();
        let past = h.entries.iter().take(if v.all_past { usize::MAX } else { PAST_SHOWN }).map(|e| {
            let free = e.total.zip(e.free);
            PastLine {
                at: when::short(e.at, now).into(), now: h.current.as_ref().is_some_and(|c| c.at == e.at),
                kind: format!("{}{}", if e.full { "Full" } else { "Quick" }, if e.whole { String::new() } else { format!(" · {}", history::base_name(&e.scope)) }).into(),
                amount: format!("{}{}", format::size(e.bytes), free.map_or(String::new(), |(_, f)| format!(" · {} free", format::size(f)))).into(),
                used: e.used_share().map_or(-1.0, |u| u as f32),
                about: format!("{} · {} · {} scanned{}", e.kind(), when::full(e.at), format::size(e.bytes), free.map_or(String::new(), |(t, f)| format!(" · {} free of {}", format::size(f), format::size(t)))).into(),
            }
        }).collect();
        out.past_note = format!("{} of this drive kept on this PC with folder names, up to 20, and never uploaded. The bar shows how full the drive was.{}", plural(h.entries.len() as u64, "scan"), if h.enabled { "" } else { " New scans are not being remembered (see Settings)." }).into();
        sync(&self.models.grew, grew);
        sync(&self.models.shrank, shrank);
        sync(&self.models.details, details);
        sync(&self.models.past, past);
        f.set_history(out);
    }
    /// Lets the bars of the overview grow to their values once it is on screen.
    pub fn play(self: &Rc<Self>) {
        let ui = self.ui();
        if self.view.borrow().tab != OVERVIEW {
            return;
        }
        ui.global::<FactsOfScan>().set_drawn(false);
        let w = self.clone();
        Timer::single_shot(Duration::from_millis(60), move || w.ui().global::<FactsOfScan>().set_drawn(true));
    }
    pub fn more_changes(self: &Rc<Self>) {
        let on = !self.view.borrow().all_changes;
        self.view.borrow_mut().all_changes = on;
        self.overview();
    }
    pub fn more_past(self: &Rc<Self>) {
        let on = !self.view.borrow().all_past;
        self.view.borrow_mut().all_past = on;
        self.overview();
    }
    /// Asks twice, the second time within a few seconds, instead of opening a dialog.
    pub fn clear_history(self: &Rc<Self>) {
        let Some(key) = self.view.borrow().drive().map(settings::key) else { return };
        if !self.view.borrow().clearing {
            self.view.borrow_mut().clearing = true;
            let w = self.clone();
            self.clear_timer.start(TimerMode::SingleShot, Duration::from_secs(5), move || {
                w.view.borrow_mut().clearing = false;
                w.kept();
            });
            return self.kept();
        }
        self.clear_timer.stop();
        self.view.borrow_mut().clearing = false;
        self.work(move |app| history::clear(app, &key).map(|n| (key, n)), |w, answer| {
            match answer {
                Ok((key, n)) => {
                    let same = w.view.borrow().drive().is_some_and(|d| settings::key(d) == key);
                    if same {
                        w.view.borrow_mut().history = None;
                    }
                    w.notice(format!("Scan history cleared for this drive ({}).", plural(n as u64, "scan")));
                }
                Err(e) => w.notice(format!("Could not clear scan history: {e}")),
            }
            w.kept();
            w.overview();
        });
    }

    // ---------- explained ----------
    pub fn explained(self: &Rc<Self>) {
        let ui = self.ui();
        let g = ui.global::<Findings>();
        let v = self.view.borrow();
        if v.tab != EXPLAINED {
            return;
        }
        let fuller = if v.findings.is_some() && v.tree.is_none() { " Run a Full scan to find more." } else { "" };
        let found = v.findings.as_deref().unwrap_or(&[]);
        g.set_note(if !found.is_empty() {
            let total = found.iter().map(|f| f.total).sum();
            format!("Found {} using {}.{fuller}", plural(found.len() as u64, "familiar thing"), format::size(total))
        } else if v.busy == crate::window::Busy::Scan {
            "Results appear when the scan finishes.".into()
        } else if v.done().is_none() {
            "Scan a drive to see what is using its space.".into()
        } else {
            format!("Nothing familiar was found.{fuller}")
        }.into());
        let old = &self.models.findings;
        sync(old, found.iter().enumerate().map(|(i, f)| {
            let s = &explain::catalog()[f.signature];
            let title: SharedString = s.title.as_str().into();
            let size: SharedString = format!("{}{}", if f.partial { "at least " } else { "" }, format::size(f.total)).into();
            // The same entry keeps its lists, so opening one leaves the keyboard where it is.
            let kept = old.row_data(i).filter(|l| l.title == title && l.size == size && l.count == f.count as i32);
            let (steps, places) = kept.map_or_else(|| {
                let steps: Vec<StepLine> = s.steps.iter().map(|t| StepLine { text: t.text.as_str().into(), command: t.command.as_str().into(), copied: false, tool: t.tool.as_ref().map_or(SharedString::new(), |t| t.1.as_str().into()) }).collect();
                let places: Vec<PlaceLine> = f.places.iter().map(|p| PlaceLine { path: p.path.as_str().into(), size: format::size(p.size).into(), does: if p.folder { "Open folder" } else { "Show in Explorer" }.into() }).collect();
                (ModelRc::new(VecModel::from(steps)), ModelRc::new(VecModel::from(places)))
            }, |l| (l.steps, l.places));
            FindingLine {
                title, size, about: format!("{} · {}", s.group, plural(f.count as u64, "place")).into(), badge: s.badge.as_str().into(), advice: s.advice.as_str().into(), open: v.open.contains(&f.signature), what: s.what.as_str().into(), hint: s.hint.as_str().into(), steps, count: f.count as i32,
                places_title: format!("{} places", format::count(f.count as u64)).into(), places_open: v.open_places.contains(&f.signature), places,
                more: if f.count > f.places.len() { format!("Plus {} smaller places.", format::count((f.count - f.places.len()) as u64)).into() } else { SharedString::new() },
            }
        }).collect());
    }
    fn signature(&self, i: i32) -> Option<usize> {
        self.view.borrow().findings.as_ref()?.get(i as usize).map(|f| f.signature)
    }
    pub fn fold(self: &Rc<Self>, i: i32, places: bool) {
        let Some(s) = self.signature(i) else { return };
        {
            let mut v = self.view.borrow_mut();
            let set = if places { &mut v.open_places } else { &mut v.open };
            if !set.remove(&s) {
                set.insert(s);
            }
        }
        self.explained();
    }
    /// Brings an entry into view; the ones above it are closed or of known height only roughly, so this aims a little high.
    pub fn scroll_to(self: &Rc<Self>, signature: usize) {
        let above = {
            let mut v = self.view.borrow_mut();
            v.open.retain(|s| *s == signature);
            v.findings.as_ref().and_then(|f| f.iter().position(|f| f.signature == signature)).unwrap_or(0)
        };
        self.explained();
        let w = self.clone();
        Timer::single_shot(Duration::from_millis(40), move || w.ui().global::<Findings>().set_top(-(above as f32 * 72.0)));
    }
    /// Copies a command of the catalogue; nothing else can be copied from here.
    pub fn copy_step(self: &Rc<Self>, i: i32, step: i32) {
        let Some(command) = self.signature(i).and_then(|s| explain::catalog()[s].steps.get(step as usize)).map(|s| s.command.clone()).filter(|c| !c.is_empty()) else { return };
        let Some(hwnd) = system::hwnd(&self.ui()) else { return };
        if let Err(e) = system::copy_text(hwnd, &command) {
            return self.notice(format!("Could not copy: {e}"));
        }
        self.copied(i, step, true);
        let w = self.clone();
        Timer::single_shot(Duration::from_secs(2), move || w.copied(i, step, false));
    }
    fn copied(&self, i: i32, step: i32, on: bool) {
        let Some(line) = self.models.findings.row_data(i as usize) else { return };
        if let Some(mut s) = line.steps.row_data(step as usize) {
            s.copied = on;
            line.steps.set_row_data(step as usize, s);
        }
    }
    pub fn open_tool(self: &Rc<Self>, i: i32, step: i32) {
        let Some(id) = self.signature(i).and_then(|s| explain::catalog()[s].steps.get(step as usize)).and_then(|s| s.tool.as_ref()).map(|t| t.0.as_str()) else { return };
        self.work(move |_| actions::open_tool(id), |w, answer| {
            if let Err(e) = answer {
                w.notice(format!("Could not open: {e}"));
            }
        });
    }
    pub fn reveal_place(self: &Rc<Self>, i: i32, place: i32) {
        let path = self.view.borrow().findings.as_ref().and_then(|f| f.get(i as usize)?.places.get(place as usize).map(|p| p.path.clone()));
        if let Some(p) = path {
            self.reveal(p);
        }
    }

    // ---------- the result of a cleanup ----------
    pub fn result(&self, result: &Value) {
        let (ui, s) = (self.ui(), &result["summary"]);
        let moved = result["removed"].as_array().map_or(0, Vec::len) as u64;
        let failed = result["failed"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let mut rows = Vec::new();
        if moved > 0 {
            rows.push(fact("Size moved", format::size(s["bytes"].as_u64().unwrap_or(0)), false));
        }
        let short = s["binCheck"] == "short";
        if let (Some(a), Some(b)) = (s["before"]["free"].as_u64(), s["after"]["free"].as_u64()) {
            rows.push(fact(format!("Free space on {}", s["root"].as_str().unwrap_or("")), format!("{} → {}", format::size(a), format::size(b)), false));
        }
        if let (Some(a), Some(b)) = (facts::Bin::read(&s["before"]["bin"]), facts::Bin::read(&s["after"]["bin"])) {
            rows.push(fact("Recycle Bin", format!("{} → {} · {}", format::size(a.bytes), format::size(b.bytes), plural(b.items, "item")), short));
        }
        for f in failed.iter().take(5) {
            rows.push(fact(history::base_name(f["path"].as_str().unwrap_or("")), f["error"].as_str().unwrap_or(""), true));
        }
        if failed.len() > 5 {
            rows.push(fact("…", format!("{} more were not moved", failed.len() - 5), true));
        }
        let mut notes = Vec::new();
        if moved > 0 {
            notes.push("Moving files to the Recycle Bin does not free space by itself: the space comes back when you empty the bin in Windows.".to_owned());
        }
        if short {
            notes.push("The Recycle Bin grew by fewer items than files were moved, so some may not have gone there. Open the Recycle Bin and check.".into());
        }
        if moved > 0 {
            notes.push("Scan again to refresh folder sizes.".into());
        }
        if let Some(e) = s["journalError"].as_str().filter(|e| !e.is_empty()) {
            notes.push(format!("The cleanup log could not be written: {e}"));
        }
        ui.set_result_title(if moved > 0 { format!("Moved {} to the Recycle Bin", plural(moved, "file")) } else { "Nothing was moved".into() }.into());
        sync(&self.models.result, rows);
        ui.set_result_note(notes.join(" ").into());
        ui.set_result_log(s["journal"].is_string());
        ui.set_result_open(true);
    }
}
