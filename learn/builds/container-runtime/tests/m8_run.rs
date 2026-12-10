//! Milestone 8: the root filesystem, and the whole of `box run`.
//!
//! Run with `cargo test --test m8_run`.
//!
//! The first tests show what the runtime does before it needs a
//! privilege, and run anywhere. The rest start real containers in a
//! root filesystem the tests put together from the host's own programs
//! (an empty tree, with `/usr` and its neighbours bound in read-only).
//! Like those of milestone 7 they need root or unprivileged user
//! namespaces, and where they cannot run each prints one line saying
//! so, and passes. The test of the memory limit needs root itself,
//! because it needs a cgroup it may write to.
//!
//! Run them on a machine you can throw away, and keep the crate on a
//! disk of that machine (not a folder shared with the host: an overlay
//! cannot keep its upper directory there).

mod common;

use std::fs;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{
    BOX, HOG, Privilege, Scratch, code, err, finish, mounts_under, out, privilege,
    privilege_or_skip, run_args, run_box, say, start, text,
};

/// The names in a directory, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{} should be a directory: {e}", dir.display()))
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// Before any privilege is needed.

#[test]
fn a_rootfs_that_is_not_there_is_reported_first() {
    let scratch = Scratch::new("m8-no-rootfs");
    let parent = scratch.join("cgroups");
    fs::create_dir(&parent).unwrap();
    fs::write(parent.join("cgroup.subtree_control"), "cpu memory pids\n").unwrap();
    let missing = scratch.join("nowhere");

    let output = run_box(&[
        "run",
        "--rootfs",
        missing.to_str().unwrap(),
        "--memory",
        "16M",
        "--cgroup-parent",
        parent.to_str().unwrap(),
        "--",
        "/bin/true",
    ]);
    assert_eq!(code(&output), 125);
    assert!(
        err(&output).starts_with("box: ") && err(&output).contains("--rootfs"),
        "the error should name the option at fault, but is {:?}",
        err(&output)
    );
    assert_eq!(
        names(&parent),
        ["cgroup.subtree_control"],
        "no cgroup is made for a container that cannot start"
    );
}

#[test]
fn a_cgroup_parent_that_is_no_cgroup_is_reported() {
    let scratch = Scratch::new("m8-no-cgroup");
    let output = run_box(&[
        "run",
        "--pids",
        "10",
        "--cgroup-parent",
        scratch.path().to_str().unwrap(),
        "--",
        "/bin/true",
    ]);
    assert_eq!(code(&output), 125);
    assert!(
        err(&output).starts_with("box: ") && err(&output).contains("cgroup"),
        "the error should say the cgroup is at fault, but is {:?}",
        err(&output)
    );
    assert_eq!(
        names(scratch.path()),
        [] as [&str; 0],
        "and nothing is made"
    );
}

#[test]
fn the_cgroup_is_made_and_limited_before_the_container_exists() {
    // A plain directory stands in for the cgroup's parent. Whether or
    // not this machine then lets box make namespaces, the limits must
    // be on the disk by the time it tries: nothing of a container may
    // run before its limits hold.
    let scratch = Scratch::new("m8-cgroup-first");
    let parent = scratch.join("cgroups");
    fs::create_dir(&parent).unwrap();
    fs::write(parent.join("cgroup.subtree_control"), "memory\n").unwrap();

    let mut args = match privilege() {
        Some(found) => run_args(found),
        None => vec!["run"],
    };
    args.extend_from_slice(&[
        "--memory",
        "16M",
        "--cpus",
        "0.5",
        "--pids",
        "20",
        "--cgroup-parent",
        parent.to_str().unwrap(),
        "--",
        "/bin/true",
    ]);
    let child = start(Command::new(BOX).args(&args));
    let pid = child.id();
    let output = finish(child, "box run");
    if privilege().is_some() {
        assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    } else {
        assert_eq!(code(&output), 125, "stderr: {}", err(&output));
    }

    assert_eq!(
        text(&parent.join("cgroup.subtree_control")).trim(),
        "+cpu +pids",
        "the parent is asked for the controllers it does not hand down yet"
    );
    // In a real cgroup the directory would be gone again. Here its
    // files are real, rmdir fails, and it is left to be looked at.
    let cgroup = parent.join(format!("box-{pid}"));
    assert_eq!(
        names(&parent),
        [format!("box-{pid}"), "cgroup.subtree_control".to_owned()],
        "one cgroup, named after the runtime's process number"
    );
    let value = |file: &str| text(&cgroup.join(file)).trim().to_owned();
    assert_eq!(value("memory.max"), "16777216");
    assert_eq!(value("memory.swap.max"), "0");
    assert_eq!(value("cpu.max"), "50000 100000");
    assert_eq!(value("pids.max"), "20");
}

