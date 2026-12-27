//! Volumes that are not NTFS. The engine asks for records only NTFS and ReFS give, and must fall back where they are refused.
//! These tests add a drive for a moment, so they run only when asked for (GitHub's checks do):
//!   $env:DRIVESCOPE_TEST_ISO = '1'    disc images (UDF and CDFS)
//!   $env:DRIVESCOPE_TEST_VHD = '1'    virtual disks (exFAT and FAT32), from an elevated shell
mod support;
use serde_json::json;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use support::*;

/// One added drive at a time: two at once can be given the same drive letter, and the part of Windows that writes disc
/// images cannot always start twice.
static TURN: Mutex<()> = Mutex::new(());
const FILES: &[(&str, usize)] = &[("a.txt", 1234), ("sub/b.bin", 5000), ("sub/deep/c.bin", 70000)];

fn powershell(args: &[&str]) -> String {
    let out = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass"]).args(args).output().unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}
/// Takes the image off its drive letter, also when a test fails.
struct Mounted(String);
impl Drop for Mounted {
    fn drop(&mut self) {
        let _ = Command::new("powershell").args(["-NoProfile", "-Command", &format!("Dismount-DiskImage -ImagePath '{}' | Out-Null", self.0)]).output();
    }
}
fn drive(letter: &str) -> String {
    let letter = letter.split_whitespace().last().unwrap_or_default();
    assert!(letter.len() == 1, "no drive letter: {letter}");
    format!("{letter}:\\")
}

fn disc(systems: &str) {
    if std::env::var_os("DRIVESCOPE_TEST_ISO").is_none() {
        return eprintln!("skipped: set DRIVESCOPE_TEST_ISO=1 to add a disc for a moment");
    }
    // Kept until the drive is gone again.
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let f = Folder::new(&[]);
    std::fs::create_dir(f.at("source")).unwrap();
    fill(&f.at("source"), FILES);
    let iso = f.text("volume.iso");
    powershell(&["-File", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/make-iso.ps1"), "-Source", &f.text("source"), "-Iso", &iso, "-FileSystems", systems, "-Label", "DSTEST"]);
    let _off = Mounted(iso.clone());
    let root = drive(&powershell(&["-Command", &format!("Mount-DiskImage -ImagePath '{iso}' | Out-Null; (Get-DiskImage -ImagePath '{iso}' | Get-Volume).DriveLetter")]));
    let m = scan(&root, json!({}));
    assert_eq!((&m["files"], &m["bytes"], &m["folders"], &m["skipped"]), (&json!(3), &json!(76234), &json!(3), &json!(0)));
    assert_eq!(row(&m, "results", "c.bin")["path"], format!("{root}sub\\deep\\c.bin"));
}
#[test]
fn a_udf_disc_is_read() {
    disc("4");
}
#[test]
fn a_cdfs_disc_is_read() {
    disc("3");
}

fn disk(system: &str) {
    if std::env::var_os("DRIVESCOPE_TEST_VHD").is_none() {
        return eprintln!("skipped: set DRIVESCOPE_TEST_VHD=1 in an elevated shell to add a disk for a moment");
    }
    // Kept until the drive is gone again.
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let f = Folder::new(&[]);
    let vhd = f.text("volume.vhd");
    let _off = Mounted(vhd.clone());
    let root = drive(&powershell(&["-File", concat!(env!("CARGO_MANIFEST_DIR"), "/tests/make-vhd.ps1"), "-Vhd", &vhd, "-FileSystem", system]));
    // Windows keeps a few files of its own there, so what counts is what the test adds.
    let before = scan(&root, json!({}));
    let files = [FILES, &[("ünïcode — naïve.txt", 321), ("sub/Mixed Case/Report (final) v2.docx", 4096), ("empty.dat", 0)]].concat();
    fill(Path::new(&root), &files);
    let m = scan(&root, json!({}));
    let more = |k: &str| m[k].as_u64().unwrap() - before[k].as_u64().unwrap();
    assert_eq!((more("files"), more("bytes"), more("skipped")), (6, files.iter().map(|f| f.1 as u64).sum(), 0));
    let sub = row(&m, "folderResults", &format!("{root}sub"));
    assert_eq!((&sub["size"], &sub["files"], &sub["partial"]), (&json!(79096), &json!(3), &json!(false)));
    for (name, size) in files.iter().filter(|f| f.1 > 0) {
        assert_eq!(row(&m, "results", &format!("{root}{}", name.replace('/', "\\")))["size"], *size);
    }
}
#[test]
fn an_exfat_disk_is_read() {
    disk("exfat");
}
#[test]
fn a_fat32_disk_is_read() {
    disk("fat32");
}
