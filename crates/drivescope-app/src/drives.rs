//! The local drives Windows lists now (fixed and removable with a medium), and the user's known folders.
use crate::winfs::wide;
#[cfg(feature = "verify-hooks")]
use serde_json::{json, Value};
use windows_sys::Win32::Foundation::MAX_PATH;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::*;

const SEM_FAILCRITICALERRORS: u32 = 1;
extern "system" {
    fn SetErrorMode(mode: u32) -> u32;
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub root: String,
    pub label: String,
    pub serial: String,
    pub total: u64,
    pub free: u64,
}
#[cfg(feature = "verify-hooks")]
impl Drive {
    pub fn json(&self) -> Value {
        json!({"root": self.root, "label": self.label, "serial": self.serial, "total": self.total, "free": self.free})
    }
}

pub fn list() -> Vec<Drive> {
    unsafe { SetErrorMode(SEM_FAILCRITICALERRORS) };
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let w = wide(&root);
        let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
        if kind != 2 && kind != 3 {
            continue;
        }
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) } == 0 || total == 0 {
            continue;
        }
        let mut name = [0u16; MAX_PATH as usize + 1];
        let mut serial = 0u32;
        let ok = unsafe { GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), name.len() as u32, &mut serial, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) };
        let label = if ok != 0 { String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(0)]) } else { String::new() };
        out.push(Drive {
            root,
            label: if label.is_empty() { (if kind == 2 { "Removable drive" } else { "Local disk" }).into() } else { label },
            serial: if ok != 0 { format!("{serial:08X}") } else { String::new() },
            total,
            free,
        });
    }
    out
}

/// Folders Windows reports for this user (follows redirection, e.g. OneDrive or a second drive).
pub fn known_folders() -> Vec<String> {
    let ids = [&FOLDERID_Downloads, &FOLDERID_Documents, &FOLDERID_Desktop, &FOLDERID_Videos, &FOLDERID_Pictures, &FOLDERID_Music];
    let mut out = Vec::new();
    for id in ids {
        let mut p: *mut u16 = std::ptr::null_mut();
        if unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) } == 0 && !p.is_null() {
            let len = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
            let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) });
            if crate::paths::is_absolute(&s) {
                out.push(s);
            }
        }
        if !p.is_null() {
            unsafe { CoTaskMemFree(p as *const _) };
        }
    }
    out
}