#[test]
fn without_limits_no_cgroup_is_touched() {
    let scratch = Scratch::new("m8-no-limits");
    let mut args = match privilege() {
        Some(found) => run_args(found),
        None => vec!["run"],
    };
    // The parent is not even a cgroup; with no limit it must not matter.
    args.extend_from_slice(&[
        "--cgroup-parent",
        scratch.path().to_str().unwrap(),
        "--",
        "/bin/true",
    ]);
    let output = run_box(&args);
    assert!(
        !err(&output).contains("cgroup"),
        "no limit, no cgroup: {:?}",
        err(&output)
    );
    assert_eq!(names(scratch.path()), [] as [&str; 0]);
}

// Real containers in a root filesystem.

/// A root filesystem put together from the host, and what to tell
/// `box` so that the host's programs show up in it.
struct Rootfs {
    scratch: Scratch,
    root: PathBuf,
    /// `--bind-ro DIR:DIR` for each directory of the host to show.
    binds: Vec<String>,
    privilege: Privilege,
}

impl Rootfs {
    /// An almost empty tree: a directory for `/usr`, and for each of
    /// `/bin`, `/sbin`, `/lib`, `/lib64` what the host has there, a
    /// link into `usr` or a directory. The directories are filled by
    /// read-only binds when the container starts.
    fn new(name: &str, privilege: Privilege) -> Rootfs {
        let scratch = Scratch::new(name);
        let root = scratch.join("rootfs");
        fs::create_dir(&root).unwrap();
        let mut binds = Vec::new();
        for dir in ["usr", "bin", "sbin", "lib", "lib32", "lib64", "libx32"] {
            let host = Path::new("/").join(dir);
            let Ok(meta) = fs::symlink_metadata(&host) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                let target = fs::read_link(&host).unwrap();
                std::os::unix::fs::symlink(target, root.join(dir)).unwrap();
            } else if meta.is_dir() {
                fs::create_dir(root.join(dir)).unwrap();
                binds.push("--bind-ro".to_owned());
                binds.push(format!("/{dir}:/{dir}"));
            }
        }
        // Where the dynamic linker looks its libraries up.
        fs::create_dir(root.join("etc")).unwrap();
        if Path::new("/etc/ld.so.cache").is_file() {
            fs::copy("/etc/ld.so.cache", root.join("etc/ld.so.cache")).unwrap();
        }
        fs::write(root.join("marker"), "the rootfs of the test\n").unwrap();
        Rootfs {
            scratch,
            root,
            binds,
            privilege,
        }
    }

    /// Run `sh -c SCRIPT [ARGS…]` in a container on this root
    /// filesystem, with `options` among the options of `box run`.
    ///
    /// The script only goes ahead if it finds the test's marker in `/`.
    /// A runtime that has not entered the root filesystem would
    /// otherwise let it loose on the host's files.
    fn run(&self, options: &[&str], script_and_args: &[&str]) -> Output {
        let (script, script_args) = script_and_args.split_first().expect("a script");
        let guarded = format!(
            "if ! [ -e /marker ]; then echo 'this is not the root filesystem of the test' >&2; \
             exit 99; fi; {script}"
        );
        let mut args = run_args(self.privilege);
        let root = self.root.to_str().unwrap();
        args.extend_from_slice(&["--rootfs", root]);
        args.extend(self.binds.iter().map(String::as_str));
        args.extend_from_slice(options);
        args.extend_from_slice(&["--", "/bin/sh", "-c", &guarded]);
        args.extend_from_slice(script_args);
        let output = run_box(&args);
        self.assert_nothing_left_mounted();
        output
    }

    /// The standard output of a container that must succeed.
    fn printed(&self, options: &[&str], script_and_args: &[&str]) -> String {
        let output = self.run(options, script_and_args);
        assert_eq!(
            code(&output),
            0,
            "the container should succeed; stderr: {}",
            err(&output)
        );
        out(&output)
    }

    /// Whatever the container mounted lived in its own mount namespace
    /// and went with it. Nothing of it may show on the host.
    fn assert_nothing_left_mounted(&self) {
        let left = mounts_under(self.scratch.path());
        assert!(
            left.is_empty(),
            "the container's mounts reached the HOST: {left:?}. They were made before the \
             mounts were made private. Unmount them with `umount -R` before anything else."
        );
    }
}

