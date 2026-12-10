//! Milestone 4: layers unpacked into a root filesystem.
//!
//! An image is a list of layers, the lowest first. Each is an archive of
//! what it adds and changes, and it says what it *removes* with
//! **whiteouts**, as the OCI image specification lays down (its page
//! *Image Layer Filesystem Changeset*):
//!
//! - a member named `.wh.NAME` in a directory removes `NAME` from that
//!   directory, whether it is a file, a link or a whole directory;
//! - a member named `.wh..wh..opq` in a directory removes everything in
//!   that directory.
//!
//! A whiteout only ever removes what the layers *below* put there. What
//! its own layer adds stays, wherever in the archive the whiteout sits.
//! The whiteout itself never appears in the result.
//!
//! An archive comes from somewhere else, so it is not trusted: no member
//! may write or remove anything outside the root it is unpacked into.

use std::fmt;
use std::io;
use std::path::Path;

use crate::tar::{Entry, TarError};

/// What a whiteout's name starts with.
pub const WHITEOUT_PREFIX: &str = ".wh.";
/// The name of the whiteout that empties its directory.
pub const OPAQUE_WHITEOUT: &str = ".wh..wh..opq";

/// Why a layer could not be applied.
#[derive(Debug)]
pub enum LayerError {
    /// The archive itself is broken.
    Tar(TarError),
    /// A member that would reach outside the root: an absolute path, a
    /// `..`, a path that passes through a symbolic link, or a whiteout
    /// that names nothing. Holds the member's path as stored.
    UnsafePath(String),
    /// A member of a kind this reader does not create (a device, a FIFO,
    /// an extended header). Holds the member's path as stored.
    Unsupported(String),
    /// The file system refused.
    Io(io::Error),
}

impl fmt::Display for LayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!("milestone 4: one line for each kind of error")
    }
}

impl std::error::Error for LayerError {}

impl From<io::Error> for LayerError {
    fn from(error: io::Error) -> Self {
        LayerError::Io(error)
    }
}

impl From<TarError> for LayerError {
    fn from(error: TarError) -> Self {
        LayerError::Tar(error)
    }
}

/// A member's path made relative and plain, or `None` if it is unsafe.
///
/// Empty components and `.` components are dropped, so `./etc//passwd`
/// and `etc/passwd/` both become `etc/passwd`, and `./` and `.` become
/// the empty text, which stands for the root itself. A path that starts
/// with `/` or has a `..` component is `None`.
pub fn clean_path(path: &str) -> Option<String> {
    todo!("milestone 4: clean a member's path")
}

/// What a member of a layer is, from its path alone. The paths inside
/// are clean ones (see [`clean_path`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Member {
    /// The root directory itself: `./` or `.`.
    Root,
    /// Something to create at this path.
    Plain(String),
    /// A whiteout: remove this path.
    Remove(String),
    /// An opaque whiteout: remove everything in this directory (`""` is
    /// the root).
    Opaque(String),
}

/// Sort a member out by its path as stored, or `None` if it is unsafe.
///
/// The path is cleaned first. Then only its last component decides:
/// `a/.wh.b` is `Remove("a/b")`, `a/.wh..wh..opq` is `Opaque("a")`, and
/// anything else is `Plain`, even below a directory whose own name
/// starts with `.wh.`. A last component that is exactly `.wh.` names
/// nothing to remove and is refused with `None`, as is a path
/// [`clean_path`] refuses.
pub fn classify(path: &str) -> Option<Member> {
    todo!("milestone 4: sort a member out by its path")
}

/// Apply one layer's members to the directory `root`, which exists.
///
/// First every whiteout among the members takes effect, on what is in
/// `root` from the layers before. Then the other members are created, in
/// their order:
///
/// - a **directory**: if a directory is there already it is kept with
///   what is in it; anything else there is removed first. Its mode is
///   set once every member of the layer has been created, so that a
///   directory without write permission can still be filled;
/// - a **file**: whatever is at its path is removed first, a directory
///   with all it holds. The file gets the member's data and exactly its
///   mode, whatever the process's umask is;
/// - a **symbolic link**: whatever is there is removed, and the link is
///   made with the target as stored. The target is not checked: it is
///   only followed later, inside the container;
/// - a **hard link**: its link name is cleaned like a path, and the new
///   name is linked to that file under `root`;
/// - the root itself (a clean path that is empty) is skipped.
///
/// Missing directories above a member are made. Owners and times are
/// not applied.
///
/// Refused, with nothing written outside `root`:
///
/// - a path that [`classify`] refuses, and a hard link whose name
///   [`clean_path`] refuses or cleans to nothing:
///   [`LayerError::UnsafePath`];
/// - a member, a whiteout's target or a hard link's target that lies
///   beyond a symbolic link (one of the directories on the way to it is
///   a link): [`LayerError::UnsafePath`]. The last component may be a
///   link: it is replaced or removed, never followed;
/// - a [`Kind::Other`](crate::tar::Kind::Other):
///   [`LayerError::Unsupported`].
pub fn apply_layer(root: &Path, entries: &[Entry]) -> Result<(), LayerError> {
    todo!("milestone 4: apply one layer")
}

/// Unpack an image: read each archive of `layers` and apply it to
/// `root`, the lowest layer first. `root` and the directories above it
/// are made if they are not there.
pub fn unpack(root: &Path, layers: &[Vec<u8>]) -> Result<(), LayerError> {
    todo!("milestone 4: unpack the layers of an image")
}
