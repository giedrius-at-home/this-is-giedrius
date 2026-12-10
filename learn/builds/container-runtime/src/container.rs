//! Milestones 7 and 8: the namespaces, the root filesystem, and the
//! whole of `box run`.
//!
//! # The sequence
//!
//! Two processes do the work. The **runtime** is the `box` you started;
//! it stays on the host's side and waits. The **container** is its
//! child, which is PID 1 of the new PID namespace and ends by becoming
//! the command.
//!
//! The runtime, in this order:
//!
//! 1. Resolves the root filesystem, the overlay's directory (made first
//!    if it is missing) and the source of every bind to absolute paths
//!    with no link in them (`std::fs::canonicalize`), and makes the plan
//!    of mounts. A mistake found here costs nothing yet.
//! 2. If the spec has limits: hands the controllers down in the cgroup
//!    parent, makes the cgroup `box-PID` there (PID is the runtime's
//!    own process number) and writes the limits.
//! 3. Notes its user and group IDs, then blocks the signals an init
//!    watches (`init::WATCHED`), so that none is lost from here on.
//! 4. `unshare(2)` with [`runtime_flags`]: a new PID namespace, and
//!    with `--userns` a new user namespace that owns it. A PID
//!    namespace is made by the parent because the caller of `unshare`
//!    stays in the one it was in: only the children it has from now on
//!    are in the new one.
//! 5. With a user namespace: writes `deny` to `/proc/self/setgroups`,
//!    then [`id_map`] of 0, its old user ID and 1 to
//!    `/proc/self/uid_map`, and the same with its old group ID to
//!    `/proc/self/gid_map`. It is root from here on, inside only.
//! 6. Makes a pipe (`std::io::pipe`) and forks. The child is PID 1.
//! 7. Puts the child in the cgroup, writes one byte to the pipe and
//!    closes it. Only then may the child go on: nothing of the
//!    container runs outside its limits.
//! 8. Looks after the child as an init looks after its command
//!    (`init::supervise`): signals sent to the runtime reach the
//!    container, and the child's exit code is the runtime's answer.
//! 9. Reads `memory.events` and, if the kernel killed for memory, says
//!    so on the standard error in a line that starts
//!    `box: out of memory`. Then removes the cgroup. `rmdir` can answer
//!    "busy" for a moment after the last process was collected, so it
//!    is tried again for up to a second.
//!
//! The container, in this order:
//!
//! 1. Reads the byte from the pipe. If the pipe closes without one, the
//!    runtime has failed, and the container exits.
//! 2. `unshare(2)` with [`container_flags`]: mount, UTS, IPC and network
//!    namespaces of its own.
//! 3. Carries out the plan: makes its directories, then each mount
//!    (making the target first where the plan says so), then its links.
//!    The first mount of every plan makes all mounts private, and it
//!    must be first: before it, a mount made here would show up on the
//!    host.
//! 4. If there is a new root, enters it: changes directory to it,
//!    `pivot_root(".", ".")`, unmounts the old root with `MNT_DETACH`
//!    (it is now mounted over `.`), and changes directory to `/`. See
//!    the notes of `pivot_root(2)` for why this works without a
//!    directory to put the old root in.
//! 5. Sets the hostname.
//! 6. With `--init`: stays PID 1 and runs the command as its child
//!    (`init::run_command`). Without: becomes the command
//!    (`init::exec_command`). Either way the command gets
//!    [`environment`] and starts with no signal blocked.
//!
//! A step that fails in the container is printed as `box: REASON` and
//! the container exits with 125; a failure in the runtime is the error
//! of [`run`]. Either way the reason starts with the step it came from:
//! a refused `unshare` reads
//! `unshare: Operation not permitted (os error 1)`, a root filesystem
//! that is not there `--rootfs: No such file or directory (os error 2)`,
//! and whatever goes wrong with the cgroup starts with `the cgroup: `.
//!
//! Milestone 7 is this sequence for a spec with no root filesystem and
//! no limits: its plan has two mounts and no new root. Milestone 8 is
//! the rest. Written as it stands here, the sequence serves both.
//!
//! # Who makes which namespace
//!
//! The split between the two processes is not a matter of taste.
//!
//! - The **PID** namespace must be made by the runtime, before the
//!   fork: see step 4.
//! - The **user** namespace must be made before the PID namespace, or
//!   in the same call. The kernel lets a process mount a `proc` only if
//!   it has root's powers in the user namespace that owns its PID
//!   namespace.
//! - The **mount** namespace must be made by the container, after the
//!   fork. `pivot_root(2)` moves the root directory of *every* process
//!   in the mount namespace whose root is the old one. A runtime in
//!   there would find itself inside the container's root filesystem,
//!   with no `/sys/fs/cgroup` left to clean up in.
//! - The UTS, IPC and network namespaces could be made by either. They
//!   are the container's business, so the container makes them.
//!
//! # What this is not
//!
//! A boundary to keep an attacker in. A real runtime also drops
//! capabilities, filters system calls with seccomp, sets
//! `no_new_privs`, hides parts of `/proc` and `/sys`, and usually maps
//! root to an unprivileged user. Run nothing in this that you would not
//! run as root on the machine.

use std::io;

use crate::spec::Spec;

/// The `CLONE_NEW…` flags of the runtime's `unshare`, before the fork:
/// a PID namespace, and with `userns` a user namespace as well.
pub fn runtime_flags(userns: bool) -> i32 {
    todo!("milestone 7: the namespaces the runtime makes")
}

/// The `CLONE_NEW…` flags of the container's own `unshare`: mount, UTS,
/// IPC and network namespaces.
pub fn container_flags() -> i32 {
    todo!("milestone 7: the namespaces the container makes")
}

/// One line of a `uid_map` or `gid_map` file: the first ID inside the
/// namespace, the first ID outside it, and how many IDs the range
/// covers, in decimal with one space between, ended by a line feed.
/// `id_map(0, 1000, 1)` maps root inside to user 1000 outside.
pub fn id_map(inside: u32, outside: u32, count: u32) -> String {
    todo!("milestone 7: one line of an ID map")
}

/// The environment of the command, in this order:
///
/// - `PATH` = `/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin`
/// - `HOME` = `/root`
/// - `HOSTNAME` = the container's hostname
/// - `TERM` = `term`, only if there is one (the runtime passes its own
///   on, so that a shell in the container knows the terminal).
///
/// Nothing else of the host's environment gets in.
pub fn environment(hostname: &str, term: Option<&str>) -> Vec<(String, String)> {
    todo!("milestone 7: the environment of the command")
}

/// Run a container as `spec` says, wait for it, and answer its exit
/// code. The module's documentation gives the sequence.
pub fn run(spec: &Spec) -> io::Result<i32> {
    todo!("milestone 7, then 8: run a container")
}
