# Assignments: "Streaming and logs" (course id `streaming`)

Nine lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
default, setting name and formula yourself against a primary source:
the Apache Kafka documentation of ONE named version (the latest
released; give every default with it), the Structured Streaming guide
of one named Spark version, the Apache Flink documentation of one named
version, the papers of the reading list (Kreps's essay on the log, the
Dataflow Model, the paper on asynchronous barrier snapshots), the
Debezium and PostgreSQL documentation for change data capture, and
Databricks' or Microsoft's documentation for what is theirs (say so).
Where an outline and a source disagree, the source wins; say so in
your report.

This is the fourth course of the stage "Data systems". He has consumed
from a queue or an event hub through somebody else's connector and has
run a Structured Streaming job without knowing what its checkpoint
holds. Do not assume he has run Kafka or Flink. The courses before
this one are "File formats and memory layout", "Query execution" and
"Distributed dataflow" (`crates/learn-content/src/{formats,query,dataflow}/`;
the last two are being written beside you: lean on their topics by
name, do not quote their text). After this course he can say what a
log guarantees and what an acknowledged write means, compute a
windowed result with event time and watermarks by hand, say what
exactly-once covers and costs, and he has written a log and a stream
processor on it.

There is no Kafka, Flink, Spark, Java or Docker on this machine and
nothing may be installed. So every behaviour of those systems comes
from documentation, every command for them is listed in your report
under "not run", and output you show follows the documentation's own
examples. What you CAN compute, compute: a figure that models a log, a
replica set, a watermark or a checkpoint runs its own rules, stated in
its caption, and those rules are the documented ones.

Files are `crates/learn-content/src/streaming/<file>.rs`; lesson ids
are `streaming.<name>` (`Lesson::new("streaming", "<name>", ...)`).

The running example is the stage's, now alive: every check-in at a
station gate is an event `{trip_id, card_id, station_id, event_time,
kind}` produced to a topic `checkins` the moment the gate's controller
has a connection, which is usually at once and sometimes minutes late
(a gate in a tunnel, a bus that uploads at the depot). The standing
questions: check-ins a station for every five minutes; a card's
sessions; an alert when a station's count jumps. Use it where it fits;
use another where it does not.

## 1. log.rs · `streaming.log` · prefix `log-` · "The log: append-only, ordered, replayable"

Cover: the log as a data structure: records appended at the end, each
given the next offset, never changed, read by position; what follows
from so little: order is total within a log, a reader is only a
number, many readers cost nothing, a reader can stop and return or
start again from the beginning (replay), and a write is the cheapest
there is; how this differs from a queue that deletes on acknowledgement;
why sequential appends and reads are fast: the tie to the lessons on
the page cache and on storage rates, and sending file bytes to a socket
without copying them through the process (`sendfile`: Kafka's design
section describes it; quote it); the log on disk as Kafka lays it out,
with settings and defaults from the broker configuration page:
segment files (`log.segment.bytes`), a sparse offset index
(`log.index.interval.bytes`) and how an offset is found (binary search
in the index, then a short scan), a time index; records travel and are
stored in batches, and a batch is compressed as a whole
(`compression.type`; the tie to `formats.compression`); the producer's
two knobs for throughput against delay (`batch.size`, `linger.ms`,
with defaults); retention: by time (`log.retention.hours`) or size
(`log.retention.bytes`), enforced by deleting whole old segments, so a
reader that is too far behind loses data and is told so; compaction
(`cleanup.policy=compact`): keep the last record of every key, a
record with a null value as a tombstone, and the idea that a compacted
log is a table; where he has met logs without the name: a database's
write-ahead log, a Delta table's commit log (the next course), Azure
Event Hubs (which speaks Kafka's protocol: from Microsoft's
documentation), Kinesis.
Figures, for example: `log-read` (one log, a producer and three
readers at their own offsets; he appends and advances each; retention
removes the oldest segment; goals: a reader that replays from the
start; a reader that falls off the end of retention); `log-seek`
(segments with their base offsets and a sparse index he can read; he
looks up an offset and the figure counts the index probes and the
bytes scanned; goal: find the record with the fewest reads);
`log-compact` (a keyed log before and after cleaning, which he runs;
tombstones included; goal: predict the survivors); `log-batch`
(batch size and linger against records a second and the delay of one
record from a stated model at a stated arrival rate; goal: the least
delay that still fills batches).
Calculations: bytes a day from a rate and a record size; segments
retained; index entries for a segment; probes to find an offset; the
delay a record waits for its batch.
Next: many logs and many readers.

