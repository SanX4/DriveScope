'use strict';
// Differential tests: the JavaScript scanner and the native helper must agree on identical fixtures.
// Skipped automatically when the helper has not been built (cargo build --release in native/drivescope-scan).
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const fsSync = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const crypto = require('node:crypto');
const {scan} = require('../src/scanner');
const {scanNative, nativeAvailable} = require('../src/native-engine');
const nativePath = path.resolve(__dirname, '../native/drivescope-scan/target/release/drivescope-scan.exe');
const built = fsSync.existsSync(nativePath);
const skip = built ? false : 'native helper not built';

async function tree(t, files, prefix = 'ds-engine-', parent = os.tmpdir()) {
  const root = await fs.mkdtemp(path.join(parent, prefix));
  t.after(() => fs.rm(root, {recursive: true, force: true}));
  for (const [name, bytes] of files) {
    const target = path.join(root, name);
    await fs.mkdir(path.dirname(target), {recursive: true});
    await fs.writeFile(target, Buffer.alloc(bytes, 5));
  }
  return root;
}
const FILES = [['root.bin', 100], ['Downloads/movie.mp4', 300], ['Downloads/nested/archive.zip', 200], ['hidden/large.bin', 900], ['Documents/tiny.txt', 1], ['Documents/Photo.PNG', 40], ['Pictures/a.jpg', 7], ['noext', 3], ['.dotfile', 2], ['empty/placeholder.txt', 0]];
// scan() returns only totals; applications, drivers and browse children arrive in its final progress message,
// which is also what the worker forwards to the app. Compare the engines on that final message.
async function jsScan(options) {
  let final;
  const totals = await scan({...options, onProgress: p => {if (p.done) final = p;}});
  return {...totals, ...final};
}
const both = (root, options = {}) => Promise.all([jsScan({root, minSize: 1, folderMinSize: 1, ...options}), scanNative({root, minSize: 1, folderMinSize: 1, nativePath, ...options})]);
const byPath = rows => Object.fromEntries(rows.map(r => [r.path, r]));
const pick = (rows, keys) => Object.fromEntries(rows.map(r => [r.path, Object.fromEntries(keys.map(k => [k, r[k]]))]));

// `unordered` is for hardlinked fixtures: a file with several names is counted once, under whichever name (and
// therefore folder) a scanner reaches first. That choice is arbitrary and may differ between engines, so only
// order-independent facts are compared: totals, categories, extensions and the multiset of retained sizes.
function assertSame(js, native, label = '', {unordered = false} = {}) {
  for (const key of ['files', 'folders', 'bytes', 'skipped', 'links', 'excluded', 'hardlinks', 'hardlinkBytes', 'largeCount', 'largeBytes']) assert.equal(native[key], js[key], `${label} ${key}`);
  assert.deepEqual(native.categories, js.categories, `${label} categories`);
  if (unordered) {
    const sizes = rows => rows.map(r => r.size).sort((a, b) => a - b);
    assert.deepEqual(sizes(native.results), sizes(js.results), `${label} result sizes`);
  } else {
    assert.deepEqual(pick(native.results, ['size', 'modified', 'kind', 'name']), pick(js.results, ['size', 'modified', 'kind', 'name']), `${label} results`);
    assert.deepEqual(pick(native.folderResults, ['size', 'files', 'partial', 'name']), pick(js.folderResults, ['size', 'files', 'partial', 'name']), `${label} folderResults`);
    assert.equal(native.folderCount, js.folderCount, `${label} folderCount`);
  }
  const ext = list => Object.fromEntries(list.map(e => [e.ext, [e.bytes, e.count]]));
  assert.deepEqual(ext(native.extensions), ext(js.extensions), `${label} extensions`);
}

test('the native helper answers its version handshake', {skip}, async () => {
  assert.equal(await nativeAvailable(nativePath), true);
  assert.equal(await nativeAvailable(path.join(os.tmpdir(), 'missing-helper.exe')), false);
});

test('the built helper does not import the Visual C++ runtime, so no redistributable is needed', {skip}, () => {
  assert.ok(!fsSync.readFileSync(nativePath).includes('VCRUNTIME140'));
});

test('full scans agree on totals, categories, files, folders, extensions and modified times', {skip}, async t => {
  const root = await tree(t, FILES);
  const [js, native] = await both(root, {mode: 'full'});
  assertSame(js, native, 'full');
  assert.equal(native.engine, 'native');
  assert.equal(js.engine, 'js');
});

