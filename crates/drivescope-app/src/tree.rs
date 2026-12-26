//! The folder tree a finished full scan sends (rows `[parent, name, size, files, own bytes, partial]`, row 0 the scan
//! root named by its full path, parents first) and the tiles of one folder. Same rules as `drivescope-tauri/ui/folder-tree.js` and
//! `drivescope-tauri/ui/treemap.js`; `test/vectors/map.json` holds their recorded answers.
use serde_json::Value;
use std::cmp::Ordering;

const MAX_ROWS: usize = 25_000;

pub struct Node {
    pub parent: Option<u32>,
    pub name: Box<str>,
    pub size: u64,
    pub files: u64,
    pub direct: u64,
    pub partial: bool,
    pub children: Vec<u32>,
}
pub struct Tree {
    /// Folders smaller than this were left out.
    pub least: u64,
    pub nodes: Vec<Node>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Folder,
    File,
    Files,
    Rest,
    More,
}
/// One of the scan's largest files, for the folder it sits in.
#[derive(Clone)]
pub struct BigFile {
    pub name: String,
    pub path: String,
    pub size: u64,
}
#[derive(Clone)]
pub struct Tile {
    pub kind: Kind,
    pub name: String,
    pub size: u64,
    /// The folder's place in the tree (folders only).
    pub index: usize,
    /// The file's path (files only).
    pub path: String,
    pub partial: bool,
    pub count: u64,
}

/// Largest first; equal sizes by name in UTF-16 order, as JavaScript compares strings.
fn by_size(a: (u64, &str), b: (u64, &str)) -> Ordering {
    b.0.cmp(&a.0).then_with(|| a.1.encode_utf16().cmp(b.1.encode_utf16()))
}

impl Tree {
    /// None when the data is not a well-formed tree.
    pub fn read(tree: &Value) -> Option<Tree> {
        let rows = tree["nodes"].as_array().filter(|r| !r.is_empty() && r.len() <= MAX_ROWS)?;
        let mut nodes: Vec<Node> = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            let r = row.as_array().filter(|r| r.len() >= 6)?;
            let parent = r[0].as_i64()?;
            let name = r[1].as_str().filter(|n| !n.is_empty())?;
            let parent = if i == 0 {
                if parent != -1 {
                    return None;
                }
                None
            } else {
                if parent < 0 || parent as usize >= i || name.contains(['\\', '/']) {
                    return None;
                }
                nodes[parent as usize].children.push(i as u32);
                Some(parent as u32)
            };
            nodes.push(Node { parent, name: name.into(), size: r[2].as_u64()?, files: r[3].as_u64()?, direct: r[4].as_u64()?, partial: r[5] == 1 || r[5] == true, children: Vec::new() });
        }
        for i in 0..nodes.len() {
            let mut children = std::mem::take(&mut nodes[i].children);
            children.sort_by(|&a, &b| {
                let (a, b) = (&nodes[a as usize], &nodes[b as usize]);
                by_size((a.size, &a.name), (b.size, &b.name))
            });
            children.shrink_to_fit();
            nodes[i].children = children;
        }
        Some(Tree { least: tree["minSize"].as_u64().unwrap_or(0), nodes })
    }

    pub fn path(&self, index: usize) -> String {
        let mut out = String::new();
        for i in self.trail(index) {
            if !out.is_empty() && !out.ends_with(['\\', '/']) {
                out.push('\\');
            }
            out.push_str(&self.nodes[i].name);
        }
        out
    }
    /// The folder at a path, in any case, or None when the scan did not list it.
    pub fn lookup(&self, path: &str) -> Option<usize> {
        let (path, root) = (path.to_lowercase(), self.nodes[0].name.to_lowercase());
        let rest = path.strip_prefix(root.trim_end_matches('\\'))?;
        if !rest.is_empty() && !rest.starts_with('\\') {
            return None;
        }
        let mut at = 0;
        for name in rest.split('\\').filter(|n| !n.is_empty()) {
            at = *self.nodes[at].children.iter().find(|&&c| self.nodes[c as usize].name.to_lowercase() == name)? as usize;
        }
        Some(at)
    }
    /// Bytes in the subfolders the tree left out as too small.
    pub fn left_out(&self, index: usize) -> u64 {
        let node = &self.nodes[index];
        node.children.iter().fold(node.size.saturating_sub(node.direct), |n, &c| n.saturating_sub(self.nodes[c as usize].size))
    }
    /// From the scan root down to `index`, inclusive.
    pub fn trail(&self, index: usize) -> Vec<usize> {
        let mut out = vec![index];
        while let Some(p) = self.nodes[out[out.len() - 1]].parent {
            out.push(p as usize);
        }
        out.reverse();
        out
    }

    /// What is in the folder at `index`, largest first: its subfolders, the named large `files` that sit directly in
    /// it, the rest of its own files, and the bytes of the folders the tree left out as too small.
    pub fn tiles(&self, index: usize, files: &[BigFile]) -> Vec<Tile> {
        let node = &self.nodes[index];
        let plain = |kind, name: &str, size| Tile { kind, name: name.into(), size, index: 0, path: String::new(), partial: false, count: 0 };
        let mut all: Vec<Tile> = Vec::with_capacity(node.children.len() + files.len() + 2);
        let mut in_folders = 0u64;
        for &c in &node.children {
            let child = &self.nodes[c as usize];
            in_folders += child.size;
            all.push(Tile { index: c as usize, partial: child.partial, ..plain(Kind::Folder, &child.name, child.size) });
        }
        let named = files.iter().filter(|f| f.size > 0);
        let named_bytes: u64 = named.clone().map(|f| f.size).sum();
        let any_named = named.clone().next().is_some();
        all.extend(named.map(|f| Tile { path: f.path.clone(), ..plain(Kind::File, &f.name, f.size) }));
        if node.direct > named_bytes {
            all.push(plain(Kind::Files, if any_named { "Other files in this folder" } else { "Files in this folder" }, node.direct - named_bytes));
        }
        let rest = node.size.saturating_sub(node.direct).saturating_sub(in_folders);
        if rest > 0 {
            all.push(plain(Kind::Rest, "Smaller folders", rest));
        }
        all.retain(|t| t.size > 0);
        all.sort_by(|a, b| by_size((a.size, &a.name), (b.size, &b.name)));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_are_found_by_path() {
        let v = serde_json::json!({"minSize": 5, "nodes": [[-1, "D:\\", 100, 1, 10, 0], [0, "Users", 60, 1, 0, 0], [1, "Bob", 40, 1, 40, 0]]});
        let t = Tree::read(&v).unwrap();
        assert_eq!((t.lookup("D:\\"), t.lookup("d:\\USERS"), t.lookup("D:\\Users\\Bob"), t.lookup("D:\\Users\\Al"), t.lookup("E:\\")), (Some(0), Some(1), Some(2), None, None));
        assert_eq!((t.left_out(0), t.left_out(1), t.left_out(2), t.least), (30, 20, 0, 5));
        let deep = Tree::read(&serde_json::json!({"nodes": [[-1, "D:\\a\\b", 9, 1, 9, 0], [0, "c", 1, 1, 1, 0]]})).unwrap();
        assert_eq!((deep.lookup("D:\\a\\b\\c"), deep.lookup("D:\\a\\bc")), (Some(1), None));
    }
}
