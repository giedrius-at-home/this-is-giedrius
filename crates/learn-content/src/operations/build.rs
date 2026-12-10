//! The course's build: provision, monitor, break, repair.
//!
//! Its id is `watch`. The starter crate and its tests are in
//! `learn/builds/cluster-watch`, and a reference solution that proves the
//! tests can pass is in `learn/builds/.reference/cluster-watch`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "watch".to_owned(),
        title: "Provision, monitor, break, repair".to_owned(),
        about: "Write a small Prometheus and Alertmanager from their sources, with the text format, Gorilla's compressed chunks as Prometheus stores them, PromQL's rate and quantiles, alerting rules and Alertmanager's grouping, and prove your rules on a simulated cluster of sixteen GPU nodes into which seven faults are injected, tested in virtual time, then scrape a real exporter over HTTP.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/cluster-watch".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "bytes",
                "Bytes a sample in the store: a day of the simulated cluster scraped every minute, and a constant series every 15 s, beside Gorilla's 1.37 and a raw pair's 16",
                "bytes",
                true,
            ),
            measure(
                "appends",
                "Samples appended a second: 1 000 series over 6 hours at 15 s",
                "samples/s",
                false,
            ),
            measure(
                "queries",
                "Queries a second of sum by (node) (rate(x[5m])) over the same 1 000 series and 6 hours",
                "queries/s",
                false,
            ),
            measure(
                "detect",
                "Minutes from each fault's start to its page, over 10 seeds, beside your rule's for and the deadline",
                "min",
                true,
            ),
            measure(
                "false",
                "Notifications (pages and tickets) on 100 healthy simulated days, your rules and the naive threshold set",
                "notifications",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write the system that watches a cluster for its operators, and then break the cluster to see whether it pages you.

A **monitoring system** in Rust, in the manner of Prometheus and Alertmanager, with nothing but the standard library. A parser for the **text format** that every exporter serves, with typed errors and never a panic. A **time-series store** whose chunks are Prometheus's float chunk, bit for bit as this build reads `tsdb/chunkenc/xor.go` at v3.16.0: the compression of Facebook's Gorilla, behind an inverted index over the labels. **PromQL's selectors** with the 5-minute lookback and stale markers, `rate` and `increase` as Prometheus extrapolates them, `predict_linear` and `histogram_quantile`, aggregations and one-to-one matching. **Rules** that record series and raise alerts through `for` and `keep_firing_for`. An **Alertmanager** that routes, groups, waits, reminds, inhibits and silences, as Alertmanager 0.35.1 does. And at the end the real thing: a scrape over HTTP/1.1 on a `TcpStream`.

The starter gives you a **simulated cluster**: sixteen nodes with a GPU each and a Slurm-like controller, healthy with daily cycles, bursts, noisy sensors and the odd missed scrape, so that a naive threshold pages for nothing. And a **fault injector**: a disk filling, a memory leak, a failed fan, a flapping link, a storm of ECC errors, a drifting clock, a node gone silent. Your rules must page each fault, on the right node, within its deadline, from the signals the nodes expose and nothing else, and stay quiet through twenty healthy days. Time is virtual: days of the cluster in seconds, and the same answer on every machine.

Network boot and configuration as code cannot be graded by tests without root and three machines; they are the course's lab, on your own laptops, where a real Prometheus watches what you built.

It is about 1 450 lines of Rust for you, and a rules file, in one crate with no dependencies. The plumbing that is not what a milestone teaches comes written, each piece under a line `// Given in the starter.`: the lexing of labels and floats and the text format's writer, the reading of a chunk bit by bit, the HTTP framing, least squares, the walk down the route tree.

**Why it is worth building**

Every cluster you will run is watched by something like this, and every page that wakes you is a rule like yours. After this build, a counter that went 100, 115, 5, 20 and a `rate` of 46.67 over its minute is arithmetic you did, a reminder that comes 35 minutes after a page instead of 30 is a timer you wrote, and a dead node that sends ten pages instead of one is an inhibition rule you know how to add. You will also have tried, with numbers, to page on a leak without paging on a busy job, which is most of what alerting is.

Every lesson of the course has its place in it. *Metrics, logs and alerts* is milestones 1 to 6, down to its worked numbers and the 117.714 Prometheus printed in it. *GPU health: errors, temperatures, throttling* is the drill's Xid 48, the double-bit ECC error that pages at once, and its GPU held at the slowdown temperature. *Failure: what breaks, how often, how to tell* is the drill itself: telling a fault from noise, and one page for one failure. *Capacity, accounting and users* is the controller's queue and the histogram of how long jobs wait, which milestone 4's quantile reads. *Booting over the network* and *Images and configuration as code* are the lab's, where the machines your system watches are built. *Upgrades without stopping the cluster* and *Security on a shared machine* are what the build leaves out, and a good paragraph each for the write-up.

**How to start**

The starter is in this repository, in `learn/builds/cluster-watch`. Copy it into a new repository of your own, so that the build is yours from its first commit. From the course repository's root:

```bash
mkdir -p ~/code && cp -r learn/builds/cluster-watch ~/code/cluster-watch
```

```bash
cd ~/code/cluster-watch && git init && cargo test --test m1_exposition
```

Every test fails, each at the `todo!` of a function you have yet to write, with one exception: `m8_http`'s tests of the given HTTP framing pass from the start. (`m7_drill`'s check of your rules' metric names needs no code of yours, but it fails on the empty rules file until there is an alerting rule for each fault.)`m8_http`'s four tests on the loopback fail where they cannot listen on 127.0.0.1; `WATCH_ALLOW_NO_SOCKET=1` skips them instead, with a line on the terminal that counts them, and the course's CI listens and runs them all. `src/` holds the whole interface with its documentation, one module for each part, and each module says which file of Prometheus or Alertmanager it follows; open `src/exposition.rs` beside `tests/m1_exposition.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the cluster's model, the faults and their deadlines, Gorilla's classes beside Prometheus's, what the build leaves out, and how to run the program.

**The rules**

1. **Write it yourself.** Do not copy from Prometheus, Alertmanager, VictoriaMetrics or any other implementation, and do not have an assistant write the code. Reading their source to understand a rule is allowed, as the module documentation does; ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The bytes a sample of the constant series after milestone 2 and of the simulated cluster after milestone 3, appends after milestone 2 and queries after milestone 5, detection and false notifications after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all eight pass, write its README for a stranger (what it is, the chunk's classes beside Gorilla's, your rules and why each `for`, the table with your predictions beside it and the machine it is from, what it does not do), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**Where it is simpler than Prometheus**

- **A subset of PromQL.** Selectors with `=`, `!=` and `=~` limited to alternatives such as `a|b`, ranges, `offset`, eight functions, five aggregations, arithmetic and comparisons, and one-to-one matching with `on` and `ignoring`. No `group_left`, no `and`, `or` or `unless`, no subqueries. The parser is given.
- **The scrape's time, always.** A timestamp on the page is ignored; Prometheus honours it by default.
- **Floats only, in memory.** No native histograms, no write-ahead log and no blocks on disk; a chunk is cut at 120 samples and not at a time boundary.
- **Its own rules format.** The fields of Prometheus's YAML, one `key: value` a line, so that no YAML parser is needed. The reader is given.
- **An Alertmanager without its edges.** No immediate flush for an alert older than `group_wait`, and no resends: the ruler sends every firing alert at each evaluation and a resolved one once, where Prometheus resends after `--rules.alert.resend-delay` (1m) and keeps resending resolved alerts for 15 minutes. No templates, retries, `resolve_timeout` or clustering.

**The tests say right, not fast**

Every value a test asserts is worked out beside it: the chunk's bytes come from a separate model of `xor.go` written from its source, the rates from `extrapolatedRate`'s five steps, the alert's ticks from `AlertingRule.Eval`, the notifications' times from the dispatcher's timer and `needsUpdate`. The drill reads only the notification log your Alertmanager keeps, and a test refuses rules that name anything but the metrics the nodes expose. No byte of the store is claimed to match a chunk Prometheus wrote: none could be compared.

**What to measure**

Measure with a release build, and note which machine. The program comes with the starter and stands on your library:

```bash
cargo run --release -- measure bytes
```

The starter's `README.md` gives the command for each measure and the course's own numbers.

**Bytes a sample.** `measure bytes` prints the constant series after milestone 2, the simulated cluster after milestone 3. Predict from Gorilla's 1.37 bytes a point and from what changes between two scrapes of each metric: a counter's fraction, a rounded gauge, a value that never moves. A constant series needs two bits a sample once its chunk has started.

**Appends and queries.** Predict where the time goes: hashing a label set for each append, decoding a chunk for each window.

**Detection.** For each fault, predict the minutes from its start to the page from your rule's window, its `for` and the 30 s of `group_wait`, against the deadline.

**False notifications.** Predict how often the naive set notifies, pages and tickets, on healthy days, from the noise the README describes: a missed scrape in 500, a sensor glitch in 2 000, an Xid 63 every 10 days.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_exposition",
            "The text format",
            "Write `parse` in `exposition.rs`. A page is lines: `# HELP` and `# TYPE` for a family, then its samples, a name, labels in braces, a float and an optional timestamp in milliseconds. The starter gives the lexing of the labels, the floats and the HELP text, and the writer; you write the structure. Refuse what the format forbids, each with its kind and line: a second `TYPE` for a name, metadata after the samples, a family split in two, the same series twice, a histogram without a `+Inf` bucket or with one that differs from its `_count`, a page without its last line feed.

The tests read the lesson's histogram and the format's documented example family by family, walk a corpus of 23 malformed pages each with its error and line, round-trip 300 random pages through the given writer, and throw 20 000 damaged pages at the parser, which must answer every one.

Afterwards you can read any exporter's page and say why Prometheus would refuse it. This is *Metrics, logs and alerts*: the format a scrape reads.",
        ),
        milestone(
            "m2_store",
            "A compressed store",
            "Write `Chunk` and `decode` in `chunk.rs`, then `Store` in `store.rs`. The chunk is Prometheus's: a count, the first time as a signed varint and its value's 64 bits, the second time's delta as a varint, then for each sample its delta of deltas in classes of 14, 17, 20 or 64 bits and its value as an XOR with the one before, as Gorilla writes it; the starter gives the reading of bits and varints under the decoder. The store gives each label set an id, keeps postings for each label pair and intersects them for a selector, and cuts a new chunk every 120 samples.

The tests assert bytes worked out by hand: the lesson's counter, 100, 115, 130 and 145, is 22 bytes; a delta of deltas of 8 192 fits 14 bits and −8 192 does not; 63 leading zeros are written as 31; 64 significant bits as 0. Every NaN payload and the stale marker come back bit for bit, 400 random series round-trip, and 20 000 damaged chunks are an error, never a panic. Windows read across chunks are open on the left.

Afterwards you can say why a steady series costs two bits a sample and a noisy one costs eight bytes. This is *Metrics, logs and alerts*: the cost of a series, and why labels must not explode.",
        ),
        milestone(
            "m3_scrape_select",
            "Scrapes and staleness",
            "Write `Scraper::ingest` in `scrape.rs` and the selectors of `query.rs`. A scrape stores every sample of the page at its own time with the target's labels, a clashing one renamed `exported_`, writes `up` and `scrape_duration_seconds`, and gives a stale marker to every series the last scrape had and this one has not; a failed scrape stales them all. An instant selector takes the newest sample less than 5 minutes old, unless it is a stale marker; a range is open on the left and closed on the right; `offset` moves both.

The tests reproduce the lesson's laptop: 20 s after the temperature left the page, the instant selector returns nothing while the 1-minute range still lists its last two samples. A sample exactly 5 minutes old is out, a stale marker hides the sample before it, and a sample at the window's start is not in the range.

Afterwards you know why a dead exporter's graph stops at once instead of five minutes later. This is the staleness of *Metrics, logs and alerts*.",
        ),
        milestone(
            "m4_functions",
            "Rate, increase and quantiles",
            "Write `functions.rs` and the function calls of `query.rs`: `rate`, `increase` and `delta` by `extrapolatedRate`'s default path, `avg_over_time`, `max_over_time`, `deriv` and `predict_linear` by least squares, and `histogram_quantile` by `BucketQuantile` with `ensureMonotonicAndIgnoreSmallDeltas`.

The tests take the lesson's numbers: 100, 115, 130, 145 at 5, 20, 35 and 50 s are a rate of 1.0 a second over a minute, and with a reset to 5 the increase is 35 × 60 ÷ 45 = 46.67. The lesson's real run, eight samples across a restart, must give the 117.714 Prometheus printed. An edge exactly 1.1 average intervals away is cut to half an interval, one under it is kept, a counter is never extrapolated below zero, and `predict_linear` starts from the evaluation time. The lesson's buckets give 0.19375 s at the 95th percentile.

Afterwards you can predict what `rate` will say before you query it, and how far a percentile from buckets can be wrong. This is the rate and the quantiles of *Metrics, logs and alerts*.",
        ),
        milestone(
            "m5_aggregate_operators",
            "Aggregations, operators and recording rules",
            "Finish `query.rs`: `sum`, `avg`, `max`, `min` and `count` with `by` and `without`, arithmetic, comparisons that filter or with `bool` give 1 and 0, and one-to-one matching with `on` and `ignoring`. Then recording rules in `ruler.rs`, which write their result back as series the next rule can read.

The tests divide memory available by memory installed node by node, compare a rack's sum with its limit, and ask for the error Prometheus gives when two nodes on the left match one rack on the right, even when the comparison would have dropped both. A recorded series that goes away is marked stale at once.

Afterwards you can say why a rule that divides two metrics returns nothing, or an error. This is the PromQL of *Metrics, logs and alerts*, and the per-rack sums of *Capacity, accounting and users*.",
        ),
        milestone(
            "m6_alerting",
            "Alerts and the Alertmanager",
            "Finish `ruler.rs` with alerting rules and write `alertmanager.rs`. An alert is pending from its first evaluation, fires at the first evaluation `for` after it, keeps firing `keep_firing_for` after its condition ends, and writes the `ALERTS` series. The Alertmanager routes each alert down a tree of matchers with `continue`, groups by labels, flushes a new group after `group_wait` and then every `group_interval`, and sends only when `needsUpdate` says so; inhibition mutes a node's other alerts while it is down, and silences mute for their time.

The tests replay the lesson's promtool test: 95 degrees from 15 s to 120 s, `for: 1m` and `keep_firing_for: 2m`, firing at 75 s and not at 60 s, still at 4 minutes, gone at 4 minutes 15 s. With `group_interval` 5m and `repeat_interval` 30m the reminder comes 35 minutes after the page, as the lesson read from the source; an alert that resolves within `group_wait` sends nothing.

Afterwards you can predict from a rule and a configuration when each page will come. This is the alerting of *Metrics, logs and alerts*.",
        ),
        milestone(
            "m7_drill",
            "The drill",
            "Write `rules/cluster.rules`: the rules that watch the simulated cluster. The drill scrapes its seventeen targets every minute, evaluates your rules and hands the alerts to your Alertmanager, routed by node with a node that is down inhibiting its other alerts. Each of seven faults must page its alert for the right node within the README's deadline, from 5 minutes for an ECC storm to 270 for a memory leak, with no page for any other node and none before the fault; a silent node must leave one page, the controller's own alert about it inhibited; twenty healthy days must page nothing.

The tests run each fault on three seeds and the healthy days on four, and refuse rules that name anything but the cluster's own metrics, `up` and the series your rules record. The naive rules the starter gives, a threshold on each metric, must page on a healthy day, so the drill can fail.

Afterwards you have rules you can defend line by line, and a number for what each `for` costs. This is *GPU health: errors, temperatures, throttling*, Xid 48 against Xid 63, and *Failure: what breaks, how often, how to tell*.",
        ),
        milestone(
            "m8_http",
            "A real scrape",
            "Write `get` and `scrape` in `http.rs`. The starter gives the framing: the URL, the request with its `Host` header and `Connection: close`, and a response read past any interim `1xx` responses to its end, which RFC 9112's section 6.3 sets by `Transfer-Encoding`, `Content-Length` or the close. You open the `TcpStream`, hold one deadline over the whole exchange, connecting included, read until the framing says the response is complete, and decide whether it is a page: status 200 and a `text/plain` content type, as Prometheus 3 wants, and a timeout told apart from a refused connection. The program's `scrape` and `run` stand on it.

The tests check the given framing on responses with a length, chunked with extensions and trailers, cut at every byte, and on the cases the RFC settles: a signed or doubled length, a coding after `chunked`, interim responses, a folded header line. These pass before you write anything. Then a server in a thread on 127.0.0.1 answers seven scrapes, among them HTML and a 204, which are not pages; one server is too slow to answer, another answers a byte every 100 ms, and a closed port answers nothing. Where the tests cannot listen on the loopback, those four fail; with `WATCH_ALLOW_NO_SOCKET=1` they skip instead, each with a line on the terminal that counts them.

Afterwards you can point the program at the node_exporter of the lab's laptops and watch your own rules evaluate. That part is optional and not tested; the README says why its `rate` may differ from Prometheus's at the same instant. This is the scrape of *Metrics, logs and alerts*.",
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
    use std::path::{Path, PathBuf};

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter(build: &Build) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(&build.path)
    }

    fn reference() -> PathBuf {
        starter(&project()).join("../.reference/cluster-watch")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 10] = [
        "lib.rs",
        "exposition.rs",
        "chunk.rs",
        "store.rs",
        "scrape.rs",
        "query.rs",
        "functions.rs",
        "ruler.rs",
        "alertmanager.rs",
        "http.rs",
    ];

    /// The modules the starter gives finished, the same in both.
    const GIVEN: [&str; 6] = [
        "labels.rs",
        "rng.rs",
        "promql.rs",
        "rules.rs",
        "cluster.rs",
        "drill.rs",
    ];

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is missing"))
    }

    /// Lines that are neither blank nor only a comment.
    fn code_lines(text: &str) -> usize {
        text.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .count()
    }

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "watch");
        assert_eq!(build.title, "Provision, monitor, break, repair");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches(". ").count() == 0 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter(&build);
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
            "src/main.rs",
            "tests/common/mod.rs",
            "rules/cluster.rules",
            "rules/naive.rules",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in SOURCES.iter().chain(&GIVEN) {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 8);
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty() && !milestone.body.is_empty());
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
            assert!(
                milestone.body.contains('*') && milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
            );
        }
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
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["bytes", "appends", "queries", "detect", "false"]);
        for measure in &build.measures {
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
            // A rate is better higher; bytes, minutes and notifications
            // lower.
            assert_eq!(
                measure.lower_is_better,
                !matches!(measure.id.as_str(), "appends" | "queries"),
                "{}",
                measure.id
            );
        }
        // The program measures what the labels say.
        let main = read(&starter(&build), "src/main.rs");
        for (said, done) in [
            (
                "1 000 series over 6 hours at 15 s",
                "let steps = 6 * 3_600 / 15;",
            ),
            (
                "sum by (node) (rate(x[5m]))",
                "sum by (node) (rate(x_total[5m]))",
            ),
            (
                "over 10 seeds",
                "[\"measure\", \"detect\"] => measure_detect(10)",
            ),
            (
                "100 healthy simulated days",
                "[\"measure\", \"false\"] => measure_false(100)",
            ),
            ("a day of the simulated cluster", "scraped(1, 24 * 60)"),
        ] {
            assert!(
                build.measures.iter().any(|m| m.label.contains(said)),
                "no label says {said:?}"
            );
            assert!(main.contains(done), "main.rs does not do {done:?}");
        }
        let readme = read(&starter(&build), "README.md");
        for command in [
            "cargo run --release -- measure bytes",
            "cargo run --release -- measure speed",
            "cargo run --release -- measure detect",
            "cargo run --release -- measure false",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        assert!(
            !readme.contains("RUNTIME")
                && !readme.contains("FALSE_TIME")
                && !readme.contains("\nMEASURES\n"),
            "a placeholder is left in the README"
        );
        // The program reads no clock but in scrape, run and speed, and
        // writes nowhere.
        assert!(!main.contains("/tmp") && !main.contains("temp_dir"));
    }

    /// The starter's every body is still to write, and the reference's
    /// none; the documentation is the same in both.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let starter = starter(&project());
        let reference = reference();
        let mut todos = 0;
        for file in SOURCES {
            let file = format!("src/{file}");
            todos += read(&starter, &file).matches("todo!()").count();
            let documented = read(&reference, &file);
            assert!(
                !documented.contains("todo!"),
                "the reference's {file} is not finished"
            );
            for line in read(&starter, &file).lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        documented.contains(line),
                        "{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert_eq!(todos, 51, "the bodies left to write");
        for file in GIVEN.iter().chain(&["main.rs"]) {
            let file = format!("src/{file}");
            assert!(
                read(&starter, &file) == read(&reference, &file),
                "{file} differs between the starter and the reference"
            );
            assert!(read(&starter, &file).starts_with("//! GIVEN"));
        }
        for file in SOURCES.iter().chain(&GIVEN).chain(&["main.rs"]) {
            for root in [&starter, &reference] {
                let text = read(root, &format!("src/{file}"));
                // The documentation may say "no `unsafe`"; the code has none.
                for code in ["unsafe {", "unsafe fn", "unsafe impl"] {
                    assert!(!text.contains(code), "src/{file} has {code}");
                }
            }
        }
        for root in [&starter, &reference] {
            let manifest = read(root, "Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(
                !manifest.contains("rust-version"),
                "no toolchain is promised"
            );
        }
        // The starter's rules file has no rule yet; the given naive set is
        // the same in both.
        assert!(
            read(&starter, "rules/cluster.rules")
                .lines()
                .all(|l| l.is_empty() || l.starts_with('#'))
        );
        assert_eq!(
            read(&starter, "rules/naive.rules"),
            read(&reference, "rules/naive.rules")
        );
    }

    /// What the learner writes, counted: the reference less the starter.
    #[test]
    fn the_line_count_is_honest() {
        let starter = starter(&project());
        let reference = reference();
        // The starter's lib.rs is a few lines longer (it allows the
        // warnings of unfinished code), so the sums are signed.
        let count = |n: usize| i64::try_from(n).expect("a file's lines");
        let (mut all, mut code) = (0i64, 0i64);
        for file in SOURCES {
            let file = format!("src/{file}");
            let (r, s) = (read(&reference, &file), read(&starter, &file));
            all += count(r.lines().count()) - count(s.lines().count());
            code += count(code_lines(&r)) - count(code_lines(&s));
        }
        assert!(
            (1_300..=1_500).contains(&code),
            "{code} lines of code to write"
        );
        // And a rules file of a few dozen lines.
        let rules = read(&reference, "rules/cluster.rules");
        let rule_lines = rules
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .count();
        assert!(
            (20..=60).contains(&rule_lines),
            "{rule_lines} lines of rules"
        );
        assert!(all >= code);
        assert!(
            project()
                .brief
                .contains("about 1 450 lines of Rust for you")
        );
    }

    /// The reference runs the starter's own tests and program.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = reference();
        let mut compared = 0;
        for folder in ["tests", "tests/common"] {
            let names = |root: &Path| -> BTreeSet<String> {
                std::fs::read_dir(root.join(folder))
                    .unwrap_or_else(|_| panic!("{folder} is missing"))
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_file())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            };
            let files = names(&starter);
            assert_eq!(files, names(&reference), "{folder} holds other files");
            for file in files {
                let path = format!("{folder}/{file}");
                assert!(
                    read(&starter, &path) == read(&reference, &path),
                    "{path} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        assert_eq!(compared, 9, "eight milestones and their helpers");
        for file in ["src/main.rs", "Cargo.toml", "Cargo.lock", ".gitignore"] {
            assert!(
                read(&starter, file) == read(&reference, file),
                "{file} differs between the starter and the reference"
            );
        }
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for measure in &build.measures {
            texts.push(&measure.label);
        }
        for text in texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(!text.contains('@'), "a placeholder in: {text}");
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
            // The learner is "you", never "he".
            for word in [" he ", " his ", " him "] {
                assert!(!text.contains(word), "{word:?} in: {text}");
            }
        }
        for needed in [
            "learn/builds/cluster-watch",
            "cargo test --test m1_exposition",
            "cargo run --release -- measure bytes",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "**A subset of PromQL.**",
            "**The scrape's time, always.**",
            "**Floats only, in memory.**",
            "**Its own rules format.**",
            "**An Alertmanager without its edges.**",
            "*Metrics, logs and alerts*",
            "*GPU health: errors, temperatures, throttling*",
            "*Failure: what breaks, how often, how to tell*",
            "*Capacity, accounting and users*",
            "*Booting over the network*",
            "*Images and configuration as code*",
            "*Upgrades without stopping the cluster*",
            "*Security on a shared machine*",
            "No byte of the store is claimed to match a chunk Prometheus wrote",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course or one of
        // its topics.
        let mut titles: Vec<String> = Vec::new();
        for course in crate::map::stages().into_iter().flat_map(|s| s.courses) {
            if course.id == "operations" {
                titles.extend(course.topics.iter().map(|t| (*t).to_owned()));
                titles.extend((course.lessons)().into_iter().map(|l| l.title));
            }
        }
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                    && !piece.ends_with('.')
                {
                    named.push(piece.to_owned());
                }
            }
        }
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in named {
            assert!(
                titles.iter().any(|t| t == &name),
                "the page names a lesson {name:?} that the course does not have"
            );
        }
    }

    /// The numbers the page quotes are worked out here, and found in the
    /// tests that assert them.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let starter = starter(&build);
        let body = |at: usize| build.milestones[at].body.as_str();
        let test = |name: &str| read(&starter, &format!("tests/{name}.rs"));

        // m1: the corpus, the round trips, the damaged pages.
        let m1 = test("m1_exposition");
        let corpus = m1
            .split("let corpus: &[(&str, ErrorKind, usize)] = &[")
            .nth(1)
            .and_then(|rest| rest.split("];").next())
            .expect("the corpus");
        assert_eq!(corpus.matches("ErrorKind::").count(), 23);
        assert!(body(0).contains("a corpus of 23 malformed pages"));
        assert!(body(0).contains("round-trip 300 random pages") && m1.contains("for _ in 0..300"));
        assert!(body(0).contains("20 000 damaged pages") && m1.contains("for _ in 0..20_000"));

        // m2: the lesson's counter in 22 bytes. By hand: 2 bytes of count;
        // 5 000 zigzagged is 10 000, two varint bytes; 8 bytes of 100.0;
        // 15 000 as a varint, two bytes; then each value's XOR with the one
        // before opens a new window (control bits 1 and 1, 5 bits of
        // leading zeros, 6 of length, then the bits): 115 (13 leading
        // zeros, 46 trailing, 5 bits), 130 (10 and 47, 7 bits: fewer
        // leading zeros than the window) and 145 (14 and 45, 5 bits: fewer
        // trailing zeros), the last two each after one bit of a delta of
        // deltas of 0. 18 + 21 + 19 = 58 bits, 8 bytes rounded up.
        let x = |a: f64, b: f64| a.to_bits() ^ b.to_bits();
        let (d1, d2, d3) = (x(115.0, 100.0), x(130.0, 115.0), x(145.0, 130.0));
        let width = |d: u64| 64 - d.leading_zeros().min(31) - d.trailing_zeros();
        assert_eq!(
            (d1.leading_zeros(), d1.trailing_zeros(), width(d1)),
            (13, 46, 5)
        );
        assert_eq!(
            (d2.leading_zeros(), d2.trailing_zeros(), width(d2)),
            (10, 47, 7)
        );
        assert_eq!(
            (d3.leading_zeros(), d3.trailing_zeros(), width(d3)),
            (14, 45, 5)
        );
        let window = |d: u64| 1 + 1 + 5 + 6 + width(d);
        let bits = window(d1) + (1 + window(d2)) + (1 + window(d3));
        assert_eq!(bits, 58);
        assert_eq!(2 + 2 + 8 + 2 + bits.div_ceil(8), 22);
        assert!(body(1).contains("130 and 145, is 22 bytes"));
        let m2 = test("m2_store");
        assert!(m2.contains(
            "s.stats().chunk_bytes,\n        22,\n        \"the lesson's counter is 22 bytes\""
        ));
        assert!(body(1).contains("400 random series") && m2.contains("for case in 0..400"));
        assert!(body(1).contains("20 000 damaged chunks") && m2.contains("for _ in 0..20_000"));
        // bitRange(x, 14): from −(2¹³ − 1) to 2¹³.
        let fits = |x: i64, n: u32| -((1i64 << (n - 1)) - 1) <= x && x <= 1i64 << (n - 1);
        assert!(fits(8_192, 14) && !fits(-8_192, 14));
        assert!(body(1).contains("8 192 fits 14 bits and −8 192 does not"));

        // m4: the lesson's numbers, by extrapolatedRate's steps.
        // 100, 115, 130, 145 at 5..50 s over (0, 60]: 45 × (45 + 5 + 10)
        // ÷ 45 = 60, a rate of 1.0. With the reset: 35 × 60 ÷ 45.
        assert!((45.0f64 * (45.0 + 5.0 + 10.0) / 45.0 / 60.0 - 1.0).abs() < 1e-12);
        assert!((35.0f64 * 60.0 / 45.0 - 46.67).abs() < 0.005);
        assert!(body(3).contains("35 × 60 ÷ 45 = 46.67"));
        // The laptop run: 103 over 105 s, × 120 ÷ 105.
        assert!((103.0f64 * 120.0 / 105.0 - 117.714).abs() < 0.001);
        assert!(body(3).contains("117.714") && build.brief.contains("117.714"));
        let m4 = test("m4_functions");
        assert!(m4.contains("117.714_285_714_285_71"));
        // The quantile: rank 950, the 50th of 80 between 0.1 and 0.25.
        assert!((0.1f64 + 0.15 * 50.0 / 80.0 - 0.193_75).abs() < 1e-12);
        assert!(body(3).contains("0.19375 s") && m4.contains("0.193_75"));

        // m6: the promtool test and the 35-minute reminder.
        let m6 = test("m6_alerting");
        assert!(body(5).contains("firing at 75 s and not at 60 s"));
        assert!(m6.contains("state_at(&run, 75),\n        Some(AlertState::Firing),"));
        assert!(m6.contains("state_at(&run, 60),"));
        // Flushes at 0:30 + 5 min × k; the entry is older than 30 min
        // strictly first at k = 7: 35 minutes after the page.
        let reminder = (1..)
            .map(|k| 30 + 300 * k)
            .find(|t| 30 < t - 1_800)
            .unwrap();
        assert_eq!(reminder - 30, 35 * 60);
        assert!(body(5).contains("the reminder comes 35 minutes after the page"));
        assert!(m6.contains("[30, 30 + 35 * 60, 30 + 70 * 60, 30 + 105 * 60]"));

        // m7: the deadlines the body names are the cluster's, and the
        // seeds the tests run.
        let cluster = read(&starter, "src/cluster.rs");
        assert!(
            cluster.contains("Fault::EccStorm => 5 * min")
                && cluster.contains("Fault::MemoryLeak => 270 * min")
        );
        assert!(body(6).contains("from 5 minutes for an ECC storm to 270 for a memory leak"));
        let m7 = test("m7_drill");
        assert_eq!(m7.matches("for seed in 1..=3").count(), 7);
        assert_eq!(
            m7.matches("healthy(").count(),
            5,
            "four runs and the helper"
        );
        assert!(m7.contains("5 * DAY_MS"));
        assert!(body(6).contains("each fault on three seeds and the healthy days on four"));

        // m8: seven scrapes on the loopback, and the skip only when asked.
        let m8 = test("m8_http");
        assert!(body(7).contains("answers seven scrapes"));
        assert_eq!(m8.matches("http::scrape(&url, t)").count(), 7);
        assert!(m8.contains("std::env::var(\"WATCH_ALLOW_NO_SOCKET\").as_deref() == Ok(\"1\")"));
        assert!(build.brief.contains("`WATCH_ALLOW_NO_SOCKET=1` skips them"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("watch").expect("the build is ready");
        assert_eq!(build.course, "operations");
        assert_eq!(build.course_title, "Operating a cluster");
        assert_eq!(build.path, "learn/builds/cluster-watch");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
