# Changelog

What changed for people who use DriveScope, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

Downloads start with 1.6.0. Versions 1.4.0 and 1.5.0 are tags in the source only.

## [Unreleased]

## [1.8.1] - 2026-12-27

DriveScope can now answer an AI assistant. The window, the scan and the Recycle Bin rules are unchanged.

### Added

- **Ask your AI assistant.** Assistants that speak MCP, such as Claude, can use DriveScope to scan a drive or folder and
  explain what fills it, which programs were not opened for long, and what can go. They can only look: nothing can be
  deleted or changed this way. [How to set it up](docs/AI.md).

## [1.8.0] - 2026-12-27

Minor release: DriveScope gets a native window, updates itself, and had a pass over the whole interface: bugs, layout,
colour and wording, and a faster scan. The Recycle Bin rules are unchanged.

### Added

- **The window is native.** It is drawn by the program itself, so it no longer needs the WebView2 runtime and no browser
  processes run beside it. An idle window took about 16 MB of memory instead of about 100 MB, measured on one computer.
  Settings, scan history and the cleanup log are read as before.
- **Updates from inside the app.** DriveScope says when a new version is out. One click downloads it from GitHub, checks
  it, installs it and opens DriveScope again, with a list of what is new. **Settings > Updates** can turn the check off.
- **A calmer look:** rounded panels on a dark grey background, one accent colour, and the Inter typeface.
- **A new setup program.** You choose the folder and the shortcuts, each with a short explanation. A folder that cannot
  be used is named before anything is written, and installing into another folder moves the program there. Setup also
  adds a short README.txt next to the program.

### Changed

- **Options** is now **Settings** (Ctrl+comma), wider and in four pages. New: scan when DriveScope opens, open with the
  drive used last, the page to show when a scan ends, an accent colour, the size of everything, less movement, restore
  defaults, and buttons for the data folder and the cleanup log. The scan mode is remembered.
- Explanations no longer stand on the page. A small "i" next to a heading, a list or the map opens them in a panel.
- **Overview** has two columns: what is on the drive now, and what changed. A bar shows how much of the used space the
  scan accounts for.
- **Explained** shows each finding as a card with its kind and advice, which opens and closes smoothly.
- Scans of a local NTFS drive open folders by their file ID, which Windows can do side by side. What is read, and the
  checks against links, are the same.
- Capacity and privacy are each said once, so the figures start higher on the page. Free space is the largest figure.
- The bar that stays on screen while you scroll holds only the tabs and filters, and is much shorter.
- The result of a cleanup appears directly under the list, and the bar under the list appears only where it has an
  action.
- **Stop scan** is no longer styled like **Scan drive**. With a folder chosen the button says **Scan folder**.
- One type and spacing scale, with no text under 12 px, and aligned card and table edges.
- Plainer wording: "Over 200 MB" and "10 MB or more" in the size filter, "Free space", "could not be read",
  **Open Installed apps**. The reasons under "Where the space went" are a list.
- The **Explained** tag on a row is no longer green, which means "Safe to clear". The hibernation file is marked
  "Windows can clear it".
- The maps explain the dashed edge when one is shown.

### Fixed

- Choosing another drive threw away the results of the one just scanned. Each drive now keeps its results until
  DriveScope closes, with a check mark in the drive list, and shows them again at once.
- A folder read in full was lost by a look at another tab. It now waits there; **Folders** once more leaves it.
- A full scan of a Windows drive could take minutes and use up gigabytes of Windows' own memory until the next restart,
  when the drive holds a Windows container image. Windows keeps a file open for every folder looked at in the image's
  copy of `WinSxS`. A scan no longer goes in there, and the result says that it was left out. Compared with an earlier
  scan, `ProgramData` can therefore look smaller by that folder's size.
- While a scan ran, the list said "No scan results". It now says it is scanning.
- The progress bar stops while a scan is paused, and a failed scan no longer shows the previous scan's time.
- After a cleanup inside a folder, the remaining files are no longer labelled "Partial contents".
- A notice no longer covers **Move to Recycle Bin**.
- The Map tab without a folder map showed a large empty box with its explanation off screen.
- After a Quick or stopped scan, **File types** uses the full width of its card.
- "Inferred path" was cut off in the size column, and the size heading had no arrow when sorted smallest first.
- Counts read correctly for one item ("1 file", "1 link").
- In Windows contrast themes the drive, file type and history bars stay visible, and pressed buttons are marked.
- Keyboard focus is visible on expandable rows and is not hidden under the sticky header.

