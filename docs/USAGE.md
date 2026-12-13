# How to use DriveScope

Downloads are in the [README](../README.md#download). Close DriveScope before you update or uninstall it, and uninstall it from **Installed apps** in Windows; your settings and scan history stay on the PC.

## 1. Pick a drive and scan it

Choose a drive in the sidebar, choose a scan mode, then select **Scan drive**.

- **Quick scan** checks the files at the top of the drive and the usual personal folders, such as Downloads, Documents, Desktop, Pictures, Videos and Music.
- **Full scan** reads every folder your account can access. The map needs a Full scan.

You can pause or stop a scan. A stopped scan keeps its results and marks them as partial. DriveScope counts the folders it can't open and skips them. It also skips links and junctions.

To scan only one folder, or to leave folders out, open **Scan scope & exclusions**. DriveScope saves exclusions for each drive and applies them from the next scan.

## 2. Review large files and folders

The **Files** tab lists files over 200 MB, largest first, and keeps the largest 2,000. Search by name or path, filter by type, size or modification date, and change the sort order. Select a file name to show it in File Explorer.

The **Folders** tab lists large folders. A folder's size includes everything inside it, so parent and child rows overlap and should not be added together. After a Full scan, folders open at once. After a Quick scan, opening a folder scans that folder first.

## 3. See the layout on the map

After a Full scan, the **Map** tab shows the folders sized by the space they use. Select a folder to go into it. Use the path buttons above the map to go back.

You can switch between two styles. The sunburst draws one to four levels of folders as rings. In it you can also go up by selecting the centre or pressing Escape. The treemap shows one level at a time as tiles.

## 4. Find out what is using the space

The **Explained** tab picks out well-known space users among the scan results, for example package caches, build output, WSL and Docker disks, browser caches and old Windows files. Open an entry to see what it is and what you can do about it. Some entries give a command to copy, and some open the matching Windows page. DriveScope does not run the commands, and nothing on this tab deletes anything.

## 5. Check applications and drivers

The **Applications** tab lists desktop and Store apps installed on the selected drive. A size can be an estimate from Windows, a measurement from a Full scan, or unknown, and the list says which. Apps that share a folder can have overlapping sizes. If an app's install folder no longer exists, the entry says **Folder not found**.

To remove an app, select **Manage applications** and use the Windows uninstaller. The **Drivers** tab lists driver packages for review. It is not a full list of the drivers on your PC.

## 6. See what changed since the last scan

When a scan finishes, **Since the last scan** compares it with the previous scan of the same folder in the same mode. The headline says how much the total grew or shrank, and the bars show which folders changed most. A "≥" or "≤" means the folder grew or shrank by at least that much.

DriveScope keeps up to 20 scan summaries per drive on your PC, including folder names. To stop saving them, turn off **Remember finished scans on this PC** under **Scan scope & exclusions**. To remove the saved scans for one drive, select **Clear history** twice.

## 7. Free up space

Select files in the **Files** tab, then choose **Move to Recycle Bin**. To pick files from one folder, use **Review every file here**. A Windows dialog shows the total size and asks you to confirm. Afterwards DriveScope shows what moved and what it left in place.

Moving files to the Recycle Bin does not free space yet. Empty the bin in Windows to get the space back. If you move a file that is in a OneDrive folder, it is also removed from OneDrive online, and the confirmation says so.

## Export and zoom

**Export view CSV** saves all results that match the current filters. When you select files, the button changes to **Export selected CSV**. The report includes full paths, so check it before you share it. DriveScope will not overwrite an existing file.

Press **Ctrl** with **+** or **-** to change the interface size (75% to 200%), and **Ctrl+0** to reset it.
