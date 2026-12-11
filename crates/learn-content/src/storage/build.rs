//! The course's build: a parallel filesystem of your own, then a real one.
//!
//! The starter crate and its tests are in `learn/builds/mini-pfs`, and a
//! reference solution that proves the tests can pass is in
//! `learn/builds/.reference/mini-pfs`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "pfs".to_owned(),
        title: "A parallel filesystem of your own, then a real one".to_owned(),
        about: "Write a small parallel filesystem in Rust, with a metadata server, storage servers that keep striped, mirrored and Reed-Solomon-coded objects in checksummed blocks, and a client that reads and writes them in parallel, tested in virtual time over a simulated network with a benchmark that finds its limits, then optionally deploy BeeGFS on your own laptops and measure it the same way.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/mini-pfs".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "scaling",
                "Aggregate read bandwidth of one shared file at stripe count 1, 2, 4 and 8 on 8 targets, 8 clients, beside the ceiling of count × 500 MB/s",
                "MB/s",
                false,
            ),
            measure(
                "creates",
                "Creates a virtual second with one metadata server, from 1 to 64 clients, beside 5 000 a client and the server's 50 000",
                "creates/s",
                false,
            ),
            measure(
                "rebuild",
                "Network bytes, in MiB, to rebuild a replaced target holding 16 MiB of a 64 MiB file over 8 targets (mirror) or 6 (4 + 2), under a mirror and under 4 + 2",
                "MiB",
                true,
            ),
            measure(
                "patterns",
                "Write bandwidth of 8 clients, a file each against one shared file, aligned to the 1 MiB stripe and shifted by one byte",
                "MB/s",
                false,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write, small, what runs under the training jobs of a cluster: a filesystem whose files live on many servers at once.

A **metadata server** that keeps the namespace: directories, inode numbers, lookup by path, readdir in name order, unlink and an atomic rename. **Storage servers** that keep objects in blocks of 64 KiB, each sealed with a CRC-32 you write, and never hand out a block that fails it. A **client** that asks the metadata server once for a file's layout and then reads and writes every storage server the range touches, in parallel, by the striping arithmetic. Then redundancy: **mirrors** that keep reading when a server drops and resync when it returns, and **Reed-Solomon over GF(2⁸)**, 4 + 2 by default, that survives any two lost targets and rebuilds one by reading four units for each it writes. Last, **a benchmark**, IOR and mdtest in small, that finds the limits of your design.

The servers and the client are state machines that never read a clock or touch a socket. A given driver runs a whole cluster, a metadata server, eight storage servers with their disks and up to 64 clients, over a simulated network in virtual time: deterministic tests, and measures that depend on your design and the cluster's stated speeds, not on your computer.

Part two is optional and not graded: your servers over real sockets, and BeeGFS deployed on your own laptops and measured with the real IOR and mdtest, beside your simulator's numbers.

It is about 1 400 lines of Rust for you, and about 60 more for part two's sockets, in one crate with no dependencies. The plumbing comes finished, marked GIVEN, so that what you write is the design: the wire's field-by-field reader and writer, the dispatch of each request and each operation, a rebuild's walk through its files, what a returning server keeps, and the benchmark's running of a phase. The decisions are yours: when a write applies, which copy is newest, when an object is served and which shards a decode may use.

**Why it is worth building**

A training job's checkpoint, a dataset's millions of small files and a rebuild that eats a cluster's bandwidth on a Tuesday afternoon are all a parallel filesystem at work, and each has a number a vendor will quote you. After this build each is a design you wrote and a limit you found: the metadata server's wall, the stripe count that stops helping, the bytes a rebuild costs under a mirror and under an erasure code.

Every lesson of the course has its place in it. *Parallel filesystems: metadata and data apart* is the design: the metadata server, the storage servers, the client between them, the size at close and the glimpse. *A filesystem on one machine* is the namespace and its rename. *Striping and I/O patterns* is the layout's arithmetic and two of the measures. *Disks and flash: what the device does* is the disk under each storage server and the moment a write is durable. *RAID and erasure coding* is the mirror, the code and the rebuild. *Benchmarking storage without lying* is the benchmark. *Checkpoints and burst buffers* is the shared file against a file each, and *Object storage* is what the build leaves out: a good paragraph for the write-up.

**How to start**

The starter is in this repository, in `learn/builds/mini-pfs`. Copy it into a new repository of your own, so that the build is yours from its first commit. From the course repository's root:

```bash
mkdir -p ~/code && cp -r learn/builds/mini-pfs ~/code/mini-pfs
```

```bash
cd ~/code/mini-pfs && git init && cargo test --test m1_wire
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/crc.rs` and `src/wire.rs` beside `tests/m1_wire.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the cluster's speeds, where the build is simpler than a real parallel filesystem, how the tests are written, how to run the program, how to take the measurements with the course's own numbers, and part two. It was built and tested with Rust 1.99.1; let chains need 1.88 or later.

**The rules**

1. **Write it yourself.** Do not copy from a filesystem, BeeGFS, Lustre, Ceph or any other, or from an erasure-coding library, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The read bandwidth and the creates after milestone 7, the rebuild's bytes after milestone 6, and the two patterns after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, the frame byte by byte, the measures with your predictions beside them, what it does not do), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**Where it is simpler than a real parallel filesystem**

- **One metadata server, which never fails.** Nor do the clients. Only storage servers drop, are restored or are replaced.
- **No locks and no client cache.** Clients writing the same bytes at once race, and the benchmark gives each client its own range of a shared file.
- **The size is learnt at close.** Until a close the metadata server knows the old size, and a glimpse asks the storage servers, as Lustre's does. In Lustre every stat glimpses the objects (the lesson's count); here only `Glimpse` does, and `Open` gives the metadata server's size.
- **Versions decide which copy is newest.** Every write carries a version stored beside each block, and a storage server refuses anything not newer than what it holds. A returning target serves no object until its rebuild has compared the versions of every reachable copy, copied what it is behind on and confirmed the object, so a target down while nothing was written comes straight back. A write that not every copy took is reported to the metadata server, so a rebuild never takes an older copy as newest; the object then stays unreadable until the newer copy returns. Neither BeeGFS's resync (its primary resyncs the files changed since it last reached its secondary) nor Lustre's is modelled. Unlinked objects are left on the disks.
- **What is promised, and what is not.** A read gives the bytes of the newest acknowledged write, or fails; it never gives older bytes. A degraded read of an erasure-coded file does not ask the metadata server for its witness: with m below k it does not need to; if it finds a row's versions split by a write under way, it reads again while they move. A read can fail for good: a write held by one copy whose disk is then replaced is gone, and an erasure-coded write that fails after it was sent can leave rows on too few shards of either version (the write hole). Those read as unavailable, never as older bytes, until a write covers them whole; an object every copy of which lost its disk before a rebuild confirmed the object on one stays unavailable for good, since no copy can say how far it was written. A disk keeps vouching for an object a rebuild confirmed on it, whatever happens to the other files on it.
- **Erasure-coded files take whole rows only**: a write must start on a row and is padded with zeros to whole rows, so it also overwrites the rest of its last row. Ceph's erasure-coded pools without `allow_ec_overwrites` are stricter still: whole-object writes and appends only (Ceph's documentation, Tentacle). The parity is not rotated among the targets.

**What to measure**

The program comes with the starter and runs your benchmark and the measures. Its numbers are in virtual seconds, so they do not depend on your machine:

```bash
cargo build --release && alias mini-pfs=\"$PWD/target/release/mini-pfs\"
```

```bash
mini-pfs measure scaling
```

The starter's `README.md` gives the command for each measure and the course's own numbers.

**Read bandwidth against the stripe count.** Predict from *Striping and I/O patterns*: a file striped over C targets reads at most C disks at once, so its ceiling is C × 500 MB/s until the clients' cards cap it. Say why the measure falls short of it.

**Creates against the clients.** Predict from *Parallel filesystems: metadata and data apart*: one client waits a round trip and the server's 20 µs for each create, 1 / (2 × 90 µs + 20 µs) = 5 000 a second, until the server's 50 000. Find the knee.

**The bytes of a rebuild.** Predict from *RAID and erasure coding*: a mirror reads the lost data once and a 4 + 2 code four times, and both write it once. The program prints the bytes and the MiB (bytes divided by 1 048 576); record the MiB.

**A file each against a shared file.** Predict from *Striping and I/O patterns* which targets each pattern uses, and what a transfer misaligned by one byte costs.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_wire",
            "The wire",
            "Write `crc32`, and `encode` and `decode` for the 27 messages of the protocol: the metadata server's requests, the storage servers' reads and writes and the resync's version requests, and the replies with their typed errors. A frame is the body's length and its CRC-32, both big-endian, then the body: a kind byte and the fields in a stated order, strings and byte strings with their lengths, layouts and attributes laid out to the byte. The CRC is zlib's, CRC-32/ISO-HDLC: reflected, starting from all ones and inverted at the end. A decoder refuses every malformed frame with a reason, in a stated order, and never panics or allocates more than the frame could hold. The reader and the writer of single fields come given; the frame, the order of the checks and every message's fields are yours.

The tests ask for the check value, the CRC of `123456789`, `cbf43926`, and five values from Python's `zlib.crc32`; a CRC without the reflection or the final inversion fails at once. One test shows an error of 15 bits that the CRC misses. Every message must come back as it went, frames are compared with ones laid out by hand, 500 random messages round-trip, every single-bit flip of a frame is refused for the right reason, and 20 000 random inputs must not make the decoder panic.

Afterwards you can lay out a protocol to the byte and say what a CRC catches and what it does not. This is the messages between client, metadata server and storage servers of *Parallel filesystems: metadata and data apart*.",
        ),
        milestone(
            "m2_namespace",
            "The namespace",
            "Write `Namespace` and the metadata server. Directories are tables of names to inode numbers, numbered from 2 and never reused; a path is looked up from the root one name at a time; readdir gives the names in byte order. Unlink removes a file or an empty directory. Rename is atomic: it checks everything before it changes anything, replaces a file by a file or an empty directory by a directory, and refuses to move a directory under itself. The metadata server answers each request with one reply and chooses each new file's layout round robin. Given: the namespace's fields, the check of a path's names, its listings, and the server's dispatch of each request; yours are the walk, every change and the cursor.

The tests take a sample tree through every case of rename and ask that every failed rename leaves the namespace exactly as it was and takes no inode number. Then eight seeds of 400 random operations are checked step by step against a `BTreeMap` model of every path.

Afterwards you can say what a rename costs a metadata server and why it is one request and not two. This is the namespace of *A filesystem on one machine* kept by the metadata server of *Parallel filesystems: metadata and data apart*.",
        ),
        milestone(
            "m3_layout",
            "Layouts",
            "Write `Layout`: the stripe size S and the stripe count C, and the arithmetic that puts byte o of a file in stripe o / S, object (o / S) mod C, at ((o / S) / C) × S + o mod S in that object. A byte range becomes one piece for each object it touches, in the order of its first byte in the file; the inverse gives a byte of an object back its place in the file, and the objects' sizes give the file's size. Targets are chosen round robin from a cursor that moves on by each layout's width. The check of a spec comes given.

The tests take the lesson's worked offsets: byte 10 MiB + 5 of a file in 1 MiB stripes over 4 objects is in stripe 10, object 2, at 2 MiB + 5. Every range in small layouts is checked byte by byte, ranges at a stripe boundary are asserted piece by piece, and no range shorter than (C − 2) × S + 2 bytes touches every object.

Afterwards you can say on which servers any byte of a file lies. This is *Striping and I/O patterns*.",
        ),
        milestone(
            "m4_data",
            "Data",
            "Write the storage server, and the client's writes, reads, glimpse and close. A storage server keeps each object in blocks of 64 KiB, each followed by its CRC-32, reads a block it covers only in part before it writes it back whole, writes all the blocks of a request in one disk write, and answers only when that write is done. The client cuts a range into pieces and sends them all at once; a read is clipped to the size the client knows, holes read as zeros, and the size reaches the metadata server at close. The client's dispatch of each operation, its namespace operations and its close come given; its writes, reads and glimpse are yours. A storage server refuses a range near 2⁶⁴ or a read too large for a frame, and never panics.

The tests read the disks themselves: the blocks and their CRCs, every block durable at the moment the client hears its write is done, a damaged block refused. One- and two-byte reads at every stripe boundary, a short read at the end of the file, random writes and reads against a model, a write over four targets more than twice as fast as over one, and a second client that sees the old size until the close and the true one by a glimpse.

Afterwards you know why `stat` on a parallel filesystem can cost a request to every server a file is on. This is the data path and the size glimpse of *Parallel filesystems: metadata and data apart*, on the disks of *Disks and flash: what the device does*.",
        ),
        milestone(
            "m5_mirror",
            "Mirrors",
            "Mirrored layouts keep each object on two targets. Every write carries a version, your client's counter and its id, and goes to every copy that is not offline; a storage server keeps the version beside each block and refuses a write or a rebuild's `Put` that is not newer. A write that not every copy took is reported to the metadata server. A read takes the first copy that is not offline and fails over to the next. A target that comes back serves no object until its rebuild has asked every reachable copy for its versions, copied the blocks it is behind on from the copy holding the newest, and confirmed the object; a block whose newest acknowledged version is out of reach stays unconfirmed while a copy has not answered, and is tried again when another target returns; once every copy has answered it is marked lost, reads as unavailable, never as older bytes, and is readable again once a write covers it whole. A copy back from a fault refuses a write of part of a block its rebuild has not brought up yet, and keeps only that write's version, so a failed write never comes back over a later acknowledged one. The driver drops targets, restores them and replaces their disks, and runs each resync as a rebuild on one of your clients. The decisions are yours: when a write applies, which copies it goes to, which copy is the source, and when an object is served.

The tests drop a target while a read is on its way, ask that nothing more is sent to a target known to be down, and read during a resync. A target down while nothing was written comes back copying nothing. Both copies are dropped in turn, in every order and with either disk replaced: the stale one must never be read, and must be resynced from the newer one when it returns. One scripted write is run again and again with a target dropped after each of its events in turn, each of the four copies: every time the write must succeed, the resync must complete, and the resynced copy alone must hold every byte. An object both of whose disks were replaced, the second before the first was rebuilt, must never be confirmed, and a write sent again after its report was stale must be reported again. A client writing small parts back to back while a copy is rebuilt must not leave that copy behind, and a copy confirmed on a replaced disk must be kept when another file on that disk is lost. A write that only a copy not yet confirmed took must not be done, and after a write that one copy made durable and the client saw fail, the two copies must end the same, version and bytes. Five races are swept event by event, a write during a resync among them, and after each every read must give the newest bytes or fail.

Afterwards you can say what a mirror survives and what its resync costs. This is mirroring in *RAID and erasure coding*.",
        ),
        milestone(
            "m6_erasure",
            "Erasure coding",
            "Write GF(2⁸) on the polynomial 0x11D with its exp and log tables, Gauss-Jordan inversion in the field, and a k + m Reed-Solomon code, with m below k so that the shards a write missed can never decode a row alone, whose matrix is Plank and Ding's: the Vandermonde matrix times the inverse of its top k rows. The client writes whole rows only, encodes their parity and writes every shard at once; a read whose data shards fail decodes from k shards that hold the same version of each row, the newest that k of them hold, with the given `Gather` collecting them; a rebuild reads k units for each unit it writes.

The tests check the field against multiplication done the slow way for all 65 536 pairs, the lesson's 4 + 2 parity rows, `1b 1c 12 14` and `1c 1b 14 12`, and its \"Learn RAID well!\". Every combination of losses decodes for seven codes up to 10 + 4, reads survive any two of six targets lost, a rebuild of each shard reads exactly 4 units for each of its 8, and a corrupt survivor costs exactly one read more and is never used. A write interrupted on four targets must never decode as a mix of two versions, and blank disks must never decode as zeros. A random model of a mirror and a 4 + 2 file under drops, restores and replaced disks checks every read against what was acknowledged, checks that every copy holds the same version and bytes whenever all is quiet, and at the end computes from the disks which units are truly lost: those must read as an error, and every other unit right.

Afterwards you can price a rebuild in bytes before you start it. This is Reed-Solomon in *RAID and erasure coding*.",
        ),
        milestone(
            "m7_bench",
            "The benchmark",
            "Write `ior` and `mdtest`: many clients at once, a file each or one shared file, writes then reads in transfers of a stated size, or creates, stats and removes; each phase timed from its first operation to its last, in virtual seconds, and every byte read checked. Running a phase on the cluster comes given. `mini-pfs bench` runs them with flags.

The tests assert what holds for any correct design: the phases' times come from the operations, the pattern is where IOR puts it, read bandwidth grows with the stripe count and stays under the disks' ceiling, a misaligned transfer touches two objects, and creates run at 5 000 a second for one client and climb to the metadata server's 50 000, never past it.

Afterwards you have the four measures of this page, and you know which number in a vendor's table is the metadata server's. This is *Benchmarking storage without lying*.",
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
        starter(&project()).join("../.reference/mini-pfs")
    }

    /// The modules the starter leaves to write.
    const SOURCES: [&str; 11] = [
        "lib.rs",
        "crc.rs",
        "wire.rs",
        "namespace.rs",
        "mds.rs",
        "layout.rs",
        "storage.rs",
        "client.rs",
        "erasure.rs",
        "bench.rs",
        "tcp.rs",
    ];

    /// The modules the starter gives finished, the same in both.
    const GIVEN: [&str; 6] = [
        "time.rs",
        "rng.rs",
        "network.rs",
        "disk.rs",
        "cluster.rs",
        "main.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "pfs");
        assert_eq!(
            build.title,
            "A parallel filesystem of your own, then a real one"
        );
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches(". ").count() == 0 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        // What the owner does is the app's to fill in.
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter(&build);
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
            "tests/common/mod.rs",
            "tests/p2_tcp.rs",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in SOURCES.iter().chain(&GIVEN) {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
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
            // Each milestone names the lesson it stands on.
            assert!(
                milestone.body.contains('*') && milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
            );
        }

        // No test file is left without a milestone, but part two's.
        let test_files: BTreeSet<String> = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "rs"))
            .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        let mut expected: BTreeSet<String> =
            build.milestones.iter().map(|m| m.id.clone()).collect();
        expected.insert("p2_tcp".to_owned());
        assert_eq!(test_files, expected);
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        let mut ids = BTreeSet::new();
        for measure in &build.measures {
            assert!(ids.insert(&measure.id), "{} is there twice", measure.id);
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["scaling", "creates", "rebuild", "patterns"]);
        // Bandwidth and rates are better higher; the rebuild's bytes lower.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                measure.id == "rebuild",
                "{}",
                measure.id
            );
        }

        // The README runs the commands the program has, and the program
        // runs the settings the labels give.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "mini-pfs measure scaling\n",
            "mini-pfs measure creates\n",
            "mini-pfs measure rebuild\n",
            "mini-pfs measure patterns\n",
            "alias mini-pfs=\"$PWD/target/release/mini-pfs\"",
            "cargo test --test p2_tcp",
            "PFS_ALLOW_NO_SOCKET=1",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        assert!(
            readme.contains("built and tested with Rust 1.99.1; let chains need 1.88 or later")
        );
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        for needed in [
            "(\"measure\"), Some(\"scaling\")",
            "for count in [1u16, 2, 4, 8]",
            "for clients in [1u16, 2, 4, 8, 10, 12, 16, 32, 64]",
            "(\"4 + 2\", LayoutSpec::erasure(MIB, 4, 2))",
            "LayoutSpec::mirrored(MIB, 4)",
            "for offset in [0u64, 1]",
        ] {
            assert!(main.contains(needed), "main.rs does not say {needed:?}");
        }
        assert!(build.measures[0].label.contains("count × 500 MB/s"));
        assert!(build.measures[1].label.contains("from 1 to 64 clients"));
        assert!(
            build.measures[2]
                .label
                .contains("under a mirror and under 4 + 2")
        );
        // Nothing the program runs writes to a disk or opens a socket.
        assert!(!main.contains("/tmp") && !main.contains("std::net"));
    }

    /// The starter's every body is still to write, and the reference's
    /// none.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let starter = starter(&project());
        let reference = reference();
        let read = |root: &Path, file: &str| {
            std::fs::read_to_string(root.join("src").join(file))
                .unwrap_or_else(|_| panic!("src/{file} is missing"))
        };
        let mut todos = 0;
        for file in SOURCES {
            todos += read(&starter, file).matches("todo!()").count();
            assert!(
                !read(&reference, file).contains("todo!"),
                "the reference's src/{file} is not finished"
            );
            // The documentation is the specification, and it is the same
            // in both; and what the starter gives, marked GIVEN, is the
            // reference's own: every line of the starter but its `todo!()`
            // and its comments is in the reference too.
            let documented = read(&reference, file);
            for line in read(&starter, file).lines() {
                let line = line.trim();
                let comment = line.starts_with("//") && !line.starts_with("///");
                let kept = line.starts_with("///") || line.starts_with("//!") || !comment;
                if kept && line != "todo!()" && !line.starts_with("#![allow(") {
                    assert!(
                        documented.contains(line),
                        "src/{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert_eq!(todos, 66, "the bodies left to write");
        // The finished modules are finished in both.
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
                "src/{file} differs between the starter and the reference"
            );
            assert!(read(&starter, file).starts_with("//! GIVEN"));
        }
        // No unsafe code, in either.
        for file in SOURCES.iter().chain(&GIVEN) {
            for root in [&starter, &reference] {
                assert!(
                    !read(root, file).contains("unsafe {"),
                    "src/{file} has unsafe code"
                );
            }
        }
        for root in [&starter, &reference] {
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(!manifest.contains("rust-version"));
        }
    }

    /// The reference solution runs the starter's own tests and program:
    /// its copies of them are the same, byte for byte.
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
        // Seven milestones, part two and their helpers.
        assert_eq!(compared, 9);
        for file in ["Cargo.toml", "Cargo.lock", ".gitignore", "README.md"] {
            assert!(
                std::fs::read(starter.join(file)).unwrap()
                    == std::fs::read(reference.join(file)).unwrap(),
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
            // The learner is "you".
            for word in [" he ", " his ", " him "] {
                assert!(!text.contains(word), "{word:?} in: {text}");
            }
        }
        for needed in [
            "learn/builds/mini-pfs",
            "cargo test --test m1_wire",
            "cargo build --release && alias mini-pfs=\"$PWD/target/release/mini-pfs\"",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "**One metadata server, which never fails.**",
            "**No locks and no client cache.**",
            "**The size is learnt at close.**",
            "**Versions decide which copy is newest.**",
            "**What is promised, and what is not.**",
            "**Erasure-coded files take whole rows only**",
            "*Disks and flash: what the device does*",
            "*A filesystem on one machine*",
            "*RAID and erasure coding*",
            "*Parallel filesystems: metadata and data apart*",
            "*Striping and I/O patterns*",
            "*Object storage*",
            "*Checkpoints and burst buffers*",
            "*Benchmarking storage without lying*",
            "Rust 1.99.1; let chains need 1.88 or later",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course.
        let mut titles: Vec<String> = Vec::new();
        for course in crate::map::stages().into_iter().flat_map(|s| s.courses) {
            if course.id == "storage" {
                titles.extend(course.topics.iter().map(|t| (*t).to_owned()));
                titles.extend((course.lessons)().into_iter().map(|l| l.title));
            }
        }
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                // The pieces between single stars that are not bold.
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

    /// The numbers the page quotes, worked out here and checked against
    /// the tests and the code that assert them.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let starter = starter(&build);
        let body = |at: usize| build.milestones[at].body.as_str();
        let read = |file: &str| std::fs::read_to_string(starter.join(file)).unwrap();

        // m1: CRC-32/ISO-HDLC, worked here bit by bit: reflected
        // polynomial 0xEDB88320, all ones in, inverted out.
        let crc = |bytes: &[u8]| {
            let mut c = !0u32;
            for &b in bytes {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 == 1 {
                        (c >> 1) ^ 0xEDB8_8320
                    } else {
                        c >> 1
                    };
                }
            }
            !c
        };
        assert_eq!(crc(b"123456789"), 0xCBF4_3926);
        assert_eq!(
            crc(b"The quick brown fox jumps over the lazy dog"),
            0x414F_A339
        );
        let m1 = read("tests/m1_wire.rs");
        assert!(body(0).contains("`cbf43926`") && m1.contains("0xCBF4_3926"));
        assert!(m1.contains("0x414F_A339"));
        assert!(body(0).contains("500 random messages") && m1.contains("for _ in 0..500"));
        assert!(body(0).contains("20 000 random inputs") && m1.contains("for _ in 0..20_000"));
        assert!(body(0).contains("the 27 messages") && m1.contains("for kind in 1..=27"));

        // m2: eight seeds of 400 operations.
        let m2 = read("tests/m2_namespace.rs");
        assert!(m2.contains("for seed in 1..=8") && m2.contains("for step in 0..400"));
        assert!(body(1).contains("eight seeds of 400 random operations"));

        // m3: Striping and I/O patterns. Byte 10 MiB + 5, S = 1 MiB, C = 4.
        let (mib, s, c) = (1u64 << 20, 1u64 << 20, 4u64);
        let o = 10 * mib + 5;
        assert_eq!(
            (o / s, (o / s) % c, (o / s) / c * s + o % s),
            (10, 2, 2 * mib + 5)
        );
        assert!(body(2).contains("in stripe 10, object 2, at 2 MiB + 5"));
        let m3 = read("tests/m3_layout.rs");
        assert!(m3.contains("(10, 2, 2 * MIB + 5)"));
        assert!(body(2).contains("(C − 2) × S + 2") && m3.contains("(u64::from(c) - 2) * s + 2"));

        // m4: a write over four targets more than twice as fast as over one.
        let m4 = read("tests/m4_data.rs");
        assert!(m4.contains("w4 * 2 < w1") && body(3).contains("more than twice as fast"));

        // m5: each of the four copies.
        let m5 = read("tests/m5_mirror.rs");
        assert!(m5.contains("for target in 0..4") && body(4).contains("each of the four copies"));

        // m6: the lesson's parity rows and "Learn RAID well!".
        let m6 = read("tests/m6_erasure.rs");
        assert!(m6.contains("vec![0x1B, 0x1C, 0x12, 0x14], vec![0x1C, 0x1B, 0x14, 0x12]"));
        assert!(body(5).contains("`1b 1c 12 14` and `1c 1b 14 12`"));
        assert!(m6.contains("Learn RAID well!") && m6.contains("(10, 4)"));
        assert!(body(5).contains("seven codes up to 10 + 4"));
        assert!(m6.contains("4 * 8,") && body(5).contains("exactly 4 units for each of its 8"));
        assert!(body(5).contains("all 65 536 pairs") && 256 * 256 == 65_536);

        // The limits the build names: m below k, and lost blocks.
        assert!(m3.contains("m >= k") && m6.contains("fn a_code_with_m_at_least_k_is_refused"));
        assert!(read("src/layout.rs").contains("&& m < k &&"));
        assert!(body(5).contains("with m below k"));
        let readme = read("README.md");
        assert!(readme.contains("**An erasure code needs m below k.**"));
        assert!(m5.contains("fn a_write_held_by_one_copy_whose_disk_is_replaced_is_unavailable"));
        assert!(body(4).contains("is readable again once a write covers it whole"));
        assert!(readme.contains("a write that covers it whole makes it readable again"));
        assert!(readme.contains("**An object only blank disks answer for stays unreadable.**"));
        assert!(m5.contains("fn copies_that_all_lost_their_disks_confirm_nothing"));
        assert!(m5.contains("fn a_busy_writer_does_not_leave_a_copy_behind"));
        assert!(m6.contains("fn a_degraded_read_racing_a_write_reads_again"));
        assert!(m5.contains("fn a_confirmed_copy_is_kept_when_another_file_on_its_disk_is_lost"));
        assert!(readme.contains("read them first"));
        assert!(
            build
                .brief
                .contains("does not ask the metadata server for its witness")
        );
        assert!(build.brief.contains("stays unavailable for good"));

        // m7 and the creates measure: one create costs a round trip of
        // 2 × 90 µs and the server's 20 µs; the server does one a 20 µs.
        let common = read("src/cluster.rs");
        assert!(common.contains("mds_op: Duration::from_micros(20)"));
        assert!(read("src/network.rs").contains("Duration::from_micros(90)"));
        let one = 1.0 / (2.0 * 90e-6 + 20e-6);
        assert!((one - 5_000.0f64).abs() < 1e-6);
        assert!((1.0 / 20e-6 - 50_000.0f64).abs() < 1e-6);
        assert!(
            build
                .brief
                .contains("1 / (2 × 90 µs + 20 µs) = 5 000 a second")
        );
        let m7 = read("tests/m7_bench.rs");
        assert!(m7.contains("(one - 5_000.0).abs() < 100.0") && m7.contains("many <= 50_000.0"));
        assert!(read("src/disk.rs").contains("bandwidth: 500_000_000"));

        // The README's rebuild arithmetic: 16 MiB lost, read once or four
        // times, written once.
        let readme = read("README.md");
        assert!(readme.contains("16 MiB once") && readme.contains("80 MiB in all"));
        assert_eq!((16 + 16, 4 * 16 + 16), (32, 80));

        // The honest count of the lines the starter leaves to write: the
        // reference's lines of code, not blank and not comments, less the
        // starter's, in every module but `lib.rs`.
        let code = |root: &Path, file: &str| {
            std::fs::read_to_string(root.join("src").join(file))
                .unwrap()
                .lines()
                .filter(|line| {
                    let line = line.trim();
                    !line.is_empty() && !line.starts_with("//")
                })
                .count()
        };
        let reference = reference();
        let lines = |file: &str| code(&reference, file) - code(&starter, file);
        let sockets = lines("tcp.rs");
        let yours: usize = SOURCES[1..]
            .iter()
            .filter(|file| **file != "tcp.rs")
            .map(|file| lines(file))
            .sum();
        assert!(
            yours + sockets <= 1_500,
            "{yours} lines and {sockets} for the sockets: more than 1 500"
        );
        assert!((1_350..=1_450).contains(&yours), "{yours} lines to write");
        assert!((40..=80).contains(&sockets), "{sockets} lines of sockets");
        assert!(build.brief.contains("about 1 400 lines of Rust for you"));
        assert!(readme.contains("about 1 400 lines of Rust"));
        let client = lines("client.rs");
        assert!((400..=480).contains(&client) && readme.contains("about 440."));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("pfs").expect("the build is ready");
        assert_eq!(build.course, "storage");
        assert_eq!(build.course_title, "Storage systems");
        assert_eq!(build.path, "learn/builds/mini-pfs");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
