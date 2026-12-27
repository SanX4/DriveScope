//! Scan history: a compact summary of each finished scan, the comparison of two of them, and the one file they are
//! kept in, in the format every version has used. `tests/vectors/ui.json` holds answers it must keep giving. Summaries hold folder paths, so they stay on this PC.
use crate::actions;
use crate::facts::Type;
use crate::format;
use crate::state::App;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const MAX_ENTRIES: usize = 20;
const MAX_VOLUMES: usize = 64;
const TOP_FOLDERS: usize = 200;
const TOP_TYPES: usize = 20;
const MAX_EXCLUSIONS: usize = 100;
/// A longer path is left out, never cut: a cut path would match the wrong folder.
const MAX_PATH: usize = 1024;
const DEFAULT_FOLDER_FLOOR: u64 = 10 * 1024 * 1024;
/// Folders listed per direction in a comparison.
const MAX_SHOWN: usize = 8;

#[derive(Clone, PartialEq, Debug)]
pub struct Folder {
    pub path: String,
    pub size: u64,
    pub files: u64,
    pub partial: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    pub at: i64,
    pub scope: String,
    pub full: bool,
    pub whole: bool,
    pub engine: String,
    pub files: u64,
    pub folders: u64,
    pub bytes: u64,
    pub allocated: Option<u64>,
    pub skipped: u64,
    pub total: Option<u64>,
    pub free: Option<u64>,
    /// Every folder that is not in `top` was at most this large when the scan ran.
    pub floor: u64,
    pub top: Vec<Folder>,
    pub types: Vec<Type>,
    pub exclusions: Vec<String>,
}

fn units(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
fn count(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n < 1 << 53)
}
fn text(v: &Value, max: usize) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty() && s.encode_utf16().count() <= max).map(str::to_owned)
}
fn same_scope(a: &str, b: &str) -> bool {
    let trim = |p: &str| p.trim_end_matches(['\\', '/']).to_lowercase();
    trim(a) == trim(b)
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn folders(v: &Value) -> Vec<Folder> {
    let mut out: Vec<Folder> = list(v).iter().filter_map(|f| Some(Folder { path: text(&f["path"], MAX_PATH)?, size: count(&f["size"])?, files: count(&f["files"]).unwrap_or(0), partial: f["partial"] == 1 || f["partial"] == true })).collect();
    out.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| units(&a.path, &b.path)));
    out
}

impl Entry {
    /// A stored or freshly made summary; anything that is not one gives None.
    fn read(e: &Value) -> Option<Entry> {
        let mut top = folders(&e["top"]);
        top.truncate(TOP_FOLDERS);
        let mut types: Vec<Type> = list(&e["types"]).iter().filter_map(|t| Some(Type { ext: text(&t["ext"], 64)?, bytes: count(&t["bytes"])?, count: count(&t["count"]).unwrap_or(0) })).collect();
        types.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| units(&a.ext, &b.ext)));
        types.truncate(TOP_TYPES);
        let mut exclusions: Vec<String> = list(&e["exclusions"]).iter().filter_map(|p| text(p, MAX_PATH)).map(|p| p.to_lowercase()).collect();
        exclusions.sort_by(|a, b| units(a, b));
        exclusions.dedup();
        exclusions.truncate(MAX_EXCLUSIONS);
        Some(Entry {
            at: e["at"].as_i64().filter(|n| *n > 0 && *n < 1 << 53)?,
            scope: text(&e["scope"], MAX_PATH)?,
            full: match e["mode"].as_str()? {
                "full" => true,
                "quick" => false,
                _ => return None,
            },
            whole: e["whole"] == true,
            engine: e["engine"].as_str().unwrap_or("").chars().take(16).collect(),
            files: count(&e["files"])?,
            folders: count(&e["folderCount"])?,
            bytes: count(&e["bytes"])?,
            allocated: count(&e["allocated"]),
            skipped: count(&e["skipped"]).unwrap_or(0),
            total: count(&e["total"]),
            free: count(&e["free"]),
            floor: count(&e["floor"]).unwrap_or(DEFAULT_FOLDER_FLOOR),
            top,
            types,
            exclusions,
        })
    }
    fn json(&self) -> Value {
        json!({
            "v": 1, "at": self.at, "scope": self.scope, "mode": if self.full { "full" } else { "quick" }, "whole": self.whole, "engine": self.engine,
            "files": self.files, "folderCount": self.folders, "bytes": self.bytes, "allocated": self.allocated, "skipped": self.skipped,
            "total": self.total, "free": self.free, "floor": self.floor,
            "top": self.top.iter().map(|f| json!({"path": f.path, "size": f.size, "files": f.files, "partial": u8::from(f.partial)})).collect::<Vec<_>>(),
            "types": self.types.iter().map(|t| json!({"ext": t.ext, "bytes": t.bytes, "count": t.count})).collect::<Vec<_>>(),
            "exclusions": self.exclusions,
        })
    }
    fn used(&self) -> Option<i64> {
        Some(self.total? as i64 - self.free? as i64)
    }
    /// How full the drive was at the time of the scan, 0..1; None when Windows reported no size then.
    pub fn used_share(&self) -> Option<f64> {
        let total = self.total.filter(|t| *t > 0)?;
        Some((self.used()? as f64 / total as f64).clamp(0.0, 1.0))
    }
    pub fn kind(&self) -> String {
        format!("{} scan of {}", if self.full { "Full" } else { "Quick" }, if self.whole { "the whole drive" } else { &self.scope })
    }
    fn comparable(&self, other: &Entry) -> bool {
        self.full == other.full && same_scope(&self.scope, &other.scope)
    }
}

