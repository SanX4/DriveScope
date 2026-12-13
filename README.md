<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/svg/lockup-horizontal-dark.svg">
    <img src="brand/svg/lockup-horizontal-light.svg" alt="DriveScope" width="320">
  </picture>
</h1>

DriveScope is a Windows app that shows what is taking up space on your drives. It finds large files and folders, maps them, explains well-known space users such as caches and virtual disks, and shows what changed since your last scan. It runs on your PC and uploads nothing.

[Download](#download-and-install) · [How to use it](#how-to-use-it) · [Privacy and safety](#privacy-and-safety) · [Build from source](#build-from-source)

![DriveScope showing a demo drive as a sunburst map, with the drive list on the left](docs/screenshots/hero.png)

All screenshots here use made-up demo data.

## What it does

- Scans one local or removable drive, or a single folder on it.
- Lists large files (more than 200 MB) and large folders, with search, filters and sorting.
- Draws the folders as a treemap or a sunburst after a Full scan.
- Explains common space users and how to shrink them.
- Lists the applications and driver packages that Windows has registered on the drive.
- Compares each scan with the previous one of the same kind.
- Moves files you select to the Recycle Bin, after you confirm.
- Exports results as a CSV report.

## Download and install

Get the latest version from the [Releases page](https://github.com/SanX4/DriveScope/releases/latest). There are two builds for 64-bit Windows.

| File | What you get |
| --- | --- |
| `DriveScope-<version>-Setup.exe` | An offline installer for your Windows account. You choose the folder. It adds a Start menu entry and, if you like, a desktop shortcut. |
| `DriveScope-<version>-Portable.exe` | A single file that runs without installing. |

Both builds use the same DriveScope settings for your Windows account. You don't need Node.js, an account or administrator rights. DriveScope does not update itself, so download new versions from the same page.

### The Windows warning

The files are not code-signed, so Windows may show a SmartScreen warning ("Windows protected your PC") the first time you run one. Before you continue, you can compare the file's checksum with `SHA256SUMS.txt` from the same release. Run this in PowerShell, in the folder you downloaded to:

```powershell
Get-FileHash .\DriveScope-*.exe -Algorithm SHA256
```

If it matches and you want to run the file, choose **More info**, then **Run anyway**.

### Installing, updating and removing

- Choose an empty folder, or the folder where DriveScope is already installed.
- Close DriveScope before you update or uninstall it. Setup will not close it for you.
- Uninstall from **Installed apps** in Windows. Your settings and scan history stay on the PC, and so do any files you added to or changed in the install folder.

## How to use it

### 1. Pick a drive and scan it

Choose a drive in the sidebar, choose a scan mode, then select **Scan drive**.

- **Quick scan** checks the files at the top of the drive and the usual personal folders, such as Downloads, Documents, Desktop, Pictures, Videos and Music.
- **Full scan** reads every folder your account can access. The map needs a Full scan.

You can pause or stop a scan. A stopped scan keeps its results and marks them as partial. DriveScope counts the folders it can't open and skips them. It also skips links and junctions.

![The drive summary above the Quick scan and Full scan switch and the Scan drive button](docs/screenshots/scan.png)

To scan only one folder, or to leave folders out, open **Scan scope & exclusions**. DriveScope saves exclusions for each drive and applies them from the next scan.

### 2. Review large files and folders

The **Files** tab lists files over 200 MB, largest first, and keeps the largest 2,000. Search by name or path, filter by type, size or modification date, and change the sort order. Select a file name to show it in File Explorer.

![The Files tab, where some files carry Protected and Explained tags](docs/screenshots/files.png)

The **Folders** tab lists large folders. A folder's size includes everything inside it, so parent and child rows overlap and should not be added together. After a Full scan, folders open at once. After a Quick scan, opening a folder scans that folder first.

### 3. See the layout on the map

After a Full scan, the **Map** tab shows the folders sized by the space they use. Select a folder to go into it. Use the path buttons above the map to go back.

You can switch between two styles. The sunburst, shown at the top of this page, draws one to four levels of folders as rings. In it you can also go up by selecting the centre or pressing Escape. The treemap shows one level at a time as tiles:

![The treemap of a demo user folder, with tiles for AppData, Videos, Downloads and other folders](docs/screenshots/map-treemap.png)

### 4. Find out what is using the space

The **Explained** tab picks out well-known space users among the scan results, for example package caches, build output, WSL and Docker disks, browser caches and old Windows files. Open an entry to see what it is and what you can do about it. Some entries give a command to copy, and some open the matching Windows page. DriveScope does not run the commands, and nothing on this tab deletes anything.

![The Explained tab with the Rust build files entry open, showing the cargo clean command and a Copy button](docs/screenshots/explained.png)

### 5. Check applications and drivers

The **Applications** tab lists desktop and Store apps installed on the selected drive. A size can be an estimate from Windows, a measurement from a Full scan, or unknown, and the list says which. Apps that share a folder can have overlapping sizes. If an app's install folder no longer exists, the entry says **Folder not found**.

To remove an app, select **Manage applications** and use the Windows uninstaller. The **Drivers** tab lists driver packages for review. It is not a full list of the drivers on your PC.

### 6. See what changed since the last scan

When a scan finishes, **Since the last scan** compares it with the previous scan of the same folder in the same mode. The headline says how much the total grew or shrank, and the bars show which folders changed most. A "≥" or "≤" means the folder grew or shrank by at least that much.

![Since the last scan, showing 9.5 GB of growth and the folders that grew and shrank most](docs/screenshots/since-last-scan.png)

DriveScope keeps up to 20 scan summaries per drive on your PC, including folder names. To stop saving them, turn off **Remember finished scans on this PC** under **Scan scope & exclusions**. To remove the saved scans for one drive, select **Clear history** twice.

### 7. Free up space

Select files in the **Files** tab, then choose **Move to Recycle Bin**. To pick files from one folder, use **Review every file here**. A Windows dialog shows the total size and asks you to confirm. Afterwards DriveScope shows what moved and what it left in place.

![Two videos selected, with the Move to Recycle Bin button at the bottom of the window](docs/screenshots/cleanup.png)

Moving files to the Recycle Bin does not free space yet. Empty the bin in Windows to get the space back. If you move a file that is in a OneDrive folder, it is also removed from OneDrive online, and the confirmation says so.

### Export and zoom

**Export view CSV** saves all results that match the current filters. When you select files, the button changes to **Export selected CSV**. The report includes full paths, so check it before you share it. DriveScope will not overwrite an existing file.

Press **Ctrl** with **+** or **-** to change the interface size (75% to 200%), and **Ctrl+0** to reset it.

## Privacy and safety

- DriveScope has no uploads, telemetry or account.
- Scanning lists folders and reads details such as names, sizes and dates. It does not read what is inside your files, and it does not change them.
- Cleanup happens only when you select files and confirm. It uses the Windows Recycle Bin. DriveScope has no permanent-delete button and no button to empty the bin. If Windows won't recycle a file, DriveScope tells you.
- Before moving a file, DriveScope checks it again. If it changed since the scan, it stays where it is.
- Some files are shown but can't be recycled here:
  - Anything in Windows, Program Files, ProgramData, AppData, the Recycle Bin, System Volume Information, or Windows upgrade and recovery folders such as `Windows.old`.
  - Files at the top of a drive.
  - Anything in a `.git`, `.ssh`, `.gnupg`, `.aws`, `.azure` or `.kube` folder.
  - Files that look like secrets, such as `.env` files, SSH keys, and `.kdbx`, `.pfx` or `.p12` files.
  - Online-only cloud files, and files with more than one hardlink name.
- On your PC, DriveScope keeps your settings, a log of each cleanup, and the scan history if it is turned on.

## Requirements

- 64-bit Windows 10 or later (the minimum for Electron, which DriveScope is built with). DriveScope is developed on Windows 11.
- A local or removable drive. Network drives are not listed.
- Windows PowerShell, which comes with Windows.

## Build from source

You need Node.js and npm. To build the fast scanner you also need Rust and the MSVC build tools (in Visual Studio Build Tools, choose "Desktop development with C++").

```powershell
npm ci
```

```powershell
cargo build --release --locked --manifest-path native/drivescope-scan/Cargo.toml
```

```powershell
npm start
```

Without the Rust helper, the app uses its JavaScript scanner and the tests that compare the two are skipped.

| Command | What it does |
| --- | --- |
| `npm test` | Runs the unit tests. |
| `npm run verify-ui` | Checks the interface in the real app, using temporary test files. Recycle calls and native dialog choices are simulated. |
| `npm run build` | Builds the Rust helper, the installer and the portable file into `release/`. |

[How DriveScope works](docs/how-it-works.md) covers the two scan engines, how sizes are counted, the exact cleanup rules and the installer checks.

## Help and more information

- Found a bug or have a question? [Open an issue](https://github.com/SanX4/DriveScope/issues). First check any screenshots and reports for personal file names.
- For security problems, follow [SECURITY.md](SECURITY.md) and don't open a public issue.
- Release notes are in [CHANGELOG.md](CHANGELOG.md).

## License

DriveScope is licensed under the [Apache License, Version 2.0](LICENSE). [NOTICE](NOTICE) lists third-party components, which keep their own licences. Contributions are accepted under the same licence.
