'use strict';
const path = require('node:path');
function within(root, target) {
  const relative = path.relative(path.resolve(root), path.resolve(target));
  return relative === '' || (!relative.startsWith('..' + path.sep) && relative !== '..' && !path.isAbsolute(relative));
}
async function directoryIn(root, target, fs = require('./scan-fs')) {
  if (typeof target !== 'string' || !path.isAbsolute(target) || !within(root, target)) throw new Error('Choose a folder within the selected drive.');
  const relative = path.relative(path.resolve(root), path.resolve(target));
  let current = path.resolve(root);
  for (const part of ['', ...relative.split(path.sep).filter(Boolean)]) {
    if (part) current = path.join(current, part);
    const stat = await fs.lstat(current);
    if (!stat.isDirectory() || stat.isSymbolicLink()) throw new Error('Linked folders are skipped. Choose an ordinary folder.');
  }
  const [actualRoot, actual] = await Promise.all([fs.realpath(root), fs.realpath(target)]);
  if (!within(actualRoot, actual)) throw new Error('Folder is outside the selected drive.');
  return path.resolve(target);
}
module.exports = {within, directoryIn};
