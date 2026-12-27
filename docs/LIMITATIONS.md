# What DriveScope cannot do yet

- Windows only, 64-bit. It has been developed and tested on Windows 11, mostly on one computer.
- Releases are not code-signed. Updates are checked against the SHA-256 that GitHub gives for the file, which does
  not help if somebody takes over the project's GitHub account.
- Versions before 1.8.0 do not know about updates: download the new version once by hand.
- Network drives are not listed, and only one drive is scanned at a time.
- DriveScope runs with your own rights. Folders your account cannot open are counted and skipped, so a
  scan finds less than Windows reports as used. **Overview** says how much of the used space the
  scan accounts for.
- A Full scan goes through folders; it does not read the NTFS file table. Speed has not been measured on
  a hard disk.
- Links and junctions are skipped, and so is one folder of Windows container images, because looking at
  it makes Windows use up gigabytes of its own memory. The result says so when that happens.
- The maps need a Full scan. A Quick scan covers only the top of the drive and the usual personal
  folders.
- A Full scan's folder tree keeps folders of 1 MB or more, at most 20,000. The rest of a folder's size is
  shown as "Smaller folders".
- **Files** lists the largest 2,000 files over 200 MB, and **Folders** up to 2,000 folders of 10 MB or
  more. To see small files, open one folder with **Review every file here**.
- Sizes are the lengths of files. Compressed and sparse files take less space on the drive than that.
- A comparison with the last scan knows only the 200 largest folders of each. A folder that is in one
  list and not in the other is shown with "≥" or "≤".
- Results of a scan are kept until DriveScope closes; after that only the summary in the history is
  left.
- Cleanup works on files, not on folders. Cloud-only files, files with several names, and files in
  Windows, Program Files, AppData and similar places cannot be recycled from DriveScope.
- When Windows cannot recycle a file, for example because the bin is off for that drive, the file should
  stay where it is. That comes from the code of the `trash` crate and has not been tried with the bin
  turned off.
- **Explained** knows a built-in list of places. A cache that is not on the list, or was moved somewhere
  else, is shown only as a folder.
- Application sizes can be the installer's estimate. Portable programs that Windows does not know about are
  not listed, and the driver list is not a full inventory of the Windows Driver Store.
- When a program was last opened is told only to [AI assistants](AI.md), and only for programs started from the Start
  menu, taskbar, desktop or File Explorer. Windows has no reliable date of last use for files and folders.
- DriveScope is in English. Text in Thai, Lao, Khmer, Burmese, Chinese and Japanese breaks between
  characters instead of between words where a line is wrapped.
