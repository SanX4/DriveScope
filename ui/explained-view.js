/* Draws the Explained tab: one expandable entry per kind of known space user the scan found (see space-explainer.js).
   Kept deliberately simple: a title, size and badge; inside, one sentence, a short hint and what to do. Buttons only copy
   a catalog command, open a fixed Windows page or show a place in Explorer; nothing here removes anything. */
(() => {
const el = (tag, cls, text) => {const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e;};
// One short hint under the description, or none.
function hint(s) {
  const parts = [];
  if (s.rebuilds === 'yes' && s.advice !== 'keep') parts.push('It comes back when needed.');
  if (s.estimate === 'upTo') parts.push('You may get back less than this.');
  if (s.estimate === 'unknown') parts.push('Windows decides how much can be freed.');
  return parts.join(' ');
}
function revealButton(l, reveal) {
  const b = el('button', 'small-button', l.kind === 'file' ? 'Show in Explorer' : 'Open folder'); b.type = 'button';
  b.setAttribute('aria-label', (l.kind === 'file' ? 'Show in Explorer: ' : 'Open folder: ') + l.path); b.title = l.path; b.onclick = () => reveal(l.path);
  return b;
}
// data: {findings, tree, mode, markersLimited}; open: Set of ids to show expanded (kept by the caller across redraws).
// handlers: {format(bytes), copy(id, step), openTool(id), reveal(path), toggled(id, open)}.
function render(box, data, open, {format, copy, openTool, reveal, toggled}) {
  box.replaceChildren();
  for (const g of data.findings) {
    const s = driveExplainer.signature(g.id); if (!s) continue;
    const item = el('details', 'finding'); item.dataset.id = g.id; item.open = open.has(g.id);
    item.addEventListener('toggle', () => toggled(g.id, item.open));
    const head = el('summary');
    head.append(el('strong', 'finding-title', s.title), el('span', 'finding-size', (g.partial ? 'at least ' : '') + format(g.total)), el('span', 'finding-badge badge-' + s.advice, driveExplainer.ADVICE[s.advice]));
    const body = el('div', 'finding-body');
    body.append(el('p', 'finding-what', s.what));
    const h = hint(s); if (h) body.append(el('p', 'muted', h));
    const steps = el('div', 'finding-steps');
    s.steps.forEach((step, i) => {
      const row = el('div', 'step'); row.append(el('span', 'step-text', step.text));
      if (step.command) {
        const cmd = el('div', 'command'); cmd.append(el('code', '', step.command));
        const b = el('button', 'small-button', 'Copy'); b.type = 'button'; b.setAttribute('aria-label', 'Copy command: ' + step.command);
        b.onclick = async () => {if (await copy(g.id, i)) {b.textContent = 'Copied'; setTimeout(() => {b.textContent = 'Copy';}, 2000);}};
        cmd.append(b); row.append(cmd);
      }
      if (step.open) {const b = el('button', 'small-button', driveExplainer.TOOLS[step.open].label); b.type = 'button'; b.onclick = () => openTool(step.open); row.append(b);}
      steps.append(row);
    });
    body.append(steps);
    // Where it is: one place is a single button; several stay folded away until asked for.
    if (g.count === 1) {const l = g.locations[0], where = el('div', 'finding-where'), path = el('span', 'place-path', l.path); path.title = l.path; where.append(path, revealButton(l, reveal)); body.append(where);}
    else {
      const more = el('details', 'finding-places'); more.append(el('summary', '', `Show ${g.count.toLocaleString()} places`));
      const list = el('ul');
      for (const l of g.locations) {const li = el('li'), name = el('span', 'place-path', l.path); name.title = l.path; li.append(name, el('span', 'place-size', format(l.size)), revealButton(l, reveal)); list.append(li);}
      more.append(list);
      if (g.count > g.locations.length) more.append(el('p', 'muted', `Plus ${(g.count - g.locations.length).toLocaleString()} smaller places.`));
      body.append(more);
    }
    item.append(head, body); box.append(item);
  }
}
window.driveExplainedView = {render};
})();
