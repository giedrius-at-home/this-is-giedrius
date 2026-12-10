//! Milestone 2: a control group and its limits.
//!
//! Run with `cargo test --test m2_cgroup`.
//!
//! Most of these tests use a plain directory in place of a cgroup: the
//! interface of a cgroup is files, so the same code serves both. The
//! last tests (their names start with `a_real_cgroup`) need a cgroup of
//! their own that they may write to. They find one when this file is
//! run inside a transient scope of your user's systemd:
//!
//! ```text
//! systemd-run --user --scope -p Delegate=yes cargo test --test m2_cgroup
//! ```
//!
//! Anywhere else each of them prints one line saying it was skipped,
//! and passes.

mod common;

use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use common::{HOG, Scratch, exists, say, text, wait_until, wait_within};
use container_runtime::cgroup::{
    CPU_PERIOD_US, Cgroup, MemoryEvents, controllers, cpu_max, enable_controllers, limit_files,
    parse_memory_events,
};
use container_runtime::spec::Limits;

fn limits(memory: Option<u64>, cpu_millis: Option<u32>, pids: Option<u32>) -> Limits {
    Limits {
        memory,
        cpu_millis,
        pids,
    }
}

/// What a file of the fake cgroup holds, without a final line feed (the
/// kernel takes a value with or without one).
fn value(path: &Path) -> String {
    text(path).trim_end_matches('\n').to_owned()
}

// The text of the limits.

#[test]
fn cpu_max_is_a_quota_and_the_period_in_microseconds() {
    assert_eq!(CPU_PERIOD_US, 100_000);
    assert_eq!(cpu_max(1000), "100000 100000", "one core");
    assert_eq!(cpu_max(1500), "150000 100000", "one and a half");
    assert_eq!(cpu_max(500), "50000 100000", "half a core");
    assert_eq!(cpu_max(250), "25000 100000");
    assert_eq!(
        cpu_max(10),
        "1000 100000",
        "the least the kernel takes: 1 ms"
    );
    assert_eq!(cpu_max(64_000), "6400000 100000", "64 cores");
    assert_eq!(
        cpu_max(u32::MAX),
        "429496729500 100000",
        "no overflow at the top"
    );
}

#[test]
fn the_limit_files_are_written_in_a_fixed_order() {
    let all = limits(Some(268_435_456), Some(1500), Some(100));
    assert_eq!(
        limit_files(&all),
        [
            ("memory.max", "268435456".to_owned()),
            ("memory.swap.max", "0".to_owned()),
            ("cpu.max", "150000 100000".to_owned()),
            ("pids.max", "100".to_owned()),
        ]
    );
}

#[test]
fn a_limit_that_is_not_set_has_no_file() {
    assert_eq!(limit_files(&Limits::default()), []);
    assert_eq!(
        limit_files(&limits(None, None, Some(7))),
        [("pids.max", "7".to_owned())]
    );
    assert_eq!(
        limit_files(&limits(None, Some(2000), None)),
        [("cpu.max", "200000 100000".to_owned())]
    );
    assert_eq!(
        limit_files(&limits(Some(1 << 30), None, None)),
        [
            ("memory.max", "1073741824".to_owned()),
            ("memory.swap.max", "0".to_owned()),
        ],
        "a memory limit always forbids swap as well"
    );
    assert_eq!(
        limit_files(&limits(Some(u64::MAX), None, Some(u32::MAX))),
        [
            ("memory.max", "18446744073709551615".to_owned()),
            ("memory.swap.max", "0".to_owned()),
            ("pids.max", "4294967295".to_owned()),
        ]
    );
}

