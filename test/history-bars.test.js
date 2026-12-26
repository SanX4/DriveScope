'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {capacityBar, rowBar, amount, describeRow, describeBar, sinceLabel, split, usedShare, MIN_VISIBLE} = require('../crates/drivescope-tauri/ui/history-bars');
const {compare} = require('../crates/drivescope-tauri/ui/scan-history');

const GB = 1024 ** 3;
const fmt = n => (n / GB).toFixed(1) + ' GB';
const near = (a, b, msg) => assert.ok(Math.abs(a - b) < 1e-9, `${msg || ''} ${a} vs ${b}`);
const scan = (o = {}) => ({at: 1, scope: 'C:\\', mode: 'full', whole: true, bytes: 100 * GB, total: 200 * GB, free: 80 * GB, files: 10, ...o});
const cmp = (prev, now) => ({used: (now.total - now.free) - (prev.total - prev.free)});

test('a drive that grew: the old fill stays calm, the growth is added after it, the rest is free space', () => {
  const prev = scan({free: 80 * GB}), now = scan({free: 60 * GB});
  const b = capacityBar(prev, now, cmp(prev, now));
  assert.equal(b.basis, 'drive');
  near(b.kept, .6); near(b.added, .1); assert.equal(b.freed, 0); near(b.from, .6);
  assert.equal(b.delta, 20 * GB); assert.equal(b.used, 140 * GB); assert.equal(b.total, 200 * GB); assert.equal(b.free, 60 * GB);
  assert.ok(b.kept + b.added + b.freed <= 1);
});

test('a drive that freed space: what is left stays calm, the freed part is its own share, and the bar starts at the old fill', () => {
  const prev = scan({free: 60 * GB}), now = scan({free: 90 * GB});
  const b = capacityBar(prev, now, cmp(prev, now));
  near(b.kept, .55); near(b.freed, .15); assert.equal(b.added, 0); near(b.from, .7);
  assert.equal(b.delta, -30 * GB);
});

test('no change draws no red and no green', () => {
  const prev = scan(), now = scan();
  const b = capacityBar(prev, now, cmp(prev, now));
  assert.equal(b.added, 0); assert.equal(b.freed, 0); assert.equal(b.delta, 0); near(b.kept, .6);
});

test('a change too small to see is still drawn, and never pushes the bar past full', () => {
  const prev = scan({total: 1000 * GB, free: 500 * GB}), now = scan({total: 1000 * GB, free: 499.9 * GB});
  const b = capacityBar(prev, now, cmp(prev, now));
  assert.equal(b.added, MIN_VISIBLE);
  const MB = 1024 ** 2, full = capacityBar(scan({total: 1000 * GB, free: 2 * MB}), scan({total: 1000 * GB, free: 1 * MB}), {used: MB});
  assert.equal(full.added, MIN_VISIBLE);
  assert.ok(full.kept + full.added + full.freed <= 1 + 1e-12, 'a full drive stays within its track');
  near(full.kept, 1 - MIN_VISIBLE, 'the calm part gives way to the visible change');
});

test('a folder scan has no capacity to draw: it compares the data found, on the larger of the two scans', () => {
  const prev = scan({whole: false, bytes: 40 * GB}), now = scan({whole: false, bytes: 50 * GB});
  const b = capacityBar(prev, now, cmp(prev, now));
  assert.equal(b.basis, 'scan'); assert.equal(b.total, null); assert.equal(b.free, null);
  near(b.kept, .8); near(b.added, .2); assert.equal(b.delta, 10 * GB); assert.equal(b.used, 50 * GB);
  const down = capacityBar(now, prev, cmp(now, prev));
  near(down.kept, .8); near(down.freed, .2); near(down.from, 1); assert.equal(down.delta, -10 * GB);
});

test('a whole-drive scan without Windows figures falls back to the data found', () => {
  const prev = scan({total: null, free: null, bytes: 10 * GB}), now = scan({total: null, free: null, bytes: 12 * GB});
  const b = capacityBar(prev, now, {used: null});
  assert.equal(b.basis, 'scan'); assert.equal(b.delta, 2 * GB);
  assert.equal(capacityBar(null, now, {}), null); assert.equal(capacityBar(prev, now, null), null);
});

test('a drive that was resized is drawn on its current capacity and clamped', () => {
  const prev = scan({total: 300 * GB, free: 10 * GB}), now = scan({total: 100 * GB, free: 20 * GB});
  const b = capacityBar(prev, now, cmp(prev, now));
  assert.ok(b.kept >= 0 && b.added >= 0 && b.freed >= 0 && b.kept + b.added + b.freed <= 1 + 1e-12);
  near(b.kept, .8);
});

test('folder row bars use the folder\'s own size as the full width', () => {
  const g = rowBar({path: 'C:\\Users', before: 59 * GB, after: 64.5 * GB, delta: 5.5 * GB, status: 'grew'});
  assert.equal(g.kind, 'grew'); near(g.change, 5.5 / 64.5); near(g.keep + g.change, 1); assert.equal(g.bound, false);
  const s = rowBar({path: 'C:\\Edge', before: 1.6 * GB, after: .8 * GB, delta: -.8 * GB, status: 'shrank'});
  assert.equal(s.kind, 'shrank'); near(s.change, .5); near(s.keep, .5);
  const doubled = rowBar({path: 'C:\\A', before: 1 * GB, after: 2 * GB, delta: 1 * GB, status: 'grew'});
  near(doubled.change, .5);
});

