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
        todo!()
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
        todo!()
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
        todo!()
    }

    /// The attributes of an inode, if it exists.
    pub fn attr(&self, inode: u64) -> Option<Attr> {
        todo!()
    }

    /// The attributes of what a path names.
    pub fn stat(&self, path: &str) -> Result<Attr, FsError> {
        todo!()
    }

    /// A new, empty directory, and its inode number. [`FsError::Exists`]
    /// if the name is taken (`/` included).
    pub fn mkdir(&mut self, path: &str) -> Result<u64, FsError> {
        todo!()
    }

    /// A new, empty file with this layout, and its inode number.
    /// [`FsError::Exists`] if the name is taken.
    pub fn create(&mut self, path: &str, layout: Layout) -> Result<u64, FsError> {
        todo!()
    }

    /// The names in a directory, in byte order. [`FsError::NotDir`] for a
    /// file.
    pub fn readdir(&self, path: &str) -> Result<Vec<String>, FsError> {
        todo!()
    }

    /// Removes a file, or an empty directory. [`FsError::NotEmpty`] for a
    /// directory with entries; [`FsError::Invalid`] for `/`.
    pub fn unlink(&mut self, path: &str) -> Result<(), FsError> {
        todo!()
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
        todo!()
    }

    /// Records a size a client learnt at close: the file's size becomes
    /// the larger of the two (sizes only grow here). [`FsError::NotFound`]
    /// for no such inode, [`FsError::IsDir`] for a directory.
    pub fn set_size(&mut self, inode: u64, size: u64) -> Result<(), FsError> {
        todo!()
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
