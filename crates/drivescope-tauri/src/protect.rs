//! Which places and files DriveScope will never move to the Recycle Bin, and why. The same rule as `ui/protection.js`
//! (which the page uses to label rows); `test/vectors/protection.json` is read by both test suites.
pub const HARDLINK_NOTE: &str = "This file has other names (hardlinks), so moving this one to the Recycle Bin would free no space. It was left alone.";

fn root_folder(name: &str) -> Option<&'static str> {
    Some(match name {
        "windows" => "a Windows system folder",
        "windows.old" => "a previous Windows installation",
        "$windows.~bt" | "$windows.~ws" => "Windows upgrade files",
        "$sysreset" => "Windows reset files",
        "recovery" => "a Windows recovery folder",
        "system volume information" | "documents and settings" => "a Windows system folder",
        "$recycle.bin" => "the Recycle Bin",
        "program files" | "program files (x86)" | "programdata" => "an installed-program folder",
        _ => return None,
    })
}
fn any_folder(name: &str) -> Option<&'static str> {
    Some(match name {
        "appdata" => "application data",
        ".git" => "a Git repository",
        ".ssh" => "SSH keys",
        ".gnupg" => "GPG keys",
        ".aws" | ".azure" => "cloud credentials",
        ".kube" => "cluster credentials",
        _ => return None,
    })
}
fn file_reason(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    if n == ".env" || (n.starts_with(".env.") && n.len() > 5) {
        return Some("an environment (secrets) file");
    }
    let stem = n.strip_suffix(".pub").unwrap_or(&n);
    if ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"].contains(&stem) {
        return Some("an SSH key");
    }
    if [".kdbx", ".pfx", ".p12"].iter().any(|e| n.ends_with(e)) {
        return Some("a password or certificate file");
    }
    None
}

/// The reason a path is protected, or None when it may be offered for the Recycle Bin.
pub fn protected_reason(p: &str) -> Option<&'static str> {
    let normalized = p.replace('/', "\\");
    let parts: Vec<&str> = normalized.split('\\').collect();
    let b = parts[0].as_bytes();
    if parts.len() < 2 || !(b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':') {
        return None;
    }
    let name = parts[parts.len() - 1];
    let folders: Vec<String> = parts[1..parts.len() - 1].iter().map(|f| f.to_lowercase()).collect();
    if folders.is_empty() {
        return Some("a file in the drive root");
    }
    if let Some(r) = root_folder(&folders[0]) {
        return Some(r);
    }
    for f in &folders {
        if let Some(r) = any_folder(f) {
            return Some(r);
        }
    }
    file_reason(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    #[test]
    fn shared_vectors_agree_with_the_page() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/vectors/protection.json")).unwrap();
        let cases: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert!(cases.len() > 20);
        for c in cases {
            let path = c["path"].as_str().unwrap();
            assert_eq!(protected_reason(path), c["reason"].as_str(), "{path}");
        }
    }
}
