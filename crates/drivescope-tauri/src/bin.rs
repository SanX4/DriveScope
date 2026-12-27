//! Read-only facts about the Recycle Bin: how much it holds on a drive (`SHQueryRecycleBinW`).
use crate::winfs::wide;
use serde_json::{json, Value};
use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

/// {bytes, items} for the current user's bin on the drive whose root is `root` ("C:\"), or None when Windows cannot say.
pub fn info(root: &str) -> Option<Value> {
    let b = root.as_bytes();
    if !(b.len() == 3 && b[0].is_ascii_alphabetic() && &root[1..] == ":\\") {
        return None;
    }
    let w = wide(root);
    let mut q: SHQUERYRBINFO = unsafe { std::mem::zeroed() };
    q.cbSize = std::mem::size_of::<SHQUERYRBINFO>() as u32;
    if unsafe { SHQueryRecycleBinW(w.as_ptr(), &mut q) } != 0 || q.i64Size < 0 || q.i64NumItems < 0 {
        return None;
    }
    Some(json!({"bytes": q.i64Size, "items": q.i64NumItems}))
}

/// Did the bin receive what a cleanup says it moved? 'unknown' when either figure is missing.
pub fn check(before: &Option<Value>, after: &Option<Value>, moved: usize) -> &'static str {
    let (Some(b), Some(a)) = (before, after) else { return "unknown" };
    if moved == 0 {
        return "unknown";
    }
    let items = |v: &Value| v["items"].as_i64().unwrap_or(0);
    if items(a) - items(b) >= moved as i64 {
        "ok"
    } else {
        "short"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_needs_both_figures_and_growth() {
        let (a, b) = (Some(json!({"items": 3})), Some(json!({"items": 5})));
        assert_eq!(check(&a, &b, 2), "ok");
        assert_eq!(check(&a, &b, 3), "short");
        assert_eq!(check(&None, &b, 1), "unknown");
        assert_eq!(check(&a, &b, 0), "unknown");
    }
    #[test]
    fn rejects_odd_roots() {
        assert!(info("C:").is_none() && info("\\\\srv\\x").is_none() && info("C:\\x").is_none());
    }
    #[test]
    fn the_real_query_answers_with_sensible_numbers_or_says_it_cannot() {
        let answer = info("C:\\");
        println!("{answer:?}");
        if let Some(v) = answer {
            assert!(v["bytes"].as_i64().unwrap() >= 0 && v["items"].as_i64().unwrap() >= 0);
        }
    }
}
