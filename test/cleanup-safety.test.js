'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const {protectedReason, refusalReason, HARDLINK_NOTE} = require('../src/protection');
const {validateRecycle, identity, protectedPath} = require('../src/file-actions');
const {exact} = require('../src/file-identity');
const {binInfo, checkBin, script} = require('../src/recycle-bin');
const {openJournal} = require('../src/cleanup-journal');

// A scratch folder next to the repository, not under %TEMP%: anything under AppData is protected on purpose.
async function scratch(t) {
  const root = await fs.mkdtemp(path.join(path.resolve(__dirname, '../..'), 'ds-cleanup-'));
  t.after(() => fs.rm(root, {recursive: true, force: true}));
  return root;
}
async function scanned(root, ...parts) {
  const p = path.join(root, ...parts);
  await fs.mkdir(path.dirname(p), {recursive: true}); await fs.writeFile(p, Buffer.alloc(64, 7));
  const s = exact(await fs.lstat(p, {bigint: true}));
  return {path: p, scope: root, size: s.size, modified: s.mtimeMs, identity: identity(s), links: 1};
}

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

test('recycling is refused for a hardlinked row, with the file left alone', async t => {
  const root = await scratch(t), item = await scanned(root, 'Videos', 'a.bin');
  await validateRecycle(item);
  await assert.rejects(validateRecycle({...item, links: 2}), err => err.message === HARDLINK_NOTE);
  assert.equal((await fs.lstat(item.path)).size, 64);
});

test('a second name added after the scan stops the recycle, even though nothing else about the file changed', async t => {
  const root = await scratch(t), item = await scanned(root, 'Videos', 'a.bin');
  await validateRecycle(item);
  await fs.link(item.path, path.join(root, 'Videos', 'another-name.bin'));
  await assert.rejects(validateRecycle(item), err => err.message === HARDLINK_NOTE);
  assert.equal((await fs.lstat(item.path)).size, 64);
});

test('recycling is refused inside a repository, the SSH folder or for a secrets file, naming the reason', async t => {
  const root = await scratch(t);
  for (const [parts, why] of [[['proj', '.git', 'pack', 'big.pack'], 'a Git repository'], [['home', '.ssh', 'key.bin'], 'SSH keys'], [['app', '.env'], 'an environment (secrets) file'], [['vault.kdbx'], 'a password or certificate file'], [['Videos', 'plain.bin'], null]]) {
    const item = await scanned(root, ...parts);
    if (why) await assert.rejects(validateRecycle(item), err => err.message === `Protected location: ${why}.`);
    else await validateRecycle(item);
    assert.equal((await fs.lstat(item.path)).size, 64); // refusing leaves the file where it was
  }
});

test('the cleanup journal appends one JSON line per entry, with a time, and each batch adds to the same file', async t => {
  const root = await scratch(t), file = path.join(root, 'logs', 'cleanup-journal.jsonl');
  const stamp = () => new Date('2026-11-20T10:00:00.000Z');
  let journal = await openJournal(file, {now: stamp});
  await journal.write({type: 'batch-start', count: 2}, true);
  // Readable at once, before the journal is closed: the start of a batch must already be on disk.
  assert.equal((await fs.readFile(file, 'utf8')).trim().split('\n').length, 1);
  await journal.write({type: 'file', path: 'D:\\a.bin', result: 'moved'});
  await journal.close();
  journal = await openJournal(file, {now: stamp});
  await journal.write({type: 'batch-start', count: 1}, true); await journal.close();
  const lines = (await fs.readFile(file, 'utf8')).trim().split('\n').map(l => JSON.parse(l));
  assert.deepEqual(lines.map(l => l.type), ['batch-start', 'file', 'batch-start']);
  assert.ok(lines.every(l => l.at === '2026-11-20T10:00:00.000Z'));
  assert.equal(lines[1].path, 'D:\\a.bin');
});

