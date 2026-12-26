/* Folder map: a squarified treemap (Bruls, Huizing and van Wijk, "Squarified Treemaps", 2000) and the choice of tiles
   for one level of the folder tree. Pure: no DOM, no file access, so the interface and the tests share it. */
(() => {
const MAX_TILES = 60;

// Rectangles {x, y, w, h} for `values` (areas proportional to value) packed into a width x height box, in the order of
// the input. A value that is zero, negative or not a number gets an empty rectangle. Rows are laid along the shorter
// side of the space left, adding tiles while that does not worsen the worst aspect ratio in the row.
function layout(values, width, height) {
  const out = values.map(() => ({x: 0, y: 0, w: 0, h: 0}));
  const order = values.map((v, i) => i).filter(i => Number.isFinite(values[i]) && values[i] > 0).sort((a, b) => values[b] - values[a] || a - b);
  const total = order.reduce((n, i) => n + values[i], 0);
  if (!order.length || !(width > 0) || !(height > 0)) return out;
  const scale = width * height / total;
  let x = 0, y = 0, w = width, h = height, at = 0;
  // Worst aspect ratio of a row of areas laid along a side of length `side`.
  const worst = (areas, side) => {
    const sum = areas.reduce((n, a) => n + a, 0), max = Math.max(...areas), min = Math.min(...areas);
    return Math.max(side * side * max / (sum * sum), sum * sum / (side * side * min));
  };
  while (at < order.length) {
    const side = Math.min(w, h), row = [order[at]];
    let areas = [values[order[at]] * scale];
    at++;
    while (at < order.length && worst([...areas, values[order[at]] * scale], side) <= worst(areas, side)) {areas.push(values[order[at]] * scale); row.push(order[at]); at++;}
    const sum = areas.reduce((n, a) => n + a, 0);
    const last = at >= order.length;
    if (w >= h) {
      // A vertical strip down the left edge; the final strip takes whatever width is left, so rounding cannot leave a gap.
      const strip = last ? w : sum / h;
      let top = y;
      row.forEach((i, k) => {const tile = last && k === row.length - 1 ? y + h - top : areas[k] / strip; out[i] = {x, y: top, w: strip, h: tile}; top += tile;});
      x += strip; w -= strip;
    } else {
      const strip = last ? h : sum / w;
      let left = x;
      row.forEach((i, k) => {const tile = last && k === row.length - 1 ? x + w - left : areas[k] / strip; out[i] = {x: left, y, w: tile, h: strip}; left += tile;});
      y += strip; h -= strip;
    }
  }
  return out;
}

// The tiles for the folder at `index` of an expanded folder tree (see folder-tree.js): its kept subfolders, the files the
// caller names (the scan's largest files that sit directly in it: {name, size, path}), the rest of its own files' bytes,
// and the bytes of subfolders the tree left out. Largest first, at most `max` of them; when there are more, the smallest
// are merged into one last "smaller items" tile. Every tile carries its share of the folder.
function tiles(expanded, index, {max = MAX_TILES, files = []} = {}) {
  const node = expanded.nodes[index];
  const all = node.children.map(c => expanded.nodes[c]).map(c => ({kind: 'folder', name: c.name, size: c.size, index: c.index, partial: c.partial}));
  const named = files.filter(f => f.size > 0);
  for (const f of named) all.push({kind: 'file', name: f.name, size: f.size, path: f.path});
  const other = node.direct - named.reduce((n, f) => n + f.size, 0);
  if (other > 0) all.push({kind: 'files', name: named.length ? 'Other files in this folder' : 'Files in this folder', size: other});
  const rest = Math.max(0, node.size - node.direct - node.children.reduce((n, c) => n + expanded.nodes[c].size, 0));  if (rest > 0) all.push({kind: 'rest', name: 'Smaller folders', size: rest});
  const sorted = all.filter(t => t.size > 0).sort((a, b) => b.size - a.size || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  let shown = sorted;
  if (sorted.length > max) {
    const merged = sorted.slice(max - 1);
    shown = [...sorted.slice(0, max - 1), {kind: 'more', name: `${merged.length.toLocaleString()} smaller items`, size: merged.reduce((n, t) => n + t.size, 0), count: merged.length}];
  }
  const total = node.size;
  return {total, items: shown.map(t => ({...t, share: total > 0 ? t.size / total : 0}))};
}
if (typeof module !== 'undefined') module.exports = {layout, tiles, MAX_TILES};
else window.driveTreemap = {layout, tiles, MAX_TILES};
})();
