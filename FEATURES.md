# Useful next features for DriveScope

Version 1.3 implements the first four additions below: folder drill-down with on-demand scans, modified-date filters/sorting, custom folder scans with saved exclusions, and CSV export. The later ideas remain proposals. See README.md for usage and limits.

## First: make reviewing storage faster

| Priority | Addition | Why it helps | Scope and practical limits |
| --- | --- | --- | --- |
| 1 | Folder drill-down and a details panel | Identify what makes a folder large without losing your place in the app. | Breadcrumbs, direct children, file count, scanned scope and partial-size labels. Use a compact folder index or an on-demand scan confined to the chosen drive; the existing top-2,000 list is not a complete directory tree. Keep Explorer access. |
| 2 | Modified-date filters and sorting | Find old installers, downloads and forgotten large files faster. | Add Last modified, Older than 6/12 months, and stable sorting. File modification time is already collected; never call it Last used, which requires different evidence. Old does not mean safe to delete. |
| 3 | Custom folder scans and exclusions | Avoid rechecking libraries, projects or folders the user intends to keep. | Let the user choose one folder within the selected drive and save exclusions locally. Show the scope clearly. Do not follow junctions outside that scope. Quick/full scan remain available. |
| 4 | Export results | Share a report or review a storage problem later. | CSV export of the current view or selection, including path, size, scope, size source and partial flags. Clearly identify the top-2,000 cap. The user chooses where to save; sharing reports exposes file paths. |

## Next: explain how storage changes

**Saved scans and comparisons.** Show which folders grew since the previous scan and by how much. This is more useful than repeating a full scan without a baseline. Identify drives by a stable volume identity, not just their letter; compare scans with matching scope. Keep history local, make saving optional, and allow clearing it. Comparisons of retained largest entries must not imply a complete file history.

**Storage composition.** The unreleased build adds a file-type breakdown by extension and a "Where the space went" panel that sets Windows' used space against the scanned bytes. The rest of this item, such as a treemap, remains a proposal. A compact breakdown of videos, archives, images, audio and other scanned content would add context. Existing category totals can support it. Keep scanned logical file sizes separate from Windows' allocated/used capacity; cloud placeholders, sparse files, hard links and permissions can make them differ. A folder treemap could follow once a complete scoped folder index exists.

## Explaining the space (in progress)

**Space Explainer.** The unreleased build adds an Explained tab: well-known space users found by the scan, what they are, whether they rebuild themselves, and the official way to shrink them. It runs no commands and opens only a fixed list of Windows pages. Next: a **Make-room planner** that turns a free-space goal into a ranked, non-overlapping checklist from what the scan knows (Recycle Bin, explained items, old large files, large applications) and measures progress from Windows' free space.

## Later: deeper cleanup assistance

**An optional duplicate finder.** Group candidates by size before reading content; confirm equality with a complete hash. Make it a separate, cancellable task, because hashing can be slower and can hydrate cloud files. Keep the user in control of which copy stays. Do not automatically select duplicates, system files or app dependencies for deletion.

**A cleanup activity record.** Show what was successfully moved to Recycle Bin, what failed, and how to restore items in Windows. Do not advertise one-click undo until the app can reliably identify and restore its own recycled entries; the current trash API does not provide that mapping.

**A restrained preview panel.** File properties, path copy and previews for selected safe formats could reduce trips to Explorer. Keep untrusted HTML/scripts out of the app's privileged renderer; use a sandboxed preview and bounded file reads.

Saved scan comparisons, the previously suggested addition, are implemented in the unreleased build (see "Scan history" in README.md); the first four steps are complete. Keep scanning metadata-only and one drive at a time by default.
