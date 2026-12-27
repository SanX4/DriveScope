//! When programs were last opened, from the record Windows keeps for its Start menu (`UserAssist` in the registry). It
//! knows programs started from the Start menu, the taskbar, the desktop or File Explorer, and nothing else, so no record
//! does not mean that a program is unused. Read only when an assistant asks about applications.
use crate::paths::key;
use crate::winfs::wide;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ};

/// A program or shortcut that was started: what it was, how often, and when last (milliseconds since 1970).
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub what: String,
    pub times: u32,
    pub last: i64,
}
#[derive(Debug, PartialEq)]
pub struct Use {
    pub times: u32,
    pub last: i64,
}

/// The two lists: programs, and shortcuts.
const LISTS: [&str; 2] = ["{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}", "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}"];
const EPOCH_GAP_MS: i64 = 11_644_473_600_000;

/// Windows writes the names with every letter moved 13 places.
fn turn(s: &str) -> String {
    let by = |c: char, a: u8| ((c as u8 - a + 13) % 26 + a) as char;
    s.chars().map(|c| match c {
        'a'..='z' => by(c, b'a'),
        'A'..='Z' => by(c, b'A'),
        _ => c,
    }).collect()
}
/// A path can begin with the id of a known folder.
fn unfold(what: &str) -> String {
    let Some((id, rest)) = what.strip_prefix('{').and_then(|w| w.split_once('}')) else { return what.into() };
    let from = |name: &str| std::env::var(name).unwrap_or_default();
    let base = match id.to_ascii_uppercase().as_str() {
        "6D809377-6AF0-444B-8957-A3773F02200E" | "905E63B6-C1BF-494E-B29C-65B732D3D21A" => from("ProgramFiles"),
        "7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E" => from("ProgramFiles(x86)"),
        "F38BF404-1D43-42F2-9305-67DE0B28FC23" => from("SystemRoot"),
        "1AC14E77-02E7-4E5D-B744-2EB1AE5198B7" => format!("{}\\System32", from("SystemRoot")),
        _ => return what.into(),
    };
    format!("{base}{rest}")
}
fn read(name: &str, data: &[u8]) -> Option<Start> {
    let number = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let ticks = u64::from(number(60)?) | u64::from(number(64)?) << 32;
    let last = (ticks / 10_000) as i64 - EPOCH_GAP_MS;
    (last > 0).then(|| Some(Start { what: unfold(&turn(name)), times: number(4)?, last }))?
}

pub fn starts() -> Vec<Start> {
    let mut out = Vec::new();
    for list in LISTS {
        let at = format!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{list}\\Count");
        let mut k: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(&at).as_ptr(), 0, KEY_READ, &mut k) } != ERROR_SUCCESS {
            continue;
        }
        let (mut name, mut data) = (vec![0u16; 16_384], vec![0u8; 1024]);
        for i in 0.. {
            let (mut n, mut d) = (name.len() as u32, data.len() as u32);
            match unsafe { RegEnumValueW(k, i, name.as_mut_ptr(), &mut n, std::ptr::null(), std::ptr::null_mut(), data.as_mut_ptr(), &mut d) } {
                ERROR_SUCCESS => out.extend(read(&String::from_utf16_lossy(&name[..n as usize]), &data[..d as usize])),
                // A value that is too long is none of these.
                windows_sys::Win32::Foundation::ERROR_MORE_DATA => {}
                _ => break,
            }
        }
        unsafe { RegCloseKey(k) };
    }
    out
}

/// What the record says about one application: programs in its folder, its Store name, or a shortcut with its name.
pub fn of(name: &str, folder: &str, starts: &[Start]) -> Option<Use> {
    let name = name.to_lowercase();
    let inside = if folder.is_empty() { None } else { Some(format!("{}\\", key(folder).trim_end_matches('\\'))) };
    // "Vendor.App_1.2.3.0_x64__abc123" is known as "Vendor.App_abc123!App".
    let store = folder.rsplit('\\').next().and_then(|f| Some(format!("{}_{}!", f.split('_').next()?, f.rsplit_once("__")?.1).to_lowercase()));
    let (mut programs, mut links, mut last) = (0u32, 0u32, 0i64);
    for s in starts {
        let what = s.what.to_lowercase();
        let file = what.rsplit('\\').next().unwrap_or("");
        if let Some(stem) = file.strip_suffix(".lnk") {
            if stem != name && !(stem.chars().count() >= 4 && name.strip_prefix(stem).is_some_and(|r| r.starts_with(' '))) {
                continue;
            }
            links = links.saturating_add(s.times);
        } else if !file.starts_with("unins") && (inside.as_ref().is_some_and(|i| what.starts_with(i)) || store.as_ref().is_some_and(|f| what.starts_with(f))) {
            programs = programs.saturating_add(s.times);
        } else {
            continue;
        }
        last = last.max(s.last);
    }
    (last > 0).then(|| Use { times: programs.max(links), last })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn start(what: &str, times: u32, last: i64) -> Start {
        Start { what: what.into(), times, last }
    }
    #[test]
    fn a_record_is_read_as_windows_writes_it() {
        let mut data = [0u8; 72];
        data[4] = 7;
        data[60..68].copy_from_slice(&((1_700_000_000_000i64 + EPOCH_GAP_MS) as u64 * 10_000).to_le_bytes());
        assert_eq!(read("P:\\Nccf\\Cynl.rkr", &data), Some(start("C:\\Apps\\Play.exe", 7, 1_700_000_000_000)));
        assert_eq!(read("P:\\k", &[0; 72]), None);
        assert_eq!(read("P:\\k", &data[..40]), None);
        assert!(unfold("{F38BF404-1D43-42F2-9305-67DE0B28FC23}\\notepad.exe").to_lowercase().ends_with("windows\\notepad.exe"));
    }
    #[test]
    fn an_application_is_known_by_its_folder_store_name_or_shortcut() {
        let all = [start("C:\\Apps\\Play\\bin\\play.exe", 3, 50), start("C:\\Apps\\Play\\unins000.exe", 1, 99), start("C:\\Apps\\Player\\x.exe", 9, 90), start("Vendor.Notes_abc123!App", 4, 60), start("{0139D44E}\\Programs\\Paint Box.lnk", 2, 70)];
        assert_eq!(of("Play", "C:\\Apps\\Play\\", &all), Some(Use { times: 3, last: 50 }));
        assert_eq!(of("Notes", "C:\\Program Files\\WindowsApps\\Vendor.Notes_1.2.0.0_x64__abc123", &all), Some(Use { times: 4, last: 60 }));
        assert_eq!(of("Paint Box 2026", "", &all), Some(Use { times: 2, last: 70 }));
        assert_eq!(of("Other", "D:\\Other", &all), None);
        assert_eq!(of("Other", "", &all), None);
    }
    #[test]
    fn the_real_record_can_be_read() {
        assert!(starts().iter().all(|s| !s.what.is_empty() && s.last > 0));
    }
}
