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
//! it as your runtime needs, and keep the rule.

#![allow(unsafe_code)]

use std::ffi::CString;
use std::io;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

/// A path as C wants it. A zero byte inside it is
/// [`io::ErrorKind::InvalidInput`].
fn c_path(path: &Path) -> io::Result<CString> {
    CString::new(path.as_os_str().as_bytes())
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}

/// Text as C wants it.
fn c_text(text: &str) -> io::Result<CString> {
    CString::new(text).map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}

/// The pointer to an optional text, or null.
fn or_null(text: &Option<CString>) -> *const libc::c_char {
    text.as_ref().map_or(ptr::null(), |text| text.as_ptr())
}

/// A system call's answer as a `Result`: −1 means "look at `errno`".
fn check(answer: libc::c_int) -> io::Result<libc::c_int> {
    if answer == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(answer)
    }
}

/// The effective user ID of this process. `geteuid(2)`.
pub fn euid() -> u32 {
    // SAFETY: geteuid takes nothing, changes nothing and cannot fail.
    unsafe { libc::geteuid() }
}

/// The effective group ID of this process. `getegid(2)`.
pub fn egid() -> u32 {
    // SAFETY: getegid takes nothing, changes nothing and cannot fail.
    unsafe { libc::getegid() }
}

/// `fork(2)`: split this process in two. The parent gets `Some` with
/// the child's process number, the child gets `None`.
///
/// Call it only while the process has one thread. The child is a copy
/// of the calling thread alone; a lock some other thread held at that
/// moment (the allocator's, say) would stay locked in the child for
/// ever.
pub fn fork() -> io::Result<Option<i32>> {
    // SAFETY: fork takes no pointers. With a single thread, which the
    // caller guarantees, the child is a complete copy of the process and
    // may go on running ordinary Rust code.
    let pid = check(unsafe { libc::fork() })?;
    Ok((pid != 0).then_some(pid))
}

/// `unshare(2)`: move this process into new namespaces, one for each
/// `CLONE_NEW…` bit of `flags`. A new PID namespace is the exception:
/// the caller stays where it is, and its next child is PID 1 of the new
/// one.
pub fn unshare(flags: i32) -> io::Result<()> {
    // SAFETY: unshare takes a number and no pointers.
    check(unsafe { libc::unshare(flags) }).map(drop)
}

/// `mount(2)`.
pub fn mount(
    source: Option<&str>,
    target: &Path,
    fstype: Option<&str>,
    flags: u64,
    data: Option<&str>,
) -> io::Result<()> {
    let source = source.map(c_text).transpose()?;
    let target = c_path(target)?;
    let fstype = fstype.map(c_text).transpose()?;
    let data = data.map(c_text).transpose()?;
    // SAFETY: each pointer is null or points to a zero-terminated text
    // owned by a local that outlives the call. The kernel copies what it
    // needs and keeps none of the pointers.
    check(unsafe {
        libc::mount(
            or_null(&source),
            target.as_ptr(),
            or_null(&fstype),
            flags as libc::c_ulong,
            or_null(&data).cast(),
        )
    })
    .map(drop)
}

/// `umount2(2)` with `MNT_DETACH`: take the mount at `target`, and all
/// below it, out of the tree now; the kernel lets go of them when their
/// last user does.
pub fn umount_detach(target: &Path) -> io::Result<()> {
    let target = c_path(target)?;
    // SAFETY: the pointer is to a zero-terminated text that outlives the
    // call.
    check(unsafe { libc::umount2(target.as_ptr(), libc::MNT_DETACH) }).map(drop)
}

