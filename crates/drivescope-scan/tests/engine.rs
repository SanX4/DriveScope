//! The engine on real folders, compared with a plain walk of them.
mod support;
use drivescope_scan::engine::{Controls, Request};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::*;

const FILES: &[(&str, usize)] = &[("root.bin", 100), ("Downloads/movie.mp4", 300), ("Downloads/nested/archive.zip", 200), ("hidden/large.bin", 900), ("Documents/tiny.txt", 1), ("Documents/Photo.PNG", 40), ("Pictures/a.jpg", 7), ("noext", 3), (".dotfile", 2), ("empty/placeholder.txt", 0)];

#[test]
fn a_full_scan_agrees_with_a_plain_walk() {
    let f = Folder::new(FILES);
    let m = scan(&f.text(""), json!({}));
    assert_eq!(facts(&m), walk(&f.text(""), &[]));
    assert_eq!((m["skipped"].as_u64(), m["cancelled"].as_bool()), (Some(0), Some(false)));
    assert_eq!(m["categories"], json!({"Video": 300, "Archives": 200, "Images": 47, "Other": 1006}));
    let sizes: Vec<_> = m["results"].as_array().unwrap().iter().map(|r| r["size"].as_u64().unwrap()).collect();
    assert!(sizes.is_sorted_by(|a, b| a >= b), "largest first");
}

#[test]
fn a_quick_scan_reads_the_top_and_the_personal_folders() {
    let f = Folder::new(FILES);
    let m = scan(&f.text(""), json!({"mode": "quick"}));
    assert_eq!((m["files"].as_u64(), m["bytes"].as_u64()), (Some(8), Some(653)), "all but `hidden` and `empty`");
    let m = scan(&f.text(""), json!({"mode": "quick", "quickRoots": [f.text("hidden"), f.text("Documents"), f.text("Downloads/nested")]}));
    assert_eq!((m["files"].as_u64(), m["bytes"].as_u64()), (Some(9), Some(1553)), "a folder named twice is read once");
}

#[test]
fn only_files_over_the_limit_are_listed_as_large() {
    let f = Folder::new(&[]);
    let limit = 200 << 20;
    for (name, size) in [("below", limit - 1), ("exact", limit), ("above", limit + 1)] {
        f.sparse(name, size);
    }
    let m = scan(&f.text(""), json!({"minSize": limit + 1}));
    assert_eq!(m["results"].as_array().unwrap().len(), 1);
    assert_eq!((&m["results"][0]["name"], &m["largeCount"], &m["largeBytes"]), (&json!("above"), &json!(1), &json!(limit + 1)));
}

#[test]
fn junctions_and_excluded_folders_are_left_out() {
    let f = Folder::new(FILES);
    f.junction("Downloads/junction", "hidden");
    let m = scan(&f.text(""), json!({}));
    assert_eq!(facts(&m), walk(&f.text(""), &[]));
    assert_eq!(m["links"], 1);
    assert_eq!(row(&m, "folderResults", "Downloads")["partial"], true);
    let without = [f.text("hidden"), f.text("Documents")];
    let m = scan(&f.text(""), json!({"exclusions": without}));
    assert_eq!(facts(&m), walk(&f.text(""), &without));
    assert_eq!(m["excluded"], 2);
}

#[test]
fn a_file_with_several_names_is_counted_once() {
    let f = Folder::new(&[("a/movie.mp4", 1000), ("a/other.txt", 10)]);
    f.hardlink("a/movie.mp4", "a/copy.mp4");
    f.hardlink("a/movie.mp4", "b/again.mp4");
    let m = scan(&f.text(""), json!({}));
    assert_eq!((&m["files"], &m["bytes"], &m["hardlinks"], &m["hardlinkBytes"]), (&json!(4), &json!(1010), &json!(2), &json!(2000)));
    let sizes = facts(&m).sizes;
    assert_eq!(sizes.keys().collect::<Vec<_>>(), [&f.text("a")], "the folder whose path sorts first has the bytes");
}

