//! The promise that scanning only lists folders, checked in the engine's own source.
const SOURCES: [(&str, &str); 3] = [("lib.rs", include_str!("../src/lib.rs")), ("engine.rs", include_str!("../src/engine.rs")), ("winfs.rs", include_str!("../src/winfs.rs"))];

/// The code without comments and tests.
fn code(name: &str) -> String {
    let text = SOURCES.iter().find(|(n, _)| *n == name).unwrap().1.replace("\r\n", "\n");
    let text = text.split("#[cfg(test)]").next().unwrap();
    text.lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_source_file_is_checked() {
    let mut files: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    files.sort();
    assert_eq!(files, ["engine.rs", "lib.rs", "winfs.rs"]);
}

#[test]
fn nothing_opens_writes_moves_or_sends_a_file() {
    let never = [
        "CreateFileW", "CreateFileA", "NtOpenFile", "WriteFile", "ReadFile", "DeleteFile", "RemoveDirectory", "MoveFile", "CopyFile", "CreateHardLink", "CreateSymbolicLink", "SetFileInformationByHandle",
        "SetFileAttributes", "SetEndOfFile", "NtSetInformationFile", "DeviceIoControl", "FSCTL_", "FILE_GENERIC_WRITE", "FILE_WRITE_DATA", "FILE_APPEND_DATA", "GENERIC_WRITE", "GENERIC_READ",
        "DELETE_ACCESS", "std::fs", "File::create", "File::open", "OpenOptions", "remove_file", "remove_dir", "create_dir", "fs::write", "fs::rename", "fs::copy", "std::net", "TcpStream", "UdpSocket",
        "std::process", "WinHttp",
    ];
    for (name, _) in SOURCES {
        for word in never {
            assert!(!code(name).contains(word), "{name} must not use {word}");
        }
    }
}

#[test]
fn only_winfs_talks_to_windows_and_only_these_functions() {
    for name in ["engine.rs", "lib.rs"] {
        for word in ["unsafe", "extern \"system\"", "#[link"] {
            assert!(!code(name).contains(word), "{name} must not contain {word}");
        }
    }
    let winfs = code("winfs.rs");
    let mut found: Vec<&str> = winfs.lines().filter_map(|l| l.trim_start().strip_prefix("fn ")?.split('(').next()).filter(|n| ["Nt", "Rtl", "Close", "Get"].iter().any(|s| n.starts_with(s))).collect();
    found.sort();
    assert_eq!(found, ["CloseHandle", "GetFileInformationByHandleEx", "GetFinalPathNameByHandleW", "GetVolumeInformationByHandleW", "GetVolumeInformationW", "NtCreateFile", "NtQueryDirectoryFile", "RtlNtStatusToDosError"]);
}

#[test]
fn the_one_open_call_takes_existing_folders_only() {
    let c = code("winfs.rs");
    assert_eq!(c.matches("NtCreateFile(").count(), 2, "one declaration and one call");
    assert!(c.contains("FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE,"));
    let call = &c[c.find("SHARE_ALL,").unwrap()..];
    assert!(call.chars().take(400).collect::<String>().contains("FILE_DIRECTORY_FILE"), "Windows itself must refuse anything but a folder");
    assert!(c.contains("FILE_OPEN_REPARSE_POINT"), "links are opened as links, never followed");
    assert!(c.contains("const FILE_OPEN: u32 = 1;"), "existing folders only");
    for word in ["FILE_CREATE", "FILE_OVERWRITE", "FILE_SUPERSEDE", "FILE_OPEN_IF"] {
        assert!(!c.contains(word), "{word}");
    }
}

#[test]
fn a_folder_opened_by_its_number_is_checked_before_it_is_read() {
    let c = code("engine.rs");
    assert!(c.contains("sh.open_id(node).filter(|dir| is_linked(dir) == Some(false))"));
    // The third use reads a folder that passed this check during the scan, to name a file's first copy.
    assert_eq!(c.matches(".open_id(").count(), 3, "the wrapper, the scan and the pass over files with several names");
}
