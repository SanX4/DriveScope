//! Windows facts about files and volumes, asked with metadata-only handles (attribute access: no content is read).
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::*;

pub fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// What a file looked like when asked. `modified` is in milliseconds like the scan rows; `*_ticks` are exact FILETIMEs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meta {
    pub is_file: bool,
    pub is_link: bool,
    pub size: u64,
    pub modified: i64,
    pub dev: u32,
    pub ino: u64,
    pub birth_ticks: u64,
    pub links: u32,
}

const EPOCH_GAP_MS: i64 = 11_644_473_600_000;
pub fn ticks_to_ms(ticks: u64) -> i64 {
    (ticks / 10_000) as i64 - EPOCH_GAP_MS
}

/// Like Node's `lstat` with bigint: no link is followed; identity comes from the open handle.
pub fn lstat(path: &str) -> io::Result<Meta> {
    let md = fs::symlink_metadata(path)?;
    let is_link = md.file_type().is_symlink();
    let is_file = md.is_file();
    let (mut dev, mut ino, mut links, mut birth) = (0u32, 0u64, 1u32, md.creation_time());
    let mut size = md.file_size();
    let mut write = md.last_write_time();
    let w = wide(path);
    // Attribute access only; opening a reparse point itself, not what it points to.
    let h = unsafe { CreateFileW(w.as_ptr(), FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, std::ptr::null_mut()) };
    if h != INVALID_HANDLE_VALUE {
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { GetFileInformationByHandle(h, &mut info) } != 0 {
            dev = info.dwVolumeSerialNumber;
            ino = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
            links = info.nNumberOfLinks;
            birth = ((info.ftCreationTime.dwHighDateTime as u64) << 32) | info.ftCreationTime.dwLowDateTime as u64;
            write = ((info.ftLastWriteTime.dwHighDateTime as u64) << 32) | info.ftLastWriteTime.dwLowDateTime as u64;
            size = ((info.nFileSizeHigh as u64) << 32) | info.nFileSizeLow as u64;
        }
        unsafe { CloseHandle(h) };
    }
    Ok(Meta { is_file, is_link, size, modified: ticks_to_ms(write), dev, ino, birth_ticks: birth, links })
}

/// Free bytes a user can still write on the volume holding `root` (None when Windows cannot say).
pub fn free_bytes(root: &str) -> Option<u64> {
    let w = wide(root);
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    (unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) } != 0).then_some(avail)
}