## 2. groups.rs · `streaming.groups` · prefix `grp-` · "Partitions, offsets and consumer groups"

Cover: one log on one machine has a ceiling, so a topic is P
partitions, each a log of its own; order holds within a partition and
nowhere else, which makes the choice of key the choice of what stays
in order; how a record finds its partition (a hash of the key modulo
P; what the Java client does with a null key: from the producer
documentation of the version you name); what changing P does to that
mapping; hot keys make hot partitions (the tie to `dataflow.skew`); a
consumer group: the partitions of a topic are divided among the
members so that each partition has one reader in the group; the most
members that can work is P; another group reads the same topic
independently; rebalancing when a member joins, leaves or stops
answering (`session.timeout.ms`, `max.poll.interval.ms`, with
defaults), what stops while it happens, and the cooperative protocol
in a sentence; where a group remembers its place: committed offsets in
an internal topic; when to commit decides the guarantee: commit before
processing and a crash loses records (at most once), commit after and
a crash repeats them (at least once); auto-commit
(`enable.auto.commit`, `auto.commit.interval.ms`) and what it
therefore gives; `auto.offset.reset` for a group with no committed
offset; lag: the log's end offset less the committed offset, per
partition, and as time; sizing: partitions from the throughput wanted
and what one consumer handles, with the costs of too many; how
Structured Streaming differs: it keeps its offsets in its checkpoint
and does not commit to a group (from the Kafka integration guide).
Figures, for example: `grp-route` (keys hashed for real into P
partitions he sets: the records of one card stay in order, and the
bars show how even the partitions are; he changes P and sees which
keys move; goal: a P at which no key moved from the layout before);
`grp-assign` (members join and leave a group: the assignment after
each rebalance, an idle member once there are more members than
partitions; goal: every partition owned and no member idle);
`grp-commit` (a consumer loop of poll, process, commit in the order he
chooses, with a crash he places: records lost or repeated; goals: lose
one; repeat one); `grp-lag` (a day's arrival curve with a peak against
consumers × rate: lag over time; goal: lag back to zero by a stated
hour with the fewest consumers).
Calculations: the partition of a key with small numbers; consumers
needed for a rate; lag in records and in minutes; records repeated
after a crash given the commit interval; partitions for a target
throughput.
Next: what it means that a write was acknowledged.

## 3. replication.rs · `streaming.replication` · prefix `rep-` · "Replication and what an acknowledged write means"

