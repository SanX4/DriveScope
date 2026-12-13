# Security policy

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private reporting instead:
[Report a vulnerability](https://github.com/SanX4/DriveScope/security/advisories/new).

Say what an attacker can do, how to reproduce it, and your DriveScope and Windows versions. This is
a small project, so there is no promised response time.

## What is in scope

- Anything that makes a scan read file contents, write, rename, move, delete or change attributes
  of scanned files. This includes the native scan helper (`native/drivescope-scan`), which must open
  directories only, for listing, and never a file; a test checks its source for forbidden calls.
- The helper process boundary: it is started from a fixed path inside the application folder, with
  no shell, and receives its scan request on standard input only.
- Recycle Bin cleanup acting on a file that was not selected, was changed after the scan, or sits in
  a protected location.
- Report export overwriting an existing file.
- The installer or uninstaller touching files it does not own.
- Renderer isolation (context isolation, sandbox, CSP) and the preload API surface.

## Supported versions

Only the latest release gets fixes.

## Good to know

- DriveScope has no accounts, backend, telemetry, uploads or automatic updates.
- Releases are not code-signed. Check downloads against `SHA256SUMS.txt` from the release.
- Exported reports and the scan history contain file and folder paths.
