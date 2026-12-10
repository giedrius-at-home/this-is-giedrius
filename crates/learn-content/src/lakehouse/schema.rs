//! Lesson 7: schema evolution.
//!
//! Its figures: four Parquet files written under changing schemas, read by
//! name and by field id while he renames, drops and adds; one batch written
//! to `trips` under enforcement, `mergeSchema` and type widening; ten schema
//! changes he sorts into metadata only, rewrite and refused for a plain
//! table and one with column mapping and type widening; and table features
//! switched on against four clients of stated versions.
//!
//! Facts are from the Delta Transaction Log Protocol and the Delta Spark
//! connector's source and documentation at tag v4.4.1 of delta-io/delta
//! (`DeltaColumnMapping.scala`, `TypeWidening.scala`, `TypeWideningMode.scala`,
//! `TableFeature.scala`, `TableFeatureSupport.scala`, `actions.scala`,
//! `SchemaMergingUtils.scala`, `ImplicitMetadataOperation.scala`,
//! `DeltaAnalysis.scala`, `DeltaInsertCastSupport.scala`,
//! `alterDeltaTableCommands.scala`, `DeltaReorgTableCommand.scala`,
//! `ReorgTableHelper.scala`, `DeltaInvariantCheckerExec.scala`,
//! `DeltaSourceMetadataEvolutionSupport.scala`, `DeltaSQLConf.scala`,
//! `delta-error-classes.json`; the pages `delta-batch`, `delta-update`,
//! `delta-column-mapping`, `delta-type-widening`, `delta-constraints`,
//! `delta-drop-feature`, `delta-streaming` and `versioning`), from the
//! Apache Iceberg specification, and, for what is Databricks' own, from
//! Databricks' documentation. The Parquet files, the `metaData` lines and
//! the reads shown were made on this machine with Python, pyarrow 26.0.1
//! and DuckDB 2.0.1.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![schema()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "evo-files" => Box::new(Files::new(spec)),
        "evo-write" => Box::new(Write::new(spec)),
        "evo-kind" => Box::new(Kind::new(spec)),
        "evo-clients" => Box::new(Clients::new(spec)),
        _ => return None,
    })
}

// The numbers the questions ask for, computed.

/// Rows of `trips` before the new column.
const TRIPS_ROWS: u64 = 1_000_000_000;

/// Bytes of `trips`, 100 GiB.
const TRIPS_BYTES: u64 = 100 << 30;

/// Bytes of the `metaData` line after `ADD COLUMNS (tip_cents INT)`, as the
/// script wrote it.
const META_BYTES: u64 = 689;

/// Rows that read NULL in a column added at a version, after `appended`
/// rows that carry it, `updated` old rows set by a `MERGE`, and `inserted`
/// new rows without it.
fn null_rows(before: u64, updated: u64, inserted: u64) -> u64 {
    before - updated + inserted
}

/// How many times more bytes a rewrite of the table moves (read and
/// write) than one `metaData` line, in millions.
#[allow(clippy::cast_precision_loss)]
fn rewrite_ratio_millions() -> f64 {
    (2 * TRIPS_BYTES) as f64 / META_BYTES as f64 / 1e6
}