#[test]
fn each_limit_needs_its_controller() {
    assert_eq!(controllers(&Limits::default()), [] as [&str; 0]);
    assert_eq!(controllers(&limits(Some(1), None, None)), ["memory"]);
    assert_eq!(controllers(&limits(None, Some(10), None)), ["cpu"]);
    assert_eq!(controllers(&limits(None, None, Some(1))), ["pids"]);
    assert_eq!(
        controllers(&limits(Some(1), Some(10), Some(1))),
        ["cpu", "memory", "pids"]
    );
    assert_eq!(
        controllers(&limits(Some(1), None, Some(1))),
        ["memory", "pids"]
    );
}

// memory.events.

#[test]
fn memory_events_are_read_by_name() {
    let text = "low 1\nhigh 22\nmax 333\noom 4\noom_kill 5\n";
    assert_eq!(
        parse_memory_events(text),
        MemoryEvents {
            low: 1,
            high: 22,
            max: 333,
            oom: 4,
            oom_kill: 5,
        }
    );
    // The order in the file is the kernel's business.
    let shuffled = "oom_kill 5\nmax 333\nlow 1\noom 4\nhigh 22\n";
    assert_eq!(parse_memory_events(shuffled), parse_memory_events(text));
}

#[test]
fn memory_events_skip_what_they_do_not_know() {
    // As Linux 6.x writes the file: two counters this struct has no
    // field for. `oom_group_kill` must not be taken for `oom_kill`.
    let text = "low 0\nhigh 0\nmax 12\noom 3\noom_kill 2\noom_group_kill 9\nsock_throttled 7\n";
    assert_eq!(
        parse_memory_events(text),
        MemoryEvents {
            low: 0,
            high: 0,
            max: 12,
            oom: 3,
            oom_kill: 2,
        }
    );
}

#[test]
fn memory_events_missing_or_broken_lines_count_as_nothing() {
    assert_eq!(parse_memory_events(""), MemoryEvents::default());
    assert_eq!(
        parse_memory_events("oom_kill 1"),
        MemoryEvents {
            oom_kill: 1,
            ..MemoryEvents::default()
        },
        "no line feed at the end"
    );
    let broken = "max\noom many\noom_kill 1 2\n\nhigh -4\nlow 6\n";
    assert_eq!(
        parse_memory_events(broken),
        MemoryEvents {
            low: 6,
            ..MemoryEvents::default()
        }
    );
}

// A cgroup that is a plain directory.

#[test]
fn create_makes_one_directory() {
    let scratch = Scratch::new("m2-create");
    let cgroup = Cgroup::create(scratch.path(), "box-1").expect("the cgroup is made");
    assert_eq!(cgroup.path(), scratch.join("box-1"));
    assert!(cgroup.path().is_dir());
    assert_eq!(
        fs::read_dir(cgroup.path()).unwrap().count(),
        0,
        "create writes no file"
    );
}

#[test]
fn create_refuses_a_name_that_is_taken() {
    let scratch = Scratch::new("m2-taken");
    let first = Cgroup::create(scratch.path(), "box-1").expect("the cgroup is made");
    fs::write(first.path().join("pids.max"), "5").unwrap();
    let second = Cgroup::create(scratch.path(), "box-1");
    assert_eq!(
        second.map(|_| ()).map_err(|e| e.kind()),
        Err(ErrorKind::AlreadyExists),
        "two containers must never share a cgroup"
    );
    assert_eq!(value(&first.path().join("pids.max")), "5");
}

#[test]
fn create_does_not_make_the_parent() {
    let scratch = Scratch::new("m2-parent");
    let missing = scratch.join("not/there");
    let result = Cgroup::create(&missing, "box-1");
    assert_eq!(
        result.map(|_| ()).map_err(|e| e.kind()),
        Err(ErrorKind::NotFound)
    );
    assert!(!exists(&scratch.join("not")), "nothing was made on the way");
}

