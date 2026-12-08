//! Milestone 7: the namespaces.
//!
//! Run with `cargo test --test m7_namespaces`.
//!
//! The first tests are pure and run anywhere. The rest start real
//! containers (with no root filesystem yet: the container keeps the
//! host's files and is isolated in every other way). They need a
//! machine where the tests may make namespaces: one where they run as
//! root, or one that lets an ordinary user make a user namespace.
//! Anywhere else each of them prints
//!
//! ```text
//! skipped: needs root or unprivileged user namespaces (see README)
//! ```
//!
//! and passes. The README says how to run them where they can run.
//!
//! Do that on a machine you can throw away. A runtime that mounts
//! before it has made its mounts private mounts on the host.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::{
    BOX, IDLE, Privilege, READ_STATUS, Running, Scratch, code, egid, err, euid, finish, out,
    privilege_or_skip, run_args, run_box, say, signal, start, text,
};
use container_runtime::container::{container_flags, environment, id_map, runtime_flags};

// What is pure.

#[test]
fn the_runtime_makes_the_pid_namespace_and_the_container_four_more() {
    const NEWNS: i32 = 0x0002_0000; // mount
    const NEWUTS: i32 = 0x0400_0000;
    const NEWIPC: i32 = 0x0800_0000;
    const NEWUSER: i32 = 0x1000_0000;
    const NEWPID: i32 = 0x2000_0000;
    const NEWNET: i32 = 0x4000_0000;

    assert_eq!(
        runtime_flags(false),
        NEWPID,
        "before the fork: the PID namespace, and no user namespace unless asked for"
    );
    assert_eq!(runtime_flags(true), NEWPID | NEWUSER);
    assert_eq!(
        container_flags(),
        NEWNS | NEWUTS | NEWIPC | NEWNET,
        "after the fork: mount, UTS, IPC and network"
    );
    assert_eq!(
        runtime_flags(true) | container_flags(),
        0x7c02_0000,
        "six namespaces in all"
    );
}

#[test]
fn an_id_map_is_one_line_of_three_numbers() {
    assert_eq!(id_map(0, 1000, 1), "0 1000 1\n");
    assert_eq!(id_map(0, 0, 1), "0 0 1\n");
    assert_eq!(id_map(0, 100_000, 65_536), "0 100000 65536\n");
    assert_eq!(id_map(1000, 1000, 1), "1000 1000 1\n");
    assert_eq!(id_map(0, u32::MAX, u32::MAX), "0 4294967295 4294967295\n");
}

#[test]
fn the_commands_environment_is_made_from_nothing() {
    let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    assert_eq!(
        environment("web-1", Some("xterm-256color")),
        [
            pair(
                "PATH",
                "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
            ),
            pair("HOME", "/root"),
            pair("HOSTNAME", "web-1"),
            pair("TERM", "xterm-256color"),
        ]
    );
    assert_eq!(
        environment("box", None),
        [
            pair(
                "PATH",
                "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
            ),
            pair("HOME", "/root"),
            pair("HOSTNAME", "box"),
        ],
        "no TERM where the runtime has none"
    );
}

// What an ordinary user is refused.

#[test]
fn box_says_why_when_it_may_not_make_namespaces() {
    if euid() == 0 {
        say("box_says_why_when_it_may_not_make_namespaces: skipped: root is not refused");
        return;
    }
    // Without --userns an ordinary user may not make any of the five.
    let output = run_box(&["run", "--", "/bin/true"]);
    assert_eq!(code(&output), 125, "the container could not be set up");
    assert_eq!(out(&output), "");
    let message = err(&output);
    assert!(
        message.starts_with("box: ") && message.contains("unshare"),
        "the error should name the step that failed, but is {message:?}"
    );
    assert_eq!(
        message.lines().count(),
        1,
        "one line is enough: {message:?}"
    );
}

// Real containers.

