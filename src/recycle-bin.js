'use strict';
// Read-only facts about the Recycle Bin: how much it holds on a drive. Windows answers through SHQueryRecycleBinW,
// reached with a PowerShell P/Invoke (the app already uses PowerShell for drive and application inventory).
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const execFileAsync = promisify(execFile);

// SHQUERYRBINFO has natural alignment on 64-bit Windows: 4 + 4 padding + 8 + 8 = 24 bytes (a byte-packed 20-byte
// layout makes SHQueryRecycleBinW answer E_INVALIDARG).
const SCRIPT = root => `
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class DriveScopeBin {
  [StructLayout(LayoutKind.Sequential)]
  public struct Info { public int cbSize; public long size; public long items; }
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  public static extern int SHQueryRecycleBinW(string root, ref Info info);
}
'@
$info = New-Object DriveScopeBin+Info
$info.cbSize = [Runtime.InteropServices.Marshal]::SizeOf([type][DriveScopeBin+Info])
$status = [DriveScopeBin]::SHQueryRecycleBinW('${root.replace(/'/g, "''")}', [ref]$info)
if ($status -ne 0) { throw "SHQueryRecycleBinW returned $status" }
@{bytes = $info.size; items = $info.items} | ConvertTo-Json -Compress
`;

async function defaultRun(script) {
  const {stdout} = await execFileAsync('powershell.exe', ['-NoProfile', '-NonInteractive', '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64')], {windowsHide: true, timeout: 20000});
  return stdout;
}
// {bytes, items} for the current user's Recycle Bin on the drive whose root is `root` (for example "C:\"), or null
// when Windows cannot say. Never throws: the figure is informational.
async function binInfo(root, run = defaultRun) {
  if (typeof root !== 'string' || !/^[A-Za-z]:\\$/.test(root)) return null;
  try {
    const parsed = JSON.parse(String(await run(SCRIPT(root))).trim());
    return Number.isFinite(parsed.bytes) && Number.isFinite(parsed.items) && parsed.bytes >= 0 && parsed.items >= 0 ? {bytes: parsed.bytes, items: parsed.items} : null;
  } catch {return null;}
}
// Did the Recycle Bin receive what a cleanup says it moved? `moved` is how many files went; `before`/`after` come from
// binInfo. 'unknown' when either figure is missing.
function checkBin(before, after, moved) {
  if (!before || !after || !moved) return 'unknown';
  return after.items - before.items >= moved ? 'ok' : 'short';
}
module.exports = {binInfo, checkBin, script: SCRIPT};
