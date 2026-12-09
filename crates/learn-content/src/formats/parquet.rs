//! Lesson 4: Parquet from the footer up.
//!
//! Everything here reads one real file, `trips.parquet`, whose bytes are
//! [`FILE_HEX`]: sixteen journeys in two row groups. The tests hold a small
//! Parquet writer and prove that it writes exactly these bytes; the reader
//! in this file ([`Parquet::read`]) shares no code with that writer, and the
//! figures show what the reader finds: the map of the file, its footer
//! decoded one Thrift field at a time, and one data page decoded in steps.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![parquet()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "pq-file" => Box::new(FileMap::new(spec)),
        "pq-thrift" => Box::new(Footer::new(spec)),
        "pq-page" => Box::new(PageView::new(spec)),
        _ => return None,
    })
}

fn parquet() -> Lesson {
    Lesson::new("formats", "parquet", "Parquet from the footer up", 24)
        .summary("Find the footer of a Parquet file, read its Thrift by hand, and say which bytes a query fetches and how a data page turns back into rows.")
        .text(
            r"
You write Parquet files every day and have never looked inside one. This lesson opens one, byte by byte, in the order a reader does. That order is backwards: a reader starts at the **end** of the file.

The layout, from the specification:

```
4 bytes   PAR1                         the magic number
          column chunk 1 of row group 1
          column chunk 2 of row group 1
          ...
          column chunk N of row group M
          FileMetaData                 the footer
4 bytes   length of the footer         little-endian
4 bytes   PAR1
```

The data comes first and its description last, so that a writer can work in a single pass: it streams row group after row group, notes where each column chunk landed, and writes what it noted when it closes the file. The reader pays for that. It cannot make sense of one byte of data before it has read the **footer**.

The file of this lesson is small enough to read whole. `trips.parquet` holds 16 journeys in 2 row groups, of 12 rows and of 4, with five columns of the `trips` table: `trip_id`, `started_at`, `station`, `fare_cents` and `note`. It is written without compression, so every byte in it is the format's own. Every command in this lesson works on any Parquet file you have; only the numbers differ. The size of the file and its last 8 bytes:

```bash
wc -c < trips.parquet
```

```bash
tail -c 8 trips.parquet | xxd
```

```
1496
00000000: 0503 0000 5041 5231                      ....PAR1
```

The last four bytes are `PAR1`. The four before them are the length of the footer, a 32-bit number in little-endian order, as in the first course's lesson on bytes: `05 03 00 00` is 0x00000305 = 773.
",
        )
        .number(
            "footerat",
            "The file is 1 496 bytes long and its footer is 773 bytes. At which byte offset does the footer start? (The first byte of the file is at offset 0.)",
            715.0,
            "",
            r#"
1 496 − 8 − 773 = 715. The last 8 bytes are the length and the magic number, and the footer is the 773 bytes before them: bytes 715 to 1487. A reader gets there in two reads, the last 8 bytes and then the footer:

```python
import struct

with open("trips.parquet", "rb") as f:
    f.seek(-8, 2)
    length, magic = struct.unpack("<I4s", f.read(8))
    f.seek(-8 - length, 2)
    start = f.tell()
    footer = f.read(length)

print(length, magic, start)
```

This prints `773 b'PAR1' 715`. Taking off only the 4 bytes of the length gives 719, four bytes into the footer, where the bytes make no `FileMetaData` and a reader gives up.
"#,
        )
        .hint("Count back from the end: the magic number, the length, and then the footer itself.")
        .figure(
            fig("pq-file"),
            "The whole file in the order of its bytes, not to scale. Press each part and read what it is, where it starts and how long it is. Find the chunks that start with a dictionary page, and the smallest chunk of all.",
        )
        .goal(
            "first",
            "A reader has the name of the file and its size, and nothing else. Press the part it must fetch first.",
            fig("pq-file"),
            "selected=tail",
            "The last 8 bytes. Only they lie at a place the reader can work out from the size alone, and they say where the rest is: the magic number confirms that this is a Parquet file, and the length places the footer. The magic number at the front is at a known place too, but it leads nowhere.

On object storage each of these reads is a request. That is why real readers ask for a generous slice of the end of the file at once and hope that the footer is in it. The lesson on object storage counts what that saves.",
        )
        .hint("Which bytes are at a place you can compute from the size of the file, and tell you where something else is?")
        .text(
            "
The footer is one structure, `FileMetaData`. Its definition is a few hundred lines of Thrift, the file `parquet.thrift` in the `parquet-format` repository, and that file is the true specification of the format. The fields that matter most:

```
FileMetaData
  1: version          i32
  2: schema           list<SchemaElement>
  3: num_rows         i64
  4: row_groups       list<RowGroup>
  6: created_by       string
  7: column_orders    list<ColumnOrder>

SchemaElement
  1: type             the physical type, for a leaf
  3: repetition_type  REQUIRED, OPTIONAL or REPEATED
  4: name
  5: num_children     for a group
  6: converted_type   the old way to say what the bytes mean
 10: logicalType      the new way
```

The **schema** is a tree, written as a flat list in depth-first order. The first element is the root: a name and a number of children, and no type. An element with `num_children` is a group, and the elements after it are its children. An element with a `type` is a leaf, and every leaf is a column. For a flat table that makes the root and one leaf a column: the 6 elements of this file. The next lesson nests them.

A leaf has one of eight **physical types**. They say how a value lies in bytes and nothing more:

- `BOOLEAN`, one bit
- `INT32` and `INT64`, little-endian
- `INT96`, 12 bytes, deprecated
- `FLOAT` and `DOUBLE`, IEEE 754
- `BYTE_ARRAY`, bytes of any length
- `FIXED_LEN_BYTE_ARRAY`, bytes of a length that the schema gives

Everything else is a **logical type**: a note on a physical type that says how to read it. A string is a `BYTE_ARRAY` marked `STRING`, which promises UTF-8. A timestamp is an `INT64` marked `TIMESTAMP`, with a unit (`MILLIS`, `MICROS` or `NANOS`) and a flag that says whether it counts from the epoch in UTC. A date is an `INT32` of days since 1 January 1970. A decimal is an integer or a byte array with a scale and a precision. So `started_at` in this file is eight bytes a value, and it is the footer that says they are microseconds.

> `INT96` lives on in a place you know. Spark writes timestamps as `INT96` unless `spark.sql.parquet.outputTimestampType` says otherwise: `INT96` is that setting's default in the documentation of Spark 4.3.
",
        )
        .multi(
            "physical",
            "Which of these are physical types: what a reader must know to find where one value ends and the next begins?",
            &[
                "`INT64`",
                "`STRING`",
                "`BYTE_ARRAY`",
                "`TIMESTAMP`",
                "`FIXED_LEN_BYTE_ARRAY`",
                "`DATE`",
            ],
            &[0, 2, 4],
            "`STRING`, `TIMESTAMP` and `DATE` are logical types: notes on a `BYTE_ARRAY`, an `INT64` and an `INT32`.

The split is what lets an old reader open a new file. A reader that has never heard of a logical type can still decode the column, because its bytes are in one of eight layouts that every reader knows, and it hands you integers where a newer reader hands you timestamps. It is also why a new type rarely changes the format: a UUID is a `FIXED_LEN_BYTE_ARRAY` of 16 bytes with a new note on it.",
        )
        .text(
            "
The footer is written in Thrift's **compact protocol**, and a handful of rules are enough to read it by hand.

A struct is a run of fields, each a **header byte** and then a value, and it ends with a zero byte, the **stop**. The header byte has two halves:

```
dddd tttt
```

`dddd` is the **delta**: the id of this field less the id of the field before it in the same struct, counting from 0. (When the gap is not between 1 and 15, `dddd` is 0 and the id follows as a zigzag varint.) `tttt` is the type of the value:

```
 1  bool, true        6  i64
 2  bool, false       7  double
 3  i8                8  binary, also a string
 4  i16               9  list
 5  i32              12  struct
```

Fields travel under their ids, not their names. The names are in the definition, which the writer and the reader both hold. A field that is absent is simply not written: that is how an optional field costs nothing, and how a newer writer can add a field that an older reader steps over, since the type alone says how to skip a value.

The values:

- **Integers** (`i16`, `i32`, `i64`, and an enum, which travels as an `i32`) are the varints of the encodings lesson, with zigzag applied first, so that small negative numbers stay short: 0, −1, 1, −2 are written as 0, 1, 2, 3. A positive number is half its varint.
- A **bool** field has no byte of its own. It is in the header: type 1 is true, type 2 is false.
- **Binary** is a varint length, then the bytes.
- A **list** starts with one byte, `ssss tttt`: the number of elements and their type. A list of 15 or more has `1111` there, and its size follows as a varint. The elements come after it with no headers.
- A **struct** in a struct has its header byte and no length. Its own fields follow, their ids counted from 0 again, up to its own stop byte.

The first 14 bytes of the footer of `trips.parquet`:

```
15 02 19 6c 48 05 74 72 69 70 73 15 0a 00
```

`15` is delta 1, type 5: field 1 of `FileMetaData`, `version`, an `i32`. Its value `02` is the varint 2, zigzag for 1. `19` is delta 1, type 9: field 2, `schema`, a list. `6c` says 6 elements of type 12, structs. The first struct begins at once: `48` is delta 4, type 8, so field 4 of `SchemaElement`, `name`, binary: a length of `05`, then `trips`. `15 0a` is field 5, `num_children`, 5. `00` ends the root.
",
        )
        .figure(
            fig("pq-thrift"),
            "A working reader of the compact protocol, on the 773 bytes of the footer. Each press of Next takes one field, one element of a list or one stop byte. Step through the root and the first two columns, and watch `started_at` say that it is a timestamp: a struct in a struct in a struct, and five stop bytes in a row to close them all.",
        )
        .number(
            "header",
            "In the `ColumnMetaData` of a chunk the reader has just read field 7, `total_compressed_size`. The next byte is `0x26`. What is the id of the field that this byte announces?",
            9.0,
            "",
            "`0x26` is `0010 0110`: delta 2, type 6. 7 + 2 = 9, and field 9 of `ColumnMetaData` is `data_page_offset`, an `i64`.

Field 8, `key_value_metadata`, is optional, and this writer left it out. It takes no byte at all; the delta steps over it. The two slips to watch for are reading the byte as one number, 38, and taking the low half as the delta. The high four bits are the delta.",
        )
        .hint("Write the byte as two hex digits. The first is the delta, the second the type.")
        .number(
            "varint",
            "The two bytes after that header are `EE 01`. Which number does the field hold?",
            119.0,
            "",
            "A varint carries 7 bits a byte, the lowest first, and the top bit of a byte says that another byte follows. `EE` is `1110 1110`: more to come, and the 7 bits `110 1110` are 110. `01` is the last byte and adds 1 × 128. The varint is 238.

An `i64` is zigzag-encoded, and an even varint is a positive number, half of it: 119. So the first data page of this chunk starts at byte 119 of the file. It is the chunk of `started_at` in the first row group.

Forget the zigzag and you get 238, twice the offset, and a seek into the middle of another column.",
        )
        .hint("First the varint: 7 bits from each byte, the first byte the lowest. Then undo the zigzag.")
        .goal(
            "rows",
            "Step through the footer until the reader shows the field that says how many rows the **file** holds. You need not walk through all six elements of the schema: one button skips what a field opens.",
            fig("pq-thrift"),
            "path=FileMetaData.num_rows",
            "Field 3 of `FileMetaData`, at byte 825. The header `16` is delta 1 from `schema` and type 6, and the value `20` is the varint 32, zigzag for 16 rows.

The field before it, `schema`, takes 108 bytes for its 6 structs, and nothing in the header of the list says so. A reader of Thrift can pass a field only by walking through it. That is why a footer is always decoded whole, and why a table with thousands of columns has a footer that takes real time to read.

Each row group has a `num_rows` of its own, field 3 of `RowGroup`: 12 and 4 here.",
        )
        .hint("Next takes one field. On the header of `schema`, the second button jumps to the end of the list.")
        .text(
            "
After the schema come the **row groups**. A `RowGroup` gives its number of rows, its size, and one `ColumnChunk` for every leaf of the schema, in the schema's order. What matters in a chunk is its `ColumnMetaData`:

```
ColumnMetaData
  1: type                     the physical type again
  2: encodings                every encoding that its pages use
  3: path_in_schema           the leaf's name, from the root down
  4: codec                    UNCOMPRESSED, SNAPPY, GZIP, ZSTD and others
  5: num_values
  6: total_uncompressed_size
  7: total_compressed_size    bytes in the file, page headers included
  9: data_page_offset         where its first data page starts
 11: dictionary_page_offset   where its dictionary page starts, if it has one
 12: statistics               null_count, min_value, max_value
```

Here is the whole trick of the format. To read one column of one row group a reader needs no index and no scan. The chunk starts at `dictionary_page_offset` when there is one and at `data_page_offset` when there is not, and it is `total_compressed_size` bytes long. The codec belongs to the chunk, so two columns of one file may be compressed differently. The statistics are the smallest and the largest value of the chunk, as bytes; the lesson on skipping is built on them.

So for

```sql
SELECT station, fare_cents FROM trips
```

a reader does three things. It fetches the last 8 bytes. It fetches and decodes the footer. Then it finds the two leaves in the schema, takes their chunks from every row group, and fetches exactly those byte ranges. On a local disk these are seeks. On object storage each is an HTTP request with a `Range` header, and the columns that the query does not name are never sent.

> One field of `ColumnChunk` is a trap: `file_offset`. It is deprecated, the definition asks writers to set it to 0, and it tells readers not to use it.
",
        )
        .figure(
            fig("pq-file").set("columns", "station,fare_cents"),
            "The same file under that query. The tinted parts are what the reader fetches, and the line at the foot counts requests and bytes. Change the query a column at a time, and switch off the joining of chunks that touch.",
        )
        .number(
            "fetched",
            "For `SELECT station, fare_cents` the reader fetches the last 8 bytes, the footer of 773 bytes, and the chunks of the two columns in both row groups: 120 and 65 bytes in the first, 71 and 33 in the second. How many bytes is that in all?",
            1070.0,
            "bytes",
            "8 + 773 + 120 + 65 + 71 + 33 = 1 070 bytes of 1 496. A poor bargain: 72% of the file for 2 columns of 5, and the footer alone is more than half of the file.

That is the fault of the file's size and not of the format. A footer grows with the number of row groups and of columns, not with the number of rows: a footer some hundred bytes longer than these 773 would describe two row groups of a million rows each, because only its counts, sizes and offsets grow, by a few varint bytes apiece. Take a file of 1 GiB of this shape, 5 columns of about equal size: the two columns are about 410 MiB and this writer's footer is still under a kilobyte. A real writer adds a little metadata of its own.

Run the same sum the other way and you have the small-file problem. Write a table as a million files of this size, and most of what a query reads is footers.",
        )
        .hint("Add the six parts: the tail, the footer and four chunks.")
        .goal(
            "three",
            "With chunks that touch fetched in one request, `station` and `fare_cents` come in 2 ranges, and half of all pairs need 4. Find the pair of columns that is fetched in exactly 3 ranges.",
            fig("pq-file"),
            "count=2&ranges=3&join=1",
            "`trip_id` and `note`: the first column and the last. A row group is its column chunks end to end, in the schema's order, and the row groups follow each other with nothing between them. So the last chunk of one row group touches the first chunk of the next: `note` of row group 0 ends at byte 489 and `trip_id` of row group 1 starts at byte 490. The ranges are bytes 4 to 118, bytes 419 to 538 and bytes 692 to 714, and with the tail and the footer the query takes 5 requests.

Neighbours in the schema, such as `station` and `fare_cents`, touch inside every row group and make one range a group. Columns that lie apart make two ranges a group.

Real readers go further and join ranges across a small gap: they pay for bytes they do not want and save a round trip. The lesson on object storage puts numbers on that.",
        )
        .hint("Two chunks are fetched together when one ends where the other begins. Which chunk follows the last chunk of row group 0?")
        .text(
            "
Now inside a column chunk. A chunk is a row of **pages**, and a page is a small Thrift struct, the `PageHeader`, followed by the page's bytes:

```
PageHeader
  1: type                     DATA_PAGE, DICTIONARY_PAGE or DATA_PAGE_V2
  2: uncompressed_page_size   the body, before compression
  3: compressed_page_size     the body, as it lies in the file
  5: data_page_header         num_values, encoding, the encodings of the levels
  7: dictionary_page_header   num_values, encoding
```

Neither size counts the header, and the header does not say how long it is itself. A reader decodes it, sees where its stop byte fell, and takes the next `compressed_page_size` bytes as the body. The page is the unit of compression and of decoding. A chunk that is dictionary-encoded starts with one **dictionary page**, its distinct values in PLAIN, and its data pages hold indices into it.

The body of a data page is three things back to back. This is version 1 of the data page, which the writers you use produce unless they are told otherwise:

1. **repetition levels**, only if the column is inside a list;
2. **definition levels**, only if the column, or a group above it, may be missing;
3. the **values**.

A required column of a flat table has neither kind of level, and its page is values and nothing else: the 12 `INT64` values of `trip_id` are 96 bytes of body behind a header of 19 bytes. (pyarrow marks a column required only when its schema field has `nullable=False`. Otherwise every column it writes is optional and carries definition levels, even with no null in it.) An optional column has a definition level for every row, 0 for a null and 1 for a value, and it stores a value only for the rows that have one. The levels are written in the hybrid of runs and bit-packing from the encodings lesson, 1 bit a level here, behind a length of 4 bytes, little-endian.

The values are in the encoding that the header names. `PLAIN` is the values one after another. `RLE_DICTIONARY` is one byte that gives the bit width of an index, and then the same hybrid of runs, this time with no length before it: it runs to the end of the page.

One count needs care. `num_values` in the header of a data page includes the nulls. It is the number of levels, not the number of values stored.
",
        )
        .figure(
            fig("pq-page"),
            "The data page of `note` in the first row group: 28 bytes for 12 rows, 9 of them null. Take the steps one at a time. Then open the page of `note` in the second row group, where every row is null, and the page of `station`, a required column.",
        )
        .goal(
            "marked",
            "The reader has taken the header and the 4 bytes of length. The levels are the next four bytes: `10 00 03 0D`. Before you step on, press every row that holds a value.",
            fig("pq-page").set("stage", 2),
            "page=note0&marked=8,10,11",
            "`10` is even, so it starts a run: 0x10 >> 1 = 8 copies of the next byte, `00`. Rows 0 to 7 are null.

`03` is odd, so it starts a bit-packed run of 3 >> 1 = 1 group of eight levels, held in the one byte `0D` = `0000 1101`. The first level is the lowest bit, so read from the right: 1, 0, 1, 1. Rows 8, 10 and 11 hold a value and row 9 is null. The four high bits are padding: a bit-packed run always holds a multiple of eight values, and this page has only 12 rows.

So the page stores 3 values for its 12 rows. After the levels come `01 03 02`: a bit width of 1, and one bit-packed group whose byte `02` = `0000 0010` gives the indices 0, 1, 0. Through the dictionary: gate stuck, group ticket, gate stuck.

The first eight nulls cost 2 bytes. A million nulls in a row would cost 4, because the count of a run is a varint.",
        )
        .hint("An even first byte starts a run: half of it is the count, and the next byte is the value. An odd one starts groups of eight, one bit a level, with the first level in the lowest bit.")
        .text(
            "
How large are these units in a real file? The format fixes nothing. Each writer has its defaults.

- **parquet-java**, which Spark writes with: a row group is cut at 128 MiB (`parquet.block.size`, 134 217 728 bytes), and a page at 1 MiB (`parquet.page.size`) or at 20 000 rows (`parquet.page.row.count.limit`), whichever comes first. A dictionary may grow to 1 MiB (`parquet.dictionary.page.size`) before the writer falls back to PLAIN. These are the defaults in the README of its `parquet-hadoop` module, as read in December 2026.
- **pyarrow** 26.0 counts a row group in rows: `row_group_size` defaults to 1 048 576 rows, or to the whole table when that is smaller, and a data page is cut at 1 MiB or at 20 000 rows (`max_rows_per_page`), whichever comes first.
- **DuckDB** 2.0 counts rows too: `ROW_GROUP_SIZE` is 122 880.

Spark, pyarrow and DuckDB all compress with Snappy by default, Spark through `spark.sql.parquet.compression.codec`. Left to itself parquet-java compresses nothing.

Rows and bytes are different promises. A million rows of five narrow columns are tens of megabytes at most. A million rows that hold a document each are gigabytes, and a row group is the unit that a reader must be able to hold decoded. When a pyarrow job runs out of memory on a wide table, a row group counted in rows is the first place to look.

The two sizes pull against each other. A row group must be large enough for each of its chunks to be worth a request and for the footer to stay small beside the data, and small enough to decode in memory and to be skipped as a whole. A page must be small enough that a reader after a few rows decodes little, and large enough to compress well.
",
        )
        .text(
            r#"
You will seldom decode a footer by hand again. These print it:

```python
import pyarrow.parquet as pq

meta = pq.read_metadata("trips.parquet")
print(meta)
print(meta.row_group(0))
print(meta.row_group(0).column(2))
```

The first `print` gives the file's `created_by`, `num_columns`, `num_rows`, `num_row_groups`, `format_version` and `serialized_size`, the length of the footer. The second gives a row group's `num_rows` and `total_byte_size`. The third is a `ColumnMetaData` nearly field for field: `physical_type`, `num_values`, `path_in_schema`, `statistics`, `compression`, `encodings`, `has_dictionary_page`, `dictionary_page_offset`, `data_page_offset`, `total_compressed_size` and `total_uncompressed_size`. None of these calls touches a page. They read the tail and the footer, and stop.

In DuckDB the same is two table functions, with a row for each element of the schema and a row for each column chunk:

```sql
SELECT name, type, repetition_type, num_children, logical_type
FROM parquet_schema('trips.parquet');
```

```sql
SELECT row_group_id, path_in_schema, encodings, num_values,
       dictionary_page_offset, data_page_offset, total_compressed_size,
       stats_min_value, stats_max_value
FROM parquet_metadata('trips.parquet');
```

And for the bytes themselves there is `xxd` with a start and a length. The first 32 bytes of this footer:

```bash
xxd -s 715 -l 32 trips.parquet
```

```
000002cb: 1502 196c 4805 7472 6970 7315 0a00 1504  ...lH.trips.....
000002db: 2500 1807 7472 6970 5f69 6400 1504 2500  %...trip_id...%.
```

The names of the columns are legible in any footer. So `tail -c 2000 file.parquet | xxd` is a quick way to see what a file holds on a machine that has no Parquet library.
"#,
        )
        .order(
            "steps",
            "A reader is asked for `SELECT fare_cents` from a Parquet file on object storage. Put what it does in order.",
            &[
                "Fetch the last 8 bytes: check `PAR1`, read the length of the footer",
                "Fetch the footer and decode `FileMetaData`",
                "Find the leaf `fare_cents` in the schema",
                "From each row group take that column's chunk: its offset and its size",
                "Fetch those byte ranges",
                "Decode each page: its header, then its body",
            ],
            "Each step needs what the step before it produced. The tail places the footer, the schema says which column of each row group is wanted, the chunk's metadata says which bytes to fetch, and only then does a byte of data move.

A reader can save round trips at the front. One that guesses the length of the footer fetches the tail and the footer in one request. One that kept the footer from an earlier query skips both. The lesson on object storage counts these.",
        )
        .text(
            "
Two later additions change what you have just read, and you will meet both.

**Version 2 of the data page** (`DATA_PAGE_V2`) moves the bookkeeping into the header. The header gives the lengths in bytes of the repetition and the definition levels, so the 4 bytes of length before them are gone. The levels are never compressed, only the values after them. The header also carries the number of nulls and the number of rows, and a page must end where a row ends. A reader can then skip a page, or count its nulls, without decompressing anything. The footer is the same; only the pages differ. parquet-java writes these pages when `parquet.writer.version` is `PARQUET_2_0`, pyarrow when `data_page_version` is `'2.0'`.

The **page index** answers a question the footer cannot: which pages of this chunk can hold the value I am after? The statistics in `ColumnMetaData` cover a whole chunk. The index keeps, for a column chunk, a `ColumnIndex` with the minimum and the maximum of every page, and an `OffsetIndex` with every page's offset, size and first row. Both lie near the footer, apart from the row groups, and the `ColumnChunk` says where: `column_index_offset`, `offset_index_offset` and their lengths. A reader that does not filter never fetches them. The lesson on skipping uses the index. Here it is enough to know that it is one more thing near the end of the file, and that it is optional: pyarrow 26.0 writes it only with `write_page_index=True`.
",
        )
        .text(
            "
**What you can do now**

- Find the footer of any Parquet file from its size and its last 8 bytes.
- Read Thrift's compact protocol by hand: split a header byte into delta and type, and decode a zigzag varint, a string, the header of a list and a stop byte.
- Say what `FileMetaData` holds: the schema as a depth-first list, the row groups, and for each column chunk its codec, encodings, sizes, offsets and statistics.
- Tell a physical type from a logical one.
- Work out the byte ranges and the number of requests that a projection needs.
- Decode a data page: header, definition levels, bit width, runs, dictionary, and the nulls put back.

Next: nested data, where a column sits inside a list or an optional group and the levels do real work.
",
        )
}