/// Run `sh -c SCRIPT` in a container, with `options` before the `--`.
fn contained(privilege: Privilege, options: &[&str], script: &str) -> Output {
    let mut args = run_args(privilege);
    args.extend_from_slice(options);
    args.extend_from_slice(&["--", "sh", "-c", script]);
    run_box(&args)
}

/// The standard output of a container that must succeed.
fn printed(privilege: Privilege, options: &[&str], script: &str) -> String {
    let output = contained(privilege, options, script);
    assert_eq!(
        code(&output),
        0,
        "the container should succeed; stderr: {}",
        err(&output)
    );
    out(&output)
}

/// The host's hostname, as the kernel has it.
fn host_name() -> String {
    text(Path::new("/proc/sys/kernel/hostname"))
        .trim()
        .to_owned()
}

/// Check that the host still has its own `/proc`: this test's process
/// is in it.
fn assert_host_proc_is_whole() {
    assert!(
        Path::new(&format!("/proc/{}/stat", std::process::id())).exists(),
        "the HOST's /proc no longer shows this test. The container's proc was mounted before \
         the mounts were made private, and it went to the host. Undo it with `umount /proc`."
    );
}

#[test]
fn the_command_is_pid_1() {
    let Some(privilege) = privilege_or_skip("the_command_is_pid_1") else {
        return;
    };
    assert_eq!(printed(privilege, &[], "echo $$"), "1\n");
    assert_host_proc_is_whole();
}

#[test]
fn the_container_sees_only_its_own_processes() {
    let Some(privilege) = privilege_or_skip("the_container_sees_only_its_own_processes") else {
        return;
    };
    // The shell lists the numbered directories of /proc itself: no
    // other process exists while it does.
    let script = "for p in /proc/[0-9]*; do echo \"${p#/proc/}\"; done";
    assert_eq!(
        printed(privilege, &[], script),
        "1\n",
        "a /proc mounted in the new PID namespace shows that namespace only"
    );
    assert_host_proc_is_whole();
}

#[test]
fn the_container_has_its_own_hostname() {
    let Some(privilege) = privilege_or_skip("the_container_has_its_own_hostname") else {
        return;
    };
    let before = host_name();
    let script = "read name < /proc/sys/kernel/hostname; echo \"$name\"";
    assert_eq!(
        printed(privilege, &["--hostname", "web-7"], script),
        "web-7\n"
    );
    assert_eq!(printed(privilege, &[], script), "box\n", "the default");
    assert_eq!(
        host_name(),
        before,
        "the HOST was renamed: sethostname ran outside a new UTS namespace. Put the name back \
         with `hostname {before}`"
    );
}

#[test]
fn the_container_has_no_network_but_loopback() {
    let Some(privilege) = privilege_or_skip("the_container_has_no_network_but_loopback") else {
        return;
    };
    // Every interface has a line `name: counters…` in /proc/net/dev.
    let script = "while read name rest; do case \"$name\" in *:*) echo \"${name%%:*}\";; esac; \
                  done < /proc/net/dev";
    let printed = printed(privilege, &[], script);
    let inside: Vec<&str> = printed.lines().collect();
    assert!(
        inside.contains(&"lo"),
        "a new network namespace has a loopback interface: {inside:?}"
    );
    // A kernel with tunnel modules loaded puts an idle "fallback" device
    // of each kind in every new network namespace. They lead nowhere.
    const FALLBACK: [&str; 9] = [
        "tunl0", "sit0", "ip6tnl0", "gre0", "gretap0", "erspan0", "ip_vti0", "ip6_vti0", "ip6gre0",
    ];
    let others: Vec<&&str> = inside
        .iter()
        .filter(|name| **name != "lo" && !FALLBACK.contains(name))
        .collect();
    assert!(
        others.is_empty(),
        "the container can see interfaces of the host: {others:?}"
    );
}

