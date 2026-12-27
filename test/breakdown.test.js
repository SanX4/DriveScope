'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {reconcile, typeShares} = require('../crates/drivescope-tauri/ui/breakdown');

const drive = {root: 'C:\\', total: 1000, free: 400};
const done = {done: true, scope: 'C:\\', mode: 'full', cancelled: false, bytes: 450, skipped: 3, links: 2, excluded: 0, hardlinks: 4, hardlinksUnchecked: false};

test('a finished whole-drive full scan reconciles Windows used space with scanned bytes', () => {
  const r = reconcile(drive, done);
  assert.equal(r.eligible, true);
  assert.equal(r.used, 600);
  assert.equal(r.scanned, 450);
  assert.equal(r.gap, 150);
  assert.equal(r.share, 0.75);
  assert.deepEqual(r.reasons, ['3 items could not be read', '2 links were skipped', '4 extra hardlink names counted once']);
});

test("the container copy of WinSxS is named, and not counted among the user's exclusions", () => {
  const line = "Windows' container copy of WinSxS was left out: reading it uses up memory until a restart";
  assert.deepEqual(reconcile(drive, {...done, skipped: 0, links: 0, hardlinks: 0, excluded: 1, containers: 1}).reasons, [line]);
  assert.deepEqual(reconcile(drive, {...done, skipped: 0, links: 0, hardlinks: 0, excluded: 3, containers: 1}).reasons, ['2 excluded items', line]);
});

test('allocated bytes and cloud-only files are passed through when the scan engine reports them', () => {
  const r = reconcile(drive, {...done, allocatedBytes: 520, cloudFiles: 7, cloudBytes: 7000});
  assert.equal(r.allocated, 520);
  assert.equal(r.cloudFiles, 7);
  assert.equal(r.cloudBytes, 7000);
  const plain = reconcile(drive, done);
  assert.equal(plain.allocated, null);
  assert.equal(plain.cloudFiles, 0);
});

test('the Recycle Bin size Windows reports is passed through beside the figures, and ignored when empty or unknown', () => {
  assert.deepEqual(reconcile(drive, done, {bytes: 5000, items: 12}).bin, {bytes: 5000, items: 12});
  assert.equal(reconcile(drive, done, {bytes: 5000, items: 12}).gap, 150); // shown, never subtracted
  for (const none of [undefined, null, {bytes: 0, items: 0}, {bytes: NaN, items: 1}, {items: 3}]) assert.equal(reconcile(drive, done, none).bin, null);
  assert.equal(reconcile(drive, done, {bytes: 9}).bin.items, 0);
});

test('quick, partial, stopped or in-progress scans are not offered as a drive reconciliation', () => {
  assert.equal(reconcile(drive, {...done, mode: 'quick'}).eligible, false);
  assert.equal(reconcile(drive, {...done, scope: 'C:\\Users'}).eligible, false);
  assert.equal(reconcile(drive, {...done, cancelled: true}).eligible, false);
  assert.equal(reconcile(drive, {...done, done: false}), null);
  assert.equal(reconcile(null, done), null);
});

test('scope comparison ignores case and trailing separators; a scan larger than used space has a negative gap', () => {
  const r = reconcile({root: 'D:\\', total: 100, free: 90}, {...done, scope: 'd:/', bytes: 30});
  assert.equal(r.eligible, true);
  assert.equal(r.gap, -20);
  assert.equal(r.share, 1);
});

test('type shares list the largest extensions and group the remainder', () => {
  const ext = [{ext: '.mp4', bytes: 500, count: 3}, {ext: '.zip', bytes: 300, count: 2}, {ext: '.txt', bytes: 50, count: 9}, {ext: '.zero', bytes: 0, count: 1}];
  const shares = typeShares(ext, 1000, 2);
  assert.deepEqual(shares.map(s => s.ext), ['.mp4', '.zip', 'Everything else']);
  assert.equal(shares[0].share, 0.5);
  assert.equal(shares[2].bytes, 200);
  assert.equal(shares[2].rest, true);
  assert.deepEqual(typeShares([], 0), []);
  assert.deepEqual(typeShares(undefined, 100).map(s => s.ext), ['Everything else']);
});
