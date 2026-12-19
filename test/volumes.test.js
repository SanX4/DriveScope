'use strict';
// Non-NTFS volumes. The native helper asks for NTFS/ReFS-only directory records and link information, which
// UDF, CDFS and often exFAT/FAT refuse; it must fall back instead of reporting every folder as unreadable.
//
// A standard user can mount a disc image, which gives a real non-NTFS volume without admin rights. Mounting
// adds a drive letter and may open an AutoPlay window on a desktop, so locally this is opt-in:
//   $env:DRIVESCOPE_TEST_ISO = '1'; npm test
// CI sets it. Skipped when the helper is not built.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {spawnSync} = require('node:child_process');
const {scan} = require('./helpers/reference/scanner');
const {scanNative} = require('./helpers/reference/native-engine');
const nativePath = path.resolve(__dirname, '../native/drivescope-scan/target/release/drivescope-scan.exe');
const skip = process.platform !== 'win32' ? 'Windows only'
  : !fsSync.existsSync(nativePath) ? 'native helper not built'
  : process.env.DRIVESCOPE_TEST_ISO !== '1' ? 'set DRIVESCOPE_TEST_ISO=1 to run (mounts a virtual drive)'
  : false;
const powershell = args => spawnSync('powershell.exe', ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', ...args], {encoding: 'utf8', windowsHide: true});
const quote = text => "'" + text.replace(/'/g, "''") + "'";

const FILES = [['a.txt', 1234], ['sub/b.bin', 5000], ['sub/deep/c.bin', 70000]];

// exFAT and FAT32 need a virtual disk (VHD), and attaching one needs an elevated shell, so this is a second opt-in:
//   (in an elevated PowerShell)  $env:DRIVESCOPE_TEST_VHD = '1'; node --test test/volumes.test.js
// CI runners are elevated and set it. A 128 MB expandable disk is created, formatted, scanned and deleted.
const elevated = process.platform === 'win32' && powershell(['-Command', '([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)']).stdout.trim() === 'True';
const skipVhd = skip === 'Windows only' || skip === 'native helper not built' ? skip
  : process.env.DRIVESCOPE_TEST_VHD !== '1' ? 'set DRIVESCOPE_TEST_VHD=1 in an elevated shell to run (attaches a virtual disk)'
  : !elevated ? 'attaching a virtual disk needs an elevated shell'
  : false;
const NAMES = [...FILES, ['ünïcode — naïve.txt', 321], ['sub/Mixed Case/Report (final) v2.docx', 4096], ['empty.dat', 0]];
for (const [name, format] of [['exFAT', 'exfat'], ['FAT32', 'fat32']]) {
  test(`both engines agree on a ${name} volume`, {skip: skipVhd}, async t => {
    const work = await fs.mkdtemp(path.join(os.tmpdir(), 'ds-vhd-'));
    const vhd = path.join(work, 'volume.vhd');
    t.after(async () => {
      powershell(['-Command', `Dismount-DiskImage -ImagePath ${quote(vhd)} -ErrorAction SilentlyContinue | Out-Null`]);
      await fs.rm(work, {recursive: true, force: true});
    });
    const made = powershell(['-File', path.join(__dirname, 'helpers', 'make-vhd.ps1'), '-Vhd', vhd, '-FileSystem', format]);
    const letter = (made.stdout || '').trim().split(/\s+/).pop();
    assert.match(letter, /^[A-Z]$/, 'creating the virtual disk failed: ' + made.stdout + made.stderr);
    const root = letter + ':\\';
    const options = {root, mode: 'full', minSize: 1, folderMinSize: 1};
    // Windows puts a few files of its own on a new volume (under System Volume Information), so measure what the
    // test adds rather than expecting the volume to hold only that.
    const before = await scan(options);
    for (const [file, bytes] of NAMES) {
      const target = path.join(root, file), folder = path.dirname(target);
      // A drive root already exists, and Windows refuses mkdir on it even with `recursive`.
      if (folder !== path.parse(folder).root) await fs.mkdir(folder, {recursive: true});
      await fs.writeFile(target, Buffer.alloc(bytes, 7));
    }
    const js = await scan(options);
    const native = await scanNative({...options, nativePath});
    const added = new Set(NAMES.map(([file]) => path.join(root, file)));
    const unexpected = js.results.filter(r => !added.has(r.path)).map(r => `${r.path} (${r.size})`);
    assert.equal(js.files - before.files, NAMES.length, 'files added; others on the volume: ' + unexpected.join(', '));
    assert.equal(js.bytes - before.bytes, NAMES.reduce((sum, [, bytes]) => sum + bytes, 0), 'bytes added');
    // No folder the test made may be reported unreadable (folders Windows protects may be).
    for (const f of native.folderResults.filter(f => /^[A-Z]:\\(sub|ünïcode)/.test(f.path))) assert.equal(f.partial, false, f.path + ' was not read completely');
    for (const key of ['files', 'folders', 'bytes', 'skipped', 'links', 'hardlinks', 'largeCount', 'largeBytes', 'folderCount']) assert.equal(native[key], js[key], key);
    const rows = list => list.map(r => [r.path, r.size, r.modified]);
    assert.deepEqual(rows(native.results), rows(js.results), 'largest files, sizes and modified times');
    assert.deepEqual(native.folderResults.map(f => [f.path, f.size, f.files]), js.folderResults.map(f => [f.path, f.size, f.files]), 'folder totals');
  });
}

for (const [name, systems] of [['UDF', 4], ['CDFS (ISO 9660 + Joliet)', 3]]) {
  test(`both engines agree on a ${name} volume`, {skip}, async t => {
    const work = await fs.mkdtemp(path.join(os.tmpdir(), 'ds-volume-'));
    const iso = path.join(work, 'volume.iso');
    t.after(async () => {
      powershell(['-Command', `Dismount-DiskImage -ImagePath ${quote(iso)} -ErrorAction SilentlyContinue | Out-Null`]);
      await fs.rm(work, {recursive: true, force: true});
    });
    for (const [file, bytes] of FILES) {
      const target = path.join(work, 'source', file);
      await fs.mkdir(path.dirname(target), {recursive: true});
      await fs.writeFile(target, Buffer.alloc(bytes, 7));
    }
    const made = powershell(['-File', path.join(__dirname, 'helpers', 'make-iso.ps1'), '-Source', path.join(work, 'source'), '-Iso', iso, '-FileSystems', String(systems), '-Label', 'DSTEST']);
    assert.equal(made.status, 0, 'building the disc image failed: ' + made.stderr);
    const mounted = powershell(['-Command', `Mount-DiskImage -ImagePath ${quote(iso)} | Out-Null; (Get-DiskImage -ImagePath ${quote(iso)} | Get-Volume).DriveLetter`]);
    const letter = (mounted.stdout || '').trim();
    assert.match(letter, /^[A-Z]$/, 'mounting the disc image failed: ' + mounted.stderr);
    const root = letter + ':\\';

    const js = await scan({root, mode: 'full', minSize: 1, folderMinSize: 1});
    const native = await scanNative({root, mode: 'full', minSize: 1, folderMinSize: 1, nativePath});
    assert.equal(js.files, 3);
    assert.equal(js.bytes, 1234 + 5000 + 70000);
    assert.equal(native.skipped, 0, 'no folder may be reported unreadable');
    for (const key of ['files', 'folders', 'bytes', 'skipped', 'links']) assert.equal(native[key], js[key], key);
    assert.deepEqual(native.results.map(r => r.name).sort(), js.results.map(r => r.name).sort());
  });
}
