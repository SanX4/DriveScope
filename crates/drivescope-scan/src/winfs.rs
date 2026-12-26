//! The only module that talks to the operating system.
//!
//! Read-only contract, enforced here and checked by `test/native-contract.test.js`:
//! * Only DIRECTORIES are ever opened. `NtCreateFile` is called with `FILE_DIRECTORY_FILE`, so the
//!   OS refuses to open a file even if one replaces a folder while a scan is running.
//! * Access is list-directory + read-attributes. No data access, no write, delete or rename access.
//! * Everything about an entry (size, allocated size, attributes, times, file ID, reparse tag)
//!   comes from the directory listing itself. No per-file open or stat is ever issued.
//!
//! Layout of the listing record follows Microsoft's documented `FILE_ID_EXTD_DIR_INFORMATION`.
use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null;
use std::sync::atomic::{AtomicU8, Ordering};

pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_REPARSE_POINT: u32 = 0x400;
/// Offline, recall-on-open and recall-on-data-access: the file's content is in the cloud.
pub const ATTR_CLOUD_MASK: u32 = 0x1000 | 0x40000 | 0x400000;
const TAG_SYMLINK: u32 = 0xA000_000C;
const TAG_MOUNT_POINT: u32 = 0xA000_0003;
/// App execution aliases (the `WindowsApps` shortcuts). Node's `lstat` reports them as symbolic links, so the
/// JavaScript scanner skips them; the helper does the same to keep the two engines identical.
const TAG_APP_EXEC_LINK: u32 = 0x8000_001B;

const FILE_LIST_DIRECTORY: u32 = 0x1;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const SYNCHRONIZE: u32 = 0x10_0000;
const SHARE_ALL: u32 = 0x7;
const FILE_OPEN: u32 = 1;
const FILE_DIRECTORY_FILE: u32 = 0x1;
const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x20;
const FILE_OPEN_BY_FILE_ID: u32 = 0x2000;
const FILE_OPEN_FOR_BACKUP_INTENT: u32 = 0x4000;
const FILE_OPEN_REPARSE_POINT: u32 = 0x20_0000;
const OBJ_CASE_INSENSITIVE: u32 = 0x40;
const FILE_ID_EXTD_DIRECTORY_INFORMATION: u32 = 60;
/// Listing record with a 64-bit file ID but no reparse tag; network shares and some other file systems answer it
/// when they refuse the extended record.
const FILE_ID_BOTH_DIRECTORY_INFORMATION: u32 = 37;
/// The basic listing record every file system supports: sizes, attributes and times, but no file ID or reparse tag.
const FILE_DIRECTORY_INFORMATION: u32 = 1;
/// Listing records in order of preference. A volume is asked for the first one; if it refuses, for the next.
const EXTENDED: u8 = 0;
const ID_ONLY: u8 = 1;
const BASIC: u8 = 2;
const LISTING_CLASSES: [u32; 3] = [FILE_ID_EXTD_DIRECTORY_INFORMATION, FILE_ID_BOTH_DIRECTORY_INFORMATION, FILE_DIRECTORY_INFORMATION];
const FILE_ATTRIBUTE_TAG_INFO: i32 = 9;
/// `FILE_BASIC_INFO`: four timestamps (32 bytes), then the attributes.
const FILE_BASIC_INFO: i32 = 0;
const STATUS_NO_MORE_FILES: i32 = 0x8000_0006u32 as i32;
const BUFFER_BYTES: usize = 256 * 1024;

/// The listing record this scan's volume was found to support (`EXTENDED`, `ID_ONLY` or `BASIC`). Once a volume
/// refuses a record (exFAT, FAT, UDF/CDFS and some network shares do), the rest of the scan asks for the next one
/// straight away. A scan covers one volume, so one value is enough.
static LISTING_LEVEL: AtomicU8 = AtomicU8::new(EXTENDED);