/// Which name a scan meets first depends on its threads, so the same tree is read many times and held to the rule itself.
#[test]
fn the_name_that_counts_does_not_depend_on_the_order() {
    let folders: Vec<String> = (0..24usize).map(|i| format!("d{}{i}/inner{}", (b'a' + ((i * 7) % 26) as u8) as char, i % 3)).collect();
    let ends = [".mp4", ".zip", ".jpg", ".dat", ".mp3"];
    let f = Folder::new(&[]);
    for i in 0..90usize {
        let picks: Vec<&String> = (0..3).map(|k| &folders[(i * 5 + k * 7 + 3) % folders.len()]).collect();
        let name = |k: usize| format!("{}/f{i}{}", picks[k], ends[(i + k) % 5]);
        fill(&f.0, &[(&name(0), 100 + i)]);
        f.hardlink(&name(0), &name(1));
        f.hardlink(&name(0), &name(2));
    }
    let want = walk(&f.text(""), &[]);
    assert_eq!((want.files, want.hardlinks), (270, 180));
    for run in 0..8 {
        assert_eq!(facts(&scan(&f.text(""), json!({"threads": if run % 2 == 0 { 2 } else { 16 }}))), want, "run {run}");
    }
}

/// The share Windows makes of every drive (\\localhost\C$) goes through the network, not the local file system.
#[test]
fn a_network_path_is_read_like_a_local_one() {
    let f = Folder::new(&[("a/movie.mp4", 1000), ("a/other.txt", 10), ("Docs/note.txt", 5)]);
    f.hardlink("a/movie.mp4", "a/copy.mp4");
    f.hardlink("a/movie.mp4", "b/again.mp4");
    let local = f.text("");
    let share = format!(r"\\localhost\{}${}", &local[..1], &local[2..]);
    if fs::read_dir(&share).is_err() {
        return eprintln!("skipped: this computer does not share its drives");
    }
    let m = scan(&share, json!({}));
    assert_eq!((&m["files"], &m["bytes"], &m["hardlinks"]), (&json!(5), &json!(1015), &json!(2)));
}

// ---------- the folder tree ----------
/// Path: size, files, own bytes, partial.
fn tree(m: &Value, root: &str) -> BTreeMap<String, (u64, u64, u64, bool)> {
    let rows = m["tree"]["nodes"].as_array().expect("a tree was sent");
    let mut paths: Vec<String> = vec![];
    let mut out = BTreeMap::new();
    for (i, r) in rows.iter().enumerate() {
        let path = match r[0].as_i64().unwrap() {
            -1 => r[1].as_str().unwrap().to_owned(),
            above => format!("{}\\{}", paths[above as usize], r[1].as_str().unwrap()),
        };
        assert_eq!(i == 0, path == root, "only row 0 is the folder scanned, and a parent comes before its children");
        out.insert(path.strip_prefix(root).unwrap().trim_start_matches('\\').replace('\\', "/"), (r[2].as_u64().unwrap(), r[3].as_u64().unwrap(), r[4].as_u64().unwrap(), r[5] == 1));
        paths.push(path);
    }
    out
}

#[test]
fn the_tree_adds_up_with_links_and_exclusions() {
    let f = Folder::new(&[FILES, &[("m/sub/deeper/leaf.bin", 64), ("a/b/c/data.pak", 5000)]].concat());
    f.hardlink("a/b/c/data.pak", "z/data-link.pak");
    f.hardlink("a/b/c/data.pak", "Pictures/links/again.pak");
    f.junction("Downloads/junction", "hidden");
    let without = [f.text("Documents")];
    let m = scan(&f.text(""), json!({"tree": true, "treeMinSize": 0, "exclusions": without}));
    let (t, want) = (tree(&m, &f.text("")), walk(&f.text(""), &without));
    assert_eq!((t[""].0, t[""].1, t[""].3), (want.bytes, want.files, true), "an excluded folder makes those above it partial");
    for (path, node) in &t {
        let below: u64 = t.iter().filter(|(p, _)| p.rsplit_once('/').map_or("", |(above, _)| above) == path && !p.is_empty()).map(|(_, n)| n.0).sum();
        assert_eq!(node.0, node.2 + below, "{path}: its own files and the folders in it");
        if !path.is_empty() {
            assert_eq!(want.sizes.get(&f.text(path)).map_or(0, |s| s.0), node.0, "{path}");
        }
    }
    assert_eq!((t["a/b/c"].2, t["z"].0, t["Pictures/links"].0), (5000, 0, 0));
    assert!(!t.contains_key("Documents") && t.contains_key("m/sub/deeper"));
}

