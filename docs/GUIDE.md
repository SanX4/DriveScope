# DriveScope guide

This guide describes DriveScope 1.8.0. Version 1.7.0 has the same main pages with a different look, and its settings are under **Scan scope & exclusions**.

Downloads are in the [README](../README.md#download). Close DriveScope before you run a downloaded setup or uninstall it, and uninstall it from **Installed apps** in Windows; your settings and scan history stay on the PC.

## 1. Pick a drive and scan it

![The map of a demo drive after a full scan](images/map.png)

Choose a drive on the left, choose **Quick** or **Full**, then press **Scan drive**.

- **Quick** checks the files at the top of the drive and the usual personal folders, such as Downloads, Documents, Desktop, Pictures, Videos and Music.
- **Full** reads every folder your account can access. The map needs a Full scan.

You can pause or stop a scan. A stopped scan keeps its results and marks them as partial. DriveScope counts the folders it can't open and skips them. It also skips links and junctions. Each drive keeps its results until you close DriveScope, so you can switch between drives.

To scan only one folder, or to leave folders out, open **Settings > Scanning**. The button then says **Scan folder**. DriveScope saves exclusions for each drive and applies them from the next scan.

## 2. Review large files and folders

**Files** lists files over 200 MB, largest first, and keeps the largest 2,000. Search by name or path, filter by type, size or modification date, and change the sort order. The folder button at the end of a row shows the file in File Explorer.

**Folders** lists large folders. A folder's size includes everything inside it, so parent and child rows overlap and should not be added together. After a Full scan, folders open at once. After a Quick scan, opening a folder scans that folder first.

## 3. See the layout on the map

After a Full scan, **Map** shows the folders sized by the space they use, and lists them beside it. Click a folder to go into it. Use the path above the map to go back.

You can switch between two styles. The sunburst draws one to four levels of folders as rings. In it you can also go up by clicking the centre or pressing Escape. The treemap shows one level at a time as tiles.

## 4. Find out what is using the space

![A Docker disk explained](images/explained.png)

**Explained** picks out well-known space users among the scan results, for example package caches, build output, WSL and Docker disks, browser caches and old Windows files. Open an entry to see what it is and what you can do about it. Some entries give a command to copy, and some open the matching Windows page. DriveScope does not run the commands, and nothing on this page deletes anything.

## 5. Check applications and drivers

**Applications** lists desktop and Store apps installed on the selected drive. A size can be an estimate from Windows, a measurement from a Full scan, or unknown, and the list says which. Apps that share a folder can have overlapping sizes. If an app's install folder no longer exists, the entry says **Folder not found**.

To remove an app, select **Open Installed apps** and use the Windows uninstaller. **Drivers** lists driver packages for review. It is not a full list of the drivers on your PC.

## 6. See what changed since the last scan

![The Overview page](images/overview.png)

When a scan finishes, **Since the last scan** on the **Overview** page compares it with the previous scan of the same folder in the same mode. The headline says how much the total grew or shrank, and the bars show which folders changed most. A "≥" or "≤" means the folder grew or shrank by at least that much.

DriveScope keeps up to 20 scan summaries per drive on your PC, including folder names. To stop saving them, turn off **Remember finished scans on this PC** in **Settings > History and data**. To remove the saved scans for one drive, press **Clear history** there twice.

## 7. Free up space

![Two files selected for the Recycle Bin](images/cleanup.png)

Select files in **Files**, then press **Move to Recycle Bin**. To pick files from one folder, use **Review every file here**. A Windows dialog shows the total size and asks you to confirm. Afterwards DriveScope shows what moved and what it left in place.

Moving files to the Recycle Bin does not free space yet. Empty the bin in Windows to get the space back. If you move a file that is in a OneDrive folder, it is also removed from OneDrive online, and the confirmation says so.

## Ask an AI assistant

An assistant such as Claude can scan with DriveScope and explain the results to you. It can only look. [AI.md](AI.md) says how to connect one and what it gets to see. This is newer than 1.8.0.

## Export

**Export view CSV** saves all results that match the current filters. When you select files, the button changes to **Export selected CSV**. The report includes full paths, so check it before you share it. DriveScope will not overwrite an existing file.

## Settings

Open them with the **Settings** button or **Ctrl+comma**.

- **Scanning:** what to scan, how much of it, the folders to leave out, and whether to scan as soon as DriveScope opens.
- **Look:** the accent colour, the size of everything, less movement, and the style of the map.
- **History and data:** scan history, the cleanup log and the folder where DriveScope keeps its files. Everything stays on this computer.
- **Updates:** whether DriveScope looks for new versions, a button to look now, and what this version brought.

## Updates

DriveScope asks GitHub for its latest version when it opens. When there is a newer one, a note appears at the bottom of the side panel. Click the note to read what the new version brings, or press **Update now** in it. DriveScope downloads the new version, checks it, closes, updates itself and opens again with a list of what is new.

It never installs in the middle of a scan or a cleanup: press **Restart** when the work is done. The results on screen need a new scan afterwards; settings, scan history and the cleanup log stay. The portable file replaces itself where it lies and keeps its name.

To stop DriveScope from asking, turn off **Look for new versions** in **Settings > Updates**. **Check now** still works.

## Shortcuts

| Keys | What they do |
|---|---|
| **Ctrl** with **+** or **-** | Everything larger or smaller (75% to 200%) |
| **Ctrl+0** | The normal size |
| **Ctrl+comma** | Settings |
| Arrow keys, **Enter**, **Escape** on the map | Move between folders, open one, go up |
| **Tab** | The next control |
