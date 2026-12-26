//! Installed applications and driver packages: read from the registry and Store packages by a PowerShell script
//! (`inventory.ps1`), sorted into applications and drivers, and matched to a drive.
use crate::paths::{is_absolute, key, resolve};
use regex_lite::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, Read};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("fixed pattern"))
}

pub fn is_driver_package(entry: &Value) -> bool {
    static STORE: OnceLock<Regex> = OnceLock::new();
    static KIND: OnceLock<Regex> = OnceLock::new();
    static LOCATION: OnceLock<Regex> = OnceLock::new();
    static NOT_DRIVER: OnceLock<Regex> = OnceLock::new();
    static NAMED: OnceLock<Regex> = OnceLock::new();
    let get = |a: &str, b: &str| entry.get(a).or_else(|| entry.get(b)).and_then(Value::as_str).unwrap_or("").to_owned();
    let kind = get("Kind", "kind");
    if entry["IsDriver"] == true || entry["isDriver"] == true || re(&KIND, r"(?i)driver package").is_match(&kind) {
        return true;
    }
    if re(&STORE, r"(?i)store app").is_match(&kind) {
        return false;
    }
    let name = get("Name", "name");
    let location = get("Location", "path");
    if re(&LOCATION, r"(?i)\\Windows\\(?:System32\\)?(?:DriverStore|drivers)(?:\\|$)").is_match(&location) {
        return true;
    }
    // Driver-management utilities, SDKs and database connectors are applications.
    if re(&NOT_DRIVER, r"(?i)\b(?:ODBC|JDBC|SDK)\b|\bdriver\s*&?\s*support\s*assistant\b|\bdriver\s*(?:booster|easy|updater|support|genius|talent|magician|cleaner|fusion|verifier)\b|\bsnappy driver installer\b").is_match(&name) {
        return false;
    }
    re(&NAMED, r"(?i)\bdrivers?\b|^Intel(?:\(R\))?\s+Chipset Device Software\b|^AMD (?:Chipset Software|Software(?::|$))|^Realtek(?:\s+\w+)*\s+(?:High Definition Audio|USB Card Reader|Card Reader)\b").is_match(&name)
}

fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_owned()
}

pub fn normalize(entries: &[Value]) -> Vec<Value> {
    let mut unique: Vec<(String, Value)> = Vec::new();
    for entry in entries {
        let name = text(entry, "Name");
        if name.is_empty() {
            continue;
        }
        let mut location = entry.get("Location").and_then(Value::as_str).map(|s| s.trim().trim_matches('"').to_owned()).unwrap_or_default();
        let b = location.as_bytes();
        if !(is_absolute(&location) && b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\') {
            location.clear();
        } else {
            location = resolve(&location);
        }
        let estimated = entry.get("Size").and_then(Value::as_f64).unwrap_or(0.0);
        let driver = is_driver_package(entry);
        let kind = if driver { "Driver package".to_owned() } else { Some(text(entry, "Kind")).filter(|k| !k.is_empty()).unwrap_or_else(|| "Desktop app".into()) };
        let positive = estimated > 0.0 && estimated.is_finite();
        let app = json!({"name": name, "path": location, "publisher": text(entry, "Publisher"), "version": text(entry, "Version"), "size": if positive {json!(estimated as u64)} else {Value::Null}, "sizeSource": if estimated > 0.0 {"Estimated"} else {"Unknown"}, "kind": kind, "itemType": if driver {"driver"} else {"application"}, "isDriver": driver, "inferred": entry["Inferred"] == true});
        let id = format!("{}|{}", name.to_lowercase(), location.to_lowercase());
        match unique.iter_mut().find(|(k, _)| *k == id) {
            Some((_, old)) => {
                if old["size"].is_null() && positive {
                    *old = app;
                }
            }
            None => unique.push((id, app)),
        }
    }
    unique.into_iter().map(|(_, v)| v).collect()
}

pub fn on_drive(apps: &[Value], root: &str) -> Vec<Value> {
    let r = key(root);
    let base = if r.ends_with('\\') { r.clone() } else { format!("{r}\\") };
    apps.iter().filter(|a| a["path"].as_str().is_some_and(|p| !p.is_empty() && (key(p) == r || key(p).starts_with(&base)))).cloned().collect()
}

