# DriveScope

A local, read-only storage inspector for Windows. Licensed under the [Apache License 2.0](LICENSE).

## Version 1.4.0 — faster, truer scanning

Scans run in a native helper that is 10 to 12 times faster on real drives, and the results are more truthful: hardlinked files are counted once under a predictable name, online-only cloud files are counted separately and cannot be recycled, and the space the scan found is set against the space Windows reports used. You can pause and resume a scan, and see the share of space by file type. The original JavaScript scanner remains as an automatic fallback. Details are in [CHANGELOG.md](CHANGELOG.md) and under **Scan behavior** below.

## Version 1.3.1 — guided installation and file safety

A large file is now **strictly greater than 200 MB** (200 × 1,024² bytes); exactly 200 MB is excluded. Folder totals continue to include small files and the folder overview retains its independent 10 MB minimum. Folder drill-down still shows small files.

Identified hardware-driver packages from the Windows installed-package inventory appear in a separate **Drivers** tab and are excluded from **Applications**, including before a scan. Driver tools, control panels, Store apps and database connectors remain applications. Driver identification uses package names and known driver-store locations; this is not a complete PnP/Driver Store inventory. Entries without a location are counted but excluded from the selected-drive view. Driver packages cannot be recycled in this tab. Driver reports export separately. Setup and uninstall now stop if DriveScope is running and ask you to close it yourself; they never terminate the app automatically.

Every tab supports Largest first, Smallest first, Name A–Z and Name Z–A. Date sorting is offered for file views, where modification dates exist. Sort choices remain selectable during rendering and are retained independently by view.

Use **DriveScope-1.4.0-Setup.exe** for a guided, offline installation on 64-bit Windows. It installs for your Windows account, lets you choose a dedicated DriveScope folder, creates a Start menu entry, and offers an optional desktop shortcut and launch-on-finish checkbox. No Node.js installation is needed. Use Windows Installed Apps to uninstall. **DriveScope-1.4.0-Portable.exe** remains available for running without installation. Both builds share the current user’s existing DriveScope settings.

Scanning and folder exploration only list folders and read metadata; they do not read file contents, write to scanned files, move or delete files, change attributes, or attempt repairs. Queued directory paths are resolved again before traversal. Links, exclusions and out-of-scope paths are skipped. Cancellation, access failures and worker termination preserve scanned data. Logical size measurements can change if another program changes files while scanning.

DriveScope has two scan engines with the same read-only rules. The default is a small native helper (`drivescope-scan.exe`, written in Rust) that asks Windows for each folder's listing in bulk and gets names, sizes, dates, attributes and file IDs without opening any file; it opens directories only, for listing, and never opens a file for data. If the helper is missing or fails to start, DriveScope uses the original JavaScript scanner and says so ("Compatibility scanner") under the scan scope.

Cleanup remains an explicit, separately confirmed action. Before recycling, DriveScope checks that each selected file still has its recorded identity, size, modification time and allowed location. Changed, linked, protected or out-of-scope files are refused. CSV export uses exclusive creation: choose a new name if the destination already exists. Existing files are never overwritten by report export.

The installer requires an empty destination or the recognized registered installation. Application files changed after installation block an overwrite. A generated file manifest identifies package-owned files. Uninstall removes matching application files, preserves unrelated or modified files, skips linked directories, and retains application data and saved exclusions. A folder containing preserved files may remain after uninstall; a subsequent fresh install needs another empty folder. No recursive deletion of the installation directory is used.

### Release verification

