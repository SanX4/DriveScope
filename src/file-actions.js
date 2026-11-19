'use strict';
const fs = require('node:fs/promises');
const path = require('node:path');
const {within, directoryIn} = require('./path-safety');
const {exact, identity} = require('./file-identity');
const {protectedReason, refusalReason, HARDLINK_NOTE} = require('./protection');
const protectedPath = p => protectedReason(p) !== null;
async function validateRecycle(item) {
  // A cloud-only file is not stored on this PC; moving it to the Recycle Bin would delete it from the cloud too.
  if(item.cloud) throw new Error('Cloud-only file: it is not stored on this PC, so it cannot be recycled here.');
  // A file with other names frees no space when one name goes, and the other names keep it alive.
  if(item.links>1) throw new Error(HARDLINK_NOTE);
  if(!item.scope || !within(item.scope,item.path)) throw new Error('File outside the scan scope.');
  const why=protectedReason(item.path); if(why) throw new Error('Protected location: '+why+'.');
  await directoryIn(item.scope,path.dirname(item.path));
  // Exact (bigint) stat: Windows file indexes can exceed 2^53 and must compare losslessly.
  const current=exact(await fs.lstat(item.path,{bigint:true}));
  if(!current.isFile() || current.isSymbolicLink() || current.size!==item.size || current.mtimeMs!==item.modified || !item.identity || current.dev!==String(item.identity.dev) || current.ino!==String(item.identity.ino) || current.birthtimeMs!==item.identity.birthtime) throw new Error('File changed since the scan. Scan again.');
  // The scan saw one name; a name added since then means the file is no longer the one that was reviewed.
  if(current.nlink>1) throw new Error(HARDLINK_NOTE);
  const actual=await fs.realpath(item.path);
  const actualWhy=protectedReason(actual);
  if(!within(await fs.realpath(item.scope),actual) || actualWhy) throw new Error('Protected location'+(actualWhy?': '+actualWhy:'')+'.');
  return current;
}
async function createReport(destination, contents) {
  // Exclusive creation also rejects existing symlinks and hard links.
  try {await fs.writeFile(destination,contents,{encoding:'utf8',flag:'wx'});}
  catch(e) {if(e.code==='EEXIST') throw new Error('A file already exists there. Choose a new report name; the existing file was not changed.');throw e;}
}
module.exports={protectedPath,protectedReason,refusalReason,identity,validateRecycle,createReport};
