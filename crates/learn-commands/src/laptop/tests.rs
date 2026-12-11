//! The laptop's tools on a stand-in for cargo, in folders made for the
//! test: never a real build.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;

use serde_json::json;

use super::*;

/// A stand-in for cargo: says what it was given and where, then does what
/// the file `stub-mode` in its folder says.
const STUB: &str = r#"#!/bin/sh
echo "args: $*"
echo "in: $(pwd)"
echo "env: $(env | sed 's/=.*//' | sort | tr '\n' ' ')"
case "$(cat stub-mode 2>/dev/null)" in
  fail) echo "test m1 failed" >&2; exit 3 ;;
  sleep) echo $$ > group.pid; sleep 30 & echo $! > left.pid; sleep 30 ;;
  loud) i=0; while [ $i -lt 20000 ]; do i=$((i+1)); echo "line $i"; done ;;
  leave) sleep 5 & echo $! > left.pid; exit 0 ;;
  ignored) echo "test result: ok. 3 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.01s" ;;
esac
exit 0
"#;

/// Where the stand-in is.
fn stub() -> PathBuf {
    std::env::temp_dir()
        .join(format!("learn-laptop-stub-{}", std::process::id()))
        .join("cargo")
}

/// The stand-in, written for one test and removed after it. The tests
/// that start processes take turns: a stand-in being written while
/// another test starts a process could not be started itself.
struct Fixture {
    _turn: std::sync::MutexGuard<'static, ()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(dir) = stub().parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn fixture() -> Fixture {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let path = stub();
    let dir = path.parent().expect("dir");
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).expect("dir");
    std::fs::write(&path, STUB).expect("stub");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
    Fixture { _turn: turn }
}

fn runner(limit: Duration, kept: usize) -> Runner {
    Runner {
        program: stub(),
        kill: PathBuf::from("/bin/kill"),
        limit,
        kept,
        busy: Mutex::new(()),
    }
}

