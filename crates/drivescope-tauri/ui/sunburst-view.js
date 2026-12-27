/* Draws the folder map as a sunburst (arcs from sunburst.js) in an SVG inside a box. Every arc you can act on is a focusable
   element with a role of button and a label like "Media, 24.0 MB, 35%"; one of them is the tab stop and the arrow keys
   walk the others (a ring's arcs in size order, in to the parent, out to the largest child). The centre shows the folder
   (or the arc under the pointer or focus) and takes you up a level. Geometry goes in as SVG attributes and the colours
   come from style.css, so the strict content security policy stays as it is. */
(() => {
const NS = 'http://www.w3.org/2000/svg';
const MIN_ARC_PX = 9;          // the narrowest arc worth clicking, measured along the middle of its ring
const LABEL_RING = 44;         // a ring this wide (or wider) can carry a name
const LABEL_ARC = 15;          // and an arc this long (along the middle of its ring) is tall enough for the text
const el = (name, attrs = {}, parent) => {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  if (parent) parent.append(e);
  return e;
};
const actionable = a => a.kind === 'folder' || a.kind === 'file';
const lastName = p => p.split(/[\\/]/).filter(Boolean).at(-1) || p;
// The part of `text` that fits `max` pixels in the SVG text element `t` (with an ellipsis when cut); '' if hardly any does.
function fit(t, text, max) {
  t.textContent = text;
  const width = () => t.getComputedTextLength();
  if (!(max > 0)) {t.textContent = ''; return false;}
  if (width() <= max) return true;
  let lo = 0, hi = text.length;
  while (lo < hi) {const mid = (lo + hi + 1) >> 1; t.textContent = text.slice(0, mid).trimEnd() + '…'; if (width() <= max) lo = mid; else hi = mid - 1;}
  if (lo < 3) {t.textContent = ''; return false;}
  t.textContent = text.slice(0, lo).trimEnd() + '…';
  return true;
}

// One spring for the whole view (the motion helpers keep every spring they make): the chart grows in a little when you
// open another folder. With reduced motion the spring finishes at once.
let grow = null, scene = null;
const paintGrow = ([v]) => {
  if (!scene) return;
  if (v > 0.999) {scene.group.removeAttribute('transform'); scene.group.removeAttribute('opacity'); return;}
  const {cx, cy} = scene;
  scene.group.setAttribute('opacity', (0.3 + 0.7 * v).toFixed(3));
  scene.group.setAttribute('transform', `translate(${cx} ${cy}) scale(${(0.9 + 0.1 * v).toFixed(4)}) translate(${-cx} ${-cy})`);
};
// Which folder the last drawing was of and which arc had focus, so a redraw at a new size keeps the focus.
let last = {key: null, id: null};

// Draws the folder at `index` of `expanded` as `depth` rings. `files` are the folder's largest files from the scan.
// format(bytes) and percent(share) make the text; onOpen(index) opens a folder, onReveal(path) shows a file in Explorer and
// onUp() goes to the parent folder (not used at the scan root). `animate` makes the chart grow in.
// Returns {drawn, folders, depth, total, items}.
function render(box, expanded, index, {depth, files = [], format, percent, onOpen, onReveal, onUp, animate = false}) {
  const had = box.contains(document.activeElement) && document.activeElement.dataset ? document.activeElement.dataset.id : null;
  box.replaceChildren();
  scene = null;
  const width = box.clientWidth, height = box.clientHeight, node = expanded.nodes[index];
  if (!width || !height) return {drawn: 0, folders: 0, depth, total: node.size, items: []};
  const size = Math.min(width, height), cx = width / 2, cy = height / 2;
  const r = driveSunburst.radii(size, depth);
  const mid = ring => (r.rings[ring - 1].inner + r.rings[ring - 1].outer) / 2;
  const minAngle = r.rings.map((_, i) => Math.max(driveSunburst.MIN_ANGLE, MIN_ARC_PX / mid(i + 1)));
  const out = driveSunburst.arcs(expanded, index, {depth, files, minAngle});
  const ids = new Map(out.items.map(a => [a.id, a]));
  const up = node.parent >= 0 && onUp ? expanded.nodes[node.parent] : null;
  const here = node.parent < 0 && /^[a-z]:[\\/]?$/i.test(node.name) ? node.name : lastName(node.path);

  const svg = el('svg', {class: 'sunburst', width, height, viewBox: `0 0 ${width} ${height}`, tabindex: '-1'});
  const defs = el('defs', {}, svg);
  const hatch = el('pattern', {id: 'sb-hatch', width: 8, height: 8, patternUnits: 'userSpaceOnUse', patternTransform: 'rotate(45)'}, defs);
  el('rect', {width: 8, height: 8, class: 'sb-hatch-a'}, hatch); el('rect', {width: 4, height: 8, class: 'sb-hatch-b'}, hatch);
  const group = el('g', {class: 'sb-arcs'}, svg);
  const labels = el('g', {class: 'sb-labels', 'aria-hidden': 'true'}, svg);
  const focusRing = el('path', {class: 'sb-focus', d: ''}, svg);

  // The centre: the folder's name and size, or the arc being pointed at.
  const centre = el('g', {class: 'sb-centre' + (up ? ' sb-up' : ''), 'data-id': 'centre'}, svg);
  el('circle', {cx, cy, r: Math.max(0, r.centre - 1), class: 'sb-hole'}, centre);
  const centreName = el('text', {x: cx, y: cy - 4, class: 'sb-centre-name', 'text-anchor': 'middle'}, centre);
  const centreSize = el('text', {x: cx, y: cy + 14, class: 'sb-centre-size', 'text-anchor': 'middle'}, centre);
  const centreWidth = r.centre * 1.6;
  const showInfo = (name, line) => {fit(centreName, name, centreWidth); fit(centreSize, line, centreWidth);};
  const home = () => showInfo(here, format(node.size));
  const upLabel = up ? `Up to ${up.name}` : '';
  if (up) {
    centre.setAttribute('role', 'button'); centre.setAttribute('tabindex', '0');
    centre.setAttribute('aria-label', `${upLabel}. Current folder ${lastName(node.path)}, ${format(node.size)}`);
    const tip = el('title', {}, centre); tip.textContent = `${upLabel}. Click to go up.`;
  } else {
    centre.setAttribute('role', 'img'); centre.setAttribute('aria-label', `${lastName(node.path)}, ${format(node.size)}`);
  }

  // The arcs.
  const hoverText = new Map();
  let first = null;
  for (const a of out.items) {
    const ring = r.rings[a.ring - 1];
    const can = actionable(a);
    const parent = a.parent ? ids.get(a.parent) : null;
    const text = `${a.name}, ${format(a.size)}, ${percent(a.share)}${a.partial ? ', partial contents' : ''}${parent ? ', in ' + parent.name : ''}`;
    const g = el('g', {class: `sb-arc sb-r${a.ring} sb-${a.kind}${a.kind === 'folder' ? ' sb-c' + (a.branch % 6) : ''}${a.partial ? ' sb-partial' : ''}`, 'data-id': a.id, 'aria-label': text}, group);
    if (can) {g.setAttribute('role', 'button'); g.setAttribute('tabindex', '-1'); if (!first) first = g;} else g.setAttribute('role', 'img');
    const tip = el('title', {}, g); tip.textContent = can ? text + (a.kind === 'folder' ? '. Click to open.' : '. Click to show in Explorer.') : text;
    el('path', {d: driveSunburst.arcPath(cx, cy, ring.inner, ring.outer, a.start, a.end)}, g);
    hoverText.set(a.id, [a.name, `${format(a.size)} · ${percent(a.share)}`]);
    // A name goes on an arc only if it fits: the ring is wide enough, the arc is tall enough and some of the name is left.
    const length = (a.end - a.start) * mid(a.ring);
    if (ring.outer - ring.inner >= LABEL_RING && length >= LABEL_ARC && a.kind !== 'more') {
      const angle = (a.start + a.end) / 2, flip = angle > Math.PI;
      const t = el('text', {class: 'sb-label', 'text-anchor': 'middle', dy: '.35em',
        transform: `translate(${cx} ${cy}) rotate(${(angle * 180 / Math.PI - 90).toFixed(2)}) translate(${mid(a.ring).toFixed(2)} 0) rotate(${flip ? 180 : 0})`}, labels);
      if (!fit(t, a.kind === 'files' ? 'Files' : a.name, ring.outer - ring.inner - 10)) t.remove();
    }
  }
  box.append(svg);
  // Text can only be measured once the SVG is in the page.
  home();
  for (const t of labels.querySelectorAll('text')) {
    const maxWidth = r.width - 10, full = t.textContent;
    fit(t, full, maxWidth);
    if (!t.textContent) t.remove();
  }

  // Roving focus: one arc is the tab stop, the rest are reached with the arrow keys.
  const arcOf = id => group.querySelector(`[data-id="${CSS.escape(id)}"]`);
  const setStop = g => {for (const x of group.querySelectorAll('[tabindex]')) x.setAttribute('tabindex', '-1'); if (g) g.setAttribute('tabindex', '0');};
  const stop = (had && had !== 'centre' && arcOf(had) && last.key === index ? arcOf(had) : first);
  setStop(stop);
  const ringFor = g => {
    const a = ids.get(g.dataset.id);
    if (!a) {if (g === centre) focusRing.setAttribute('d', driveSunburst.arcPath(cx, cy, 0, r.centre, 0, driveSunburst.TAU)); return;}
    const rg = r.rings[a.ring - 1];
    focusRing.setAttribute('d', driveSunburst.arcPath(cx, cy, rg.inner, rg.outer, a.start, a.end));
  };
  const act = g => {
    if (g === centre) {if (up) onUp();return;}
    const a = ids.get(g.dataset.id);
    if (!a) return;
    if (a.kind === 'folder') onOpen(a.index); else if (a.kind === 'file') onReveal(a.path);
  };
  svg.addEventListener('click', e => {const g = e.target.closest('[role=button]'); if (g && svg.contains(g)) act(g);});
  // Away from the arcs the centre goes back to the folder, unless an arc has the focus: a pointer at rest must not hide that.
  const rest = () => {if (!svg.contains(document.activeElement) || !document.activeElement.classList.contains('sb-arc')) home();};
  svg.addEventListener('pointerover', e => {const g = e.target.closest('.sb-arc'); const h = g && hoverText.get(g.dataset.id); if (h) showInfo(h[0], h[1]); else if (e.target.closest('.sb-centre') === null) rest();});
  svg.addEventListener('pointerleave', () => rest());
  // What follows from an arc taking focus: it becomes the tab stop, gets the outline (for keyboard focus only) and shows in the centre.
  const noted = g => {
    last.id = g.dataset.id;
    if (g !== centre) setStop(g);
    const h = hoverText.get(g.dataset.id); if (h) showInfo(h[0], h[1]); else home();
  };
  const moveTo = g => {g.focus(); noted(g); ringFor(g);};
  svg.addEventListener('focusin', e => {
    const g = e.target.closest('[role=button]');
    if (!g) return;
    noted(g);
    if (g.matches(':focus-visible')) ringFor(g); else focusRing.setAttribute('d', '');
  });
  svg.addEventListener('focusout', () => {focusRing.setAttribute('d', ''); home();});
  svg.addEventListener('keydown', e => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const g = e.target.closest('[role=button]');
    if (e.key === 'Escape' || e.key === 'Backspace') {if (up) {e.preventDefault(); onUp();} return;}
    if (!g) return;
    if (e.key === 'Enter' || e.key === ' ') {e.preventDefault(); act(g); return;}
    const to = g === centre ? (e.key === 'ArrowDown' || e.key === 'ArrowRight' ? (stop && stop.dataset.id) : null) : driveSunburst.neighbour(out.items, g.dataset.id, e.key);
    if (to && arcOf(to)) {e.preventDefault(); moveTo(arcOf(to));}
    else if (!to && e.key === 'ArrowUp' && g !== centre && up) {e.preventDefault(); moveTo(centre);}
  });
  if (had && last.key === index) {const t = had === 'centre' ? (up ? centre : null) : arcOf(had); if (t) t.focus({preventScroll: true});}
  last.key = index;

  scene = {group, cx, cy};
  if (!grow) grow = new driveMotion.Spring([1], paintGrow, 0.26);
  if (animate) {grow.value = [0]; grow.velocity = [0]; paintGrow(grow.value); grow.to([1]);} else grow.to([1], true);
  return {drawn: out.items.length, folders: out.items.filter(actionable).length, depth: out.depth, total: out.total, items: out.items};
}
window.driveSunburstView = {render};
})();
