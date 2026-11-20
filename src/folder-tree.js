/* Reads the pruned folder tree a finished full scan sends (see `buildTree` in scanner.js and `build_tree` in engine.rs):
   flat rows [parent index, name, size, files, own-files bytes, partial (0/1)], row 0 the scan root named by its full
   path, parents before children. Pure (no file access), so the main process, the interface and the tests share it. */
(() => {
const MAX_ROWS = 25000;
const isCount = n => typeof n === 'number' && Number.isFinite(n) && n >= 0;
const sep = base => /[\\/]$/.test(base) ? base : base + '\\';
// Windows paths compare case-insensitively; a drive root keeps its backslash ("c:\") and other paths lose a trailing one.
const pathKey = p => {const k = String(p).toLowerCase().replace(/\//g, '\\'); return /^[a-z]:\\$/.test(k) ? k : k.replace(/\\+$/, '');};
// Largest first; equal sizes by name in plain code-unit order, like the scan's own lists.
const bySize = (a, b) => b.size - a.size || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0);

// The tree as objects with paths and sorted child lists, or null when the data is not a well-formed tree (the interface
// then simply has no instant drill-down or map).
function expand(tree) {
  const rows = tree && tree.nodes;
  if (!Array.isArray(rows) || !rows.length || rows.length > MAX_ROWS) return null;
  const nodes = [];
  for (let i = 0; i < rows.length; i++) {
    const row = rows[i];
    if (!Array.isArray(row) || row.length < 6) return null;
    const [parent, name, size, files, direct, partial] = row;
    // A parent always comes first, which also rules out cycles.
    if (i === 0 ? parent !== -1 : !(Number.isInteger(parent) && parent >= 0 && parent < i)) return null;
    if (typeof name !== 'string' || !name || (i > 0 && /[\\/]/.test(name))) return null;
    if (!isCount(size) || !isCount(files) || !isCount(direct)) return null;
    nodes.push({index: i, parent, name, path: i === 0 ? name : sep(nodes[parent].path) + name, size, files, direct, partial: partial === 1 || partial === true, children: []});
  }
  for (const node of nodes) if (node.parent >= 0) nodes[node.parent].children.push(node);
  for (const node of nodes) {
    node.children.sort(bySize);
    node.children = node.children.map(c => c.index);
  }
  const byPath = new Map(nodes.map(n => [pathKey(n.path), n.index]));
  return {nodes, byPath, minSize: isCount(tree.minSize) ? tree.minSize : 0, folders: isCount(tree.folders) ? tree.folders : nodes.length};
}
// Bytes in subfolders the tree left out as too small to keep (never negative).
function leftOut(expanded, index) {
  const node = expanded.nodes[index];
  return Math.max(0, node.size - node.direct - node.children.reduce((n, c) => n + expanded.nodes[c].size, 0));
}
// Row indexes from the scan root down to `index`, inclusive.
function trail(expanded, index) {
  const out = [];
  for (let i = index; i >= 0; i = expanded.nodes[i].parent) out.push(i);
  return out.reverse();
}
// Row index of the folder at `p` (case-insensitive, a trailing slash does not matter), or undefined.
const lookup = (expanded, p) => expanded.byPath.get(pathKey(p));
const paths = expanded => expanded.nodes.map(n => n.path);
if (typeof module !== 'undefined') module.exports = {expand, leftOut, trail, lookup, paths, MAX_ROWS};
else window.driveTree = {expand, leftOut, trail, lookup, paths};
})();