/// The summary of a finished scan (the scanner's last message), or None for a stopped, failed or unfinished one.
/// `drive` is its root, size and free space as Windows reported them when the scan ended.
pub fn summarize(stats: &Value, drive: Option<(&str, u64, u64)>, now: i64) -> Option<Entry> {
    if stats["done"] != true || stats["cancelled"] == true || stats["error"].is_string() {
        return None;
    }
    let top = folders(&stats["folderResults"]);
    let floor = match top.get(TOP_FOLDERS - 1) {
        Some(last) => last.size,
        None => count(&stats["folderMinSize"]).unwrap_or(DEFAULT_FOLDER_FLOOR),
    };
    let scope = stats["scope"].as_str().unwrap_or("");
    let entry = json!({
        "at": now, "scope": scope, "mode": stats["mode"], "whole": drive.is_some_and(|d| same_scope(scope, d.0)), "engine": stats["engine"],
        "files": stats["files"], "folderCount": stats["folders"], "bytes": stats["bytes"], "allocated": stats["allocatedBytes"], "skipped": stats["skipped"],
        "total": drive.map(|d| d.1), "free": drive.map(|d| d.2), "floor": floor, "types": stats["extensions"], "exclusions": stats["exclusions"],
    });
    let mut entry = Entry::read(&entry)?;
    entry.top = top;
    entry.top.truncate(TOP_FOLDERS);
    Some(entry)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Grew,
    Shrank,
    /// Only in the newer scan's list of the largest folders, so the change is a lower bound.
    New,
    /// Only in the older scan's list.
    Dropped,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Moved {
    pub path: String,
    pub before: Option<u64>,
    pub after: Option<u64>,
    pub delta: i64,
    pub change: Change,
    pub partial: bool,
}
impl Moved {
    pub fn bound(&self) -> bool {
        matches!(self.change, Change::New | Change::Dropped)
    }
    /// The part of the folder's bar that changed; the rest it already had (or still has).
    pub fn share(&self) -> f64 {
        let whole = if self.delta > 0 { self.after } else { self.before };
        whole.filter(|w| *w > 0).map_or(0.0, |w| (self.delta.unsigned_abs() as f64 / w as f64).clamp(0.0, 1.0))
    }
    pub fn name(&self) -> &str {
        base_name(&self.path)
    }
    /// The row as a sentence: its name, how it changed, and what is only a bound.
    pub fn describe(&self) -> String {
        let (name, by) = (self.name(), format::size(self.delta.unsigned_abs()));
        let (before, after) = (format::size(self.before.unwrap_or(0)), format::size(self.after.unwrap_or(0)));
        let line = match self.change {
            Change::New => format!("{name}: new among the largest folders, now {after}; grew by at least {by}"),
            Change::Dropped => format!("{name}: no longer among the largest folders, was {before}; shrank by at least {by}"),
            Change::Grew => format!("{name}: {before} → {after}, grew by {by}"),
            Change::Shrank => format!("{name}: {before} → {after}, shrank by {by}"),
        };
        line + if self.partial { "; not fully read, so its size may be higher" } else { "" }
    }
}
pub fn base_name(p: &str) -> &str {
    p.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).unwrap_or(p)
}

