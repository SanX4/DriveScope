'use strict';
(() => {
// Scan history: a compact summary of each finished scan, and the comparison of two of them.
// Pure functions: no file access. Storage is in history-store.js. Summaries hold folder paths, so they
// stay on this PC (see the README).
const MAX_ENTRIES = 20;     // kept per volume
const MAX_VOLUMES = 64;
const TOP_FOLDERS = 200;
const TOP_TYPES = 20;
const MAX_EXCLUSIONS = 100;
const MAX_PATH = 1024;      // a longer path is left out, never cut: a cut path would match the wrong folder
const DEFAULT_FOLDER_FLOOR = 10 * 1024 ** 2;
const MAX_SHOWN = 8;        // folders listed per direction in a comparison

const isCount = v => Number.isSafeInteger(v) && v >= 0;
const text = (v, max) => typeof v === 'string' && v.length > 0 && v.length <= max;
const trimmed = p => String(p).replace(/[\\/]+$/, '').toLowerCase();
const sameScope = (a, b) => trimmed(a) === trimmed(b);
const byPath = (a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0;
// Larger first; equal sizes by path, as the scan engines rank them.
const bySize = (a, b) => b.size - a.size || byPath(a, b);

function cleanFolder(f) {
  if (!f || !text(f.path, MAX_PATH) || !isCount(f.size)) return null;
  return {path: f.path, size: f.size, files: isCount(f.files) ? f.files : 0, partial: f.partial ? 1 : 0};
}
function cleanType(t) {
  if (!t || !text(t.ext, 64) || !isCount(t.bytes)) return null;
  return {ext: t.ext, bytes: t.bytes, count: isCount(t.count) ? t.count : 0};
}
function cleanExclusions(list) {
  if (!Array.isArray(list)) return [];
  return [...new Set(list.filter(p => text(p, MAX_PATH)).map(p => p.toLowerCase()))].sort().slice(0, MAX_EXCLUSIONS);
}
const nullable = v => isCount(v) ? v : null;

// The entry a stored or freshly made summary must have; anything else is dropped. Returns null when unusable.
function cleanEntry(e) {
  if (!e || typeof e !== 'object' || !Number.isSafeInteger(e.at) || e.at <= 0) return null;
  if (!text(e.scope, MAX_PATH) || (e.mode !== 'quick' && e.mode !== 'full')) return null;
  if (!isCount(e.files) || !isCount(e.folderCount) || !isCount(e.bytes)) return null;
  const top = (Array.isArray(e.top) ? e.top : []).map(cleanFolder).filter(Boolean).sort(bySize).slice(0, TOP_FOLDERS);
  const types = (Array.isArray(e.types) ? e.types : []).map(cleanType).filter(Boolean).sort((a, b) => b.bytes - a.bytes || (a.ext < b.ext ? -1 : a.ext > b.ext ? 1 : 0)).slice(0, TOP_TYPES);
  return {
    v: 1, at: e.at, scope: e.scope, mode: e.mode, whole: Boolean(e.whole),
    engine: typeof e.engine === 'string' ? e.engine.slice(0, 16) : '',
    files: e.files, folderCount: e.folderCount, bytes: e.bytes, allocated: nullable(e.allocated), skipped: isCount(e.skipped) ? e.skipped : 0,
    total: nullable(e.total), free: nullable(e.free),
    // Every folder that is not in `top` was at most this large when the scan ran.
    floor: isCount(e.floor) ? e.floor : DEFAULT_FOLDER_FLOOR,
    top, types, exclusions: cleanExclusions(e.exclusions)
  };
}

// Summary of a finished scan (the scanner's final message), or null for a stopped, failed or unfinished one.
// `drive` is {root, total, free} as Windows reported it when the scan ended.
function summarize(stats, drive = null, now = Date.now()) {
  if (!stats || stats.done !== true || stats.cancelled || stats.error) return null;
  const all = (Array.isArray(stats.folderResults) ? stats.folderResults : []).map(cleanFolder).filter(Boolean).sort(bySize);
  const top = all.slice(0, TOP_FOLDERS);
  const floorOf = isCount(stats.folderMinSize) ? stats.folderMinSize : DEFAULT_FOLDER_FLOOR;
  return cleanEntry({
    at: Math.trunc(now), scope: stats.scope, mode: stats.mode, whole: Boolean(drive?.root && typeof stats.scope === 'string' && sameScope(stats.scope, drive.root)),
    engine: stats.engine, files: stats.files, folderCount: stats.folders, bytes: stats.bytes, allocated: stats.allocatedBytes, skipped: stats.skipped,
    total: drive?.total, free: drive?.free,
    floor: top.length >= TOP_FOLDERS ? top[top.length - 1].size : floorOf,
    top, types: stats.extensions, exclusions: stats.exclusions
  });
}

// Only like is compared with like: same mode and same scanned folder (a whole drive is the folder "F:\").
const comparable = (a, b) => Boolean(a && b) && a.mode === b.mode && sameScope(a.scope, b.scope);
// The newest earlier entry that can be compared with `current`. `entries` is newest first.
const previousFor = (entries, current) => (entries || []).find(e => e.at < current.at && comparable(e, current)) || null;

const difference = (a, b) => Number.isFinite(a) && Number.isFinite(b) ? b - a : null;
const usedOf = e => Number.isFinite(e.total) && Number.isFinite(e.free) ? e.total - e.free : null;

// What changed between two comparable summaries. Folders are matched by path, ignoring case. A folder in only one of
// the two lists cannot be measured exactly: it was at most the other scan's `floor` there, so its change is given as
// a lower bound ("atLeast"), and dropped when that bound says nothing.
function compare(previous, current, {limit = MAX_SHOWN} = {}) {
  if (!comparable(previous, current)) return null;
  const before = new Map(previous.top.map(f => [f.path.toLowerCase(), f]));
  const after = new Map(current.top.map(f => [f.path.toLowerCase(), f]));
  const rows = [];
  for (const [key, now] of after) {
    const then = before.get(key);
    if (then) {
      const delta = now.size - then.size;
      if (delta) rows.push({path: now.path, before: then.size, after: now.size, delta, status: delta > 0 ? 'grew' : 'shrank', partial: Boolean(now.partial || then.partial)});
    } else {
      const bound = now.size - previous.floor;
      if (bound > 0) rows.push({path: now.path, before: null, after: now.size, delta: bound, status: 'new', atLeast: true, partial: Boolean(now.partial)});
    }
  }
  for (const [key, then] of before) {
    if (after.has(key)) continue;
    const bound = current.floor - then.size;
    if (bound < 0) rows.push({path: then.path, before: then.size, after: null, delta: bound, status: 'dropped', atLeast: true, partial: Boolean(then.partial)});
  }
  const rank = (a, b) => Math.abs(b.delta) - Math.abs(a.delta) || byPath(a, b);
  const usedBefore = usedOf(previous), usedAfter = usedOf(current);
  return {
    since: previous.at, now: current.at,
    bytes: current.bytes - previous.bytes, files: current.files - previous.files,
    allocated: difference(previous.allocated, current.allocated),
    used: difference(usedBefore, usedAfter), free: difference(previous.free, current.free),
    sameExclusions: previous.exclusions.length === current.exclusions.length && previous.exclusions.every((p, i) => p === current.exclusions[i]),
    growing: rows.filter(r => r.delta > 0).sort(rank).slice(0, limit),
    shrinking: rows.filter(r => r.delta < 0).sort(rank).slice(0, limit)
  };
}

// The part of an entry the list of earlier scans needs; folder lists stay in main.
const light = e => !e ? null : {at: e.at, scope: e.scope, mode: e.mode, whole: e.whole, engine: e.engine, files: e.files, bytes: e.bytes, total: e.total, free: e.free};

// What the window shows: the scan that just finished (null when it could not be summarized), the comparison with
// the previous comparable scan, and the earlier scans of this volume, newest first.
function overview(entries, current) {
  const list = Array.isArray(entries) ? entries : [];
  const previous = current ? previousFor(list, current) : null;
  return {current: light(current), previous: light(previous), comparison: previous ? compare(previous, current) : null, entries: list.map(light)};
}

// A volume's list with `entry` added: newest first, at most MAX_ENTRIES. Entries get distinct times so that
// "the previous scan" is always well defined.
function withEntry(list, entry) {
  const newest = list.length ? list[0].at : 0;
  const added = {...entry, at: Math.max(entry.at, newest + 1)};
  return {entry: added, entries: [added, ...list].slice(0, MAX_ENTRIES)};
}

// Reads the whole stored file defensively: it is plain JSON a user (or a crash) may have damaged. Never throws.
// Result: {version: 1, enabled, volumes: {key: {root, entries}}} with a null prototype for `volumes`. `enabled` is
// the "remember finished scans" choice; only an explicit false turns remembering off.
function sanitize(raw) {
  const volumes = Object.create(null);
  const source = raw && typeof raw === 'object' && !Array.isArray(raw) && raw.volumes && typeof raw.volumes === 'object' && !Array.isArray(raw.volumes) ? raw.volumes : {};
  const found = [];
  for (const key of Object.keys(source)) {
    if (!text(key, 200) || key === '__proto__') continue;
    const v = source[key];
    if (!v || typeof v !== 'object' || !Array.isArray(v.entries)) continue;
    const seen = new Set(), entries = [];
    for (const e of v.entries.map(cleanEntry).filter(Boolean).sort((a, b) => b.at - a.at)) {if (!seen.has(e.at)) {seen.add(e.at); entries.push(e);}}
    if (entries.length) found.push([key, {root: text(v.root, MAX_PATH) ? v.root : '', entries: entries.slice(0, MAX_ENTRIES)}]);
  }
  found.sort((a, b) => b[1].entries[0].at - a[1].entries[0].at);
  for (const [key, volume] of found.slice(0, MAX_VOLUMES)) volumes[key] = volume;
  return {version: 1, enabled: !(raw && typeof raw === 'object' && raw.enabled === false), volumes};
}

const api = {summarize, compare, comparable, previousFor, overview, withEntry, sanitize, cleanEntry, light, MAX_ENTRIES, MAX_VOLUMES, TOP_FOLDERS, TOP_TYPES, MAX_SHOWN, DEFAULT_FOLDER_FLOOR};
if (typeof module !== 'undefined') module.exports = api;
else window.driveHistory = api;
})();
