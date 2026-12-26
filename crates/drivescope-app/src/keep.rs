//! A small file kept up to date in the background, so a slow disk never holds the window.
use crate::settings;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
struct Parts {
    file: PathBuf,
    /// The newest text not yet written.
    waiting: Mutex<Option<String>>,
    /// Held while the file is written, so two writers never meet.
    writing: Mutex<()>,
}
#[derive(Clone, Default)]
pub struct Kept(Arc<Parts>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
impl Kept {
    pub fn new(file: PathBuf) -> Kept {
        Kept(Arc::new(Parts { file, ..Parts::default() }))
    }
    /// Writes `text` soon. Of several in a row, only the last is sure to reach the disk.
    pub fn save(&self, text: String) {
        *lock(&self.0.waiting) = Some(text);
        let me = self.clone();
        std::thread::spawn(move || me.finish());
    }
    /// Writes what is still waiting, now.
    pub fn finish(&self) {
        let _one = lock(&self.0.writing);
        let text = lock(&self.0.waiting).take();
        if let Some(text) = text {
            // A convenience only: the program works the same when it cannot be kept.
            let _ = settings::write_atomic(&self.0.file, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_last_text_is_the_one_kept() {
        let dir = std::env::temp_dir().join(format!("drivescope-keep-{}", std::process::id()));
        let kept = Kept::new(dir.join("view.json"));
        for i in 0..=200 {
            kept.save(i.to_string());
        }
        kept.finish();
        assert_eq!(std::fs::read_to_string(dir.join("view.json")).unwrap(), "200");
        // Nothing waits any more, so finishing again leaves the file alone.
        std::fs::remove_file(dir.join("view.json")).unwrap();
        kept.finish();
        assert!(!dir.join("view.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
