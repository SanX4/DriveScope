<p align="center">
  <img src="brand/png/drivescope-app-icon-256.png" width="128" height="128" alt="DriveScope icon: a disc split into four blue map blocks on a black tile">
</p>

<h1 align="center">DriveScope</h1>

<p align="center">
  <b>A free, open-source disk space analyzer for Windows, written in Rust.</b><br>
  It shows what is filling your drives, explains it in plain words, and is careful with your files.
</p>

<p align="center">
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-b7410e?style=flat-square&logo=rust">
  <img alt="Windows 10 and 11, 64-bit" src="https://img.shields.io/badge/Windows%2010%20%C2%B7%2011-x64-2f7bf5?style=flat-square">
  <img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-3a3a3a?style=flat-square">
  <img alt="Privacy: no uploads" src="https://img.shields.io/badge/privacy-no%20uploads-d69e2e?style=flat-square">
  <br>
  <a href="https://github.com/SanX4/DriveScope/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/SanX4/DriveScope?style=flat-square&label=release&color=2f5fb8"></a>
  <a href="https://github.com/SanX4/DriveScope/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/SanX4/DriveScope/total?style=flat-square&color=2f5fb8"></a>
  <a href="https://github.com/SanX4/DriveScope/actions/workflows/checks.yml"><img alt="Checks" src="https://img.shields.io/github/actions/workflow/status/SanX4/DriveScope/checks.yml?style=flat-square&label=checks"></a>
</p>

<p align="center">
  <a href="https://github.com/SanX4/DriveScope/releases/latest"><b>⬇ Download for Windows</b></a> ·
  <a href="#features">Features</a> ·
  <a href="#everything-in-the-box">Everything in the box</a> ·
  <a href="#careful-with-your-files">Your files</a> ·
  <a href="#under-the-hood">Under the hood</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="#contributing">Contribute</a>
</p>

<br>

<p align="center">
  <a href="docs/video/drivescope.mp4?raw=true"><img src="docs/images/drivescope.webp" alt="Moving preview of the DriveScope video: a drive is scanned, a folder is opened on the map, then the treemap, what changed since the last scan, two files selected for the Recycle Bin, and a Docker disk explained" width="100%"></a>
  <br>
  <a href="docs/video/drivescope.mp4?raw=true"><b>⬇ Download the video</b></a> <sub>(MP4, 31 seconds, 1.1 MB, no sound; the real app on a made-up drive)</sub>
</p>

<br>

<p align="center">
  <img src="docs/images/map.png" alt="DriveScope showing a demo drive as a sunburst map, with the drive at the left and the folders and their sizes at the right" width="100%">
  <br>
  <sub>A full scan of a drive, drawn as rings of folders.<br>
  Every picture here is the real app, showing a made-up drive.</sub>
</p>

<br>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>🗺️ See it at a glance</h3>
      Sunburst and treemap maps of your folders. After a full scan, opening a folder is instant.
    </td>
    <td width="25%" valign="top">
      <h3>💡 Explains the space</h3>
      Names caches, build output, virtual disks and old Windows files, and says how to shrink each one.
    </td>
    <td width="25%" valign="top">
      <h3>🛡️ Careful with files</h3>
      Scans never read file contents. The only change it can make is moving files you pick to the Recycle Bin.
    </td>
    <td width="25%" valign="top">
      <h3>🎒 Install or carry</h3>
      A small setup program that needs no administrator rights, or a single portable file.
    </td>
  </tr>
</table>