pub struct Comparison {
    pub bytes: i64,
    pub files: i64,
    pub allocated: Option<i64>,
    pub used: Option<i64>,
    pub free: Option<i64>,
    pub same_exclusions: bool,
    pub growing: Vec<Moved>,
    pub shrinking: Vec<Moved>,
}
/// The newest earlier scan of the same folder in the same mode. `entries` is newest first.
pub fn previous_for<'a>(entries: &'a [Entry], current: &Entry) -> Option<&'a Entry> {
    entries.iter().find(|e| e.at < current.at && e.comparable(current))
}
/// What changed. Folders are matched by path, ignoring case. A folder in only one of the two lists was at most the other
/// scan's `floor` there, so its change is a lower bound, left out when that bound says nothing.
pub fn compare(previous: &Entry, current: &Entry) -> Option<Comparison> {
    if !previous.comparable(current) {
        return None;
    }
    let index = |e: &'_ Entry| -> HashMap<String, usize> { e.top.iter().enumerate().map(|(i, f)| (f.path.to_lowercase(), i)).collect() };
    let (before, after) = (index(previous), index(current));
    let mut rows: Vec<Moved> = Vec::new();
    for (key, &i) in &after {
        let now = &current.top[i];
        match before.get(key).map(|&j| &previous.top[j]) {
            Some(then) if now.size != then.size => {
                let delta = now.size as i64 - then.size as i64;
                rows.push(Moved { path: now.path.clone(), before: Some(then.size), after: Some(now.size), delta, change: if delta > 0 { Change::Grew } else { Change::Shrank }, partial: now.partial || then.partial });
            }
            None if now.size > previous.floor => rows.push(Moved { path: now.path.clone(), before: None, after: Some(now.size), delta: (now.size - previous.floor) as i64, change: Change::New, partial: now.partial }),
            _ => {}
        }
    }
    for (key, &i) in &before {
        let then = &previous.top[i];
        if !after.contains_key(key) && current.floor < then.size {
            rows.push(Moved { path: then.path.clone(), before: Some(then.size), after: None, delta: current.floor as i64 - then.size as i64, change: Change::Dropped, partial: then.partial });
        }
    }
    rows.sort_by(|a, b| b.delta.unsigned_abs().cmp(&a.delta.unsigned_abs()).then_with(|| units(&a.path, &b.path)));
    let (mut growing, mut shrinking): (Vec<Moved>, Vec<Moved>) = rows.into_iter().partition(|r| r.delta > 0);
    growing.truncate(MAX_SHOWN);
    shrinking.truncate(MAX_SHOWN);
    let gap = |a: Option<i64>, b: Option<i64>| Some(b? - a?);
    let signed = |v: Option<u64>| v.map(|n| n as i64);
    Some(Comparison {
        bytes: current.bytes as i64 - previous.bytes as i64,
        files: current.files as i64 - previous.files as i64,
        allocated: gap(signed(previous.allocated), signed(current.allocated)),
        used: gap(previous.used(), current.used()),
        free: gap(signed(previous.free), signed(current.free)),
        same_exclusions: previous.exclusions == current.exclusions,
        growing,
        shrinking,
    })
}