#[test]
fn every_namespace_is_a_new_one() {
    let Some(privilege) = privilege_or_skip("every_namespace_is_a_new_one") else {
        return;
    };
    let names = ["mnt", "uts", "ipc", "net", "pid"];
    let script = "for n in mnt uts ipc net pid; do readlink /proc/self/ns/$n; done";
    let inside = printed(privilege, &[], script);
    let inside: Vec<&str> = inside.lines().collect();
    assert_eq!(
        inside.len(),
        names.len(),
        "one line for each namespace: {inside:?}"
    );
    for (name, inside) in names.iter().zip(inside) {
        let host = fs::read_link(format!("/proc/self/ns/{name}")).expect("the host's namespace");
        assert!(
            inside.starts_with(&format!("{name}:[")),
            "{inside:?} should name a {name} namespace"
        );
        assert_ne!(
            inside,
            host.to_string_lossy(),
            "the container shares the host's {name} namespace"
        );
    }
}

#[test]
fn the_runtime_itself_stays_where_it_was() {
    let Some(privilege) = privilege_or_skip("the_runtime_itself_stays_where_it_was") else {
        return;
    };
    let script = format!("trap 'exit 0' TERM; echo ready; {IDLE}");
    let mut args = run_args(privilege);
    args.extend_from_slice(&["--", "sh", "-c", &script]);
    let mut running = Running::start(&args, &[]);
    // The command runs, so every namespace has been made by now.
    running.expect_line("ready");

    let of = |process: &str, name: &str| {
        fs::read_link(format!("/proc/{process}/ns/{name}"))
            .unwrap_or_else(|e| panic!("/proc/{process}/ns/{name} should be readable: {e}"))
    };
    let runtime = running.pid().to_string();
    for name in ["mnt", "uts", "ipc", "net", "pid"] {
        assert_eq!(
            of(&runtime, name),
            of("self", name),
            "the runtime (not the container) has left the host's {name} namespace. In a mount \
             namespace of the container's, pivot_root would move the runtime's root as well"
        );
    }
    assert_ne!(
        of(&runtime, "pid_for_children"),
        of(&runtime, "pid"),
        "the PID namespace the runtime made is the one its children are born in"
    );

    signal(&running.child, "TERM");
    let (code, _) = running.finish();
    assert_eq!(code, 0);
}

#[test]
fn a_user_namespace_maps_root_to_the_user_outside() {
    let Some(_) = privilege_or_skip("a_user_namespace_maps_root_to_the_user_outside") else {
        return;
    };
    // `echo $line` without quotes puts single spaces between the
    // numbers.
    let script = "read line < /proc/self/uid_map; echo $line; \
                  read line < /proc/self/gid_map; echo $line; \
                  read line < /proc/self/setgroups; echo $line";
    let output = run_box(&["run", "--userns", "--", "sh", "-c", script]);
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(
        out(&output),
        format!("0 {} 1\n0 {} 1\ndeny\n", euid(), egid())
    );

    let output = run_box(&["run", "--userns", "--", "sh", "-c", READ_STATUS, "Uid"]);
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    let ids: Vec<String> = out(&output).split_whitespace().map(str::to_owned).collect();
    assert_eq!(ids, ["0", "0", "0", "0"], "inside, the command is root");
}

#[test]
fn the_environment_is_the_containers_own() {
    let Some(privilege) = privilege_or_skip("the_environment_is_the_containers_own") else {
        return;
    };
    let mut args = run_args(privilege);
    args.extend_from_slice(&[
        "--hostname",
        "env-box",
        "--",
        "sh",
        "-c",
        "echo \"$PATH|$HOME|$HOSTNAME|${TERM:-none}|${BOX_TEST_SECRET:-none}\"",
    ]);
    let child = start(
        Command::new(BOX)
            .args(&args)
            .env("BOX_TEST_SECRET", "of-the-host")
            .env("TERM", "vt100"),
    );
    let output = finish(child, "box run");
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(
        out(&output),
        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin|/root|env-box|vt100|none\n"
    );
}

