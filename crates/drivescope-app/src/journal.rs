//! A local, append-only record of what a cleanup was asked to do and what happened, one JSON object per line.
//! It never leaves the PC. The start and end of each batch are flushed to disk, so a crash mid-batch still leaves
//! the intent on record; per-file lines are written as they happen.
use crate::report::iso;
use serde_json::{json, Map, Value};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub const MAX_BYTES: u64 = 5 * 1024 * 1024;

pub struct Journal {
    file: File,
}

/// Opens the journal for one batch. A journal past MAX_BYTES is kept as `<name>.1.jsonl` (replacing the previous
/// archive) and a new one starts.
pub fn open(path: &Path, max_bytes: u64) -> io::Result<Journal> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    match fs::metadata(path) {
        Ok(m) if m.len() > max_bytes => {
            let archive = path.with_extension("").with_extension("1.jsonl");
            let _ = fs::remove_file(&archive);
            fs::rename(path, &archive)?;
        }
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(Journal { file: OpenOptions::new().create(true).append(true).open(path)? })
}

impl Journal {
    pub fn write(&mut self, entry: Value, flush: bool) -> io::Result<()> {
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let mut line = Map::new();
        line.insert("at".into(), json!(iso(ms)));
        if let Value::Object(o) = entry {
            line.extend(o);
        }
        let mut text = serde_json::to_string(&Value::Object(line)).unwrap_or_default();
        text.push('\n');
        self.file.write_all(text.as_bytes())?;
        if flush {
            self.file.sync_all()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_are_json_with_a_time_and_a_big_journal_is_archived() {
        let dir = std::env::temp_dir().join(format!("ds-journal-{}", std::process::id()));
        let file = dir.join("cleanup-journal.jsonl");
        let mut j = open(&file, 100).unwrap();
        j.write(json!({"type": "batch-start", "count": 1}), true).unwrap();
        j.write(json!({"type": "closed"}), true).unwrap();
        drop(j);
        let text = fs::read_to_string(&file).unwrap();
        let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(first["type"], "batch-start");
        assert!(first["at"].as_str().unwrap().ends_with('Z'));
        assert!(fs::metadata(&file).unwrap().len() > 100 / 2);
        drop(open(&file, 10).unwrap());
        assert!(dir.join("cleanup-journal.1.jsonl").exists());
        assert_eq!(fs::metadata(&file).unwrap().len(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
