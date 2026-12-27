# Security policy

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private reporting instead:
[Report a vulnerability](https://github.com/SanX4/DriveScope/security/advisories/new).

Say what an attacker can do, how to reproduce it, and your DriveScope and Windows versions. This is
a small project, so there is no promised response time.

## Supported versions

Only the latest release gets fixes.

## What matters most

- A scan that reads file contents, or writes, renames, moves, deletes or changes attributes of
  anything. The scan engine (`crates/drivescope-scan`) opens folders only, to list them; a test checks
  its source for forbidden calls.
- Cleanup that acts on a file that was not selected, was changed after the scan, or is in a protected
  place.
- A report that overwrites an existing file.
- A setup program or uninstaller that touches files it does not own.
- An update that installs a file other than the one in this project's release, or without your say.
- Acting on a path that the current scan did not produce.
- The server for AI assistants (`--mcp`) changing anything, or reading what is inside a file.

## Good to know

- DriveScope has no accounts, server, telemetry or uploads. It goes online only to ask GitHub for its latest
  version and, when you press **Update now**, to download it. It checks the size and SHA-256 that GitHub gives.
- With `--mcp` it answers an AI assistant on standard input and output. It opens no port, and it only runs when a
  program on your PC starts it. File names it passes on can hold text written by others, meant to mislead an
  assistant; the instructions it sends say to treat names as data.
- It runs with your own rights and does not ask for administrator rights.
- Exported reports, the scan history and the cleanup log contain file and folder paths. History and
  log stay in `%APPDATA%\DriveScope`.
- Releases are not code-signed. Check downloads against `SHA256SUMS.txt` from the release.
