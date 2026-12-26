//! The Files, Folders, Applications and Drivers tabs: which rows are shown, and what each line says.
use crate::format::{self, plural};
use crate::map::files_in;
use crate::protect;
use crate::rows::{self, Filter, Item, Row, SORTS};
use crate::tree::Tree;
use crate::window::{sync, Busy, View, Window, APPS, DRIVERS, FILES, FOLDERS, MAP};
use crate::{explain, when, Line, Listing};
use slint::{ComponentHandle, SharedString};
use std::borrow::Cow;
use std::rc::Rc;

const PAGE: usize = 60;
const LEAST: [u64; 5] = [0, 10_485_760, 104_857_600, 209_715_201, 1_073_741_824];
const KINDS: [&str; 6] = ["", "Video", "Archives", "Images", "Audio", "Other"];
const MONTHS: [u32; 3] = [0, 6, 12];

/// The Folders tab shows one folder from the scan's tree, instead of the list of the largest folders.
fn in_tree(v: &View) -> bool {
    v.tab == FOLDERS && v.node.is_some() && v.detail.is_none() && v.tree.is_some()
}
/// The rows are files that can be ticked.
fn ticks(v: &View) -> bool {
    v.tab == FILES || (v.tab == FOLDERS && v.detail.is_some())
}
/// Every row behind the view, before any filter.
pub fn source(v: &View) -> Cow<'_, [Row]> {
    match v.tab {
        FILES => Cow::Borrowed(&v.results),
        FOLDERS => match (&v.detail, &v.tree, v.node) {
            (Some(d), ..) => Cow::Borrowed(&d.rows),
            (_, Some(t), Some(at)) => Cow::Owned(tree_rows(t, at, &v.results)),
            _ => Cow::Borrowed(&v.folders),
        },
        APPS => Cow::Borrowed(&v.apps),
        DRIVERS => Cow::Borrowed(&v.drivers),
        _ => Cow::Borrowed(&[]),
    }
}
/// One folder from the tree: its subfolders, the largest files the scan kept for it, and two lines for the bytes that
/// are in neither, so the lines add up to its size.
fn tree_rows(t: &Tree, at: usize, results: &[Row]) -> Vec<Row> {
    let node = &t.nodes[at];
    let base = t.path(at);
    let mut out: Vec<Row> = node.children.iter().map(|&c| {
        let n = &t.nodes[c as usize];
        Row { item: Item::Folder, name: n.name.to_string(), path: format!("{}\\{}", base.trim_end_matches('\\'), n.name), size: Some(n.size), files: n.files, kind: "Folder".into(), partial: n.partial, links: 1, ..Row::default() }
    }).collect();
    let files: Vec<Row> = files_in(t, at, results).cloned().collect();
    let named: u64 = files.iter().filter(|f| !f.cloud).filter_map(|f| f.size).sum();
    let any = !files.is_empty();
    out.extend(files);
    if node.direct > named {
        out.push(Row { item: Item::OtherFiles, name: if any { "Other files in this folder" } else { "Files in this folder" }.into(), size: Some(node.direct - named), ..Row::default() });
    }
    if t.left_out(at) > 0 {
        out.push(Row { item: Item::SmallFolders, name: "Smaller folders".into(), size: Some(t.left_out(at)), ..Row::default() });
    }
    out
}
fn sort(v: &View) -> usize {
    v.detail.as_ref().filter(|_| v.tab == FOLDERS).map_or(v.sort[v.tab], |d| d.sort)
}
fn least(v: &View) -> usize {
    v.detail.as_ref().filter(|_| v.tab == FOLDERS).map_or(v.least[v.tab], |d| d.least)
}
/// The places in `rows` that pass the search and the filters, in order.
pub fn passing(v: &View, rows: &[Row]) -> Vec<usize> {
    let f = Filter {
        query: v.query.clone(),
        minimum: if in_tree(v) { 0 } else { LEAST[least(v)] },
        kind: if v.tab == FILES { KINDS[v.kind] } else { "" }.into(),
        older_months: if ticks(v) { MONTHS[v.age] } else { 0 },
        sort: SORTS[sort(v)],
    };
    rows::filter(rows, &f, when::now())
}
/// Why a file can only be looked at, or None when it may be offered for the Recycle Bin. The cleanup step checks again.
fn refusal(r: &Row) -> Option<String> {
    if r.cloud {
        return Some("Cloud-only: it is not stored on this PC, so it cannot be recycled here.".into());
    }
    if r.links > 1 {
        return Some(protect::HARDLINK_NOTE.into());
    }
    protect::protected_reason(&r.path).map(|why| format!("Protected: {why}. Open its folder to review it."))
}
fn can_tick(r: &Row) -> bool {
    r.item == Item::File && refusal(r).is_none()
}
pub fn node_summary(t: &Tree, at: usize) -> String {
    let n = &t.nodes[at];
    let small = t.left_out(at);
    format!(
        "{} · {} including subfolders · {} directly in this folder · {} shown{} · {}",
        format::size(n.size), plural(n.files, "file"), format::size(n.direct), plural(n.children.len() as u64, "subfolder"),
        if small > 0 { format!(" · {} in smaller folders", format::size(small)) } else { String::new() },
        if n.partial { "Partial contents" } else { "From the scan" }
    )
}