#[test]
fn create_takes_one_plain_name_only() {
    let scratch = Scratch::new("m2-names");
    fs::create_dir(scratch.join("inner")).unwrap();
    for name in ["", ".", "..", "a/b", "/abs", "inner/x", "../escape", "x/"] {
        let result = Cgroup::create(&scratch.join("inner"), name);
        assert_eq!(
            result.map(|_| ()).map_err(|e| e.kind()),
            Err(ErrorKind::InvalidInput),
            "{name:?} must not name a cgroup"
        );
    }
    assert!(!exists(&scratch.join("escape")));
    assert_eq!(fs::read_dir(scratch.join("inner")).unwrap().count(), 0);
    // A dot inside a name is fine: systemd's own names are full of them.
    assert!(Cgroup::create(&scratch.join("inner"), "box-1.scope").is_ok());
}

#[test]
fn apply_writes_each_limit_to_its_file() {
    let scratch = Scratch::new("m2-apply");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    cgroup
        .apply(&limits(Some(64 << 20), Some(500), Some(32)))
        .expect("the limits are written");
    assert_eq!(value(&cgroup.path().join("memory.max")), "67108864");
    assert_eq!(value(&cgroup.path().join("memory.swap.max")), "0");
    assert_eq!(value(&cgroup.path().join("cpu.max")), "50000 100000");
    assert_eq!(value(&cgroup.path().join("pids.max")), "32");
    assert_eq!(fs::read_dir(cgroup.path()).unwrap().count(), 4);
}

#[test]
fn apply_leaves_alone_what_has_no_limit() {
    let scratch = Scratch::new("m2-apply-some");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    // As the kernel would have it before anything is written.
    fs::write(cgroup.path().join("memory.max"), "max\n").unwrap();
    fs::write(cgroup.path().join("cpu.max"), "max 100000\n").unwrap();
    cgroup.apply(&limits(None, None, Some(9))).unwrap();
    assert_eq!(value(&cgroup.path().join("memory.max")), "max");
    assert_eq!(value(&cgroup.path().join("cpu.max")), "max 100000");
    assert_eq!(value(&cgroup.path().join("pids.max")), "9");
    assert!(!exists(&cgroup.path().join("memory.swap.max")));

    cgroup.apply(&Limits::default()).unwrap();
    assert_eq!(fs::read_dir(cgroup.path()).unwrap().count(), 3);
}

#[test]
fn apply_replaces_an_earlier_limit() {
    let scratch = Scratch::new("m2-apply-again");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    cgroup.apply(&limits(Some(1 << 30), None, None)).unwrap();
    cgroup.apply(&limits(Some(4096), None, None)).unwrap();
    assert_eq!(
        value(&cgroup.path().join("memory.max")),
        "4096",
        "a shorter value must not leave the end of a longer one behind"
    );
}

#[test]
fn add_writes_the_process_number_to_cgroup_procs() {
    let scratch = Scratch::new("m2-add");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    cgroup.add(4242).expect("the process is added");
    assert_eq!(value(&cgroup.path().join("cgroup.procs")), "4242");
    cgroup.add(7).unwrap();
    assert_eq!(
        value(&cgroup.path().join("cgroup.procs")),
        "7",
        "one write, one number: the kernel moves one process for each"
    );
}

#[test]
fn pids_reads_cgroup_procs() {
    let scratch = Scratch::new("m2-pids");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    assert_eq!(
        cgroup.pids().map_err(|e| e.kind()),
        Err(ErrorKind::NotFound),
        "a directory that is no cgroup has no such file"
    );
    fs::write(cgroup.path().join("cgroup.procs"), "").unwrap();
    assert_eq!(cgroup.pids().unwrap(), [] as [u32; 0]);
    fs::write(cgroup.path().join("cgroup.procs"), "31\n4\n4000000\n").unwrap();
    assert_eq!(cgroup.pids().unwrap(), [31, 4, 4_000_000]);
    fs::write(cgroup.path().join("cgroup.procs"), "31\nmany\n").unwrap();
    assert_eq!(
        cgroup.pids().map_err(|e| e.kind()),
        Err(ErrorKind::InvalidData)
    );
}

