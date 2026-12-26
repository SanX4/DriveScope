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
  assert.deepEqual(Object.keys(files).sort(), ['engine.rs', 'lib.rs', 'main.rs', 'winfs.rs']);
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

test('a folder opened by file ID is used only when it is an ordinary folder at the expected path', () => {
  const body = code(files['engine.rs']);
  assert.ok(body.includes('sh.open_id(node).filter(|dir| is_linked(dir) == Some(false))'), 'the link and path check must follow every open by ID');
  // The other use reads a folder that passed this check during the scan, to name a hardlink's first copy.
  assert.equal([...body.matchAll(/\.open_id\(/g)].length, 3, 'the wrapper, the scan and the hardlink pass');
  const open = body.slice(body.indexOf('fn open_id'), body.indexOf('fn cancelled'));
  assert.ok(open.includes('node.id != 0'));
});

test('the OS surface is limited to directory listing, link detection and path/volume queries', () => {
  const body = code(files['winfs.rs']);
  const imports = [...body.matchAll(/^\s*fn (\w+)\(/gm)].map(m => m[1]).filter(n => /^(Nt|Rtl|Close|Get)/.test(n));
  assert.deepEqual(imports.sort(), ['CloseHandle', 'GetFileInformationByHandleEx', 'GetFinalPathNameByHandleW', 'GetVolumeInformationByHandleW', 'GetVolumeInformationW', 'NtCreateFile', 'NtQueryDirectoryFile', 'RtlNtStatusToDosError']);
});

test('the app runs the engine in-process from the committed sources, with the C runtime linked statically', () => {
  const root = path.resolve(__dirname, '..');
  const cargo = fs.readFileSync(path.join(root, 'src-tauri/Cargo.toml'), 'utf8');
  assert.ok(cargo.includes('drivescope-scan = { path = "../native/drivescope-scan" }'), 'the app depends on the engine crate by path');
  const release = fs.readFileSync(path.join(root, 'build/build-release.js'), 'utf8');
  assert.ok(release.includes("'--locked'"), 'release builds use the committed Cargo.lock');
  assert.ok(fs.existsSync(path.join(root, 'src-tauri/Cargo.lock')) && fs.existsSync(path.join(root, 'native/drivescope-scan/Cargo.lock')), 'Cargo.lock files are kept for reproducible builds');
  const cargoConfig = fs.readFileSync(path.join(root, '.cargo/config.toml'), 'utf8');
  assert.ok(/target-feature=\+crt-static/.test(cargoConfig), 'the C runtime must be linked statically so no redistributable is needed');
  assert.ok(release.includes('VCRUNTIME140'), 'the release build must verify the program has no VC++ runtime import');
  assert.ok(!/Cargo\.lock/.test(fs.readFileSync(path.join(root, '.gitignore'), 'utf8')), 'Cargo.lock must not be ignored');
});

test('the helper takes its scan from stdin only and has no network or process APIs', () => {
  for (const [name, text] of Object.entries(files)) {
    const body = code(text);
    for (const word of ['std::net', 'TcpStream', 'UdpSocket', 'std::process::Command', 'reqwest', 'hyper']) assert.ok(!body.includes(word), `${name} must not use ${word}`);
  }
});
