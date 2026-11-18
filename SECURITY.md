# Security policy

DriveScope is a local, read-only Windows storage inspector. It has no accounts, backend,
telemetry, uploads or auto-update.

## Reporting a vulnerability

Please do not open a public issue for a security problem. Use GitHub's private reporting:
**Security → Report a vulnerability** on this repository, and include the DriveScope version,
your Windows version and steps to reproduce.

## What is in scope

- Anything that makes a scan read file contents, write, rename, move, delete or change attributes
  of scanned files. This includes the native scan helper (`native/drivescope-scan`), which must open
  directories only, for listing, and never a file; a test checks its source for forbidden calls.
- The helper process boundary: it is started from a fixed path inside the application folder, with
  no shell, and receives its scan request on standard input only.
- Recycle Bin cleanup acting on a file that was not selected, was changed after the scan, or sits in
  a protected location.
- Report export overwriting an existing file.
- Installer or uninstaller touching files it does not own.
- Renderer isolation (context isolation, sandbox, CSP) and the preload API surface.

## Supported versions

Only the latest release receives fixes.
