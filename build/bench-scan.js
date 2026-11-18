'use strict';
// Compares the JavaScript scanner with the native helper.
//   node build/bench-scan.js                       generate a tree in the temp folder (default 300000 files, 30000 folders)
//   node build/bench-scan.js --files 100000 --dirs 10000
//   node build/bench-scan.js --root D:\Some\Folder  scan an existing folder (read-only); nothing is generated
// Numbers are warm-cache: each engine is run once to warm, then timed. Real-world cold scans are slower for both.
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const {scan} = require('../src/scanner');
const {scanNative, nativeAvailable} = require('../src/native-engine');
const nativePath = path.resolve(__dirname, '../native/drivescope-scan/target/release/drivescope-scan.exe');
const arg = (name, fallback) => {const i = process.argv.indexOf('--' + name); return i > 0 ? process.argv[i + 1] : fallback;};
const files = Number(arg('files', 300000)), dirs = Number(arg('dirs', 30000)), given = arg('root', '');

async function generate() {
  const root = await fs.mkdtemp(path.join(os.tmpdir(), 'ds-bench-'));
  console.log(`Generating ${files.toLocaleString()} files in ${dirs.toLocaleString()} folders under ${root} ...`);
  const started = Date.now(), made = [];
  for (let d = 0; d < dirs; d++) {
    const dir = path.join(root, 'g' + (d % 50), 'p' + (d % 7), 'd' + d);
    await fs.mkdir(dir, {recursive: true}); made.push(dir);
  }
  const body = Buffer.alloc(2048, 1);
  let next = 0;
  await Promise.all(Array.from({length: 32}, async () => {
    while (next < files) {const i = next++; await fs.writeFile(path.join(made[i % made.length], `f${i}.${['bin', 'txt', 'mp4', 'zip', 'jpg'][i % 5]}`), body);}
  }));
  console.log(`Generated in ${((Date.now() - started) / 1000).toFixed(1)} s`);
  return root;
}
const time = async (label, run) => {
  const t0 = process.hrtime.bigint(), start = process.memoryUsage().rss;
  const result = await run();
  const ms = Number(process.hrtime.bigint() - t0) / 1e6;
  console.log(`${label.padEnd(16)} ${(ms / 1000).toFixed(2).padStart(7)} s   ${Math.round(result.files / (ms / 1000)).toLocaleString().padStart(10)} files/s   (${result.files.toLocaleString()} files, ${result.folders.toLocaleString()} folders, ${result.bytes.toLocaleString()} bytes)`);
  return {ms, result};
};
(async () => {
  if (!await nativeAvailable(nativePath)) throw new Error('Build the helper first: cd native/drivescope-scan; cargo build --release');
  const root = given ? path.resolve(given) : await generate();
  try {
    const options = {root, mode: 'full', minSize: 1, folderMinSize: 1};
    await scan({...options}); await scanNative({...options, nativePath});
    const js = await time('JavaScript', () => scan({...options}));
    const native = await time('Native helper', () => scanNative({...options, nativePath}));
    console.log(`\nSpeed-up: ${(js.ms / native.ms).toFixed(2)}x`);
    for (const key of ['files', 'folders', 'bytes']) if (js.result[key] !== native.result[key]) console.log(`WARNING: ${key} differs (JS ${js.result[key]} vs native ${native.result[key]}); fine only if the tree changed while scanning.`);
  } finally {
    if (!given) await fs.rm(root, {recursive: true, force: true});
  }
})().catch(e => {console.error(e); process.exitCode = 1;});