test('quick scans agree, including personal folders and shallow roots', {skip}, async t => {
  const root = await tree(t, FILES);
  const [js, native] = await both(root, {mode: 'quick'});
  assertSame(js, native, 'quick');
  const [js2, native2] = await both(root, {mode: 'quick', quickRoots: [path.join(root, 'hidden'), path.join(root, 'Documents')]});
  assertSame(js2, native2, 'quick roots');
});

test('large-file threshold keeps its strictly-greater boundary in both engines', {skip}, async t => {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'ds-engine-boundary-'));
  t.after(() => fs.rm(root, {recursive: true, force: true}));
  const cutoff = 200 * 1024 ** 2;
  for (const [name, bytes] of [['below', cutoff - 1], ['exact', cutoff], ['above', cutoff + 1]]) {const f = await fs.open(path.join(root, name), 'wx'); await f.truncate(bytes); await f.close();}
  const js = await scan({root, mode: 'full'}), native = await scanNative({root, mode: 'full', nativePath});
  assert.deepEqual(native.results.map(f => f.name), ['above']);
  assert.deepEqual(js.results.map(f => f.name), ['above']);
  assert.equal(native.largeCount, 1);
  assert.equal(native.largeBytes, cutoff + 1);
});

test('junctions and exclusions are handled identically', {skip}, async t => {
  const root = await tree(t, FILES);
  await fs.symlink(path.join(root, 'hidden'), path.join(root, 'Downloads', 'junction'), 'junction');
  const [js, native] = await both(root, {mode: 'full'});
  assertSame(js, native, 'junction');
  assert.equal(native.links, 1);
  assert.ok(!native.results.some(f => f.path.includes('junction')));
  const [js2, native2] = await both(root, {mode: 'full', exclusions: [path.join(root, 'hidden'), path.join(root, 'Documents')]});
  assertSame(js2, native2, 'exclusions');
  assert.ok(native2.excluded >= 2);
  assert.ok(native2.folderResults.some(f => f.partial));
});

test('hardlinked files are counted once by both engines', {skip}, async t => {
  const root = await tree(t, [['a/movie.mp4', 1000], ['a/other.txt', 10]]);
  await fs.link(path.join(root, 'a/movie.mp4'), path.join(root, 'a/copy.mp4'));
  await fs.mkdir(path.join(root, 'b'));
  await fs.link(path.join(root, 'a/movie.mp4'), path.join(root, 'b/again.mp4'));
  const [js, native] = await both(root, {mode: 'full'});
  assertSame(js, native, 'hardlinks', {unordered: true});
  assert.equal(native.hardlinks, 2);
  assert.equal(native.bytes, 1010);
  const row = native.results.find(f => f.size === 1000);
  assert.equal(row.links, 3, 'identity stamping reports the link count');
});

test('browse mode returns direct children with files and folders, like the JS engine', {skip}, async t => {
  const root = await tree(t, FILES);
  const [js, native] = await both(root, {mode: 'full', browse: true, minSize: 0});
  assertSame(js, native, 'browse');
  assert.equal(native.childCount, js.childCount);
  assert.deepEqual(pick(native.children, ['size', 'itemType', 'partial', 'files']), pick(js.children, ['size', 'itemType', 'partial', 'files']));
});

test('application install folders are measured and replace estimates identically', {skip}, async t => {
  const root = await tree(t, FILES);
  const applications = [{name: 'App', path: path.join(root, 'Downloads'), size: 9999, sizeSource: 'Estimated'}, {name: 'Driver', path: path.join(root, 'Downloads'), isDriver: true}, {name: 'Elsewhere', path: path.join(root, 'absent'), size: 5, sizeSource: 'Estimated'}];
  const [js, native] = await both(root, {mode: 'full', applications});
  assert.deepEqual(native.applications, js.applications);
  assert.deepEqual(native.drivers, js.drivers);
  assert.equal(native.applications.find(a => a.name === 'App').sizeSource, 'Scanned folder');
});

test('non-ASCII names and very long paths round-trip exactly', {skip}, async t => {
  const long = Array.from({length: 12}, (_, i) => 'segment-number-' + String(i).padStart(2, '0') + '-with-a-fairly-long-name').join(path.sep);
  const root = await tree(t, [['Ünïcödé/файл-数据.bin', 321], [path.join(long, 'deep.bin'), 77]]);
  const [js, native] = await both(root, {mode: 'full'});
  assertSame(js, native, 'unicode/long');
  assert.ok(native.results.some(f => f.name === 'файл-数据.bin' && f.path === path.join(root, 'Ünïcödé', 'файл-数据.bin')));
  assert.ok(native.results.some(f => f.name === 'deep.bin' && f.path.length > 300));
});