// ---------- the bar of the whole change ----------
/// Shares of the main bar. `kept` was there before and still is, `added` is growth, `freed` was given back; `from` is
/// where the bar started. A whole-drive scan draws the drive; anything else is drawn against the larger of the two scans.
#[derive(Debug)]
pub struct Bar {
    pub drive: bool,
    pub delta: i64,
    pub kept: f64,
    pub added: f64,
    pub freed: f64,
    pub from: f64,
    pub used: u64,
    pub total: u64,
    pub free: u64,
}
/// A change that exists is never thinner than this share of its bar.
const MIN_VISIBLE: f64 = 0.006;
pub fn capacity_bar(previous: &Entry, current: &Entry, c: &Comparison) -> Bar {
    let share = |n: u64, scale: u64| if scale > 0 { (n as f64 / scale as f64).clamp(0.0, 1.0) } else { 0.0 };
    let whole = current.total.filter(|t| current.whole && *t > 0).zip(current.free).zip(previous.used()).zip(c.used);
    let (drive, delta, before, after, scale, free) = match whole {
        Some((((total, free), was), used)) => (true, used, was.clamp(0, total as i64) as u64, (total as i64 - free as i64).clamp(0, total as i64) as u64, total, free),
        None => (false, current.bytes as i64 - previous.bytes as i64, previous.bytes, current.bytes, previous.bytes.max(current.bytes), 0),
    };
    let bump = |s: f64| if s > 0.0 { s.max(MIN_VISIBLE) } else { s };
    let change = bump(share(after.abs_diff(before), scale));
    let (added, freed) = if after > before { (change, 0.0) } else { (0.0, change) };
    let kept = share(before.min(after), scale).min(1.0 - added - freed);
    Bar { drive, delta, kept, added, freed, from: (kept + freed).min(1.0), used: after, total: if drive { scale } else { 0 }, free }
}
impl Bar {
    pub fn describe(&self) -> String {
        let more = match self.delta {
            0 => "the same as the last scan".into(),
            d if d > 0 => format!("{} more than the last scan", format::size(d as u64)),
            d => format!("{} less than the last scan", format::size(d.unsigned_abs())),
        };
        if self.drive { format!("Used {} of {}, {more}", format::size(self.used), format::size(self.total)) } else { format!("Data found {}, {more}", format::size(self.used)) }
    }
}
/// "+5.5 GB", "−701.3 MB", and "≥ +2.9 GB" or "≤ −2.9 GB" when it is only a bound.
pub fn amount(delta: i64, bound: bool) -> String {
    let sign = match delta.cmp(&0) {
        Ordering::Greater => "+",
        Ordering::Less => "−",
        Ordering::Equal => "",
    };
    format!("{}{sign}{}", if !bound { "" } else if delta < 0 { "≤ " } else { "≥ " }, format::size(delta.unsigned_abs()))
}

// ---------- the stored file ----------
struct Volume {
    root: String,
    entries: Vec<Entry>,
}
struct Stored {
    /// The "remember finished scans" choice; only an explicit false turns remembering off.
    enabled: bool,
    volumes: HashMap<String, Volume>,
}
/// Reads the stored file defensively: it is plain JSON that a person (or a crash) may have damaged.
fn sanitize(raw: &Value) -> Stored {
    let mut found: Vec<(String, Volume)> = Vec::new();
    for (key, v) in raw["volumes"].as_object().into_iter().flatten() {
        if key.is_empty() || key.encode_utf16().count() > 200 || key == "__proto__" {
            continue;
        }
        let mut entries: Vec<Entry> = list(&v["entries"]).iter().filter_map(Entry::read).collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.at));
        entries.dedup_by_key(|e| e.at);
        entries.truncate(MAX_ENTRIES);
        if !entries.is_empty() {
            found.push((key.clone(), Volume { root: text(&v["root"], MAX_PATH).unwrap_or_default(), entries }));
        }
    }
    found.sort_by_key(|(_, v)| std::cmp::Reverse(v.entries[0].at));
    found.truncate(MAX_VOLUMES);
    Stored { enabled: raw["enabled"] != false, volumes: found.into_iter().collect() }
}
fn stored_json(s: &Stored) -> Value {
    let volumes: serde_json::Map<String, Value> = s.volumes.iter().map(|(k, v)| (k.clone(), json!({"root": v.root, "entries": v.entries.iter().map(Entry::json).collect::<Vec<_>>()}))).collect();
    json!({"version": 1, "enabled": s.enabled, "volumes": volumes})
}
/// `entry` added to a volume's list, newest first. Entries get distinct times, so "the previous scan" is always clear.
fn with_entry(list: &mut Vec<Entry>, mut entry: Entry) -> Entry {
    entry.at = entry.at.max(list.first().map_or(0, |e| e.at) + 1);
    list.insert(0, entry.clone());
    list.truncate(MAX_ENTRIES);
    entry
}

