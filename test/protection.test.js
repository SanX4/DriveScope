'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {protectedReason, refusalReason, HARDLINK_NOTE} = require('../crates/drivescope-tauri/ui/protection');
const protectedPath = p => protectedReason(p) !== null;
// The Rust side (crates/drivescope-tauri/src/protect.rs) applies the same rule to the same cases: test/vectors/protection.json.
const vectors = require('./vectors/protection.json');

test('the shared vectors give the same answer in the page and in the cleanup step', () => {
  for (const {path, reason} of vectors) assert.equal(protectedReason(path), reason, path);
});

test('protected places name their reason, whatever the case or slash direction', () => {
  const cases = [
    ['C:\\Windows\\System32\\drivers\\x.sys', 'a Windows system folder'],
    ['c:/WINDOWS/x.dll', 'a Windows system folder'],
    ['D:\\Windows.old\\Users\\a\\b.docx', 'a previous Windows installation'],
    ['E:\\$WINDOWS.~BT\\Sources\\install.esd', 'Windows upgrade files'],
    ['C:\\$Recycle.Bin\\S-1-5-21-1\\$R123.mkv', 'the Recycle Bin'],
    ['C:\\Program Files (x86)\\App\\app.dll', 'an installed-program folder'],
    ['C:\\Users\\me\\AppData\\Local\\x.db', 'application data'],
    ['D:\\code\\proj\\.git\\objects\\pack\\pack-1.pack', 'a Git repository'],
    ['C:\\Users\\me\\.ssh\\known_hosts', 'SSH keys'],
    ['C:\\Users\\me\\.aws\\credentials', 'cloud credentials'],
    ['C:\\Users\\me\\notes\\.env', 'an environment (secrets) file'],
    ['C:\\Users\\me\\notes\\.env.production', 'an environment (secrets) file'],
    ['C:\\Users\\me\\keys\\id_ed25519.pub', 'an SSH key'],
    ['C:\\Users\\me\\vault.KDBX', 'a password or certificate file'],
    ['C:\\Users\\me\\cert.pfx', 'a password or certificate file'],
    ['C:\\pagefile.sys', 'a file in the drive root']
  ];
  for (const [p, why] of cases) assert.equal(protectedReason(p), why, p);
});

test('ordinary files are not protected, and near-miss names are matched exactly', () => {
  for (const p of ['C:\\Users\\me\\Videos\\movie.mkv', 'D:\\Games\\big.pak', 'C:\\Program Files Extra\\a.bin', 'C:\\Users\\me\\gitlab\\a.zip',
    'C:\\Users\\me\\.environment.txt', 'C:\\Users\\me\\my.kdbx.txt', 'C:\\Users\\me\\id_rsa_notes.txt', 'D:\\Backups\\recovery-notes.txt'])
    assert.equal(protectedReason(p), null, p);
  assert.equal(protectedPath('D:\\Games\\big.pak'), false);
  assert.equal(protectedPath('C:\\Windows\\x.dll'), true);
});

test('paths that are not drive paths are left to the other checks, and non-strings are refused', () => {
  assert.equal(protectedReason('\\\\server\\share\\Windows\\x'), null);
  assert.equal(protectedReason('relative\\Windows\\x'), null);
  assert.equal(protectedReason(undefined), 'not a file path');
  assert.equal(protectedReason(42), 'not a file path');
});

test('a row is refused for being cloud-only, hardlinked or protected, in that order, and otherwise offered', () => {
  const ok = {path: 'D:\\Videos\\a.mkv', links: 1};
  assert.equal(refusalReason(ok), null);
  assert.equal(refusalReason({path: ok.path}), null);
  assert.match(refusalReason({...ok, cloud: true, links: 3}), /^Cloud-only/);
  assert.equal(refusalReason({...ok, links: 2}), HARDLINK_NOTE);
  assert.match(refusalReason({path: 'D:\\code\\.git\\pack.pack', links: 1}), /^Protected: a Git repository\. /);
  assert.equal(refusalReason({path: 'C:\\Windows\\a.dll', links: 2}), HARDLINK_NOTE);
});