Cover: a partition has a leader and followers on other brokers; the
followers fetch from the leader like consumers; the in-sync replicas
(the ISR) and what puts a follower out (`replica.lag.time.max.ms`);
the high watermark: the offset up to which every in-sync replica has
the record, and consumers are shown nothing beyond it; the producer's
`acks`: 0, 1 and all, and what each has promised when the call
returns; `min.insync.replicas`, and the usual setting of three
replicas, a minimum of two and `acks=all`: which failures lose nothing
and which stop writes; the table of loss: for each setting and each
failure (leader dies before followers fetched; leader and one follower
die; the last in-sync replica dies and an out-of-sync one is the only
candidate: `unclean.leader.election.enable` and its default), say
whether an acknowledged record can be lost; why Kafka does not flush
every write to disk and what it relies on instead (from its design
documentation; and the correlated failure this does not survive);
latency: with `acks=all` a write waits for the slowest in-sync
follower; a retry after a lost acknowledgement duplicates the record,
unless the producer is idempotent (`enable.idempotence` and its
default in the version you name: a producer id and a sequence number
per partition let the broker drop the repeat); leader epochs and
truncation in a paragraph: a returning old leader cuts off what was
never committed; the controller and its Raft quorum in a paragraph
(KRaft), with the contrast: a majority quorum needs 2f + 1 machines to
survive f failures, the ISR scheme f + 1.
Figures, for example: `rep-isr` (three replicas' logs side by side
with their ends and the high watermark; he produces, lets followers
fetch, and kills brokers; the `acks` setting is a pick; the
acknowledged records are marked; goals: lose an acknowledged record
with `acks=1`; reach a state in which `acks=all` refuses writes);
`rep-table` (replicas, minimum in sync and brokers down: can it be
written, can it be read, can acknowledged data be lost; goal: the
cheapest setting that survives one failure with no loss and stays
writable); `rep-wait` (follower fetch delays he sets: the time until
the acknowledgement under each `acks`, and the follower that leaves
the ISR when it lags too long); `rep-retry` (an acknowledgement lost
on the way back and the producer's retry, with idempotence off and on:
the log's content and the sequence numbers).
Calculations: failures survived for given settings; the
acknowledgement delay from follower delays; machines for f failures
under each scheme; the high watermark from three log ends.
Next: time.

## 4. time.rs · `streaming.time` · prefix `wm-` · "Event time, processing time and watermarks"

Cover: every event has two times: when it happened (event time, set at
the gate) and when the system sees it (processing time); the gap
between them is not constant: a gate in a tunnel, a depot upload, a
consumer that was down for an hour and now reads the backlog at full
speed; questions about the world ("check-ins at Utrecht Centraal
between 08:00 and 08:05") are about event time, and answering them
from arrival time gives results that change with the pipeline's
health; in event time the hard question is completeness: when has the
system seen everything up to 08:05? It cannot know; a watermark is its
estimate: a time T with the claim that events older than T are no
longer expected; the common heuristic: the largest event time seen,
less a fixed allowance (Spark's `withWatermark("event_time", "10
minutes")`, Flink's bounded out-of-orderness: names and semantics from
the documentation); what the allowance trades: too small and late
events are dropped, too large and every result waits and state is kept
longer; an operator with several inputs or partitions takes the
minimum of their watermarks, so one silent partition holds everything
back (Flink's idleness setting; say what Spark does, from its guide);
Spark's micro-batches: the watermark is computed from the data of a
batch and applies from the next, so an event later than the rule may
still be counted, and the guide says exactly what is guaranteed: quote
it; the vocabulary of the Dataflow Model in a paragraph (what is
computed, where in event time, when in processing time, how
refinements relate) and processing-time triggers.
Figures, for example: `wm-plane` (events as points on event time
against processing time, with a share of late ones he sets; the
watermark as a line whose allowance he slides; points under the line
are late and counted; goal: under 1% late with the smallest
allowance); `wm-step` (events arrive one at a time, he presses "next";
the maximum event time, the watermark and the open five-minute windows
update; goal: predict, three times, whether the next event is
accepted); `wm-min` (three partitions with their own watermarks and
the operator's as their minimum; he silences one partition and
switches an idle timeout on; goal: get the operator's watermark moving
again); `wm-batch` (Spark's rule batch by batch: the watermark used by
a batch against the one it computes; goal: an event that is late by
the allowance and is still counted).
Calculations: a watermark from a maximum and an allowance; whether an
event is late; the delay of a window's result; the minimum over
inputs; the share of events lost for a lateness distribution given as
numbers.
Next: windows.

## 5. windows.rs · `streaming.windows` · prefix `win-` · "Windows, late data and state"

Cover: an unbounded stream is aggregated over windows; the three
kinds: tumbling (fixed, no overlap), sliding or hopping (a size and a
slide; an event belongs to size ÷ slide windows), session (a gap of
inactivity closes it; windows merge when a late event bridges two);
what the engine keeps: for every key and every open window an
aggregate, so state is keys × open windows × entry size, and a window
is open until the watermark passes its end; when a result comes out:
once, when the window closes (Spark's append mode), or again at every
change (update mode), or the whole table every time (complete mode):
the three output modes and what each asks of the sink, from the
Structured Streaming guide; late events: dropped once the watermark
has passed (Spark), or accepted for an allowed lateness and the result
corrected, or sent to a side output (Flink: names from its
documentation); joining two streams: every row must wait for possible
partners, so without a time bound and watermarks on both sides the
state grows for ever; the guide's conditions for a stream-stream join
to clean up, stated exactly; dropping duplicates with a watermark;
arbitrary state for what windows cannot express (name the API of the
Spark version you use, from its guide); the same windows written in
PySpark (`groupBy(window("event_time", "5 minutes"), "station_id")`,
`session_window`), from the documentation and listed as not run.
Figures, for example: `win-assign` (a card's events on a time line; he
picks the kind of window and its size, slide or gap; the windows are
drawn with their counts; goals: a sliding window in which one event
counts three times; a gap that gives exactly three sessions);
`win-state` (keys, window size, slide, allowance and entry size
against the entries and bytes held, from the rule above; goal: under a
memory budget with the largest allowance); `win-late` (a window's
result under append and update mode as events and the watermark
advance, with one late event he can place before or after the window
closes: what is emitted and when; goal: a late event that changes an
already emitted result, and one that is dropped); `win-join` (two
streams and a time-bounded join: the rows each side must keep for a
bound and two allowances; goal: the least state that still matches a
stated pair).
Calculations: the windows an event belongs to; state entries; when a
window's result is emitted; sessions from a list of times and a gap;
rows buffered by a join.
Next: surviving a crash.

## 6. state.rs · `streaming.state` · prefix `ckpt-` · "State, checkpoints and recovery"

Cover: a stateful stream job is its state plus its position in the
input, and a recovery is only right if both are restored to the same
moment; Structured Streaming's way, from its guide and the checkpoint
directory it describes: a micro-batch first writes the offsets it will
read to the `offsets` log, processes, updates the state store as a new
version, writes the output, then records the batch in `commits`; after
a crash the last planned batch is run again with the same offsets, so
the state is right if the processing is deterministic; the state
store: versions per batch, the default provider against the RocksDB
provider and its changelog checkpointing (names and settings from the
guide); what may and may not change between restarts from one
checkpoint (the guide's list: the number of shuffle partitions is
fixed by the first run, among others); Flink's way, from its
documentation and the paper: checkpoint barriers flow with the
records; an operator with several inputs waits for the barrier on each
(alignment) and then snapshots its state, asynchronously; the
checkpoint is complete when every operator has acknowledged; recovery
restores every state and rewinds the sources to the offsets stored in
it; the interval as a trade: short costs throughput, long costs replay
after a failure (work the arithmetic); state backends: on the heap or
in RocksDB on local disk with incremental checkpoints, and why state
far larger than memory needs the second; what a large state does to
checkpoint time and to restart time; savepoints and upgrading a job
whose state has a schema; local disks of workers are not durable, so
checkpoints go to object storage (the tie to `formats.storage`).
Figures, for example: `ckpt-barrier` (two sources, a join and a sink,
with records and barriers moving as he steps; the join buffers one
input until the other's barrier arrives; each snapshot's content is
shown; goal: say, before the last step, what the join's snapshot
holds); `ckpt-crash` (a time line of checkpoints and a crash he
places: state restored, offsets rewound, the records processed twice
counted; goal: the crash that repeats the most work); `ckpt-interval`
(checkpoint cost, failure rate and the interval against lost
throughput plus expected replay; goal: the interval with the least
total); `ckpt-batch` (Spark's four steps of a micro-batch with a crash
between any two: what the directory holds and what the restart does;
goal: the crash after which output is written twice unless the sink
copes).
Calculations: records replayed after a crash; expected replay for an
interval and a failure rate; checkpoint size from keys and entry size;
restart time from state size and a download rate.
Next: exactly once.

## 7. exactly.rs · `streaming.exactly` · prefix `eo-` · "Exactly once: what it means and what it costs"

Cover: three promises about a record's effect: at most once, at least
once, exactly once; no system delivers a message exactly once over a
network that can lose an acknowledgement; what is achievable is that
each record's effect on the state and on the output counts once, by
combining three things: a source that can be replayed from a known
position, state that is restored consistently with that position (the
last lesson), and a sink that is idempotent or transactional; the
idempotent sink: writing the same thing twice leaves one result
(upsert by key; overwrite a file of a deterministic name; a table that
remembers the last batch it took: Delta's idempotent writes in
`foreachBatch` with `txnAppId` and `txnVersion`, from its
documentation; Spark's file sink and its `_spark_metadata` log); the
transactional sink: output is staged and becomes visible atomically
with the checkpoint: two-phase commit, stepped through with a crash at
each point, as Flink's sinks do it (names from its documentation);
Kafka's transactions, from its documentation: `transactional.id`,
producer epochs that fence a zombie, writing output and input offsets
in one transaction, the commit marker in the log, and a consumer with
`isolation.level=read_committed` that reads only up to the last stable
offset; the cost: output appears only at a commit, so latency is at
least the commit interval; throughput and complexity; what none of it
covers: an effect outside the system (an e-mail, an HTTP call, a
charge) unless that system is idempotent itself, non-deterministic
processing, duplicates that arrived as different records from
upstream; the practical default for his work: at least once plus an
idempotent sink, and a key that identifies an event for good.
Figures, for example: `eo-pipe` (a source, a counter and a sink; he
picks the sink's kind and where the crash falls; the output after
recovery is shown record by record; goals: a duplicate with a plain
sink; no duplicate with the same crash and an idempotent one);
`eo-2pc` (a coordinator and two participants stepped through prepare
and commit, with a crash he places: what each recovers to; goal: the
one crash point after which a participant must wait for the
coordinator); `eo-txn` (a partition's log with records of two
transactions and their markers: what a `read_committed` and a
`read_uncommitted` consumer have seen at each moment; goal: an
aborted record that one of them read); `eo-delay` (the commit interval
against the delay of an output and the overhead; goal: the interval
that meets a stated delay).
Calculations: the delay a transactional output adds; duplicates after
a crash with at-least-once; records held back behind an open
transaction; which of several sinks are idempotent.
Next: when the input is faster than the job.

## 8. backpressure.rs · `streaming.backpressure` · prefix `bp-` · "Backpressure"

Cover: when a producer is faster than its consumer there are three
things to do with the difference: keep it (a buffer, which is memory
until there is none), drop it, or slow the producer; backpressure is
the third, and a pipeline without it has chosen one of the other two
without saying; the log changes the picture: consumers pull, the log
is the buffer, and overload shows as lag, bounded by retention (the
first lessons); inside a job: bounded buffers between operators and a
sender that may only send what the receiver has room for (Flink's
credit-based flow control, from its documentation; TCP's receive
window as the same idea: the tie to the lesson on networking); the
pressure travels upstream, so the operators before the slow one look
blocked and the slow one itself looks busy: how Flink's web UI shows
that (names of its indicators from the documentation); Structured
Streaming: a batch that takes longer than its trigger interval, the
rate limits (`maxOffsetsPerTrigger`, `maxFilesPerTrigger`), and the
two numbers of its progress report to compare
(`inputRowsPerSecond`, `processedRowsPerSecond`); the arithmetic every
on-call engineer needs: a backlog B, an arrival rate λ and a capacity
μ catch up in B ÷ (μ − λ), and never if μ is not above λ; why running
near full capacity is slow even without a backlog: a single-server
queue's waiting time grows as 1 ÷ (μ − λ) (state the model and its
assumptions); what to do: scale out as far as the partitions allow,
remove the slow operator's cause (a skewed key, a Python UDF, a slow
sink called once a row), shed load deliberately; the same in his own
code: a bounded channel (the tie to the lessons on threads and on
async).
Figures, for example: `bp-chain` (three operators with rates he sets
and bounded buffers between them, simulated step by step: buffers
fill, the source slows; each operator shows busy, blocked or idle;
goal: name the bottleneck from the indicators alone, in two different
set-ups); `bp-lag` (a day's arrival curve with a morning peak against
a capacity he sets: lag in records and minutes over the day; goals:
lag gone by 10:00 with the least capacity; a capacity at which it is
never gone); `bp-queue` (utilisation against the mean wait from the
stated queue model; goal: the utilisation at which the wait is ten
service times); `bp-credit` (a sender and a receiver with credits: he
grants and consumes; the sender stops at zero; goal: a steady state
with no buffer over its bound).
Calculations: the time to clear a backlog; the capacity for a
deadline; the wait at a utilisation; the memory an unbounded buffer
needs after an hour; partitions that cap the scale-out.
Next: a database as a stream.

## 9. cdc.rs · `streaming.cdc` · prefix `cdc-` · "Change data capture: a database as a stream"

Cover: a database already keeps a log of every change, its write-ahead
log, to survive a crash and to feed replicas; change data capture
reads that log and publishes each committed row change as an event;
against the alternative he probably runs today, a query every few
minutes for rows with a newer `updated_at`: that misses deletes,
misses the states between two polls, loads the source, and depends on
a column somebody must maintain; how it is done, from the PostgreSQL
and Debezium documentation of named versions: logical decoding and a
replication slot in PostgreSQL (and the binlog in MySQL, in a
sentence), a connector that first takes a consistent snapshot and then
follows the log, one topic a table, the row's primary key as the
record key so that the changes of a row stay in order (the tie to the
lesson on partitions); the shape of an event: the row before and
after, the operation (create, update, delete, and read for the
snapshot), the source's position and time: quote Debezium's field
names; a delete as an event followed by a tombstone, and what
compaction then does (the tie to the first lesson); the duality: a
table is what you get by applying its change log, and the log is what
you get by recording the table's changes; applying changes downstream:
events arrive at least once and, across partitions or after a retry,
not always in order, so the apply step must keep only the latest
change of each key in a batch and must never let an older change
overwrite a newer one (compare the source position); the `MERGE` into
a Delta table that does it, and Databricks' own statement for it
(named from its documentation, with the name it has in the version you
cite); schema changes arriving in the stream; the operational danger
to know before he ever enables it: a replication slot whose consumer
is down keeps the write-ahead log from being removed, and the source
database's disk fills (PostgreSQL's documentation says so: quote it,
and name the setting that limits it); the outbox pattern in a
paragraph; Delta's change data feed as the same idea one layer up.
Figures, for example: `cdc-events` (a small table and a few SQL
statements he runs in the order he likes: the change events each
produces, with before and after; goal: a sequence that ends in a
tombstone); `cdc-apply` (a batch of change events applied to a target
table, in order or shuffled, with and without the comparison of
positions and the reduction to the latest per key: the target against
the source; goals: a wrong target from the naive apply; the right one
under the same shuffle); `cdc-poll` (the same changes seen by a poll
every five minutes on `updated_at` and by the log: what the poll never
saw; goal: a history in which the poll misses three things);
`cdc-slot` (a consumer that stops, the log kept for it growing at a
rate he sets against the free disk: hours until the source is full,
and the limit setting switched on; goal: survive a weekend).
Calculations: events produced by a set of statements; the latest per
key in a batch; hours until a disk fills; the changes a poll misses;
the bytes of a topic that keeps full row images.
Next: the lab, a log built and broken at a terminal.

## Lab. lab.rs · `streaming.lab` · "Build and break a log"

(Follow `brief-lab-data.md`.) Material: `learn/labs/streaming/`.

Part one, with the lab's own programs, everything run here by you: a
small Rust crate outside the workspace with no dependencies (it may
carry its own short CRC-32 routine) that keeps a log the way the first
lesson describes: (1) `append` writes length-prefixed, checksummed
records to segment files of a small fixed size with a sparse index
beside each; he appends, lists the directory and reads a segment with
`xxd`; (2) he finds a record by offset by hand, from the index and the
segment, then checks with `read --offset`; (3) two readers keep their
offsets in files of their own: one is stopped and catches up, one
starts from zero and replays; (4) retention deletes the oldest
segment while a reader still points into it: what the reader is told;
(5) a torn write: a flag makes the writer stop in the middle of a
record (by returning early, not by crashing); on the next start the
log finds the bad checksum, cuts the tail off and says so: he predicts
how many records survive; (6) durability against speed: append 10 000
records with a flush to disk after each, after each batch of 100, and
never, and compare (the question asks for the order and the reason,
not for his numbers); (7) compaction of a keyed log, predicted first;
(8) keys hashed into three partition directories: order within a key,
none across.

Part two, with Kafka on his own machine: nothing of it can be run
here; write it from the quick start and the tool documentation of the
Kafka version you name, show no output you did not see, and ask
questions whose answers follow from the mechanism. He needs Docker (or
a Java runtime and the download: say both, as the quick start does).
(9) start one broker from the official image and create a topic with
three partitions; (10) produce keyed records with the console producer
and consume them with two consumers in one group: which consumer gets
which key, and what happens to order; (11) stop one consumer and watch
the group rebalance; describe the group and read the lag column; (12)
reset the group's offsets to the beginning and replay; (13) look into
a segment with the log dump tool and find a batch, its base offset and
its compression. Say in a text step what one broker cannot show
(replication and leader failure) and that the lesson's figure is where
those are tried.
Next: the build.

## Build. build.rs · "A log like Kafka's, and a stream processor on it"

(Follow `brief-build-data.md`.) Starter `learn/builds/stream-log/`,
reference `learn/builds/.reference/stream-log/`, build id `log`.
Standard library only, no `unsafe`. A library (no network: say in the
README that the broker's protocol is left out and why) in two halves.
About seven milestones:
1. records and batches: a binary format of his own, documented in the
   lib, with a length, a CRC-32 (he writes the routine; give the
   check value of the standard test string in a test), a timestamp, a
   key and a value; encode, decode, and errors for every way a batch
   can be damaged;
2. a segmented log: append returns the offset; segments roll at a
   size; a sparse index beside each segment; read from any offset
   with a bounded number of bytes scanned (a test counts them through
   an I/O wrapper);
3. recovery: open after a torn or corrupted tail (the tests cut and
   flip bytes at every position of the last batches) truncates to the
   last good batch and rebuilds a missing or stale index; a flush
   policy (every append, every n, never) behind one setting;
4. topics: partitions chosen by a hash of the key, retention by size
   and by age (the clock is passed in, never read from the system in
   a test), and compaction that keeps the last record of each key and
   honours tombstones, while readers hold offsets into the log;
5. consumer groups: committed offsets kept in a log of their own,
   partitions assigned to members, a rebalance when one joins or
   leaves, and at-least-once consumption shown by a test that stops a
   member between processing and committing;
6. a stream processor over a group member: event-time tumbling
   windows per key with a watermark (largest event time less an
   allowance, the minimum over partitions), results emitted when a
   window closes, late events counted and dropped;
7. checkpoints: the processor's state and its input offsets written
   together and atomically (a temporary file and a rename: the tie to
   the lesson on committers), restored after a stop that the tests
   place at every step, with a sink that is told the checkpoint number
   so that it can refuse a batch it has already taken: the totals are
   exact after any single crash.
Tests are deterministic: time is a value passed in, failures are
injected through an I/O trait and never by killing or aborting
anything, every file lives under a directory the test creates and
removes. A small binary lets him use it by hand (`stream-log append`,
`read`, `groups`, `run-windows`).
Measures (he predicts first): appends a second under the three flush
policies; sequential read rate against his disk's (the tie to the
lessons on storage rates); the time to recover a log against the size
of its last segment; the processor's state entries against the window
and the allowance. The course's `mod.rs` calls the build "A log like
Kafka's, and a stream processor on it"; keep the title.
