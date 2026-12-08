//! Milestone 6: the duties of an init.
//!
//! Run with `cargo test --test m6_init`.
//!
//! The duties are tried through `box init -- COMMAND`, which needs no
//! privilege: it makes itself a child subreaper, so that the orphans
//! among its descendants become its children as they would become the
//! children of PID 1 in a container.

mod common;

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

use common::{
    BOX, IDLE, READ_STATUS, Running, Scratch, code, err, out, run_box, say, signal,
    state_and_parent, text, wait_until,
};
use container_runtime::init::{
    FORWARDED, WATCHED, WaitStatus, decode_status, exec_failure_code, exit_code,
};

// The status word.

#[test]
fn a_status_word_is_taken_apart_by_its_bits() {
    assert_eq!(decode_status(0x0000), WaitStatus::Exited(0));
    assert_eq!(decode_status(0x0100), WaitStatus::Exited(1));
    assert_eq!(decode_status(0x2a00), WaitStatus::Exited(42));
    assert_eq!(decode_status(0xff00), WaitStatus::Exited(255));

    let killed = |signal, core_dumped| WaitStatus::Signaled {
        signal,
        core_dumped,
    };
    assert_eq!(decode_status(0x0009), killed(9, false), "SIGKILL");
    assert_eq!(decode_status(0x000f), killed(15, false), "SIGTERM");
    assert_eq!(decode_status(0x0002), killed(2, false), "SIGINT");
    assert_eq!(
        decode_status(0x008b),
        killed(11, true),
        "SIGSEGV with a core dump"
    );
    assert_eq!(
        decode_status(0x0086),
        killed(6, true),
        "SIGABRT with a core dump"
    );
    assert_eq!(
        decode_status(0x0040),
        killed(64, false),
        "the highest signal"
    );

    assert_eq!(decode_status(0x137f), WaitStatus::Stopped(19), "SIGSTOP");
    assert_eq!(decode_status(0x147f), WaitStatus::Stopped(20), "SIGTSTP");
    assert_eq!(decode_status(0xffff), WaitStatus::Continued);
}

#[test]
fn an_exit_status_of_zero_is_not_a_signal_of_zero() {
    // The low seven bits being 0 is what says "exited"; the status
    // itself is higher up.
    assert_eq!(decode_status(0x0900), WaitStatus::Exited(9));
    assert_ne!(
        decode_status(0x0900),
        decode_status(0x0009),
        "exit 9 and killed by signal 9 are different endings"
    );
    assert_eq!(decode_status(0x7f00), WaitStatus::Exited(127));
}

#[test]
fn the_reported_exit_code_is_the_status_or_128_plus_the_signal() {
    assert_eq!(exit_code(WaitStatus::Exited(0)), Some(0));
    assert_eq!(exit_code(WaitStatus::Exited(3)), Some(3));
    assert_eq!(exit_code(WaitStatus::Exited(255)), Some(255));
    let killed = |signal, core_dumped| WaitStatus::Signaled {
        signal,
        core_dumped,
    };
    assert_eq!(
        exit_code(killed(9, false)),
        Some(137),
        "SIGKILL, as after an OOM kill"
    );
    assert_eq!(exit_code(killed(15, false)), Some(143), "SIGTERM");
    assert_eq!(exit_code(killed(2, false)), Some(130), "SIGINT");
    assert_eq!(
        exit_code(killed(11, true)),
        Some(139),
        "a core dump changes nothing"
    );
    assert_eq!(exit_code(WaitStatus::Stopped(19)), None, "it has not ended");
    assert_eq!(exit_code(WaitStatus::Continued), None);
}

#[test]
fn a_command_that_cannot_start_is_126_or_127() {
    assert_eq!(exec_failure_code(ErrorKind::NotFound), 127);
    assert_eq!(exec_failure_code(ErrorKind::PermissionDenied), 126);
    assert_eq!(exec_failure_code(ErrorKind::InvalidInput), 126);
    assert_eq!(exec_failure_code(ErrorKind::Other), 126);
}

#[test]
fn an_init_watches_six_signals_and_its_children() {
    // The numbers are those of x86-64 and ARM, the machines this build
    // is made for: HUP, INT, QUIT, TERM, USR1, USR2.
    assert_eq!(FORWARDED, [1, 2, 3, 15, 10, 12]);
    assert_eq!(WATCHED[..6], FORWARDED);
    assert_eq!(WATCHED[6], 17, "SIGCHLD");
}

// `box init`, to its end.

/// Run `sh -c SCRIPT` under `box init` and wait for it.
fn init(script: &str) -> std::process::Output {
    run_box(&["init", "--", "sh", "-c", script])
}

