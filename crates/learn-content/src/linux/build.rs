//! The course's build: a container runtime.
//!
//! The starter crate and its tests are in `learn/builds/container-runtime`,
//! and a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/container-runtime`. The tests that start real
//! containers need root or unprivileged user namespaces and skip
//! themselves elsewhere; the reference's README says which of them have
//! never been run.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "container".to_owned(),
        title: "A container runtime".to_owned(),
        about: "Write what `docker run` does underneath: a runtime in Rust that starts a command in its own namespaces, on its own root filesystem, inside a cgroup that limits it, with an init that collects its children.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/container-runtime".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure("start_ms", "Start of a container, median", "ms", true),
            measure(
                "oom_mib",
                "Memory reached under a 64 MiB limit",
                "MiB",
                false,
            ),
            measure(
                "cpu_share",
                "Share of a core under --cpus 0.5",
                "%",
                false,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write a container runtime.

The command is called `box`, and it does what Docker's `runc` does when a container starts. It makes new PID, mount, UTS, IPC and network namespaces, gives the command a root filesystem of its own, puts it in a cgroup that limits its memory, its processor time and its number of processes, and looks after it as an init must. When you are done, this works:

```bash
sudo ./target/debug/box run --rootfs rootfs --bind-ro /usr:/usr --memory 64M -- /bin/sh
```

The shell it starts is PID 1, sees only its own processes, has its own hostname and no network, and is killed with status 137 when it takes more memory than you allowed.

It is Rust with one dependency, `libc`, for the system calls the standard library does not offer. About a thousand lines of it are yours to write.

**Why it is worth building**

Every lesson of this course is one part of it: the exit statuses of the shell, links and permissions, signals and zombies, the system calls themselves, the memory a limit counts, systemd's cgroups, the namespaces, `/proc` and `/sys`. The kernel has no such thing as a container. It has a handful of system calls that each hide a part of the machine from a process, and after this build you will have made every one of them yourself and seen what it hides. When a container at work is killed with 137, ignores `SIGTERM`, fills up with zombies or cannot see a mount, you will know which call is behind it.

It is also real systems work to show: an archive format read by hand, an archive unpacked without trusting it, `unsafe` kept to one small module with its rule written down, and a kernel interface driven directly and tested.

**How to start**

The starter is in this repository, in `learn/builds/container-runtime`. Copy it into a new repository of your own on a Linux machine, so that the build is yours from its first commit:

```bash
cp -r learn/builds/container-runtime ~/code/container-runtime
```

```bash
cd ~/code/container-runtime && git init && cargo test --test m1_spec
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each milestone; open `src/spec.rs` beside `tests/m1_spec.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the conventions, the manual pages to keep open, how to make a root filesystem, how to run the tests that need root, and how to take the measurements.

**Where it runs**

Milestones 1 to 6 run on any Linux machine as an ordinary user. The server you reach over ssh is fine. macOS cannot run any of this: namespaces and cgroups are Linux's.

Milestones 7 and 8 start real containers, and that needs root, or a kernel that lets an ordinary user make user namespaces. Where neither is there, each of their container tests prints `skipped: needs root or unprivileged user namespaces (see README)` and passes, and the milestone is not done. Do those two in a Linux virtual machine that you can throw away: until your runtime is right, it makes its mistakes as root. On your Mac, Lima, Multipass and UTM are three free ways to run one.

> The container tests of milestones 7 and 8 were written on a machine where they could not run, so nobody has run them yet. They were written from the manual pages and checked by reading. If one of them demands something the kernel does not do, the test is wrong and you are not; the README says what to do then.

**The rules**

1. **Write it yourself.** Do not copy from another runtime and do not have an assistant write the code. Ask for an explanation of an error message, a manual page or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them, with the one exception named above. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes with nothing skipped and all the earlier ones still pass. Then tick it here.
3. **Record your measurements here.** Write your prediction in the note before you measure, then the number, the machine and the kernel. A number you did not predict cannot surprise you.
4. **Publish it with a write-up.** Push the repository when all eight pass, write its README for a stranger (what it is, the order of the calls and why, what it does not isolate, one decision you would defend, your numbers beside your predictions), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**What to measure**

All three need milestone 8 and a release build. The README has the exact commands and the root filesystem they use.

What a container costs to start. The starter's `examples/startup` runs a command two hundred times and prints the median in milliseconds: once for `/bin/true` alone, once for `box run … -- /bin/true`. Record the second, with the first in the note. Then find out which namespace or mount the time goes to.

The memory at which a limit kills. `hog`, which comes with the starter, takes memory a mebibyte at a time and prints how far it got. Run it under `--memory 64M` and record the last number it prints. It will not be 64: say first how far below it will stop, and afterwards what else the cgroup was charged for.

The share of a core under `--cpus 0.5`. `burn`, also in the starter, spins for ten seconds of the clock and prints the processor time it was given as a percentage. Record it, then run two of them in one container and predict what each will print.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_spec",
            "The command line",
            "Write `spec`: `parse_size` for `256M`, `parse_cpus` for `1.5`, and `parse_args`, which turns `run --rootfs DIR --memory 256M -- CMD ARGS` into a `Spec` or into a usage error that names what was wrong. Then `main_with`, so that `box help` answers and a bad command line exits with 2.

Everything here is pure: text in, a value out. The tests give sizes that overflow, core counts that floating point gets wrong, options given twice, values that are missing, and a command that itself has `--` in it.

It rests on lesson 1, the shell. Afterwards you know what a program is handed when it starts, what `--` is for, and why 2, 125, 126 and 127 are the exit statuses they are. In Rust you will have used enums that carry data, an exhaustive `match`, and arithmetic that checks for overflow.",
        ),
        milestone(
            "m2_cgroup",
            "A cgroup and its limits",
            "Write `cgroup`: the exact text of `memory.max`, `memory.swap.max`, `cpu.max` and `pids.max` for a set of limits, the counters of `memory.events`, and a `Cgroup` that is made, limited, filled, killed and removed with nothing but file operations.

Most tests use a plain directory, because the interface of a cgroup is files. Three use a real one, and find it when you run the file inside a scope of your own systemd:

```bash
systemd-run --user --scope -p Delegate=yes cargo test --test m2_cgroup
```

One of them lets a program run into a memory limit and checks that the kernel killed it and counted it.

It rests on lesson 8 for cgroups, lesson 7 for systemd's scopes and lesson 5 for what a memory limit counts. Afterwards you know that a cgroup is a directory, how a parent hands its controllers down, and why a limit on memory is only a limit on speed until swap is limited too.",
        ),
        milestone(
            "m3_tar",
            "A tar archive by hand",
            "Write `tar`: read and write the ustar format. A header is 512 bytes with a name, octal numbers, a type and a checksum; the data follows, padded to whole blocks; two blocks of zeros end the archive.

The tests build headers byte by byte, damage them, cut archives short, and use names too long for the name field. The last ones hand your archive to the machine's `tar` and read back what it wrote.

It rests on lesson 2, files and inodes. Afterwards you know that an image layer is a plain archive, and that a file's name, mode, owner and link are fields beside its data and not part of it. In Rust: slices of fixed size, `try_into`, and errors as an enum.",
        ),
        milestone(
            "m4_layers",
            "Layers and whiteouts",
            "Write `layer`: unpack a stack of archives into a directory, the lowest first. A member named `.wh.NAME` removes `NAME` from the layers below, and `.wh..wh..opq` empties its directory, as the OCI image specification says.

An archive comes from somebody else, so half the tests are attacks: an absolute path, a `..`, a file written through a symbolic link that points out of the directory, a hard link to a file outside it. Nothing may be written or removed outside the root.

It rests on lesson 2 again: hard links, symbolic links and permissions are the whole difficulty. Afterwards you know what an image is, why a deleted file still takes room in it, and how to unpack an archive you do not trust.",
        ),
        milestone(
            "m5_mounts",
            "The plan of mounts",
            "Write `mounts`: from a `Spec`, the exact list of `mount(2)` calls that make a container's root filesystem, each with its source, target, type, flags and options, in order. The root itself, or an overlay over it; `/proc`; a small `/dev` in memory with six device files bound in; `/dev/shm`; the binds asked for.

Nothing is mounted here. The plan is a value, so it is tested to the last flag on a machine where mounting is not allowed, and milestone 8 only has to carry it out.

It rests on lesson 8 for the mount namespace and lesson 10 for `/proc` and `/dev`. Afterwards you know why the first call makes every mount private, why a directory is bound onto itself before it can become a root, in which order an overlay wants its lower directories, and why a read-only bind takes two calls.",
        ),
        milestone(
            "m6_init",
            "The duties of an init",
            "Write `init`, and the first wrappers in `sys`: `fork`, the signal mask, `sigwait`, `waitpid`, `kill`. `box init -- COMMAND` runs the command as its child, collects every child that ends, passes signals on, and exits as the command did, with 128 plus the signal's number if a signal killed it.

No namespace is needed: the tests make `box` a child subreaper with `prctl`, so that orphans come to it as they come to PID 1. They orphan processes on purpose and look for zombies, send each signal, and check that the command starts with no signal blocked.

It rests on lesson 3, processes and signals, and lesson 4, system calls. Afterwards you know what a zombie is and who has to collect it, why `SIGTERM` does nothing to a careless PID 1, and what `fork`, `exec` and `wait` each do. This is the first `unsafe` you write, and `sys` has the rule it keeps.",
        ),
        milestone(
            "m7_namespaces",
            "Namespaces",
            "Write `container::run` for a container that keeps the host's files: `unshare` for the PID namespace, the ID maps of a user namespace, the fork that makes PID 1, a pipe that holds the child back until the runtime is ready, then in the child the other namespaces, a `/proc` of its own and the hostname.

The container tests need root or unprivileged user namespaces, and skip themselves in one line where they have neither. The README says where to run them and how:

```bash
cargo test --test m7_namespaces --config \"target.'cfg(unix)'.runner = 'sudo'\"
```

They check from inside that the command is PID 1 and sees no other process, that only a loopback interface exists, that the hostname is the container's and the host kept its own, and from outside that a signal sent to `box` reaches the command.

It rests on lesson 8, namespaces, with lesson 9 for the network and lesson 10 for `/proc`. Afterwards you know what each namespace hides, and why the runtime must make one of them and the container another.",
        ),
        milestone(
            "m8_run",
            "The root filesystem, and the whole run",
            "Finish `container::run`: make the cgroup of milestone 2 and put the container in it before it runs anything, carry out the plan of milestone 5 in the container's mount namespace, and enter the new root with `pivot_root`.

These tests need root as well:

```bash
cargo test --test m8_run --config \"target.'cfg(unix)'.runner = 'sudo'\"
```

They put a root filesystem together from the machine's own programs and check that the container sees it and nothing else, that `/dev` holds exactly what the plan says, that a read-only bind refuses a write, that an overlay leaves the directory below it untouched, that nothing stays mounted on the host, and that a program which takes more memory than its limit is killed with 137.

It rests on the whole course, and on lesson 8 most of all. Afterwards the command at the top of this page works, and you can say what Docker does when it starts a container, call by call.",
        ),
    ]
}

