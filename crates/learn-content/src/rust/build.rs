//! The course's build: an allocator, a thread pool and a lock-free queue.
//!
//! The starter crate and its tests are in `learn/builds/runtime-parts`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/runtime-parts`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "runtime".to_owned(),
        title: "An allocator, a thread pool and a lock-free queue".to_owned(),
        about: "Write three parts that every runtime has, from the standard library alone: an arena and a free list good enough to be the allocator under `Vec`, a thread pool whose `map` runs closures that borrow, and two queues with atomics in place of a lock, each measured against the standard one.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/runtime-parts".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "alloc",
                "Free list, allocations and frees",
                "million a second",
            ),
            measure("tasks", "Thread pool, tasks", "tasks a second"),
            measure(
                "ring",
                "Ring, one producer and one consumer",
                "million values a second",
            ),
            measure(
                "mpmc",
                "Queue for many threads, two producers and two consumers",
                "million values a second",
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write three parts that every runtime has.

First two **allocators**: an arena that frees everything at once, and a free list that splits blocks and joins them again, good enough to be the allocator under `Vec`, `String` and `HashMap`. Then a **thread pool**: workers, a queue, a clean shutdown, and a `map` that runs closures which borrow from your stack. Then two **lock-free queues**: a ring for one producer and one consumer, and a queue for many of each, with atomics and no lock. At the end your pool runs on your own queue.

All of it is Rust with no dependencies, in one crate of three modules, and it comes to about a thousand lines.

**Why it is worth building**

Tokio, Rayon, the allocator behind `Box` and every database engine are made of parts like these. As a data engineer you have used all three for years through Python: every object is an allocation, every `ThreadPoolExecutor` is a pool, every `queue.Queue` is a queue with a lock in it. When you have written them you know what a `Vec::push` costs when it grows, why a pool beats a thread for each task, and what \"lock-free\" does and does not buy.

Every lesson of this course is one part of it: size and alignment in the allocators, lifetimes in the arena and in `map`, panics and unwinding in the pool, `Mutex` and `Condvar` in its queue, atomics and their orderings in the ring. And it is the one place in the course where you write `unsafe` that matters, with nobody's safe interface around it but your own.

It is also a real piece of systems work to show: unsafe code with its reasons written beside it, concurrent code with tests that fail where they would hang, and measurements beside the predictions you made first.

**How to start**

The starter is in this repository, in `learn/builds/runtime-parts`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/runtime-parts ~/code/runtime-parts
```

```bash
cd ~/code/runtime-parts && git init && cargo test --test m1_bump
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/alloc.rs`, `src/pool.rs` and `src/queue.rs` hold the whole interface with its documentation; open `src/alloc.rs` beside `tests/m1_bump.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the conventions the tests fix, how the tests are written, and how to take the measurements.

Keep two things open while you work: *The Rustonomicon* for the allocators and *Rust Atomics and Locks* by Mara Bos for everything from milestone 3 on. Both are in this course's reading.

**The rule for unsafe**

This application forbids `unsafe` everywhere. Your build is a crate of its own and allows it, under the rule of the lesson on unsafe Rust: every `unsafe` block is as small as it can be and carries a `// SAFETY:` comment that says why the operation is sound at that place, and safe code that uses your types must not be able to cause undefined behaviour, whatever it does. The starter's `Cargo.toml` makes Clippy refuse a block without its comment. Writing the reason down is how you find the blocks that have none.

**The rules**

1. **Write it yourself.** Do not copy from another allocator, pool or queue, and do not have an assistant write the code. Ask for an explanation of an error message or of a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Record your measurements here.** Each one with the number you predicted and a note saying what changed since the last: the allocator after milestone 3, the pool after milestone 4 and again after 7, the ring after 6, the queue after 7.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, the invariant behind each `unsafe` part, the ordering of every atomic operation and why, your numbers and the machine they are from), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**Tests show a fault, not its absence**

A queue with a memory ordering that is too weak can pass these tests a million times on a laptop and fail on another processor. Three tools look closer: Miri, ThreadSanitizer and Loom. None is needed for a milestone, and the first two are one `rustup` command away on your own machine. The starter's `README.md` says what each finds and gives the commands. Run them when milestones 6 and 7 pass, and say in your write-up what they found.

**What to measure**

Before each measurement, write down the number you expect and why. Measure with `--release` on a machine that is doing nothing else, and note which machine. Each bench repeats its run and prints the best.