#[test]
fn memory_events_come_from_the_cgroups_file() {
    let scratch = Scratch::new("m2-events");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    assert_eq!(
        cgroup.memory_events().map_err(|e| e.kind()),
        Err(ErrorKind::NotFound)
    );
    fs::write(
        cgroup.path().join("memory.events"),
        "low 0\nhigh 0\nmax 41\noom 1\noom_kill 1\noom_group_kill 0\n",
    )
    .unwrap();
    assert_eq!(
        cgroup.memory_events().unwrap(),
        MemoryEvents {
            max: 41,
            oom: 1,
            oom_kill: 1,
            ..MemoryEvents::default()
        }
    );
}

#[test]
fn kill_writes_1_to_cgroup_kill() {
    let scratch = Scratch::new("m2-kill");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    cgroup.kill().expect("the file is written");
    assert_eq!(value(&cgroup.path().join("cgroup.kill")), "1");
}

#[test]
fn remove_is_rmdir_and_nothing_more() {
    let scratch = Scratch::new("m2-remove");
    let cgroup = Cgroup::create(scratch.path(), "box-1").unwrap();
    cgroup.apply(&limits(None, None, Some(3))).unwrap();
    fs::create_dir(cgroup.path().join("child")).unwrap();

    // In a real cgroup the kernel's files do not stand in the way of
    // rmdir. Here they are real files, and deleting them is not the
    // runtime's to do: the same code pointed at the wrong directory
    // would empty it.
    assert!(
        cgroup.remove().is_err(),
        "a directory with something in it stays"
    );
    assert_eq!(value(&cgroup.path().join("pids.max")), "3");
    assert!(cgroup.path().join("child").is_dir());

    fs::remove_file(cgroup.path().join("pids.max")).unwrap();
    fs::remove_dir(cgroup.path().join("child")).unwrap();
    cgroup.remove().expect("an empty directory goes");
    assert!(!exists(cgroup.path()));
    assert!(
        scratch.path().is_dir(),
        "the parent is not the cgroup's to remove"
    );
}

#[test]
fn enable_controllers_asks_only_for_what_is_missing() {
    let scratch = Scratch::new("m2-enable");
    let file = scratch.join("cgroup.subtree_control");

    fs::write(&file, "memory\n").unwrap();
    enable_controllers(scratch.path(), &["cpu", "memory", "pids"]).unwrap();
    assert_eq!(value(&file), "+cpu +pids");

    fs::write(&file, "\n").unwrap();
    enable_controllers(scratch.path(), &["memory"]).unwrap();
    assert_eq!(value(&file), "+memory");

    fs::write(&file, "").unwrap();
    enable_controllers(scratch.path(), &["pids", "cpu"]).unwrap();
    assert_eq!(
        value(&file),
        "+pids +cpu",
        "in the order they were asked for"
    );
}

#[test]
fn enable_controllers_writes_nothing_when_all_are_there() {
    let scratch = Scratch::new("m2-enabled");
    let file = scratch.join("cgroup.subtree_control");
    fs::write(&file, "cpuset cpu io memory pids\n").unwrap();
    enable_controllers(scratch.path(), &["cpu", "memory", "pids"]).unwrap();
    assert_eq!(text(&file), "cpuset cpu io memory pids\n");
    enable_controllers(scratch.path(), &[]).unwrap();
    assert_eq!(text(&file), "cpuset cpu io memory pids\n");
}

#[test]
fn enable_controllers_matches_whole_names() {
    let scratch = Scratch::new("m2-names-whole");
    let file = scratch.join("cgroup.subtree_control");
    // `cpuset` is there, `cpu` is not: one name is the start of the other.
    fs::write(&file, "cpuset memory\n").unwrap();
    enable_controllers(scratch.path(), &["cpu", "memory"]).unwrap();
    assert_eq!(value(&file), "+cpu");
}