/// Statuses a file system returns when it does not support the requested listing record.
fn class_unsupported(status: i32) -> bool {
    matches!(status as u32, 0xC000_0002 | 0xC000_0003 | 0xC000_000D | 0xC000_0010 | 0xC000_00BB)
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    maximum: u16,
    buffer: *const u16,
}
#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root: isize,
    name: *const UnicodeString,
    attributes: u32,
    descriptor: *const c_void,
    qos: *const c_void,
}
#[repr(C)]
struct IoStatusBlock {
    status: isize,
    information: usize,
}
#[repr(C)]
struct AttributeTagInfo {
    attributes: u32,
    reparse_tag: u32,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtCreateFile(
        handle: *mut isize,
        access: u32,
        object: *const ObjectAttributes,
        io: *mut IoStatusBlock,
        allocation: *const i64,
        file_attributes: u32,
        share: u32,
        disposition: u32,
        options: u32,
        ea: *const c_void,
        ea_length: u32,
    ) -> i32;
    fn NtQueryDirectoryFile(
        handle: isize,
        event: isize,
        apc: *const c_void,
        context: *const c_void,
        io: *mut IoStatusBlock,
        buffer: *mut c_void,
        length: u32,
        class: u32,
        single: u8,
        name: *const c_void,
        restart: u8,
    ) -> i32;
    fn RtlNtStatusToDosError(status: i32) -> u32;
}
#[link(name = "kernel32")]
extern "system" {
    fn CloseHandle(handle: isize) -> i32;
    fn GetFileInformationByHandleEx(handle: isize, class: i32, info: *mut c_void, size: u32) -> i32;
    fn GetFinalPathNameByHandleW(handle: isize, buffer: *mut u16, length: u32, flags: u32) -> u32;
    fn GetVolumeInformationByHandleW(
        handle: isize,
        volume_name: *mut u16,
        volume_name_length: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        filesystem: *mut u16,
        filesystem_length: u32,
    ) -> i32;
    fn GetVolumeInformationW(
        root: *const u16,
        volume_name: *mut u16,
        volume_name_length: u32,
        serial: *mut u32,
        max_component: *mut u32,
        flags: *mut u32,
        filesystem: *mut u16,
        filesystem_length: u32,
    ) -> i32;
}

/// File system name of the volume whose root is `root` (for example `C:\`), such as `NTFS`.
pub fn filesystem_name(root: &str) -> Option<String> {
    let wide: Vec<u16> = std::ffi::OsStr::new(root).encode_wide().chain(Some(0)).collect();
    let mut name = [0u16; 32];
    let ok = unsafe {
        GetVolumeInformationW(wide.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), name.as_mut_ptr(), name.len() as u32)
    };
    if ok == 0 {
        return None;
    }
    let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    Some(String::from_utf16_lossy(&name[..end]))
}

fn status_error(status: i32) -> io::Error {
    io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(status) } as i32)
}

/// One entry of a directory listing.
pub struct Entry {
    pub name: String,
    pub attrs: u32,
    pub size: u64,
    pub allocated: u64,
    pub modified_ms: i64,
    pub file_id: u128,
    pub reparse_tag: u32,
}
impl Entry {
    pub fn is_dir(&self) -> bool {
        self.attrs & ATTR_DIRECTORY != 0
    }
    /// Symbolic links, junctions and app execution aliases. Other reparse points (cloud, dedup, compression)
    /// are ordinary folders and files.
    pub fn is_link(&self) -> bool {
        self.attrs & ATTR_REPARSE_POINT != 0 && matches!(self.reparse_tag, TAG_SYMLINK | TAG_MOUNT_POINT | TAG_APP_EXEC_LINK)
    }
    pub fn is_cloud(&self) -> bool {
        self.attrs & ATTR_CLOUD_MASK != 0
    }
}

