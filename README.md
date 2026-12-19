<p align="center">
  <img src="brand/png/app-icon-256.png" width="128" height="128" alt="DriveScope icon: a disc split into blue map blocks on a black tile">
</p>

<h1 align="center">DriveScope</h1>

<p align="center">
  <b>A disk space analyzer for Windows, built with Tauri and Rust.</b><br>
  It shows what is filling your drives, explains it in plain words, and is careful with your files.
</p>

<p align="center">
  <img alt="Scanner written in Rust" src="https://img.shields.io/badge/scanner-Rust-b7410e?style=flat-square&logo=rust">
  <img alt="Windows 10 and 11, 64-bit" src="https://img.shields.io/badge/Windows%2010%20%C2%B7%2011-x64-2f7bf5?style=flat-square">
  <img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-3a3a3a?style=flat-square">
  <img alt="Privacy: no uploads" src="https://img.shields.io/badge/privacy-no%20uploads-d69e2e?style=flat-square">
  <br>
  <a href="https://github.com/SanX4/DriveScope/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/SanX4/DriveScope?style=flat-square&label=release&color=8c6a22"></a>
  <a href="https://github.com/SanX4/DriveScope/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/SanX4/DriveScope/total?style=flat-square&color=8c6a22"></a>
  <a href="https://github.com/SanX4/DriveScope/actions/workflows/ci.yml"><img alt="Checks" src="https://img.shields.io/github/actions/workflow/status/SanX4/DriveScope/ci.yml?style=flat-square&label=checks"></a>
</p>

<p align="center">
  <a href="https://github.com/SanX4/DriveScope/releases/latest"><b>⬇ Download for Windows</b></a> ·
  <a href="#features">Features</a> ·
  <a href="#everything-in-the-box">Everything in the box</a> ·
  <a href="#careful-with-your-files">Your files</a> ·
  <a href="#under-the-hood">Under the hood</a> ·
  <a href="#build-from-source">Build</a>
</p>

<br>

<p align="center">
  <img src="docs/images/main.png" alt="DriveScope showing a demo drive as a sunburst map, with the drive list at the side" width="100%">
  <br>
  <sub>A full scan of a drive, drawn as rings of folders.<br>
  Every picture here is the real app showing made-up demo drives and files.</sub>
</p>

<br>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>🗺️ See it at a glance</h3>
      Treemap and sunburst maps of your folders. After a full scan, opening a folder is instant.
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
      A setup program of about 2 MB that needs no administrator rights, or a single portable file.
    </td>
  </tr>
</table>

<br>

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/treemap.png" alt="The treemap of a demo user folder, with tiles for AppData, Videos and Downloads sized by the space they use" width="100%">
      <br>
      <sub>The treemap, one folder level at a time.</sub>
      <h3>Walk the map</h3>
      Switch between tiles and rings. Click a folder to go into it, use the path buttons to go back, and draw one to four levels of rings.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/since-last-scan.png" alt="Since the last scan: 9.5 GB of growth on a bar of the drive, the folders that grew and shrank most, and earlier scans" width="100%">
      <br>
      <sub>Two scans, six demo days apart.</sub>
      <h3>See what changed</h3>
      Each scan is compared with the last one of the same kind. One bar shows what was added and freed, and the folders behind it.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/explained.png" alt="The Explained tab: Docker and Linux disks, an old Windows version and Rust build files, each with a size and advice" width="100%">
      <br>
      <sub>The Explained tab with one entry open.</sub>
      <h3>Know what you are looking at</h3>
      Each entry says what it is, whether it comes back, and the official way to free it. Commands are copied for you to run, never run for you.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/files.png" alt="The Files tab: large files with their location, date and size, some marked Protected or Explained" width="100%">
      <br>
      <sub>Large files, biggest first.</sub>
      <h3>Find the big ones</h3>
      Files over 200 MB and large folders, with search, filters for type, size and age, and sorting. Click a name to see it in File Explorer.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/cleanup.png" alt="Two videos selected, with their total size and the Move to Recycle Bin button" width="100%">
      <br>
      <sub>Two recordings picked for the Recycle Bin.</sub>
      <h3>Clean up with a safety net</h3>
      Select files, confirm the total, and they go to the Recycle Bin. A result card shows what moved and what was left in place.
    </td>
    <td width="50%" valign="top">
      <img src="docs/images/applications.png" alt="The Applications tab: two demo games with publisher, version and measured folder size" width="100%">
      <br>
      <sub>Applications on the selected drive.</sub>
      <h3>Check your apps</h3>
      Desktop and Store apps with their sizes, and driver packages for review. Removing one is left to Windows' own uninstaller.
    </td>
  </tr>
