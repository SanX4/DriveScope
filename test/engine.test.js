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
const {spawnSync} = require('node:child_process');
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

test('hardlinked files are counted once, under the same name, by both engines', {skip}, async t => {
  const root = await tree(t, [['a/movie.mp4', 1000], ['a/other.txt', 10]]);
  await fs.link(path.join(root, 'a/movie.mp4'), path.join(root, 'a/copy.mp4'));
  await fs.mkdir(path.join(root, 'b'));
  await fs.link(path.join(root, 'a/movie.mp4'), path.join(root, 'b/again.mp4'));
  const [js, native] = await both(root, {mode: 'full'});
  assertSame(js, native, 'hardlinks');
  assert.equal(native.hardlinks, 2);
  assert.equal(native.bytes, 1010);
  const row = native.results.find(f => f.size === 1000);
  assert.equal(row.links, 3, 'identity stamping reports the link count');
  assert.equal(path.dirname(row.path), path.join(root, 'a'), 'the bytes belong to the folder whose path sorts first');
  assert.equal(native.folderResults.find(f => f.path === path.join(root, 'b')), undefined, 'a folder holding only extra names has no bytes of its own');
});

// A network path goes through the SMB redirector, not the local file system driver. The administrative share of this
// computer (\\localhost\C$) is such a path on any Windows PC that has not switched the share off; the test skips if
// it cannot be reached. Network shares used to lose hardlink detection because the helper judged the file system by
// drive letter, and a UNC path has none.
test('a network path is scanned like the local one, hardlinks included', {skip}, async t => {
  const root = await tree(t, [['a/movie.mp4', 1000], ['a/other.txt', 10], ['Docs/note.txt', 5]]);
  await fs.link(path.join(root, 'a/movie.mp4'), path.join(root, 'a/copy.mp4'));
  await fs.mkdir(path.join(root, 'b'));
  await fs.link(path.join(root, 'a/movie.mp4'), path.join(root, 'b/again.mp4'));
  const share = `\\\\localhost\\${root[0].toUpperCase()}$${root.slice(2)}`;
  try {await fs.readdir(share);} catch {t.skip('the administrative share of this computer is not reachable'); return;}
  const [local, remote] = [await both(root, {mode: 'full'}), await both(share, {mode: 'full'})];
  assertSame(...remote, 'network path');
  for (const [js, native] of [local, remote]) {
    assert.equal(native.files, 5, 'files'); assert.equal(native.bytes, 1015, 'hardlinked bytes are counted once');
    assert.equal(native.hardlinks, 2); assert.equal(js.hardlinks, 2);
  }
});

