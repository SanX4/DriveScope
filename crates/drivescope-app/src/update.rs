//! New versions. This is the only code in DriveScope that goes online. It asks GitHub which release is the latest, and,
//! once the person says so, fetches that release's own file, checks its size and SHA-256, and puts it in place.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

pub type Version = (u32, u32, u32);
pub const NOW: &str = env!("CARGO_PKG_VERSION");
/// Tells a new copy that the one it replaces may still be closing.
pub const UPDATED: &str = "--updated";
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
const MOST: u64 = 100 << 20;

pub fn version(text: &str) -> Option<Version> {
    let mut n = text.split('.').map(|p| if p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) { None } else { p.parse().ok() });
    let v = (n.next()??, n.next()??, n.next()??);
    n.next().is_none().then_some(v)
}

// ---------- what a version brings ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    pub title: String,
    pub text: String,
}
/// "Added", "Changed", "Fixed" and the like, each with its changes.
pub type Changes = Vec<(String, Vec<Change>)>;

/// Markdown's marks taken out: bold, code, and links down to their words.
fn plain(s: &str) -> String {
    let s = s.replace("**", "").replace('`', "");
    let (mut out, mut rest) = (String::new(), s.as_str());
    while let Some((before, name, after)) = rest.find('[').and_then(|a| {
        let b = a + rest[a..].find("](")?;
        let c = b + rest[b..].find(')')?;
        Some((&rest[..a], &rest[a + 1..b], &rest[c + 1..]))
    }) {
        out.push_str(before);
        out.push_str(name);
        rest = after;
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// The first sentence, or the title in bold it opens with, and the rest. Bold words in the middle of a sentence are no title.
fn change(item: &str) -> Change {
    let bold = item.strip_prefix("**").and_then(|s| s.split_once("**")).filter(|(a, b)| a.ends_with(['.', ':', '!', '?']) || b.trim_start().is_empty() || b.starts_with([':', '.']));
    let (title, text) = bold.unwrap_or_else(|| {
        let end = item.match_indices(". ").find(|(i, _)| item[i + 2..].starts_with(|c: char| c.is_uppercase() || c == '*' || c == '`')).map(|(i, _)| i + 1);
        end.map_or((item, ""), |i| item.split_at(i))
    });
    let short = |s: String| if s.chars().count() > 500 { s.chars().take(499).chain(['…']).collect() } else { s };
    let text = plain(text.trim_start_matches([':', ',', '.']));
    let mut first = text.chars();
    let text = first.next().map_or(String::new(), |c| c.to_uppercase().chain(first).collect());
    Change { title: short(plain(title).trim_end_matches(['.', ':']).into()), text: short(text) }
}
/// The lists of changes in a piece of Markdown: headings (`### Added` or a line in bold) with bullets below.
pub fn changes(text: &str) -> Changes {
    let mut all: Changes = vec![];
    let mut items: Vec<(String, String)> = vec![];
    let (mut kind, mut open) = (String::new(), false);
    for line in text.lines() {
        let line = line.trim_end();
        let heading = line.strip_prefix("### ").or_else(|| line.strip_prefix("**").and_then(|l| l.strip_suffix("**")).filter(|l| !l.contains("**")));
        if let Some(h) = heading {
            (kind, open) = (plain(h), false);
        } else if let Some(item) = line.strip_prefix("- ") {
            open = !kind.is_empty() && items.len() < 60;
            if open {
                items.push((kind.clone(), item.into()));
            }
        } else if open && line.starts_with("  ") {
            let last = &mut items.last_mut().unwrap().1;
            last.push(' ');
            last.push_str(line.trim());
        } else {
            open = false;
        }
    }
    for (kind, item) in items {
        match all.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, list)) => list.push(change(&item)),
            None => all.push((kind, vec![change(&item)])),
        }
    }
    all.sort_by_key(|(k, _)| ["Added", "Changed", "Fixed"].iter().position(|n| n == k).unwrap_or(3));
    all
}
/// What the changelog in this program says about the versions after `seen`, or about this one alone.
pub fn since(seen: Option<Version>) -> Changes {
    news_in(CHANGELOG, seen, version(NOW).unwrap())
}
fn news_in(log: &str, seen: Option<Version>, now: Version) -> Changes {
    let parts = log.split("\n## [").skip(1).filter_map(|p| p.split_once(']').and_then(|(v, text)| Some((version(v)?, text))));
    let text: Vec<&str> = parts.filter(|(v, _)| *v <= now && seen.map_or(*v == now, |s| *v > s)).map(|(_, text)| text).collect();
    changes(&text.join("\n"))
}