#[test]
fn init_exits_as_its_command_exits() {
    for status in [0, 1, 7, 255] {
        let output = init(&format!("exit {status}"));
        assert_eq!(code(&output), status, "stderr: {}", err(&output));
    }
    assert_eq!(code(&run_box(&["init", "--", "true"])), 0);
    assert_eq!(code(&run_box(&["init", "--", "false"])), 1);
}

#[test]
fn init_reports_a_signal_death_as_128_plus_the_signal() {
    // The shell kills itself; `box` must end by exiting, not by dying
    // of the same signal.
    assert_eq!(code(&init("kill -KILL $$")), 137);
    assert_eq!(code(&init("kill -TERM $$")), 143);
    assert_eq!(code(&init("kill -HUP $$")), 129);
    assert_eq!(code(&init("kill -USR1 $$")), 138);
}

#[test]
fn init_passes_arguments_output_and_environment_through() {
    let child = common::start(
        Command::new(BOX)
            .args([
                "init",
                "--",
                "sh",
                "-c",
                "echo \"$0 $1 $BOX_TEST_WORD\"; echo oops >&2",
                "a b",
                "c",
            ])
            .env("BOX_TEST_WORD", "inherited"),
    );
    let output = common::finish(child, "box init");
    assert_eq!(code(&output), 0);
    assert_eq!(out(&output), "a b c inherited\n");
    assert_eq!(err(&output), "oops\n");
}

#[test]
fn init_says_when_the_command_is_not_there() {
    let output = run_box(&["init", "--", "/no/such/command", "arg"]);
    assert_eq!(code(&output), 127);
    assert!(
        err(&output).starts_with("box: /no/such/command: "),
        "stderr: {:?}",
        err(&output)
    );
    assert_eq!(out(&output), "");

    let output = run_box(&["init", "--", "no-such-command-on-the-path"]);
    assert_eq!(code(&output), 127);
}

#[test]
fn init_says_when_the_command_cannot_be_executed() {
    let scratch = Scratch::new("m6-not-executable");
    let file = scratch.join("data.txt");
    fs::write(&file, "not a program\n").unwrap();
    let output = run_box(&["init", "--", file.to_str().unwrap()]);
    assert_eq!(code(&output), 126);
    assert!(
        err(&output).starts_with("box: "),
        "stderr: {:?}",
        err(&output)
    );
    assert!(
        err(&output).contains("data.txt"),
        "stderr: {:?}",
        err(&output)
    );
}

#[test]
fn the_command_starts_with_no_signal_blocked() {
    // The init holds its signals back, and a mask is inherited through
    // fork and exec. A command that started with SIGTERM blocked could
    // not be stopped, and one with SIGCHLD blocked would miss its own
    // children. This checks the outcome only: std's `exec` empties the
    // mask itself, so it passes even where the init forgot to.
    let output = run_box(&["init", "--", "sh", "-c", READ_STATUS, "SigBlk"]);
    assert_eq!(code(&output), 0, "stderr: {}", err(&output));
    assert_eq!(out(&output).trim(), "0000000000000000");
}

// `box init`, while it runs.

/// Start `sh -c SCRIPT` under `box init`, with `dir` in the variable `D`.
fn start(script: &str, dir: &Path) -> Running {
    Running::start(&["init", "--", "sh", "-c", script], &[("D", dir)])
}

/// Whether this test process ignores the signal numbered `number`. An
/// ignored signal stays ignored in every child, and a shell cannot trap
/// a signal that was ignored when it started.
fn ignored(number: u32) -> bool {
    let status = text(Path::new("/proc/self/status"));
    let mask = status
        .lines()
        .find_map(|line| line.strip_prefix("SigIgn:"))
        .and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
        .expect("/proc/self/status has a SigIgn line");
    mask & (1 << (number - 1)) != 0
}

#[test]
fn init_passes_each_signal_on_to_its_command() {
    let scratch = Scratch::new("m6-forward");
    let script = format!(
        "trap 'echo HUP' HUP; trap 'echo INT' INT; trap 'echo QUIT' QUIT; \
         trap 'echo USR1' USR1; trap 'echo USR2' USR2; trap 'echo TERM; exit 42' TERM; \
         echo ready; {IDLE}"
    );
    let mut running = start(&script, scratch.path());
    running.expect_line("ready");
    for (name, number) in [
        ("HUP", 1),
        ("INT", 2),
        ("QUIT", 3),
        ("USR1", 10),
        ("USR2", 12),
    ] {
        if ignored(number) {
            say(&format!(
                "init_passes_each_signal_on_to_its_command: SIG{name} skipped: it is ignored \
                 in the shell the tests were started from (a background job?)"
            ));
            continue;
        }
        signal(&running.child, name);
        // The shell printed it, so the signal went through box to the
        // command, and box is still there for the next one.
        running.expect_line(name);
    }
    signal(&running.child, "TERM");
    running.expect_line("TERM");
    let (code, rest) = running.finish();
    assert_eq!(code, 42, "box exits as the command chose to");
    assert_eq!(rest, "");
}

