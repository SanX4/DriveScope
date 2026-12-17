//! The CSV export: the same columns, the same spreadsheet-formula guard, and a file that is only ever created new.
use serde_json::Value;
use std::fs::OpenOptions;
use std::io::{self, Write};

/// `new Date(ms).toISOString()`.
pub fn iso(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000);
    let rem = ms.rem_euclid(86_400_000);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000)
}

/// JavaScript's `String(value)` for the JSON values a row holds.
fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e21 => format!("{}", f as i128),
            _ => n.to_string(),
        },
        other => other.to_string(),
    }
}

fn cell(value: &str) -> String {
    // Spreadsheet applications must treat file names and paths as text, never formulas.
    let t = value.trim_start_matches(char::is_whitespace);
    let guarded = if t.starts_with(['=', '+', '-', '@']) { format!("'{value}") } else { value.to_owned() };
    format!("\"{}\"", guarded.replace('"', "\"\""))
}

pub fn csv(rows: &[&Value], context: &Value, now_ms: i64) -> String {
    let headings = ["Name", "Path", "Item type", "Size (bytes)", "Modified (UTC)", "Size source", "Hardlink names", "Partial", "Scan scope", "Scan mode", "Exclusions", "Result limit", "Coverage", "Scan state", "Report created (UTC)"];
    let created = iso(now_ms);
    let ctx = |k: &str| text(&context[k]);
    let exclusions = context["exclusions"].as_array().map(|a| a.iter().map(text).collect::<Vec<_>>().join(" | ")).unwrap_or_default();
    let limit = match context["limit"].as_f64() {
        Some(l) if l != 0.0 => text(&context["limit"]),
        _ => "2000".into(),
    };
    let state = if context["cancelled"].as_bool() == Some(true) { "Stopped / partial" } else if context["done"].as_bool() == Some(true) { "Complete" } else { "In progress" };
    let mut out = String::from("\u{feff}");
    out.push_str(&headings.iter().map(|h| cell(h)).collect::<Vec<_>>().join(","));
    out.push_str("\r\n");
    for f in rows {
        let modified = f["modified"].as_f64().filter(|m| m.is_finite()).map(|m| iso(m as i64)).unwrap_or_default();
        let links = f["links"].as_f64().filter(|l| *l > 1.0).map(|_| text(&f["links"])).unwrap_or_default();
        let item_type = f["itemType"].as_str().filter(|s| !s.is_empty()).unwrap_or("application");
        let source = f["sizeSource"].as_str().filter(|s| !s.is_empty()).unwrap_or("Scanned metadata");
        let partial = f["partial"].as_bool() == Some(true) || f["partial"].as_f64().is_some_and(|n| n != 0.0);
        let fields = [text(&f["name"]), text(&f["path"]), item_type.to_owned(), text(&f["size"]), modified, source.to_owned(), links, partial.to_string(), ctx("scope"), ctx("mode"), exclusions.clone(), limit.clone(), ctx("coverage"), state.to_owned(), created.clone()];
        out.push_str(&fields.iter().map(|x| cell(x)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

/// Exclusive creation: an existing file (or link) is never opened, let alone changed.
pub fn create(path: &str, contents: &str) -> Result<(), String> {
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut f) => f.write_all(contents.as_bytes()).map_err(|e| e.to_string()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err("A file already exists there. Choose a new report name; the existing file was not changed.".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn iso_matches_to_iso_string() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
        assert_eq!(iso(951_782_400_000), "2000-02-29T00:00:00.000Z");
    }
    #[test]
    fn formulas_become_text_and_quotes_are_doubled() {
        assert_eq!(cell("=SUM(A1)"), "\"'=SUM(A1)\"");
        assert_eq!(cell("  @x"), "\"'  @x\"");
        assert_eq!(cell("a\"b"), "\"a\"\"b\"");
        assert_eq!(cell("plain"), "\"plain\"");
    }
    #[test]
    fn report_rows_follow_the_columns() {
        let row = json!({"name": "a.bin", "path": "C:\\a.bin", "itemType": "file", "size": 5, "modified": 0, "links": 2});
        let out = csv(&[&row], &json!({"scope": "C:\\", "mode": "full", "exclusions": ["C:\\x", "C:\\y"], "done": true, "coverage": "c"}), 0);
        let lines: Vec<&str> = out.split("\r\n").collect();
        assert!(lines[0].starts_with("\u{feff}\"Name\",\"Path\""));
        assert_eq!(lines[1], "\"a.bin\",\"C:\\a.bin\",\"file\",\"5\",\"1970-01-01T00:00:00.000Z\",\"Scanned metadata\",\"2\",\"false\",\"C:\\\",\"full\",\"C:\\x | C:\\y\",\"2000\",\"c\",\"Complete\",\"1970-01-01T00:00:00.000Z\"");
    }
    #[test]
    fn an_existing_report_is_never_overwritten() {
        let p = std::env::temp_dir().join(format!("ds-report-{}.csv", std::process::id()));
        let _ = std::fs::remove_file(&p);
        create(p.to_str().unwrap(), "one").unwrap();
        assert!(create(p.to_str().unwrap(), "two").unwrap_err().contains("already exists"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "one");
        std::fs::remove_file(&p).unwrap();
    }
}
