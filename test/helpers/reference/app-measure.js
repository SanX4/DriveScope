'use strict';
const path = require('node:path');
// Replaces a registered application's estimated size with the measured size of its install folder.
// `measured` maps a lowercase resolved folder path to {size, files, partial}. Shared by both scan engines.
function mergeApplications(applications, measured) {
  return applications.map(a => {
    const folder = measured.get(path.resolve(a.path).toLowerCase());
    return folder && (!folder.partial || folder.files) ? {...a, size: folder.size, sizeSource: folder.partial ? 'Partial scan' : 'Scanned folder', files: folder.files} : a;
  }).sort((a, b) => (b.size ?? -1) - (a.size ?? -1) || a.name.localeCompare(b.name));
}
module.exports = {mergeApplications};
