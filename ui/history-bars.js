// Pure helpers for the "Since the last scan" block: the shares its bars draw and the sentences that carry the same
// numbers for screen readers and tooltips. No DOM access, so the wiring in renderer.js stays thin and testable.
(() => {
  const MIN_VISIBLE = .006;   // a change that exists is never thinner than this share of its bar
  const clamp01 = v => Number.isFinite(v) ? Math.max(0, Math.min(1, v)) : 0;
  const finite = v => Number.isFinite(v);
  const baseName = p => p.slice(Math.max(p.lastIndexOf('\\'), p.lastIndexOf('/')) + 1) || p;

  // The shares of the main bar, each 0..1 of the whole track. `kept` is what was there before and still is, `added`
  // the growth (red), `freed` the space that was given back (green, hatched). `from` is where the bar started: the old fill.
  //  - A whole-drive scan with Windows' figures for both scans draws the drive: the track is its capacity, so the
  //    rest of the track is free space, and the change is the change in used space ('drive').
  //  - Anything else (a folder scan, or a drive that reported no size) has no capacity to draw, so the track is the
  //    larger of the two scans and the change is the change in data found ('scan').
  // Returns null when there is nothing to compare.
  function capacityBar(previous, current, comparison) {
    if (!previous || !current || !comparison) return null;
    let basis = 'scan', before, after, scale, total = null;
    if (current.whole && finite(current.total) && current.total > 0 && finite(current.free) && finite(previous.total) && finite(previous.free) && finite(comparison.used)) {
      basis = 'drive'; total = current.total; scale = total;
      after = Math.max(0, Math.min(total, total - current.free));
      before = Math.max(0, Math.min(total, previous.total - previous.free));
    } else {
      before = previous.bytes; after = current.bytes; scale = Math.max(before, after);
    }
    const delta = basis === 'drive' ? comparison.used : after - before;
    const grew = after > before, shrank = after < before;
    const keptBytes = Math.min(before, after), changeBytes = Math.abs(after - before);
    let kept = scale > 0 ? clamp01(keptBytes / scale) : 0;
    const bump = share => share > 0 && share < MIN_VISIBLE ? MIN_VISIBLE : share;
    const added = grew && scale > 0 ? bump(clamp01(changeBytes / scale)) : 0;
    const freed = shrank && scale > 0 ? bump(clamp01(changeBytes / scale)) : 0;
    kept = Math.min(kept, 1 - added - freed);
    return {basis, delta, kept, added, freed, from: Math.min(1, kept + freed), used: after, total, free: basis === 'drive' ? current.free : null};
  }

  // The bar of one folder row. The folder's own size is the full width, so a small folder is as readable as a large
  // one: `keep` is the part it already had (or still has) and `change` the part that grew (or went away). A folder
  // that is in only one scan's list of the largest has a bound for its change, drawn striped (`bound`).
  function rowBar(r) {
    const grew = r.delta > 0, whole = grew ? r.after : r.before;
    const change = finite(whole) && whole > 0 ? clamp01(Math.abs(r.delta) / whole) : 0;
    return {kind: grew ? 'grew' : 'shrank', keep: 1 - change, change, bound: Boolean(r.atLeast)};
  }

  // The change as shown next to a bar: "+5.5 GB", "−701.3 MB", and "≥ +2.9 GB" or "≤ −2.9 GB" when it is only a bound.
  function amount(delta, fmt, bound) {
    return (bound ? (delta < 0 ? '≤ ' : '≥ ') : '') + (delta > 0 ? '+' : delta < 0 ? '−' : '') + fmt(Math.abs(delta));
  }

  // A sentence for a folder row: its name, how it changed, and what is only a bound. Used as tooltip and accessible name.
  function describeRow(r, fmt) {
    const name = baseName(r.path), up = r.delta > 0, size = fmt(Math.abs(r.delta));
    let s;
    if (r.status === 'new') s = `${name}: new among the largest folders, now ${fmt(r.after)}; grew by at least ${size}`;
    else if (r.status === 'dropped') s = `${name}: no longer among the largest folders, was ${fmt(r.before)}; shrank by at least ${size}`;
    else s = `${name}: ${fmt(r.before)} → ${fmt(r.after)}, ${up ? 'grew' : 'shrank'} by ${size}`;
    return s + (r.partial ? '; not fully read, so its size may be higher' : '');
  }

  // The sentence behind the main bar.
  function describeBar(bar, fmt) {
    if (!bar) return '';
    const more = bar.delta > 0 ? `${fmt(bar.delta)} more than the last scan` : bar.delta < 0 ? `${fmt(-bar.delta)} less than the last scan` : 'the same as the last scan';
    return bar.basis === 'drive' ? `Used ${fmt(bar.used)} of ${fmt(bar.total)}, ${more}` : `Data found ${fmt(bar.used)}, ${more}`;
  }

  // "since 3:44 PM" for a scan earlier today, otherwise "since Nov 23" (with the year when it is another year).
  function sinceLabel(previousAt, nowAt, locale) {
    const a = new Date(previousAt), b = new Date(nowAt);
    if (a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate()) return 'since ' + a.toLocaleTimeString(locale, {hour: 'numeric', minute: '2-digit'});
    return 'since ' + a.toLocaleDateString(locale, a.getFullYear() === b.getFullYear() ? {month: 'short', day: 'numeric'} : {month: 'short', day: 'numeric', year: 'numeric'});
  }

  // How many folder rows show before "Show more", and how many are shown after it.
  const SHOWN = 3;
  const split = (rows, expanded, shown = SHOWN) => ({visible: expanded ? rows : rows.slice(0, shown), more: Math.max(0, rows.length - shown)});

  // How full the drive was at the time of a scan, 0..1; null when Windows reported no size then.
  const usedShare = e => e && finite(e.total) && e.total > 0 && finite(e.free) ? clamp01((e.total - e.free) / e.total) : null;

  const api = {capacityBar, rowBar, amount, describeRow, describeBar, sinceLabel, split, usedShare, MIN_VISIBLE, SHOWN};
  if (typeof module !== 'undefined') module.exports = api; else window.historyBars = api;
})();
