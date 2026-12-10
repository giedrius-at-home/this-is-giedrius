//! The course's build: a batching inference server.
//!
//! The starter crate and its tests are in `learn/builds/batch-server`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/batch-server`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "serve".to_owned(),
        title: "A batching inference server".to_owned(),
        about: "Serve a small text-generation model over HTTP with a latency histogram, a key-value cache in paged blocks with copy-on-write, a queue with deadlines and admission by tokens, a dynamic batcher and continuous batching replayed exactly on a virtual clock, every answer equal to the model's solo run to the token, and an open-loop load test whose percentiles are predicted first and then measured.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/batch-server".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "batching",
                "Answers a second with 160 requests a second offered, 8 slots against 1, each step costing 2 ms + 0.25 ms × b: the ratio",
                "×",
                false,
            ),
            measure(
                "omission",
                "Around one stall of 1 000 ms at 20 requests a second: the open loop's p99 divided by the uncorrected closed loop's",
                "×",
                false,
            ),
            measure(
                "slots",
                "200 answers of 50 to 500 tokens on 8 slots: the slot-steps continuous batching saves against static",
                "%",
                false,
            ),
            measure(
                "blocks",
                "The same 200 answers, batched continuously: the most blocks in use at once, as a share of a contiguous reservation of 1 024 tokens a slot",
                "%",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write what sits between a model and its users: the part of vLLM or Triton that decides who runs, when, and in which memory.

An **inference server** in Rust, with nothing but the standard library. The model is given: a tiny decoder of two layers, one head and a vocabulary of 32 characters, with fixed random weights. **It generates nonsense by design**, the same nonsense on every run, to the bit, and that is what lets every test check an answer exactly. Around it you write a **latency histogram** with log-linear buckets, a **key-value cache**, then the same cache in **paged blocks** with block tables, reference counts and **copy-on-write**, a **queue** with deadlines and admission by tokens, a **dynamic batcher**, **continuous batching** with preemption, and an **HTTP/1.1 front** whose worker thread owns the model, with an **open-loop load generator** that times every request from when it should have gone.

Time is a trait, `Clock`, with a real clock and a virtual one. On the virtual clock a minute of arrivals replays in an instant and gives the same batches on any machine, so the tests can say which requests form which batch at which microsecond, and which sequences prefill and decode at every step.

It is about 1 200 lines of Rust for you, in one crate with no dependencies.

**Why it is worth building**

Every hosted language model is this loop: requests wait, a scheduler picks a batch, the model computes one token for each, finished answers leave and new ones join, and the memory for keys and values is handed out in blocks. Whether a GPU serves eight users or eighty, and whether the eightieth waits 50 ms or 5 s, is decided here and not in the model. After this build each part is code you wrote and a number you predicted, and the engine arguments of vLLM read as settings of things you know.

Every lesson of the course but two has its place in it. *Latency, throughput and the percentiles that matter* is milestone 1. *The key-value cache in text generation* is milestones 2 and 3, and the preemption of milestone 6. *Queues, admission and backpressure* is milestone 4. *Batching: static, dynamic, continuous* is milestones 5 and 6. *Load testing and capacity planning* is the correction of milestone 1, the load generator of milestone 7 and the measurements. The lab *Serve, batch, overload, measure* is where you saw these things from outside, on a toy that sleeps and on vLLM; here you build them.

It is also systems work a stranger can read: a memory allocator with reference counts, a scheduler whose every decision a test fixes, a server that stays correct while it batches, and a load test that does not lie.

**How to start**

The starter is in this repository, in `learn/builds/batch-server`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/batch-server ~/code/batch-server
```

```bash
cd ~/code/batch-server && git init && cargo test --test m1_histogram
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/hist.rs` beside `tests/m1_histogram.rs` and make the tests pass one at a time. The model (`src/model.rs`), the clock (`src/clock.rs`) and the program that takes the measurements (`src/main.rs`) are written for you. The starter's `README.md` has the rest: the conventions the tests fix, how to run the program, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from vLLM, Triton, HdrHistogram or another server, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The four measurements come after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, a drawing of the pool with a shared block and a copy, one step of continuous batching drawn, the measurements with your predictions beside them and the machine they are from, and what vLLM does that yours does not), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test asks how fast anything is. What they hold you to is the answer: every token a cached, paged, batched, preempted or served sequence produces is compared with the model's generation of the same prompt alone, without a cache, to the token, and the cache's logits to the bit. The batcher and the scheduler run on the virtual clock, so a replay is exact. Every replay runs on a thread of its own, as does every test that talks to a server, and each fails after 30 seconds rather than hang the run. Servers listen on 127.0.0.1 only, on a port the system chooses. The whole suite takes a few seconds.

**Where it is simpler than vLLM**

The starter's `README.md` lists what a real engine does differently. The largest difference is the cost of a step. On a GPU a decoding step costs mostly the reading of the weights, about the same for one sequence or 64, and that is why batching pays; this model's step takes microseconds on one core and grows with every sequence in it. So the program can stand a cost model in for the GPU: after a step of b sequences the worker waits until t0 + t1 × b has passed, the model of *Batching: static, dynamic, continuous*. What you measure with it is that model's shape on your machine, never a GPU's numbers. vLLM v0.34.0 also gives each step a token budget and cuts long prompts into chunks, has prefix caching where this has forks, streams its tokens, and speaks the OpenAI API over `async` connections.

**What to measure**

Measure with a release build on a machine that is doing nothing else, and note which machine. The program comes with the starter and stands on your library:

```bash
cargo build --release
```

```bash
target/release/batch-server curve --slots 1,8 --rates 20,40,80,160 --seconds 2 --step-ms 2 --seq-ms 0.25
```

The starter's `README.md` gives the commands for each of the four. Write each prediction down before you read what the course's server printed: it is there as a check that the program runs, about, on two shared cores, and is no claim about a GPU or about your laptops.

**Batching off and on.** Every request asks for 16 tokens, and a step of b sequences costs 2 ms + 0.25 ms × b. Predict from that how many answers a second one slot can finish and how many eight can, and the ratio at 160 requests a second offered. The course's server printed, in part:

```
slots,rate,sent,ok,refused,failed,ok_per_s,p50_ms,p99_ms
1,40,80,80,0,0,26.7,522.2,1018.2
1,160,320,310,10,0,26.9,4816.9,9554.4
8,80,160,160,0,0,78.8,51.7,61.4
8,160,320,320,0,0,120.2,376.8,672.9
```

That is 120.2 against 26.9, about 4.5 times; the cost model says 16 × 2.25 ms = 36 ms for one answer alone, 27.8 a second, and 16 × 4 ms = 64 ms for eight together, 125 a second. With one slot the queue of 256 filled and refused 10.

**Coordinated omission.** One stall of 1 000 ms, two thirds into 6 s at 20 requests a second, timed by an open loop from the schedule and by a closed loop from the send, then the closed loop corrected by your `record_corrected`. Predict the three p99s. The course's server printed:

```
a stall of 1000 ms in 6 s at 20 a second:
open loop, timed from the schedule:
sent 120, ok 120, refused 0, failed 0
ok latency (ms): p50 37.887, p90 536.575, p99 1019.903, p99.9 1064.258, max 1064.258
closed loop, timed from the send:
sent 120, ok 120, refused 0, failed 0
ok latency (ms): p50 37.631, p90 38.655, p99 52.735, p99.9 1037.601, max 1037.601
closed loop, corrected for an interval of 50 ms:
sent 120, ok 120, refused 0, failed 0
ok latency (ms): p50 37.631, p90 389.119, p99 991.231, p99.9 1037.601, max 1037.601
```

The closed loop saw one slow answer among 120 and put its p99 at 53 ms; the open loop, 1 020 ms, about 19 times more. The correction gives 991 ms back from the closed loop's own numbers.

**Slot-steps and blocks.** 200 answers of 50 to 500 tokens after prompts of 16, on 8 slots, every step counted the same, run statically and then continuously, with no server and no clock. Predict the share of slot-steps continuous batching saves, and the most blocks of 16 the paged cache holds at once against the 512 a contiguous reservation of 1 024 tokens a slot takes. These are counts, the same on every machine:

```
200 answers of 50 to 500 tokens (uniform, seed 3), 57011 tokens; prompts of 16; 8 slots; blocks of 16
batching      steps  idle slot-steps  idle share  mean finish  peak blocks  of contiguous
static        11371            33957       37.3%         5748          156          30.5%
continuous     7371             1957        3.3%         3672          167          32.6%
continuous saves 32000 of 90968 slot-steps (35.2%); contiguous reservation of 1024 tokens a slot holds 512 blocks
```

Set your ratio of eight slots to one beside the one you measured on vLLM in the lab, on `laptopone`, and say what in the cost model makes them differ.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_histogram",
            "A latency histogram",
            "Write `Histogram`: `record`, `merge`, `percentile` and `record_corrected`. Values are whole microseconds. With S = 2^b sub-buckets, every value below 2S has a bucket of its own; above, each doubling is cut into S equal buckets, so a value is reported by its bucket's highest value, above the true one by less than 1/S of it: at b = 7 under 1/128, about 0.78%. A percentile is by the **nearest rank**, ⌈q/100 × n⌉, and floating point must not move it: 99.9 ÷ 100 × 1 000 is 999.0000000000001 in `f64`.

The tests hold every percentile of known sets to the exact one, at every precision from 1 to 12 bits, merge two replicas into the histogram of all their requests, and replay the lesson's stall: 9 999 answers of 1 ms and one of 10.001 s at an interval of 10 ms, which the correction turns into 10 999 values with a p99 of 8.911 s, where uncorrected it reads 1 ms.

Afterwards you have the instrument every other number is read from. This is *Latency, throughput and the percentiles that matter*, with the correction of *Load testing and capacity planning*.",
        ),
        milestone(
            "m2_kv_cache",
            "The key-value cache",
            "Write `KvCache`, `prefill`, `decode` and `generate`. A position's key and value in a layer never change once computed, so keep them: the **prefill** runs a prompt's positions through the layers and returns the logits after the last, and each **decode** runs one new position, attending over everything kept.

The tests compare your tokens with the model's generation without a cache on 25 prompts, the logits to the bit, a prefill in pieces with one at once, and the multiply-adds with the lesson's counts: for its prompt of 4 and 16 new tokens 38 912 of projections, 12 160 of attention and 8 192 of logits, against 376 832, 84 480 and 8 192 without the cache.

Afterwards you can say what a cache saves and why its answer is the same to the bit. This is *The key-value cache in text generation*.",
        ),
        milestone(
            "m3_paged",
            "A paged cache",
            "Write `BlockTable`, `BlockPool`, `prefill_paged` and `decode_paged`. The cache lives in **blocks** of a fixed number of slots in one pool, and a sequence's **block table** maps its positions to them. A block is taken, the lowest free one first, only when the last is full; it comes back when its last reference goes. A **fork** shares every block; a write into a shared, partly full block **copies** it first.

The tests follow the blocks through growth, exhaustion and reuse, then the lesson's two examples: a sequence of 6 tokens in blocks of 4 forked and written, and four samples of a 200-token prompt with 100 tokens each in blocks of 64, which hold 11 blocks and made 3 copies. A prefill in pieces must fill the last block before it takes a new one, and a prefill into a shared block must count its copy. Generation through the pool must equal the model's, in blocks of 1, 3 and 16.

Afterwards a block table is a page table you wrote. This is *The key-value cache in text generation*, its PagedAttention.",
        ),
        milestone(
            "m4_queue",
            "The queue",
            "Write `Request`, `Refusal` and `Queue`. Admission checks, in order: an empty request, one too large ever to serve, one already expired, a queue full of requests, a queue full of **tokens**, each with a refusal of its own type and the status RFC 9110 gives it. A request with deadline d has expired after d; an expired one never leaves by `pop`, and is handed over apart. Before it judges fullness, the queue sets aside the expired. The stretch is LIFO under overload.

The tests check each rule and their order, the tokens held after every change, and a queue of two expired requests that must take a live one.

Afterwards a server's answer to too much work is a rule you can state. This is *Queues, admission and backpressure*.",
        ),
        milestone(
            "m5_batcher",
            "The dynamic batcher",
            "Write `Batcher`, `Cost` and `replay`. A free model takes a batch when `max_batch` requests wait or the oldest has waited `max_delay`, Triton's two settings. `replay` runs arrivals through it on a `Clock`, waking for the next arrival, the end of a pass or the oldest request's delay, with a pass of b costing t0 + t1 × b. Arrivals at an instant are pushed before the poll at that instant, and a replay ends when its last batch is sent, without waiting for that pass to end.

The tests use the lesson's t0 = 20 ms and t1 = 5 ms and state every batch: three requests within 3 ms go together at 10 ms and end at 45 ms; six that arrive meanwhile go four and two; a batch of one is no batching; at 100 requests a second batches settle above 3. On the virtual clock all of it is exact.

Afterwards you can set a batcher for a latency budget and say what it will do. This is *Batching: static, dynamic, continuous*.",
        ),
        milestone(
            "m6_continuous",
            "Continuous batching",
            "Write `Scheduler`. Each step it sets aside the expired, makes room for the running sequences' next token by **preempting** the one admitted last when the pool is short, admits waiting ones in order while their prompts fit, runs one decode for each running sequence and one prefill for each new one, and retires the finished. A preempted sequence comes back first and is recomputed.

The tests take the lesson's six answers of 6, 2, 7, 3, 8 and 2 tokens on 3 slots and state every step: continuously they take 13 steps with 11 slot-steps idle, statically 15 with 17. They preempt the last of three sequences at step 6 and bring it back at step 9, before a request that waited all along, let no later request pass one that does not fit yet, and check every answer against its solo run, with requests arriving over 30 steps into a pool too small for all of them.

Afterwards you can say what iteration-level scheduling buys and what it costs. This is *Batching: static, dynamic, continuous*, with the preemption of *The key-value cache in text generation*.",
        ),
        milestone(
            "m7_server",
            "The server and the load test",
            "Write the HTTP of `src/http.rs`, the `Server` of `src/server.rs` and the load generator of `src/load.rs`. One request a connection, read on a short thread and handed to the **worker**, which owns the model and the scheduler and answers each request as its sequence finishes. `POST /generate` answers the generated text; `GET /metrics` the counts and the latency percentiles. The **open loop** sends on a schedule, each request on its own thread, and times from when it should have gone; the **closed loop** sends when the last answer is in.

The tests check requests and responses byte for byte, a request cut anywhere, the statuses 400, 404, 405, 413 and 503 with `Retry-After`, six clients batched together each getting its solo answer, the metrics, the schedules, the report line for line, an open loop on a clock 5 ms behind whose latencies must be 5 000, 4 000 and 3 000 µs, an open loop that keeps to its schedule while every answer takes a second, and the program run once with every flag it documents.

Afterwards the program that comes with the starter serves, loads and simulates for the measurements. This is *Load testing and capacity planning*, on the threads of *Threads, locks and channels*.",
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
    fn starter() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(project().path)
    }

    fn reference() -> PathBuf {
        starter().join("../.reference/batch-server")
    }

    fn read(root: &Path, file: &str) -> String {
        std::fs::read_to_string(root.join(file)).unwrap_or_else(|_| panic!("{file} is missing"))
    }

    /// The library's modules that the starter leaves to write.
    const TO_WRITE: [&str; 9] = [
        "hist.rs",
        "kv.rs",
        "paged.rs",
        "queue.rs",
        "batch.rs",
        "sched.rs",
        "http.rs",
        "server.rs",
        "load.rs",
    ];

    /// The files that come written, the same in the starter and the
    /// reference.
    const GIVEN: [&str; 7] = [
        "Cargo.toml",
        "Cargo.lock",
        ".gitignore",
        "src/main.rs",
        "src/model.rs",
        "src/clock.rs",
        "tests/common/mod.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "serve");
        assert_eq!(build.title, "A batching inference server");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter();
        for file in GIVEN.iter().chain(&["README.md", "src/lib.rs"]) {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in TO_WRITE {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 7);
        let readme = read(&starter, "README.md");
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty(), "{id} has no title");
            assert!(!milestone.body.is_empty(), "{id} says nothing");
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
                milestone.body.contains("This is *"),
                "{id} does not say which lesson it applies"
            );
            assert!(
                readme.contains(&format!("`{}`", milestone.check)),
                "the README does not run {id}"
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
        assert_eq!(ids, ["batching", "omission", "slots", "blocks"]);
        for measure in &build.measures {
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
            // Only the share of blocks held is better lower.
            assert_eq!(measure.lower_is_better, measure.id == "blocks");
        }
        // The commands the README runs, for what the labels say.
        let readme = read(&starter(), "README.md");
        for command in [
            "cargo build --release",
            "bs curve --slots 1,8 --rates 20,40,80,160 --seconds 2 --step-ms 2 --seq-ms 0.25",
            "bs omission --rate 20 --seconds 6 --stall-ms 1000",
            "bs sim --requests 200 --min 50 --max 500 --slots 8 --seed 3",
            "cargo test --test m4_queue -- --ignored",
            "It generates nonsense by design.",
        ] {
            assert!(
                readme.contains(command),
                "the README does not say {command:?}"
            );
        }
        assert!(build.measures[0].label.contains("160 requests a second"));
        assert!(build.measures[0].label.contains("2 ms + 0.25 ms × b"));
        assert!(
            build.measures[1]
                .label
                .contains("1 000 ms at 20 requests a second")
        );
        assert!(
            build.measures[2]
                .label
                .contains("200 answers of 50 to 500 tokens on 8 slots")
        );
        assert!(build.measures[3].label.contains("1 024 tokens a slot"));
        // The program's defaults are the measures' settings.
        let main = read(&starter(), "src/main.rs");
        for needed in [
            "list(args, \"--rates\", \"20,40,80,160\")",
            "flag(args, \"--seconds\", 2.0)",
            "flag(args, \"--rate\", 20.0)",
            "ms(args, \"--stall-ms\", 1000.0)",
            "ms(args, \"--step-ms\", 2.0)",
            "ms(args, \"--seq-ms\", 0.25)",
            "flag(args, \"--requests\", 200)",
            "flag(args, \"--seed\", 3)",
            "Some(\"sim\") => sim(&args[1..])",
        ] {
            assert!(main.contains(needed), "main.rs has no {needed:?}");
        }
        // 1 024 tokens in blocks of 16, on 8 slots: 512 blocks.
        assert_eq!(8 * 1024_usize.div_ceil(16), 512);
        assert!(
            build
                .brief
                .contains("against the 512 a contiguous reservation")
        );
        // The server listens on the loopback address only.
        assert!(
            read(&reference(), "src/server.rs")
                .contains("TcpListener::bind((\"127.0.0.1\", port))")
        );
    }

    /// The starter's every body is still to write, and the reference's
    /// none; their documentation is the same.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let (starter, reference) = (starter(), reference());
        let mut todos = 0;
        for file in TO_WRITE {
            let file = format!("src/{file}");
            let (start, done) = (read(&starter, &file), read(&reference, &file));
            todos += start.matches("todo!()").count();
            assert!(
                !done.contains("todo!"),
                "the reference's {file} is not finished"
            );
            for line in start.lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        done.contains(line),
                        "{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert!(todos >= 80, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            for file in TO_WRITE
                .iter()
                .chain(&["lib.rs", "model.rs", "clock.rs", "main.rs"])
            {
                let text = read(root, &format!("src/{file}"));
                assert!(
                    !text.contains("unsafe {") && !text.contains("unsafe fn"),
                    "src/{file} has unsafe code"
                );
            }
            let manifest = read(root, "Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("rust-version = \"1.88\""));
            assert!(read(root, "Cargo.lock").matches("[[package]]").count() == 1);
        }
        assert!(read(&starter, "README.md").contains("It needs Rust 1.88 or later"));
        assert!(!read(&reference, "src/lib.rs").contains("#![allow("));
    }

    /// The reference solution runs the starter's own tests, model, clock
    /// and program: its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let (starter, reference) = (starter(), reference());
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
        assert_eq!(compared, 8);
        for file in GIVEN {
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
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
        }
        for needed in [
            "learn/builds/batch-server",
            "cargo test --test m1_histogram",
            "target/release/batch-server curve --slots 1,8 --rates 20,40,80,160 --seconds 2 --step-ms 2 --seq-ms 0.25",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*Latency, throughput and the percentiles that matter*",
            "*Batching: static, dynamic, continuous*",
            "*The key-value cache in text generation*",
            "*Queues, admission and backpressure*",
            "*Load testing and capacity planning*",
            "*Serve, batch, overload, measure*",
            "**It generates nonsense by design**",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // The numbers from the course's server are said to be about, from
        // two shared cores, and no claim about a GPU.
        assert!(
            build
                .brief
                .contains("about, on two shared cores, and is no claim about a GPU")
        );
        // Every lesson the page names is a lesson of the app.
        let titles: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .flat_map(|c| (c.lessons)())
            .map(|l| l.title)
            .collect();
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                {
                    named.push(piece.to_owned());
                }
            }
        }
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in named {
            assert!(
                titles.iter().any(|t| t == &name),
                "the page names a lesson {name:?} that the app does not have"
            );
        }
    }

    /// The numbers the page quotes are worked out, or are in the tests.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();
        let test = |name: &str| read(&starter(), &format!("tests/{name}.rs"));

        // Milestone 1: 2^-7, the floating-point rank, the stall.
        // 2^-7 is 0.78125%, a little above 0.78%: "under 1/128, about".
        assert_eq!(format!("{}", 100.0 / 128.0), "0.78125");
        assert_eq!(format!("{:.2}", 100.0 / 128.0), "0.78");
        assert!(body(0).contains("under 1/128, about 0.78%"));
        assert_eq!(
            format!("{}", 99.9_f64 / 100.0 * 1000.0),
            "999.0000000000001"
        );
        assert_eq!(format!("{}", 99.9_f64 * 1000.0 / 100.0), "999");
        assert!(body(0).contains("999.0000000000001"));
        assert!(test("m1_histogram").contains("assert_eq!(h.percentile(99.9), Some(999));"));
        let rank = (99 * 10_999_u64).div_ceil(100);
        assert_eq!(rank, 10_890);
        assert_eq!(11 + (rank - 9_999 - 1) * 10, 8_911);
        assert!(body(0).contains("10 999 values with a p99 of 8.911 s"));
        assert!(test("m1_histogram").contains("assert_eq!(corrected.count(), 10_999);"));

        // Milestone 2: the lesson's counts, d = 16, 2 layers, 32 tokens.
        let (d, l, v, p, n) = (16_u64, 2_u64, 32_u64, 4_u64, 16_u64);
        let proj = l * 4 * d * d * (p + n - 1);
        let attn = l * d * p * (p + 1) + (p + 1..p + n).map(|s| l * 2 * d * s).sum::<u64>();
        assert_eq!((proj, attn, n * d * v), (38_912, 12_160, 8_192));
        let proj_without: u64 = (p..p + n).map(|s| l * 4 * d * d * s).sum();
        let attn_without: u64 = (p..p + n).map(|s| l * d * s * (s + 1)).sum();
        assert_eq!((proj_without, attn_without), (376_832, 84_480));
        assert!(body(1).contains("38 912 of projections, 12 160 of attention and 8 192 of logits"));
        assert!(body(1).contains("376 832, 84 480 and 8 192"));
        assert!(test("m2_kv_cache").contains("proj: 38_912"));

        // Milestone 3: four samples, prompt 200, 100 more, blocks of 64.
        let shared = 200 / 64;
        let own = 300_u64.div_ceil(64) - shared;
        assert_eq!(shared + 4 * own, 11);
        assert!(body(2).contains("hold 11 blocks and made 3 copies"));
        assert!(test("m3_paged").contains("assert_eq!(pool.copies(), 3);"));

        // Milestone 5: t(3) = 35 ms from 10 ms; batches settle at
        // b = λ·t0 ÷ (1 − λ·t1) = 0.1 × 20 ÷ 0.5 = 4.
        assert_eq!(10 + 20 + 5 * 3, 45);
        assert!(body(4).contains("go together at 10 ms and end at 45 ms"));
        assert!(test("m5_batcher").contains("dispatch(10, 45, &[1, 2, 3])"));
        assert_eq!(
            format!("{:.3}", 0.1_f64 * 20.0 / (1.0 - 0.1 * 5.0)),
            "4.000"
        );

        // Milestone 6: the lesson's six answers on 3 slots.
        let static_steps = 7 + 8;
        assert_eq!(static_steps, 15);
        assert!(body(5).contains("13 steps with 11 slot-steps idle, statically 15 with 17"));
        let m6 = test("m6_continuous");
        assert!(m6.contains("assert_eq!(idle(&steps, 3), 11);"));
        assert!(m6.contains("assert_eq!(idle(&steps, 3), 17);"));
        assert!(m6.contains("assert_eq!(steps.len(), 15);"));

        // Milestone 7: a clock 5 ms behind a schedule of 0, 1 and 2 ms.
        assert!(body(6).contains("5 000, 4 000 and 3 000 µs"));
        assert!(test("m7_server").contains("assert_eq!(latencies, [5_000, 4_000, 3_000]);"));
        let common = read(&starter(), "tests/common/mod.rs");
        assert!(common.contains("Duration::from_secs(30)"));
        assert!(build.brief.contains("after 30 seconds"));

        // The measures' arithmetic: 16 tokens a request.
        let one = 16.0 * (2.0 + 0.25);
        let eight = 16.0 * (2.0 + 8.0 * 0.25);
        assert_eq!(format!("{one} {eight}"), "36 64");
        assert_eq!(format!("{:.1}", 1000.0 / one), "27.8");
        assert_eq!(format!("{:.0}", 8.0 * 1000.0 / eight), "125");
        assert!(
            build
                .brief
                .contains("36 ms for one answer alone, 27.8 a second")
        );
        assert!(
            build
                .brief
                .contains("64 ms for eight together, 125 a second")
        );
        // What the course's server printed, and what the text makes of it.
        assert_eq!(format!("{:.1}", 120.2 / 26.9), "4.5");
        assert_eq!(format!("{:.0}", 1019.903 / 52.735), "19");
        assert!(build.brief.contains("120.2 against 26.9, about 4.5 times"));
        assert!(build.brief.contains("1 020 ms, about 19 times more"));
        assert!(build.brief.contains("p99 1019.903,") && build.brief.contains("p99 52.735,"));
        assert_eq!(format!("{:.1}", 100.0 * 32_000.0 / 90_968.0), "35.2");
        assert_eq!(11_371 * 8 - 7_371 * 8, 32_000);
        assert_eq!(format!("{:.1}", 100.0 * 167.0 / 512.0), "32.6");
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("serve").expect("the build is ready");
        assert_eq!(build.course, "serving");
        assert_eq!(build.course_title, "Inference serving");
        assert_eq!(build.path, "learn/builds/batch-server");
        assert!(starter().join("src/main.rs").is_file());
    }
}