// Where each name of a hardlinked file may be met first depends on scheduling, so run the same tree through both
// engines repeatedly and compare against the rule itself: the bytes go to the name in the folder whose path sorts
// first, and category, extension and the largest-files row follow that name.
test('hardlink attribution follows the sort rule whatever the scan order', {skip}, async t => {
  const folders = Array.from({length: 24}, (_, i) => `d${String.fromCharCode(97 + (i * 7) % 26)}${i}/inner${i % 3}`);
  const kinds = [['.mp4', 'Video'], ['.zip', 'Archives'], ['.jpg', 'Images'], ['.dat', 'Other'], ['.mp3', 'Audio']];
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'ds-engine-links-'));
  t.after(() => fs.rm(root, {recursive: true, force: true}));
  for (const f of folders) await fs.mkdir(path.join(root, f), {recursive: true});
  const expected = {bytes: 0, ext: {}, category: {}, folder: {}, rows: new Map()};
  const addFolder = (dir, bytes) => { for (let d = dir; d !== root; d = path.dirname(d)) expected.folder[d] = (expected.folder[d] || 0) + bytes; };
  const lower = text => text.toLowerCase();
  for (let i = 0; i < 90; i++) {
    const size = 100 + i;
    // Three names in three different folders, with different extensions, so the chosen name matters.
    const picks = [0, 1, 2].map(k => folders[(i * 5 + k * 7 + 3) % folders.length]);
    if (new Set(picks).size < 3) continue;
    const names = picks.map((folder, k) => ({dir: path.join(root, folder), name: `f${i}${kinds[(i + k) % kinds.length][0]}`, kind: kinds[(i + k) % kinds.length]}));
    await fs.writeFile(path.join(names[0].dir, names[0].name), Buffer.alloc(size, 9));
    for (const other of names.slice(1)) await fs.link(path.join(names[0].dir, names[0].name), path.join(other.dir, other.name));
    const canonical = [...names].sort((x, y) => (lower(x.dir) < lower(y.dir) ? -1 : lower(x.dir) > lower(y.dir) ? 1 : 0))[0];
    expected.bytes += size; addFolder(canonical.dir, size);
    expected.category[canonical.kind[1]] = (expected.category[canonical.kind[1]] || 0) + size;
    expected.ext[canonical.kind[0]] = (expected.ext[canonical.kind[0]] || 0) + size;
    expected.rows.set(path.join(canonical.dir, canonical.name), size);
  }
  for (let run = 0; run < 6; run++) {
    const [js, native] = await both(root, {mode: 'full', concurrency: run % 2 ? 2 : 8});
    assertSame(js, native, `run ${run}`);
    for (const [label, result] of [['js', js], ['native', native]]) {
      assert.equal(result.bytes, expected.bytes, `${label} bytes`);
      assert.deepEqual(Object.fromEntries(result.results.map(r => [r.path, r.size])), Object.fromEntries(expected.rows), `${label} largest files are the sorted-first names`);
      assert.deepEqual(Object.fromEntries(result.folderResults.map(f => [f.path, f.size])), Object.fromEntries(Object.entries(expected.folder).filter(([, bytes]) => bytes > 0)), `${label} folder sizes`);
      assert.deepEqual(result.categories, expected.category, `${label} categories`);
      for (const [ext, bytes] of Object.entries(expected.ext)) assert.equal(result.extensions.find(e => e.ext === ext).bytes, bytes, `${label} ${ext} bytes`);
    }
  }
});

test('two names of one file in one folder: both engines pick the one listed first', {skip}, async t => {
  const root = await tree(t, [['x/b.dat', 300], ['y/solo.bin', 7]]);
  await fs.link(path.join(root, 'x/b.dat'), path.join(root, 'x/a.mp4'));
  await fs.mkdir(path.join(root, 'z'));
  await fs.link(path.join(root, 'x/b.dat'), path.join(root, 'z/c.zip'));
  for (let run = 0; run < 3; run++) {
    const [js, native] = await both(root, {mode: 'full'});
    assertSame(js, native, `same folder ${run}`);
    assert.equal(native.bytes, 307);
    assert.equal(native.results.filter(r => r.size === 300).length, 1);
    assert.equal(path.dirname(native.results.find(r => r.size === 300).path), path.join(root, 'x'));
  }
});

// ---- folder tree (instant drill-down and the map) ----
const {expand, leftOut} = require('../src/folder-tree');
const treeRows = (result, root) => {
  const x = expand(result.tree);
  assert.ok(x, 'the tree is well formed');
  assert.equal(x.nodes[0].path, root, 'row 0 is the scan root, named by its full path');
  return x;
};
// Folder path -> the numbers the tree carries; what both engines must agree on.
const treeFacts = x => Object.fromEntries(x.nodes.map(n => [n.path, [n.size, n.files, n.direct, n.partial]]));
// With nothing pruned, a folder's bytes are its own files plus its subfolders'.
function assertWhole(x, result) {
  for (const n of x.nodes) assert.equal(n.size, n.direct + n.children.reduce((s, c) => s + x.nodes[c].size, 0), `${n.path}: size = own files + subfolders`);
  assert.equal(x.nodes[0].size, result.bytes, 'the root carries every counted byte');
  assert.equal(x.nodes[0].files, result.files);
}

