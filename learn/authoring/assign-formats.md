# Assignments: "File formats and memory layout" (course id `formats`)

Eight lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
number, byte and line of code yourself against the specification
(Parquet: https://parquet.apache.org/docs/file-format/ and
https://github.com/apache/parquet-format ; Arrow:
https://arrow.apache.org/docs/format/Columnar.html ; Snappy:
https://github.com/google/snappy/blob/main/format_description.txt ;
Thrift compact protocol:
https://github.com/apache/thrift/blob/master/doc/specs/thrift-compact-protocol.md).
Where an outline and a specification disagree, the specification wins;
say so in your report.

This is the first course of the stage "Data systems". He uses Parquet
every day and has never looked inside a file. After this course he can
say what a query reads, byte by byte, and he has written a Parquet
reader. Bytes shown in a lesson are real: produced by a small program
you ran, or by the figure's own encoder, never typed from memory.

Files are `crates/learn-content/src/formats/<file>.rs`; lesson ids are
`formats.<name>` (`Lesson::new("formats", "<name>", ...)`).

The running example, shared by the lessons so that the course reads as
one: a table `trips` of public-transport check-ins, one row a journey:
`trip_id` (int64, rising), `started_at` (timestamp, nearly sorted),
`station` (string, a few hundred distinct values such as "Utrecht
Centraal", "Amsterdam Zuid", "Eindhoven Centraal"), `line` (string,
tens of values), `fare_cents` (int32, small), `distance_km` (double),
`card_type` (string, 4 values), `note` (optional string, mostly null).
Use it where it fits; use another where it does not.

## 1. rows.rs · `formats.rows` · prefix `col-` · "Rows against columns"

Cover: one table, two ways to lay it out: row by row (CSV, JSON lines,
Avro, a database's heap page) and column by column; what a scan of 2
columns out of 30 reads in each (rows × all widths against rows × the
used widths) and what that is in seconds at a stated storage rate; why
the same values side by side also compress and vectorise (the tie to
the lesson on cache-friendly data: struct of arrays, now on disk); what
rows are better at: read one whole record, insert one, update one field
(one place against one place per column): transactions against
analytics, and why a warehouse and an operational database choose
differently; text formats: what parsing costs (a CSV number must be
found, split and converted; state typical rates as "about" with a
source), no types, no schema, and that a gzip'd CSV cannot be split;
the middle way every analytic file takes: cut the table into row groups
and store each group column by column (PAX), so that a file can be
written in a stream and read in parallel; what cannot be had: a file
that is fast to append one row to and fast to scan one column of;
late materialisation in one paragraph (filter on one column, fetch the
others for the survivors only); in his tools: a pandas frame is
columns, a list of dicts is rows, `df.to_dict("records")` turns one
into the other and what that costs.
Figures, for example: `col-scan` (a small table in both layouts, as
bytes on a line; he picks the columns a query uses and a filter, and
the bytes each layout must read light up and are counted; goals: a
query for which the column file reads an eighth of the row file; a
query for which both read the same); `col-cost` (sliders for rows,
columns, columns used, bytes a value and the storage rate; the time of
the scan in each layout, computed; goals from his kind of numbers);
`col-write` (the same two layouts under insert a row, update a field,
read row n, scan a column: the places touched, counted; goal: find the
operation that rows win by the largest factor); `col-groups` (a file of
row groups with column chunks inside: he sets rows per group and picks
columns and a row range; what is read, and how many tasks can read in
parallel).
Calculations: bytes and seconds for a scan in each layout; the factor
between them; places touched by an insert; how many row groups a file
of a given size has; the memory a reader needs for one group.
Next: encodings, saying the same values in fewer bits.

## 2. encodings.rs · `formats.encodings` · prefix `enc-` · "Encodings: the same values in fewer bits"

Cover: an encoding uses what is known about a column (its type, its few
distinct values, its order); a compressor (next lesson) knows nothing
and looks for repeats in bytes; PLAIN as Parquet writes it (fixed-width
little-endian; a byte array as a 4-byte length and the bytes);
dictionary encoding: the distinct values once, then an index per value
in ⌈log₂ d⌉ bits; when it stops paying (many distinct values: the
writer falls back to plain when the dictionary page passes a limit;
give parquet-java's default and name the setting); run-length encoding:
(value, count) pairs and why order decides everything (sort `card_type`
and a million values are four runs); bit-packing: n values of w bits in
⌈nw/8⌉ bytes, least significant bit first; Parquet's hybrid of the two
exactly as the specification gives it (a header varint whose low bit
says which: `count << 1` then the value in ⌈w/8⌉ bytes for a run,
`(groups << 1) | 1` then groups of 8 packed values); variable-length
integers (ULEB128: 7 bits a byte, high bit says "more") and zigzag for
signed ones, with real bytes (300 is `AC 02`); delta encoding for
values that rise (ids, timestamps): store differences, then pack them
in few bits (DELTA_BINARY_PACKED: blocks and miniblocks, a minimum
delta per block, a bit width per miniblock; teach the idea and one
worked block, not every field); delta of strings in one paragraph
(lengths packed, shared prefixes); BYTE_STREAM_SPLIT for floats in one
paragraph; working on encoded data: a filter `station = 'Utrecht
Centraal'` is one lookup in the dictionary and then a comparison of
small integers, and a value that is not in the dictionary rules the
whole chunk out; which encoding for which column of `trips`.
Figures, for example: `enc-dict` (a column of station names: the
dictionary, the indices and their bit width, the sizes of plain and
dictionary computed; controls for the number of distinct values and of
rows; goal: the number of distinct values at which one more costs a bit
on every row); `enc-hybrid` (a short column of small integers that he
can sort or shuffle: the hybrid encoder runs on it and shows its runs
and its exact bytes in hex; goals: bring the column under a given
number of bytes; make the encoder choose bit-packing); `enc-varint` (a
number and its ULEB128 and zigzag bytes, bit by bit, both directions;
goal: a value that takes exactly 3 bytes); `enc-delta` (a column of
timestamps with a jitter he sets: plain, delta and the packed bit width
of each miniblock; goal: under 2 bits a value).
Calculations: bit width for d distinct values; size of a dictionary-
encoded column; runs in a sorted column; bytes of a varint; zigzag of a
negative number; bytes of a bit-packed run; bits a value after delta.
Next: compression, what it costs and what it saves.

## 3. compression.rs · `formats.compression` · prefix `zip-` · "Compression: what it costs and what it saves"

Cover: two ideas under every codec: replace a repeat with a pointer
back (LZ77: literals and copies of (offset, length), a window, a copy
that overlaps itself) and give frequent symbols short codes (entropy
coding: Huffman in gzip, FSE and Huffman in Zstandard); Snappy and LZ4
do only the first, which is why they are fast and weaker; the Snappy
block format exactly, since he writes its decoder in the build: a
varint of the uncompressed length, then elements whose tag's low two
bits say literal, copy with a 1-byte offset, a 2-byte or a 4-byte one,
with the length and offset arithmetic of each from the format
description; entropy as the floor for a coder that looks at one symbol
at a time: H = −Σ p log₂ p bits a symbol, worked for a 4-value column;
ratio against speed: a table of codecs with compression speed,
decompression speed and ratio, quoted from the Zstandard project's own
benchmark (name the corpus, the machine and the version; these are
theirs, not ours) and the reading of it: decompression of the LZ family
is far faster than compression, a higher level costs the writer and not
the reader; when compression makes a scan FASTER: the scan runs at
min(decompression rate, storage rate × ratio), so on object storage at
about 100 MB/s a stronger codec wins and on a local NVMe drive at
several GB/s the codec is the limit; why a format compresses page by
page and after encoding (dictionary indices and deltas compress again;
a page is the unit that can be skipped and decoded alone); what a
codec does to splitting: a gzip'd CSV is one stream, so one task; a
Parquet file is split at row groups whatever the codec; the codecs
Parquet allows and what the writers he uses choose by default (Spark,
pyarrow, DuckDB: from their documentation, with versions); cost in CPU
seconds for a terabyte at a stated rate.
You can run `gzip` and `zstd` here: measured RATIOS on data you
generate are deterministic and may be shown; measured speeds may not.
Figures, for example: `zip-lz` (a short text and an LZ77 encoder he
steps: the window, the match found, the tokens out, the bytes saved;
he may type or pick the text; goals: a text of 24 bytes that leaves in
3 tokens; a copy that overlaps itself); `zip-snappy` (a real Snappy
block, made by your own encoder in the tests, decoded element by
element: the tag's bits, the length, the offset, the output growing;
goal: step to the element that copies from the output itself);
`zip-entropy` (the shares of 4 symbols as sliders: the entropy, a
Huffman code built for them, and the size of a million symbols under
plain, fixed-width and Huffman; goal: a distribution under 1 bit a
symbol, and why Huffman cannot follow there); `zip-scan` (storage rate
as a slider and a codec to pick, each with its ratio and decompression
rate from the quoted table: the rate of the scan and which side limits
it; goals: the storage rate at which no codec and a fast codec tie).
Calculations: entropy of a distribution; the size after dictionary
then entropy coding; the scan rate from the min formula; the crossover
storage rate; CPU-hours to compress a terabyte.
Next: Parquet from the footer up.

## 4. parquet.rs · `formats.parquet` · prefix `pq-` · "Parquet from the footer up"

Cover: a Parquet file is read from its end: the last 4 bytes are
`PAR1`, the 4 before them the length of the footer, little-endian; the
footer is one structure, FileMetaData, written with Thrift's compact
protocol; what it holds: the schema as a flat list in depth-first order
(each element with its repetition, its physical type or its number of
children, its logical type), the row groups (rows, bytes, and a column
chunk for every leaf), and for each chunk the codec, the encodings, the
counts, the sizes, the offsets of its dictionary page and its first
data page, and statistics; the physical types (name all eight) against
logical types (a string is a BYTE_ARRAY annotated STRING; a timestamp
is an INT64 with a unit); inside a column chunk: an optional dictionary
page, then data pages, each a Thrift PageHeader (type, the two sizes,
the number of values, the encoding) followed by the page's bytes; a
data page (version 1) body in order: repetition levels, definition
levels, values, and how the levels are framed; a dictionary-encoded
page: one byte of bit width, then the hybrid runs of the last lesson;
enough of the compact protocol to read a footer by hand: a field header
byte of (field-id delta, type), zigzag varints for integers, a length
then bytes for binary, a list header, the stop byte that ends a struct;
default sizes and who sets them (row group and page size in
parquet-java and Spark; pyarrow and DuckDB count a row group in rows:
give each from its documentation with the version); what a reader does
for `SELECT station, fare_cents`: tail, footer, then only those chunks,
as byte ranges; the tools that print all this: `xxd` for the tail,
`pq.read_metadata` and `.row_group(0).column(1)` in pyarrow,
`parquet_metadata()` and `parquet_schema()` in DuckDB (not run here:
show little, from the documentation); version 2 data pages and the
page index in a paragraph each (the sixth lesson uses the index).
The bytes in this lesson and its figures must be those of a valid
file: write a small Parquet writer in your tests (PLAIN and dictionary
pages, uncompressed, required and optional columns are enough) and
build the figures' bytes with it, so that every offset shown is true.
Figures, for example: `pq-file` (the map of one small file: magic, two
row groups with their column chunks and pages, footer, length, magic;
he presses a part and reads what it is, its offset and its size; he
picks the columns a query needs and the ranges to fetch are marked and
counted; goals: the ranges for two columns; the part read first);
`pq-thrift` (the first bytes of a real footer decoded one field at a
time by a working compact-protocol reader: the header byte split into
delta and type, the varint, the value and the name of the field from
the Parquet definition; goal: step to `num_rows` and read it);
`pq-page` (one data page of an optional dictionary-encoded column
decoded in steps: header, definition levels, bit width, runs, indices,
values through the dictionary, nulls put back; goal: say which row is
null before it is shown); `pq-schema` (optional: the flat schema list
folded back into its tree).
Calculations: the offset of the footer from the file size and the
length; the bytes fetched for a projection; the number of round trips;
a field header byte decoded; a varint decoded; values in a page from
its sizes.
Next: nested data, repetition and definition levels.

## 5. nested.rs · `formats.nested` · prefix `lvl-` · "Nested data: repetition and definition levels"

Cover: a column file stores leaves; a record with optional fields and
lists must be taken apart into columns and put back; first the flat
case he meets every day: an optional column stores values only for the
rows that have one, and a definition level (0 or 1) for every row, so
a null costs a level and no value, and a column of nulls is a few
bytes; then the general rule from the Dremel paper: the definition
level of a value is the number of optional and repeated fields on its
path that are present; the maximum for a path; the repetition level
says at which repeated field of the path this value starts a new
item (0 starts a new record); a worked record shredded into its leaf
columns with (r, d, value) for each, including the entries that exist
only to carry a level (an empty list, a missing group); assembly: how a
reader rebuilds records from the levels, one column at a time; lists as
Parquet writes them today: the three-level LIST form (an optional group
annotated LIST, a repeated group, an element), which is what tells a
null list from an empty one from a list holding a null (definition
levels 0, 1, 2, 3), and the legacy two-level forms he will meet in old
files in one sentence; maps as a list of key-value groups; what this
buys: `SELECT address.city` reads one leaf column and nothing else of
the record; what it costs: levels on every value of a deep path, and
assembly; where it bites in his work: `explode` in Spark multiplies
rows, a struct column is cheap, a JSON string column is none of this
(the engine must parse every row); schema inference from JSON and why a
field that is sometimes a number and sometimes a string ends as string.
Arrow lays nesting out differently (offsets and validity): that is the
seventh lesson; say so in a line.
Figures, for example: `lvl-flat` (an optional column of 16 rows whose
nulls he toggles: the values stored, the levels, and the bytes of the
levels after the hybrid encoding; goals: a column whose levels take 2
bytes; say how many values are stored); `lvl-shred` (a small nested
record that he edits by switching fields, lists and elements on and
off; a working shredder shows every leaf column with its r and d;
goals: produce a given column of levels; make an entry that carries no
value); `lvl-assemble` (the columns of two records with levels, read
back one entry at a time into the records; goal: say where the second
record starts before it is shown); `lvl-list` (one list column of four
rows, each of which he sets to null, empty, [null] or [7, 8]: the
levels of the three-level form; goal: the four rows that give d = 0,
1, 2, 3).
Calculations: the maximum levels of a path; the levels of given
records; values stored for a column with a null share; bytes of levels
for a column of nulls; rows after an `explode`.
Next: statistics, and skipping the data you do not need.

## 6. skipping.rs · `formats.skipping` · prefix `skip-` · "Skipping the data you do not need"

Cover: the fastest read is the one not made; what a file gives a reader
to decide with: for each column chunk a minimum, a maximum and a null
count (and the same for each page in the page index: ColumnIndex and
OffsetIndex, read without touching the pages); a predicate against a
[min, max] range answers "cannot match" or "may match", never "does";
this is a zone map, and predicate pushdown is an engine handing the
predicate down to the reader that holds these numbers; the fact that
decides everything: skipping needs CLUSTERING, not selectivity: a
filter that keeps 0.1% of the rows skips nothing if those rows are
spread through every row group, and skips 99.9% if the file is sorted
on that column; worked with numbers for sorted, nearly sorted
(`started_at`) and random (a hash, a UUID) columns; sorting on one
column disorders the others: what to sort on (the column most filtered
on, low cardinality first), and a line that the lakehouse course
returns to clustering on several columns; partitioning by directory
(`dt=2026-12-08/`): skipping whole files from their names, and its
price (a partition per value: too fine and the table is millions of
small files; give a rule with numbers); dictionary filtering: a value
absent from the chunk's dictionary rules the chunk out; Bloom filters
in Parquet for equality on columns with many distinct values (`trip_id
= …`): what one answers, its false-positive rate for m bits, n values
and k hashes, about 10 bits a value for 1%, that it is optional and off
by default in the writers he uses (verify, with versions), and what it
costs in file size; statistics that mislead: strings are truncated,
NaN in floats, a column written without statistics; how to see that
skipping happened: `PushedFilters` and the number of files and bytes
read in a Spark plan and its UI, `EXPLAIN ANALYZE` in DuckDB,
`filters=` and row-group counts in pyarrow (not run here).
Figures, for example: `skip-zones` (a file of 24 row groups drawn as
[min, max] bars for one column, built from generated values; he sets
the order of the data (sorted, nearly, random) and a predicate range;
the groups that must be read are counted, beside the share of rows
that match; goals: a predicate and an order that read 1 group; show
0.1% of rows costing every group); `skip-bloom` (a small Bloom filter
that he adds values to and probes: the bits, the hash positions, a
false positive when it happens; sliders for bits and hashes; the
measured rate over a fixed probe set beside the formula; goal: under
2% with the fewest bits); `skip-partition` (a year of `trips` laid out
by day, by hour, or by station: number of files, their size, what a
query for one day and one station reads; goal: the layout that reads
least without a small-file problem); `skip-pages` (optional: page
index inside one row group).
Calculations: groups read for a range on sorted data; the expected
share of groups hit on random data; files of a partitioning; a Bloom
filter's size and false-positive rate; bytes saved.
Next: Arrow, a layout made for the CPU.

## 7. arrow.rs · `formats.arrow` · prefix `arw-` · "Arrow: a layout made for the CPU"

Cover: Parquet is for storage (small, read in order); Arrow is the same
table laid out for computing (every value reachable in constant time,
no decoding), and it is a specification of memory, so two libraries in
one process can share an array without copying; a primitive array: a
validity bitmap (bit i of byte i/8, least significant first, 1 means
valid, absent when there are no nulls) and a data buffer of
fixed-width values, with a slot kept for a null; a string array: the
bitmap, n + 1 offsets (32-bit; LargeString has 64-bit) and one buffer
of bytes, value i being bytes[off[i]..off[i+1]]; a list array: offsets
and a child array; a struct: children of equal length and its own
bitmap; a dictionary array: indices and a dictionary (a pandas
categorical); booleans as bits; alignment and padding of buffers as the
specification recommends; a record batch: a schema and equal-length
arrays; a table as chunks; slicing without copying (an offset and a
length over shared buffers); why kernels on these buffers vectorise
(the tie to the SIMD lesson) and why a null check is a bitmap and not a
branch per value; the IPC format: schema, dictionaries and record
batches as messages whose bodies are the buffers themselves, so a file
of it (Feather version 2) can be memory-mapped and used without parsing
(the tie to the page cache lesson); the C data interface in one
paragraph: two small structs by which pyarrow, Polars, DuckDB and
pandas hand each other arrays in place; where copies still happen in
his tools: Parquet to Arrow is a decode; Arrow to NumPy is free for a
numeric column without nulls and a copy with them; strings to pandas
objects is the dear one (say what changed with pandas' Arrow-backed
strings, with the version, from its documentation); why Spark moves
batches to Python workers as Arrow (the dataflow course returns to it);
newer layouts (string views, run-end encoding) in two lines.
Figures, for example: `arw-array` (a nullable int32 array of 12 slots
that he edits and nulls: the bitmap's bytes in binary and hex and the
data buffer; goals: an array whose bitmap is `0x5F 0x0A` or the like;
say the byte and bit of slot 10); `arw-string` (a string array: offsets
and bytes; he presses an index and the slice lights up, or edits a
string and watches the offsets after it move; goals: read value i from
the buffers; say what an empty string and a null look like);
`arw-nested` (a `list<int32>` with a null, an empty and two full lists:
offsets, child and bitmap, and beside them the Parquet levels of the
same data from lesson 5); `arw-share` (an operation to pick: slice,
filter, to NumPy with and without nulls, to pandas strings, write
Parquet: which buffers are shared and how many bytes are copied,
computed for a size he sets; goal: find the conversion of a numeric
column that copies nothing).
Calculations: bytes of an array with and without nulls; bytes of a
string array from n and the mean length; the byte and bit of a null;
a value's slice from the offsets; bytes copied by a conversion; the
largest string array 32-bit offsets allow.
Next: files on object storage.

## 8. storage.rs · `formats.storage` · prefix `obj-` · "Files on object storage: ranges, sizes and small files"

Cover: where his files live: an object store (S3, Azure Blob and ADLS,
Google Cloud Storage) is not a filesystem: an object is written whole
and never changed, read whole or by byte range over HTTP, listed by
prefix a page at a time, and a "directory" is only a shared prefix;
there is no rename on S3 (a copy and a delete, object by object) while
ADLS with a hierarchical namespace has an atomic one: state exactly
what each offers, from its documentation; what a request costs in time:
a first byte after tens of milliseconds, then a stream at about
100 MB/s for one connection (as "about", with what it depends on), and
in money (the published price of GET and of PUT and LIST requests in a
European region, dated; Azure's West Europe region is in the
Netherlands); so the cost of reading a Parquet file is requests ×
latency + bytes ÷ rate, spread over parallel connections: the tail and
footer first (readers fetch a guess of the last bytes at once), then
the chunks as ranges, with neighbours merged when the gap between them
is small; the small-file problem with numbers: 100 GB as 100 000 files
of 1 MB against 800 of 128 MB: list pages, footers read, tasks
started, and the time and request bill of each; how Spark turns files
into tasks (`spark.sql.files.maxPartitionBytes`,
`spark.sql.files.openCostInBytes`, with defaults and version); how
small files come about in his work (a streaming job that writes every
minute, a table partitioned too finely, 200 shuffle partitions written
out as they are) and what fixes each (repartition or coalesce before
writing, compaction: the lakehouse course); files that are too large:
a row group must fit in a reader's memory decoded, and skipping works
in units of row groups and pages; target sizes with reasons (a file of
128 MB to 1 GB, a row group of about 128 MB, a page of about 1 MB);
writing: a file appears only when its upload completes (multipart
upload), which is good, but a JOB of many files is not atomic: a reader
may see half of them, and a failed job leaves some behind; the old
answer (write under `_temporary` and rename) costs a copy per file on
S3; that this is the problem the lakehouse course solves; strong
read-after-write consistency on S3 since December 2020 in one line.
Figures, for example: `obj-read` (the requests of one projection as a
timeline: tail, footer, column chunks; sliders for latency and rate,
switches for "fetch a 64 KiB tail at once", "merge ranges closer than
1 MiB" and the number of parallel connections; total time and requests
computed; goals: under a stated time with the fewest requests);
`obj-small` (100 GB of table and a file size he slides from 1 MB to
1 GB: files, list pages, footer reads, Spark tasks, seconds of
overhead at a stated latency and the request bill at the quoted price;
goal: the smallest file size at which overhead is under 1% of the
scan); `obj-groups` (row group size against the memory to decode one
and the granularity of skipping, for a table shape he sets); `obj-job`
(a job writing 4 files that fails after 2, under three ways of writing:
in place, temporary directory then rename on a real filesystem, the
same on an object store: what a reader sees at each moment and what is
left behind; goal: find the moment a reader gets half a table).
Calculations: time of a read from requests, latency, bytes and rate;
list pages for a number of objects; tasks for a table; the request
bill; row groups in a file; the copy cost of a rename on S3.
Next: the lab, real files taken apart at a terminal.

## Lab. lab.rs · `formats.lab` · "Take a file apart"

(Follow `brief-lab-data.md`.) Material: `learn/labs/formats/`, a crate
outside the workspace with no dependencies. He works at a terminal with
`xxd`, `python3`, `gzip`, `zstd` and the lab's programs, and in the
second half with pyarrow and DuckDB on his own machine. Every
experiment is predicted first; questions ask for reasons or for
arithmetic on numbers the question gives.

Part one, everything run here by you:
(1) a program that writes the course's table `trips` (deterministic,
a seed and a row count as arguments, 200 000 rows by default) as
`trips.csv`, as a row-binary file and as a column-binary file; he
predicts each size from the widths, then `ls -l`;
(2) `gzip` and `zstd` on the three files: which shrinks most and why
(the rows lesson and the compression lesson), and what sorting by
`station` first does to each;
(3) the encodings by hand: a program that prints one column of a few
dozen values as PLAIN, as dictionary indices, as the hybrid of runs
and bit-packed groups and as DELTA_BINARY_PACKED, in hex; he decodes a
short one on paper before running it;
(4) a real Parquet file: the program writes a small `trips.parquet`
(uncompressed, data page v1, dictionary and RLE, an optional column
with nulls; you may take the writer from the tests of
`crates/learn-content/src/formats/parquet.rs`, and it must reproduce
that lesson's 1 496-byte file for the same 16 rows so that the lesson
and the lab agree); he finds the magic and the footer length with
`tail -c 8 | xxd`, cuts the footer out with `xxd -s`, reads its first
fields by hand with the compact-protocol rules, then runs the lab's
`footer` program (a short, readable dump of the footer written from
the Thrift rules) and compares; then he seeks to one column chunk from
the offsets in the footer and decodes its dictionary page and the
first run of its data page by hand;
(5) what a query reads: from the footer's offsets he works out the
byte ranges for `select station, fare_cents` on one row group and
checks the sum with a program that reads only those ranges and counts
bytes.

Part two, on his machine with pyarrow and DuckDB (not run here; from
the documentation):
(6) open the lab's `trips.parquet` with `pq.read_table` and with
DuckDB: the test that a file written by hand is a real Parquet file,
and `pq.read_metadata` beside his hand-read footer;
(7) write `trips.csv` to Parquet with pyarrow under different settings
(no compression, Snappy, Zstandard; dictionary on and off; two row
group sizes) and compare sizes, each predicted first as a direction
with a reason;
(8) sort by `station` then write: sizes and the row-group statistics
(`row_group(i).column(j).statistics`), and how many row groups a
filter on one station can skip, before and after;
(9) `pq.read_table(..., columns=[...], filters=[...])` against a full
read, and DuckDB's `EXPLAIN ANALYZE` on the same query: what was
skipped;
(10) Arrow: the buffers of one column (`arr.buffers()`, `nbytes`), a
zero-copy slice, and `to_numpy()` raising on a column with nulls (the
Arrow lesson).
Say in a text step before part two what he needs (`python3 -m venv`,
`pip install pyarrow duckdb`), and that every step of part one works
on macOS and on the server alike (check your commands for macOS
differences: BSD `tail`, `xxd` and `gzip` are there, `zstd` may need
`brew install zstd`, say so).
Next: the build, a Parquet reader of his own.

## Build. build.rs · "A columnar file reader"

(Follow `brief-build-data.md`.) Starter `learn/builds/parquet-reader/`,
reference `learn/builds/.reference/parquet-reader/`, build id
`parquet`. A reader for real Parquet files, written from the
specification, standard library only, no `unsafe`. About seven
milestones:
1. the Thrift compact protocol: varints and zigzag, field headers with
   short and long forms, bools in the header, binary, lists, nested
   structs, and skipping a field the reader does not know (every type,
   so that a newer writer's footer still reads);
2. the footer: magic at both ends, the length, `FileMetaData` into
   plain Rust types: the schema tree flattened to leaf columns with
   their physical and logical types and repetition, row groups, column
   chunks with offsets, sizes, encodings, codec and statistics; errors
   for a truncated or foreign file, never a panic;
3. values: PLAIN for every physical type he will meet (BOOLEAN bits,
   INT32, INT64, FLOAT, DOUBLE, BYTE_ARRAY, FIXED_LEN_BYTE_ARRAY), and
   the hybrid of run-length and bit-packing at any width from 0 to 32;
4. pages: the page header, data page v1, dictionary pages, definition
   levels for optional flat columns; a column chunk read into a typed
   column with nulls;
5. Snappy: the block format decoded from its description (literals of
   every length form, the three copy forms, overlapping copies), with
   bounds checked so that hostile input is an error, and compressed
   pages read through it;
6. reading less: projection (only the chunks of the chosen columns are
   fetched) and row-group skipping from min and max statistics for a
   comparison predicate, through an I/O trait that counts ranges and
   bytes, so that a test can assert what was fetched and not only what
   was returned;
7. one of: data page v2 with DELTA_BINARY_PACKED, or lists
   (repetition levels, one level of nesting). Choose the one you can
   test best and say why.
Test files: this machine has no Parquet library and none may be
installed, so the tests cannot depend on files from pyarrow. Embed
small files as bytes in the tests (written by a support writer of your
own under `tests/support/`, which must share no code with the
reference reader, and pinned by the specification's worked examples:
the varint example, `88 C6 FA` for 0 to 7 at 3 bits, and Snappy
vectors you construct by hand from the format description, including
one whose copies overlap). The lesson `formats.parquet` holds a
1 496-byte file as hex (`FILE_HEX` in
`crates/learn-content/src/formats/parquet.rs`): the reader must read
it, and one test uses those bytes. Add the check with the real thing
as an opt-in: a script `tools/make_files.py` (pyarrow; documented
calls only; NOT run here, say so in the README and in your report)
that writes a handful of files with stated settings on his machine,
and a test that reads every file in the directory named by the
environment variable `PARQUET_FILES`, compares against a JSON or CSV
dump the same script writes beside each, and, when the variable is not
set, prints one clear line saying what was skipped and passes. The
README must be plain about it: until he has run that test on his
machine, the reader has only been checked against files written by
hand from the specification.
A small binary (`src/bin/` or an example): `parquet-reader schema
FILE`, `meta FILE`, `head FILE [columns]`, `count FILE where COLUMN OP
VALUE` printing rows, row groups skipped and bytes fetched.
Measures (he predicts first): bytes fetched for a two-column query
with a selective filter against the file's size; rows a second decoded
for one INT64 column and for one dictionary string column against
`pyarrow.parquet.read_table` on his machine (the real thing); the
share of time in Snappy from a profile (the profiling lesson). The
course's `mod.rs` calls the build "A columnar file reader" with the
blurb "Read a real Parquet file by hand: footer, row groups, pages,
dictionary and run-length encodings."; keep the title, and write the
page's `about` to match what you built.

