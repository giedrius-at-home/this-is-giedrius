//! Milestone 2: the namespace. Names, directories and inodes, as the
//! metadata server keeps them.
//!
//! Every file and directory is an **inode**, numbered: the root directory
//! is [`ROOT`], 1, and every `mkdir` or `create` that succeeds takes the
//! next number, 2, 3, 4 and so on, never used again even after an unlink.
//! A directory is a table from names to inode numbers; a file has a size
//! and a layout. There are no hard links: every inode but the root has
//! exactly one name, in exactly one directory.
//!
//! # Paths
//!
//! A path is absolute: `/`, or `/` followed by names joined by `/`
//! (`/data/shard-0001`). A name is 1 to [`MAX_NAME`] bytes, holds no `/`
//! and no NUL byte, and is not `.` or `..`. Anything else (`""`, `data`,
//! `/data/`, `//data`, `/a/../b`) is [`FsError::Invalid`]. Walking a path,
//! a name that does not exist is [`FsError::NotFound`], and a name that is
//! a file where a directory is needed is [`FsError::NotDir`].
//!
//! # Every operation is all or nothing
//!
//! An operation that fails changes nothing: check everything first, then
//! change. The metadata server applies one request at a time, so with that
//! rule every operation is atomic, rename included.
//!
//! Given, marked GIVEN: the fields (every inode, a directory or a file),
//! the check of a path's names, and `files_on` and `tree`, which only
//! list. Yours: the walk, every operation that changes the namespace, and
//! the attributes.

use std::collections::BTreeMap;

use crate::layout::Layout;
use crate::wire::FsError;

/// The root directory's inode number.
pub const ROOT: u64 = 1;

/// The longest name, in bytes.
pub const MAX_NAME: usize = 255;

/// A file or a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    File,
    Dir,
}

/// What `stat` tells: a file's size and layout, or that it is a directory
/// (size 0, no layout).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Attr {
    pub inode: u64,
    pub kind: Kind,
    pub size: u64,
    pub layout: Option<Layout>,
}

// GIVEN: an inode.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Dir {
        parent: u64,
        entries: BTreeMap<String, u64>,
    },
    File {
        size: u64,
        layout: Layout,
    },
}

// GIVEN: the namespace's fields.
/// The whole namespace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Namespace {
    nodes: BTreeMap<u64, Node>,
    next: u64,
}

impl Default for Namespace {
    fn default() -> Namespace {
        Namespace::new()
    }
}

// GIVEN
/// The names of a path, checked.
fn names(path: &str) -> Result<Vec<&str>, FsError> {
    let Some(rest) = path.strip_prefix('/') else {
        return Err(FsError::Invalid);
    };
    if rest.is_empty() {
        return Ok(Vec::new());
    }
    let names: Vec<&str> = rest.split('/').collect();
    let bad = |n: &&str| {
        n.is_empty() || n.len() > MAX_NAME || n.contains('\0') || *n == "." || *n == ".."
    };
    if names.iter().any(bad) {
        return Err(FsError::Invalid);
    }
    Ok(names)
}

impl Namespace {
    /// A namespace holding only the root directory.
    pub fn new() -> Namespace {
        let mut nodes = BTreeMap::new();
        nodes.insert(
            ROOT,
            Node::Dir {
                parent: ROOT,
                entries: BTreeMap::new(),
            },
        );
        Namespace {
            nodes,
            next: ROOT + 1,
        }
    }

    /// The inode a sequence of names leads to from the root.
    fn walk(&self, names: &[&str]) -> Result<u64, FsError> {
        let mut at = ROOT;
        for name in names {
            match &self.nodes[&at] {
                Node::Dir { entries, .. } => at = *entries.get(*name).ok_or(FsError::NotFound)?,
                Node::File { .. } => return Err(FsError::NotDir),
            }
        }
        Ok(at)
    }