#[test]
fn a_signal_that_kills_the_command_ends_init_with_128_plus_it() {
    let scratch = Scratch::new("m6-term");
    // No trap: SIGTERM kills the sleep that the shell has become.
    let mut running = start("echo ready; exec sleep 30", scratch.path());
    running.expect_line("ready");
    signal(&running.child, "TERM");
    let (code, _) = running.finish();
    assert_eq!(
        code, 143,
        "box itself must not die of the signal: it passes it on and reports the command's end"
    );
}

/// The process number an orphan wrote to `file`, once it is there.
fn pid_in(file: &Path) -> u32 {
    let mut pid = None;
    wait_until("an orphan has written its process number", || {
        pid = fs::read_to_string(file)
            .ok()
            .and_then(|text| text.trim().parse().ok());
        pid.is_some()
    });
    pid.expect("the number was read")
}

/// Whether the process `pid` is still a child of `parent`, alive or a
/// zombie.
fn is_child_of(pid: u32, parent: u32) -> bool {
    state_and_parent(pid).is_some_and(|(_, found)| found == parent)
}

#[test]
fn init_collects_an_orphan_it_never_started() {
    let scratch = Scratch::new("m6-orphan");
    // The brackets start a shell that starts the orphan in the
    // background and ends at once. The orphan has lost its parent, so
    // the kernel hands it to the nearest subreaper: box.
    let script = format!(
        "(sh -c 'echo $$ > \"$D/orphan\"; exec sleep 0.1' >/dev/null 2>&1 &); echo ready; {IDLE}"
    );
    let mut running = start(&script, scratch.path());
    running.expect_line("ready");
    let orphan = pid_in(&scratch.join("orphan"));
    let init = running.pid();
    wait_until(
        "the orphan is collected (it stays a zombie for as long as box does not wait for it)",
        || !is_child_of(orphan, init),
    );
    signal(&running.child, "TERM");
    let (code, _) = running.finish();
    assert_eq!(code, 143, "the command had no trap, so SIGTERM ended it");
}

#[test]
fn init_collects_every_child_one_signal_stands_for() {
    const ORPHANS: usize = 12;
    let scratch = Scratch::new("m6-many");
    let script = format!(
        "for i in 1 2 3 4 5 6 7 8 9 10 11 12; do \
         (sh -c 'echo $$ > \"$D/orphan.$0\"; exec sleep 0.3' $i >/dev/null 2>&1 &); \
         done; echo ready; {IDLE}"
    );
    let mut running = start(&script, scratch.path());
    running.expect_line("ready");
    let init = running.pid();

    // Hold box still while the orphans end. Signals of one kind do not
    // queue: however many children end meanwhile, box wakes up to a
    // single pending SIGCHLD.
    signal(&running.child, "STOP");
    let orphans: Vec<u32> = (1..=ORPHANS)
        .map(|i| pid_in(&scratch.join(&format!("orphan.{i}"))))
        .collect();
    wait_until("every orphan has ended", || {
        orphans.iter().all(|pid| match state_and_parent(*pid) {
            Some((state, parent)) => state == 'Z' || parent != init,
            None => true,
        })
    });
    signal(&running.child, "CONT");

    wait_until(
        "all the orphans are collected (one wait for each SIGCHLD leaves the rest as zombies)",
        || orphans.iter().all(|pid| !is_child_of(*pid, init)),
    );
    signal(&running.child, "TERM");
    let (code, _) = running.finish();
    assert_eq!(code, 143);
}

#[test]
fn only_the_commands_own_end_ends_init() {
    let scratch = Scratch::new("m6-which-child");
    // An orphan exits with 9 well before the command exits with 3.
    let script = "(sh -c 'echo $$ > \"$D/orphan\"; exit 9' >/dev/null 2>&1 &); \
                  echo ready; sleep 0.2; exit 3";
    let mut running = start(script, scratch.path());
    running.expect_line("ready");
    let (code, _) = running.finish();
    assert_eq!(
        code, 3,
        "the first child to end was an orphan; its status is not the command's"
    );
    assert!(scratch.join("orphan").is_file(), "the orphan did run");
}