/// `pivot_root(2)`: make `new_root` the root mount of this mount
/// namespace, and put the old root at `put_old`. The C library has no
/// function for it, so it is called by number.
pub fn pivot_root(new_root: &Path, put_old: &Path) -> io::Result<()> {
    let new_root = c_path(new_root)?;
    let put_old = c_path(put_old)?;
    // SAFETY: pivot_root takes two pointers to zero-terminated texts;
    // both outlive the call.
    let answer =
        unsafe { libc::syscall(libc::SYS_pivot_root, new_root.as_ptr(), put_old.as_ptr()) };
    if answer == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `sethostname(2)`: name the UTS namespace this process is in.
pub fn sethostname(name: &str) -> io::Result<()> {
    // SAFETY: the pointer and the length describe the bytes of `name`,
    // which outlive the call. No zero byte is needed: the length is
    // given.
    check(unsafe { libc::sethostname(name.as_ptr().cast(), name.len()) }).map(drop)
}

/// `prctl(2)` with `PR_SET_CHILD_SUBREAPER`: from now on a descendant
/// of this process that loses its parent becomes this process's child,
/// as it would become the child of PID 1.
pub fn set_child_subreaper() -> io::Result<()> {
    let (on, unused): (libc::c_ulong, libc::c_ulong) = (1, 0);
    // SAFETY: this option of prctl takes numbers only.
    check(unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, on, unused, unused, unused) })
        .map(drop)
}

/// A set holding exactly `signals`.
fn signal_set(signals: &[i32]) -> io::Result<libc::sigset_t> {
    let mut set = MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: sigemptyset initialises the whole set it is pointed at, so
    // it may be read afterwards; sigaddset then changes that initialised
    // set. Both pointers are to the local `set`.
    unsafe {
        check(libc::sigemptyset(set.as_mut_ptr()))?;
        for &signal in signals {
            check(libc::sigaddset(set.as_mut_ptr(), signal))?;
        }
        Ok(set.assume_init())
    }
}

/// `sigprocmask(2)` with `SIG_BLOCK`: hold `signals` back. A blocked
/// signal that arrives stays pending until it is unblocked or taken
/// with [`wait_signal`]. Children inherit the mask, and it survives an
/// `exec`.
pub fn block_signals(signals: &[i32]) -> io::Result<()> {
    let set = signal_set(signals)?;
    // SAFETY: the first pointer is to an initialised set that outlives
    // the call; a null third argument asks for no old mask back.
    check(unsafe { libc::sigprocmask(libc::SIG_BLOCK, &set, ptr::null_mut()) }).map(drop)
}

/// `sigprocmask(2)` with `SIG_UNBLOCK`: the opposite of
/// [`block_signals`].
pub fn unblock_signals(signals: &[i32]) -> io::Result<()> {
    let set = signal_set(signals)?;
    // SAFETY: as in `block_signals`.
    check(unsafe { libc::sigprocmask(libc::SIG_UNBLOCK, &set, ptr::null_mut()) }).map(drop)
}

/// `sigwait(3)`: sleep until one of `signals` is pending, take it, and
/// answer its number. The signals must be blocked, or the wait and the
/// signal's ordinary effect race each other.
pub fn wait_signal(signals: &[i32]) -> io::Result<i32> {
    let set = signal_set(signals)?;
    let mut signal: libc::c_int = 0;
    // SAFETY: both pointers are to initialised locals that outlive the
    // call.
    let error = unsafe { libc::sigwait(&set, &mut signal) };
    // sigwait answers with the error number itself, not through errno.
    if error == 0 {
        Ok(signal)
    } else {
        Err(io::Error::from_raw_os_error(error))
    }
}

/// `waitpid(2)` for any child, without waiting: if a child has ended,
/// take its status away from the kernel (which is what removes the
/// zombie) and answer its process number and its raw status. `None` if
/// no child has ended, or there is no child at all.
pub fn reap_any() -> io::Result<Option<(i32, i32)>> {
    let mut status: libc::c_int = 0;
    // SAFETY: the pointer is to an initialised local that outlives the
    // call.
    let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
    match pid {
        0 => Ok(None),
        -1 => {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::ECHILD) {
                Ok(None)
            } else {
                Err(error)
            }
        }
        pid => Ok(Some((pid, status))),
    }
}

/// `kill(2)`: send `signal` to the process `pid`.
pub fn kill(pid: i32, signal: i32) -> io::Result<()> {
    // SAFETY: kill takes two numbers and no pointers.
    check(unsafe { libc::kill(pid, signal) }).map(drop)
}

/// `_exit(2)`: end this process now with the status `code`, running
/// nothing on the way out. It is how a forked child should end: the
/// ordinary exit would flush buffers and run handlers that belong to
/// the parent it was copied from.
pub fn exit_now(code: i32) -> ! {
    // SAFETY: _exit takes a number and does not return.
    unsafe { libc::_exit(code) }
}
