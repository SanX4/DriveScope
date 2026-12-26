//! Windows path rules shared by every check: resolving, "inside this folder", and the folder walk that refuses links.
//! Same behaviour as the old `path-safety.js`: case-insensitive, backslashes, no link may sit on the way down.
use std::fs;
use std::io;
use std::path::Path;

pub fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) || p.starts_with("\\\\") || p.starts_with("//")
}

/// Like `path.resolve` for an absolute Windows path: forward slashes become backslashes, `.` and `..` are folded,
/// a trailing separator goes unless the path is a drive root ("C:\").
pub fn resolve(p: &str) -> String {
    let s = p.replace('/', "\\");
    let (prefix, rest) = if s.len() >= 2 && s.as_bytes()[1] == b':' {
        (s[..2].to_owned(), &s[2..])
    } else if let Some(r) = s.strip_prefix("\\\\") {
        // \\server\share: keep the first two parts as the prefix.
        let mut it = r.splitn(3, '\\');
        let (a, b, tail) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
        let head = format!("\\\\{a}\\{b}");
        return finish(head, tail);
    } else {
        (String::new(), s.as_str())
    };
    finish(prefix, rest)
}
fn finish(prefix: String, rest: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return format!("{prefix}\\");
    }
    format!("{prefix}\\{}", parts.join("\\"))
}

/// The comparison key of a path: resolved and lower-cased.
pub fn key(p: &str) -> String {
    resolve(p).to_lowercase()
}

/// `target` is `root` or lies below it (both resolved, case-insensitive).
pub fn within(root: &str, target: &str) -> bool {
    let (root, target) = (key(root), key(target));
    if target == root {
        return true;
    }
    let base = if root.ends_with('\\') { root } else { format!("{root}\\") };
    target.starts_with(&base)
}

pub fn parent(p: &str) -> String {
    let r = resolve(p);
    match r.rfind('\\') {
        Some(i) if i > 2 => r[..i].to_owned(),
        Some(i) => r[..=i].to_owned(),
        None => r,
    }
}
pub fn file_name(p: &str) -> String {
    let r = resolve(p);
    r.rsplit('\\').next().unwrap_or("").to_owned()
}

/// `fs::canonicalize` without the `\\?\` prefix Windows adds.
pub fn real_path(p: &str) -> io::Result<String> {
    let c = fs::canonicalize(p)?;
    let s = c.to_string_lossy().into_owned();
    Ok(if let Some(r) = s.strip_prefix("\\\\?\\UNC\\") { format!("\\\\{r}") } else { s.strip_prefix("\\\\?\\").map(str::to_owned).unwrap_or(s) })
}

pub enum DirError {
    Missing,
    Other(String),
}
impl DirError {
    pub fn message(self) -> String {
        match self {
            DirError::Missing => "The folder is no longer available.".into(),
            DirError::Other(m) => m,
        }
    }
}

/// `target` must be an ordinary folder inside `root`: every part from the root down is a real directory (no link),
/// and the final real location is still inside the real root. Returns the resolved path.
pub fn directory_in(root: &str, target: &str) -> Result<String, DirError> {
    if !is_absolute(target) || !within(root, target) {
        return Err(DirError::Other("Choose a folder within the selected drive.".into()));
    }
    let root_r = resolve(root);
    let target_r = resolve(target);
    let relative = if target_r.len() > root_r.len() { target_r[root_r.len()..].trim_start_matches('\\').to_owned() } else { String::new() };
    let mut current = root_r.clone();
    let mut steps = vec![String::new()];
    steps.extend(relative.split('\\').filter(|s| !s.is_empty()).map(str::to_owned));
    for part in steps {
        if !part.is_empty() {
            current = if current.ends_with('\\') { format!("{current}{part}") } else { format!("{current}\\{part}") };
        }
        match fs::symlink_metadata(Path::new(&current)) {
            Ok(m) => {
                if !m.is_dir() || m.file_type().is_symlink() {
                    return Err(DirError::Other("Linked folders are skipped. Choose an ordinary folder.".into()));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(DirError::Missing),
            Err(e) => return Err(DirError::Other(e.to_string())),
        }
    }
    let actual_root = real_path(root).map_err(|e| DirError::Other(e.to_string()))?;
    let actual = real_path(target).map_err(|e| DirError::Other(e.to_string()))?;
    if !within(&actual_root, &actual) {
        return Err(DirError::Other("Folder is outside the selected drive.".into()));
    }
    Ok(target_r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_like_node() {
        assert_eq!(resolve("C:/a/b/../c/"), "C:\\a\\c");
        assert_eq!(resolve("c:\\"), "c:\\");
        assert_eq!(resolve("C:\\a\\.\\b"), "C:\\a\\b");
        assert_eq!(resolve("D:"), "D:\\");
    }
    #[test]
    fn within_ignores_case_and_rejects_siblings() {
        assert!(within("C:\\Users", "c:\\users\\Bob\\x"));
        assert!(within("C:\\", "C:\\a"));
        assert!(within("C:\\a", "C:\\a"));
        assert!(!within("C:\\a", "C:\\ab"));
        assert!(!within("C:\\a\\b", "C:\\a"));
        assert!(!within("C:\\a", "C:\\a\\..\\b"));
    }
    #[test]
    fn parent_and_name() {
        assert_eq!(parent("C:\\a\\b.txt"), "C:\\a");
        assert_eq!(parent("C:\\b.txt"), "C:\\");
        assert_eq!(file_name("C:\\a\\b.txt"), "b.txt");
    }
    #[test]
    fn absolute_paths() {
        assert!(is_absolute("C:\\x") && is_absolute("c:/x") && is_absolute("\\\\srv\\s"));
        assert!(!is_absolute("x\\y") && !is_absolute("C:x") && !is_absolute("\\x"));
    }
}