<br>

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/treemap.png" alt="The treemap of a demo drive: tiles for Games, Videos, Users, Photos and Backups sized by the space they use, with a list beside them" width="100%">
      <br>
      <sub>The same drive as tiles.</sub>
      <h3>Walk the map</h3>
      Switch between rings and tiles. Click a folder to go into it, use the path above the map to go back, and draw one to four levels of rings.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/overview.png" alt="The Overview page: free space, how much of the used space the scan accounts for, 10.9 GB of growth since the last scan and the folders behind it" width="100%">
      <br>
      <sub>Two scans, six demo days apart.</sub>
      <h3>See what changed</h3>
      Each scan is compared with the last one of the same kind. One bar shows what was added and freed, and the folders behind it.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/explained.png" alt="The Explained page: a Docker disk opened with its command and place, then Rust build files, a Linux disk and the npm cache, each with a size" width="100%">
      <br>
      <sub>The Explained page with one entry open.</sub>
      <h3>Know what you are looking at</h3>
      Each entry says what it is, whether it comes back, and the official way to free it. Commands are copied for you to run, never run for you.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/files.png" alt="The Files page: large files with their place, date, type and size, some marked Protected or Explained" width="100%">
      <br>
      <sub>Large files, biggest first.</sub>
      <h3>Find the big ones</h3>
      Files over 200 MB, with search, filters for type, size and age, and sorting. The folder button beside a file shows it in File Explorer.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/cleanup.png" alt="Two of three screen recordings selected, 19.1 GB together, with the Move to Recycle Bin button" width="100%">
      <br>
      <sub>Two recordings picked for the Recycle Bin.</sub>
      <h3>Clean up with a safety net</h3>
      Select files, confirm the total, and they go to the Recycle Bin. DriveScope then says what moved and what it left in place.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/folders.png" alt="The Folders page: large folders of the demo drive with their sizes" width="100%">
      <br>
      <sub>Large folders, with everything inside them counted.</sub>
      <h3>Look into any folder</h3>
      After a full scan every folder opens at once. <b>Review every file here</b> lists one folder down to its smallest file.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/applications.png" alt="The Applications page: two demo games with publisher, version and measured folder size" width="100%">
      <br>
      <sub>Applications on the chosen drive.</sub>
      <h3>Check your apps</h3>
      Desktop and Store apps with their sizes, and driver packages for review. Removing one is left to Windows.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/settings.png" alt="The Settings window: accent colour, size of everything, less movement, map style and rings" width="100%">
      <br>
      <sub>The Look page of Settings.</sub>
      <h3>Make it yours</h3>
      Five accent colours, a size from 75% to 200%, less movement, and what to show when a scan ends.
    </td>
  </tr>
</table>

### 🤖 Ask your AI assistant

