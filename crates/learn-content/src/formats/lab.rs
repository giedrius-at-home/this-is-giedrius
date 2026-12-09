//! The lab: take real files apart at a terminal, byte by byte.
//!
//! Its material is under `learn/labs/formats`: five small Rust programs
//! with no dependencies (a generator of `trips` in three layouts, the
//! encodings printed in hex, the Parquet writer of the lesson "Parquet
//! from the footer up", a footer dump written from the Thrift rules, and
//! a reader that fetches only a query's byte ranges), and six Python
//! scripts for pyarrow 26.0.1 and DuckDB 2.0.1. Every output the lab
//! quotes came from running them on a 2-core ARM server, both parts; the
//! one call that needs NumPy, which that server does not have, is written
//! from the pyarrow 26.0.1 documentation and shows no output. The tests
//! below check the bytes the lab quotes against the lesson's file and
//! compute every answer from the mechanism.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

fn lab() -> Lesson {
    Lesson::new("formats", "lab", "Take a file apart", 90)
        .lab()
        .summary("Write one table as text, as rows and as columns and compress each, encode a column by hand, read a Parquet file from its footer down to a dictionary index, fetch only the bytes a query needs, then check it all with pyarrow and DuckDB: settings, statistics, skipped row groups and Arrow buffers.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own programs: a generator that writes the course's table `trips` three ways, a program that prints a column in Parquet's encodings, the small Parquet writer of *Parquet from the footer up*, a dump of a footer written from Thrift's rules, and a reader that fetches only the byte ranges a query needs. With them, `xxd`, `gzip` and `zstd` you will predict sizes, compress, decode by hand and read a Parquet file from its last byte backwards. The generator is deterministic, so your files will be the same as the ones quoted here to the byte; compressed sizes can differ a little with another version of `gzip` or `zstd`.

Part two opens the same files with **pyarrow 26.0.1** and **DuckDB 2.0.1**: is the file written by hand a real Parquet file, what do compression, the dictionary and the size of a row group do to a file, which row groups can a filter skip, and what are the Arrow buffers of a column.

Every output shown in both parts came from running the commands on a 2-core ARM server, with Python 3.14, gzip 1.14 and zstd 1.5.7. One call is the exception: `to_numpy()` needs NumPy, which that server does not have, so it was **written from the pyarrow 26.0.1 documentation and not run**, and it shows no output.",
        )
        .task(
            r#"**Get the lab and build it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/formats ~/formats-lab
```

```bash
cd ~/formats-lab
```

Read `README.md`: it lists every program and file. The programs need Rust 1.85 or newer. Then build and run the checks:

```bash
cargo test --release
```

The lines that matter:

```
test encode::tests::a_long_run_ends_a_packed_run ... ok
test encode::tests::the_encodings_follow_the_specification ... ok
test thrift::tests::what_is_written_reads_back ... ok
...
test the_parquet_file_is_the_lesson_s ... ok
test the_table_is_the_same_every_time ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.28s
```

The encoders are checked against the worked examples of Parquet's `Encodings.md` and a few of the course's own, and `the_parquet_file_is_the_lesson_s` checks that the lab's writer makes the 1 496 bytes of the lesson's `trips.parquet`, byte for byte. If `cargo` says it could not choose a version, the machine has no default toolchain: `rustup default stable` sets one. On a Mac, `gzip` and `xxd` are there and `zstd` comes with `brew install zstd`. From here on a program is run as `cargo run -q --release --bin` and its name; `-q` keeps Cargo's own lines out of the output."#,
        )
        .choice(
            "sizes",
            "Predict before the next task. Read `src/layouts.rs` first. `trips.rows` writes each journey's eight values one after the other; `trips.cols` writes every `trip_id`, then every `started_at`, and so on. Both write a number as its little-endian bytes, a string as a 4-byte length and its text, and a note as one byte (1 or 0) followed by the note when there is one. How do the two files compare?",
            &[
                "They are exactly the same size: the same bytes in another order",
                "`trips.cols` is smaller, because a column file stores the nulls of `note` in no place at all",
                "`trips.rows` is smaller, because a column file needs a length for each column",
                "`trips.cols` is larger, because each string column repeats its lengths",
            ],
            0,
            "Every value is written the same way in both, and nothing else is written: no header, no separator, no length of a column. So the two files are the same multiset of byte strings in two orders, and the same size to the byte: 12 828 193 bytes for 200 000 rows.

Count it from the widths. `trip_id`, `started_at` and `distance_km` are 8 bytes, `fare_cents` 4, `line` always 4 + 3, and the flag of `note` 1: 36 bytes a row, 7 200 000 bytes in all. The rest is the text of the stations, the card types and the few notes, with 4 bytes of length each. The column file does keep the flags of `note` apart from its text, and writes a null as the one flag byte, as the row file does. Parquet's definition levels are the way to make a null cost less than a byte.",
        )
        .task(
            r#"**One table, three layouts.** Read `src/table.rs`, the generator, and `src/bin/make.rs`. Then:

```bash
cargo run -q --release --bin make
```

```
200 000 rows from seed 2026, in the order they arrived

column        bytes in trips.cols
trip_id         1 600 000
started_at      1 600 000
station         3 086 671
line            1 400 000
fare_cents        800 000
distance_km     1 600 000
card_type       2 474 912
note              266 610
3 983 rows have a note

trips.csv           14 124 623 bytes
trips.rows          12 828 193 bytes
trips.cols          12 828 193 bytes
```

```bash
wc -c trips.csv trips.rows trips.cols
```

```
14124623 trips.csv
12828193 trips.rows
12828193 trips.cols
39781009 total
```

(On a Mac `wc` pads its numbers with spaces; the numbers are the same.) The two binary files are equal, as predicted. Check the widths against the column list: `line` is 200 000 × 7 bytes, `note` is 200 000 flag bytes and 3 983 notes. `station` is 3 086 671 bytes, 800 000 of them lengths, so a name averages 11.4 bytes.

The CSV is 10% larger, and not for the reason you might expect. Look at its first rows:

```bash
head -3 trips.csv
```

```
trip_id,started_at,station,line,fare_cents,distance_km,card_type,note
48001,2026-12-08T06:00:02.059487Z,Delft,L10,645,25.0,personal,
48002,2026-12-08T06:00:01.368738Z,Arnhem Centraal,L04,760,30.5,anonymous,
```

A comma is cheaper than a 4-byte length, and `48001` is 5 characters against 8 bytes. The time is what costs: 27 characters of text where the binary files have an 8-byte count of microseconds."#,
        )
        .choice(
            "sorted",
            "Predict before the next task. You write the same table again sorted by `station` (a stable sort: within one station the rows keep their order), as `by_station.cols`. Then you compress two of its columns with zstd, alone, and compare with the same columns of `trips.cols`. What happens?",
            &[
                "`station` shrinks to almost nothing, and `trip_id` grows: the ids no longer rise by one from value to value",
                "Both shrink: a sorted table compresses better in every column",
                "`station` shrinks and `trip_id` stays the same: a sort on one column does not touch the others",
                "Neither changes much: zstd finds the repeats wherever they are in its window",
            ],
            0,
            "Sorted, `station` is 64 long runs of one name, and an LZ codec writes a run as a copy that overlaps itself: 451 361 bytes become 1 418. But the rows moved, and `trip_id` moved with them. In arrival order the ids rise by one, and neighbouring values share all but their lowest byte. Sorted by station they jump about inside the 200 000, and zstd needs 337 484 bytes for them, where it needed 203 077.

That is *Skipping the data you do not need* in bytes: a file has one order, and sorting on one column disorders the others. Whether the file as a whole gains depends on which columns win and which lose, and the next task shows that it can go either way.",
        )
        .task(
            r#"**Compress the three files, then sort.** gzip and zstd at their default levels, each file in turn:

```bash
for f in trips.csv trips.rows trips.cols; do gzip -c $f | wc -c; done
```

```
3115805
2944147
2451793
```

```bash
for f in trips.csv trips.rows trips.cols; do zstd -c $f | wc -c; done
```

```
3152388
2920687
2523998
```

The column file shrinks most, by both codecs: 17% less than the row file with gzip, which holds the same bytes. Neither codec knows a column from a row; what changed is what lies near a value. In `trips.cols` a station name is followed by another name, a time by another time a little later, and a repeat is found a few bytes back. This is the measurement of *Rows against columns* again, on binary files. (On the CSV and the column file gzip edges out zstd at its default level, and on the row file zstd wins by less than 1%; zstd's higher levels, `zstd -19`, go well past both.)

Now the same table sorted by `station`:

```bash
cargo run -q --release --bin make -- sort=station
```

```bash
for f in by_station.csv by_station.rows by_station.cols; do zstd -c $f | wc -c; done
```

```
3295204
2532104
2234267
```

The rows and the columns shrank by 13% and 11%. The CSV **grew** by 5%. Take the columns apart to see why. `head -c` keeps the first bytes and `tail -c` the last ones, so these cut `trip_id` (the first 1 600 000 bytes) and `station` (the 3 086 671 bytes after the first 3 200 000) out of each column file:

```bash
head -c 1600000 trips.cols | zstd -c | wc -c
```

```bash
head -c 1600000 by_station.cols | zstd -c | wc -c
```

```bash
head -c 6286671 trips.cols | tail -c 3086671 | zstd -c | wc -c
```

```bash
head -c 6286671 by_station.cols | tail -c 3086671 | zstd -c | wc -c
```

```
203077
337484
451361
1418
```

Your prediction: `station` became nearly free and `trip_id` cost two thirds more. Now the same two fields of the CSV, cut out with `cut`:

```bash
cut -d, -f1 trips.csv | zstd -c | wc -c
```

```bash
cut -d, -f1 by_station.csv | zstd -c | wc -c
```

```
62968
598856
```

As text in arrival order the ids are a counter, `48001`, `48002`, ..., each line nearly the one before it, and zstd needed 62 968 bytes for 200 000 of them. Sorted, they cost 598 856. In the text file the ids lost more than the names gained (`cut -d, -f3` gives 391 003 and 1 197 bytes for `station`); in the binary files the names won. Which columns a sort helps and which it hurts is a question for each table, and the answer is cheap to measure before you choose. This does not undo *Compression*'s advice to sort before raising the level: that advice is about the encodings of the column you sort on, and the price is paid by the columns whose order the sort breaks."#,
        )
        .number(
            "business",
            "Decode on paper before the next task. Sixteen values of `card_type`, dictionary-encoded with the dictionary 0 anonymous, 1 bank card, 2 business, 3 personal, are written as hybrid runs at 2 bits:

```
03 40 aa 10 03
```

How many of the sixteen rows hold `business`?",
            4.0,
            "rows",
            "`03` is odd: a bit-packed run of 3 >> 1 = 1 group of eight values, in the next 2 bytes. `40` is `0100 0000`; read from the lowest bit up, two bits a value: 00, 00, 00, 01, so 0 0 0 1. `aa` is `1010 1010`: 10 four times, so 2 2 2 2. `10` is even: a run of 0x10 >> 1 = 8 copies of the next byte's value, 3.

So the rows are 0 0 0 1 2 2 2 2 3 3 3 3 3 3 3 3: three anonymous, one bank card, four business and eight personal. The eight equal values that end the column became a run of 2 bytes; the first eight, which hold four different values, were packed.",
        )
        .hint("An odd first byte starts groups of eight packed values, the first in the lowest bits. An even one starts a run: half of it is the count, and the next byte the value.")
        .task(
            r#"**Encodings by hand.** Read `src/encode.rs`: varints, bit-packing, the hybrid runs and DELTA_BINARY_PACKED, each a few lines, written from `Encodings.md`. The hybrid writer chooses its runs as parquet-java's does, as *Encodings* described: groups of eight, and a run-length run only for eight or more equal values that begin where a group begins. Now the sixteen values you decoded:

```bash
cargo run -q --release --bin encodings -- column=card_type sort=yes
```

```
card_type: the first 16 rows of trips, sorted
  anonymous, anonymous, anonymous, bank card, business, business, business, business, personal, personal, personal, personal, personal, personal, personal, personal

PLAIN: 196 bytes
  09 00 00 00 61 6e 6f 6e 79 6d 6f 75 73 09 00 00
  00 61 6e 6f 6e 79 6d 6f 75 73 09 00 00 00 61 6e
  6f 6e 79 6d 6f 75 73 09 00 00 00 62 61 6e 6b 20
  .. and 148 more bytes

dictionary: 4 entries, 50 bytes as PLAIN, so an index takes 2 bits
  0 anonymous
  1 bank card
  2 business
  3 personal
indices
  0 0 0 1 2 2 2 2 3 3 3 3 3 3 3 3

hybrid runs at 2 bits: 5 bytes in 2 runs
  03 | 40 aa                             bit-packed: 8 values
  10 | 03                                run-length: 8 times one value
```

Check your decoding against it. PLAIN starts with `09 00 00 00`, the length of `anonymous`, as in *Encodings*. Without `sort=yes` the same sixteen rows, in arrival order, make one bit-packed run of two groups, also 5 bytes: at sixteen values a sort cannot show what it does. At the whole table it can:

```bash
cargo run -q --release --bin encodings -- column=card_type rows=200000
```

```bash
cargo run -q --release --bin encodings -- column=card_type rows=200000 sort=yes
```

The lines that matter, first in arrival order, then sorted:

```
hybrid runs at 2 bits: 50 407 bytes in 446 runs
  7f | 14 2a 43 20 24 02 00 4b ..        bit-packed: 504 values

hybrid runs at 2 bits: 16 bytes in 4 runs
  cc d0 07 | 00                          run-length: 62 502 times one value
  f4 c1 01 | 01                          run-length: 12 410 times one value
  ba ca 04 | 02                          run-length: 37 533 times one value
  86 d8 0a | 03                          run-length: 87 555 times one value
```

In arrival order nearly all the runs are bit-packed, about 2 bits a value; each holds 504 values, 63 groups, because parquet-java ends a packed run there so that its header, `7f`, stays one byte. Sorted, the column is four runs, each a 3-byte varint and a byte of value: 16 bytes for 200 000 rows, where PLAIN takes 2 474 912. Last, a column that rises:

```bash
cargo run -q --release --bin encodings -- column=trip_id rows=200000
```

```
DELTA_BINARY_PACKED: 7 824 bytes
  header  80 01 04 c0 9a 0c 82 ee 05   128 deltas a block, 4 miniblocks, 200 000 values, the first is 48001
  block   02 | 00 00 00 00   minimum delta 1, miniblocks of 0, 0, 0, 0 bits
  block   02 | 00 00 00 00   minimum delta 1, miniblocks of 0, 0, 0, 0 bits
  .. and 1561 more blocks
```

Every delta is 1, so every block is its minimum delta, `02`, and four widths of 0: 5 bytes for 128 values, 1 563 blocks and a 9-byte header, against 1 600 000 bytes PLAIN. Try `column=started_at rows=200000`: the check-ins are up to 3 seconds late, in microseconds, and the miniblocks need 22 or 23 bits for that noise."#,
        )
        .choice(
            "physical",
            "Predict before the next task, where you read the footer of `trips.parquet` by hand. Its schema is a list of six `SchemaElement` structs. The second, the first column, is these 14 bytes:

```
15 04 25 00 18 07 74 72 69 70 5f 69 64 00
```

What do they say? (The physical types are numbered BOOLEAN 0, INT32 1, INT64 2, INT96 3, FLOAT 4; the repetitions REQUIRED 0, OPTIONAL 1.)",
            &[
                "Field 1, `type`, is 2: INT64. Field 3, `repetition_type`, is 0: REQUIRED. Field 4, `name`, is `trip_id`",
                "Field 1, `type`, is 4: FLOAT. Field 3, `repetition_type`, is 0: REQUIRED. Field 4, `name`, is `trip_id`",
                "Field 1, `type`, is 2: INT64. Field 2 is 0. Field 3 is the name `trip_id`",
                "Field 1, `type`, is 4: FLOAT. Field 2 is 0. Field 1 again is the name `trip_id`",
            ],
            0,
            "`15` is delta 1, type 5 (i32): field 0 + 1 = 1, `type`. Its value `04` is a zigzag varint, so it is 4 ÷ 2 = 2: INT64. `25` is delta 2, type 5: field 1 + 2 = 3, `repetition_type`, and `00` is 0, REQUIRED. `18` is delta 1, type 8 (binary): field 4, `name`, a length of 7 and the bytes of `trip_id`. `00` is the stop byte.

The slips are the two of *Parquet from the footer up*: an integer read without undoing the zigzag (4, FLOAT), and a delta taken as the field id itself instead of added to the one before (field 2, then field 1).",
        )
        .task(
            r#"**A real Parquet file, from the end.** Read `src/parquet.rs`, the writer: one dictionary page and one data page for each chunk of `station` and `note`, one data page for the others, no compression, and the footer written with `src/thrift.rs`. Then write the file:

```bash
cargo run -q --release --bin parquet
```

It prints the 16 journeys and ends `trips.parquet: 1496 bytes`. Now do what a reader does, from the end:

```bash
tail -c 8 trips.parquet | xxd
```

```
00000000: 0503 0000 5041 5231                      ....PAR1
```

The magic number, and before it the footer's length, little-endian: `05 03 00 00` is 0x305 = 773. So the footer is bytes 1 496 − 8 − 773 = 715 to 1 487. Cut it out: `-s` is where `xxd` starts, `-l` how many bytes it shows.

```bash
xxd -s 715 -l 48 trips.parquet
```

```
000002cb: 1502 196c 4805 7472 6970 7315 0a00 1504  ...lH.trips.....
000002db: 2500 1807 7472 6970 5f69 6400 1504 2500  %...trip_id...%.
000002eb: 180a 7374 6172 7465 645f 6174 2514 4c8c  ..started_at%.L.
```

Read the first fields with the rules of the compact protocol, on paper: `15 02` is field 1, `version`, zigzag 2 = 1. `19 6c` is field 2, `schema`, a list of 6 elements of type 12, structs. The root struct: `48 05` is field 4, `name`, 5 bytes, `trips`; `15 0a` is field 5, `num_children`, 5; `00` ends it. Then the 14 bytes of your prediction, `trip_id`, and the start of `started_at`. Now let the lab's `footer` program do the same. Read `src/bin/footer.rs` first: its reader, in `src/thrift.rs`, knows nothing of Parquet, and the names come from a table in `src/names.rs`.

```bash
cargo run -q --release --bin footer -- trips.parquet
```

It prints 219 lines: one for each of the footer's 193 fields (the byte where the field's header is, its first bytes, the field's id and name, and the value), a line for each element of a list, and a summary at the end. The start:

```
offset  bytes                       field
   715  15 02                       1 version = 1
   717  19 6c                       2 schema: a list of 6
                                      [0]
   719  48 05 74 72 69 70 73            4 name = "trips"
   726  15 0a                           5 num_children = 5
                                      [1]
   729  15 04                           1 type = 2 INT64
   731  25 00                           3 repetition_type = 0 REQUIRED
   733  18 07 74 72 69 70 5f 69 ..      4 name = "trip_id"
                                      [2]
   743  15 04                           1 type = 2 INT64
   745  25 00                           3 repetition_type = 0 REQUIRED
   747  18 0a 73 74 61 72 74 65 ..      4 name = "started_at"
   759  25 14                           6 converted_type = 10 TIMESTAMP_MICROS
   761  4c                              10 logicalType:
   762  8c                                8 TIMESTAMP:
   763  11                                  1 isAdjustedToUTC = true
   764  1c                                  2 unit:
   765  2c 00                                 2 MICROS: (empty)
```

Compare it line by line with what you read. Then find the chunk of `station` in row group 0, the third of its `columns`:

```
   950  15 0c                                 1 type = 6 BYTE_ARRAY
   952  19 25 00 10                           2 encodings = [0 PLAIN, 8 RLE_DICTIONARY]
   956  19 18 07 73 74 61 74 69 ..            3 path_in_schema = ["station"]
   966  15 00                                 4 codec = 0 UNCOMPRESSED
   968  16 18                                 5 num_values = 12
   970  16 f0 01                              6 total_uncompressed_size = 120
   973  16 f0 01                              7 total_compressed_size = 120
   976  26 96 05                              9 data_page_offset = 331
   979  26 d4 03                              11 dictionary_page_offset = 234
   982  1c                                    12 statistics:
   983  36 00                                   3 null_count = 0
   985  28 10 55 74 72 65 63 68 ..              5 max_value = "Utrecht Centraal"
  1003  18 0e 41 6d 73 74 65 72 ..              6 min_value = "Amsterdam Zuid"
```

Check one varint yourself: `d4 03` is 0x54 + 3 × 128 = 468, and zigzag makes it 234. The chunk starts at its dictionary page, byte 234, and is 120 bytes long: bytes 234 to 353."#,
        )
        .number(
            "padded",
            "Predict before the next task. The data page of `station` in row group 0 holds 12 values (its header's `num_values`). After the header its body is 6 bytes: `02 05 84 34 49 00`. The first byte is the bit width of an index, 2. The next is the header of a run. How many indices does that run hold, counting any padding?",
            16.0,
            "indices",
            "`05` is odd, so a bit-packed run of 5 >> 1 = 2 groups: 16 indices in 2 × 2 = 4 bytes, `84 34 49 00`. The page has 12 rows, and 12 indices at 2 bits fill the first three bytes exactly, so the last 4 indices, all of `00`, are padding, and a reader stops at 12 because the page header told it to.

Decoded from the lowest bits: `84` is 0 1 0 2, `34` is 0 1 3 0, `49` is 1 2 0 1. Twelve indices into the dictionary of four stations, which you will read in the next task.",
        )
        .hint("An odd run header is (groups << 1) | 1. A group is eight values, whatever the page holds.")
        .task(
            r#"**Seek to a column chunk.** The footer said where the chunk of `station` starts. `footer` with `page=` reads the page header at an offset and shows the body after it:

```bash
cargo run -q --release --bin footer -- trips.parquet page=234
```

```
offset  bytes                       field
   234  15 04                       1 type = 2 DICTIONARY_PAGE
   236  15 a4 01                    2 uncompressed_page_size = 82
   239  15 a4 01                    3 compressed_page_size = 82
   242  4c                          7 dictionary_page_header:
   243  15 08                         1 num_values = 4
   245  15 00                         2 encoding = 0 PLAIN

the body: 82 bytes from offset 249
  10 00 00 00 55 74 72 65 63 68 74 20 43 65 6e 74
  72 61 61 6c 0e 00 00 00 41 6d 73 74 65 72 64 61
  6d 20 5a 75 69 64 12 00 00 00 45 69 6e 64 68 6f
  76 65 6e 20 43 65 6e 74 72 61 61 6c 12 00 00 00
  52 6f 74 74 65 72 64 61 6d 20 43 65 6e 74 72 61
  61 6c
```

Decode the dictionary by hand: `10 00 00 00` is a length of 16, then `Utrecht Centraal`; `0e` is 14, `Amsterdam Zuid`; `12` is 18, `Eindhoven Centraal`, and 18 again, `Rotterdam Centraal`. Entries 0 to 3, 4 + 16 + 4 + 14 + 4 + 18 + 4 + 18 = 82 bytes. The header does not count itself: it ends at its stop byte, 248, and the body starts at 249. Where does the next page start? 249 + 82 = 331, the footer's `data_page_offset`:

```bash
cargo run -q --release --bin footer -- trips.parquet page=331
```

```
offset  bytes                       field
   331  15 00                       1 type = 0 DATA_PAGE
   333  15 0c                       2 uncompressed_page_size = 6
   335  15 0c                       3 compressed_page_size = 6
   337  2c                          5 data_page_header:
   338  15 18                         1 num_values = 12
   340  15 10                         2 encoding = 8 RLE_DICTIONARY
   342  15 06                         3 definition_level_encoding = 3 RLE
   344  15 06                         4 repetition_level_encoding = 3 RLE

the body: 6 bytes from offset 348
  02 05 84 34 49 00
```

`station` is required, so the body has no levels: the bit width, then the run you predicted. Its first four indices, from `84`, are 0 1 0 2: Utrecht Centraal, Amsterdam Zuid, Utrecht Centraal, Eindhoven Centraal. Compare with the first four rows that `cargo run -q --release --bin parquet` printed. Try `page=419` and `page=462` too: `note`, an optional column, whose data page starts with 4 bytes of length and the definition levels `10 00 03 0d` that *Parquet from the footer up* decoded."#,
        )
        .number(
            "query",
            "Predict before the next task. A reader runs `SELECT station, fare_cents` on row group 0 only. It fetches the last 8 bytes, then the footer of 773 bytes, then the chunks of the two columns in row group 0: `station` is 120 bytes from byte 234, and `fare_cents` is 65 bytes from byte 354. How many bytes does it read in all?",
            966.0,
            "bytes",
            "8 + 773 + 120 + 65 = 966 bytes of the file's 1 496. The two chunks touch (234 + 120 = 354), so they are one range, and the reader makes 3 reads.

Both row groups would add the chunks of row group 1, 71 and 33 bytes: 1 070, the sum of *Parquet from the footer up*. In this small file the footer is most of the bill; in a file of a gigabyte it is the same few hundred bytes, and the chunks are everything.",
        )
        .hint("Add the tail, the footer and the two chunks. Do the chunks touch?")
        .task(
            r#"**Read only what the query needs.** Read `src/bin/ranges.rs` and `src/read.rs`. `ranges` opens the file and asks for exact byte ranges, as a reader on object storage asks with a `Range` header: the tail, the footer, and the chunks of the columns you name, joining chunks that touch. It prints each read and adds them up.

```bash
cargo run -q --release --bin ranges -- trips.parquet columns=station,fare_cents group=0
```

```
bytes      1488 to      1495            8  the length of the footer, and PAR1
bytes       715 to      1487          773  the footer
bytes       234 to       418          185  station of row group 0, fare_cents of row group 0

3 reads, 966 bytes of the file's 1 496
```

Your sum. Leave out `group=0` and it reads both row groups: 4 reads and 1 070 bytes. Then try the pair of the lesson's goal, the first column and the last:

```bash
cargo run -q --release --bin ranges -- trips.parquet columns=trip_id,note
```

```
bytes      1488 to      1495            8  the length of the footer, and PAR1
bytes       715 to      1487          773  the footer
bytes         4 to       118          115  trip_id of row group 0
bytes       419 to       538          120  note of row group 0, trip_id of row group 1
bytes       692 to       714           23  note of row group 1

5 reads, 1 039 bytes of the file's 1 496
```

`note` of row group 0 ends where `trip_id` of row group 1 begins, so those two are one read. On object storage each line is a request, and *Files on object storage* priced one at about 5 MiB of transfer."#,
        )
        .text(
            "**Part two: pyarrow and DuckDB.** Every step of part one works the same on a Mac and on your server: the programs are plain Rust, and `xxd`, `head`, `tail`, `cut` and `gzip` behave the same there for what this lab asks of them. The differences are small: `wc` pads its numbers on a Mac, `zstd` needs `brew install zstd`, and Apple's `gzip` may give slightly different sizes.

Part two needs Python 3 and two libraries, in a virtual environment inside the lab's folder. The next task makes it, once. It installs exactly the versions this lab was run with, pyarrow 26.0.1 and DuckDB 2.0.1, so that your sizes match the ones quoted to the byte; another version may write slightly different files. On the server where the lab was written there is no `pip`: the scripts ran there with `python3` and those two libraries on its path, which is the same Python code. The scripts are in `py/`. Read each one before you run it; they are short.",
        )
        .task(
            r#"**Is a file written by hand a real Parquet file?** Make the environment, with Python 3.11 or newer (`brew install python` on a Mac):

```bash
python3 -m venv .venv
```

```bash
.venv/bin/pip install pyarrow==26.0.1 duckdb==2.0.1
```

Then read `py/open_file.py` and run it:

```bash
.venv/bin/python py/open_file.py
```

```
trip_id: int64 not null
started_at: timestamp[us, tz=UTC] not null
station: string not null
fare_cents: int32 not null
note: string
16 rows; the rows 8 to 11:
  48009 2026-12-08 06:00:41+00:00 Amsterdam Zuid 1250 gate stuck
  48010 2026-12-08 06:00:44+00:00 Eindhoven Centraal 310 None
  48011 2026-12-08 06:00:52+00:00 Utrecht Centraal 289 group ticket
  48012 2026-12-08 06:00:58+00:00 Amsterdam Zuid 730 gate stuck

footer: 773 bytes, written by 'learn version 1.0.0 (build 0)'
row groups: 2 of [12, 4] rows
station ('PLAIN', 'RLE_DICTIONARY') UNCOMPRESSED
  dictionary page at 234 data page at 331
  total_compressed_size 120
  min 'Amsterdam Zuid' max 'Utrecht Centraal' nulls 0

DuckDB read 16 rows, the same as pyarrow's: True
┌───────┬────────────┬─────────┬─────────┬───────┐
│  rg   │    col     │ dict_at │ data_at │ bytes │
│ int64 │  varchar   │  int64  │  int64  │ int64 │
├───────┼────────────┼─────────┼─────────┼───────┤
│     0 │ trip_id    │    NULL │       4 │   115 │
│     0 │ started_at │    NULL │     119 │   115 │
│     0 │ station    │     234 │     331 │   120 │
│     0 │ fare_cents │    NULL │     354 │    65 │
│     0 │ note       │     419 │     462 │    71 │
│     1 │ trip_id    │    NULL │     490 │    49 │
│     1 │ started_at │    NULL │     539 │    49 │
│     1 │ station    │     588 │     639 │    71 │
│     1 │ fare_cents │    NULL │     659 │    33 │
│     1 │ note       │    NULL │     692 │    23 │
└───────┴────────────┴─────────┴─────────┴───────┘
  10 rows                              5 columns
```

Two independent readers that share no code with the lab read the 1 496 bytes and agree with each other and with you. Every line of the footer part is one you read by hand: `REQUIRED` became `not null`, the `TIMESTAMP` with `isAdjustedToUTC` became `tz=UTC`, `OPTIONAL` left `note` nullable, the nulls of row 9 came back from the definition levels, and the offsets and sizes are the footer's fields. `note` in row group 1 has no dictionary page: all four rows are null, so the writer had nothing to put in one. None of the `read_metadata` lines needed a page; they read the tail and the footer."#,
        )
        .order(
            "settings",
            "Predict before the next task. `py/write_settings.py` writes the 200 000 rows of `trips.csv` with pyarrow four ways, among others: PLAIN with no compression, with dictionaries and no compression, with dictionaries and Snappy (pyarrow's default), and with dictionaries and Zstandard. Put the four files in order, largest first.",
            &[
                "PLAIN, no compression",
                "dictionaries, no compression",
                "dictionaries and Snappy",
                "dictionaries and Zstandard",
            ],
            "Each step removes something the step before left. PLAIN writes every value in full: `station` is the 3 MB of the column file. A dictionary writes each name once and an index for each row: the encoding takes the large factor, because it knows the column has few values. Snappy then finds repeats in what is left, with no entropy coding. Zstandard finds the same repeats further back and adds entropy coding, so it ends smaller again, as *Compression* predicted from the codecs' ratios.

The next task shows the sizes, column by column, and one column that does not follow the rule.",
        )
        .task(
            r#"**Compression, dictionaries and row groups.** Read `py/write_settings.py` and `py/trips.py`, which reads the CSV with stated types (the `Z` at the end of each time is what lets it be read as UTC). Then:

```bash
.venv/bin/python py/write_settings.py
```

```
file                         bytes  row groups   footer
plain.parquet           12,648,694           1    1,737
dictionary.parquet       4,623,657           1    1,847
snappy.parquet           3,398,790           1    1,846
zstd.parquet             2,304,124           1    1,842
snappy_plain.parquet     4,753,200           1    1,731
small_groups.parquet     3,691,874          20   18,736

bytes of each column           plain    dictionary        snappy          zstd  snappy_plain  small_groups
trip_id                    1,600,770     1,871,483     1,071,982       462,284       801,267     1,153,151
started_at                 1,600,770     1,871,483     1,451,606       993,129     1,180,873     1,532,702
station                    3,087,301       151,994       151,862       151,717       802,223       166,959
line                       1,400,470       151,134       151,092       138,734       395,339       154,623
fare_cents                   800,610       253,433       253,498       250,377       488,873       298,742
distance_km                1,600,770       255,989       253,642       250,812       628,951       299,038
card_type                  2,475,492        51,048        51,099        45,919       434,524        52,961
note                          80,762        15,234        12,151         9,298        19,407        14,950
```

(Before the table it prints the schema and the size of the CSV.) Your order holds. Now read the columns.

- `station` falls from 3 087 301 bytes to 151 994 with the dictionary, and Snappy and zstd add almost nothing after that: 200 000 indices of 6 bits are about 150 000 bytes, and packed indices have few repeats left for a codec.
- `trip_id` and `started_at` are **larger** with the dictionary than without. Nearly every value is new, and pyarrow keeps a dictionary until its page passes `dictionary_pagesize_limit`, 1 MB in pyarrow 26, then writes the rest PLAIN, as *Encodings* said: about 131 000 ids of 8 bytes in a dictionary that saves nothing, an index for each of them, then the remaining ids. Here the codecs earn their keep: zstd brings `trip_id` to 462 284.
- `snappy_plain` is Snappy with no dictionary: 4.75 MB against 3.40 MB. A general codec does not replace an encoding that knows the column.
- `small_groups` is the default with row groups of 10 000 rows: 20 groups, so 20 dictionaries for every column and a footer of 18 736 bytes, ten times the others. Every row group starts its encodings again.

To give each column what suits it, `use_dictionary` takes a list of names and `column_encoding` sets `DELTA_BINARY_PACKED` for the ids and times, as *Encodings* showed."#,
        )
        .number(
            "groups",
            "Predict before the next task. `py/sort_and_stats.py` writes the table twice in row groups of 10 000 rows, in arrival order and sorted by `station`. Leiden Centraal has 5 827 journeys. In the sorted file, at most how many row groups can hold one of them, whatever the order of the stations around it?",
            2.0,
            "row groups",
            "Sorted, the 5 827 rows of Leiden Centraal lie next to each other. A run shorter than a row group fits in one group, or crosses one boundary between two: at most 2. Here it crosses one, and the statistics of exactly those two groups admit the name.

In arrival order every row group holds rows of nearly every station, and each group's `station` statistics run from `'s-Hertogenbosch` to `Zwolle`, the first and the last name in byte order. Leiden Centraal lies between them in all 20: no group can be ruled out.",
        )
        .hint("Where are the rows of one station after a sort? How many boundaries between row groups can a run of fewer than 10 000 rows cross?")
        .task(
            r#"**Statistics, and what a filter skips.** Read `py/sort_and_stats.py`, then:

```bash
.venv/bin/python py/sort_and_stats.py
```

```
arrival.parquet: 3,691,874 bytes, 20 row groups
  row group  0     8,359 bytes of station, "'s-Hertogenbosch" to 'Zwolle'   may match
  row group  1     8,343 bytes of station, "'s-Hertogenbosch" to 'Zwolle'   may match
...
  row group 19     8,361 bytes of station, "'s-Hertogenbosch" to 'Zwolle'   may match
  Leiden Centraal: 20 of 20 row groups may match

sorted.parquet: 3,647,376 bytes, 20 row groups
  row group  0       142 bytes of station, "'s-Hertogenbosch" to 'Almere Centrum'
...
  row group 11       145 bytes of station, 'Heerlen' to 'Hoorn'
  row group 12       139 bytes of station, 'Hoorn' to 'Leiden Centraal'   may match
  row group 13       169 bytes of station, 'Leiden Centraal' to 'Middelburg'   may match
  row group 14       131 bytes of station, 'Middelburg' to 'Roermond'
...
  Leiden Centraal: 2 of 20 row groups may match
```

`'s-Hertogenbosch` sorts first because an apostrophe is 0x27, below every letter: statistics compare bytes. The sorted file is barely smaller, 1% in all, though its `station` chunks fell from 8 300 bytes to about 150: the sort disordered `trip_id` and `started_at`, as in part one. Now read both files three ways and ask DuckDB what its scan did. Read `py/read_less.py` first:

```bash
.venv/bin/python py/read_less.py
```

For each file it prints the rows and the bytes in memory of a full read, of two columns, and of two columns with the filter, then the row groups that may match and DuckDB's `EXPLAIN ANALYZE`. For `arrival.parquet`:

```
  everything                  200,000 rows   13,537,261 bytes in memory
  two columns                 200,000 rows    3,911,671 bytes in memory
  two columns, one station      5,827 rows      134,758 bytes in memory
  row groups that may hold Leiden Centraal: 20 of 20
╭─ Summary ───────────╮
│ Total Time: 0.0083s │
│ Data Read: 655.4 kB │
╰─────────────────────╯
...
╭─ Table Scan ──────┚┖─────────────────╮
│ Function: PARQUET_SCAN               │
│ Projections: fare_cents              │
│ Filters: station = 'Leiden Centraal' │
│ Total Files Read: 1                  │
│ Filename(s): arrival.parquet         │
│ Row Groups Scanned: 20 / 20          │
│ 5,827 rows                    10.0ms │
╰──────────────────────────────────────╯
```

And for `sorted.parquet` the same three reads give the same rows, while the scan says:

```
│ Data Read:  75.4 kB │
...
│ Row Groups Scanned: 2 / 20           │
```

Read it as *Skipping the data you do not need* taught. `columns=` is projection: the two columns are under a third of the table in memory. `filters=` returns the same 5 827 rows from both files, so the result never tells you what was skipped; only the counts do. DuckDB read 20 row groups and 655.4 kB of the file in arrival order, and 2 groups and 75.4 kB sorted. The `Filters:` line says the predicate reached the scan, and `Projections: fare_cents` that `station` was read only to test it. The times are this server's, from one run: read the counts, not the milliseconds."#,
        )
        .task(
            r#"**Arrow buffers.** The last step goes from the file into memory. Read `py/buffers.py`, then:

```bash
.venv/bin/python py/buffers.py
```

```
fare_cents: int32, 16 values, 0 nulls, nbytes 64
  no buffer
  a buffer of 64 bytes
    21 01 00 00 e2 04 00 00 36 01 00 00 21 01 00 00
    5c 08 00 00 c0 03 00 00 21 01 00 00 db 01 00 00
    e2 04 00 00 36 01 00 00 21 01 00 00 da 02 00 00
    21 01 00 00 c0 03 00 00 db 01 00 00 36 01 00 00
note: string, 16 values, 13 nulls, nbytes 98
  a buffer of 2 bytes
    00 0d
  a buffer of 68 bytes
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00
    00 00 00 00 0a 00 00 00 0a 00 00 00 16 00 00 00
    20 00 00 00 20 00 00 00 20 00 00 00 20 00 00 00
    20 00 00 00
  a buffer of 32 bytes
    67 61 74 65 20 73 74 75 63 6b 67 72 6f 75 70 20
    74 69 63 6b 65 74 67 61 74 65 20 73 74 75 63 6b
slice: offset 4, 8 values, nbytes 32
  buffers it keeps alive: 64 bytes
  the slice points at the buffer of the whole column: True
```

Read the buffers with *Arrow: a layout made for the CPU*. `fare_cents` has no validity bitmap, because the column has no nulls, and 16 slots of 4 bytes: `21 01 00 00` is 289. `note` has the bitmap `00 0d`: byte 0 is all nulls, and 0x0d = `0000 1101` sets bits 0, 2 and 3 of byte 1, slots 8, 10 and 11. Then 17 offsets, 0 until slot 8, then 10, 10, 22 and 32, and the 32 bytes of text. `gate stuck` is there twice: the Parquet dictionary was undone, because Arrow's string array has no dictionary. Reading a Parquet file is a decode, and every byte here is new. The slice copied nothing: it is the same buffer with an offset of 4, and `nbytes` counts its 32 bytes while it keeps all 64 alive.

The last thing, the conversion to NumPy, was **not run**: NumPy is not on the server where this lab was written. Install it in your environment with `.venv/bin/pip install numpy`, start `.venv/bin/python` in the lab's folder, and type:

```python
import pyarrow.parquet as pq

table = pq.read_table("trips.parquet")
fare = table.column("fare_cents").combine_chunks()
note = table.column("note").combine_chunks()
print(fare.to_numpy())
print(note.to_numpy())
```

The reference of `pyarrow.Array` for 26.0.1 says that `to_numpy` "tries to return a view of this array", and that with `zero_copy_only`, `True` by default, "an exception will be raised if the conversion to a numpy array would require copying the underlying data (e.g. in presence of nulls, or for non-primitive types)". So expect the 16 fares as an `int32` array that shares the buffer you printed, and an exception for `note`, which is a string column with nulls on both counts. `note.to_numpy(zero_copy_only=False)` makes the copy, an array of Python objects. When you are done, remove what the lab wrote, about 120 MB:

```bash
rm -rf *.csv *.rows *.cols *.parquet .venv target
```"#,
        )
        .text(
            "**What you can do now**

- Predict the size of a table in a row layout, a column layout and CSV from the widths of its values, and say why the column layout compresses better.
- Say what sorting on one column does to each column, and measure it before choosing.
- Encode and decode a column by hand: dictionary indices, the hybrid of runs and bit-packed groups, and DELTA_BINARY_PACKED.
- Find a Parquet footer from the last 8 bytes, read its first fields by hand with the compact protocol, and check them against a dump.
- Seek to a column chunk from the footer's offsets, and decode its dictionary page and the first run of its data page.
- Work out the byte ranges and reads of a query, and check them with a reader that fetches only those.
- Use pyarrow and DuckDB to read a footer, compare writer settings column by column, see which row groups a filter skips, and read the Arrow buffers of a column.

Next: the course's build, a Parquet reader of your own.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The lab's `trips.parquet`, as `xxd -p -c 32` prints it. The lab's
    /// own tests check that its writer makes these bytes, and that they are
    /// the file of the lesson "Parquet from the footer up".
    const TRIPS_HEX: &str = include_str!("../../../../learn/labs/formats/tests/trips.hex");

    fn file() -> Vec<u8> {
        let digits: Vec<u8> = TRIPS_HEX
            .bytes()
            .filter_map(|c| char::from(c).to_digit(16))
            .map(|d| d as u8)
            .collect();
        let (pairs, _) = digits.as_chunks::<2>();
        pairs.iter().map(|[high, low]| high << 4 | low).collect()
    }

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("formats.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// Every task's text, joined.
    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Unsigned LEB128, and zigzag undone.
    fn varint(bytes: &[u8]) -> u64 {
        bytes
            .iter()
            .enumerate()
            .map(|(i, b)| u64::from(b & 0x7f) << (7 * i))
            .sum()
    }

    fn unzigzag(z: u64) -> i64 {
        (z >> 1) as i64 ^ -((z & 1) as i64)
    }

    /// The values of a bit-packed run at `width` bits, lowest bits first.
    fn unpack(bytes: &[u8], width: usize) -> Vec<u8> {
        (0..bytes.len() * 8 / width)
            .map(|i| {
                (0..width).fold(0, |v, k| {
                    let bit = i * width + k;
                    v | ((bytes[bit / 8] >> (bit % 8)) & 1) << k
                })
            })
            .collect()
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "formats.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        // Every program and script of the material is run by some task.
        let all = tasks();
        for run in [
            "cargo run -q --release --bin make",
            "cargo run -q --release --bin encodings --",
            "cargo run -q --release --bin parquet",
            "cargo run -q --release --bin footer -- trips.parquet",
            "cargo run -q --release --bin ranges --",
            ".venv/bin/python py/open_file.py",
            ".venv/bin/python py/write_settings.py",
            ".venv/bin/python py/sort_and_stats.py",
            ".venv/bin/python py/read_less.py",
            ".venv/bin/python py/buffers.py",
        ] {
            assert!(
                all.contains(&format!("```bash\n{run}")),
                "{run} is never run"
            );
        }
        // One command in each bash block.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
        }
        // What was not run says so.
        let opening = match &lab.steps[0] {
            Step::Text { body } => body.clone(),
            _ => unreachable!(),
        };
        assert!(opening.contains("not run"));
        assert!(all.contains("**not run**"));
    }

    #[test]
    fn the_bytes_quoted_are_the_files() {
        let file = file();
        assert_eq!(file.len(), 1496);
        // The tail: the footer's length and the magic number.
        assert_eq!(
            &file[1488..],
            [0x05, 0x03, 0x00, 0x00, b'P', b'A', b'R', b'1']
        );
        let length = u32::from_le_bytes([file[1488], file[1489], file[1490], file[1491]]);
        assert_eq!(length, 773);
        let start = 1496 - 8 - 773;
        assert_eq!(start, 715);
        assert_eq!(start, 0x2cb);
        assert_eq!(
            &file[715..729],
            [
                0x15, 0x02, 0x19, 0x6c, 0x48, 0x05, b't', b'r', b'i', b'p', b's', 0x15, 0x0a, 0x00
            ]
        );
        // The element of the question: type 2, REQUIRED, trip_id.
        assert_eq!(&file[729..733], [0x15, 0x04, 0x25, 0x00]);
        assert_eq!(&file[733..743], b"\x18\x07trip_id\x00");
        assert_eq!(unzigzag(4), 2);
        assert_eq!((0x15 >> 4, 0x15 & 0xf, 0x25 >> 4), (1, 5, 2));
        assert_eq!(answer("physical").check(&Given::Choice(0)), Ok(true));
        // dictionary_page_offset: d4 03 is 468, zigzag 234.
        assert_eq!(varint(&[0xd4, 0x03]), 468);
        assert_eq!(unzigzag(468), 234);
        // The dictionary page: a header of 15 bytes, a body of 82.
        assert_eq!(&file[234..236], [0x15, 0x04]);
        assert_eq!(file[248], 0);
        assert_eq!(&file[249..253], [16, 0, 0, 0]);
        assert_eq!(&file[253..269], b"Utrecht Centraal");
        assert_eq!(4 + 16 + 4 + 14 + 4 + 18 + 4 + 18, 82);
        assert_eq!(249 + 82, 331);
        // The data page's body: width 2, then one packed run.
        assert_eq!(&file[348..354], [0x02, 0x05, 0x84, 0x34, 0x49, 0x00]);
        let groups = usize::from(file[349] >> 1);
        assert!(right("padded", &(groups * 8).to_string()));
        let indices = unpack(&file[350..354], 2);
        assert_eq!(indices[..12], [0, 1, 0, 2, 0, 1, 3, 0, 1, 2, 0, 1]);
        assert_eq!(indices[12..], [0, 0, 0, 0]);
        // The chunk of station ends where fare_cents begins.
        assert_eq!(234 + 120, 354);
        assert!(right("query", &(8 + 773 + 120 + 65).to_string()));
        assert_eq!(8 + 773 + 120 + 65 + 71 + 33, 1070);
    }

    #[test]
    fn the_answers_follow_from_the_mechanism() {
        // The fixed widths of a row of trips.rows: 36 bytes.
        assert_eq!(8 + 8 + (4 + 3) + 4 + 8 + 1, 36);
        assert_eq!(36 * 200_000, 7_200_000);
        assert_eq!(1_600_000 * 3 + 1_400_000 + 800_000 + 200_000, 7_200_000);
        // The columns add up to the file.
        let columns = [
            1_600_000, 1_600_000, 3_086_671, 1_400_000, 800_000, 1_600_000, 2_474_912, 266_610,
        ];
        assert_eq!(columns.iter().sum::<u64>(), 12_828_193);
        // station begins at 3 200 000 and ends at 6 286 671.
        assert_eq!(3_200_000 + 3_086_671, 6_286_671);
        // The decoding on paper: 03 40 aa 10 03 at 2 bits.
        let mut rows = unpack(&[0x40, 0xaa], 2);
        assert_eq!(0x03 >> 1, 1);
        assert_eq!(0x10 >> 1, 8);
        rows.extend([3; 8]);
        assert_eq!(rows, [0, 0, 0, 1, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3]);
        let business = rows.iter().filter(|&&r| r == 2).count();
        assert!(right("business", &business.to_string()));
        // The sorted card types: four runs of a 3-byte varint and a byte.
        for count in [62_502_u64, 12_410, 37_533, 87_555] {
            let header = count << 1;
            assert!((1 << 14..1 << 21).contains(&header));
        }
        assert_eq!(62_502 + 12_410 + 37_533 + 87_555, 200_000);
        // A packed run of 63 groups: header 0x7f, 504 values.
        assert_eq!((63 << 1) | 1, 0x7f);
        // trip_id as DELTA_BINARY_PACKED: 1 563 blocks of 5 bytes.
        let blocks = 199_999_usize.div_ceil(128);
        assert_eq!(blocks, 1563);
        assert_eq!(blocks * 5 + 9, 7824);
        // A run of fewer rows than a row group touches at most two.
        let (run, group) = (5_827, 10_000);
        let most = (0..group)
            .map(|start| (start + run - 1) / group - start / group + 1)
            .max()
            .unwrap();
        assert!(right("groups", &most.to_string()));
        for key in ["sizes", "sorted"] {
            assert_eq!(answer(key).check(&Given::Choice(0)), Ok(true), "{key}");
        }
        assert_eq!(
            answer("settings").check(&Given::Order(vec![0, 1, 2, 3])),
            Ok(true)
        );
    }
}
