//! The course's build: a Parquet reader written from the bytes up.
//!
//! The starter crate and its tests are in `learn/builds/parquet-reader`,
//! and a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/parquet-reader`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "parquet".to_owned(),
        title: "A columnar file reader".to_owned(),
        about: "Write a Parquet reader from the specification with the standard library alone: Thrift's compact protocol, the footer and its flattened schema, PLAIN, bit-packing and the run-length hybrid, dictionary pages and definition levels into Arrow's layout, Snappy, version 2 pages in DELTA_BINARY_PACKED, and a scan that fetches only the chunks it needs and skips row groups by their statistics, every cost predicted first and then measured.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/parquet-reader".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "fetched",
                "Two columns of a million trips where started_at is on the last day: the bytes fetched, as a share of the file",
                "% of the file",
                true,
            ),
            measure(
                "int64",
                "A million rows of trip_id, an INT64 in PLAIN and Snappy, decoded from memory: your rate, beside pyarrow's",
                "million rows/s",
                false,
            ),
            measure(
                "strings",
                "A million rows of station, strings in a dictionary, decoded from memory: your rate, beside pyarrow's",
                "million rows/s",
                false,
            ),
            measure(
                "snappy",
                "The decoding of trip_id: the share of its time that Snappy alone takes",
                "% of the time",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to read the file format that every lakehouse table, every `read_parquet` and every Spark scan stands on.

A **Parquet reader**, in Rust, with nothing but the standard library. It starts where every reader starts, at the last 8 bytes of the file: they give the length of the **footer**, and the footer, in **Thrift's compact protocol**, gives everything else. You read it into plain Rust types, the schema flattened into columns with their types and levels, the row groups, and every column chunk's offsets, sizes, codec and statistics. Then the pages: **PLAIN** for every physical type, **bit-packing** and the **hybrid of run lengths and bit-packing**, **dictionary pages**, and the **definition levels** that put the nulls back, into a column laid out as Arrow lays it. You decode **Snappy** from its two-page description. You make the reader **read less**: through a source that is asked for byte ranges, a projection fetches only its columns' chunks, and a filter skips the row groups whose **min and max** rule it out. Last, **version 2 pages** and `DELTA_BINARY_PACKED`, the encoding that stores sorted numbers as their small differences.

Before each measurement you predict what it will show. At the end you have a reader you wrote, files from pyarrow it reads value for value, and a table of where the bytes and the time go.

It is about 1 900 lines of Rust for you, in one crate with no dependencies. Expect 40 to 55 hours; milestones 2, 4 and 6 are the steepest.

**Why it is worth building**

A Delta or Iceberg table is a folder of Parquet files, and every engine you will use reads them the same way: footer first, then only the chunks a query needs. `row_group_size`, a sort before a write, `use_dictionary`, `compression=\"snappy\"` and the statistics a writer keeps are settings in a config until you have read the bytes they produce. After this build each is a line of code you wrote and a cost you measured.

Every lesson of the course has its place in it. *Encodings: the same values in fewer bits* is milestones 3 and 7. *Compression: what it costs and what it saves* is milestone 5. *Parquet from the footer up* is milestones 1, 2 and 4, on the lesson's own file of 1 496 bytes. *Nested data: repetition and definition levels* is the levels of milestone 4. *Skipping the data you do not need* and *Files on object storage: ranges, sizes and small files* are milestone 6, and *Rows against columns* is why it pays. *Arrow: a layout made for the CPU* is the shape of what comes out. And the lab, *Take a file apart*, took one of these files apart with programs written for you; here you write the reader.

It is also systems work a stranger can read: a binary format read from its specification, a reader that a damaged file cannot make panic, and its answers checked against pyarrow and DuckDB.

**How to start**

The starter is in this repository, in `learn/builds/parquet-reader`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
mkdir -p ~/code && cp -r learn/builds/parquet-reader ~/code/parquet-reader
```

```bash
cd ~/code/parquet-reader && git init && cargo test --test m1_thrift
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/thrift.rs` beside `tests/m1_thrift.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the four specifications, where the build is simpler than a real reader, the conventions the tests fix, how to run the program, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from parquet-rs, from Arrow or from another reader, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The bytes fetched after milestone 6, the rates and the share of Snappy after milestone 7. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, the path from the last 8 bytes to a column, the table with your predictions beside it and the machine it is from, what a damaged file does), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