/// Registry entries outlive the folders they describe: a game folder deleted by hand, a drive that was wiped. Marks
/// the entries whose install folder is gone. Only "no such file or directory" counts: a folder that exists but cannot
/// be read (access denied, as for some Store app folders) is not called missing.
pub fn mark_missing(apps: Vec<Value>) -> Vec<Value> {
    apps.into_iter()
        .map(|mut a| {
            let Some(p) = a["path"].as_str().filter(|p| !p.is_empty()).map(str::to_owned) else { return a };
            if matches!(std::fs::symlink_metadata(&p), Err(e) if e.kind() == io::ErrorKind::NotFound) {
                a["missing"] = json!(true);
                a["sizeSource"] = json!(format!("{} · folder not found", a["sizeSource"].as_str().unwrap_or("")));
            }
            a
        })
        .collect()
}

/// Replaces a registered application's estimated size with the measured size of its install folder.
/// `measured` rows come from the scan: {path (lower case), size, files, partial}.
pub fn merge_measured(applications: &[Value], measured: &[Value]) -> Vec<Value> {
    let map: HashMap<String, &Value> = measured.iter().filter_map(|m| Some((m["path"].as_str()?.to_lowercase(), m))).collect();
    let mut out: Vec<Value> = applications
        .iter()
        .map(|a| {
            let Some(folder) = a["path"].as_str().and_then(|p| map.get(&key(p))) else { return a.clone() };
            let partial = folder["partial"].as_bool() == Some(true);
            if partial && folder["files"].as_u64().unwrap_or(0) == 0 {
                return a.clone();
            }
            let mut b = a.clone();
            b["size"] = folder["size"].clone();
            b["sizeSource"] = json!(if partial { "Partial scan" } else { "Scanned folder" });
            b["files"] = folder["files"].clone();
            b
        })
        .collect();
    out.sort_by(|a, b| {
        let size = |v: &Value| v["size"].as_i64().unwrap_or(-1);
        size(b).cmp(&size(a)).then_with(|| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()))
    });
    out
}

/// Runs the inventory script (at most 25 seconds) and returns the normalised entries.
pub fn inventory() -> Result<Vec<Value>, String> {
    let mut child = Command::new(format!("{}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", crate::shell::windows_dir()))
        .args(["-NoProfile", "-NonInteractive", "-Command", include_str!("inventory.ps1")])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut raw = Vec::new();
        let _ = stdout.read_to_end(&mut raw);
        raw
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > Duration::from_secs(25) => {
                let _ = child.kill();
                return Err("The application inventory timed out.".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let raw = reader.join().map_err(|_| "inventory reader failed")?;
    let text = String::from_utf8_lossy(&raw);
    let text = text.trim().trim_start_matches('\u{feff}');
    let parsed: Value = if text.is_empty() { json!([]) } else { serde_json::from_str(text).map_err(|e| e.to_string())? };
    let list = match parsed {
        Value::Array(a) => a,
        other => vec![other],
    };
    Ok(normalize(&list))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drivers_are_told_from_applications() {
        let name = |n: &str| json!({"Name": n});
        assert!(is_driver_package(&name("NVIDIA Graphics Driver 551.23")));
        assert!(is_driver_package(&json!({"Name": "x", "Kind": "Driver package"})));
        assert!(!is_driver_package(&name("Driver Booster")));
        assert!(!is_driver_package(&name("Microsoft ODBC Driver 18 for SQL Server")));
        assert!(!is_driver_package(&json!({"Name": "Some Driver", "Kind": "Store app"})));
        assert!(is_driver_package(&name("Intel(R) Chipset Device Software")));
        assert!(is_driver_package(&json!({"Name": "x", "Location": "C:\\Windows\\System32\\DriverStore\\FileRepository\\a"})));
    }
    #[test]
    fn entries_are_cleaned_and_deduplicated() {
        let list = normalize(&[
            json!({"Name": "A", "Location": "\"C:\\Apps\\A\\\"", "Size": 0}),
            json!({"Name": "A", "Location": "C:\\Apps\\A", "Size": 2048}),
            json!({"Name": "NoPath", "Location": "relative\\x"}),
            json!({"Name": ""}),
        ]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["size"], 2048);
        assert_eq!(list[0]["path"], "C:\\Apps\\A");
        assert_eq!(list[1]["path"], "");
        assert_eq!(list[1]["sizeSource"], "Unknown");
        assert_eq!(on_drive(&list, "C:\\").len(), 1);
        assert_eq!(on_drive(&list, "D:\\").len(), 0);
    }
    #[test]
    fn measured_sizes_replace_estimates() {
        let apps = vec![json!({"name": "A", "path": "C:\\Apps\\A", "size": 5, "sizeSource": "Estimated"}), json!({"name": "B", "path": "", "size": null})];
        let out = merge_measured(&apps, &[json!({"path": "c:\\apps\\a", "size": 900, "files": 3, "partial": false})]);
        assert_eq!(out[0]["size"], 900);
        assert_eq!(out[0]["sizeSource"], "Scanned folder");
    }
}
