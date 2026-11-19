const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const {scan, LargestFiles} = require('../src/scanner');
async function fixture(t) {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'drivescope-test-'));
  t.after(() => fs.rm(root, {recursive: true, force: true}));
  for (const [p, bytes] of [['root.bin', 100], ['Downloads/movie.mp4', 300], ['Downloads/nested/archive.zip', 200], ['hidden/large.bin', 900], ['Documents/tiny.txt', 1]]) {
    const target = path.join(root, p); await fs.mkdir(path.dirname(target), {recursive: true}); await fs.writeFile(target, Buffer.alloc(bytes));
  }
  return root;
}
test('bounded heap retains only the largest entries in descending order', () => {
  const heap = new LargestFiles(3);
  for (const n of [7, 1, 9, 4, 12, 2]) heap.add({size: n, path: String(n)});
  assert.deepEqual(heap.sorted().map(f => f.size), [12,9,7]);
});
test('equal-sized files rank by path, so the kept list does not depend on the order they arrive in', () => {
  const files = ['d', 'a', 'c', 'e', 'b', 'f'].map(name => ({size: 5, path: name})).concat([{size: 9, path: 'z'}, {size: 1, path: 'a1'}]);
  const orders = [files, [...files].reverse(), [...files].sort((x, y) => x.path < y.path ? 1 : -1)];
  for (const order of orders) {
    const heap = new LargestFiles(4);
    for (const file of order) heap.add(file);
    assert.deepEqual(heap.sorted().map(f => f.path), ['z', 'a', 'b', 'c']);
  }
});
test('default large-file boundary is strictly above 200 MB, while small files still contribute to folders',async t=>{
  const root=await fs.mkdtemp(path.join(os.tmpdir(),'ds-large-boundary-'));t.after(()=>fs.rm(root,{recursive:true,force:true}));
  const cutoff=200*1024**2;
  await fs.mkdir(path.join(root,'Downloads'));
  for(const [name,bytes] of [['below',cutoff-1],['exact',cutoff],['above',cutoff+1]]) {const f=await fs.open(path.join(root,'Downloads',name),'wx');await f.truncate(bytes);await f.close();}
  let data;await scan({root,mode:'full',onProgress:p=>data=p});
  assert.deepEqual(data.results.map(f=>f.name),['above']);assert.equal(data.largeCount,1);assert.equal(data.largeBytes,cutoff+1);
  assert.equal(data.files,3);assert.equal(data.folderResults[0].size,3*cutoff);
});
test('scanned driver packages remain distinct from applications even with a shared install folder',async t=>{
  const root=await fixture(t);let data;
  await scan({root,mode:'full',applications:[{name:'Application',path:path.join(root,'Downloads')},{name:'Display driver',path:path.join(root,'Downloads'),isDriver:true,itemType:'driver'}],onProgress:p=>data=p});
  assert.deepEqual(data.applications.map(a=>a.name),['Application']);assert.deepEqual(data.drivers.map(a=>a.name),['Display driver']);assert.equal(data.drivers[0].size,500);
});
test('full scan includes deep files and reports exact totals, categories, and thresholds', async t => {
  const root = await fixture(t); let last;
  const result = await scan({root, mode: 'full', minSize: 100, onProgress: p => last = p});
  assert.equal(result.files, 5); assert.equal(result.bytes, 1501); assert.equal(result.largeCount, 4); assert.equal(result.largeBytes, 1500);
  assert.deepEqual(result.results.map(f => f.size), [900,300,200,100]);
  assert.equal(result.categories.Video, 300); assert.equal(result.categories.Archives, 200);
  assert.equal(last.done, true); assert.equal(last.cancelled, false);
});
test('quick scan walks personal folders but skips arbitrary subdirectories', async t => {
  const root = await fixture(t); const result = await scan({root, mode: 'quick', minSize: 100});
  assert.equal(result.files, 4); assert.equal(result.bytes, 601);
  assert.deepEqual(result.results.map(f => f.size), [300,200,100]);
});
test('junctions are skipped rather than followed outside the selected drive', async t => {
  const root = await fixture(t); await fs.symlink(path.join(root, 'hidden'), path.join(root,'Downloads','junction'), 'junction');
  const result = await scan({root, mode:'quick', minSize:1,folderMinSize:100});
  assert.equal(result.links, 1); assert.equal(result.files,4); assert.ok(!result.results.some(f => f.path.includes('junction')));
});
// Stand-in for Windows: the listing calls `listedAsLink` entries links (any reparse point, as Node does there), stat
// shows `statLinks` as links (real links) and the rest as ordinary, and `placeholders` have no allocated blocks.
function windowsLike({listedAsLink = [], statLinks = [], placeholders = []}) {
  const metadata = require('../src/scan-fs');
  const asLink = {isSymbolicLink: () => true, isDirectory: () => false, isFile: () => false};
  return {...metadata,
    readdir: async (dir, options) => (await metadata.readdir(dir, options)).map(entry => listedAsLink.includes(entry.name) ? {name: entry.name, ...asLink} : entry),
    lstat: async (p, options) => {
      const name = path.basename(p), stat = await metadata.lstat(p, options);
      if (statLinks.includes(name)) return {...asLink, size: 0, mtimeMs: 0, birthtimeMs: 0, dev: 0, ino: 0, nlink: 1};
      if (!placeholders.includes(name)) return stat;
      return new Proxy(stat, {get: (target, key) => key === 'blocks' ? (options?.bigint ? 0n : 0) : typeof target[key] === 'function' ? target[key].bind(target) : target[key]});
    }
  };
}
test('a folder the listing calls a link but stat shows as ordinary is read, and its online-only files are cloud-only', async t => {
  // Windows lists cloud-sync folders such as OneDrive as links because of their reparse tag. They are read; inside
  // them a file with a size but nothing allocated on disk is online-only: listed and flagged, never counted.
  const root = await fixture(t);
  const metadataFS = windowsLike({listedAsLink: ['hidden'], placeholders: ['large.bin']});
  const result = await scan({root, mode: 'full', minSize: 1, folderMinSize: 1, metadataFS});
  assert.equal(result.links, 0); assert.equal(result.files, 5); assert.equal(result.bytes, 601);
  assert.equal(result.cloudFiles, 1); assert.equal(result.cloudBytes, 900);
  assert.equal(result.largeCount, 4); assert.equal(result.largeBytes, 601);
  const row = result.results.find(f => f.name === 'large.bin');
  assert.ok(row && row.cloud === true && row.size === 900, 'the online-only file is listed and flagged');
  assert.ok(!result.results.some(f => f.cloud && f.name !== 'large.bin'), 'nothing outside the cloud folder is flagged');
  assert.equal(result.categories.Other, 101, 'the online-only file adds nothing to its category');
});
test('a scan that starts inside a cloud-sync folder is in cloud scope from its first file', async t => {
  const root = await fixture(t);
  const metadataFS = windowsLike({listedAsLink: ['hidden'], placeholders: ['large.bin']});
  const result = await scan({root: path.join(root, 'hidden'), mode: 'full', minSize: 1, folderMinSize: 1, metadataFS});
  assert.equal(result.files, 1); assert.equal(result.bytes, 0); assert.equal(result.cloudFiles, 1); assert.equal(result.cloudBytes, 900);
  assert.equal(result.results[0].cloud, true);
});
test('local files are never taken for online-only ones outside a cloud-sync folder', async t => {
  const root = await fixture(t);
  const result = await scan({root, mode: 'full', minSize: 1, folderMinSize: 1, metadataFS: windowsLike({placeholders: ['large.bin']})});
  assert.equal(result.cloudFiles, 0); assert.equal(result.bytes, 1501);
  assert.ok(!result.results.some(f => f.cloud));
});
test('entries stat shows as links are skipped, whatever the listing says', async t => {
  const root = await fixture(t);
  const metadataFS = windowsLike({listedAsLink: ['hidden'], statLinks: ['hidden']});
  const result = await scan({root, mode: 'full', minSize: 1, folderMinSize: 1, metadataFS});
  assert.equal(result.links, 1); assert.equal(result.files, 4); assert.equal(result.bytes, 601);
  assert.ok(!result.results.some(f => f.name === 'large.bin'), 'nothing behind a real link is counted');
});
test('cancellation stops traversal and produces explicitly partial results', async t => {
  const root = await fixture(t); let stop = false, last;
  await scan({root, mode:'full', minSize:1,folderMinSize:1, concurrency:1, cancelled:() => stop, onProgress:p => {last = p; if (!p.done) stop = true;}});
  assert.equal(last.done,true); assert.equal(last.cancelled,true); assert.ok(last.files < 5);
});
test('invalid modes are rejected and disappeared roots are reported as skipped', async t => {
  const root = await fixture(t);
  await assert.rejects(scan({root,mode:'other'}), /Unknown/);
  const result = await scan({root:path.join(root,'missing'),mode:'full'});
  assert.equal(result.skipped,1); assert.equal(result.files,0);
});
test('folder totals include small and nested files without double counting siblings', async t => {
  const root = await fixture(t); const result = await scan({root,mode:'full',minSize:1,folderMinSize:1});
  const downloads = result.folderResults.find(f => f.path === path.join(root,'Downloads'));
  assert.equal(downloads.size,500); assert.equal(downloads.files,2); assert.equal(downloads.partial,false);
  assert.equal(result.folderResults.find(f => f.name === 'Documents').size,1);
  assert.equal(result.folderResults.find(f => f.name === 'nested').size,200);
  assert.ok(!result.folderResults.some(f => f.path === root));
});
test('scanned installation folders replace estimates even when individual files are below threshold', async t => {
  const root = await fixture(t); let progress;
  const applications = [{name:'Sample app',path:path.join(root,'Downloads'),size:9000,sizeSource:'Estimated'}, {name:'Unscanned app',path:path.join(root,'absent'),size:1234,sizeSource:'Estimated'}];
  await scan({root,mode:'full',minSize:1,folderMinSize:1000,applications,onProgress:p=>progress=p});
  const measured = progress.applications.find(a=>a.name === 'Sample app');
  assert.equal(measured.size,500); assert.equal(measured.sizeSource,'Scanned folder');
  assert.equal(progress.applications.find(a=>a.name === 'Unscanned app').size,1234);
});
test('quick scan keeps estimates for applications outside personal folders', async t => {
  const root = await fixture(t); let progress;
  await scan({root,mode:'quick',applications:[{name:'App',path:path.join(root,'hidden'),size:10000,sizeSource:'Estimated'}],onProgress:p=>progress=p});
  assert.equal(progress.applications[0].size,10000); assert.equal(progress.applications[0].sizeSource,'Estimated');
});
test('cancelled folder totals are partial and never counted twice', async t => {
  const root = await fixture(t); let stop = false, last;
  await scan({root,mode:'full',minSize:1,folderMinSize:1,concurrency:1,progressInterval:0,cancelled:()=>stop,onProgress:p=>{last=p;if(!p.done && p.folders>=2 && p.files>=2) stop=true;}});
  assert.equal(last.cancelled,true);
  assert.equal(new Set(last.folderResults.map(f=>f.path)).size,last.folderResults.length);
  assert.ok(last.folderResults.length>0);
  assert.ok(last.folderResults.some(f=>f.partial));
  assert.ok(last.folderResults.every(f=>f.size <= 1501));
});