#[test]
fn enable_controllers_needs_a_cgroup() {
    let scratch = Scratch::new("m2-no-cgroup");
    assert_eq!(
        enable_controllers(scratch.path(), &["memory"]).map_err(|e| e.kind()),
        Err(ErrorKind::NotFound),
        "a directory without cgroup.subtree_control is no cgroup"
    );
    assert_eq!(fs::read_dir(scratch.path()).unwrap().count(), 0);
}

// A real cgroup.

/// The name of the cgroup the tests move themselves into, so that the
/// scope they run in holds no process of its own and may hand
/// controllers down.
const LEAF: &str = "box-tests-leaf";

/// The cgroup this test may make children in, with the memory and pids
/// controllers handed down: the transient scope the test was started
/// in. `None` anywhere else.
///
/// A cgroup either holds processes or hands controllers to children.
/// So the first call moves every process of the scope (Cargo and this
/// test) one level down, into a leaf of their own. It only ever does
/// that to a scope `systemd-run` made, which is why the name is
/// checked.
fn delegated() -> Option<&'static Path> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let own = text(Path::new("/proc/self/cgroup"));
            let own = own.lines().find_map(|line| line.strip_prefix("0::"))?;
            let own = Path::new("/sys/fs/cgroup").join(own.trim_start_matches('/'));
            let in_leaf = own.file_name().is_some_and(|name| name == LEAF);
            let scope = if in_leaf { own.parent()? } else { &own };
            let name = scope.file_name()?.to_str()?;
            if !(name.starts_with("run-") && name.ends_with(".scope")) {
                return None;
            }
            if !in_leaf {
                let leaf = scope.join(LEAF);
                match fs::create_dir(&leaf) {
                    Ok(()) => {}
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                    Err(_) => return None,
                }
                for _ in 0..20 {
                    let inside = text(&scope.join("cgroup.procs"));
                    if inside.trim().is_empty() {
                        break;
                    }
                    for pid in inside.lines() {
                        // A process that has just ended cannot be moved.
                        let _ = fs::write(leaf.join("cgroup.procs"), pid);
                    }
                }
            }
            enable_controllers(scope, &["memory", "pids"])
                .expect("the scope hands memory and pids down");
            Some(scope.to_path_buf())
        })
        .as_deref()
}

/// [`delegated`], or one line saying that `test` was skipped.
fn delegated_or_skip(test: &str) -> Option<&'static Path> {
    let found = delegated();
    if found.is_none() {
        say(&format!(
            "{test}: skipped: not in a cgroup of its own; run this file under \
             `systemd-run --user --scope -p Delegate=yes` (see README)"
        ));
    }
    found
}

/// Whether the kernel counts no process in the cgroup any more. A
/// process that has ended still counts until its parent has collected
/// it.
fn emptied(cgroup: &Cgroup) -> bool {
    text(&cgroup.path().join("cgroup.events"))
        .lines()
        .any(|line| line == "populated 0")
}

/// A name no other test uses.
fn unique(name: &str) -> String {
    format!("box-test-{name}-{}", std::process::id())
}

#[test]
fn a_real_cgroup_takes_the_limits() {
    let Some(parent) = delegated_or_skip("a_real_cgroup_takes_the_limits") else {
        return;
    };
    let cgroup = Cgroup::create(parent, &unique("limits")).expect("the cgroup is made");
    assert!(
        cgroup.path().join("cgroup.procs").is_file(),
        "the kernel filled the directory"
    );
    // The cpu controller is handed down only if somebody asked for it.
    let has_cpu = text(&parent.join("cgroup.controllers"))
        .split_whitespace()
        .any(|name| name == "cpu");
    if has_cpu {
        enable_controllers(parent, &["cpu"]).expect("cpu is handed down");
    }
    let wanted = limits(Some(32 << 20), has_cpu.then_some(500), Some(16));
    let applied = cgroup.apply(&wanted);
    let read = |file: &str| value(&cgroup.path().join(file));
    let seen = (
        read("memory.max"),
        read("memory.swap.max"),
        read("pids.max"),
        has_cpu.then(|| read("cpu.max")),
    );
    let events = cgroup.memory_events();
    let removed = cgroup.remove();

    applied.expect("the kernel takes every limit");
    assert_eq!(seen.0, "33554432");
    assert_eq!(seen.1, "0");
    assert_eq!(seen.2, "16");
    if let Some(cpu) = seen.3 {
        assert_eq!(cpu, "50000 100000");
    }
    assert_eq!(
        events.expect("memory.events is there"),
        MemoryEvents::default()
    );
    removed.expect("an empty cgroup is removed, whatever files the kernel shows in it");
    assert!(!exists(cgroup.path()));
}