## [1.7.0] - 2026-12-19

Minor release: the same app in a much smaller package. Settings, exclusions and scan history are read as before.

### Much smaller downloads

- DriveScope now runs on Tauri and the WebView2 runtime that is part of Windows, instead of Electron. The setup program
  is about 1.9 MB instead of 112 MB, and the portable file about 7 MB instead of 112 MB.
- It looks and works as before. Settings, exclusions, scan history and the cleanup log are read from the same folder.
- Setup removes an earlier DriveScope before installing. The new default folder is `%LOCALAPPDATA%\DriveScope`.
- The sunburst or treemap choice starts again from the default once.
- The separate compatibility scanner is gone: the scan engine is now built into the program.
- On a PC without the WebView2 runtime, setup downloads it from Microsoft. The portable file needs it already present.

## [1.6.1] - 2026-12-13

Patch release: a darker look and interface fixes. Settings, exclusions and scan history are read as before.

### Easier to read

- The window, sidebar and panels are pure black instead of dark grey, with slightly stronger borders to keep them apart. Greys are neutral instead of blue-tinted, so colour is left for the accent and the data.
- Small buttons, notes, badges and tags are at least 11px, and the small disclosure links are easier to click.
- A folder that shrank by an unknown amount shows "≤ −140 MB" instead of "≥ −140 MB", which read backwards.
- In the sunburst, a folder's own files are labelled "Files" instead of a cut-off "Files in t…".
- On narrow windows the six result tabs take two rows and the folder path no longer squeezes against its buttons.

## [1.6.0] - 2026-11-25

Minor release: new views and no breaking changes. Settings, exclusions and scan history are read as before.

### A new logo and animated drive switching

- **DriveScope has a new logo:** a disc split into map blocks, in a black tile with blue blocks. The app, installer and
  window icons use it.
- **Switching drives glides.** The highlight moves between the drive cards and the usage bars ease to their new value
  instead of jumping. With reduced motion they change at once.

### Scan history, simpler and visual

