# Assignments: "Lakehouse tables" (course id `lakehouse`)

Eight lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
field name, default and rule yourself against a primary source: the
Delta transaction log protocol
(https://github.com/delta-io/delta/blob/master/PROTOCOL.md), the Delta
Lake documentation of ONE named version for behaviour and defaults,
the Apache Iceberg table specification (https://iceberg.apache.org/spec/)
and documentation, the two papers of the reading list, the object
stores' own documentation for conditional writes, and Databricks'
documentation for what is Databricks' own (say which statements are
Databricks' and which are open-source Delta: they differ, and he works
on Databricks). Where an outline and a source disagree, the source
wins; say so in your report.

This is the fifth and last course of the stage "Data systems". He
reads and writes Delta tables every day, runs `OPTIMIZE` and `VACUUM`
because a wiki says so, and has never opened `_delta_log`. The courses
before this one: "File formats and memory layout" (written:
`crates/learn-content/src/formats/`, in particular `storage.rs`:
object stores, no atomic rename, committers, small files; and
`skipping.rs`: statistics and pruning), "Query execution",
"Distributed dataflow" and "Streaming and logs" (being written beside
you: lean on their topics by name, do not quote their text). After
this course he can replay a table's log by hand, say which of two
writers wins and why, plan compaction, clustering and retention for a
table, read Delta and Iceberg metadata directly, and he has written a
transaction log with time travel.

There is no Spark, no Delta or Iceberg library and no DuckDB on this
machine and nothing may be installed. But a Delta log is JSON, and the
protocol says exactly what it holds: a figure can replay real actions,
and a commit file you show can be checked field by field against the
protocol. Show log content that follows the protocol exactly (field
names, value types, the 20-digit file names), built by the figure's
own model or typed and then checked against the protocol, never from
memory. SQL and Python for engines that are not here go in your report
under "not run".

Files are `crates/learn-content/src/lakehouse/<file>.rs`; lesson ids
are `lakehouse.<name>` (`Lesson::new("lakehouse", "<name>", ...)`).

The running example is the stage's table `trips` (a year, about
1 000 000 000 rows, 100 GiB), now as a Delta table that three things
write at once: a streaming job appending check-ins every minute, a
nightly `MERGE` of corrections from the operator, and a monthly
`DELETE` of cards whose holders asked to be forgotten; and that
dashboards read all day. Use it where it fits; use another where it
does not.

## 1. files.rs · `lakehouse.files` · prefix `lake-` · "The problem: files are not a table"

Cover: the table before table formats: a directory of Parquet files,
with partition directories, registered in a Hive metastore that knows
the schema and the partitions and nothing about the files; what a
database table promises and this does not, each shown with a concrete
accident: (1) a job that replaces a partition deletes files and writes
new ones, and a reader in between sees none, half or both (the tie to
the lesson `formats.storage`: no atomic change across objects); (2) a
job that fails leaves some of its files behind, and the next reader
counts them; (3) two jobs writing at once: both succeed and the table
holds duplicates, or one's overwrite deletes the other's files; (4) no
reader ever sees one moment of the table: a long query lists at 09:00
and reads at 09:10 files that have since gone; (5) nothing checks the
schema: one job writes `fare_cents` as a string and every reader fails
or, worse, some do not; (6) an update or a delete means finding the
files by hand and rewriting them, with all of the above; (7) no
history and no undo; (8) planning costs a listing of every directory
(the list pages and their price: by name from `formats.storage`); name
the four letters of ACID against this list and say which are missing;
the idea every table format shares, in two sentences: keep the list of
the table's files in metadata, and change the table by replacing that
metadata in one atomic step; a file is then part of the table because
the metadata says so, not because it lies in the directory. One
paragraph on what he has seen from outside: `MSCK REPAIR TABLE`,
`_SUCCESS` files, a "partition not found" in the morning.
Figures, for example: `lake-overwrite` (a partition of four files
replaced by a job, step by step, with a reader who lists and reads at
moments he chooses: the rows the reader returns against the right
answer before and after; goals: a reader that returns zero rows; a
reader that returns too many); `lake-two` (two jobs on a time line,
each an append or an overwrite, started when he likes: the directory
afterwards and what was lost or doubled; goal: lose a whole job's
output with no error anywhere); `lake-plan` (partitions and files a
partition against the list requests and the seconds a query spends
before it reads a row, at a stated latency; and the same with one
metadata file that lists everything; goal: the table size at which
listing passes ten seconds); `lake-drift` (five files written by
different versions of a job, with a column renamed, retyped or
missing: what a reader that trusts the first file returns for each;
goal: find the file that makes the query wrong without an error).
Calculations: list requests for a table; rows returned by a reader at
a moment; the window in seconds during which an overwrite is visible
half done; files left by a job that failed at a stated task.
Next: the log that fixes this.

