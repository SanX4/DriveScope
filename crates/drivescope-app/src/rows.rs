//! One line of a result list (a file, a folder, an application or a driver) and the search, filters and order the
//! lists offer. Same rules as `drivescope-tauri/ui/filters.js`; `test/vectors/ui.json` holds its recorded answers.
use crate::when;
use serde_json::Value;
use std::cmp::Ordering;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Item {
    File,
    Folder,
    #[default]
    App,
    /// Bytes that belong to the folder shown but have no row of their own.
    OtherFiles,
    SmallFolders,
}
#[derive(Clone, Default)]
pub struct Row {
    pub item: Item,
    pub name: String,
    pub path: String,
    pub size: Option<u64>,
    pub modified: Option<i64>,
    pub kind: String,
    pub files: u64,
    pub links: u64,
    pub partial: bool,
    pub cloud: bool,
    pub publisher: String,
    pub version: String,
    pub source: String,
    pub inferred: bool,
    pub missing: bool,
}
impl Row {
    pub fn read(v: &Value) -> Row {
        let text = |k: &str| v[k].as_str().unwrap_or("").to_owned();
        Row {
            item: match v["itemType"].as_str() {
                Some("file") => Item::File,
                Some("folder") => Item::Folder,
                _ => Item::App,
            },
            name: text("name"),
            path: text("path"),
            size: v["size"].as_u64(),
            modified: v["modified"].as_i64(),
            kind: text("kind"),
            files: v["files"].as_u64().unwrap_or(0),
            links: v["links"].as_u64().unwrap_or(1),
            partial: v["partial"] == true || v["partial"] == 1,
            cloud: v["cloud"] == true,
            publisher: text("publisher"),
            version: text("version"),
            source: text("sizeSource"),
            inferred: v["inferred"] == true,
            missing: v["missing"] == true,
        }
    }
    pub fn list(v: &Value) -> Vec<Row> {
        v.as_array().map(|a| a.iter().map(Row::read).collect()).unwrap_or_default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sort {
    #[default]
    Largest,
    Smallest,
    NameUp,
    NameDown,
    Oldest,
    Newest,
}
pub const SORTS: [Sort; 6] = [Sort::Largest, Sort::Smallest, Sort::NameUp, Sort::NameDown, Sort::Oldest, Sort::Newest];

#[derive(Clone, Default)]
pub struct Filter {
    pub query: String,
    pub minimum: u64,
    /// Empty for every kind.
    pub kind: String,
    pub older_months: u32,
    pub sort: Sort,
}

/// The order Windows sorts names in (as JavaScript's `localeCompare` does): letters before case, digits as text.
pub fn collate(a: &str, b: &str) -> Ordering {
    use windows_sys::Win32::Globalization::{CompareStringEx, LINGUISTIC_IGNORECASE};
    let (wa, wb): (Vec<u16>, Vec<u16>) = (a.encode_utf16().collect(), b.encode_utf16().collect());
    // An empty name: the invariant locale, so the order does not depend on the PC.
    let order = |flags| unsafe { CompareStringEx([0u16].as_ptr(), flags, wa.as_ptr(), wa.len() as i32, wb.as_ptr(), wb.len() as i32, std::ptr::null(), std::ptr::null(), 0) };
    match order(LINGUISTIC_IGNORECASE) {
        1 => Ordering::Less,
        3 => Ordering::Greater,
        2 => order(0).cmp(&2),
        _ => a.cmp(b),
    }
}

/// The places in `rows` that pass the filter, in order.
pub fn filter(rows: &[Row], f: &Filter, now: i64) -> Vec<usize> {
    let query = f.query.to_lowercase();
    let cutoff = (f.older_months > 0).then(|| when::months_before(now, f.older_months));
    let mut out: Vec<usize> = (0..rows.len())
        .filter(|&i| {
            let r = &rows[i];
            r.size.map_or(f.minimum == 0, |s| s >= f.minimum)
                && (f.kind.is_empty() || r.kind == f.kind)
                && (query.is_empty() || format!("{} {} {}", r.name, r.path, r.publisher).to_lowercase().contains(&query))
                && cutoff.is_none_or(|c| r.modified.is_some_and(|m| m < c))
        })
        .collect();
    out.sort_by(|&a, &b| {
        let (a, b) = (&rows[a], &rows[b]);
        // An application whose folder is gone always comes after the real ones, whatever the order.
        a.missing.cmp(&b.missing).then_with(|| match f.sort {
            Sort::Largest => b.size.map_or(-1, i128::from).cmp(&a.size.map_or(-1, i128::from)),
            Sort::Smallest => a.size.map_or(i128::MAX, i128::from).cmp(&b.size.map_or(i128::MAX, i128::from)),
            Sort::NameUp => collate(&a.name, &b.name),
            Sort::NameDown => collate(&b.name, &a.name),
            Sort::Oldest => a.modified.unwrap_or(i64::MAX).cmp(&b.modified.unwrap_or(i64::MAX)),
            Sort::Newest => b.modified.unwrap_or(i64::MIN).cmp(&a.modified.unwrap_or(i64::MIN)),
        })
        .then_with(|| collate(&a.path, &b.path))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vectors;

    #[test]
    fn filters_and_orders_match_the_javascript() {
        let v = vectors::ui();
        let rows: Vec<Row> = Row::list(&v["rows"]);
        let cases = v["filters"].as_array().unwrap();
        assert!(cases.len() > 30);
        for c in cases {
            let f = &c["config"];
            let names = ["size", "size-smallest", "name-asc", "name-desc", "modified-oldest", "modified-newest"];
            let filter_by = Filter {
                query: f["query"].as_str().unwrap().into(),
                minimum: f["minimum"].as_u64().unwrap(),
                kind: Some(f["kind"].as_str().unwrap()).filter(|k| *k != "all").unwrap_or("").into(),
                older_months: f["olderMonths"].as_u64().unwrap() as u32,
                sort: SORTS[names.iter().position(|n| f["sort"] == *n).unwrap()],
            };
            let paths: Vec<&str> = filter(&rows, &filter_by, v["now"].as_i64().unwrap()).into_iter().map(|i| rows[i].path.as_str()).collect();
            assert_eq!(serde_json::json!(paths), c["paths"], "{f}");
        }
    }
}