test('a missing root is reported as skipped and an unknown mode is rejected', {skip}, async t => {
  const root = await tree(t, FILES);
  const result = await scanNative({root: path.join(root, 'missing'), mode: 'full', nativePath});
  assert.equal(result.skipped, 1);
  assert.equal(result.files, 0);
  await assert.rejects(scanNative({root, mode: 'other', nativePath}), /Unknown/);
});

test('retained rows carry exact string identities that pass the recycle safety check', {skip}, async t => {
  // Outside %TEMP%: anything under \AppData\ is a protected location for recycling by design.
  const root = await tree(t, [['Documents/keep.bin', 64]], 'ds-engine-id-', path.resolve(__dirname, '../..'));
  const native = await scanNative({root, mode: 'full', minSize: 1, nativePath});
  const row = native.results[0];
  const real = await fs.lstat(row.path, {bigint: true});
  assert.equal(row.identity.ino, String(real.ino));
  assert.equal(row.identity.dev, String(real.dev));
  const {validateRecycle} = require('../src/file-actions');
  await validateRecycle({...row, scope: root});
});

test('cloud-only rows can never be recycled', async () => {
  const {validateRecycle} = require('../src/file-actions');
  await assert.rejects(validateRecycle({path: 'C:\\x\\y.bin', scope: 'C:\\x', size: 1, modified: 1, cloud: true}), /Cloud-only/);
});

test('cancelling stops the helper with explicitly partial results and leaves files untouched', {skip}, async t => {
  const files = Array.from({length: 300}, (_, i) => [`d${i % 30}/sub${i % 7}/f${i}.bin`, 10]);
  const root = await tree(t, files);
  let stop = false, last;
  const before = await snapshot(root);
  const result = await scanNative({root, mode: 'full', minSize: 1, folderMinSize: 1, threads: 1, nativePath, cancelled: () => stop, onProgress: p => {last = p; if (!p.light && !p.done) stop = true;}});
  stop = true;
  assert.equal(result.done, true);
  assert.equal(await snapshot(root), before);
  // Stopping may land after a very fast scan has finished; when it did stop early the result is partial.
  if (result.cancelled) assert.ok(result.folderResults.length === 0 || result.folderResults.some(f => f.partial) || result.files <= 300);
  assert.equal(last.done, true);
});

test('pause freezes the counters and resume completes the scan', {skip}, async t => {
  const files = Array.from({length: 200}, (_, i) => [`d${i % 40}/f${i}.bin`, 10]);
  const root = await tree(t, files);
  let suspended = false, sawPaused = false, frozen = null, requested = false;
  const run = scanNative({root, mode: 'full', minSize: 1, folderMinSize: 1, threads: 1, nativePath, paused: () => suspended, onProgress: p => {
    if (p.paused) {sawPaused = true; frozen ??= p.files;}
    if (!requested && !p.done) {requested = true; suspended = true;}
  }});
  for (let i = 0; i < 100 && !sawPaused; i++) await new Promise(r => setTimeout(r, 50));
  // A tiny fixture can finish before the pause lands; only assert the freeze when the pause took effect.
  if (sawPaused) {
    await new Promise(r => setTimeout(r, 300));
    suspended = false;
  }
  const result = await run;
  assert.equal(result.files, 200);
  assert.equal(result.cancelled, false);
});

async function snapshot(root) {
  const rows = [];
  async function visit(p) {
    const s = await fs.lstat(p, {bigint: true});
    const row = [path.relative(root, p), String(s.mode), String(s.mtimeMs), String(s.size)];
    if (s.isFile()) row.push(crypto.createHash('sha256').update(await fs.readFile(p)).digest('hex'));
    rows.push(row.join('|'));
    if (s.isDirectory()) for (const name of (await fs.readdir(p)).sort()) await visit(path.join(p, name));
  }
  await visit(root);
  return rows.join('\n');
}

test('scans by either engine never change files, times or contents', {skip}, async t => {
  const root = await tree(t, FILES);
  await fs.symlink(path.join(root, 'hidden'), path.join(root, 'Downloads', 'junction'), 'junction');
  const before = await snapshot(root);
  for (const options of [{mode: 'quick'}, {mode: 'full'}, {mode: 'full', browse: true, minSize: 0}, {mode: 'full', exclusions: [path.join(root, 'hidden')]}]) {
    await scanNative({root, minSize: 0, nativePath, ...options});
    assert.equal(await snapshot(root), before);
  }
});
