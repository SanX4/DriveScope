/* Shared metadata-only result filters. */
(() => {
function filterRows(rows, {query = '', minimum = 0, kind = 'all', olderMonths = 0, sort = 'size', now = Date.now()} = {}) {
  const cutoff = new Date(now); cutoff.setMonth(cutoff.getMonth() - Number(olderMonths));
  const q = String(query).toLowerCase();
  return rows.filter(f => (f.size == null ? Number(minimum) === 0 : f.size >= Number(minimum)) && (kind === 'all' || f.kind === kind) && (!q || `${f.name} ${f.path} ${f.publisher || ''}`.toLowerCase().includes(q)) && (!Number(olderMonths) || (Number.isFinite(f.modified) && f.modified < cutoff.getTime())))
    // Entries marked missing (an application whose folder is gone) always come after the real ones, whatever the order.
    .sort((a,b) => (Number(Boolean(a.missing)) - Number(Boolean(b.missing))) || (sort === 'modified-oldest' ? (a.modified ?? Infinity) - (b.modified ?? Infinity) : sort === 'modified-newest' ? (b.modified ?? -Infinity) - (a.modified ?? -Infinity) : sort === 'size-smallest' ? (a.size ?? Infinity) - (b.size ?? Infinity) : sort === 'name-asc' ? a.name.localeCompare(b.name) : sort === 'name-desc' ? b.name.localeCompare(a.name) : (b.size ?? -1) - (a.size ?? -1)) || a.path.localeCompare(b.path));
}
if (typeof module !== 'undefined') module.exports = {filterRows};
else window.driveFilters = {filterRows};
})();