Allocations and frees a second, for the system's allocator and your free list on the same stream of allocations and frees, and for your arena on allocations of the same mix of sizes. Predict the order and roughly the factors. Then run it with far more blocks alive at once (the README has the command) and predict what changes:

```bash
cargo run --release --example bench_alloc
```

Tasks a second, for a thread started for each task, your pool with the `Mutex` and your pool on your own queue. The lesson on threads gave you what a thread costs to start; predict the first figure from that, and which of your two pools wins:

```bash
cargo run --release --example bench_pool
```

Values a second through your ring and your queue, beside a `Mutex<VecDeque>` and the channel of the standard library. Predict the order. Then take the padding off the ring's two indices, measure again, and put it back: that difference is false sharing, measured in your own code:

```bash
cargo run --release --example bench_queue
```";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_bump",
            "A bump allocator",
            "Write `align_up` and `Bump`, an arena over a buffer it borrows. To allocate is to round an address up to the alignment asked for, check that the value fits, and move a mark. Nothing is freed one at a time: `reset` frees everything at once.

The tests ask for exact addresses: what is aligned is the address, not the offset in the buffer, and the buffer you are given may start anywhere. They fill the arena to its last byte, ask for more than there is, ask for sizes that overflow, and allocate values of no size at all. And the documentation of `Bump` holds a program that must not compile, a `reset` while a value from the arena is still in use: `cargo test` runs it with the other doc tests.

