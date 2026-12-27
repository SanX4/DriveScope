/* Folder map, second style: a sunburst (radial) chart of the folder tree and its geometry. Pure: no DOM, no file access,
   so the interface and the tests share it. Angles are in radians, 0 at the top and growing clockwise; ring 1 is the
   folder shown, ring 2 its subfolders' contents, and so on out to the depth asked for.
   Each ring is cut from the tiles treemap.js chooses for a folder (subfolders, named large files, the folder's own
   files, the bytes the tree left out), so the two map styles always agree on what is in a folder. */
(() => {
const treemap = typeof module !== 'undefined' ? require('./treemap') : window.driveTreemap;
const TAU = 2 * Math.PI;
const MAX_DEPTH = 4;
// Arcs thinner than this (about 2 degrees) are not worth a tab stop or a click; they join the "smaller items" arc.
const MIN_ANGLE = 0.035;

const clampDepth = d => Number.isFinite(d) ? Math.min(MAX_DEPTH, Math.max(1, Math.floor(d))) : 3;
// A number, or one number per ring (the first is for ring 1): inner rings are shorter, so they need a wider angle.
const minAngleFor = (minAngle, ring) => {
  const m = Array.isArray(minAngle) ? minAngle[Math.min(ring, minAngle.length) - 1] : minAngle;
  return Number.isFinite(m) && m >= 0 ? m : MIN_ANGLE;
};

// The tiles of one folder, cut into arcs that exactly fill [start, end): in the order of treemap.tiles (largest first,
// equal sizes by name), with every arc below the minimum angle merged into one last "smaller items" arc.
function cut(expanded, index, files, start, end, minAngle) {
  const {items} = treemap.tiles(expanded, index, {files, max: Infinity});
  const sum = items.reduce((n, t) => n + t.size, 0);
  if (!(sum > 0) || !(end > start)) return [];
  const span = end - start;
  const kept = [], small = [];
  for (const t of items) (span * t.size / sum < minAngle ? small : kept).push(t);
  if (small.length) {
    const count = small.reduce((n, t) => n + (t.count || 1), 0);
    kept.push({kind: 'more', name: `${count.toLocaleString()} smaller item${count === 1 ? '' : 's'}`, size: small.reduce((n, t) => n + t.size, 0), count});
  }
  let at = start, used = 0;
  return kept.map((t, i) => {
    used += t.size;
    // The last arc ends exactly where the span does, so rounding can leave neither a gap nor an overlap.
    const to = i === kept.length - 1 ? end : start + span * used / sum;
    const arc = {...t, start: at, end: to};
    at = to;
    return arc;
  });
}

// The arcs for the folder at `index` of an expanded folder tree (see folder-tree.js), `depth` rings deep (1 to 4).
// `files` are the scan's largest files directly in that folder ({name, size, path}), as for treemap.tiles. Every arc has
// an id (its place in the tree of arcs), its ring, the id of the arc it sits on (null in ring 1), the position of its
// ring-1 ancestor (`branch`, for colour), the angles it spans and its share of the folder shown. Arcs come ring by ring,
// each ring in the order of its parents and then largest first; only folders have arcs on top of them.
// `minAngle` is a number or one number per ring.
function arcs(expanded, index, {depth = 3, files = [], minAngle = MIN_ANGLE} = {}) {
  const rings = clampDepth(depth);
  const node = expanded.nodes[index];
  const out = {total: node.size, depth: rings, items: []};
  const share = size => out.total > 0 ? size / out.total : 0;
  let level = cut(expanded, index, files, 0, TAU, minAngleFor(minAngle, 1)).map((t, i) => ({...t, id: String(i), ring: 1, parent: null, branch: i}));
  for (let ring = 1; level.length; ring++) {
    for (const a of level) out.items.push({...a, share: share(a.size)});
    if (ring >= rings) break;
    const next = [];
    for (const a of level) {
      if (a.kind !== 'folder') continue;
      cut(expanded, a.index, [], a.start, a.end, minAngleFor(minAngle, ring + 1)).forEach((t, i) => next.push({...t, id: `${a.id}.${i}`, ring: ring + 1, parent: a.id, branch: a.branch}));
    }
    level = next;
  }
  return out;
}

// The point at angle `a` and distance `r` from (cx, cy).
const point = (cx, cy, r, a) => ({x: cx + r * Math.sin(a), y: cy - r * Math.cos(a)});
const num = n => Number(n.toFixed(2));

// The SVG path of the ring segment between radii `inner` and `outer` from angle `a0` to `a1`. A full circle is drawn as
// two halves, since one SVG arc cannot start and end at the same point.
function arcPath(cx, cy, inner, outer, a0, a1) {
  const sweep = Math.min(TAU, Math.max(0, a1 - a0));
  if (!(sweep > 0) || !(outer > inner)) return '';
  const p = (r, a) => {const q = point(cx, cy, r, a); return `${num(q.x)} ${num(q.y)}`;};
  const arc = (r, from, to, flag, dir) => `A ${num(r)} ${num(r)} 0 ${flag} ${dir} ${p(r, to)}`;
  if (sweep >= TAU - 1e-9) {
    const ring = (r, dir) => `${arc(r, a0, a0 + Math.PI, 0, dir)} ${arc(r, a0 + Math.PI, a0 + TAU, 0, dir)}`;
    return inner > 0 ? `M ${p(outer, a0)} ${ring(outer, 1)} M ${p(inner, a0)} ${ring(inner, 0)} Z` : `M ${p(outer, a0)} ${ring(outer, 1)} Z`;
  }
  const large = sweep > Math.PI ? 1 : 0;
  return inner > 0
    ? `M ${p(outer, a0)} ${arc(outer, a0, a1, large, 1)} L ${p(inner, a1)} ${arc(inner, a1, a0, large, 0)} Z`
    : `M ${num(cx)} ${num(cy)} L ${p(outer, a0)} ${arc(outer, a0, a1, large, 1)} Z`;
}

// Radii for a chart of `size` pixels across with `depth` rings of equal width round a centre hole. The hole holds the
// folder's name and size, so it keeps a minimum width.
function radii(size, depth, {margin = 4, hole = 0.26, minHole = 38} = {}) {
  const rings = clampDepth(depth);
  const outer = Math.max(0, size / 2 - margin);
  const centre = Math.min(outer * 0.6, Math.max(minHole, outer * hole));
  const width = (outer - centre) / rings;
  return {outer, centre, width, rings: Array.from({length: rings}, (_, i) => ({inner: centre + width * i, outer: centre + width * (i + 1)}))};
}

// Keyboard navigation among arcs: which arc a key moves to from the arc `id`, or null. Left and Right walk along the ring
// (wrapping round), Up goes to the arc below, Down to its largest subfolder, Home and End to the first and last arc of the
// ring segment. Only arcs the caller can act on count (`can`, by default folders and named files).
const actionable = a => a.kind === 'folder' || a.kind === 'file';
function neighbour(items, id, key, can = actionable) {
  const at = items.find(a => a.id === id);
  if (!at) return null;
  const siblings = items.filter(a => a.parent === at.parent && can(a));
  const i = siblings.indexOf(at);
  switch (key) {
    case 'ArrowRight': return siblings.length > 1 && i >= 0 ? siblings[(i + 1) % siblings.length].id : null;
    case 'ArrowLeft': return siblings.length > 1 && i >= 0 ? siblings[(i - 1 + siblings.length) % siblings.length].id : null;
    case 'Home': return siblings.length ? siblings[0].id : null;
    case 'End': return siblings.length ? siblings[siblings.length - 1].id : null;
    case 'ArrowUp': return at.parent;
    case 'ArrowDown': return (items.find(a => a.parent === at.id && can(a)) || {}).id || null;
    default: return null;
  }
}
const api = {arcs, arcPath, point, radii, neighbour, MAX_DEPTH, MIN_ANGLE, TAU};
if (typeof module !== 'undefined') module.exports = api;
else window.driveSunburst = api;
})();