fn milestone(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        check: format!("cargo test --test {id}"),
        done_at: String::new(),
    }
}

fn measure(id: &str, label: &str, unit: &str, lower_is_better: bool) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        lower_is_better,
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter(build: &Build) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(&build.path)
    }

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "container");
        assert!(!build.title.is_empty() && !build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        // What the owner does is the app's to fill in.
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter(&build);
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            "README.md",
            "src/lib.rs",
            "src/main.rs",
            "src/sys.rs",
            "tests/common/mod.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }

        assert_eq!(build.milestones.len(), 8);
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty(), "{id} has no title");
            assert!(!milestone.body.is_empty(), "{id} says nothing");
            assert!(
                milestone.body.contains("lesson"),
                "{id} does not say which lesson it rests on"
            );
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            let test = milestone
                .check
                .strip_prefix("cargo test --test ")
                .unwrap_or_else(|| panic!("{id}: its check runs no test file"));
            assert!(
                test.starts_with(&format!("m{}_", at + 1)),
                "{id} is out of order"
            );
            assert!(
                starter.join("tests").join(format!("{test}.rs")).is_file(),
                "{id}: the starter has no tests/{test}.rs"
            );
        }

        // And no test file is left without a milestone.
        let test_files = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "rs"))
            .count();
        assert_eq!(test_files, build.milestones.len());
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        assert!((2..=4).contains(&build.measures.len()));
        let mut ids = BTreeSet::new();
        for measure in &build.measures {
            assert!(ids.insert(&measure.id), "{} is there twice", measure.id);
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
        }
        // The start time is the one where less is better. The other two
        // are compared with a prediction, not with each other.
        let lower: Vec<_> = build
            .measures
            .iter()
            .filter(|m| m.lower_is_better)
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(lower, ["start_ms"]);
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for text in texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                !text.lines().any(|line| line.starts_with('|')),
                "a table in: {text}"
            );
            assert!(!text.contains("]("), "a link in: {text}");
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
        }
        // The brief names what it must: the starter, the first command,
        // the tools of the measurements, what a skipped test prints, and
        // the reference to leave alone.
        for needed in [
            "learn/builds/container-runtime",
            "cargo test --test m1_spec",
            "examples/startup",
            "`hog`",
            "`burn`",
            "skipped: needs root or unprivileged user namespaces (see README)",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
    }

    #[test]
    fn the_skip_line_is_the_one_the_tests_print() {
        // The page quotes the line; the starter's tests print it.
        let common = std::fs::read_to_string(starter(&project()).join("tests/common/mod.rs"))
            .expect("the starter's shared test code");
        assert!(
            common.contains("skipped: needs root or unprivileged user namespaces (see README)")
        );
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("container").expect("the build is ready");
        assert_eq!(build.course, "linux");
        assert_eq!(build.course_title, "Fluent Linux");
        assert_eq!(build.path, "learn/builds/container-runtime");
        let starter = starter(&build);
        for tool in ["examples/startup.rs", "src/bin/hog.rs", "src/bin/burn.rs"] {
            assert!(starter.join(tool).is_file(), "the starter has no {tool}");
        }
    }
}
