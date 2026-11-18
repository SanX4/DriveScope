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

pub const ATTR_DIRECTORY: u32 = 0x10;
pub const ATTR_REPARSE_POINT: u32 = 0x400;
/// Offline, recall-on-open and recall-on-data-access: the file's content is in the cloud.
pub const ATTR_CLOUD_MASK: u32 = 0x1000 | 0x40000 | 0x400000;
const TAG_SYMLINK: u32 = 0xA000_000C;
const TAG_MOUNT_POINT: u32 = 0xA000_0003;

const FILE_LIST_DIRECTORY: u32 = 0x1;
const FILE_READ_ATTRIBUTES: u32 = 0x80;
const SYNCHRONIZE: u32 = 0x10_0000;
const SHARE_ALL: u32 = 0x7;
const FILE_OPEN: u32 = 1;
const FILE_DIRECTORY_FILE: u32 = 0x1;
const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x20;
const FILE_OPEN_FOR_BACKUP_INTENT: u32 = 0x4000;
const FILE_OPEN_REPARSE_POINT: u32 = 0x20_0000;
const OBJ_CASE_INSENSITIVE: u32 = 0x40;
const FILE_ID_EXTD_DIRECTORY_INFORMATION: u32 = 60;
const FILE_ATTRIBUTE_TAG_INFO: i32 = 9;
const STATUS_NO_MORE_FILES: i32 = 0x8000_0006u32 as i32;
const BUFFER_BYTES: usize = 256 * 1024;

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
    /// Symbolic links and junctions. Other reparse points (cloud, dedup, compression) are ordinary.
    pub fn is_link(&self) -> bool {
        self.attrs & ATTR_REPARSE_POINT != 0 && matches!(self.reparse_tag, TAG_SYMLINK | TAG_MOUNT_POINT)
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
        let wide = nt_path(path)?;
        let name = UnicodeString {
            length: (wide.len() * 2) as u16,
            maximum: (wide.len() * 2) as u16,
            buffer: wide.as_ptr(),
        };
        let object = ObjectAttributes {
            length: std::mem::size_of::<ObjectAttributes>() as u32,
            root: 0,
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
                FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_FOR_BACKUP_INTENT | FILE_OPEN_REPARSE_POINT,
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
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(info.attributes & ATTR_REPARSE_POINT != 0 && matches!(info.reparse_tag, TAG_SYMLINK | TAG_MOUNT_POINT))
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

    /// Lists the directory in bulk. `f` returns false to stop early.
    pub fn list(&self, mut f: impl FnMut(Entry) -> bool) -> io::Result<()> {
        let mut buffer = vec![0u64; BUFFER_BYTES / 8];
        let mut restart = 1u8;
        loop {
            let mut io_status = IoStatusBlock { status: 0, information: 0 };
            let status = unsafe {
                NtQueryDirectoryFile(
                    self.handle,
                    0,
                    null(),
                    null(),
                    &mut io_status,
                    buffer.as_mut_ptr().cast(),
                    BUFFER_BYTES as u32,
                    FILE_ID_EXTD_DIRECTORY_INFORMATION,
                    0,
                    null(),
                    restart,
                )
            };
            restart = 0;
            if status == STATUS_NO_MORE_FILES {
                return Ok(());
            }
            if status < 0 {
                return Err(status_error(status));
            }
            let used = io_status.information.min(BUFFER_BYTES);
            if used == 0 {
                return Ok(());
            }
            let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), used) };
            if !parse(bytes, &mut f)? {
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
fn parse(bytes: &[u8], f: &mut impl FnMut(Entry) -> bool) -> io::Result<bool> {
    const NAME_AT: usize = 88;
    let mut offset = 0usize;
    loop {
        let next = u32_at(bytes, offset)? as usize;
        let write_time = i64_at(bytes, offset + 24)?;
        let size = i64_at(bytes, offset + 40)?;
        let allocated = i64_at(bytes, offset + 48)?;
        let attrs = u32_at(bytes, offset + 56)?;
        let name_length = u32_at(bytes, offset + 60)? as usize;
        let reparse_tag = u32_at(bytes, offset + 68)?;
        let id = bytes.get(offset + 72..offset + 88).ok_or_else(invalid)?;
        let name_bytes = bytes.get(offset + NAME_AT..offset + NAME_AT + name_length).ok_or_else(invalid)?;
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
