'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {usedFraction, signature, selectedIndex} = require('../crates/drivescope-tauri/ui/drive-list');

const drives = [{root: 'C:/', label: 'Local disk', free: 20, total: 200}, {root: 'D:/', label: 'Data', free: 50, total: 100}];

test('usedFraction is clamped and tolerates missing sizes', () => {
  assert.equal(usedFraction(drives[1]), .5);
  assert.equal(usedFraction({total: 100, free: 150}), 0);
  assert.equal(usedFraction({total: 100, free: -5}), 1);
  assert.equal(usedFraction({total: 0, free: 0}), 0);
  assert.equal(usedFraction(null), 0);
});

test('signature ignores free space but notices added, removed, reordered or relabelled drives', () => {
  const base = signature(drives);
  assert.equal(signature(drives.map(d => ({...d, free: d.free - 1}))), base);
  assert.notEqual(signature(drives.slice(0, 1)), base);
  assert.notEqual(signature([...drives].reverse()), base);
  assert.notEqual(signature([{...drives[0], label: 'Other'}, drives[1]]), base);
});

test('selectedIndex finds the chosen drive, or -1 for one that is not listed', () => {
  assert.equal(selectedIndex(drives, {root: 'D:/'}), 1);
  assert.equal(selectedIndex(drives, {root: 'Z:/'}), -1);
  assert.equal(selectedIndex(drives, null), -1);
});
