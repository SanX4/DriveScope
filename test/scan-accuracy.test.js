'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const {scan} = require('../src/scanner');
const metadata = require('../src/scan-fs');
const {exact, identity} = require('../src/file-identity');

async function tree(t, files) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'ds-accuracy-'));
  t.after(() => fs.rm(root, {recursive: true, force: true}));
  for (const [name, bytes] of files) {
    const target = path.join(root, name);
    await fs.mkdir(path.dirname(target), {recursive: true});
    await fs.writeFile(target, Buffer.alloc(bytes, 7));
  }
  return root;
}

test('a hardlinked file is counted once in totals, folders, categories and extensions', async t => {
  const root = await tree(t, [['Downloads/movie.mp4', 1000], ['Downloads/other.txt', 10]]);
  await fs.link(path.join(root, 'Downloads/movie.mp4'), path.join(root, 'Downloads/movie-copy.mp4'));
  await fs.mkdir(path.join(root, 'Documents'));
  await fs.link(path.join(root, 'Downloads/movie.mp4'), path.join(root, 'Documents/movie-again.mp4'));
  const result = await scan({root, mode: 'full', minSize: 1, folderMinSize: 1});
  assert.equal(result.files, 4);
  assert.equal(result.bytes, 1010);
  assert.equal(result.hardlinks, 2);
  assert.equal(result.hardlinkBytes, 2000);
  assert.equal(result.categories.Video, 1000);
  assert.equal(result.largeCount, 2);
  assert.equal(result.largeBytes, 1010);
  assert.equal(result.results.filter(f => f.size === 1000).length, 1);
  assert.equal(result.results.find(f => f.size === 1000).links, 3);
  assert.equal(result.extensions.find(e => e.ext === '.mp4').bytes, 1000);
  assert.equal(result.extensions.find(e => e.ext === '.mp4').count, 3);
  assert.equal(result.hardlinksUnchecked, false);
  assert.equal(result.folderResults.reduce((n, f) => n + f.size, 0) <= 2020, true);
});

test('files with one link are never deduplicated by identity', async t => {
  const root = await tree(t, [['a.bin', 50], ['b.bin', 50]]);
  const result = await scan({root, mode: 'full', minSize: 1});
  assert.equal(result.bytes, 100);
  assert.equal(result.hardlinks, 0);
});

test('file identity is kept as exact strings and survives values above 2^53', () => {
  const big = {isFile: () => true, isDirectory: () => false, isSymbolicLink: () => false, size: 5n, mtimeMs: 1700000000123n, birthtimeMs: 1600000000456n, dev: 3735928559n, ino: 18014398509481985n, nlink: 2n};
  const s = exact(big);
  assert.equal(s.ino, '18014398509481985');
  assert.equal(String(Number(big.ino)) === s.ino, false);
  assert.deepEqual(identity(s), {dev: '3735928559', ino: '18014398509481985', birthtime: 1600000000456});
  assert.equal(s.nlink, 2);
  assert.equal(s.mtimeMs, 1700000000123);
});

test('scanned files carry string identities from an exact stat', async t => {
  const root = await tree(t, [['x.bin', 40]]);
  const result = await scan({root, mode: 'full', minSize: 1});
  const id = result.results[0].identity;
  assert.equal(typeof id.ino, 'string');
  assert.equal(typeof id.dev, 'string');
  const real = await fs.lstat(path.join(root, 'x.bin'), {bigint: true});
  assert.equal(id.ino, String(real.ino));
});

test('quick scan includes Windows Known Folders but never counts a nested folder twice', async t => {
  const root = await tree(t, [
    ['Elsewhere/Docs/a.bin', 100],
    ['Documents/inside.bin', 10],
    ['Documents/My Pictures/photo.bin', 20],
    ['Pictures/plain.bin', 5],
    ['Unrelated/skipped.bin', 999]
  ]);
  const quickRoots = [path.join(root, 'Elsewhere/Docs'), path.join(root, 'Documents/My Pictures'), path.join(root, 'Documents'), '..\\relative', path.join(os.tmpdir(), 'outside-of-scope')];
  const result = await scan({root, mode: 'quick', minSize: 1, quickRoots});
  assert.equal(result.files, 4);
  assert.equal(result.bytes, 135);
  assert.ok(!result.results.some(f => f.name === 'skipped.bin'));
  assert.equal(new Set(result.results.map(f => f.path)).size, result.results.length);
});

test('extension totals include every file, group by lowercase extension and cap distinct keys', async t => {
  const root = await tree(t, [['a.TXT', 10], ['b.txt', 20], ['noext', 5], ['c.iso', 100]]);
  const result = await scan({root, mode: 'full', minSize: 1});
  const byExt = Object.fromEntries(result.extensions.map(e => [e.ext, e]));
  assert.deepEqual(byExt['.txt'], {ext: '.txt', bytes: 30, count: 2});
  assert.deepEqual(byExt['(none)'], {ext: '(none)', bytes: 5, count: 1});
  assert.equal(result.extensions[0].ext, '.iso');
});

