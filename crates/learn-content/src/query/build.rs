//! The course's build: a small vectorised query engine.
//!
//! The starter crate and its tests are in `learn/builds/query-engine`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/query-engine`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "engine".to_owned(),
        title: "A small vectorised query engine".to_owned(),
        about: "Write columns in Arrow's layout, an engine that runs a plan one row at a time and one that runs it a batch at a time with SQL's NULLs, a hash aggregation and a hash join on tables of your own, the order of values under a sort that comes written and, if you want it, a top-N heap, an optimiser that pushes filters down and prunes columns, and an aggregation on every core, each checked against a slow engine that is plainly right and every speed predicted first and then measured.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/query-engine".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "volcano",
                "December's fares over 2 097 152 trips: rows a second one row at a time, and a batch at a time in batches of 1, 16, 64, 256 and 1 024",
                "M rows/s",
                false,
            ),
            measure(
                "groups",
                "A count and a sum by key over 2 097 152 rows: rows a second with 16, 1 000, 10 000, 100 000 and 1 000 000 groups",
                "M rows/s",
                false,
            ),
            measure(
                "cores",
                "December's trips by station: the speed-up on every core over one thread",
                "×",
                false,
            ),
            measure(
                "duckdb",
                "The same two queries in DuckDB on the same file, on one thread: rows a second, beside your engine's",
                "M rows/s",
                false,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write what is underneath DuckDB, Photon and every engine whose plans this course reads.

A **query engine** in Rust, with nothing but the standard library. Tables are **columns in Arrow's layout**: a vector of values and a validity bitmap, strings as offsets into one buffer, cut into **batches** of at most 1 024 rows. First you write the engine you will beat: the **Volcano model**, one row at a time through scan, filter and project. Then the same plan **a batch at a time**, with SQL's three-valued NULLs, a tight loop for each operation and a **selection vector** for each filter. On it go a **hash aggregation** and a **hash join** in four kinds, each on an open-addressing table you write yourself, the order of values under a **sort** that comes written, an optional heap for `ORDER BY ... LIMIT`, a **rule-based optimiser** that pushes filters down, chooses the build side and prunes columns, and an aggregation that runs on every core by **morsels**.

Before each measurement you predict what it will show. At the end you have an engine you wrote, a factor between one row and a batch at a time measured on your own machine, and a gap to DuckDB you can account for.

It is about 1 900 lines of Rust for you, and about 100 more for the optional sixth milestone, in one crate with no dependencies. Expect 35 to 40 hours; milestones 3, 4 and 7 are the steepest. Three parts that are plumbing beside the build's ideas come written: the checking of a plan's names and types, the reader of CSV files, and a plain sort. You read them; each stands on functions you write.

**Why it is worth building**

Every engine you use runs the same few operators: Spark's Photon, DuckDB, Snowflake, Polars. Their plans are trees of scans, filters, hash joins and hash aggregates, and their speed comes from a handful of ideas: columns, batches, tight loops, tables that fit the cache, and every core busy. Reading about them is one thing; after this build each is code you wrote and a number you measured.

Every lesson of the course has its place in it. *Arrow: a layout made for the CPU* is milestone 1. *Volcano against vectorised execution* is milestones 2 and 3. *Aggregation and hash tables that fit the cache* is milestone 4, and *Hash joins, sort-merge joins and when each wins* is milestone 5, on the same open-addressing table. *Cost models and why estimates go wrong* is the one estimate rule of milestone 7. *Sorting more than fits in memory* is the sort that comes written and the optional milestone 6, the part that fits. *From SQL to a logical plan* and *The optimiser: pushdown, pruning, join order* are milestone 7. *Parallel execution: morsels, pipelines and exchanges* is milestone 8. And *Reading a query plan from a real engine* is how you read the plans your engine prints.

It is also systems work a stranger can read: every operator checked row for row against a second engine that is slow and plainly right, on data made to break the edges.

**How to start**

The starter is in this repository, in `learn/builds/query-engine`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/query-engine ~/code/query-engine
```

```bash
cd ~/code/query-engine && git init && cargo test --test m1_columns
```

Every test fails, each at the `todo!` of a function you have yet to write; the tests of the parts that come written run inside the milestones of the functions they stand on. `src/` holds the whole interface with its documentation, one module for each part; open `src/column.rs` beside `tests/m1_columns.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: where the build is simpler than a real engine, the conventions the tests fix, how to run the program, and how to take the measurements.

**The rules**

1. **Write it yourself.** Do not copy from DuckDB, DataFusion, Polars or another engine, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** One row against a batch at a time after milestone 3, the groups after milestone 4, the cores after milestone 8, and DuckDB last. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when the seven that are not optional pass, write its README for a stranger (what it is, the layout of a column and a batch, the table with your predictions beside it and the machine it is from, what the optimiser rewrites, and where the time goes against DuckDB), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**The tests say right, not fast**

No test looks at a clock or asserts a speed. What they hold you to is the answer. `tests/support` is a second engine, slow and plainly right: nested loops for a join, a sorted map for an aggregate, SQL's three values written out case by case. Every operator you write is run on generated data and set beside it, row for row. The data is made to break the edges: NULLs in every column but one, keys that repeat and keys that find nothing, one group and a group for every row, empty tables, and batches of 1, 7, 1 023 and 1 024 rows. A float is compared to within a millionth, where the order of additions may differ. The optimiser's tests read the shape of the plan it prints, and then run the plan beside the one it came from.

**What to measure**

Measure with a release build on a machine that is doing nothing else, and note which machine. The program comes with the starter and stands on your library: it makes the course's `trips` and `stations`, runs the course's running query, and takes the measurements:

```bash
cargo run --release -- gen --dir ~/qe-data --rows 2097152
```

```bash
cargo run --release -- query --dir ~/qe-data
```

The starter's `README.md` gives the commands for each of the four, and what they gave on the course's server.

**One row against a batch at a time.** December's fares over 2 097 152 trips, by the loop a compiler writes, your Volcano engine, and your vectorised engine in batches of 1, 16, 64, 256 and 1 024. Predict the factor between Volcano and batches of 1 024 from the lesson's, and the batch size where it stops growing.

**Rows a second as the groups grow.** A count and a sum by key with 16, 1 000, 10 000, 100 000 and 1 000 000 groups. Work out the bytes of a group in your table, and predict where it outgrows each level of the cache.

**The speed-up on every core.** December's trips by station on one thread and on all. Predict it from the cores and from what else the machine is doing.

**The real thing.** The same two queries in DuckDB, on the same file, with the rows in the file's order and shuffled. Predict how far you are from DuckDB, then find where the difference goes.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_columns",
            "Columns and batches",
            "Write `Bitmap`, `Column`, `Batch` and `Table`. A column is a vector of its values and a **validity bitmap** in Arrow's layout: one bit a row, from the least significant bit of the first byte, 1 for a value and 0 for NULL, in exactly as many bytes as the rows need, the bits past the last row zero. A string column is offsets, one more than the rows, into one buffer of bytes. A table is a list of batches of 1 to 1 024 rows. `Table::read_csv`, which comes written, reads one from a file with a stated schema, and hands its rows to your `Table::from_rows`.

The tests look at the bytes: a column of 10 rows has a bitmap of 2 bytes, a NULL leaves zero under itself in the values, and the offsets of `Utrecht`, NULL, an empty string and `Zwolle` are 0, 7, 7, 7 and 13. Then the cuts: rows into batches of 1, 1 023 and 1 024, a value of the wrong type that changes nothing, and every way a CSV file can be wrong, each named by its line.

Afterwards a column is bytes you can draw. This is *Arrow: a layout made for the CPU*, the layout Parquet's pages are read into and DuckDB's vectors are close to.",
        ),
        milestone(
            "m2_volcano",
            "One row at a time",
            "Write `Expr::bind` and `BoundExpr::eval_row`, then `RowScan`, `RowFilter`, `RowProject` and `row_plan`. An expression is bound to a schema once: its names become positions and its types are checked, an `Int64` beside a `Float64` becomes a `Float64`, `/` always gives a `Float64`, and dividing by zero gives NULL. Each operator has a `next` that returns one row, and asks its input for one row at a time: the **Volcano** model.

The tests check SQL's three values case by case, `NULL AND false` is false and `NULL OR true` is true, comparisons of `i64` beyond what an `f64` holds, and a filter that asks its input for no more rows than it needs. Then whole plans beside the model.

Afterwards you have the iterator model of the classic row stores, and you can count what it does for each row. This is the first half of *Volcano against vectorised execution*.",
        ),
        milestone(
            "m3_vectors",
            "A batch at a time",
            "Write `BoundExpr::eval`, `selection`, `filter_batch` and `project_batch`, then `physical` and `execute` for scans, filters, projections and limits. `Plan::schema`, which checks a plan's names and types before `physical` builds anything, comes written: read it to see what each node refuses. An expression gives a whole column for a batch, in one tight loop for each operation and type, with the bitmaps combined separately. A filter computes its predicate, makes a **selection vector** of the rows where it is true, and gathers them into a new batch; an operator never hands on an empty one.

The tests run every expression of the second milestone on every batch size and set it beside the model, with columns made by hand that hold something other than zero under their NULLs, as a computed column may. Then the same plans as the row engine, which must give the same rows.

Afterwards one plan runs both ways, and you can measure the difference. This is the second half of *Volcano against vectorised execution*, the selection vector of its `select_gt` included.",
        ),
        milestone(
            "m4_aggregate",
            "Hash aggregation",
            "Write `GroupTable` and `Aggregator`: `GROUP BY` with `count(*)`, `count`, `sum`, `min`, `max` and `avg`, and `compare_values` in `src/sort.rs`, the order of two values, which `min` and `max` stand on. The table is **open addressing** with linear probing, without `HashMap`: 16 slots to start, and doubled before a new group would fill more than half, so that after 5 000 groups it has 16 384. Groups are numbered in the order their keys first came, NULL keys make one group, and the aggregator hashes a batch's keys in one loop and updates each aggregate in another.

The tests check the numbering and the growth, keys whose hashes are all the same, one group, a group for every row, an empty input that gives one row without keys and none with them, a group of only NULLs, and an `Int64` sum that wraps. Last they run the sort that comes written, which stands on your `compare_values`, beside the model's, row for row, on keys with many ties, and a `LIMIT` on it.

Afterwards you can say what a group costs in memory and what happens to it when the table outgrows the cache. This is *Aggregation and hash tables that fit the cache*, and the table its measurement turns on.",
        ),
        milestone(
            "m5_join",
            "Hash joins",
            "Write `hash_join`: inner, left outer, semi and anti, on one key or several, built on either side. The build side is read whole into a table of its rows by key; the probe side streams past it a batch at a time. A key with a NULL matches nothing, not even another NULL, so a left join keeps such a row with NULLs and an anti join keeps it, as `NOT EXISTS` does. Built on the left, a left, semi or anti join marks the rows that matched and sweeps the rest at the end.

The tests set every kind on either side beside nested loops, on keys repeated on both sides, so that 3 rows of a key and 2 of the same make 6, and on an empty side, and one batch of the probe side that makes 3 072 rows, which go out in batches of at most 1 024.

Afterwards you can say which side to build and what each kind does with a NULL. This is *Hash joins, sort-merge joins and when each wins*, the hash join and its four kinds.",
        ),
        milestone(
            "m6_top_n",
            "Top-N, optional",
            "This milestone is optional: no later one needs it, and the build is finished without it. Write `top_n`: the first `n` rows of the sort that comes written, kept in a binary heap of `n` rows whose root is the worst of them, so that most rows are compared once with the root and dropped. Of two rows equal on every key it keeps the earlier, so that it gives exactly the first `n` rows of the sort.

The tests ask that a top-N give exactly the first rows of the same sort, ties and all, for `n` of 0, 1, 1 023, 1 024, 1 025 and more than the rows. Skip it, and `physical` runs a `LIMIT` on a sort as the whole sort and then the limit: the same rows, for the time and the memory of sorting every one.

Afterwards `ORDER BY ... LIMIT 10` costs you a heap of 10. This is the part of *Sorting more than fits in memory* that fits, and the top-N its plans show.",
        ),
        milestone(
            "m7_optimiser",
            "The optimiser",
            "Write `push_filters`, `choose_build_sides`, `prune_columns` and `Plan::estimated_rows`. A filter is cut into its conjuncts, and each moves down as far as it can: through projections, as the expressions it names, through sorts and other filters, below an aggregate when it names only keys, and into each side of a join, but never into the side of an outer join that supplies NULLs, and never past a limit. A join is built on the side estimated smaller. A scan keeps only the columns something above it uses.

The tests compare the plans you print with the plans they expect, the course's running query among them, and run each rewritten plan beside the one it came from: an optimiser may change the plan, never the answer.

Afterwards you can say why a filter on the right of a left join stays above it. This is *From SQL to a logical plan* and *The optimiser: pushdown, pruning, join order*.",
        ),
        milestone(
            "m8_parallel",
            "Every core",
            "Write `execute_parallel` and `Aggregator::merge`. A pipeline of a scan, filters, projections and an aggregate runs on a number of threads under `std::thread::scope`: each takes the next batch, a **morsel**, from a shared counter, and aggregates into a table of its own; at the end the tables are merged into one. Any other plan runs on one thread.

The tests ask for the same groups from every number of threads from 1 to 8, on tables of fewer batches than threads, of batches of one row and of none, thirty runs over, and for two aggregators merged to equal one over both inputs.

Afterwards your engine uses the machine, and you can say what a morsel is and why the threads share no table. This is *Parallel execution: morsels, pipelines and exchanges*.",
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
        starter(&project()).join("../.reference/query-engine")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 13] = [
        "lib.rs",
        "error.rs",
        "column.rs",
        "table.rs",
        "expr.rs",
        "row.rs",
        "plan.rs",
        "exec.rs",
        "agg.rs",
        "join.rs",
        "sort.rs",
        "optimise.rs",
        "parallel.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "engine");
        assert_eq!(build.title, "A small vectorised query engine");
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
            "tests/support/mod.rs",
            "bench/duckdb_compare.py",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in SOURCES {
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
        // One milestone is optional, the sixth, and says so where it is
        // named: on the page and in the README.
        let optional: Vec<_> = build
            .milestones
            .iter()
            .filter(|m| m.title.ends_with(", optional"))
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(optional, ["m6_top_n"]);
        assert!(
            build.milestones[5]
                .body
                .starts_with("This milestone is optional")
        );
        let readme = std::fs::read_to_string(starter.join("README.md")).expect("README.md");
        assert!(readme.contains("**6. Top-N, optional.** `cargo test --test m6_top_n`"));
        // Every starter test fails at a `todo!`, the written parts' tests
        // included, as the brief says.
        assert!(build.brief.contains(
            "Every test fails, each at the `todo!` of a function you have yet to write; the tests of the parts that come written run inside the milestones of the functions they stand on."
        ));
        assert!(readme.contains("so every test still fails at a `todo!` in the starter"));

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
            // Rates and speed-ups: all better higher.
            assert!(!measure.lower_is_better, "{}", measure.id);
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["volcano", "groups", "cores", "duckdb"]);
        // The commands the README runs, for the data the labels give.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "qe gen --dir ~/qe-data --rows 2097152",
            "qe bench-volcano --dir ~/qe-data",
            "qe bench-groups",
            "qe bench-threads --dir ~/qe-data",
            "python3 bench/duckdb_compare.py ~/qe-data",
            "python3 bench/duckdb_compare.py ~/qe-data shuffled",
            "cargo build --release",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        // The program's defaults are the labels' sizes.
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        assert!(main.contains("const ROWS: u64 = 2_097_152;"));
        assert_eq!(1u64 << 21, 2_097_152);
        assert!(main.contains("vec![16, 1_000, 10_000, 100_000, 1_000_000]"));
        assert!(main.contains("for size in [1, 16, 64, 256, 1024]"));
        assert!(build.measures[0].label.contains("1, 16, 64, 256 and 1 024"));
        assert!(
            build.measures[1]
                .label
                .contains("16, 1 000, 10 000, 100 000 and 1 000 000 groups")
        );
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
            // Nobody reaches for the standard library's hash map.
            assert!(
                !read(&reference, file).contains("use std::collections::HashMap")
                    && !read(&reference, file).contains("HashMap::"),
                "src/{file} uses a HashMap"
            );
        }
        assert!(todos >= 50, "only {todos} bodies are left to write");
        for root in [&starter, &reference] {
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
            assert!(manifest.contains("rust-version = \"1.88\""));
        }
        let readme = std::fs::read_to_string(starter.join("README.md")).expect("README.md");
        assert!(readme.contains("It needs Rust 1.88 or later"));
    }

    /// Three parts come written in the starter: `Plan::schema`,
    /// `Table::read_csv` and the sort, with their helpers. They are the
    /// same, byte for byte, in the reference, so that what the learner
    /// reads is what the reference's tests passed with. `compare_values`
    /// and `top_n`, beside the written sort, stay the learner's.
    #[test]
    fn the_written_parts_are_the_reference_s() {
        let starter = starter(&project());
        let reference = reference();
        let read = |root: &Path, file: &str| {
            std::fs::read_to_string(root.join("src").join(file)).expect("a source file")
        };
        // The text of a function: from its signature to the brace that
        // closes it at the start of a line, at its own indentation.
        let function = |text: &str, signature: &str| -> String {
            let at = text
                .find(signature)
                .unwrap_or_else(|| panic!("no {signature}"));
            let indent = text[..at].rsplit('\n').next().unwrap_or("").len();
            let close = format!("\n{}}}\n", " ".repeat(indent));
            let end = text[at..].find(&close).expect("a closing brace") + close.len();
            text[at..at + end].to_owned()
        };
        let written = [
            ("plan.rs", "pub fn schema(&self)"),
            ("plan.rs", "fn unique("),
            ("plan.rs", "fn agg_type("),
            ("table.rs", "pub fn read_csv("),
            ("table.rs", "fn parse("),
            ("sort.rs", "struct Key {"),
            ("sort.rs", "fn bind("),
            ("sort.rs", "fn compare_rows("),
            ("sort.rs", "fn batch_of_rows("),
            ("sort.rs", "pub fn sort("),
            ("sort.rs", "struct Sort {"),
            ("sort.rs", "impl Operator for Sort {"),
        ];
        for (file, signature) in written {
            let shipped = function(&read(&starter, file), signature);
            assert!(
                !shipped.contains("todo!"),
                "{file}: {signature} is not written"
            );
            assert_eq!(
                shipped,
                function(&read(&reference, file), signature),
                "{file}: {signature} differs from the reference's"
            );
        }
        // The read of a CSV file stands on the learner's `from_rows`, and
        // the sort on the learner's `compare_values`.
        assert!(
            function(&read(&starter, "table.rs"), "pub fn read_csv(").contains("Table::from_rows(")
        );
        assert!(
            function(&read(&starter, "sort.rs"), "fn compare_rows(").contains("compare_values(")
        );
        for (file, signature) in [
            ("sort.rs", "pub fn compare_values("),
            ("sort.rs", "pub fn top_n("),
            ("table.rs", "pub fn from_rows("),
            ("table.rs", "pub fn index(&self"),
            ("expr.rs", "pub fn bind(&self"),
        ] {
            assert!(
                function(&read(&starter, file), signature).contains("todo!()"),
                "{file}: {signature} is the learner's"
            );
        }
    }

    /// The reference solution runs the starter's own tests and program:
    /// its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = reference();
        let mut compared = 0;
        for folder in ["tests", "tests/support"] {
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
        // Eight milestones and their model.
        assert_eq!(compared, 9);
        for file in ["src/main.rs", "Cargo.toml", "Cargo.lock", ".gitignore"] {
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
        }
        // The brief names what it must: the starter, the first command,
        // the program, the four rules, the lessons and the reference to
        // leave alone.
        for needed in [
            "learn/builds/query-engine",
            "cargo test --test m1_columns",
            "cargo run --release -- gen --dir ~/qe-data --rows 2097152",
            "cargo run --release -- query --dir ~/qe-data",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "*Arrow: a layout made for the CPU*",
            "*Volcano against vectorised execution*",
            "*Hash joins, sort-merge joins and when each wins*",
            "*The optimiser: pushdown, pruning, join order*",
            "*Parallel execution: morsels, pipelines and exchanges*",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // Every lesson the page names is a lesson of the course, or of the
        // course on file formats, whose Arrow lesson milestone 1 applies.
        let titles: Vec<String> = crate::map::stages()
            .into_iter()
            .flat_map(|s| s.courses)
            .filter(|c| c.id == "query" || c.id == "formats")
            .flat_map(|c| (c.lessons)())
            .map(|l| l.title)
            .collect();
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
        for name in named {
            if !name.contains('`') {
                assert!(
                    titles.iter().any(|t| t == &name),
                    "the page names a lesson {name:?} that the courses do not have"
                );
            }
        }
    }

    /// The numbers the page quotes are worked out, not remembered.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let body = |at: usize| build.milestones[at].body.as_str();
        let starter = starter(&build);
        let test = |name: &str| {
            std::fs::read_to_string(starter.join("tests").join(format!("{name}.rs"))).unwrap()
        };

        // A bitmap of 10 rows, and the offsets of `IC`, NULL, `Sprinter`.
        assert_eq!(10usize.div_ceil(8), 2);
        assert!(body(0).contains("a column of 10 rows has a bitmap of 2 bytes"));
        let mut offsets = vec![0];
        for s in ["Utrecht", "", "", "Zwolle"] {
            offsets.push(offsets.last().unwrap() + s.len());
        }
        assert_eq!(offsets, [0, 7, 7, 7, 13]);
        assert!(body(0).contains("are 0, 7, 7, 7 and 13"));
        let m1 = test("m1_columns");
        assert!(m1.contains("&[0, 7, 7, 7, 13, 13 + "));
        assert!(m1.contains("Bitmap::all_valid(10).as_bytes(),\n        [0xFF, 0b0000_0011]"));

        // The table's growth: 16 slots, doubled past half full.
        let slots = |n: usize| 16.max((2 * n).next_power_of_two());
        assert_eq!(slots(5_000), 16_384);
        assert!(body(3).contains("after 5 000 groups it has 16 384"));
        assert!(test("m4_aggregate").contains("for i in 0..5_000i64"));

        // Three rows of a key against two make six; 1 024 against 3, 3 072.
        assert_eq!(3 * 2, 6);
        assert!(body(4).contains("3 rows of a key and 2 of the same make 6"));
        assert_eq!(1024 * 3, 3_072);
        assert!(body(4).contains("makes 3 072 rows"));
        let m5 = test("m5_join");
        assert!(m5.contains("3 × 2 pairs") && m5.contains("assert_eq!(rows, 3_072)"));

        // The top-N's sizes, and the threads.
        assert!(body(5).contains("`n` of 0, 1, 1 023, 1 024, 1 025 and more than the rows"));
        assert!(
            test("m4_aggregate").contains("[0, 1, 2, 10, 1023, 1024, 1025, 2_199, 2_200, 5_000]")
        );
        let m6 = test("m6_top_n");
        assert!(m6.contains("[0, 1, 3, 999, 1_500, 1_600]"));
        assert!(m6.contains("[1, 2, 10, 1023, 1024, 1025, 2_199, 2_200]"));
        assert!(body(7).contains("from 1 to 8") && body(7).contains("thirty runs over"));
        let m8 = test("m8_parallel");
        assert!(m8.contains("for threads in 1..=8") && m8.contains("for run in 0..30"));

        // December of 2026, in seconds since 1970, as the program has it.
        let new_year: i64 = 1_767_225_600;
        let days_before_december = 31 + 28 + 31 + 30 + 31 + 30 + 31 + 31 + 30 + 31 + 30;
        assert_eq!(days_before_december, 334);
        let main = std::fs::read_to_string(starter.join("src/main.rs")).unwrap();
        assert!(main.contains(&format!("const NEW_YEAR: i64 = {};", group(new_year))));
        assert!(main.contains(&format!(
            "const DECEMBER: i64 = {};",
            group(new_year + 334 * 86_400)
        )));
        assert!(main.contains(&format!(
            "const NEXT_YEAR: i64 = {};",
            group(new_year + 365 * 86_400)
        )));
        // 2026-01-01 is 56 years of days after 1970, 14 of them leap years.
        assert_eq!((56 * 365 + 14) * 86_400, new_year);

        // The sizes the brief gives.
        assert!(build.brief.contains("batches of 1, 16, 64, 256 and 1 024"));
        assert!(
            build
                .brief
                .contains("16, 1 000, 10 000, 100 000 and 1 000 000 groups")
        );
        assert!(
            build
                .brief
                .contains("batches of 1, 7, 1 023 and 1 024 rows")
        );
        let support = std::fs::read_to_string(starter.join("tests/support/mod.rs")).unwrap();
        assert!(support.contains("[1, 7, BATCH_ROWS - 1, BATCH_ROWS]"));
    }

    /// A number with an underscore between each group of three digits.
    fn group(n: i64) -> String {
        let digits = n.to_string();
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push('_');
            }
            out.push(c);
        }
        out
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("engine").expect("the build is ready");
        assert_eq!(build.course, "query");
        assert_eq!(build.course_title, "Query execution");
        assert_eq!(build.path, "learn/builds/query-engine");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
