'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const {settingsKey, readExclusions, withExclusions} = require('../src/settings-store');

const usb = {root: 'E:\\', serial: 'a1b2c3d4'};
const otherUsb = {root: 'E:\\', serial: '0F0F0F0F'};
const plain = {root: 'D:\\', serial: ''};

test('settings are keyed by volume serial when known, otherwise by drive root', () => {
  assert.equal(settingsKey(usb), 'vol:A1B2C3D4');
  assert.equal(settingsKey(plain), 'D:\\');
});

test('exclusions saved for one volume are never inherited by another volume reusing the letter', () => {
  const saved = withExclusions({}, usb, ['E:\\Backups']);
  assert.deepEqual(readExclusions(saved, usb), ['E:\\Backups']);
  assert.deepEqual(readExclusions(saved, otherUsb), []);
});

test('legacy drive-letter entries are still read and move to the volume key on the next save', () => {
  const legacy = {'E:\\': {exclusions: ['E:\\Old']}, 'D:\\': {exclusions: ['D:\\Keep']}};
  assert.deepEqual(readExclusions(legacy, usb), ['E:\\Old']);
  const next = withExclusions(legacy, usb, ['E:\\Old', 'E:\\New']);
  assert.equal(next['E:\\'], undefined);
  assert.deepEqual(next['vol:A1B2C3D4'], {root: 'E:\\', exclusions: ['E:\\Old', 'E:\\New']});
  assert.deepEqual(next['D:\\'], {exclusions: ['D:\\Keep']});
  assert.deepEqual(readExclusions(next, usb), ['E:\\Old', 'E:\\New']);
});

test('drives without a serial keep using their root key and are not deleted when saving', () => {
  const next = withExclusions({'D:\\': {exclusions: ['D:\\Old']}}, plain, ['D:\\New']);
  assert.deepEqual(readExclusions(next, plain), ['D:\\New']);
});

test('invalid, relative and out-of-drive exclusions are dropped and the list is capped', () => {
  const many = Array.from({length: 150}, (_, i) => 'E:\\Folder' + i);
  const prefs = {'vol:A1B2C3D4': {exclusions: ['relative', 42, 'F:\\Elsewhere', ...many]}};
  const read = readExclusions(prefs, usb);
  assert.equal(read.length, 100);
  assert.ok(read.every(p => p.startsWith('E:\\')));
});