#[test]
fn the_exit_status_is_the_commands() {
    let Some(privilege) = privilege_or_skip("the_exit_status_is_the_commands") else {
        return;
    };
    assert_eq!(code(&contained(privilege, &[], "exit 0")), 0);
    assert_eq!(code(&contained(privilege, &[], "exit 7")), 7);
    assert_eq!(code(&contained(privilege, &[], "exit 255")), 255);

    let mut args = run_args(privilege);
    args.extend_from_slice(&["--", "/no/such/command"]);
    let output = run_box(&args);
    assert_eq!(code(&output), 127);
    assert!(
        err(&output).starts_with("box: /no/such/command: "),
        "stderr: {:?}",
        err(&output)
    );
}

#[test]
fn the_command_starts_with_no_signal_blocked() {
    let Some(privilege) = privilege_or_skip("the_command_starts_with_no_signal_blocked") else {
        return;
    };
    for init in [false, true] {
        let mut args = run_args(privilege);
        if init {
            args.push("--init");
        }
        args.extend_from_slice(&["--", "sh", "-c", READ_STATUS, "SigBlk"]);
        let output = run_box(&args);
        assert_eq!(code(&output), 0, "stderr: {}", err(&output));
        assert_eq!(
            out(&output).trim(),
            "0000000000000000",
            "with --init: {init}"
        );
    }
}

#[test]
fn a_pid_1_without_a_handler_cannot_be_signalled_from_inside() {
    let Some(privilege) =
        privilege_or_skip("a_pid_1_without_a_handler_cannot_be_signalled_from_inside")
    else {
        return;
    };
    // The shell is PID 1 and has asked for neither signal. The kernel
    // drops both, SIGKILL included: an init is protected from its own
    // namespace.
    let output = contained(
        privilege,
        &[],
        "kill -TERM $$; kill -KILL $$; echo survived; exit 5",
    );
    assert_eq!(out(&output), "survived\n");
    assert_eq!(code(&output), 5);
}

#[test]
fn with_init_the_command_is_an_ordinary_process() {
    let Some(privilege) = privilege_or_skip("with_init_the_command_is_an_ordinary_process") else {
        return;
    };
    let script = "echo $$; read name < /proc/1/comm; echo \"$name\"";
    let printed = printed(privilege, &["--init"], script);
    let lines: Vec<&str> = printed.lines().collect();
    assert_eq!(lines.len(), 2, "{printed:?}");
    assert_ne!(lines[0], "1", "the command is not PID 1 now");
    assert_eq!(lines[1], "box", "box's init is");

    // And so a signal kills it as it would anywhere, and the runtime
    // reports that the usual way.
    let output = contained(privilege, &["--init"], "kill -KILL $$; echo survived");
    assert_eq!(out(&output), "");
    assert_eq!(code(&output), 137);
    let output = contained(privilege, &["--init"], "kill -TERM $$; echo survived");
    assert_eq!(code(&output), 143);
}

#[test]
fn a_signal_to_the_runtime_reaches_the_command() {
    let Some(privilege) = privilege_or_skip("a_signal_to_the_runtime_reaches_the_command") else {
        return;
    };
    let scratch = Scratch::new("m7-signal");
    let script = format!("trap 'echo TERM; exit 42' TERM; echo ready; {IDLE}");
    // Once with the command as PID 1 (it has a handler, so the kernel
    // delivers the signal), once behind box's init.
    for init in [false, true] {
        let mut args = run_args(privilege);
        if init {
            args.push("--init");
        }
        args.extend_from_slice(&["--", "sh", "-c", &script]);
        let mut running = Running::start(&args, &[("D", scratch.path())]);
        running.expect_line("ready");
        signal(&running.child, "TERM");
        running.expect_line("TERM");
        let (code, _) = running.finish();
        assert_eq!(code, 42, "with --init: {init}");
    }
}