test('a folder in only one list is a lower bound: striped, grew or shrank by at least', () => {
  const n = rowBar({path: 'C:\\New', before: null, after: 2.9 * GB, delta: 2 * GB, status: 'new', atLeast: true});
  assert.equal(n.bound, true); assert.equal(n.kind, 'grew'); near(n.change, 2 / 2.9);
  const d = rowBar({path: 'C:\\Gone', before: 1.2 * GB, after: null, delta: -1.1 * GB, status: 'dropped', atLeast: true});
  assert.equal(d.bound, true); assert.equal(d.kind, 'shrank'); near(d.change, 1.1 / 1.2);
  const empty = rowBar({path: 'C:\\Z', before: 0, after: 0, delta: 1, status: 'grew'});
  assert.equal(empty.change, 0); assert.equal(empty.keep, 1);
});

test('amounts carry the sign, and a bound says so with ≥ for growth and ≤ for shrinking', () => {
  assert.equal(amount(5.5 * GB, fmt, false), '+5.5 GB');
  assert.equal(amount(-1.1 * GB, fmt, false), '−1.1 GB');
  assert.equal(amount(2 * GB, fmt, true), '≥ +2.0 GB');
  assert.equal(amount(-2 * GB, fmt, true), '≤ −2.0 GB');
  assert.equal(amount(0, fmt, false), '0.0 GB');
});

test('row sentences keep every honesty rule', () => {
  assert.equal(describeRow({path: 'C:\\Users\\Me', before: 59 * GB, after: 64.5 * GB, delta: 5.5 * GB, status: 'grew'}, fmt), 'Me: 59.0 GB → 64.5 GB, grew by 5.5 GB');
  const n = describeRow({path: 'C:\\D3D', before: null, after: 2.9 * GB, delta: 2.9 * GB, status: 'new', atLeast: true, partial: true}, fmt);
  assert.match(n, /new among the largest folders/); assert.match(n, /by at least 2\.9 GB/); assert.match(n, /not fully read/);
  const d = describeRow({path: 'C:\\Old', before: 1 * GB, after: null, delta: -.9 * GB, status: 'dropped', atLeast: true}, fmt);
  assert.match(d, /no longer among the largest folders/); assert.match(d, /shrank by at least 0\.9 GB/);
});

test('bar sentences name the used space and the change', () => {
  const prev = scan({free: 80 * GB}), now = scan({free: 60 * GB});
  assert.equal(describeBar(capacityBar(prev, now, cmp(prev, now)), fmt), 'Used 140.0 GB of 200.0 GB, 20.0 GB more than the last scan');
  assert.match(describeBar(capacityBar(now, prev, cmp(now, prev)), fmt), /20\.0 GB less than the last scan/);
  assert.match(describeBar(capacityBar(prev, prev, cmp(prev, prev)), fmt), /the same as the last scan/);
  assert.match(describeBar(capacityBar(scan({whole: false, bytes: 1}), scan({whole: false, bytes: 2}), {used: 0}), fmt), /^Data found /);
  assert.equal(describeBar(null, fmt), '');
});

test('"since" says the time for today and the date for earlier days', () => {
  const noon = new Date(2026, 10, 24, 12, 39).getTime();
  const today = sinceLabel(new Date(2026, 10, 24, 9, 5).getTime(), noon, 'en-US');
  assert.match(today, /^since 9:05\s?AM$/);
  assert.equal(sinceLabel(new Date(2026, 10, 23, 15, 44).getTime(), noon, 'en-US'), 'since Nov 23');
  assert.equal(sinceLabel(new Date(2025, 11, 31, 10, 0).getTime(), noon, 'en-US'), 'since Dec 31, 2025');
});

test('the list shows three rows and offers the rest', () => {
  const rows = [1, 2, 3, 4, 5, 6, 7];
  assert.deepEqual(split(rows, false), {visible: [1, 2, 3], more: 4});
  assert.deepEqual(split(rows, true), {visible: rows, more: 4});
  assert.deepEqual(split([1, 2], false), {visible: [1, 2], more: 0});
});

test('usedShare tolerates missing figures', () => {
  assert.equal(usedShare(scan({free: 50 * GB, total: 200 * GB})), .75);
  assert.equal(usedShare(scan({free: null})), null);
  assert.equal(usedShare(scan({total: 0})), null);
  assert.equal(usedShare(null), null);
  assert.equal(usedShare(scan({total: 100, free: -5})), 1, 'never more than full');
  assert.equal(usedShare(scan({total: 100, free: 150})), 0, 'never less than empty');
});

test('it reads the real comparison: grew, shrank and lower-bound rows from scan-history compare()', () => {
  const folder = (path, size) => ({path, size, files: 1, partial: 0});
  const entry = (at, bytes, free, top) => ({v: 1, at, scope: 'C:\\', mode: 'full', whole: true, files: 5, folderCount: 3, bytes, total: 200 * GB, free, floor: 10 * 1024 ** 2, top, types: [], exclusions: []});
  const prev = entry(1, 100 * GB, 80 * GB, [folder('C:\\A', 10 * GB), folder('C:\\B', 5 * GB), folder('C:\\C', 3 * GB)]);
  const now = entry(2, 110 * GB, 70 * GB, [folder('C:\\A', 14 * GB), folder('C:\\B', 4 * GB), folder('C:\\D', 2 * GB)]);
  const c = compare(prev, now);
  const bar = capacityBar(prev, now, c);
  assert.equal(bar.delta, 10 * GB); near(bar.added, .05);
  const bars = c.growing.concat(c.shrinking).map(r => [r.path.slice(3), rowBar(r)]);
  const by = Object.fromEntries(bars);
  assert.equal(by.A.kind, 'grew'); assert.equal(by.A.bound, false);
  assert.equal(by.B.kind, 'shrank'); assert.equal(by.B.bound, false);
  assert.equal(by.D.kind, 'grew'); assert.equal(by.D.bound, true);
  assert.equal(by.C.kind, 'shrank'); assert.equal(by.C.bound, true);
});
