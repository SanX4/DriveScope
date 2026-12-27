// Pure helpers for the "Your drives" list, so the animation wiring in renderer.js stays thin and testable.
(() => {
  // Share of a drive that is used, clamped to 0..1 (0 for a drive that reports no size).
  function usedFraction(d) {
    if (!d || !(d.total > 0)) return 0;
    return Math.max(0, Math.min(1, (d.total - d.free) / d.total));
  }
  // Identity of the card list. While it is unchanged the cards are kept and updated in place, so the selection
  // highlight can glide between them and the bars can ease instead of the whole list being rebuilt.
  function signature(drives) {return drives.map(d => `${d.root}\u0000${d.label}`).join('\u0001');}
  // Where the highlight should sit: the index of the chosen drive, or -1 when the chosen drive is not listed.
  function selectedIndex(drives, chosen) {return chosen ? drives.findIndex(d => d.root === chosen.root) : -1;}
  const api = {usedFraction, signature, selectedIndex};
  if (typeof module !== 'undefined') module.exports = api; else window.driveList = api;
})();
