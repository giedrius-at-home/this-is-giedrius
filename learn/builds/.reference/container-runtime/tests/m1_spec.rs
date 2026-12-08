//! Milestone 1: the command line, parsed into a specification.
//!
//! Run with `cargo test --test m1_spec`.

mod common;

use std::path::PathBuf;

use common::{code, err, out, run_box};
use container_runtime::spec::{
    Bind, DEFAULT_CGROUP_PARENT, DEFAULT_HOSTNAME, Invocation, Limits, Spec, USAGE, UsageError,
    parse_args, parse_cpus, parse_size,
};

/// The spec of `run` with these arguments; they must be accepted.
fn run(args: &[&str]) -> Spec {
    let mut all = vec!["run"];
    all.extend_from_slice(args);
    match parse_args(&all) {
        Ok(Invocation::Run(spec)) => spec,
        other => panic!("box {all:?} should be a run, but is {other:?}"),
    }
}

/// The error of `run` with these arguments; they must be refused.
fn refused(args: &[&str]) -> UsageError {
    let mut all = vec!["run"];
    all.extend_from_slice(args);
    match parse_args(&all) {
        Err(error) => error,
        Ok(invocation) => panic!("box {all:?} should be refused, but is {invocation:?}"),
    }
}

fn bad(option: &str, value: &str) -> UsageError {
    UsageError::BadValue {
        option: option.to_owned(),
        value: value.to_owned(),
    }
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

// Sizes.

#[test]
fn a_size_is_bytes_or_has_a_binary_suffix() {
    assert_eq!(parse_size("1"), Some(1));
    assert_eq!(parse_size("1048576"), Some(1_048_576));
    assert_eq!(parse_size("512K"), Some(512 * 1024));
    assert_eq!(parse_size("256M"), Some(268_435_456));
    assert_eq!(parse_size("1G"), Some(1_073_741_824));
    assert_eq!(parse_size("64k"), Some(65_536), "a suffix in lower case");
    assert_eq!(parse_size("64m"), Some(67_108_864));
    assert_eq!(parse_size("2g"), Some(2_147_483_648));
    assert_eq!(
        parse_size("007M"),
        Some(7 << 20),
        "leading zeros are digits"
    );
}

#[test]
fn a_size_is_nothing_but_digits_and_one_suffix() {
    for text in [
        "", "M", "256MB", "1Gi", "1.5G", "-1", "+5", "+5M", " 5", "5 ", "5 M", "0x10", "1e3", "１",
        "256T",
    ] {
        assert_eq!(parse_size(text), None, "{text:?} is not a size");
    }
}

#[test]
fn a_size_of_zero_is_refused() {
    assert_eq!(parse_size("0"), None);
    assert_eq!(parse_size("0M"), None);
    assert_eq!(parse_size("000"), None);
}

#[test]
fn a_size_must_fit_in_64_bits() {
    // 2⁶⁴ − 1 fits; 2⁶⁴ does not.
    assert_eq!(parse_size("18446744073709551615"), Some(u64::MAX));
    assert_eq!(parse_size("18446744073709551616"), None);
    // 2³⁴ G is 2⁶⁴ bytes: the multiplication overflows.
    assert_eq!(parse_size("17179869183G"), Some(17_179_869_183 << 30));
    assert_eq!(parse_size("17179869184G"), None);
    assert_eq!(parse_size("18446744073709551615K"), None);
}

// Cores.

#[test]
fn cpus_are_counted_in_thousandths() {
    assert_eq!(parse_cpus("1"), Some(1000));
    assert_eq!(parse_cpus("2"), Some(2000));
    assert_eq!(parse_cpus("1.5"), Some(1500));
    assert_eq!(parse_cpus("0.5"), Some(500));
    assert_eq!(parse_cpus("0.25"), Some(250));
    assert_eq!(parse_cpus("0.125"), Some(125));
    assert_eq!(parse_cpus("16.0"), Some(16_000));
    assert_eq!(parse_cpus("01.50"), Some(1500));
}

#[test]
fn cpus_are_exact_where_floating_point_is_not() {
    // In an f64, 0.29 × 1000 is 289.99999999999994 and 1.005 × 1000 is
    // 1004.9999999999999: cut off, both come out one too small.
    assert_eq!(parse_cpus("0.29"), Some(290));
    assert_eq!(parse_cpus("1.005"), Some(1005));
    assert_eq!(parse_cpus("0.57"), Some(570));
    assert_eq!(parse_cpus("8.2"), Some(8200));
}

#[test]
fn cpus_are_digits_a_point_and_up_to_three_digits() {
    for text in [
        "", ".", ".5", "1.", "1.2345", "1e3", "-1", "+1", " 1", "1 ", "1,5", "1.5.0", "0x1", "one",
        "1.5x",
    ] {
        assert_eq!(parse_cpus(text), None, "{text:?} is not a count of cores");
    }
}

#[test]
fn cpus_below_a_hundredth_are_refused() {
    // The kernel takes no quota under 1 ms, which in the period of
    // 100 ms is a hundredth of a core.
    assert_eq!(parse_cpus("0.01"), Some(10));
    assert_eq!(parse_cpus("0.009"), None);
    assert_eq!(parse_cpus("0.001"), None);
    assert_eq!(parse_cpus("0"), None);
    assert_eq!(parse_cpus("0.0"), None);
    assert_eq!(parse_cpus("0.000"), None);
}

#[test]
fn cpus_must_fit_in_32_bits() {
    assert_eq!(parse_cpus("4294967.295"), Some(u32::MAX));
    assert_eq!(parse_cpus("4294967.296"), None);
    assert_eq!(parse_cpus("4294968"), None);
    assert_eq!(parse_cpus("99999999999999999999"), None);
}

// The command line of `run`.

#[test]
fn a_bare_run_has_the_defaults() {
    let expected = Spec {
        rootfs: None,
        overlay: None,
        binds: Vec::new(),
        hostname: "box".to_owned(),
        limits: Limits {
            memory: None,
            cpu_millis: None,
            pids: None,
        },
        cgroup_parent: PathBuf::from("/sys/fs/cgroup"),
        init: false,
        userns: false,
        command: words(&["/bin/sh"]),
    };
    assert_eq!(run(&["--", "/bin/sh"]), expected);
    assert_eq!(Spec::new(words(&["/bin/sh"])), expected);
    assert_eq!(DEFAULT_HOSTNAME, "box");
    assert_eq!(DEFAULT_CGROUP_PARENT, "/sys/fs/cgroup");
    assert!(expected.limits.is_empty());
}

#[test]
fn limits_are_empty_only_when_none_is_set() {
    assert!(Limits::default().is_empty());
    for limits in [
        Limits {
            memory: Some(1),
            ..Limits::default()
        },
        Limits {
            cpu_millis: Some(10),
            ..Limits::default()
        },
        Limits {
            pids: Some(1),
            ..Limits::default()
        },
    ] {
        assert!(!limits.is_empty(), "{limits:?} has a limit");
    }
}

#[test]
fn every_option_lands_in_the_spec() {
    let spec = run(&[
        "--rootfs",
        "/srv/rootfs",
        "--overlay",
        "/srv/scratch",
        "--hostname",
        "web-1.example",
        "--memory",
        "256M",
        "--cpus",
        "1.5",
        "--pids",
        "100",
        "--cgroup-parent",
        "/sys/fs/cgroup/mine",
        "--bind",
        "/data:/mnt/data",
        "--bind-ro",
        "/usr:/usr",
        "--init",
        "--userns",
        "--",
        "/bin/sh",
        "-c",
        "echo hi",
    ]);
    let expected = Spec {
        rootfs: Some(PathBuf::from("/srv/rootfs")),
        overlay: Some(PathBuf::from("/srv/scratch")),
        binds: vec![
            Bind {
                source: PathBuf::from("/data"),
                target: PathBuf::from("/mnt/data"),
                read_only: false,
            },
            Bind {
                source: PathBuf::from("/usr"),
                target: PathBuf::from("/usr"),
                read_only: true,
            },
        ],
        hostname: "web-1.example".to_owned(),
        limits: Limits {
            memory: Some(268_435_456),
            cpu_millis: Some(1500),
            pids: Some(100),
        },
        cgroup_parent: PathBuf::from("/sys/fs/cgroup/mine"),
        init: true,
        userns: true,
        command: words(&["/bin/sh", "-c", "echo hi"]),
    };
    assert_eq!(spec, expected);
}

#[test]
fn options_may_come_in_any_order() {
    let one = run(&["--pids", "5", "--init", "--memory", "1G", "--", "true"]);
    let other = run(&["--memory", "1G", "--pids", "5", "--init", "--", "true"]);
    assert_eq!(one, other);
    assert_eq!(one.limits.pids, Some(5));
    assert!(one.init && !one.userns);
}

#[test]
fn a_relative_rootfs_is_kept_as_typed() {
    // Making it absolute needs the file system, and parsing is pure.
    let spec = run(&["--rootfs", "rootfs", "--", "true"]);
    assert_eq!(spec.rootfs, Some(PathBuf::from("rootfs")));
}

#[test]
fn everything_after_the_first_dashes_is_the_command() {
    let spec = run(&["--", "ls", "--rootfs", "/", "--", "--init", "-la"]);
    assert_eq!(
        spec.command,
        words(&["ls", "--rootfs", "/", "--", "--init", "-la"])
    );
    assert_eq!(spec.rootfs, None, "an option after -- is the command's");
    assert!(!spec.init);
}

#[test]
fn binds_keep_their_order_and_may_repeat() {
    let spec = run(&[
        "--rootfs",
        "/r",
        "--bind-ro",
        "/usr:/usr",
        "--bind",
        "/a:/x",
        "--bind-ro",
        "/lib:/lib",
        "--bind",
        "/a:/y",
        "--",
        "true",
    ]);
    let seen: Vec<(String, String, bool)> = spec
        .binds
        .iter()
        .map(|bind| {
            (
                bind.source.display().to_string(),
                bind.target.display().to_string(),
                bind.read_only,
            )
        })
        .collect();
    let expected = [
        ("/usr", "/usr", true),
        ("/a", "/x", false),
        ("/lib", "/lib", true),
        ("/a", "/y", false),
    ]
    .map(|(source, target, ro)| (source.to_owned(), target.to_owned(), ro));
    assert_eq!(seen, expected);
}

#[test]
fn there_must_be_a_command() {
    assert_eq!(refused(&[]), UsageError::NoCommand);
    assert_eq!(refused(&["--"]), UsageError::NoCommand);
    assert_eq!(refused(&["--rootfs", "/r"]), UsageError::NoCommand);
    assert_eq!(refused(&["--init", "--"]), UsageError::NoCommand);
}

#[test]
fn the_command_only_starts_after_the_dashes() {
    assert_eq!(
        refused(&["/bin/sh"]),
        UsageError::UnknownOption("/bin/sh".to_owned())
    );
    assert_eq!(
        refused(&["--init", "sh", "--", "true"]),
        UsageError::UnknownOption("sh".to_owned())
    );
}

#[test]
fn an_unknown_option_is_refused_as_typed() {
    assert_eq!(
        refused(&["--frobnicate", "--", "true"]),
        UsageError::UnknownOption("--frobnicate".to_owned())
    );
    assert_eq!(
        refused(&["-m", "1G", "--", "true"]),
        UsageError::UnknownOption("-m".to_owned())
    );
    assert_eq!(
        refused(&["--memory=1G", "--", "true"]),
        UsageError::UnknownOption("--memory=1G".to_owned()),
        "only the form with two arguments is understood"
    );
    assert_eq!(
        refused(&["--Init", "--", "true"]),
        UsageError::UnknownOption("--Init".to_owned())
    );
}

#[test]
fn an_option_without_its_value_is_refused() {
    for option in [
        "--rootfs",
        "--overlay",
        "--hostname",
        "--memory",
        "--cpus",
        "--pids",
        "--cgroup-parent",
        "--bind",
        "--bind-ro",
    ] {
        let missing = UsageError::MissingValue(option.to_owned());
        assert_eq!(refused(&[option]), missing, "{option} at the very end");
        assert_eq!(
            refused(&[option, "--", "true"]),
            missing,
            "{option} must not swallow the --"
        );
        assert_eq!(
            refused(&[option, "--init", "--", "true"]),
            missing,
            "{option} must not swallow another option"
        );
    }
}

#[test]
fn a_flag_takes_no_value() {
    assert_eq!(
        refused(&["--init", "yes", "--", "true"]),
        UsageError::UnknownOption("yes".to_owned())
    );
    assert_eq!(
        refused(&["--userns", "1", "--", "true"]),
        UsageError::UnknownOption("1".to_owned())
    );
}

#[test]
fn an_option_given_twice_is_refused() {
    let cases: [(&str, &[&str]); 9] = [
        ("--rootfs", &["--rootfs", "/a", "--rootfs", "/b"]),
        (
            "--overlay",
            &["--rootfs", "/a", "--overlay", "/s", "--overlay", "/t"],
        ),
        ("--hostname", &["--hostname", "a", "--hostname", "b"]),
        ("--memory", &["--memory", "1G", "--memory", "1G"]),
        ("--cpus", &["--cpus", "1", "--pids", "3", "--cpus", "2"]),
        ("--pids", &["--pids", "1", "--pids", "2"]),
        (
            "--cgroup-parent",
            &["--cgroup-parent", "/a", "--cgroup-parent", "/b"],
        ),
        ("--init", &["--init", "--init"]),
        ("--userns", &["--userns", "--init", "--userns"]),
    ];
    for (option, args) in cases {
        let mut args = args.to_vec();
        args.extend(["--", "true"]);
        assert_eq!(refused(&args), UsageError::Repeated(option.to_owned()));
    }
}

#[test]
fn a_bad_size_cpu_or_count_is_refused_with_its_text() {
    assert_eq!(
        refused(&["--memory", "lots", "--", "true"]),
        bad("--memory", "lots")
    );
    assert_eq!(
        refused(&["--memory", "0", "--", "true"]),
        bad("--memory", "0")
    );
    assert_eq!(
        refused(&["--cpus", "1.2345", "--", "true"]),
        bad("--cpus", "1.2345")
    );
    assert_eq!(refused(&["--cpus", "0", "--", "true"]), bad("--cpus", "0"));
    for count in ["0", "-3", "+3", "3.0", "many", "", "4294967296"] {
        assert_eq!(
            refused(&["--pids", count, "--", "true"]),
            bad("--pids", count)
        );
    }
    assert_eq!(
        run(&["--pids", "4294967295", "--", "true"]).limits.pids,
        Some(u32::MAX)
    );
}

#[test]
fn a_hostname_is_one_to_64_plain_bytes() {
    let longest = "a".repeat(64);
    assert_eq!(
        run(&["--hostname", &longest, "--", "true"]).hostname,
        longest
    );
    assert_eq!(
        run(&["--hostname", "Node-7.cluster", "--", "true"]).hostname,
        "Node-7.cluster"
    );
    let too_long = "a".repeat(65);
    for name in [
        "",
        too_long.as_str(),
        "two words",
        "under_score",
        "slash/y",
        "café",
        "tab\there",
    ] {
        assert_eq!(
            refused(&["--hostname", name, "--", "true"]),
            bad("--hostname", name),
            "{name:?} is not a hostname"
        );
    }
}

#[test]
fn an_empty_directory_name_is_refused() {
    for option in ["--rootfs", "--overlay", "--cgroup-parent"] {
        assert_eq!(refused(&[option, "", "--", "true"]), bad(option, ""));
    }
}

#[test]
fn a_bind_is_two_absolute_paths_and_one_colon() {
    for value in [
        "/usr",
        "/usr:",
        ":/usr",
        "usr:/usr",
        "/usr:usr",
        "/a:/b:ro",
        "/a:/b/../c",
        "/a:/..",
        "",
        ":",
    ] {
        for option in ["--bind", "--bind-ro"] {
            assert_eq!(
                refused(&["--rootfs", "/r", option, value, "--", "true"]),
                bad(option, value),
                "{value:?} is not a bind"
            );
        }
    }
    // Two dots inside a name are only a name.
    let spec = run(&["--rootfs", "/r", "--bind", "/a..b:/c..d", "--", "true"]);
    assert_eq!(spec.binds[0].target, PathBuf::from("/c..d"));
}

#[test]
fn an_overlay_or_a_bind_needs_a_root_filesystem() {
    assert_eq!(
        refused(&["--overlay", "/s", "--", "true"]),
        UsageError::NeedsRootfs("--overlay".to_owned())
    );
    assert_eq!(
        refused(&["--bind", "/a:/b", "--", "true"]),
        UsageError::NeedsRootfs("--bind".to_owned())
    );
    assert_eq!(
        refused(&["--bind-ro", "/a:/b", "--bind", "/c:/d", "--", "true"]),
        UsageError::NeedsRootfs("--bind-ro".to_owned()),
        "the first bind is the one named"
    );
    // The root filesystem may come after them.
    let spec = run(&["--bind", "/a:/b", "--rootfs", "/r", "--", "true"]);
    assert_eq!(spec.binds.len(), 1);
}

#[test]
fn errors_are_found_from_left_to_right() {
    assert_eq!(
        refused(&["--memory", "junk", "--frobnicate", "--", "true"]),
        bad("--memory", "junk")
    );
    assert_eq!(
        refused(&["--frobnicate", "--memory", "junk", "--", "true"]),
        UsageError::UnknownOption("--frobnicate".to_owned())
    );
    assert_eq!(
        refused(&["--overlay", "/s", "--pids"]),
        UsageError::MissingValue("--pids".to_owned()),
        "what needs the whole line is checked last"
    );
    assert_eq!(
        refused(&["--overlay", "/s"]),
        UsageError::NoCommand,
        "no command comes before the missing root filesystem"
    );
}

// The other subcommands.

#[test]
fn init_takes_a_command_and_no_options() {
    assert_eq!(
        parse_args(&["init", "--", "sleep", "5"]),
        Ok(Invocation::Init(words(&["sleep", "5"])))
    );
    assert_eq!(
        parse_args(&["init", "--", "sh", "--", "-x"]),
        Ok(Invocation::Init(words(&["sh", "--", "-x"])))
    );
    assert_eq!(parse_args(&["init"]), Err(UsageError::NoCommand));
    assert_eq!(parse_args(&["init", "--"]), Err(UsageError::NoCommand));
    assert_eq!(
        parse_args(&["init", "sleep", "5"]),
        Err(UsageError::UnknownOption("sleep".to_owned()))
    );
    assert_eq!(
        parse_args(&["init", "--init", "--", "true"]),
        Err(UsageError::UnknownOption("--init".to_owned()))
    );
}

#[test]
fn unpack_takes_a_directory_and_layers() {
    assert_eq!(
        parse_args(&["unpack", "rootfs", "base.tar", "app.tar"]),
        Ok(Invocation::Unpack {
            root: PathBuf::from("rootfs"),
            layers: vec![PathBuf::from("base.tar"), PathBuf::from("app.tar")],
        })
    );
    assert_eq!(
        parse_args(&["unpack"]),
        Err(UsageError::MissingArgument("DIR".to_owned()))
    );
    assert_eq!(
        parse_args(&["unpack", "rootfs"]),
        Err(UsageError::MissingArgument("LAYER".to_owned()))
    );
    assert_eq!(
        parse_args(&["unpack", "rootfs", "--force", "a.tar"]),
        Err(UsageError::UnknownOption("--force".to_owned()))
    );
}

#[test]
fn help_is_asked_for_in_three_ways() {
    for word in ["help", "--help", "-h"] {
        assert_eq!(parse_args(&[word]), Ok(Invocation::Help));
        assert_eq!(parse_args(&[word, "run"]), Ok(Invocation::Help));
    }
}

#[test]
fn the_first_word_must_be_a_subcommand() {
    let nothing: [&str; 0] = [];
    assert_eq!(parse_args(&nothing), Err(UsageError::NoSubcommand));
    assert_eq!(
        parse_args(&["start", "--", "true"]),
        Err(UsageError::UnknownSubcommand("start".to_owned()))
    );
    assert_eq!(
        parse_args(&["--rootfs", "/r", "run", "--", "true"]),
        Err(UsageError::UnknownSubcommand("--rootfs".to_owned())),
        "options belong after the subcommand"
    );
    assert_eq!(
        parse_args(&["Run", "--", "true"]),
        Err(UsageError::UnknownSubcommand("Run".to_owned()))
    );
}

#[test]
fn parse_args_takes_owned_strings_too() {
    let args: Vec<String> = words(&["run", "--hostname", "h", "--", "true"]);
    assert!(matches!(parse_args(&args), Ok(Invocation::Run(spec)) if spec.hostname == "h"));
}

#[test]
fn an_error_says_what_was_wrong_in_one_line() {
    let errors = [
        (UsageError::NoSubcommand, ""),
        (UsageError::UnknownSubcommand("start".to_owned()), "start"),
        (UsageError::UnknownOption("--frob".to_owned()), "--frob"),
        (UsageError::MissingValue("--pids".to_owned()), "--pids"),
        (bad("--memory", "lots"), "--memory"),
        (bad("--memory", "lots"), "lots"),
        (UsageError::Repeated("--cpus".to_owned()), "--cpus"),
        (UsageError::NeedsRootfs("--overlay".to_owned()), "--overlay"),
        (UsageError::NeedsRootfs("--overlay".to_owned()), "--rootfs"),
        (UsageError::NoCommand, "--"),
        (UsageError::MissingArgument("LAYER".to_owned()), "LAYER"),
    ];
    for (error, needed) in errors {
        let message = error.to_string();
        assert!(!message.is_empty(), "{error:?} says nothing");
        assert!(!message.contains('\n'), "{error:?} takes more than a line");
        assert!(
            message.contains(needed),
            "{error:?} should mention {needed:?}, but says {message:?}"
        );
    }
}

// The program.

#[test]
fn box_help_prints_the_usage_and_succeeds() {
    let output = run_box(&["help"]);
    assert_eq!(code(&output), 0);
    assert_eq!(out(&output), USAGE);
    assert_eq!(err(&output), "");
    for option in [
        "--rootfs",
        "--overlay",
        "--bind",
        "--bind-ro",
        "--hostname",
        "--memory",
        "--cpus",
        "--pids",
        "--cgroup-parent",
        "--init",
        "--userns",
    ] {
        assert!(USAGE.contains(option), "the usage leaves out {option}");
    }
}

#[test]
fn box_refuses_a_bad_command_line_with_status_2() {
    let output = run_box(&["run", "--memory", "lots", "--", "true"]);
    assert_eq!(code(&output), 2, "stderr: {}", err(&output));
    assert_eq!(out(&output), "", "nothing belongs on the standard output");
    let message = err(&output);
    let expected = format!("box: {}\n{USAGE}", bad("--memory", "lots"));
    assert_eq!(message, expected);

    let output = run_box(&[]);
    assert_eq!(code(&output), 2);
    assert!(err(&output).starts_with("box: "));
    assert!(err(&output).ends_with(USAGE));
}
