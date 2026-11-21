'use strict';
// The file that holds scan history (see scan-history.js). One JSON file in the app-data folder, written whole through a
// temporary file and a rename, so a crash leaves either the old file or the new one. All calls are queued, so two
// scans finishing close together cannot overwrite each other. A damaged file is set aside as `<name>.bad` and history
// starts again; it is never silently replaced.
const fs = require('node:fs/promises');
const path = require('node:path');
const {sanitize, withEntry} = require('./scan-history');

const empty = () => sanitize(null);

function createStore(file) {
  let queue = Promise.resolve();
  const serial = fn => {const run = queue.then(() => fn()); queue = run.catch(() => {}); return run;};
  async function load() {
    let raw;
    try {raw = await fs.readFile(file, 'utf8');} catch (e) {if (e.code === 'ENOENT') return {state: empty(), damaged: false}; throw e;}
    try {return {state: sanitize(JSON.parse(raw)), damaged: false};}
    // A damaged file must not quietly switch remembering back on for someone who turned it off: `enabled` is
    // written first, so look for it in the text itself.
    catch (e) {if (e instanceof SyntaxError) return {state: {...empty(), enabled: !/"enabled"\s*:\s*false/.test(raw)}, damaged: true}; throw e;}
  }
  async function save(state) {
    await fs.mkdir(path.dirname(file), {recursive: true});
    const temporary = file + '.tmp';
    try {await fs.writeFile(temporary, JSON.stringify(state)); await fs.rename(temporary, file);}
    catch (e) {await fs.rm(temporary, {force: true, recursive: true}).catch(() => {}); throw e;}
  }
  const setAside = async damaged => {if (damaged) await fs.rename(file, file + '.bad');};
  return {
    file,
    // Whether finished scans are remembered (on unless it was switched off).
    enabled: () => serial(async () => (await load()).state.enabled),
    setEnabled: enabled => serial(async () => {
      const {state, damaged} = await load();
      if (state.enabled === Boolean(enabled) && !damaged) return state.enabled;
      state.enabled = Boolean(enabled);
      await setAside(damaged);
      await save(state);
      return state.enabled;
    }),
    // The stored summaries of one volume, newest first.
    read: key => serial(async () => (await load()).state.volumes[key]?.entries || []),
    // Adds a finished scan to a volume. Resolves to {entry, entries}: the entry as stored and the volume's list.
    record: (key, root, entry) => serial(async () => {
      const {state, damaged} = await load();
      const added = withEntry(state.volumes[key]?.entries || [], entry);
      state.volumes[key] = {root, entries: added.entries};
      await setAside(damaged);
      await save(state);
      return added;
    }),
    // Forgets one volume's history. Resolves to the number of summaries removed.
    clear: key => serial(async () => {
      const {state, damaged} = await load();
      const removed = state.volumes[key]?.entries.length || 0;
      if (!removed && !damaged) return 0;
      delete state.volumes[key];
      await setAside(damaged);
      await save(state);
      return removed;
    })
  };
}
module.exports = {createStore};