pub struct Dir {
    handle: isize,
}
impl Drop for Dir {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

fn nt_path(path: &str) -> io::Result<Vec<u16>> {
    let unified = path.replace('/', "\\");
    let text = if let Some(rest) = unified.strip_prefix("\\\\?\\") {
        format!("\\??\\{rest}")
    } else if let Some(rest) = unified.strip_prefix("\\\\") {
        format!("\\??\\UNC\\{rest}")
    } else if unified.len() >= 2 && unified.as_bytes()[1] == b':' {
        format!("\\??\\{unified}")
    } else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path must be absolute"));
    };
    let wide: Vec<u16> = std::ffi::OsStr::new(&text).encode_wide().collect();
    if wide.len() > 32_700 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path too long"));
    }
    Ok(wide)
}

impl Dir {
    /// Opens the directory itself (a junction or symbolic link is opened as the link, not followed).
    pub fn open(path: &str) -> io::Result<Dir> {
        Dir::open_named(0, &nt_path(path)?, 0)
    }

    /// Opens a directory of this one's NTFS volume by the file ID a listing gave for it. Windows opens the folders of
    /// one parent by path strictly one after another; by ID they open side by side. The ID holds a sequence number, so
    /// one that was used again for another folder is refused. The caller still has to check `final_path`.
    pub fn open_id(&self, id: u64) -> io::Result<Dir> {
        let units: [u16; 4] = std::array::from_fn(|i| (id >> (16 * i)) as u16);
        Dir::open_named(self.handle, &units, FILE_OPEN_BY_FILE_ID)
    }

    fn open_named(root: isize, wide: &[u16], by: u32) -> io::Result<Dir> {
        let name = UnicodeString {
            length: (wide.len() * 2) as u16,
            maximum: (wide.len() * 2) as u16,
            buffer: wide.as_ptr(),
        };
        let object = ObjectAttributes {
            length: std::mem::size_of::<ObjectAttributes>() as u32,
            root,
            name: &name,
            attributes: OBJ_CASE_INSENSITIVE,
            descriptor: null(),
            qos: null(),
        };
        let mut handle: isize = 0;
        let mut io_status = IoStatusBlock { status: 0, information: 0 };
        let status = unsafe {
            NtCreateFile(
                &mut handle,
                FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
                &object,
                &mut io_status,
                null(),
                0,
                SHARE_ALL,
                FILE_OPEN,
                FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_FOR_BACKUP_INTENT | FILE_OPEN_REPARSE_POINT | by,
                null(),
                0,
            )
        };
        if status < 0 {
            return Err(status_error(status));
        }
        Ok(Dir { handle })
    }

    /// True if the opened directory is itself a symbolic link or junction.
    pub fn is_link(&self) -> io::Result<bool> {
        let mut info = AttributeTagInfo { attributes: 0, reparse_tag: 0 };
        let ok = unsafe {
            GetFileInformationByHandleEx(
                self.handle,
                FILE_ATTRIBUTE_TAG_INFO,
                (&mut info as *mut AttributeTagInfo).cast(),
                std::mem::size_of::<AttributeTagInfo>() as u32,
            )
        };
        if ok != 0 {
            return Ok(info.attributes & ATTR_REPARSE_POINT != 0 && matches!(info.reparse_tag, TAG_SYMLINK | TAG_MOUNT_POINT | TAG_APP_EXEC_LINK));
        }
        let tag_error = io::Error::last_os_error();
        // File systems without reparse points (FAT, exFAT, UDF, CDFS) may refuse the tag query. Every file
        // system answers the basic attributes query; a reparse-point attribute whose tag cannot be read is
        // treated as a link, so an unknown kind of reparse point is never followed.
        let mut basic = [0u64; 5];
        let ok = unsafe { GetFileInformationByHandleEx(self.handle, FILE_BASIC_INFO, basic.as_mut_ptr().cast(), 40) };
        if ok == 0 {
            return Err(tag_error);
        }
        let bytes = unsafe { std::slice::from_raw_parts(basic.as_ptr().cast::<u8>(), 40) };
        let attributes = u32::from_le_bytes([bytes[32], bytes[33], bytes[34], bytes[35]]);
        Ok(attributes & ATTR_REPARSE_POINT != 0)
    }

