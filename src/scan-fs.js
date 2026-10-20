'use strict';
// Scans receive only metadata capabilities. No content reads or mutation methods.
const fs = require('node:fs/promises');
module.exports = Object.freeze({
  readdir: (p, options) => fs.readdir(p, options),
  lstat: p => fs.lstat(p),
  realpath: p => fs.realpath(p)
});