/// A builds folder `name` with the riscv build's crate in it, as the
/// owner would have copied it.
fn builds(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("learn-laptop-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let krate = dir.join("riscv-emu");
    std::fs::create_dir_all(krate.join("src")).expect("dir");
    std::fs::write(
        krate.join("Cargo.toml"),
        "[package]\nname = \"riscv-emu\"\nversion = \"0.1.0\"\n\n[dependencies]\nname = \"not this\"\n",
    )
    .expect("manifest");
    dir.canonicalize().expect("real")
}

fn mode(builds: &Path, mode: &str) {
    std::fs::write(builds.join("riscv-emu/stub-mode"), mode).expect("mode");
}

fn spot() -> Spot {
    Spot::Build {
        build: "riscv".into(),
        milestone: "m1_decode".into(),
    }
}

fn folder(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn only_the_milestones_check_runs_whatever_the_model_asks() {
    let _fx = fixture();
    let dir = builds("argv");
    let runner = runner(Duration::from_secs(20), OUTPUT_KEPT);
    let laptop = Laptop::new(&runner, folder(&dir));
    let run = laptop.run(
        Tool::RunTests,
        &spot(),
        "m1_decode --release; rm -rf / $(touch pwned) && CARGO_HOME=/tmp/x",
    );
    assert!(run.ran && run.passed, "{run:?}");
    assert_eq!(run.asked, "cargo test --test m1_decode");
    let lines: Vec<&str> = run.output.lines().collect();
    assert!(lines[0].starts_with("Ran in ") && lines[0].ends_with("riscv-emu: exit status 0."));
    assert_eq!(lines[1], "args: test --test m1_decode");
    assert_eq!(lines[2], format!("in: {}", dir.join("riscv-emu").display()));
    for word in ["release", "rm", "pwned", "/tmp/x"] {
        assert!(!run.output.contains(word), "{word} reached the run");
    }
    assert!(!dir.join("riscv-emu/pwned").exists());
    // A clean environment: what cargo needs, and offline.
    let env: Vec<&str> = lines[3]
        .strip_prefix("env: ")
        .expect("env")
        .split_whitespace()
        .collect();
    let allowed = [
        "PATH",
        "HOME",
        "CARGO_HOME",
        "RUSTUP_HOME",
        "TMPDIR",
        "CARGO_NET_OFFLINE",
        "CARGO_TERM_COLOR",
        "RUSTUP_AUTO_INSTALL",
        // The shell's own.
        "PWD",
        "SHLVL",
        "_",
        "OLDPWD",
    ];
    for name in &env {
        assert!(allowed.contains(name), "{name} reached the run");
    }
    assert!(env.contains(&"CARGO_NET_OFFLINE"));
    // Compile is the same check, built and not run.
    let compiled = laptop.run(Tool::Compile, &spot(), "anything");
    assert_eq!(compiled.asked, "cargo test --test m1_decode --no-run");
    assert!(
        compiled
            .output
            .contains("args: test --test m1_decode --no-run")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_exit_status_is_reported() {
    let _fx = fixture();
    let dir = builds("status");
    mode(&dir, "fail");
    let runner = runner(Duration::from_secs(20), OUTPUT_KEPT);
    let run = Laptop::new(&runner, folder(&dir)).run(Tool::RunTests, &spot(), "");
    assert!(run.ran && !run.passed, "{run:?}");
    assert!(
        run.output
            .lines()
            .next()
            .is_some_and(|l| l.ends_with(": exit status 3."))
    );
    // What it wrote to stderr is kept too.
    assert!(run.output.contains("test m1 failed"));
    let _ = std::fs::remove_dir_all(dir);
}

/// Whether the process `pid` is gone (or a zombie waiting to be reaped).
fn gone(pid: &str) -> bool {
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .expect("ps");
    let stat = String::from_utf8_lossy(&out.stdout);
    stat.trim().is_empty() || stat.trim().starts_with('Z')
}

#[test]
fn a_run_past_the_limit_is_stopped_with_all_it_started() {
    let _fx = fixture();
    let dir = builds("timeout");
    mode(&dir, "sleep");
    let runner = runner(Duration::from_secs(1), OUTPUT_KEPT);
    let start = Instant::now();
    let run = Laptop::new(&runner, folder(&dir)).run(Tool::RunTests, &spot(), "");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
    assert!(run.ran && !run.passed, "{run:?}");
    assert!(
        run.output
            .lines()
            .next()
            .is_some_and(|l| l.ends_with(": stopped after 1 s, the time limit."))
    );
    // The sleep it left in the background went with it.
    let pid = std::fs::read_to_string(dir.join("riscv-emu/left.pid")).expect("pid");
    let pid = pid.trim();
    let mut tries = 0;
    while !gone(pid) && tries < 50 {
        std::thread::sleep(Duration::from_millis(50));
        tries += 1;
    }
    assert!(gone(pid), "{pid} still runs");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_the_end_of_the_output_is_kept() {
    let _fx = fixture();
    let dir = builds("loud");
    mode(&dir, "loud");
    let runner = runner(Duration::from_secs(20), 1024);
    let run = Laptop::new(&runner, folder(&dir)).run(Tool::RunTests, &spot(), "");
    assert!(run.ran && run.passed, "{run:?}");
    assert!(run.output.ends_with("line 20000"), "{}", run.output);
    assert!(run.output.contains("(earlier output cut)"));
    assert!(!run.output.contains("args: "));
    assert!(run.output.len() < 1024 + 200, "{}", run.output.len());
    // Whatever was kept, what is shown is at most `SHOWN` characters.
    let big = runner_shown();
    assert!(big.len() <= SHOWN + 200);
    let _ = std::fs::remove_dir_all(dir);
}

/// A run with the full `OUTPUT_KEPT`: its output, as shown.
fn runner_shown() -> String {
    let dir = builds("loud-full");
    mode(&dir, "loud");
    let runner = runner(Duration::from_secs(20), OUTPUT_KEPT);
    let run = Laptop::new(&runner, folder(&dir)).run(Tool::RunTests, &spot(), "");
    let _ = std::fs::remove_dir_all(dir);
    assert!(run.output.ends_with("line 20000"));
    assert!(run.output.lines().nth(1) == Some("(earlier output cut)"));
    run.output
}

#[test]
fn nothing_runs_without_the_folder() {
    let _fx = fixture();
    let runner = runner(Duration::from_secs(5), OUTPUT_KEPT);
    let unset = Laptop::new(&runner, String::new());
    for tool in [Tool::RunTests, Tool::Compile] {
        let state = unset.state(tool);
        assert!(!state.available);
        assert_eq!(state.why, SET_THE_FOLDER);
        let run = unset.run(tool, &spot(), "m1_decode");
        assert!(!run.ran && !run.passed);
        assert_eq!(run.output, SET_THE_FOLDER);
    }
    assert_eq!(unset.folder(), Some(String::new()));
    // Miri and the sanitizers have no fixed check: never offered.
    let set = Laptop::new(&runner, "/".into());
    for tool in [Tool::Miri, Tool::Sanitizer] {
        assert_eq!(set.state(tool).why, NO_FIXED_CHECK);
        assert!(!set.run(tool, &spot(), "").ran);
    }
    assert!(set.state(Tool::RunTests).available);
    // A lesson has no check.
    let lesson = Spot::Lesson {
        lesson: "bits.binary".into(),
        step: 0,
    };
    assert_eq!(
        set.run(Tool::RunTests, &lesson, "").output,
        ONLY_A_MILESTONE
    );
    // Without cargo: not available, and said why.
    let missing = Runner {
        program: PathBuf::from("/nowhere/cargo"),
        ..runner
    };
    let state = Laptop::new(&missing, "/".into()).state(Tool::RunTests);
    assert!(!state.available);
    assert_eq!(state.why, NO_CARGO);
}

#[test]
fn nothing_runs_in_the_wrong_folder() {
    let _fx = fixture();
    let runner = runner(Duration::from_secs(5), OUTPUT_KEPT);
    let refused = |folder: &str| {
        let run = Laptop::new(&runner, folder.to_owned()).run(Tool::RunTests, &spot(), "");
        assert!(!run.ran, "{folder}: {run:?}");
        assert!(!run.output.contains("args:"));
        run.output
    };
    assert_eq!(refused("relative/path"), SET_THE_FOLDER);
    assert!(refused("/no/such/folder/at/all").contains("is not there"));
    let empty = std::env::temp_dir().join(format!("learn-laptop-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&empty);
    std::fs::create_dir_all(&empty).expect("dir");
    assert!(refused(&folder(&empty)).contains("There is no folder riscv-emu"));

    // Another crate's Cargo.toml.
    let other = builds("other");
    std::fs::write(
        other.join("riscv-emu/Cargo.toml"),
        "[package]\nname = \"something-else\"\n",
    )
    .expect("manifest");
    assert!(refused(&folder(&other)).contains("is not the riscv-emu build's"));
    // No Cargo.toml.
    std::fs::remove_file(other.join("riscv-emu/Cargo.toml")).expect("rm");
    assert!(refused(&folder(&other)).contains("has no Cargo.toml"));

    // The build's folder a link to one elsewhere.
    let linked = builds("linked");
    let elsewhere = builds("elsewhere");
    std::fs::remove_dir_all(linked.join("riscv-emu")).expect("rm");
    std::os::unix::fs::symlink(elsewhere.join("riscv-emu"), linked.join("riscv-emu"))
        .expect("link");
    assert!(refused(&folder(&linked)).contains("is a link"));
    // A link inside the crate that leads out of it, or nowhere.
    let out = builds("link-out");
    std::os::unix::fs::symlink(&elsewhere, out.join("riscv-emu/src/out")).expect("link");
    assert!(refused(&folder(&out)).contains("is a link out of the build's folder"));
    std::fs::remove_file(out.join("riscv-emu/src/out")).expect("rm");
    std::os::unix::fs::symlink(out.join("nowhere"), out.join("riscv-emu/src/out")).expect("link");
    assert!(refused(&folder(&out)).contains("is a link out of the build's folder"));
    // A link that stays inside is the crate's own business.
    std::fs::remove_file(out.join("riscv-emu/src/out")).expect("rm");
    std::os::unix::fs::symlink(
        out.join("riscv-emu/Cargo.toml"),
        out.join("riscv-emu/src/in"),
    )
    .expect("link");
    let run = Laptop::new(&runner, folder(&out)).run(Tool::RunTests, &spot(), "");
    assert!(run.ran, "{run:?}");
    // A Cargo.toml that is a link is not the crate's.
    std::fs::remove_file(out.join("riscv-emu/Cargo.toml")).expect("rm");
    std::fs::write(out.join("manifest"), "[package]\nname = \"riscv-emu\"\n").expect("file");
    std::os::unix::fs::symlink(out.join("manifest"), out.join("riscv-emu/Cargo.toml"))
        .expect("link");
    assert!(refused(&folder(&out)).contains("has no Cargo.toml"));
    // The reference solutions are never the folder.
    let reference = std::env::temp_dir().join(format!("learn-laptop-ref-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&reference);
    let crate_in = reference.join(".reference/riscv-emu");
    std::fs::create_dir_all(&crate_in).expect("dir");
    std::fs::write(
        crate_in.join("Cargo.toml"),
        "[package]\nname = \"riscv-emu\"\n",
    )
    .expect("m");
    assert_eq!(
        refused(&folder(&reference.join(".reference"))),
        NOT_THE_REFERENCE
    );
    for dir in [empty, other, linked, elsewhere, out, reference] {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn one_run_at_a_time() {
    let _fx = fixture();
    let dir = builds("busy");
    let runner = runner(Duration::from_secs(5), OUTPUT_KEPT);
    let laptop = Laptop::new(&runner, folder(&dir));
    let held = runner.busy.lock().expect("lock");
    let run = laptop.run(Tool::RunTests, &spot(), "");
    assert!(!run.ran);
    assert_eq!(run.output, BUSY);
    drop(held);
    assert!(laptop.run(Tool::RunTests, &spot(), "").ran);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_check_is_taken_only_in_its_one_shape() {
    let build = learn_content::build("riscv").expect("riscv");
    assert_eq!(
        check_args(&build, "m1_decode"),
        Some(vec!["test".into(), "--test".into(), "m1_decode".into()])
    );
    assert_eq!(check_args(&build, "m9_nothing"), None);
    let mut odd = build.clone();
    for check in [
        "cargo test --test m1_decode -- --nocapture",
        "cargo test --test m2_arithmetic",
        "sh -c 'cargo test --test m1_decode'",
        "cargo test",
        "",
    ] {
        check.clone_into(&mut odd.milestones[0].check);
        assert_eq!(check_args(&odd, "m1_decode"), None, "{check}");
    }
    // Every build's milestones have the shape, or no check at all.
    for id in [
        "riscv",
        "matmul",
        "platform",
        "table-log",
        "query-engine",
        "stream-log",
    ] {
        let Some(build) = learn_content::build(id) else {
            continue;
        };
        for milestone in &build.milestones {
            assert!(
                milestone.check.is_empty() || check_args(&build, &milestone.id).is_some(),
                "{id} {}: {}",
                milestone.id,
                milestone.check
            );
        }
    }
    assert_eq!(
        package_name("[dependencies]\nname = \"x\"\n[package]\nname = \"riscv-emu\"\n").as_deref(),
        Some("riscv-emu")
    );
    assert_eq!(package_name("[workspace]\nmembers = []\n"), None);
}

#[test]
fn the_folder_is_set_once_and_checked() {
    let _fx = fixture();
    let dir = std::env::temp_dir().join(format!("learn-laptop-local-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let builds = builds("local");
    let local = Local::with(
        Service::open(&dir.join("learn.sqlite3")),
        runner(Duration::from_secs(20), OUTPUT_KEPT),
    );
    let no_model = || -> Result<MistralTutor, String> { panic!("no model is asked") };
    let answer = |cmd: &str, args: Value| local.answer(cmd, args, Provider::Mistral, no_model);
    let panel = answer("learn_tutor_panel", json!({"spot": spot()})).expect("panel");
    assert_eq!(panel["builds_folder"], "");
    assert_eq!(panel["tools"][1]["available"], false);
    assert_eq!(panel["tools"][1]["why"], SET_THE_FOLDER);
    for wrong in ["relative", "/no/such/folder"] {
        assert!(answer("learn_builds_folder", json!({"folder": wrong})).is_err());
    }
    let saved = answer("learn_builds_folder", json!({"folder": folder(&builds)})).expect("set");
    assert_eq!(saved, json!(folder(&builds)));
    let panel = answer("learn_tutor_panel", json!({"spot": spot()})).expect("panel");
    assert_eq!(panel["builds_folder"], json!(folder(&builds)));
    assert_eq!(panel["tools"][1]["tool"], "run_tests");
    assert_eq!(panel["tools"][1]["available"], true);
    // The plain commands answer as on the server.
    let home = answer("learn_home", json!({"today": "2026-12-08"})).expect("home");
    assert_eq!(home["next"]["lesson"], "bits.binary");
    assert!(answer("learn_nothing", json!({})).is_err());
    // Unset again.
    assert_eq!(
        answer("learn_builds_folder", json!({"folder": "  "})).expect("unset"),
        json!("")
    );
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(builds);
}

#[test]
fn the_tutor_runs_the_check_and_still_filters_what_it_says() {
    let _fx = fixture();
    let dir = std::env::temp_dir().join(format!("learn-laptop-tutor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let builds = builds("tutor");
    mode(&builds, "fail");
    let local = Local::with(
        Service::open(&dir.join("learn.sqlite3")),
        runner(Duration::from_secs(20), OUTPUT_KEPT),
    );
    local
        .answer(
            "learn_builds_folder",
            json!({"folder": folder(&builds)}),
            Provider::Mistral,
            || panic!("no model"),
        )
        .expect("set");
    let (url, server) = this_is_giedrius_mistral::fake::serve(
        [
            json!({"tool": "run_tests", "what": "m1_decode --release --features evil"}),
            // Code in a hint is sent back...
            json!({"say": "```rust\nfn decode(w: u32) -> u32 {\n    w & 0x7f\n}\nlet a = 1;\n```"}),
            // ...and words come instead.
            json!({"say": "Which field of the word does the failing test read first?"}),
        ]
        .iter()
        .map(|a| (200, this_is_giedrius_mistral::fake::chat(&a.to_string())))
        .collect(),
    );
    let ask = json!({"spot": spot(), "mode": "hint", "text": "why does it fail?"});
    let reply = local
        .answer(
            "learn_tutor_ask",
            json!({"ask": ask, "today": "2026-12-09"}),
            Provider::Mistral,
            move || {
                let client = this_is_giedrius_mistral::Mistral::local(
                    this_is_giedrius_secrets::Secret::new("k".into()),
                    &url,
                    Duration::from_secs(5),
                )
                .map_err(|e| this_is_giedrius_mistral::message(&e))?;
                Ok(MistralTutor {
                    client: client.attempts(1),
                    model: "m".into(),
                })
            },
        )
        .expect("a reply");
    let seen = server.join().expect("the stand-in");
    assert_eq!(seen.len(), 3);
    let run = &reply["tools"][0];
    assert_eq!(run["tool"], "run_tests");
    assert_eq!(run["asked"], "cargo test --test m1_decode");
    assert_eq!(run["ran"], true);
    assert_eq!(run["passed"], false);
    let output = run["output"].as_str().expect("output");
    assert!(output.contains("exit status 3"));
    assert!(output.contains("args: test --test m1_decode\n"), "{output}");
    assert!(!output.contains("evil") && !output.contains("release"));
    // The model saw the run, and its code did not reach the owner.
    assert!(seen[1].body.contains("exit status 3"));
    assert_eq!(reply["ran_nothing"], false);
    assert_eq!(reply["rung"], "question");
    assert!(
        reply["text"]
            .as_str()
            .is_some_and(|t| t.starts_with("Which field") && !t.contains("0x7f"))
    );
    // The limiter is the tutor's: it counted this question.
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(builds);
}

/// Stop what the stand-in left behind: processes this test started.
fn stop_left(builds: &Path) {
    if let Ok(pid) = std::fs::read_to_string(builds.join("riscv-emu/left.pid")) {
        let _ = Command::new("/bin/kill")
            .args(["-s", "KILL", pid.trim()])
            .status();
    }
    // The rest of its group, which is still there while any of it is.
    if let Ok(group) = std::fs::read_to_string(builds.join("riscv-emu/group.pid")) {
        let _ = Command::new("/bin/kill")
            .args(["-s", "KILL", "--", &format!("-{}", group.trim())])
            .status();
    }
}

#[test]
fn something_left_holding_the_output_is_said_and_not_waited_for() {
    let _fx = fixture();
    let dir = builds("leave");
    mode(&dir, "leave");
    let runner = runner(Duration::from_secs(20), OUTPUT_KEPT);
    let laptop = Laptop::new(&runner, folder(&dir));
    let start = Instant::now();
    let run = laptop.run(Tool::RunTests, &spot(), "");
    // The grace, not the five seconds of what was left.
    assert!(
        start.elapsed() < Duration::from_secs(4),
        "{:?}",
        start.elapsed()
    );
    assert!(run.ran && run.passed, "{run:?}");
    let header = run.output.lines().next().expect("header");
    assert!(header.contains("exit status 0."), "{header}");
    assert!(header.contains("Something the tests started is still running"));
    assert!(run.output.contains("args: test --test m1_decode"));
    // The lock is not held: the next run starts at once.
    mode(&dir, "");
    let next = laptop.run(Tool::RunTests, &spot(), "");
    assert!(
        next.ran && !next.output.contains("still running"),
        "{next:?}"
    );
    stop_left(&dir);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_group_that_could_not_be_stopped_is_said() {
    let _fx = fixture();
    let dir = builds("nokill");
    mode(&dir, "sleep");
    let runner = Runner {
        kill: PathBuf::from("/nowhere/kill"),
        ..runner(Duration::from_secs(1), OUTPUT_KEPT)
    };
    let start = Instant::now();
    let run = Laptop::new(&runner, folder(&dir)).run(Tool::RunTests, &spot(), "");
    // The limit and the grace, no more.
    assert!(
        start.elapsed() < Duration::from_secs(6),
        "{:?}",
        start.elapsed()
    );
    let header = run.output.lines().next().expect("header");
    assert!(header.contains("stopped after 1 s"), "{header}");
    assert!(header.contains("could not stop everything the run started"));
    // The sleep it started holds the output: left, and said.
    assert!(header.contains("still running"), "{header}");
    assert!(runner.busy.try_lock().is_ok());
    stop_left(&dir);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ignored_tests_are_said() {
    let _fx = fixture();
    let dir = builds("ignored");
    mode(&dir, "ignored");
    let runner = runner(Duration::from_secs(20), OUTPUT_KEPT);
    let run = Laptop::new(&runner, folder(&dir)).run(Tool::RunTests, &spot(), "");
    assert!(run.passed);
    let header = run.output.lines().next().expect("header");
    assert!(
        header.ends_with("2 ignored tests in the check did not run."),
        "{header}"
    );
    assert_eq!(run.asked, "cargo test --test m1_decode");
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(
        ignored("test result: ok. 1 passed; 0 failed; 0 ignored;"),
        0
    );
    assert_eq!(
        ignored(
            "test result: ok. 1 passed; 1 ignored\nx\ntest result: FAILED. 0 passed; 3 ignored;"
        ),
        4
    );
}

#[test]
fn only_the_reference_folder_itself_is_refused() {
    assert!(names_reference(Path::new(
        "/Users/me/code/.reference/riscv-emu"
    )));
    assert!(names_reference(Path::new("/Users/me/code/.REFERENCE")));
    assert!(!names_reference(Path::new("/Users/me/.reflex/builds")));
    assert!(!names_reference(Path::new("/Users/me/.references-old")));
}

#[test]
fn the_home_folder_is_written_as_a_tilde() {
    let home = home_from(Some("/Users/me/".into())).expect("home");
    assert_eq!(home, PathBuf::from("/Users/me"));
    assert_eq!(home_from(Some("/".into())), None);
    assert_eq!(home_from(Some("relative".into())), None);
    assert_eq!(
        shown_from(Path::new("/Users/me/code/riscv-emu"), Some(&home)),
        "~/code/riscv-emu"
    );
    assert_eq!(
        masked(
            "Compiling riscv-emu (/Users/me/code/riscv-emu) /Users/meg/x /Users/me",
            Some(&home)
        ),
        "Compiling riscv-emu (~/code/riscv-emu) /Users/meg/x ~"
    );
    assert_eq!(masked("no home here", None), "no home here");
}

/// A tutor on the stand-in Mistral at `url`.
fn mistral_at(url: String) -> impl FnOnce() -> Result<MistralTutor, String> {
    move || {
        let client = this_is_giedrius_mistral::Mistral::local(
            this_is_giedrius_secrets::Secret::new("k".into()),
            &url,
            Duration::from_secs(5),
        )
        .map_err(|e| this_is_giedrius_mistral::message(&e))?;
        Ok(MistralTutor {
            client: client.attempts(1),
            model: "m".into(),
        })
    }
}

#[test]
fn a_run_is_started_only_with_time_for_it_and_kept_when_no_answer_comes() {
    let _fx = fixture();
    let dir = std::env::temp_dir().join(format!("learn-laptop-deadline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let builds = builds("deadline");
    let today = "2026-12-09";
    let chat = |a: serde_json::Value| (200, this_is_giedrius_mistral::fake::chat(&a.to_string()));
    let ask = json!({"ask": {"spot": spot(), "mode": "hint", "text": ""}, "today": today});
    // A limit longer than the question's deadline: never started.
    let slow = Local::with(
        Service::open(&dir.join("slow.sqlite3")),
        runner(Duration::from_secs(61), OUTPUT_KEPT),
    );
    slow.answer(
        "learn_builds_folder",
        json!({"folder": folder(&builds)}),
        Provider::Mistral,
        || panic!("no model"),
    )
    .expect("set");
    let (url, server) = this_is_giedrius_mistral::fake::serve(vec![
        chat(json!({"tool": "run_tests", "what": "m1_decode"})),
        chat(json!({"say": "Which test do you expect to fail?"})),
    ]);
    let reply = slow
        .answer(
            "learn_tutor_ask",
            ask.clone(),
            Provider::Mistral,
            mistral_at(url),
        )
        .expect("reply");
    server.join().expect("stand-in");
    assert_eq!(reply["tools"][0]["ran"], false);
    assert_eq!(
        reply["tools"][0]["output"],
        learn_core::tutor::tools::NO_TIME
    );

    // It ran, then the model failed: the run is kept and shown.
    let local = Local::with(
        Service::open(&dir.join("learn.sqlite3")),
        runner(Duration::from_secs(20), OUTPUT_KEPT),
    );
    local
        .answer(
            "learn_builds_folder",
            json!({"folder": folder(&builds)}),
            Provider::Mistral,
            || panic!("no model"),
        )
        .expect("set");
    mode(&builds, "fail");
    let (url, server) = this_is_giedrius_mistral::fake::serve(vec![
        chat(json!({"tool": "run_tests", "what": "m1_decode"})),
        (500, "{}".into()),
    ]);
    let why = local
        .answer("learn_tutor_ask", ask, Provider::Mistral, mistral_at(url))
        .expect_err("no answer");
    server.join().expect("stand-in");
    assert!(why.contains(learn_core::tutor::RUN_KEPT), "{why}");
    let panel = local
        .answer(
            "learn_tutor_panel",
            json!({"spot": spot()}),
            Provider::Mistral,
            || panic!("no model"),
        )
        .expect("panel");
    let run = &panel["log"][0]["reply"]["tools"][0];
    assert_eq!(run["ran"], true);
    assert_eq!(run["asked"], "cargo test --test m1_decode");
    assert!(
        run["output"]
            .as_str()
            .is_some_and(|o| o.contains("exit status 3"))
    );
    assert_eq!(panel["rung"], serde_json::Value::Null);
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(builds);
}
