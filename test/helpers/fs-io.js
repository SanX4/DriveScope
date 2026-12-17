'use strict';
// The three file operations the history store needs, on a scratch folder (the app's version is three Rust commands).
const fs = require('node:fs/promises');
const path = require('node:path');
module.exports = file => ({
  read: async () => {try {return await fs.readFile(file, 'utf8');} catch (e) {if (e.code === 'ENOENT') return null; throw e;}},
  write: async text => {
    await fs.mkdir(path.dirname(file), {recursive: true});
    const temporary = file + '.tmp';
    try {await fs.writeFile(temporary, text); await fs.rename(temporary, file);}
    catch (e) {await fs.rm(temporary, {force: true, recursive: true}).catch(() => {}); throw e;}
  },
  aside: () => fs.rename(file, file + '.bad')
});
