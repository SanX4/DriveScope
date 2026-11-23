/* Draws one level of the folder map (tiles from treemap.js) as real elements inside a box: a button for each folder you
   can open, and a plain labelled block for the files of the folder, the smaller folders and the merged "smaller items".
   Positions are set through the DOM, not inline markup, so the strict content security policy stays as it is. */
(() => {
const GAP = 2;
const MIN_SIDE = 8;
const percent = share => share > 0 && share < 0.01 ? '<1%' : Math.round(share * 100) + '%';
// level: {total, items} from driveTreemap.tiles; format(bytes) gives the size text; onOpen(index) opens a folder and
// onReveal(path) shows a file in Explorer.
function render(box, level, {format, onOpen, onReveal}) {
  box.replaceChildren();
  const width = box.clientWidth, height = box.clientHeight;
  let omitted = 0;
  if (!level.items.length || !width || !height) return {drawn: 0, omitted};
  const rects = driveTreemap.layout(level.items.map(t => t.size), width, height);
  level.items.forEach((t, i) => {
    const r = rects[i];
    const left = Math.round(r.x), top = Math.round(r.y);
    const w = Math.max(0, Math.round(r.x + r.w) - left - GAP), h = Math.max(0, Math.round(r.y + r.h) - top - GAP);
    // A tile too small to see would still be a tab stop with no visible focus, so it is not drawn; the Folders tab lists it.
    if (w < MIN_SIDE || h < MIN_SIDE) {omitted++; return;}
    const text = `${t.name}, ${format(t.size)}, ${percent(t.share)}${t.partial ? ', partial contents' : ''}`;
    const opens = t.kind === 'folder', shows = t.kind === 'file';
    const tile = document.createElement(opens || shows ? 'button' : 'div');
    if (opens || shows) tile.type = 'button'; else tile.setAttribute('role', 'img');
    tile.className = `tile tile-${t.kind}${opens ? ' tile-c' + (i % 6) : ''}${t.partial ? ' tile-partial' : ''}`;
    tile.setAttribute('aria-label', text);
    tile.title = opens ? text + '. Click to open.' : shows ? text + '. Click to show in Explorer.' : text;
    Object.assign(tile.style, {left: left + 'px', top: top + 'px', width: w + 'px', height: h + 'px'});
    // Only tiles big enough to read carry visible text; the smaller ones keep the label and tooltip.
    if (w >= 88 && h >= 44) {
      const name = document.createElement('span'); name.className = 'tile-name'; name.textContent = t.name;
      const amount = document.createElement('span'); amount.className = 'tile-size'; amount.textContent = `${format(t.size)} · ${percent(t.share)}`;
      tile.append(name, amount);
    }
    if (opens) tile.onclick = () => onOpen(t.index);
    if (shows) tile.onclick = () => onReveal(t.path);
    box.append(tile);
  });
  return {drawn: level.items.length - omitted, omitted};
}
window.driveMap = {render, percent};
})();