- **"Since the last scan" is now a bar instead of a list of figures.** One line says what changed ("+12.9 GB since
  Nov 23", red when the drive grew, green when space was freed) above a bar of the drive: what was used before, what
  was added (red), what was freed (green, hatched) and the free space. The bar flows from the old fill to the new one
  when the block comes into view, and shows the final state at once with reduced motion.
- **Folders are short bars.** The three that grew most and the three that shrank most show a bar of their own size,
  with the part that grew or went away coloured, and just the change as text; **Show more** reveals the rest. Before and
  after sizes and "not fully read" (a dotted name) moved into tooltips. The other figures (data found, files, space on
  disk, Windows' used and free space) are under **Details**. Every bar has a text label carrying the same numbers.
- **Nothing became less honest.** A folder that is among the largest in only one of the two scans is still a lower bound:
  it shows "≥" and a striped bar. A folder scan, or a drive that reported no size, compares the data found instead of
  the drive's used space.
- **Earlier scans** shows the newest four with a small bar of how full the drive was (**Show all** for the rest). What is
  stored and compared is unchanged, and so are **Remember finished scans on this PC** and the two-click **Clear history**.

### Sunburst map

- **The Map tab can draw the folder tree as a sunburst.** A new **Treemap | Sunburst** switch sits above the map. In the
  sunburst the folder you are in is the middle, its subfolders form the first ring, and each further ring goes one level
  deeper. An arc's angle is the space its contents use, largest first, starting at the top and running clockwise. The
  choice is remembered for next time.
- **A Rings control (1 to 4) sets how deep it goes.** Three is the default. Inner rings are shorter, so they need wider
  arcs than outer ones: arcs too thin to click join one hatched "smaller items" arc, so no ring is full of slivers and
  every ring still adds up to the folder it sits on. Folders the scan left out keep their own hatched "Smaller folders"
  arc, as on the treemap.
- **Open folders instantly, as on the treemap.** Click an arc to open that folder, with no new scan. Click the centre, the
  breadcrumbs, or press Escape to go up. The centre names the folder and its size, or the arc under the pointer or focus.
- **Arc by arc, it works from the keyboard.** Each arc you can open is a button with a name like "Media, 24.0 MB, 35%"
  (arcs in outer rings add which folder they are in). One arc is the tab stop; the arrow keys walk the ring (Left and
  Right), in to the folder it is in (Up) and out to its largest subfolder (Down), Home and End go to the ends, and Enter
  opens. Names are written on arcs only where they fit. Partial folders keep their dashed edge, and with reduced motion
  the chart appears at once instead of growing in.
- **Shares the treemap's colours and its tiles' rules.** Folders, the largest files, "Files in this folder" and
  "Smaller folders" are the same choices as on the treemap, so the two styles agree on what is in a folder.

### Space Explainer

- **A new Explained tab says what the space is.** After a scan, DriveScope recognises well-known space users among the
  folders and large files it found. These include `node_modules`; package caches (npm, Yarn, pnpm, pip, Conda, NuGet,
  Cargo, Gradle); Rust build output and Python virtual environments; WSL and Docker Desktop disks; browser and shader
  caches; and Windows Update downloads. Also the previous Windows installation, temporary files, crash dumps,
  hiberfil.sys, restore points, WinSxS, the Windows Installer cache and Steam and Adobe caches.
- **Each entry explains itself.** It says what it is, whether it comes back by itself, how much making it smaller can
  free, and the official way to do it: the tool's own command, Windows' own page, or "keep it" (page file, WinSxS,
  Windows Installer).
- **Nothing is counted twice.** A place inside another listed place belongs to the outer one, so a `node_modules`
  inside another `node_modules`, or inside a temporary folder, is not added again.
- **Two kinds of place are listed only when their project file exists.** Rust build output needs a `Cargo.toml` next
  to it, and a Python environment needs its `pyvenv.cfg`. At most 500 folders are checked; nothing else is read.
- **The Folders and Files tabs tag listed places with Explained.** The tag opens their entry.
- **DriveScope still removes nothing it did not before and runs no command.** **Copy** copies the command
  shown, and **Open** buttons open a fixed list of Windows pages and programs: Storage settings, Storage Sense, Disk
  Cleanup, System Protection, Installed apps and the Recycle Bin. The interface can ask only for a listed entry, step
  or page, never for free text or an address.

## [1.5.0] - 2026-11-22

Minor release: new capabilities and no breaking changes. Settings and exclusions are read as before; scan history
starts empty.

### Applications whose folder is gone

- **Leftover registry entries are labelled.** The Applications tab reads Windows' uninstall entries, which stay behind
  when an application's folder is deleted by hand, moved, or its drive wiped (games, Steam libraries and repack
  installers do this often). They used to be listed like installed programs, with the size the installer once
  recorded. Entries whose install folder no longer exists now carry a **Folder not found** tag, come after the real
  ones in every sort order, can no longer try to open a folder that is not there (which ended in an "ENOENT" error),
  and the note under the tabs says how many there are. On one real data drive 14 of 18 entries were leftovers,
  claiming 657.6 GB between them.
- **Nothing is guessed or hidden.** The recorded size is kept and still marked **Estimated** (the CSV says
  **Estimated · folder not found**); the entries are not removed from the list. Only "no such file or directory"
  counts as missing, so a folder that exists but cannot be read is not marked. DriveScope still never changes the
  registry: Windows' own installed-apps list shows these entries until they are removed there.

### Scan history and "Since the last scan"

- **DriveScope now remembers finished scans.** Each finished scan (not one you stopped, and not a failed one) adds a
  short summary to a history kept on this PC: the newest 20 per drive, told apart by volume serial number, so a USB
  drive that gets another letter keeps its own history and never shows another drive's.
- **Since the last scan.** After a scan, a new block compares it with the newest earlier scan of the same folder and the
  same mode (a whole-drive Full scan with whole-drive Full scans, a scan of one folder with scans of that folder). It
  shows the change in data found, files, space on disk, and the used and free space Windows reported, and lists the
  folders that grew and shrank most, with before and after sizes. It says when the excluded folders were not the
  same, because that changes the figures. The first scan of a kind says there is nothing to compare yet.
- **Folders that appear or disappear from the list are not guessed at.** The comparison covers each scan's 200 largest
  folders. A folder that is in only one of the two lists is shown as "new among the largest folders" or "no longer
  among the largest folders" with a lower bound ("at least"), measured against the smallest folder the other scan
  kept; a folder whose bound says nothing is left out.
- **Earlier scans** lists up to 20 scans (date, folder and mode, data found, free space then).
- **It is optional.** **Remember finished scans on this PC** in *Scan scope & exclusions* (on by default) stops new
  scans being stored. It does not delete what is already kept, and a damaged history file does not switch it back on.
- **It stays on this PC.** `scan-history.json` in DriveScope's app-data folder holds folder paths, so **Clear history**
  (two clicks, no dialog) removes one drive's summaries, and nothing is uploaded. The file is written through a
  temporary file and a rename; a damaged file is kept as `scan-history.json.bad` and history starts again instead of
  failing. If a summary cannot be written the block says so and the scan itself is unaffected.

### Folder tree, instant drill-down and a map

- **Opening a folder no longer starts a scan.** A finished Full scan now carries the folder tree it already built
  (every folder of 1 MiB or more, at most 20,000, the largest kept when a drive has more). In the **Folders** tab,
  **Explore scan folder** and every folder name open that folder at once: its subfolders, the scan's largest files in
  it, and two summary rows (its other files, and subfolders too small to list) that make the rows add up to the
  folder's size. Breadcrumbs, **Open in Explorer** and the Folders tab's other controls carry over.
- **Review every file here** is the exact review (a scan of just that folder, with checkboxes for the files that can be
  recycled), as opening a folder used to be. Files in the instant view are for review only: nothing can be selected
  there, so nothing about recycling changed.
- **New Map tab.** The same tree as a treemap: each tile is a folder (or one of the scan's large files, or the rest of
  a folder's own files), sized by the space it uses, at most 60 per level plus a tile for the smaller ones. Click a
  folder tile to open it; click a file tile to show it in Explorer. Tiles are real buttons with names such as
  "Media, 24.0 MB, 35%", in size order for the Tab key, with a dashed edge on folders whose contents were not read
  in full. Tiles too small to see are not drawn (they would be invisible tab stops); the note under the map says
  how many, and the Folders tab lists them. The map and the Folders tab share one location.
- **Only Full scans have a tree.** A Quick scan does not read folders in full, so its Map tab says to run a Full scan.
  Both scan engines build the same tree (checked folder by folder on a real 455,000-file drive: 5,151 of 5,152
  folders identical; the one difference is the known `pagefile.sys` gap in the compatibility scanner). Hardlinked
  files keep their bytes at the same name in the tree as in every other figure.
- **Measured size and cost.** The system drive (1.06 million files in 229,000 folders) gives 12,776 tree folders and
  608 KB of data; the 455,000-file drive gives 5,152 folders and 183 KB. Scan time with and without the tree was within
  the run-to-run noise of a live drive (6.4 to 10.3 s on the system drive). On NTFS and ReFS the fast scanner already
  kept every folder until the end for hardlink counting, so the tree adds no retention there; on FAT and exFAT it now
  keeps them as well when a tree is asked for.
- After files are moved to the Recycle Bin the tree's sizes stay as scanned and are marked partial, like the other
  folder figures.

### Safer cleanup

- **More places are protected.** Besides Windows, Program Files, ProgramData, AppData and the Recycle Bin,
  DriveScope now refuses folders named `.git`, `.ssh`, `.gnupg`, `.aws`, `.azure` and `.kube`, the folders left
  by Windows upgrades and resets (`Windows.old`, `$WINDOWS.~BT`, `$WINDOWS.~WS`, `$SysReset`, `Recovery`), and
  files that look like secrets (`.env`, `.env.*`, `id_rsa`, `id_ed25519` and their `.pub` files, `*.kdbx`, `*.pfx`,
  `*.p12`). A Git pack file over 200 MB used to be offered for the Recycle Bin. Such rows now show a
  **Protected** tag, their checkbox is off, and the tooltip says why.
- **Hardlinked names cannot be recycled.** Moving one name of a file that has other names frees no space, and
  the other names keep the file alive, so the checkbox is off and the row says so. If a second name appears
  after the scan, the cleanup step notices and leaves the file alone.
- **"Select visible files" only takes files that can actually be recycled**, instead of picking every row and
  failing at the end.
- **The confirmation shows the total size**, and adds a line when selected files are in a OneDrive folder:
  moving them to the Recycle Bin also removes them from OneDrive online.
- **A result card replaces the one-line message.** It shows how many files and how much data were moved, the
  free space on the drive before and after, the Recycle Bin size before and after, and every file that was not
  moved with the reason. It says plainly that free space only rises when you empty the Recycle Bin in Windows.
  If the bin did not grow by the number of files moved, the card warns that some may not have gone there.
  **Open Recycle Bin** opens Windows' own Recycle Bin window.
- **If Windows will not take a file** (the Recycle Bin is turned off for the drive, or too small for the file)
  DriveScope says so and says whether the file is still in place. It never deletes anything permanently.
- **The Recycle Bin size appears in "Where the space went"** after a whole-drive Full scan, as Windows reports it.
- **A local cleanup log.** Every cleanup writes one line per file (time, path, size, outcome) to
  `cleanup-journal.jsonl` in DriveScope's app-data folder, flushed to disk at the start and end of each batch.
  It stays on this PC, is kept to about 10 MB (one archive file), and **Show cleanup log** reveals it. If the log
  cannot be written, the cleanup still proceeds and the result card says so.

## [1.4.0] - 2026-11-19

Minor release: new capabilities, no breaking changes, installs over 1.3.1.

### Faster scanning

- **Native scan helper.** Scans now run in a small Rust helper (`drivescope-scan.exe`) that reads each
  folder's listing in bulk and never opens a file; on a 300,000-file test tree it was about 8.5 times
  faster than the JavaScript scanner. It has the same read-only rules, scope and exclusion handling,
  and a source-level test fails the build if it ever gains a write, delete, rename or file-open call.
- **Automatic fallback.** If the helper is missing or cannot start, the original JavaScript scanner
  runs and the scan scope note says "Compatibility scanner".
- **Other file systems.** The helper falls back to simpler directory listings on volumes that refuse
  the extended one. Tested on mounted UDF and CDFS discs and on a network path (this computer's own
  administrative share). exFAT and FAT32 are tested on virtual disks of each, built in CI (attaching a
  virtual disk needs administrator rights, so the test is skipped in an ordinary shell). Hardlink
  detection needs file IDs, so it runs on NTFS and ReFS only.
- **Cloud-only files.** OneDrive-style online-only files are shown with a **Cloud only** tag, counted
  separately, left out of scanned totals, and cannot be selected for the Recycle Bin (removing one would
  delete the cloud copy). The fast scanner reads the file attributes; the compatibility scanner, which
  cannot, takes a file with a size but no space allocated on disk, inside a cloud-sync folder, to be
  online-only (a tiny local file kept inside its directory record is then wrongly called cloud-only,
  which only keeps it out of the totals and the Recycle Bin).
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
- **Cloud-sync folders are read by both scanners.** Windows lists OneDrive and Phone Link folders as
  links although they are ordinary folders. The compatibility scanner used to skip them (about 9,000
  files on a real Windows 11 profile); both scanners now ask for each entry's real type, skip genuine
  links and read the rest. On that profile (547,000 files, 8,958 of them online-only) the two scanners
  give identical file, folder, skipped and link counts.
- **One known difference, now explained.** Packaged apps (Microsoft Store and MSIX) get virtual
  `Packages\…\LocalCache` folders where Windows shows the same file under a second path. Both paths
  report the same file ID and a link count of 1. The fast scanner compares file IDs and counts the file
  once; the compatibility scanner only compares names of files that report more than one link, to keep
  its memory flat, so it counts both: 376 files and 80 MB of 61.7 GB (0.13 %) on that profile.
  System files that Windows refuses to stat, such as `pagefile.sys`, are counted by the fast scanner
  (it reads their size from the folder listing) and reported as skipped by the compatibility scanner.
- **Equal-sized files keep a stable order.** In the largest-files list, files of the same size are now
  ordered by path in both scanners (the JavaScript scanner used to keep whichever it met first, and
  sorted by locale), so which of many same-sized files make the list no longer depends on scan order.
- **Network paths and mounted folders get hardlink counting.** The fast scanner judged the file system
  by drive letter, so a `\\server\share` path or a folder mounted without a letter lost hardlink
  detection (36 MB of one Windows folder counted twice when scanned through a share). It now asks the
  opened folder, and falls back from the extended listing to a file-ID-only listing before the basic
  one. Tested through this computer's own administrative share; no remote server was available.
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
- **Licensed under Apache-2.0** (`LICENSE`, `NOTICE`; `license` fields in `package.json` and the helper's
  `Cargo.toml`).
- The installer test scripts read the version from `package.json` instead of hard-coding it.

[Unreleased]: https://github.com/SanX4/DriveScope/compare/v1.8.1...main
[1.8.1]: https://github.com/SanX4/DriveScope/compare/v1.8.0...v1.8.1
[1.8.0]: https://github.com/SanX4/DriveScope/compare/v1.7.0...v1.8.0
[1.7.0]: https://github.com/SanX4/DriveScope/compare/v1.6.1...v1.7.0
[1.6.1]: https://github.com/SanX4/DriveScope/compare/v1.6.0...v1.6.1
[1.6.0]: https://github.com/SanX4/DriveScope/compare/v1.5.0...v1.6.0
[1.5.0]: https://github.com/SanX4/DriveScope/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/SanX4/DriveScope/tree/v1.4.0