#[test]
fn a_real_cgroup_holds_a_process_until_it_is_killed() {
    let Some(parent) = delegated_or_skip("a_real_cgroup_holds_a_process_until_it_is_killed") else {
        return;
    };
    let name = unique("process");
    let cgroup = Cgroup::create(parent, &name).expect("the cgroup is made");
    let mut child = Command::new("sleep")
        .arg("30")
        .stdin(Stdio::null())
        .spawn()
        .expect("sleep starts");

    let added = cgroup.add(child.id());
    let listed = cgroup.pids();
    let membership = text(Path::new(&format!("/proc/{}/cgroup", child.id())));
    let busy = cgroup.remove();
    let killed = cgroup.kill();
    if added.is_err() || killed.is_err() {
        let _ = child.kill();
    }
    let status = wait_within(&mut child, "the process in the cgroup");
    wait_until("the cgroup is empty", || emptied(&cgroup));
    let removed = cgroup.remove();

    added.expect("a process may be moved into the cgroup");
    assert_eq!(listed.expect("cgroup.procs is read"), [child.id()]);
    assert!(
        membership.trim_end().ends_with(&format!("/{name}")),
        "the kernel should say the process is in {name}, but says {membership:?}"
    );
    assert!(
        busy.is_err(),
        "a cgroup with a process in it is not removed"
    );
    killed.expect("cgroup.kill is written");
    assert_eq!(status.signal(), Some(9), "cgroup.kill sends SIGKILL");
    removed.expect("the emptied cgroup is removed");
    assert!(!exists(cgroup.path()));
}

#[test]
fn a_real_cgroup_kills_what_passes_its_memory_limit() {
    let Some(parent) = delegated_or_skip("a_real_cgroup_kills_what_passes_its_memory_limit") else {
        return;
    };
    const LIMIT_MIB: u64 = 24;
    let cgroup = Cgroup::create(parent, &unique("memory")).expect("the cgroup is made");
    let applied = cgroup.apply(&limits(Some(LIMIT_MIB << 20), None, None));

    // The hog waits for a line before it grows, and stops by itself at
    // 64 MiB should the limit not hold.
    let mut hog = Command::new(HOG)
        .args(["64", "--wait"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("hog starts");
    let added = cgroup.add(hog.id());
    let mut go = hog.stdin.take().expect("its input is a pipe");
    if applied.is_ok() && added.is_ok() {
        let _ = go.write_all(b"go\n");
    } else {
        let _ = hog.kill();
    }
    drop(go);
    let output = hog.wait_with_output().expect("hog ends");
    let events = cgroup.memory_events();
    wait_until("the cgroup is empty", || emptied(&cgroup));
    let removed = cgroup.remove();

    applied.expect("the limit is written");
    added.expect("the hog is moved into the cgroup");
    assert_eq!(
        output.status.signal(),
        Some(9),
        "the kernel kills the hog; it ended with {}",
        output.status
    );
    let printed = String::from_utf8_lossy(&output.stdout);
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
    let events = events.expect("memory.events is read");
    assert!(events.oom_kill >= 1, "the kill is counted: {events:?}");
    assert!(events.max >= 1, "so is reaching the limit: {events:?}");
    removed.expect("the cgroup is removed");
}
