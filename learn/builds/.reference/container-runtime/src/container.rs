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

use std::fs;
use std::io::{self, PipeReader, Read, Write};
use std::time::Duration;

use crate::cgroup::{self, Cgroup};
use crate::init;
use crate::mounts::{self, Make, Mount, Plan};
use crate::spec::{EXIT_RUNTIME, Spec};
use crate::sys;

/// The `CLONE_NEW…` flags of the runtime's `unshare`, before the fork:
/// a PID namespace, and with `userns` a user namespace as well.
pub fn runtime_flags(userns: bool) -> i32 {
    if userns {
        libc::CLONE_NEWPID | libc::CLONE_NEWUSER
    } else {
        libc::CLONE_NEWPID
    }
}

/// The `CLONE_NEW…` flags of the container's own `unshare`: mount, UTS,
/// IPC and network namespaces.
pub fn container_flags() -> i32 {
    libc::CLONE_NEWNS | libc::CLONE_NEWUTS | libc::CLONE_NEWIPC | libc::CLONE_NEWNET
}

/// One line of a `uid_map` or `gid_map` file: the first ID inside the
/// namespace, the first ID outside it, and how many IDs the range
/// covers, in decimal with one space between, ended by a line feed.
/// `id_map(0, 1000, 1)` maps root inside to user 1000 outside.
pub fn id_map(inside: u32, outside: u32, count: u32) -> String {
    format!("{inside} {outside} {count}\n")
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
    let mut env = vec![
        (
            "PATH".to_owned(),
            "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".to_owned(),
        ),
        ("HOME".to_owned(), "/root".to_owned()),
        ("HOSTNAME".to_owned(), hostname.to_owned()),
    ];
    if let Some(term) = term {
        env.push(("TERM".to_owned(), term.to_owned()));
    }
    env
}

/// The same error with the step it came from in front.
fn at<T>(step: &str, result: io::Result<T>) -> io::Result<T> {
    result.map_err(|error| io::Error::new(error.kind(), format!("{step}: {error}")))
}

/// `spec` with the paths of the host made absolute and free of links.
/// The overlay's directory is made if it is missing.
fn resolved(spec: &Spec) -> io::Result<Spec> {
    let mut spec = spec.clone();
    if let Some(rootfs) = &mut spec.rootfs {
        *rootfs = at("--rootfs", fs::canonicalize(&rootfs))?;
    }
    if let Some(overlay) = &mut spec.overlay {
        at("--overlay", fs::create_dir_all(&overlay))?;
        *overlay = at("--overlay", fs::canonicalize(&overlay))?;
    }
    for bind in &mut spec.binds {
        bind.source = at("--bind", fs::canonicalize(&bind.source))?;
    }
    Ok(spec)
}

/// Run a container as `spec` says, wait for it, and answer its exit
/// code. The module's documentation gives the sequence.
pub fn run(spec: &Spec) -> io::Result<i32> {
    let spec = resolved(spec)?;
    let plan = mounts::plan(&spec).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the mounts: {error:?}"),
        )
    })?;
    let cgroup = if spec.limits.is_empty() {
        None
    } else {
        Some(at("the cgroup", make_cgroup(&spec))?)
    };
    let outcome = launch(&spec, &plan, cgroup.as_ref());
    if let Some(cgroup) = cgroup {
        retire(cgroup);
    }
    outcome
}

/// The container's cgroup, with its limits written.
fn make_cgroup(spec: &Spec) -> io::Result<Cgroup> {
    cgroup::enable_controllers(&spec.cgroup_parent, &cgroup::controllers(&spec.limits))?;
    let name = format!("box-{}", std::process::id());
    let cgroup = Cgroup::create(&spec.cgroup_parent, &name)?;
    if let Err(error) = cgroup.apply(&spec.limits) {
        let _ = cgroup.remove();
        return Err(error);
    }
    Ok(cgroup)
}

