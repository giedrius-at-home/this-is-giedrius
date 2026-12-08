//! The system calls the standard library does not offer, each behind a
//! thin safe function. This is the only module with `unsafe` in it.
//!
//! # The rule
//!
//! Every function here does one system call (or one small fixed group,
//! for the signal sets), turns its arguments into what C expects, and
//! turns a failure into an [`io::Error`] made from `errno`. Nothing else
//! happens here: no decision, no retry, no second meaning. Then each
//! `unsafe` block can be checked by reading it beside the call's manual
//! page, and its comment says why it is sound:
//!
//! - every pointer handed to the kernel points to memory that lives
//!   through the call (a `CString` or a local variable), and text is
//!   terminated by a zero byte, which `CString` guarantees;
//! - no call hands the kernel memory to keep.
//!
//! One function has a condition the compiler cannot check: [`fork`]
//! must only be called while the process has a single thread. `box`
//! never starts a thread, which is why the runtime is tested through
//! its executable and not inside the threads of a test.
//!
//! The tests never call this module. Its shape is a suggestion: change
//! it as your runtime needs, and keep the rule. Write a comment that
//! starts `// SAFETY:` over every `unsafe` block, and make it say why
//! that block keeps the rule, not what the call does.
//!
//! The `libc` crate has every call here as a function of the same name,
//! except `pivot_root`, which goes through `libc::syscall` with the
//! number `libc::SYS_pivot_root`.

#![allow(unsafe_code)]

use std::io;
use std::path::Path;

/// The effective user ID of this process. `geteuid(2)`.
pub fn euid() -> u32 {
    todo!("milestone 7: geteuid(2)")
}

/// The effective group ID of this process. `getegid(2)`.
pub fn egid() -> u32 {
    todo!("milestone 7: getegid(2)")
}

/// `fork(2)`: split this process in two. The parent gets `Some` with
/// the child's process number, the child gets `None`.
///
/// Call it only while the process has one thread. The child is a copy
/// of the calling thread alone; a lock some other thread held at that
/// moment (the allocator's, say) would stay locked in the child for
/// ever.
pub fn fork() -> io::Result<Option<i32>> {
    todo!("milestone 6: fork(2)")
}

/// `unshare(2)`: move this process into new namespaces, one for each
/// `CLONE_NEW…` bit of `flags`. A new PID namespace is the exception:
/// the caller stays where it is, and its next child is PID 1 of the new
/// one.
pub fn unshare(flags: i32) -> io::Result<()> {
    todo!("milestone 7: unshare(2)")
}

/// `mount(2)`.
pub fn mount(
    source: Option<&str>,
    target: &Path,
    fstype: Option<&str>,
    flags: u64,
    data: Option<&str>,
) -> io::Result<()> {
    todo!("milestone 7: mount(2)")
}

/// `umount2(2)` with `MNT_DETACH`: take the mount at `target`, and all
/// below it, out of the tree now; the kernel lets go of them when their
/// last user does.
pub fn umount_detach(target: &Path) -> io::Result<()> {
    todo!("milestone 8: umount2(2) with MNT_DETACH")
}

/// `pivot_root(2)`: make `new_root` the root mount of this mount
/// namespace, and put the old root at `put_old`. The C library has no
/// function for it, so it is called by number.
pub fn pivot_root(new_root: &Path, put_old: &Path) -> io::Result<()> {
    todo!("milestone 8: pivot_root(2), by its number")
}

/// `sethostname(2)`: name the UTS namespace this process is in.
pub fn sethostname(name: &str) -> io::Result<()> {
    todo!("milestone 7: sethostname(2)")
}

/// `prctl(2)` with `PR_SET_CHILD_SUBREAPER`: from now on a descendant
/// of this process that loses its parent becomes this process's child,
/// as it would become the child of PID 1.
pub fn set_child_subreaper() -> io::Result<()> {
    todo!("milestone 6: prctl(2) with PR_SET_CHILD_SUBREAPER")
}

/// `sigprocmask(2)` with `SIG_BLOCK`: hold `signals` back. A blocked
/// signal that arrives stays pending until it is unblocked or taken
/// with [`wait_signal`]. Children inherit the mask, and it survives an
/// `exec`.
pub fn block_signals(signals: &[i32]) -> io::Result<()> {
    todo!("milestone 6: sigprocmask(2) with SIG_BLOCK")
}

/// `sigprocmask(2)` with `SIG_UNBLOCK`: the opposite of
/// [`block_signals`].
pub fn unblock_signals(signals: &[i32]) -> io::Result<()> {
    todo!("milestone 6: sigprocmask(2) with SIG_UNBLOCK")
}

/// `sigwait(3)`: sleep until one of `signals` is pending, take it, and
/// answer its number. The signals must be blocked, or the wait and the
/// signal's ordinary effect race each other.
pub fn wait_signal(signals: &[i32]) -> io::Result<i32> {
    todo!("milestone 6: sigwait(3)")
}

/// `waitpid(2)` for any child, without waiting: if a child has ended,
/// take its status away from the kernel (which is what removes the
/// zombie) and answer its process number and its raw status. `None` if
/// no child has ended, or there is no child at all.
pub fn reap_any() -> io::Result<Option<(i32, i32)>> {
    todo!("milestone 6: waitpid(2) with WNOHANG")
}

/// `kill(2)`: send `signal` to the process `pid`.
pub fn kill(pid: i32, signal: i32) -> io::Result<()> {
    todo!("milestone 6: kill(2)")
}

/// `_exit(2)`: end this process now with the status `code`, running
/// nothing on the way out. It is how a forked child should end: the
/// ordinary exit would flush buffers and run handlers that belong to
/// the parent it was copied from.
pub fn exit_now(code: i32) -> ! {
    todo!("milestone 6: _exit(2)")
}
