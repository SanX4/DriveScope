/* Shared, display-only helpers that explain a finished scan. No file access. */
(() => {
// Windows reports used space as (capacity - free). A scan adds up logical file lengths. They only
// agree loosely, so this returns the pieces and lets the interface explain the gap honestly.
function reconcile(drive, stats) {
  if (!drive || !stats || !stats.done) return null;
  const used = Math.max(0, drive.total - drive.free);
  const scanned = Math.max(0, stats.bytes);
  const wholeDrive = String(stats.scope || '').replace(/[\\/]+$/, '').toLowerCase() === String(drive.root).replace(/[\\/]+$/, '').toLowerCase();
  const eligible = wholeDrive && stats.mode === 'full' && !stats.cancelled;
  const gap = used - scanned;
  const reasons = [];
  if (stats.skipped) reasons.push(`${stats.skipped.toLocaleString()} items could not be read`);
  if (stats.links) reasons.push(`${stats.links.toLocaleString()} links were skipped`);
  if (stats.excluded) reasons.push(`${stats.excluded.toLocaleString()} excluded items`);
  if (stats.hardlinks) reasons.push(`${stats.hardlinks.toLocaleString()} extra hardlink names counted once`);
  if (stats.hardlinksUnchecked) reasons.push('hardlinks past the tracking limit were counted by name');
  // The native engine also reports allocated (on-disk) bytes and cloud-only files; the JS engine cannot.
  const allocated = Number.isFinite(stats.allocatedBytes) ? stats.allocatedBytes : null;
  return {eligible, used, scanned, gap, share: used > 0 ? Math.min(1, scanned / used) : 0, reasons, allocated, cloudFiles: stats.cloudFiles || 0, cloudBytes: stats.cloudBytes || 0};
}
// Share of the scanned bytes for each of the largest file types, plus everything else.
function typeShares(extensions, total, count = 8) {
  const list = Array.isArray(extensions) ? extensions.filter(e => e.bytes > 0) : [];
  const top = list.slice(0, count).map(e => ({ext: e.ext, bytes: e.bytes, count: e.count, share: total > 0 ? e.bytes / total : 0}));
  const shown = top.reduce((n, e) => n + e.bytes, 0);
  const rest = Math.max(0, total - shown);
  if (rest > 0) top.push({ext: 'Everything else', bytes: rest, count: 0, share: total > 0 ? rest / total : 0, rest: true});
  return top;
}
if (typeof module !== 'undefined') module.exports = {reconcile, typeShares};
else window.driveBreakdown = {reconcile, typeShares};
})();