Eight small files in the starter's `tests/data` were written by pyarrow 26.0.1, each with a dump beside it of what pyarrow reads in it: every value of every column, and the footer's numbers for every chunk. The tests compare your reader with those dumps value for value, and DuckDB 2.0.1 reads the same. Where the specification or a lesson works an example, the test uses its bytes. Everything else is made by hand to break one rule: a footer, a page header, a Snappy block, cut at every byte or set to values that break it. Every one must come back as an error, never as a panic.

Milestone 6 reads through a source that writes down every range it is asked for. A scan that returns the right rows but reads a chunk too many, or a row group its statistics rule out, fails.

**What to measure**

Measure with a release build on a machine that is doing nothing else, and note which machine. The program comes with the starter and stands on your library: it prints a file's schema, footer and first rows, counts with a filter and the bytes it took, and times a column. A script writes the test data, a million trips sorted by time:

```bash
python3 tools/make_files.py --bench ~/pq-data
```

```bash
cargo run --release -- count ~/pq-data/trips-1m.parquet --select station,fare_cents where started_at '>=' 2026-12-14T00:00:00
```

The starter's `README.md` gives the commands for each of the four.

**Bytes fetched for a selective query.** Two columns of the million trips, for the trips of the last day. Predict the bytes from the chunk sizes the footer gives, and which row groups the bounds of `started_at` rule out.

**Rows a second for an INT64 column.** `trip_id`, PLAIN and Snappy, decoded from memory, beside `pyarrow.parquet.read_table` on the same column.

**Rows a second for a string column.** `station`, in a dictionary, the same way. Predict which of the two is further behind pyarrow.

**The share of the time in Snappy.** The decoding of `trip_id`, against a pass that only decompresses its pages. Predict it before you look.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_thrift",
            "Thrift's compact protocol",
            "Write `thrift::Reader`: a varint, 7 bits a byte with the lowest group first, so that `AC 02` is 300; zigzag, so that small negative numbers stay short; a field header whose high 4 bits are the step from the last field's id, or 0 and the id itself after it; a bool whose value is its header's type; binaries, doubles and lists of both forms. Then `skip`, which steps over a value of any type, a struct up to its stop byte, a list element by element, a map pair by pair, and follows containers no deeper than 64.

The tests read the first bytes of the lesson's footer, `15 02 19 6c 48 05 trips 15 0a 00`, a field at a time, and the lesson's `EE 01`, which is 238 and, after the zigzag, 119. Then a struct with a field of every type, which `skip` must leave exactly at its end. Last, every cut of it, structs nested a million deep and thousands of random inputs, each an error and none a panic.