fn line(v: &View, r: &Row) -> Line {
    let (file, folder, app) = (r.item == Item::File, r.item == Item::Folder, r.item == Item::App);
    let summary = matches!(r.item, Item::OtherFiles | Item::SmallFolders);
    let mut tags = Vec::new();
    if file {
        if r.links > 1 {
            tags.push(format!("{} links", r.links));
        }
        if protect::protected_reason(&r.path).is_some() {
            tags.push("Protected".into());
        }
        if r.cloud {
            tags.push("Cloud only".into());
        }
    }
    let why = if file { refusal(r) } else { None };
    let explained = if r.path.is_empty() { None } else { v.tags.get(&explain::key(&r.path)).map(|&s| explain::catalog()[s].title.as_str()) };
    let note = match r.item { Item::OtherFiles => "Not listed one by one", Item::SmallFolders => "Too small to list one by one", _ => "" };
    let about = if r.missing {
        format!("{}. Windows still lists this entry, but its folder no longer exists; its size is what the installer recorded.", r.path)
    } else if summary {
        format!("{}. {note}. Use Review every file here for the full list.", r.name)
    } else if folder {
        format!("Explore contents: {}", r.path)
    } else {
        let date = r.modified.filter(|_| file).map_or(String::new(), |m| format!(" · Modified {}", when::full(m)));
        format!("{}: {}{date}{}", if file { "Show in Explorer" } else { "Open folder" }, r.path, why.as_ref().map_or(String::new(), |w| format!(" · {w}")))
    };
    let size = r.size.map_or("Unknown".into(), format::size);
    Line {
        spoken: format!("{}, {size}. {about}", r.name).into(),
        name: format::name(&r.name),
        path: r.path.as_str().into(),
        date: r.modified.filter(|_| file).map_or(SharedString::new(), |m| format!("Modified {}", when::date(m)).into()),
        tags: tags.join(" · ").into(),
        gone: r.missing,
        kind: if summary { note.into() } else if file { r.kind.as_str().into() } else if folder { plural(r.files, "file").into() } else if r.publisher.is_empty() { r.kind.as_str().into() } else { r.publisher.as_str().into() },
        kind_more: if app { r.version.as_str().into() } else { SharedString::new() },
        size: size.into(),
        size_more: if app {
            format!("{}{}", r.source.strip_suffix(" · folder not found").filter(|_| r.missing).unwrap_or(&r.source), if r.inferred { " · path guessed" } else { "" }).into()
        } else if r.partial { "Partial contents".into() } else { SharedString::new() },
        icon: match r.item { Item::File | Item::OtherFiles => 0, Item::Folder | Item::SmallFolders => 1, Item::App => 2 },
        checkable: file && why.is_none(),
        checked: file && v.selected.contains(&r.path),
        opens: !(summary || r.missing || (folder && v.busy != Busy::No)),
        folder: !summary && !r.missing,
        explained: explained.unwrap_or("").into(),
        about: about.into(),
    }
}
/// One sentence when some entries point to a folder that is gone.
fn gone_note(rows: &[Row]) -> String {
    match rows.iter().filter(|r| r.missing).count() as u64 {
        0 => String::new(),
        1 => " 1 entry points to a folder that no longer exists (marked Folder not found): Windows still lists it, and its size is what the installer recorded, not what is on disk.".into(),
        n => format!(" {} entries point to folders that no longer exist (marked Folder not found): Windows still lists them, and their sizes are what the installer recorded, not what is on disk.", format::count(n)),
    }
}
fn without_place(n: u64, one: &str, many: &str) -> String {
    match n {
        0 => String::new(),
        1 => format!(" 1 {one} without a location is not listed."),
        n => format!(" {} {many} without a location are not listed.", format::count(n)),
    }
}
/// What the "i" beside the filters says about the list.
fn note(v: &View, rows: &[Row]) -> String {
    match v.tab {
        FILES => "The largest files the scan found, over 200 MB. Click a name to show the file in Explorer.\n\nThe modified date is not the last time a file was used. Files marked Protected, Cloud only or with several links can be looked at but not selected.".into(),
        FOLDERS if v.detail.is_some() => format!("Everything directly in this folder, including small files. Click a folder to open it, or a file name to show it in Explorer.{}", if v.age > 0 { " The date filter shows files only." } else { "" }),
        FOLDERS if in_tree(v) => "Subfolders and the largest files directly in this folder, from the scan. To see every file, with checkboxes, choose Review every file here.".into(),
        FOLDERS => "The largest folders of the scan. A folder's size includes its subfolders, so rows overlap and do not add up to the drive.".into(),
        APPS => format!("Estimated sizes come from Windows. A Full scan measures the install folders it can read. Shared folders may overlap.{}{}", without_place(v.unlocated, "entry", "entries"), gone_note(rows)),
        _ => format!("Driver packages that Windows lists with a location on this drive. Sizes may overlap. DriveScope does not remove drivers.{}{}", without_place(v.unlocated_drivers, "package", "packages"), gone_note(rows)),
    }
}
/// What must be known to read the list rightly, so it stands above it: something is missing from it.
fn alert(v: &View) -> String {
    let limit = v.stats.as_ref().map_or(2000, |s| s.limit);
    let more = |n: u64, what: &str| if n > limit { format!("Showing the largest {} of {} {what}.", format::count(limit), format::count(n)) } else { String::new() };
    match v.tab {
        FILES => more(v.stats.as_ref().map_or(0, |s| s.large_count), "files"),
        FOLDERS => match &v.detail {
            Some(d) if d.found > d.stats.limit => format!("Showing the largest {} of {} items.", format::count(d.stats.limit), format::count(d.found)),
            Some(_) => String::new(),
            None if in_tree(v) => String::new(),
            None => more(v.stats.as_ref().map_or(0, |s| s.folder_count), "folders"),
        },
        _ => v.apps_error.clone(),
    }
}
/// What an empty list says: why it is empty, and what to do about it.
fn empty_text(v: &View, any: bool) -> (String, String) {
    let what = ["", "", "files", "folders", "applications", "drivers", ""][v.tab];
    if v.tab == APPS || v.tab == DRIVERS {
        if v.apps_loading {
            return (format!("Loading {what}…"), String::new());
        }
        return (format!("No {what} to show"), if !v.apps_error.is_empty() { v.apps_error.clone() } else if any { "Clear the search or choose a lower size.".into() } else { "Windows lists none on this drive.".into() });
    }
    let (title, text): (String, &str) = match v.busy {
        Busy::Browse => ("Reviewing folder…".into(), "The list appears when the review finishes."),
        Busy::Scan => ("Scanning…".into(), "Results appear when the scan finishes."),
        _ if v.detail.is_some() && v.tab == FOLDERS => ("No matching items".into(), "The folder is empty, or nothing in it matches your filters."),
        _ => match &v.stats {
            Some(s) => (format!("No matching {what}"), if s.full { "Clear the search or choose a lower size." } else { "Clear the search or choose a lower size. A Full scan covers more folders." }),
            None => ("No scan results".into(), "Choose a scan mode, then scan the drive."),
        },
    };
    (title, text.into())
}