#[test]
fn the_rootfs_is_the_containers_root() {
    let Some(privilege) = privilege_or_skip("the_rootfs_is_the_containers_root") else {
        return;
    };
    let rootfs = Rootfs::new("m8-root", privilege);
    // `$0` is the scratch directory as the host names it.
    let script = "read line < /marker; echo \"$line\"; \
                  if [ -e \"$0\" ]; then echo the-host-shows; else echo hidden; fi; \
                  echo /*";
    let printed = rootfs.printed(&[], &[script, rootfs.scratch.path().to_str().unwrap()]);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 3, "{printed:?}");
    assert_eq!(lines[0], "the rootfs of the test");
    assert_eq!(lines[1], "hidden", "the host's files are out of reach");
    // What the container lists in / is what the directory holds,
    // `proc` and `dev` included, which the runtime made, and no trace
    // of the old root.
    let expected: Vec<String> = names(&rootfs.root)
        .iter()
        .map(|name| format!("/{name}"))
        .collect();
    assert_eq!(lines[2], expected.join(" "));
    assert!(expected.contains(&"/proc".to_owned()) && expected.contains(&"/dev".to_owned()));
}

#[test]
fn the_container_has_a_proc_of_its_own() {
    let Some(privilege) = privilege_or_skip("the_container_has_a_proc_of_its_own") else {
        return;
    };
    let rootfs = Rootfs::new("m8-proc", privilege);
    let script = "echo $$; for p in /proc/[0-9]*; do echo \"${p#/proc/}\"; done";
    assert_eq!(rootfs.printed(&[], &[script]), "1\n1\n");
    assert_eq!(
        names(&rootfs.root.join("proc")),
        [] as [&str; 0],
        "on the host the mount point is an empty directory"
    );
}

#[test]
fn the_container_has_a_small_dev() {
    let Some(privilege) = privilege_or_skip("the_container_has_a_small_dev") else {
        return;
    };
    let rootfs = Rootfs::new("m8-dev", privilege);
    let script = "echo /dev/*; \
        for d in null zero full random urandom tty; do \
            if [ -c /dev/$d ]; then echo \"$d is a device\"; fi; \
        done; \
        for l in fd stdin stdout stderr; do \
            if [ -L /dev/$l ]; then echo \"$l is a link\"; fi; \
        done; \
        echo discarded > /dev/null && echo null-takes-writes; \
        read -r first < /dev/null || echo null-is-empty; \
        echo kept > /dev/shm/probe && read line < /dev/shm/probe && echo \"shm: $line\"; \
        echo through-the-link > /dev/stdout";
    let expected = "\
/dev/fd /dev/full /dev/null /dev/random /dev/shm /dev/stderr /dev/stdin /dev/stdout /dev/tty /dev/urandom /dev/zero
null is a device
zero is a device
full is a device
random is a device
urandom is a device
tty is a device
fd is a link
stdin is a link
stdout is a link
stderr is a link
null-takes-writes
null-is-empty
shm: kept
through-the-link
";
    assert_eq!(rootfs.printed(&[], &[script]), expected);
    assert_eq!(
        names(&rootfs.root.join("dev")),
        [] as [&str; 0],
        "/dev was a file system in memory: nothing of it is on the disk"
    );
}

#[test]
fn what_the_container_writes_lands_in_the_rootfs() {
    let Some(privilege) = privilege_or_skip("what_the_container_writes_lands_in_the_rootfs") else {
        return;
    };
    let rootfs = Rootfs::new("m8-write", privilege);
    assert_eq!(
        rootfs.printed(&[], &["echo written > /note; echo done"]),
        "done\n"
    );
    assert_eq!(text(&rootfs.root.join("note")), "written\n");
    // The same root filesystem serves a second container.
    assert_eq!(
        rootfs.printed(&[], &["read line < /note; echo \"again: $line\""]),
        "again: written\n"
    );
}

