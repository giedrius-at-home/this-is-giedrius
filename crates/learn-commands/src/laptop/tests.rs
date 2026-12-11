//! The laptop's tools on a stand-in for cargo, in folders made for the
//! test: never a real build.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::sync::OnceLock;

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
  sleep) sleep 30 & echo $! > left.pid; sleep 30 ;;
  loud) i=0; while [ $i -lt 20000 ]; do i=$((i+1)); echo "line $i"; done ;;
esac
exit 0
"#;

/// The stand-in, written once before anything here runs it.
fn stub() -> &'static Path {
    static STUB_PATH: OnceLock<PathBuf> = OnceLock::new();
    STUB_PATH.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("learn-laptop-stub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("cargo");
        std::fs::write(&path, STUB).expect("stub");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
        path
    })
}

fn runner(limit: Duration, kept: usize) -> Runner {
    Runner {
        program: stub().to_path_buf(),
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
