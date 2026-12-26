/* Shared, display-only helpers that explain a finished scan. No file access. */
(() => {
// Windows reports used space as (capacity - free). A scan adds up logical file lengths. They only
// agree loosely, so this returns the pieces and lets the interface explain the gap honestly.
// `bin` is the Recycle Bin size Windows reports for the drive ({bytes, items}), or null when unknown. It is shown
// beside the figures, not subtracted: this account's own bin is inside the scan, other accounts' bins are not.
function reconcile(drive, stats, bin = null) {
  if (!drive || !stats || !stats.done) return null;
  const used = Math.max(0, drive.total - drive.free);
  const scanned = Math.max(0, stats.bytes);
  const wholeDrive = String(stats.scope || '').replace(/[\\/]+$/, '').toLowerCase() === String(drive.root).replace(/[\\/]+$/, '').toLowerCase();
  const eligible = wholeDrive && stats.mode === 'full' && !stats.cancelled;
  const gap = used - scanned;
  const reasons = [];
  if (stats.skipped) reasons.push(`${stats.skipped.toLocaleString()} items could not be read`);
  if (stats.links) reasons.push(`${stats.links.toLocaleString()} links were skipped`);
  const excluded = (stats.excluded || 0) - (stats.containers || 0);
  if (excluded > 0) reasons.push(`${excluded.toLocaleString()} excluded items`);
  if (stats.containers) reasons.push('Windows\' container copy of WinSxS was left out: reading it uses up memory until a restart');
  if (stats.hardlinks) reasons.push(`${stats.hardlinks.toLocaleString()} extra hardlink names counted once`);
  if (stats.hardlinksUnchecked) reasons.push('hardlinks past the tracking limit were counted by name');
  // Both engines report cloud-only files; only the native engine reports allocated (on-disk) bytes.
  const allocated = Number.isFinite(stats.allocatedBytes) ? stats.allocatedBytes : null;
  return {eligible, used, scanned, gap, share: used > 0 ? Math.min(1, scanned / used) : 0, reasons, allocated, cloudFiles: stats.cloudFiles || 0, cloudBytes: stats.cloudBytes || 0, bin: bin && Number.isFinite(bin.bytes) && bin.bytes > 0 ? {bytes: bin.bytes, items: Number.isFinite(bin.items) ? bin.items : 0} : null};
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