    /// The directory that holds the last name of a path, and that name;
    /// for `/`, the root and no name.
    fn parent<'p>(&self, path: &'p str) -> Result<(u64, Option<&'p str>), FsError> {
        let names = names(path)?;
        let Some((last, dirs)) = names.split_last() else {
            return Ok((ROOT, None));
        };
        let dir = self.walk(dirs)?;
        match self.nodes[&dir] {
            Node::Dir { .. } => Ok((dir, Some(last))),
            Node::File { .. } => Err(FsError::NotDir),
        }
    }

    // GIVEN
    fn entries(&self, dir: u64) -> &BTreeMap<String, u64> {
        match &self.nodes[&dir] {
            Node::Dir { entries, .. } => entries,
            Node::File { .. } => unreachable!("checked to be a directory"),
        }
    }

    // GIVEN
    fn entries_mut(&mut self, dir: u64) -> &mut BTreeMap<String, u64> {
        match self.nodes.get_mut(&dir) {
            Some(Node::Dir { entries, .. }) => entries,
            _ => unreachable!("checked to be a directory"),
        }
    }

    /// The inode a path names.
    pub fn lookup(&self, path: &str) -> Result<u64, FsError> {
        self.walk(&names(path)?)
    }

    /// The attributes of an inode, if it exists.
    pub fn attr(&self, inode: u64) -> Option<Attr> {
        Some(match self.nodes.get(&inode)? {
            Node::Dir { .. } => Attr {
                inode,
                kind: Kind::Dir,
                size: 0,
                layout: None,
            },
            Node::File { size, layout } => Attr {
                inode,
                kind: Kind::File,
                size: *size,
                layout: Some(layout.clone()),
            },
        })
    }

    /// The attributes of what a path names.
    pub fn stat(&self, path: &str) -> Result<Attr, FsError> {
        let inode = self.lookup(path)?;
        Ok(self.attr(inode).expect("a name leads to an inode"))
    }

    fn add(&mut self, path: &str, node: Node) -> Result<u64, FsError> {
        let (dir, name) = self.parent(path)?;
        let Some(name) = name else {
            return Err(FsError::Exists);
        };
        if self.entries(dir).contains_key(name) {
            return Err(FsError::Exists);
        }
        let inode = self.next;
        self.next += 1;
        self.entries_mut(dir).insert(name.to_owned(), inode);
        self.nodes.insert(inode, node);
        Ok(inode)
    }

    /// A new, empty directory, and its inode number. [`FsError::Exists`]
    /// if the name is taken (`/` included).
    pub fn mkdir(&mut self, path: &str) -> Result<u64, FsError> {
        let (parent, _) = self.parent(path)?;
        self.add(
            path,
            Node::Dir {
                parent,
                entries: BTreeMap::new(),
            },
        )
    }

    /// A new, empty file with this layout, and its inode number.
    /// [`FsError::Exists`] if the name is taken.
    pub fn create(&mut self, path: &str, layout: Layout) -> Result<u64, FsError> {
        self.add(path, Node::File { size: 0, layout })
    }

    /// The names in a directory, in byte order. [`FsError::NotDir`] for a
    /// file.
    pub fn readdir(&self, path: &str) -> Result<Vec<String>, FsError> {
        let inode = self.lookup(path)?;
        match &self.nodes[&inode] {
            Node::Dir { entries, .. } => Ok(entries.keys().cloned().collect()),
            Node::File { .. } => Err(FsError::NotDir),
        }
    }

    /// Removes a file, or an empty directory. [`FsError::NotEmpty`] for a
    /// directory with entries; [`FsError::Invalid`] for `/`.
    pub fn unlink(&mut self, path: &str) -> Result<(), FsError> {
        let (dir, name) = self.parent(path)?;
        let Some(name) = name else {
            return Err(FsError::Invalid);
        };
        let inode = *self.entries(dir).get(name).ok_or(FsError::NotFound)?;
        if let Node::Dir { entries, .. } = &self.nodes[&inode]
            && !entries.is_empty()
        {
            return Err(FsError::NotEmpty);
        }
        self.entries_mut(dir).remove(name);
        self.nodes.remove(&inode);
        Ok(())
    }

    /// Whether `inode` is `ancestor` or lies anywhere below it.
    fn is_under(&self, mut inode: u64, ancestor: u64) -> bool {
        loop {
            if inode == ancestor {
                return true;
            }
            match self.nodes[&inode] {
                Node::Dir { parent, .. } if inode != ROOT => inode = parent,
                _ => return false,
            }
        }
    }

    /// Moves what `from` names to the name `to`, at once.
    ///
    /// - `from` must exist and `to`'s parent must be a directory.
    /// - Renaming a name to itself succeeds and changes nothing.
    /// - A directory never moves into itself or anything below it:
    ///   [`FsError::Invalid`]. Neither path may be `/`: [`FsError::Invalid`].
    /// - If `to` exists it is replaced: a file by a file; a directory by a
    ///   directory, if that one is empty ([`FsError::NotEmpty`] if not). A
    ///   directory over a file is [`FsError::NotDir`], a file over a
    ///   directory [`FsError::IsDir`].
    /// - The inode keeps its number, and a moved directory keeps its
    ///   entries.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), FsError> {
        let (src_dir, src_name) = self.parent(from)?;
        let (dst_dir, dst_name) = self.parent(to)?;
        let (Some(src_name), Some(dst_name)) = (src_name, dst_name) else {
            return Err(FsError::Invalid);
        };
        let inode = *self
            .entries(src_dir)
            .get(src_name)
            .ok_or(FsError::NotFound)?;
        if src_dir == dst_dir && src_name == dst_name {
            return Ok(());
        }
        let moving_dir = matches!(self.nodes[&inode], Node::Dir { .. });
        if moving_dir && self.is_under(dst_dir, inode) {
            return Err(FsError::Invalid);
        }
        let replaced = self.entries(dst_dir).get(dst_name).copied();
        if let Some(old) = replaced {
            match (&self.nodes[&old], moving_dir) {
                (Node::Dir { entries, .. }, true) if !entries.is_empty() => {
                    return Err(FsError::NotEmpty);
                }
                (Node::Dir { .. }, false) => return Err(FsError::IsDir),
                (Node::File { .. }, true) => return Err(FsError::NotDir),
                _ => {}
            }
        }
        // Everything is checked: now change.
        self.entries_mut(src_dir).remove(src_name);
        if let Some(old) = replaced {
            self.nodes.remove(&old);
        }
        self.entries_mut(dst_dir).insert(dst_name.to_owned(), inode);
        if let Some(Node::Dir { parent, .. }) = self.nodes.get_mut(&inode) {
            *parent = dst_dir;
        }
        Ok(())
    }

    /// Records a size a client learnt at close: the file's size becomes
    /// the larger of the two (sizes only grow here). [`FsError::NotFound`]
    /// for no such inode, [`FsError::IsDir`] for a directory.
    pub fn set_size(&mut self, inode: u64, size: u64) -> Result<(), FsError> {
        match self.nodes.get_mut(&inode) {
            None => Err(FsError::NotFound),
            Some(Node::Dir { .. }) => Err(FsError::IsDir),
            Some(Node::File { size: old, .. }) => {
                *old = (*old).max(size);
                Ok(())
            }
        }
    }

    // GIVEN
    /// Every file with an object on `target`, in inode order.
    pub fn files_on(&self, target: u16) -> Vec<Attr> {
        self.nodes
            .iter()
            .filter(|(_, node)| matches!(node, Node::File { layout, .. } if layout.targets.contains(&target)))
            .filter_map(|(&inode, _)| self.attr(inode))
            .collect()
    }

    // GIVEN
    /// Every path but `/`, with its inode and kind, sorted by path (byte
    /// order of the whole path).
    pub fn tree(&self) -> Vec<(String, u64, Kind)> {
        let mut out = Vec::new();
        let mut stack = vec![(String::new(), ROOT)];
        while let Some((path, dir)) = stack.pop() {
            for (name, &inode) in self.entries(dir) {
                let child = format!("{path}/{name}");
                match self.nodes[&inode] {
                    Node::Dir { .. } => {
                        out.push((child.clone(), inode, Kind::Dir));
                        stack.push((child, inode));
                    }
                    Node::File { .. } => out.push((child, inode, Kind::File)),
                }
            }
        }
        out.sort();
        out
    }
}
