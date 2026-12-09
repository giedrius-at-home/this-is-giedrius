//! Lesson 8: Delta against Iceberg: the same idea, two designs.
//!
//! Its figures: an Iceberg table's tree beside a Delta log, with the
//! objects and bytes each planner fetches for a one-day query as the
//! table grows; two writers committing at once under Delta's
//! create-if-absent and under two Iceberg catalogues, stepped request by
//! request; one month of `trips` declared three ways (a `dt` column the
//! job fills, a generated `dt`, and Iceberg's `day(started_at)`) against
//! three filters; and a month of snapshots expired by Iceberg's
//! `expire_snapshots` and by Delta's `VACUUM`.
//!
//! Iceberg facts are from the Apache Iceberg table specification and the
//! Puffin specification at tag `apache-iceberg-1.12.0` of apache/iceberg
//! (the release of 29 September 2026), and from that release's
//! documentation (`configuration.md`, `spark-ddl.md`, `spark-queries.md`,
//! `spark-procedures.md`, `branching.md`, `partitioning.md`,
//! `evolution.md`, `reliability.md`, `jdbc.md`, `hive.md`, `aws.md`,
//! `nessie.md`), its REST catalogue's OpenAPI description
//! (`rest-catalog-open-api.yaml`) and source (`SnapshotProducer.java`,
//! `MergingSnapshotProducer.java`, `ManifestGroup.java`,
//! `HiveTableOperations.java`, `HadoopTableOperations.java`,
//! `JdbcUtil.java`, and the Spark 4.1 connector's `SparkWrite.java` and
//! `SparkPositionDeltaWrite.java`). Delta facts are from the protocol,
//! source and documentation at tag v4.4.1 of delta-io/delta
//! (`PROTOCOL.md`, `delta-uniform.mdx`, `delta-batch.mdx`,
//! `IcebergCompat.scala`), as in the earlier lessons.
//!
//! The planning sizes are a model fitted to a run on this machine: 20 000
//! files' `add` actions written as a checkpoint with pyarrow 26.0.1, and
//! the same files' manifest entries encoded by hand by Avro's binary rules
//! and deflated (no Avro library: a model of a manifest, not a manifest).

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![designs()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ice-tree" => Box::new(Tree::new(spec)),
        "ice-commit" => Box::new(Commit::new(spec)),
        "ice-hidden" => Box::new(Hidden::new(spec)),
        "ice-expire" => Box::new(Expire::new(spec)),
        _ => return None,
    })
}

// The model of what a planner reads, fitted to the run.

/// One manifest entry, Avro-encoded and deflated: 138.7 bytes in the run.
const ENTRY: u64 = 139;
/// A manifest's header (magic, schema, metadata, sync marker), in the run.
const MANIFEST_HEAD: u64 = 3_821;
/// `commit.manifest.target-size-bytes`, its default.
const MANIFEST_TARGET: u64 = 8_388_608;
/// One manifest-list entry, encoded and deflated: 46.2 bytes in the run.
const LIST_ENTRY: u64 = 46;
/// What `metadata.json` holds besides its snapshots and its log.
const META_BASE: u64 = 1_300;
/// Each snapshot in `metadata.json`: about 685 bytes in the run.
const META_SNAPSHOT: u64 = 690;
/// Each entry of its `metadata-log`.
const META_LOG: u64 = 110;
/// `write.metadata.previous-versions-max`, its default.
const META_LOG_MAX: u64 = 100;
/// Each `add` in a Delta checkpoint: 199.9 bytes in the run.
const CHECKPOINT_ADD: u64 = 200;
/// A stream's commit file, `commitInfo` and one `add`: 849 bytes in the run.
const COMMIT_BYTES: u64 = 849;
/// Commits read after the checkpoint: half of `delta.checkpointInterval`.
const TAIL: u64 = 5;
/// The days `trips` holds, one partition each.
const DAYS: u64 = 365;

/// Entries that fit one manifest of the target size.
const fn per_manifest() -> u64 {
    (MANIFEST_TARGET - MANIFEST_HEAD) / ENTRY
}

/// Manifests `files` data files fill.
fn manifests(files: u64) -> u64 {
    files.div_ceil(per_manifest()).max(1)
}

/// The size of `metadata.json` holding `snapshots` snapshots.
fn metadata_bytes(snapshots: u64) -> u64 {
    META_BASE + META_SNAPSHOT * snapshots + META_LOG * snapshots.min(META_LOG_MAX)
}

/// What a planner fetches from storage to find one day's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Objects fetched.
    pub gets: u64,
    /// Bytes fetched.
    pub bytes: u64,
    /// Manifests opened (Iceberg), or checkpoint parts (Delta).
    pub opened: u64,
}

/// Iceberg: `metadata.json`, the manifest list, and the manifests whose
/// partition summaries may hold the day. `sorted`: each manifest holds a
/// run of days (as `rewrite_manifests` leaves them); otherwise each holds
/// files of every day.
pub fn iceberg_plan(files: u64, snapshots: u64, sorted: bool) -> Plan {
    let m = manifests(files);
    let opened = if sorted { m.div_ceil(DAYS) } else { m };
    let each = files.div_ceil(m) * ENTRY + MANIFEST_HEAD;
    Plan {
        gets: 2 + opened,
        bytes: metadata_bytes(snapshots) + m * LIST_ENTRY + opened * each,
        opened,
    }
}

/// Delta: `_last_checkpoint`, a listing of `_delta_log`, the checkpoint
/// read whole and the commits after it.
pub fn delta_plan(files: u64) -> Plan {
    Plan {
        gets: 3 + TAIL,
        bytes: files * CHECKPOINT_ADD + TAIL * COMMIT_BYTES,
        opened: 1,
    }
}

// Calendar arithmetic for the transforms.

/// Days from 1970-01-01 to the date (`y`, `m`, `d`), proleptic Gregorian.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Iceberg's `day` transform of a time given in seconds from the epoch.
pub fn day(seconds: i64) -> i64 {
    seconds.div_euclid(86_400)
}

/// Iceberg's `hour` transform.
pub fn hour(seconds: i64) -> i64 {
    seconds.div_euclid(3_600)
}

/// Iceberg's `month` transform: months from 1970-01.
pub fn month(y: i64, m: i64) -> i64 {
    (y - 1970) * 12 + m - 1
}

/// MurmurHash3, x86, 32 bits, seed 0: the hash of Iceberg's `bucket`.
#[allow(clippy::cast_possible_truncation)]
pub fn murmur3(data: &[u8]) -> u32 {
    const C1: u32 = 0xcc9e_2d51;
    const C2: u32 = 0x1b87_3593;
    let mut h: u32 = 0;
    let (chunks, tail) = data.as_chunks::<4>();
    for c in chunks {
        let mut k = u32::from_le_bytes(*c);
        k = k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        h ^= k;
        h = h.rotate_left(13).wrapping_mul(5).wrapping_add(0xe654_6b64);
    }
    let mut k: u32 = 0;
    for (i, b) in tail.iter().enumerate() {
        k |= u32::from(*b) << (8 * i);
    }
    if !tail.is_empty() {
        k = k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        h ^= k;
    }
    h ^= data.len() as u32;
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h
}

/// Iceberg's `bucket[n]` of an int or a long: the long's 8 bytes,
/// little-endian, hashed; the sign bit cleared; modulo `n`.
pub fn bucket(value: i64, n: u32) -> u32 {
    (murmur3(&value.to_le_bytes()) & 0x7fff_ffff) % n
}

// The numbers the questions ask for, computed.

/// Commits a stream with a one-minute trigger makes in a day.
const MINUTES_A_DAY: u64 = 1440;

/// Metadata objects an Iceberg append writes: a manifest, a manifest list
/// and a `metadata.json`.
const ICEBERG_OBJECTS: u64 = 3;

/// Metadata objects a day of minute appends writes, Iceberg and Delta's
/// Spark connector (a commit file and its `.crc` each, and a checkpoint
/// and an overwrite of `_last_checkpoint` every 10), and the Delta
/// objects left at the day's end (one `_last_checkpoint`).
fn objects_a_day() -> (u64, u64, u64) {
    let checkpoints = MINUTES_A_DAY / 10;
    let delta = 2 * MINUTES_A_DAY + 2 * checkpoints;
    let left = 2 * MINUTES_A_DAY + checkpoints + 1;
    (MINUTES_A_DAY * ICEBERG_OBJECTS, delta, left)
}

/// 00:30 on 9 December 2026 in Amsterdam (UTC+1), in seconds from the epoch.
fn check_in() -> i64 {
    days_from_civil(2026, 12, 9) * 86_400 + 30 * 60 - 3_600
}