test('a journal past its size limit is kept as one archive and a new one starts', async t => {
  const root = await scratch(t), file = path.join(root, 'cleanup-journal.jsonl'), archive = path.join(root, 'cleanup-journal.1.jsonl');
  let journal = await openJournal(file, {maxBytes: 40});
  await journal.write({type: 'file', path: 'x'.repeat(60)}); await journal.close();
  journal = await openJournal(file, {maxBytes: 40});
  await journal.write({type: 'batch-start', n: 2}); await journal.close();
  assert.match(await fs.readFile(archive, 'utf8'), /xxxx/);
  assert.equal((await fs.readFile(file, 'utf8')).trim().split('\n').length, 1);
  // A second rotation replaces the old archive rather than failing or growing without limit.
  journal = await openJournal(file, {maxBytes: 10});
  await journal.write({type: 'batch-start', n: 3}); await journal.close();
  const archived = (await fs.readFile(archive, 'utf8')).trim().split('\n');
  assert.equal(archived.length, 1); assert.equal(JSON.parse(archived[0]).n, 2);
  assert.equal(JSON.parse((await fs.readFile(file, 'utf8')).trim()).n, 3);
});

test('a journal that cannot be opened rejects, so the caller can carry on without one', async t => {
  const root = await scratch(t), blocker = path.join(root, 'not-a-folder');
  await fs.writeFile(blocker, 'x');
  await assert.rejects(openJournal(path.join(blocker, 'cleanup-journal.jsonl')));
});

test('Recycle Bin size is read through the injected runner and validated', async () => {
  const seen = [];
  const ok = async s => {seen.push(s); return '{"bytes":1234,"items":5}\r\n';};
  assert.deepEqual(await binInfo('C:\\', ok), {bytes: 1234, items: 5});
  assert.match(seen[0], /SHQueryRecycleBinW\('C:\\'/);
  for (const bad of ['{"bytes":-1,"items":0}', '{"bytes":"5","items":1}', '{"bytes":5}', 'not json', '', 'null'])
    assert.equal(await binInfo('C:\\', async () => bad), null, bad);
  assert.equal(await binInfo('C:\\', async () => {throw new Error('powershell missing');}), null);
});

test('Recycle Bin size is only asked for whole drive roots', async () => {
  let called = 0;
  const run = async () => {called++; return '{"bytes":1,"items":1}';};
  for (const bad of ['C:', 'C:\\Users', 'CC:\\', '\\\\server\\share\\', "C:\\' ; calc ; '", '', null, undefined, 7]) assert.equal(await binInfo(bad, run), null, String(bad));
  assert.equal(called, 0);
  assert.deepEqual(await binInfo('d:\\', run), {bytes: 1, items: 1});
});

test('the Recycle Bin query only reads: natural struct alignment, no emptying or deleting', () => {
  const s = script('C:\\');
  assert.match(s, /SHQueryRecycleBinW/);
  assert.doesNotMatch(s, /Pack\s*=/, 'a packed struct makes SHQueryRecycleBinW fail with E_INVALIDARG');
  assert.doesNotMatch(s, /EmptyRecycleBin|Remove-Item|Delete/i);
});

test('the post-check says whether the Recycle Bin grew by what was moved', () => {
  assert.equal(checkBin({bytes: 0, items: 2}, {bytes: 9, items: 5}, 3), 'ok');
  assert.equal(checkBin({bytes: 0, items: 2}, {bytes: 9, items: 7}, 3), 'ok'); // something else was recycled meanwhile
  assert.equal(checkBin({bytes: 0, items: 2}, {bytes: 9, items: 4}, 3), 'short');
  assert.equal(checkBin({bytes: 0, items: 2}, {bytes: 0, items: 2}, 1), 'short');
  assert.equal(checkBin(null, {bytes: 0, items: 2}, 1), 'unknown');
  assert.equal(checkBin({bytes: 0, items: 2}, null, 1), 'unknown');
  assert.equal(checkBin({bytes: 0, items: 2}, {bytes: 0, items: 2}, 0), 'unknown'); // nothing moved, nothing to check
});

test('on Windows the real Recycle Bin query answers with sensible numbers (or says it cannot)', {skip: process.platform !== 'win32'}, async () => {
  const info = await binInfo('C:\\');
  if (info === null) return; // a locked-down machine may refuse PowerShell; the figure is optional
  assert.ok(Number.isInteger(info.items) && info.items >= 0);
  assert.ok(Number.isFinite(info.bytes) && info.bytes >= 0);
});