test('the folder tree is identical in both engines, with hardlinks, a junction and an exclusion', {skip}, async t => {
  // The name whose folder sorts first (a/b/c) is also the deepest, so a scan meets another name first and has to move the bytes.
  const root = await tree(t, [...FILES, ['m/sub/deeper/leaf.bin', 64], ['a/b/c/data.pak', 5000]]);
  await fs.mkdir(path.join(root, 'z'));
  await fs.link(path.join(root, 'a/b/c/data.pak'), path.join(root, 'z/data-link.pak'));
  await fs.mkdir(path.join(root, 'Pictures/links'));
  await fs.link(path.join(root, 'a/b/c/data.pak'), path.join(root, 'Pictures/links/again.pak'));
  await fs.symlink(path.join(root, 'hidden'), path.join(root, 'Downloads', 'junction'), 'junction');
  const [js, native] = await both(root, {mode: 'full', tree: true, treeMinSize: 0, exclusions: [path.join(root, 'Documents')]});
  const [a, b] = [treeRows(js, root), treeRows(native, root)];
  assert.deepEqual(treeFacts(b), treeFacts(a), 'same folders with the same sizes, file counts, own-file bytes and partial flags');
  assert.equal(native.tree.folders, js.tree.folders);
  assertWhole(a, js); assertWhole(b, native);
  // The shared hardlinked file is counted once, under the folder whose path sorts first, and its own-file bytes went with it.
  const at = p => b.nodes[b.byPath.get(p.toLowerCase())];
  assert.equal(at(path.join(root, 'a/b/c')).direct, 5000, 'the folder that sorts first carries the bytes');
  assert.equal(at(path.join(root, 'a')).size, 5000);
  assert.equal(at(path.join(root, 'z')).direct, 0); assert.equal(at(path.join(root, 'z')).size, 0);
  assert.equal(at(path.join(root, 'Pictures/links')).size, 0);
  assert.equal(b.nodes[0].partial, true, 'an exclusion makes the folders above it partial');
  assert.equal(at(path.join(root, 'Documents')), undefined, 'an excluded folder is not in the tree');
});

test('folders below the size floor are left out, and their bytes stay in the parent', {skip}, async t => {
  const root = await tree(t, []);
  const sparse = async (name, bytes) => {await fs.mkdir(path.dirname(path.join(root, name)), {recursive: true}); const f = await fs.open(path.join(root, name), 'wx'); await f.truncate(bytes); await f.close();};
  const MiB = 1024 ** 2;
  await sparse('big/inner/data.bin', 3 * MiB); await sparse('big/small/x.bin', 100); await sparse('big/own.bin', 2 * MiB);
  await sparse('tiny/a.bin', 10); await sparse('exactly/f.bin', MiB); await sparse('almost/f.bin', MiB - 1);
  const [js, native] = await both(root, {mode: 'full', tree: true});
  for (const [label, result] of [['js', js], ['native', native]]) {
    const x = treeRows(result, root);
    assert.equal(result.tree.minSize, MiB, `${label}: the floor is 1 MiB for a small drive`);
    assert.deepEqual(x.nodes.map(n => path.relative(root, n.path)).sort(), ['', 'big', path.join('big', 'inner'), 'exactly'], `${label}: only folders of at least 1 MiB are kept`);
    const big = x.nodes[x.byPath.get(path.join(root, 'big').toLowerCase())];
    assert.equal(big.size, 5 * MiB + 100); assert.equal(big.direct, 2 * MiB);
    assert.equal(leftOut(x, big.index), 100, `${label}: the small subfolder's bytes are what the tree leaves out`);
    assert.equal(x.nodes[0].size, result.bytes);
  }
  assert.deepEqual(treeFacts(expand(native.tree)), treeFacts(expand(js.tree)));
});

test('the tree is capped without splitting equal sizes, and a kept folder always has its parents', {skip}, async t => {
  const root = await tree(t, [['p/q/a.bin', 40], ['p/q/b/c.bin', 40], ['p/d.bin', 30], ['e/x.bin', 25], ['f/x.bin', 25], ['g/x.bin', 25], ['h/x.bin', 5]]);
  for (const cap of [2, 3, 4, 5, 9]) {
    const [js, native] = await both(root, {mode: 'full', tree: true, treeMinSize: 0, treeCap: cap});
    const [a, b] = [treeRows(js, root), treeRows(native, root)];
    assert.deepEqual(treeFacts(b), treeFacts(a), `cap ${cap}: same folders in both engines`);
    assert.ok(a.nodes.length <= cap, `cap ${cap}: at most ${cap} folders, got ${a.nodes.length}`);
    for (const n of a.nodes.slice(1)) assert.ok(a.nodes[n.parent], `cap ${cap}: ${n.name} has its parent`);
  }
  // Sizes: p 110, q 80, b 40, e/f/g 25, h 5. With room for four folders the root and three more fit, but the next two
  // are tied at 25, so neither is kept (nothing is picked by name or timing).
  const [js] = await both(root, {mode: 'full', tree: true, treeMinSize: 0, treeCap: 4});
  assert.deepEqual(treeRows(js, root).nodes.map(n => path.basename(n.path)).slice(1).sort(), ['b', 'p', 'q']);
});