#[allow(clippy::too_many_lines)]
fn schema() -> Lesson {
    let nulls = null_rows(TRIPS_ROWS, 40_000, 10_000);
    let ratio = rewrite_ratio_millions();
    let mut f = Files::start();
    for step in [
        Step::Rename,
        Step::Write,
        Step::Drop,
        Step::Add,
        Step::Write,
    ] {
        f.step(step);
    }
    let (by_name, by_id) = (f.sum_by_name(), f.sum_by_id());
    let wf = Proto::of(&[Feat::Check, Feat::Cdf, Feat::Mapping, Feat::Dv]);
    Lesson::new("lakehouse", "schema", "Schema evolution", 25)
        .summary("Say where a Delta table's schema lives and what a write that does not fit it gets, sort schema changes into metadata only, rewrite and refused, explain why renames and drops need column mapping and what a dropped column leaves in the files, and work out which clients can still read a table after a feature is switched on.")
        .text(
            r##"
In *The problem: files are not a table*, the job that writes `trips` changed five times in a year, and the folder took every version of `fare_cents` without a word: an `INT32`, a string, a rename, a drop, a `DOUBLE` of euros. The schema lived in a metastore that no writer asked. A Delta table keeps its schema in its log, so it can refuse a write that does not fit, and it can change on purpose. This lesson follows the release of the last four: the protocol, source and documentation at tag `v4.4.1` of `delta-io/delta`, with what is Databricks' own named as Databricks'.

The schema is the `schemaString` of the **`metaData`** action: the columns as JSON, stored as one string, in the format of the protocol's appendix "Schema Serialization Format", a subset of Spark's JSON schema: a `struct` whose `fields` each have a `name`, a `type`, `nullable` and `metadata`. Here is the `metaData` line a script on this machine wrote, following the protocol, for `trips` after `ALTER TABLE trips ADD COLUMNS (tip_cents INT)`:

```
{"metaData":{"id":"5f1c8a2e-3b7d-4e0a-9c61-2d84f0b7a913","format":{"provider":"parquet","options":{}},"schemaString":"{\"type\":\"struct\",\"fields\":[{\"name\":\"trip_id\",\"type\":\"long\",\"nullable\":false,\"metadata\":{}},{\"name\":\"card_id\",\"type\":\"string\",\"nullable\":true,\"metadata\":{}},{\"name\":\"station\",\"type\":\"string\",\"nullable\":true,\"metadata\":{}},{\"name\":\"fare_cents\",\"type\":\"integer\",\"nullable\":true,\"metadata\":{}},{\"name\":\"dt\",\"type\":\"date\",\"nullable\":true,\"metadata\":{}},{\"name\":\"tip_cents\",\"type\":\"integer\",\"nullable\":true,\"metadata\":{}}]}","partitionColumns":["dt"],"configuration":{},"createdTime":1796760000000}}
```

689 bytes; the line before it, without `tip_cents`, was 609. The protocol: "Subsequent `metaData` actions completely overwrite the current metadata of the table." So the schema has versions like everything else in the log, and `VERSION AS OF` an older version reads the older schema.
"##,
        )
        .text(
            r#"
**Nothing is rewritten.** The commit holds `commitInfo` and the new `metaData`, and not one data file. The files written before it simply have no `tip_cents`, and the protocol's section "Consistency Between Table Metadata and Data Files" says what a reader does about that: columns of the schema "MAY be missing from data files. Readers SHOULD fill these missing columns in with `null`." Its other rule is the one this lesson keeps meeting: "Any data file column that exists in the table schema MUST have the same type (except as allowed by the Type Widening table feature, if enabled)." (*The transaction log* met the first rule at version 8 of its replay.)

Cheap as it is, the commit is a `metaData` action, and *Optimistic concurrency and conflicts* showed what that means: every writer that read the table before it and commits after it fails with `MetadataChangedException`, the stream and the nightly `MERGE` included, while `OPTIMIZE` retries by itself. Schema changes are best made with the writers stopped.
"#,
        )
        .number(
            "nulls",
            "At version 7 `trips` holds 1 000 000 000 rows. Version 8 is `ADD COLUMNS (tip_cents INT)`. Then the stream appends 6 000 000 check-ins, each with a tip, and the nightly `MERGE` updates 40 000 trips that existed before version 8, setting `tip_cents` from its source (never null), and inserts 10 000 new trips without a tip. How many rows of the table now read NULL in `tip_cents`?",
            nulls as f64,
            "rows",
            "999 970 000. Every row in a file written before version 8 reads NULL: the file has no such column, and the reader fills it. That is 1 000 000 000, less the 40 000 the `MERGE` rewrote with a value (their new files have the column), plus the 10 000 rows it inserted with NULL. The 6 000 000 appended rows carry a value.
\nNote what did *not* happen: the `MERGE` rewrote the files holding those 40 000 trips by copy-on-write, and their other rows were copied with NULL in `tip_cents`, written out explicitly this time. A NULL in an old file and a NULL in a new file read the same. The tempting answer, 0 (\"the column was added to the table, so it is there\"), confuses the schema with the files.",
        )
        .hint("Which files have the column at all? A row in a file without it reads NULL.")
        .text(
            r#"
**Enforcement.** A write whose columns do not fit is refused. The `v4.4.1` documentation ("Schema validation") gives the rules for a DataFrame write: every column of the DataFrame must exist in the table; a column of the table that the DataFrame lacks is written as null; the types must match; and two names may not differ only in case. A column declared `NOT NULL` is the exception to "written as null": the write fails with `DELTA_MISSING_NOT_NULL_COLUMN_VALUE`, "Column trip_id, which has a NOT NULL constraint, is missing from the data being written into the table."

In the source the check is a merge (`ImplicitMetadataOperation.scala`): `SchemaMergingUtils.mergeSchemas` builds the schema the write would need. If that fails, the write fails with `DELTA_FAILED_TO_MERGE_FIELDS`, "Failed to merge fields 'fare_cents' and 'fare_cents'", whatever the options; this is where a `BIGINT` meets an `INT` column (only `BYTE`, `SHORT` and `INT` merge among themselves, since Parquet stores all three as `INT32`). If it succeeds but differs from the table's schema, the write fails with `DELTA_METADATA_MISMATCH`, sub-error `SCHEMA_MISMATCH`, whose message at `v4.4.1` reads (from the error classes file):

```
A schema mismatch detected when writing to the Delta table (Table ID: <id>).
To enable schema migration using DataFrameWriter or DataStreamWriter, please set: '.option("mergeSchema", "true")'.
For other operations, set the session configuration spark.databricks.delta.schema.autoMerge.enabled to "true". See the documentation specific to the operation for details.
```

Safe up-casts are a SQL matter. A SQL `INSERT INTO` gets casts to the table's types first, by Spark's `spark.sql.storeAssignmentPolicy` (`ANSI` by default), so an `INT` value goes into a `BIGINT` column; a DataFrame append of the same data by name does not get them (`insertInto`, which goes by position, does). The source's comment: "we only want to up-cast for SQL insert into by name".
"#,
        )
        .text(
            r#"
**Evolution on request.** `mergeSchema` lets the merged schema become the table's: `.option("mergeSchema", "true")` on one `write` or `writeStream`, or the session setting `spark.databricks.delta.schema.autoMerge.enabled`, which the documentation advises against ("it can lead to unintended schema changes across multiple operations"). New columns are appended at the end of the schema, and the commit holds the new `metaData` with the data. From 4.3, `INSERT WITH SCHEMA EVOLUTION INTO` and `.withSchemaEvolution()` do the same for one write. For `MERGE` the `v4.4.1` documentation names only the session setting; the source also takes `.withSchemaEvolution()` on the merge builder (since 3.2.0) and passes on Spark's `MERGE WITH SCHEMA EVOLUTION` flag. In a `MERGE`, a source column the target lacks is added when `UPDATE SET *`, `INSERT *` or an assignment by name uses it; a target column the source lacks is left alone by an update and set to NULL by an insert. **Databricks** documents `MERGE WITH SCHEMA EVOLUTION` and `INSERT WITH SCHEMA EVOLUTION` (Runtime 18.1 and above for the `INSERT`).

`overwriteSchema` is a different thing: with `mode("overwrite")` it replaces the schema and the partitioning outright, and every file with them. It is how you change what nothing else can change, at the price of the whole table.

```python
(fixed.write.format("delta").mode("overwrite")
    .option("overwriteSchema", "true").saveAsTable("trips"))
```
"#,
        )
        .figure(
            fig("evo-write"),
            "One batch appended to `trips` with `df.write.mode(\"append\")`. Press a column of the batch to leave it out, add it or change its type. Below, what the same batch gets three ways: on the table as it is, with `mergeSchema`, and with `mergeSchema` on a table with type widening switched on. The order of the checks is the source's: the schema merge, then the schema comparison, then the `NOT NULL` check while writing.",
        )
        .goal(
            "refuse",
            "Make a batch that the plain table refuses with and without `mergeSchema`, but a table with type widening accepts with `mergeSchema`.",
            fig("evo-write"),
            "enforced=refused&merge=refused&widening=accepted",
            "Send `fare_cents` as `BIGINT`, with `trip_id` in the batch. On the plain table the merge of `INT` with `BIGINT` fails before any option is looked at: `DELTA_FAILED_TO_MERGE_FIELDS`, with or without `mergeSchema`. On a table with `delta.enableTypeWidening`, `INT` to `BIGINT` is a supported widening, so the merged schema has `BIGINT`, and `mergeSchema` commits it: a new `metaData` whose `fare_cents` field records `delta.typeChanges`, and no old file rewritten.
\n`STRING` is refused all three ways: no widening goes from an integer to a string. Leaving out `trip_id` fails all three ways too, at the `NOT NULL` check. An extra column alone is the start's case: refused, accepted, accepted.",
        )
        .hint("Which check happens before mergeSchema is consulted at all?")
        .about(
            "rewrite",
            "On a plain table, widening `fare_cents` means a rewrite with `overwriteSchema`: read the 100 GiB of `trips` and write 100 GiB again. With type widening it is one `metaData` line; count it as the 689 bytes of the add above. How many times more bytes does the rewrite move? Answer in millions.",
            (ratio * 10.0).round() / 10.0,
            1.5,
            "million",
            &format!(
                "About {ratio:.0} million. 100 GiB is 107 374 182 400 bytes; read and written that is 214 748 364 800 bytes, and 214 748 364 800 / 689 ≈ {:.0}.
\nOn a cluster that moves 1 GiB/s that is 200 seconds against nothing at all, and the rewrite also leaves 100 GiB of tombstones for `VACUUM` and conflicts with every writer meanwhile. The tempting answer, half of this, counts only the bytes written: a rewrite must read every file first.",
                ratio * 1e6
            ),
        )
        .hint("Count both directions: every byte is read once and written once.")
        .text(
            r#"
**Why renames and drops were refused.** A Parquet file carries its own schema: the footer of *Parquet from the footer up* lists a `SchemaElement` for every column, with its `name` (field 4) and an optional `field_id` (field 9). A reader that knows only the table's column names must find each column in a file by its name. Two accidents follow if a format allows renames and drops without rewriting:

- **a rename orphans data**: after `fare_cents` becomes `fare`, the old files have no column called `fare`, and their fares read as NULL;
- **a drop and an add bring data back from the dead**: drop `fare_cents`, later add a new `fare_cents`, and a reader by name finds the old files' column of that name and returns the old values in the new column.

So before column mapping, Delta refused both: `RENAME COLUMN` fails with `DELTA_UNSUPPORTED_RENAME_COLUMN` and `DROP COLUMN` with `DELTA_UNSUPPORTED_DROP_COLUMN`, each with the advice to enable column mapping.

A script on this machine wrote four files the way a name-only writer would, with pyarrow 26.0.1, each column tagged with a Parquet field id (`PARQUET:field_id` in the field's metadata): `f1` and `f2` before and after adding `tip_cents`; `f3` after renaming `fare_cents` to `fare`; `f4` after dropping `fare` and adding a new `fare_cents`, which got a new id:

```
f1.parquet [('trip_id', 'INT64'), ('fare_cents', 'INT32')] field ids ['1', '2']
f2.parquet [('trip_id', 'INT64'), ('fare_cents', 'INT32'), ('tip_cents', 'INT32')] field ids ['1', '2', '3']
f3.parquet [('trip_id', 'INT64'), ('fare', 'INT32'), ('tip_cents', 'INT32')] field ids ['1', '2', '3']
f4.parquet [('trip_id', 'INT64'), ('tip_cents', 'INT32'), ('fare_cents', 'INT32')] field ids ['1', '3', '4']
```

DuckDB's `union_by_name=true` lines up columns by name, and finds four: `['trip_id', 'fare_cents', 'tip_cents', 'fare']`. The figure plays the same game with your own sequence.
"#,
        )
        .figure(
            fig("evo-files"),
            "A table that starts as `trip_id` (#1) and `fare_cents` (#2), with two files written. Pick a change and apply it, or write a file under the schema as it is now; each file stores its fare column under the name and id it had when the file was written. On the right, what a reader of the table's fare column gets from each file, matching by name and matching by id, and the sum of the fares. The fares are the script's.",
        )
        .goal(
            "zombie",
            "Bring the table to a state in which reading by name returns fares that should be gone.",
            fig("evo-files"),
            "zombie=1",
            "Drop the fare column, then add `fare_cents`. The new column gets id 3; the files `f1` and `f2` hold a column named `fare_cents` with id 2, the dropped one. A reader by name finds it and returns 250, 310, 420 and 180 in a column that was created empty; a reader by id finds no id 3 in them and returns NULL, which is right.
\nTry a rename too: after `fare_cents` becomes `fare`, reading by name finds nothing in the old files, so 1 160 cents of fares vanish from the sum, while reading by id still finds id 2. Rename and drop are safe only for a reader that follows something that never changes.",
        )
        .hint("A new column with an old name: what does a reader by name find in the old files?")
        .number(
            "sums",
            "Start from the figure's table (files `f1` 250, 310 and `f2` 420, 180, column `fare_cents` #2). Rename it to `fare`, write `f3` (300, 200), drop `fare`, add `fare_cents`, write `f4` (275, 330). What does `SELECT sum(fare_cents)` return from a reader that matches columns by name?",
            by_name as f64,
            "cents",
            &format!(
                "{}. By name, `fare_cents` is found in `f1` and `f2` (the old column, id 2) and in `f4` (the new one): 250 + 310 + 420 + 180 + 275 + 330 = {}. `f3` stored its fares as `fare` and contributes nothing. The right answer, by id, is {}: only `f4` holds the new column.
\nThe whole error is the resurrection: 1 160 cents, the dropped fares of `f1` and `f2`. `f3`'s 500 cents are missed by name too, but by now they belong to the dropped column, so missing them is right; the rename's loss showed only while `fare` was the live column, between the rename and the drop. A sum that is wrong and still looks plausible is what makes this dangerous.",
                grouped(by_name.unsigned_abs().into()),
                grouped(by_name.unsigned_abs().into()),
                by_id
            ),
        )
        .hint("Go file by file: which files hold a column named fare_cents at all, and which of them hold the new column?")
        .text(
            r#"
The script's reads agree. pyarrow, given the table's current schema, and DuckDB both match by name; DuckDB's `read_parquet` can also be given a `schema` map from field id to column, and then matches by id:

```
pyarrow, by name:
 fare_cents [250, 310, 420, 180, None, None, 275, 330]
sum by name: 1765
sum by id: 605
```

**Column mapping** is Delta's fix, the table property `delta.columnMapping.mode`, `none` (the default), `name` or `id`. From the protocol: "every column, nested or leaf, is assigned a *physical* name, and a unique 32-bit integer as an id", stored in the field's `metadata` under `delta.columnMapping.physicalName` and `delta.columnMapping.id`. Writers write data files under the physical names, write the id into Parquet's `field_id`, and keep statistics and partition values under the physical names; the largest id given out is the property `delta.columnMapping.maxColumnId`, which only grows. Readers in `name` mode resolve columns "by their physical names"; in `id` mode "by using the `field_id`"; either way, "For columns that are not found in the files, `null`s need to be returned."

The display name is now only a label. `RENAME COLUMN` changes the label and nothing else; `DROP COLUMN` removes the field from the schema; a new column gets a new id and a physical name `col-` followed by a UUID, unique "across all versions of the table". Rename and drop become metadata changes, and no physical name ever comes back. The documentation still calls both "experimental", and the feature needs reader version 2 and writer version 5.
"#,
        )
        .text(
            r#"
Enabling it on an existing table rewrites nothing: in the `v4.4.1` source (`DeltaColumnMapping.scala`) the old columns keep their names as physical names, "by design", because those names are already unique and stable. Only `none` to `name` is allowed on an existing table, not to `id`. The script's `metaData` after `RENAME COLUMN fare_cents TO fare` on such a table, two fields of it:

```
{"name":"fare","type":"integer","nullable":true,"metadata":{"delta.columnMapping.id":4,"delta.columnMapping.physicalName":"fare_cents"}}
{"name":"tip_cents","type":"integer","nullable":true,"metadata":{"delta.columnMapping.id":6,"delta.columnMapping.physicalName":"col-8c0e6f3a-1d2b-4a57-b9e4-7f30c2d1a6e5"}}
```

**What a drop leaves.** The documentation: "Dropping a column from metadata does not delete the underlying data for the column in files." The bytes stay in every file written before the drop, readable by time travel to an older version and by anyone who opens the Parquet. For a column dropped *because* it held personal data, that matters as much as the deleted rows of *Updates and deletes*. In the `v4.4.1` source, `REORG TABLE trips APPLY (PURGE)` rewrites not only files with deletion vectors but every file that holds a column missing from the current schema ("This operation will also try finding and removing the dropped columns from parquet files"); after it, `VACUUM` deletes the old files once the retention has passed, as before.

**Going back.** The column-mapping page says "You cannot turn off column mapping after you enable it". The drop-feature page (since 3.3.0) and the source, where `columnMapping.allowRemoval` is `true`, allow setting the mode back to `none` and `ALTER TABLE trips DROP FEATURE columnMapping`, by rewriting every file under the display names. Follow the source: it can be undone, at the price of the whole table.
"#,
        )
        .multi(
            "dropped",
            "`trips` has column mapping in `name` mode. Version 40 is `ALTER TABLE trips DROP COLUMN card_id`. Which hold at `v4.4.1`?",
            &[
                "The live Parquet files still hold the `card_id` values",
                "`SELECT card_id FROM trips VERSION AS OF 39` still returns them",
                "Version 40 rewrote every file that held `card_id`",
                "`REORG TABLE trips APPLY (PURGE)`, then `VACUUM` after the retention, removes the values from storage",
                "A later `ADD COLUMNS (card_id STRING)` shows the old card ids again",
                "From version 40 on, no file of `_delta_log` holds a `card_id` value",
            ],
            &[0, 1, 3],
            "The drop is one `metaData` action. The files are untouched, so the values are in them, and version 39's schema still names the column, so time travel reads it. A purge rewrites the files that hold a column outside the current schema, and `VACUUM` deletes the old ones once their tombstones are older than the retention.
\nThe re-added `card_id` is a new column, with a new id and a physical name `col-…`, so it reads NULL in every old file: no resurrection, which is the point of column mapping. And the log is not clean: the older commits and checkpoints keep each file's statistics, `card_id`'s minimum and maximum among them; every checkpoint repeats them while those files are live, so they leave the log only after a purge has rewritten the files and log clean-up (30 days by default) has passed that commit, as *Updates and deletes* found for deleted rows.",
        )
        .hint("A drop changes the schema. What changes the files, and what removes old files and old commits?")
        .text(
            r#"
**Type widening** (the table property `delta.enableTypeWidening`, the reader-and-writer feature `typeWidening`, reader version 3 and writer version 7; "fully supported in Delta Lake 4.0 and above") lets a column's type grow without a rewrite. The protocol's list, which the `v4.4.1` source follows: `BYTE` → `SHORT` → `INT` → `LONG`; `FLOAT` → `DOUBLE`; `BYTE`, `SHORT` or `INT` → `DOUBLE`; `DATE` → `TIMESTAMP_NTZ`; and decimals that keep every digit (`DECIMAL(p, s)` → `DECIMAL(p + k₁, s + k₂)` with k₁ ≥ k₂ ≥ 0; an `INT` to at least `DECIMAL(10, 0)`, a `LONG` to at least `DECIMAL(20, 0)`). `ALTER TABLE trips ALTER COLUMN fare_cents TYPE BIGINT` writes `metaData`, records `{"fromType":"integer","toType":"long"}` in the field's `delta.typeChanges`, and readers convert the old files' values when they read. The documentation says the integer-to-`DOUBLE` and integer-to-`DECIMAL` changes are never applied by schema evolution, only by hand; in the `v4.4.1` source the internal setting `typeWidening.allowAutomaticWidening` is `always` by default, which lets `mergeSchema` apply them too. The code at `v4.4.1` does otherwise, and this lesson follows the code; the documentation may lag. The same widening read on this machine, an `INT32` file and an `INT64` file of one column:

```
pyarrow as BIGINT: [250, 310, 3000000000]
pyarrow as INT: ArrowInvalid Integer value 3000000000 not in range: -2147483648 to 2147483647
DuckDB union_by_name: [('BIGINT', 250), ('BIGINT', 310), ('BIGINT', 3000000000)]
```

**Constraints the writer must honour.** `NOT NULL` is in the schema (`"nullable":false`); `ALTER TABLE trips ALTER COLUMN trip_id DROP NOT NULL` loosens it with a `metaData` alone, while tightening (`SET NOT NULL`) and `ADD COLUMNS (x INT NOT NULL)` are refused at `v4.4.1`. A `CHECK` constraint is a table property, `delta.constraints.<name>`; adding one scans the table and fails if a row breaks it, and every later write is checked. A **generated column** carries `delta.generationExpression`; a writer computes it, or checks that a given value satisfies `(<value> <=> <expression>) IS TRUE`. **Partitioning** cannot change without `overwriteSchema`, a rewrite; Iceberg evolves its partition specs without one, as the next lesson shows.
"#,
        )
        .figure(
            fig("evo-kind"),
            "Ten changes to `trips` (`trip_id BIGINT NOT NULL`, `card_id`, `station`, `fare_cents INT`, `dt`). For each, press the box that says what it costs at `v4.4.1`: a `metaData` commit only, a rewrite of the table, or an error. Pick the table: as created, protocol (1, 2), or with column mapping in `name` mode and type widening. The count below says how many are placed right; it does not say which.",
        )
        .goal(
            "sorted",
            "Sort all ten changes right for both tables.",
            fig("evo-kind"),
            "plain=10&mapped=10",
            "Metadata only on both: the two `ADD COLUMNS` of a nullable column, at the end or at a position (`FIRST`, `AFTER`), and `DROP NOT NULL`. Refused on both: `ADD COLUMNS` with `NOT NULL` (old files would hold nulls), `SET NOT NULL` (at `v4.4.1` the source refuses any tightening), and `TYPE STRING` (not a widening). A rewrite on both: `overwriteSchema`, which writes the whole table.
\nThe three that move: `RENAME` and `DROP COLUMN` are refused on the plain table and metadata only with column mapping; `TYPE BIGINT` is refused without type widening and metadata only with it. Each of the three needs a table feature, and the features are what the next figure prices.",
        )
        .hint("For each change ask: can old files still be read correctly under the new schema without being touched? If not, is there a feature that makes them so?")
        .text(
            r#"
**The lock every feature turns.** The `protocol` action of *The transaction log* says what a client must implement: `minReaderVersion` and `minWriterVersion`, and from reader version 3 and writer version 7 the lists `readerFeatures` and `writerFeatures`. A client that lacks something refuses the table rather than misread it: `DELTA_INVALID_PROTOCOL_VERSION` ("Unsupported Delta protocol version: table … requires reader version … and writer version …") or `DELTA_UNSUPPORTED_FEATURES_FOR_READ`. A writer must also support every reader feature, since it reads the log first. Column mapping is a reader feature for a good reason: an old reader that matched by display name would return NULL for every renamed column, a silent wrong answer.

At `v4.4.1`, a feature switched on by its table property raises the protocol to the weakest form that names exactly the table's features (`Protocol.normalized` in the source): an old version pair if one implies exactly those features, otherwise writer version 7 with the list, and reader version 3 with `readerFeatures` once a reader feature such as `deletionVectors` or `typeWidening` is on. The features the old pair implied, `appendOnly` and `invariants` for (1, 2), are carried into the list. So `'delta.columnMapping.mode' = 'name'` alone gives reader 2, writer 7, `writerFeatures` `[appendOnly, invariants, columnMapping]`, while the documentation's command, which sets both versions too, gives (2, 5):

```sql
ALTER TABLE trips SET TBLPROPERTIES (
  'delta.minReaderVersion' = '2',
  'delta.minWriterVersion' = '5',
  'delta.columnMapping.mode' = 'name');
```

The documentation's warning: "Protocol version upgrades are irreversible". `RESTORE` never lowers the protocol (*Snapshots and time travel*). Since 4.0, `ALTER TABLE ... DROP FEATURE` removes some features: for column mapping (droppable since 3.3), deletion vectors and type widening it rewrites the files that use them and adds the writer feature `checkpointProtection`; `checkConstraints` can be dropped once you have dropped every constraint yourself. Removing `checkpointProtection` too takes `TRUNCATE HISTORY`, two runs at least 24 hours apart, and the history older than 24 hours. So list the table's readers before you switch a feature on.
"#,
        )
        .figure(
            fig("evo-clients"),
            "`trips` created at protocol (1, 2). Press a feature to switch it on, the way `v4.4.1` raises the protocol (a table property for most, a generated or identity column for those two), or off again: off shows a new table created without it, since a real table keeps its protocol. Below, the protocol that results, and four clients: A implements reader version 1 and writer version 4, B reader 2 and writer 5, neither with table features; C has table features and knows every feature here but `typeWidening`; D knows them all. The clients are the model's.",
        )
        .goal(
            "readers",
            "Switch on four features and keep all four clients able to read `trips`.",
            fig("evo-clients"),
            "features=4&readers=4",
            "The four writer-only features: `checkConstraints`, `changeDataFeed`, `generatedColumns` and `identityColumns`. They leave reader version 1, so every client reads. But look at the writers: with all four on, the protocol is (1, 6), the old pair that implies exactly these features and the two the table came with, and only C and D can write. A and B implement writer versions 4 and 5, short of the 6 that identity columns need. (Switch on only the first two and the protocol is (1, 7) with a list: (1, 4) would also imply generated columns.)
\nAny of the other three breaks a reader. Column mapping needs reader version 2, which A lacks. Deletion vectors and type widening need reader version 3 with `readerFeatures`, which A and B lack, and C cannot read a table with `typeWidening`. Before switching one on, ask every engine that reads the table, Databricks, an old Spark job, a Trino or a Python reader, which features it implements.",
        )
        .hint("Which features are for writers only, so that the reader version stays 1?")
        .number(
            "features",
            "`trips` is at protocol (1, 2). On `v4.4.1` you run, in order, `ADD CONSTRAINT` (a `CHECK`), set `delta.enableChangeDataFeed`, set `delta.columnMapping.mode` to `name`, and set `delta.enableDeletionVectors`, each by its property alone. How many names does `writerFeatures` hold at the end?",
            wf.writer_features().len() as f64,
            "names",
            &format!(
                "{}: `{}`. Deletion vectors need reader version 3 and writer version 7, so the protocol becomes (3, 7) and must list every feature the table uses: the four you switched on, plus `appendOnly` and `invariants`, which protocol (1, 2) implied and the list must now name. `readerFeatures` holds the two that readers need: `{}`.
\nThe tempting 4 forgets the two that came with the table. And the earlier steps already passed through writer version 7: a `CHECK` constraint alone gives (1, 3), but change data feed with it gives (1, 7), because (1, 4) would also imply generated columns, which the table does not use.",
                wf.writer_features().len(),
                wf.writer_features().join("`, `"),
                wf.reader_features().join("`, `")
            ),
        )
        .hint("Writer version 7 lists every feature the table supports, including the ones the old version pair implied.")
        .text(
            r#"
**Who notices downstream.**

- **A stream that reads `trips`.** The documentation: "When you update a Delta table schema, streams that read from that table terminate. If you want the stream to continue you must restart it." The error is `DELTA_SCHEMA_CHANGED_WITH_VERSION` ("Detected schema change in version …", then "Please try restarting the query"), and after an added column a restart goes on with the new schema. A rename or a drop is not additive: on a table with column mapping, a stream needs the reader option `schemaTrackingLocation`, a directory inside its checkpoint location, or it fails with `DELTA_STREAMING_INCOMPATIBLE_SCHEMA_CHANGE_USE_SCHEMA_LOG`. With it, the stream reads every version in that version's own schema, stops at the change and records it, and on restart asks you to fix the sink and then unblock it, for one stream with a reader option (`allowSourceColumnRename`, `allowSourceColumnDrop`) or for all with a setting such as `spark.databricks.delta.streaming.allowSourceColumnRenameAndDrop`.
- **Views.** "If you alter a Delta table schema, you must recreate derivative views to account for any additions to the schema."
- **Jobs that go by position.** `INSERT INTO trips VALUES (...)`, `INSERT INTO trips SELECT ...` without column names, and `df.write.insertInto("trips")` match columns by position, so an `ADD COLUMNS ... FIRST` or `AFTER` shifts every column after it. Name your columns.
- **Change data feed.** The column-mapping page warns that enabling column mapping "might break downstream operations that rely on Delta change data feed", and at `v4.4.1` a read of the change feed fails when its range of versions spans a rename or a drop.

Iceberg had no such history to repair: its specification says "Columns in Iceberg data files are selected by field id", and its tables had field ids from the first format version, so rename and drop were metadata changes from the start; its type promotions in format versions 1 and 2 (`int` to `long`, `float` to `double`, a wider decimal precision) are a shorter list than Delta's. The last lesson takes that design apart.
"#,
        )
        .choice(
            "stream",
            "A dashboard stream reads `trips` with `spark.readStream.table(\"trips\")`, without `schemaTrackingLocation`. `trips` has column mapping, and you run `ALTER TABLE trips RENAME COLUMN fare_cents TO fare`. What happens at `v4.4.1`?",
            &[
                "Nothing: the stream reads by physical name, so the rename is invisible to it",
                "It stops, and a restart goes on under the new name",
                "It fails: a stream over a rename needs a `schemaTrackingLocation`, and then a deliberate unblock after the sink is fixed",
                "It goes on, reading `fare` as NULL in the files written before the rename",
            ],
            2,
            "A rename is a non-additive change, and a stream's output has a schema of its own: the sink has `fare_cents` and the source now says `fare`. Delta will not guess for you. Without tracking it fails with `DELTA_STREAMING_INCOMPATIBLE_SCHEMA_CHANGE_USE_SCHEMA_LOG`; with a `schemaTrackingLocation` it stops at the change, and continues only after `allowSourceColumnRename` (or the setting) says you have looked.
\nThe second option is what happens for an *added* column. The first is half right, since the files are read by physical name, but the stream's schema is by display name. The last is the name-only reader of the figure, which column mapping exists to prevent.",
        )
        .hint("Additive changes need a restart. What does a stream need before it may change a column it already writes downstream?")
        .text(
            "**What you can do now**

- Find a table's schema in its log, and say what a schema change writes and what it leaves untouched.
- Predict what a DataFrame write gets under enforcement, `mergeSchema` and type widening, with the error it fails with.
- Sort a schema change into metadata only, rewrite or refused, for a table with or without column mapping and type widening.
- Explain why reading by name breaks renames and drops, what column mapping stores instead, and what a dropped column still leaves on storage.
- Work out the protocol a table ends up with after its features are switched on, and which clients can still read and write it.
- Plan a schema change around the streams, views and jobs that read the table.

Next: Delta against Iceberg, the same idea in two designs.",
        )
}

// What the figures share.

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

// Files written under changing schemas, read by name and by id.

/// The fares of the files, in the order they are written.
const FARES: [[i64; 2]; 6] = [
    [250, 310],
    [420, 180],
    [300, 200],
    [275, 330],
    [260, 190],
    [350, 240],
];

/// A column: its name and its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Col {
    name: &'static str,
    id: u32,
}

/// The changes he can apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Rename,
    Drop,
    Add,
    Write,
}

