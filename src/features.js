'use strict';
const fs = require('node:fs/promises');
const path = require('node:path');
const {within,directoryIn} = require('./path-safety');
const {filterRows} = require('./filters');
function csvCell(value) {
  let text = value == null ? '' : String(value);
  // Spreadsheet applications must treat file names and paths as text, never formulas.
  if (/^[\s]*[=+\-@]/.test(text)) text = "'" + text;
  return '"' + text.replaceAll('"', '""') + '"';
}
function reportCSV(rows, context) {
  const headings = ['Name','Path','Item type','Size (bytes)','Modified (UTC)','Size source','Hardlink names','Partial','Scan scope','Scan mode','Exclusions','Result limit','Coverage','Scan state','Report created (UTC)'];
  const created = new Date().toISOString();
  const body = rows.map(f => [f.name,f.path,f.itemType || 'application',f.size,Number.isFinite(f.modified) ? new Date(f.modified).toISOString() : '',f.sizeSource || 'Scanned metadata',f.links > 1 ? f.links : '',Boolean(f.partial),context.scope,context.mode,(context.exclusions || []).join(' | '),context.limit || 2000,context.coverage,context.cancelled ? 'Stopped / partial' : context.done ? 'Complete' : 'In progress',created]);
  return '\uFEFF' + [headings,...body].map(row => row.map(csvCell).join(',')).join('\r\n') + '\r\n';
}
module.exports = {within, directoryIn, filterRows, reportCSV};