#[test]
fn a_bind_shows_a_directory_of_the_host() {
    let Some(privilege) = privilege_or_skip("a_bind_shows_a_directory_of_the_host") else {
        return;
    };
    let rootfs = Rootfs::new("m8-bind", privilege);
    let shared = rootfs.scratch.join("shared");
    fs::create_dir(&shared).unwrap();
    fs::write(shared.join("seed"), "from the host\n").unwrap();
    let bind = format!("{}:/mnt/shared", shared.display());

    let script =
        "read line < /mnt/shared/seed; echo \"$line\"; echo from-inside > /mnt/shared/reply";
    assert_eq!(
        rootfs.printed(&["--bind", &bind], &[script]),
        "from the host\n"
    );
    assert_eq!(text(&shared.join("reply")), "from-inside\n");
    assert!(
        rootfs.root.join("mnt/shared").is_dir(),
        "the mount point was made in the root filesystem"
    );
    assert_eq!(names(&rootfs.root.join("mnt/shared")), [] as [&str; 0]);
}

#[test]
fn a_read_only_bind_refuses_writes() {
    let Some(privilege) = privilege_or_skip("a_read_only_bind_refuses_writes") else {
        return;
    };
    let rootfs = Rootfs::new("m8-bind-ro", privilege);
    let shared = rootfs.scratch.join("shared");
    fs::create_dir(&shared).unwrap();
    fs::write(shared.join("seed"), "from the host\n").unwrap();
    let bind = format!("{}:/mnt/shared", shared.display());

    let script = "read line < /mnt/shared/seed; echo \"$line\"; \
                  if (echo x > /mnt/shared/reply) 2>/dev/null; then echo writable; else echo read-only; fi";
    assert_eq!(
        rootfs.printed(&["--bind-ro", &bind], &[script]),
        "from the host\nread-only\n"
    );
    assert_eq!(names(&shared), ["seed"]);
}

#[test]
fn an_overlay_keeps_the_rootfs_untouched() {
    let Some(privilege) = privilege_or_skip("an_overlay_keeps_the_rootfs_untouched") else {
        return;
    };
    let rootfs = Rootfs::new("m8-overlay", privilege);
    fs::create_dir(rootfs.root.join("data")).unwrap();
    fs::write(rootfs.root.join("data/lower.txt"), "from the image\n").unwrap();
    let before = names(&rootfs.root);
    let over = rootfs.scratch.join("over");

    let script = "read line < /data/lower.txt; echo \"$line\"; \
                  echo new > /data/new.txt; \
                  echo changed > /marker; \
                  rm /data/lower.txt; \
                  if [ -e /data/lower.txt ]; then echo still-there; else echo gone; fi";
    assert_eq!(
        rootfs.printed(&["--overlay", over.to_str().unwrap()], &[script]),
        "from the image\ngone\n"
    );

    // The lower directory is exactly as it was.
    assert_eq!(
        names(&rootfs.root),
        before,
        "not even a mount point was added"
    );
    assert_eq!(
        text(&rootfs.root.join("marker")),
        "the rootfs of the test\n"
    );
    assert_eq!(
        text(&rootfs.root.join("data/lower.txt")),
        "from the image\n"
    );
    assert_eq!(names(&rootfs.root.join("data")), ["lower.txt"]);

    // Everything the container did is in the upper directory.
    let upper = over.join("upper");
    assert_eq!(text(&upper.join("data/new.txt")), "new\n");
    assert_eq!(
        text(&upper.join("marker")),
        "changed\n",
        "a changed file is copied up"
    );
    let whiteout = fs::symlink_metadata(upper.join("data/lower.txt"))
        .expect("the removed file leaves a whiteout in the upper directory");
    if privilege == Privilege::Root {
        assert!(
            whiteout.file_type().is_char_device(),
            "overlayfs marks a removed file with a character device 0, 0"
        );
    }
    assert!(over.join("work").is_dir() && over.join("merged").is_dir());
    assert_eq!(
        names(&over.join("merged")),
        [] as [&str; 0],
        "the merged view was mounted in the container only"
    );
}