const CHANGES: [&str; 3] = [
    "Rename the fare column",
    "Drop the fare column",
    "Add fare_cents",
];

/// One Parquet file: the fare column as it was named when written, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stored {
    col: Option<Col>,
    fares: [i64; 2],
}

/// A table whose fare column is renamed, dropped and added again.
#[derive(Clone, Debug)]
pub struct Files {
    version: u32,
    fare: Option<Col>,
    next_id: u32,
    dropped: Vec<u32>,
    files: Vec<Stored>,
    change: usize,
    note: String,
}

impl Files {
    /// No parameters: it always starts at version 2 with two files.
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::start()
    }

    fn start() -> Self {
        let fare = Col {
            name: "fare_cents",
            id: 2,
        };
        Self {
            version: 2,
            fare: Some(fare),
            next_id: 3,
            dropped: Vec::new(),
            files: vec![
                Stored {
                    col: Some(fare),
                    fares: FARES[0],
                },
                Stored {
                    col: Some(fare),
                    fares: FARES[1],
                },
            ],
            change: 0,
            note: "versions 1 and 2 wrote f1 and f2".to_owned(),
        }
    }

    fn step(&mut self, step: Step) {
        match (step, self.fare) {
            (Step::Rename, Some(c)) => {
                let to = if c.name == "fare_cents" {
                    "fare"
                } else {
                    "fare_cents"
                };
                self.version += 1;
                self.note = format!("version {}: RENAME {} TO {to}", self.version, c.name);
                self.fare = Some(Col { name: to, id: c.id });
            }
            (Step::Drop, Some(c)) => {
                self.version += 1;
                self.note = format!("version {}: DROP COLUMN {}", self.version, c.name);
                self.dropped.push(c.id);
                self.fare = None;
            }
            (Step::Rename | Step::Drop, None) => {
                self.note = "there is no fare column now".to_owned();
            }
            (Step::Add, None) => {
                self.version += 1;
                self.fare = Some(Col {
                    name: "fare_cents",
                    id: self.next_id,
                });
                self.note = format!(
                    "version {}: ADD COLUMNS fare_cents, id {}",
                    self.version, self.next_id
                );
                self.next_id += 1;
            }
            (Step::Add, Some(_)) => {
                self.note = "the table has a fare column: drop it first".to_owned();
            }
            (Step::Write, _) => {
                if self.files.len() < FARES.len() {
                    self.version += 1;
                    self.files.push(Stored {
                        col: self.fare,
                        fares: FARES[self.files.len()],
                    });
                    self.note = format!("version {}: wrote f{}", self.version, self.files.len());
                } else {
                    self.note = "six files are the most here".to_owned();
                }
            }
        }
    }

    /// What a reader of the table's fare column gets from file `f`, by
    /// name (`by_id` false) or by id.
    fn read(&self, f: &Stored, by_id: bool) -> Option<[i64; 2]> {
        let (want, have) = (self.fare?, f.col?);
        let hit = if by_id {
            want.id == have.id
        } else {
            want.name == have.name
        };
        hit.then_some(f.fares)
    }

    fn sum(&self, by_id: bool) -> (i64, usize) {
        self.files
            .iter()
            .filter_map(|f| self.read(f, by_id))
            .fold((0, 0), |(s, n), v| (s + v[0] + v[1], n + 2))
    }

    fn sum_by_name(&self) -> i64 {
        self.sum(false).0
    }

    fn sum_by_id(&self) -> i64 {
        self.sum(true).0
    }

    /// A file whose dropped column a reader by name takes for the current one.
    fn zombie(&self, f: &Stored) -> bool {
        self.read(f, false).is_some()
            && f.col.is_some_and(|c| self.dropped.contains(&c.id))
            && self.read(f, true).is_none()
    }

    /// A file whose column a reader by name misses, though it is the current one.
    fn orphan(&self, f: &Stored) -> bool {
        self.read(f, true).is_some() && self.read(f, false).is_none()
    }

    fn zombies(&self) -> usize {
        self.files.iter().filter(|f| self.zombie(f)).count()
    }

    fn orphans(&self) -> usize {
        self.files.iter().filter(|f| self.orphan(f)).count()
    }

    fn schema_line(&self) -> String {
        match self.fare {
            Some(c) => format!(
                "table at version {}: trip_id #1, {} #{}",
                self.version, c.name, c.id
            ),
            None => format!("table at version {}: trip_id #1 only", self.version),
        }
    }
}

