//! Explains a finished scan: how it compares with what Windows says is used, and which file types take the space.
//! Same rules as `drivescope-tauri/ui/breakdown.js`; `test/vectors/ui.json` holds its recorded answers.
use crate::format::{self, plural};
use serde_json::Value;

/// How much the Recycle Bin holds, as Windows reports it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bin {
    pub bytes: u64,
    pub items: u64,
}
impl Bin {
    pub fn read(v: &Value) -> Option<Bin> {
        Some(Bin { bytes: v["bytes"].as_u64()?, items: v["items"].as_u64().unwrap_or(0) })
    }
}

/// The figures of a scan that are not lists.
#[derive(Clone, Default)]
pub struct Stats {
    pub done: bool,
    pub cancelled: bool,
    pub full: bool,
    pub scope: String,
    pub exclusions: Vec<String>,
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
    pub skipped: u64,
    pub links: u64,
    pub excluded: u64,
    /// The excluded folders that are Windows container copies of WinSxS.
    pub containers: u64,
    pub hardlinks: u64,
    pub unchecked: u64,
    pub allocated: Option<u64>,
    pub cloud_files: u64,
    pub cloud_bytes: u64,
    pub large_count: u64,
    pub large_bytes: u64,
    pub folder_count: u64,
    pub limit: u64,
    pub elapsed: u64,
    pub types: Vec<Type>,
    pub type_count: u64,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Type {
    pub ext: String,
    pub bytes: u64,
    pub count: u64,
}
impl Stats {
    pub fn read(v: &Value) -> Stats {
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        Stats {
            done: v["done"] == true,
            cancelled: v["cancelled"] == true,
            full: v["mode"] == "full",
            scope: v["scope"].as_str().unwrap_or("").into(),
            exclusions: v["exclusions"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(str::to_owned)).collect(),
            bytes: n("bytes"),
            files: n("files"),
            folders: n("folders"),
            skipped: n("skipped"),
            links: n("links"),
            excluded: n("excluded"),
            containers: n("containers"),
            hardlinks: n("hardlinks"),
            unchecked: n("hardlinksUnchecked"),
            allocated: v["allocatedBytes"].as_u64(),
            cloud_files: n("cloudFiles"),
            cloud_bytes: n("cloudBytes"),
            large_count: n("largeCount"),
            large_bytes: n("largeBytes"),
            folder_count: n("folderCount"),
            limit: v["limit"].as_u64().unwrap_or(2000),
            elapsed: n("elapsed"),
            types: v["extensions"].as_array().into_iter().flatten().filter_map(|e| Some(Type { ext: e["ext"].as_str()?.into(), bytes: e["bytes"].as_u64()?, count: e["count"].as_u64().unwrap_or(0) })).collect(),
            type_count: n("extensionCount"),
        }
    }
}

#[derive(PartialEq, Debug)]
pub struct Account {
    pub used: u64,
    pub scanned: u64,
    /// Used space the scan does not explain; negative when the scan found more than Windows says is used.
    pub gap: i64,
    pub share: f64,
    pub bin: Option<Bin>,
}
/// None unless this was a finished Full scan of the whole drive: nothing else can be held against Windows' figure.
pub fn reconcile(root: &str, total: u64, free: u64, s: &Stats, bin: Option<Bin>) -> Option<Account> {
    let trim = |p: &str| p.trim_end_matches(['\\', '/']).to_lowercase();
    if !s.done || s.cancelled || !s.full || trim(&s.scope) != trim(root) {
        return None;
    }
    let used = total.saturating_sub(free);
    Some(Account {
        used,
        scanned: s.bytes,
        gap: used as i64 - s.bytes as i64,
        share: if used > 0 { (s.bytes as f64 / used as f64).min(1.0) } else { 0.0 },
        bin: bin.filter(|b| b.bytes > 0),
    })
}
/// Why a scan and Windows can disagree, as short lines.
pub fn reasons(s: &Stats, bin: bool) -> Vec<String> {
    let mut out = Vec::new();
    if s.skipped > 0 {
        out.push(format!("{} items could not be read", format::count(s.skipped)));
    }
    if s.links > 0 {
        out.push(format!("{} links were skipped", format::count(s.links)));
    }
    let excluded = s.excluded.saturating_sub(s.containers);
    if excluded > 0 {
        out.push(format!("{} excluded items", format::count(excluded)));
    }
    if s.containers > 0 {
        out.push("Windows' container copy of WinSxS was left out: reading it uses up memory until a restart".into());
    }
    if s.hardlinks > 0 {
        out.push(format!("{} extra hardlink names counted once", format::count(s.hardlinks)));
    }
    if s.unchecked > 0 {
        out.push("Hardlinks past the tracking limit were counted by name".into());
    }
    if bin {
        out.push("Files in the Recycle Bin still use space until the bin is emptied in Windows".into());
    }
    if s.cloud_files > 0 {
        out.push(format!("{} ({}) not stored on this PC and not counted", plural(s.cloud_files, "cloud-only file"), format::size(s.cloud_bytes)));
    }
    out
}

pub struct Share {
    pub kind: Type,
    pub share: f64,
    pub rest: bool,
}
/// The eight largest file types and everything else.
pub fn type_shares(types: &[Type], total: u64) -> Vec<Share> {
    let share = |bytes: u64| if total > 0 { bytes as f64 / total as f64 } else { 0.0 };
    let mut out: Vec<Share> = types.iter().filter(|t| t.bytes > 0).take(8).map(|t| Share { kind: t.clone(), share: share(t.bytes), rest: false }).collect();
    let rest = total.saturating_sub(out.iter().map(|t| t.kind.bytes).sum());
    if rest > 0 {
        out.push(Share { kind: Type { ext: "Everything else".into(), bytes: rest, count: 0 }, share: share(rest), rest: true });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors::{close, ui};

    #[test]
    fn the_account_matches_the_javascript() {
        let v = ui();
        let drive = &v["drive"];
        let cases = v["reconcile"].as_array().unwrap();
        assert!(cases.iter().any(|c| c["out"]["eligible"] == true && !c["out"]["bin"].is_null()));
        for c in cases {
            let (s, bin, out) = (Stats::read(&c["stats"]), Bin::read(&c["bin"]), &c["out"]);
            let mine = reconcile(drive["root"].as_str().unwrap(), drive["total"].as_u64().unwrap(), drive["free"].as_u64().unwrap(), &s, bin);
            assert_eq!(mine.is_some(), out["eligible"] == true, "{}", c["stats"]);
            let Some(a) = mine else { continue };
            assert_eq!((Some(a.used), Some(a.scanned), Some(a.gap)), (out["used"].as_u64(), out["scanned"].as_u64(), out["gap"].as_i64()));
            assert!(close(a.share, &out["share"]));
            assert_eq!(a.bin, Bin::read(&out["bin"]));
            assert_eq!(s.allocated, out["allocated"].as_u64());
            let theirs: Vec<String> = out["reasons"].as_array().unwrap().iter().map(|r| r.as_str().unwrap().to_owned()).collect();
            assert_eq!(reasons(&Stats { cloud_files: 0, ..s }, false).iter().map(|r| r.to_lowercase()).collect::<Vec<_>>(), theirs);
        }
    }
    #[test]
    fn the_container_copy_is_named_and_not_counted_as_an_exclusion() {
        let with = |excluded: u64| reasons(&Stats { excluded, containers: 1, ..Stats::default() }, false);
        assert_eq!(with(1), ["Windows' container copy of WinSxS was left out: reading it uses up memory until a restart"]);
        assert_eq!(with(3)[0], "2 excluded items");
        assert_eq!(with(3).len(), 2);
    }
    #[test]
    fn file_types_match_the_javascript() {
        for c in ui()["types"].as_array().unwrap() {
            let s = Stats::read(c);
            let mine = type_shares(&s.types, c["total"].as_u64().unwrap());
            let theirs = c["out"].as_array().unwrap();
            assert_eq!(mine.len(), theirs.len());
            for (m, t) in mine.iter().zip(theirs) {
                assert_eq!((m.kind.ext.as_str(), m.kind.bytes, m.rest), (t["ext"].as_str().unwrap(), t["bytes"].as_u64().unwrap(), t["rest"] == true));
                assert!(close(m.share, &t["share"]));
            }
        }
    }
}
