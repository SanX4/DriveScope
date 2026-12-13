# Architecture: how DriveScope works

Detailed behaviour, limits and developer notes. For installing the app see the [README](../README.md), and for using it see [USAGE.md](USAGE.md). For what changed in each release, see the [changelog](../CHANGELOG.md).

- [Scanning](#scanning)
- [How sizes are counted](#how-sizes-are-counted)
- [Results and views](#results-and-views)
- [Folder tree and maps](#folder-tree-and-maps)
- [Space Explainer](#space-explainer)
- [Scan history](#scan-history)
- [Cleanup](#cleanup)
- [Applications and drivers](#applications-and-drivers)
- [CSV reports](#csv-reports)
- [Interface and accessibility](#interface-and-accessibility)
- [Installer](#installer)
- [Development and tests](#development-and-tests)

## Scanning

- Scanning and folder exploration only list folders and read metadata. They do not read file contents, write to scanned files, move or delete files, change attributes or attempt repairs. Queued folder paths are resolved again before they are read. Links, exclusions and paths outside the scope are skipped. Cancellation, access failures and a stopped worker keep the data already scanned. Logical sizes can change if another program changes files during a scan.
- **Quick:** files directly at the drive root, and the Downloads, Documents, Desktop, Videos, Pictures and Music folders at that root. On the current user's drive it also scans these folders in local user profiles, and the Known Folder locations Windows reports for the signed-in user, so redirected or localized folders are included when they are on the scanned drive. Personal folders that Windows does not report may need a Full scan.
- **Full:** all accessible folders on the chosen drive. Permission-denied entries are counted and skipped. The app does not request administrator access.
- Only one scan runs at a time. The drive and mode are locked while it runs. **Stop scan** keeps partial results and labels them as partial.
- **Custom folder:** under **Scan scope & exclusions**, choose a folder on the selected drive and run a Quick or Full scan. Quick checks its direct files and the standard personal folders inside it. Full scans everything accessible below it. **Entire drive** resets the scope. Application results for a custom scan are limited to install locations inside it.
- **Exclusions** are saved in the current Windows user's local DriveScope settings, per volume and not per drive letter. A volume is identified by its serial number, so a removable drive that gets another letter keeps its own exclusions and never takes another drive's. A drive that reports no serial number is keyed by its letter. Entries saved under a drive letter by earlier versions are still read, and move to the volume key the next time exclusions are saved. Changes apply to the next scan, and folder exploration uses that scan's exclusions. Excluded contents do not count towards scanned totals, so the sizes of their parent folders are partial. Existing results keep their original scope until you rescan. Junctions and paths outside the chosen drive are rejected.
- Network drives are not listed.

### Two scan engines

Both engines follow the same read-only rules. The default is a small native helper (`drivescope-scan.exe`, written in Rust) that asks Windows for each folder's listing in bulk and gets names, sizes, dates, attributes and file IDs without opening any file. It opens folders only, to list them, and never opens a file for its data. If the helper is missing or fails to start, DriveScope uses the original JavaScript scanner and shows "Compatibility scanner" under the scan scope.

Junctions, symbolic links and Windows app-execution aliases (the `WindowsApps` shortcuts) are skipped by both. Windows lists cloud-sync folders such as OneDrive and Phone Link as links, although they are ordinary folders. Both scanners read them, and tell links from ordinary folders by asking for each entry's real type.

The two can still differ on a real PC:

- Packaged apps (Microsoft Store and MSIX) get virtual `Packages\…\LocalCache` folders in which Windows shows the same file under a second path. Both paths report the same file ID and a link count of 1. The fast scanner compares file IDs, so it counts the file once. The compatibility scanner only compares the names of files that report more than one link (to keep its memory use flat), so it counts the file under both paths. On one Windows 11 profile that was 376 files and 80 MB of 61.7 GB (0.13%).
- The fast scanner reads the size of system files that Windows refuses to stat, such as `pagefile.sys` (21 GB on one test drive), from the folder listing and counts them. The compatibility scanner cannot read them and reports them as skipped.

With those exceptions, a scan of that whole profile (547,000 files, 8,958 of them online-only) gave identical file, folder, skipped and link counts in both scanners. Folder sizes, categories and file types differed only by those 80 MB and by files that changed while the scans ran.

### Speed

A background worker, bounded metadata requests, a bounded memory heap, throttled progress events and paged lists keep the interface responsive. Speed depends on the type of storage, the number of files and permissions. Full scans are folder scans, not NTFS MFT scans.

- On a generated tree of 300,000 files in 30,000 folders on an SSD, with a warm cache, the native engine took 1.2 s and the JavaScript scanner 10.5 s (about 8.5 times faster). `node build/bench-scan.js` repeats the comparison and also reports peak memory.
- On real SSD drives the native engine was 8 to 12 times faster. A system drive with 1.06 million files took 13.5 to 20 s the first time and 6 to 8 s on repeats, against 166 s. A data drive with 547,000 files took 4.4 s the first time and 2.1 s on repeats, against 27 to 37 s.
- A first scan reads folder listings from disk, and a repeat finds many of them in the Windows cache. A fully cold run (right after boot, or with the cache flushed) needs administrator rights and was not forced, so the first-time figures are only partly cold. No hard disk or remote network share has been measured.

## How sizes are counted

- A large file is strictly greater than 200 MB (200 × 1,024² bytes). A file of exactly 200 MB is not included. The largest 2,000 are kept to limit memory use, and the summary counts all matching files even when the list is capped.
- Sizes use 1,024-byte units and show logical file lengths. File contents are never read.
- A file with several hardlink names is counted once, at a name chosen by a fixed rule that does not depend on scan order or on the engine: the name in the folder whose path sorts first, ignoring case (inside one folder, the name the folder lists first). That name carries the file's bytes in folder sizes, categories, file types and the largest-files list. The JavaScript scanner tracks up to one million linked files and the native one up to four million (the native helper then uses roughly 170 MB on a drive with a million files). Past the limit, extra names are counted normally and the result says so.
- The native engine also reads Windows file attributes. It reports the space scanned files occupy on disk (allocation size), and recognises cloud-only placeholders such as OneDrive online-only files. These are listed with a **Cloud only** tag, counted separately, left out of the scanned totals and the on-disk figure, and cannot be selected for the Recycle Bin, because removing them would delete the cloud copy.
- The JavaScript scanner cannot read attributes. Inside a cloud-sync folder, it treats a file that has a size but no space allocated on disk as online-only. The one visible difference is that a tiny local file kept inside its directory record (under about 700 bytes) is then also called cloud-only, which only keeps it out of the totals and the Recycle Bin.
- Sparse and compressed files can still make logical totals differ from drive usage.
- After a whole-drive Full scan, **Where the space went** compares the used space Windows reports with the bytes the scan found.

## Results and views

- **Files** shows the largest 2,000 files of more than 200 MB. Selecting a name shows the file in Explorer.
- **Folders** shows up to 2,000 large folders (10 MB or more), including all scanned nested contents and small files. The drive root is not listed. Parent and child sizes overlap, so do not add all the rows together. A Quick scan covers only its personal-folder scope, and stopped scans, inaccessible contents and skipped links give partial totals. This view does not delete folders.
- **Review every file here**, and opening a folder when the scan has no folder tree, scans that one folder. It shows its direct children, including small files and empty folders, with nested contents in each folder's total. These scans run on demand, one at a time, with a Stop control. Each list keeps its largest 2,000 children and says when it is partial or capped.
- Views support their own size filter, sort order and search. Every list can be sorted largest first, smallest first, or by name in either direction. Sorting by date is offered for file views, which have modification dates. Files can be limited to those modified more than 6 or 12 months ago. Folders without a file modification time disappear while an age filter is on. Filters act on the results that were kept, not on every file on the drive. A modification date does not mean the file was last used then.
- Results are shown in pages.

## Folder tree and maps

- A Full scan keeps its folder tree (each folder's size, file count, the bytes of its own files and whether it was read in full) and sends the part worth showing: folders of at least 1 MiB, at most 20,000. When there are more, only folders strictly larger than the first one that did not fit are kept, so equal sizes are never split by timing. The rest of a folder's size is shown as "Smaller folders".
- The Folders tab, **Explore scan folder** and the Map tab read from this tree, so they open folders without a new scan. The tree has no file identities, which is why recycling is only offered in the exact **Review every file here** list and in the Files tab. Quick scans have no tree.
- Both engines build the same tree. On a real drive with 455,000 files, 5,151 of 5,152 folders were identical, the difference being `pagefile.sys`. On a system drive with 1.06 million files the tree is 12,776 folders and 608 KB of data.
- Tree sizes are as scanned. After files go to the Recycle Bin they are marked partial, and a new scan refreshes them.
- The **Sunburst** style draws the same tree as rings: the folder shown in the middle, its contents in ring 1 and each later ring one folder level deeper, with 1 to 4 rings (3 by default). Each arc's angle is in proportion to its size. Opening an arc, going up and changing the number of rings never scan anything.
- Arcs narrower than about 9 pixels along their ring (never less than 2 degrees) are merged into one hatched "smaller items" arc, so every ring adds up exactly to the arc it sits on. Folders the tree left out keep their own "Smaller folders" arc. Partial folders keep a dashed edge, and an arc you can open is always wide enough to select.
- Each arc you can open is a labelled button. One of them is the tab stop and the arrow keys move between them.
- The chosen style and number of rings are kept in the window's local storage on this PC. Without them the Map tab opens as a treemap with three rings. The geometry is in `src/sunburst.js`, which has no interface code and is unit-tested.

## Space Explainer

After a scan, DriveScope checks its folders and large files against a built-in list of well-known space users and shows the ones it finds in the **Explained** tab:

- Developer files: `node_modules`; the npm, Yarn, pnpm, pip, Conda, NuGet, Cargo and Gradle caches; Rust build output (only next to a `Cargo.toml`); Python virtual environments (only with a `pyvenv.cfg`); and Android emulator images.
- Virtual disks: WSL and Docker Desktop.
- Browsers and graphics: Chrome, Edge and Firefox caches, and graphics shader caches.
- Windows: the Recycle Bin, Windows Update downloads, Delivery Optimization files, a previous Windows installation, temporary files, error reports and crash dumps, the hibernation, page and swap files, restore points, `WinSxS` and the Windows Installer cache.
- Applications: Steam's unfinished downloads and shader cache, and Adobe's media cache.

Each entry says what it is and gives the steps to make it smaller, or says to leave it. A badge shows the kind of advice, and a short note appears when the item comes back by itself, when you may get back less than its size, or when Windows decides how much can be freed.

Places match by path in any user profile and on any drive, ignoring case. A place inside another listed place belongs to the outer one, so nothing is counted twice. Sizes are the scan's own figures: folders under 1 MiB are not in a Full scan's folder tree, and a Quick scan only offers its largest folders. The Folders and Files tabs tag listed places with **Explained**, which opens the matching entry.

The tab removes nothing and runs no command. **Copy** puts the command shown on the clipboard for you to run. **Open …** buttons open only a fixed list of Windows pages and programs: Storage settings (`ms-settings:storagesense`), Storage Sense (`ms-settings:storagepolicies`), Disk Cleanup (`cleanmgr.exe`), System Protection (`SystemPropertiesProtection.exe`), Installed apps and the Recycle Bin. The interface can only name an entry and step, or a page by its ID, so no other text or address can be copied or opened through it. Finding these places reads nothing new, except to check whether a `Cargo.toml` or `pyvenv.cfg` file exists for at most 500 candidate folders. The commands and page names come from the tools' and Microsoft's documentation as of 2026. A tool's own documentation is the authority if they differ.

## Scan history

- Each finished scan (not a stopped or failed one) adds a summary to `scan-history.json` in the app-data folder: when it ran, its folder and mode, which engine ran, the file and folder counts, the bytes found, the used and free space Windows reported when it ended, the 200 largest folders (path and size), the 20 largest file types and the exclusions in force.
- The newest 20 summaries are kept per volume. Volumes are told apart by serial number, as for exclusions.
- **Since the last scan** compares the finished scan with the newest earlier scan of the same folder and the same mode, so a whole-drive Full scan is only compared with other whole-drive Full scans.
- It starts with one line (for example "+12.9 GB since Nov 23", red when the drive grew and green when space was freed) above a bar of the drive: what was used before in blue, what was added in red, what was freed as a green hatched part, and the rest as free space. A whole-drive scan uses the used space Windows reported for both scans. A folder scan, or a drive that reported no size, uses the data the scan found.
- Below are the three folders that grew most and the three that shrank most (more under **Show more**), matched by path, each with a bar of its own size. Before and after sizes, folders that were not fully read (dotted names) and the other figures are in tooltips and a **Details** row. Every bar has a text label with the same numbers. The bar animates when it comes into view, and appears at once when reduced motion is on.
- A folder that is among the 200 largest in only one of the two scans cannot be measured exactly. In the other scan it was at most the size of the smallest folder kept (or the 10 MB folder minimum), so its change is shown as a bound, with "≥" (grew at least) or "≤" (shrank at least) and a striped bar.
- **Earlier scans** lists the newest four, with how full the drive was then. **Show all** lists the rest.
- The file is written through a temporary file and a rename. A damaged file is set aside as `scan-history.json.bad` and history starts again.
- History stays on this PC and contains folder names. It is on by default. Turning off **Remember finished scans on this PC** in **Scan scope & exclusions** stops new summaries. What is already stored stays until you clear it, and a damaged history file does not turn the setting back on. **Clear history** (selected twice) removes one drive's summaries.

## Cleanup

- Cleanup is a separate step that you confirm. Before moving each selected file, DriveScope checks that it still has its recorded identity, size, modification time and allowed location. Changed, linked, protected and out-of-scope files are refused. Rescan changed files before cleaning them up.
- These can be viewed but never recycled through the app: Windows, Program Files, ProgramData, AppData, the Recycle Bin, System Volume Information, `Windows.old` and the other upgrade and recovery folders, files directly at the drive root, anything inside a `.git`, `.ssh`, `.gnupg`, `.aws`, `.azure` or `.kube` folder, files that look like secrets (`.env`, SSH keys, `*.kdbx`, `*.pfx`, `*.p12`), cloud-only files, and files with more than one hardlink name. They show a tag and a disabled checkbox. The same rules are applied again to the file's current state when you confirm. The rules are in `src/protection.js`.
- The confirmation shows the total size, and adds a line when selected files are in a OneDrive folder. A result card then shows what moved, the free space and Recycle Bin size before and after, and anything left in place. Space comes back when you empty the Recycle Bin in Windows. DriveScope has no permanent-delete or empty-the-bin button.
- Cleanup calls the Windows shell's recycle operation through Electron's `shell.trashItem`. According to Electron's source, when Windows cannot recycle an item (the bin is off for that drive, or too small for the file) the call fails and does not delete the file. DriveScope reports this, checks whether the file is still there, and compares the Recycle Bin's size and item count (read with the Windows `SHQueryRecycleBinW` call) before and after. That failure path was read from the source and has not been tested with the bin turned off, because that needs a Windows setting changed. The normal path was tested: a disposable file moved, and the bin's count and size rose by exactly that file.
- Each cleanup is logged to `cleanup-journal.jsonl` in the app-data folder (time, path, size and outcome for each file). The log stays on this PC. Past 5 MB it is kept as one archive file and a new log starts.

## Applications and drivers

- **Applications** lists desktop and current-user Store apps whose install location is on the selected drive. Windows installer estimates are labelled **Estimated**, and missing estimates **Unknown**. A Full scan replaces sizes with **Scanned folder** where the folder is accessible, and inaccessible or partial folders are labelled as such.
- Some desktop install locations are worked out from the path of the app's icon file and are labelled **inferred path**. A size covers that folder only, not all of the app's data, dependencies or caches. Several apps can share a folder, so sizes may overlap.
- Entries with no known drive location are counted in the note above the list and left out of it. Portable apps that are not registered with Windows are not listed.
- Windows keeps an uninstall entry after its folder has been deleted by hand, moved or wiped (common with games, Steam libraries and repack installers). An entry whose install folder no longer exists is marked **Folder not found**, listed after the others in every sort order and cannot open Explorer. It keeps the size the installer recorded, and the note above the list and the CSV (**Estimated · folder not found**) say so. Only "no such file or directory" counts as missing: a folder that exists but cannot be read is not marked. DriveScope never changes the registry, so Windows' own list of installed apps still shows these entries.
- **Manage applications** opens Windows' installed-app settings. Use the app's own uninstaller to remove it. DriveScope does not recycle install folders.
- **Drivers** lists hardware-driver packages identified in the Windows installed-package list, and they are left out of **Applications**. Driver tools, control panels, Store apps and database connectors stay under Applications. Identification uses package names and known driver-store locations. It is not a complete inventory of the Windows Driver Store. Entries with no location are counted but not shown for the selected drive. Driver packages cannot be recycled, and their reports export separately.
- The list is read from the uninstall registry entries and `Get-AppxPackage`. DriveScope does not use `Win32_Product` and does not run uninstall commands from the registry. See Microsoft's [uninstall registry fields](https://learn.microsoft.com/en-us/windows/win32/msi/uninstall-registry-key) and [Store install locations](https://devblogs.microsoft.com/oldnewthing/20171120-00/?p=97425).

## CSV reports

- **Export view CSV** saves every kept result that matches the current filters, across all pages. When files are selected, **Export selected CSV** saves the selection, including selected rows that the filters hide. Choose the destination in the Windows save dialog.
- Reports include paths, sizes in bytes, modification dates in UTC, size sources, partial flags, hardlink name counts, the scan scope, mode and exclusions, coverage and result limits.
- A report never overwrites an existing file. Choose a new name if the destination exists.
- Application entries that share an install folder stay on separate rows. Values that a spreadsheet could read as formulas are escaped as text. Cancelling the dialog leaves the selection as it was.

## Interface and accessibility

- **Ctrl** with **+** or **=**, **Ctrl** with **-**, and **Ctrl+0** enlarge, reduce and reset the interface, from 75% to 200%.
- Reduced motion turns off animation. Reduced transparency uses solid surfaces, and increased contrast makes the edges between surfaces clearer. The layout adapts to narrow windows and enlarged text.
- The icon is `src/assets/icon.ico` and the sidebar mark is `src/assets/drivescope-mark.svg`. The logo files and the scripts that rebuild them are described in the [brand kit](../brand/README.md).

## Installer

- The setup program installs for your Windows account and works offline. It lets you choose the folder, adds a Start menu entry, offers a desktop shortcut and can start DriveScope when it finishes.
- It requires an empty folder or the registered DriveScope installation. Application files that were changed after installation block an overwrite.
- A generated list of file hashes identifies the files the package owns. Uninstalling removes application files that still match, keeps unrelated or modified files, skips linked folders, and keeps application data and saved exclusions. A folder that still holds files may remain, and a later fresh install then needs another empty folder. The install folder is never deleted recursively.
- Setup and uninstall stop if DriveScope is running and ask you to close it. They never close it for you.
- Packaging uses electron-builder's NSIS include hooks, a PowerShell safety script and the file list generated from the final packaged files. The hashes apply only to packaged application files. The script needs the Windows PowerShell that comes with Windows. If a check fails, setup stops and does not use the unverified location.
- Builds are not code-signed, and automatic updates are not enabled. Resource editing (for the icon) is turned on separately from code signing, as described in [electron-builder's Windows settings](https://www.electron.build/v26/docs/win/).

## Development and tests

The build commands are in the [README](../README.md#build-from-source).

- `npm start` and `npm test` work without a built native helper: the app uses the JavaScript scanner and the tests that compare the two engines are skipped.
- `npm run build` builds the helper first, checks its version handshake and packages it as `resources/native/drivescope-scan.exe`, so the installer's file list covers it. Without the MSVC linker, set `DRIVESCOPE_CARGO_TOOLCHAIN` (for example `stable-x86_64-pc-windows-gnu`) for a local build only. Release builds should use MSVC.
- `npm test` covers scanning (scope, modes, thresholds, totals, largest-file retention, exclusions, pause, resume and cancellation, links and junctions), parity between the two engines, a check that the native helper's source makes no calls that write or open files for their data, hardlinks and file identity, protected places and cleanup checks, the cleanup log, the folder tree and both maps, the Space Explainer, scan history, applications and drivers, sorting, date filters and CSV export. Hashing is done by the test code, never during a normal scan.
- Tests that mount discs and virtual disks are opt-in: set `DRIVESCOPE_TEST_ISO=1`, or set `DRIVESCOPE_TEST_VHD=1` in an elevated shell.
- `npm run verify-ui` finds the real drives and runs real worker scans and file-preservation checks on disposable test files, covering views, filters, navigation, cleanup, export, accessibility and layouts. Native dialog choices, recycle calls, clipboard copies and Windows page launches are simulated. It does not recycle your files or open Explorer.
- `powershell.exe -NoProfile -File build/verify-installer.ps1 -Workspace <workspace>` runs real install, reinstall, older-version upgrade and uninstall checks in a new disposable folder. It checks both shortcut choices, that unrelated files and application data are kept, that linked folders are rejected and that registry entries are cleaned up. It refuses to run if DriveScope is already registered as installed, and leaves its test files in the workspace for inspection.
- Electron's isolated renderer calls a small preload API. File system and Explorer operations run in the main process. See the [Electron shell API](https://www.electronjs.org/docs/latest/api/shell), [dialog API](https://www.electronjs.org/docs/latest/api/dialog) and [security guidance](https://www.electronjs.org/docs/latest/tutorial/security/).