/// Fares as a cell shows them.
fn fares(v: Option<[i64; 2]>) -> String {
    v.map_or_else(
        || "null, null".to_owned(),
        |v| format!("{}, {}", v[0], v[1]),
    )
}

impl Figure for Files {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((4.0, 14.0), "lf-small lf-bold", &self.schema_line());
        svg.text((4.0, 34.0), "lf-small lf-muted", "file");
        svg.text((34.0, 34.0), "lf-small lf-muted", "stored as");
        svg.text((236.0, 34.0), "lf-mid lf-small lf-muted", "read by name");
        svg.text((344.0, 34.0), "lf-mid lf-small lf-muted", "read by id");
        for (i, f) in self.files.iter().enumerate() {
            let y = 42.0 + 28.0 * i as f64;
            svg.text((4.0, y + 16.0), "lf-small lf-mono", &format!("f{}", i + 1));
            let stored = f.col.map_or_else(
                || "no fare column".to_owned(),
                |c| format!("{} #{}", c.name, c.id),
            );
            svg.text(
                (34.0, y + 16.0),
                if f.col.is_some() {
                    "lf-small lf-mono"
                } else {
                    "lf-small lf-muted"
                },
                &stored,
            );
            let name_class = if self.zombie(f) {
                "lf-box lf-fill-bad"
            } else if self.orphan(f) {
                "lf-box lf-fill-warn"
            } else {
                "lf-box"
            };
            svg.rect((184.0, y, 104.0, 22.0), 3.0, name_class);
            svg.text(
                (236.0, y + 15.0),
                "lf-mid lf-small lf-mono",
                &fares(self.read(f, false)),
            );
            svg.rect((292.0, y, 104.0, 22.0), 3.0, "lf-box");
            svg.text(
                (344.0, y + 15.0),
                "lf-mid lf-small lf-mono",
                &fares(self.read(f, true)),
            );
        }
        let mut y = 222.0;
        match self.fare {
            None => {
                svg.text(
                    (4.0, y),
                    "lf-small",
                    "no fare column: there is nothing to sum",
                );
            }
            Some(c) => {
                svg.text(
                    (4.0, y),
                    "lf-small lf-mono",
                    &format!("SELECT sum({}) FROM t", c.name),
                );
                for by_id in [false, true] {
                    y += 18.0;
                    let (s, n) = self.sum(by_id);
                    svg.text(
                        (4.0, y),
                        "lf-small",
                        &format!(
                            "{}: {} from {}",
                            if by_id { "by id" } else { "by name" },
                            grouped(s.unsigned_abs().into()),
                            counted(n, "value", "values")
                        ),
                    );
                }
            }
        }
        y += 22.0;
        if self.zombies() > 0 {
            svg.text(
                (4.0, y),
                "lf-small lf-bad",
                &format!(
                    "by name revives a dropped column in {}",
                    counted(self.zombies(), "file", "files")
                ),
            );
            y += 18.0;
        }
        if self.orphans() > 0 {
            svg.text(
                (4.0, y),
                "lf-small lf-warn",
                &format!(
                    "by name loses the renamed column in {}",
                    counted(self.orphans(), "file", "files")
                ),
            );
            y += 18.0;
        }
        svg.text((4.0, y.max(300.0)), "lf-small lf-muted", &self.note);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("change", "Change", &CHANGES, self.change),
            button("apply", "Apply", true),
            button("write", "Write a file", self.files.len() < FARES.len()),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(c) = action.picked("change") {
            self.change = c.min(CHANGES.len() - 1);
        }
        match action.pressed() {
            Some("apply") => {
                let step = [Step::Rename, Step::Drop, Step::Add][self.change];
                self.step(step);
            }
            Some("write") => self.step(Step::Write),
            Some("reset") => *self = Self::start(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let Some(c) = self.fare else {
            return format!(
                "At version {} the table has no fare column, so there is nothing to sum; {} written.",
                self.version,
                counted(self.files.len(), "file is", "files are")
            );
        };
        let (s1, n1) = self.sum(false);
        let (s2, n2) = self.sum(true);
        let mut out = format!(
            "At version {} the fare column is {} with id {}: read by name, its sum is {} from {}; read by id, {} from {}",
            self.version,
            c.name,
            c.id,
            grouped(s1.unsigned_abs().into()),
            counted(n1, "value", "values"),
            grouped(s2.unsigned_abs().into()),
            counted(n2, "value", "values")
        );
        if self.zombies() > 0 {
            out.push_str(&format!(
                "; by name returns a dropped column's fares from {}",
                counted(self.zombies(), "file", "files")
            ));
        }
        if self.orphans() > 0 {
            out.push_str(&format!(
                "; by name misses the renamed column in {}",
                counted(self.orphans(), "file", "files")
            ));
        }
        out.push('.');
        out
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "zombie" => flag(want, self.zombies() > 0),
            "orphan" => flag(want, self.orphans() > 0),
            "byname" => self.fare.is_some() && is(want, self.sum_by_name() as f64),
            "byid" => self.fare.is_some() && is(want, self.sum_by_id() as f64),
            "files" => is(want, self.files.len() as f64),
            _ => false,
        })
    }
}