## 2. log.rs · `lakehouse.log` · prefix `tlog-` · "The transaction log"

Cover: Delta's answer, from the protocol: beside the data files a
directory `_delta_log` holding one JSON file a commit, named by its
version as twenty digits; a commit is a list of actions, one a line;
the actions and their fields, exactly as the protocol names them:
`add` (path, partitionValues, size, modificationTime, dataChange,
stats), `remove` (path, deletionTimestamp, dataChange), `metaData`
(id, format, schemaString, partitionColumns, configuration),
`protocol` (minReaderVersion, minWriterVersion, and the feature lists
of the newer versions), `commitInfo`, `txn` (appId, version); the
state of the table at version n is what replaying commits 0 to n
leaves: the newest metadata and protocol, and every file added and not
removed since; a file on storage that no live `add` names is not part
of the table, which settles the failed job and the half-done overwrite
of the last lesson; why a commit is atomic: it is one object, and the
writer creates it only if no object of that name exists; how each
store offers "create if absent" (a rename that fails if the target
exists on a filesystem and on ADLS; conditional writes on S3 and on
Google Cloud Storage: from each provider's documentation, with the
date S3 gained them, and what Delta needed on S3 before); checkpoints,
so that a reader need not replay from zero: every so many commits
(`delta.checkpointInterval` and its default) the whole state is
written as a Parquet file, and `_last_checkpoint` points at the
newest; what a reader fetches to load version n; statistics: each
`add` carries the row count and, for the first columns
(`delta.dataSkippingNumIndexedCols` and its default, or the newer
property that names the columns), minimum, maximum and null count, so
that files are skipped from the log alone without opening a footer
(the tie to `formats.skipping`); how long the log is kept
(`delta.logRetentionDuration`) and `DESCRIBE HISTORY`. Show at least
one complete, real commit file of two or three actions, checked
against the protocol.
Figures, for example: `tlog-replay` (a dozen commits with their
actions listed; a version slider; the live files, the row count and
the schema at that version computed by a real replay; goals: the
version with the most live files; say before sliding what one more
commit will leave); `tlog-write` (he assembles a commit from action
chips for an append, an overwrite and a delete; the figure refuses a
commit that breaks a rule, such as removing a file that is not live,
and shows the JSON; goal: an overwrite of one partition that leaves
the others); `tlog-load` (versions and the checkpoint interval against
the objects a reader fetches to load the newest version: the pointer,
the checkpoint, the commits after it; goal: the largest interval at
which a reader fetches at most twelve objects); `tlog-skip` (the
`stats` of eight `add` actions and a predicate he sets: files kept and
skipped from the log alone; goal: a predicate that keeps exactly one
file).
Calculations: live files after a list of commits; the name of the
commit file for a version; objects fetched to load a version; files
skipped by a predicate; the size of a checkpoint from files and bytes
an action.
Next: two writers at once.

## 3. concurrency.rs · `lakehouse.concurrency` · prefix `occ-` · "Optimistic concurrency and conflicts"