    /// File system name of the volume this directory is on, such as `NTFS`. Works for any directory, including
    /// network paths and folders mounted without a drive letter, which have no `C:\` root to ask about.
    pub fn filesystem_name(&self) -> Option<String> {
        let mut name = [0u16; 32];
        let ok = unsafe {
            GetVolumeInformationByHandleW(self.handle, std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), name.as_mut_ptr(), name.len() as u32)
        };
        if ok == 0 {
            return None;
        }
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        Some(String::from_utf16_lossy(&name[..end]))
    }

    /// The real, normalized path of this directory (no `\\?\` prefix).
    pub fn final_path(&self) -> io::Result<String> {
        let mut buffer = vec![0u16; 1024];
        loop {
            let n = unsafe { GetFinalPathNameByHandleW(self.handle, buffer.as_mut_ptr(), buffer.len() as u32, 0) } as usize;
            if n == 0 {
                return Err(io::Error::last_os_error());
            }
            if n < buffer.len() {
                let text = String::from_utf16_lossy(&buffer[..n]);
                let cleaned = if let Some(rest) = text.strip_prefix("\\\\?\\UNC\\") {
                    format!("\\\\{rest}")
                } else if let Some(rest) = text.strip_prefix("\\\\?\\") {
                    rest.to_owned()
                } else {
                    text.clone()
                };
                return Ok(cleaned);
            }
            buffer.resize(n + 1, 0);
        }
    }

    /// One directory-query call. Returns the NT status and how many bytes of `buffer` were filled.
    fn query(&self, buffer: &mut [u64], level: u8, restart: u8) -> (i32, usize) {
        let mut io_status = IoStatusBlock { status: 0, information: 0 };
        let class = LISTING_CLASSES[level as usize];
        let status = unsafe {
            NtQueryDirectoryFile(
                self.handle,
                0,
                null(),
                null(),
                &mut io_status,
                buffer.as_mut_ptr().cast(),
                BUFFER_BYTES as u32,
                class,
                0,
                null(),
                restart,
            )
        };
        (status, io_status.information)
    }

    /// Lists the directory in bulk. `f` returns false to stop early.
    pub fn list(&self, f: impl FnMut(Entry) -> bool) -> io::Result<()> {
        // One buffer per thread, used again for every folder.
        thread_local!(static BUFFER: std::cell::Cell<Vec<u64>> = const { std::cell::Cell::new(Vec::new()) });
        let mut buffer = BUFFER.take();
        buffer.resize(BUFFER_BYTES / 8, 0);
        let result = self.list_into(&mut buffer, f);
        BUFFER.set(buffer);
        result
    }

    fn list_into(&self, buffer: &mut [u64], mut f: impl FnMut(Entry) -> bool) -> io::Result<()> {
        let mut restart = 1u8;
        let mut level = LISTING_LEVEL.load(Ordering::Relaxed);
        loop {
            let (mut status, mut information) = self.query(buffer, level, restart);
            if restart == 1 && class_unsupported(status) {
                // This file system cannot return this record. Try each simpler one in turn; if none works, or one
                // fails for another reason, report the original error.
                let mut next = level + 1;
                while next <= BASIC {
                    let (next_status, next_information) = self.query(buffer, next, 1);
                    if next_status >= 0 || next_status == STATUS_NO_MORE_FILES {
                        LISTING_LEVEL.store(next, Ordering::Relaxed);
                        level = next;
                        status = next_status;
                        information = next_information;
                        break;
                    }
                    if !class_unsupported(next_status) {
                        break;
                    }
                    next += 1;
                }
            }
            restart = 0;
            if status == STATUS_NO_MORE_FILES {
                return Ok(());
            }
            if status < 0 {
                return Err(status_error(status));
            }
            let used = information.min(BUFFER_BYTES);
            if used == 0 {
                return Ok(());
            }
            let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), used) };
            if !parse(bytes, level, &mut f)? {
                return Ok(());
            }
        }
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid directory record")
}
fn u32_at(b: &[u8], at: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(b.get(at..at + 4).ok_or_else(invalid)?.try_into().map_err(|_| invalid())?))
}
fn i64_at(b: &[u8], at: usize) -> io::Result<i64> {
    Ok(i64::from_le_bytes(b.get(at..at + 8).ok_or_else(invalid)?.try_into().map_err(|_| invalid())?))
}