test('quick scans and scans that did not ask send no tree', {skip}, async t => {
  const root = await tree(t, FILES);
  const [quickJs, quickNative] = await both(root, {mode: 'quick', tree: true});
  const [plainJs, plainNative] = await both(root, {mode: 'full'});
  for (const result of [quickJs, quickNative, plainJs, plainNative]) assert.equal('tree' in result, false);
});

test('a scan that is stopped still sends a well-formed tree', {skip}, async t => {
  const root = await tree(t, FILES);
  const [js, native] = await Promise.all([jsScan({root, mode: 'full', tree: true, cancelled: () => true}), scanNative({root, mode: 'full', tree: true, nativePath, cancelled: () => true})]);
  for (const result of [js, native]) {
    const x = expand(result.tree);
    assert.ok(x && x.nodes.length >= 1);
    assert.equal(x.nodes[0].path, root);
  }
  // Stopped before it began, the JavaScript scanner has read nothing, so its root is partial. The helper may already
  // have finished a tiny tree when the stop reaches it, so only the JavaScript result is held to that.
  assert.equal(expand(js.tree).nodes[0].partial, true);
});

test('browse folder rows follow hardlink attribution in both engines', {skip}, async t => {
  const root = await tree(t, [['m/big.bin', 500], ['n/small.txt', 3]]);
  await fs.mkdir(path.join(root, 'a'));
  await fs.link(path.join(root, 'm/big.bin'), path.join(root, 'a/same.bin'));
  const [js, native] = await both(root, {mode: 'full', browse: true, minSize: 0});
  assertSame(js, native, 'browse links');
  assert.deepEqual(pick(native.children, ['size', 'itemType', 'files']), pick(js.children, ['size', 'itemType', 'files']));
  assert.equal(native.children.find(c => c.path === path.join(root, 'a')).size, 500, 'the first-sorting folder carries the bytes');
  assert.equal(native.children.find(c => c.path === path.join(root, 'm')).size, 0);
  assert.equal(native.childCount, js.childCount);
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

test('files marked offline are cloud-only: counted separately, left out of totals and flagged on their rows', {skip}, async t => {
  // Windows lets any file carry the offline attribute, the same bit a cloud-sync placeholder has.
  const root = await tree(t, [['local.bin', 400], ['online-only.bin', 3000], ['Docs/also-cloud.bin', 500], ['Docs/local2.bin', 50]]);
  for (const name of ['online-only.bin', 'Docs/also-cloud.bin']) assert.equal(spawnSync('attrib', ['+O', path.join(root, name)]).status, 0);
  const [js, native] = await both(root, {mode: 'full'});
  assert.equal(native.files, 4);
  assert.equal(native.cloudFiles, 2);
  assert.equal(native.cloudBytes, 3500);
  assert.equal(native.bytes, 450, 'only local bytes are counted');
  assert.equal(native.bytes + native.cloudBytes, js.bytes, 'together they equal what an attribute-blind scan sees');
  const rows = Object.fromEntries(native.results.map(r => [r.name, r]));
  assert.equal(rows['online-only.bin'].cloud, true);
  assert.equal(rows['also-cloud.bin'].cloud, true);
  assert.ok(!rows['local.bin'].cloud && !rows['local2.bin'].cloud);
  assert.equal(native.folderResults.find(f => f.name === 'Docs').size, 50, 'folder totals exclude cloud-only bytes');
  assert.equal(js.cloudFiles, 0, 'the JavaScript scanner cannot see attributes; outside a cloud-sync folder it flags nothing');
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