Cover: no locks: a writer reads the table at version n, writes its
data files (which nobody can see yet), and tries to create commit
n + 1; if another writer got there first, the create fails, and the
loser does not simply give up: it reads the commits it missed and asks
whether they change anything it relied on; if not, it tries again as
n + 2, with no data rewritten; if so, it fails with a conflict and the
job must run again; what "relied on" means: the files and predicates a
transaction read, the files it removes, the metadata; the cases, from
the Delta documentation on concurrency control: two appends never
conflict (state the precise condition: blind appends); an append
against a delete, update or merge that read the partition appended to;
two deletes or merges that touch the same files; a compaction against
a delete; a change of schema or protocol against everything; the
exceptions by their documented names; the isolation levels a table can
have (`WriteSerializable`, the default, and `Serializable`: from the
documentation, with the anomaly the weaker one permits, in an
example); how to keep writers out of each other's way: make the
predicates disjoint and explicit (name the partition in the `MERGE`
condition), let each job own its partitions, schedule compaction;
row-level concurrency with deletion vectors as Databricks describes it
(named as Databricks'); what optimism costs: a long job that loses
repeats all its work, so conflicts are cheap for small frequent
commits and dear for long ones, and the commit rate of one table has a
ceiling (each commit is at least one conditional write and the loser's
re-reads); the contrast with a database's locks and versions in three
sentences.
Figures, for example: `occ-race` (two writers on a time line; for
each he picks the operation and the partition, and when it starts and
tries to commit; the figure plays the protocol: create, fail, re-read,
check, retry or abort, with the commit files appearing; goals: both
commit with one retry; one aborts; neither retries); `occ-matrix`
(operation against operation, same or different partitions: conflict
or not by the documented rules, each cell opening the reason; goal:
fill four cells before revealing them); `occ-rate` (writers and the
time a commit attempt takes against attempts wasted and commits a
minute, from a stated model; goal: the writer count past which adding
writers adds no commits); `occ-level` (one history of a delete and an
append run under both isolation levels: what each allows and what a
reader could observe; goal: the order of commits that only the weaker
level accepts).
Calculations: the version a retried commit gets; attempts for k
simultaneous blind appends; whether two given operations conflict;
work lost by a conflicting job of a stated length; the commits an hour
one table can take at a stated attempt time.
Next: reading the past.

## 4. snapshots.rs · `lakehouse.snapshots` · prefix `snap-` · "Snapshots and time travel"

Cover: a reader picks a version and reads exactly the files of that
version, whatever is committed meanwhile: every query sees one moment
of the table (snapshot isolation for reads) and never blocks a writer;
time travel is the same thing asked for on purpose: `VERSION AS OF`
and `TIMESTAMP AS OF` (and how a timestamp is turned into a version),
`DESCRIBE HISTORY`, `RESTORE` (a new commit that puts an old state
back: nothing is erased); what makes it possible: a `remove` action
does not delete the file; the price: storage for every removed file
until something deletes it; `VACUUM`: delete data files that no
version younger than the retention needs
(`delta.deletedFileRetentionDuration` and its default), and what is
gone afterwards: time travel beyond that horizon, and a reader or a
stream still on an old version fails; why a retention of zero is
dangerous while anything reads or writes, and the check that guards it
(from the documentation); the two retentions that together bound time
travel: of data files and of the log; what history costs: the table's
size times (1 + the share rewritten a day × the days kept), worked for
a nightly merge that rewrites a tenth; uses he will have: reproduce a
training set or a report by pinning the version, compare two versions
to see what a job did, undo a bad write within minutes; a stream that
reads a Delta table follows the log from a version onward (the tie to
`streaming.log`: the table is a log), and what `VACUUM` and log
clean-up mean for a stream that was stopped too long; clones in a
paragraph (named as Databricks' where they are).
Figures, for example: `snap-pin` (a reader that starts at version 5
and runs for ten minutes while writers commit and he presses `VACUUM`
with a retention he sets: the reader's files, which still exist, which
do not; goals: a reader that finishes untroubled through three
commits; a `VACUUM` that breaks it); `snap-vacuum` (a time line of
files added and removed over thirty days and a retention slider: files
on storage, versions still readable; goal: the shortest retention that
keeps last week's Monday readable); `snap-cost` (the share of the
table rewritten a day and the days kept against the storage multiple
and the monthly bill at the storage price the lesson `formats.storage`
quotes; goal: the retention that keeps the multiple under 2);
`snap-restore` (a bad commit and a `RESTORE`: the commits before and
after as actions; goal: say which files the restoring commit adds and
removes).
Calculations: the version a timestamp resolves to; files deleted by a
`VACUUM`; the storage multiple; the oldest readable version after
clean-up; euros a month for history.
Next: changing rows.

## 5. deletes.rs · `lakehouse.deletes` · prefix `del-` · "Updates and deletes: rewrite the file or mark the row"

Cover: Parquet files are never changed in place, so deleting one row
has two possible meanings; copy-on-write: read the file, write it
again without the row, commit a `remove` and an `add`: readers pay
nothing, the writer pays the whole file for one row (work the
amplification: 128 MiB written to remove 100 bytes); merge-on-read:
leave the file, record which rows are dead, and let every reader skip
them, until a later rewrite makes it true: Delta's deletion vectors,
from the protocol (a bitmap of row positions for a file, stored in a
file of its own or inline, named by a `deletionVector` descriptor on
the `add` action; the table feature that readers must support) and how
an update becomes "mark the old row, append the new one"; what readers
pay and when the debt is paid (`OPTIMIZE`, and the Databricks command
that purges: named from its documentation); Iceberg's forms of the
same idea in a paragraph: position delete files, equality delete
files, and deletion vectors in format version 3 (from its
specification); how a `MERGE` runs: a join of the source with the
target to find the files that hold a match (the tie to `query.joins`),
then a rewrite of those files or a marking of their rows; why his
merges are slow: the search reads every file whose statistics cannot
exclude the keys, so a merge on a random key touches almost all of
them; the remedies: put the partition or a range in the `ON`
condition, cluster the table on the merge key (the next lesson), make
the source small; deletes for privacy: after a `DELETE` the rows are
still in the old files until those are rewritten (with deletion
vectors: purged) and vacuumed, and still in every copy and in time
travel until the retention ends: the sequence that truly removes them;
applying a change stream (the tie to `streaming.cdc`) as a merge;
which to choose: frequent small changes and tolerant readers against
rare changes and heavy reading.
Figures, for example: `del-cow` (six files as bars of rows; he deletes
rows by pressing them and commits; files rewritten, bytes written
against bytes of rows removed, the actions of the commit; goal: an
amplification over 1 000); `del-dv` (the same deletes with deletion
vectors: the bitmaps, the bytes written, and the extra work of a
reader as marks pile up; a "purge" button; goal: the point at which a
purge pays for itself under a stated read rate); `del-merge` (a batch
of keys to merge and a target of 64 files under three layouts: random,
partitioned by day, clustered on the key: files that must be opened
and files rewritten; goal: a merge that rewrites at most two files);
`del-gone` (a deleted row followed through `DELETE`, `OPTIMIZE` or a
purge, and `VACUUM` with their retentions: where its bytes still are
at each step; goal: the earliest moment at which they are nowhere).
Calculations: write amplification of a delete; bytes of a deletion
vector for a number of marked rows (state the encoding's cost model);
files touched by a merge under a layout; days until deleted data is
physically gone for given retentions.
Next: laying a table out so that queries skip most of it.

## 6. layout.rs · `lakehouse.layout` · prefix `zord-` · "Compaction, clustering and data skipping"

Cover: two faults a table grows by itself: too many small files (a
stream that commits every minute: the tie to `formats.storage`) and
files whose rows are in no useful order, so that every file's
statistics span everything and nothing is skipped (the tie to
`formats.skipping`); compaction: `OPTIMIZE` packs small files into
files of a target size (the property and its default, and how
Databricks tunes it by table size: each named with its source) and
commits `remove` and `add` actions with `dataChange` false, which
tells a stream that nothing new arrived; why it is safe to rerun and
when it conflicts (the lesson on concurrency); writing fewer small
files in the first place: Databricks' optimised writes and auto
compaction, named as its own; clustering: sorting by one column makes
its ranges narrow and every other column's wide; for two or more
columns interleave the bits of their values and sort by that: the
Z-order curve, worked by hand for small numbers; what it gives (files
whose ranges are narrow in each of the columns, each less narrow than
a plain sort would give its one column) and where it stops (four or
more columns; a column the queries never filter on; columns already
correlated); the Hilbert curve in a sentence; `ZORDER BY` rewrites,
and rewrites everything each time unless told otherwise; liquid
clustering (`CLUSTER BY`): incremental, changeable keys, and
Databricks' present advice on when to partition at all (quote the
page and its date, and say which part is open-source Delta as of the
version you name); partitioning against clustering: a partition is a
hard boundary every file respects, good for a low-cardinality column
that almost every query filters on and that retention deletes by, and
harmful otherwise; how to see whether it works: files and bytes
skipped in the scan's metrics and in the query profile; when the
rewrite pays: bytes rewritten once against bytes not read for every
query after.
Figures, for example: `zord-curve` (an 8 × 8 grid of rows over two
columns, cut into eight files of eight cells under three orders he
picks: by x, by y, Z-order; a query rectangle he drags; files touched
and the min-max box of each file drawn; goals: a query for which the
Z-order beats both sorts; one for which it loses to a sort);
`zord-bits` (two three-bit numbers whose bits he interleaves by
pressing them into place; the Z-value and its position on the curve;
goal: the Z-values of four given cells in order); `zord-pack` (a
directory of files of mixed sizes packed into a target size he sets:
files before and after, bytes rewritten, with files already large
left alone; goal: the fewest bytes rewritten that end under 20
files); `zord-pays` (bytes rewritten by a clustering run, bytes
skipped a query afterwards, queries a day and writes a day that undo
part of it: the day the run has paid for itself; goal: a workload for
which it never does).
Calculations: the Z-value of a pair; files touched by a query under
each order; files after compaction; the break-even number of queries;
the share of a table a query reads before and after.
Next: changing a table's columns.

## 7. schema.rs · `lakehouse.schema` · prefix `evo-` · "Schema evolution"

Cover: the schema lives in the `metaData` action, so it has versions
like everything else; enforcement: a write whose columns or types do
not fit is refused (and what "fit" allows: missing nullable columns,
safe up-casts: from the documentation); evolution on request
(`mergeSchema`, the automatic merge setting for `MERGE`: names and
scope from the documentation): new columns are added to the metadata
and old files simply lack them, which reads as NULL: no file is
touched; the changes that cost nothing, the changes that rewrite the
table and the changes that are refused, as a table with the reason for
each; why renaming and dropping were impossible at first: Parquet
files carry column names, and a reader matched table columns to file
columns by name, so a rename orphaned the old files' data, and a
column dropped and later added again under the same name brought its
old values back from the dead; the fix: column mapping
(`delta.columnMapping.mode`): each column gets an id and a physical
name that never change, files are read by those, and rename and drop
become metadata changes (what the data files still hold after a drop,
and what removes it); Iceberg read by field id from its first version
(from its specification), and its type promotions; widening a type
(Delta's type widening feature, from the documentation of the version
you name); nullability and constraints (`NOT NULL`, `CHECK`) and
generated columns as things the writer must honour; the lock every new
feature turns: protocol versions and table features: enabling column
mapping or deletion vectors raises what a reader must understand, and
an older engine can then not read the table at all (from the
protocol: reader and writer features), so know the clients before
switching one on, and it is hard to go back; changing the schema
under a running stream; partition columns cannot be changed without a
rewrite in Delta, where Iceberg's partition specs evolve (the next
lesson).
Figures, for example: `evo-files` (four files written under four
versions of the schema, shown with their own column names and ids; he
applies a rename, a drop, an add of the same name; a query's result
under matching by name and under matching by id; goal: the sequence of
changes after which matching by name returns values that should be
gone); `evo-kind` (a list of schema changes he sorts into "metadata
only", "rewrites files" and "refused" for a table whose settings he
can switch; goal: all sorted for both settings); `evo-write` (an
incoming batch with an extra column, a missing one and a wider type
against the table under enforcement and under merge: accepted,
changed or refused, with the new metadata; goal: a batch that is
refused under both); `evo-clients` (table features he switches on
against four clients of stated reader and writer versions: who can
still read and write; goal: the features that leave every reader
working).
Calculations: which rows read as NULL after an added column; the
bytes a "metadata only" change writes against a rewrite; the minimum
reader version or feature set after a list of changes; values a query
returns under each matching rule.
Next: the other design.

## 8. designs.rs · `lakehouse.designs` · prefix `ice-` · "Delta against Iceberg: the same idea, two designs"

Cover: both keep the list of files in metadata and swap it atomically;
they differ in the shape of the metadata and in where the swap
happens; Iceberg, from its specification: a catalogue holds, for each
table, a pointer to the current metadata file; the metadata file
(JSON) holds schemas, partition specs, and a list of snapshots; a
snapshot points to a manifest list; the manifest list names manifests
with a summary of the partition values each covers; a manifest names
data files with their partition values and column statistics; a
commit writes new files at every level it changed and then asks the
catalogue to move the pointer from the metadata file it read to the
new one, which the catalogue does only if the pointer has not moved:
compare-and-swap in the catalogue; Delta again in the same terms: a
numbered sequence of commits in the table's own directory, the swap
done by the object store's create-if-absent, state by replay from a
checkpoint; what follows from the shapes: who needs a catalogue
service to commit at all; how a query is planned (prune manifests by
the manifest list's summaries, then files by the manifests, against
filtering the checkpoint's `add` actions); what a commit costs to
write; how each expires history (snapshot expiry against `VACUUM` and
log retention); partitioning: Iceberg's hidden partitioning, where the
table knows that it is partitioned by `day(started_at)` and a filter
on `started_at` prunes by itself, and partition specs that change over
time, against Delta's explicit partition columns, generated columns
and clustering; row-level changes in each (the lesson on deletes, by
name); Hudi in one short paragraph as the third of the family and what
it was built for; where things stand, stated with dates and sources
and nothing from memory: reading one format's tables through the
other's metadata (Delta's UniForm, from the Delta or Databricks
documentation), what Iceberg's format version 3 added, the REST
catalogue specification, Unity Catalog; the honest conclusion: the
files are Parquet either way, the engines he uses decide, and the
catalogue is where tables are really tied to a vendor.
Figures, for example: `ice-tree` (an Iceberg table as its tree:
pointer, metadata file, manifest list, manifests, data files; he
presses a node to read it, and runs a query with a filter: the nodes
fetched light up and are counted, beside the same table as a Delta log
with its checkpoint and the objects fetched there; sliders for files
and commits; goal: a table shape for which one design plans with a
tenth of the other's bytes); `ice-commit` (two writers under each
design, stepped: files written, the swap attempted, the loser's retry;
goal: say for each design which single request decides the winner);
`ice-hidden` (the same table declared with an explicit `dt` column
and with a day transform on `started_at`, and three ways to write the
filter: partitions scanned for each; goal: the filter that scans
everything under one declaration and one day under the other);
`ice-expire` (snapshots, manifests and data files over a month and a
retention he sets: what expiry deletes in each design; goal: the files
shared by the two newest snapshots).
Calculations: objects fetched to plan a query in each design for
stated sizes; files a commit writes in each; manifests pruned by a
filter; the partition a timestamp falls in under a transform.
Next: the lab, a real table's log read and replayed at a terminal.

## Lab. lab.rs · `lakehouse.lab` · "Read a table's log"

(Follow `brief-lab-data.md`.) Material: `learn/labs/lakehouse/`.

Part one, with files and `python3` (standard library only),
everything run here by you: the material holds a small table's
directory: a `_delta_log` of about a dozen commit files that follow
the protocol field for field (an initial `protocol` and `metaData`,
appends, an overwrite of one partition, a delete done by rewriting a
file, a compaction with `dataChange` false, a schema change that adds
a column, a `txn` action), and the data files they name as small CSV
stand-ins with a note in the README that a real table holds Parquet
(or real Parquet written by the File formats lab's writer, if you can
take it over cleanly: say which you did); plus two short scripts he
reads before running: `replay.py` (the live files, row count and
schema at a version) and `commit.py` (create the next commit only if
it does not exist). Steps: (1) list the log, read commit 0 with
`python3 -m json.tool` and name each action; (2) replay to version 3
by hand on paper, then with the script; (3) find the commit that
removed a given file and say what kind of operation it was from
`commitInfo` and the actions; (4) time travel: the row count at three
versions, predicted first; (5) two writers: run `commit.py` twice for
the same version from two terminals and see one fail (the script uses
an exclusive create; say in the step which system call that is and
which object-store request plays its part); then make the loser re-read
and retry as the next version; (6) skipping: from the `stats` of the
`add` actions, which files a predicate needs, by hand and then with
the script; (7) a vacuum, dry: which files no version of the last n
needs; then delete them and show that an old version no longer reads;
(8) write a checkpoint with the script (as JSON, with a note that the
real one is Parquet) and count what a reader now fetches.

Part two, on his own machine with the `deltalake` Python package
(delta-rs: no Spark needed) and optionally DuckDB; nothing of it can
be run here: write it from the documentation of a named version, keep
to plainly documented calls, show no output you did not see. (9)
create a table from a small pyarrow table or pandas frame, append
twice, overwrite once, delete some rows, and read `_delta_log` after
each with the tools of part one; (10) `history()`, a load of an older
version, and a restore; (11) compact and vacuum (dry run first), and
find the `dataChange` flag in the commit; (12) optional: the same
table read in DuckDB, or on Databricks `DESCRIBE HISTORY` and
`DESCRIBE DETAIL` on a table of his own, with the list of things to
find. Say in a text step that part one's log was written by hand from
the protocol and part two's by a real writer, and ask him to compare
a commit of each.
Next: the build.

## Build. build.rs · "A transaction log with time travel"

(Follow `brief-build-data.md`.) Starter `learn/builds/table-log/`,
reference `learn/builds/.reference/table-log/`, build id `txlog`.
Standard library only, no `unsafe`. A table format in the manner of
Delta over a pluggable object store. Commit files are JSON with
Delta's action names and fields (`add`, `remove`, `metaData`,
`protocol`, `commitInfo`, `txn`), so that his log reads like a real
one; because JSON is not the subject and there is no dependency to
lean on, the starter ships a complete small JSON module of yours
(parser and writer, tested, clearly marked as given), and the README
says plainly that compatibility with real Delta readers is not claimed
(data files here are opaque to the log; the tests use small row files
through a trait). About seven or eight milestones:
1. the object store: a trait with get, list by prefix in order,
   delete and put-if-absent, implemented over a local directory (an
   exclusive create or a hard link, with the reason in the
   documentation) and, given in the starter for tests, an in-memory
   store that can be told to fail or to pause at a chosen request;
