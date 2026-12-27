'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const {createStore: makeStore} = require('../crates/drivescope-tauri/ui/history-store');
const fsIo = require('./helpers/fs-io');
const createStore = file => makeStore(fsIo(file));
const {summarize} = require('../crates/drivescope-tauri/ui/scan-history');

const drive = {root: 'F:\\', total: 1000, free: 400};
const scan = (files, at = 1_000) => summarize({done: true, scope: 'F:\\', mode: 'full', engine: 'js', files, folders: 1, bytes: 10, skipped: 0, folderResults: [{path: 'F:\\A', size: 5, files: 1}], extensions: [{ext: '.a', bytes: 5, count: 1}], exclusions: []}, drive, at);
async function workspace(fn) {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'ds-history-'));
  try {await fn(dir, path.join(dir, 'scan-history.json'));} finally {await fs.rm(dir, {recursive: true, force: true});}
}

test('a recorded scan is read back, newest first, and no temporary file is left', async () => workspace(async (dir, file) => {
  const store = createStore(file);
  assert.deepEqual(await store.read('vol:A'), []);
  await store.record('vol:A', 'F:\\', scan(1, 1_000));
  const second = await store.record('vol:A', 'F:\\', scan(2, 2_000));
  assert.equal(second.entry.files, 2);
  const read = await store.read('vol:A');
  assert.deepEqual(read.map(e => e.files), [2, 1]);
  assert.deepEqual(read[0].top.map(f => f.path), ['F:\\A']);
  assert.deepEqual((await fs.readdir(dir)).sort(), ['scan-history.json']);
}));

test('history is per volume: the same drive letter with another serial starts empty', async () => workspace(async (dir, file) => {
  const store = createStore(file);
  await store.record('vol:AAAA', 'E:\\', scan(1));
  assert.equal((await store.read('vol:AAAA')).length, 1);
  assert.deepEqual(await store.read('vol:BBBB'), []);
  await store.record('vol:BBBB', 'E:\\', scan(2));
  assert.equal((await store.read('vol:AAAA')).length, 1);
}));

test('only the newest 20 scans of a volume are kept', async () => workspace(async (dir, file) => {
  const store = createStore(file);
  for (let i = 0; i < 23; i++) await store.record('vol:A', 'F:\\', scan(i, 1_000 + i));
  const read = await store.read('vol:A');
  assert.equal(read.length, 20);
  assert.equal(read[0].files, 22); assert.equal(read[19].files, 3);
}));

test('scans recorded at the same moment are all kept, in order', async () => workspace(async (dir, file) => {
  const store = createStore(file);
  await Promise.all(Array.from({length: 10}, (_, i) => store.record('vol:A', 'F:\\', scan(i, 5_000))));
  const read = await store.read('vol:A');
  assert.equal(read.length, 10);
  assert.deepEqual(read.map(e => e.files).sort((a, b) => a - b), [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
  assert.equal(new Set(read.map(e => e.at)).size, 10);
}));

test('clearing forgets one volume only', async () => workspace(async (dir, file) => {
  const store = createStore(file);
  await store.record('vol:A', 'F:\\', scan(1)); await store.record('vol:A', 'F:\\', scan(2)); await store.record('vol:B', 'E:\\', scan(3));
  assert.equal(await store.clear('vol:A'), 2);
  assert.deepEqual(await store.read('vol:A'), []);
  assert.equal((await store.read('vol:B')).length, 1);
  assert.equal(await store.clear('vol:A'), 0);
  assert.equal(await store.clear('vol:unknown'), 0);
}));

test('clearing a volume that was never stored does not create the file', async () => workspace(async (dir, file) => {
  assert.equal(await createStore(file).clear('vol:A'), 0);
  await assert.rejects(fs.access(file), {code: 'ENOENT'});
}));

test('a damaged file is set aside, history starts again, and the next scan is kept', async () => workspace(async (dir, file) => {
  await fs.writeFile(file, '{"volumes": {"vol:A": {"entries": [');   // cut off mid-write
  const store = createStore(file);
  assert.deepEqual(await store.read('vol:A'), [], 'reading a damaged file does not throw');
  await store.record('vol:A', 'F:\\', scan(1));
  assert.equal((await store.read('vol:A')).length, 1);
  assert.equal(await fs.readFile(file + '.bad', 'utf8'), '{"volumes": {"vol:A": {"entries": [', 'the damaged text is kept for recovery');
}));

test('a file that parses but holds the wrong thing is treated as empty and then replaced by valid history', async () => workspace(async (dir, file) => {
  await fs.writeFile(file, '[1, 2, 3]');
  const store = createStore(file);
  assert.deepEqual(await store.read('vol:A'), []);
  await store.record('vol:A', 'F:\\', scan(1));
  assert.equal(JSON.parse(await fs.readFile(file, 'utf8')).version, 1);
}));

test('remembering is on by default, the choice is stored, and recording or clearing never changes it', async () => workspace(async (dir, file) => {
  const store = createStore(file);
  assert.equal(await store.enabled(), true);
  assert.equal(await store.setEnabled(true), true);
  await assert.rejects(fs.access(file), {code: 'ENOENT'}, 'asking for what is already true writes nothing');
  assert.equal(await store.setEnabled(false), false);
  assert.equal(await createStore(file).enabled(), false, 'the choice survives a restart');
  await store.record('vol:A', 'F:\\', scan(1));
  assert.equal(await store.enabled(), false);
  await store.clear('vol:A');
  assert.equal(await store.enabled(), false);
  assert.equal(await store.setEnabled(true), true);
  assert.equal(await createStore(file).enabled(), true);
  assert.equal(JSON.parse(await fs.readFile(file, 'utf8')).enabled, true);
}));

test('a damaged file does not quietly switch remembering back on', async () => workspace(async (dir, file) => {
  await fs.writeFile(file, '{"version":1,"enabled":false,"volumes":{"vol:A":{"entries":[');
  const store = createStore(file);
  assert.equal(await store.enabled(), false);
  await fs.writeFile(file, '{"version":1,"volumes":{"vol:A":{"entries":[');
  assert.equal(await store.enabled(), true, 'without a recorded choice the default applies');
  await fs.writeFile(file, '{"version":1,"enabled":false,"volumes":{"vol:A":{"entries":[');
  assert.equal(await store.setEnabled(false), false);
  assert.equal(JSON.parse(await fs.readFile(file, 'utf8')).enabled, false, 'the repaired file keeps the choice');
  assert.ok((await fs.readdir(dir)).includes('scan-history.json.bad'));
}));

test('a failed write leaves the earlier history intact and reports the failure', async () => workspace(async (dir, file) => {
  const store = createStore(file);
  await store.record('vol:A', 'F:\\', scan(1));
  await fs.mkdir(file + '.tmp');                      // the temporary file cannot be created
  await fs.writeFile(path.join(file + '.tmp', 'x'), 'x');
  await assert.rejects(store.record('vol:A', 'F:\\', scan(2)));
  await fs.rm(file + '.tmp', {recursive: true, force: true});
  assert.deepEqual((await store.read('vol:A')).map(e => e.files), [1]);
  await store.record('vol:A', 'F:\\', scan(3));        // and the queue keeps working afterwards
  assert.deepEqual((await store.read('vol:A')).map(e => e.files), [3, 1]);
}));
