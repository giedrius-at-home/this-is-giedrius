//! Milestone 6: the duties of an init.
//!
//! The first process of a PID namespace is its **init**, PID 1, and the
//! kernel treats it differently from every other process:
//!
//! - a process whose parent has died becomes the child of PID 1. When
//!   such an orphan ends, it stays in the process table as a zombie
//!   until PID 1 collects its status. A command that was never written
//!   to be an init does not do that, and the table fills up;
//! - a signal whose action PID 1 has left at the default is not
//!   delivered to it. `SIGTERM` does nothing to a PID 1 that has not
//!   asked for it, which is why a container's stop so often ends in the
//!   ten-second wait and a `SIGKILL`;
//! - when PID 1 ends, the kernel kills everything else in the
//!   namespace.
//!
//! So a runtime offers a small init of its own (Docker's `--init` runs
//! one called `tini`). It starts the command as its child and then does
//! three things until that child ends: it **collects every child** that
//! ends, it **passes signals on** to the command, and at the end it
//! **exits as the command did**.
//!
//! The same duties can be tried without any namespace: a process that
//! calls `prctl(PR_SET_CHILD_SUBREAPER)` adopts the orphans among its
//! descendants as PID 1 would. That is `box init -- COMMAND`, and it is
//! how this milestone is tested without root.
//!
//! The manual pages: `wait(2)`, `signal(7)`, `sigprocmask(2)`,
//! `sigwait(3)`, `prctl(2)` and `pid_namespaces(7)`.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

use crate::spec::{EXIT_NOT_EXECUTABLE, EXIT_NOT_FOUND};
use crate::sys;

/// The signals an init passes on to its command.
pub const FORWARDED: [i32; 6] = [
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGUSR1,
    libc::SIGUSR2,
];

/// The signals an init holds back and waits for: [`FORWARDED`], and
/// `SIGCHLD`, which the kernel sends when a child ends.
pub const WATCHED: [i32; 7] = [
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGUSR1,
    libc::SIGUSR2,
    libc::SIGCHLD,
];

/// What the status word of `wait(2)` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitStatus {
    /// The process ended by itself with this exit status, 0 to 255.
    Exited(i32),
    /// A signal killed it.
    Signaled { signal: i32, core_dumped: bool },
    /// A signal stopped it; it is still there.
    Stopped(i32),
    /// It was stopped and runs again.
    Continued,
}

/// Take a raw status word apart.
///
/// On Linux the word is laid out like this:
///
/// - the low 7 bits are 0: the process exited, and bits 8 to 15 are its
///   exit status;
/// - the low 7 bits are 1 to 126: that signal killed it, and bit 7 says
///   whether it left a core dump;
/// - the low 8 bits are `0x7f`: it is stopped, and bits 8 to 15 are the
///   signal that stopped it;
/// - the whole word is `0xffff`: it was continued.
pub fn decode_status(raw: i32) -> WaitStatus {
    let low = raw & 0x7f;
    let high = (raw >> 8) & 0xff;
    if raw == 0xffff {
        WaitStatus::Continued
    } else if low == 0 {
        WaitStatus::Exited(high)
    } else if low == 0x7f {
        WaitStatus::Stopped(high)
    } else {
        WaitStatus::Signaled {
            signal: low,
            core_dumped: raw & 0x80 != 0,
        }
    }
}

/// The exit status a shell or a runtime reports for a child that ended:
/// its own exit status, or 128 plus the number of the signal that
/// killed it (137 for `SIGKILL`, 143 for `SIGTERM`). `None` for a child
/// that has not ended.
pub fn exit_code(status: WaitStatus) -> Option<i32> {
    match status {
        WaitStatus::Exited(code) => Some(code),
        WaitStatus::Signaled { signal, .. } => Some(128 + signal),
        WaitStatus::Stopped(_) | WaitStatus::Continued => None,
    }
}