2. actions and commits: build, write and parse a commit file; the
   twenty-digit names; errors for a malformed log, never a panic;
3. snapshots: replay to the state at any version (live files,
   metadata, protocol), by version and by timestamp; a reader keeps
   its snapshot while commits go on;
4. transactions with optimistic concurrency: a transaction records
   what it read and what it adds and removes; commit tries the next
   version; on losing it re-reads the missed commits, applies the
   conflict rules of the lesson (blind appends pass; a delete against
   a file that was removed, or an append into what a transaction read,
   does not), and retries or fails with a typed error; tests race many
   threads and also drive exact interleavings through the pausing
   store;
5. checkpoints: every k commits the state is written as one file and
   a pointer to it updated; a reader loads from the newest checkpoint
   and the commits after it, and a test shows it equals a full replay
   at every version while fetching a bounded number of objects;
6. row-level changes: delete and update by predicate, copy-on-write
   (rewrite the files that hold a match and only those, using each
   file's statistics to skip the rest);
7. maintenance: compaction that packs small files to a target size
   with `dataChange` false and survives a concurrent append, and
   vacuum with a retention that never removes a file any retained
   version needs (the clock is passed in);
8. idempotent writers: the `txn` action, so that a writer that retries
   a batch it already committed adds nothing (the tie to
   `streaming.exactly`).
Tests are deterministic apart from the thread races, which assert
only what must hold for every interleaving (versions without gaps, no
lost or doubled file, every commit either whole or absent). A small
binary lets him use it by hand on a directory (`table-log init`,
`append`, `delete`, `history`, `files --version`, `optimize`,
`vacuum`).
Measures (he predicts first): commits a minute and retries with 1, 2,
4 and 8 writers appending at once; the time to load the newest
snapshot at 10 000 commits with and without checkpoints; bytes
written to delete one row from a table of large files; the storage
held by history after a day of hourly rewrites at two retentions. The
course's `mod.rs` calls the build "A transaction log with time
travel"; keep the title.