/// Parses one buffer of listing records. Returns Ok(false) when the callback asked to stop.
fn parse(bytes: &[u8], level: u8, f: &mut impl FnMut(Entry) -> bool) -> io::Result<bool> {
    // Extended record (FILE_ID_EXTD_DIR_INFORMATION): reparse tag at 68, 128-bit file ID at 72, name at 88.
    // ID-only record (FILE_ID_BOTH_DIR_INFORMATION): 64-bit file ID at 96, name at 104; its tag field holds the EA
    // size, which is not used here, so reparse points are recognised when their folder is opened.
    // Basic record (FILE_DIRECTORY_INFORMATION): name at 64 and no ID or tag. Without an ID, hardlinks are not
    // detected, which is correct for the file systems that need this record: they have no hardlinks.
    let name_at: usize = match level {
        EXTENDED => 88,
        ID_ONLY => 104,
        _ => 64,
    };
    let mut offset = 0usize;
    loop {
        let next = u32_at(bytes, offset)? as usize;
        let write_time = i64_at(bytes, offset + 24)?;
        let size = i64_at(bytes, offset + 40)?;
        let allocated = i64_at(bytes, offset + 48)?;
        let attrs = u32_at(bytes, offset + 56)?;
        let name_length = u32_at(bytes, offset + 60)? as usize;
        let mut short_id = [0u8; 16];
        let (reparse_tag, id) = match level {
            EXTENDED => (u32_at(bytes, offset + 68)?, bytes.get(offset + 72..offset + 88).ok_or_else(invalid)?),
            ID_ONLY => {
                short_id[..8].copy_from_slice(bytes.get(offset + 96..offset + 104).ok_or_else(invalid)?);
                (0, &short_id[..])
            }
            _ => (0, &short_id[..]),
        };
        let name_bytes = bytes.get(offset + name_at..offset + name_at + name_length).ok_or_else(invalid)?;
        if name_length % 2 != 0 {
            return Err(invalid());
        }
        let units: Vec<u16> = name_bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let name = String::from_utf16_lossy(&units);
        if name != "." && name != ".." {
            let entry = Entry {
                name,
                attrs,
                size: size.max(0) as u64,
                allocated: allocated.max(0) as u64,
                // FILETIME (100 ns since 1601) to milliseconds since 1970, truncated like Node's stat.
                modified_ms: write_time.div_euclid(10_000) - 11_644_473_600_000,
                file_id: u128::from_le_bytes(id.try_into().map_err(|_| invalid())?),
                reparse_tag: if attrs & ATTR_REPARSE_POINT != 0 { reparse_tag } else { 0 },
            };
            if !f(entry) {
                return Ok(false);
            }
        }
        if next == 0 {
            return Ok(true);
        }
        offset += next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(b: &mut [u8], at: usize, bytes: &[u8]) {
        b[at..at + bytes.len()].copy_from_slice(bytes);
    }

    /// Builds one listing record in the layout of `level` (`EXTENDED`, `ID_ONLY` or `BASIC`).
    fn record(name: &str, level: u8, size: i64, attrs: u32, tag: u32, id: u128, last: bool) -> Vec<u8> {
        let units: Vec<u8> = name.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let name_at = match level {
            EXTENDED => 88,
            ID_ONLY => 104,
            _ => 64,
        };
        let length = (name_at + units.len() + 7) & !7;
        let mut b = vec![0u8; length];
        if !last {
            put(&mut b, 0, &(length as u32).to_le_bytes());
        }
        // One millisecond after the Unix epoch, as a FILETIME (100 ns units since 1601).
        put(&mut b, 24, &(116_444_736_000_000_000i64 + 10_000).to_le_bytes());
        put(&mut b, 40, &size.to_le_bytes());
        put(&mut b, 48, &(size + 100).to_le_bytes());
        put(&mut b, 56, &attrs.to_le_bytes());
        put(&mut b, 60, &(units.len() as u32).to_le_bytes());
        match level {
            EXTENDED => {
                put(&mut b, 68, &tag.to_le_bytes());
                put(&mut b, 72, &id.to_le_bytes());
            }
            // The tag slot of this layout holds the EA size, which the parser must not mistake for a tag.
            ID_ONLY => {
                put(&mut b, 64, &tag.to_le_bytes());
                put(&mut b, 96, &(id as u64).to_le_bytes());
            }
            _ => {}
        }
        put(&mut b, name_at, &units);
        b
    }

    fn entries(bytes: &[u8], level: u8) -> Vec<Entry> {
        let mut out = Vec::new();
        assert!(parse(bytes, level, &mut |e| {
            out.push(e);
            true
        })
        .unwrap());
        out
    }

    #[test]
    fn basic_records_parse_without_ids_or_tags() {
        let mut bytes = record(".", BASIC, 0, ATTR_DIRECTORY, 0, 0, false);
        bytes.extend(record("a.txt", BASIC, 10, 0x20, 0, 0, false));
        bytes.extend(record("ünï", BASIC, 0, ATTR_DIRECTORY, 0, 0, true));
        let list = entries(&bytes, BASIC);
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a.txt", "ünï"]);
        assert_eq!((list[0].size, list[0].allocated, list[0].modified_ms), (10, 110, 1));
        assert!(list[0].file_id == 0 && list[0].reparse_tag == 0 && !list[0].is_link() && !list[0].is_dir());
        assert!(list[1].is_dir());
    }

    #[test]
    fn extended_records_keep_ids_and_link_tags() {
        let id = 0x0123_4567_89ab_cdef_0011_2233_4455_6677u128;
        let mut bytes = record("plain.bin", EXTENDED, 5, 0x20, 0, id, false);
        bytes.extend(record("link", EXTENDED, 0, ATTR_DIRECTORY | ATTR_REPARSE_POINT, TAG_MOUNT_POINT, 7, false));
        bytes.extend(record("cloud.bin", EXTENDED, 9, 0x20 | ATTR_REPARSE_POINT | 0x400000, 0x9000_001A, 8, false));
        // A sync folder such as OneDrive is a real folder that carries a cloud reparse tag.
        bytes.extend(record("OneDrive", EXTENDED, 0, ATTR_DIRECTORY | ATTR_REPARSE_POINT, 0x9000_701A, 9, false));
        bytes.extend(record("python.exe", EXTENDED, 0, 0x20 | ATTR_REPARSE_POINT, TAG_APP_EXEC_LINK, 10, true));
        let list = entries(&bytes, EXTENDED);
        assert_eq!(list[0].file_id, id);
        assert!(list[1].is_link() && list[1].is_dir());
        assert!(!list[2].is_link(), "cloud reparse points are ordinary files");
        assert!(list[2].is_cloud());
        assert!(!list[3].is_link() && list[3].is_dir(), "cloud-sync folders are ordinary folders");
        assert!(list[4].is_link(), "app execution aliases are links, as Node reports them");
    }

    #[test]
    fn id_only_records_keep_the_file_id_and_never_read_a_link_tag() {
        let mut bytes = record("a.bin", ID_ONLY, 5, 0x20, 0, 0x1234_5678_9abc_def0, false);
        // EA size 0xA000000C in the tag slot of a reparse point must not make the entry a link.
        bytes.extend(record("b", ID_ONLY, 0, ATTR_DIRECTORY | ATTR_REPARSE_POINT, TAG_SYMLINK, 42, false));
        bytes.extend(record("ünï.txt", ID_ONLY, 3, 0x20, 0, 43, true));
        let list = entries(&bytes, ID_ONLY);
        assert_eq!(list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a.bin", "b", "ünï.txt"]);
        assert_eq!((list[0].file_id, list[0].size), (0x1234_5678_9abc_def0, 5));
        assert!(!list[1].is_link() && list[1].is_dir() && list[1].file_id == 42);
        assert_eq!(list[2].file_id, 43);
    }

    /// The hand-built records above only prove the parser agrees with itself. This lists a real folder (the crate's
    /// own) in each layout and checks the simpler layouts against the extended one, which the rest of the scan relies on.
    #[test]
    fn every_listing_layout_matches_the_operating_system() {
        let dir = Dir::open(env!("CARGO_MANIFEST_DIR")).expect("open the crate folder");
        let list = |level: u8| {
            let mut buffer = vec![0u64; BUFFER_BYTES / 8];
            let (status, used) = dir.query(&mut buffer, level, 1);
            assert!(status >= 0, "level {level} listing failed with status {status:#x}");
            let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), used) };
            let mut out = Vec::new();
            parse(bytes, level, &mut |e| {
                out.push((e.name, e.size, e.attrs, e.file_id as u64));
                true
            })
            .unwrap();
            out.sort();
            out
        };
        let extended = list(EXTENDED);
        assert!(extended.iter().any(|e| e.0 == "Cargo.toml") && extended.iter().any(|e| e.0 == "src"));
        assert_eq!(list(ID_ONLY), extended, "ID-only layout must give the same names, sizes, attributes and IDs");
        let basic = list(BASIC);
        let strip = |v: &Vec<(String, u64, u32, u64)>| v.iter().map(|e| (e.0.clone(), e.1, e.2)).collect::<Vec<_>>();
        assert_eq!(strip(&basic), strip(&extended), "basic layout must give the same names, sizes and attributes");
        assert!(extended.iter().all(|e| e.3 != 0) && basic.iter().all(|e| e.3 == 0));
    }

    #[test]
    fn a_folder_opened_by_its_file_id_is_the_listed_one() {
        let dir = Dir::open(env!("CARGO_MANIFEST_DIR")).expect("open the crate folder");
        let mut id = 0;
        dir.list(|e| {
            if e.name == "src" {
                id = e.file_id as u64;
            }
            true
        })
        .unwrap();
        let src = dir.open_id(id).expect("open src by its file ID");
        assert_eq!(src.final_path().unwrap(), format!("{}\\src", dir.final_path().unwrap()));
        let mut names = Vec::new();
        src.list(|e| {
            names.push(e.name);
            true
        })
        .unwrap();
        assert!(names.iter().any(|n| n == "winfs.rs"));
        // Another sequence number is another (or a deleted) folder, and a file's ID must not open at all.
        assert!(dir.open_id(id ^ (1 << 48)).is_err());
        let mut file = 0;
        dir.list(|e| {
            if e.name == "Cargo.toml" {
                file = e.file_id as u64;
            }
            true
        })
        .unwrap();
        assert!(dir.open_id(file).is_err());
    }

    #[test]
    fn only_unsupported_class_statuses_trigger_the_basic_fallback() {
        for status in [0xC000_0003u32, 0xC000_00BB, 0xC000_000D, 0xC000_0002, 0xC000_0010] {
            assert!(class_unsupported(status as i32));
        }
        // Access denied, not found and I/O errors must be reported, not silently retried.
        for status in [0xC000_0022u32, 0xC000_000F, 0xC000_0034, 0xC000_0185] {
            assert!(!class_unsupported(status as i32));
        }
    }
}
