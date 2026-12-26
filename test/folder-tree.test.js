'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {expand, leftOut, trail, lookup, paths, MAX_ROWS} = require('../crates/drivescope-tauri/ui/folder-tree');

// C:\  (1000)  ├ Users (700): own 50, ├ me (600) └ other (40, so 10 left out)   ├ Windows (250)   └ Temp (0 own, 0)
const tree = {minSize: 1048576, folders: 9, nodes: [
  [-1, 'C:\\', 1000, 60, 50, 0],
  [0, 'Users', 700, 30, 50, 0],
  [0, 'Windows', 250, 20, 250, 1],
  [1, 'me', 600, 10, 600, 0],
  [1, 'other', 40, 5, 40, 0],
  [0, 'Temp', 0, 0, 0, 0]
]};

test('a well-formed tree expands into folders with full paths and child lists, largest first', () => {
  const x = expand(tree);
  assert.deepEqual(paths(x), ['C:\\', 'C:\\Users', 'C:\\Windows', 'C:\\Users\\me', 'C:\\Users\\other', 'C:\\Temp']);
  assert.deepEqual(x.nodes[0].children, [1, 2, 5], 'by size, then name');
  assert.deepEqual(x.nodes[1].children, [3, 4]);
  assert.equal(x.nodes[2].partial, true);
  assert.equal(x.nodes[0].partial, false);
  assert.equal(x.folders, 9);
  assert.equal(x.minSize, 1048576);
});

test('a root without a trailing backslash gets one separator between it and its children', () => {
  const x = expand({nodes: [[-1, 'D:\\Games', 5, 1, 0, 0], [0, 'Big', 5, 1, 5, 0]]});
  assert.deepEqual(paths(x), ['D:\\Games', 'D:\\Games\\Big']);
});

test('folders are found by path, ignoring case and a trailing slash', () => {
  const x = expand(tree);
  assert.equal(lookup(x, 'c:\\users\\ME'), 3);
  assert.equal(lookup(x, 'C:\\Users\\'), 1);
  assert.equal(lookup(x, 'C:/Users'), 1);
  assert.equal(lookup(x, 'C:\\'), 0);
  assert.equal(lookup(x, 'c:'), undefined, 'a bare drive letter is not the root');
  assert.equal(lookup(x, 'C:\\Users\\missing'), undefined);
});

test('the bytes a folder owes to subfolders the tree left out, and the way down to a folder', () => {
  const x = expand(tree);
  assert.equal(leftOut(x, 1), 700 - 50 - 600 - 40);
  assert.equal(leftOut(x, 0), 0);
  assert.equal(leftOut(x, 3), 0);
  assert.deepEqual(trail(x, 3), [0, 1, 3]);
  assert.deepEqual(trail(x, 0), [0]);
});

test('anything that is not a well-formed tree is refused rather than half-used', () => {
  const rows = tree.nodes;
  const bad = [
    null, undefined, {}, {nodes: []}, {nodes: 'x'},
    {nodes: [[0, 'C:\\', 1, 1, 0, 0]]},                                      // the root has no parent
    {nodes: [[-1, 'C:\\', 1, 1, 0, 0], [1, 'a', 1, 1, 0, 0]]},               // a parent that comes later (or is itself)
    {nodes: [[-1, 'C:\\', 1, 1, 0, 0], [-1, 'a', 1, 1, 0, 0]]},              // a second root
    {nodes: [[-1, 'C:\\', 1, 1, 0, 0], [0, 'a\\b', 1, 1, 0, 0]]},            // a name with a separator
    {nodes: [[-1, 'C:\\', 1, 1, 0, 0], [0, '', 1, 1, 0, 0]]},                // no name
    {nodes: [[-1, 'C:\\', -1, 1, 0, 0]]},                                    // negative size
    {nodes: [[-1, 'C:\\', 1, 1, NaN, 0]]},                                   // not a number
    {nodes: [[-1, 'C:\\', '1', 1, 0, 0]]},                                   // a string for a number
    {nodes: [[-1, 'C:\\', 1, 1]]},                                           // a short row
    {nodes: rows.map(r => r.slice(0, 5))},
    {nodes: Array.from({length: MAX_ROWS + 1}, (_, i) => i === 0 ? [-1, 'C:\\', 1, 1, 0, 0] : [0, 'f' + i, 1, 1, 0, 0])}
  ];
  for (const [i, t] of bad.entries()) assert.equal(expand(t), null, `case ${i}`);
});

test('equal sizes list in name order, so the order never depends on scan timing', () => {
  const x = expand({nodes: [[-1, 'C:\\', 30, 3, 0, 0], [0, 'b', 10, 1, 10, 0], [0, 'a', 10, 1, 10, 0], [0, 'c', 10, 1, 10, 0]]});
  assert.deepEqual(x.nodes[0].children.map(i => x.nodes[i].name), ['a', 'b', 'c']);
});