// The file.

/// `trips.parquet`, as `xxd -p -c 32` prints it. The test
/// `the_writer_writes_these_bytes` rebuilds it from the table.
const FILE_HEX: &str = "\
    50415231150015c00115c0012c1518150015061506000081bb00000000000082\
    bb00000000000083bb00000000000084bb00000000000085bb00000000000086\
    bb00000000000087bb00000000000088bb00000000000089bb0000000000008a\
    bb0000000000008bbb0000000000008cbb000000000000150015c00115c0012c\
    1518150015061506000000f8780d196206000001b60d19620600404c020e1962\
    0600c0c7e30d19620600c0d95d0e196206004067b90e1962060080bb420f1962\
    06000037240f196206004094ea0f19620600005b181019620600006d92101962\
    060080faed1019620600150415a40115a4014c15081500000010000000557472\
    656368742043656e747261616c0e000000416d7374657264616d205a75696412\
    00000045696e64686f76656e2043656e747261616c12000000526f7474657264\
    616d2043656e747261616c1500150c150c2c1518151015061506000002058434\
    49001500156015602c1518150015061506000021010000e20400003601000021\
    0100005c080000c003000021010000db010000e20400003601000021010000da\
    0200001504153c153c4c1504150000000a0000006761746520737475636b0c00\
    000067726f7570207469636b65741500151615162c1518151015061506000004\
    0000001000030d0103021500154015402c150815001506150600008dbb000000\
    0000008ebb0000000000008fbb00000000000090bb0000000000001500154015\
    402c15081500150615060000c0453a111962060040c11b11196206008015a511\
    1962060040e50f12196206001504154c154c4c15041500000010000000557472\
    656368742043656e747261616c0e000000416d7374657264616d205a75696415\
    00150615062c150815101506150600000103061500152015202c150815001506\
    1506000021010000c0030000db010000360100001500150c150c2c1508150015\
    06150600000200000003001502196c48057472697073150a0015042500180774\
    7269705f69640015042500180a737461727465645f617425144c8c111c2c0000\
    000000150c2500180773746174696f6e25004c1c00000015022500180a666172\
    655f63656e747300150c250218046e6f746525004c1c0000001620192c195c26\
    001c1504191500191807747269705f69641500161816e60116e60126083c3600\
    28088cbb000000000000180881bb00000000000000000026001c150419150019\
    180a737461727465645f61741500161816e60116e60126ee013c3600280880fa\
    ed1019620600180800f8780d1962060000000026001c150c1925001019180773\
    746174696f6e1500161816f00116f00126960526d4031c360028105574726563\
    68742043656e747261616c180e416d7374657264616d205a7569640000002600\
    1c150219150019180a666172655f63656e74731500161816820116820126c405\
    3c360028045c08000018042101000000000026001c150c19350010061918046e\
    6f746515001618168e01168e01269c0726c6061c3612280c67726f7570207469\
    636b6574180a6761746520737475636b00000016cc071618260816cc07140000\
    195c26001c1504191500191807747269705f6964150016081662166226d4073c\
    3600280890bb00000000000018088dbb00000000000000000026001c15041915\
    0019180a737461727465645f6174150016081662166226b6083c3600280840e5\
    0f1219620600180840c11b111962060000000026001c150c1925001019180773\
    746174696f6e15001608168e01168e0126fe092698091c360028105574726563\
    68742043656e747261616c180e416d7374657264616d205a7569640000002600\
    1c150219150019180a666172655f63656e7473150016081642164226a60a3c36\
    002804c003000018042101000000000026001c150c192500061918046e6f7465\
    15001608162e162e26e80a3c360800000016c203160826d40716c20314020028\
    1d6c6561726e2076657273696f6e20312e302e3020286275696c64203029195c\
    1c00001c00001c00001c00001c0000000503000050415231\
";

/// The bytes of the file.
fn file_bytes() -> Vec<u8> {
    let digits: Vec<u8> = FILE_HEX
        .bytes()
        .filter_map(|c| char::from(c).to_digit(16))
        .map(|d| d as u8)
        .collect();
    let (pairs, _) = digits.as_chunks::<2>();
    pairs.iter().map(|[high, low]| high << 4 | low).collect()
}

// Thrift's compact protocol, read.

/// A place in some bytes.
#[derive(Clone, Debug)]
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let out = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(out)
    }

    /// An unsigned varint (ULEB128): seven bits a byte, the lowest first,
    /// and the top bit of a byte says that another follows.
    fn varint(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// A signed integer: a varint, and the zigzag undone. Both are given.
    fn zigzag(&mut self) -> Option<(u64, i64)> {
        let raw = self.varint()?;
        Some((raw, unzigzag(raw)))
    }

    /// A length, then that many bytes.
    fn binary(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.varint()?).ok()?;
        self.take(len)
    }
}

/// The signed number a zigzag value stands for: 0, −1, 1, −2, 2, …
fn unzigzag(raw: u64) -> i64 {
    (raw >> 1) as i64 ^ -((raw & 1) as i64)
}

/// The name the compact protocol gives to a type number.
fn wire_name(kind: u8) -> &'static str {
    match kind {
        1 => "bool, true",
        2 => "bool, false",
        3 => "i8",
        4 => "i16",
        5 => "i32",
        6 => "i64",
        7 => "double",
        8 => "binary",
        9 => "list",
        10 => "set",
        11 => "map",
        12 => "struct",
        _ => "unknown",
    }
}

/// A value read from Thrift bytes.
#[derive(Clone, Debug, PartialEq)]
enum Thrift {
    Bool(bool),
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<Thrift>),
    /// The fields that were written, by id.
    Struct(Vec<(i16, Thrift)>),
}

impl Thrift {
    fn get(&self, id: i16) -> Option<&Thrift> {
        match self {
            Self::Struct(fields) => fields.iter().find(|(i, _)| *i == id).map(|(_, v)| v),
            _ => None,
        }
    }

    fn int(&self, id: i16) -> Option<i64> {
        match self.get(id)? {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    fn size(&self, id: i16) -> Option<usize> {
        usize::try_from(self.int(id)?).ok()
    }

    fn bytes(&self, id: i16) -> Option<&[u8]> {
        match self.get(id)? {
            Self::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    fn text(&self, id: i16) -> Option<String> {
        String::from_utf8(self.bytes(id)?.to_vec()).ok()
    }

    fn list(&self, id: i16) -> &[Thrift] {
        match self.get(id) {
            Some(Self::List(items)) => items,
            _ => &[],
        }
    }
}

/// What a struct of the Parquet definition holds: the names behind the
/// field ids. The wire says a field's id and type; the name is only here.
#[derive(Debug)]
struct Shape {
    name: &'static str,
    fields: &'static [Def],
}

#[derive(Debug)]
struct Def {
    id: i16,
    name: &'static str,
    of: Of,
}

/// What a field's value (or each element of its list) is.
#[derive(Clone, Copy, Debug)]
enum Of {
    Number,
    /// Bytes that are text.
    Text,
    /// Bytes that are a value of the column, as PLAIN writes it.
    Raw,
    /// A number that stands for a name.
    Enum(&'static [(i64, &'static str)]),
    Struct(&'static Shape),
}

const fn def(id: i16, name: &'static str, of: Of) -> Def {
    Def { id, name, of }
}

const TYPES: &[(i64, &str)] = &[
    (0, "BOOLEAN"),
    (1, "INT32"),
    (2, "INT64"),
    (3, "INT96"),
    (4, "FLOAT"),
    (5, "DOUBLE"),
    (6, "BYTE_ARRAY"),
    (7, "FIXED_LEN_BYTE_ARRAY"),
];

const REPETITIONS: &[(i64, &str)] = &[(0, "REQUIRED"), (1, "OPTIONAL"), (2, "REPEATED")];

const ENCODINGS: &[(i64, &str)] = &[
    (0, "PLAIN"),
    (2, "PLAIN_DICTIONARY"),
    (3, "RLE"),
    (4, "BIT_PACKED"),
    (5, "DELTA_BINARY_PACKED"),
    (6, "DELTA_LENGTH_BYTE_ARRAY"),
    (7, "DELTA_BYTE_ARRAY"),
    (8, "RLE_DICTIONARY"),
    (9, "BYTE_STREAM_SPLIT"),
];

const CODECS: &[(i64, &str)] = &[
    (0, "UNCOMPRESSED"),
    (1, "SNAPPY"),
    (2, "GZIP"),
    (3, "LZO"),
    (4, "BROTLI"),
    (5, "LZ4"),
    (6, "ZSTD"),
    (7, "LZ4_RAW"),
];

const PAGE_TYPES: &[(i64, &str)] = &[
    (0, "DATA_PAGE"),
    (1, "INDEX_PAGE"),
    (2, "DICTIONARY_PAGE"),
    (3, "DATA_PAGE_V2"),
];

const CONVERTED: &[(i64, &str)] = &[
    (0, "UTF8"),
    (1, "MAP"),
    (2, "MAP_KEY_VALUE"),
    (3, "LIST"),
    (4, "ENUM"),
    (5, "DECIMAL"),
    (6, "DATE"),
    (7, "TIME_MILLIS"),
    (8, "TIME_MICROS"),
    (9, "TIMESTAMP_MILLIS"),
    (10, "TIMESTAMP_MICROS"),
    (11, "UINT_8"),
    (12, "UINT_16"),
    (13, "UINT_32"),
    (14, "UINT_64"),
    (15, "INT_8"),
    (16, "INT_16"),
    (17, "INT_32"),
    (18, "INT_64"),
    (19, "JSON"),
    (20, "BSON"),
    (21, "INTERVAL"),
];

static STRING_TYPE: Shape = Shape {
    name: "StringType",
    fields: &[],
};
static MILLIS: Shape = Shape {
    name: "MilliSeconds",
    fields: &[],
};
static MICROS: Shape = Shape {
    name: "MicroSeconds",
    fields: &[],
};
static NANOS: Shape = Shape {
    name: "NanoSeconds",
    fields: &[],
};
static TYPE_ORDER: Shape = Shape {
    name: "TypeDefinedOrder",
    fields: &[],
};
static TIME_UNIT: Shape = Shape {
    name: "TimeUnit",
    fields: &[
        def(1, "MILLIS", Of::Struct(&MILLIS)),
        def(2, "MICROS", Of::Struct(&MICROS)),
        def(3, "NANOS", Of::Struct(&NANOS)),
    ],
};
static TIMESTAMP_TYPE: Shape = Shape {
    name: "TimestampType",
    fields: &[
        def(1, "isAdjustedToUTC", Of::Number),
        def(2, "unit", Of::Struct(&TIME_UNIT)),
    ],
};
static LOGICAL_TYPE: Shape = Shape {
    name: "LogicalType",
    fields: &[
        def(1, "STRING", Of::Struct(&STRING_TYPE)),
        def(8, "TIMESTAMP", Of::Struct(&TIMESTAMP_TYPE)),
    ],
};
static SCHEMA_ELEMENT: Shape = Shape {
    name: "SchemaElement",
    fields: &[
        def(1, "type", Of::Enum(TYPES)),
        def(2, "type_length", Of::Number),
        def(3, "repetition_type", Of::Enum(REPETITIONS)),
        def(4, "name", Of::Text),
        def(5, "num_children", Of::Number),
        def(6, "converted_type", Of::Enum(CONVERTED)),
        def(7, "scale", Of::Number),
        def(8, "precision", Of::Number),
        def(9, "field_id", Of::Number),
        def(10, "logicalType", Of::Struct(&LOGICAL_TYPE)),
    ],
};
static STATISTICS: Shape = Shape {
    name: "Statistics",
    fields: &[
        def(1, "max", Of::Raw),
        def(2, "min", Of::Raw),
        def(3, "null_count", Of::Number),
        def(4, "distinct_count", Of::Number),
        def(5, "max_value", Of::Raw),
        def(6, "min_value", Of::Raw),
        def(7, "is_max_value_exact", Of::Number),
        def(8, "is_min_value_exact", Of::Number),
    ],
};
static KEY_VALUE: Shape = Shape {
    name: "KeyValue",
    fields: &[def(1, "key", Of::Text), def(2, "value", Of::Text)],
};
static COLUMN_META: Shape = Shape {
    name: "ColumnMetaData",
    fields: &[
        def(1, "type", Of::Enum(TYPES)),
        def(2, "encodings", Of::Enum(ENCODINGS)),
        def(3, "path_in_schema", Of::Text),
        def(4, "codec", Of::Enum(CODECS)),
        def(5, "num_values", Of::Number),
        def(6, "total_uncompressed_size", Of::Number),
        def(7, "total_compressed_size", Of::Number),
        def(8, "key_value_metadata", Of::Struct(&KEY_VALUE)),
        def(9, "data_page_offset", Of::Number),
        def(10, "index_page_offset", Of::Number),
        def(11, "dictionary_page_offset", Of::Number),
        def(12, "statistics", Of::Struct(&STATISTICS)),
    ],
};
static COLUMN_CHUNK: Shape = Shape {
    name: "ColumnChunk",
    fields: &[
        def(1, "file_path", Of::Text),
        def(2, "file_offset", Of::Number),
        def(3, "meta_data", Of::Struct(&COLUMN_META)),
        def(4, "offset_index_offset", Of::Number),
        def(5, "offset_index_length", Of::Number),
        def(6, "column_index_offset", Of::Number),
        def(7, "column_index_length", Of::Number),
    ],
};
static ROW_GROUP: Shape = Shape {
    name: "RowGroup",
    fields: &[
        def(1, "columns", Of::Struct(&COLUMN_CHUNK)),
        def(2, "total_byte_size", Of::Number),
        def(3, "num_rows", Of::Number),
        def(5, "file_offset", Of::Number),
        def(6, "total_compressed_size", Of::Number),
        def(7, "ordinal", Of::Number),
    ],
};
static COLUMN_ORDER: Shape = Shape {
    name: "ColumnOrder",
    fields: &[def(1, "TYPE_ORDER", Of::Struct(&TYPE_ORDER))],
};
static FILE_META: Shape = Shape {
    name: "FileMetaData",
    fields: &[
        def(1, "version", Of::Number),
        def(2, "schema", Of::Struct(&SCHEMA_ELEMENT)),
        def(3, "num_rows", Of::Number),
        def(4, "row_groups", Of::Struct(&ROW_GROUP)),
        def(5, "key_value_metadata", Of::Struct(&KEY_VALUE)),
        def(6, "created_by", Of::Text),
        def(7, "column_orders", Of::Struct(&COLUMN_ORDER)),
    ],
};
static DATA_PAGE_HEADER: Shape = Shape {
    name: "DataPageHeader",
    fields: &[
        def(1, "num_values", Of::Number),
        def(2, "encoding", Of::Enum(ENCODINGS)),
        def(3, "definition_level_encoding", Of::Enum(ENCODINGS)),
        def(4, "repetition_level_encoding", Of::Enum(ENCODINGS)),
        def(5, "statistics", Of::Struct(&STATISTICS)),
    ],
};
static DICTIONARY_PAGE_HEADER: Shape = Shape {
    name: "DictionaryPageHeader",
    fields: &[
        def(1, "num_values", Of::Number),
        def(2, "encoding", Of::Enum(ENCODINGS)),
        def(3, "is_sorted", Of::Number),
    ],
};
static PAGE_HEADER: Shape = Shape {
    name: "PageHeader",
    fields: &[
        def(1, "type", Of::Enum(PAGE_TYPES)),
        def(2, "uncompressed_page_size", Of::Number),
        def(3, "compressed_page_size", Of::Number),
        def(4, "crc", Of::Number),
        def(5, "data_page_header", Of::Struct(&DATA_PAGE_HEADER)),
        def(
            7,
            "dictionary_page_header",
            Of::Struct(&DICTIONARY_PAGE_HEADER),
        ),
    ],
};

/// The name `value` has in an enum's table.
fn named(table: &'static [(i64, &'static str)], value: i64) -> Option<&'static str> {
    table.iter().find(|(v, _)| *v == value).map(|(_, n)| *n)
}

/// One thing a reader of the compact protocol meets: a field, an element
/// of a list, or the end of a struct.
#[derive(Clone, Debug, PartialEq)]
struct Event {
    /// Where its bytes start, and how many they are.
    start: usize,
    len: usize,
    /// Its name from the top: `FileMetaData.schema[1].name`.
    path: String,
    /// The last event of the struct or list this one is in.
    end: usize,
    /// The last event of the struct or list this one opens.
    opens: Option<usize>,
    what: What,
}

