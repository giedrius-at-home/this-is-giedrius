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
//!
//! Any failure is `Error` with the namespace's [`FsError`]; any other
//! message (a storage request, a reply) is `Error(Invalid)`. A `Create`
//! chooses the layout with [`Layout::choose`] from the cursor and moves
//! the cursor on by the layout's width, only if the file is created.

use crate::layout::Layout;
use crate::namespace::Namespace;
use crate::wire::{FsError, Msg};

/// The metadata server.
#[derive(Clone, Debug)]
pub struct Mds {
    // Your fields: the namespace, the number of targets and the
    // round-robin cursor.
}

impl Mds {
    /// A metadata server for a cluster of `targets` targets, with an empty
    /// namespace and the cursor at target 0.
    pub fn new(targets: u16) -> Mds {
        todo!()
    }

    pub fn namespace(&self) -> &Namespace {
        todo!()
    }

    /// The reply to one request.
    pub fn handle(&mut self, msg: Msg) -> Msg {
        todo!()
    }
}
