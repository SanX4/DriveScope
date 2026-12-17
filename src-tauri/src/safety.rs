//! The cleanup safety rules, applied to a scan row before it is offered and again right before it is recycled
//! (the same rules, in the same order, as the old `file-actions.js`).
use crate::paths::{directory_in, parent, real_path, within, DirError};
use crate::protect::{protected_reason, HARDLINK_NOTE};
use crate::state::FileRec;
use crate::winfs;

pub struct Item {
    pub path: String,
    pub size: u64,
    pub modified: i64,
    pub scope: String,
    pub cloud: bool,
    pub links: u64,
    pub ident: Option<crate::state::Ident>,
}
impl Item {
    pub fn from(rec: &FileRec) -> Item {
        let r = &rec.row;
        Item {
            path: r["path"].as_str().unwrap_or("").to_owned(),
            size: r["size"].as_u64().unwrap_or(u64::MAX),
            modified: r["modified"].as_i64().unwrap_or(i64::MIN),
            scope: r["scope"].as_str().unwrap_or("").to_owned(),
            cloud: r["cloud"] == true,
            links: r["links"].as_u64().unwrap_or(1),
            ident: rec.ident.clone(),
        }
    }
}

/// Why a scan row can never be offered for the Recycle Bin, or None.
pub fn refusal_reason(item: &Item) -> Option<String> {
    if item.cloud {
        return Some("Cloud-only: it is not stored on this PC, so it cannot be recycled here.".into());
    }
    if item.links > 1 {
        return Some(HARDLINK_NOTE.into());
    }
    protected_reason(&item.path).map(|why| format!("Protected: {why}. Open its folder to review it."))
}

/// Everything that must still be true of the file right before it is moved.
pub fn validate(item: &Item) -> Result<(), String> {
    // A cloud-only file is not stored on this PC; moving it to the Recycle Bin would delete it from the cloud too.
    if item.cloud {
        return Err("Cloud-only file: it is not stored on this PC, so it cannot be recycled here.".into());
    }
    // A file with other names frees no space when one name goes, and the other names keep it alive.
    if item.links > 1 {
        return Err(HARDLINK_NOTE.into());
    }
    if item.scope.is_empty() || !within(&item.scope, &item.path) {
        return Err("File outside the scan scope.".into());
    }
    if let Some(why) = protected_reason(&item.path) {
        return Err(format!("Protected location: {why}."));
    }
    directory_in(&item.scope, &parent(&item.path)).map_err(|e| match e {
        DirError::Missing => "File changed since the scan. Scan again.".to_owned(),
        other => other.message(),
    })?;
    let changed = || "File changed since the scan. Scan again.".to_owned();
    let current = winfs::lstat(&item.path).map_err(|_| changed())?;
    let Some(id) = &item.ident else { return Err(changed()) };
    if !current.is_file || current.is_link || current.size != item.size || current.modified != item.modified || current.dev != id.dev || current.ino != id.ino || current.birth_ticks != id.birth {
        return Err(changed());
    }
    // The scan saw one name; a name added since then means the file is no longer the one that was reviewed.
    if current.links > 1 {
        return Err(HARDLINK_NOTE.into());
    }
    let actual = real_path(&item.path).map_err(|_| changed())?;
    let actual_why = protected_reason(&actual);
    let scope_real = real_path(&item.scope).map_err(|_| changed())?;
    if !within(&scope_real, &actual) || actual_why.is_some() {
        return Err(format!("Protected location{}.", actual_why.map(|w| format!(": {w}")).unwrap_or_default()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Ident;
    use std::fs;
    use std::path::PathBuf;

    /// A scratch folder next to the repository, not under %TEMP%: anything under AppData is protected on purpose.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf();
            let dir = base.join(format!("ds-safety-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Scratch(dir)
        }
        fn root(&self) -> String {
            crate::paths::real_path(self.0.to_str().unwrap()).unwrap()
        }
        fn item(&self, rel: &str) -> Item {
            let p = format!("{}\\{rel}", self.root());
            fs::create_dir_all(parent(&p)).unwrap();
            fs::write(&p, [7u8; 64]).unwrap();
            let m = winfs::lstat(&p).unwrap();
            Item { path: p, size: m.size, modified: m.modified, scope: self.root(), cloud: false, links: 1, ident: Some(Ident { dev: m.dev, ino: m.ino, birth: m.birth_ticks }) }
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn an_untouched_file_passes() {
        let s = Scratch::new("ok");
        assert_eq!(validate(&s.item("a\\file.bin")), Ok(()));
    }
    #[test]
    fn a_changed_file_is_refused() {
        let s = Scratch::new("changed");
        let item = s.item("file.bin");
        fs::write(&item.path, [1u8; 80]).unwrap();
        assert_eq!(validate(&item).unwrap_err(), "File changed since the scan. Scan again.");
        let gone = s.item("gone.bin");
        fs::remove_file(&gone.path).unwrap();
        assert!(validate(&gone).is_err());
    }
    #[test]
    fn a_replaced_file_is_refused_even_with_the_same_size_and_time() {
        let s = Scratch::new("replaced");
        let mut item = s.item("file.bin");
        let other = s.item("other.bin");
        // Same path and size, but the identity the scan recorded belongs to another file.
        item.ident = other.ident.clone();
        assert!(validate(&item).is_err());
    }
    #[test]
    fn a_file_without_identity_is_refused() {
        let s = Scratch::new("noid");
        let mut item = s.item("file.bin");
        item.ident = None;
        assert!(validate(&item).is_err());
    }
    #[test]
    fn hardlinks_cloud_files_and_outside_paths_are_refused() {
        let s = Scratch::new("rules");
        let mut item = s.item("file.bin");
        item.links = 2;
        assert_eq!(validate(&item).unwrap_err(), HARDLINK_NOTE);
        let mut cloud = s.item("c.bin");
        cloud.cloud = true;
        assert!(validate(&cloud).unwrap_err().starts_with("Cloud-only"));
        let mut outside = s.item("o.bin");
        outside.scope = format!("{}\\sub", s.root());
        assert_eq!(validate(&outside).unwrap_err(), "File outside the scan scope.");
        // A second name made after the scan.
        let linked = s.item("l.bin");
        fs::hard_link(&linked.path, format!("{}\\l2.bin", s.root())).unwrap();
        assert_eq!(validate(&linked).unwrap_err(), HARDLINK_NOTE);
    }
    #[test]
    fn protected_places_are_refused_before_the_disk_is_asked() {
        let item = Item { path: "C:\\Windows\\notepad.exe".into(), size: 1, modified: 0, scope: "C:\\".into(), cloud: false, links: 1, ident: None };
        assert!(validate(&item).unwrap_err().starts_with("Protected location: a Windows system folder"));
        assert!(refusal_reason(&item).unwrap().starts_with("Protected: a Windows system folder"));
    }
    #[test]
    fn a_link_in_the_folder_chain_is_refused() {
        let s = Scratch::new("link");
        let real = s.item("real\\file.bin");
        let link = format!("{}\\link", s.root());
        // A junction stands in for a link; creating one needs no privilege.
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J", &link, &format!("{}\\real", s.root())]).output().unwrap().status.success();
        if !made {
            return;
        }
        let via = Item { path: format!("{link}\\file.bin"), ..Item { path: real.path.clone(), size: real.size, modified: real.modified, scope: real.scope.clone(), cloud: false, links: 1, ident: real.ident.clone() } };
        assert!(validate(&via).is_err());
    }
}