/// The exit status for a command that could not be started:
/// [`EXIT_NOT_FOUND`] (127) if nothing by that name was found,
/// [`EXIT_NOT_EXECUTABLE`] (126) for every other reason.
pub fn exec_failure_code(kind: io::ErrorKind) -> i32 {
    if kind == io::ErrorKind::NotFound {
        EXIT_NOT_FOUND
    } else {
        EXIT_NOT_EXECUTABLE
    }
}

/// Look after the child `main` until it ends, and answer its exit code
/// ([`exit_code`]).
///
/// The caller has blocked [`WATCHED`] before `main` was started, so
/// nothing that happened since is lost: it is pending. Then, again and
/// again, wait for one of those signals and act on it:
///
/// - `SIGCHLD`: collect **every** child that has ended, not one. Several
///   children ending close together can leave a single pending
///   `SIGCHLD`. If `main` is among them, answer its exit code;
/// - any other: send the same signal to `main`.
///
/// It answers as soon as `main` has ended, whatever other children are
/// still running.
pub fn supervise(main: i32) -> io::Result<i32> {
    loop {
        let signal = sys::wait_signal(&WATCHED)?;
        if signal != libc::SIGCHLD {
            // If it fails, `main` has ended and is about to be collected.
            let _ = sys::kill(main, signal);
            continue;
        }
        let mut ended = None;
        while let Some((pid, raw)) = sys::reap_any()? {
            if pid == main {
                ended = ended.or(exit_code(decode_status(raw)));
            }
        }
        if let Some(code) = ended {
            return Ok(code);
        }
    }
}

/// Become `command`: unblock [`WATCHED`], then replace this process
/// with the command (`exec`; the standard library has it as
/// `std::os::unix::process::CommandExt::exec`). It does not come back.
///
/// With `env` the command gets exactly those variables; without, it
/// inherits this process's. The command is looked up in the `PATH` it
/// will itself have.
///
/// The unblocking matters. The mask of blocked signals is inherited
/// through `fork` and `exec`: a command that started with `SIGTERM`
/// blocked could not be stopped, and one with `SIGCHLD` blocked would
/// miss its own children. The standard library's `exec` happens to
/// empty the mask today, which is why the test of this passes even
/// without your call. That is a detail of its implementation and no
/// promise: unblock the signals yourself.
///
/// If the command cannot be started, print `box: COMMAND: REASON` to
/// the standard error and end this process at once
/// (`sys::exit_now`) with [`exec_failure_code`].
pub fn exec_command(command: &[String], env: Option<&[(String, String)]>) -> ! {
    let Some((program, arguments)) = command.split_first() else {
        eprintln!("box: no command");
        sys::exit_now(EXIT_NOT_FOUND);
    };
    let mut replacement = Command::new(program);
    replacement.args(arguments);
    if let Some(env) = env {
        replacement.env_clear();
        replacement.envs(env.iter().map(|(name, value)| (name, value)));
    }
    let error = match sys::unblock_signals(&WATCHED) {
        Ok(()) => replacement.exec(),
        Err(error) => error,
    };
    eprintln!("box: {program}: {error}");
    sys::exit_now(exec_failure_code(error.kind()))
}

/// Start `command` as a child and [`supervise`] it. The caller has
/// blocked [`WATCHED`].
///
/// Fork; the child becomes the command with [`exec_command`], and the
/// parent looks after it. A command that cannot be started is then
/// simply a child that exited with 126 or 127.
pub fn run_command(command: &[String], env: Option<&[(String, String)]>) -> io::Result<i32> {
    match sys::fork()? {
        None => exec_command(command, env),
        Some(child) => supervise(child),
    }
}

/// `box init -- COMMAND`: be the init of `command` without a namespace.
///
/// Become a child subreaper, block [`WATCHED`], then [`run_command`]
/// with the environment this process has. The order matters: an orphan
/// or a signal that arrives before the step meant for it is lost.
pub fn init_main(command: &[String]) -> io::Result<i32> {
    sys::set_child_subreaper()?;
    sys::block_signals(&WATCHED)?;
    run_command(command, None)
}