#[allow(clippy::too_many_lines)]
fn designs() -> Lesson {
    let (iceberg_day, delta_day, delta_left) = objects_a_day();
    let mixed = iceberg_plan(1_000_000, 100, false);
    let day_value = day(check_in());
    Lesson::new(
        "lakehouse",
        "designs",
        "Delta against Iceberg: the same idea, two designs",
        25,
    )
    .summary("Read an Iceberg table from its catalogue pointer down to its data files, say which single request decides a commit in each design, count the objects and bytes each planner fetches, predict the partitions a filter keeps under hidden partitioning, and say what each design's expiry deletes.")
    .text(
        r#"
Every lesson of this course has been about one idea: a table is a set of Parquet files plus a list, kept beside them, of which files are the table, and a writer changes the table by publishing a new list all at once or not at all (*The transaction log*). Apache Iceberg is the same idea. Its specification says it in two sentences: the format "tracks individual data files in a table instead of directories", and "All changes to table state create a new metadata file and replace the old metadata with an atomic swap."

The two designs differ in two places, and most of what follows comes from them:

- **the shape of the list**: Delta keeps a numbered sequence of commits, replayed from a checkpoint; Iceberg keeps a tree, and every commit writes a new path from the changed leaves up to a new root;
- **where the swap happens**: Delta swaps in the table's own directory, by creating the next commit file only if it does not exist; Iceberg swaps in a **catalogue**, which moves a pointer to the new root only if it still points where the writer found it.

The versions. Delta as in the rest of the course: the protocol, source and documentation at tag `v4.4.1` of `delta-io/delta`. Iceberg as **Apache Iceberg 1.12.0**, released on 29 September 2026 and the newest release in December 2026: its table specification at the tag `apache-iceberg-1.12.0`, which says "Versions 1, 2 and 3 of the Iceberg spec are complete and adopted by the community" and that version 4 "is under active development and has not been formally adopted", and that release's documentation and source (the Spark connector for Spark 4.1). Format version 2 is what 1.12.0 creates by default (`format-version`, "Defaults to 2 since version 1.4.0"). What is a model of this lesson's own, or from memory, is called so.
"#,
    )
    .text(
        r#"
**The tree, from the top.** An Iceberg table is five levels, and a reader walks them in this order:

1. **The catalogue's pointer.** The catalogue maps the table's name to the location of its current metadata file. That location is the whole of the table's state the catalogue must keep.
2. **The table metadata file**, JSON (`<V>-<uuid>.metadata.json`): `format-version`, `table-uuid`, `location`, `last-sequence-number`, every `schemas` entry with its `current-schema-id`, every `partition-specs` entry with its `default-spec-id`, `sort-orders`, `properties`, `current-snapshot-id`, the named references in `refs`, a list of `snapshots`, a `snapshot-log` (when each became current) and a `metadata-log` (the files before this one). Each snapshot has a `snapshot-id`, its parent's, a `sequence-number`, `timestamp-ms`, a `summary` whose `operation` is `append`, `replace`, `overwrite` or `delete`, its `schema-id`, and one location: its `manifest-list`.
3. **The manifest list**, Avro: one entry per manifest of the snapshot, with the manifest's path and length, the partition spec it was written with, whether it lists data or delete files, counts of files and rows added, kept and deleted, and per partition field a summary (`contains_null`, `contains_nan`, `lower_bound`, `upper_bound`). The specification: these "are used to avoid reading manifests that are not required".
4. **Manifests**, Avro and immutable, each of one partition spec and of data files or of delete files: an entry per file with a `status` (existing, added, deleted), the snapshot and sequence numbers, and the file's `file_path`, `file_format`, `partition` values, `record_count`, `file_size_in_bytes`, and per column `value_counts`, `null_value_counts`, `nan_value_counts`, `lower_bounds` and `upper_bounds`, every map keyed by **field id**.
5. **Data files**, Parquet (or ORC or Avro), and delete files.

Delta keeps nearly the same facts in other places: the schema and partition columns in `metaData`, the version in the file name, and the file list with its statistics in `add` actions, in commits and checkpoints. The difference that matters most is level 3: Delta has nothing between "the table" and "every file", so a reader takes the whole list and filters it, where Iceberg's manifest list lets a reader leave whole manifests unread. A hand-built `metadata.json` for `trips` (made by this lesson's script to the specification's fields, not by Iceberg), cut at `…`:

```json
{"format-version":2,"table-uuid":"80ba29a7-…","location":"s3://lake-eu/warehouse/trips",
 "last-sequence-number":1002,"last-column-id":5,"current-schema-id":0,
 "schemas":[{"type":"struct","schema-id":0,"fields":[{"id":1,"name":"trip_id","required":true,"type":"long"},
   …,{"id":4,"name":"started_at","required":false,"type":"timestamptz"},…]}],
 "default-spec-id":0,"partition-specs":[{"spec-id":0,"fields":[
   {"name":"started_at_day","transform":"day","source-id":4,"field-id":1000}]}],
 "current-snapshot-id":2479231927045014830,
 "refs":{"main":{"snapshot-id":2479231927045014830,"type":"branch"}},
 "snapshots":[…,{"sequence-number":1002,"snapshot-id":2479231927045014830,
   "parent-snapshot-id":2829732068256320811,"timestamp-ms":1796688120000,
   "summary":{"operation":"append","added-data-files":"1",…},
   "manifest-list":"s3://lake-eu/warehouse/trips/metadata/snap-2479231927045014830-1-….avro","schema-id":0}],
 "snapshot-log":[…],"metadata-log":[…]}
```
"#,
    )
    .order(
        "levels",
        "A query on an Iceberg table of format version 2 is planned. Put what the planner reads in the order it reads it.",
        &[
            "The catalogue's pointer to the current metadata file",
            "The table metadata file, with its snapshots",
            "The manifest list of the current snapshot",
            "The manifests whose partition summaries may match",
            "The data files whose bounds may match",
        ],
        "Each level is found only through the one above it. The pointer names the metadata file; the metadata file names the current snapshot and its manifest list; the manifest list's partition summaries decide which manifests to open; the manifests' partition values and column bounds decide which data files to open.
\nThe tempting slip is to put the manifests before the manifest list, as in Delta, where the file list is the first thing read after the version is known. The list of manifests is what Delta lacks: the checkpoint is one level, read whole, with no summary in front of it. (Format version 1 could also list manifests in the snapshot itself, in a `manifests` field; from version 2 the `manifest-list` is required.)",
    )
    .hint("Each level is found through a path written in the level above it.")
    .text(
        r#"
**A commit, in Iceberg.** A writer reads the current metadata, writes its data files, then a new manifest for them, a new manifest list naming the new manifest and the old ones it keeps, and a new metadata file adding a snapshot that points to that list. Nothing it has written is part of the table yet. Then the swap, in the specification's words: writers commit "by swapping the table's metadata file pointer from the base version to the new version", and the catalogue does it only if the pointer still names the base. How each catalogue does it, in 1.12.0:

- **REST catalogue**: the client does not send a metadata file. It sends `POST /v1/{prefix}/namespaces/{namespace}/tables/{table}` with **requirements**, such as `assert-ref-snapshot-id` (the branch `main` still points at the snapshot I read) or `assert-table-uuid`, and **updates**, such as `add-snapshot` and `set-snapshot-ref`. The service answers `409` when "one or more requirements failed. The client may retry", and on success returns the new metadata and its `metadata-location`. A separate endpoint commits to several tables "in an atomic operation".
- **JDBC catalogue**: a row per table, swapped (after a SELECT that fails early if the pointer has already moved) by `UPDATE … SET metadata_location = ?, previous_metadata_location = ? WHERE catalog_name = ? AND table_namespace = ? AND table_name = ? AND metadata_location = ?`: one row changed is a commit, none is a conflict (the statement as written for the catalogue's original, V0, table schema).
- **Hive Metastore**: a lock on the table in the metastore (`engine.hive.lock-enabled`, on by default), then a check that the table's `metadata_location` is still the base, then `alter_table`.
- **AWS Glue**: Glue's optimistic locking: "each table has a version id", and the update succeeds "as long as the version ID on the server side remains unchanged".
- **Nessie**: "Any transaction on a Nessie enabled Iceberg table is a single commit in Nessie", on a branch of a repository of tables, like Git's.
- **Hadoop tables**, a directory and no service: write `<uuid>.metadata.json`, rename it to `v<V+1>.metadata.json`. The specification: "**deprecated** and will be removed in version 4 of this spec. The scheme is **unsafe** in object stores and local file systems."

**Delta, in the same terms.** The data files, then one new file, `_delta_log/<version>.json`, created only if absent: the conditional create of *The transaction log*. The swap happens in the table's directory, and needs a store that can create-if-absent: ADLS's conditional create, or S3's conditional `PutObject` since August 2024, which Databricks Runtime 14.3 LTS and above use; open-source Delta 4.4.1 on S3 still goes through `S3DynamoDBLogStore`, a DynamoDB table, for writers on more than one cluster. So an Iceberg table cannot be committed to safely on an object store without a catalogue, and a Delta table can, given such a store.
"#,
    )
    .figure(
        fig("ice-commit"),
        "Writers A and B both read version 7 of `trips` and append. Pick how the table commits; **Next request** sends the next request, A's before B's. Each row is one request to storage or to the catalogue, with its answer. Press the request you think decides which writer wins; the readout says whether it does. **B's change overlaps A's** makes B a delete of a file A has already rewritten. The Delta row stands for a conditional PUT on S3 as Databricks Runtime 14.3 LTS and above make it; open-source Delta's `S3DynamoDBLogStore` makes the same create-if-absent in DynamoDB.",
    )
    .goal(
        "decide",
        "For each of the three ways to commit, press the one request that decides the winner.",
        fig("ice-commit"),
        "delta=1&jdbc=1&rest=1",
        "Delta: A's `PUT` of `00000000000000000008.json` with `If-None-Match: *`. JDBC: A's `UPDATE … WHERE metadata_location = '…00007-….metadata.json'`, which changes one row. REST: A's `POST` whose requirement `assert-ref-snapshot-id` still holds. In each, the request that **arrives first** with the old version as its condition wins, and every request before it, data files, manifests, manifest lists, even a whole new metadata file, is invisible until then.
\nThe tempting wrong press is the first data file or B's failed request. The data files decide nothing: both are written and both stay, as orphans if their writer never commits. B's `412`, `0 rows` or `409` only reports a decision already made. After it, B re-reads, checks A's change against its own and tries again on top of version 8. Iceberg's B reuses its data files and manifest and writes a new manifest list: the specification: \"To change a sequence number for a retry, only the manifest list must be rewritten\".",
    )
    .hint("Find the first request whose answer depends on what the other writer did.")
    .number(
        "objects",
        "A stream appends to `trips` once a minute, one data file a commit, through a JDBC catalogue. Not counting the data files, how many objects does it write to storage in a day? (Leave out the occasional merge of manifests.)",
        iceberg_day as f64,
        "objects",
        &format!("{}. Each commit writes a manifest for the new file, a manifest list and a metadata file: 3 objects, and 1 440 commits. Plus one row updated in the database each time, which is not in storage.
\nDelta's Spark connector writes {} objects for the same day: 1 440 commit files, 1 440 `.crc` checksum files beside them, and with `delta.checkpointInterval` at 10, 144 checkpoints and 144 overwrites of the one `_last_checkpoint`, so {} objects remain. The two designs write the same order of objects; Iceberg's three are all needed to commit, where two of Delta's four kinds are helpers for readers. Through a REST catalogue the Iceberg count is the same, but the service writes the metadata file, not the client. The tempting 1 440 counts commits. And all of Iceberg's stay until something deletes them: 1.12.0 keeps old metadata files unless `write.metadata.delete-after-commit.enabled` (off by default) lets it delete all but the last `write.metadata.previous-versions-max`, 100; manifest lists go when `expire_snapshots` removes their snapshots.", grouped(u128::from(iceberg_day)), grouped(u128::from(delta_day)), grouped(u128::from(delta_left))),
    )
    .hint("Name the three metadata files one Iceberg append writes, then multiply.")
    .text(
        r#"
**When the swap fails.** Both designs are optimistic (*Optimistic concurrency and conflicts*). The Iceberg specification puts the rule in one sentence: a writer retries by "re-applying metadata changes", and "a change that rewrites files can be applied to a new table snapshot if all of the rewritten files are still in the table". Appends have no requirements; replace and delete operations need their files still present, though "Delete operations based on expressions can always be applied (e.g., where timestamp < X)"; a schema or partition-spec change needs the schema unchanged. Above that floor, "Writers can select what to validate and can make different isolation guarantees", and in Spark they choose by the table properties `write.delete.isolation-level`, `write.update.isolation-level` and `write.merge.isolation-level`, each `serializable` by default or `snapshot`. In the 1.12.0 Spark connector:

- a copy-on-write `DELETE`, `UPDATE` or `MERGE` validates from the snapshot it scanned, with its own filter as the conflict filter: under `serializable`, no new data files that match the filter and no new deletes; under `snapshot`, no new deletes only;
- a merge-on-read one checks that the data files it deletes from are still there and that no conflicting delete files were added, and under `serializable` also that no matching data files were added.

"Matching" is decided against each new file's **partition values and column bounds**: a finer test than open-source Delta's, which decides by partition and file. The retries: `commit.retry.num-retries`, 4 by default, waiting from 100 ms (`commit.retry.min-wait-ms`) and doubling to at most 60 s, for at most 30 minutes in all; Delta's `maxCommitAttempts` is 10 000 000. A writer that gives up leaves its data files and manifests behind as orphans, for `remove_orphan_files`.
"#,
    )
    .multi(
        "conflicts",
        "Two Spark jobs on Iceberg 1.12.0 read the same snapshot of `trips`, partitioned by `day(started_at)`, and commit at once; A's commit lands first. In which cases does B's commit succeed after its retry?",
        &[
            "B appends check-ins of 8 December; A also appended check-ins of 8 December.",
            "B deletes one card's rows of 8 December by copy-on-write; A had compacted the files of 8 December.",
            "B deletes rows of 7 December by merge-on-read at isolation level `snapshot`; A appended check-ins of 8 December.",
            "B runs a copy-on-write `UPDATE trips SET fare_cents = 0 WHERE started_at < '2026-12-09'` at isolation level `serializable`; A appended check-ins of 8 December.",
        ],
        &[0, 2],
        "The first and the third. Appends have no requirements, so B's append is re-applied on top of A's. The merge-on-read delete of 7 December needs its data files still present and no new conflicting deletes; A only added files, of another day, so it passes (and would pass under `serializable` too, since A's new files cannot match B's filter on 7 December).
\nThe second fails because the files B rewrote are gone: A replaced them with a compacted file, and a rewrite \"can be applied to a new table snapshot if all of the rewritten files are still in the table\". The fourth is the tempting one: the rows B rewrites were all there before A's, but a copy-on-write `UPDATE` under `serializable` validates that no new data file **matches its filter**, and A's file of 8 December lies below `2026-12-09`: rows B's update should have changed arrived after it read. At isolation level `snapshot` it would succeed. (A `DELETE` with the same filter would succeed even under `serializable`: on whole days Spark runs it as a delete by expression, which needs no file read and no validation.)",
    )
    .hint("For each, ask: are the files B rewrites still there, and does anything A added match B's filter?")
    .text(
        r#"
**Planning a query.** To find one day of `trips`, Delta's minimal reader, as the protocol describes it, reads `_last_checkpoint`, lists `_delta_log`, reads the checkpoint and the commits after it, and filters every `add` by its partition value and statistics. Iceberg's reads `metadata.json`, the manifest list, only the manifests whose partition summary may hold the day, and in them only the entries that match. The specification's goal for the design is "O(1) remote calls to plan the files for a scan and not O(n)".

How many bytes each costs depends on how the metadata is encoded, so this lesson measured it, for 20 000 files of `trips` with statistics on its five columns:

```
delta: 20000 adds as JSON lines 14213475 B (710.7 B an add)
delta: checkpoint (pyarrow, snappy) 3997160 B (199.9 B an add)
delta: one stream commit (commitInfo + 1 add) 849 B
iceberg: 20000 manifest entries, Avro binary 7093976 B (354.7 B an entry)
iceberg: deflated in 111 blocks 2773134 B (138.7 B an entry), header 3821 B
iceberg: 1000 manifest-list entries, Avro binary 133883 B, deflated 46180 B (46.2 B an entry)
iceberg: metadata.json with 100 snapshots: 83293 B
iceberg: metadata.json with 10000 snapshots: 6864751 B
```

The Delta lines are real files: commits and a checkpoint written with pyarrow 26.0.1, as the log lesson wrote them. They carry each `add`'s statistics once, as a JSON string; a checkpoint written by Delta's Spark connector also carries them parsed, in `stats_parsed`, by default, so it is likely larger than 200 B an `add`. The Iceberg manifest lines are **a model**: no Avro library was at hand, so the script encoded each entry by Avro's binary rules (variable-length zig-zag integers, length-prefixed strings and bytes, each `map<int, …>` as an array of key-value records, as Iceberg stores them) and compressed blocks of about 64 000 bytes with deflate at level 9, what 1.12.0's `write.manifest.compression-codec` (default `gzip`) gives in Avro. The block size is the model's choice, close to Avro's default. The `metadata.json` files are real JSON with the specification's fields, written compactly. A Delta checkpoint and an Iceberg manifest come out within a factor of 1.5 per file; the shapes, not the encodings, make the difference.
"#,
    )
    .figure(
        fig("ice-tree"),
        "`trips` partitioned by day over 365 days, and a query for one day. Left, Iceberg: the pointer, `metadata.json`, the manifest list and the manifests, the ones fetched marked; right, Delta: `_last_checkpoint`, the listing, the checkpoint and 5 commits after it. Slide the files in the table and the snapshots `metadata.json` keeps; pick whether each manifest holds a run of days (as `rewrite_manifests` sorts them) or files of every day. The sizes are the model's, fitted to the run above: 139 B a manifest entry, manifests filled to the 8 MiB `commit.manifest.target-size-bytes`, 46 B a manifest-list entry, about 690 B a snapshot, 200 B an `add` in the checkpoint, read whole.",
    )
    .goal(
        "tenth",
        "Set the table so that Iceberg's planner fetches at most a tenth of the bytes Delta's does.",
        fig("ice-tree"),
        "tenth=iceberg",
        "A large table with sorted manifests: 1 000 000 files make 17 manifests, and in the model the day sits in one of them (at a boundary, two), so Iceberg fetches about 8 MiB where Delta's checkpoint is 191 MiB. Iceberg's bytes grow with the size of one manifest; Delta's with the number of files in the table.
\nNow turn it round. Make the manifests mixed: every manifest may hold the day, so Iceberg opens all 17 and fetches about 133 MiB, the same order as Delta. And keep 10 000 snapshots on a table of 1 000 files: `metadata.json` alone is 6.6 MiB, while Delta's checkpoint is 195 KiB, and Delta fetches less than a thirtieth of Iceberg's bytes. History that Iceberg keeps sits in the one file every reader must read first, which is why snapshots are expired after 5 days by default (`history.expire.max-snapshot-age-ms`).",
    )
    .hint("Make the table as large as the slider allows, and keep each manifest to a run of days.")
    .number(
        "gets",
        "`trips` has 1 000 000 data files over 365 days, in manifests of 8 MiB that hold about 60 000 entries each, and every manifest holds files of every day. Not counting the catalogue, how many objects does Iceberg's planner fetch from storage to find one day's files?",
        mixed.gets as f64,
        "objects",
        &format!("{}. The metadata file, the manifest list, and every manifest: 1 000 000 / 60 000 = 16.7, so 17 manifests, and none can be skipped, because each one's partition summary spans the whole year. About {} in all.
\nAfter `rewrite_manifests`, documented as \"Rewrite manifests for a table to optimize scan planning.\", and sorts their entries by partition, the same query fetches 3 objects. Delta's minimal reader, as the protocol describes it, fetches 8 either way (`_last_checkpoint`, a listing, the checkpoint, 5 commits) but reads 1 000 000 `add`s every time; Spark also reads the `.crc` (*The transaction log*). The tempting 3 assumes pruning; pruning needs the manifests to be sorted the way the queries filter.", mixed.gets, bytes(mixed.bytes as f64)),
    )
    .hint("Two objects above the manifests, then how many manifests, and how many can the summaries rule out?")
    .text(
        &r#"
**Hidden partitioning.** A Delta table partitioned by `dt` has a column `dt` that the writer fills and the reader filters on: a query that filters only `started_at` knows nothing about `dt` and prunes nothing. Iceberg partitions by a **transform** of a column, and the table knows it:

```sql
CREATE TABLE rides.trips (trip_id BIGINT, card_id STRING, station STRING,
                          started_at TIMESTAMP, fare_cents INT)
USING iceberg PARTITIONED BY (day(started_at));
```

The transforms of the specification are `identity`, `bucket[N]`, `truncate[W]`, `year`, `month`, `day`, `hour` and `void`. `day` gives days from 1970-01-01 and `hour` hours from 1970-01-01 00:00, both in UTC for a `timestamptz`; `bucket[N]` hashes with 32-bit MurmurHash3 (x86, seed 0) and takes `(hash & Integer.MAX_VALUE) % N`; `truncate[10]` of -1 is -10. The writer computes `started_at_day` for each row, and a planner turns a predicate on `started_at` into one on the partition by **inclusive projection**: the specification's example turns `ts > X` into `ts_day >= day(X)`. No query names the partition, and none can get it wrong.

The specification's test values hold in this lesson's code: `bucket` hashes the long 34 to {hash34}, so `bucket[16]` puts it in bucket {bucket34}, and the string `iceberg` to {hashiceberg}.

**The spec can change.** `ALTER TABLE rides.trips REPLACE PARTITION FIELD started_at_day WITH hour(started_at)` adds a partition spec with a new `spec-id`: new files are written by the hour, old files stay in manifests of the old spec, and a planner projects the filter through each manifest's own spec. The documentation: "Adding a partition field is a metadata operation and does not change any of the existing table data", with a warning that dynamic partition overwrites change meaning. Delta's partition columns cannot change without rewriting the table (the lesson on schema evolution). Delta's nearest equivalents are **generated columns**, `dt DATE GENERATED ALWAYS AS (CAST(started_at AS DATE))`, for which, the `v4.4.1` documentation says, Delta "automatically generates a partition filter" from a filter on `started_at`, and **liquid clustering**, whose keys can change without a rewrite (*Compaction, clustering and data skipping*).
"#
        .replace("{hash34}", &murmur3(&34_i64.to_le_bytes()).to_string())
        .replace("{bucket34}", &bucket(34, 16).to_string())
        .replace("{hashiceberg}", &murmur3(b"iceberg").to_string()),
    )
    .figure(
        fig("ice-hidden"),
        "One month of `trips`, 31 daily partitions, declared three ways: a Delta table whose job writes `dt`; a Delta table with `dt` generated as `CAST(started_at AS DATE)`; an Iceberg table partitioned by `day(started_at)`. Pick a filter and the day it names; a cell is a partition the planner keeps by partition values alone (file statistics may skip more afterwards). Each range is half-open, `>=` its start and `<` its end, as people write it. The session time zone is UTC; Amsterdam is UTC+1 in December.",
    )
    .goal(
        "spread",
        "Find a filter that keeps all 31 partitions of one table and a single partition of another.",
        fig("ice-hidden"),
        "spread=1",
        "The range on `started_at` in UTC. The table whose job writes `dt` keeps 31: nothing ties `dt` to `started_at` for its planner. The generated column keeps 2: Delta turns `started_at < '2026-12-09'` into `dt <= DATE '2026-12-09'`, because a cast to a date cannot tell where in the day the bound falls; `day(started_at)` keeps 1.
\nThe other two show the rest. The filter on `dt` works on both Delta tables and is refused by Iceberg's, which has no column `dt`: the partition value is hidden, and that is the point. And the Amsterdam day, 23:00 UTC to 23:00 UTC, keeps 2 days under both derived partitionings, because the partitions are UTC days; the explicit table keeps 31 again.",
    )
    .hint("Try each filter in turn and compare the three rows.")
    .number(
        "dayvalue",
        "A check-in at 00:30 on 9 December 2026, Amsterdam time (UTC+1 in winter), is written to the Iceberg `trips`, whose `started_at` is a `timestamptz` partitioned by `day(started_at)`. The `day` transform's value is stored as a count of days from 1970-01-01. What is it?",
        day_value as f64,
        "days",
        &format!("{}, which is 8 December. In UTC the check-in is at 23:30 on 8 December, and 2026-12-08 is {} days after 1970-01-01. Its `hour` value is {} and its `month` value {} (months from January 1970, which is 0).
\nThe tempting {} is 9 December, the local date. A `timestamptz` is stored in UTC and the transforms work on that, so a night stream from Amsterdam lands an hour of each local day in the previous UTC partition: a filter on the local day touches two partitions.", day_value, day_value, hour(check_in()), month(2026, 12), day_value + 1),
    )
    .hint("Convert to UTC first. 1 January 2026 is day 20 454.")
    .text(
        r#"
**Columns by id.** The lesson on schema evolution left this one point here: Iceberg read data files by field id from its first version. The specification: "Columns in Iceberg data files are selected by field id", a rename changes the name and keeps the id, and a Parquet writer must store the ids as `field_id` in its schema. Its promotions are `int` to `long`, `float` to `double` and widening a decimal's precision, and from format version 3 `date` to `timestamp`. Delta reaches the same with column mapping in `id` mode, where readers "must resolve columns by using the `field_id` in the parquet metadata" from `delta.columnMapping.id`.

**Row-level changes.** *Updates and deletes: rewrite the file or mark the row* ended with a promise: Iceberg has the same two choices. Strictly, Iceberg's two choices are Delta's: **copy-on-write** or **merge-on-read**, chosen per operation by `write.delete.mode`, `write.update.mode` and `write.merge.mode` (copy-on-write by default). What Iceberg has under other names are the **forms** a merge-on-read delete takes:

- **position delete files** (format version 2): rows of (`file_path`, `pos`), sorted, that apply to data files of the same partition with a sequence number no higher than theirs. Version 3 deprecates them: "Position delete files must not be added to v3 tables";
- **equality delete files** (version 2): rows of column values, such as `card_id = 'c041729'`, that delete every row matching them in data files with a **strictly lower** sequence number, so a writer can delete without reading;
- **deletion vectors** (version 3): a bitmap of positions for one data file, stored as a `deletion-vector-v1` blob in a Puffin file, at most one per data file per snapshot, merged by the writer with any earlier one.

The deletion vector is Delta's own. The Puffin specification: the blob is the length, the magic `D1 D3 39 64`, a portable 64-bit Roaring bitmap and a CRC-32, "Big endian values were chosen for compatibility with existing deletion vectors in Delta tables". This lesson's script wrote a Delta deletion vector file for six rows exactly as the deletes lesson did, and read the same bytes, from offset 1, by the Puffin rules:

```
Delta DV file: 53 bytes, sizeInBytes 44, offset 1
read as a Puffin deletion-vector-v1 blob of 52 bytes:
  length 44, magic D1 D3 39 64, CRC matches
  1 bitmap, key 0, positions [3, 4, 7, 11, 18, 29]
```

`D1 D3 39 64` read little-endian is 1681511377, Delta's magic number. A version 3 Iceberg table and a Delta table can point at the same bitmap bytes.
"#,
    )
    .choice(
        "puffin",
        "Spark with Iceberg 1.12.0 deletes one card's rows from `trips`, a table of format version 3 with `write.delete.mode` set to `merge-on-read`. What does it write for each data file it deletes rows from?",
        &[
            "A position delete file of (`file_path`, `pos`) rows",
            "A deletion vector, a blob in a Puffin file, merged with any vector the file already had",
            "An equality delete file naming the card",
            "A copy of the data file without those rows",
        ],
        1,
        "A deletion vector. In version 3 position deletes are replaced by vectors (\"Position delete files must not be added to v3 tables\"), and there is at most one vector per data file in a snapshot, so a second delete merges the old positions into a new vector. The manifest entry of the vector names its data file in `referenced_data_file` and where the blob lies in the Puffin file in `content_offset` and `content_size_in_bytes`.
\nPosition delete files are the answer for version 2, the tempting one if you learnt Iceberg before 2025. Spark's merge-on-read deletes by position, having read the rows it deletes; equality deletes are for a writer that cannot afford that read. And the copy is copy-on-write, the default this table switched off.",
    )
    .hint("What did format version 3 add, and what did it forbid?")
    .text(
        r#"
**History.** Both keep old versions readable until something deletes them, by different rules.

- **Iceberg**: every snapshot stays in `metadata.json` until `expire_snapshots` removes it; the procedure's defaults are `older_than` 5 days ago and `retain_last` 1, matching `history.expire.max-snapshot-age-ms` and `history.expire.min-snapshots-to-keep`. It deletes the expired snapshots' manifest lists, the manifests no remaining snapshot uses, and "data files which are uniquely required by those old snapshots". Named references keep their snapshots: `ALTER TABLE rides.trips CREATE TAG month_end AS OF VERSION 7 RETAIN 365 DAYS`, then `SELECT … VERSION AS OF 'month_end'`, while `TIMESTAMP AS OF` and `VERSION AS OF <snapshot-id>` reach any snapshot still there. **Branches** are references that take commits of their own, for writing, auditing and publishing.
- **Delta**: time travel is refused to a version older than `delta.deletedFileRetentionDuration` (7 days by default), the data-file retention (*Snapshots and time travel*), and `VACUUM` deletes the files removed more than that long ago; the commits themselves go after `delta.logRetentionDuration` (30 days), which may not be shorter. The Delta protocol at `v4.4.1` has no named references: no tags, no branches.

The difference is the unit. Iceberg expires **snapshots** and then deletes what no kept snapshot needs; Delta deletes **files** by the time they were removed. And files that no commit ever named, from a failed writer, are deleted by `remove_orphan_files` (older than 3 days by default) in Iceberg and by `VACUUM` in Delta. Compaction has its Iceberg names too: `rewrite_data_files` (bin-pack or sort, to 512 MiB files by default) and `rewrite_manifests`.
"#,
    )
    .figure(
        fig("ice-expire"),
        "December of `trips`: ten commits, every third day from the 1st, each a snapshot; rows are data files, filled where a snapshot holds the file. On the 13th a compaction replaces f1 to f4 with c1; on the 22nd a copy-on-write delete replaces f5 with f5b. Today is the 30th. Pick Iceberg's `expire_snapshots` (keeping at least the newest snapshot) or Delta's `VACUUM`, slide the retention, tag the snapshot of 1 December (Iceberg only), and **Run it**.",
    )
    .goal(
        "expire",
        "Run an expiry that still lets you read the table as it was on 1 December and deletes at least three data files.",
        fig("ice-expire"),
        "oldest=1&deleted_min=3",
        "Only Iceberg with the tag, and a retention of at most 19 days. The tagged snapshot keeps f1; the snapshots before the retention expire and take what only they held: at 5 days, f2, f3, f4 and f5. At 20 days the snapshot of 10 December survives, holding f2 to f4, and nothing is deleted.
\nDelta has no way to keep one old version: to read 1 December, the retention must reach back to that version, 29 days, and then every file removed since is kept too. Nothing is deleted. The same retention without a tag makes the two designs nearly equal; the difference shows at the edges: with 9 days, Iceberg deletes f5 because no kept snapshot holds it, while Delta keeps it, because it was removed only 8 days ago.",
    )
    .hint("Which design can keep one old snapshot without keeping everything since?")
    .text(
        r#"
**The family, and the bridges.** **Apache Hudi** is the third of the family. Its documentation (1.2.1) says it "pioneered the concept of 'transactional data lakes'" and calls it an "open table format purpose-built for high performance writes on incremental data pipelines": upserts and deletes keyed by record, as **Copy On Write** or **Merge On Read** tables, recorded on a **timeline** of instants in the table's directory.

The bridges write one design's metadata for the other's files:

- **UniForm**, in Delta: `'delta.enableIcebergCompatV2' = 'true'` and `'delta.universalFormat.enabledFormats' = 'iceberg'` make every Delta commit also produce Iceberg metadata, generated "asynchronously" after the commit and possibly covering several commits, in `<table-path>/metadata/v<version-number>-uuid.metadata.json`. The `v4.4.1` documentation lists the limits: column mapping required, no deletion vectors, Iceberg readers only ("If any external writer … may destroy your Delta table"), and a Hive Metastore as the catalogue. The source has an `IcebergCompatV3`, which the documentation does not describe: it writes Iceberg format version 3, requires column mapping and row tracking, and its checks do not forbid deletion vectors (inferred from the source: V1 and V2 list them as incompatible, V3 does not).
- **Apache XTable** (incubating, formerly OneTable) "reads the existing metadata of your table and writes out metadata for one or more other table formats": Delta, Iceberg and Hudi in any direction.
- **Iceberg's format version 3** came towards Delta: deletion vectors in the same bytes, row lineage (`_row_id`, `_last_updated_sequence_number`) where Delta has row tracking, a `variant` type where Delta has `variantType`, and default values.

**The catalogue is where it converges.** The REST catalogue specification makes the catalogue a service any engine can speak to, with commits by requirements, multi-table commits, server-side scan planning and the vending of storage credentials. Unity Catalog serves Iceberg's REST protocol at `/api/2.1/unity-catalog/iceberg-rest` (Databricks' documentation, December 2026), for its managed Iceberg tables to read and write, and for Delta tables with Iceberg reads enabled to read. And the Delta protocol at `v4.4.1` has a table feature `catalogManaged`, in which "the catalog that manages the table becomes the source of truth for whether a given commit attempt succeeded": the Iceberg design, adopted.

So, honestly: the data files are Parquet either way, and the deletion vectors can be the same bytes. Which design suits a table depends on the engines that must read and write it, and on what you measured: what planning fetches, what a commit writes, what expiry keeps. Where tables are really tied to a vendor is the **catalogue**: whoever holds the pointer decides who may commit.
"#,
    )
    .text(
        "**What you can do now**

- Read an Iceberg table from its catalogue pointer to its data files, and say what each level holds and where Delta keeps the same facts.
- Say which single request decides a commit in Delta and under the Iceberg catalogues, and what the loser does next.
- Predict which concurrent Iceberg commits survive their retry, under `serializable` and `snapshot`.
- Count the objects and bytes each planner fetches, and the objects each commit writes, for a table you describe.
- Compute the partition a value falls in under Iceberg's transforms, and predict the partitions a filter keeps under explicit, generated and hidden partitioning.
- Say what `expire_snapshots`, tags and `VACUUM` delete and keep, and where UniForm, XTable, the REST catalogue and Unity Catalog fit.

Next: the lab, a real table's log read and replayed at a terminal.",
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// Whether `have` is at least the number `want` names.
#[allow(clippy::cast_precision_loss)]
fn at_least(want: &str, have: usize) -> bool {
    want.parse::<f64>().is_ok_and(|w| have as f64 >= w - 1e-9)
}

/// A count with its noun, its thousands grouped: "36 500 files".
fn many(n: u64, one: &str, more: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { more }
    )
}

/// The index in `stops` nearest to `want`.
fn nearest(stops: &[u64], want: i64) -> usize {
    let want = u64::try_from(want).unwrap_or(0);
    (0..stops.len())
        .min_by_key(|&i| stops[i].abs_diff(want))
        .unwrap_or(0)
}

// The tree against the log.

/// The table sizes he can pick.
const FILE_STOPS: [u64; 6] = [1_000, 3_650, 36_500, 365_000, 1_000_000, 3_650_000];
/// The snapshots `metadata.json` may keep.
const SNAPSHOT_STOPS: [u64; 5] = [1, 10, 100, 1_000, 10_000];
/// The manifest layouts.
const LAYOUTS: [&str; 2] = ["each holds a run of days", "each holds every day"];

/// An Iceberg table's tree beside a Delta log, and what each planner
/// fetches for one day.
#[derive(Clone, Debug)]
pub struct Tree {
    files: usize,
    snapshots: usize,
    mixed: bool,
}

impl Tree {
    /// `files` (default 36 500), `snapshots` (default 100), `layout`
    /// (`sorted` or `mixed`).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            files: nearest(&FILE_STOPS, spec.whole("files", 36_500)),
            snapshots: nearest(&SNAPSHOT_STOPS, spec.whole("snapshots", 100)),
            mixed: spec.text("layout", "sorted") == "mixed",
        }
    }

    fn sizes(&self) -> (u64, u64) {
        (FILE_STOPS[self.files], SNAPSHOT_STOPS[self.snapshots])
    }

    fn plans(&self) -> (Plan, Plan) {
        let (f, s) = self.sizes();
        (iceberg_plan(f, s, !self.mixed), delta_plan(f))
    }
}

impl Figure for Tree {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (f, s) = self.sizes();
        let (ice, delta) = self.plans();
        let m = manifests(f);
        let day_files = f.div_ceil(DAYS);
        svg.text((100.0, 13.0), "lf-small lf-bold lf-mid", "Iceberg");
        svg.text((300.0, 13.0), "lf-small lf-bold lf-mid", "Delta");
        svg.line((200.0, 4.0), (200.0, 232.0), "lf-rule");
        // Iceberg's levels.
        let boxes = [
            (24.0, "catalogue: the pointer".to_owned(), "lf-c1"),
            (
                64.0,
                format!("metadata.json, {}", bytes(metadata_bytes(s) as f64)),
                "lf-c1",
            ),
            (
                104.0,
                format!("manifest list, {}", many(m, "entry", "entries")),
                "lf-c1",
            ),
        ];
        for (k, (y, label, class)) in boxes.iter().enumerate() {
            svg.rect((10.0, *y, 180.0, 24.0), 4.0, class);
            svg.text((100.0, y + 16.0), "lf-small lf-mid", label);
            if k > 0 {
                svg.arrow((100.0, y - 16.0), (100.0, *y), "lf-line");
            }
        }
        svg.arrow((100.0, 128.0), (100.0, 146.0), "lf-line");
        // The manifests, the fetched ones filled.
        let shown = m.min(30);
        let lit = |i: u64| -> bool {
            if self.mixed {
                true
            } else {
                // The day's run of manifests: the middle of the list.
                let first = (m - ice.opened) / 2;
                i >= first && i < first + ice.opened
            }
        };
        for i in 0..shown {
            let x = 10.0 + 12.0 * (i % 15) as f64;
            let y = 148.0 + 14.0 * (i / 15) as f64;
            let class = if lit(i) { "lf-fill-accent" } else { "lf-box" };
            svg.rect((x, y, 10.0, 11.0), 2.0, class);
        }
        let more = if m > shown {
            format!("{shown} of {} manifests shown", grouped(u128::from(m)))
        } else {
            many(m, "manifest", "manifests")
        };
        svg.text((10.0, 190.0), "lf-tiny lf-muted", &more);
        svg.text(
            (10.0, 206.0),
            "lf-small",
            &format!("{} opened", many(ice.opened, "manifest", "manifests")),
        );
        svg.text(
            (10.0, 224.0),
            "lf-small lf-muted",
            &format!(
                "data files kept: {} of {}",
                grouped(u128::from(day_files)),
                grouped(u128::from(f))
            ),
        );
        // Delta's log.
        let dboxes = [
            (24.0, "_last_checkpoint".to_owned()),
            (64.0, "LIST _delta_log".to_owned()),
            (
                104.0,
                format!("checkpoint, {}", bytes((f * CHECKPOINT_ADD) as f64)),
            ),
        ];
        for (k, (y, label)) in dboxes.iter().enumerate() {
            svg.rect((210.0, *y, 180.0, 24.0), 4.0, "lf-c2");
            svg.text((300.0, y + 16.0), "lf-small lf-mid", label);
            if k > 0 {
                svg.arrow((300.0, y - 16.0), (300.0, *y), "lf-line");
            }
        }
        svg.arrow((300.0, 128.0), (300.0, 146.0), "lf-line");
        for i in 0..TAIL {
            svg.rect(
                (210.0 + 20.0 * i as f64, 148.0, 16.0, 11.0),
                2.0,
                "lf-fill-accent",
            );
        }
        svg.text(
            (210.0, 176.0),
            "lf-tiny lf-muted",
            &format!(
                "{} commits after it, {} each",
                TAIL,
                grouped(u128::from(COMMIT_BYTES))
            ),
        );
        svg.text(
            (210.0, 206.0),
            "lf-small",
            &format!("every add read: {}", grouped(u128::from(f))),
        );
        svg.text(
            (210.0, 224.0),
            "lf-small lf-muted",
            &format!(
                "data files kept: {} of {}",
                grouped(u128::from(day_files)),
                grouped(u128::from(f))
            ),
        );
        // The bytes, as bars on one scale.
        let most = ice.bytes.max(delta.bytes) as f64;
        svg.line((8.0, 240.0), (392.0, 240.0), "lf-rule");
        for (k, (name, plan, class)) in [
            ("Iceberg", ice, "lf-fill-accent"),
            ("Delta", delta, "lf-c2"),
        ]
        .iter()
        .enumerate()
        {
            let y = 252.0 + 40.0 * k as f64;
            let w = (300.0 * plan.bytes as f64 / most).max(2.0);
            svg.text(
                (8.0, y + 10.0),
                "lf-small",
                &format!(
                    "{name}: {} in {}",
                    bytes(plan.bytes as f64),
                    many(plan.gets, "object", "objects")
                ),
            );
            svg.rect((8.0, y + 16.0, w, 10.0), 2.0, class);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (f, s) = self.sizes();
        vec![
            slider(
                "files",
                "Data files in the table",
                (0.0, 5.0, 1.0),
                self.files as f64,
                grouped(u128::from(f)),
            ),
            slider(
                "snapshots",
                "Snapshots metadata.json keeps",
                (0.0, 4.0, 1.0),
                self.snapshots as f64,
                grouped(u128::from(s)),
            ),
            pick("layout", "Manifests", &LAYOUTS, usize::from(self.mixed)),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("files") {
            self.files = stop(v, 0, 5) as usize;
        }
        if let Some(v) = action.set("snapshots") {
            self.snapshots = stop(v, 0, 4) as usize;
        }
        if let Some(i) = action.picked("layout") {
            self.mixed = i == 1;
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn readout(&self) -> String {
        let (f, s) = self.sizes();
        let (ice, delta) = self.plans();
        format!(
            "With {} and {} kept, Iceberg's planner fetches {} ({}) and Delta's {} ({}) to find the {} of one day.",
            many(f, "data file", "data files"),
            many(s, "snapshot", "snapshots"),
            many(ice.gets, "object", "objects"),
            bytes(ice.bytes as f64),
            many(delta.gets, "object", "objects"),
            bytes(delta.bytes as f64),
            many(f.div_ceil(DAYS), "file", "files"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (ice, delta) = self.plans();
        all_wanted(goal, |key, value| match (key, value) {
            ("tenth", "iceberg") => ice.bytes * 10 <= delta.bytes,
            ("tenth", "delta") => delta.bytes * 10 <= ice.bytes,
            _ => false,
        })
    }
}

// Two writers, one swap.

/// The ways to commit.
const DESIGNS: [&str; 3] = [
    "Delta, conditional PUT",
    "Iceberg, JDBC catalogue",
    "Iceberg, REST catalogue",
];
/// Goal keys, one per design.
const DESIGN_KEYS: [&str; 3] = ["delta", "jdbc", "rest"];

/// One request in the race.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Request {
    /// 'A' or 'B'.
    who: char,
    what: &'static str,
    answer: &'static str,
    decides: bool,
}

const fn req(who: char, what: &'static str, answer: &'static str) -> Request {
    Request {
        who,
        what,
        answer,
        decides: false,
    }
}

/// The requests of a race under `design`, A's first; `overlap` makes B a
/// delete of a file A rewrote.
fn race(design: usize, overlap: bool) -> Vec<Request> {
    let mut rows = vec![
        req('A', "PUT a data file", "200: written, not yet in the table"),
        req('B', "PUT a data file", "200: written, not yet in the table"),
    ];
    match design {
        0 => {
            rows.push(Request {
                decides: true,
                ..req(
                    'A',
                    "PUT _delta_log/…0008.json, If-None-Match: *",
                    "200: created, A's commit is version 8",
                )
            });
            rows.push(req(
                'B',
                "PUT _delta_log/…0008.json, If-None-Match: *",
                "412 Precondition Failed: it exists",
            ));
            rows.push(req(
                'B',
                "GET _delta_log/…0008.json",
                "B checks A's actions against its own",
            ));
            if overlap {
                rows.push(req(
                    'B',
                    "gives up: A removed a file B read",
                    "B's data file is left for VACUUM",
                ));
            } else {
                rows.push(req(
                    'B',
                    "PUT _delta_log/…0009.json, If-None-Match: *",
                    "200: created, B's commit is version 9",
                ));
            }
        }
        1 => {
            rows.push(req(
                'A',
                "PUT manifest, manifest list, 00008-a.metadata.json",
                "3 objects, not yet the table",
            ));
            rows.push(req(
                'B',
                "PUT manifest, manifest list, 00008-b.metadata.json",
                "3 objects, not yet the table",
            ));
            rows.push(Request {
                decides: true,
                ..req(
                    'A',
                    "UPDATE … WHERE metadata_location = '00007-…'",
                    "after a SELECT; 1 row: the pointer names 00008-a",
                )
            });
            rows.push(req(
                'B',
                "UPDATE … WHERE metadata_location = '00007-…'",
                "its SELECT or 0 rows: CommitFailedException",
            ));
            if overlap {
                rows.push(req(
                    'B',
                    "GET 00008-a.metadata.json, validate",
                    "a file B deletes is gone: no retry",
                ));
            } else {
                rows.push(req(
                    'B',
                    "GET 00008-a, PUT manifest list, 00009-b.metadata.json",
                    "the manifest is reused",
                ));
                rows.push(req(
                    'B',
                    "UPDATE … WHERE metadata_location = '00008-a…'",
                    "1 row: the pointer names 00009-b",
                ));
            }
        }
        _ => {
            rows.push(req(
                'A',
                "PUT manifest, manifest list",
                "2 objects, not yet the table",
            ));
            rows.push(req(
                'B',
                "PUT manifest, manifest list",
                "2 objects, not yet the table",
            ));
            rows.push(Request {
                decides: true,
                ..req(
                    'A',
                    "POST …/tables/trips, assert-ref-snapshot-id main",
                    "200: new metadata-location returned",
                )
            });
            rows.push(req(
                'B',
                "POST …/tables/trips, assert-ref-snapshot-id main",
                "409: a requirement failed, may retry",
            ));
            if overlap {
                rows.push(req(
                    'B',
                    "GET …/tables/trips, validate",
                    "a file B deletes is gone: no retry",
                ));
            } else {
                rows.push(req(
                    'B',
                    "GET …/tables/trips, PUT manifest list",
                    "the manifest is reused",
                ));
                rows.push(req(
                    'B',
                    "POST, assert-ref-snapshot-id main = A's snapshot",
                    "200: B's snapshot is current",
                ));
            }
        }
    }
    rows
}

/// Two writers committing at once, request by request.
#[derive(Clone, Debug)]
pub struct Commit {
    design: usize,
    overlap: bool,
    sent: usize,
    named: [bool; 3],
    /// The row last pressed, and whether it decides.
    pressed: Option<(usize, bool)>,
}

impl Commit {
    /// `design`: `delta`, `jdbc` or `rest` (default `delta`).
    pub fn new(spec: &FigureSpec) -> Self {
        let design = DESIGN_KEYS
            .iter()
            .position(|k| *k == spec.text("design", "delta"))
            .unwrap_or(0);
        Self {
            design,
            overlap: spec.flag("overlap"),
            sent: 0,
            named: [false; 3],
            pressed: None,
        }
    }

    fn rows(&self) -> Vec<Request> {
        race(self.design, self.overlap)
    }
}

impl Figure for Commit {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let rows = self.rows();
        svg.text((8.0, 14.0), "lf-small lf-bold", DESIGNS[self.design]);
        svg.text(
            (392.0, 14.0),
            "lf-small lf-muted lf-end",
            &format!("{} of {} sent", self.sent, rows.len()),
        );
        for (i, row) in rows.iter().enumerate() {
            let y = 24.0 + 37.0 * i as f64;
            if i >= self.sent {
                svg.rect((8.0, y, 384.0, 33.0), 4.0, "lf-soft");
                continue;
            }
            let chosen = self.pressed.is_some_and(|(r, _)| r == i);
            let class = match (chosen, self.pressed) {
                (true, Some((_, true))) => "lf-box lf-fill-good",
                (true, _) => "lf-box lf-fill-warn",
                _ => "lf-box",
            };
            let label = format!("{}: {}; {}", row.who, row.what, row.answer);
            svg.hit(&format!("row:{i}"), &label, |s| {
                s.rect((8.0, y, 384.0, 33.0), 4.0, class);
                s.rect(
                    (14.0, y + 6.0, 20.0, 20.0),
                    4.0,
                    if row.who == 'A' { "lf-c1" } else { "lf-c3" },
                );
                s.text(
                    (24.0, y + 20.0),
                    "lf-small lf-bold lf-mid",
                    &row.who.to_string(),
                );
                s.text((42.0, y + 14.0), "lf-small lf-mono", row.what);
                s.text((42.0, y + 28.0), "lf-tiny lf-muted", row.answer);
            });
        }
        let found = self.named.iter().filter(|n| **n).count();
        svg.text(
            (8.0, 322.0),
            "lf-small lf-muted",
            &format!("Deciding requests found: {found} of 3"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let rows = self.rows();
        vec![
            pick("design", "Commit by", &DESIGNS, self.design),
            toggle("overlap", "B's change overlaps A's", self.overlap),
            button("step", "Next request", self.sent < rows.len()),
            button("reset", "Start again", self.sent > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action
            .picked("design")
            .filter(|&i| i < DESIGNS.len() && i != self.design)
        {
            self.design = i;
            self.sent = 0;
            self.pressed = None;
        }
        match action.pressed() {
            Some("overlap") => {
                self.overlap = !self.overlap;
                self.sent = 0;
                self.pressed = None;
            }
            Some("step") => {
                self.sent = (self.sent + 1).min(self.rows().len());
            }
            Some("reset") => {
                self.sent = 0;
                self.pressed = None;
            }
            _ => {}
        }
        if let Some(i) = action.hit("row:").and_then(|r| r.parse::<usize>().ok()) {
            let rows = self.rows();
            if i < self.sent && i < rows.len() {
                let decides = rows[i].decides;
                self.pressed = Some((i, decides));
                if decides {
                    self.named[self.design] = true;
                }
            }
        }
    }

    fn readout(&self) -> String {
        let rows = self.rows();
        let found = self.named.iter().filter(|n| **n).count();
        let tail = format!("Deciding requests found: {found} of 3.");
        if let Some((i, decides)) = self.pressed {
            let row = &rows[i];
            let verdict = if decides {
                "decides the race: it is the first request whose answer depends on the other writer"
            } else if i < 2 {
                "decides nothing: a data file is not part of the table until a commit names it"
            } else if row.who == 'B' {
                "only reports or follows a decision already made"
            } else {
                "writes files no reader can see yet, so it decides nothing"
            };
            return format!("{}'s request {} {verdict}. {tail}", row.who, row.what);
        }
        if self.sent == 0 {
            return format!(
                "{}: no request sent yet; press Next request. {tail}",
                DESIGNS[self.design]
            );
        }
        let last = &rows[self.sent - 1];
        format!(
            "{} of {} requests sent; the last was {}'s {}: {}. {tail}",
            self.sent,
            rows.len(),
            last.who,
            last.what,
            last.answer
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| {
            DESIGN_KEYS
                .iter()
                .position(|k| *k == key)
                .is_some_and(|d| flag(value, self.named[d]))
        })
    }
}

// Hidden partitioning.

/// The filters he can pick.
const FILTERS: [&str; 3] = [
    "dt equals the day",
    "started_at in the day, UTC",
    "started_at in the day, Amsterdam",
];
/// The three declarations.
const DECLARED: [&str; 3] = [
    "Delta, dt written by the job",
    "Delta, dt generated from started_at",
    "Iceberg, day(started_at)",
];
/// 1 December 2026, in days from the epoch.
const DEC1: i64 = 20_788;

/// One month of a table declared three ways, and the partitions a filter keeps.
#[derive(Clone, Debug)]
pub struct Hidden {
    filter: usize,
    /// The day of December the filter names.
    day: u32,
}

impl Hidden {
    /// `filter` 0 to 2 (default 0), `day` of December (default 8).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            filter: usize::try_from(spec.whole("filter", 0)).unwrap_or(0).min(2),
            day: u32::try_from(spec.whole("day", 8))
                .unwrap_or(8)
                .clamp(1, 31),
        }
    }

    /// The days of December (1 to 31) the declaration keeps, or `None`
    /// when the filter is refused.
    fn kept(&self, declared: usize) -> Option<Vec<u32>> {
        let all: Vec<u32> = (1..=31).collect();
        let named = DEC1 + i64::from(self.day) - 1;
        if self.filter == 0 {
            // dt = the day: a column the Iceberg table does not have.
            return (declared < 2).then(|| vec![self.day]);
        }
        if declared == 0 {
            return Some(all);
        }
        // A half-open range of seconds in UTC, projected to UTC days.
        // Iceberg turns `< hi` into `<= day(hi - 1)`; Delta's generated
        // column cannot tell where in the day the bound falls, and turns
        // it into `dt <= CAST(hi AS DATE)`.
        let shift = if self.filter == 2 { 3_600 } else { 0 };
        let lo = named * 86_400 - shift;
        let hi = (named + 1) * 86_400 - shift;
        let last = if declared == 1 { day(hi) } else { day(hi - 1) };
        let first = day(lo);
        Some(
            all.into_iter()
                .filter(|d| {
                    let at = DEC1 + i64::from(*d) - 1;
                    at >= first && at <= last
                })
                .collect(),
        )
    }

    fn counts(&self) -> [Option<usize>; 3] {
        [0, 1, 2].map(|d| self.kept(d).map(|k| k.len()))
    }
}

impl Figure for Hidden {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let day = self.day;
        let code = match self.filter {
            0 => format!("WHERE dt = DATE '2026-12-{day:02}'"),
            1 => format!("WHERE started_at in 2026-12-{day:02}, UTC"),
            _ => format!("WHERE started_at in 2026-12-{day:02}, Amsterdam"),
        };
        svg.text((8.0, 14.0), "lf-small lf-mono", &code);
        svg.text(
            (8.0, 30.0),
            "lf-tiny lf-muted",
            "December 2026: one cell a daily partition",
        );
        for (d, name) in DECLARED.iter().enumerate() {
            let y = 50.0 + 80.0 * d as f64;
            svg.text((8.0, y), "lf-small lf-bold", name);
            let kept = self.kept(d);
            let right = match &kept {
                Some(k) => format!("{} of 31", k.len()),
                None => "refused: no column dt".to_owned(),
            };
            svg.text((392.0, y), "lf-small lf-end", &right);
            for c in 1..=31u32 {
                let x = 8.0 + 12.4 * f64::from(c - 1);
                let on = kept.as_ref().is_some_and(|k| k.contains(&c));
                let class = if kept.is_none() {
                    "lf-soft"
                } else if on {
                    "lf-fill-accent"
                } else {
                    "lf-box"
                };
                svg.rect((x, y + 10.0, 10.0, 22.0), 2.0, class);
            }
            for c in [1u32, 8, 15, 22, 29] {
                let x = 8.0 + 12.4 * f64::from(c - 1) + 5.0;
                svg.text((x, y + 46.0), "lf-tiny lf-muted lf-mid", &c.to_string());
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("filter", "Filter", &FILTERS, self.filter),
            slider(
                "day",
                "Day of December",
                (1.0, 31.0, 1.0),
                f64::from(self.day),
                format!("{} December", self.day),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("filter") {
            self.filter = i.min(2);
        }
        if let Some(v) = action.set("day") {
            self.day = stop(v, 1, 31);
        }
    }

    fn readout(&self) -> String {
        let say = |c: Option<usize>| match c {
            Some(n) => format!("keeps {n} of 31"),
            None => "refuses the filter, having no column dt".to_owned(),
        };
        let [a, b, c] = self.counts();
        format!(
            "With the filter {} for {} December, the Delta table whose job writes dt {}, the one with a generated dt {}, and the Iceberg table partitioned by day(started_at) {}.",
            FILTERS[self.filter],
            self.day,
            say(a),
            say(b),
            say(c)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let counts = self.counts();
        let spread = counts.contains(&Some(31)) && counts.contains(&Some(1));
        all_wanted(goal, |key, value| match key {
            "spread" => flag(value, spread),
            _ => false,
        })
    }
}

// Expiry.

/// The days of December the commits were made.
const COMMIT_DAYS: [u32; 10] = [1, 4, 7, 10, 13, 16, 19, 22, 25, 28];
/// Today.
const TODAY: u32 = 30;
/// The data files: name, the day added, the day removed.
const FILES: [(&str, u32, Option<u32>); 10] = [
    ("f1", 1, Some(13)),
    ("f2", 4, Some(13)),
    ("f3", 7, Some(13)),
    ("f4", 10, Some(13)),
    ("c1", 13, None),
    ("f5", 16, Some(22)),
    ("f6", 19, None),
    ("f5b", 22, None),
    ("f7", 25, None),
    ("f8", 28, None),
];

/// Whether the file is in the snapshot of `day`.
fn holds(file: usize, day: u32) -> bool {
    let (_, added, removed) = FILES[file];
    added <= day && removed.is_none_or(|r| r > day)
}

/// A month of snapshots expired by each design.
#[derive(Clone, Debug)]
pub struct Expire {
    /// 0 Iceberg, 1 Delta.
    design: usize,
    retention: u32,
    tag: bool,
    ran: bool,
}

impl Expire {
    /// `design` (`iceberg` or `delta`, default `iceberg`), `retention` in
    /// days (default 5).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            design: usize::from(spec.text("design", "iceberg") == "delta"),
            retention: u32::try_from(spec.whole("retention", 5))
                .unwrap_or(5)
                .clamp(1, 29),
            tag: spec.flag("tag"),
            ran: false,
        }
    }

    /// The snapshots (by index) still readable after the run.
    fn readable(&self) -> Vec<usize> {
        let cutoff = TODAY - self.retention;
        (0..COMMIT_DAYS.len())
            .filter(|&i| {
                let d = COMMIT_DAYS[i];
                let newest = i == COMMIT_DAYS.len() - 1;
                if self.design == 0 {
                    d >= cutoff || newest || (self.tag && i == 0)
                } else {
                    d >= cutoff || newest
                }
            })
            .collect()
    }

    /// The files (by index) the run deletes.
    fn deleted(&self) -> Vec<usize> {
        let cutoff = TODAY - self.retention;
        if self.design == 0 {
            let kept = self.readable();
            (0..FILES.len())
                .filter(|&f| !kept.iter().any(|&s| holds(f, COMMIT_DAYS[s])))
                .collect()
        } else {
            (0..FILES.len())
                .filter(|&f| FILES[f].2.is_some_and(|r| r < cutoff))
                .collect()
        }
    }
}

impl Figure for Expire {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let deleted = if self.ran { self.deleted() } else { Vec::new() };
        let readable = self.readable();
        let x0 = 44.0;
        let pitch = 28.0;
        let y0 = 52.0;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            if self.design == 0 {
                "Iceberg: expire_snapshots"
            } else {
                "Delta: VACUUM"
            },
        );
        svg.text(
            (392.0, 14.0),
            "lf-small lf-muted lf-end",
            &format!(
                "retention {}",
                counted(self.retention as usize, "day", "days")
            ),
        );
        svg.text((8.0, 38.0), "lf-tiny lf-muted", "Dec");
        for (i, d) in COMMIT_DAYS.iter().enumerate() {
            let x = x0 + pitch * i as f64 + 12.0;
            let gone = self.ran && !readable.contains(&i);
            let class = if gone {
                "lf-tiny lf-mid lf-bad"
            } else {
                "lf-tiny lf-mid"
            };
            svg.text((x, 38.0), class, &d.to_string());
            if self.tag && self.design == 0 && i == 0 {
                svg.text((x, 26.0), "lf-tiny lf-mid lf-accent", "tag");
            }
        }
        // The retention line, between the last day it cuts off and the next.
        let cutoff = TODAY - self.retention;
        let first_kept = COMMIT_DAYS
            .iter()
            .position(|d| *d >= cutoff)
            .unwrap_or(COMMIT_DAYS.len() - 1);
        let lx = x0 + pitch * first_kept as f64 - 2.0;
        svg.line((lx, 28.0), (lx, y0 + 22.0 * 10.0), "lf-accent-line lf-dash");
        for (f, (name, _, _)) in FILES.iter().enumerate() {
            let y = y0 + 22.0 * f as f64;
            svg.text((8.0, y + 13.0), "lf-small lf-mono", name);
            let gone = deleted.contains(&f);
            for (i, d) in COMMIT_DAYS.iter().enumerate() {
                if holds(f, *d) {
                    let x = x0 + pitch * i as f64;
                    let class = if gone {
                        "lf-fill-bad"
                    } else if self.ran && !readable.contains(&i) {
                        "lf-soft"
                    } else {
                        "lf-c1"
                    };
                    svg.rect((x, y + 2.0, 24.0, 16.0), 3.0, class);
                }
            }
            if gone {
                svg.text((396.0, y + 13.0), "lf-small lf-bad lf-end", "deleted");
            }
        }
        let foot = if self.ran {
            format!(
                "{} deleted; {} of 10 snapshots readable",
                counted(deleted.len(), "data file", "data files"),
                readable.len()
            )
        } else {
            "Not run yet: the dashed line is the retention".to_owned()
        };
        svg.text((8.0, 290.0), "lf-small", &foot);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "design",
                "Expire with",
                &["Iceberg expire_snapshots", "Delta VACUUM"],
                self.design,
            ),
            slider(
                "retention",
                "Retention",
                (1.0, 29.0, 1.0),
                f64::from(self.retention),
                counted(self.retention as usize, "day", "days"),
            ),
            toggle("tag", "Tag the snapshot of 1 December", self.tag),
            button("run", "Run it", !self.ran),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("design") {
            self.design = i.min(1);
            self.ran = false;
        }
        if let Some(v) = action.set("retention") {
            self.retention = stop(v, 1, 29);
            self.ran = false;
        }
        match action.pressed() {
            Some("tag") => {
                self.tag = !self.tag;
                self.ran = false;
            }
            Some("run") => self.ran = true,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let name = if self.design == 0 {
            "Iceberg's expire_snapshots"
        } else {
            "Delta's VACUUM"
        };
        let readable = self.readable();
        let deleted = self.deleted();
        let names: Vec<&str> = deleted.iter().map(|&f| FILES[f].0).collect();
        let list = if names.is_empty() {
            String::new()
        } else {
            format!(" ({})", names.join(", "))
        };
        let tag = if self.tag && self.design == 1 {
            " Delta has no tags, so the tag changes nothing."
        } else {
            ""
        };
        let first = if readable.contains(&0) {
            "1 December stays readable"
        } else {
            "1 December can no longer be read"
        };
        let verb = if self.ran { "deleted" } else { "would delete" };
        format!(
            "{name} with a retention of {} {verb} {}{list}, and {} of 10 snapshots stay readable; {first}.{tag}",
            counted(self.retention as usize, "day", "days"),
            counted(deleted.len(), "data file", "data files"),
            readable.len(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        if !self.ran {
            return false;
        }
        let deleted = self.deleted().len();
        let oldest = self.readable().contains(&0);
        all_wanted(goal, |key, value| match key {
            "oldest" => flag(value, oldest),
            "deleted_min" => at_least(value, deleted),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("lakehouse.designs.{key}");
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
        let lesson = designs();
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
        assert_eq!(numbers, 3);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Step::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
            let body = match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
            };
            assert!(!body.contains('\u{2014}'), "an em dash at {i}");
            assert!(
                !body.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                "a combining character at {i}"
            );
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["ice-commit", "ice-tree", "ice-hidden", "ice-expire"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(
            body.ends_with("Next: the lab, a real table's log read and replayed at a terminal.")
        );
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = designs();
        // Three objects a commit, 1 440 commits; Delta 1 440 + 1 440 + 144 + 144,
        // leaving 1 440 + 1 440 + 144 + 1.
        assert_eq!(asked(&lesson, "objects"), 4_320.0);
        assert_eq!(objects_a_day(), (4_320, 3_168, 3_025));
        // 1 000 000 files, 60 322 entries a manifest: 17 manifests, all opened.
        assert_eq!(per_manifest(), 60_322);
        assert_eq!(manifests(1_000_000), 17);
        assert_eq!(asked(&lesson, "gets"), 19.0);
        assert_eq!(iceberg_plan(1_000_000, 100, true).gets, 3);
        assert_eq!(delta_plan(1_000_000).gets, 8);
        // 23:30 UTC on 8 December 2026.
        assert_eq!(days_from_civil(2026, 1, 1), 20_454);
        assert_eq!(days_from_civil(2026, 12, 1), DEC1);
        assert_eq!(asked(&lesson, "dayvalue"), 20_795.0);
        assert_eq!(check_in().rem_euclid(86_400), 23 * 3_600 + 30 * 60);
        assert_eq!(hour(check_in()), 499_103);
        assert_eq!(month(2026, 12), 683);
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2017, 11, 16), 17_486);
    }

    #[test]
    #[allow(clippy::cast_precision_loss)]
    fn the_planning_model_fits_the_run() {
        // The run: 3 997 160 B of checkpoint for 20 000 adds; 2 773 134 B of
        // deflated entries; metadata.json 83 293 B at 100 snapshots and
        // 6 864 751 B at 10 000.
        let ck = 20_000 * CHECKPOINT_ADD;
        assert!(ck.abs_diff(3_997_160) < 20_000);
        assert!((20_000 * ENTRY).abs_diff(2_773_134) < 10_000);
        let near = |a: u64, b: u64| a.abs_diff(b) * 20 < b;
        assert!(near(metadata_bytes(100), 83_293), "{}", metadata_bytes(100));
        assert!(near(metadata_bytes(10_000), 6_864_751));
        assert!(near(metadata_bytes(1_000), 697_297));
        // The explanations' sizes.
        let big = iceberg_plan(1_000_000, 100, true);
        assert_eq!(bytes(delta_plan(1_000_000).bytes as f64), "190.7 MiB");
        assert!(big.bytes < 9 * 1024 * 1024 && big.bytes > 7 * 1024 * 1024);
        let mixed = iceberg_plan(1_000_000, 100, false);
        assert_eq!(bytes(mixed.bytes as f64), "132.7 MiB");
        let small = iceberg_plan(1_000, 10_000, true);
        assert_eq!(bytes(metadata_bytes(10_000) as f64), "6.6 MiB");
        assert_eq!(bytes((1_000 * CHECKPOINT_ADD) as f64), "195.3 KiB");
        assert!(delta_plan(1_000).bytes * 30 < small.bytes);
    }

    #[test]
    #[allow(clippy::cast_possible_wrap)]
    fn the_transforms_match_the_specification() {
        // Appendix B of the specification.
        assert_eq!(murmur3(&34_i64.to_le_bytes()), 2_017_239_379);
        assert_eq!(murmur3(b"iceberg"), 1_210_000_089);
        assert_eq!(bucket(34, 16), 3);
        // A date hashes as its days, a long.
        let d = days_from_civil(2017, 11, 16);
        assert_eq!(murmur3(&d.to_le_bytes()) as i32, -653_330_422);
        // A timestamp as its microseconds.
        let t = (d * 86_400 + 22 * 3_600 + 31 * 60 + 8) * 1_000_000;
        assert_eq!(murmur3(&t.to_le_bytes()) as i32, -2_047_944_441);
        // Days and hours before 1970 round down.
        assert_eq!(day(-1), -1);
        assert_eq!(hour(-1), -1);
    }

    #[test]
    fn the_tenth_goal_is_reached_by_a_large_sorted_table() {
        let lesson = designs();
        let (mut f, g) = goal(&lesson, "tenth");
        assert!(!f.reached(&g), "{}", f.readout());
        f.act(&set("files", 4.0));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&choose("layout", 1));
        assert!(!f.reached(&g), "mixed manifests are all opened");
        // The other way round.
        f.act(&set("files", 0.0));
        f.act(&set("snapshots", 4.0));
        assert!(f.reached("tenth=delta"), "{}", f.readout());
        assert!(f.draw().contains("metadata.json"));
        assert!(
            f.readout().contains("1\u{202f}000 data files"),
            "{}",
            f.readout()
        );
    }

    #[test]
    fn the_decide_goal_needs_all_three_deciders() {
        let lesson = designs();
        let (mut f, g) = goal(&lesson, "decide");
        assert!(!f.reached(&g));
        for design in 0..3 {
            f.act(&choose("design", design));
            // Not yet sent: a press does nothing.
            f.act(&hit("row:2"));
            for _ in 0..10 {
                f.act(&press("step"));
            }
            // A data file decides nothing.
            f.act(&hit("row:0"));
            assert!(f.readout().contains("decides nothing"), "{}", f.readout());
            let rows = race(design, false);
            let decider = rows.iter().position(|r| r.decides).expect("a decider");
            assert_eq!(rows.iter().filter(|r| r.decides).count(), 1);
            assert_eq!(rows[decider].who, 'A');
            f.act(&hit(&format!("row:{}", decider + 1)));
            assert!(!f.readout().contains("decides the race"));
            f.act(&hit(&format!("row:{decider}")));
            assert!(f.readout().contains("decides the race"), "{}", f.readout());
        }
        assert!(f.reached(&g));
        // With an overlap, B gives up.
        f.act(&press("overlap"));
        for _ in 0..10 {
            f.act(&press("step"));
        }
        assert!(f.readout().contains("no retry"), "{}", f.readout());
        assert!(f.draw().contains("row:0"));
    }

    #[test]
    fn the_spread_goal_is_the_utc_range() {
        let lesson = designs();
        let (mut f, g) = goal(&lesson, "spread");
        assert!(!f.reached(&g));
        f.act(&choose("filter", 2));
        assert!(!f.reached(&g));
        let h = Hidden { filter: 2, day: 8 };
        assert_eq!(h.kept(1), Some(vec![7, 8]));
        // The UTC day: Delta's generated dt keeps the next day too, Iceberg not.
        let utc = Hidden { filter: 1, day: 8 };
        assert_eq!(utc.kept(1), Some(vec![8, 9]));
        assert_eq!(utc.kept(2), Some(vec![8]));
        assert_eq!(utc.counts(), [Some(31), Some(2), Some(1)]);
        let last = Hidden { filter: 1, day: 31 };
        assert_eq!(last.kept(1), Some(vec![31]));
        assert_eq!(h.kept(2), Some(vec![7, 8]));
        assert_eq!(h.kept(0).map(|k| k.len()), Some(31));
        // On 1 December the Amsterdam day starts in November.
        let first = Hidden { filter: 2, day: 1 };
        assert_eq!(first.kept(2), Some(vec![1]));
        f.act(&choose("filter", 1));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&set("day", 31.0));
        assert!(f.reached(&g));
        f.act(&choose("filter", 0));
        assert!(f.readout().contains("refuses"), "{}", f.readout());
        assert!(f.draw().contains("refused"));
    }

    #[test]
    fn the_expire_goal_needs_an_iceberg_tag() {
        let lesson = designs();
        let (mut f, g) = goal(&lesson, "expire");
        assert!(!f.reached(&g));
        f.act(&press("run"));
        assert!(!f.reached(&g), "without a tag 1 December is gone");
        f.act(&press("tag"));
        f.act(&press("run"));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("f2, f3, f4, f5"), "{}", f.readout());
        // Up to 19 days, not 20.
        f.act(&set("retention", 19.0));
        f.act(&press("run"));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&set("retention", 20.0));
        f.act(&press("run"));
        assert!(!f.reached(&g), "{}", f.readout());
        // Delta never.
        f.act(&choose("design", 1));
        for r in 1..=29 {
            f.act(&set("retention", f64::from(r)));
            f.act(&press("run"));
            assert!(!f.reached(&g), "{r}: {}", f.readout());
        }
        // At 9 days Iceberg deletes f5 and Delta keeps it.
        let ice = Expire {
            design: 0,
            retention: 9,
            tag: false,
            ran: true,
        };
        let delta = Expire {
            design: 1,
            ..ice.clone()
        };
        assert!(ice.deleted().contains(&5));
        assert!(!delta.deleted().contains(&5));
        // At 5 days they agree.
        let ice5 = Expire {
            retention: 5,
            ..ice.clone()
        };
        let delta5 = Expire {
            retention: 5,
            ..delta
        };
        assert_eq!(ice5.deleted(), delta5.deleted());
        assert_eq!(ice5.deleted(), vec![0, 1, 2, 3, 5]);
        assert!(ice5.draw().contains("deleted"));
    }

    #[test]
    fn every_figure_draws_within_its_box() {
        for spec in [
            fig("ice-tree"),
            fig("ice-commit"),
            fig("ice-hidden"),
            fig("ice-expire"),
        ] {
            let f = figure(&spec).expect("a figure");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340);
            assert!(!f.draw().is_empty());
            assert!(f.readout().ends_with('.'), "{}", f.readout());
            assert!(f.controls().len() <= 4);
        }
    }
}
