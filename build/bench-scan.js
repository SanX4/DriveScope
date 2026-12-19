'use strict';
// Compares the engine (as the drivescope-scan.exe command-line program) with the reference JavaScript scanner the tests
// use, in separate processes so peak memory can be measured.
//   node build/bench-scan.js                               generate a tree in the temp folder (300000 files, 30000 folders)
//   node build/bench-scan.js --files 100000 --dirs 10000
//   node build/bench-scan.js --root D:\Some\Folder          scan an existing folder or drive (read-only); nothing is generated
//   node build/bench-scan.js --order native,js,native,js    run order (default). The first run of a tree is the cold-cache one.
// Peak memory: the JavaScript scan runs inside its own process (peak resident set, as reported by Node). The native
// helper is a child of that process, so its working set is sampled with tasklist every ~100 ms (a close estimate).
// A tree you generate here is warm in the OS cache; scan a real drive that has not been read recently to see cold timing.
const fs = require('node:fs/promises');
const path = require('node:path');
const os = require('node:os');
const {spawn, execFile} = require('node:child_process');
const nativePath = path.resolve(__dirname, '../native/drivescope-scan/target/release/drivescope-scan.exe');
const arg = (name, fallback) => {const i = process.argv.indexOf('--' + name); return i > 0 ? process.argv[i + 1] : fallback;};

async function child(engine, root) {
  const {scan} = require('../test/helpers/reference/scanner');
  const {scanNative} = require('../test/helpers/reference/native-engine');
  const options = {root, mode: 'full', minSize: 1, folderMinSize: 1};
  const started = process.hrtime.bigint();
  const result = engine === 'js' ? await scan(options) : await scanNative({...options, nativePath});
  const ms = Number(process.hrtime.bigint() - started) / 1e6;
  console.log(JSON.stringify({engine, ms, files: result.files, folders: result.folders, bytes: result.bytes, skipped: result.skipped, hardlinks: result.hardlinks, nodeMaxRssMB: process.resourceUsage().maxRSS / 1024}));
}

const workingSetMB = () => new Promise(resolve => execFile('tasklist', ['/FI', 'IMAGENAME eq drivescope-scan.exe', '/FO', 'CSV', '/NH'], {windowsHide: true}, (error, out) => {
  const match = !error && /"([\d.,\u00a0 ]+) K"/.exec(out || '');
  resolve(match ? Number(match[1].replace(/\D/g, '')) / 1024 : 0);
}));

function run(engine, root) {
  return new Promise((resolve, reject) => {
    const proc = spawn(process.execPath, [__filename, '--child', engine, '--root', root], {stdio: ['ignore', 'pipe', 'inherit'], windowsHide: true});
    let out = '', peak = 0, alive = true;
    proc.stdout.on('data', chunk => {out += chunk;});
    (async () => {while (alive) {peak = Math.max(peak, await workingSetMB()); await new Promise(r => setTimeout(r, 60));}})();
    proc.on('error', reject);
    proc.on('close', code => {
      alive = false;
      try {const result = JSON.parse(out.trim().split('\n').pop()); resolve({...result, helperPeakMB: peak});}
      catch {reject(new Error(`${engine} run failed (exit ${code}): ${out}`));}
    });
  });
}

async function generate(files, dirs) {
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

(async () => {
  if (arg('child')) return child(arg('child'), arg('root'));
  const {nativeAvailable} = require('../test/helpers/reference/native-engine');
  if (!await nativeAvailable(nativePath)) throw new Error('Build the helper first: cargo build --release --manifest-path native/drivescope-scan/Cargo.toml');
  const given = arg('root', '');
  const root = given ? path.resolve(given) : await generate(Number(arg('files', 300000)), Number(arg('dirs', 30000)));
  const order = arg('order', 'native,js,native,js').split(',');
  const rows = [];
  try {
    console.log(`\nScanning ${root}\n`);
    console.log('run  engine  time      files/s     files       folders   peak memory');
    for (const [i, engine] of order.entries()) {
      const r = await run(engine, root);
      rows.push(r);
      const memory = engine === 'js' ? `${r.nodeMaxRssMB.toFixed(0)} MB (process)` : `${r.helperPeakMB.toFixed(0)} MB (helper) + ${r.nodeMaxRssMB.toFixed(0)} MB (node)`;
      console.log(`${String(i + 1).padEnd(4)} ${engine.padEnd(7)} ${(r.ms / 1000).toFixed(2).padStart(6)} s ${Math.round(r.files / (r.ms / 1000)).toLocaleString().padStart(10)} ${r.files.toLocaleString().padStart(11)} ${r.folders.toLocaleString().padStart(11)}   ${memory}`);
    }
    const best = engine => Math.min(...rows.filter(r => r.engine === engine).map(r => r.ms));
    if (rows.some(r => r.engine === 'js') && rows.some(r => r.engine === 'native')) console.log(`\nBest-of speed-up: ${(best('js') / best('native')).toFixed(2)}x   (first run is the coldest)`);
    const reference = rows[0];
    for (const r of rows) for (const key of ['files', 'folders', 'bytes']) if (r[key] !== reference[key]) console.log(`NOTE: ${key} differs between runs (${reference[key]} vs ${r[key]} for ${r.engine}); expected only if files changed during the benchmark.`);
  } finally {
    if (!given) await fs.rm(root, {recursive: true, force: true});
  }
})().catch(e => {console.error(e); process.exitCode = 1;});
