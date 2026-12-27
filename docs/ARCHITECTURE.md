# Architecture

How DriveScope is put together, and the exact behaviour behind each part. For installing it see the [README](../README.md), for using it the [guide](GUIDE.md), and for its edges [LIMITATIONS.md](LIMITATIONS.md).

## Crates

```
drivescope-app   ──► drivescope-scan
  │                      ▲
  └─ file rules of ─► drivescope-tauri
```

| Folder | What it is |
|---|---|
| `crates/drivescope-app` | The program: a native window, drawn by [Slint](https://slint.dev) |
| `crates/drivescope-scan` | The scan engine. It lists folders and knows nothing of windows. It also builds as a command-line program, for the tests |
| `crates/drivescope-tauri` | The WebView2 edition, last released as 1.7.0: the same rules behind a page in JavaScript (`ui/`). It has its own `Cargo.lock` and is not part of the workspace |
| `vendor/parley_engine` | Text layout without 3 MB of word dictionaries; see its [`CHANGES.md`](../vendor/parley_engine/CHANGES.md) |
| `installer/` | The scripts that make and test the downloads |
| `test/` | Node.js tests of the engine and the page, the recorded answers both editions must give, and tools |

**The file rules exist once.** The scan, stored files, protected places, checks before recycling and CSV reports are modules in `crates/drivescope-tauri/src`, and the native program compiles the same files. A rule changed there changes in both.

**The logic of the page exists twice, and is held together by tests.** Filters, folder tree, maps, breakdown, history and explainer are written in JavaScript in the WebView2 edition and in Rust in the native one. `node test/tools/ui-vectors.js` and `map-vectors.js` record the JavaScript answers in `test/vectors`, and the Rust tests must give the same.

## The native program

- `ui/theme.slint` holds every colour, size, corner and length of time; the map takes its colours from there too. `ui/widgets.slint` has the controls, `views.slint` the pages and `main.slint` the window. [DESIGN.md](DESIGN.md) says how it should look.
- `src/window.rs` fills the window and carries out what is pressed. Work on the disk runs on threads of its own.
- The map is drawn into a picture with tiny-skia. `src/morph.rs` matches every arc of the sunburst to itself in the next layout and carries it there. The window asks for one picture per frame it shows, and for none while the map is still.
- Settings about the look, and the map's style and rings, are in `view-settings.json` beside the other stored files.

## Updates

`src/update.rs` finds and installs new versions, and `src/news.rs` with `ui/news.slint` shows them. It uses WinHTTP, the HTTP client that is part of Windows.

- When the window opens, and every 12 hours while it stays open, it reads `api.github.com/repos/SanX4/DriveScope/releases/latest`. GitHub sees the computer's internet address and "DriveScope" with its version number, as with any request. **Look for new versions** in Settings turns this off.
- A release is offered when its version is higher and it holds the file of this edition: `DriveScope-<version>-Setup.exe` when `uninstall.exe` lies beside the program, `-Portable.exe` otherwise. The address must be the one that belongs to that release, and GitHub must give a size and a SHA-256.
- Nothing is downloaded before the person presses **Update now**. A file with another size or checksum is thrown away. The checksum comes from GitHub too, so it guards against a damaged or swapped download, not against somebody who controls the project's GitHub account.
- **Installed:** the setup program is saved in `%APPDATA%\DriveScope\update` and started with `/P /R /UPDATE`. DriveScope closes, setup waits up to 30 seconds for that, installs with a progress window and opens the new version.
- **Portable:** the running file is renamed to `.old`, the new one takes its name and starts, and waits for the old one to end. If that fails, the old file gets its name back.
- The next start removes what is left. It compares its version with the one in `view-settings.json` and shows what `CHANGELOG.md`, which is built into the program, says about the versions in between.

## The WebView2 edition

- `ui/` is plain HTML, CSS and JavaScript. `ui/bridge.js` provides `window.driveScope`, the only way the page reaches the rest of the app.
- The Rust side owns the drive list, the current scan and every operation on the disk or Windows, and checks each request against that scan: the page cannot name a file or folder the scan did not produce.
- The page is served from the program itself with the policy `default-src 'self'; connect-src ipc: http://ipc.localhost`, and is granted no plugin permissions.
- WebView2 keeps its own profile (the map style, caches) in `%LOCALAPPDATA%\local.drivescope.desktop`.

## Things that must stay true

- **Scanning opens folders only.** It never opens a file for its data and never writes. `test/native-contract.test.js` checks the engine's source for calls that could.
- **Only the Recycle Bin.** Files move there after a confirmation and a fresh check, and in no other way.
- **Every path comes from the current scan.** Nothing acts on a path that a scan did not produce.
- **One reason to go online.** `src/update.rs` is the only code that uses the network, and it sends nothing about the person, the drives or the files.
- **A bound is shown as a bound.** Estimates, partial totals and lower limits are labelled.
- **Stored files keep their format.** Both editions read the same settings, history and cleanup log.

## Scanning

- Scanning and folder exploration only list folders and read metadata. They do not read file contents, write to scanned files, move or delete files, change attributes or attempt repairs. Queued folder paths are resolved again before they are read. Links, exclusions and paths outside the scope are skipped. Cancellation, access failures and a stopped worker keep the data already scanned. Logical sizes can change if another program changes files during a scan.
- **Quick:** files directly at the drive root, and the Downloads, Documents, Desktop, Videos, Pictures and Music folders at that root. On the current user's drive it also scans these folders in local user profiles, and the Known Folder locations Windows reports for the signed-in user, so redirected or localized folders are included when they are on the scanned drive. Personal folders that Windows does not report may need a Full scan.
- **Full:** all accessible folders on the chosen drive. Permission-denied entries are counted and skipped. The app does not request administrator access.
- Only one scan runs at a time. The drive and mode are locked while it runs. **Stop scan** keeps partial results and labels them as partial.
- **Custom folder:** in **Settings > Scanning**, choose a folder on the selected drive and run a Quick or Full scan. Quick checks its direct files and the standard personal folders inside it. Full scans everything accessible below it. **Entire drive** resets the scope. Application results for a custom scan are limited to install locations inside it.
- **Exclusions** are saved in the current Windows user's local DriveScope settings, per volume and not per drive letter. A volume is identified by its serial number, so a removable drive that gets another letter keeps its own exclusions and never takes another drive's. A drive that reports no serial number is keyed by its letter. Entries saved under a drive letter by earlier versions are still read, and move to the volume key the next time exclusions are saved. Changes apply to the next scan, and folder exploration uses that scan's exclusions. Excluded contents do not count towards scanned totals, so the sizes of their parent folders are partial. Existing results keep their original scope until you rescan. Junctions and paths outside the chosen drive are rejected.
- Network drives are not listed.

### The scan engine

One engine (`crates/drivescope-scan`) runs on its own thread inside the program. It asks Windows for each folder's listing in bulk and gets names, sizes, dates, attributes and file IDs without opening any file. It opens folders only, to list them, and never opens a file for its data. On a local NTFS drive it opens each folder by the file ID from its parent's listing, because Windows opens the folders of one parent by path one after another. A folder opened that way is used only if it is not a link and lies at the expected path; otherwise the engine opens it by path, as on other drives. The same engine also builds as a command-line program, `drivescope-scan.exe`, which the tests and the benchmark use.

Junctions, symbolic links and Windows app-execution aliases (the `WindowsApps` shortcuts) are skipped. Windows lists cloud-sync folders such as OneDrive and Phone Link as links, although they are ordinary folders; they are read, and links are told from ordinary folders by asking for each entry's real type.

### Speed

A background worker, bounded metadata requests, a bounded memory heap, throttled progress events and paged lists keep the interface responsive. Speed depends on the type of storage, the number of files and permissions. Full scans are folder scans, not NTFS MFT scans.

- These were measured with the engine as a separate program (1.6.1). `node test/tools/bench-scan.js` repeats the comparison with the reference scanner and reports peak memory: on a generated tree of 300,000 files in 30,000 folders on an SSD, with a warm cache, the engine took 1.2 s.
- On real SSD drives, a system drive with 1.06 million files took 13.5 to 20 s the first time and 6 to 8 s on repeats. A data drive with 547,000 files took 4.4 s the first time and 2.1 s on repeats.
- A first scan reads folder listings from disk, and a repeat finds many of them in the Windows cache. A fully cold run (right after boot, or with the cache flushed) needs administrator rights and was not forced, so the first-time figures are only partly cold. No hard disk or remote network share has been measured.

## How sizes are counted

- A large file is strictly greater than 200 MB (200 × 1,024² bytes). A file of exactly 200 MB is not included. The largest 2,000 are kept to limit memory use, and the summary counts all matching files even when the list is capped.
- Sizes use 1,024-byte units and show logical file lengths. File contents are never read.
- A file with several hardlink names is counted once, at a name chosen by a fixed rule that does not depend on scan order: the name in the folder whose path sorts first, ignoring case (inside one folder, the name the folder lists first). That name carries the file's bytes in folder sizes, categories, file types and the largest-files list. The engine tracks up to four million linked files (about 170 MB of memory on a drive with a million files). Past the limit, extra names are counted normally and the result says so.
- The engine also reads Windows file attributes. It reports the space scanned files occupy on disk (allocation size), and recognises cloud-only placeholders such as OneDrive online-only files. These are listed with a **Cloud only** tag, counted separately, left out of the scanned totals and the on-disk figure, and cannot be selected for the Recycle Bin, because removing them would delete the cloud copy.
- Sparse and compressed files can still make logical totals differ from drive usage.
- After a whole-drive Full scan, **Where the space went** compares the used space Windows reports with the bytes the scan found.

## Results and views

- **Files** shows the largest 2,000 files of more than 200 MB. The folder button at the end of a row shows the file in Explorer.
- **Folders** shows up to 2,000 large folders (10 MB or more), including all scanned nested contents and small files. The drive root is not listed. Parent and child sizes overlap, so do not add all the rows together. A Quick scan covers only its personal-folder scope, and stopped scans, inaccessible contents and skipped links give partial totals. This view does not delete folders.
- **Review every file here**, and opening a folder when the scan has no folder tree, scans that one folder. It shows its direct children, including small files and empty folders, with nested contents in each folder's total. These scans run on demand, one at a time, with a Stop control. Each list keeps its largest 2,000 children and says when it is partial or capped.
- Views support their own size filter, sort order and search. Every list can be sorted largest first, smallest first, or by name in either direction. Sorting by date is offered for file views, which have modification dates. Files can be limited to those modified more than 6 or 12 months ago. Folders without a file modification time disappear while an age filter is on. Filters act on the results that were kept, not on every file on the drive. A modification date does not mean the file was last used then.
- Results are shown in pages.

## Folder tree and maps

- A Full scan keeps its folder tree (each folder's size, file count, the bytes of its own files and whether it was read in full) and sends the part worth showing: folders of at least 1 MiB, at most 20,000. When there are more, only folders strictly larger than the first one that did not fit are kept, so equal sizes are never split by timing. The rest of a folder's size is shown as "Smaller folders".
- The Folders tab, **Explore scan folder** and the Map tab read from this tree, so they open folders without a new scan. The tree has no file identities, which is why recycling is only offered in the exact **Review every file here** list and in the Files tab. Quick scans have no tree.
- On a system drive with 1.06 million files the tree is 12,776 folders and 608 KB of data.
- Tree sizes are as scanned. After files go to the Recycle Bin they are marked partial, and a new scan refreshes them.
- The **Sunburst** style draws the same tree as rings: the folder shown in the middle, its contents in ring 1 and each later ring one folder level deeper, with 1 to 4 rings (3 by default). Each arc's angle is in proportion to its size. Opening an arc, going up and changing the number of rings never scan anything.
- Arcs narrower than about 9 pixels along their ring (never less than 2 degrees) are merged into one hatched "smaller items" arc, so every ring adds up exactly to the arc it sits on. Folders the tree left out keep their own "Smaller folders" arc. Partial folders keep a dashed edge, and an arc you can open is always wide enough to select.
- Each arc you can open is a labelled button. One of them is the tab stop and the arrow keys move between them.
- The chosen style and number of rings are kept on this PC. The geometry is in `sunburst.rs` and `treemap.rs`, which have no interface code and are unit-tested.

## Space Explainer

After a scan, DriveScope checks its folders and large files against a built-in list of well-known space users and shows the ones it finds in the **Explained** tab:

- Developer files: `node_modules`; the npm, Yarn, pnpm, pip, Conda, NuGet, Cargo and Gradle caches; Rust build output (only next to a `Cargo.toml`); Python virtual environments (only with a `pyvenv.cfg`); and Android emulator images.
- Virtual disks: WSL and Docker Desktop.
- Browsers and graphics: Chrome, Edge and Firefox caches, and graphics shader caches.
- Windows: the Recycle Bin, Windows Update downloads, Delivery Optimization files, a previous Windows installation, temporary files, error reports and crash dumps, the hibernation, page and swap files, restore points, `WinSxS` and the Windows Installer cache.
- Applications: Steam's unfinished downloads and shader cache, and Adobe's media cache.

Each entry says what it is and gives the steps to make it smaller, or says to leave it. A badge shows the kind of advice, and a short note appears when the item comes back by itself, when you may get back less than its size, or when Windows decides how much can be freed.

Places match by path in any user profile and on any drive, ignoring case. A place inside another listed place belongs to the outer one, so nothing is counted twice. Sizes are the scan's own figures: folders under 1 MiB are not in a Full scan's folder tree, and a Quick scan only offers its largest folders. The Folders and Files tabs tag listed places with **Explained**, which opens the matching entry.

The tab removes nothing and runs no command. **Copy** puts the command shown on the clipboard for you to run. **Open …** buttons open only a fixed list of Windows pages and programs: Storage settings (`ms-settings:storagesense`), Storage Sense (`ms-settings:storagepolicies`), Disk Cleanup (`cleanmgr.exe`), System Protection (`SystemPropertiesProtection.exe`), Installed apps and the Recycle Bin. A page is opened by its ID from a fixed table in the Rust side, and Copy takes the command from the built-in list by entry and step. Finding these places reads nothing new, except to check whether a `Cargo.toml` or `pyvenv.cfg` file exists for at most 500 candidate folders. The commands and page names come from the tools' and Microsoft's documentation as of 2026. A tool's own documentation is the authority if they differ.

## Scan history

- Each finished scan (not a stopped or failed one) adds a summary to `scan-history.json` in the app-data folder: when it ran, its folder and mode, which engine ran, the file and folder counts, the bytes found, the used and free space Windows reported when it ended, the 200 largest folders (path and size), the 20 largest file types and the exclusions in force.
- The newest 20 summaries are kept per volume. Volumes are told apart by serial number, as for exclusions.
- **Since the last scan** compares the finished scan with the newest earlier scan of the same folder and the same mode, so a whole-drive Full scan is only compared with other whole-drive Full scans.
- It starts with one line (for example "+12.9 GB since Nov 23", red when the drive grew and green when space was freed) above a bar of the drive: what was used before in blue, what was added in red, what was freed in green, and the rest as free space. A whole-drive scan uses the used space Windows reported for both scans. A folder scan, or a drive that reported no size, uses the data the scan found.
- Below are the three folders that grew most and the three that shrank most (a **Show 5 more** button reveals the rest), matched by path, each with a bar of its own size. The names of folders that were not fully read are in italics. Before and after sizes appear in the line at the bottom of the window while the pointer is on a row, and the "i" next to the heading opens the other figures. Every bar has a text label with the same numbers. The bar animates when it comes into view, and appears at once when reduced motion is on.
- A folder that is among the 200 largest in only one of the two scans cannot be measured exactly. In the other scan it was at most the size of the smallest folder kept (or the 10 MB folder minimum), so its change is shown as a bound, with "≥" (grew at least) or "≤" (shrank at least) and a paler bar.
- **Earlier scans** lists the newest four, with how full the drive was then. **Show all** lists the rest.
- The file is written through a temporary file and a rename. A damaged file is set aside as `scan-history.json.bad` and history starts again.
- History stays on this PC and contains folder names. It is on by default. Turning off **Remember finished scans on this PC** in **Settings > History and data** stops new summaries. What is already stored stays until you clear it, and a damaged history file does not turn the setting back on. **Clear history** (selected twice) removes one drive's summaries.

## Cleanup

- Cleanup is a separate step that you confirm. Before moving each selected file, DriveScope checks that it still has its recorded identity, size, modification time and allowed location. Changed, linked, protected and out-of-scope files are refused. Rescan changed files before cleaning them up.
- These can be viewed but never recycled through the app: Windows, Program Files, ProgramData, AppData, the Recycle Bin, System Volume Information, `Windows.old` and the other upgrade and recovery folders, files directly at the drive root, anything inside a `.git`, `.ssh`, `.gnupg`, `.aws`, `.azure` or `.kube` folder, files that look like secrets (`.env`, SSH keys, `*.kdbx`, `*.pfx`, `*.p12`), cloud-only files, and files with more than one hardlink name. They show a tag and a disabled checkbox. The same rules are applied again to the file's current state when you confirm. The rules are in `crates/drivescope-tauri/src/protect.rs`. In the WebView2 edition `ui/protection.js` applies the same ones to label rows; a shared list of test cases keeps the two in step.
- The confirmation shows the total size, and adds a line when selected files are in a OneDrive folder. A result card then shows what moved, the free space and Recycle Bin size before and after, and anything left in place. Space comes back when you empty the Recycle Bin in Windows. DriveScope has no permanent-delete or empty-the-bin button.
- The confirmation is a Windows dialog with **Cancel** as the default button. Closing it cancels.
- Cleanup recycles through the Windows shell's `ITransferSource::RecycleItem` (the [`trash`](https://github.com/Byron/trash-rs) crate), which only recycles: when Windows cannot recycle an item (the bin is off for that drive, or the file is too large for it) the call fails and the file stays. DriveScope reports this, checks whether the file is still there, and compares the Recycle Bin's size and item count (`SHQueryRecycleBinW`) before and after. That failure path comes from the crate's source and has not been tested with the bin turned off, because that needs a Windows setting changed. The normal path was tested: a disposable file moved to the bin.
- Each cleanup is logged to `cleanup-journal.jsonl` in the app-data folder (time, path, size and outcome for each file). The log stays on this PC. Past 5 MB it is kept as one archive file and a new log starts.

## Applications and drivers

- **Applications** lists desktop and current-user Store apps whose install location is on the selected drive. Windows installer estimates are labelled **Estimated**, and missing estimates **Unknown**. A Full scan replaces sizes with **Scanned folder** where the folder is accessible, and inaccessible or partial folders are labelled as such.
- Some desktop install locations are worked out from the path of the app's icon file and are labelled **path guessed**. A size covers that folder only, not all of the app's data, dependencies or caches. Several apps can share a folder, so sizes may overlap.
- Entries with no known drive location are counted in the note above the list and left out of it. Portable apps that are not registered with Windows are not listed.
- Windows keeps an uninstall entry after its folder has been deleted by hand, moved or wiped (common with games, Steam libraries and repack installers). An entry whose install folder no longer exists is marked **Folder not found**, listed after the others in every sort order and cannot open Explorer. It keeps the size the installer recorded, and the note above the list and the CSV (**Estimated · folder not found**) say so. Only "no such file or directory" counts as missing: a folder that exists but cannot be read is not marked. DriveScope never changes the registry, so Windows' own list of installed apps still shows these entries.
- **Open Installed apps** opens Windows' installed-app settings. Use the app's own uninstaller to remove it. DriveScope does not recycle install folders.
- **Drivers** lists hardware-driver packages identified in the Windows installed-package list, and they are left out of **Applications**. Driver tools, control panels, Store apps and database connectors stay under Applications. Identification uses package names and known driver-store locations. It is not a complete inventory of the Windows Driver Store. Entries with no location are counted but not shown for the selected drive. Driver packages cannot be recycled, and their reports export separately.
- The list is read from the uninstall registry entries and `Get-AppxPackage`. DriveScope does not use `Win32_Product` and does not run uninstall commands from the registry. See Microsoft's [uninstall registry fields](https://learn.microsoft.com/en-us/windows/win32/msi/uninstall-registry-key) and [Store install locations](https://devblogs.microsoft.com/oldnewthing/20171120-00/?p=97425).

## CSV reports

- **Export view CSV** saves every kept result that matches the current filters, across all pages. When files are selected, **Export selected CSV** saves the selection, including selected rows that the filters hide. Choose the destination in the Windows save dialog.
- Reports include paths, sizes in bytes, modification dates in UTC, size sources, partial flags, hardlink name counts, the scan scope, mode and exclusions, coverage and result limits.
- A report never overwrites an existing file. Choose a new name if the destination exists.
- Application entries that share an install folder stay on separate rows. Values that a spreadsheet could read as formulas are escaped as text. Cancelling the dialog leaves the selection as it was.

## Interface and accessibility

- **Ctrl** with **+** or **=**, **Ctrl** with **-**, and **Ctrl+0** enlarge, reduce and reset the interface, from 75% to 200%.
- Every control has a name for screen readers, through AccessKit, and can be reached with the keyboard.
- Movement stops when Windows asks for none, or with **Less movement** in Settings. In a Windows contrast theme only the system's colours are used and shapes get edges.
- The layout adapts to narrow windows and enlarged text.
- The icon and the mark in the window come from the [logo kit](../brand/README.md).

## Installer

- The setup program (NSIS, built by Tauri's bundler with `installer/hooks.nsh`) installs for your Windows account, into `%LOCALAPPDATA%\DriveScope` unless you choose another folder. It adds a Start menu entry, offers a desktop shortcut and can start DriveScope when it finishes. `/S` installs silently, `/NS` creates no shortcuts, and `/P /R /UPDATE` is how DriveScope updates itself.
- The native edition needs nothing else, and works offline apart from looking for updates. The WebView2 edition needs the WebView2 runtime, which is part of Windows 11 and of updated Windows 10; its setup program downloads it from Microsoft if it is missing.
- Both editions have the same identity in Windows, so one replaces the other.
- It refuses a folder that holds other files and is not an existing DriveScope.
- An installed DriveScope 1.6.1 or earlier is removed with its own uninstaller first. App data is kept.
- Uninstalling removes only the files it installed, keeps anything else in the folder, and keeps the app data.
- Setup and uninstall stop if DriveScope is running and ask you to close it. They never close it for you.
- The portable file is the same program, run from anywhere.
- Builds are not code-signed.

## Development and tests

The build commands are in the [README](../README.md#build-from-source).

- `cargo test --workspace` covers the engine and the native program: path containment, protected places, the checks before recycling, the cleanup log, settings, application lists, CSV reports, the recorded answers, and the contrast of every text colour (WCAG AA).
- `cargo test --manifest-path crates/drivescope-tauri/Cargo.toml` covers the WebView2 edition's Rust side.
- `npm test` covers the page's modules and the engine as a command-line program, including a comparison with a second scanner written independently in JavaScript (`test/helpers/reference`). The engine's tests are skipped until `cargo build --release -p drivescope-scan` has run.
- Tests that mount discs and virtual disks are opt-in: set `DRIVESCOPE_TEST_ISO=1`, or set `DRIVESCOPE_TEST_VHD=1` in an elevated shell.
- The cargo feature `verify-hooks` scripts the dialogs and the recycle and adds a made-up drive. The packaging scripts refuse a program that contains it. `npm run verify-ui` uses it to drive the real window of the WebView2 edition, and `test/tools/screenshots.ps1` to take the pictures in `docs/images` and record the film in `docs/video`.
- `installer/verify-installer.ps1` runs real install, reinstall, uninstall and upgrade checks in a disposable folder and removes it afterwards; `-Native` does so for the native edition. It refuses to run if DriveScope is already installed.
- `node installer/third-party-licenses.js` rewrites `THIRD-PARTY-LICENSES.txt` after the Rust dependencies change; with `tauri` after it, the WebView2 edition's list.
- The `checks` workflow on GitHub runs all of this, including the disc, virtual disk and installer tests.
