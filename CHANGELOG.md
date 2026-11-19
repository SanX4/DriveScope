# Changelog

User-facing notes. The application version stays at 1.3.1 until the owner decides on a release number.

## [Unreleased]

### Faster scanning

- **Native scan helper.** Scans now run in a small Rust helper (`drivescope-scan.exe`) that reads each
  folder's listing in bulk and never opens a file; on a 300,000-file test tree it was about 8.5 times
  faster than the JavaScript scanner. It has the same read-only rules, scope and exclusion handling,
  and a source-level test fails the build if it ever gains a write, delete, rename or file-open call.
- **Automatic fallback.** If the helper is missing or cannot start, the original JavaScript scanner
  runs and the scan scope note says "Compatibility scanner".
- **Other file systems.** The helper falls back to the basic directory listing on volumes that refuse
  the extended one (tested on mounted UDF and CDFS discs; exFAT, FAT32 and network paths use the same
  fallback but have not been tested). Hardlink detection needs file IDs, so it runs on NTFS and ReFS only.
- **Cloud-only files.** With the native engine, OneDrive-style online-only files are shown with a
  **Cloud only** tag, counted separately, left out of scanned totals, and cannot be selected for the
  Recycle Bin (removing one would delete the cloud copy). The compatibility scanner cannot tell, and
  says so.
- **Size on disk.** The native engine reports the space scanned files occupy on disk, shown in
  **Where the space went**.

### Truer scan results

- **Hardlinks are counted once, under a predictable name.** A file with several names (common in
  Windows system folders) is counted once in scanned totals, folder sizes, categories and file types,
  at the name in the folder whose path sorts first, so the result no longer depends on scan order and
  both scanners agree. Files with more than one name show a "N links" tag, and the CSV has a
  **Hardlink names** column. Recycling one name of a hardlinked file does not free its space. On a real
  Windows 11 PC the two scanners gave identical totals, largest files, folder sizes, categories and
  file types for `WinSxS`, `System32`, `assembly` and the packaged-app folders. The native helper now
  keeps every folder it has seen until the scan ends, so its peak memory on a drive of a million files
  rose from about 55 MB to about 170 MB (scan time did not change).
- **Both scanners now treat app-execution aliases as links.** The `WindowsApps` shortcuts (for example
  `python.exe`) carry a reparse tag that Node reports as a symbolic link; the fast scanner used to
  count them as tiny files, so file and link counts differed between the engines.
- **Known difference, now documented.** The compatibility scanner skips cloud-sync folders (OneDrive,
  Phone Link) because Windows lists them as links and it cannot read file attributes; reading them
  would add the full size of every online-only file to the totals. The fast scanner reads them and
  counts online-only files separately. Comparing the two engines on a real Windows 11 profile, this
  accounted for about 9,000 files. The only other difference (about 80 MB of 45 GB in one AppData
  folder) is in the virtual `Packages\…\LocalCache` folders of packaged apps, where Windows shows the
  same file under two paths and the engines do not collapse every such pair identically. That cause is
  not fully pinned down.
- **Exact file identity.** File identities are read as exact 64-bit values and kept as text, so the
  changed-file check before recycling cannot be fooled by rounding on large Windows file indexes.
- **Quick scan follows Windows Known Folders.** Downloads, Documents, Desktop, Videos, Pictures and
  Music are resolved through Windows, so redirected or localized folders are included. A folder
  nested inside another scanned folder is never counted twice.
- **Exclusions follow the volume, not the drive letter.** A removable drive that is assigned a
  different letter keeps its own exclusions and never inherits another drive's. Existing settings
  are still read and are moved to the volume key the next time they are saved.

### New in the interface

- **Pause and Resume** a scan. Time spent paused is not counted as scan time. Stop still keeps
  partial results.
- **Where the space went.** After a whole-drive Full scan, the drive's used space from Windows is
  set against the bytes the scan found, with the plain-language reasons they can differ.
- **File types.** Share of scanned bytes by file extension across every scanned file, not only large
  files.
- Progress updates between full refreshes are lighter, so the result lists no longer redraw as
  often during a scan.

### Project

- Continuous integration builds the helper and runs the unit tests, including tests that run the
  same folders through both engines and compare the results. Also `SECURITY.md` and this changelog.
- `npm run build` builds the helper first and ships it inside the installer, where the installer's
  ownership manifest covers it.
