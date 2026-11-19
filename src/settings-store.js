'use strict';
const path = require('node:path');
const {within} = require('./path-safety');
// Scan settings are keyed by volume identity, not by drive letter: a removable drive that is
// assigned a different letter keeps its own exclusions and never inherits another volume's.
// Entries written by earlier versions are keyed by the drive root (for example "D:\") and are
// still read as a fallback until the next save moves them to the volume key.
const MAX_EXCLUSIONS = 100;
const settingsKey = drive => drive.serial ? 'vol:' + String(drive.serial).toUpperCase() : drive.root;
function readExclusions(preferences, drive) {
  const value = preferences[settingsKey(drive)] ?? preferences[drive.root];
  return Array.isArray(value?.exclusions) ? value.exclusions.filter(p => typeof p === 'string' && path.isAbsolute(p) && within(drive.root, p)).slice(0, MAX_EXCLUSIONS) : [];
}
function withExclusions(preferences, drive, exclusions) {
  const next = {...preferences, [settingsKey(drive)]: {root: drive.root, exclusions}};
  // Only discard the old letter-keyed entry that was just migrated for this volume.
  if (drive.serial && settingsKey(drive) !== drive.root) delete next[drive.root];
  return next;
}
module.exports = {settingsKey, readExclusions, withExclusions, MAX_EXCLUSIONS};