Afterwards you can do the alignment arithmetic in your head, and you have seen the borrow checker enforce an allocator's rule for you: `alloc` takes `&self`, `reset` takes `&mut self`, and that is the whole proof. This is the lesson on layout and the lesson on ownership, turned into forty lines.",
        ),
        milestone(
            "m2_free_list",
            "A free list",
            "Write `Heap`, an allocator that takes blocks back one at a time. It hands out the first free block that fits, splits off what is left over, and joins a block with its free neighbours the moment it comes back. The list of free blocks is kept inside the free memory itself, in order of address, so the heap needs no memory of its own.

The conventions are fixed so that the tests can check exact layouts: blocks of 16 bytes, no headers, first fit. The tests trace the free list after each step, write a pattern through every live block to show that no two overlap, give blocks back in every order, and run a few thousand random-looking requests from a fixed generator. At the end the heap must be one free block again.

Afterwards you know what fragmentation is and can cause it on purpose, why `dealloc` is told the layout, and what an allocator's bookkeeping costs. This is your first `unsafe` that carries a real invariant, and the lesson on unsafe Rust tells you how to write it down: say what the list always looks like, then show that each block of code keeps it so.",
        ),
        milestone(
            "m3_global",
            "The heap under Vec",
            "Write `SpinLock`, a lock made of one atomic with a guard that unlocks when it is dropped, and `LockedHeap`: your heap behind that lock, over one region taken from the system's allocator, implementing `GlobalAlloc`.

The tests install it as the allocator of their own process and run ordinary code on it: `Vec`, `String`, `HashMap`, `BTreeMap`, `Box`, and several threads allocating at once. Each of those tests ends by checking that every byte came back. A global allocator must not panic (unwinding out of one is undefined behaviour), so the tests call yours directly first, where a mistake fails as an ordinary test, and only then switch real allocations over to it.

Afterwards you have written a lock from a compare-and-exchange, you know why a lock is `Sync` only when what it guards is `Send`, and your allocator has served real programs. The lesson on traits gave you `Send` and `Sync`; here the compiler holds you to what you claim about them.",
        ),
        milestone(
            "m4_pool",
            "A thread pool",
            "Write `ThreadPool`: a fixed number of named workers that take jobs from a queue behind a `Mutex` and sleep on a `Condvar` when there are none. `execute` queues a job, `wait` blocks until the pool is idle, a job that panics is counted and costs no worker, and dropping the pool finishes the queued jobs and joins the workers.

A pool that is wrong tends to wait for ever, so every test runs with a limit and fails with a sentence saying what did not finish. No test depends on how fast anything runs: where a test must know that jobs are running at the same moment, the jobs say so and wait at a gate.

Afterwards you know the condition-variable loop by heart, the difference between an empty queue and an idle pool, where the lock must not be held, and what a panic does on a thread that is not the main one. This is the lesson on threads with the lesson on errors inside it.",
        ),
        milestone(
            "m5_map",
            "Results from the pool",
            "Write `ThreadPool::map`: run a closure over a list of items on the workers and return the results in the order of the items. The closure and the items may borrow from the caller's stack, as with `thread::scope`, and a panic in one job is carried back to the caller once all the others have finished.

The queue holds jobs that are `'static`, and these are not. One `unsafe` block erases the lifetime, and the rest of the function exists to make that sound: `map` may not return, by any path, while a job that borrows is still alive. The tests borrow strings and slices, make jobs panic, and check that every item and every result is dropped exactly once.

Afterwards you know what `thread::scope` guarantees and how it does it, and you have written the kind of `unsafe` whose proof is about control flow, not about pointers.",
        ),
        milestone(
            "m6_spsc",
            "A ring for two threads",
            "Write `CachePadded`, which keeps a value alone on its cache lines, and `spsc`: a bounded ring with one producer and one consumer, and no lock. Two atomic indices say where to write and where to read. Each end stores its own and loads the other's, with `Release` and `Acquire`.

The tests check the ring alone first: full, empty, wrap-around, a capacity rounded up to a power of two, values dropped exactly once. Then a producer and a consumer on two threads pass a few hundred thousand values, which must arrive complete and in order. Other tests ask the compiler: the two ends can move to another thread, and neither can be cloned.

Afterwards you can say, for every atomic operation you wrote, which store publishes which data and why a weaker ordering would be a bug. This is the lesson on atomics in its smallest real program, and the bench shows you false sharing in it.",
        ),
        milestone(
            "m7_mpmc",
            "A queue for many threads, and the pool on it",
            "Write `Mpmc`, a bounded queue for any number of producers and consumers, after Dmitry Vyukov's design: each slot carries a number that says whose turn it is, and a thread claims a slot with a compare-and-exchange on the position. Then `ThreadPool::lock_free`, your pool with this queue in place of the locked one.

The tests send values from several producers to several consumers and check that each arrives exactly once and that each producer's values stay in its own order. The pool is then tested again on the new queue, with one test more that hands jobs to a sleeping pool one at a time: each must wake a worker.

Afterwards you have written a compare-and-exchange loop that matters, you know why the loop must begin again when it loses, and you have met the lost wake-up: a fault that a test catches only when it is frequent, and that you close with an argument written beside the code. You also have the two figures that say what your lock-free queue bought, and where it bought nothing.",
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

/// A measure where more is better, as all of this build's are.
fn measure(id: &str, label: &str, unit: &str) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        lower_is_better: false,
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
        assert_eq!(build.id, "runtime");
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
            "src/alloc.rs",
            "src/pool.rs",
            "src/queue.rs",
            "tests/common/mod.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }

        assert_eq!(build.milestones.len(), 7);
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
        let mut ids = BTreeSet::new();
        for measure in &build.measures {
            assert!(ids.insert(&measure.id), "{} is there twice", measure.id);
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
            // Every one is a rate.
            assert!(!measure.lower_is_better && measure.unit.ends_with("a second"));
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["alloc", "tasks", "ring", "mpmc"]);
    }

    /// The reference solution runs the starter's own tests and benches:
    /// its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = starter.join("../.reference/runtime-parts");
        let mut compared = 0;
        for folder in ["tests", "tests/common", "examples"] {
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
                let read = |root: &Path| {
                    std::fs::read(root.join(folder).join(&file)).expect("a file just listed")
                };
                assert!(
                    read(&starter) == read(&reference),
                    "{folder}/{file} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        // Seven milestones, their helpers, and three benches.
        assert_eq!(compared, 11);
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
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
        }
        // The brief names what it must: the starter, the first command,
        // the benches, the rule for unsafe, the tools that look closer and
        // the reference to leave alone.
        for needed in [
            "learn/builds/runtime-parts",
            "cargo test --test m1_bump",
            "cargo run --release --example bench_alloc",
            "cargo run --release --example bench_pool",
            "cargo run --release --example bench_queue",
            "// SAFETY:",
            "Miri",
            "ThreadSanitizer",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("runtime").expect("the build is ready");
        assert_eq!(build.course, "rust");
        assert_eq!(build.course_title, "Systems programming in Rust");
        assert_eq!(build.path, "learn/builds/runtime-parts");
        for bench in ["bench_alloc", "bench_pool", "bench_queue"] {
            assert!(
                starter(&build)
                    .join(format!("examples/{bench}.rs"))
                    .is_file()
            );
        }
    }
}