Afterwards you can read a footer by hand and by code, and a field your reader has never heard of costs it nothing. This is the protocol of *Parquet from the footer up*.",
        ),
        milestone(
            "m2_footer",
            "The footer",
            "Write `footer_length`, `read_metadata` and `parse_metadata`. The last 4 bytes of a file are `PAR1`, the 4 before them the footer's length, little-endian, and the footer is the `FileMetaData` struct: the schema as a list in depth-first order, which you flatten into columns with their paths and their maximum definition and repetition levels, the row groups, and for each column chunk its codec, encodings, offsets, sizes and statistics. A file that is not Parquet is `NotParquet`; a footer that breaks a rule, a missing field, a schema that is not a tree, row groups that do not add up, is `Corrupt`.

The tests read the lesson's file, 1 496 bytes whose footer of 773 starts at byte 715, field by field, and every file in `tests/data` against pyarrow's numbers for every chunk. Then footers made by hand: a nested schema, fields from a newer writer, older converted types, and a footer that breaks each rule in turn. Every cut of the lesson's file is an error.

Afterwards a file's footer is a table you can print, and you know why a reader starts at the end. This is the footer of *Parquet from the footer up*, and the levels of *Nested data: repetition and definition levels*.",
        ),
        milestone(
            "m3_values",
            "Values",
            "Write `plain`, `unpack`, `hybrid` and `hybrid_with_length`. PLAIN is the values one after another: booleans a bit each, the first in the lowest bit, numbers little-endian, a byte array behind a 4-byte length. Bit-packing gives every value exactly its width, so that 0 to 7 at 3 bits are the three bytes `88 C6 FA`. The hybrid of run lengths and bit-packing is runs of either kind, its header's lowest bit saying which, and it holds the levels, the dictionary indices and booleans of every page to come.

The tests take the lesson's examples first, then every width from 0 to 32 in the hybrid and from 1 to 64 in bit-packing, against the tests' own packer, cut at every byte. A count that the bytes cannot hold is an error before any room is made.

Afterwards you can say why a column of a million nulls costs a few bytes, and why the width of a dictionary index grows by one bit when the dictionary doubles. This is *Encodings: the same values in fewer bits*.",
        ),
        milestone(
            "m4_pages",
            "Pages",
            "Write `parse_page_header`, `read_chunk` and `Array`. A column chunk is pages, each a header in Thrift and its body: a dictionary page first, if there is one, then data pages whose bodies are the definition levels, behind a 4-byte length, and the values of the rows that are not null, in PLAIN or as indices into the dictionary. What comes out has a slot for every row, a null holding the zero of its type, and a validity bitmap, as Arrow lays a column. A page of more than 2^24 values is refused before it is read.

The tests read every column of the lesson's file, where the 3 notes of 16 rows come back with a bitmap of `00 0D`, then every column of the uncompressed files and of a table of every physical type, against pyarrow's reading, value for value. Then chunks made by hand: a dictionary that is not first, an index past its end, a level over the maximum, pages that hold more rows than the chunk.

Afterwards you can turn any page of an uncompressed file back into rows. This is the data page of *Parquet from the footer up*, the levels of *Nested data: repetition and definition levels*, and the layout of *Arrow: a layout made for the CPU*.",
        ),
        milestone(
            "m5_snappy",
            "Snappy",
            "Write `snappy::decompress`. A block is its length as a varint, then elements: a literal, whose length is in its tag or in 1 to 4 bytes after it, or a copy of bytes already written, with an offset in 11 bits, 2 bytes or 4. A copy may be longer than its offset, and then it reads what it writes, so that `xababab` is the literal `xab` and a copy of 4 from 2 back. Then `decompress`, which runs a page body through its chunk's codec, so that the compressed files read.

The tests start with the format description's own block, `07 08 78 61 62 01 02`, then every form of length and offset, an offset of 1 that repeats a byte 64 times, and every way a block can lie: a copy from before the start, a length it does not keep, 4 GiB promised in five bytes. Then the compressed files, value for value.

Afterwards you know what Snappy trades: no entropy coding, so a fraction of what a general compressor saves, at a speed that a page can afford. This is *Compression: what it costs and what it saves*.",
        ),
        milestone(
            "m6_reading_less",
            "Reading less",
            "Write `Source`, `ParquetFile`, `may_match` and `matches`. A file opens in two reads, the last 8 bytes and the footer, and a chunk is one read of exactly its range. A scan asks the statistics of each row group first: a min and a max that rule the predicate out mean the group is not read at all. In a group that may match it reads the filter's column, and the other columns only when a row matched. Integers compare as signed numbers, strings as unsigned bytes, and a float's `NaN` matches nothing but `!=`.

The tests count every range. For the lesson's `SELECT station, fare_cents` the reader fetches 8 + 773 + 120 + 65 + 71 + 33 = 1 070 bytes of 1 496, and a scan of the file in eight row groups sorted by time reads exactly the chunks the footer says it must, the rows checked against pyarrow's, filtered by brute force.

Afterwards you can predict the bytes a query on object storage fetches before you run it. This is *Skipping the data you do not need*, the projection of *Rows against columns*, and the ranges of *Files on object storage: ranges, sizes and small files*.",
        ),
        milestone(
            "m7_v2_delta",
            "Version 2 pages and DELTA_BINARY_PACKED",
            "Write `delta_binary_packed` and the version 2 data page. The encoding stores the first value, then blocks of differences: each block its smallest difference, a width for each miniblock, and the rest bit-packed at those widths, with arithmetic that wraps. A version 2 page puts the lengths of its levels in its header, never compresses them, and says whether its values are compressed at all.

The tests start with the specification's two examples, 1 to 5, and 7 5 3 1 2 3 4 5, which is the eight bytes `08 01 08 0E 03 02 C0 3F`, then sequences of every shape through the tests' own encoder, and the files pyarrow wrote with `data_page_version=\"2.0\"`. The last test reads every Parquet file in a folder you name with `PARQUET_FILES`.

Afterwards you can say why a sorted timestamp costs a few bits a row and a shuffled one 64. This is the delta encoding of *Encodings: the same values in fewer bits*.",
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
        starter(&project()).join("../.reference/parquet-reader")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 9] = [
        "lib.rs",
        "error.rs",
        "thrift.rs",
        "meta.rs",
        "encoding.rs",
        "array.rs",
        "page.rs",
        "snappy.rs",
        "scan.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "parquet");
        assert_eq!(build.title, "A columnar file reader");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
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
            ".gitignore",
            "README.md",
            "src/main.rs",
            "tests/common/mod.rs",
            "tests/common/json.rs",
            "tools/make_files.py",
            "tools/time_pyarrow.py",
            "tools/check_duckdb.py",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in SOURCES {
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
                milestone.body.contains("*") && milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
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
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["fetched", "int64", "strings", "snappy"]);
        // Rates are better higher; shares lower.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                measure.id == "fetched" || measure.id == "snappy",
                "{}",
                measure.id
            );
        }
        // The commands the labels stand for are the ones the starter's
        // README runs, and the program and the script know them.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "python3 tools/make_files.py --bench ~/pq-data",
            "pr count ~/pq-data/trips-1m.parquet --select station,fare_cents where started_at '>=' 2026-12-14T00:00:00",
            "pr bench ~/pq-data/trips-1m.parquet trip_id",
            "pr bench ~/pq-data/trips-1m.parquet station",
            "python3 tools/time_pyarrow.py ~/pq-data/trips-1m.parquet trip_id",
            "python3 tools/time_pyarrow.py ~/pq-data/trips-1m.parquet station",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        assert!(
            build
                .brief
                .contains("python3 tools/make_files.py --bench ~/pq-data")
        );
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        for usage in [
            "parquet-reader count FILE [--select COLUMN,COLUMN...] where COLUMN OP VALUE",
            "parquet-reader bench FILE COLUMN [--runs N]",
        ] {
            assert!(main.contains(usage), "main.rs does not offer {usage:?}");
        }
        // The script writes a million trips, sorted, in 8 row groups.
        let script = std::fs::read_to_string(starter(&build).join("tools/make_files.py"))
            .expect("make_files.py");
        assert!(script.contains("trips(1_000_000, seed=1, ordered=True)"));
        assert!(script.contains("row_group_size=125_000"));
        assert_eq!(1_000_000 / 125_000, 8);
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
            // in both: every line of it in the starter is in the
            // reference too.
            let documented = read(&reference, file);
            for line in read(&starter, file).lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        documented.contains(line),
                        "src/{file}: the reference does not say {line:?}"
                    );
                }
            }
            // No unsafe code, in either.
            for root in [&starter, &reference] {
                assert!(
                    !read(root, file).contains("unsafe {"),
                    "src/{file} has unsafe code"
                );
            }
        }
        assert!(todos >= 50, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(manifest.contains("rust-version = \"1.85\""));
        }
    }

    /// Every file under `folder` of `root`, by its path below `root`.
    fn files(root: &Path, folder: &str) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut open = vec![root.join(folder)];
        while let Some(dir) = open.pop() {
            for entry in std::fs::read_dir(&dir).unwrap_or_else(|_| panic!("{folder} is missing")) {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    open.push(path);
                } else {
                    let below = path.strip_prefix(root).expect("below the root");
                    found.insert(below.to_string_lossy().into_owned());
                }
            }
        }
        found
    }

    /// The reference solution runs the starter's own tests, data, tools
    /// and program: its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = reference();
        let mut compared = 0;
        for folder in ["tests", "tools"] {
            let names = files(&starter, folder);
            assert_eq!(
                names,
                files(&reference, folder),
                "{folder} holds other files"
            );
            for file in names {
                assert!(
                    std::fs::read(starter.join(&file)).unwrap()
                        == std::fs::read(reference.join(&file)).unwrap(),
                    "{file} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        // Seven milestones, their two helpers, 8 files and 8 dumps, and 3
        // scripts.
        assert_eq!(compared, 7 + 2 + 16 + 3);
        for file in [
            "src/main.rs",
            "src/error.rs",
            "Cargo.toml",
            "Cargo.lock",
            "README.md",
        ] {
            assert!(
                std::fs::read(starter.join(file)).unwrap()
                    == std::fs::read(reference.join(file)).unwrap(),
                "{file} differs between the starter and the reference"
            );
        }
        // The test files are small: a few hundred KiB in all.
        let bytes: u64 = files(&starter, "tests/data")
            .iter()
            .map(|f| std::fs::metadata(starter.join(f)).unwrap().len())
            .sum();
        assert!(bytes < 500 << 10, "tests/data holds {bytes} bytes");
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
        // the program, the four rules, the lessons and the reference to
        // leave alone.
        for needed in [
            "learn/builds/parquet-reader",
            "cargo test --test m1_thrift",
            "cargo run --release -- count ~/pq-data/trips-1m.parquet",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*Parquet from the footer up*",
            "*Encodings: the same values in fewer bits*",
            "*Compression: what it costs and what it saves*",
            "*Skipping the data you do not need*",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course.
        let titles: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .filter(|c| c.id == "formats")
            .flat_map(|c| (c.lessons)())
            .map(|l| l.title)
            .collect();
        assert_eq!(titles.len(), 9, "the course has eight lessons and a lab");
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                // The pieces between single stars that are not bold.
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                {
                    named.push(piece.to_owned());
                }
            }
        }
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in &named {
            if !name.contains('`') {
                assert!(
                    titles.iter().any(|t| t == name),
                    "the page names a lesson {name:?} that the course does not have"
                );
            }
        }
        // And all eight of them and the lab, somewhere.
        for title in &titles {
            assert!(named.contains(title), "the page never names {title:?}");
        }
    }

    /// `values` bit-packed at `width`, the first in the lowest bits.
    fn pack(values: &[u64], width: usize) -> Vec<u8> {
        let mut out = vec![0u8; (values.len() * width).div_ceil(8)];
        for (i, &v) in values.iter().enumerate() {
            for b in 0..width {
                if v >> b & 1 == 1 {
                    out[(i * width + b) / 8] |= 1 << ((i * width + b) % 8);
                }
            }
        }
        out
    }

    /// The numbers the page quotes are worked out, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();
        let tests =
            |name: &str| std::fs::read_to_string(starter(&build).join("tests").join(name)).unwrap();

        // Varints: 300 is AC 02, and EE 01 is 238, 119 after the zigzag.
        assert_eq!(0x2c + (0x02 << 7), 300);
        assert_eq!(0x6e + (0x01 << 7), 238);
        assert_eq!(238 / 2, 119);
        assert!(body(0).contains("`AC 02` is 300"));
        assert!(body(0).contains("`EE 01`, which is 238 and, after the zigzag, 119"));
        assert!(tests("m1_thrift.rs").contains("(\"ee 01\", 238)"));
        assert!(body(0).contains("`15 02 19 6c 48 05 trips 15 0a 00`"));
        assert!(tests("m1_thrift.rs").contains("15 02 19 6c 48 05 74 72 69 70 73 15 0a 00"));

        // The lesson's file: the footer starts at 1 496 - 8 - 773.
        assert_eq!(1496 - 8 - 773, 715);
        assert!(body(1).contains("1 496 bytes whose footer of 773 starts at byte 715"));
        assert!(build.brief.contains("file of 1 496 bytes"));

        // Bit-packing: 0 to 7 at 3 bits.
        assert_eq!(pack(&[0, 1, 2, 3, 4, 5, 6, 7], 3), [0x88, 0xC6, 0xFA]);
        assert!(body(2).contains("`88 C6 FA`"));
        assert!(tests("m3_values.rs").contains("\"88 c6 fa\""));

        // The notes of the lesson's file: rows 8, 10 and 11 of 16.
        let bitmap = [8, 10, 11].iter().fold([0u8; 2], |mut b, &i: &usize| {
            b[i / 8] |= 1 << (i % 8);
            b
        });
        assert_eq!(bitmap, [0x00, 0x0D]);
        assert!(body(3).contains("the 3 notes of 16 rows come back with a bitmap of `00 0D`"));
        assert!(body(3).contains("more than 2^24 values"));
        let page = std::fs::read_to_string(reference().join("src/page.rs")).unwrap();
        assert!(page.contains("pub const MAX_PAGE_VALUES: usize = 1 << 24;"));

        // Snappy: xab, then a copy of 4 from 2 back (tag 01, length 4,
        // offset 2).
        let mut out = b"xab".to_vec();
        for _ in 0..4 {
            out.push(out[out.len() - 2]);
        }
        assert_eq!(out, b"xababab");
        // The copy's tag 01: low bits 01, a 1-byte offset; bits 4..2 hold
        // length - 4 = 0. Its offset byte is 02.
        let tag = 0x01u8;
        assert_eq!((tag & 3, 4 + ((tag >> 2) & 7)), (1, 4));
        assert!(body(4).contains("`07 08 78 61 62 01 02`"));
        assert!(tests("m5_snappy.rs").contains("\"07 08 78 61 62 01 02\""));

        // The lesson's projection.
        assert_eq!(8 + 773 + 120 + 65 + 71 + 33, 1070);
        assert!(body(5).contains("8 + 773 + 120 + 65 + 71 + 33 = 1 070 bytes of 1 496"));
        assert!(tests("m6_reading_less.rs").contains("8 + 773 + 120 + 65 + 71 + 33"));

        // The specification's second example: first 7 (zigzag 14), the
        // smallest delta -2 (zigzag 3), width 2, then 0 0 0 3 3 3 3 and a
        // 0 of padding.
        let values = [7i64, 5, 3, 1, 2, 3, 4, 5];
        let deltas: Vec<i64> = values.windows(2).map(|w| w[1] - w[0]).collect();
        let min = *deltas.iter().min().unwrap();
        assert_eq!(min, -2);
        let mut packed: Vec<u64> = deltas.iter().map(|d| (d - min) as u64).collect();
        packed.push(0);
        let mut bytes = vec![8u8, 1, 8, 7 << 1, 3, 2];
        bytes.extend(pack(&packed, 2));
        assert_eq!(bytes, [0x08, 0x01, 0x08, 0x0E, 0x03, 0x02, 0xC0, 0x3F]);
        assert!(
            body(6).contains("7 5 3 1 2 3 4 5, which is the eight bytes `08 01 08 0E 03 02 C0 3F`")
        );
        assert!(tests("m7_v2_delta.rs").contains("\"08 01 08 0e 03 02 c0 3f\""));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("parquet").expect("the build is ready");
        assert_eq!(build.course, "formats");
        assert_eq!(build.course_title, "File formats and memory layout");
        assert_eq!(build.path, "learn/builds/parquet-reader");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