/// Say what the cgroup saw, and remove it.
fn retire(cgroup: Cgroup) {
    if let Ok(events) = cgroup.memory_events()
        && events.oom_kill > 0
    {
        eprintln!(
            "box: out of memory: the kernel killed {} of the container's processes",
            events.oom_kill
        );
    }
    // PID 1 has been collected, and the kernel killed the rest of its
    // namespace before that. Should anything be left all the same, the
    // group cannot be removed around it.
    if cgroup.pids().is_ok_and(|pids| !pids.is_empty()) {
        let _ = cgroup.kill();
    }
    let mut tries = 0;
    loop {
        match cgroup.remove() {
            // The kernel can count a process that has just been
            // collected as a member for a moment longer.
            Err(error) if error.kind() == io::ErrorKind::ResourceBusy && tries < 100 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                eprintln!("box: the cgroup could not be removed: {error}");
                return;
            }
            Ok(()) => return,
        }
    }
}

/// Steps 3 to 8 of the runtime.
fn launch(spec: &Spec, plan: &Plan, cgroup: Option<&Cgroup>) -> io::Result<i32> {
    let (uid, gid) = (sys::euid(), sys::egid());
    sys::block_signals(&init::WATCHED)?;
    at("unshare", sys::unshare(runtime_flags(spec.userns)))?;
    if spec.userns {
        at("setgroups", fs::write("/proc/self/setgroups", "deny"))?;
        at(
            "uid_map",
            fs::write("/proc/self/uid_map", id_map(0, uid, 1)),
        )?;
        at(
            "gid_map",
            fs::write("/proc/self/gid_map", id_map(0, gid, 1)),
        )?;
    }

    let (reader, mut writer) = io::pipe()?;
    let Some(child) = at("fork", sys::fork())? else {
        // The container. Its copy of the writing end must go, or the
        // pipe could never be seen to close.
        drop(writer);
        let code = match contained(spec, plan, reader) {
            Ok(code) => code,
            Err(error) => {
                eprintln!("box: {error}");
                EXIT_RUNTIME
            }
        };
        sys::exit_now(code);
    };
    drop(reader);

    let admitted = match cgroup {
        Some(cgroup) => at("the cgroup", cgroup.add(child as u32)),
        None => Ok(()),
    }
    .and_then(|()| writer.write_all(b"1"));
    drop(writer);
    if let Err(error) = admitted {
        // The child was never told to go and ends by itself when the
        // pipe closes. Make sure, and collect it.
        let _ = sys::kill(child, libc::SIGKILL);
        let _ = init::supervise(child);
        return Err(error);
    }
    init::supervise(child)
}

/// Everything the container does. It answers only when the command was
/// run under an init and has ended: otherwise it becomes the command.
fn contained(spec: &Spec, plan: &Plan, mut go: PipeReader) -> io::Result<i32> {
    let mut byte = [0u8; 1];
    if go.read_exact(&mut byte).is_err() {
        return Err(io::Error::other(
            "the runtime gave up before the container started",
        ));
    }
    drop(go);

    at("unshare", sys::unshare(container_flags()))?;
    for dir in &plan.dirs {
        at("the overlay", fs::create_dir_all(dir))?;
    }
    for mount in &plan.mounts {
        perform(mount)?;
    }
    for (link, target) in &plan.symlinks {
        at("a link in /dev", std::os::unix::fs::symlink(target, link))?;
    }
    if let Some(new_root) = &plan.new_root {
        at("chdir to the new root", std::env::set_current_dir(new_root))?;
        at("pivot_root", sys::pivot_root(".".as_ref(), ".".as_ref()))?;
        at("unmount the old root", sys::umount_detach(".".as_ref()))?;
        at("chdir to /", std::env::set_current_dir("/"))?;
    }
    at("sethostname", sys::sethostname(&spec.hostname))?;

    let term = std::env::var("TERM").ok();
    let env = environment(&spec.hostname, term.as_deref());
    if spec.init {
        return init::run_command(&spec.command, Some(&env));
    }
    init::exec_command(&spec.command, Some(&env))
}

/// Make what the mount needs at its target, then mount.
fn perform(mount: &Mount) -> io::Result<()> {
    let target = &mount.target;
    let made = match mount.make {
        Make::Nothing => Ok(()),
        Make::Dir => fs::create_dir_all(target),
        Make::File => match target.parent() {
            Some(parent) => fs::create_dir_all(parent),
            None => Ok(()),
        }
        .and_then(|()| {
            fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(target)
                .map(drop)
        }),
    };
    at(&format!("make {}", target.display()), made)?;
    at(
        &format!("mount on {}", target.display()),
        sys::mount(
            mount.source.as_deref(),
            target,
            mount.fstype.as_deref(),
            mount.flags,
            mount.data.as_deref(),
        ),
    )
}