- `npm test`: 88 tests (four more, which mount discs and virtual disks, are opt-in: `DRIVESCOPE_TEST_ISO=1`, and `DRIVESCOPE_TEST_VHD=1` in an elevated shell) cover hardlink counting, exact file identity, Known Folder quick scans, volume-keyed settings, pause/resume, used-versus-scanned reconciliation, the native helper's read-only source contract and JavaScript-versus-native result parity (the parity tests run only when the helper is built), threshold boundaries, driver classification/separation, sorting, scan invariants, hashes, Windows attributes, directory structure, repeated and custom scans, application measurement, exclusions, cancellation, worker termination, inaccessible/changed/disappeared files, junction replacement, cleanup checks and report collisions. Hashing is done by the test harness, never during normal scans.
- `npm run verify-ui`: real worker scans and file-preservation checks with simulated native-dialog decisions and recycle calls. Tests cover denied/cancelled cleanup, changed-file rejection, exclusive report creation, views, filters, navigation, accessibility and layouts. No user files are recycled.
- `powershell.exe -NoProfile -File build/verify-installer.ps1 -Workspace <workspace>`: actual install/reinstall/registered older-version upgrade/uninstall checks in a unique disposable directory. Checks both shortcut choices, unrelated file preservation, linked-folder rejection, application-data retention and registry cleanup. It refuses to run over an existing registered installation. Test sentinel directories remain under the workspace for inspection.

The same-version replacement was also tested against the previous actual 1.3.1 installer: installed bytes matched the corrected build, the version stayed 1.3.1, and unrelated files survived update and uninstall. `build/verify-same-version.ps1` records that disposable-install journey.

Packaging uses electron-builder’s NSIS include hooks, with a PowerShell safety helper and a manifest generated from the final packaged bytes. Installer hashes apply only to packaged application files. This helper needs the Windows PowerShell shipped with Windows. If validation fails, setup stops rather than using an unverified location. The current build is unsigned, and automatic updates are not enabled.


## Version 1.3 — explore and report

- **Folder drill-down:** In Folders, click a folder name or **Explore scan folder** to review its direct children inside DriveScope. Small files and empty folders are included. Folder totals include nested contents. Breadcrumbs return to previous folders; **All folders** returns to the overview. The folder icon and **Open in Explorer** keep Windows access available. Review scans run on demand, one at a time, with a Stop control. Each contents list retains its largest 2,000 children and labels partial/capped results.
- **Modified dates:** Files show their modification date. Choose **Older than 6/12 months**, **Oldest modified first**, or **Newest modified first**. Folder contents also support file date filters; folders without a file modification timestamp disappear while an age filter is active. These filters act on retained results, not every file on the drive.
- **Custom scans:** Expand **Scan scope & exclusions**, choose a folder on the selected drive, and run Quick or Full scan. Quick checks direct files and standard personal folders within that location; Full scans accessible descendants. **Entire drive** resets the scope. Application results for a custom scan are limited to install locations within its scope.
- **Exclusions:** Add or remove folders in scan settings. They persist per drive letter in the current Windows user’s local DriveScope settings. They apply to the next scan, and folder exploration uses that scan’s exclusions. Excluded contents do not contribute to scanned totals; ancestor sizes are partial. Existing results keep their original scope until rescanned. Junctions and paths outside the chosen drive are rejected.
- **CSV reports:** **Export view CSV** exports every retained result matching the current filters across all pages. When files are selected, **Export selected CSV** exports the selection, including selected rows hidden by filters. Choose the destination in the Windows save dialog. Reports include paths, byte sizes, UTC modification dates, size sources, partial flags, scan scope/mode/exclusions, coverage and result limits. Cancellation leaves the selection intact. Application entries sharing an install folder remain separate rows. CSV names are escaped as text for spreadsheet readers.

All scans remain local and metadata-only. Folder exploration can take time for a large directory; it does not use an incomplete largest-file list as a complete tree.


## Version 1.2 — dark interface redesign

Apple-design principles guide the revised interface: a translucent structural sidebar, clear system typography, a live capacity ring, one unified summary, and anchored results controls. Files, Folders and Applications keep their existing scan behavior.

Selection indicators and view changes use critically damped springs with a 0.34-second response. Retargeting preserves the current position and velocity; there is no input lock during motion. Springs stop scheduling frames after settling. Selected-file cleanup actions float at the bottom of the window while scrolling.

Reduced motion snaps spring targets and removes animated progress. Reduced transparency uses solid surfaces; increased contrast defines surface boundaries. The layout adapts to narrow windows and enlarged text/page zoom.

Use **Ctrl + Plus/Equals**, **Ctrl + Minus**, and **Ctrl + 0** to enlarge, reduce, and reset interface scale. Zoom ranges from 75% to 200%.