#[test]
fn small_folders_stay_out_of_the_tree_and_their_bytes_in_the_parent() {
    let f = Folder::new(&[]);
    let mib = 1 << 20;
    for (name, size) in [("big/inner/data.bin", 3 * mib), ("big/small/x.bin", 100), ("big/own.bin", 2 * mib), ("tiny/a.bin", 10), ("exactly/f.bin", mib), ("almost/f.bin", mib - 1)] {
        f.sparse(name, size);
    }
    let m = scan(&f.text(""), json!({"tree": true}));
    let t = tree(&m, &f.text(""));
    assert_eq!(t.keys().collect::<Vec<_>>(), ["", "big", "big/inner", "exactly"]);
    assert_eq!((t["big"].0, t["big"].2, m["tree"]["minSize"].as_u64()), (5 * mib + 100, 2 * mib, Some(mib)));
}

#[test]
fn a_full_tree_never_chooses_between_equal_sizes() {
    let f = Folder::new(&[("p/q/a.bin", 40), ("p/q/b/c.bin", 40), ("p/d.bin", 30), ("e/x.bin", 25), ("f/x.bin", 25), ("g/x.bin", 25), ("h/x.bin", 5)]);
    let kept = |cap: usize| tree(&scan(&f.text(""), json!({"tree": true, "treeMinSize": 0, "treeCap": cap})), &f.text("")).into_keys().collect::<Vec<_>>();
    for cap in [2, 3, 4, 5, 9] {
        assert!(kept(cap).len() <= cap, "{cap}");
    }
    // p 110, q 80, b 40, e, f and g 25: with room for more than four, the three equal ones do not all fit.
    assert_eq!(kept(4), ["", "p", "p/q", "p/q/b"]);
    assert_eq!(kept(5), kept(4));
}

#[test]
fn a_tree_comes_only_with_a_full_scan_that_asked_for_it() {
    let f = Folder::new(FILES);
    assert!(scan(&f.text(""), json!({"mode": "quick", "tree": true})).get("tree").is_none());
    assert!(scan(&f.text(""), json!({})).get("tree").is_none());
}

// ---------- one folder, and applications ----------
#[test]
fn a_look_into_a_folder_lists_what_is_directly_in_it() {
    let f = Folder::new(&[FILES, &[("m/big.bin", 500)]].concat());
    f.hardlink("m/big.bin", "a/same.bin");
    let m = scan(&f.text(""), json!({"browse": true, "minSize": 0}));
    let children: BTreeMap<_, _> = m["children"].as_array().unwrap().iter().map(|c| (c["name"].as_str().unwrap(), (c["itemType"].as_str().unwrap(), c["size"].as_u64().unwrap()))).collect();
    let folder = |n| ("folder", n);
    let file = |n| ("file", n);
    assert_eq!(children, BTreeMap::from([("Downloads", folder(500)), ("Documents", folder(41)), ("Pictures", folder(7)), ("hidden", folder(900)), ("empty", folder(0)), ("a", folder(500)), ("m", folder(0)), ("root.bin", file(100)), ("noext", file(3)), (".dotfile", file(2))]));
    assert_eq!(m["childCount"], 10);
}

#[test]
fn the_folder_of_an_application_is_measured() {
    let f = Folder::new(FILES);
    let m = scan(&f.text(""), json!({"appPaths": [f.text("Downloads"), f.text("absent")]}));
    let measured = m["measured"].as_array().unwrap();
    assert_eq!(measured.len(), 1);
    assert_eq!((&measured[0]["size"], &measured[0]["files"], &measured[0]["partial"]), (&json!(500), &json!(2), &json!(false)));
}

// ---------- names, places and edges ----------
#[test]
fn names_in_any_language_and_long_paths_are_kept() {
    let long: String = (0..12).map(|i| format!("segment-number-{i:02}-with-a-fairly-long-name/")).collect();
    let f = Folder::new(&[("Ünïcödé/файл-数据.bin", 321)]);
    let deep = Path::new(&format!(r"\\?\{}", f.text(""))).join(long.trim_end_matches('/').replace('/', "\\"));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("deep.bin"), [0; 77]).unwrap();
    let m = scan(&f.text(""), json!({}));
    assert_eq!(row(&m, "results", "файл-数据.bin")["path"], f.text("Ünïcödé/файл-数据.bin"));
    assert!(row(&m, "results", "deep.bin")["path"].as_str().unwrap().len() > 300);
    assert_eq!((&m["bytes"], &m["skipped"]), (&json!(398), &json!(0)));
    fs::remove_dir_all(format!(r"\\?\{}", f.text(""))).unwrap();
}

