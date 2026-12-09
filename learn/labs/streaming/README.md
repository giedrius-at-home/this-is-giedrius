# The streaming lab

The material of the lab "Build and break a log" in the course "Streaming
and logs": `minilog`, a log kept in a directory the way Kafka keeps one
partition, in three short Rust files with no dependencies. The lab lesson
in Learn says what to predict before each run and what to look for after
it. Its part two runs a real Kafka broker on your own machine.

## Setting up

The program needs Rust 1.85 or newer (`cargo`) and nothing else. Reading
the files byte by byte needs `xxd` (macOS and most Linux systems have it),
and checking a checksum by hand needs `python3`. Copy the folder out of the
repository, so the work is your own, and run everything from inside it:

```bash
cp -r learn/labs/streaming ~/streaming-lab
```

```bash
cd ~/streaming-lab
```

```bash
cargo build --release
```

Every command below is run as `cargo run -q --release -- <command> ...`;
`-q` keeps Cargo's own lines out of the output. If `cargo` answers that it
could not choose a version, the machine has a toolchain for the repository
only and no default one: `rustup default stable` sets one.

## The files

| File | What it holds |
| --- | --- |
| `src/lib.rs` | A record's bytes and its CRC-32, the check-ins the lab appends, and Kafka's `murmur2` hash of a key into a partition |
| `src/log.rs` | The log: segments, the sparse index, recovery on opening, finding an offset, retention and compaction |
| `src/main.rs` | The commands |

`cargo test` checks the CRC-32 against its standard check value and
`murmur2` against the cases of Kafka's own test of it.

## The log on disk

A log is a directory. Its segments are named after their base offset in 20
digits, `00000000000000000016.log`, each with an `.index` beside it, and
`segment.bytes` holds the segment size chosen when the log was created
(1 024 bytes unless `--segment-bytes` said otherwise). A record is, in
big-endian numbers:

| Field | Bytes |
| --- | --- |
| offset | 8 |
| size of the rest | 4 |
| CRC-32 of the bytes after it | 4 |
| key length, then the key | 2 + key |
| value length (-1 for a tombstone), then the value | 4 + value |

A check-in has a 9-byte key and a 33-byte value, so every record the lab
appends is 64 bytes and a segment of 1 024 bytes holds 16. The rules are
Kafka's, at a small size:

- A new segment starts when the next record would take the active one past
  `segment.bytes`.
- An index entry is 8 bytes: the offset less the segment's base (4 bytes)
  and the record's byte position (4 bytes). One is added before a record
  only when more than 256 bytes were appended since the last entry, the
  rule of Kafka's `log.index.interval.bytes` (4 096 there).
- Each time the log is opened, the active segment is checked record by
  record. At the first record that is torn or fails its checksum the
  segment is cut, and the cut is printed.

## The commands

| Command | What it does |
| --- | --- |
| `append DIR COUNT [--cards K] [--flush always\|never\|N] [--torn] [--segment-bytes B]` | Appends COUNT check-ins (card `offset mod K + 1`, K = 5 by default). `--flush` asks for the segment to be put on disk after every record, every N records, or never, and prints the time taken. `--torn` stops in the middle of the last record. `--segment-bytes` counts only when the log is created |
| `open DIR` | Opens the log (and so recovers it) and prints its segments and offsets |
| `read DIR --offset N [--max M]` | Finds offset N by segment, index and scan, says how, and prints M records from there |
| `consume DIR READER [--max M] [--reset none\|earliest\|latest]` | Reads up to M records (10) from the offset saved in `DIR/readers/READER`, then saves the next one. A new reader starts at the log start. If its offset was deleted, `--reset` decides: `none` (the default here) fails with exit status 1 |
| `retain DIR --segments N` | Deletes the oldest segments until N are left; never the active one |
| `tombstone DIR KEY` | Appends a record with KEY and no value |
| `compact DIR` | One pass of a cleaner over every segment but the active one: keeps the last record of each key; keeps tombstones |
| `table DIR` | Reads the whole log and prints the last value of each key, leaving out keys whose last record is a tombstone |
| `partition DIR COUNT [--partitions P] [--cards K]` | Appends COUNT check-ins to the logs `DIR/checkins-0` to `DIR/checkins-<P-1>`, each to the partition Kafka's producer would pick for its key |
| `keys --partitions P KEY...` | Prints the partition Kafka's producer picks for each key |
| `lines COUNT [--cards K] [--from N]` | Prints COUNT check-ins, from number N on, as `key,value` lines for Kafka's console producer |

The check-ins follow from their offset alone, so the same commands give
the same files, byte for byte, on any machine. Only the times printed by
`--flush` differ.

## Clean up

The lab writes small directories inside this folder; the flush test writes
about 2 MB. Remove them, and the build, when you are done:

```bash
rm -rf log keyed parts flush-* target
```
