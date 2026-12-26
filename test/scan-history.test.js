'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const H = require('../crates/drivescope-tauri/ui/scan-history');

const MB = 1024 ** 2, GB = 1024 ** 3;
const drive = {root: 'F:\\', total: 1000 * GB, free: 400 * GB};
const folder = (path, size, extra = {}) => ({path, name: path.split('\\').pop(), size, files: 10, partial: false, ...extra});
const final = (over = {}) => ({
  done: true, cancelled: false, scope: 'F:\\', mode: 'full', engine: 'native', files: 1000, folders: 90, bytes: 500 * GB, allocatedBytes: 510 * GB, skipped: 3,
  folderMinSize: 10 * MB, exclusions: [], extensions: [{ext: '.mp4', bytes: 100 * GB, count: 20}, {ext: '.zip', bytes: 50 * GB, count: 5}],
  folderResults: [folder('F:\\Media', 100 * GB), folder('F:\\Games', 80 * GB), folder('F:\\Media\\Raw', 60 * GB)], ...over
});
const entry = (over = {}, driveInfo = drive, at = 1_000) => H.summarize(final(over), driveInfo, at);

test('a finished scan is summarized: totals, drive space, largest folders and types', () => {
  const e = entry();
  assert.equal(e.scope, 'F:\\'); assert.equal(e.mode, 'full'); assert.equal(e.whole, true); assert.equal(e.engine, 'native');
  assert.equal(e.files, 1000); assert.equal(e.folderCount, 90); assert.equal(e.bytes, 500 * GB); assert.equal(e.allocated, 510 * GB);
  assert.equal(e.total, 1000 * GB); assert.equal(e.free, 400 * GB);
  assert.deepEqual(e.top.map(f => f.path), ['F:\\Media', 'F:\\Games', 'F:\\Media\\Raw']);
  assert.deepEqual(e.types.map(t => t.ext), ['.mp4', '.zip']);
  assert.equal(e.floor, 10 * MB, 'a list that is not full is complete down to the scan\'s folder minimum');
});

test('stopped, failed and unfinished scans are not summarized', () => {
  assert.equal(H.summarize(final({cancelled: true}), drive, 1), null);
  assert.equal(H.summarize(final({error: 'boom'}), drive, 1), null);
  assert.equal(H.summarize(final({done: false}), drive, 1), null);
  assert.equal(H.summarize(null, drive, 1), null);
  assert.equal(H.summarize(final({mode: 'sideways'}), drive, 1), null);
});

test('a folder scope is not a whole-drive scan, and the trailing slash does not matter', () => {
  assert.equal(entry({scope: 'F:\\Media'}).whole, false);
  assert.equal(entry({scope: 'f:'}).whole, true);
  assert.equal(H.summarize(final(), null, 1).whole, false);
  assert.equal(H.summarize(final(), null, 1).total, null);
});

test('only the 200 largest folders are kept, ranked by size then path, and the floor is the smallest one kept', () => {
  const many = Array.from({length: 450}, (_, i) => folder('F:\\d' + String(i).padStart(3, '0'), (1000 - i) * MB));
  const e = entry({folderResults: [...many].reverse()});
  assert.equal(e.top.length, H.TOP_FOLDERS);
  assert.equal(e.top[0].path, 'F:\\d000'); assert.equal(e.top[199].path, 'F:\\d199');
  assert.equal(e.floor, e.top[199].size, 'everything not kept is at most the 200th size');
  const ties = entry({folderResults: [folder('F:\\b', 5 * GB), folder('F:\\a', 5 * GB), folder('F:\\c', 6 * GB)]});
  assert.deepEqual(ties.top.map(f => f.path), ['F:\\c', 'F:\\a', 'F:\\b']);
});