#[test]
fn a_missing_folder_is_counted_as_not_read() {
    let f = Folder::new(&[]);
    let m = scan(&f.text("missing"), json!({}));
    assert_eq!((&m["skipped"], &m["files"]), (&json!(1), &json!(0)));
    assert!(Request::from_json(&json!({"root": "C:\\", "mode": "other"})).is_err());
}

/// Any file can carry the mark of a file that is only online.
#[test]
fn files_kept_only_online_are_counted_apart() {
    let f = Folder::new(&[("local.bin", 400), ("online-only.bin", 3000), ("Docs/also-cloud.bin", 500), ("Docs/local2.bin", 50)]);
    for name in ["online-only.bin", "Docs/also-cloud.bin"] {
        assert!(std::process::Command::new("attrib").arg("+O").arg(f.at(name)).status().unwrap().success());
        assert!(fs::metadata(f.at(name)).unwrap().file_attributes() & 0x1000 != 0);
    }
    let m = scan(&f.text(""), json!({}));
    assert_eq!((&m["files"], &m["cloudFiles"], &m["cloudBytes"], &m["bytes"]), (&json!(4), &json!(2), &json!(3500), &json!(450)));
    assert_eq!((&row(&m, "results", "online-only.bin")["cloud"], &row(&m, "results", "also-cloud.bin")["cloud"]), (&json!(true), &json!(true)));
    assert_ne!(row(&m, "results", "local.bin")["cloud"], true);
    assert_eq!(row(&m, "folderResults", "Docs")["size"], 50);
}

// ---------- stop, pause, and leaving everything as it was ----------
fn many() -> Folder {
    let names: Vec<String> = (0..300).map(|i| format!("d{}/sub{}/f{i}.bin", i % 30, i % 7)).collect();
    Folder::new(&names.iter().map(|n| (n.as_str(), 10)).collect::<Vec<_>>())
}
#[test]
fn a_stopped_scan_says_that_it_is_not_whole() {
    let f = many();
    let controls = Arc::new(Controls::default());
    controls.cancelled.store(true, Relaxed);
    let m = scan_with(&f.text(""), json!({"tree": true, "treeMinSize": 0}), controls, |_, _| {});
    assert_eq!(m["cancelled"], true);
    assert!(m["files"].as_u64().unwrap() < 300);
    assert!(tree(&m, &f.text(""))[""].3, "its tree is well formed and marked partial");
}
#[test]
fn a_paused_scan_stands_still_and_then_finishes() {
    let f = many();
    let controls = Arc::new(Controls::default());
    controls.paused.store(true, Relaxed);
    let (its, began) = (controls.clone(), Instant::now());
    let resume = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1200));
        its.paused.store(false, Relaxed);
    });
    let mut held = vec![];
    let m = scan_with(&f.text(""), json!({"threads": 1}), controls, |m, _| {
        if m["paused"] == true {
            held.push(m["files"].as_u64().unwrap());
        }
    });
    resume.join().unwrap();
    assert!(began.elapsed() >= Duration::from_millis(1200));
    assert!(held.windows(2).all(|w| w[0] == w[1]), "nothing is read while paused");
    assert_eq!((&m["files"], &m["cancelled"]), (&json!(300), &json!(false)));
}
#[test]
fn a_scan_changes_nothing() {
    fn state(dir: &Path, out: &mut Vec<String>) {
        let mut all: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap()).collect();
        all.sort_by_key(|e| e.path());
        for e in all {
            // Through a handle: the times in a folder's listing are brought up to date late.
            let m = fs::symlink_metadata(e.path()).unwrap();
            let inside = if m.is_file() { fs::read(e.path()).unwrap() } else { vec![] };
            out.push(format!("{:?} {} {} {} {inside:?}", e.path(), m.file_attributes(), m.last_write_time(), m.creation_time()));
            if m.is_dir() && m.file_attributes() & 0x400 == 0 {
                state(&e.path(), out);
            }
        }
    }
    let f = Folder::new(FILES);
    f.junction("Downloads/junction", "hidden");
    let (mut before, mut after) = (vec![], vec![]);
    state(&f.0, &mut before);
    for more in [json!({"mode": "quick"}), json!({"tree": true}), json!({"browse": true, "minSize": 0}), json!({"exclusions": [f.text("hidden")]})] {
        scan(&f.text(""), more);
    }
    state(&f.0, &mut after);
    for (was, is) in before.iter().zip(&after) {
        assert_eq!(was, is);
    }
    assert_eq!(before.len(), after.len());
}