// One batch written three ways.

/// The types the batch's `fare_cents` can have.
const FARE_TYPES: [&str; 3] = ["INT", "BIGINT", "STRING"];

/// The three ways the batch is written.
const MODES: [&str; 3] = ["enforced", "mergeSchema", "mergeSchema + typeWidening"];

/// What a write gets.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    /// Written, schema unchanged.
    Accepted,
    /// Written with a new `metaData`: what changed.
    Changed(String),
    /// Refused: the error class and why.
    Refused(&'static str, &'static str),
}

impl Outcome {
    fn word(&self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Changed(_) => "accepted, schema changed",
            Self::Refused(..) => "refused",
        }
    }
}

/// A DataFrame batch appended to `trips`.
#[derive(Clone, Debug)]
pub struct Write {
    /// Whether the batch has `trip_id` (NOT NULL in the table).
    trip_id: bool,
    /// Whether it has `station`.
    station: bool,
    /// The type of its `fare_cents`: an index into `FARE_TYPES`.
    fare: usize,
    /// Whether it has the extra column `tip_cents`.
    tip: bool,
}

impl Write {
    /// No parameters: the batch starts with every column and an extra one.
    pub fn new(_spec: &FigureSpec) -> Self {
        Self::start()
    }

    fn start() -> Self {
        Self {
            trip_id: true,
            station: true,
            fare: 0,
            tip: true,
        }
    }

    /// The result in mode `m` (0 enforced, 1 mergeSchema, 2 mergeSchema
    /// on a table with type widening), in the order the source checks.
    fn outcome(&self, m: usize) -> Outcome {
        const MERGE: (&str, &str) = (
            "DELTA_FAILED_TO_MERGE_FIELDS",
            "Failed to merge fields 'fare_cents' and 'fare_cents'",
        );
        // 1. The schema merge.
        let widened = match self.fare {
            0 => false,
            1 if m == 2 => true,
            _ => return Outcome::Refused(MERGE.0, MERGE.1),
        };
        // 2. The merged schema against the table's.
        let mut changes = Vec::new();
        if self.tip {
            changes.push("+ tip_cents INT");
        }
        if widened {
            changes.push("fare_cents INT to BIGINT");
        }
        if !changes.is_empty() && m == 0 {
            return Outcome::Refused(
                "DELTA_METADATA_MISMATCH",
                "SCHEMA_MISMATCH: set mergeSchema to evolve",
            );
        }
        // 3. NOT NULL while writing.
        if !self.trip_id {
            return Outcome::Refused(
                "DELTA_MISSING_NOT_NULL_COLUMN_VALUE",
                "trip_id has a NOT NULL constraint",
            );
        }
        if changes.is_empty() {
            Outcome::Accepted
        } else {
            Outcome::Changed(changes.join(", "))
        }
    }