"Check drive C and tell me what I can clean up." DriveScope is also an [MCP](https://modelcontextprotocol.io) server, so assistants such as Claude can scan with it, look into folders, see which programs you have not opened for long, and explain what can go. It only lets them look: there is no tool that deletes, moves or changes anything. [Set it up](docs/AI.md) (newer than 1.8.0; in the next release).

<br>

## Everything in the box

<table>
  <tr>
    <td width="33%" valign="top">
      <h4>🔎 Scanning</h4>
      Quick scan of personal folders · full scan · one folder only · folders to leave out, saved per drive · pause, resume and stop · links and junctions skipped
    </td>
    <td width="33%" valign="top">
      <h4>🗂️ Reviewing</h4>
      Large files and folders · file types · search, filters and sorting · sunburst · treemap · applications and drivers · each drive keeps its results while the app is open
    </td>
    <td width="33%" valign="top">
      <h4>🕓 History</h4>
      Up to 20 scan summaries per drive · comparison with the last scan · can be turned off or cleared
      <h4>🤖 AI assistants</h4>
      Read-only MCP server in the same program · instructions for agents
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <h4>♻️ Cleanup</h4>
      Recycle Bin only · size confirmation · files checked again before moving · protected places · cleanup log
    </td>
    <td width="33%" valign="top">
      <h4>📤 Export</h4>
      CSV report of the current view or selection · never overwrites a file
    </td>
    <td width="33%" valign="top">
      <h4>🖥️ Comfort</h4>
      Five accent colours · size from 75% to 200% · updates from inside the app · keyboard access · screen readers · follows reduced motion and high contrast
    </td>
  </tr>
</table>

<a id="how-to-use-it"></a>

## How to use it

1. Pick a drive on the left, choose **Full**, and press **Scan drive**.
2. Follow the largest folders on the **Map**, or open **Explained** to see what DriveScope recognised.
3. In **Files**, select what you no longer need, press **Move to Recycle Bin** and confirm. The space comes back when you empty the bin in Windows.

The [guide](docs/GUIDE.md) covers every page, the settings and the shortcuts.

## Careful with your files

A cleanup tool is one wrong click away from losing something, so nothing leaves your drive by surprise.

- Scanning reads **names, sizes and dates**, never what is inside a file.
- Nothing moves until you **select files and confirm**.
- Cleanup goes to the **Recycle Bin**. There is no permanent delete and no empty-the-bin button.
- A file that **changed since the scan** stays where it is.
- Files in **Windows, Program Files, AppData** and similar places, and files that look like secrets,
  are shown but cannot be recycled.
- **Nothing is uploaded.** There is no account and no telemetry. DriveScope goes online only to ask GitHub for
  its latest version, and to download it when you say so. **Settings > Updates** turns the question off.
- If **you** connect an [AI assistant](docs/AI.md), it reads names, sizes and dates through DriveScope, and what it
  reads goes to the company behind it. It cannot change anything with DriveScope.

The exact rules are in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md#cleanup).

## Download

Get DriveScope from the [latest release](https://github.com/SanX4/DriveScope/releases/latest). It needs
64-bit Windows 10 or 11.

| File | What it is |
|---|---|
| `DriveScope-<version>-Setup.exe` | Installs for your user, without administrator rights. You choose the folder and the shortcuts. Settings and history are in `%APPDATA%\DriveScope`; uninstalling keeps them. |
| `DriveScope-<version>-Portable.exe` | A single file that runs without installing. It uses the same settings folder. |
| `SHA256SUMS.txt` | Checksums of the files above. |

What changed in each version is in the [changelog](CHANGELOG.md).

> [!TIP]
> From 1.8.0 on, DriveScope tells you when there is a new version. **Update now** downloads it from GitHub,
> checks it, installs it and opens DriveScope again with a list of what is new. Coming from 1.7.0 or earlier,
> download the new version here once; your settings and scan history carry over.

> [!NOTE]
> The downloads are not code-signed, so Windows SmartScreen may warn the first time you run them
> ("More info", then "Run anyway"). To check a file against `SHA256SUMS.txt`, run
> `Get-FileHash` on it in PowerShell. If something breaks, please
> [report it](https://github.com/SanX4/DriveScope/issues/new/choose).

<a id="what-it-cannot-do-yet"></a>

### Known gaps

- Windows only, and no code signing. Tested on Windows 11, mostly on one computer.
- Network drives are not listed.
- The maps need a full scan.
- Scan speed has not been measured on a hard disk.
- The driver list is not a complete inventory of the Windows Driver Store.

The [full list](docs/LIMITATIONS.md) says exactly where the edges are.

## Under the hood

- **Small and native:** one program of about 12 MB, written in Rust, with a window drawn by [Slint](https://slint.dev). No browser runs behind it: an idle window took about 16 MB of memory where 1.7.0 took about 100 MB, measured on one computer.
- **A fast scan engine:** it asks Windows for whole folder listings at once. In one measurement a system drive with 843,000 files took about 5 seconds on an SSD; the first scan after a restart takes longer.
- **All Rust:** the scan, the file rules, the maps and the window are one program. The scripts that build and test it are PowerShell.
- **Tested:** the engine is compared with a plain walk of the same folders, the real window is used, resized and pulled about by a script, and setup is installed, updated, moved and removed for real on GitHub's machines.

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) describes the layout, [`docs/DESIGN.md`](docs/DESIGN.md) the look, [`docs/DECISIONS.md`](docs/DECISIONS.md) the choices behind both, and [`ROADMAP.md`](ROADMAP.md) what comes next.

## Build from source

You need Git, [Rust](https://rustup.rs) and the MSVC build tools with the Windows SDK.

```powershell
git clone https://github.com/SanX4/DriveScope.git
cd DriveScope
cargo run --release
```

The first build takes a few minutes. The program is then `target\release\DriveScope.exe`.

To make the setup program and the portable file in `release\`, you also need [NSIS](https://nsis.sourceforge.io):

```powershell
powershell -ExecutionPolicy Bypass -File installer\build.ps1
```

Run the tests with `cargo test --workspace`.

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says what to include and which
checks to run. A CSV report or a screenshot can show your file and folder names, so look at it before you post it.

## Security

Please report vulnerabilities privately; see [SECURITY.md](SECURITY.md).

## License and credits

DriveScope is licensed under the [Apache License, Version 2.0](LICENSE).
Copyright © 2026 The DriveScope authors.

It stands on [Slint](https://slint.dev), [tiny-skia](https://github.com/linebender/tiny-skia),
[AccessKit](https://github.com/AccessKit/accesskit), [trash](https://github.com/Byron/trash-rs) and the
[Inter](https://rsms.me/inter/) typeface. See [ATTRIBUTION.md](ATTRIBUTION.md) and [NOTICE](NOTICE). The full
licences of everything built in are in [`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt).

<sub>DriveScope is an independent project. It is not made, sponsored or endorsed by Microsoft.
"Windows" is a trademark of the Microsoft group of companies.</sub>