The first four proposed features are implemented in 1.3. Remaining ideas are documented in `FEATURES.md`.

## Version 1.1

Choose **Files**, **Folders**, **Applications** or **Drivers** above the results. Each view supports independent size filters, sorting and search.

- **Files** shows the largest 2,000 files of more than 200 MB. Names reveal the file in Explorer; selected files can be recycled after confirmation.
- **Folders** shows up to 2,000 large folders, including all scanned nested contents and small files. The drive root is excluded. Parent/child sizes overlap, so do not add all folder rows together. Quick scan covers only its personal-folder scope; stopped scans, inaccessible contents and skipped links produce partial totals. Click a folder name to explore its contents inside DriveScope; the folder icon opens Explorer. This view does not delete folders.
- **Applications** lists desktop and current-user Store apps whose installation location is on the selected drive. Windows installer estimates are labeled **Estimated**, absent estimates **Unknown**. A full scan replaces sizes with **Scanned folder** where accessible; inaccessible/partial folders remain labeled accordingly. Some desktop installation locations are inferred from their executable icon path and are labeled **inferred path**. These sizes represent that folder, not all app data, dependencies or caches. Multiple applications can share one folder, so their sizes may overlap. Entries without a known drive location are counted in the view note and excluded from the drive list. Portable apps without Windows registration are not inventoried.
- **Manage applications** opens Windows' installed-app settings. Use its normal uninstaller to remove an application; installation folders are not recycled through DriveScope.
- Version 1.1 introduced compact scan controls and a flat results table. Version 1.2 refines that layout and replaces its fixed-duration view transitions with interruptible springs. Windows' reduced-motion preference disables nonessential movement.