</table>

<br>

## Everything in the box

<table>
  <tr>
    <td width="33%" valign="top">
      <h4>🔎 Scanning</h4>
      Quick scan of personal folders · full scan · one folder only · saved exclusions · pause, resume and stop · links and junctions skipped
    </td>
    <td width="33%" valign="top">
      <h4>🗂️ Reviewing</h4>
      Large files and folders · file types · search, filters and sorting · treemap · sunburst · applications and drivers
    </td>
    <td width="33%" valign="top">
      <h4>🕓 History</h4>
      Up to 20 scan summaries per drive · comparison with the last scan · can be turned off or cleared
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
      Pure black theme · zoom from 75% to 200% · keyboard access · follows reduced motion and high contrast
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/images/scan.png" alt="The drive summary with free space, large files and files scanned, above the Quick scan and Full scan switch and the Scan drive button" width="80%">
</p>

Step-by-step instructions are in [`docs/USAGE.md`](docs/USAGE.md).

## Careful with your files

A cleanup tool is one wrong click away from losing something, so the first rule of this project is
that nothing leaves your drive by surprise.

- Scanning reads **names, sizes and dates**, never what is inside a file.
- Nothing moves until you **select files and confirm**.
- Cleanup goes to the **Recycle Bin**. There is no permanent delete and no empty-the-bin button.
- A file that **changed since the scan** stays where it is.
- Files in **Windows, Program Files, AppData** and similar places, and files that look like secrets,
  are shown but cannot be recycled.
- Nothing is uploaded. There is no account and no telemetry.

The exact rules are in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md#cleanup).

## Download

Get the files from the [latest release](https://github.com/SanX4/DriveScope/releases/latest). They
need 64-bit Windows 10 or later with the Microsoft Edge WebView2 runtime, which is part of Windows 11 and of
updated Windows 10. If it is missing, the setup program downloads it from Microsoft.

| File | What it is |
|---|---|
| `DriveScope-<version>-Setup.exe` | Installs for your user, without administrator rights. You choose the folder and a desktop shortcut. |
| `DriveScope-<version>-Portable.exe` | A single file that runs without installing. |
| `SHA256SUMS.txt` | Checksums of the files above. |

> [!NOTE]
> The downloads are not code-signed, so Windows SmartScreen may warn the first time you run them
> ("More info", then "Run anyway"). To check a file against `SHA256SUMS.txt`, run
> `Get-FileHash` on it in PowerShell.

> [!IMPORTANT]
> DriveScope is developed and tested on Windows 11, mostly on one computer. Check what you select
> before you recycle it, and please [report what breaks](https://github.com/SanX4/DriveScope/issues).

### Known gaps

- Windows only.
- No code signing and no automatic updates.
- Network drives are not listed.
- The maps need a full scan.
- Scan speed has not been measured on a hard disk.
- The driver list is not a complete inventory of the Windows Driver Store.

## Under the hood

- **One small program:** a Rust scan engine that only lists folders (`native/drivescope-scan`), and a Tauri
  window drawn by the WebView2 runtime that is already in Windows. Tests compare the engine with a second
  scanner written independently in JavaScript.
- **A locked-down window:** the interface has a strict content security policy and a short list of commands,
  and every request is checked against the current scan.
- **Plain JavaScript interface:** no framework, and the maps are drawn by the app itself.
- **Tested:** about 180 unit tests, a check that drives the real app, and install and uninstall runs.

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) describes how it works.

## Build from source

You need Node.js, Git, the Rust toolchain and Visual Studio Build Tools (MSVC).

```powershell
npm ci
npm start
```

The installer and the portable file are built with:

```powershell
npm run build
```

`npm test`, `npm run test:rust` and `npm run verify-ui` run the checks. See [CONTRIBUTING.md](CONTRIBUTING.md).

## Security

Please report vulnerabilities privately; see [SECURITY.md](SECURITY.md).

## License and credits

DriveScope is licensed under the [Apache License, Version 2.0](LICENSE).

It is built with [Tauri](https://tauri.app) and [Rust](https://www.rust-lang.org). See
[ATTRIBUTION.md](ATTRIBUTION.md) and [NOTICE](NOTICE). What comes next is in
[ROADMAP.md](ROADMAP.md), and release notes are in [CHANGELOG.md](CHANGELOG.md).

<sub>DriveScope is an independent project. It is not made, sponsored or endorsed by Microsoft.
"Windows" is a trademark of the Microsoft group of companies.</sub>