// ---------- the latest release ----------
#[derive(Clone, PartialEq, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub file: Asset,
    pub news: Changes,
}
/// How this copy came to be here, which decides how it is replaced.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edition {
    Setup,
    Portable,
}
pub fn edition(exe: &Path) -> Edition {
    let named = exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("DriveScope.exe"));
    if named && exe.with_file_name("uninstall.exe").is_file() { Edition::Setup } else { Edition::Portable }
}

/// Where releases come from. A test build can name a server on this computer instead.
fn places() -> (String, String) {
    #[cfg(feature = "verify-hooks")]
    if let Ok(at) = std::env::var("DRIVESCOPE_TEST_UPDATE") {
        return (format!("{at}/latest"), at);
    }
    ("https://api.github.com/repos/SanX4/DriveScope/releases/latest".into(), "https://github.com/SanX4/DriveScope/releases/download".into())
}
pub fn page() -> &'static str {
    "https://github.com/SanX4/DriveScope/releases/latest"
}
/// The release GitHub calls the latest, when it is newer than this program.
pub fn check() -> Result<Option<Release>, String> {
    let (latest, files) = places();
    let answer = get(&latest, 2 << 20, &mut |_| {})?;
    let v: Value = serde_json::from_slice(&answer).map_err(|_| "GitHub's answer could not be read.")?;
    let kind = std::env::current_exe().map_or(Edition::Portable, |e| edition(&e));
    read(&v, &files, kind, version(NOW).unwrap())
}
fn read(v: &Value, files: &str, kind: Edition, now: Version) -> Result<Option<Release>, String> {
    let name = v["tag_name"].as_str().and_then(|t| t.strip_prefix('v')).unwrap_or("");
    let new = version(name).ok_or("GitHub's answer names no version.")?;
    if new <= now || v["draft"] == true || v["prerelease"] == true {
        return Ok(None);
    }
    let want = format!("DriveScope-{name}-{}.exe", if kind == Edition::Setup { "Setup" } else { "Portable" });
    let asset = v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == want.as_str()).ok_or("The new version has no file for this edition yet.")?;
    let url = format!("{files}/v{name}/{want}");
    let sha256 = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_ascii_lowercase();
    let size = asset["size"].as_u64().unwrap_or(0);
    // The file must be the one that belongs to this release, and come with what it is checked against.
    if asset["browser_download_url"] != url.as_str() || sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) || !(1..=MOST).contains(&size) {
        return Err("The new version's file cannot be checked, so it is not offered.".into());
    }
    let body = v["body"].as_str().unwrap_or("").replace("\r\n", "\n");
    let news = body.split("\n## ").find(|p| p.lines().next().is_some_and(|l| l.contains("What's new"))).unwrap_or("");
    Ok(Some(Release { version: name.into(), file: Asset { name: want, url, size, sha256 }, news: changes(news) }))
}

// ---------- fetching ----------
/// The file, whole and checked. `heard` is told how many bytes have come.
pub fn fetch(a: &Asset, heard: &mut dyn FnMut(u64)) -> Result<Vec<u8>, String> {
    let bytes = get(&a.url, a.size, heard)?;
    if bytes.len() as u64 != a.size || sha256(&bytes)? != a.sha256 {
        return Err("The download does not match its checksum, so it was thrown away.".into());
    }
    Ok(bytes)
}
fn sha256(bytes: &[u8]) -> Result<String, String> {
    use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut out = [0u8; 32];
    let len = u32::try_from(bytes.len()).map_err(|_| "The file is too large.")?;
    if unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, bytes.as_ptr(), len, out.as_mut_ptr(), 32) } != 0 {
        return Err("Windows could not check the download.".into());
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}
/// Reads an address with Windows' own HTTP client, which knows the person's proxy and certificates.
fn get(url: &str, most: u64, heard: &mut dyn FnMut(u64)) -> Result<Vec<u8>, String> {
    use crate::winfs::wide;
    use core::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    const OFFLINE: &str = "GitHub could not be reached. Check the internet connection.";
    let hold = |h: *mut c_void| if h.is_null() { Err(OFFLINE.to_string()) } else { Ok(Handle(h)) };
    let (safe, rest) = match url.split_once("://") {
        Some(("https", rest)) => (true, rest),
        Some(("http", rest)) if cfg!(feature = "verify-hooks") => (false, rest),
        _ => return Err("Not a secure address.".into()),
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| "Not an address.")?),
        None => (host, if safe { 443 } else { 80 }),
    };
    unsafe {
        let session = hold(WinHttpOpen(wide(&format!("DriveScope/{NOW}")).as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 20_000, 20_000);
        let server = hold(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        // Redirects are followed, but never from a secure address to an open one: that is WinHTTP's own rule.
        let request = hold(WinHttpOpenRequest(server.0, wide("GET").as_ptr(), wide(&format!("/{path}")).as_ptr(), null(), null(), null(), if safe { WINHTTP_FLAG_SECURE } else { 0 }))?;
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err(OFFLINE.into());
        }
        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&mut status as *mut u32).cast(), &mut len, null_mut());
        if status != 200 {
            return Err(format!("GitHub answered with an error ({status}). Try again later."));
        }
        let mut all = vec![];
        let mut part = vec![0u8; 64 << 10];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) == 0 {
                return Err("The connection to GitHub was lost. Try again.".into());
            }
            if n == 0 {
                return Ok(all);
            }
            all.extend_from_slice(&part[..n as usize]);
            if all.len() as u64 > most {
                return Err("GitHub sent more than it said it would.".into());
            }
            heard(all.len() as u64);
        }
    }
}

