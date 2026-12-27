'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {settingsKey} = require('../crates/drivescope-tauri/ui/settings-key');
// Settings are keyed by volume identity, not by drive letter. The Rust side (crates/drivescope-tauri/src/settings.rs) reads and
// writes them and must derive the same key: test/vectors/settings.json is checked by both.
const vectors = require('./vectors/settings.json');

test('the key follows the volume serial, upper-cased, and falls back to the drive root', () => {
  for (const {root, serial, key} of vectors.keys) assert.equal(settingsKey({root, serial}), key);
  assert.equal(settingsKey({root: 'E:\\'}), 'E:\\');
});
