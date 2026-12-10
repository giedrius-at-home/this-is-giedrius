//! Milestone 5: the plan of mounts.
//!
//! What a container sees as its files is decided by a short list of
//! `mount(2)` calls, made in the container's own mount namespace before
//! its command starts. This module works that list out from the
//! [`Spec`] and touches nothing: the plan is a value, so it can be
//! tested to the last flag on a machine where mounting is not allowed.
//! Milestone 8 carries it out.
//!
//! The manual pages to read beside it are `mount(2)`,
//! `mount_namespaces(7)` (for what "private" means) and `pivot_root(2)`.

use std::path::{Path, PathBuf};

use crate::spec::Spec;

// The flags of mount(2) that the plan uses, as <sys/mount.h> has them.
/// Mount read-only.
pub const MS_RDONLY: u64 = 1;
/// Ignore set-user-ID bits on this mount.
pub const MS_NOSUID: u64 = 2;
/// Do not allow device files on this mount to be opened.
pub const MS_NODEV: u64 = 4;
/// Do not allow programs on this mount to be executed.
pub const MS_NOEXEC: u64 = 8;
/// Change the flags of an existing mount.
pub const MS_REMOUNT: u64 = 32;
/// Make a directory tree visible at a second place.
pub const MS_BIND: u64 = 4096;
/// Apply to the mounts below as well.
pub const MS_REC: u64 = 16384;
/// Stop mount and unmount events passing between this mount and others.
pub const MS_PRIVATE: u64 = 1 << 18;
/// Update access times on every read.
pub const MS_STRICTATIME: u64 = 1 << 24;

/// The device files a container gets, by their names in `/dev`.
pub const DEVICES: [&str; 6] = ["null", "zero", "full", "random", "urandom", "tty"];

/// The symbolic links made in the container's `/dev`: the name, and what
/// it points to.
pub const DEV_SYMLINKS: [(&str, &str); 4] = [
    ("fd", "/proc/self/fd"),
    ("stdin", "/proc/self/fd/0"),
    ("stdout", "/proc/self/fd/1"),
    ("stderr", "/proc/self/fd/2"),
];

/// What must exist at a mount's target before the mount is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Make {
    /// The target is there already.
    Nothing,
    /// A directory, made with the directories above it if it is missing.
    Dir,
    /// A file, made empty if it is missing: a single file is bound onto
    /// a file.
    File,
}

/// One call of `mount(2)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    /// What is mounted: a path for a bind, a name for a file system that
    /// has no device (`proc`, `tmpfs`, `overlay`), `None` where the call
    /// only changes an existing mount.
    pub source: Option<String>,
    /// Where, as a path on the host: the mounts are made before the
    /// container's root is entered.
    pub target: PathBuf,
    /// The type of file system; `None` for a bind and for a change to an
    /// existing mount.
    pub fstype: Option<String>,
    /// The `MS_` flags, or-ed together.
    pub flags: u64,
    /// The options the file system itself reads.
    pub data: Option<String>,
    pub make: Make,
}

/// Everything to do to the file system for one container, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Directories to make before the first mount.
    pub dirs: Vec<PathBuf>,
    pub mounts: Vec<Mount>,
    /// Symbolic links to make after the last mount: where the link is
    /// (a path on the host), and what it points to.
    pub symlinks: Vec<(PathBuf, PathBuf)>,
    /// The directory that becomes `/`. `None` when the container keeps
    /// the host's root.
    pub new_root: Option<PathBuf>,
}

/// Why no plan could be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// A path on the host that is not absolute. Holds the path.
    NotAbsolute(PathBuf),
    /// A path that cannot be written into an overlay's options, because
    /// it has a `,` or a `:` in it. Holds the path.
    BadOverlayPath(PathBuf),
    /// A bind's target that is not absolute, or has a `..` in it. Holds
    /// the target.
    BadTarget(PathBuf),
    /// An overlay with no lower directory.
    NoLower,
}

