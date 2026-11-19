'use strict';
// Static guard for the native scan helper's read-only promise. It reads the Rust source, so it runs
// everywhere, with or without a built helper.
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const src = path.resolve(__dirname, '../native/drivescope-scan/src');
const files = Object.fromEntries(fs.readdirSync(src).filter(f => f.endsWith('.rs')).map(f => [f, fs.readFileSync(path.join(src, f), 'utf8')]));
// Strip comments and tests so documentation text cannot trip or hide a check.
const code = text => text.replace(/\/\/.*$/gm, '').split(/#\[cfg\(test\)\]/)[0];

test('the helper has exactly the expected source files', () => {
  assert.deepEqual(Object.keys(files).sort(), ['engine.rs', 'main.rs', 'winfs.rs']);
});

test('no write, delete, rename, copy, link or file-open API appears anywhere in the helper', () => {
  const forbidden = ['CreateFileW', 'CreateFileA', 'NtOpenFile', 'WriteFile', 'ReadFile', 'DeleteFile', 'RemoveDirectory', 'MoveFile', 'CopyFile', 'CreateHardLink', 'CreateSymbolicLink', 'SetFileInformationByHandle', 'SetFileAttributes', 'SetEndOfFile', 'NtSetInformationFile', 'DeviceIoControl', 'FSCTL_', 'FILE_GENERIC_WRITE', 'FILE_WRITE_DATA', 'FILE_APPEND_DATA', 'GENERIC_WRITE', 'GENERIC_READ', 'DELETE_ACCESS', 'std::fs', 'File::create', 'File::open', 'OpenOptions', 'remove_file', 'remove_dir', 'create_dir', 'fs::write', 'fs::rename', 'fs::copy'];
  for (const [name, text] of Object.entries(files)) {
    const body = code(text);
    for (const word of forbidden) assert.ok(!body.includes(word), `${name} must not use ${word}`);
  }
});

test('only winfs.rs contains unsafe code or OS bindings', () => {
  for (const name of ['engine.rs', 'main.rs']) {
    const body = code(files[name]);
    assert.ok(!/\bunsafe\b/.test(body), name + ' must not contain unsafe code');
    assert.ok(!body.includes('extern "system"'), name + ' must not declare OS bindings');
    assert.ok(!body.includes('#[link'), name + ' must not link OS libraries');
  }
});

test('the single open call is directory-only with list and read-attributes access', () => {
  const body = code(files['winfs.rs']);
  assert.equal([...body.matchAll(/NtCreateFile\(/g)].length, 2, 'one declaration and one call');
  assert.ok(body.includes('FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE,'));
  assert.ok(/FILE_DIRECTORY_FILE\s*\|/.test(body.slice(body.indexOf('SHARE_ALL,'), body.indexOf('SHARE_ALL,') + 400)), 'open options must include FILE_DIRECTORY_FILE');
  assert.ok(body.includes('FILE_OPEN_REPARSE_POINT'), 'links must be opened as links, never followed');
  assert.ok(body.includes('const FILE_OPEN: u32 = 1;'), 'disposition must be open-existing');
  assert.ok(!/FILE_(CREATE|OVERWRITE|SUPERSEDE|OPEN_IF)\b/.test(body));
});

test('the OS surface is limited to directory listing, link detection and path/volume queries', () => {
  const body = code(files['winfs.rs']);
  const imports = [...body.matchAll(/^\s*fn (\w+)\(/gm)].map(m => m[1]).filter(n => /^(Nt|Rtl|Close|Get)/.test(n));
  assert.deepEqual(imports.sort(), ['CloseHandle', 'GetFileInformationByHandleEx', 'GetFinalPathNameByHandleW', 'GetVolumeInformationByHandleW', 'GetVolumeInformationW', 'NtCreateFile', 'NtQueryDirectoryFile', 'RtlNtStatusToDosError']);
});

test('the packaged helper location matches what the app launches, and the build produces it first', () => {
  const root = path.resolve(__dirname, '..');
  const pkg = require('../package.json');
  const resource = pkg.build.extraResources.find(r => r.to === 'native/drivescope-scan.exe');
  assert.ok(resource, 'package.json must ship the helper as an extra resource');
  assert.equal(resource.from, 'native/drivescope-scan/target/release/drivescope-scan.exe');
  const main = fs.readFileSync(path.join(root, 'src/main.js'), 'utf8');
  assert.ok(main.includes("path.join(process.resourcesPath, 'native', 'drivescope-scan.exe')"), 'packaged app must launch the shipped resource');
  assert.ok(main.includes("'native', 'drivescope-scan', 'target', 'release', 'drivescope-scan.exe'"), 'development app must use the cargo output');
  const release = fs.readFileSync(path.join(root, 'build/build-release.js'), 'utf8');
  assert.ok(release.indexOf('buildNative();') < release.indexOf("build(['--win','--dir'"), 'the helper is built before packaging');
  assert.ok(release.includes("'--locked'"), 'release builds use the committed Cargo.lock');
  assert.ok(fs.existsSync(path.join(root, 'native/drivescope-scan/Cargo.lock')), 'Cargo.lock is kept for reproducible builds');
  const cargoConfig = fs.readFileSync(path.join(root, '.cargo/config.toml'), 'utf8');
  assert.ok(/target-feature=\+crt-static/.test(cargoConfig), 'the helper must link the C runtime statically so no redistributable is needed');
  assert.ok(release.includes('VCRUNTIME140'), 'the release build must verify the helper has no VC++ runtime import');
  assert.ok(!/Cargo\.lock/.test(fs.readFileSync(path.join(root, '.gitignore'), 'utf8')), 'Cargo.lock must not be ignored');
});

test('the helper takes its scan from stdin only and has no network or process APIs', () => {
  for (const [name, text] of Object.entries(files)) {
    const body = code(text);
    for (const word of ['std::net', 'TcpStream', 'UdpSocket', 'std::process::Command', 'reqwest', 'hyper']) assert.ok(!body.includes(word), `${name} must not use ${word}`);
  }
});