Application inventory reads uninstall registry entries and `Get-AppxPackage`. It does not invoke `Win32_Product` or run registry-supplied uninstall commands. References: [Microsoft uninstall registry fields](https://learn.microsoft.com/en-us/windows/win32/msi/uninstall-registry-key) and [Store installation locations](https://devblogs.microsoft.com/oldnewthing/20171120-00/?p=97425).

A local, dark Windows desktop app for finding large files and reviewing them in Explorer.

## Run

Double-click **DriveScope-1.4.0-Portable.exe** in the `release` folder. No installation, account or Node.js is needed for the packaged app. Windows may show a reputation prompt because this personal build is not code-signed.

Version 1.1.1 adds a custom logo to the portable executable, application executable, app window and sidebar. The original transparent PNG and multi-resolution Windows icon are in `src/assets`. Generation details are in `logo-prompt.txt`. Resource editing is enabled independently of code signing, as described in [electron-builder Windows configuration](https://www.electron.build/v26/docs/win/).

1. Choose one local or removable drive in the sidebar.
2. Choose **Quick scan** or **Full scan**, then **Scan drive**.
3. Review the large-file list, sorted by size. Click any name or folder arrow to open Explorer with that file selected. After a Full scan, **Explore scan folder** (Folders tab) and the **Map** tab open any folder at once, with no new scan; **Review every file here** gives the exact list of one folder.
4. Filter by file name, folder, type, or minimum size. Results are paginated.
5. Optionally select files and use **Move to Recycle Bin**. A native confirmation appears first, with the total size. Nothing is deleted by scanning. A result card then shows what moved, the free space and the Recycle Bin size before and after, and anything that was left in place. Empty the Recycle Bin separately in Windows to reclaim space; DriveScope has no permanent-delete or empty-the-bin button.

## Scan behavior

- **Quick:** files directly at the drive root, and Downloads, Documents, Desktop, Videos, Pictures, and Music folders at that root. On the current user's drive, also scans these folders in local user profiles, and the Known Folder locations Windows reports for the signed-in user (so redirected or localized Downloads, Documents and similar folders are included when they are on the scanned drive). Personal folders that Windows does not report may still require a full scan.
- **Full:** all accessible folders on the chosen drive. Permission-denied entries are counted and skipped. The app does not request administrator access.
- Exactly one scan can run at a time. The drive and mode are locked during scanning. **Stop scan** preserves partial results and labels them as such.
- Files **strictly larger than 200 MB** are considered large. The **largest 2,000** are retained for a bounded memory footprint. The summary counts all matching files even when the list is capped.
- Sizes use 1,024-byte units and show logical file lengths. A file with several hard-link names is counted once, at a name chosen by a fixed rule so that it does not depend on scan order or on the engine: the name in the folder whose path sorts first (ignoring case; inside one folder, the name the folder lists first). That name carries the file's bytes, folder sizes, category, file type and its row in the largest-files list. Up to one million linked files are tracked by the JavaScript scanner and four million files by the native one (the native helper then uses roughly 170 MB on a drive of a million files); past the limit extra names are counted normally and the result says so. After a whole-drive Full scan, **Where the space went** compares Windows' used space with the bytes found. File contents are never read.
- The native engine also reads Windows file attributes. It reports the space the scanned files occupy on disk (allocation size), and it recognises cloud-only placeholders such as OneDrive online-only files: those are listed with a **Cloud only** tag, counted separately, left out of the scanned totals and the on-disk figure, and cannot be selected for the Recycle Bin, because removing them would delete the cloud copy. The JavaScript compatibility scanner cannot read attributes. Inside a cloud-sync folder it takes a file that has a size but no space allocated on disk to be online-only and treats it the same way; the one visible difference is that a tiny local file kept inside its directory record (under about 700 bytes) is then also called cloud-only, which only keeps it out of the totals and out of the Recycle Bin. Sparse and compressed files can still make logical totals differ from drive usage.
- **Folder tree and map.** A Full scan also keeps its folder tree (each folder's size, file count, the bytes of its own files and whether it was read in full) and sends the part worth showing: folders of at least 1 MiB, at most 20,000 (when there are more, only folders strictly larger than the first one that did not fit, so equal sizes are never split by timing). The rest of a folder's size is shown as "Smaller folders". The Folders tab, **Explore scan folder** and the Map tab read from it; the tree has no file identities, which is why recycling is only offered in the exact **Review every file here** list and in the Files tab. The tree is built identically by both scan engines (on a real 455,000-file drive 5,151 of 5,152 folders were identical, the difference being `pagefile.sys` as described below). On the 1.06-million-file system drive the tree is 12,776 folders and 608 KB of data. Quick scans have no tree. Sizes in the tree are as scanned: after files go to the Recycle Bin the figures are marked partial and a new scan refreshes them.
- Junctions, symbolic links and Windows app-execution aliases (the `WindowsApps` shortcuts) are skipped by both scanners. Network drives are not listed. Windows lists cloud-sync folders such as OneDrive and Phone Link as links, although they are ordinary folders; both scanners read them and tell links from ordinary folders by asking for the entry's real type. Where the two scanners still differ on a real PC: packaged apps (Microsoft Store and MSIX) get virtual `Packages\…\LocalCache` folders in which Windows shows the same file under a second path. Both paths report the same file ID and a link count of 1, so the fast scanner, which compares file IDs, counts the file once, while the compatibility scanner, which only compares the names of files that report more than one link (to keep its memory flat), counts it under both paths. On one Windows 11 profile that was 376 files and 80 MB of 61.7 GB (0.13 %). A second difference is system files that Windows refuses to stat, such as `pagefile.sys` (21 GB on one test drive): the fast scanner reads their size from the folder listing and counts them, while the compatibility scanner cannot read them and reports them as skipped. With those exceptions, a scan of the whole profile (547,000 files, 8,958 of them online-only) gave identical file, folder, skipped and link counts in both scanners, and folder sizes, categories and file types that differed only by those 80 MB and by files that changed while the scans ran.
- A background worker, bounded metadata requests, a bounded heap, throttled progress events and paginated rendering keep the interface responsive. Actual scan speed depends on storage type, number of files and permissions; full scans are directory scans, not NTFS MFT scans. On a generated warm-cache tree of 300,000 files in 30,000 folders on an SSD, the native engine took 1.2 s against 10.5 s for the JavaScript scanner (about 8.5 times faster); `node build/bench-scan.js` repeats the comparison (it also reports peak memory), and cold scans of a real drive are slower for both. On real SSD drives the native engine was 8 to 12 times faster: a 1.06-million-file system drive took 13.5 to 20 s the first time and 6 to 8 s on repeats against 166 s, and a 547,000-file data drive took 4.4 s the first time and 2.1 s on repeats against 27 to 37 s. A first scan reads folder listings from disk and a repeat finds many of them in the Windows cache; a fully cold run (right after boot, or with the cache flushed) could not be forced without administrator rights, so the first-time figures are only partly cold. No hard disk or remote network share has been measured (a network path was tested through this computer's own administrative share, which goes through the same network client).
- Some files can be inspected but never recycled through this app: Windows, Program Files, ProgramData, AppData, the Recycle Bin, System Volume Information, `Windows.old` and the other upgrade and recovery folders, files directly at the drive root, anything inside a `.git`, `.ssh`, `.gnupg`, `.aws`, `.azure` or `.kube` folder, secrets-looking files (`.env`, SSH keys, `*.kdbx`, `*.pfx`, `*.p12`), cloud-only files, and files that have more than one hardlink name. They show a tag and a disabled checkbox. The same rules are applied again, from the file's current state, when you confirm. Changed files must be rescanned before cleanup.
- **How the Recycle Bin is used.** Cleanup calls the Windows shell's recycle operation through Electron's `shell.trashItem`. By Electron's source, an item Windows cannot recycle (the bin is turned off for that drive, or is too small for the file) makes the call fail rather than delete the file; DriveScope reports that, checks that the file is still there, and compares the Recycle Bin's size and item count (read with the Windows `SHQueryRecycleBinW` call) before and after. That failure path was read from the source, not tested with the bin turned off, because that needs a Windows setting changed. The real path was tested on this PC: a throw-away file moved, and the bin's count and size rose by exactly that file.
- **Cleanup log.** Each cleanup appends to `cleanup-journal.jsonl` in the app-data folder (time, path, size, outcome per file). It stays on this PC and is rotated at 5 MB.
- No file uploads, telemetry, automatic cleanup or saved scan history. The only record DriveScope keeps of what you did is the cleanup log above.

## Develop

Requires Node.js and npm. Building the native helper also requires Rust with the MSVC build tools (Visual Studio Build Tools, "Desktop development with C++").

```powershell
npm ci
cargo build --release --locked --manifest-path native/drivescope-scan/Cargo.toml
npm start
npm test
npm run verify-ui
npm run build
```

Without a built helper the app and `npm test` still work: the app uses the JavaScript scanner and the parity tests are skipped. `npm run build` builds the helper first, checks that it answers its version handshake and packages it as `resources/native/drivescope-scan.exe`, so the installer's file manifest covers it. If the MSVC linker is not installed, set `DRIVESCOPE_CARGO_TOOLCHAIN` (for example `stable-x86_64-pc-windows-gnu`) for a local-only build; release builds should use MSVC.

`npm test` checks hard-link counting, exact file identity, Known Folder quick scans, volume-keyed settings, pause and resume (including through the real worker thread), the reconciliation math, traversal, thresholds, totals, largest-file retention, quick/full/custom scope, exclusions, date filters, CSV escaping, junction handling and cancellation. `npm run verify-ui` discovers real drives and uses disposable local fixtures to check filters, selections, mode changes, busy-state locking, IPC restrictions, focus and narrow layout. Native folder picker and save-dialog choices are simulated; worker traversal, preference persistence and CSV file writes are real. It does not recycle user files or launch Explorer. Native dialogs follow [Electron’s dialog API](https://www.electronjs.org/docs/latest/api/dialog).

Electron's isolated renderer calls a small preload API; filesystem and Explorer operations live in the main process. See [Electron shell API](https://www.electronjs.org/docs/latest/api/shell) and [Electron security guidance](https://www.electronjs.org/docs/latest/tutorial/security/).

## License

DriveScope is licensed under the [Apache License, Version 2.0](LICENSE). See [NOTICE](NOTICE) for third-party components, which keep their own licences. Contributions are accepted under the same licence.
