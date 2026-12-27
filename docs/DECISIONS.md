# DriveScope decisions

Short records of choices that shape the program. A changed decision gets a new entry that replaces
the old one.

## 1. The Recycle Bin is the only way out
DriveScope can move files you select to the Recycle Bin, after you confirm. It has no permanent
delete and no empty-the-bin button, so every mistake can be undone in Windows.

## 2. Scanning never opens a file
Names, sizes, dates and attributes come from folder listings. What is inside a file is not needed to
say what fills a drive, and not reading it is a promise that is easy to check.

## 3. One scan engine, in Rust
It asks Windows for whole folder listings at once and runs inside the program. The tests compare it
with a plain walk of the same folders that shares no code with it.

## 4. Folder scans, not the file table of the drive
Reading the NTFS file table directly would be faster and needs administrator rights. DriveScope scans
folders and runs with your own rights.

## 5. Not certain means not ticked
Files in Windows and program folders, cloud-only files, files with several names and files that look
like secrets are shown and cannot be recycled. A file that changed since the scan stays where it is.

## 6. Commands are shown, not run
**Explained** gives the official way to shrink something and copies the command. It runs nothing and
opens only a fixed list of Windows pages.

## 7. Tauri instead of Electron
Replaced by 8. The page the window showed moved to the WebView2 runtime that is part of Windows, which took the
setup program from 112 MB to 1.9 MB (1.7.0).

## 8. A native window, drawn by Slint
The program draws its own window, so no browser processes run beside it. In a measurement on one
computer an idle window took 15.8 MB of memory, against 101 MB for 1.7.0 with WebView2. The setup
program is larger for it, about 3.6 MB. It is the released program from 1.8.0 on.

## 9. One language, one edition
The earlier edition, its page and every script in JavaScript are gone. The program is Rust and Slint, and
the scripts around it are PowerShell, which every Windows PC has. Building needs no second toolchain, and
a safety rule exists in one place.

## 10. Rounded, quiet, and one accent colour
Panels lie on a plain background and are told apart by shade, not by lines. The earlier pure black
look had more contrast than a window full of lists needs.

## 11. Apache-2.0
Anyone may use the code, also in closed programs. Code from projects under the GPL or AGPL is
therefore not taken in.

## 12. Updates are offered, not forced
DriveScope asks GitHub which version is the latest and says so. It downloads and installs only after a
click, and the question can be turned off. It uses the HTTP client of Windows, so no network library is
built in, and there is no update server to run.

## 13. A setup program of our own
Setup is one script, `installer/DriveScope.nsi`, instead of a bundler's template. It asks where to install,
says why a folder will not do, never closes a running DriveScope, and leaves files alone that it did not
put there.

## 14. An assistant may look, not touch
AI assistants get the same results as the window, through a server in the same program, so there is
nothing more to install and one set of rules. It has no tool that changes a file, not even one that asks
first: a person decides in DriveScope's window, where the checks before recycling are. It is written by
hand on standard input and output, because what it needs of the protocol is small and a library is not.