/// One call at a time, so two scans that finish close together cannot overwrite each other.
static FILE: Mutex<()> = Mutex::new(());
fn load(app: &App) -> Result<(Stored, bool), String> {
    let Some(raw) = actions::history_read(app)? else { return Ok((sanitize(&Value::Null), false)) };
    match serde_json::from_str::<Value>(&raw) {
        Ok(v) => Ok((sanitize(&v), false)),
        // A damaged file must not quietly switch remembering back on for someone who turned it off, so look for the
        // choice in the text itself. The file is set aside before the next write, never silently replaced.
        Err(_) => {
            let off = raw.match_indices("\"enabled\"").any(|(i, m)| raw[i + m.len()..].trim_start().strip_prefix(':').is_some_and(|r| r.trim_start().starts_with("false")));
            Ok((Stored { enabled: !off, volumes: HashMap::new() }, true))
        }
    }
}
fn change<T>(app: &App, f: impl FnOnce(&mut Stored) -> (T, bool)) -> Result<T, String> {
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut s, damaged) = load(app)?;
    let (answer, changed) = f(&mut s);
    if damaged {
        actions::history_aside(app)?;
    }
    if damaged || changed {
        actions::history_write(app, &stored_json(&s).to_string())?;
    }
    Ok(answer)
}
pub fn enabled(app: &App) -> bool {
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    load(app).map_or(true, |(s, _)| s.enabled)
}
pub fn set_enabled(app: &App, on: bool) -> Result<(), String> {
    change(app, |s| ((), std::mem::replace(&mut s.enabled, on) != on))
}
/// Forgets one volume's history; gives the number of summaries removed.
pub fn clear(app: &App, key: &str) -> Result<usize, String> {
    change(app, |s| {
        let gone = s.volumes.remove(key).map_or(0, |v| v.entries.len());
        (gone, gone > 0)
    })
}

/// The remembered scans of a drive, newest first. Only reads.
pub fn past(app: &App, drive: &crate::drives::Drive) -> Vec<Entry> {
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    load(app).ok().and_then(|(mut s, _)| s.volumes.remove(&crate::settings::key(drive))).map_or(vec![], |v| v.entries)
}

