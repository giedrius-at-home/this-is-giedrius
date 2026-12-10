//! Milestones 2 to 4: the metadata server.
//!
//! It holds the [`Namespace`] and the round-robin cursor of
//! `layout.rs`, and answers one request at a time: a request in, its reply
//! out. It never touches file data. The driver gives it the time each
//! request costs ([`crate::cluster::ClusterConfig::mds_op`]), so its rate
//! is fixed; how many requests your client sends it is yours.
//!
//! | request                | reply                                  |
//! |------------------------|----------------------------------------|
//! | `Mkdir { path }`       | `Attr` of the new directory            |
//! | `Create { path, spec }`| `Attr` of the new file, with its layout|
//! | `Lookup { path }`      | `Attr`                                 |
//! | `Readdir { path }`     | `Names`, in byte order                 |
//! | `Rename { from, to }`  | `Ok`                                   |
//! | `Unlink { path }`      | `Ok`                                   |
//! | `SetSize { inode, size }` | `Ok`                                |
//! | `FilesOn { target }`   | `Files`, in inode order                |
//! | `Witness { .. }`       | `Ok`, or `Stale`                       |
//! | `Witnessed { inode, object }` | `Held`                          |
//!
//! **The witness** (milestone 5, given). A client reports to the metadata
//! server every write that not every copy took: acknowledged with a copy
//! missing, or failed after it was sent. For each block of each object the
//! server keeps the newest version reported **acknowledged**, below which
//! no copy can be current, and the newest version reported at all
//! (`Witnessed` gives both for each block, from block 0). A report whose version is not newer
//! than the newest reported for any of its blocks is `Stale` with that
//! version: the client numbers the write again, above it, so a write
//! never takes a version below one already tried. For an erasure-coded
//! file the blocks are those of the rows, as object 0.
//!
//! Any failure is `Error` with the namespace's [`FsError`]; any other
//! message (a storage request, a reply) is `Error(Invalid)`. A `Create`
//! chooses the layout with [`Layout::choose`] from the cursor and moves
//! the cursor on by the layout's width, only if the file is created.
//!
//! Given, marked GIVEN: the fields, the dispatch of each request to the
//! namespace, and the witness. Yours: the server's creation and the
//! `Create`, with its cursor.

use std::collections::BTreeMap;

use crate::layout::{Layout, LayoutSpec};
use crate::namespace::Namespace;
use crate::wire::{FsError, Msg};

// GIVEN: the server's fields.
/// The metadata server.
#[derive(Clone, Debug)]
pub struct Mds {
    namespace: Namespace,
    targets: u16,
    cursor: u16,
    /// For each object, each block's newest version acknowledged and
    /// newest version reported.
    witness: BTreeMap<(u64, u16), BTreeMap<u64, (u64, u64)>>,
}

impl Mds {
    /// A metadata server for a cluster of `targets` targets, with an empty
    /// namespace and the cursor at target 0.
    pub fn new(targets: u16) -> Mds {
        Mds {
            namespace: Namespace::new(),
            targets,
            cursor: 0,
            witness: BTreeMap::new(),
        }
    }

    pub fn namespace(&self) -> &Namespace {
        &self.namespace
    }

    /// A `Create`: the layout chosen from the cursor, the file created, and
    /// the cursor moved on, only if it was.
    fn create(&mut self, path: &str, spec: LayoutSpec) -> Result<u64, FsError> {
        let layout = Layout::choose(spec, self.cursor, self.targets)?;
        let inode = self.namespace.create(path, layout)?;
        self.cursor = ((u32::from(self.cursor) + spec.width()) % u32::from(self.targets)) as u16;
        Ok(inode)
    }

    // GIVEN
    /// The reply to one request.
    pub fn handle(&mut self, msg: Msg) -> Msg {
        match self.answer(msg) {
            Ok(reply) => reply,
            Err(e) => Msg::Error(e),
        }
    }

    // GIVEN
    fn attr(&self, inode: u64) -> Msg {
        Msg::Attr(
            self.namespace
                .attr(inode)
                .expect("an inode just made or found"),
        )
    }

    // GIVEN
    fn answer(&mut self, msg: Msg) -> Result<Msg, FsError> {
        let ns = &mut self.namespace;
        Ok(match msg {
            Msg::Mkdir { path } => {
                let inode = ns.mkdir(&path)?;
                self.attr(inode)
            }
            Msg::Create { path, spec } => {
                let inode = self.create(&path, spec)?;
                self.attr(inode)
            }
            Msg::Lookup { path } => {
                let inode = ns.lookup(&path)?;
                self.attr(inode)
            }
            Msg::Readdir { path } => Msg::Names(ns.readdir(&path)?),
            Msg::Rename { from, to } => {
                ns.rename(&from, &to)?;
                Msg::Ok
            }
            Msg::Unlink { path } => {
                ns.unlink(&path)?;
                Msg::Ok
            }
            Msg::SetSize { inode, size } => {
                ns.set_size(inode, size)?;
                Msg::Ok
            }
            Msg::FilesOn { target } => Msg::Files(ns.files_on(target)),
            Msg::Witness {
                inode,
                object,
                first,
                count,
                version,
                acked,
            } => {
                let blocks = self.witness.entry((inode, object)).or_default();
                let end = first.saturating_add(count);
                let newest = blocks.range(first..end).map(|(_, w)| w.1).max();
                match newest {
                    Some(newest) if newest >= version => Msg::Stale(newest),
                    _ => {
                        for block in first..end {
                            let w = blocks.entry(block).or_default();
                            w.1 = version;
                            if acked {
                                w.0 = version;
                            }
                        }
                        Msg::Ok
                    }
                }
            }
            Msg::Witnessed { inode, object } => {
                let mut list = Vec::new();
                if let Some(blocks) = self.witness.get(&(inode, object)) {
                    for (&block, w) in blocks {
                        list.resize(2 * block as usize, 0);
                        list.extend([w.0, w.1]);
                    }
                }
                Msg::Held(list)
            }
            _ => return Err(FsError::Invalid),
        })
    }
}