#[test]
fn the_exit_status_comes_through_the_rootfs_too() {
    let Some(privilege) = privilege_or_skip("the_exit_status_comes_through_the_rootfs_too") else {
        return;
    };
    let rootfs = Rootfs::new("m8-status", privilege);
    assert_eq!(code(&rootfs.run(&[], &["exit 9"])), 9);

    let output = rootfs.run(
        &["--init"],
        &["echo $$; read name < /proc/1/comm; echo \"$name\"; exit 3"],
    );
    assert_eq!(code(&output), 3);
    let printed = out(&output);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 2, "{printed:?}");
    assert_ne!(lines[0], "1");
    assert_eq!(lines[1], "box");

    // A command that is not in the root filesystem, although the host
    // has it under this very path.
    let mut args = run_args(privilege);
    args.extend_from_slice(&["--rootfs", rootfs.root.to_str().unwrap(), "--", BOX]);
    let output = run_box(&args);
    assert_eq!(code(&output), 127, "stderr: {}", err(&output));
}

/// A cgroup directly below the root of the tree, for the containers of
/// one test, removed again when the value goes.
struct TestCgroup(PathBuf);

impl TestCgroup {
    fn new(name: &str) -> Option<TestCgroup> {
        let path =
            Path::new("/sys/fs/cgroup").join(format!("box-test-{name}-{}", std::process::id()));
        fs::create_dir(&path).ok()?;
        let made = TestCgroup(path);
        // What the root hands down is what the new cgroup may pass on.
        // If memory is not in it, the value is dropped here, and the
        // directory goes with it.
        fs::read_to_string(made.0.join("cgroup.controllers"))
            .is_ok_and(|all| all.split_whitespace().any(|name| name == "memory"))
            .then_some(made)
    }
}

impl Drop for TestCgroup {
    fn drop(&mut self) {
        // rmdir only: it fails, and leaves everything, if a container's
        // cgroup is still inside.
        if fs::remove_dir(&self.0).is_err() {
            say(&format!(
                "NOT removed: {} still holds a cgroup; remove it with rmdir, innermost first",
                self.0.display()
            ));
        }
    }
}

#[test]
fn a_container_over_its_memory_limit_is_killed_with_137() {
    let test = "a_container_over_its_memory_limit_is_killed_with_137";
    let Some(privilege) = privilege_or_skip(test) else {
        return;
    };
    if privilege != Privilege::Root {
        say(&format!(
            "{test}: skipped: needs root (a cgroup it may write to)"
        ));
        return;
    }
    let Some(parent) = TestCgroup::new("memory") else {
        say(&format!(
            "{test}: skipped: needs cgroup v2 at /sys/fs/cgroup with the memory controller"
        ));
        return;
    };
    const LIMIT_MIB: u64 = 32;
    let rootfs = Rootfs::new("m8-memory", privilege);
    fs::copy(HOG, rootfs.root.join("hog")).unwrap();

    // The hog stops by itself at 64 MiB, should the limit not hold.
    let mut args = run_args(privilege);
    args.extend_from_slice(&["--rootfs", rootfs.root.to_str().unwrap()]);
    args.extend(rootfs.binds.iter().map(String::as_str));
    args.extend_from_slice(&[
        "--memory",
        "32M",
        "--cgroup-parent",
        parent.0.to_str().unwrap(),
        "--",
        "/hog",
        "64",
    ]);
    let output = run_box(&args);
    rootfs.assert_nothing_left_mounted();

    assert_eq!(
        code(&output),
        137,
        "128 + 9: the kernel's SIGKILL; stderr: {}",
        err(&output)
    );
    let printed = out(&output);
    let reached: u64 = printed
        .lines()
        .rev()
        .find_map(|line| line.strip_suffix(" MiB"))
        .and_then(|n| n.parse().ok())
        .expect("the hog printed how far it got");
    assert!(
        (LIMIT_MIB / 2..=LIMIT_MIB).contains(&reached),
        "with a limit of {LIMIT_MIB} MiB the hog got to {reached} MiB"
    );
    assert!(
        err(&output)
            .lines()
            .any(|line| line.starts_with("box: out of memory")),
        "the runtime says why the container ended: {:?}",
        err(&output)
    );
    assert_eq!(
        fs::read_dir(&parent.0)
            .unwrap()
            .filter(|entry| entry.as_ref().unwrap().path().is_dir())
            .count(),
        0,
        "the container's cgroup is removed when it has ended"
    );
}
