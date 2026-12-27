//! Scan settings (the folders a scan skips), kept per volume in `scan-settings.json` in the app-data folder.
//! Keyed by volume identity, not drive letter: a removable drive that is assigned another letter keeps its own
//! exclusions and never inherits another volume's. Entries written by earlier versions are keyed by the drive root and
//! are still read as a fallback until the next save moves them to the volume key.
use crate::drives::Drive;
use crate::paths::{is_absolute, within};
use serde_json::{json, Map, Value};
use std::fs;
use std::io;
use std::path::Path;

pub const MAX_EXCLUSIONS: usize = 100;

pub fn key(d: &Drive) -> String {
    if d.serial.is_empty() {
        d.root.clone()
    } else {
        format!("vol:{}", d.serial.to_uppercase())
    }
}

pub fn read_exclusions(prefs: &Value, d: &Drive) -> Vec<String> {
    let value = prefs.get(key(d)).or_else(|| prefs.get(&d.root));
    value
        .and_then(|v| v.get("exclusions"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).filter(|p| is_absolute(p) && within(&d.root, p)).take(MAX_EXCLUSIONS).map(str::to_owned).collect())
        .unwrap_or_default()
}

pub fn with_exclusions(prefs: &Value, d: &Drive, exclusions: &[String]) -> Value {
    let mut next: Map<String, Value> = prefs.as_object().cloned().unwrap_or_default();
    next.insert(key(d), json!({"root": d.root, "exclusions": exclusions}));
    // Only discard the old letter-keyed entry that was just migrated for this volume.
    if !d.serial.is_empty() && key(d) != d.root {
        next.remove(&d.root);
    }
    Value::Object(next)
}

/// The stored preferences: an empty object when the file is missing or not a JSON object.
pub fn load(file: &Path) -> io::Result<Value> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(serde_json::from_str::<Value>(&text).ok().filter(Value::is_object).unwrap_or_else(|| json!({}))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e),
    }
}

/// Written whole through a temporary file and a rename, so a crash leaves the old file or the new one.
pub fn write_atomic(file: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!("{}.tmp", file.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let result = fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, file));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drive(serial: &str) -> Drive {
        Drive { root: "D:\\".into(), label: "x".into(), serial: serial.into(), total: 1, free: 1 }
    }
    #[test]
    fn shared_vectors_agree_with_the_javascript_store() {
        let text = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/vectors/settings.json")).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        for c in v["keys"].as_array().unwrap() {
            let d = Drive { root: c["root"].as_str().unwrap().into(), label: String::new(), serial: c["serial"].as_str().unwrap().into(), total: 1, free: 1 };
            assert_eq!(key(&d), c["key"].as_str().unwrap());
        }
    }
    #[test]
    fn exclusions_follow_the_volume_not_the_letter() {
        let prefs = json!({"vol:AAAA0001": {"root": "E:\\", "exclusions": ["D:\\Keep", "E:\\Other", "relative"]}, "D:\\": {"exclusions": ["D:\\Old"]}});
        assert_eq!(read_exclusions(&prefs, &drive("aaaa0001")), vec!["D:\\Keep"]);
        assert_eq!(read_exclusions(&prefs, &drive("BBBB0002")), vec!["D:\\Old"]);
        let next = with_exclusions(&prefs, &drive("BBBB0002"), &["D:\\New".to_owned()]);
        assert!(next.get("D:\\").is_none() && next["vol:BBBB0002"]["exclusions"][0] == "D:\\New" && next.get("vol:AAAA0001").is_some());
    }
    #[test]
    fn a_damaged_file_reads_as_empty() {
        let p = std::env::temp_dir().join(format!("ds-settings-{}.json", std::process::id()));
        fs::write(&p, "{not json").unwrap();
        assert_eq!(load(&p).unwrap(), json!({}));
        write_atomic(&p, "{\"a\":1}").unwrap();
        assert_eq!(load(&p).unwrap()["a"], 1);
        fs::remove_file(&p).unwrap();
    }
}