test('malformed folder and type rows are dropped, long paths are left out instead of cut, types are capped', () => {
  const long = 'F:\\' + 'x'.repeat(2000);
  const e = entry({
    folderResults: [folder('F:\\Good', GB), {path: 5, size: 1}, {path: 'F:\\NoSize'}, {path: 'F:\\Negative', size: -1}, folder(long, 2 * GB), null, folder('F:\\Fractional', 1.5)],
    extensions: [...Array.from({length: 40}, (_, i) => ({ext: '.e' + i, bytes: (100 - i) * MB, count: 1})), {ext: '', bytes: 5}, {bytes: 5}, null]
  });
  assert.deepEqual(e.top.map(f => f.path), ['F:\\Good']);
  assert.equal(e.types.length, H.TOP_TYPES);
  assert.equal(e.types[0].ext, '.e0');
});

test('exclusions are stored sorted, lower-case and without duplicates', () => {
  assert.deepEqual(entry({exclusions: ['F:\\B', 'F:\\a', 'f:\\A']}).exclusions, ['f:\\a', 'f:\\b']);
});

test('only like is compared with like: same mode and same scanned folder', () => {
  const whole = entry(), same = entry({}, drive, 2_000), folderScan = entry({scope: 'F:\\Media'}, drive, 3_000), quick = entry({mode: 'quick'}, drive, 4_000);
  assert.ok(H.comparable(whole, same));
  assert.ok(!H.comparable(whole, folderScan));
  assert.ok(!H.comparable(whole, quick));
  assert.ok(H.comparable(folderScan, entry({scope: 'f:\\media\\'}, drive, 5_000)));
  assert.equal(H.compare(whole, folderScan), null);
});

test('the previous scan is the newest earlier one of the same kind', () => {
  const a = entry({}, drive, 1_000), q = entry({mode: 'quick'}, drive, 2_000), b = entry({}, drive, 3_000), c = entry({}, drive, 4_000);
  const list = [c, b, q, a];
  assert.equal(H.previousFor(list, c).at, 3_000);
  assert.equal(H.previousFor(list, b).at, 1_000);
  assert.equal(H.previousFor(list, a), null);
  assert.equal(H.previousFor(list, q), null, 'the quick scan has no earlier quick scan');
  assert.equal(H.previousFor([], c), null);
});

test('comparison: totals, drive space and the folders that changed most', () => {
  const before = entry({bytes: 500 * GB, files: 1000, folderResults: [folder('F:\\Media', 100 * GB), folder('F:\\Games', 80 * GB), folder('F:\\Docs', 20 * GB)]}, {root: 'F:\\', total: 1000 * GB, free: 400 * GB}, 1_000);
  const after = entry({bytes: 530 * GB, files: 1100, allocatedBytes: 545 * GB, folderResults: [folder('f:\\media', 130 * GB), folder('F:\\Games', 70 * GB), folder('F:\\Docs', 20 * GB)]}, {root: 'F:\\', total: 1000 * GB, free: 350 * GB}, 9_000);
  const c = H.compare(before, after);
  assert.equal(c.bytes, 30 * GB); assert.equal(c.files, 100); assert.equal(c.allocated, 35 * GB);
  assert.equal(c.used, 50 * GB); assert.equal(c.free, -50 * GB);
  assert.equal(c.since, 1_000); assert.equal(c.now, 9_000); assert.ok(c.sameExclusions);
  assert.deepEqual(c.growing.map(r => [r.path, r.delta, r.status]), [['f:\\media', 30 * GB, 'grew']], 'matched by path regardless of case; unchanged folders are not listed');
  assert.deepEqual(c.shrinking.map(r => [r.path, r.delta, r.status]), [['F:\\Games', -10 * GB, 'shrank']]);
  assert.equal(c.growing[0].before, 100 * GB); assert.equal(c.growing[0].after, 130 * GB);
});

test('comparison: values the scans did not report give null, not a made-up change', () => {
  const c = H.compare(H.summarize(final({allocatedBytes: undefined}), null, 1), H.summarize(final({allocatedBytes: 5}), null, 2));
  assert.equal(c.allocated, null); assert.equal(c.used, null); assert.equal(c.free, null);
});

