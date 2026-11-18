'use strict';
const fs = require('node:fs/promises');
const path = require('node:path');
const {within, directoryIn} = require('./path-safety');
const {exact, identity} = require('./file-identity');
function protectedPath(p) {
  return /^(?:[a-z]:\\(?:Windows|Program Files(?: \(x86\))?|ProgramData|\$Recycle\.Bin|System Volume Information)(?:\\|$))/i.test(p) || /\\AppData\\/i.test(p) || path.dirname(p).toLowerCase() === path.parse(p).root.toLowerCase();
}
async function validateRecycle(item) {
  // A cloud-only file is not stored on this PC; moving it to the Recycle Bin would delete it from the cloud too.
  if(item.cloud) throw new Error('Cloud-only file: it is not stored on this PC, so it cannot be recycled here.');
  if(!item.scope || !within(item.scope,item.path) || protectedPath(item.path)) throw new Error('Protected location or file outside the scan scope.');
  await directoryIn(item.scope,path.dirname(item.path));
  // Exact (bigint) stat: Windows file indexes can exceed 2^53 and must compare losslessly.
  const current=exact(await fs.lstat(item.path,{bigint:true}));
  if(!current.isFile() || current.isSymbolicLink() || current.size!==item.size || current.mtimeMs!==item.modified || !item.identity || current.dev!==String(item.identity.dev) || current.ino!==String(item.identity.ino) || current.birthtimeMs!==item.identity.birthtime) throw new Error('File changed since the scan. Scan again.');
  const actual=await fs.realpath(item.path);
  if(!within(await fs.realpath(item.scope),actual) || protectedPath(actual)) throw new Error('Protected location.');
  return current;
}
async function createReport(destination, contents) {
  // Exclusive creation also rejects existing symlinks and hard links.
  try {await fs.writeFile(destination,contents,{encoding:'utf8',flag:'wx'});}
  catch(e) {if(e.code==='EEXIST') throw new Error('A file already exists there. Choose a new report name; the existing file was not changed.');throw e;}
}
module.exports={protectedPath,identity,validateRecycle,createReport};
