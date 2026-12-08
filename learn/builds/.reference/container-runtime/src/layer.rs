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
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::tar::{Entry, Kind, TarError, read_archive};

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
        match self {
            LayerError::Tar(error) => write!(f, "the archive is broken: {error:?}"),
            LayerError::UnsafePath(path) => write!(f, "{path:?} would reach outside the root"),
            LayerError::Unsupported(path) => write!(f, "{path:?} is of a kind box cannot create"),
            LayerError::Io(error) => write!(f, "{error}"),
        }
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
    if path.starts_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            plain => parts.push(plain),
        }
    }
    Some(parts.join("/"))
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
    let clean = clean_path(path)?;
    if clean.is_empty() {
        return Some(Member::Root);
    }
    let (dir, name) = match clean.rsplit_once('/') {
        Some((dir, name)) => (dir, name),
        None => ("", clean.as_str()),
    };
    if name == OPAQUE_WHITEOUT {
        return Some(Member::Opaque(dir.to_owned()));
    }
    match name.strip_prefix(WHITEOUT_PREFIX) {
        None => Some(Member::Plain(clean)),
        Some("") => None,
        Some(hidden) if dir.is_empty() => Some(Member::Remove(hidden.to_owned())),
        Some(hidden) => Some(Member::Remove(format!("{dir}/{hidden}"))),
    }
}

/// Where the clean path `clean` lies under `root`, after checking that
/// no directory on the way to it is a symbolic link. `stored` is the
/// member's path for the error.
///
/// A link on the way could lead anywhere, and following it would let an
/// archive write outside the root. A real runtime resolves such a link
/// inside the root instead; refusing is the simple safe rule.
fn place(root: &Path, clean: &str, stored: &str) -> Result<PathBuf, LayerError> {
    let mut path = root.to_path_buf();
    let mut parts = clean.split('/').filter(|part| !part.is_empty()).peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        if parts.peek().is_none() {
            break;
        }
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(LayerError::UnsafePath(stored.to_owned()));
            }
            _ => {}
        }
    }
    Ok(path)
}

/// Remove whatever is at `path`, without following a link: a directory
/// with all that is in it, anything else by itself. Nothing there is
/// fine.
fn remove(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Make the directories above `path`.
fn make_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(parent) => fs::create_dir_all(parent),
        None => Ok(()),
    }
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
/// - a [`Kind::Other`]: [`LayerError::Unsupported`].
pub fn apply_layer(root: &Path, entries: &[Entry]) -> Result<(), LayerError> {
    let unsafe_path = |entry: &Entry| LayerError::UnsafePath(entry.path.clone());

    // Sort the members out before touching anything.
    let mut whiteouts = Vec::new();
    let mut members = Vec::new();
    for entry in entries {
        match classify(&entry.path).ok_or_else(|| unsafe_path(entry))? {
            Member::Root => {}
            Member::Plain(clean) => members.push((clean, entry)),
            whiteout => whiteouts.push((whiteout, entry)),
        }
    }

    for (whiteout, entry) in whiteouts {
        match whiteout {
            Member::Remove(target) => remove(&place(root, &target, &entry.path)?)?,
            Member::Opaque(dir) => {
                // The directory itself must not be reached through a
                // link either, so place a name inside it.
                let inside = place(root, &format!("{dir}/x"), &entry.path)?;
                let dir = inside.parent().unwrap_or(root);
                let is_dir = fs::symlink_metadata(dir).is_ok_and(|meta| meta.is_dir());
                if is_dir {
                    for child in fs::read_dir(dir)? {
                        remove(&child?.path())?;
                    }
                }
            }
            Member::Root | Member::Plain(_) => {}
        }
    }

    let mut directory_modes = Vec::new();
    for (clean, entry) in members {
        let path = place(root, &clean, &entry.path)?;
        match entry.kind {
            Kind::Directory => {
                let is_dir = fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_dir());
                if !is_dir {
                    remove(&path)?;
                    fs::create_dir_all(&path)?;
                }
                directory_modes.push((path, entry.mode));
            }
            Kind::File => {
                remove(&path)?;
                make_parent(&path)?;
                // `create_new` refuses to open anything that is already
                // there, a link included.
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)?;
                file.write_all(&entry.data)?;
                fs::set_permissions(&path, fs::Permissions::from_mode(entry.mode & 0o7777))?;
            }
            Kind::SymLink => {
                remove(&path)?;
                make_parent(&path)?;
                std::os::unix::fs::symlink(&entry.link, &path)?;
            }
            Kind::HardLink => {
                let target = clean_path(&entry.link)
                    .filter(|target| !target.is_empty())
                    .ok_or_else(|| unsafe_path(entry))?;
                let target = place(root, &target, &entry.path)?;
                remove(&path)?;
                make_parent(&path)?;
                fs::hard_link(target, &path)?;
            }
            Kind::Other(_) => return Err(LayerError::Unsupported(entry.path.clone())),
        }
    }
    // Deepest first is not needed: changing a directory's mode needs
    // only that it is ours.
    for (path, mode) in directory_modes {
        fs::set_permissions(&path, fs::Permissions::from_mode(mode & 0o7777))?;
    }
    Ok(())
}

/// Unpack an image: read each archive of `layers` and apply it to
/// `root`, the lowest layer first. `root` and the directories above it
/// are made if they are not there.
pub fn unpack(root: &Path, layers: &[Vec<u8>]) -> Result<(), LayerError> {
    fs::create_dir_all(root)?;
    for layer in layers {
        apply_layer(root, &read_archive(layer)?)?;
    }
    Ok(())
}