test('comparison: a folder in only one list is a lower bound against the other scan\'s floor, and is dropped when that says nothing', () => {
  const before = entry({folderResults: [folder('F:\\Both', 50 * GB), folder('F:\\Gone', 40 * GB), folder('F:\\Small', 11 * MB)]}, drive, 1);
  const after = entry({folderResults: [folder('F:\\Both', 50 * GB), folder('F:\\New', 30 * GB), folder('F:\\Barely', 12 * MB)]}, drive, 2);
  const c = H.compare(before, after);
  // floor of both lists is 10 MB (neither list was full)
  assert.deepEqual(c.growing.map(r => [r.path, r.status, r.atLeast, r.delta]), [['F:\\New', 'new', true, 30 * GB - 10 * MB], ['F:\\Barely', 'new', true, 2 * MB]]);
  assert.deepEqual(c.shrinking.map(r => [r.path, r.status, r.atLeast, r.delta]), [['F:\\Gone', 'dropped', true, 10 * MB - 40 * GB], ['F:\\Small', 'dropped', true, -1 * MB]]);

  // A full previous list has a high floor: a new folder below it says nothing about growth.
  const crowded = Array.from({length: 200}, (_, i) => folder('F:\\c' + i, (1000 - i) * MB + 500 * MB));
  const full = entry({folderResults: crowded}, drive, 3), floor = full.floor;
  const next = entry({folderResults: [folder('F:\\Newcomer', floor - MB), folder('F:\\Big', floor + 3 * MB)]}, drive, 4);
  const d = H.compare(full, next);
  assert.deepEqual(d.growing.map(r => [r.path, r.delta]), [['F:\\Big', 3 * MB]], 'a folder under the old floor is not reported as grown');
  assert.ok(d.shrinking.every(r => r.status === 'dropped'));
});

test('comparison lists are ranked by size of change, ties by path, and capped', () => {
  const a = Array.from({length: 30}, (_, i) => folder('F:\\f' + String(i).padStart(2, '0'), 10 * GB));
  const b = a.map((f, i) => ({...f, size: f.size + (i < 15 ? 5 * GB : (i + 1) * MB)}));
  const c = H.compare(entry({folderResults: a}, drive, 1), entry({folderResults: b}, drive, 2));
  assert.equal(c.growing.length, H.MAX_SHOWN);
  assert.deepEqual(c.growing.slice(0, 3).map(r => r.path), ['F:\\f00', 'F:\\f01', 'F:\\f02'], 'equal changes are ordered by path');
  assert.equal(H.compare(entry({folderResults: a}, drive, 1), entry({folderResults: b}, drive, 2), {limit: 2}).growing.length, 2);
});

test('comparison says when the exclusions differ', () => {
  const c = H.compare(entry({exclusions: ['F:\\x']}, drive, 1), entry({exclusions: []}, drive, 2));
  assert.equal(c.sameExclusions, false);
});

test('partial folders are flagged on either side', () => {
  const c = H.compare(entry({folderResults: [folder('F:\\A', GB, {partial: true})]}, drive, 1), entry({folderResults: [folder('F:\\A', 2 * GB)]}, drive, 2));
  assert.equal(c.growing[0].partial, true);
});

test('overview gives the current scan, the previous comparable one, the comparison and the light list', () => {
  const a = entry({}, drive, 1_000), b = entry({}, drive, 2_000), other = entry({scope: 'F:\\Media'}, drive, 3_000);
  const view = H.overview([other, b, a], b);
  assert.equal(view.current.at, 2_000); assert.equal(view.previous.at, 1_000); assert.ok(view.comparison);
  assert.deepEqual(view.entries.map(e => e.at), [3_000, 2_000, 1_000]);
  assert.equal(view.entries[0].top, undefined, 'the list never carries folder paths of other scans');
  const first = H.overview([a], a);
  assert.equal(first.previous, null); assert.equal(first.comparison, null);
  for (const missing of [null, undefined]) {
    const none = H.overview([], missing);
    assert.equal(none.current, null); assert.equal(none.previous, null); assert.equal(none.comparison, null); assert.deepEqual(none.entries, []);
  }
});