/// What the window shows about history after a scan.
pub struct Overview {
    /// The scan that just finished; None when it could not be summarized (or remembering is off).
    pub current: Option<Entry>,
    pub entries: Vec<Entry>,
    pub enabled: bool,
    pub saved: bool,
    pub error: String,
}
/// Remembers a finished scan (when remembering is on) and gives the drive's history. `drive` is asked for only when it
/// is needed: free space as it is at the end of the scan.
pub fn finish(app: &Arc<App>, stats: &Value, drive: &crate::drives::Drive) -> Overview {
    let key = crate::settings::key(drive);
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut s, damaged) = match load(app) {
        Ok(l) => l,
        Err(_) => return Overview { current: None, entries: vec![], enabled: true, saved: false, error: String::new() },
    };
    let entry = if s.enabled { summarize(stats, Some((&drive.root, drive.total, drive.free)), crate::when::now()) } else { None };
    let Some(entry) = entry else {
        return Overview { current: None, entries: s.volumes.remove(&key).map_or(vec![], |v| v.entries), enabled: s.enabled, saved: false, error: String::new() };
    };
    let volume = s.volumes.entry(key.clone()).or_insert_with(|| Volume { root: String::new(), entries: vec![] });
    let before = volume.entries.clone();
    volume.root = drive.root.clone();
    let added = with_entry(&mut volume.entries, entry.clone());
    let kept = volume.entries.clone();
    let write = || -> Result<(), String> {
        if damaged {
            actions::history_aside(app)?;
        }
        actions::history_write(app, &stored_json(&s).to_string())
    };
    match write() {
        Ok(()) => Overview { current: Some(added), entries: kept, enabled: true, saved: true, error: String::new() },
        Err(error) => Overview { current: Some(entry), entries: before, enabled: true, saved: false, error },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::{close, ui};

    #[test]
    fn summaries_and_comparisons_match_the_record() {
        let v = ui();
        let mut entries: Vec<Entry> = Vec::new();
        let mut overviews = v["overviews"].as_array().unwrap().iter();
        let mut compared = 0;
        for s in v["scans"].as_array().unwrap() {
            let d = &s["drive"];
            let drive = d["root"].as_str().map(|r| (r, d["total"].as_u64().unwrap(), d["free"].as_u64().unwrap()));
            let mine = summarize(&s["stats"], drive, s["now"].as_i64().unwrap());
            assert_eq!(mine.as_ref().map_or(Value::Null, Entry::json), s["out"]);
            let Some(entry) = mine else { continue };
            let o = overviews.next().unwrap();
            let entry = with_entry(&mut entries, entry);
            assert_eq!(entry.json(), o["entry"]);
            assert_eq!(json!(entries.iter().map(|e| e.at).collect::<Vec<_>>()), o["ats"]);
            assert_eq!(entry.used_share().is_some(), o["used"].is_number());
            let previous = previous_for(&entries, &entry);
            assert_eq!(previous.map(|p| p.at), o["previous"].as_i64());
            let Some(previous) = previous else { continue };
            let (c, t) = (compare(previous, &entry).unwrap(), &o["comparison"]);
            assert_eq!((Some(c.bytes), Some(c.files), c.allocated, c.used, c.free), (t["bytes"].as_i64(), t["files"].as_i64(), t["allocated"].as_i64(), t["used"].as_i64(), t["free"].as_i64()));
            assert_eq!(c.same_exclusions, t["sameExclusions"] == true);
            let bar = capacity_bar(previous, &entry, &c);
            let b = &o["bar"];
            assert!(close(bar.kept, &b["kept"]) && close(bar.added, &b["added"]) && close(bar.freed, &b["freed"]) && close(bar.from, &b["from"]), "{bar:?} {b}");
            assert_eq!((bar.drive, Some(bar.delta), Some(bar.used)), (b["basis"] == "drive", b["delta"].as_i64(), b["used"].as_u64()));
            let theirs = t["growing"].as_array().unwrap().iter().chain(t["shrinking"].as_array().unwrap());
            let rows: Vec<&Moved> = c.growing.iter().chain(&c.shrinking).collect();
            assert_eq!(rows.len(), o["rows"].as_array().unwrap().len());
            for ((r, t), b) in rows.iter().zip(theirs).zip(o["rows"].as_array().unwrap()) {
                assert_eq!((r.path.as_str(), Some(r.delta), r.before, r.after, r.partial), (t["path"].as_str().unwrap(), t["delta"].as_i64(), t["before"].as_u64(), t["after"].as_u64(), t["partial"] == true));
                assert!(close(r.share(), &b["change"]));
                assert_eq!(r.bound(), b["bound"] == true);
            }
            compared += 1;
        }
        assert!(compared >= 5 && overviews.next().is_none());
    }
    #[test]
    fn a_damaged_file_gives_what_can_be_read() {
        for c in ui()["stored"].as_array().unwrap() {
            assert_eq!(stored_json(&sanitize(&c["raw"])), c["out"]);
        }
    }
    #[test]
    fn sentences_name_the_change_and_its_limits() {
        let row = |before, after, delta, change, partial| Moved { path: "D:\\a\\Games".into(), before, after, delta, change, partial };
        const G: i64 = 1 << 30;
        assert_eq!(row(Some(1 << 30), Some(3 << 30), 2 * G, Change::Grew, false).describe(), "Games: 1.0 GB → 3.0 GB, grew by 2.0 GB");
        assert_eq!(row(None, Some(3 << 30), 2 * G, Change::New, true).describe(), "Games: new among the largest folders, now 3.0 GB; grew by at least 2.0 GB; not fully read, so its size may be higher");
        assert_eq!((amount(2 * G, true), amount(-2 * G, false), amount(-G, true), amount(0, false)), ("≥ +2.0 GB".into(), "−2.0 GB".into(), "≤ −1.0 GB".into(), "0 B".into()));
    }
    #[test]
    fn the_file_is_kept_and_a_damaged_one_set_aside() {
        let dir = std::env::temp_dir().join(format!("drivescope-history-{}", std::process::id()));
        let app = App::new(dir.clone());
        assert!(enabled(&app));
        set_enabled(&app, false).unwrap();
        assert!(!enabled(&app));
        let file = dir.join("scan-history.json");
        std::fs::write(&file, "{\"version\":1,\"enabled\": false,\"volumes\":{\"vol").unwrap();
        assert!(!enabled(&app), "a cut-off file keeps the choice");
        set_enabled(&app, true).unwrap();
        assert!(enabled(&app) && dir.join("scan-history.json.bad").exists());
        let drive = crate::drives::Drive { root: "D:\\".into(), label: String::new(), serial: "AB".into(), total: 100, free: 40 };
        let stats = json!({"done": true, "cancelled": false, "scope": "D:\\", "mode": "full", "files": 3, "folders": 2, "bytes": 50, "folderResults": []});
        for n in 1..=2 {
            let o = finish(&app, &stats, &drive);
            assert!(o.saved && o.entries.len() == n && o.current.is_some());
        }
        assert_eq!((clear(&app, "vol:AB").unwrap(), clear(&app, "vol:AB").unwrap()), (2, 0));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