#[derive(Clone, Debug, PartialEq)]
enum What {
    /// A field header, with the value after it when that is a plain one.
    Field {
        header: u8,
        /// How many bytes the header takes: one, unless the id follows.
        head: usize,
        /// The id of the field before it in the struct (0 at the start).
        before: i16,
        id: i16,
        kind: u8,
        /// The struct it is a field of.
        within: &'static str,
        name: &'static str,
        value: Shown,
    },
    /// One element of a list of plain values.
    Item {
        index: usize,
        of: usize,
        value: Shown,
    },
    /// The zero byte that ends a struct.
    Stop { ends: &'static str },
}

/// A value as the footer figure shows it.
#[derive(Clone, Debug, PartialEq)]
enum Shown {
    /// A bool: it is in the header's type and takes no byte.
    Flag(bool),
    /// A varint and the signed number it stands for, with the name of that
    /// number when the field is an enum.
    Int {
        raw: u64,
        value: i64,
        means: Option<&'static str>,
    },
    Binary {
        len: usize,
        text: String,
    },
    /// A list header: how many elements, and their type.
    List {
        size: usize,
        kind: u8,
    },
    Struct {
        name: &'static str,
    },
}

const UNSET: usize = usize::MAX;

impl Event {
    fn new(start: usize, len: usize, path: String, what: What) -> Self {
        Self {
            start,
            len,
            path,
            end: UNSET,
            opens: None,
            what,
        }
    }
}

/// Bytes as a reader would print them: text when they are, else hex.
fn show_bytes(bytes: &[u8], of: Option<Of>) -> String {
    let printable = !bytes.is_empty() && bytes.iter().all(|b| (0x20..0x7f).contains(b));
    match of {
        Some(Of::Raw) if !printable => hex(bytes),
        _ => format!("\"{}\"", String::from_utf8_lossy(bytes)),
    }
}

/// Bytes as two hex digits each, with spaces between.
fn hex(bytes: &[u8]) -> String {
    let parts: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    parts.join(" ")
}

/// A plain value of the compact type `kind`: what it is and how to show it.
fn read_plain(r: &mut Reader<'_>, kind: u8, of: Option<Of>) -> Option<(Thrift, Shown)> {
    Some(match kind {
        // In a list a bool is a byte: 1 for true.
        1 | 2 => {
            let flag = r.byte()? == 1;
            (Thrift::Bool(flag), Shown::Flag(flag))
        }
        3 => {
            let byte = r.byte()?;
            let value = i64::from(byte as i8);
            let shown = Shown::Int {
                raw: u64::from(byte),
                value,
                means: None,
            };
            (Thrift::Int(value), shown)
        }
        4..=6 => {
            let (raw, value) = r.zigzag()?;
            let means = match of {
                Some(Of::Enum(table)) => named(table, value),
                _ => None,
            };
            (Thrift::Int(value), Shown::Int { raw, value, means })
        }
        8 => {
            let bytes = r.binary()?;
            let shown = Shown::Binary {
                len: bytes.len(),
                text: show_bytes(bytes, of),
            };
            (Thrift::Bytes(bytes.to_vec()), shown)
        }
        _ => return None,
    })
}

/// Reads one struct from `r`, to its stop byte. Every field, list element
/// and stop it meets is added to `events`; `shape` gives them names.
fn read_struct(
    r: &mut Reader<'_>,
    shape: Option<&'static Shape>,
    path: &str,
    events: &mut Vec<Event>,
) -> Option<Thrift> {
    let first = events.len();
    let mut fields = Vec::new();
    let mut last = 0_i16;
    loop {
        let start = r.at;
        let header = r.byte()?;
        if header == 0 {
            let ends = shape.map_or("struct", |s| s.name);
            events.push(Event::new(start, 1, path.to_owned(), What::Stop { ends }));
            let stop = events.len() - 1;
            for event in &mut events[first..] {
                if event.end == UNSET {
                    event.end = stop;
                }
            }
            return Some(Thrift::Struct(fields));
        }
        let kind = header & 0x0f;
        // A delta of 1 to 15 is in the header; 0 means the id follows.
        let id = match header >> 4 {
            0 => i16::try_from(r.zigzag()?.1).ok()?,
            delta => last + i16::from(delta),
        };
        let found = shape.and_then(|s| s.fields.iter().find(|d| d.id == id));
        let name = found.map_or("?", |d| d.name);
        let of = found.map(|d| d.of);
        let inner = match of {
            Some(Of::Struct(shape)) => Some(shape),
            _ => None,
        };
        let here = format!("{path}.{name}");
        let head = r.at - start;
        let field = |value: Shown| What::Field {
            header,
            head,
            before: last,
            id,
            kind,
            within: shape.map_or("struct", |s| s.name),
            name,
            value,
        };
        let value = match kind {
            9 | 10 => {
                let head = r.byte()?;
                let elem = head & 0x0f;
                let size = match head >> 4 {
                    15 => usize::try_from(r.varint()?).ok()?,
                    short => usize::from(short),
                };
                let at = events.len();
                let shown = Shown::List { size, kind: elem };
                events.push(Event::new(start, r.at - start, here.clone(), field(shown)));
                let mut items = Vec::with_capacity(size);
                for index in 0..size {
                    let place = format!("{here}[{index}]");
                    if elem == 12 {
                        items.push(read_struct(r, inner, &place, events)?);
                    } else {
                        let from = r.at;
                        let (value, shown) = read_plain(r, elem, of)?;
                        let what = What::Item {
                            index,
                            of: size,
                            value: shown,
                        };
                        events.push(Event::new(from, r.at - from, place, what));
                        items.push(value);
                    }
                }
                let closes = events.len() - 1;
                events[at].opens = Some(closes);
                for event in &mut events[at + 1..] {
                    if event.end == UNSET {
                        event.end = closes;
                    }
                }
                Thrift::List(items)
            }
            12 => {
                let at = events.len();
                let shown = Shown::Struct {
                    name: inner.map_or("struct", |s| s.name),
                };
                events.push(Event::new(start, r.at - start, here.clone(), field(shown)));
                let value = read_struct(r, inner, &here, events)?;
                events[at].opens = Some(events.len() - 1);
                value
            }
            1 | 2 => {
                let shown = Shown::Flag(kind == 1);
                events.push(Event::new(start, r.at - start, here, field(shown)));
                Thrift::Bool(kind == 1)
            }
            _ => {
                let (value, shown) = read_plain(r, kind, of)?;
                events.push(Event::new(start, r.at - start, here, field(shown)));
                value
            }
        };
        fields.push((id, value));
        last = id;
    }
}

// Parquet, read.

/// A value of a column.
#[derive(Clone, Debug, PartialEq)]
enum Cell {
    Int(i64),
    Text(String),
}

impl Cell {
    fn shown(&self) -> String {
        match self {
            Self::Int(value) => value.to_string(),
            Self::Text(text) => text.clone(),
        }
    }
}

/// A leaf of the schema: one column.
#[derive(Clone, Debug, PartialEq)]
struct Leaf {
    name: String,
    /// The physical type's number in the definition.
    physical: i64,
    optional: bool,
    /// The logical type as people write it, or nothing.
    logical: String,
}

/// One run of the hybrid of run lengths and bit-packing.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    /// Where its bytes start in the page's body, and how many they are.
    start: usize,
    len: usize,
    header: u64,
    packed: bool,
    /// How many values the run holds: its count, or its groups of eight.
    holds: usize,
    /// The values taken from it (a bit-packed run may be padded).
    values: Vec<u32>,
}

/// Reads runs from `bytes` at `at` until `want` values are out.
fn read_hybrid(bytes: &[u8], at: usize, width: u32, want: usize) -> Option<Vec<Run>> {
    let mut r = Reader { bytes, at };
    let mut runs = Vec::new();
    let mut got = 0;
    while got < want {
        let start = r.at;
        let header = r.varint()?;
        let count = usize::try_from(header >> 1).ok()?;
        let mut values = Vec::new();
        let packed = header & 1 == 1;
        let holds = if packed { count * 8 } else { count };
        if holds == 0 {
            return None;
        }
        let take = holds.min(want - got);
        if packed {
            // `count` groups of eight values, `width` bits each, the
            // first value in the lowest bits of the first byte.
            let block = r.take(count * width as usize)?;
            for i in 0..take {
                let mut value = 0_u32;
                for bit in 0..width as usize {
                    let place = i * width as usize + bit;
                    if block[place / 8] >> (place % 8) & 1 == 1 {
                        value |= 1 << bit;
                    }
                }
                values.push(value);
            }
        } else {
            // One value in as many whole bytes as `width` needs.
            let mut value = 0_u32;
            for (i, byte) in r.take(width.div_ceil(8) as usize)?.iter().enumerate() {
                value |= u32::from(*byte) << (8 * i);
            }
            values = vec![value; take];
        }
        got += take;
        runs.push(Run {
            start,
            len: r.at - start,
            header,
            packed,
            holds,
            values,
        });
    }
    Some(runs)
}

/// `count` values as PLAIN writes them.
fn read_values(bytes: &[u8], physical: i64, count: usize) -> Option<(Vec<Cell>, usize)> {
    let mut r = Reader { bytes, at: 0 };
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(match physical {
            1 => Cell::Int(i64::from(i32::from_le_bytes(r.take(4)?.try_into().ok()?))),
            2 => Cell::Int(i64::from_le_bytes(r.take(8)?.try_into().ok()?)),
            6 => {
                let len = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let text = r.take(usize::try_from(len).ok()?)?;
                Cell::Text(String::from_utf8(text.to_vec()).ok()?)
            }
            _ => return None,
        });
    }
    Some((out, r.at))
}

/// A data page taken apart, with where each piece is in its body.
#[derive(Clone, Debug, Default, PartialEq)]
struct Decoded {
    /// The four bytes before the definition levels, as a number; none for
    /// a required column, which has no levels.
    levels_len: Option<usize>,
    level_runs: Vec<Run>,
    /// One level a row: 1 where there is a value.
    levels: Vec<u8>,
    /// Where the values start.
    values_at: usize,
    /// The bit width of the indices, for a dictionary-encoded page.
    width: Option<u32>,
    index_runs: Vec<Run>,
    indices: Vec<u32>,
    /// The values the page stores, in order.
    stored: Vec<Cell>,
    /// The column's rows, with the nulls back.
    rows: Vec<Option<Cell>>,
}

/// Decodes the body of a version 1 data page of a flat column.
fn read_data_page(
    body: &[u8],
    leaf: &Leaf,
    rows: usize,
    encoding: i64,
    dictionary: &[Cell],
) -> Option<Decoded> {
    let mut page = Decoded::default();
    if leaf.optional {
        // Levels of 0 or 1: one bit each, behind a four-byte length.
        let len = usize::try_from(u32::from_le_bytes(body.get(..4)?.try_into().ok()?)).ok()?;
        page.levels_len = Some(len);
        page.level_runs = read_hybrid(body.get(..4 + len)?, 4, 1, rows)?;
        page.levels = page
            .level_runs
            .iter()
            .flat_map(|run| run.values.iter().map(|v| *v as u8))
            .collect();
        page.values_at = 4 + len;
    } else {
        page.levels = vec![1; rows];
    }
    let present = page.levels.iter().filter(|l| **l == 1).count();
    let values = body.get(page.values_at..)?;
    match encoding {
        0 => page.stored = read_values(values, leaf.physical, present)?.0,
        2 | 8 => {
            let width = u32::from(*values.first()?);
            page.width = Some(width);
            page.index_runs = read_hybrid(body, page.values_at + 1, width, present)?;
            page.indices = page
                .index_runs
                .iter()
                .flat_map(|run| run.values.iter().copied())
                .collect();
            for index in &page.indices {
                page.stored.push(dictionary.get(*index as usize)?.clone());
            }
        }
        _ => return None,
    }
    let mut stored = page.stored.iter();
    page.rows = page
        .levels
        .iter()
        .map(|level| (*level == 1).then(|| stored.next().cloned()).flatten())
        .collect();
    Some(page)
}

/// A page of a column chunk.
#[derive(Clone, Debug, PartialEq)]
struct Page {
    /// Where its header starts in the file.
    start: usize,
    header_len: usize,
    body_len: usize,
    header: Thrift,
    /// `num_values` of its header.
    num_values: usize,
    /// The number of its encoding.
    encoding: i64,
    /// The entries, when it is a dictionary page.
    entries: Option<Vec<Cell>>,
    /// The page decoded, when it is a data page.
    data: Option<Decoded>,
}

impl Page {
    fn len(&self) -> usize {
        self.header_len + self.body_len
    }

    fn is_dictionary(&self) -> bool {
        self.entries.is_some()
    }
}

/// A column chunk: the pages of one column in one row group.
#[derive(Clone, Debug, PartialEq)]
struct Chunk {
    column: usize,
    start: usize,
    len: usize,
    pages: Vec<Page>,
    num_values: usize,
    encodings: Vec<i64>,
    null_count: Option<i64>,
    min: Option<Vec<u8>>,
    max: Option<Vec<u8>>,
    /// The chunk's rows, read from its pages.
    rows: Vec<Option<Cell>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Group {
    rows: usize,
    chunks: Vec<Chunk>,
}

impl Group {
    fn start(&self) -> usize {
        self.chunks.first().map_or(0, |c| c.start)
    }

    fn end(&self) -> usize {
        self.chunks.last().map_or(0, |c| c.start + c.len)
    }
}

/// A Parquet file, read from its end.
#[derive(Clone, Debug, PartialEq)]
struct Parquet {
    bytes: Vec<u8>,
    footer_at: usize,
    footer_len: usize,
    version: i64,
    num_rows: usize,
    created_by: String,
    leaves: Vec<Leaf>,
    groups: Vec<Group>,
    /// The footer, one field at a time; offsets are in the whole file.
    events: Vec<Event>,
}

/// The logical type of a schema element, as people write it.
fn logical_name(element: &Thrift) -> String {
    let Some(logical) = element.get(10) else {
        return String::new();
    };
    if logical.get(1).is_some() {
        return "STRING".to_owned();
    }
    if let Some(stamp) = logical.get(8) {
        let unit = match stamp.get(2) {
            Some(unit) if unit.get(1).is_some() => "MILLIS",
            Some(unit) if unit.get(2).is_some() => "MICROS",
            Some(unit) if unit.get(3).is_some() => "NANOS",
            _ => "?",
        };
        let utc = matches!(stamp.get(1), Some(Thrift::Bool(true)));
        return format!("TIMESTAMP({unit}, {})", if utc { "UTC" } else { "local" });
    }
    "?".to_owned()
}

impl Parquet {
    /// The lesson's file.
    fn trips() -> Self {
        // A test proves that it reads; a figure of nothing is the worst
        // that a broken file could do.
        Self::read(file_bytes()).unwrap_or_else(|| Self {
            bytes: Vec::new(),
            footer_at: 0,
            footer_len: 0,
            version: 0,
            num_rows: 0,
            created_by: String::new(),
            leaves: Vec::new(),
            groups: Vec::new(),
            events: Vec::new(),
        })
    }

    /// Reads a file as a reader does: the tail, the footer, and then the
    /// pages the footer points to.
    fn read(bytes: Vec<u8>) -> Option<Self> {
        let size = bytes.len();
        if size < 12 || &bytes[..4] != b"PAR1" || &bytes[size - 4..] != b"PAR1" {
            return None;
        }
        let length: [u8; 4] = bytes[size - 8..size - 4].try_into().ok()?;
        let footer_len = usize::try_from(u32::from_le_bytes(length)).ok()?;
        let footer_at = size.checked_sub(8 + footer_len)?;
        let mut events = Vec::new();
        let mut r = Reader {
            bytes: &bytes[..size - 8],
            at: footer_at,
        };
        let meta = read_struct(&mut r, Some(&FILE_META), FILE_META.name, &mut events)?;
        if r.at != size - 8 {
            return None;
        }
        // The schema: a root that says how many children follow. This
        // reader takes a flat table, where every child is a leaf.
        let schema = meta.list(2);
        let children = schema.first()?.size(5)?;
        let mut leaves = Vec::new();
        for element in schema.get(1..)? {
            if element.get(5).is_some() {
                return None;
            }
            leaves.push(Leaf {
                name: element.text(4)?,
                physical: element.int(1)?,
                optional: element.int(3)? == 1,
                logical: logical_name(element),
            });
        }
        if leaves.len() != children {
            return None;
        }
        let mut groups = Vec::new();
        for group in meta.list(4) {
            let rows = group.size(3)?;
            let mut chunks = Vec::new();
            for (column, chunk) in group.list(1).iter().enumerate() {
                chunks.push(Self::chunk(
                    &bytes,
                    leaves.get(column)?,
                    column,
                    chunk.get(3)?,
                )?);
            }
            if chunks.iter().any(|c| c.rows.len() != rows) {
                return None;
            }
            groups.push(Group { rows, chunks });
        }
        Some(Self {
            footer_at,
            footer_len,
            version: meta.int(1)?,
            num_rows: meta.size(3)?,
            created_by: meta.text(6).unwrap_or_default(),
            leaves,
            groups,
            events,
            bytes,
        })
    }

    /// Reads the pages of one column chunk, from what its metadata says.
    fn chunk(bytes: &[u8], leaf: &Leaf, column: usize, meta: &Thrift) -> Option<Chunk> {
        let start = meta.size(11).or_else(|| meta.size(9))?;
        let len = meta.size(7)?;
        let num_values = meta.size(5)?;
        let mut pages = Vec::new();
        let mut dictionary: Vec<Cell> = Vec::new();
        let mut rows = Vec::new();
        let mut at = start;
        while at < start + len {
            let mut r = Reader { bytes, at };
            let header = read_struct(
                &mut r,
                Some(&PAGE_HEADER),
                PAGE_HEADER.name,
                &mut Vec::new(),
            )?;
            let header_len = r.at - at;
            let body_len = header.size(3)?;
            let body = r.take(body_len)?;
            let mut page = Page {
                start: at,
                header_len,
                body_len,
                header: header.clone(),
                num_values: 0,
                encoding: 0,
                entries: None,
                data: None,
            };
            match header.int(1)? {
                2 => {
                    let inner = header.get(7)?;
                    page.num_values = inner.size(1)?;
                    page.encoding = inner.int(2)?;
                    dictionary = read_values(body, leaf.physical, page.num_values)?.0;
                    page.entries = Some(dictionary.clone());
                }
                0 => {
                    let inner = header.get(5)?;
                    page.num_values = inner.size(1)?;
                    page.encoding = inner.int(2)?;
                    let data =
                        read_data_page(body, leaf, page.num_values, page.encoding, &dictionary)?;
                    rows.extend(data.rows.iter().cloned());
                    page.data = Some(data);
                }
                _ => return None,
            }
            pages.push(page);
            at = r.at;
        }
        if at != start + len || rows.len() != num_values {
            return None;
        }
        let stats = meta.get(12);
        Some(Chunk {
            column,
            start,
            len,
            pages,
            num_values,
            encodings: meta
                .list(2)
                .iter()
                .filter_map(|e| match e {
                    Thrift::Int(value) => Some(*value),
                    _ => None,
                })
                .collect(),
            null_count: stats.and_then(|s| s.int(3)),
            min: stats.and_then(|s| s.bytes(6)).map(<[u8]>::to_vec),
            max: stats.and_then(|s| s.bytes(5)).map(<[u8]>::to_vec),
            rows,
        })
    }