test('adding an entry keeps the newest 20 and gives every entry its own time', () => {
  let list = [];
  for (let i = 0; i < 25; i++) list = H.withEntry(list, entry({files: i}, drive, 5_000)).entries;   // same millisecond each time
  assert.equal(list.length, H.MAX_ENTRIES);
  assert.deepEqual(list.map(e => e.files), Array.from({length: 20}, (_, i) => 24 - i));
  assert.equal(new Set(list.map(e => e.at)).size, 20);
  assert.ok(list.every((e, i) => i === 0 || list[i - 1].at > e.at));
});

test('reading stored history never throws and drops what is unusable', () => {
  assert.deepEqual(Object.keys(H.sanitize(null).volumes), []);
  assert.deepEqual(Object.keys(H.sanitize([]).volumes), []);
  assert.deepEqual(Object.keys(H.sanitize('text').volumes), []);
  assert.deepEqual(Object.keys(H.sanitize({volumes: []}).volumes), []);
  const good = entry({}, drive, 7_000);
  const messy = H.sanitize(JSON.parse(JSON.stringify({version: 1, volumes: {
    'vol:AAAA': {root: 'F:\\', entries: [good, {at: 'x'}, null, {...good, at: 7_000}, {...good, mode: 'weird', at: 8_000}, {...good, bytes: -5, at: 9_000}, {...good, at: 6_000, top: 'nope', types: 7, exclusions: 'x'}]},
    'vol:BBBB': {root: 'E:\\', entries: 'not a list'},
    'vol:CCCC': null
  }})));
  assert.deepEqual(Object.keys(messy.volumes), ['vol:AAAA']);
  assert.deepEqual(messy.volumes['vol:AAAA'].entries.map(e => e.at), [7_000, 6_000], 'invalid rows and a repeated time are dropped');
  assert.deepEqual(messy.volumes['vol:AAAA'].entries[1].top, []);
});

test('remembering scans is on unless the file explicitly says false', () => {
  for (const raw of [null, {}, [], 'x', {enabled: true}, {enabled: 'no'}, {enabled: 0}, {enabled: null}]) assert.equal(H.sanitize(raw).enabled, true);
  assert.equal(H.sanitize({enabled: false}).enabled, false);
  assert.equal(H.sanitize({enabled: false, volumes: {}}).version, 1);
});

test('a stored key named __proto__ is not kept and cannot reach the prototype', () => {
  const good = JSON.parse(JSON.stringify(entry({}, drive, 3_000)));
  const stored = JSON.parse(JSON.stringify({volumes: {'vol:OK': {root: 'F:\\', entries: [good]}}}).replace('{"volumes":{', '{"volumes":{"__proto__":{"root":"x","entries":[' + JSON.stringify(good) + ']},'));
  assert.ok(Object.keys(stored.volumes).includes('__proto__'), 'the fixture really carries an own __proto__ key');
  const clean = H.sanitize(stored);
  assert.deepEqual(Object.keys(clean.volumes), ['vol:OK']);
  assert.equal(Object.getPrototypeOf(clean.volumes), null);
  assert.equal({}.root, undefined);
});

test('per volume at most 20 entries are read back, and only the 64 most recent volumes survive', () => {
  const many = Array.from({length: 30}, (_, i) => ({...entry({}, drive, 1_000 + i)}));
  const volumes = {big: {root: 'F:\\', entries: many}};
  for (let i = 0; i < 70; i++) volumes['v' + i] = {root: 'E:\\', entries: [entry({}, drive, 100_000 + i)]};
  const read = H.sanitize({volumes});
  assert.equal(Object.keys(read.volumes).length, H.MAX_VOLUMES);
  assert.equal(read.volumes.v69.entries.length, 1);
  assert.equal(read.volumes.v0, undefined, 'the oldest volumes are the ones that go');
  const only = H.sanitize({volumes: {big: {root: 'F:\\', entries: many}}});
  assert.equal(only.volumes.big.entries.length, 20);
  assert.equal(only.volumes.big.entries[0].at, 1_029);
});
