//! What the test files share: scratch directories, running `box` with a
//! time limit, looking at processes, and finding out what this machine
//! allows.
//!
//! Nothing here is part of the build. Do not change it.

#![allow(dead_code)]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// The runtime under test.
pub const BOX: &str = env!("CARGO_BIN_EXE_box");
/// The program that takes memory a mebibyte at a time.
pub const HOG: &str = env!("CARGO_BIN_EXE_hog");

/// How long anything a test waits for may take, in seconds. Generous: it
/// only ever runs out when something is wrong.
pub const PATIENCE: u64 = 30;

/// Say one line on the real standard error, where the test harness does
/// not hide it.
pub fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// A directory of the test's own, removed again when the value goes.
pub struct Scratch {
    path: PathBuf,
}

impl Scratch {
    /// A fresh, empty directory under Cargo's target directory. `name`
    /// only makes it easy to recognise.
    pub fn new(name: &str) -> Scratch {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "{name}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        discard(&path);
        fs::create_dir_all(&path).expect("a scratch directory can be made");
        Scratch { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// `self.path()` with `rest` joined on.
    pub fn join(&self, rest: &str) -> PathBuf {
        self.path.join(rest)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        discard(&self.path);
    }
}

/// Remove the tree at `path`, unless something is mounted in it.
///
/// A runtime with a mistake in it can leave a bind mount of a host
/// directory behind inside a test's scratch directory. Removing the
/// tree would then remove the host's files through the mount, so a tree
/// with a mount in it is left exactly as it is, with a line saying so.
fn discard(path: &Path) {
    if !exists(path) {
        return;
    }
    let mounts = mounts_under(path);
    if !mounts.is_empty() {
        say(&format!(
            "NOT removed: {} still has mounts in it ({}). Unmount them (`umount -R`) and remove \
             the directory by hand.",
            path.display(),
            mounts
                .iter()
                .map(|mount| mount.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        return;
    }
    make_writable(path);
    let _ = fs::remove_dir_all(path);
}

/// The mount points of this process's mount namespace that lie at or
/// below `path`, from `/proc/self/mountinfo`.
pub fn mounts_under(path: &Path) -> Vec<PathBuf> {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let table = fs::read_to_string("/proc/self/mountinfo").expect("/proc is mounted");
    table
        .lines()
        .filter_map(|line| line.split(' ').nth(4))
        .map(|point| PathBuf::from(unescaped(point)))
        .filter(|point| point.starts_with(&path))
        .collect()
}

/// A field of `mountinfo` with its `\040`-style escapes (three octal
/// digits for a space, a tab, a line feed or a backslash) undone.
fn unescaped(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = bytes
            .get(at + 1..at + 4)
            .filter(|_| bytes[at] == b'\\')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code {
            Some(byte) => {
                plain.push(byte);
                at += 4;
            }
            None => {
                plain.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&plain).into_owned()
}

/// Give every directory under `path` back its write permission, so that
/// the tree can be removed.
fn make_writable(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o755));
    if let Ok(children) = fs::read_dir(path) {
        for child in children.flatten() {
            make_writable(&child.path());
        }
    }
}

/// The permission bits of whatever is at `path`, not following a link.
pub fn mode(path: &Path) -> u32 {
    fs::symlink_metadata(path)
        .unwrap_or_else(|e| panic!("{} should exist: {e}", path.display()))
        .permissions()
        .mode()
        & 0o7777
}

/// The file's text.
pub fn text(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{} should be readable: {e}", path.display()))
}

/// Whether anything is at `path`, a dangling link included.
pub fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Wait until `done` answers true, looking again every few
/// milliseconds. Panics with `what` after [`PATIENCE`] seconds.
pub fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(PATIENCE);
    while !done() {
        assert!(Instant::now() < deadline, "gave up waiting until {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Wait for `child` to end. If it has not after [`PATIENCE`] seconds it
/// is killed and the test fails.
pub fn wait_within(child: &mut Child, what: &str) -> ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(PATIENCE);
    loop {
        if let Some(status) = child.try_wait().expect("the child can be waited for") {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{what} was still running after {PATIENCE} s");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Start `command` with nothing on its standard input and its two
/// outputs caught.
pub fn start(command: &mut Command) -> Child {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{command:?} should start: {e}"))
}

/// Wait for a child that [`start`] started, and collect what it wrote.
pub fn finish(mut child: Child, what: &str) -> Output {
    let mut out = child.stdout.take().expect("the output was caught");
    let mut err = child.stderr.take().expect("the errors were caught");
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = out.read_to_end(&mut bytes);
        bytes
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = err.read_to_end(&mut bytes);
        bytes
    });
    let status = wait_within(&mut child, what);
    Output {
        status,
        stdout: out.join().expect("the output was read"),
        stderr: err.join().expect("the errors were read"),
    }
}

/// Run `box` with `args` to its end.
pub fn run_box(args: &[&str]) -> Output {
    finish(
        start(Command::new(BOX).args(args)),
        &format!("box {args:?}"),
    )
}

/// What a finished command wrote to its standard output.
pub fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// What a finished command wrote to its standard error.
pub fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The exit status of a finished command, with everything it wrote in
/// the message if it was killed by a signal instead.
pub fn code(output: &Output) -> i32 {
    output.status.code().unwrap_or_else(|| {
        panic!(
            "box should exit, but: {}\nstdout: {}\nstderr: {}",
            output.status,
            out(output),
            err(output)
        )
    })
}

/// Send the signal `name` (`TERM`, `INT`, …) to `child`, with the `kill`
/// command.
///
/// It takes the handle of a child this test started and has not waited
/// for yet, never a number found some other way: a number read from a
/// file or looked up by name may belong to somebody else's process by
/// the time the signal is sent.
pub fn signal(child: &Child, name: &str) {
    let pid = child.id();
    let status = Command::new("kill")
        .arg(format!("-{name}"))
        .arg(pid.to_string())
        .status()
        .expect("the kill command is installed");
    assert!(status.success(), "kill -{name} {pid} failed");
}

/// A `box` that is still running, with its standard output read line by
/// line. It is killed if the test ends before it does.
pub struct Running {
    pub child: Child,
    stdout: BufReader<ChildStdout>,
}

impl Running {
    /// Start `box` with `args` and the variables `env` added to its
    /// environment.
    pub fn start(args: &[&str], env: &[(&str, &Path)]) -> Running {
        let mut child = Command::new(BOX)
            .args(args)
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .expect("box starts");
        let stdout = BufReader::new(child.stdout.take().expect("the output is a pipe"));
        Running { child, stdout }
    }

    /// Read the next line of the output, which must be `expected`.
    pub fn expect_line(&mut self, expected: &str) {
        let mut line = String::new();
        self.stdout
            .read_line(&mut line)
            .expect("the output can be read");
        assert_eq!(
            line.trim_end(),
            expected,
            "the command should have printed {expected:?} next (nothing at all means box ended)"
        );
    }

    /// The process number of `box` itself.
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Wait for `box` to end; answer its exit status and the rest of
    /// what was printed.
    pub fn finish(mut self) -> (i32, String) {
        let mut rest = String::new();
        let _ = self.stdout.read_to_string(&mut rest);
        let status = wait_within(&mut self.child, "box");
        let code = status
            .code()
            .unwrap_or_else(|| panic!("box should exit, but: {status}"));
        (code, rest)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // A kill also ends a stopped process. If box has ended and was
        // waited for, both calls do nothing.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The value of the line `NAME:` in `/proc/self/status`, as a shell
/// script that takes NAME as its `$0`. The shell reads the file itself,
/// so that no other process is in the picture.
pub const READ_STATUS: &str = "while read name value; do \
     if [ \"$name\" = \"$0:\" ]; then echo \"$value\"; fi; \
     done < /proc/self/status";

/// A loop that keeps a shell alive and lets it run its traps. It ends
/// by itself after half a minute or so: a test that fails half-way must
/// not leave a process behind for good.
pub const IDLE: &str = "i=0; while [ $i -lt 1500 ]; do sleep 0.02; i=$((i + 1)); done";

/// The state letter of the process `pid` (`R`, `S`, `Z` for a zombie,
/// …) and its parent's number, from `/proc/PID/stat`. `None` once the
/// process is gone.
pub fn state_and_parent(pid: u32) -> Option<(char, u32)> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name is in brackets and may hold spaces or brackets itself.
    let mut fields = stat[stat.rfind(')')? + 1..].split_whitespace();
    let state = fields.next()?.chars().next()?;
    let parent = fields.next()?.parse().ok()?;
    Some((state, parent))
}

/// The children of the process `pid` now, each with its state letter.
pub fn children_of(pid: u32) -> Vec<(u32, char)> {
    let mut children = Vec::new();
    for entry in fs::read_dir("/proc").expect("/proc is mounted").flatten() {
        let Some(child) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else {
            continue;
        };
        if let Some((state, parent)) = state_and_parent(child)
            && parent == pid
        {
            children.push((child, state));
        }
    }
    children
}

/// The effective user ID of this test, from `/proc/self/status`.
pub fn euid() -> u32 {
    text(Path::new("/proc/self/status"))
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|ids| ids.split_whitespace().nth(1))
        .and_then(|id| id.parse().ok())
        .expect("/proc/self/status has a Uid line")
}

/// The effective group ID of this test.
pub fn egid() -> u32 {
    text(Path::new("/proc/self/status"))
        .lines()
        .find_map(|line| line.strip_prefix("Gid:"))
        .and_then(|ids| ids.split_whitespace().nth(1))
        .and_then(|id| id.parse().ok())
        .expect("/proc/self/status has a Gid line")
}

/// How this machine lets the tests make namespaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Privilege {
    /// The tests run as root, and root may make namespaces here.
    Root,
    /// The tests run as an ordinary user who may make a user namespace
    /// and, inside it, the others. `box run` needs `--userns`.
    UserNs,
}

/// What this machine allows, found out once by asking the `unshare`
/// command to do what `box` will do.
pub fn privilege() -> Option<Privilege> {
    static FOUND: OnceLock<Option<Privilege>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let works = |extra: &[&str]| {
            Command::new("unshare")
                .args(extra)
                .args([
                    "--mount", "--uts", "--ipc", "--net", "--pid", "--fork", "true",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        };
        if euid() == 0 && works(&[]) {
            Some(Privilege::Root)
        } else if works(&["--user", "--map-root-user"]) {
            Some(Privilege::UserNs)
        } else {
            None
        }
    })
}

/// [`privilege`], or one line saying that the test called `test` was
/// skipped. A test that gets `None` returns at once, and so passes.
pub fn privilege_or_skip(test: &str) -> Option<Privilege> {
    let found = privilege();
    if found.is_none() {
        say(&format!(
            "{test}: skipped: needs root or unprivileged user namespaces (see README)"
        ));
    }
    found
}

/// The arguments that start a container here: `run`, and `--userns`
/// where the machine needs it.
pub fn run_args(privilege: Privilege) -> Vec<&'static str> {
    match privilege {
        Privilege::Root => vec!["run"],
        Privilege::UserNs => vec!["run", "--userns"],
    }
}