/// The options of an overlay mount.
///
/// `lower` lists the read-only directories with the **lowest first**,
/// the order in which layers are stacked. The kernel wants the opposite:
/// in `lowerdir=` the first directory is the top one. So for the layers
/// `/l/1`, `/l/2`, `/l/3`, the upper directory `/s/upper` and the work
/// directory `/s/work` the answer is
///
/// ```text
/// lowerdir=/l/3:/l/2:/l/1,upperdir=/s/upper,workdir=/s/work
/// ```
///
/// A comma separates options and a colon separates lower directories,
/// so a path with either in it is [`PlanError::BadOverlayPath`]. Every
/// path must be absolute ([`PlanError::NotAbsolute`]). The first path
/// at fault is reported, looking at `lower` in its order, then `upper`,
/// then `work`. No lower directory is [`PlanError::NoLower`].
pub fn overlay_options(lower: &[PathBuf], upper: &Path, work: &Path) -> Result<String, PlanError> {
    todo!("milestone 5: the options of an overlay mount")
}

/// The plan for `spec`.
///
/// **Without a root filesystem** the container keeps the host's files.
/// Two mounts, no directories, no links, no new root:
///
/// 1. Everything private: target `/`, no source, no type, flags
///    `MS_REC | MS_PRIVATE`. On most machines `/` is a *shared* mount,
///    and a new mount namespace starts as a copy that still passes its
///    mounts back to the host. This call cuts that, and it is first so
///    that nothing after it can leak out.
/// 2. A `proc` of the container's own, over the host's: source `proc`,
///    target `/proc`, type `proc`, flags
///    `MS_NOSUID | MS_NODEV | MS_NOEXEC`. A `/proc` shows the processes
///    of the PID namespace of whoever mounted it.
///
/// Neither has anything to make.
///
/// **With a root filesystem** `R` (it must be absolute:
/// [`PlanError::NotAbsolute`]), the mounts are, in order:
///
/// 1. Everything private, as above.
/// 2. The root.
///    - No overlay: `R` bound onto itself. Source `R`, target `R`, no
///      type, flags `MS_BIND | MS_REC`. `pivot_root(2)` only accepts a
///      mount point as the new root, and this makes `R` one. The new
///      root is `R`.
///    - With the overlay directory `S` (absolute as well): source
///      `overlay`, target `S/merged`, type `overlay`, no flags, and the
///      data [`overlay_options`] gives for the one lower directory `R`,
///      the upper directory `S/upper` and the work directory `S/work`.
///      The plan's `dirs` are `S/upper`, `S/work` and `S/merged`, in
///      that order. The new root is `S/merged`.
///
///    With `N` for the new root:
/// 3. `proc` on `N/proc`, with the type and flags of the `proc` above.
///    Make: a directory.
/// 4. A small file system in memory for `/dev`: source `tmpfs`, target
///    `N/dev`, type `tmpfs`, flags `MS_NOSUID | MS_STRICTATIME`, data
///    `mode=755,size=65536k`. Make: a directory.
/// 5. Each of [`DEVICES`], in their order, bound from the host: source
///    `/dev/NAME`, target `N/dev/NAME`, no type, flags `MS_BIND`. Make:
///    a file.
/// 6. Shared memory: source `tmpfs`, target `N/dev/shm`, type `tmpfs`,
///    flags `MS_NOSUID | MS_NODEV | MS_NOEXEC`, data
///    `mode=1777,size=65536k`. Make: a directory.
/// 7. Each bind of the spec, in its order: source the host's directory
///    (absolute, or [`PlanError::NotAbsolute`]), target the bind's
///    target below `N`, no type, flags `MS_BIND | MS_REC`. Make: a
///    directory. The bind's target must be absolute and have no `..`
///    in it: otherwise [`PlanError::BadTarget`].
///
///    A read-only bind is followed at once by a second mount that
///    changes the first: no source, the same target, no type, flags
///    `MS_BIND | MS_REMOUNT | MS_RDONLY`, nothing to make. The kernel
///    ignores `MS_RDONLY` on the call that makes a bind, so one call
///    cannot do it. The second call changes that one mount only: a
///    file system mounted below the source stays writable (see
///    "Going further" in the README).
///
/// Where nothing else is said the data is `None` and there is nothing
/// to make. The plan's `symlinks` are [`DEV_SYMLINKS`], each link at
/// `N/dev/NAME`. Without an overlay `dirs` is empty.
pub fn plan(spec: &Spec) -> Result<Plan, PlanError> {
    todo!("milestone 5: the plan of mounts")
}