impl Window {
    pub fn list(self: &Rc<Self>) {
        let ui = self.ui();
        let l = ui.global::<Listing>();
        let (lines, on_page) = {
            let mut v = self.view.borrow_mut();
            let v = &mut *v;
            let rows = source(v);
            let list = passing(v, &rows);
            let page = v.page.min(list.len().saturating_sub(1) / PAGE);
            let on_page: Vec<Row> = list.iter().skip(page * PAGE).take(PAGE).map(|&i| rows[i].clone()).collect();
            let (tree_mode, tick, inventory) = (in_tree(v), ticks(v), v.tab == APPS || v.tab == DRIVERS);
            l.set_checks(tick);
            l.set_files(v.tab == FILES);
            l.set_dated(tick);
            l.set_fixed_size(tree_mode);
            l.set_kind(v.kind as i32);
            l.set_age(v.age as i32);
            l.set_least(least(v) as i32);
            l.set_sort(sort(v) as i32);
            if l.get_query() != v.query.as_str() {
                l.set_query(v.query.as_str().into());
            }
            let what = if v.detail.is_some() && v.tab == FOLDERS { "folder contents" } else { ["", "", "files", "folders", "applications", "drivers", ""][v.tab] };
            l.set_search_hint(format!("Search {what} or paths").into());
            l.set_kind_head(if v.tab == FOLDERS { if v.detail.is_some() { "Type / contents" } else { "Contents" } } else if inventory { "Publisher" } else { "Type" }.into());
            l.set_size_head(match sort(v) { 0 => "Size ↓", 1 => "Size ↑", _ => "Size" }.into());
            l.set_note(note(v, &rows).into());
            l.set_alert(alert(v).into());
            let (place, about) = match (&v.detail, &v.tree) {
                (Some(d), _) if v.tab == FOLDERS => {
                    let s = &d.stats;
                    let part = |n: u64, text: String| if n > 0 { format!(" · {text}") } else { String::new() };
                    (s.scope.clone(), format!("{} · {} including subfolders · {} · {}{}{}{}", format::size(s.bytes), plural(s.files, "file"), plural(d.found, "item"), if d.partial { "Partial contents" } else { "Complete" }, part(s.excluded, format!("{} excluded", format::count(s.excluded))), part(s.skipped, format!("{} could not be read", format::count(s.skipped))), part(s.links, format!("{} skipped", plural(s.links, "link")))))
                }
                (_, Some(t)) if tree_mode => (t.path(v.node.unwrap_or(0)), node_summary(t, v.node.unwrap_or(0))),
                _ => Default::default(),
            };
            l.set_place(place.into());
            l.set_place_about(about.into());
            l.set_can_review(tree_mode);
            l.set_can_explore(v.tab == FOLDERS && v.detail.is_none() && !tree_mode && v.done().is_some());
            l.set_can_export((v.done().is_some() || (v.detail.is_some() && v.tab == FOLDERS)) && !tree_mode && (!list.is_empty() || !v.selected.is_empty()));
            l.set_export_text(if v.selected.is_empty() { "Export view CSV" } else { "Export selected CSV" }.into());
            let (title, text) = empty_text(v, !rows.is_empty());
            l.set_empty_title(title.into());
            l.set_empty_text(text.into());
            let total = list.len();
            l.set_page_text(if total == 0 { "No results".into() } else { format!("{}–{} of {} {}", page * PAGE + 1, (page * PAGE + PAGE).min(total), format::count(total as u64), if what == "folder contents" { "items" } else { what }).into() });
            l.set_pages(total > PAGE);
            l.set_has_before(page > 0);
            l.set_has_after((page + 1) * PAGE < total);
            l.set_manage(v.tab == APPS);
            let chosen: Vec<&Row> = if tick { rows.iter().filter(|r| r.item == Item::File && v.selected.contains(&r.path)).collect() } else { vec![] };
            l.set_any_chosen(!chosen.is_empty());
            l.set_chosen(match (tick, chosen.len()) {
                (false, _) if v.tab == APPS => "Remove applications in Windows. DriveScope does not uninstall anything.".into(),
                (false, _) => SharedString::new(),
                (_, 0) => "No files selected. Selected files move to the Recycle Bin after you confirm.".into(),
                (_, n) => format!("{} selected · {}", format::count(n as u64), format::size(chosen.iter().filter_map(|r| r.size).sum())).into(),
            });
            let can: Vec<&Row> = on_page.iter().filter(|r| can_tick(r)).collect();
            let on = can.iter().filter(|r| v.selected.contains(&r.path)).count();
            l.set_page_checkable(!can.is_empty());
            l.set_page_checked(if on == 0 { 0 } else if on == can.len() { 2 } else { 1 });
            let lines: Vec<Line> = on_page.iter().map(|r| line(v, r)).collect();
            v.page = page;
            (lines, on_page)
        };
        self.view.borrow_mut().on_page = on_page;
        sync(&self.models.lines, lines);
    }
    /// A changed search, filter or order starts again at the first page.
    fn again(self: &Rc<Self>) {
        self.view.borrow_mut().page = 0;
        self.ui().global::<Listing>().set_top(0.0);
        self.list();
    }
    pub fn search(self: &Rc<Self>, text: String) {
        self.view.borrow_mut().query = text;
        self.again();
    }
    pub fn set_kind(self: &Rc<Self>, i: usize) {
        self.view.borrow_mut().kind = i.min(KINDS.len() - 1);
        self.again();
    }
    pub fn set_age(self: &Rc<Self>, i: usize) {
        self.view.borrow_mut().age = i.min(MONTHS.len() - 1);
        self.again();
    }
    pub fn set_least(self: &Rc<Self>, i: usize) {
        {
            let mut v = self.view.borrow_mut();
            let (i, tab) = (i.min(LEAST.len() - 1), v.tab);
            match v.detail.as_mut().filter(|_| tab == FOLDERS) {
                Some(d) => d.least = i,
                None => v.least[tab] = i,
            }
        }
        self.again();
    }
    pub fn set_sort(self: &Rc<Self>, i: usize) {
        {
            let mut v = self.view.borrow_mut();
            let (i, tab) = (i.min(if ticks(&v) { SORTS.len() } else { 4 } - 1), v.tab);
            match v.detail.as_mut().filter(|_| tab == FOLDERS) {
                Some(d) => d.sort = i,
                None => v.sort[tab] = i,
            }
        }
        self.again();
    }
    pub fn turn(self: &Rc<Self>, by: i32) {
        {
            let mut v = self.view.borrow_mut();
            v.page = v.page.saturating_add_signed(by as isize);
        }
        self.ui().global::<Listing>().set_top(0.0);
        self.list();
    }
    fn row(&self, i: i32) -> Option<Row> {
        self.view.borrow().on_page.get(i as usize).cloned()
    }
    pub fn tick(self: &Rc<Self>, i: i32, on: bool) {
        let Some(r) = self.row(i).filter(can_tick) else { return };
        {
            let mut v = self.view.borrow_mut();
            if v.busy != Busy::No {
                return;
            }
            if on { v.selected.insert(r.path) } else { v.selected.remove(&r.path) };
        }
        self.list();
    }
    pub fn tick_page(self: &Rc<Self>, on: bool) {
        {
            let mut v = self.view.borrow_mut();
            let page: Vec<String> = v.on_page.iter().filter(|r| can_tick(r)).map(|r| r.path.clone()).collect();
            for p in page {
                if on { v.selected.insert(p) } else { v.selected.remove(&p) };
            }
        }
        self.list();
    }
    pub fn open_row(self: &Rc<Self>, i: i32) {
        match self.row(i) {
            Some(r) if r.item == Item::Folder => self.open_folder(r.path),
            Some(r) if !r.missing && !r.path.is_empty() => self.reveal(r.path),
            _ => {}
        }
    }
    pub fn reveal_row(self: &Rc<Self>, i: i32) {
        if let Some(r) = self.row(i).filter(|r| !r.path.is_empty()) {
            self.reveal(r.path);
        }
    }
    /// A folder in a list: from the scan's tree when it has it, otherwise a reading of just that folder.
    fn open_folder(self: &Rc<Self>, path: String) {
        let at = {
            let v = self.view.borrow();
            v.tree.as_ref().filter(|_| v.detail.is_none()).and_then(|t| t.lookup(&path))
        };
        match at {
            Some(i) => self.show_node(Some(i)),
            None => self.explore(path),
        }
    }
    /// A folder of the tree in the Folders tab, or the list of the largest folders.
    pub fn show_node(self: &Rc<Self>, node: Option<usize>) {
        {
            let mut v = self.view.borrow_mut();
            if !matches!(v.busy, Busy::No | Busy::Scan) {
                return;
            }
            (v.node, v.page, v.detail) = (node, 0, None);
            v.trail.clear();
            v.selected.clear();
            v.query.clear();
        }
        self.ui().set_hint(SharedString::new());
        self.ui().global::<Listing>().set_top(0.0);
        self.show();
    }
    /// The list of the largest folders again, after a folder was shown in full.
    pub fn leave_folder(self: &Rc<Self>) {
        self.view.borrow_mut().age = 0;
        self.show_node(None);
    }
    pub fn crumb(self: &Rc<Self>, i: i32) {
        let trail = {
            let v = self.view.borrow();
            if v.tab == FOLDERS && v.detail.is_some() { Some(v.trail.get(i.max(0) as usize).cloned()) } else { None }
        };
        match trail {
            _ if i < 0 => self.leave_folder(),
            Some(p) => if let Some(p) = p { self.explore(p) },
            None if self.view.borrow().tab == MAP => self.open(i as usize),
            None => self.show_node(Some(i as usize)),
        }
    }
    /// The folder on view, in Explorer.
    pub fn reveal_here(self: &Rc<Self>) {
        let path = {
            let v = self.view.borrow();
            match (&v.detail, &v.tree) {
                (Some(d), _) if v.tab == FOLDERS => d.stats.scope.clone(),
                (_, Some(t)) => t.path(v.node.unwrap_or(0)),
                _ => return,
            }
        };
        self.reveal(path);
    }
    /// Every file of the folder on view, by reading that folder again.
    pub fn review_here(self: &Rc<Self>) {
        let path = {
            let v = self.view.borrow();
            let Some(t) = v.tree.as_ref().filter(|_| v.busy == Busy::No) else { return };
            t.path(v.node.unwrap_or(0))
        };
        {
            let mut v = self.view.borrow_mut();
            v.detail = None;
            v.trail.clear();
        }
        self.go(FOLDERS);
        self.explore(path);
    }
    pub fn explore_scan(self: &Rc<Self>) {
        if self.view.borrow().tree.is_some() {
            return self.show_node(Some(0));
        }
        let scope = self.view.borrow().stats.as_ref().map(|s| s.scope.clone());
        if let Some(s) = scope {
            self.explore(s);
        }
    }
    /// Another tab.
    pub fn go(self: &Rc<Self>, tab: usize) {
        {
            let v = self.view.borrow();
            if !matches!(v.busy, Busy::No | Busy::Scan) || (v.tab == tab && v.detail.is_none()) {
                return;
            }
        }
        {
            let mut v = self.view.borrow_mut();
            // The Folders tab again leaves the folder read in full; any other tab only looks elsewhere for a while.
            if v.tab == tab {
                (v.detail, v.node, v.age) = (None, None, 0);
                v.trail.clear();
            }
            (v.tab, v.page, v.lit) = (tab, 0, None);
            v.selected.clear();
            v.query.clear();
        }
        let ui = self.ui();
        ui.set_hint(SharedString::new());
        self.halt();
        ui.global::<Listing>().set_top(0.0);
        self.show();
        if tab == MAP {
            self.idle_gauge();
        }
        self.play();
    }
    /// The "Explained" tag: opens that entry.
    pub fn explain_row(self: &Rc<Self>, i: i32) {
        let Some(r) = self.row(i) else { return };
        let signature = self.view.borrow().tags.get(&explain::key(&r.path)).copied();
        if let Some(s) = signature {
            self.view.borrow_mut().open.insert(s);
            self.go(crate::window::EXPLAINED);
            self.scroll_to(s);
        }
    }
}