// ---------- putting it in place ----------
fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(end);
    name.into()
}
fn folder(data: &Path) -> PathBuf {
    data.join("update")
}
/// Starts what replaces this copy. The caller closes the window next: setup waits for that, and so does a new portable copy.
pub fn replace(data: &Path, a: &Asset, bytes: &[u8]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    crate::agent::make_way();
    match edition(&exe) {
        Edition::Setup => {
            let setup = folder(data).join(&a.name);
            std::fs::create_dir_all(folder(data)).and_then(|_| std::fs::write(&setup, bytes)).map_err(|e| format!("The setup program could not be saved: {e}"))?;
            // A small progress window without questions, then DriveScope again.
            Command::new(&setup).args(["/P", "/R", "/UPDATE"]).spawn().map_err(|e| format!("The setup program could not be started: {e}"))?;
        }
        Edition::Portable => {
            swap(&exe, bytes).map_err(|e| format!("DriveScope could not replace its own file: {e}"))?;
            if let Err(e) = Command::new(&exe).arg(UPDATED).spawn() {
                let _ = std::fs::rename(&exe, beside(&exe, ".new")).and_then(|_| std::fs::rename(beside(&exe, ".old"), &exe));
                return Err(format!("The new version could not be started: {e}"));
            }
        }
    }
    Ok(())
}
/// Windows lets a running program be renamed, though not overwritten. The file keeps its name, so shortcuts still work.
fn swap(exe: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let (new, old) = (beside(exe, ".new"), beside(exe, ".old"));
    let _ = std::fs::remove_file(&old);
    std::fs::write(&new, bytes).and_then(|_| std::fs::rename(exe, &old)).inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })?;
    std::fs::rename(&new, exe).inspect_err(|_| {
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&new);
    })
}
/// Removes what an update left behind, once the program that used it has ended.
pub fn tidy(data: PathBuf) {
    let Ok(exe) = std::env::current_exe() else { return };
    std::thread::spawn(move || {
        for _ in 0..20 {
            let left = [beside(&exe, ".old"), beside(&exe, ".new")];
            for f in &left {
                let _ = std::fs::remove_file(f);
            }
            let _ = std::fs::remove_dir_all(folder(&data));
            if !folder(&data).exists() && !left.iter().any(|f| f.exists()) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const FILES: &str = "https://github.com/SanX4/DriveScope/releases/download";
    fn answer(tag: &str) -> Value {
        let file = |kind: &str| json!({"name": format!("DriveScope-1.9.0-{kind}.exe"), "size": 3_600_000, "digest": format!("sha256:{}", "aB".repeat(32)), "browser_download_url": format!("{FILES}/v1.9.0/DriveScope-1.9.0-{kind}.exe")});
        json!({"tag_name": tag, "assets": [file("Portable"), file("Setup")], "body": "Hello\r\n\r\n## ✨ What's new in 1.9.0\r\n\r\n**Added**\r\n- **A thing.** It helps.\r\n\r\n## 📦 Installing\r\n\r\n**Setup:** run it\r\n- not news\r\n"})
    }
    #[test]
    fn versions_are_three_plain_numbers() {
        assert_eq!(version("1.10.2"), Some((1, 10, 2)));
        assert!(version("1.10.0") > version("1.9.9"));
        for odd in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1..3", "1.2.3-beta", "+1.2.3"] {
            assert_eq!(version(odd), None, "{odd}");
        }
    }
    #[test]
    fn a_newer_release_is_offered_with_the_file_of_this_edition() {
        let r = read(&answer("v1.9.0"), FILES, Edition::Setup, (1, 8, 0)).unwrap().unwrap();
        assert_eq!((r.version.as_str(), r.file.name.as_str(), r.file.sha256), ("1.9.0", "DriveScope-1.9.0-Setup.exe", "ab".repeat(32)));
        assert_eq!(r.news, vec![("Added".to_string(), vec![Change { title: "A thing".into(), text: "It helps.".into() }])]);
        assert_eq!(read(&answer("v1.9.0"), FILES, Edition::Portable, (1, 8, 0)).unwrap().unwrap().file.name, "DriveScope-1.9.0-Portable.exe");
    }
    #[test]
    fn the_same_or_an_older_release_is_not() {
        assert!(read(&answer("v1.9.0"), FILES, Edition::Setup, (1, 9, 0)).unwrap().is_none());
        assert!(read(&answer("v1.9.0"), FILES, Edition::Setup, (1, 10, 0)).unwrap().is_none());
    }
    #[test]
    fn a_file_that_cannot_be_checked_is_refused() {
        for (key, odd) in [("digest", json!(null)), ("digest", json!("sha256:12")), ("size", json!(0)), ("size", json!(MOST + 1)), ("browser_download_url", json!("https://example.com/DriveScope-1.9.0-Setup.exe")), ("name", json!("Other.exe"))] {
            let mut v = answer("v1.9.0");
            v["assets"][1][key] = odd;
            assert!(read(&v, FILES, Edition::Setup, (1, 8, 0)).is_err(), "{key}");
        }
        assert!(read(&json!({}), FILES, Edition::Setup, (1, 8, 0)).is_err());
    }
    #[test]
    fn the_checksum_is_sha256() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn only_secure_addresses_are_read() {
        assert!(get("ftp://example.com/x", 1, &mut |_| {}).is_err());
        #[cfg(not(feature = "verify-hooks"))]
        assert_eq!(get("http://127.0.0.1:9/x", 1, &mut |_| {}).unwrap_err(), "Not a secure address.");
    }
    #[test]
    fn changes_read_as_a_title_and_a_text() {
        let c = changes("intro\n### Fixed\n- One thing, v1.2 too. Then `more`\n  of [it](https://x.y).\n\nwords\n  not this\n### Added\n- **Bold:** and the rest\n- Only this\n- **Options** is now **Settings**. Wider\n");
        let one = |a: &str, b: &str| Change { title: a.into(), text: b.into() };
        assert_eq!(c, vec![("Added".into(), vec![one("Bold", "And the rest"), one("Only this", ""), one("Options is now Settings", "Wider")]), ("Fixed".into(), vec![one("One thing, v1.2 too", "Then more of it.")])]);
    }
    #[test]
    fn every_version_since_the_last_one_seen_is_told() {
        let log = "# Log\n\n## [Unreleased]\n### Added\n- Later\n\n## [1.2.0] - x\n### Added\n- C\n\n## [1.1.0] - x\n### Added\n- B\n\n## [1.0.0] - x\n### Added\n- A\n";
        let told = |seen, now| news_in(log, seen, now).into_iter().flat_map(|(_, l)| l).map(|c| c.title).collect::<String>();
        assert_eq!((told(Some((1, 0, 0)), (1, 2, 0)), told(None, (1, 2, 0)), told(None, (1, 1, 0)), told(Some((1, 2, 0)), (1, 2, 0))), ("CB".into(), "C".into(), "B".into(), String::new()));
    }
    #[test]
    fn this_version_has_something_to_tell() {
        assert!(!since(None).is_empty(), "CHANGELOG.md has no list of changes for {NOW}");
    }
    #[test]
    fn a_program_is_swapped_for_the_new_one() {
        let dir = std::env::temp_dir().join(format!("drivescope-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("DriveScope.exe");
        std::fs::write(&exe, "old").unwrap();
        assert_eq!(edition(&exe), Edition::Portable);
        swap(&exe, b"new").unwrap();
        assert_eq!((std::fs::read_to_string(&exe).unwrap(), std::fs::read_to_string(beside(&exe, ".old")).unwrap(), beside(&exe, ".new").exists()), ("new".into(), "old".into(), false));
        std::fs::write(dir.join("uninstall.exe"), "").unwrap();
        assert_eq!(edition(&exe), Edition::Setup);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