test('pausing holds the scan in place, reports it, excludes paused time and still allows resume or stop', async t => {
  const root = await tree(t, [['a/1.bin', 10], ['b/2.bin', 10], ['c/3.bin', 10], ['d/4.bin', 10]]);
  let suspended = false, pausedOnce = false, sawPaused = false, last, filesWhilePaused = -1;
  const run = scan({root, mode: 'full', concurrency: 1, progressInterval: 0, minSize: 1, paused: () => suspended, onProgress: p => {
    last = p;
    if (p.paused) sawPaused = true;
    if (!pausedOnce && p.folders >= 2 && !p.done) {pausedOnce = true; suspended = true;}
  }});
  await new Promise(resolve => { const timer = setInterval(() => { if (sawPaused) {clearInterval(timer); resolve();} }, 10); });
  filesWhilePaused = last.files;
  await new Promise(resolve => setTimeout(resolve, 250));
  assert.equal(last.files, filesWhilePaused);
  assert.equal(last.done, false);
  suspended = false;
  const result = await run;
  assert.equal(result.files, 4);
  assert.equal(last.done, true);
  assert.equal(last.paused, false);
  assert.ok(last.elapsed < 200, 'paused time is not counted as scan time: ' + last.elapsed);
});

test('cancelling while paused ends the scan with partial results', async t => {
  const root = await tree(t, [['a/1.bin', 10], ['b/2.bin', 10], ['c/3.bin', 10]]);
  let suspended = false, stop = false, last;
  const run = scan({root, mode: 'full', concurrency: 1, progressInterval: 0, minSize: 1, paused: () => suspended, cancelled: () => stop, onProgress: p => {
    last = p;
    if (!p.done && p.folders >= 1 && !suspended) {suspended = true; setTimeout(() => {stop = true;}, 100);}
  }});
  await run;
  assert.equal(last.done, true);
  assert.equal(last.cancelled, true);
  assert.ok(last.files < 3);
});

test('interim progress is light; sorted result lists arrive on the full interval and in the final message', async t => {
  const root = await tree(t, [['a/1.bin', 10], ['b/2.bin', 10], ['c/3.bin', 10]]);
  const ticks = [];
  // Progress is throttled by the clock (1 ms here), and a scan of three tiny files can finish inside one or two
  // milliseconds on a fast machine, giving fewer interim ticks than the test needs. A short pause per folder keeps it steady.
  const metadata = require('../src/scan-fs');
  const slow = {...metadata, readdir: async (...args) => { await new Promise(resolve => setTimeout(resolve, 4)); return metadata.readdir(...args); }};
  await scan({root, mode: 'full', concurrency: 1, progressInterval: 1, fullInterval: 60000, minSize: 1, metadataFS: slow, onProgress: p => ticks.push(p)});
  const interim = ticks.filter(p => !p.done);
  assert.ok(interim.length >= 2);
  assert.equal(interim.filter(p => !p.light).length <= 1, true);
  assert.ok(interim.some(p => p.light && p.results === undefined && p.files >= 0));
  const final = ticks.at(-1);
  assert.equal(final.done, true);
  assert.equal(final.light, undefined);
  assert.equal(final.results.length, 3);
  assert.ok(Array.isArray(final.extensions));
});

test('the real scan worker honours pause, resume and cancel messages', async t => {
  const {Worker} = require('node:worker_threads');
  const root = await tree(t, [['a/1.bin', 10], ['b/2.bin', 10], ['c/3.bin', 10], ['d/4.bin', 10]]);
  const worker = new Worker(path.join(__dirname, '../src/scan-worker.js'), {workerData: {root, mode: 'full', minSize: 1, progressInterval: 0, concurrency: 1}});
  t.after(() => worker.terminate());
  const messages = [];
  let paused = false;
  const finished = new Promise((resolve, reject) => {
    worker.on('message', data => {
      messages.push(data);
      if (data.error) reject(new Error(data.error));
      if (!paused && !data.done && data.folders >= 1) {paused = true; worker.postMessage('pause');}
      if (data.done) resolve(data);
    });
    worker.on('error', reject);
  });
  const waitFor = async (predicate) => {for (let i = 0; i < 200 && !predicate(); i++) await new Promise(r => setTimeout(r, 25)); assert.ok(predicate(), 'condition not reached');};
  await waitFor(() => messages.some(m => m.paused));
  const frozen = messages.at(-1).files;
  await new Promise(r => setTimeout(r, 300));
  assert.equal(messages.at(-1).files, frozen);
  assert.ok(!messages.some(m => m.done));
  worker.postMessage('resume');
  const final = await finished;
  assert.equal(final.files, 4);
  assert.equal(final.cancelled, false);
});

test('the scan capability surface is still the three read-only methods', () => {
  assert.deepEqual(Object.keys(metadata).sort(), ['lstat', 'readdir', 'realpath']);
});
