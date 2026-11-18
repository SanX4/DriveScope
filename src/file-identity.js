'use strict';
// Windows file indexes can exceed 2^53, so identity is read with {bigint:true} and kept as
// strings (lossless over IPC and JSON). Plain Number stats are accepted too, for test adapters.
function exact(s) {
  return {
    isFile: () => s.isFile(), isDirectory: () => s.isDirectory(), isSymbolicLink: () => s.isSymbolicLink(),
    size: Number(s.size), mtimeMs: Number(s.mtimeMs), birthtimeMs: Number(s.birthtimeMs),
    dev: String(s.dev), ino: String(s.ino), nlink: Number(s.nlink ?? 1)
  };
}
const identity = s => ({dev: String(s.dev), ino: String(s.ino), birthtime: Number(s.birthtimeMs)});
module.exports = {exact, identity};