    fn rows(&self) -> [(&'static str, String, String, bool); 6] {
        let state = |on: bool, yes: &str, no: &str| (if on { yes } else { no }).to_owned();
        [
            (
                "trip",
                "trip_id BIGINT".to_owned(),
                state(self.trip_id, "in the batch", "left out"),
                true,
            ),
            (
                "card",
                "card_id STRING".to_owned(),
                "in the batch".to_owned(),
                false,
            ),
            (
                "station",
                "station STRING".to_owned(),
                state(self.station, "in the batch", "left out"),
                true,
            ),
            (
                "fare",
                format!("fare_cents {}", FARE_TYPES[self.fare]),
                if self.fare == 0 {
                    "the table's type".to_owned()
                } else {
                    "table has INT".to_owned()
                },
                true,
            ),
            ("dt", "dt DATE".to_owned(), "in the batch".to_owned(), false),
            (
                "tip",
                "tip_cents INT".to_owned(),
                state(self.tip, "extra: not in table", "not sent"),
                true,
            ),
        ]
    }
}

impl Figure for Write {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            "the batch (press a column to change it)",
        );
        for (i, (id, name, state, can)) in self.rows().into_iter().enumerate() {
            let y = 22.0 + 23.0 * i as f64;
            let draw = |s: &mut Svg| {
                s.rect(
                    (2.0, y, 396.0, 20.0),
                    3.0,
                    if can { "lf-bit" } else { "lf-box" },
                );
                s.text((10.0, y + 14.0), "lf-small lf-mono", &name);
                s.text((390.0, y + 14.0), "lf-end lf-small", &state);
            };
            if can {
                svg.hit(&format!("col:{id}"), &format!("{name}: {state}"), draw);
            } else {
                draw(&mut svg);
            }
        }
        for (m, mode) in MODES.iter().enumerate() {
            let y = 172.0 + 52.0 * m as f64;
            let out = self.outcome(m);
            let class = match out {
                Outcome::Refused(..) => "lf-small lf-bold lf-bad",
                _ => "lf-small lf-bold lf-good",
            };
            svg.text((4.0, y), class, &format!("{mode}: {}", out.word()));
            let (second, third) = match &out {
                Outcome::Accepted => (
                    "no new metaData".to_owned(),
                    if self.station {
                        "rows written as they are".to_owned()
                    } else {
                        "station written as NULL".to_owned()
                    },
                ),
                Outcome::Changed(what) => (format!("metaData: {what}"), {
                    if self.station {
                        "old files untouched".to_owned()
                    } else {
                        "old files untouched; station NULL".to_owned()
                    }
                }),
                Outcome::Refused(code, why) => ((*code).to_owned(), (*why).to_owned()),
            };
            svg.text((14.0, y + 16.0), "lf-small lf-mono", &second);
            svg.text((14.0, y + 32.0), "lf-small lf-muted", &third);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("reset", "Start again", true)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("reset") {
            *self = Self::start();
        }
        match action.hit("col:") {
            Some("trip") => self.trip_id = !self.trip_id,
            Some("station") => self.station = !self.station,
            Some("fare") => self.fare = (self.fare + 1) % FARE_TYPES.len(),
            Some("tip") => self.tip = !self.tip,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let says = |m: usize| match self.outcome(m) {
            Outcome::Accepted => "accepted with no schema change".to_owned(),
            Outcome::Changed(what) => format!("accepted with a new schema ({what})"),
            Outcome::Refused(code, _) => format!("refused with {code}"),
        };
        format!(
            "Enforced, the batch is {}; with mergeSchema it is {}; with mergeSchema on a table with type widening it is {}.",
            says(0),
            says(1),
            says(2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            let m = match key {
                "enforced" => 0,
                "merge" => 1,
                "widening" => 2,
                _ => return false,
            };
            let out = self.outcome(m);
            match want {
                "refused" => matches!(out, Outcome::Refused(..)),
                "accepted" => !matches!(out, Outcome::Refused(..)),
                "changed" => matches!(out, Outcome::Changed(_)),
                _ => false,
            }
        })
    }
}

// Ten schema changes sorted by what they cost.

/// What a change costs.
const BINS: [&str; 3] = ["metadata", "rewrite", "refused"];

/// The changes: label, bin on the plain table, bin with column mapping and
/// type widening (0 metadata only, 1 rewrite, 2 refused).
const KINDS: [(&str, usize, usize); 10] = [
    ("ADD COLUMNS (tip_cents INT)", 0, 0),
    ("ADD COLUMNS (zone STRING FIRST)", 0, 0),
    ("ADD COLUMNS (x INT NOT NULL)", 2, 2),
    ("trip_id DROP NOT NULL", 0, 0),
    ("station SET NOT NULL", 2, 2),
    ("RENAME fare_cents TO fare", 2, 0),
    ("DROP COLUMN station", 2, 0),
    ("fare_cents TYPE BIGINT", 2, 0),
    ("fare_cents TYPE STRING", 2, 2),
    ("overwriteSchema: fare DOUBLE", 1, 1),
];

const TABLES: [&str; 2] = ["as created (1, 2)", "mapping + widening"];

/// Schema changes he sorts, for two tables.
#[derive(Clone, Debug)]
pub struct Kind {
    table: usize,
    placed: [[Option<usize>; KINDS.len()]; 2],
}

impl Kind {
    /// `table`: 0 for the plain table (default), 1 for the one with column
    /// mapping and type widening.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            table: usize::from(spec.number("table", 0.0) >= 0.5),
            placed: [[None; KINDS.len()]; 2],
        }
    }

    fn right(t: usize, i: usize) -> usize {
        if t == 0 { KINDS[i].1 } else { KINDS[i].2 }
    }

    fn count_right(&self, t: usize) -> usize {
        (0..KINDS.len())
            .filter(|&i| self.placed[t][i] == Some(Self::right(t, i)))
            .count()
    }

    fn count_placed(&self, t: usize) -> usize {
        self.placed[t].iter().filter(|p| p.is_some()).count()
    }
}

impl Figure for Kind {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            &format!("table: {}", TABLES[self.table]),
        );
        let x0 = 230.0;
        for (b, name) in BINS.iter().enumerate() {
            svg.text(
                (x0 + 56.0 * b as f64 + 27.0, 32.0),
                "lf-mid lf-small lf-muted",
                name,
            );
        }
        for (i, (label, ..)) in KINDS.iter().enumerate() {
            let y = 40.0 + 26.0 * i as f64;
            svg.text((4.0, y + 15.0), "lf-small lf-mono", label);
            for (b, bin) in BINS.iter().enumerate() {
                let x = x0 + 56.0 * b as f64;
                let on = self.placed[self.table][i] == Some(b);
                svg.hit(
                    &format!("put:{i}:{b}"),
                    &format!("{label}: {bin}{}", if on { ", chosen" } else { "" }),
                    |s| {
                        s.rect(
                            (x + 1.0, y, 52.0, 22.0),
                            3.0,
                            if on { "lf-bit lf-on" } else { "lf-bit" },
                        );
                        if on {
                            s.text((x + 27.0, y + 15.0), "lf-mid lf-small lf-on-ink", "this");
                        }
                    },
                );
            }
        }
        svg.text(
            (4.0, 318.0),
            "lf-small",
            &format!(
                "{} of 10 placed, {} right for this table",
                self.count_placed(self.table),
                self.count_right(self.table)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("table", "Table", &TABLES, self.table),
            button(
                "clear",
                "Clear this table",
                self.count_placed(self.table) > 0,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(t) = action.picked("table") {
            self.table = t.min(1);
        }
        if action.pressed() == Some("clear") {
            self.placed[self.table] = [None; KINDS.len()];
        }
        if let Some(rest) = action.hit("put:")
            && let Some((i, b)) = rest.split_once(':')
            && let (Ok(i), Ok(b)) = (i.parse::<usize>(), b.parse::<usize>())
            && i < KINDS.len()
            && b < BINS.len()
        {
            self.placed[self.table][i] = Some(b);
        }
    }

    fn readout(&self) -> String {
        format!(
            "For the table {}, {} of 10 changes are placed and {} of them right; for the other table, {} right.",
            TABLES[self.table],
            self.count_placed(self.table),
            self.count_right(self.table),
            self.count_right(1 - self.table)
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "plain" => is(want, self.count_right(0) as f64),
            "mapped" => is(want, self.count_right(1) as f64),
            _ => false,
        })
    }
}

// Table features against clients.

/// A table feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Feat {
    AppendOnly,
    Invariants,
    Check,
    Cdf,
    Generated,
    Identity,
    Mapping,
    Dv,
    Widening,
}

impl Feat {
    /// Every feature, in the order the protocol's appendix lists them.
    const ALL: [Self; 9] = [
        Self::AppendOnly,
        Self::Invariants,
        Self::Check,
        Self::Generated,
        Self::Cdf,
        Self::Mapping,
        Self::Identity,
        Self::Dv,
        Self::Widening,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::AppendOnly => "appendOnly",
            Self::Invariants => "invariants",
            Self::Check => "checkConstraints",
            Self::Cdf => "changeDataFeed",
            Self::Generated => "generatedColumns",
            Self::Identity => "identityColumns",
            Self::Mapping => "columnMapping",
            Self::Dv => "deletionVectors",
            Self::Widening => "typeWidening",
        }
    }

    /// The minimum (reader, writer) versions, from `TableFeature.scala`.
    fn min(self) -> (u32, u32) {
        match self {
            Self::AppendOnly | Self::Invariants => (1, 2),
            Self::Check => (1, 3),
            Self::Cdf | Self::Generated => (1, 4),
            Self::Mapping => (2, 5),
            Self::Identity => (1, 6),
            Self::Dv | Self::Widening => (3, 7),
        }
    }

    /// Whether readers must know it.
    fn for_readers(self) -> bool {
        matches!(self, Self::Mapping | Self::Dv | Self::Widening)
    }

    /// Whether an old version pair can imply it.
    fn legacy(self) -> bool {
        self.min().1 < 7
    }
}

/// The features an old version pair implies.
fn implied(r: u32, w: u32) -> Vec<Feat> {
    Feat::ALL
        .into_iter()
        .filter(|f| {
            f.legacy() && {
                let (fr, fw) = f.min();
                fr <= r && fw <= w
            }
        })
        .collect()
}

/// A table's protocol.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Proto {
    reader: u32,
    writer: u32,
    /// The features the table supports, in the appendix's order.
    feats: Vec<Feat>,
}

impl Proto {
    /// The protocol of a table created at (1, 2) after `on` are switched on
    /// by their properties: the weakest form that names exactly its
    /// features, as `Protocol.normalized` at v4.4.1 makes it.
    fn of(on: &[Feat]) -> Self {
        let feats: Vec<Feat> = Feat::ALL
            .into_iter()
            .filter(|f| matches!(f, Feat::AppendOnly | Feat::Invariants) || on.contains(f))
            .collect();
        let reader = feats.iter().map(|f| f.min().0).max().unwrap_or(1);
        let writer = feats.iter().map(|f| f.min().1).max().unwrap_or(2);
        if writer < 7 && implied(reader, writer) == feats {
            Self {
                reader,
                writer,
                feats,
            }
        } else {
            Self {
                reader,
                writer: 7,
                feats,
            }
        }
    }

