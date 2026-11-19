'use strict';
// A local, append-only record of what a cleanup was asked to do and what happened, one JSON object per line.
// It never leaves the PC. The start and end of each batch are flushed to disk, so a crash mid-batch still leaves
// the intent on record; per-file lines are written as they happen.
const fs = require('node:fs/promises');
const path = require('node:path');
const MAX_BYTES = 5 * 1024 * 1024;

// Opens the journal for one batch. A journal past MAX_BYTES is kept as `<name>.1.jsonl` (replacing the previous
// archive) and a new one starts.
async function openJournal(file, {maxBytes = MAX_BYTES, now = () => new Date()} = {}) {
  await fs.mkdir(path.dirname(file), {recursive: true});
  try {
    if ((await fs.stat(file)).size > maxBytes) await fs.rename(file, file.replace(/\.jsonl$/, '') + '.1.jsonl');
  } catch (e) {if (e.code !== 'ENOENT') throw e;}
  const handle = await fs.open(file, 'a');
  const write = async (entry, flush = false) => {
    await handle.write(JSON.stringify({at: now().toISOString(), ...entry}) + '\n');
    if (flush) await handle.sync();
  };
  return {file, write, close: () => handle.close()};
}
module.exports = {openJournal, MAX_BYTES};