    /// The rows of one column, over every row group.
    #[cfg(test)]
    fn column(&self, column: usize) -> Vec<Option<Cell>> {
        self.groups
            .iter()
            .flat_map(|g| g.chunks[column].rows.iter().cloned())
            .collect()
    }
}

// The map of the file.

/// "bytes 234 to 353": a range as a request names it, both ends in.
fn span(start: usize, end: usize) -> String {
    format!("bytes {start} to {}", end.saturating_sub(1))
}

/// A minimum or maximum from the statistics: the value as PLAIN writes
/// it, a string without its length.
fn stat(bytes: &[u8], physical: i64) -> String {
    match physical {
        1 => <[u8; 4]>::try_from(bytes)
            .map(|b| i32::from_le_bytes(b).to_string())
            .unwrap_or_default(),
        2 => <[u8; 8]>::try_from(bytes)
            .map(|b| i64::from_le_bytes(b).to_string())
            .unwrap_or_default(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// `text` cut to `max` characters, with a mark where it was cut.
fn fit(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end_matches([',', ' ']))
}

/// "a, b and c".
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// A part of the file that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Head,
    Page {
        group: usize,
        column: usize,
        page: usize,
    },
    Footer,
    Tail,
}

impl Part {
    fn id(self) -> String {
        match self {
            Self::Head => "head".to_owned(),
            Self::Page {
                group,
                column,
                page,
            } => format!("g{group}c{column}p{page}"),
            Self::Footer => "footer".to_owned(),
            Self::Tail => "tail".to_owned(),
        }
    }

    fn named(id: &str) -> Option<Self> {
        match id {
            "head" => Some(Self::Head),
            "footer" => Some(Self::Footer),
            "tail" => Some(Self::Tail),
            _ => {
                let (group, rest) = id.strip_prefix('g')?.split_once('c')?;
                let (column, page) = rest.split_once('p')?;
                Some(Self::Page {
                    group: group.parse().ok()?,
                    column: column.parse().ok()?,
                    page: page.parse().ok()?,
                })
            }
        }
    }
}

/// The file as a map: its parts in the order of their bytes, to press,
/// and a query whose byte ranges are marked and counted.
#[derive(Clone, Debug)]
pub struct FileMap {
    file: Parquet,
    /// The columns of the query.
    picked: Vec<bool>,
    selected: Option<Part>,
    /// Chunks that touch are fetched in one request.
    join: bool,
}

impl FileMap {
    /// `columns` names the columns of the query at the start (joined by
    /// commas), `part` the part that is selected (`head`, `footer`, `tail`
    /// or a page as `g0c2p1`), and `join` 0 fetches every chunk by itself.
    pub fn new(spec: &FigureSpec) -> Self {
        let file = Parquet::trips();
        let wanted: Vec<&str> = spec.text("columns", "").split(',').collect();
        let picked = file
            .leaves
            .iter()
            .map(|leaf| wanted.contains(&leaf.name.as_str()))
            .collect();
        let mut me = Self {
            file,
            picked,
            selected: None,
            join: spec.text("join", "1") != "0",
        };
        me.select(spec.text("part", ""));
        me
    }

    fn select(&mut self, id: &str) {
        if let Some(part) = Part::named(id)
            && (!matches!(part, Part::Page { .. }) || self.page(part).is_some())
        {
            self.selected = Some(part);
        }
    }

    /// The chunk and the page a part names.
    fn page(&self, part: Part) -> Option<(&Chunk, &Page)> {
        let Part::Page {
            group,
            column,
            page,
        } = part
        else {
            return None;
        };
        let chunk = self.file.groups.get(group)?.chunks.get(column)?;
        Some((chunk, chunk.pages.get(page)?))
    }

    fn any(&self) -> bool {
        self.picked.iter().any(|p| *p)
    }

    /// The names of the query's columns, in the schema's order.
    fn names(&self) -> Vec<String> {
        self.file
            .leaves
            .iter()
            .zip(&self.picked)
            .filter(|(_, picked)| **picked)
            .map(|(leaf, _)| leaf.name.clone())
            .collect()
    }

    /// The query's column chunks, each from its first byte to the byte
    /// after its last, in the order of the file.
    fn chunks(&self) -> Vec<(usize, usize)> {
        self.file
            .groups
            .iter()
            .flat_map(|g| &g.chunks)
            .filter(|c| self.picked.get(c.column) == Some(&true))
            .map(|c| (c.start, c.start + c.len))
            .collect()
    }

    /// The ranges to ask for: the chunks, with those that touch made one
    /// when `join` is on.
    fn ranges(&self) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (start, end) in self.chunks() {
            match out.last_mut() {
                Some(last) if self.join && last.1 == start => last.1 = end,
                _ => out.push((start, end)),
            }
        }
        out
    }

    /// Requests for the query: the tail, the footer and each range.
    fn requests(&self) -> usize {
        if self.any() {
            2 + self.ranges().len()
        } else {
            0
        }
    }

    /// Bytes fetched for the query: the tail, the footer and the chunks.
    fn fetched(&self) -> usize {
        if !self.any() {
            return 0;
        }
        let chunks: usize = self.chunks().iter().map(|(start, end)| end - start).sum();
        8 + self.file.footer_len + chunks
    }

    /// What the selected part is, in lines short enough for the drawing.
    fn detail(&self) -> Vec<String> {
        let file = &self.file;
        let size = file.bytes.len();
        let Some(part) = self.selected else {
            return vec![
                "Press a part of the file to see what it is and where it lies.".to_owned(),
                "Press a column after SELECT to put it in the query.".to_owned(),
            ];
        };
        match part {
            Part::Head => vec![
                "Bytes 0 to 3: the magic number, the letters PAR1.".to_owned(),
                "It says what kind of file this is, and nothing else.".to_owned(),
            ],
            Part::Tail => vec![
                format!(
                    "Bytes {} to {}: the footer's length, {} = {},",
                    size.saturating_sub(8),
                    size.saturating_sub(5),
                    hex(file
                        .bytes
                        .get(size.saturating_sub(8)..size.saturating_sub(4))
                        .unwrap_or(&[])),
                    file.footer_len
                ),
                format!(
                    "little-endian. Bytes {} to {}: PAR1 again.",
                    size.saturating_sub(4),
                    size.saturating_sub(1)
                ),
                format!(
                    "So the footer starts at {size} − 8 − {} = {}.",
                    file.footer_len, file.footer_at
                ),
            ],
            Part::Footer => {
                let chunks: usize = file.groups.iter().map(|g| g.chunks.len()).sum();
                vec![
                    format!(
                        "Bytes {} to {}: FileMetaData, {} bytes of Thrift.",
                        file.footer_at,
                        (file.footer_at + file.footer_len).saturating_sub(1),
                        file.footer_len
                    ),
                    format!(
                        "It holds the schema, the count of {} rows, and for each of",
                        file.num_rows
                    ),
                    format!("the {chunks} column chunks its type, sizes, offsets and statistics."),
                ]
            }
            Part::Page { group, .. } => {
                let Some((chunk, page)) = self.page(part) else {
                    return Vec::new();
                };
                let Some(leaf) = file.leaves.get(chunk.column) else {
                    return Vec::new();
                };
                let stats = match (&chunk.min, &chunk.max) {
                    (Some(min), Some(max)) => format!(
                        "min {} · max {}",
                        stat(min, leaf.physical),
                        stat(max, leaf.physical)
                    ),
                    _ => "no min or max".to_owned(),
                };
                vec![
                    format!(
                        "{}, row group {group}: chunk of {} bytes at {}, {} values",
                        leaf.name, chunk.len, chunk.start, chunk.num_values
                    ),
                    format!(
                        "{} page at {}: header {} + {} bytes, {}, {}",
                        if page.is_dictionary() {
                            "dictionary"
                        } else {
                            "data"
                        },
                        page.start,
                        page.header_len,
                        page.body_len,
                        counted(page.num_values, "value", "values"),
                        named(ENCODINGS, page.encoding).unwrap_or("?")
                    ),
                    format!(
                        "{stats} · {}",
                        counted(
                            usize::try_from(chunk.null_count.unwrap_or(0)).unwrap_or(0),
                            "null",
                            "nulls"
                        )
                    ),
                ]
            }
        }
    }

    /// What the selected part is, in a sentence.
    fn selected_said(&self, part: Part) -> String {
        let file = &self.file;
        let size = file.bytes.len();
        match part {
            Part::Head => "Selected: bytes 0 to 3, the magic number PAR1.".to_owned(),
            Part::Tail => format!(
                "Selected: the last 8 bytes, which are the footer's length ({} bytes, little-endian) and PAR1 again; the footer starts at {size} − 8 − {} = {}.",
                file.footer_len, file.footer_len, file.footer_at
            ),
            Part::Footer => format!(
                "Selected: the footer, {}, a FileMetaData of {} bytes of Thrift that describes {} rows in {} row groups.",
                span(file.footer_at, file.footer_at + file.footer_len),
                file.footer_len,
                file.num_rows,
                file.groups.len()
            ),
            Part::Page { group, .. } => {
                let Some((chunk, page)) = self.page(part) else {
                    return String::new();
                };
                let name = file
                    .leaves
                    .get(chunk.column)
                    .map_or("?", |l| l.name.as_str());
                format!(
                    "Selected: the {} page of {name} in row group {group}, at byte {}: a header of {} and a body of {} holding {} as {}; its chunk is {}.",
                    if page.is_dictionary() {
                        "dictionary"
                    } else {
                        "data"
                    },
                    page.start,
                    counted(page.header_len, "byte", "bytes"),
                    counted(page.body_len, "byte", "bytes"),
                    counted(page.num_values, "value", "values"),
                    named(ENCODINGS, page.encoding).unwrap_or("?"),
                    span(chunk.start, chunk.start + chunk.len)
                )
            }
        }
    }

    /// The query's cost in a line of the drawing.
    fn summary(&self) -> String {
        if !self.any() {
            return "The query is empty: nothing is read.".to_owned();
        }
        format!(
            "tail + footer + {} = {} · {} of {} bytes",
            counted(self.ranges().len(), "range", "ranges"),
            counted(self.requests(), "request", "requests"),
            grouped(self.fetched() as u128),
            grouped(self.file.bytes.len() as u128)
        )
    }

    /// A box to press, with its words in the middle.
    fn press(
        &self,
        svg: &mut Svg,
        part: Part,
        label: &str,
        at: (f64, f64, f64, f64),
        read: bool,
        words: &str,
    ) {
        let (x, y, w, h) = at;
        let class = if self.selected == Some(part) {
            "lf-fill-accent"
        } else if read {
            "lf-c2"
        } else {
            "lf-bit"
        };
        svg.hit(&format!("part:{}", part.id()), label, |s| {
            s.rect(at, 3.0, class);
            s.text((x + w / 2.0, y + h / 2.0 + 4.0), "lf-mid lf-small", words);
        });
    }
}

impl Figure for FileMap {
    fn size(&self) -> (u32, u32) {
        (400, 334)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let file = &self.file;
        let any = self.any();
        svg.text((4.0, 17.0), "lf-small lf-muted", "SELECT");
        for (c, leaf) in file.leaves.iter().enumerate() {
            let x = 50.0 + 70.0 * c as f64;
            let on = self.picked[c];
            let label = format!(
                "{}: {} the query",
                leaf.name,
                if on { "in" } else { "not in" }
            );
            svg.hit(&format!("col:{c}"), &label, |s| {
                s.rect(
                    (x, 2.0, 68.0, 22.0),
                    6.0,
                    if on { "lf-bit lf-on" } else { "lf-bit" },
                );
                s.text(
                    (x + 34.0, 17.0),
                    if on {
                        "lf-mid lf-small lf-on-ink"
                    } else {
                        "lf-mid lf-small"
                    },
                    &leaf.name,
                );
            });
        }
        self.press(
            &mut svg,
            Part::Head,
            "The first 4 bytes of the file",
            (4.0, 32.0, 64.0, 20.0),
            false,
            "PAR1",
        );
        svg.text(
            (76.0, 46.0),
            "lf-small lf-muted",
            "the magic number, bytes 0 to 3",
        );
        for (g, group) in file.groups.iter().enumerate() {
            let top = 60.0 + 68.0 * g as f64;
            svg.text(
                (4.0, top + 11.0),
                "lf-small lf-muted",
                &format!(
                    "row group {g}: {}, {}",
                    counted(group.rows, "row", "rows"),
                    span(group.start(), group.end())
                ),
            );
            for chunk in &group.chunks {
                let Some(leaf) = file.leaves.get(chunk.column) else {
                    continue;
                };
                let read = self.picked[chunk.column];
                let x = 4.0 + 79.0 * chunk.column as f64;
                let y = top + 16.0;
                svg.rect(
                    (x, y, 76.0, 44.0),
                    4.0,
                    if read { "lf-c2" } else { "lf-box" },
                );
                svg.text((x + 38.0, y + 14.0), "lf-mid lf-small", &leaf.name);
                let count = chunk.pages.len().max(1) as f64;
                let width = (72.0 - 2.0 * (count - 1.0)) / count;
                for (p, page) in chunk.pages.iter().enumerate() {
                    let kind = if page.is_dictionary() { "dict" } else { "data" };
                    let label = format!(
                        "The {} page of {} in row group {g}",
                        if page.is_dictionary() {
                            "dictionary"
                        } else {
                            "data"
                        },
                        leaf.name
                    );
                    self.press(
                        &mut svg,
                        Part::Page {
                            group: g,
                            column: chunk.column,
                            page: p,
                        },
                        &label,
                        (x + 2.0 + (width + 2.0) * p as f64, y + 20.0, width, 22.0),
                        read,
                        kind,
                    );
                }
            }
        }
        self.press(
            &mut svg,
            Part::Footer,
            "The footer",
            (4.0, 198.0, 392.0, 22.0),
            any,
            &format!(
                "footer: FileMetaData, {}",
                span(file.footer_at, file.footer_at + file.footer_len)
            ),
        );
        let tail = if self.selected == Some(Part::Tail) {
            "lf-fill-accent"
        } else if any {
            "lf-c2"
        } else {
            "lf-bit"
        };
        svg.hit("part:tail", "The last 8 bytes of the file", |s| {
            s.rect((4.0, 226.0, 194.0, 22.0), 3.0, tail);
            s.rect((202.0, 226.0, 194.0, 22.0), 3.0, tail);
            s.text(
                (101.0, 241.0),
                "lf-mid lf-small",
                "length of the footer, 4 bytes",
            );
            s.text((299.0, 241.0), "lf-mid lf-small", "PAR1, 4 bytes");
        });
        svg.line((4.0, 258.0), (396.0, 258.0), "lf-rule");
        for (i, line) in self.detail().iter().enumerate() {
            svg.text((4.0, 274.0 + 16.0 * i as f64), "lf-small", line);
        }
        svg.text((4.0, 327.0), "lf-small lf-bold", &self.summary());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("join", "One request for chunks that touch", self.join),
            button("clear", "Empty the query", self.any()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(column) = action.hit("col:").and_then(|c| c.parse::<usize>().ok())
            && let Some(picked) = self.picked.get_mut(column)
        {
            *picked = !*picked;
        }
        if let Some(part) = action.hit("part:") {
            let part = part.to_owned();
            self.select(&part);
        }
        match action.pressed() {
            Some("join") => self.join = !self.join,
            Some("clear") => self.picked.iter_mut().for_each(|p| *p = false),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let file = &self.file;
        let mut out = match self.selected {
            None => format!(
                "trips.parquet is {} bytes: the magic number, {} row groups of {} column chunks each, a footer of {} bytes, the footer's length and the magic number again.",
                grouped(file.bytes.len() as u128),
                file.groups.len(),
                file.leaves.len(),
                file.footer_len
            ),
            Some(part) => self.selected_said(part),
        };
        if self.any() {
            let ranges: Vec<String> = self
                .ranges()
                .iter()
                .map(|(start, end)| span(*start, *end))
                .collect();
            out.push_str(&format!(
                " SELECT {} reads the last 8 bytes, the footer of {} bytes and {} in {} ({}): {} and {} of {} bytes.",
                self.names().join(", "),
                file.footer_len,
                counted(self.chunks().len(), "column chunk", "column chunks"),
                counted(ranges.len(), "range", "ranges"),
                listed(&ranges),
                counted(self.requests(), "request", "requests"),
                grouped(self.fetched() as u128),
                grouped(file.bytes.len() as u128)
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "selected" => self.selected.is_some_and(|part| part.id() == want),
            "query" => self.names().join(",") == want,
            "count" => want.parse() == Ok(self.names().len()),
            "ranges" => self.any() && want.parse() == Ok(self.ranges().len()),
            "requests" => self.any() && want.parse() == Ok(self.requests()),
            "bytes" => self.any() && want.parse() == Ok(self.fetched()),
            "join" => (want == "1") == self.join,
            _ => false,
        })
    }
}

// The footer, one field at a time.

/// The footer's bytes under a working reader of the compact protocol:
/// each press takes one field, one list element or one stop byte.
#[derive(Clone, Debug)]
pub struct Footer {
    file: Parquet,
    /// Where "Start again" goes back to.
    start: usize,
    /// The event shown.
    at: usize,
}

impl Footer {
    /// `from` is the path of the field to start at
    /// (`FileMetaData.row_groups`); without it, the footer's first byte.
    pub fn new(spec: &FigureSpec) -> Self {
        let file = Parquet::trips();
        let from = spec.text("from", "");
        let start = file.events.iter().position(|e| e.path == from).unwrap_or(0);
        Self {
            file,
            start,
            at: start,
        }
    }

    fn event(&self) -> Option<&Event> {
        self.file.events.get(self.at)
    }

    /// Where "skip" lands: the end of what this event opens, or else the
    /// end of the struct or list it is in.
    fn skip_to(&self) -> usize {
        self.event()
            .map_or(self.at, |e| e.opens.unwrap_or(e.end))
            .min(self.file.events.len().saturating_sub(1))
    }

    fn bytes(&self, start: usize, len: usize) -> &[u8] {
        self.file.bytes.get(start..start + len).unwrap_or(&[])
    }

    /// The value of an event as one short phrase.
    fn brief(shown: &Shown) -> String {
        match shown {
            Shown::Flag(flag) => flag.to_string(),
            Shown::Int {
                value,
                means: Some(name),
                ..
            } => format!("{value} ({name})"),
            Shown::Int { value, .. } => value.to_string(),
            Shown::Binary { text, .. } => text.clone(),
            Shown::List { size, .. } => format!("a list of {size}"),
            Shown::Struct { name } => format!("a {name}"),
        }
    }

    /// One line of the log.
    fn line(event: &Event) -> String {
        match &event.what {
            What::Field { name, value, .. } => format!("{name} = {}", Self::brief(value)),
            What::Item { index, value, .. } => format!("[{index}] = {}", Self::brief(value)),
            What::Stop { ends } => format!("00: end of {ends}"),
        }
    }

    /// How the bytes after the header become the value: two lines.
    fn value_lines(&self, event: &Event, head: usize, name: &str, shown: &Shown) -> [String; 2] {
        let rest = hex(self.bytes(event.start + head, event.len - head));
        match shown {
            Shown::Flag(flag) => [
                "No byte follows: for a bool, the type is the value.".to_owned(),
                format!("{name} = {flag}"),
            ],
            Shown::Int { raw, value, means } => [
                format!("{rest} → varint {raw} → zigzag → {value}"),
                match means {
                    Some(means) => format!("{name} = {value}, which is {means}"),
                    None => format!("{name} = {value}"),
                },
            ],
            Shown::Binary { len, text } => [
                format!(
                    "{} → a length of {len}, then {}",
                    hex(self.bytes(event.start + head, event.len - head - len)),
                    counted(*len, "byte", "bytes")
                ),
                format!("{name} = {}", fit(text, 44)),
            ],
            Shown::List { size, kind } => [
                format!(
                    "{rest} → {} of type {kind} ({})",
                    counted(*size, "element", "elements"),
                    if *kind <= 2 { "bool" } else { wire_name(*kind) }
                ),
                if *kind == 12 {
                    format!("{name}: structs, each ended by its own 00")
                } else {
                    format!("{name}: elements follow, with no headers")
                },
            ],
            Shown::Struct { name: inner } => [
                "A struct follows; its field ids start again from 0.".to_owned(),
                format!("{name}: a {inner}"),
            ],
        }
    }
}

impl Figure for Footer {
    fn size(&self) -> (u32, u32) {
        (400, 264)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let Some(event) = self.event() else {
            return svg.done();
        };
        let file = &self.file;
        let end = file.footer_at + file.footer_len;
        // Three rows of sixteen bytes, from the row the event starts in.
        let first = (event.start - file.footer_at) / 16;
        for row in 0..3 {
            let offset = file.footer_at + (first + row) * 16;
            if offset >= end {
                break;
            }
            let y = 2.0 + 19.0 * row as f64;
            svg.text(
                (36.0, y + 13.0),
                "lf-end lf-tiny lf-muted",
                &offset.to_string(),
            );
            for i in 0..16 {
                let at = offset + i;
                let Some(byte) = file.bytes.get(at).filter(|_| at < end) else {
                    break;
                };
                let x = 42.0 + 22.0 * i as f64;
                let now = (event.start..event.start + event.len).contains(&at);
                if now {
                    svg.rect((x, y, 21.0, 17.0), 2.0, "lf-fill-accent");
                }
                let class = if now {
                    "lf-mid lf-mono lf-small lf-bold"
                } else if at < event.start {
                    "lf-mid lf-mono lf-small lf-muted"
                } else {
                    "lf-mid lf-mono lf-small"
                };
                svg.text((x + 10.5, y + 13.0), class, &format!("{byte:02X}"));
            }
        }
        // The first byte of the event, bit by bit.
        let byte = file.bytes.get(event.start).copied().unwrap_or(0);
        let cell = |i: u32| 4.0 + 19.0 * f64::from(i) + if i >= 4 { 8.0 } else { 0.0 };
        let bits = |svg: &mut Svg, high: &str, low: &str| {
            for i in 0..8 {
                svg.rect((cell(i), 66.0, 18.0, 26.0), 3.0, "lf-box");
                svg.text(
                    (cell(i) + 9.0, 86.0),
                    "lf-mid lf-digit",
                    if byte >> (7 - i) & 1 == 1 { "1" } else { "0" },
                );
            }
            svg.path("M4 96 v5 H79 v-5", "lf-none lf-line");
            svg.path("M88 96 v5 H163 v-5", "lf-none lf-line");
            svg.text((41.5, 115.0), "lf-mid lf-small", high);
            svg.text((125.5, 115.0), "lf-mid lf-small", low);
        };
        let lines = match &event.what {
            What::Field {
                header,
                head,
                before,
                id,
                kind,
                within,
                name,
                value,
            } => {
                let delta = header >> 4;
                bits(&mut svg, &format!("delta {delta}"), &format!("type {kind}"));
                svg.text(
                    (176.0, 78.0),
                    "lf-small",
                    &if delta == 0 {
                        format!("delta 0: the id follows, {id}")
                    } else {
                        format!("field id: {before} + {delta} = {id}")
                    },
                );
                svg.text((176.0, 96.0), "lf-bold", name);
                svg.text(
                    (176.0, 113.0),
                    "lf-small lf-muted",
                    &format!("of {within} · type {kind}, {}", wire_name(*kind)),
                );
                self.value_lines(event, *head, name, value)
            }
            What::Item { index, of, value } => {
                svg.text(
                    (4.0, 84.0),
                    "",
                    &format!("Element {} of {of} of the list.", index + 1),
                );
                svg.text(
                    (4.0, 104.0),
                    "lf-small lf-muted",
                    "No header: the list said the type of its elements once.",
                );
                self.value_lines(event, 0, &format!("[{index}]"), value)
            }
            What::Stop { ends } => {
                bits(&mut svg, "0", "0");
                svg.text((176.0, 78.0), "lf-small", "no delta and no type:");
                svg.text((176.0, 96.0), "lf-bold", "the stop byte");
                svg.text((176.0, 113.0), "lf-small lf-muted", &format!("of {ends}"));
                [
                    format!("00 ends the {ends}. No field has type 0."),
                    "What follows belongs to whatever held this struct.".to_owned(),
                ]
            }
        };
        svg.line((4.0, 124.0), (396.0, 124.0), "lf-rule");
        svg.text((4.0, 142.0), "", &lines[0]);
        svg.text((4.0, 160.0), "lf-bold", &lines[1]);
        let place = event
            .path
            .strip_prefix("FileMetaData.")
            .unwrap_or("FileMetaData itself");
        svg.text(
            (4.0, 180.0),
            "lf-small lf-muted",
            &format!("path: {}", fit(place, 60)),
        );
        svg.line((4.0, 188.0), (396.0, 188.0), "lf-rule");
        // The last fields read, the newest at the foot.
        let from = self.at.saturating_sub(3).max(self.start.min(self.at));
        for (i, index) in (from..=self.at).enumerate() {
            let Some(past) = file.events.get(index) else {
                continue;
            };
            svg.text(
                (4.0, 204.0 + 16.0 * i as f64),
                if index == self.at {
                    "lf-small lf-bold"
                } else {
                    "lf-small lf-muted"
                },
                &format!("byte {}: {}", past.start, fit(&Self::line(past), 50)),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let last = self.file.events.len().saturating_sub(1);
        let skip = match self.event() {
            Some(event) if event.opens.is_some() => "Skip what it opens",
            _ => "To the end of this struct",
        };
        vec![
            button("next", "Next", self.at < last),
            button("skip", skip, self.skip_to() > self.at),
            button("back", "Back", self.at > 0),
            button("reset", "Start again", self.at != self.start),
        ]
    }

    fn act(&mut self, action: &Action) {
        let last = self.file.events.len().saturating_sub(1);
        match action.pressed() {
            Some("next") => self.at = (self.at + 1).min(last),
            Some("skip") => self.at = self.skip_to().max(self.at),
            Some("back") => self.at = self.at.saturating_sub(1),
            Some("reset") => self.at = self.start,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let Some(event) = self.event() else {
            return "The footer could not be read.".to_owned();
        };
        let said = match &event.what {
            What::Field {
                header,
                head,
                id,
                kind,
                within,
                name,
                value,
                ..
            } => {
                let what = match value {
                    Shown::Flag(flag) => {
                        format!("a bool that is {flag}, held in the header itself")
                    }
                    Shown::Int { raw, value, means } => format!(
                        "whose bytes {} are the varint {raw}, zigzag for {value}{}",
                        hex(self.bytes(event.start + head, event.len - head)),
                        means.map(|m| format!(" ({m})")).unwrap_or_default()
                    ),
                    Shown::Binary { len, text } => {
                        format!("{} of binary: {text}", counted(*len, "byte", "bytes"))
                    }
                    Shown::List { size, kind } => format!(
                        "a list of {} of type {kind}",
                        counted(*size, "element", "elements")
                    ),
                    Shown::Struct { name } => format!("a {name}, whose fields follow"),
                };
                format!(
                    "the header 0x{header:02X} is delta {} and type {kind} ({}): field {id} of {within}, {name}, {what}",
                    header >> 4,
                    wire_name(*kind)
                )
            }
            What::Item { index, of, value } => format!(
                "element {} of {of} of a list, with no header: {}",
                index + 1,
                Self::brief(value)
            ),
            What::Stop { ends } => format!("0x00, the stop byte that ends the {ends}"),
        };
        format!(
            "Byte {} of the file, {} into the footer: {said}.",
            event.start,
            event.start - self.file.footer_at
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let Some(event) = self.event() else {
            return false;
        };
        all_wanted(goal, |key, want| match key {
            "path" => !matches!(event.what, What::Stop { .. }) && event.path == want,
            "byte" => want.parse() == Ok(event.start),
            _ => false,
        })
    }
}

// One data page, decoded in steps.

/// The pages the page figure can open: a name for goals, the label of
/// its option, the row group and the column.
const PAGES: [(&str, &str, usize, usize); 3] = [
    ("note0", "note, group 0", 0, 4),
    ("note1", "note, group 1", 1, 4),
    ("station0", "station, group 0", 0, 2),
];

/// One step of decoding a page.
#[derive(Clone, Debug, PartialEq)]
struct PageStep {
    /// The bytes it reads, counted from the page's first byte.
    span: (usize, usize),
    title: String,
    lines: Vec<String>,
    /// What is known once it is done: how many levels, how many indices,
    /// whether the stored values, whether the rows.
    levels: usize,
    indices: usize,
    values: bool,
    rows: bool,
}

/// How a run of the hybrid is read, in lines for the drawing.
fn run_lines(run: &Run, bytes: &[u8], what: &str, wanted: usize) -> (String, Vec<String>) {
    let header = bytes.first().copied().unwrap_or(0);
    let rest = bytes.get(1..).unwrap_or(&[]);
    let values: Vec<String> = run.values.iter().map(u32::to_string).collect();
    if run.packed {
        let groups = run.holds / 8;
        let mut lines = vec![
            format!(
                "{header:02X} = {header:08b}: low bit 1, so bit-packed; {header} >> 1 = {}",
                counted(groups, "group of 8", "groups of 8")
            ),
            if rest.len() == 1 {
                format!(
                    "{} = {:08b}, read from the right: {}",
                    hex(rest),
                    rest[0],
                    fit(&values.join(", "), 30)
                )
            } else {
                format!("{} → {}", hex(rest), fit(&values.join(", "), 40))
            },
        ];
        if run.holds > run.values.len() {
            lines.push(format!(
                "{} values fit, {wanted} {what} were left: the rest is padding.",
                run.holds
            ));
        }
        (format!("A bit-packed run of {what}"), lines)
    } else {
        let lines = vec![
            format!(
                "{header:02X} = {header:08b}: low bit 0, so a run; {header} >> 1 = {} times",
                run.holds
            ),
            format!(
                "the value in the next byte, {}: {} {what} of {}",
                hex(rest),
                run.values.len(),
                run.values.first().copied().unwrap_or(0)
            ),
        ];
        (format!("A run of equal {what}"), lines)
    }
}

/// One data page of the file taken apart in steps: header, levels, bit
/// width, runs, the dictionary, and the nulls put back.
#[derive(Clone, Debug)]
pub struct PageView {
    file: Parquet,
    /// Which of [`PAGES`].
    which: usize,
    /// How many steps are done.
    stage: usize,
    /// The rows the owner says hold a value.
    marked: Vec<bool>,
}

impl PageView {
    /// `page` is one of `note0`, `note1` and `station0`; `stage` is the
    /// number of steps already taken.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("page", "note0");
        let which = PAGES.iter().position(|p| p.0 == name).unwrap_or(0);
        let mut me = Self {
            file: Parquet::trips(),
            which,
            stage: 0,
            marked: Vec::new(),
        };
        me.open(which);
        me.stage = usize::try_from(spec.whole("stage", 0))
            .unwrap_or(0)
            .min(me.steps().len());
        me
    }

    fn open(&mut self, which: usize) {
        self.which = which.min(PAGES.len() - 1);
        self.stage = 0;
        self.marked = vec![false; self.data().map_or(0, |d| d.rows.len())];
    }

    fn chunk(&self) -> Option<&Chunk> {
        let (_, _, group, column) = PAGES[self.which];
        self.file.groups.get(group)?.chunks.get(column)
    }

    /// The chunk's data page.
    fn page(&self) -> Option<&Page> {
        self.chunk()?.pages.iter().find(|p| !p.is_dictionary())
    }

    fn data(&self) -> Option<&Decoded> {
        self.page()?.data.as_ref()
    }

    /// The entries of the chunk's dictionary page, if it has one.
    fn dictionary(&self) -> &[Cell] {
        self.chunk()
            .and_then(|c| c.pages.iter().find_map(|p| p.entries.as_deref()))
            .unwrap_or(&[])
    }

    /// The page's own bytes: header, then body.
    fn bytes(&self) -> &[u8] {
        self.page()
            .and_then(|p| self.file.bytes.get(p.start..p.start + p.len()))
            .unwrap_or(&[])
    }

    fn optional(&self) -> bool {
        self.data().is_some_and(|d| d.levels_len.is_some())
    }

    /// The steps of this page, each with what it makes known.
    fn steps(&self) -> Vec<PageStep> {
        let (Some(page), Some(data)) = (self.page(), self.data()) else {
            return Vec::new();
        };
        let bytes = self.bytes();
        let head = page.header_len;
        let rows = data.rows.len();
        let optional = data.levels_len.is_some();
        let encoding = named(ENCODINGS, page.encoding).unwrap_or("?");
        let mut steps = Vec::new();
        let mut levels = if optional { 0 } else { rows };
        let mut indices = 0;
        let mut push = |span: (usize, usize),
                        title: String,
                        lines: Vec<String>,
                        known: (usize, usize, bool, bool)| {
            steps.push(PageStep {
                span,
                title,
                lines,
                levels: known.0,
                indices: known.1,
                values: known.2,
                rows: known.3,
            });
        };
        push(
            (0, head),
            format!("The page header: {head} bytes of Thrift"),
            vec![
                format!(
                    "type DATA_PAGE · num_values {} · encoding {encoding}",
                    page.num_values
                ),
                format!(
                    "both sizes are {}: the body is stored as it is, not compressed",
                    page.body_len
                ),
                if optional {
                    "num_values counts the nulls too: it is the number of levels.".to_owned()
                } else {
                    "A required column has no levels: the body is values only.".to_owned()
                },
            ],
            (levels, 0, false, false),
        );
        if let Some(len) = data.levels_len {
            push(
                (head, 4),
                "Four bytes: the length of the definition levels".to_owned(),
                vec![
                    format!(
                        "{} is {len}, little-endian: the next {} are levels.",
                        hex(bytes.get(head..head + 4).unwrap_or(&[])),
                        counted(len, "byte", "bytes")
                    ),
                    "One level a row, 1 bit each: 0 is a null, 1 is a value.".to_owned(),
                ],
                (0, 0, false, false),
            );
            for run in &data.level_runs {
                let left = rows - levels;
                levels += run.values.len();
                let (title, lines) = run_lines(
                    run,
                    bytes
                        .get(head + run.start..head + run.start + run.len)
                        .unwrap_or(&[]),
                    "levels",
                    left,
                );
                push(
                    (head + run.start, run.len),
                    title,
                    lines,
                    (levels, 0, false, false),
                );
            }
        }
        let at = head + data.values_at;
        let present = data.stored.len();
        if let Some(width) = data.width {
            push(
                (at, 1),
                "One byte: the bit width of the indices".to_owned(),
                vec![
                    format!(
                        "{}: every index takes {}. The dictionary has {}.",
                        hex(bytes.get(at..=at).unwrap_or(&[])),
                        counted(width as usize, "bit", "bits"),
                        counted(self.dictionary().len(), "entry", "entries")
                    ),
                    "Runs follow as for the levels, but with no length before them.".to_owned(),
                ],
                (levels, 0, false, false),
            );
            for run in &data.index_runs {
                let left = present - indices;
                indices += run.values.len();
                let (title, lines) = run_lines(
                    run,
                    bytes
                        .get(head + run.start..head + run.start + run.len)
                        .unwrap_or(&[]),
                    "indices",
                    left,
                );
                push(
                    (head + run.start, run.len),
                    title,
                    lines,
                    (levels, indices, false, false),
                );
            }
            let pairs: Vec<String> = data
                .indices
                .iter()
                .zip(&data.stored)
                .map(|(index, cell)| format!("{index} → {}", cell.shown()))
                .collect();
            push(
                (0, 0),
                "Through the dictionary".to_owned(),
                vec![
                    "Each index names an entry of the chunk's dictionary page:".to_owned(),
                    fit(&pairs.join(", "), 60),
                ],
                (levels, indices, true, false),
            );
        } else {
            let len = page.len() - at;
            push(
                (at, len),
                "The values, PLAIN".to_owned(),
                if present == 0 {
                    vec![
                        "No byte is left: the page stores no value at all.".to_owned(),
                        format!(
                            "{} cost the {} of levels and nothing else.",
                            counted(rows, "null", "nulls"),
                            counted(data.values_at, "byte", "bytes")
                        ),
                    ]
                } else {
                    vec![format!(
                        "{} in {}, one after another.",
                        counted(present, "value", "values"),
                        counted(len, "byte", "bytes")
                    )]
                },
                (levels, 0, true, false),
            );
        }
        push(
            (0, 0),
            "The rows".to_owned(),
            if optional {
                vec![
                    "The values go, in order, to the rows whose level is 1.".to_owned(),
                    "A row with level 0 is a null. It took no value and no index.".to_owned(),
                ]
            } else {
                vec!["Nothing can be missing: value i is row i.".to_owned()]
            },
            (levels, indices, true, true),
        );
        steps
    }

    /// The step last taken.
    fn step(&self) -> Option<PageStep> {
        self.steps().into_iter().nth(self.stage.checked_sub(1)?)
    }

    /// The rows marked, as their numbers.
    fn marks(&self) -> Vec<usize> {
        (0..self.marked.len()).filter(|i| self.marked[*i]).collect()
    }
}

impl Figure for PageView {
    fn size(&self) -> (u32, u32) {
        (400, 322)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (Some(page), Some(data)) = (self.page(), self.data()) else {
            return svg.done();
        };
        let (_, label, _, _) = PAGES[self.which];
        let bytes = self.bytes();
        let steps = self.steps();
        let step = self.step();
        let known = step.as_ref();
        svg.text(
            (4.0, 12.0),
            "lf-small lf-muted",
            &format!(
                "{label}: the data page, {} at byte {} of the file",
                counted(bytes.len(), "byte", "bytes"),
                page.start
            ),
        );
        // The page's bytes: the step's own are filled, those behind it faint.
        let (from, len) = known.map_or((0, 0), |s| s.span);
        let done = steps
            .iter()
            .take(self.stage)
            .map(|s| s.span.0 + s.span.1)
            .max()
            .unwrap_or(0);
        for (i, byte) in bytes.iter().enumerate().take(32) {
            let (x, y) = (8.0 + 24.0 * (i % 16) as f64, 20.0 + 19.0 * (i / 16) as f64);
            let now = (from..from + len).contains(&i);
            if now {
                svg.rect((x, y, 23.0, 17.0), 2.0, "lf-fill-accent");
            } else if i < done {
                svg.rect((x, y, 23.0, 17.0), 2.0, "lf-soft");
            }
            svg.text(
                (x + 11.5, y + 13.0),
                if now {
                    "lf-mid lf-mono lf-small lf-bold"
                } else {
                    "lf-mid lf-mono lf-small"
                },
                &format!("{byte:02X}"),
            );
        }
        match known {
            Some(step) => {
                svg.text(
                    (4.0, 76.0),
                    "lf-bold",
                    &format!("{}. {}", self.stage, step.title),
                );
                for (i, line) in step.lines.iter().enumerate() {
                    svg.text((4.0, 93.0 + 15.0 * i as f64), "lf-small", line);
                }
            }
            None => {
                svg.text((4.0, 76.0), "lf-bold", "A page: a header, then a body");
                svg.text(
                    (4.0, 93.0),
                    "lf-small",
                    &format!(
                        "The first {} bytes are the header, the last {} the body.",
                        page.header_len, page.body_len
                    ),
                );
                svg.text(
                    (4.0, 108.0),
                    "lf-small",
                    "Press Next step to read them in the order a reader does.",
                );
            }
        }
        svg.line((4.0, 130.0), (396.0, 130.0), "lf-rule");
        // What the chunk's dictionary page gave, before this page.
        let entries: Vec<String> = self
            .dictionary()
            .iter()
            .enumerate()
            .map(|(i, cell)| format!("{i} {}", cell.shown()))
            .collect();
        if entries.is_empty() {
            svg.text(
                (4.0, 146.0),
                "lf-small lf-muted",
                "This chunk has no dictionary page: its values are PLAIN.",
            );
        } else {
            svg.text(
                (4.0, 146.0),
                "lf-small lf-muted",
                "The chunk's dictionary page, read before this one:",
            );
            for (i, half) in entries.chunks(2).enumerate() {
                svg.text(
                    (4.0, 161.0 + 15.0 * i as f64),
                    "lf-small",
                    &half.join(" · "),
                );
            }
        }
        let indices = known.map_or(0, |s| s.indices);
        if data.width.is_some() && indices > 0 {
            let seen: Vec<String> = data
                .indices
                .iter()
                .take(indices)
                .map(u32::to_string)
                .collect();
            svg.text(
                (4.0, 195.0),
                "lf-small",
                &format!("indices read: {}", seen.join(", ")),
            );
        }
        // The rows: what is known of each, to press.
        let levels = known.map_or(if self.optional() { 0 } else { data.rows.len() }, |s| {
            s.levels
        });
        let whole = known.is_some_and(|s| s.rows);
        let per_column = data.rows.len().div_ceil(2).max(1);
        for (i, row) in data.rows.iter().enumerate() {
            let (x, y) = (
                4.0 + 198.0 * (i / per_column) as f64,
                204.0 + 19.0 * (i % per_column) as f64,
            );
            let value = match row {
                _ if !whole => "?".to_owned(),
                Some(cell) => cell.shown(),
                None => "null".to_owned(),
            };
            let words = if self.optional() {
                let level = if i < levels {
                    data.levels[i].to_string()
                } else {
                    "?".to_owned()
                };
                format!("row {i}: level {level} → {value}")
            } else {
                format!("row {i}: {value}")
            };
            let marked = self.marked.get(i) == Some(&true);
            let label = format!(
                "{words}{}",
                if marked {
                    ", marked as holding a value"
                } else {
                    ""
                }
            );
            svg.hit(&format!("row:{i}"), &label, |s| {
                s.rect(
                    (x, y, 194.0, 17.0),
                    3.0,
                    if marked { "lf-bit lf-on" } else { "lf-bit" },
                );
                s.text(
                    (x + 6.0, y + 13.0),
                    if marked {
                        "lf-small lf-on-ink"
                    } else {
                        "lf-small"
                    },
                    &words,
                );
            });
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let options: Vec<&str> = PAGES.iter().map(|p| p.1).collect();
        vec![
            pick("page", "Page", &options, self.which),
            button("step", "Next step", self.stage < self.steps().len()),
            button("back", "Back", self.stage > 0),
            button("reset", "Start again", self.stage > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(which) = action.picked("page") {
            self.open(which);
        }
        if let Some(row) = action.hit("row:").and_then(|r| r.parse::<usize>().ok())
            && let Some(mark) = self.marked.get_mut(row)
        {
            *mark = !*mark;
        }
        match action.pressed() {
            Some("step") => self.stage = (self.stage + 1).min(self.steps().len()),
            Some("back") => self.stage = self.stage.saturating_sub(1),
            Some("reset") => self.stage = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (Some(page), Some(data)) = (self.page(), self.data()) else {
            return "The page could not be read.".to_owned();
        };
        let (_, _, group, column) = PAGES[self.which];
        let name = self
            .file
            .leaves
            .get(column)
            .map_or("?", |l| l.name.as_str());
        let steps = self.steps();
        let mut out = format!(
            "The data page of {name} in row group {group} is {} at byte {} of the file, a header of {} and a body of {}",
            counted(page.len(), "byte", "bytes"),
            page.start,
            counted(page.header_len, "byte", "bytes"),
            counted(page.body_len, "byte", "bytes")
        );
        match self.step() {
            None => out.push_str("; no step is taken yet."),
            Some(step) => {
                out.push_str(&format!(
                    "; step {} of {}, {}: ",
                    self.stage,
                    steps.len(),
                    step.title.to_lowercase()
                ));
                if step.rows {
                    let nulls = data.rows.iter().filter(|r| r.is_none()).count();
                    out.push_str(&format!(
                        "all {} are back, {} of them null.",
                        counted(data.rows.len(), "row", "rows"),
                        nulls
                    ));
                } else if self.optional() {
                    out.push_str(&format!(
                        "{} of {} levels and {} are read so far.",
                        step.levels,
                        data.rows.len(),
                        counted(
                            if step.values {
                                data.stored.len()
                            } else {
                                step.indices
                            },
                            if step.values { "value" } else { "index" },
                            if step.values { "values" } else { "indices" }
                        )
                    ));
                } else {
                    out.push_str(&format!(
                        "{} are read so far.",
                        counted(
                            if step.values {
                                data.stored.len()
                            } else {
                                step.indices
                            },
                            if step.values { "value" } else { "index" },
                            if step.values { "values" } else { "indices" }
                        )
                    ));
                }
            }
        }
        let marks: Vec<String> = self.marks().iter().map(usize::to_string).collect();
        if !marks.is_empty() {
            let (rows, hold) = if marks.len() == 1 {
                ("row", "holds")
            } else {
                ("rows", "hold")
            };
            out.push_str(&format!(
                " You say that {rows} {} {hold} a value.",
                listed(&marks)
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let marks: Vec<String> = self.marks().iter().map(usize::to_string).collect();
        all_wanted(goal, |key, want| match key {
            "page" => PAGES[self.which].0 == want,
            "marked" => marks.join(",") == want,
            "stage" => want.parse() == Ok(self.stage),
            "done" => (want == "1") == (self.stage == self.steps().len()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    // A small Parquet writer. It shares nothing with the reader above but
    // the `Cell` it is given: it has its own field ids, its own varints and
    // its own bit-packing, so that a slip in one does not hide in the other.

    /// Thrift's compact protocol, written.
    struct Wire {
        out: Vec<u8>,
        /// The last field id written in each struct that is open.
        last: Vec<i16>,
    }

    impl Wire {
        fn new() -> Self {
            Self {
                out: Vec::new(),
                last: vec![0],
            }
        }

        fn varint(&mut self, mut value: u64) {
            while value >= 0x80 {
                self.out.push((value & 0x7f) as u8 | 0x80);
                value >>= 7;
            }
            self.out.push(value as u8);
        }

        fn zigzag(&mut self, value: i64) {
            self.varint(((value << 1) ^ (value >> 63)) as u64);
        }

        fn header(&mut self, id: i16, kind: u8) {
            let last = self.last.last_mut().expect("a struct is open");
            let delta = id - *last;
            if (1..=15).contains(&delta) {
                self.out.push((delta as u8) << 4 | kind);
            } else {
                self.out.push(kind);
                let id = i64::from(id);
                self.varint(((id << 1) ^ (id >> 63)) as u64);
            }
            *self.last.last_mut().expect("a struct is open") = id;
        }

        fn i16(&mut self, id: i16, value: i16) {
            self.header(id, 4);
            self.zigzag(value.into());
        }

        fn i32(&mut self, id: i16, value: i32) {
            self.header(id, 5);
            self.zigzag(value.into());
        }

        fn i64(&mut self, id: i16, value: i64) {
            self.header(id, 6);
            self.zigzag(value);
        }

        fn flag(&mut self, id: i16, value: bool) {
            self.header(id, if value { 1 } else { 2 });
        }

        fn binary(&mut self, id: i16, value: &[u8]) {
            self.header(id, 8);
            self.varint(value.len() as u64);
            self.out.extend_from_slice(value);
        }

        /// The header of a list of `count` elements of `kind`.
        fn list(&mut self, id: i16, kind: u8, count: usize) {
            self.header(id, 9);
            if count <= 14 {
                self.out.push((count as u8) << 4 | kind);
            } else {
                self.out.push(0xF0 | kind);
                self.varint(count as u64);
            }
        }

        /// A field that is a struct: its fields follow, then `close`.
        fn open(&mut self, id: i16) {
            self.header(id, 12);
            self.last.push(0);
        }

        /// A struct that is an element of a list.
        fn element(&mut self) {
            self.last.push(0);
        }

        fn close(&mut self) {
            self.out.push(0);
            self.last.pop();
        }
    }

    /// The hybrid of run lengths and bit-packing, written: eight or more
    /// equal values in a row are a run, everything else is packed in
    /// groups of eight.
    fn write_hybrid(values: &[u32], width: u32) -> Vec<u8> {
        let run_at = |i: usize| values[i..].iter().take_while(|v| **v == values[i]).count();
        let mut wire = Wire::new();
        let mut i = 0;
        while i < values.len() {
            let run = run_at(i);
            if run >= 8 {
                wire.varint((run as u64) << 1);
                let bytes = values[i].to_le_bytes();
                wire.out
                    .extend_from_slice(&bytes[..width.div_ceil(8) as usize]);
                i += run;
                continue;
            }
            let mut end = i;
            loop {
                end = (end + 8).min(values.len());
                if end == values.len() || run_at(end) >= 8 {
                    break;
                }
            }
            let groups = (end - i).div_ceil(8);
            wire.varint((groups as u64) << 1 | 1);
            let (mut bits, mut held) = (0_u64, 0_u32);
            for at in 0..groups * 8 {
                let value = values.get(i + at).filter(|_| i + at < end).copied();
                bits |= u64::from(value.unwrap_or(0)) << held;
                held += width;
                while held >= 8 {
                    wire.out.push(bits as u8);
                    bits >>= 8;
                    held -= 8;
                }
            }
            i = end;
        }
        wire.out
    }

    /// The physical types the writer knows, with their numbers.
    #[derive(Clone, Copy, PartialEq)]
    enum Physical {
        Int32 = 1,
        Int64 = 2,
        ByteArray = 6,
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Logical {
        None,
        String,
        TimestampMicrosUtc,
    }

    /// A column to write.
    struct Column {
        name: &'static str,
        physical: Physical,
        logical: Logical,
        optional: bool,
        dictionary: bool,
        cells: Vec<Option<Cell>>,
    }

    /// A value as PLAIN writes it; `framed` puts a string's length first.
    fn plain(cell: &Cell, physical: Physical, framed: bool) -> Vec<u8> {
        match (cell, physical) {
            (Cell::Int(v), Physical::Int32) => {
                i32::try_from(*v).expect("fits").to_le_bytes().to_vec()
            }
            (Cell::Int(v), Physical::Int64) => v.to_le_bytes().to_vec(),
            (Cell::Text(t), Physical::ByteArray) => {
                let mut out = Vec::new();
                if framed {
                    out.extend_from_slice(&(t.len() as u32).to_le_bytes());
                }
                out.extend_from_slice(t.as_bytes());
                out
            }
            _ => panic!("a cell of the wrong type"),
        }
    }

    const PLAIN: i32 = 0;
    const RLE: i32 = 3;
    const RLE_DICTIONARY: i32 = 8;

    /// What the footer must say about a chunk that was written.
    struct Written {
        encodings: Vec<i32>,
        num_values: i64,
        size: i64,
        data_page_offset: i64,
        dictionary_page_offset: Option<i64>,
        null_count: i64,
        min: Option<Vec<u8>>,
        max: Option<Vec<u8>>,
    }

    /// Writes one page: its header, then its body.
    fn write_page(file: &mut Vec<u8>, dictionary: bool, count: usize, encoding: i32, body: &[u8]) {
        let mut head = Wire::new();
        head.i32(1, if dictionary { 2 } else { 0 });
        head.i32(2, body.len() as i32);
        head.i32(3, body.len() as i32);
        if dictionary {
            head.open(7);
            head.i32(1, count as i32);
            head.i32(2, encoding);
            head.close();
        } else {
            head.open(5);
            head.i32(1, count as i32);
            head.i32(2, encoding);
            head.i32(3, RLE);
            head.i32(4, RLE);
            head.close();
        }
        head.close();
        file.extend_from_slice(&head.out);
        file.extend_from_slice(body);
    }

    /// Writes the rows `from..to` of a column as one chunk.
    fn write_chunk(file: &mut Vec<u8>, column: &Column, from: usize, to: usize) -> Written {
        let cells = &column.cells[from..to];
        let present: Vec<&Cell> = cells.iter().flatten().collect();
        let start = file.len();
        let mut encodings = Vec::new();
        let mut body = Vec::new();
        if column.optional {
            let levels: Vec<u32> = cells.iter().map(|c| u32::from(c.is_some())).collect();
            let runs = write_hybrid(&levels, 1);
            body.extend_from_slice(&(runs.len() as u32).to_le_bytes());
            body.extend_from_slice(&runs);
        }
        let mut dictionary_page_offset = None;
        // A chunk with no value has nothing to put in a dictionary.
        let encoding = if column.dictionary && !present.is_empty() {
            let mut entries: Vec<&Cell> = Vec::new();
            for cell in &present {
                if !entries.contains(cell) {
                    entries.push(cell);
                }
            }
            let mut page = Vec::new();
            for entry in &entries {
                page.extend_from_slice(&plain(entry, column.physical, true));
            }
            dictionary_page_offset = Some(file.len() as i64);
            write_page(file, true, entries.len(), PLAIN, &page);
            let indices: Vec<u32> = present
                .iter()
                .map(|cell| entries.iter().position(|e| e == cell).expect("entered") as u32)
                .collect();
            let width = usize::BITS - (entries.len() - 1).leading_zeros();
            body.push(width as u8);
            body.extend_from_slice(&write_hybrid(&indices, width));
            encodings.extend([PLAIN, RLE_DICTIONARY]);
            RLE_DICTIONARY
        } else {
            for cell in &present {
                body.extend_from_slice(&plain(cell, column.physical, true));
            }
            encodings.push(PLAIN);
            PLAIN
        };
        if column.optional {
            encodings.push(RLE);
        }
        let data_page_offset = file.len() as i64;
        write_page(file, false, cells.len(), encoding, &body);
        // Numbers in their own order, strings byte by byte.
        fn below(a: &Cell, b: &Cell) -> bool {
            match (a, b) {
                (Cell::Int(a), Cell::Int(b)) => a < b,
                (Cell::Text(a), Cell::Text(b)) => a.as_bytes() < b.as_bytes(),
                _ => false,
            }
        }
        let ordered = |first: fn(&Cell, &Cell) -> bool| {
            let mut best: Option<&Cell> = None;
            for cell in &present {
                if best.is_none_or(|b| first(cell, b)) {
                    best = Some(cell);
                }
            }
            best.map(|cell| plain(cell, column.physical, false))
        };
        Written {
            encodings,
            num_values: cells.len() as i64,
            size: (file.len() - start) as i64,
            data_page_offset,
            dictionary_page_offset,
            null_count: (cells.len() - present.len()) as i64,
            min: ordered(below),
            max: ordered(|a, b| below(b, a)),
        }
    }

    /// Writes a whole file: the magic, the row groups, the footer, its
    /// length and the magic again.
    fn write_file(columns: &[Column], rows_per_group: usize, created_by: &str) -> Vec<u8> {
        let rows = columns[0].cells.len();
        let mut file = b"PAR1".to_vec();
        let mut groups: Vec<(usize, usize, Vec<Written>)> = Vec::new();
        let mut from = 0;
        while from < rows {
            let to = (from + rows_per_group).min(rows);
            let start = file.len();
            let chunks = columns
                .iter()
                .map(|column| write_chunk(&mut file, column, from, to))
                .collect();
            groups.push((to - from, start, chunks));
            from = to;
        }

        let mut meta = Wire::new();
        meta.i32(1, 1);
        // The schema: the root, then its children.
        meta.list(2, 12, columns.len() + 1);
        meta.element();
        meta.binary(4, b"trips");
        meta.i32(5, columns.len() as i32);
        meta.close();
        for column in columns {
            meta.element();
            meta.i32(1, column.physical as i32);
            meta.i32(3, i32::from(column.optional));
            meta.binary(4, column.name.as_bytes());
            match column.logical {
                Logical::None => {}
                Logical::String => {
                    meta.i32(6, 0);
                    meta.open(10);
                    meta.open(1);
                    meta.close();
                    meta.close();
                }
                Logical::TimestampMicrosUtc => {
                    meta.i32(6, 10);
                    meta.open(10);
                    meta.open(8);
                    meta.flag(1, true);
                    meta.open(2);
                    meta.open(2);
                    meta.close();
                    meta.close();
                    meta.close();
                    meta.close();
                }
            }
            meta.close();
        }
        meta.i64(3, rows as i64);
        meta.list(4, 12, groups.len());
        for (ordinal, (group_rows, start, chunks)) in groups.iter().enumerate() {
            let total: i64 = chunks.iter().map(|c| c.size).sum();
            meta.element();
            meta.list(1, 12, chunks.len());
            for (column, chunk) in columns.iter().zip(chunks) {
                meta.element();
                meta.i64(2, 0);
                meta.open(3);
                meta.i32(1, column.physical as i32);
                meta.list(2, 5, chunk.encodings.len());
                for encoding in &chunk.encodings {
                    meta.zigzag((*encoding).into());
                }
                meta.list(3, 8, 1);
                meta.varint(column.name.len() as u64);
                meta.out.extend_from_slice(column.name.as_bytes());
                meta.i32(4, 0);
                meta.i64(5, chunk.num_values);
                meta.i64(6, chunk.size);
                meta.i64(7, chunk.size);
                meta.i64(9, chunk.data_page_offset);
                if let Some(offset) = chunk.dictionary_page_offset {
                    meta.i64(11, offset);
                }
                meta.open(12);
                meta.i64(3, chunk.null_count);
                if let (Some(min), Some(max)) = (&chunk.min, &chunk.max) {
                    meta.binary(5, max);
                    meta.binary(6, min);
                }
                meta.close();
                meta.close();
                meta.close();
            }
            meta.i64(2, total);
            meta.i64(3, *group_rows as i64);
            meta.i64(5, *start as i64);
            meta.i64(6, total);
            meta.i16(7, ordinal as i16);
            meta.close();
        }
        meta.binary(6, created_by.as_bytes());
        meta.list(7, 12, columns.len());
        for _ in columns {
            meta.element();
            meta.open(1);
            meta.close();
            meta.close();
        }
        meta.close();

        file.extend_from_slice(&meta.out);
        file.extend_from_slice(&(meta.out.len() as u32).to_le_bytes());
        file.extend_from_slice(b"PAR1");
        file
    }

    // The table of the lesson.

    const ROWS: usize = 16;
    const ROWS_PER_GROUP: usize = 12;
    /// 8 December 2026, 06:00:00 UTC (07:00 in the Netherlands), in
    /// microseconds since 1970.
    const SIX: i64 = 1_796_709_600_000_000;
    const CREATED_BY: &str = "learn version 1.0.0 (build 0)";

    fn text(names: &[&str]) -> Vec<Option<Cell>> {
        names
            .iter()
            .map(|n| (!n.is_empty()).then(|| Cell::Text((*n).to_owned())))
            .collect()
    }

    fn ints(values: &[i64]) -> Vec<Option<Cell>> {
        values.iter().map(|v| Some(Cell::Int(*v))).collect()
    }

    fn trips() -> Vec<Column> {
        const U: &str = "Utrecht Centraal";
        const A: &str = "Amsterdam Zuid";
        const E: &str = "Eindhoven Centraal";
        const R: &str = "Rotterdam Centraal";
        let seconds = [0, 4, 9, 7, 15, 21, 30, 28, 41, 44, 52, 58, 63, 61, 70, 77];
        vec![
            Column {
                name: "trip_id",
                physical: Physical::Int64,
                logical: Logical::None,
                optional: false,
                dictionary: false,
                cells: ints(&(48_001..=48_016).collect::<Vec<i64>>()),
            },
            Column {
                name: "started_at",
                physical: Physical::Int64,
                logical: Logical::TimestampMicrosUtc,
                optional: false,
                dictionary: false,
                cells: ints(&seconds.map(|s| SIX + s * 1_000_000)),
            },
            Column {
                name: "station",
                physical: Physical::ByteArray,
                logical: Logical::String,
                optional: false,
                dictionary: true,
                cells: text(&[U, A, U, E, U, A, R, U, A, E, U, A, U, A, A, U]),
            },
            Column {
                name: "fare_cents",
                physical: Physical::Int32,
                logical: Logical::None,
                optional: false,
                dictionary: false,
                cells: ints(&[
                    289, 1250, 310, 289, 2140, 960, 289, 475, 1250, 310, 289, 730, 289, 960, 475,
                    310,
                ]),
            },
            Column {
                name: "note",
                physical: Physical::ByteArray,
                logical: Logical::String,
                optional: true,
                dictionary: true,
                cells: text(&[
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "",
                    "gate stuck",
                    "",
                    "group ticket",
                    "gate stuck",
                    "",
                    "",
                    "",
                    "",
                ]),
            },
        ]
    }

    fn written() -> Vec<u8> {
        write_file(&trips(), ROWS_PER_GROUP, CREATED_BY)
    }

    /// Bytes as `xxd -p -c 32` prints them.
    fn dump(bytes: &[u8]) -> String {
        bytes
            .chunks(32)
            .map(|line| line.iter().map(|b| format!("{b:02x}")).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_writer_writes_these_bytes() {
        let file = written();
        assert_eq!(
            file_bytes(),
            file,
            "FILE_HEX is not what the writer writes:\n{}",
            dump(&file)
        );
    }

    #[test]
    fn the_reader_recovers_the_table() {
        let table = trips();
        let read = Parquet::read(written()).expect("the file reads");
        assert_eq!(read.num_rows, ROWS);
        assert_eq!(read.leaves.len(), table.len());
        for (i, column) in table.iter().enumerate() {
            assert_eq!(read.leaves[i].name, column.name);
            assert_eq!(read.column(i), column.cells, "{}", column.name);
        }
    }

    // The helpers of the figures' tests.

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure
            .draw()
            .replace('\u{202f}', " ")
            .replace("&quot;", "\"")
            .replace("&gt;", ">")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("formats.parquet.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Every text of a drawing: where it sits, its classes and its words.
    fn texts(drawing: &str) -> Vec<(f64, String, String)> {
        let attr = |part: &str, name: &str| -> String {
            let (_, rest) = part
                .split_once(&format!("{name}=\""))
                .expect("the attribute");
            rest.split_once('"').expect("its end").0.to_owned()
        };
        drawing
            .split("<text ")
            .skip(1)
            .map(|part| {
                let (_, rest) = part.split_once('>').expect("the tag ends");
                let words = rest.split_once("</text>").expect("the text ends").0;
                let words = words
                    .replace("&quot;", "\"")
                    .replace("&gt;", ">")
                    .replace("&lt;", "<")
                    .replace("&amp;", "&");
                (
                    attr(part, "x").parse().expect("a number"),
                    attr(part, "class"),
                    words,
                )
            })
            .collect()
    }

    /// No text of the drawing runs past its edges, by a generous guess of
    /// the width of a letter.
    fn fits(figure: &dyn Figure) {
        let (wide, _) = figure.size();
        for (x, class, words) in texts(&figure.draw()) {
            let has = |name: &str| class.split(' ').any(|c| c == name);
            let size = if has("lf-digit") {
                20.0
            } else if has("lf-big") {
                17.0
            } else if has("lf-small") {
                11.0
            } else if has("lf-tiny") {
                9.5
            } else {
                13.0
            };
            let letter = if has("lf-mono") || has("lf-digit") {
                0.6
            } else if has("lf-bold") {
                0.57
            } else {
                0.54
            };
            let width = words.chars().count() as f64 * size * letter;
            let left = if has("lf-mid") {
                x - width / 2.0
            } else if has("lf-end") {
                x - width
            } else {
                x
            };
            assert!(
                left >= -1.0 && left + width <= f64::from(wide) + 1.0,
                "{words:?} runs from {left:.0} to {:.0}",
                left + width
            );
        }
    }

    /// Bytes as `xxd` prints them from `offset`.
    fn xxd(bytes: &[u8], offset: usize, len: usize) -> Vec<String> {
        bytes[offset..offset + len]
            .chunks(16)
            .enumerate()
            .map(|(i, line)| {
                let pairs: Vec<String> = line
                    .chunks(2)
                    .map(|pair| pair.iter().map(|b| format!("{b:02x}")).collect())
                    .collect();
                let text: String = line
                    .iter()
                    .map(|b| {
                        if (0x20..0x7f).contains(b) {
                            char::from(*b)
                        } else {
                            '.'
                        }
                    })
                    .collect();
                format!("{:08x}: {:<39}  {text}", offset + 16 * i, pairs.join(" "))
            })
            .collect()
    }

    // The encodings, against the examples of their specifications.

    #[test]
    fn varints_and_zigzag_follow_the_thrift_specification() {
        // The specification's own example: 50399 is DF 89 03.
        let mut wire = Wire::new();
        wire.varint(50_399);
        assert_eq!(wire.out, [0xDF, 0x89, 0x03]);
        let mut r = Reader {
            bytes: &wire.out,
            at: 0,
        };
        assert_eq!(r.varint(), Some(50_399));
        assert_eq!(r.at, 3);
        // The encodings lesson's example.
        let mut wire = Wire::new();
        wire.varint(300);
        assert_eq!(wire.out, [0xAC, 0x02]);
        // Zigzag: 0, −1, 1, −2, 2 are 0, 1, 2, 3, 4.
        for (value, zigzag) in [(0_i64, 0_u8), (-1, 1), (1, 2), (-2, 3), (2, 4), (63, 126)] {
            let mut wire = Wire::new();
            wire.zigzag(value);
            assert_eq!(wire.out, [zigzag], "{value}");
            assert_eq!(unzigzag(u64::from(zigzag)), value);
        }
        for value in [i64::MIN, i64::MAX, 119, -119, 1_796_709_600_000_000] {
            let mut wire = Wire::new();
            wire.zigzag(value);
            let mut r = Reader {
                bytes: &wire.out,
                at: 0,
            };
            assert_eq!(r.zigzag().map(|(_, v)| v), Some(value));
            assert_eq!(r.at, wire.out.len());
        }
        // The varint of the lesson's question: EE 01 is 238, zigzag for 119.
        let mut r = Reader {
            bytes: &[0xEE, 0x01],
            at: 0,
        };
        assert_eq!(r.zigzag(), Some((238, 119)));
        // A varint that never ends is refused.
        let mut r = Reader {
            bytes: &[0xFF; 12],
            at: 0,
        };
        assert_eq!(r.varint(), None);
    }

    #[test]
    fn bit_packing_follows_the_parquet_specification() {
        // The specification's example: 0 to 7 in 3 bits are 88 C6 FA.
        let packed = write_hybrid(&[0, 1, 2, 3, 4, 5, 6, 7], 3);
        assert_eq!(packed, [0x03, 0x88, 0xC6, 0xFA]);
        let runs = read_hybrid(&packed, 0, 3, 8).expect("it reads");
        assert_eq!(runs.len(), 1);
        assert!(runs[0].packed && runs[0].holds == 8 && runs[0].len == 4);
        assert_eq!(runs[0].values, [0, 1, 2, 3, 4, 5, 6, 7]);
        // A run: the count shifted left, then the value in whole bytes.
        assert_eq!(write_hybrid(&[5; 10], 3), [20, 5]);
        assert_eq!(write_hybrid(&[300; 9], 9), [18, 0x2C, 0x01]);
        let runs = read_hybrid(&[18, 0x2C, 0x01], 0, 9, 9).expect("it reads");
        assert_eq!(runs[0].values, [300; 9]);
        assert!(!runs[0].packed && runs[0].holds == 9);
        // The levels of the lesson's page: eight nulls, then 1, 0, 1, 1.
        let levels = [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1];
        assert_eq!(write_hybrid(&levels, 1), [0x10, 0x00, 0x03, 0x0D]);
        // A million nulls in a row are four bytes.
        assert_eq!(write_hybrid(&vec![0; 1_000_000], 1).len(), 4);
        // Whatever is written is read back, whatever the mix of runs.
        let mut state = 7_u32;
        for width in [1_u32, 2, 3, 5, 8, 11] {
            for len in [1_usize, 7, 8, 9, 23, 64, 100] {
                let values: Vec<u32> = (0..len)
                    .map(|i| {
                        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                        // Stretches of one value between stretches of many.
                        if (i / 13).is_multiple_of(2) {
                            (state >> 16) % (1 << width)
                        } else {
                            1
                        }
                    })
                    .collect();
                let bytes = write_hybrid(&values, width);
                let runs = read_hybrid(&bytes, 0, width, len).expect("it reads");
                let read: Vec<u32> = runs.iter().flat_map(|r| r.values.clone()).collect();
                assert_eq!(read, values, "width {width}, {len} values");
                assert_eq!(runs.iter().map(|r| r.len).sum::<usize>(), bytes.len());
            }
        }
        // Too few bytes for the values asked for.
        assert_eq!(read_hybrid(&[0x03], 0, 1, 4), None);
    }

    #[test]
    fn the_compact_reader_takes_long_headers_and_long_lists() {
        let mut wire = Wire::new();
        wire.i32(1, 7);
        // A gap of 19: the id cannot ride in the header.
        wire.i64(20, -3);
        wire.list(21, 5, 16);
        for i in 0..16 {
            wire.zigzag(i);
        }
        wire.flag(22, false);
        wire.open(23);
        wire.binary(1, b"in");
        wire.close();
        wire.close();
        assert_eq!(
            wire.out[..8],
            [0x15, 0x0E, 0x06, 0x28, 0x05, 0x19, 0xF5, 0x10]
        );
        let mut events = Vec::new();
        let mut r = Reader {
            bytes: &wire.out,
            at: 0,
        };
        let read = read_struct(&mut r, None, "top", &mut events).expect("it reads");
        assert_eq!(r.at, wire.out.len());
        assert_eq!(read.int(1), Some(7));
        assert_eq!(read.int(20), Some(-3));
        assert_eq!(read.list(21).len(), 16);
        assert_eq!(read.list(21)[15], Thrift::Int(15));
        assert_eq!(read.get(22), Some(&Thrift::Bool(false)));
        assert_eq!(read.get(23).and_then(|s| s.text(1)), Some("in".to_owned()));
        let What::Field { head, id, .. } = &events[1].what else {
            panic!("a field");
        };
        assert_eq!((*head, *id), (2, 20));
        // Every byte belongs to one event, and they follow each other.
        let mut at = 0;
        for event in &events {
            assert_eq!(event.start, at);
            at += event.len;
        }
        assert_eq!(at, wire.out.len());
        // The list's header opens up to its last element.
        assert_eq!(events[2].opens, Some(18));
        assert!(events[3..=18].iter().all(|e| e.end == 18));
        // Bytes that stop short are refused.
        let mut r = Reader {
            bytes: &wire.out[..wire.out.len() - 1],
            at: 0,
        };
        assert_eq!(read_struct(&mut r, None, "top", &mut Vec::new()), None);
    }

    // The file.

    #[test]
    fn the_file_is_laid_out_as_the_lesson_says() {
        let table = trips();
        let file = Parquet::trips();
        assert_eq!(file.bytes.len(), 1496);
        assert_eq!((file.footer_at, file.footer_len), (715, 773));
        assert_eq!(file.bytes.len() - 8 - file.footer_len, file.footer_at);
        assert_eq!((file.version, file.num_rows), (1, ROWS));
        assert_eq!(file.created_by, CREATED_BY);
        let leaves: Vec<(&str, i64, bool, &str)> = file
            .leaves
            .iter()
            .map(|l| (l.name.as_str(), l.physical, l.optional, l.logical.as_str()))
            .collect();
        assert_eq!(
            leaves,
            [
                ("trip_id", 2, false, ""),
                ("started_at", 2, false, "TIMESTAMP(MICROS, UTC)"),
                ("station", 6, false, "STRING"),
                ("fare_cents", 1, false, ""),
                ("note", 6, true, "STRING"),
            ]
        );
        // Chunks lie end to end from byte 4 to the footer.
        let rows: Vec<usize> = file.groups.iter().map(|g| g.rows).collect();
        assert_eq!(rows, [12, 4]);
        let mut at = 4;
        let mut from = 0;
        for group in &file.groups {
            assert_eq!(group.start(), at);
            for chunk in &group.chunks {
                assert_eq!(chunk.start, at, "{}", chunk.column);
                assert_eq!(chunk.num_values, group.rows);
                assert_eq!(chunk.pages.iter().map(Page::len).sum::<usize>(), chunk.len);
                // The statistics are those of the rows the chunk holds.
                let cells = &table[chunk.column].cells[from..from + group.rows];
                let mut present: Vec<String> = cells.iter().flatten().map(Cell::shown).collect();
                let nulls = cells.len() - present.len();
                assert_eq!(chunk.null_count, Some(nulls as i64));
                let physical = file.leaves[chunk.column].physical;
                if physical == 6 {
                    present.sort();
                } else {
                    present.sort_by_key(|v| v.parse::<i64>().expect("a number"));
                }
                assert_eq!(
                    chunk.min.as_ref().map(|b| stat(b, physical)),
                    present.first().cloned()
                );
                assert_eq!(
                    chunk.max.as_ref().map(|b| stat(b, physical)),
                    present.last().cloned()
                );
                at += chunk.len;
            }
            assert_eq!(group.end(), at);
            from += group.rows;
        }
        assert_eq!(at, file.footer_at);
        // Which chunks have a dictionary page, and their encodings.
        let shape: Vec<Vec<usize>> = file
            .groups
            .iter()
            .map(|g| g.chunks.iter().map(|c| c.pages.len()).collect())
            .collect();
        assert_eq!(shape, [[1, 1, 2, 1, 2], [1, 1, 2, 1, 1]]);
        assert_eq!(file.groups[0].chunks[2].encodings, [0, 8]);
        assert_eq!(file.groups[0].chunks[4].encodings, [0, 8, 3]);
        assert_eq!(file.groups[1].chunks[4].encodings, [0, 3]);
        // The sizes the text quotes.
        let lens: Vec<Vec<usize>> = file
            .groups
            .iter()
            .map(|g| g.chunks.iter().map(|c| c.len).collect())
            .collect();
        assert_eq!(lens, [[115, 115, 120, 65, 71], [49, 49, 71, 33, 23]]);
        let first = &file.groups[0].chunks[0].pages[0];
        assert_eq!((first.header_len, first.body_len), (19, 96));
        // The page of the page figure.
        let note = &file.groups[0].chunks[4];
        let page = &note.pages[1];
        assert_eq!((page.start, page.header_len, page.body_len), (462, 17, 11));
        assert_eq!(
            file.bytes[page.start + 17..page.start + 28],
            [4, 0, 0, 0, 0x10, 0x00, 0x03, 0x0D, 0x01, 0x03, 0x02]
        );
        let data = page.data.as_ref().expect("a data page");
        assert_eq!(data.levels, [0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1]);
        assert_eq!(
            (data.width, data.indices.as_slice()),
            (Some(1), &[0, 1, 0][..])
        );
        assert_eq!(data.rows.iter().filter(|r| r.is_none()).count(), 9);
    }

    #[test]
    fn a_broken_file_is_refused() {
        let file = written();
        assert!(Parquet::read(file.clone()).is_some());
        assert!(Parquet::read(Vec::new()).is_none());
        assert!(Parquet::read(file[..file.len() - 1].to_vec()).is_none());
        let mut bad = file.clone();
        bad[0] = b'Q';
        assert!(Parquet::read(bad).is_none());
        // A length that points into the data, where no footer decodes.
        let mut bad = file.clone();
        let at = bad.len() - 8;
        bad[at] = bad[at].wrapping_add(4);
        assert!(Parquet::read(bad).is_none());
        // A chunk that says it holds more values than its pages do.
        let mut bad = file;
        let place = bad
            .windows(3)
            .rposition(|w| w == [0x15, 0x00, 0x16])
            .expect("the last chunk's codec and count");
        assert_eq!(bad[place + 3], 8, "num_values of 4, zigzag");
        bad[place + 3] = 10;
        assert!(Parquet::read(bad).is_none());
    }

    /// Days from 1 January 1970 to a date, by counting.
    fn days_to(year: i64, month: usize, day: i64) -> i64 {
        let leap = |y: i64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
        let months = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let mut days = (1970..year)
            .map(|y| if leap(y) { 366 } else { 365 })
            .sum::<i64>();
        days += months[..month - 1].iter().sum::<i64>();
        if month > 2 && leap(year) {
            days += 1;
        }
        days + day - 1
    }

    #[test]
    fn the_journeys_start_at_seven_in_the_netherlands() {
        assert_eq!(days_to(1970, 1, 1), 0);
        assert_eq!(days_to(2000, 3, 1), 11_017);
        // 06:00 UTC on 8 December 2026 is 07:00 in winter time.
        assert_eq!(SIX, (days_to(2026, 12, 8) * 86_400 + 6 * 3_600) * 1_000_000);
    }

    // The map of the file.

    #[test]
    fn the_map_names_every_part() {
        let mut map = FileMap::new(&fig("pq-file"));
        assert_eq!(map.size(), (400, 334));
        let said = told(&map);
        for part in [
            "trips.parquet is 1 496 bytes",
            "2 row groups of 5 column chunks each",
            "a footer of 773 bytes",
        ] {
            assert!(said.contains(part), "{said}");
        }
        let drawn = picture(&map);
        for part in [
            "SELECT",
            "PAR1",
            "trip_id",
            "started_at",
            "station",
            "fare_cents",
            "note",
            "row group 0: 12 rows, bytes 4 to 489",
            "row group 1: 4 rows, bytes 490 to 714",
            "footer: FileMetaData, bytes 715 to 1487",
            "length of the footer, 4 bytes",
            "The query is empty",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches(">dict<").count(), 3);
        assert_eq!(drawn.matches(">data<").count(), 10);
        // 13 pages, the head, the footer, the tail and 5 columns to press.
        assert_eq!(drawn.matches("data-hit=").count(), 21);
        fits(&map);

        map.act(&hit("part:tail"));
        let drawn = picture(&map);
        assert!(drawn.contains("Bytes 1488 to 1491: the footer's length, 05 03 00 00 = 773,"));
        assert!(drawn.contains("So the footer starts at 1496 − 8 − 773 = 715."));
        assert!(map.reached("selected=tail") && !map.reached("selected=footer"));
        fits(&map);

        map.act(&hit("part:footer"));
        assert!(picture(&map).contains("Bytes 715 to 1487: FileMetaData, 773 bytes of Thrift."));
        assert!(picture(&map).contains("the 10 column chunks"));
        fits(&map);

        map.act(&hit("part:head"));
        assert_eq!(told(&map), "Selected: bytes 0 to 3, the magic number PAR1.");

        // The dictionary page of station in the first row group.
        map.act(&hit("part:g0c2p0"));
        let drawn = picture(&map);
        for line in [
            "station, row group 0: chunk of 120 bytes at 234, 12 values",
            "dictionary page at 234: header 15 + 82 bytes, 4 values, PLAIN",
            "min Amsterdam Zuid · max Utrecht Centraal · 0 nulls",
        ] {
            assert!(drawn.contains(line), "{line}");
        }
        map.act(&hit("part:g0c2p1"));
        assert!(
            picture(&map)
                .contains("data page at 331: header 17 + 6 bytes, 12 values, RLE_DICTIONARY")
        );
        // The chunk of nulls: one small page and no minimum.
        map.act(&hit("part:g1c4p0"));
        let drawn = picture(&map);
        assert!(drawn.contains("note, row group 1: chunk of 23 bytes at 692, 4 values"));
        assert!(drawn.contains("data page at 692: header 17 + 6 bytes, 4 values, PLAIN"));
        assert!(drawn.contains("no min or max · 4 nulls"));
        // A part that is not there changes nothing.
        map.act(&hit("part:g1c4p1"));
        map.act(&hit("part:g9c9p9"));
        map.act(&hit("part:nothing"));
        assert!(map.reached("selected=g1c4p0"));
        // Every page can be pressed, and its words fit.
        let file = Parquet::trips();
        for (g, group) in file.groups.iter().enumerate() {
            for chunk in &group.chunks {
                for p in 0..chunk.pages.len() {
                    let id = format!("g{g}c{}p{p}", chunk.column);
                    map.act(&hit(&format!("part:{id}")));
                    assert!(map.reached(&format!("selected={id}")), "{id}");
                    assert_eq!(map.detail().len(), 3);
                    fits(&map);
                }
            }
        }
        // A part can be chosen from the start.
        let map = FileMap::new(&fig("pq-file").set("part", "footer"));
        assert!(map.reached("selected=footer"));
    }

    #[test]
    fn the_map_counts_what_a_query_fetches() {
        let lesson = parquet();
        let mut map = FileMap::new(&fig("pq-file").set("columns", "station,fare_cents"));
        assert!(map.reached("query=station,fare_cents&count=2&ranges=2&requests=4"));
        assert_eq!(map.ranges(), [(234, 419), (588, 692)]);
        assert_eq!(map.fetched(), 8 + 773 + 120 + 65 + 71 + 33);
        assert_eq!(asked(&lesson, "fetched"), map.fetched() as f64);
        assert!(map.reached("bytes=1070"));
        let said = told(&map);
        for part in [
            "SELECT station, fare_cents reads the last 8 bytes, the footer of 773 bytes",
            "4 column chunks in 2 ranges (bytes 234 to 418 and bytes 588 to 691)",
            "4 requests and 1 070 of 1 496 bytes.",
        ] {
            assert!(said.contains(part), "{said}");
        }
        assert!(
            picture(&map).contains("tail + footer + 2 ranges = 4 requests · 1 070 of 1 496 bytes")
        );
        fits(&map);
        // 72% of the file, more than half of it footer.
        assert_eq!((1070.0_f64 / 1496.0 * 100.0).round(), 72.0);
        assert!(map.file.footer_len * 2 > map.file.bytes.len());
        // Two fifths of a GiB, in MiB.
        assert_eq!((1024.0_f64 * 2.0 / 5.0).round(), 410.0);

        // Every chunk by itself.
        map.act(&press("join"));
        assert!(map.reached("ranges=4&requests=6&join=0&bytes=1070"));
        assert!(told(&map).contains("in 4 ranges"));
        map.act(&press("join"));
        assert!(map.reached("ranges=2&join=1"));

        // One column: a range a row group.
        map.act(&hit("col:2"));
        assert!(map.reached("query=fare_cents&ranges=2&requests=4"));
        assert_eq!(map.fetched(), 8 + 773 + 65 + 33);
        // All of them: the row groups touch, so it is one range.
        for column in [0, 1, 2, 4] {
            map.act(&hit(&format!("col:{column}")));
        }
        assert!(map.reached("count=5&ranges=1&requests=3"));
        assert_eq!(map.ranges(), [(4, 715)]);
        assert_eq!(map.fetched(), 1496 - 4);
        fits(&map);
        // Nothing asked, nothing read.
        map.act(&press("clear"));
        assert!(!map.any() && map.requests() == 0 && map.fetched() == 0);
        assert!(!map.reached("ranges=0") && map.reached("count=0"));
        assert!(!told(&map).contains("SELECT"));
        map.act(&hit("col:9"));
        assert!(!map.any());

        // Which pairs of columns come in how many ranges.
        for a in 0..5 {
            for b in a + 1..5 {
                let mut map = FileMap::new(&fig("pq-file"));
                map.act(&hit(&format!("col:{a}")));
                map.act(&hit(&format!("col:{b}")));
                let want = if b == a + 1 {
                    2
                } else if (a, b) == (0, 4) {
                    3
                } else {
                    4
                };
                assert_eq!(map.ranges().len(), want, "{a} and {b}");
            }
        }
    }

    #[test]
    fn the_goals_of_the_map_are_reached() {
        let lesson = parquet();
        let (mut map, wanted) = goal(&lesson, "first");
        assert!(!map.reached(&wanted));
        map.act(&hit("part:head"));
        assert!(!map.reached(&wanted));
        map.act(&hit("part:tail"));
        assert!(map.reached(&wanted));

        let (mut map, wanted) = goal(&lesson, "three");
        assert!(!map.reached(&wanted));
        map.act(&hit("col:2"));
        map.act(&hit("col:3"));
        assert!(!map.reached(&wanted));
        map.act(&press("clear"));
        map.act(&hit("col:0"));
        map.act(&hit("col:4"));
        assert!(map.reached(&wanted));
        // The ranges and the requests its explanation gives.
        let said = told(map.as_ref());
        assert!(
            said.contains("(bytes 4 to 118, bytes 419 to 538 and bytes 692 to 714): 5 requests"),
            "{said}"
        );
        let explain = &question(&lesson, "three").explain;
        for part in [
            "bytes 4 to 118, bytes 419 to 538 and bytes 692 to 714",
            "ends at byte 489",
            "starts at byte 490",
            "5 requests",
        ] {
            assert!(explain.contains(part), "{part}");
        }
        // With every chunk by itself the pair needs four.
        map.act(&press("join"));
        assert!(!map.reached(&wanted));
    }

    // The footer.

    #[test]
    fn the_footer_is_read_one_field_at_a_time() {
        let file = Parquet::trips();
        assert_eq!(file.events.len(), 275);
        // Every byte of the footer belongs to one event.
        let mut at = file.footer_at;
        for event in &file.events {
            assert_eq!(event.start, at, "{}", event.path);
            assert!(event.end != UNSET);
            at += event.len;
        }
        assert_eq!(at, file.footer_at + file.footer_len);
        assert_eq!(
            file.events.last().map(|e| &e.what),
            Some(&What::Stop {
                ends: "FileMetaData"
            })
        );
        // No field of the file is unknown to the tables of names.
        assert!(file.events.iter().all(|e| !e.path.contains('?')));
        // The timestamp closes five structs in a row.
        let stops: Vec<&str> = file
            .events
            .iter()
            .filter(|e| (766..=770).contains(&e.start))
            .map(|e| match &e.what {
                What::Stop { ends } => *ends,
                _ => "not a stop",
            })
            .collect();
        assert_eq!(
            stops,
            [
                "MicroSeconds",
                "TimeUnit",
                "TimestampType",
                "LogicalType",
                "SchemaElement"
            ]
        );

        let mut footer = Footer::new(&fig("pq-thrift"));
        assert_eq!(footer.size(), (400, 264));
        let said = told(&footer);
        assert_eq!(
            said,
            "Byte 715 of the file, 0 into the footer: the header 0x15 is delta 1 and type 5 (i32): field 1 of FileMetaData, version, whose bytes 02 are the varint 2, zigzag for 1."
        );
        let drawn = picture(&footer);
        for part in [
            "delta 1",
            "type 5",
            "field id: 0 + 1 = 1",
            ">version<",
            "of FileMetaData · type 5, i32",
            "02 → varint 2 → zigzag → 1",
            "version = 1",
            "byte 715: version = 1",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        // The first row of bytes, as xxd gives it.
        for byte in ["15", "02", "19", "6C", "48", "05", "74", "0A"] {
            assert!(drawn.contains(&format!(">{byte}<")), "{byte}");
        }
        let controls = footer.controls();
        assert!(matches!(
            &controls[0],
            Control::Button { enabled: true, .. }
        ));
        assert!(matches!(
            &controls[2],
            Control::Button { enabled: false, .. }
        ));
        assert!(matches!(
            &controls[3],
            Control::Button { enabled: false, .. }
        ));

        // The list of the schema, and the root inside it.
        footer.act(&press("next"));
        let drawn = picture(&footer);
        assert!(drawn.contains("6C → 6 elements of type 12 (struct)"));
        assert!(drawn.contains("schema: structs, each ended by its own 00"));
        assert!(matches!(
            &footer.controls()[1],
            Control::Button { label, enabled: true, .. } if label == "Skip what it opens"
        ));
        footer.act(&press("next"));
        let drawn = picture(&footer);
        assert!(drawn.contains("field id: 0 + 4 = 4"));
        assert!(drawn.contains("05 → a length of 5, then 5 bytes"));
        assert!(drawn.contains("name = \"trips\""));
        assert!(drawn.contains("path: schema[0].name"));
        assert!(matches!(
            &footer.controls()[1],
            Control::Button { label, enabled: true, .. } if label == "To the end of this struct"
        ));
        footer.act(&press("skip"));
        assert!(told(&footer).contains("0x00, the stop byte that ends the SchemaElement"));
        assert!(picture(&footer).contains("the stop byte"));
        assert!(matches!(
            &footer.controls()[1],
            Control::Button { enabled: false, .. }
        ));
        footer.act(&press("back"));
        assert!(picture(&footer).contains("num_children = 5"));
        footer.act(&press("reset"));
        assert!(footer.reached("byte=715"));

        // A bool is in its header.
        while !footer.reached("path=FileMetaData.schema[2].logicalType.TIMESTAMP.isAdjustedToUTC") {
            footer.act(&press("next"));
        }
        assert!(picture(&footer).contains("No byte follows: for a bool, the type is the value."));
        assert!(told(&footer).contains("a bool that is true, held in the header itself"));
        // An element of a list has no header.
        while !footer.reached("path=FileMetaData.row_groups[0].columns[2].meta_data.encodings[1]") {
            footer.act(&press("next"));
        }
        let drawn = picture(&footer);
        assert!(drawn.contains("Element 2 of 2 of the list."));
        assert!(drawn.contains("[1] = 8, which is RLE_DICTIONARY"));
        assert!(
            told(&footer).contains("element 2 of 2 of a list, with no header: 8 (RLE_DICTIONARY)")
        );

        // To the end, one press at a time; every drawing fits.
        let mut footer = Footer::new(&fig("pq-thrift"));
        let mut presses = 0;
        loop {
            fits(&footer);
            assert!(told(&footer).ends_with('.'));
            let Control::Button { enabled, .. } = &footer.controls()[0] else {
                panic!("a button");
            };
            if !enabled {
                break;
            }
            footer.act(&press("next"));
            presses += 1;
        }
        assert_eq!(presses, 274);
        assert!(told(&footer).contains("the stop byte that ends the FileMetaData"));
        footer.act(&press("next"));
        footer.act(&press("skip"));
        assert!(footer.reached("byte=1487"));
    }

    #[test]
    fn the_footer_says_what_the_questions_ask() {
        let lesson = parquet();
        let file = Parquet::trips();
        // The header and the varint of the two questions are in the file.
        let event = file
            .events
            .iter()
            .find(|e| e.path == "FileMetaData.row_groups[0].columns[1].meta_data.data_page_offset")
            .expect("the field");
        assert_eq!(
            file.bytes[event.start..event.start + event.len],
            [0x26, 0xEE, 0x01]
        );
        let What::Field {
            before,
            id,
            kind,
            value: Shown::Int { raw, value, .. },
            ..
        } = &event.what
        else {
            panic!("an integer field");
        };
        assert_eq!((*before, *kind, *raw), (7, 6, 238));
        assert_eq!(asked(&lesson, "header"), f64::from(*id));
        assert_eq!(asked(&lesson, "varint"), *value as f64);
        assert_eq!(*value as usize, file.groups[0].chunks[1].start);

        // The goal: three presses, one of them a skip.
        let (mut footer, wanted) = goal(&lesson, "rows");
        assert!(!footer.reached(&wanted));
        footer.act(&press("next"));
        footer.act(&press("skip"));
        assert!(told(footer.as_ref()).contains("stop byte that ends the SchemaElement"));
        assert!(!footer.reached(&wanted));
        footer.act(&press("next"));
        assert!(footer.reached(&wanted));
        let said = told(footer.as_ref());
        assert!(
            said.starts_with("Byte 825 of the file, 110 into the footer: the header 0x16 is delta 1 and type 6 (i64): field 3 of FileMetaData, num_rows, whose bytes 20 are the varint 32, zigzag for 16"),
            "{said}"
        );
        // The schema's list before it: 108 bytes.
        let schema = file
            .events
            .iter()
            .find(|e| e.path == "FileMetaData.schema")
            .expect("the list");
        assert_eq!(825 - schema.start, 108);
        let explain = &question(&lesson, "rows").explain;
        assert!(explain.contains("at byte 825") && explain.contains("108 bytes"));
        // A row group's own count is another field, and no goal.
        let mut footer = Footer::new(&fig("pq-thrift"));
        while !footer.reached("path=FileMetaData.row_groups[0].num_rows") {
            footer.act(&press("next"));
        }
        assert!(!footer.reached(&wanted));
        assert!(picture(&footer).contains("num_rows = 12"));

        // Starting further in.
        let footer = Footer::new(&fig("pq-thrift").set("from", "FileMetaData.row_groups"));
        assert!(footer.reached("path=FileMetaData.row_groups&byte=827"));
        assert!(picture(&footer).contains("2C → 2 elements of type 12 (struct)"));
        let footer = Footer::new(&fig("pq-thrift").set("from", "nowhere"));
        assert!(footer.reached("byte=715"));
    }

    // The page.

    #[test]
    fn a_page_is_decoded_in_steps() {
        let mut page = PageView::new(&fig("pq-page"));
        assert_eq!(page.size(), (400, 322));
        let steps = page.steps();
        let titles: Vec<&str> = steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "The page header: 17 bytes of Thrift",
                "Four bytes: the length of the definition levels",
                "A run of equal levels",
                "A bit-packed run of levels",
                "One byte: the bit width of the indices",
                "A bit-packed run of indices",
                "Through the dictionary",
                "The rows",
            ]
        );
        // The steps read the page's 28 bytes once each, in order.
        let spans: Vec<(usize, usize)> = steps.iter().map(|s| s.span).collect();
        assert_eq!(
            spans,
            [
                (0, 17),
                (17, 4),
                (21, 2),
                (23, 2),
                (25, 1),
                (26, 2),
                (0, 0),
                (0, 0)
            ]
        );
        let known: Vec<(usize, usize, bool, bool)> = steps
            .iter()
            .map(|s| (s.levels, s.indices, s.values, s.rows))
            .collect();
        assert_eq!(
            known,
            [
                (0, 0, false, false),
                (0, 0, false, false),
                (8, 0, false, false),
                (12, 0, false, false),
                (12, 0, false, false),
                (12, 3, false, false),
                (12, 3, true, false),
                (12, 3, true, true),
            ]
        );
        assert_eq!(
            told(&page),
            "The data page of note in row group 0 is 28 bytes at byte 462 of the file, a header of 17 bytes and a body of 11 bytes; no step is taken yet."
        );
        let drawn = picture(&page);
        assert!(drawn.contains("note, group 0: the data page, 28 bytes at byte 462 of the file"));
        assert!(drawn.contains("0 gate stuck · 1 group ticket"));
        assert!(drawn.contains("row 11: level ? → ?"));
        assert_eq!(drawn.matches("data-hit=\"row:").count(), 12);
        fits(&page);

        let mut lines = Vec::new();
        for _ in 0..steps.len() {
            page.act(&press("step"));
            fits(&page);
            assert!(told(&page).ends_with('.'));
            lines.push(picture(&page));
        }
        for (step, part) in [
            (
                0,
                "type DATA_PAGE · num_values 12 · encoding RLE_DICTIONARY",
            ),
            (0, "both sizes are 11"),
            (
                1,
                "04 00 00 00 is 4, little-endian: the next 4 bytes are levels.",
            ),
            (2, "10 = 00010000: low bit 0, so a run; 16 >> 1 = 8 times"),
            (2, "the value in the next byte, 00: 8 levels of 0"),
            (2, "row 7: level 0 → ?"),
            (2, "row 8: level ? → ?"),
            (
                3,
                "03 = 00000011: low bit 1, so bit-packed; 3 >> 1 = 1 group of 8",
            ),
            (3, "0D = 00001101, read from the right: 1, 0, 1, 1"),
            (3, "8 values fit, 4 levels were left: the rest is padding."),
            (3, "row 9: level 0 → ?"),
            (
                4,
                "01: every index takes 1 bit. The dictionary has 2 entries.",
            ),
            (5, "02 = 00000010, read from the right: 0, 1, 0"),
            (5, "8 values fit, 3 indices were left: the rest is padding."),
            (5, "indices read: 0, 1, 0"),
            (6, "0 → gate stuck, 1 → group ticket, 0 → gate stuck"),
            (7, "row 8: level 1 → gate stuck"),
            (7, "row 9: level 0 → null"),
            (7, "row 10: level 1 → group ticket"),
            (7, "row 0: level 0 → null"),
        ] {
            assert!(lines[step].contains(part), "step {step}: {part}");
        }
        assert!(page.reached("done=1&stage=8&page=note0"));
        assert_eq!(
            told(&page),
            "The data page of note in row group 0 is 28 bytes at byte 462 of the file, a header of 17 bytes and a body of 11 bytes; step 8 of 8, the rows: all 12 rows are back, 9 of them null."
        );
        page.act(&press("step"));
        assert!(page.reached("stage=8"));
        page.act(&press("back"));
        assert!(told(&page).contains(
            "step 7 of 8, through the dictionary: 12 of 12 levels and 3 values are read so far."
        ));
        page.act(&press("back"));
        assert!(told(&page).contains("step 6 of 8, a bit-packed run of indices: 12 of 12 levels and 3 indices are read so far."));
        page.act(&press("reset"));
        assert!(page.reached("stage=0"));

        // The page of nulls: levels, and then nothing.
        page.act(&choose("page", 1));
        assert!(page.reached("page=note1&stage=0"));
        let titles: Vec<String> = page.steps().iter().map(|s| s.title.clone()).collect();
        assert_eq!(
            titles,
            [
                "The page header: 17 bytes of Thrift",
                "Four bytes: the length of the definition levels",
                "A bit-packed run of levels",
                "The values, PLAIN",
                "The rows",
            ]
        );
        assert!(picture(&page).contains("This chunk has no dictionary page"));
        for _ in 0..4 {
            page.act(&press("step"));
            fits(&page);
        }
        let drawn = picture(&page);
        assert!(drawn.contains("No byte is left: the page stores no value at all."));
        assert!(drawn.contains("4 nulls cost the 6 bytes of levels and nothing else."));
        page.act(&press("step"));
        assert!(picture(&page).contains("row 3: level 0 → null"));
        assert!(told(&page).contains("all 4 rows are back, 4 of them null."));

        // A required column: no levels at all.
        page.act(&choose("page", 2));
        let titles: Vec<String> = page.steps().iter().map(|s| s.title.clone()).collect();
        assert_eq!(
            titles,
            [
                "The page header: 17 bytes of Thrift",
                "One byte: the bit width of the indices",
                "A bit-packed run of indices",
                "Through the dictionary",
                "The rows",
            ]
        );
        let drawn = picture(&page);
        assert!(drawn.contains("0 Utrecht Centraal · 1 Amsterdam Zuid"));
        assert!(drawn.contains("2 Eindhoven Centraal · 3 Rotterdam Centraal"));
        assert!(drawn.contains("row 6: ?"));
        for _ in 0..3 {
            page.act(&press("step"));
            fits(&page);
        }
        let drawn = picture(&page);
        assert!(drawn.contains("05 = 00000101: low bit 1, so bit-packed; 5 >> 1 = 2 groups of 8"));
        assert!(drawn.contains("84 34 49 00 → 0, 1, 0, 2, 0, 1, 3, 0, 1, 2, 0, 1"));
        assert!(drawn.contains("16 values fit, 12 indices were left: the rest is padding."));
        assert!(told(&page).contains("12 indices are read so far."));
        page.act(&press("step"));
        page.act(&press("step"));
        fits(&page);
        let drawn = picture(&page);
        assert!(drawn.contains("row 6: Rotterdam Centraal"));
        assert!(drawn.contains("row 11: Amsterdam Zuid"));
        assert!(told(&page).contains("all 12 rows are back, 0 of them null."));
        // A page that is not there is the first one.
        let page = PageView::new(&fig("pq-page").set("page", "nothing").set("stage", 99));
        assert!(page.reached("page=note0&done=1"));
    }

    #[test]
    fn the_goal_of_the_page_is_reached_by_marking_rows() {
        let lesson = parquet();
        let (mut page, wanted) = goal(&lesson, "marked");
        assert!(!page.reached(&wanted));
        // It starts after the length, with no level shown.
        let drawn = picture(page.as_ref());
        assert!(drawn.contains("2. Four bytes: the length of the definition levels"));
        assert!(drawn.contains("row 8: level ? → ?"));
        for byte in ["10", "00", "03", "0D"] {
            assert!(drawn.contains(&format!(">{byte}<")), "{byte}");
        }
        page.act(&hit("row:8"));
        page.act(&hit("row:9"));
        page.act(&hit("row:10"));
        page.act(&hit("row:11"));
        assert!(!page.reached(&wanted));
        assert!(told(page.as_ref()).ends_with("You say that rows 8, 9, 10 and 11 hold a value."));
        page.act(&hit("row:9"));
        assert!(page.reached(&wanted));
        assert!(told(page.as_ref()).ends_with("You say that rows 8, 10 and 11 hold a value."));
        assert!(picture(page.as_ref()).contains("row 8: level ? → ?, marked as holding a value"));
        // Stepping on keeps the marks; another page forgets them.
        page.act(&press("step"));
        assert!(page.reached(&wanted));
        page.act(&hit("row:99"));
        page.act(&choose("page", 2));
        assert!(!page.reached("marked=8,10,11") && !page.reached(&wanted));
        page.act(&hit("row:3"));
        assert!(told(page.as_ref()).ends_with("You say that row 3 holds a value."));
    }

    // The lesson.

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = parquet();
        let file = Parquet::trips();
        assert_eq!(lesson.id, "formats.parquet");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let mut figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(figures, ["pq-file", "pq-thrift", "pq-file", "pq-page"]);
        figures.sort_unstable();
        figures.dedup();
        assert_eq!(figures.len(), 3);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 4));
        // Never more than two text steps in a row, and it ends on text.
        let mut run = 0;
        for step in &lesson.steps {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2);
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        for q in lesson.questions() {
            assert!(q.id.starts_with("formats.parquet."));
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("pq-"));
            }
        }

        // The footer's place, from the size and the length.
        assert_eq!(
            asked(&lesson, "footerat"),
            (file.bytes.len() - 8 - file.footer_len) as f64
        );
        assert_eq!(0x0305, file.footer_len);
        // A header byte: the high half is the delta.
        assert_eq!(asked(&lesson, "header"), f64::from(7 + (0x26 >> 4)));
        assert_eq!(0x26 & 0x0f, 6);
        // A varint of two bytes, and the zigzag undone.
        let varint = (0xEE & 0x7f) + (0x01 << 7);
        assert_eq!((0xEE & 0x7f, varint), (110, 238));
        assert_eq!(asked(&lesson, "varint"), f64::from(varint / 2));

        // The physical types among the options.
        let Answer::Multi { options, correct } = &question(&lesson, "physical").answer else {
            panic!("physical is a multi");
        };
        for (i, option) in options.iter().enumerate() {
            let name = option.trim_matches('`');
            assert_eq!(
                correct.contains(&i),
                TYPES.iter().any(|(_, t)| *t == name),
                "{name}"
            );
        }
        assert_eq!(TYPES.len(), 8);
        // The order of a read has six steps, the tail first.
        let Answer::Order { items, .. } = &question(&lesson, "steps").answer else {
            panic!("steps is an order");
        };
        assert_eq!(items.len(), 6);
        assert!(items[0].contains("last 8 bytes") && items[5].contains("page"));
    }

    #[test]
    fn the_text_shows_the_bytes_of_the_file() {
        let lesson = parquet();
        let file = Parquet::trips();
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                }
            }
            all.push('\n');
        }
        // What `wc -c`, `xxd` and the Python lines print.
        let size = file.bytes.len();
        assert!(all.contains(&format!("```\n{size}\n")));
        for line in xxd(&file.bytes, size - 8, 8) {
            let line = line.replacen(&format!("{:08x}", size - 8), "00000000", 1);
            assert!(all.contains(&line), "{line}");
        }
        assert!(all.contains("xxd -s 715 -l 32 trips.parquet"));
        for line in xxd(&file.bytes, file.footer_at, 32) {
            assert!(all.contains(&line), "{line}");
        }
        assert!(all.contains(&format!("`{} b'PAR1' {}`", file.footer_len, file.footer_at)));
        let first: Vec<String> = file.bytes[file.footer_at..file.footer_at + 14]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(all.contains(&format!("```\n{}\n```", first.join(" "))));
        // The numbers the prose quotes.
        for part in [
            "16 journeys in 2 row groups, of 12 rows and of 4",
            "`05 03 00 00` is 0x00000305 = 773",
            "bytes 715 to 1487",
            "on the 773 bytes of the footer",
            "five stop bytes in a row",
            "120 and 65 bytes in the first, 71 and 33 in the second",
            "are 96 bytes of body behind a header of 19 bytes",
            "28 bytes for 12 rows, 9 of them null",
            "`10 00 03 0D`",
            "After the levels come `01 03 02`",
        ] {
            assert!(all.contains(part), "{part}");
        }
        // The writers' defaults, as their documentation gives them.
        assert_eq!(128 * 1024 * 1024, 134_217_728);
        assert_eq!(1024 * 1024, 1_048_576);
        assert!(all.contains("134 217 728") && all.contains("1 048 576 rows"));
        assert!(all.contains("`ROW_GROUP_SIZE` is 122 880"));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = parquet();
        let mut all = vec![lesson.summary.clone()];
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push(body.clone()),
                Step::Figure { caption, .. } => all.push(caption.clone()),
                Step::Question(q) => {
                    all.push(q.prompt.clone());
                    all.push(q.explain.clone());
                    all.push(q.hint.clone());
                }
            }
        }
        for text in &all {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                "a combining mark in: {text}"
            );
            assert_eq!(text.matches("```").count() % 2, 0, "{text}");
        }
        for spec in [
            fig("pq-file"),
            fig("pq-file").set("columns", "station,fare_cents"),
            fig("pq-thrift"),
            fig("pq-page"),
            fig("pq-page").set("stage", 2),
        ] {
            let f = figure(&spec).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{}", spec.id);
            assert!(f.controls().len() <= 4, "{}", spec.id);
            let said = told(f.as_ref());
            assert!(said.ends_with('.') && !said.contains('—'), "{said}");
            let drawn = f.draw();
            assert!(!drawn.contains('—') && !drawn.contains('`'));
            fits(f.as_ref());
        }
        assert!(figure(&fig("pq-nothing")).is_none());
    }
}