    fn lists(&self) -> bool {
        self.writer == 7
    }

    fn writer_features(&self) -> Vec<&'static str> {
        if self.lists() {
            self.feats.iter().map(|f| f.name()).collect()
        } else {
            Vec::new()
        }
    }

    fn reader_features(&self) -> Vec<&'static str> {
        if self.reader == 3 {
            self.feats
                .iter()
                .filter(|f| f.for_readers())
                .map(|f| f.name())
                .collect()
        } else {
            Vec::new()
        }
    }
}

/// A client: its name, what it is, the highest versions it implements and,
/// with table features, the features it knows.
struct Client {
    name: &'static str,
    about: &'static str,
    reader: u32,
    writer: u32,
    knows: &'static [Feat],
}

const CLIENTS: [Client; 4] = [
    Client {
        name: "A",
        about: "reader 1, writer 4",
        reader: 1,
        writer: 4,
        knows: &[],
    },
    Client {
        name: "B",
        about: "reader 2, writer 5",
        reader: 2,
        writer: 5,
        knows: &[],
    },
    Client {
        name: "C",
        about: "features, no typeWidening",
        reader: 3,
        writer: 7,
        knows: &[
            Feat::AppendOnly,
            Feat::Invariants,
            Feat::Check,
            Feat::Cdf,
            Feat::Generated,
            Feat::Identity,
            Feat::Mapping,
            Feat::Dv,
        ],
    },
    Client {
        name: "D",
        about: "every feature",
        reader: 3,
        writer: 7,
        knows: &Feat::ALL,
    },
];

impl Client {
    fn reads(&self, p: &Proto) -> bool {
        if p.reader < 3 {
            self.reader >= p.reader
        } else {
            self.reader >= 3
                && p.feats
                    .iter()
                    .filter(|f| f.for_readers())
                    .all(|f| self.knows.contains(f))
        }
    }

    fn writes(&self, p: &Proto) -> bool {
        self.reads(p)
            && if p.writer < 7 {
                self.writer >= p.writer
            } else {
                self.writer >= 7 && p.feats.iter().all(|f| self.knows.contains(f))
            }
    }
}

/// The features he can switch on, in the order drawn.
const SWITCHES: [Feat; 7] = [
    Feat::Check,
    Feat::Cdf,
    Feat::Generated,
    Feat::Identity,
    Feat::Mapping,
    Feat::Dv,
    Feat::Widening,
];

/// Table features switched on against four clients.
#[derive(Clone, Debug)]
pub struct Clients {
    on: [bool; SWITCHES.len()],
}

impl Clients {
    /// No parameters: every feature starts off.
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            on: [false; SWITCHES.len()],
        }
    }

    fn proto(&self) -> Proto {
        let on: Vec<Feat> = SWITCHES
            .iter()
            .zip(self.on)
            .filter_map(|(f, on)| on.then_some(*f))
            .collect();
        Proto::of(&on)
    }

    fn features(&self) -> usize {
        self.on.iter().filter(|&&o| o).count()
    }

    fn readers(&self) -> usize {
        let p = self.proto();
        CLIENTS.iter().filter(|c| c.reads(&p)).count()
    }

    fn writers(&self) -> usize {
        let p = self.proto();
        CLIENTS.iter().filter(|c| c.writes(&p)).count()
    }
}

/// `items` as lines of at most `width` characters, each item whole.
fn wrapped(head: &str, items: &[&str], width: usize) -> Vec<String> {
    let mut lines = vec![format!("{head}[")];
    for (i, item) in items.iter().enumerate() {
        let piece = if i + 1 < items.len() {
            format!("{item}, ")
        } else {
            (*item).to_owned()
        };
        let last = lines.last_mut().expect("one line at least");
        if last.len() + piece.len() > width && !last.ends_with('[') {
            lines.push(format!("  {piece}"));
        } else {
            last.push_str(&piece);
        }
    }
    if let Some(last) = lines.last_mut() {
        last.push(']');
    }
    lines
}

impl Figure for Clients {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 14.0),
            "lf-small lf-bold",
            "features (press to switch on or off)",
        );
        for (i, f) in SWITCHES.iter().enumerate() {
            let (col, row) = (i / 4, i % 4);
            let (x, y) = (2.0 + 200.0 * col as f64, 22.0 + 24.0 * row as f64);
            let on = self.on[i];
            svg.hit(
                &format!("feat:{i}"),
                &format!("{}: {}", f.name(), if on { "on" } else { "off" }),
                |s| {
                    s.rect(
                        (x, y, 194.0, 20.0),
                        3.0,
                        if on { "lf-bit lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (x + 8.0, y + 14.0),
                        if on {
                            "lf-small lf-mono lf-on-ink"
                        } else {
                            "lf-small lf-mono"
                        },
                        f.name(),
                    );
                    s.text(
                        (x + 186.0, y + 14.0),
                        if on {
                            "lf-end lf-small lf-on-ink"
                        } else {
                            "lf-end lf-small lf-muted"
                        },
                        if on { "on" } else { "off" },
                    );
                },
            );
        }
        let p = self.proto();
        let mut y = 134.0;
        svg.text(
            (4.0, y),
            "lf-small lf-bold",
            &format!(
                "protocol: minReaderVersion {}, minWriterVersion {}",
                p.reader, p.writer
            ),
        );
        let mut lines = Vec::new();
        if p.reader == 3 {
            lines.extend(wrapped("readerFeatures ", &p.reader_features(), 56));
        }
        if p.lists() {
            lines.extend(wrapped("writerFeatures ", &p.writer_features(), 56));
        } else {
            lines.push("no feature lists: the versions imply the features".to_owned());
        }
        for line in &lines {
            y += 15.0;
            svg.text((4.0, y), "lf-small lf-mono", line);
        }
        let top = 248.0;
        svg.text((4.0, top), "lf-small lf-muted", "client");
        svg.text((300.0, top), "lf-mid lf-small lf-muted", "reads");
        svg.text((360.0, top), "lf-mid lf-small lf-muted", "writes");
        for (i, c) in CLIENTS.iter().enumerate() {
            let y = top + 8.0 + 20.0 * i as f64;
            let (r, w) = (c.reads(&p), c.writes(&p));
            svg.text(
                (4.0, y + 13.0),
                "lf-small",
                &format!("{}: {}", c.name, c.about),
            );
            svg.text(
                (300.0, y + 13.0),
                if r {
                    "lf-mid lf-small lf-good"
                } else {
                    "lf-mid lf-small lf-bad lf-bold"
                },
                if r { "yes" } else { "no" },
            );
            svg.text(
                (360.0, y + 13.0),
                if w {
                    "lf-mid lf-small lf-good"
                } else {
                    "lf-mid lf-small lf-bad lf-bold"
                },
                if w { "yes" } else { "no" },
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("reset", "All off", self.features() > 0)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("reset") {
            self.on = [false; SWITCHES.len()];
        }
        if let Some(i) = action.hit("feat:").and_then(|i| i.parse::<usize>().ok())
            && i < SWITCHES.len()
        {
            self.on[i] = !self.on[i];
        }
    }

    fn readout(&self) -> String {
        let p = self.proto();
        let blocked: Vec<&str> = CLIENTS
            .iter()
            .filter(|c| !c.reads(&p))
            .map(|c| c.name)
            .collect();
        format!(
            "With {} on, the protocol is reader version {} and writer version {}{}; {} of 4 clients can read{} and {} can write.",
            counted(self.features(), "feature", "features"),
            p.reader,
            p.writer,
            if p.lists() {
                format!(
                    ", listing {}",
                    counted(
                        p.writer_features().len(),
                        "writer feature",
                        "writer features"
                    )
                )
            } else {
                String::new()
            },
            self.readers(),
            if blocked.is_empty() {
                String::new()
            } else {
                format!(" (not {})", blocked.join(" or "))
            },
            self.writers()
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let p = self.proto();
        all_wanted(goal, |key, want| match key {
            "features" => is(want, self.features() as f64),
            "readers" => is(want, self.readers() as f64),
            "writers" => is(want, self.writers() as f64),
            "reader" => is(want, f64::from(p.reader)),
            "writer" => is(want, f64::from(p.writer)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step as Stage};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("lakehouse.schema.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Asked::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let q = question(lesson, key);
        let Asked::Goal { goal } = &q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = schema();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Stage::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Stage::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Stage::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
            if let Stage::Text { body } = step {
                assert!(!body.contains('\u{2014}'), "an em dash at {i}");
            }
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Stage::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["evo-write", "evo-files", "evo-kind", "evo-clients"]
        );
        let Some(Stage::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: Delta against Iceberg, the same idea in two designs."));
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = schema();
        assert_eq!(asked(&lesson, "nulls"), 999_970_000.0);
        // 2 × 107 374 182 400 / 689 ≈ 311.68 million.
        let r = asked(&lesson, "rewrite");
        assert!((r - 311.7).abs() < 0.05, "{r}");
        assert_eq!(asked(&lesson, "sums"), 1765.0);
        assert_eq!(asked(&lesson, "features"), 6.0);
    }

    #[test]
    fn the_sums_match_the_script() {
        // The sequence files.py wrote: by name 1765, by id 605.
        let mut f = Files::start();
        for step in [
            Step::Rename,
            Step::Write,
            Step::Drop,
            Step::Add,
            Step::Write,
        ] {
            f.step(step);
        }
        assert_eq!(f.sum_by_name(), 1765);
        assert_eq!(f.sum_by_id(), 605);
        assert_eq!(f.zombies(), 2);
        assert_eq!(f.orphans(), 0);
        assert_eq!(f.version, 7);
    }

    #[test]
    fn a_rename_orphans_and_a_readd_revives() {
        let mut f = Files::start();
        assert_eq!((f.sum_by_name(), f.sum_by_id()), (1160, 1160));
        f.step(Step::Rename);
        assert_eq!((f.sum_by_name(), f.sum_by_id()), (0, 1160));
        assert_eq!(f.orphans(), 2);
        f.step(Step::Rename);
        assert_eq!(f.orphans(), 0, "renamed back, by name finds it again");
        f.step(Step::Drop);
        assert!(f.fare.is_none());
        f.step(Step::Drop);
        assert!(f.note.contains("no fare column"));
        f.step(Step::Add);
        assert_eq!(
            f.fare,
            Some(Col {
                name: "fare_cents",
                id: 3
            })
        );
        assert_eq!((f.sum_by_name(), f.sum_by_id()), (1160, 0));
        f.step(Step::Add);
        assert!(f.note.contains("drop it first"));
        for _ in 0..10 {
            f.step(Step::Write);
        }
        assert_eq!(f.files.len(), 6);
    }

    #[test]
    fn the_files_goals_are_reached() {
        let lesson = schema();
        let (mut f, want) = goal(&lesson, "zombie");
        assert!(!f.reached(&want));
        f.act(&choose("change", 1));
        f.act(&press("apply"));
        assert!(!f.reached(&want));
        f.act(&choose("change", 2));
        f.act(&press("apply"));
        assert!(f.reached(&want));
        let drawn = f.draw();
        assert!(drawn.contains("revives a dropped column"));
        assert!(drawn.contains("fare_cents #2") && drawn.contains("SELECT sum(fare_cents)"));
        assert!(f.readout().contains("dropped column"));
        f.act(&press("reset"));
        assert!(!f.reached(&want));
        f.act(&choose("change", 0));
        f.act(&press("apply"));
        assert!(f.reached("orphan=1&byname=0&byid=1160"));
        assert!(f.draw().contains("loses the renamed column"));
    }

    #[test]
    fn the_write_follows_the_source_order() {
        let mut w = Write::start();
        // The start: an extra column.
        assert!(matches!(
            w.outcome(0),
            Outcome::Refused("DELTA_METADATA_MISMATCH", _)
        ));
        assert_eq!(w.outcome(1), Outcome::Changed("+ tip_cents INT".to_owned()));
        assert_eq!(w.outcome(2), Outcome::Changed("+ tip_cents INT".to_owned()));
        // BIGINT: the merge fails before the options count.
        w.act(&hit("col:fare"));
        assert!(matches!(
            w.outcome(0),
            Outcome::Refused("DELTA_FAILED_TO_MERGE_FIELDS", _)
        ));
        assert!(matches!(
            w.outcome(1),
            Outcome::Refused("DELTA_FAILED_TO_MERGE_FIELDS", _)
        ));
        assert_eq!(
            w.outcome(2),
            Outcome::Changed("+ tip_cents INT, fare_cents INT to BIGINT".to_owned())
        );
        // STRING: refused everywhere.
        w.act(&hit("col:fare"));
        for m in 0..3 {
            assert!(matches!(
                w.outcome(m),
                Outcome::Refused("DELTA_FAILED_TO_MERGE_FIELDS", _)
            ));
        }
        // Back to INT, no extra column, no station: accepted with NULLs.
        w.act(&hit("col:fare"));
        w.act(&hit("col:tip"));
        w.act(&hit("col:station"));
        for m in 0..3 {
            assert_eq!(w.outcome(m), Outcome::Accepted);
        }
        assert!(w.draw().contains("station written as NULL"));
        // No trip_id: the NOT NULL check fails, last.
        w.act(&hit("col:trip"));
        for m in 0..3 {
            assert!(matches!(
                w.outcome(m),
                Outcome::Refused("DELTA_MISSING_NOT_NULL_COLUMN_VALUE", _)
            ));
        }
        w.act(&hit("col:card"));
        assert!(!w.station && !w.trip_id, "card is fixed");
    }

    #[test]
    fn the_write_goal_is_reached() {
        let lesson = schema();
        let (mut w, want) = goal(&lesson, "refuse");
        assert!(!w.reached(&want));
        w.act(&hit("col:fare"));
        assert!(w.reached(&want));
        assert!(
            w.readout()
                .contains("refused with DELTA_FAILED_TO_MERGE_FIELDS")
        );
        let drawn = w.draw();
        assert!(drawn.contains("fare_cents BIGINT") && drawn.contains("metaData: + tip_cents INT"));
        w.act(&hit("col:trip"));
        assert!(!w.reached(&want));
        w.act(&press("reset"));
        assert!(w.reached("enforced=refused&merge=changed&widening=changed"));
    }

    #[test]
    fn the_kinds_sort_and_the_goal_is_reached() {
        let lesson = schema();
        let (mut k, want) = goal(&lesson, "sorted");
        assert!(!k.reached(&want));
        for t in 0..2 {
            k.act(&choose("table", t));
            for i in 0..KINDS.len() {
                // A wrong place first, then the right one.
                k.act(&hit(&format!("put:{i}:{}", (Kind::right(t, i) + 1) % 3)));
                k.act(&hit(&format!("put:{i}:{}", Kind::right(t, i))));
            }
        }
        assert!(k.reached(&want));
        assert!(
            k.readout()
                .contains("10 of 10 changes are placed and 10 of them right")
        );
        assert!(k.draw().contains("10 of 10 placed, 10 right"));
        // The three that need a feature differ between the tables.
        let moved: Vec<&str> = KINDS.iter().filter(|k| k.1 != k.2).map(|k| k.0).collect();
        assert_eq!(
            moved,
            [
                "RENAME fare_cents TO fare",
                "DROP COLUMN station",
                "fare_cents TYPE BIGINT"
            ]
        );
        k.act(&press("clear"));
        assert!(!k.reached(&want));
        assert!(k.reached("plain=10&mapped=0"));
    }

    #[test]
    fn the_protocol_is_normalised_as_the_source_does() {
        let p = Proto::of(&[]);
        assert_eq!((p.reader, p.writer), (1, 2));
        assert!(p.writer_features().is_empty());
        let p = Proto::of(&[Feat::Check]);
        assert_eq!((p.reader, p.writer), (1, 3));
        // CDF with a CHECK: (1, 4) would imply generated columns too.
        let p = Proto::of(&[Feat::Check, Feat::Cdf]);
        assert_eq!((p.reader, p.writer), (1, 7));
        assert_eq!(
            p.writer_features(),
            [
                "appendOnly",
                "invariants",
                "checkConstraints",
                "changeDataFeed"
            ]
        );
        let p = Proto::of(&[Feat::Check, Feat::Cdf, Feat::Generated]);
        assert_eq!((p.reader, p.writer), (1, 4));
        // Column mapping alone: reader 2, writer 7, as in the protocol's example.
        let p = Proto::of(&[Feat::Mapping]);
        assert_eq!((p.reader, p.writer), (2, 7));
        assert_eq!(
            p.writer_features(),
            ["appendOnly", "invariants", "columnMapping"]
        );
        assert!(p.reader_features().is_empty());
        // Every legacy feature: the pair (2, 6).
        let p = Proto::of(&[
            Feat::Check,
            Feat::Cdf,
            Feat::Generated,
            Feat::Identity,
            Feat::Mapping,
        ]);
        assert_eq!((p.reader, p.writer), (2, 6));
        // The question's sequence.
        let p = Proto::of(&[Feat::Check, Feat::Cdf, Feat::Mapping, Feat::Dv]);
        assert_eq!((p.reader, p.writer), (3, 7));
        assert_eq!(p.reader_features(), ["columnMapping", "deletionVectors"]);
        assert_eq!(p.writer_features().len(), 6);
    }

    #[test]
    fn the_clients_read_and_write_by_the_rules() {
        let mut c = Clients::new(&fig("evo-clients"));
        assert_eq!((c.readers(), c.writers()), (4, 4));
        c.act(&hit("feat:4")); // column mapping
        assert_eq!(c.proto().reader, 2);
        assert_eq!(
            (c.readers(), c.writers()),
            (3, 2),
            "A cannot read; A and B cannot write"
        );
        c.act(&hit("feat:6")); // type widening
        assert_eq!(c.readers(), 1, "only D");
        assert!(c.readout().contains("not A or B or C"));
        c.act(&press("reset"));
        assert_eq!(c.features(), 0);
    }

    #[test]
    fn the_clients_goal_is_reached() {
        let lesson = schema();
        let (mut c, want) = goal(&lesson, "readers");
        assert!(!c.reached(&want));
        for i in 0..4 {
            c.act(&hit(&format!("feat:{i}")));
        }
        assert!(c.reached(&want));
        assert!(c.reached("reader=1&writer=6&writers=2"));
        let drawn = c.draw();
        assert!(drawn.contains("minReaderVersion 1, minWriterVersion 6"));
        assert!(drawn.contains("the versions imply the features"));
        assert!(drawn.contains("identityColumns"));
        // No set of five keeps every reader.
        for extra in 4..7 {
            c.act(&hit(&format!("feat:{extra}")));
            assert!(!c.reached("readers=4"));
            c.act(&hit(&format!("feat:{extra}")));
        }
    }

    #[test]
    fn long_lists_wrap_within_the_drawing() {
        let mut c = Clients::new(&fig("evo-clients"));
        for i in 0..7 {
            c.act(&hit(&format!("feat:{i}")));
        }
        let p = c.proto();
        let lines = wrapped("writerFeatures ", &p.writer_features(), 56);
        assert!(lines.iter().all(|l| l.chars().count() <= 60), "{lines:?}");
        assert!(lines.len() <= 4);
        let r = wrapped("readerFeatures ", &p.reader_features(), 56);
        // The protocol block ends above the clients.
        assert!(134.0 + 15.0 * (lines.len() + r.len()) as f64 <= 236.0);
    }
}
