//! Lesson 3: compression: what it costs and what it saves.
//!
//! Its figures: a greedy LZ77 encoder stepped over a short text, a Snappy
//! block decoded part by part (the block is made by this file's own
//! encoder), the entropy of four shares beside a Huffman code built for
//! them, and the rate of a scan through a codec against the rate of the
//! storage under it.
//!
//! The Snappy block format is the one of the format description
//! (<https://github.com/google/snappy/blob/main/format_description.txt>).
//! The ratios and speeds of the codecs are quoted from the README of the
//! Zstandard project, for zstd 1.5.7.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![compression()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "zip-lz" => Box::new(Lz::new(spec)),
        "zip-snappy" => Box::new(Unpack::new(spec)),
        "zip-entropy" => Box::new(Entropy::new(spec)),
        "zip-scan" => Box::new(Scan::new(spec)),
        _ => return None,
    })
}

fn compression() -> Lesson {
    Lesson::new(
        "formats",
        "compression",
        "Compression: what it costs and what it saves",
        25,
    )
    .summary("Decode a Snappy block by hand, work out what entropy allows for a column, and predict from a codec's ratio and speed whether it makes a scan faster or slower.")
    .text(
        r#"
The last lesson made a column smaller by using what is known about it: its type, its few distinct values, its order. A **compressor**, or **codec**, comes after that and knows none of it. It is handed a run of bytes and looks for two things:

- **Repeats.** A stretch of bytes that occurred a little earlier is replaced by a pointer back to it. This is **LZ77**, after Abraham Lempel and Jacob Ziv, who published it in 1977.
- **Skew.** Symbols that occur often get short codes, and rare ones long codes. This is **entropy coding**.

Every codec you will find in a Parquet file is built from these two:

- **gzip** is LZ77 followed by Huffman codes. The pair is called DEFLATE.
- **Zstandard** (zstd) is LZ77 with a far longer reach, followed by Huffman codes for the literal bytes and a newer entropy coder, FSE, for the rest.
- **Snappy** and **LZ4** do the first step only. That is why they are fast, and why they compress less.

Start with the repeats. An LZ77 encoder walks the input once and writes two kinds of **token**:

- a **literal**: these bytes, as they are;
- a **copy**: "take `length` bytes, starting `offset` bytes back in what you have written so far".

The bytes a copy may point into are the encoder's **window**. The decoder needs no table and no search: it appends literals, and for a copy it reads from its own output. Remember that asymmetry: finding matches is work, following pointers is nearly free.
"#,
    )
    .figure(
        fig("zip-lz"),
        "A greedy encoder at work on 24 bytes. Press **Next token**: at each place it looks back for the longest match of 4 bytes or more, and writes a copy if there is one and a literal if not. The last column is what each token costs in a Snappy block, which the next steps take apart. A dot stands for a space. Then try the other texts, or build your own with the letter keys.",
    )
    .goal(
        "runs",
        "Build a text of at least 16 bytes that leaves the encoder as a block of only 6 bytes.",
        fig("zip-lz").set("text", ""),
        "len_min=16&out_max=6",
        "One letter, sixteen times or more. The encoder writes the first `a` as a literal (2 bytes: a tag and the letter) and all the rest as one copy: 15 bytes from 1 back (3 bytes). With the byte for the length that is 6.

Look at that copy: it reads 15 bytes starting 1 back, when only 1 byte is there. It **overlaps itself**. The decoder copies one byte at a time, so every byte it reads was written a moment before. This is how LZ77 does run-length encoding with no special case: a run is a copy whose offset is smaller than its length.

`abababababababab` also has an overlapping copy, 14 bytes from 2 back, but its literal is one byte longer: 7 bytes in all.",
    )
    .hint("A copy costs 2 or 3 bytes however long it is, and a literal costs its bytes and one more. What is the shortest literal a text can start with?")
    .text(
        "Three things to take from the figure.

**A copy has a fixed price.** In Snappy it is 2 or 3 bytes: a repeat of 60 bytes costs the same 3 as a repeat of 12. A repeat of 3 bytes is not worth a copy at all, which is why the encoder ignores matches shorter than 4.

**A text with no repeats grows.** The third text leaves as one literal: its 24 bytes, a tag and the length, 26 in all. No codec shrinks every input. Bytes that are compressed already (a JPEG, a zstd file) look like this to the next codec.

**The window decides what counts as a repeat.** How far back a copy may reach is fixed by each format:

- DEFLATE, inside gzip: 32 KiB.
- LZ4: 64 KiB, because its offsets are two bytes.
- Zstandard: megabytes. Its specification recommends that every decoder accept a window of 8 MB.

A longer reach finds repeats that lie further apart, and costs the encoder memory and searching. The decoder hardly notices.",
    )
    .text(
        r#"
Now a real format, exactly. Snappy is what open-source Spark and pyarrow put inside a Parquet page unless you say otherwise, and you write its decoder in this course's build. Its format description is two pages long (the reading list has the link), and this is all of it.

A block starts with the **length of the uncompressed data** as a varint, the ULEB128 of the last lesson: 7 bits a byte, low bits first, the top bit set when more bytes follow. Then come **elements** until the block ends. Each begins with a **tag** byte, and the tag's low two bits say what the element is:

```
bits 1..0 of the tag
  00  literal              bits 7..2 = length − 1
  01  copy, 1-byte offset  bits 4..2 = length − 4, bits 7..5 = offset ÷ 256
  10  copy, 2-byte offset  bits 7..2 = length − 1
  11  copy, 4-byte offset  bits 7..2 = length − 1
```

- A **literal** is followed by its bytes. Up to 60 bytes, the tag holds length − 1. For a longer one the six bits hold 60, 61, 62 or 63, which means that length − 1 follows in 1, 2, 3 or 4 bytes, little-endian, before the literal's own bytes.
- A **copy with a 1-byte offset** is 2 bytes in all. It covers lengths 4 to 11 and offsets up to 2 047: the offset has 11 bits, the high three in the tag and the low eight in the next byte.
- A **copy with a 2-byte offset** is 3 bytes: lengths 1 to 64, and the offset in two bytes, little-endian, so up to 65 535.
- A **copy with a 4-byte offset** is 5 bytes, for offsets beyond that.

An offset of 0 is not legal, nor one that reaches back past the start of the output. There is no checksum, no end marker and no entropy coding. The block ends where its bytes end, so whoever stores a block must store its size as well. In a Parquet file that is the page header's job, as the next lesson shows.

The format description's own example is the text `xababab`. As a block it is 7 bytes:

```
07             the output will be 7 bytes
08 78 61 62    a literal: 0x08 = (3 − 1) × 4 + 0b00, then "xab"
01 02          a copy: 0x01 = (4 − 4) × 4 + 0b01, and offset 0x02
```

The copy reads 4 bytes starting 2 back, when only 2 are there: it overlaps itself and writes `abab`. In a decoder that is this loop:

```rust
/// Appends `len` bytes that start `offset` back in `out`.
fn copy_back(out: &mut Vec<u8>, offset: usize, len: usize) {
    let from = out.len() - offset;
    for i in 0..len {
        out.push(out[from + i]);
    }
}
```

It goes byte by byte for a reason. When `len` is larger than `offset`, part of what it reads does not exist until the loop has written it, and `out.extend_from_within(from..from + len)` would panic there.
"#,
    )
    .figure(
        fig("zip-snappy"),
        "That block in a decoder. Press **Next part** and read each first byte in bits: the low two say what the element is, the others hold the length and, for a short copy, the top of the offset. Then choose the Leiden block, which has both kinds of copy.",
    )
    .word(
        "tag",
        "Now the encoder's side. It has found a match and wants to write: copy 9 bytes from 3 back. Which two bytes does it write? Answer in hex.",
        &["15 03", "0x15 0x03", "0x1503", "15,03", "0x15,0x03"],
        "`15 03`. A length of 9 lies between 4 and 11 and an offset of 3 is under 2 048, so the short form fits. Its tag is built from three fields: bits 7..5 are the offset ÷ 256, which is 0; bits 4..2 are 9 − 4 = 5, `101`; bits 1..0 are `01`. Together `000 101 01`, which is 0x15. The next byte is the offset's low eight bits, 0x03.

Subtracting 4 is what lets three bits reach a length of 11. A length of 12 no longer fits them, and the encoder falls back on the 3-byte form: tag (12 − 1) × 4 + 0b10 = 0x2E, then the offset as `03 00`.",
    )
    .hint("Lengths 4 to 11 with an offset under 2 048 use the form whose low two bits are 01. Write the tag's eight bits down in three groups: offset ÷ 256, length − 4, and 01.")
    .goal(
        "selfcopy",
        "This block decodes to `Leiden Leiden Leiden Delft Delft`. One of its elements copies bytes that it is itself writing. Step the decoder onto that element, and stop there.",
        fig("zip-snappy").set("text", 1),
        "text=1&overlap=1",
        "The third part, `36 07 00`. The tag 0x36 is `001101 10`: a copy with a 2-byte offset, of length 13 + 1 = 14, and the two bytes after it give an offset of 7. Fourteen bytes from seven back: the copy starts on `Leiden ` and, once those 7 bytes are used up, goes on reading the 7 it has just written.

You can tell from the numbers alone: a copy overlaps itself when its length is larger than its offset. The last element, `09 06`, is 6 bytes from 6 back: it reads up to the very byte where it began to write, and no further.

Why the long form for an offset as small as 7? The short form's three bits stop at a length of 11.",
    )
    .hint("For each copy, compare the length with the offset.")
    .text(
        "Snappy stops here. gzip and Zstandard go on to the second idea: spend few bits on what is frequent.

How few? Claude Shannon's answer of 1948: a symbol that turns up with probability p is worth **log₂(1/p) bits**. One that comes half of the time is worth 1 bit, one that comes once in a thousand about 10. The average over the whole stream is its **entropy**:

H = −Σ p × log₂ p, summed over the symbols, in bits a symbol

No coder that treats each symbol by itself, knowing only the shares, can average fewer bits than H. Take `card_type` with four values: 70% of the trips are `adult`, and the other three have 10% each.

```
H = 0.7 × log₂(1/0.7) + 3 × 0.1 × log₂(1/0.1)
  = 0.7 × 0.515       + 3 × 0.1 × 3.322
  = 1.357 bits a value
```

A dictionary index of fixed width spends 2 bits on every value. A **Huffman code** gives each value a whole number of bits, fewer for the frequent ones, chosen so that no code is the beginning of another: here `0` for `adult` and `10`, `110` and `111` for the rest. Its average is 0.7 × 1 + 0.1 × 2 + 0.2 × 3 = 1.5 bits. The 0.14 bits between that and H are the price of whole bits.",
    )
    .figure(
        fig("zip-entropy"),
        "Four values of `card_type`, and how many parts of the rows each has. The figure computes the entropy, builds a Huffman code for the shares, and sizes a million values. Make the shares equal. Then make one value dominate, and watch the code lengths follow.",
    )
    .about(
        "entropy",
        "In another table, half of the trips are `adult`, a quarter `student`, an eighth `child` and an eighth `senior`. What is the entropy of that column, in bits a value?",
        1.75,
        0.01,
        "bits",
        "1/2 × 1 + 1/4 × 2 + 1/8 × 3 + 1/8 × 3 = 1.75 bits. A share of 1/2 is worth log₂ 2 = 1 bit, a quarter 2 bits, an eighth 3.

Here every share is a power of 1/2, so the whole bits of a Huffman code fit exactly: lengths 1, 2, 3 and 3, average 1.75. Set the figure to 8, 4, 2 and 2 parts to see the two bars meet. With any other shares Huffman lands above H, as it did at 70%.",
    )
    .hint("Each value is worth log₂(1/p) bits: 1 bit for a half, 2 for a quarter. Weigh each by its share and add.")
    .goal(
        "onebit",
        "Change the shares until the entropy is under 1 bit a value. Then read what the Huffman code spends.",
        fig("zip-entropy"),
        "h_below=1",
        "Let one value dominate: with 13 parts `adult` and 1 part each for the others, 81% of the rows are `adult` and H is 0.993 bits. The Huffman code is still `0`, `10`, `110`, `111` and spends 1.31 bits a value. At 20 parts H is 0.77 and Huffman spends 1.22.

A Huffman code cannot follow under 1 bit, because every value gets at least one whole bit. There are two ways out, and real formats use both:

- **Codes of a fraction of a bit.** Arithmetic coding, and the FSE coder inside Zstandard, carry a state from one symbol to the next and come within a small fraction of a bit of H.
- **Not coding one symbol at a time.** H is a floor only for coders that do. If the column is sorted, run-length encoding writes four runs and is done, far below H.",
    )
    .hint("Entropy is lowest when one value is nearly certain.")
    .number(
        "dictsize",
        "A column chunk holds 8 000 000 values of that second `card_type` (shares 1/2, 1/4, 1/8, 1/8), in no particular order. Dictionary encoding stores each as a 2-bit index: 2 000 000 bytes. An entropy coder then codes the indices one at a time. What is the least number of bytes it can need?",
        1_750_000.0,
        "bytes",
        "8 000 000 × 1.75 bits ÷ 8 = 1 750 000 bytes: an eighth off, and no better is possible while the values are coded one by one.

Compare the steps. As plain strings, each a 4-byte length and its text, the chunk is 77 000 000 bytes. The dictionary takes it to 2 000 000, a factor of 38.5, because it knows that there are four values. The entropy coder takes off another 12.5%. That is the usual split of the work: the encoding takes the large factor and the codec what is left.",
    )
    .hint("Bits a value times values, and 8 bits to a byte.")
    .text(
        "What does each idea cost in time? The Zstandard project keeps a table in its README that includes its rivals. These rows are from the README for zstd 1.5.7. They were measured with lzbench, a benchmark that works in memory, compiled with gcc 14.2.0, on a Core i7-9700K at 4.9 GHz under Ubuntu 24.04, over the **Silesia corpus**: about 200 MB of mixed files (books, a database, programs, medical images) that the field uses as a common yardstick. The speeds count uncompressed bytes, and lzbench runs each codec on one thread, so they are the speeds of one core.

```
codec                 ratio   compress   decompress
zstd 1.5.7 -1         2.896   510 MB/s   1550 MB/s
brotli 1.1.0 -1       2.883   290 MB/s    425 MB/s
zlib 1.3.1 -1         2.743   105 MB/s    390 MB/s
zstd 1.5.7 --fast=1   2.439   545 MB/s   1850 MB/s
lz4 1.10.0            2.101   675 MB/s   3850 MB/s
snappy 1.2.1          2.089   520 MB/s   1500 MB/s
```

Read it three ways.

- **Down the ratio column** there are two families. The codecs that add entropy coding reach 2.7 to 2.9. Snappy and LZ4, repeats only, stop at 2.1. zstd's `--fast` levels sit between: they give up part of the entropy coding for speed.
- **Along a row**, the LZ codecs decompress far faster than they compress: about 3 times for zstd and Snappy, nearly 4 for zlib, nearly 6 for LZ4. The encoder searches, the decoder follows pointers.
- **zlib against zstd.** zlib is the library inside gzip. For a slightly worse ratio it compresses nearly 5 times slower than zstd and decompresses 4 times slower. gzip is from 1992 and zstd 1.0 from 2016; for a table you write yourself there is no reason left to choose gzip.

A **level** trades the writer's time for size. zstd's levels run from 1 to 19 (to 22 with `--ultra`) and its command line uses 3 unless told otherwise; gzip's run from 1 to 9, with 6 as the default. In the other direction the README says what matters: decompression speed stays roughly the same at all settings, as it does for most LZ codecs. A higher level is paid once, by the writer, and not by the readers.

> These are their numbers, on their machine, on mixed files. An encoded column of a table gives other ratios, and a cloud vCPU is slower than a desktop core at 4.9 GHz. Take the order and the proportions from the table, and measure your own data.",
    )
    .about(
        "cpuhours",
        "A nightly job writes 1 TB of table data (10¹² bytes before compression) through zlib at level 1. At the table's 105 MB/s for one core, how many CPU-hours does the compression alone take?",
        2.65,
        0.05,
        "CPU-hours",
        "10¹² ÷ (105 × 10⁶) = 9 524 seconds of one core, which is 2.65 CPU-hours. Spread over 32 cores it is 5 minutes on the clock, and still 2.65 hours on the bill, every night.

With zstd at level 1 the same terabyte takes 10¹² ÷ (510 × 10⁶) = 1 961 seconds, 0.54 CPU-hours, and the files come out smaller. Reading has its price as well: a full scan decompresses the terabyte in 0.71 CPU-hours through zlib and in 0.18 through zstd, and a table is read far more often than it is written.",
    )
    .hint("Bytes divided by bytes a second gives seconds. An hour has 3 600 of them.")
    .task(
        r#"
**Measure some ratios.** A ratio does not depend on the machine, so the server can measure it. Save this as `trips.py`. It writes 200 000 rows of the course's `trips` table as CSV, with a small generator of its own, so that your file is the same as mine byte for byte:

```python
stations = [
    "Utrecht Centraal", "Amsterdam Centraal", "Amsterdam Zuid",
    "Rotterdam Centraal", "Den Haag Centraal", "Eindhoven Centraal",
    "Leiden Centraal", "Arnhem Centraal", "Schiphol Airport",
    "Zwolle", "Groningen", "Maastricht", "Nijmegen", "Breda",
    "Tilburg", "Haarlem",
]
cards = ["adult"] * 7 + ["student", "child", "senior"]
state = 2026


def rnd(n):
    """A small fixed generator: every machine writes the same file."""
    global state
    state = (state * 6364136223846793005 + 1442695040888963407) % 2**64
    return (state >> 33) % n


second = 5 * 3600
print("trip_id,started_at,station,fare_cents,card_type")
for trip in range(200_000):
    second += rnd(4) // 3
    clock = f"{second // 3600:02}:{second // 60 % 60:02}:{second % 60:02}"
    print(
        f"{7_000_000 + trip},2026-12-08T{clock},{stations[rnd(16)]},"
        f"{100 + 10 * rnd(250)},{cards[rnd(10)]}"
    )
```

```bash
python3 trips.py > trips.csv
wc -c < trips.csv
gzip -c trips.csv | wc -c
zstd -c trips.csv | wc -c
zstd -19 -c trips.csv | wc -c
```

With gzip 1.14 and zstd 1.5.7, as on the server, this prints:

```
10475656
1600568
1832635
1211830
```

A ratio of 6.5 for gzip at its default level, 5.7 for zstd at its default and 8.6 at level 19. Rows of digits and repeated names are far kinder than the Silesia corpus. (Another version of either tool may give slightly different sizes.)

Now the same data one column at a time, as a columnar file holds it:

```bash
for c in 1 2 3 4 5; do cut -d, -f$c trips.csv | zstd -c | wc -c; done
```

```
67130
110745
316067
292443
113042
```

Together 899 427 bytes: half of what the same codec made of the rows. Values of one kind, side by side, repeat more.

Then compare with what you can calculate. `station` has 16 values, equally likely in this file: 4 bits each as dictionary indices, 100 000 bytes for the 200 000 rows. zstd, which nobody told that the column has 16 values, needed 316 067. `card_type` has the shares of the figure: 1.357 bits × 200 000 ÷ 8 is about 33 900 bytes at the entropy, where zstd needed 113 042. This is why a format encodes first and compresses afterwards.

Two more, to explain before you read on:

```bash
zstd -c trips.csv | zstd -c | wc -c
cut -d, -f3 trips.csv | sort | zstd -c | wc -c
```

```
1832687
546
```

Compressing twice made the file 52 bytes larger: the first pass left nothing to find. And the sorted station column is 16 long runs, each of which an LZ codec writes as a few copies that overlap themselves: 546 bytes for 2.7 MB of names.

For speeds on a machine of your own, zstd has a benchmark built in. It compresses and decompresses the file in memory, here at level 3 and for about a second each way:

```bash
zstd -b3 -i1 trips.csv
```

It ends with one line, in which the two speeds are left out here:

```
 3#trips.csv         :  10475656 ->   1835164 (x5.708),  ... MB/s,  ... MB/s
```

The first speed is compression and the second decompression. Read their proportion and not their digits: on a shared server they move from run to run. (The size differs from the file's by a fraction of a percent, because the benchmark calls the library in its own way.) On a Mac, `gzip` is there and may give slightly different sizes, and `zstd` has to be installed first.
"#,
    )
    .text(
        "Compression is sold as saving storage. For a scan it does something more interesting: it moves the bottleneck.

A task that scans a compressed file is two stages in a row. Storage delivers bytes of the file at some rate S, and each of them becomes `ratio` bytes of table. A core decompresses at most D bytes of table a second. The slower stage sets the pace:

scan rate = min(D, S × ratio), in bytes of table a second

With no codec the rate is S itself.

What S is depends on where the file lives, and every one of these is an *about*:

- **Object storage, one connection: about 100 MB/s.** It varies with the store, with the network of the machine and with the size of the request. The last lesson of this course takes it apart.
- **A SATA SSD: about 500 MB/s**, the limit of the interface.
- **An NVMe drive: 3 to 7 GB/s.**
- **The page cache**, when the file was read a moment ago: the speed of memory, 10 GB/s and more.

The next figure is this formula with the README's ratios and decompression speeds. It is the rate of one task: on a cluster each task has a core and a connection of its own.",
    )
    .figure(
        fig("zip-scan"),
        "One task scanning a table. Slide the storage from an object store to an NVMe drive, and change the codec. A codec has two bars, what storage delivers once it is decompressed and what a core can decompress, and the shorter of them is the scan. The bars are on a log scale.",
    )
    .about(
        "scanrate",
        "A Spark task reads a Parquet file compressed with zstd from object storage that delivers 100 MB/s. With the README's numbers for zstd at level 1 (ratio 2.896, decompression 1550 MB/s), how many MB of table does the task scan in a second?",
        289.6,
        1.0,
        "MB/s",
        "min(1 550, 100 × 2.896) = 289.6 MB/s. Storage is the limit: the core could decompress more than five times as much, and waits. With Snappy the same task scans 100 × 2.089 = 209 MB/s, and with no codec 100.

So on object storage the stronger codec gives the faster scan, and the decompression that worried you is not where the time goes. The core's spare time is also why a higher level is cheap to read there: it shrinks the file, and decompression stays as fast.",
    )
    .hint("Work out both sides of the min: what storage delivers after decompression, and what the core can decompress.")
    .goal(
        "tie",
        "At 100 MB/s, Snappy scans twice as fast as no codec. Find the slowest storage at which a scan with no codec is exactly as fast as one through Snappy.",
        fig("zip-scan"),
        "codec=snappy&tie=1",
        "1 500 MB/s, Snappy's decompression speed. From 1 500 ÷ 2.089 = 718 MB/s upwards the core is Snappy's limit, and its scan stays at 1 500 MB/s however fast the drive is. A scan with no codec keeps growing with the storage, and catches up when S itself is 1 500.

That is the rule for every codec: it speeds a scan up while storage is slower than the codec decompresses, and slows it down above that. The crossing is at 390 MB/s for zlib, 1 550 for zstd and 3 850 for LZ4. On an NVMe drive at 5 GB/s every codec of the table is the bottleneck, which is why data that stays on local drives or in memory gets a light codec or none: Spark compresses its own shuffle files with LZ4 by default (`spark.io.compression.codec`, in Spark 4.3.0). On object storage every codec helps, and the strongest helps most.

One caution: this is one task with the drive to itself. Sixteen tasks on one NVMe drive share its 5 GB/s, about 310 MB/s each, and with Snappy they are back on the storage side of the formula.",
    )
    .hint("Above some rate Snappy's scan stops growing. At what rate does it stop, and when does a scan with no codec reach it?")
    .text(
        "Where does the codec sit in a Parquet file? A column chunk is cut into **pages**. parquet-java and pyarrow close a page at about 1 MiB of values or at 20 000 rows, whichever comes first, so a narrow column gets pages far smaller than a megabyte. A page's values are **encoded** (dictionary indices, runs, deltas), and then the page's bytes are **compressed**, one page at a time. The page's header stays uncompressed and records both sizes, so that a reader can reserve the output before it starts. Two decisions are in that order.

**After the encoding, not in its place.** The encoding takes the large factor because it knows the column, as your measurement showed. The codec then finds what is left: the names in the dictionary page, plain values such as `note`, patterns among the packed indices. The other order cannot work: compressed bytes have no structure left for an encoding to use.

**Page by page, not the file as one stream.** A compressed stream can only be read from its beginning: a copy points back into output that must exist already, and the codes of gzip and zstd are not even aligned to bytes. Compress a file as one stream, and a reader that wants one column of one row group must decompress everything before it. Compressed by the page, any page can be fetched and decoded alone, and a page that the statistics rule out is never decompressed. The price is a window that starts empty on every page.

That also settles **splitting**. A CSV compressed with gzip is one stream, so one task reads it on one core, however large the cluster. A Parquet file is split at its row groups whatever the codec, because no compressed stream in it is longer than a page.

The codecs a page may use are fixed by the format: `UNCOMPRESSED`, `SNAPPY`, `GZIP`, `LZO`, `BROTLI`, `LZ4`, `ZSTD` and `LZ4_RAW`. `SNAPPY` is the bare block you decoded above. `LZ4` is deprecated, because the framing it was written with was never documented; `LZ4_RAW`, the plain LZ4 block, replaces it. pyarrow and DuckDB both write `LZ4_RAW` when you ask for `lz4`. pyarrow's metadata still prints the codec as `LZ4`; DuckDB's `parquet_metadata` prints `LZ4_RAW`, which is what the file holds.",
    )
    .choice(
        "split",
        "A supplier delivers `events.csv.gz`, 12 GiB, to your object store. Your cluster has 64 cores. With `spark.read.csv`, how many tasks read the file?",
        &[
            "1",
            "64: one for each core",
            "96: one for every 128 MiB of the file",
            "It depends on the level gzip was run with",
        ],
        0,
        "One. To decode a gzip stream from byte N a reader needs what came before: the copies point back into the last 32 KiB of output, and the Huffman tables are defined earlier in the stream at positions that only decoding finds. Spark knows that the format cannot be split and gives the whole file to one task.

96 is what Spark does with a file it can split: one task for every `spark.sql.files.maxPartitionBytes`, 128 MiB by default in Spark 4.3.0. That holds for the same CSV uncompressed, and for a Parquet file with any codec.

The cost is real. If the file holds 60 GB of text, one core spends about 150 seconds on decompression alone at zlib's 390 MB/s, and then parses the CSV, while 63 cores wait. Ask for many smaller files, or convert the file to Parquet once, as the first step of the pipeline.",
    )
    .hint("What does a reader need before it can decode the middle of a gzip stream?")
    .text(
        r#"
What the writers you use choose when you say nothing, each from its own documentation:

- **Spark 4.3.0**: `spark.sql.parquet.compression.codec` is `snappy`. It takes `none`, `uncompressed`, `snappy`, `gzip`, `lzo`, `brotli`, `lz4`, `lz4_raw` and `zstd`.
- **pyarrow 26.0.1**: `compression='snappy'` in `pq.write_table`.
- **DuckDB 2.0**: `COPY ... (FORMAT parquet)` writes Snappy.
- **Polars 2.2.0**: `compression='zstd'` in `write_parquet`, at zstd's level 3.
- **Databricks**: its table properties reference gives a Delta table a property for the Parquet codec whose default is `ZSTD`, from Databricks Runtime 16.0.

Look before you assume, because a table keeps the files of every writer it ever had. Spark puts the codec into the file's name, which ends in `.snappy.parquet` or `.zstd.parquet`, and the footer records the codec of every column chunk, as the next lesson shows.

To choose it yourself:

```python
df.write.option("compression", "zstd").parquet("/data/trips")
```

```python
import pyarrow.parquet as pq

pq.write_table(table, "trips.parquet", compression="zstd", compression_level=3)
```

```sql
COPY trips TO 'trips.parquet' (FORMAT parquet, COMPRESSION zstd);
```

A rule that follows from this lesson: zstd on object storage, where the scan waits for bytes. Snappy or LZ4 where storage is as fast as a core decompresses, on local NVMe drives and for data that stays in the page cache. gzip for nothing new. And before reaching for a higher level, sort the data: the encodings gain more from order than a codec gains from effort.
"#,
    )
    .text(
        "**What you can do now**

- Parse a text into literals and copies as an LZ77 encoder does, and say why a copy may overlap itself.
- Decode a Snappy block by hand, and encode an element: the varint, the tag's low two bits, the length and the offset.
- Compute the entropy of a column from its shares, and say what a fixed width, a Huffman code and run-length encoding spend against it.
- Read a table of codecs: ratio, compression and decompression speed, and what a level changes.
- Predict the rate of a scan from min(D, S × ratio), and say on which storage a codec speeds a scan up.
- Say why Parquet compresses each page after encoding it, and why that keeps a file splittable when a gzip'd CSV is not.

Next: Parquet from the footer up, where the pages, their two sizes and their codec are written down.",
    )
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    // Rounded as people round, a half upwards, before it is written.
    let scale = 10_f64.powi(i32::try_from(places).unwrap_or(0));
    let text = format!("{:.places$}", (value * scale).round() / scale);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: usize, max: usize) -> usize {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(min as f64, max as f64)) as usize
}

/// A whole number of bytes or MB out of a model's fraction.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64) -> u128 {
    value.round().max(0.0) as u128
}

/// Bytes as hex pairs: "07 08 78".
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A byte as a drawing shows it: a dot for a space.
fn glyph(byte: u8) -> char {
    if byte == b' ' {
        '·'
    } else if byte.is_ascii_graphic() {
        char::from(byte)
    } else {
        '?'
    }
}

/// Bytes as a drawing shows them.
fn spelt(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| glyph(*byte)).collect()
}

// LZ77, and the Snappy block format.

/// The shortest repeat worth a copy: a copy costs 2 or 3 bytes.
const MIN_MATCH: usize = 4;
/// The longest copy that one Snappy element holds.
const MAX_COPY: usize = 64;

/// One step of an LZ77 encoder's output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    /// `len` bytes of the input, from `start`, as they are.
    Literal { start: usize, len: usize },
    /// `len` bytes that start `offset` back from where they are written.
    Copy { offset: usize, len: usize },
}

impl Token {
    /// How many bytes of the text it stands for.
    fn len(self) -> usize {
        match self {
            Self::Literal { len, .. } | Self::Copy { len, .. } => len,
        }
    }

    /// A copy that reads bytes it is itself writing.
    fn overlaps(self) -> bool {
        matches!(self, Self::Copy { offset, len } if len > offset)
    }
}

/// The longest stretch before `at` that matches the bytes from `at` on, as
/// (offset, length); of equally long ones the nearest. The stretch may run
/// into the bytes it is matched against, which gives a copy that overlaps.
fn longest_match(text: &[u8], at: usize) -> (usize, usize) {
    let mut best = (0, 0);
    for start in (0..at).rev() {
        let mut len = 0;
        while at + len < text.len() && len < MAX_COPY && text[start + len] == text[at + len] {
            len += 1;
        }
        if len > best.1 {
            best = (at - start, len);
        }
    }
    best
}

/// `text` as literals and copies: at each place the longest match of
/// [`MIN_MATCH`] bytes or more, and a literal for what no match covers.
fn parse(text: &[u8]) -> Vec<Token> {
    let mut tokens = Vec::new();
    let (mut at, mut literal) = (0, 0);
    while at < text.len() {
        let (offset, len) = longest_match(text, at);
        if len < MIN_MATCH {
            at += 1;
            continue;
        }
        if literal < at {
            tokens.push(Token::Literal {
                start: literal,
                len: at - literal,
            });
        }
        tokens.push(Token::Copy { offset, len });
        at += len;
        literal = at;
    }
    if literal < at {
        tokens.push(Token::Literal {
            start: literal,
            len: at - literal,
        });
    }
    tokens
}

/// The low byte of `value`.
#[allow(clippy::cast_possible_truncation)]
fn low(value: usize) -> u8 {
    (value & 0xFF) as u8
}

/// `value` as a varint: 7 bits a byte, low bits first, the top bit set
/// when more bytes follow.
fn varint(mut value: usize, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push(low(value & 0x7F) | 0x80);
        value >>= 7;
    }
    out.push(low(value));
}

/// `token` as one Snappy element. A literal takes its bytes from `text`;
/// a copy is at most [`MAX_COPY`] bytes long.
fn element(token: Token, text: &[u8], out: &mut Vec<u8>) {
    match token {
        Token::Literal { start, len } => {
            let less = len - 1;
            if less < 60 {
                out.push(low(less << 2));
            } else {
                // The length does not fit the tag: it follows in as few
                // bytes as hold it.
                let bytes = (1..4).find(|bytes| less >> (8 * bytes) == 0).unwrap_or(4);
                out.push(low((59 + bytes) << 2));
                for byte in 0..bytes {
                    out.push(low(less >> (8 * byte)));
                }
            }
            out.extend_from_slice(&text[start..start + len]);
        }
        Token::Copy { offset, len } => {
            if (4..=11).contains(&len) && offset < 2048 {
                out.push(low(0b01 | ((len - 4) << 2) | ((offset >> 8) << 5)));
                out.push(low(offset));
            } else if offset < 65536 {
                out.push(low(0b10 | ((len - 1) << 2)));
                out.push(low(offset));
                out.push(low(offset >> 8));
            } else {
                out.push(low(0b11 | ((len - 1) << 2)));
                for byte in 0..4 {
                    out.push(low(offset >> (8 * byte)));
                }
            }
        }
    }
}

/// How many bytes `token` takes as a Snappy element.
fn cost(token: Token, text: &[u8]) -> usize {
    let mut out = Vec::new();
    element(token, text, &mut out);
    out.len()
}

/// The Snappy block of `text` cut into `tokens`.
fn block_of(text: &[u8], tokens: &[Token]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(text.len(), &mut out);
    for token in tokens {
        element(*token, text, &mut out);
    }
    out
}

/// `text` as a Snappy block.
fn compress(text: &[u8]) -> Vec<u8> {
    block_of(text, &parse(text))
}

/// What a part of a Snappy block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The length of the output, at the start of the block.
    Preamble,
    Literal,
    /// A copy whose offset is 3 bits of the tag and one more byte.
    Copy1,
    /// A copy whose offset is two bytes.
    Copy2,
    /// A copy whose offset is four bytes.
    Copy4,
}

/// One part of a Snappy block, as a decoder met it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part {
    /// Where its bytes are in the block: from `from` up to `to`.
    from: usize,
    to: usize,
    kind: Kind,
    /// The bytes it adds to the output; for the preamble, the length it
    /// announces.
    len: usize,
    /// How far back a copy reads.
    offset: usize,
    /// The length of the output before it.
    before: usize,
}

impl Part {
    fn copies(self) -> bool {
        matches!(self.kind, Kind::Copy1 | Kind::Copy2 | Kind::Copy4)
    }

    /// A copy that reads bytes it is itself writing.
    fn overlaps(self) -> bool {
        self.copies() && self.len > self.offset
    }
}

/// Why a block cannot be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flaw {
    /// The block ends in the middle of a part.
    Truncated,
    /// A copy with an offset of zero.
    ZeroOffset,
    /// A copy that reaches back past the start of the output.
    BeforeStart,
    /// The output is not as long as the preamble says.
    WrongLength,
}

/// A block being read from its start.
#[derive(Debug)]
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Flaw> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(Flaw::Truncated)?;
        let taken = &self.bytes[self.at..end];
        self.at = end;
        Ok(taken)
    }

    fn byte(&mut self) -> Result<usize, Flaw> {
        Ok(usize::from(self.take(1)?[0]))
    }

    /// A little-endian number of `count` bytes.
    fn number(&mut self, count: usize) -> Result<usize, Flaw> {
        Ok(self
            .take(count)?
            .iter()
            .rev()
            .fold(0, |sum, byte| (sum << 8) | usize::from(*byte)))
    }
}

/// Decodes a Snappy block: its parts in order, and the output.
fn decode(block: &[u8]) -> Result<(Vec<Part>, Vec<u8>), Flaw> {
    let mut reader = Reader {
        bytes: block,
        at: 0,
    };
    // The preamble: the length of the output, in at most 5 bytes.
    let (mut total, mut shift) = (0, 0);
    loop {
        let byte = reader.byte()?;
        total |= (byte & 0x7F) << shift;
        shift += 7;
        if byte & 0x80 == 0 {
            break;
        }
        if shift >= 35 {
            return Err(Flaw::WrongLength);
        }
    }
    let mut parts = vec![Part {
        from: 0,
        to: reader.at,
        kind: Kind::Preamble,
        len: total,
        offset: 0,
        before: 0,
    }];
    let mut out: Vec<u8> = Vec::new();
    while reader.at < block.len() {
        let from = reader.at;
        let tag = reader.byte()?;
        let high = tag >> 2;
        let (kind, len, offset) = match tag & 0b11 {
            0b00 if high < 60 => (Kind::Literal, high + 1, 0),
            0b00 => (Kind::Literal, reader.number(high - 59)? + 1, 0),
            0b01 => (
                Kind::Copy1,
                (high & 0b111) + 4,
                ((tag >> 5) << 8) | reader.byte()?,
            ),
            0b10 => (Kind::Copy2, high + 1, reader.number(2)?),
            _ => (Kind::Copy4, high + 1, reader.number(4)?),
        };
        let before = out.len();
        if before + len > total {
            return Err(Flaw::WrongLength);
        }
        if kind == Kind::Literal {
            out.extend_from_slice(reader.take(len)?);
        } else if offset == 0 {
            return Err(Flaw::ZeroOffset);
        } else if offset > before {
            return Err(Flaw::BeforeStart);
        } else {
            // Byte by byte: when the copy is longer than its offset it
            // reads what it has just written.
            for i in 0..len {
                out.push(out[before - offset + i]);
            }
        }
        parts.push(Part {
            from,
            to: reader.at,
            kind,
            len,
            offset,
            before,
        });
    }
    if out.len() != total {
        return Err(Flaw::WrongLength);
    }
    Ok((parts, out))
}

// An LZ77 encoder stepped over a short text.

/// The longest text the encoder's figure holds: one row of cells.
const LZ_ROOM: usize = 24;
/// The texts it offers.
const LZ_TEXTS: [&str; 4] = [
    "Utrecht Centraal Utrecht",
    "Amsterdam Zuid Amsterdam",
    "abcdefghijklmnopqrstuvwx",
    "",
];
/// The letters that can be added to its text.
const LZ_KEYS: [u8; 6] = *b"abcdef";
/// The most tokens its table lists.
const LZ_ROWS: usize = 8;

/// A greedy LZ77 encoder on a text of at most [`LZ_ROOM`] bytes, one
/// token at a time.
#[derive(Clone, Debug)]
pub struct Lz {
    text: Vec<u8>,
    tokens: Vec<Token>,
    /// How many of the tokens the encoder has written.
    shown: usize,
}

impl Lz {
    /// `text` is the text to start from (printable ASCII, at most 24
    /// bytes); `done` starts with every token written.
    pub fn new(spec: &FigureSpec) -> Self {
        let text: Vec<u8> = spec
            .text("text", LZ_TEXTS[0])
            .bytes()
            .filter(|byte| byte.is_ascii_graphic() || *byte == b' ')
            .take(LZ_ROOM)
            .collect();
        let mut me = Self {
            text: Vec::new(),
            tokens: Vec::new(),
            shown: 0,
        };
        me.retext(text, spec.flag("done"));
        me
    }

    /// Takes a new text, with all of its tokens written or none.
    fn retext(&mut self, text: Vec<u8>, done: bool) {
        self.tokens = parse(&text);
        self.text = text;
        self.shown = if done { self.tokens.len() } else { 0 };
    }

    fn done(&self) -> bool {
        self.shown == self.tokens.len()
    }

    /// The bytes of the text that the written tokens cover.
    fn passed(&self) -> usize {
        self.tokens[..self.shown].iter().map(|t| t.len()).sum()
    }

    fn block(&self) -> Vec<u8> {
        block_of(&self.text, &self.tokens)
    }

    fn overlap(&self) -> bool {
        self.tokens.iter().any(|token| token.overlaps())
    }

    /// A token in words.
    fn names(&self, token: Token, start: usize) -> String {
        match token {
            Token::Literal { len, .. } => {
                format!("literal \"{}\"", spelt(&self.text[start..start + len]))
            }
            Token::Copy { offset, len } => format!("copy {len} bytes from {offset} back"),
        }
    }
}

impl Figure for Lz {
    fn size(&self) -> (u32, u32) {
        (400, 326)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const CELL: f64 = 16.0;
        const TOP: f64 = 22.0;
        let mut svg = Svg::new();
        let n = self.text.len();
        let head = if n == 0 {
            "an empty text: add a letter with the keys below".to_owned()
        } else if self.shown == 0 {
            format!(
                "the text: {}, none of them encoded yet",
                counted(n, "byte", "bytes")
            )
        } else {
            format!(
                "the text: {}; the encoder has passed {}, its window",
                counted(n, "byte", "bytes"),
                self.passed()
            )
        };
        svg.text((LEFT, 14.0), "lf-small lf-muted", &head);
        // Which written token each byte went into, and where each starts.
        let mut owner: Vec<Option<usize>> = vec![None; LZ_ROOM];
        let mut starts = Vec::new();
        let mut at = 0;
        for (i, token) in self.tokens.iter().enumerate() {
            starts.push(at);
            if i < self.shown {
                for slot in &mut owner[at..at + token.len()] {
                    *slot = Some(i);
                }
            }
            at += token.len();
        }
        let last = self.shown.checked_sub(1);
        for (i, owned) in owner.iter().enumerate() {
            let x = LEFT + CELL * i as f64;
            let kind = match owned.map(|token| self.tokens[token]) {
                _ if i >= n => "lf-soft",
                None => "lf-box",
                Some(Token::Literal { .. }) => "lf-c1",
                Some(Token::Copy { .. }) => "lf-c2",
            };
            let class = if owned.is_some() && *owned == last {
                format!("{kind} lf-flash")
            } else {
                kind.to_owned()
            };
            svg.rect((x + 0.5, TOP, CELL - 1.0, 26.0), 2.0, &class);
            if let Some(byte) = self.text.get(i) {
                svg.text(
                    (x + CELL / 2.0, TOP + 17.5),
                    "lf-mid lf-mono lf-small",
                    &glyph(*byte).to_string(),
                );
            }
        }
        // The token just written: for a copy, where it reads and writes.
        let span = |from: usize, to: usize| {
            (
                LEFT + CELL * from as f64 + 1.5,
                LEFT + CELL * to as f64 - 1.5,
            )
        };
        match last.map(|token| (self.tokens[token], starts[token])) {
            Some((Token::Copy { offset, len }, start)) => {
                let (r1, r2) = span(start - offset, start - offset + len);
                let (w1, w2) = span(start, start + len);
                svg.path(&format!("M{r1} 51 v4 H{r2} v-4"), "lf-none lf-accent-line");
                svg.path(&format!("M{w1} 60 v4 H{w2} v-4"), "lf-none lf-good-line");
                svg.text(
                    (LEFT, 80.0),
                    "lf-small",
                    "upper bracket: where the copy reads",
                );
                svg.text(
                    (LEFT, 95.0),
                    "lf-small",
                    if len > offset {
                        "lower bracket: where it writes (the two overlap)"
                    } else {
                        "lower bracket: where it writes"
                    },
                );
            }
            Some((Token::Literal { .. }, _)) => {
                svg.text(
                    (LEFT, 80.0),
                    "lf-small",
                    "a literal: no match of 4 bytes or more starts in it",
                );
            }
            None if n > 0 => {
                svg.text(
                    (LEFT, 80.0),
                    "lf-small",
                    "press Next token: the encoder starts at the first byte",
                );
            }
            None => {}
        }
        // What has been written, and what each token costs.
        svg.text((LEFT, 113.0), "lf-tiny lf-muted", "what the encoder writes");
        svg.text((330.0, 113.0), "lf-end lf-tiny lf-muted", "bytes in");
        svg.text((392.0, 113.0), "lf-end lf-tiny lf-muted", "bytes out");
        svg.text(
            (LEFT + 14.0, 128.0),
            "lf-mono lf-small",
            &format!("the length, {n}, as a varint"),
        );
        svg.text((392.0, 128.0), "lf-end lf-mono lf-small", "1");
        let listed = if self.shown > LZ_ROWS {
            LZ_ROWS - 1
        } else {
            self.shown
        };
        for (i, token) in self.tokens.iter().take(listed).enumerate() {
            let y = 143.0 + 15.0 * i as f64;
            let class = if Some(i) == last {
                "lf-mono lf-small lf-bold"
            } else {
                "lf-mono lf-small"
            };
            svg.rect(
                (LEFT, y - 8.5, 9.0, 9.0),
                2.0,
                if matches!(token, Token::Literal { .. }) {
                    "lf-c1"
                } else {
                    "lf-c2"
                },
            );
            svg.text((LEFT + 14.0, y), class, &self.names(*token, starts[i]));
            svg.text(
                (330.0, y),
                "lf-end lf-mono lf-small",
                &token.len().to_string(),
            );
            svg.text(
                (392.0, y),
                "lf-end lf-mono lf-small",
                &cost(*token, &self.text).to_string(),
            );
        }
        if listed < self.shown {
            svg.text(
                (LEFT + 14.0, 143.0 + 15.0 * listed as f64),
                "lf-small lf-muted",
                &format!("and {} more tokens", self.shown - listed),
            );
        }
        let out = self.block().len();
        let total = if n == 0 {
            "0 bytes in → 1 byte out: the length alone".to_owned()
        } else if !self.done() {
            format!("{} of {n} bytes encoded so far", self.passed())
        } else {
            format!(
                "{} in → {} out: {}",
                counted(n, "byte", "bytes"),
                counted(out, "byte", "bytes"),
                match out.cmp(&n) {
                    std::cmp::Ordering::Less => format!("{} saved", n - out),
                    std::cmp::Ordering::Equal => "the same size".to_owned(),
                    std::cmp::Ordering::Greater => format!("{} more than the text", out - n),
                }
            )
        };
        svg.text(
            (200.0, 270.0),
            if self.done() {
                "lf-mid lf-bold"
            } else {
                "lf-mid"
            },
            &total,
        );
        svg.text(
            (LEFT, 286.0),
            "lf-tiny lf-muted",
            if n < LZ_ROOM {
                "add a byte to the text:"
            } else {
                "the text is full: delete a byte to add another"
            },
        );
        for (i, key) in LZ_KEYS.iter().enumerate() {
            let x = LEFT + 64.0 * i as f64;
            let letter = char::from(*key);
            svg.hit(
                &format!("key:{letter}"),
                &format!("Add the letter {letter}"),
                |s| {
                    s.rect((x, 292.0, 60.0, 28.0), 5.0, "lf-bit");
                    s.text((x + 30.0, 312.0), "lf-mid lf-digit", &letter.to_string());
                },
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let preset = LZ_TEXTS
            .iter()
            .position(|text| text.as_bytes() == self.text.as_slice());
        vec![
            pick(
                "text",
                "Text",
                &["Utrecht", "Amsterdam", "No repeats", "Empty"],
                preset.unwrap_or(usize::MAX),
            ),
            button(
                "step",
                if self.done() && !self.tokens.is_empty() {
                    "Encode again from the start"
                } else {
                    "Next token"
                },
                !self.tokens.is_empty(),
            ),
            button("delete", "Delete the last byte", !self.text.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(preset) = action.picked("text") {
            let text = LZ_TEXTS[preset.min(LZ_TEXTS.len() - 1)];
            self.retext(text.as_bytes().to_vec(), false);
        }
        match action.pressed() {
            Some("step") if self.done() => self.shown = 0,
            Some("step") => self.shown += 1,
            Some("delete") if !self.text.is_empty() => {
                let mut text = self.text.clone();
                text.pop();
                self.retext(text, true);
            }
            _ => {}
        }
        if let Some(key) = action.hit("key:").and_then(|key| key.bytes().next())
            && LZ_KEYS.contains(&key)
            && self.text.len() < LZ_ROOM
        {
            let mut text = self.text.clone();
            text.push(key);
            self.retext(text, true);
        }
    }

    fn readout(&self) -> String {
        let n = self.text.len();
        if n == 0 {
            return "The text is empty: its block is 1 byte, the length 0.".to_owned();
        }
        if self.shown == 0 {
            return format!(
                "The text is {}, and the encoder has not started.",
                counted(n, "byte", "bytes")
            );
        }
        let mut at = 0;
        let mut last = String::new();
        for token in &self.tokens[..self.shown] {
            last = self.names(*token, at);
            at += token.len();
        }
        if !self.done() {
            return format!(
                "The encoder has written {} of {} and passed {at} of {n} bytes; the last one is: {last}.",
                self.shown,
                counted(self.tokens.len(), "token", "tokens"),
            );
        }
        let out = self.block().len();
        let copies = self
            .tokens
            .iter()
            .filter(|token| matches!(token, Token::Copy { .. }))
            .count();
        let overlapping = self.tokens.iter().filter(|t| t.overlaps()).count();
        format!(
            "{} leave as {} ({} and {}) in a block of {}, {}{}.",
            counted(n, "byte", "bytes"),
            counted(self.tokens.len(), "token", "tokens"),
            counted(self.tokens.len() - copies, "literal", "literals"),
            counted(copies, "copy", "copies"),
            counted(out, "byte", "bytes"),
            match out.cmp(&n) {
                std::cmp::Ordering::Less => format!("{} fewer", n - out),
                std::cmp::Ordering::Equal => "the same size".to_owned(),
                std::cmp::Ordering::Greater => format!("{} more", out - n),
            },
            match overlapping {
                0 => String::new(),
                1 => "; 1 copy overlaps itself".to_owned(),
                more => format!("; {more} copies overlap themselves"),
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let out = self.block().len();
        all_wanted(goal, |key, want| match key {
            "len" => want.parse() == Ok(self.text.len()),
            "len_min" => want.parse().is_ok_and(|w: usize| self.text.len() >= w),
            "tokens" => want.parse() == Ok(self.tokens.len()),
            "overlap" => (want == "1") == self.overlap(),
            "out" => want.parse() == Ok(out),
            "out_max" => want.parse().is_ok_and(|w: usize| out <= w),
            "done" => (want == "1") == (self.done() && !self.tokens.is_empty()),
            _ => false,
        })
    }
}

// A Snappy block, decoded part by part.

/// The texts whose blocks the decoder's figure offers. The first is the
/// example of Snappy's format description.
const BLOCK_TEXTS: [&str; 3] = [
    "xababab",
    "Leiden Leiden Leiden Delft Delft",
    "Utrecht Centraal, Utrecht Overvecht",
];

/// A Snappy block made by this file's encoder, decoded one part at a time.
#[derive(Clone, Debug)]
pub struct Unpack {
    /// Which of [`BLOCK_TEXTS`].
    text: usize,
    block: Vec<u8>,
    parts: Vec<Part>,
    out: Vec<u8>,
    /// How many parts have been decoded.
    at: usize,
}

impl Unpack {
    /// `text` is which block (0, 1 or 2) and `at` how many of its parts
    /// are decoded at the start.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            text: 0,
            block: Vec::new(),
            parts: Vec::new(),
            out: Vec::new(),
            at: 0,
        };
        me.load(usize::try_from(spec.whole("text", 0)).unwrap_or(0));
        me.at = usize::try_from(spec.whole("at", 0))
            .unwrap_or(0)
            .min(me.parts.len());
        me
    }

    fn load(&mut self, text: usize) {
        self.text = text.min(BLOCK_TEXTS.len() - 1);
        self.block = compress(BLOCK_TEXTS[self.text].as_bytes());
        (self.parts, self.out) = decode(&self.block).unwrap_or_default();
        self.at = 0;
    }

    /// The part decoded last.
    fn current(&self) -> Option<Part> {
        self.at
            .checked_sub(1)
            .and_then(|i| self.parts.get(i))
            .copied()
    }

    /// How many bytes of the output have been written.
    fn written(&self) -> usize {
        match self.current() {
            Some(part) if part.kind != Kind::Preamble => part.before + part.len,
            _ => 0,
        }
    }

    fn done(&self) -> bool {
        self.at == self.parts.len()
    }

    /// The groups of bits in a part's first byte: the highest and the
    /// lowest bit of each, and what it holds.
    fn fields(&self, part: Part) -> Vec<(u32, u32, String)> {
        let first = self.block[part.from];
        let high = first >> 2;
        match part.kind {
            Kind::Preamble => vec![
                (
                    7,
                    7,
                    if first & 0x80 == 0 { "last" } else { "more" }.to_owned(),
                ),
                (
                    6,
                    0,
                    format!("the low 7 bits of the length: {}", first & 0x7F),
                ),
            ],
            Kind::Literal if high < 60 => vec![
                (7, 2, format!("length − 1 = {high}")),
                (1, 0, "00: literal".to_owned()),
            ],
            Kind::Literal => vec![
                (
                    7,
                    2,
                    format!("{high}: length − 1 is in the next {}", high - 59),
                ),
                (1, 0, "00: literal".to_owned()),
            ],
            Kind::Copy1 => vec![
                (7, 5, format!("offset ÷ 256 = {}", first >> 5)),
                (4, 2, format!("length − 4 = {}", high & 0b111)),
                (1, 0, "01: copy".to_owned()),
            ],
            Kind::Copy2 => vec![
                (7, 2, format!("length − 1 = {high}")),
                (1, 0, "10: copy".to_owned()),
            ],
            Kind::Copy4 => vec![
                (7, 2, format!("length − 1 = {high}")),
                (1, 0, "11: copy".to_owned()),
            ],
        }
    }

    /// What a part does, and the arithmetic that says so.
    fn says(&self, part: Part) -> (String, String) {
        let bytes = &self.block[part.from..part.to];
        let copy = format!(
            "copy {} bytes from {} back{}",
            part.len,
            part.offset,
            if part.overlaps() {
                ": it overlaps itself"
            } else {
                ""
            }
        );
        match part.kind {
            Kind::Preamble => (
                format!("the output will be {}", counted(part.len, "byte", "bytes")),
                if bytes.len() == 1 {
                    format!(
                        "the length as a varint: one byte, because {} is under 128",
                        part.len
                    )
                } else {
                    format!("the length as a varint of {} bytes", bytes.len())
                },
            ),
            Kind::Literal => (
                format!(
                    "literal of {}: \"{}\"",
                    counted(part.len, "byte", "bytes"),
                    spelt(&self.out[part.before..part.before + part.len])
                ),
                format!(
                    "the {} after the tag go to the output as they are",
                    counted(part.len, "byte", "bytes")
                ),
            ),
            Kind::Copy1 => (
                copy,
                format!(
                    "offset = {} × 256 + 0x{:02X} = {}, from the tag and the next byte",
                    bytes[0] >> 5,
                    bytes[1],
                    part.offset
                ),
            ),
            Kind::Copy2 => (
                copy,
                format!(
                    "offset = 0x{:02X}{:02X} = {}: the next two bytes, low byte first",
                    bytes[2], bytes[1], part.offset
                ),
            ),
            Kind::Copy4 => (
                copy,
                format!(
                    "offset = {}: the next four bytes, low byte first",
                    part.offset
                ),
            ),
        }
    }
}

impl Figure for Unpack {
    fn size(&self) -> (u32, u32) {
        (400, 286)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let current = self.current();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "the block: {} bytes in hex; each element's tag is bold",
                self.block.len()
            ),
        );
        for (i, byte) in self.block.iter().enumerate() {
            let (x, y) = (8.0 + 24.0 * (i % 16) as f64, 20.0 + 24.0 * (i / 16) as f64);
            let part = self.parts.iter().position(|p| (p.from..p.to).contains(&i));
            let kind = match part.filter(|p| *p < self.at).map(|p| self.parts[p].kind) {
                Some(Kind::Preamble) => "lf-c4",
                Some(Kind::Literal) => "lf-c1",
                Some(_) => "lf-c2",
                None => "lf-box",
            };
            let class = if part.is_some() && part == self.at.checked_sub(1) {
                format!("{kind} lf-flash")
            } else {
                kind.to_owned()
            };
            svg.rect((x + 0.5, y, 23.0, 22.0), 2.0, &class);
            let tag = part.is_some_and(|p| p > 0 && self.parts[p].from == i);
            svg.text(
                (x + 12.0, y + 15.5),
                if tag {
                    "lf-mid lf-mono lf-small lf-bold"
                } else {
                    "lf-mid lf-mono lf-small"
                },
                &format!("{byte:02X}"),
            );
        }
        // The first byte of the part just decoded, in bits.
        if let Some(part) = current {
            let first = self.block[part.from];
            svg.text(
                (8.0, 84.0),
                "lf-small lf-muted",
                &format!("its first byte, 0x{first:02X}, in bits, bit 7 on the left"),
            );
            for bit in 0..8_u32 {
                let x = 24.0 + 44.0 * f64::from(7 - bit);
                svg.rect((x + 1.0, 90.0, 42.0, 26.0), 3.0, "lf-box");
                svg.text(
                    (x + 22.0, 110.0),
                    "lf-mid lf-digit",
                    if first >> bit & 1 == 1 { "1" } else { "0" },
                );
            }
            for (high, low, label) in self.fields(part) {
                let x1 = 24.0 + 44.0 * f64::from(7 - high) + 4.0;
                let x2 = 24.0 + 44.0 * f64::from(8 - low) - 4.0;
                svg.path(&format!("M{x1} 119 v4 H{x2} v-4"), "lf-none lf-line");
                svg.text(((x1 + x2) / 2.0, 137.0), "lf-mid lf-small", &label);
            }
            let (main, detail) = self.says(part);
            svg.text((200.0, 160.0), "lf-mid lf-bold", &main);
            svg.text((200.0, 176.0), "lf-mid lf-small lf-muted", &detail);
        } else {
            svg.text(
                (200.0, 112.0),
                "lf-mid",
                "nothing is decoded yet: a block starts with its length",
            );
            svg.text(
                (200.0, 132.0),
                "lf-mid lf-small lf-muted",
                "press Next part",
            );
        }
        // The output so far.
        let total = self.parts.first().map_or(0, |part| part.len);
        let written = self.written();
        let Some(part) = current else {
            svg.text((8.0, 198.0), "lf-small lf-muted", "the output: not started");
            return svg.done();
        };
        svg.text(
            (8.0, 198.0),
            "lf-small lf-muted",
            &format!("the output: {written} of {total} bytes written"),
        );
        let place = |i: usize| (8.0 + 19.2 * (i % 20) as f64, 210.0 + 30.0 * (i / 20) as f64);
        for i in 0..total {
            let (x, y) = place(i);
            let by = self.parts[1..self.at]
                .iter()
                .find(|p| (p.before..p.before + p.len).contains(&i));
            let kind = match by.map(|p| p.kind) {
                Some(Kind::Literal) => "lf-c1",
                Some(_) => "lf-c2",
                None => "lf-box",
            };
            let class = if by.is_some_and(|p| *p == part) {
                format!("{kind} lf-flash")
            } else {
                kind.to_owned()
            };
            svg.rect((x + 0.5, y, 18.2, 20.0), 2.0, &class);
            if i < written {
                svg.text(
                    (x + 9.6, y + 14.5),
                    "lf-mid lf-mono lf-small",
                    &glyph(self.out[i]).to_string(),
                );
            }
        }
        if part.copies() {
            // Where the copy read, row by row.
            let (from, to) = (
                part.before - part.offset,
                part.before - part.offset + part.len,
            );
            let mut start = from;
            while start < to {
                let end = to.min((start / 20 + 1) * 20);
                let (x1, y) = place(start);
                let x2 = place(end - 1).0 + 19.2;
                svg.path(
                    &format!("M{} {} v-3 H{} v3", x1 + 1.5, y - 2.0, x2 - 1.5),
                    "lf-none lf-accent-line",
                );
                start = end;
            }
        }
        svg.text(
            (8.0, 278.0),
            "lf-small",
            &match part.kind {
                Kind::Preamble => format!(
                    "a decoder can reserve all {} before the first element",
                    counted(total, "byte", "bytes")
                ),
                Kind::Literal => "outlined: the bytes this literal wrote".to_owned(),
                _ => "outlined: what this copy wrote · bracket above: where it read".to_owned(),
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "text",
                "Block",
                &["xababab", "Leiden", "Utrecht"],
                self.text,
            ),
            button(
                "step",
                if self.done() {
                    "Start again"
                } else {
                    "Next part"
                },
                true,
            ),
            button("back", "One part back", self.at > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(text) = action.picked("text") {
            self.load(text);
        }
        match action.pressed() {
            Some("step") if self.done() => self.at = 0,
            Some("step") => self.at += 1,
            Some("back") => self.at = self.at.saturating_sub(1),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let Some(part) = self.current() else {
            return format!(
                "A Snappy block of {} bytes in {}; nothing is decoded yet.",
                self.block.len(),
                counted(self.parts.len(), "part", "parts")
            );
        };
        let bytes = hex(&self.block[part.from..part.to.min(part.from + 4)]);
        let more = if part.to - part.from > 4 { " …" } else { "" };
        let total = self.parts.first().map_or(0, |p| p.len);
        let what = match part.kind {
            Kind::Preamble => {
                return format!(
                    "Part 1 of {}, the byte {bytes}: the output will be {}.",
                    self.parts.len(),
                    counted(total, "byte", "bytes")
                );
            }
            Kind::Literal => format!("a literal of {}", counted(part.len, "byte", "bytes")),
            _ => format!(
                "a copy of {} from {} back{}",
                counted(part.len, "byte", "bytes"),
                part.offset,
                if part.overlaps() {
                    ", which overlaps itself"
                } else {
                    ""
                }
            ),
        };
        format!(
            "Part {} of {}, the bytes {bytes}{more}: {what}; the output is now {} of {total} bytes.",
            self.at,
            self.parts.len(),
            self.written()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let current = self.current();
        all_wanted(goal, |key, want| match key {
            "text" => want.parse() == Ok(self.text),
            "at" => want.parse() == Ok(self.at),
            "overlap" => (want == "1") == current.is_some_and(Part::overlaps),
            "kind" => current.is_some_and(|part| {
                want == match part.kind {
                    Kind::Preamble => "preamble",
                    Kind::Literal => "literal",
                    Kind::Copy1 => "copy1",
                    Kind::Copy2 => "copy2",
                    Kind::Copy4 => "copy4",
                }
            }),
            "out" => want.parse() == Ok(self.written()),
            "done" => (want == "1") == self.done(),
            _ => false,
        })
    }
}

// The entropy of four shares, and a Huffman code for them.

/// The four values of `card_type`.
const CARDS: [&str; 4] = ["adult", "student", "child", "senior"];
/// The most parts of the rows one value can be given.
const MAX_PARTS: u32 = 20;
/// The figure sizes this many values.
const MILLION: f64 = 1_000_000.0;

/// The entropy of symbols with these weights, in bits a symbol.
fn entropy(weights: &[u32]) -> f64 {
    let total = f64::from(weights.iter().sum::<u32>());
    weights
        .iter()
        .filter(|weight| **weight > 0)
        .map(|weight| {
            let p = f64::from(*weight) / total;
            -p * p.log2()
        })
        .sum()
}

/// The lengths of a Huffman code for symbols with these weights: the two
/// lightest trees are joined until one is left, and a symbol's length is
/// the number of joins it was part of.
fn huffman_lengths(weights: &[u32]) -> Vec<u32> {
    let mut lengths = vec![0; weights.len()];
    let mut trees: Vec<(u32, Vec<usize>)> = weights
        .iter()
        .enumerate()
        .map(|(symbol, weight)| (*weight, vec![symbol]))
        .collect();
    while trees.len() > 1 {
        // Heaviest first; the sort keeps the order of equal weights.
        trees.sort_by_key(|tree| std::cmp::Reverse(tree.0));
        let (Some((w1, mut joined)), Some((w2, other))) = (trees.pop(), trees.pop()) else {
            break;
        };
        joined.extend(other);
        for symbol in &joined {
            lengths[*symbol] += 1;
        }
        trees.push((w1 + w2, joined));
    }
    lengths
}

/// The canonical codes of these lengths: shorter codes first, and symbols
/// of one length in their own order, each code one more than the last.
fn canonical(lengths: &[u32]) -> Vec<String> {
    let mut order: Vec<usize> = (0..lengths.len()).collect();
    order.sort_by_key(|symbol| (lengths[*symbol], *symbol));
    let mut codes = vec![String::new(); lengths.len()];
    let mut code = 0_u32;
    let mut last = 0;
    for symbol in order {
        let len = lengths[symbol];
        if last > 0 {
            code = (code + 1) << (len - last);
        }
        codes[symbol] = format!("{code:0width$b}", width = len as usize);
        last = len;
    }
    codes
}

/// Four values with shares to set, their entropy, and a Huffman code.
#[derive(Clone, Debug)]
pub struct Entropy {
    /// How many parts of the rows each value has.
    parts: [u32; 4],
}

impl Entropy {
    /// `p0` to `p3` are the parts of the four values (1 to 20).
    pub fn new(spec: &FigureSpec) -> Self {
        let part = |name: &str, default: i64| {
            u32::try_from(spec.whole(name, default).clamp(1, i64::from(MAX_PARTS))).unwrap_or(1)
        };
        Self {
            parts: [part("p0", 7), part("p1", 1), part("p2", 1), part("p3", 1)],
        }
    }

    fn total(&self) -> u32 {
        self.parts.iter().sum()
    }

    fn share(&self, i: usize) -> f64 {
        f64::from(self.parts[i]) / f64::from(self.total())
    }

    fn entropy(&self) -> f64 {
        entropy(&self.parts)
    }

    fn lengths(&self) -> Vec<u32> {
        huffman_lengths(&self.parts)
    }

    /// The average length of the Huffman code, in bits a value.
    fn huffman(&self) -> f64 {
        let bits: u32 = self
            .lengths()
            .iter()
            .zip(self.parts)
            .map(|(length, parts)| length * parts)
            .sum();
        f64::from(bits) / f64::from(self.total())
    }

    /// The mean size of a value as a plain string: a 4-byte length and
    /// the text.
    fn plain(&self) -> f64 {
        (0..4)
            .map(|i| self.share(i) * (4 + CARDS[i].len()) as f64)
            .sum()
    }

    fn percent(&self, i: usize) -> String {
        format!("{}%", tidy(100.0 * self.share(i), 1))
    }
}

impl Figure for Entropy {
    fn size(&self) -> (u32, u32) {
        (400, 288)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let codes = canonical(&self.lengths());
        svg.text((8.0, 13.0), "lf-tiny lf-muted", "value");
        svg.text((84.0, 13.0), "lf-tiny lf-muted", "share of the rows");
        svg.text((300.0, 13.0), "lf-end lf-tiny lf-muted", "worth, log₂(1/p)");
        svg.text((392.0, 13.0), "lf-end lf-tiny lf-muted", "Huffman code");
        for (i, name) in CARDS.iter().enumerate() {
            let y = 20.0 + 30.0 * i as f64;
            let share = self.share(i);
            svg.text((8.0, y + 18.0), "lf-small", name);
            svg.rect(
                (84.0, y + 6.0, 130.0 * share, 16.0),
                2.0,
                ["lf-c1", "lf-c2", "lf-c3", "lf-c4"][i],
            );
            svg.text(
                (84.0 + 130.0 * share + 5.0, y + 18.0),
                "lf-small",
                &self.percent(i),
            );
            svg.text(
                (300.0, y + 18.0),
                "lf-end lf-small",
                &format!("{} bits", tidy(-share.log2(), 2)),
            );
            svg.text((392.0, y + 18.0), "lf-end lf-mono", &codes[i]);
        }
        svg.line((8.0, 146.0), (392.0, 146.0), "lf-rule");
        svg.text((8.0, 162.0), "lf-tiny lf-muted", "bits a value, on average");
        svg.text(
            (392.0, 162.0),
            "lf-end lf-tiny lf-muted",
            "a million values",
        );
        let (h, huffman) = (self.entropy(), self.huffman());
        let rows = [
            ("fixed width", 2.0, "lf-c5"),
            ("Huffman code", huffman, "lf-c6"),
            ("entropy H", h, "lf-fill-good"),
        ];
        for (i, (name, bits, class)) in rows.into_iter().enumerate() {
            let y = 170.0 + 26.0 * i as f64;
            svg.text((8.0, y + 12.5), "lf-small", name);
            svg.rect((92.0, y, 80.0 * bits, 16.0), 2.0, class);
            svg.text(
                (92.0 + 80.0 * bits + 5.0, y + 12.5),
                "lf-small lf-bold",
                &tidy(bits, 3),
            );
            svg.text(
                (392.0, y + 12.5),
                "lf-end lf-small",
                &format!("{} bytes", grouped(whole(bits * MILLION / 8.0))),
            );
        }
        svg.text(
            (8.0, 260.0),
            "lf-small lf-muted",
            &format!(
                "as plain strings, a 4-byte length and the text: {} bytes",
                grouped(whole(self.plain() * MILLION))
            ),
        );
        let gap = huffman - h;
        let (class, remark) = if h < 1.0 {
            (
                "lf-small lf-warn",
                "H is under 1 bit; a Huffman code still spends 1 or more a value".to_owned(),
            )
        } else if gap < 1e-9 {
            (
                "lf-small lf-good",
                "the Huffman code meets the entropy: every share is a power of 1/2".to_owned(),
            )
        } else {
            (
                "lf-small",
                format!(
                    "whole bits cost the Huffman code {} bits a value over H",
                    tidy(gap, 3)
                ),
            )
        };
        svg.text((8.0, 279.0), class, &remark);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        const IDS: [&str; 4] = ["p0", "p1", "p2", "p3"];
        (0..4)
            .map(|i| {
                slider(
                    IDS[i],
                    CARDS[i],
                    (1.0, f64::from(MAX_PARTS), 1.0),
                    f64::from(self.parts[i]),
                    format!(
                        "{}, {}",
                        counted(self.parts[i] as usize, "part", "parts"),
                        self.percent(i)
                    ),
                )
            })
            .collect()
    }

    fn act(&mut self, action: &Action) {
        for (i, id) in ["p0", "p1", "p2", "p3"].into_iter().enumerate() {
            if let Some(value) = action.set(id) {
                self.parts[i] = u32::try_from(stop(value, 1, MAX_PARTS as usize)).unwrap_or(1);
            }
        }
    }

    fn readout(&self) -> String {
        let (h, huffman) = (self.entropy(), self.huffman());
        let lengths: Vec<String> = self.lengths().iter().map(u32::to_string).collect();
        format!(
            "With shares of {}, {}, {} and {} the entropy is {} bits a value; a Huffman code with lengths {} spends {} and a fixed width 2, so a million values take {}, {} and {} bytes.",
            self.percent(0),
            self.percent(1),
            self.percent(2),
            self.percent(3),
            tidy(h, 3),
            lengths.join(", "),
            tidy(huffman, 3),
            grouped(whole(h * MILLION / 8.0)),
            grouped(whole(huffman * MILLION / 8.0)),
            grouped(250_000),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let h = self.entropy();
        all_wanted(goal, |key, want| match key {
            "h_below" => want.parse().is_ok_and(|w: f64| h < w),
            "h_above" => want.parse().is_ok_and(|w: f64| h > w),
            "lengths" => {
                want == self
                    .lengths()
                    .iter()
                    .map(u32::to_string)
                    .collect::<String>()
            }
            "parts" => {
                want == self
                    .parts
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            }
            _ => false,
        })
    }
}

// A scan through a codec, against the storage under it.

/// A codec's row in the Zstandard README's table (zstd 1.5.7; lzbench on
/// the Silesia corpus, Core i7-9700K at 4.9 GHz): its ratio, and the MB of
/// uncompressed data it compresses and decompresses in a second.
#[derive(Clone, Copy, Debug)]
struct Codec {
    /// Its name in a figure's parameters and goals.
    key: &'static str,
    /// Its name with the level.
    name: &'static str,
    /// Its row as the README names it.
    row: &'static str,
    ratio: f64,
    compress: u32,
    decompress: u32,
}

const CODECS: [Codec; 4] = [
    Codec {
        key: "zlib",
        name: "zlib -1",
        row: "zlib 1.3.1 -1",
        ratio: 2.743,
        compress: 105,
        decompress: 390,
    },
    Codec {
        key: "snappy",
        name: "Snappy",
        row: "snappy 1.2.1",
        ratio: 2.089,
        compress: 520,
        decompress: 1500,
    },
    Codec {
        key: "lz4",
        name: "LZ4",
        row: "lz4 1.10.0",
        ratio: 2.101,
        compress: 675,
        decompress: 3850,
    },
    Codec {
        key: "zstd",
        name: "zstd -1",
        row: "zstd 1.5.7 -1",
        ratio: 2.896,
        compress: 510,
        decompress: 1550,
    },
];

/// The rates of storage the slider stops at, in MB a second: round ones,
/// and the decompression speed of each codec, where a scan with no codec
/// catches up with it.
const RATES: [u32; 14] = [
    25, 50, 100, 200, 390, 500, 1000, 1500, 1550, 2000, 3000, 3850, 5000, 7000,
];

/// The MB of table a second that one task scans through a codec:
/// whichever is less of what a core decompresses and what storage
/// delivers once it is decompressed.
fn scan_rate(storage: f64, ratio: f64, decompress: f64) -> f64 {
    decompress.min(storage * ratio)
}

/// A rate as it is read: whole from 100 MB/s up, one decimal below.
fn rate_text(rate: f64) -> String {
    if rate >= 100.0 {
        grouped(whole(rate))
    } else {
        tidy(rate, 1)
    }
}

/// One task scanning a table through a codec.
#[derive(Clone, Debug)]
pub struct Scan {
    /// Which of [`RATES`].
    rate: usize,
    /// Which of [`CODECS`].
    codec: usize,
}

impl Scan {
    /// `storage` in MB a second (the nearest stop) and `codec`: `zlib`,
    /// `snappy`, `lz4` or `zstd`.
    pub fn new(spec: &FigureSpec) -> Self {
        let want = u32::try_from(spec.whole("storage", 100).max(0)).unwrap_or(100);
        let codec = spec.text("codec", "snappy");
        Self {
            rate: (0..RATES.len())
                .min_by_key(|i| RATES[*i].abs_diff(want))
                .unwrap_or(2),
            codec: CODECS.iter().position(|c| c.key == codec).unwrap_or(1),
        }
    }

    fn codec(&self) -> Codec {
        CODECS[self.codec]
    }

    fn storage(&self) -> f64 {
        f64::from(RATES[self.rate])
    }

    /// What storage delivers through the codec, in MB of table a second.
    fn fed(&self) -> f64 {
        self.storage() * self.codec().ratio
    }

    fn rate(&self) -> f64 {
        scan_rate(
            self.storage(),
            self.codec().ratio,
            f64::from(self.codec().decompress),
        )
    }

    /// Which stage holds the scan back: `storage`, `cpu` or `both`.
    fn limit(&self) -> &'static str {
        let core = f64::from(self.codec().decompress);
        if self.fed() < core {
            "storage"
        } else if self.fed() > core {
            "cpu"
        } else {
            "both"
        }
    }

    /// The scan through the codec is exactly as fast as with none.
    fn tie(&self) -> bool {
        self.rate() == self.storage()
    }
}

impl Figure for Scan {
    fn size(&self) -> (u32, u32) {
        (400, 264)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let codec = self.codec();
        let (storage, fed, core) = (self.storage(), self.fed(), f64::from(codec.decompress));
        let rate = self.rate();
        // A log scale: 110 units for every factor of ten, from 10 MB/s.
        let wide = |value: f64| 110.0 * (value / 10.0).log10().clamp(0.02, 3.49);
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            "MB of table a second, for one task (log scale)",
        );
        let limit = self.limit();
        let bars = [
            (
                format!("no codec: storage, {} MB/s", rate_text(storage)),
                storage,
                "lf-c1",
                false,
            ),
            (
                format!(
                    "{}: storage, {} × {} = {} MB/s",
                    codec.name,
                    rate_text(storage),
                    codec.ratio,
                    rate_text(fed)
                ),
                fed,
                "lf-c2",
                limit != "cpu",
            ),
            (
                format!(
                    "{}: a core decompresses {} MB/s",
                    codec.name,
                    rate_text(core)
                ),
                core,
                "lf-c2",
                limit != "storage",
            ),
        ];
        for (i, (label, value, class, limits)) in bars.into_iter().enumerate() {
            let y = 24.0 + 40.0 * i as f64;
            let label = if limits {
                format!("{label} · the limit")
            } else {
                label
            };
            svg.text(
                (8.0, y + 12.0),
                if limits {
                    "lf-small lf-bold"
                } else {
                    "lf-small"
                },
                &label,
            );
            svg.rect(
                (8.0, y + 18.0, wide(value), 12.0),
                2.0,
                if limits { "lf-fill-warn" } else { class },
            );
        }
        svg.line((8.0, 140.0), (392.0, 140.0), "lf-rule");
        for (i, tick) in ["10", "100", "1 000", "10 000"].into_iter().enumerate() {
            let x = 8.0 + 110.0 * i as f64;
            svg.line((x, 136.0), (x, 144.0), "lf-line lf-thin");
            svg.text((x + 3.0, 155.0), "lf-tiny lf-muted", tick);
        }
        svg.text(
            (200.0, 180.0),
            "lf-mid lf-bold",
            &format!(
                "through {} the task scans {} MB/s",
                codec.name,
                rate_text(rate),
            ),
        );
        svg.text(
            (200.0, 199.0),
            "lf-mid lf-small",
            &format!(
                "{}: {}",
                match limit {
                    "storage" => "storage is the limit",
                    "cpu" => "the core is the limit",
                    _ => "both are at their limit",
                },
                if self.tie() {
                    "exactly as fast as with no codec".to_owned()
                } else if rate > storage {
                    format!("{} times as fast as with no codec", tidy(rate / storage, 2))
                } else {
                    format!("no codec is {} times as fast", tidy(storage / rate, 2))
                }
            ),
        );
        svg.text(
            (200.0, 220.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "100 GB of table: a {} GB file, read in {} s against {} s",
                tidy(100.0 / codec.ratio, 1),
                grouped(whole(100_000.0 / rate)),
                grouped(whole(100_000.0 / storage)),
            ),
        );
        svg.text(
            (200.0, 237.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "writing it took one core {} s of compression, at {} MB/s",
                grouped(whole(100_000.0 / f64::from(codec.compress))),
                codec.compress
            ),
        );
        svg.text(
            (200.0, 255.0),
            "lf-mid lf-tiny lf-muted",
            &format!(
                "{}: ratio {}, decompression {} MB/s (the zstd README)",
                codec.row,
                codec.ratio,
                grouped(u128::from(codec.decompress))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = CODECS.iter().map(|codec| codec.name).collect();
        vec![
            slider(
                "storage",
                "Storage delivers",
                (0.0, (RATES.len() - 1) as f64, 1.0),
                self.rate as f64,
                format!("{} MB/s", grouped(u128::from(RATES[self.rate]))),
            ),
            pick("codec", "Codec", &names, self.codec),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("storage") {
            self.rate = stop(value, 0, RATES.len() - 1);
        }
        if let Some(codec) = action.picked("codec") {
            self.codec = codec.min(CODECS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let codec = self.codec();
        let (storage, rate) = (self.storage(), self.rate());
        format!(
            "Storage delivers {} MB/s. Through {} (ratio {}, decompression {} MB/s) one task scans {} MB of table a second, held back by {}: {}.",
            rate_text(storage),
            codec.row,
            codec.ratio,
            grouped(u128::from(codec.decompress)),
            rate_text(rate),
            match self.limit() {
                "storage" => "storage",
                "cpu" => "the core",
                _ => "both",
            },
            if self.tie() {
                "exactly as fast as with no codec".to_owned()
            } else if rate > storage {
                format!("{} times as fast as with no codec", tidy(rate / storage, 2))
            } else {
                format!(
                    "with no codec it would be {} times as fast",
                    tidy(storage / rate, 2)
                )
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "storage" => want.parse() == Ok(RATES[self.rate]),
            "codec" => want == self.codec().key,
            "limit" => want == self.limit(),
            "tie" => (want == "1") == self.tie(),
            "faster" => {
                want == if self.tie() {
                    "same"
                } else if self.rate() > self.storage() {
                    "codec"
                } else {
                    "none"
                }
            }
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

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

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("formats.compression.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for, and its tolerance.
    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Answer::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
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

    /// All the words of the lesson: its texts, tasks, captions, prompts
    /// and explanations.
    fn words(lesson: &Lesson) -> String {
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
        all
    }

    /// A small fixed generator, for texts that look random.
    fn next(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    fn literal(len: usize) -> Token {
        Token::Literal { start: 0, len }
    }

    fn copy(offset: usize, len: usize) -> Token {
        Token::Copy { offset, len }
    }

    /// A tag as the lesson builds it by hand: length − 1 above the two
    /// bits of the kind.
    fn long_tag(len: usize, kind: usize) -> usize {
        (len - 1) * 4 + kind
    }

    /// The tag of a copy with a 1-byte offset, by hand: the offset ÷ 256,
    /// then length − 4, then 01.
    fn short_tag(len: usize, offset: usize) -> usize {
        (offset / 256) * 32 + (len - 4) * 4 + 0b01
    }

    /// One token as a Snappy element.
    fn bytes_of(token: Token, text: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        element(token, text, &mut out);
        out
    }

    /// The value of the attribute `name` (written with its `="`) in a
    /// piece of a drawing.
    fn attribute<'a>(piece: &'a str, name: &str) -> &'a str {
        let from = piece.find(name).expect("an attribute") + name.len();
        &piece[from..from + piece[from..].find('"').expect("a closing quote")]
    }

    /// Every text of a drawing as a box: left, right, top, bottom, and
    /// the words. Widths are estimated from the size of the type, on the
    /// wide side.
    fn boxes(drawn: &str) -> Vec<(f64, f64, f64, f64, String)> {
        let mut found = Vec::new();
        for piece in drawn.split("<text ").skip(1) {
            let (x, y): (f64, f64) = (
                attribute(piece, "x=\"").parse().expect("x"),
                attribute(piece, "y=\"").parse().expect("y"),
            );
            let class = attribute(piece, "class=\"");
            let has = |word: &str| class.split(' ').any(|c| c == word);
            let words = &piece[piece.find('>').expect("an end") + 1..];
            let words = words[..words.find("</text>").expect("a close")]
                .replace("&quot;", "\"")
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">");
            let size = if has("lf-tiny") {
                9.5
            } else if has("lf-small") {
                11.0
            } else if has("lf-big") {
                17.0
            } else if has("lf-digit") {
                20.0
            } else {
                13.0
            };
            let mono = has("lf-mono") || has("lf-digit");
            let each =
                size * if mono { 0.61 } else { 0.54 } * if has("lf-bold") { 1.06 } else { 1.0 };
            let width = each * words.chars().count() as f64;
            let left = if has("lf-mid") {
                x - width / 2.0
            } else if has("lf-end") {
                x - width
            } else {
                x
            };
            found.push((left, left + width, y - 0.78 * size, y + 0.22 * size, words));
        }
        found
    }

    /// No text of the figure leaves the frame or runs into another, and
    /// no box leaves the frame.
    fn sound(figure: &dyn Figure) {
        let (width, height) = figure.size();
        let (width, height) = (f64::from(width), f64::from(height));
        assert!(width <= 400.0 && height <= 340.0);
        let drawn = figure.draw();
        let said = figure.readout();
        let texts = boxes(&drawn);
        for (i, (left, right, top, bottom, words)) in texts.iter().enumerate() {
            assert!(
                *left >= 0.0 && *right <= width && *top >= 0.0 && *bottom <= height,
                "\"{words}\" leaves the frame ({left:.0} to {right:.0}): {said}"
            );
            for (l, r, t, b, other) in &texts[i + 1..] {
                let apart = *right <= *l + 1.0
                    || *r <= *left + 1.0
                    || *bottom <= *t + 1.0
                    || *b <= *top + 1.0;
                assert!(apart, "\"{words}\" runs into \"{other}\": {said}");
            }
        }
        for piece in drawn.split("<rect ").skip(1) {
            let number = |name: &str| -> f64 { attribute(piece, name).parse().expect("a number") };
            let (x, y) = (number("x=\""), number("y=\""));
            let (wide, high) = (number("width=\""), number("height=\""));
            assert!(x >= 0.0 && wide >= 0.0 && x + wide <= width, "{said}");
            assert!(y >= 0.0 && high >= 0.0 && y + high <= height, "{said}");
        }
        assert!(said.ends_with('.') && !said.contains("NaN"), "{said}");
    }

    #[test]
    fn every_state_draws_inside_its_frame() {
        // The encoder: the texts it offers and some built by hand, at
        // every step, and after a byte is taken away and one added.
        let texts = [
            LZ_TEXTS[0],
            LZ_TEXTS[1],
            LZ_TEXTS[2],
            "",
            "a",
            "aaaaaaaaaaaaaaaaaaaaaaaa",
            "abababababababababababab",
            "abcdeabcdfabcdeabcdfabcd",
            "abcdabcdeabcdfbcdefbcdea",
            "abcdefabcdefabcdefabcdef",
        ];
        for text in texts {
            let mut f = Lz::new(&fig("zip-lz").set("text", text));
            sound(&f);
            for _ in 0..=f.tokens.len() {
                f.act(&press("step"));
                sound(&f);
            }
            f.act(&press("delete"));
            sound(&f);
            f.act(&hit("key:f"));
            sound(&f);
        }
        // The decoder: every block at every part.
        for text in 0..BLOCK_TEXTS.len() {
            let mut f = Unpack::new(&fig("zip-snappy").set("text", text));
            assert!(f.block.len() <= 32 && f.out.len() <= 40);
            for _ in 0..=f.parts.len() {
                sound(&f);
                f.act(&press("step"));
            }
        }
        // The entropy: a spread of shares.
        for a in [1, 2, 7, 13, 20] {
            for b in [1, 4, 20] {
                for c in [1, 9, 20] {
                    for d in [1, 2, 20] {
                        let spec = fig("zip-entropy")
                            .set("p0", a)
                            .set("p1", b)
                            .set("p2", c)
                            .set("p3", d);
                        sound(&Entropy::new(&spec));
                    }
                }
            }
        }
        // The scan: every storage with every codec.
        for rate in 0..RATES.len() {
            for codec in 0..CODECS.len() {
                let mut f = Scan::new(&fig("zip-scan"));
                f.act(&set("storage", rate as f64));
                f.act(&choose("codec", codec));
                sound(&f);
            }
        }
    }

    #[test]
    fn the_encoder_takes_the_longest_match_of_four_or_more() {
        // The format description's example: "xab", then 4 bytes from 2
        // back.
        assert_eq!(parse(b"xababab"), [literal(3), copy(2, 4)]);
        assert_eq!(
            parse(b"Utrecht Centraal Utrecht"),
            [literal(17), copy(17, 7)]
        );
        assert_eq!(
            parse(b"Amsterdam Zuid Amsterdam"),
            [literal(15), copy(15, 9)]
        );
        assert_eq!(parse(b"abcdefghijklmnopqrstuvwx"), [literal(24)]);
        assert!(parse(b"").is_empty());
        // A run is one literal byte and a copy from 1 back.
        assert_eq!(parse(&[b'a'; 16]), [literal(1), copy(1, 15)]);
        assert_eq!(parse(b"abababababababab"), [literal(2), copy(2, 14)]);
        // A repeat of 3 is left in the literal; of 4, it is a copy.
        assert_eq!(parse(b"abcxabcy"), [literal(8)]);
        assert_eq!(
            parse(b"abcdxabcdy"),
            [literal(5), copy(5, 4), Token::Literal { start: 9, len: 1 }]
        );
        // Of two matches of one length, the nearer.
        assert_eq!(longest_match(b"abcd-abcd-abcd", 10), (5, 4));
        // A copy is at most 64 bytes long.
        assert_eq!(
            parse(&[b'z'; 200]),
            [
                literal(1),
                copy(1, 64),
                copy(1, 64),
                copy(1, 64),
                copy(1, 7)
            ]
        );
        // The blocks of the decoder's figure.
        assert_eq!(
            parse(BLOCK_TEXTS[1].as_bytes()),
            [
                literal(7),
                copy(7, 14),
                Token::Literal { start: 21, len: 5 },
                copy(6, 6)
            ]
        );
        assert_eq!(
            parse(BLOCK_TEXTS[2].as_bytes()),
            [
                literal(18),
                copy(18, 8),
                Token::Literal { start: 26, len: 5 },
                copy(10, 4)
            ]
        );
    }

    /// Every byte here is worked out by hand from the format description.
    #[test]
    fn the_elements_are_those_of_the_format_description() {
        // The preamble: its two examples.
        let mut out = Vec::new();
        varint(64, &mut out);
        assert_eq!(out, [0x40]);
        out.clear();
        varint(2_097_150, &mut out);
        assert_eq!(out, [0xFE, 0xFF, 0x7F]);
        // Its example text: 7, the literal "xab", a copy of 4 from 2.
        assert_eq!(hex(&compress(b"xababab")), "07 08 78 61 62 01 02");
        // A copy with a 1-byte offset: lengths 4 to 11, offsets to 2047.
        assert_eq!(bytes_of(copy(3, 9), b""), [0x15, 0x03]);
        assert_eq!(bytes_of(copy(6, 6), b""), [0x09, 0x06]);
        assert_eq!(bytes_of(copy(2047, 11), b""), [0xFD, 0xFF]);
        assert_eq!(bytes_of(copy(256, 4), b""), [0x21, 0x00]);
        // A copy with a 2-byte offset: length − 1 in six bits.
        assert_eq!(bytes_of(copy(3, 12), b""), [0x2E, 0x03, 0x00]);
        assert_eq!(bytes_of(copy(7, 14), b""), [0x36, 0x07, 0x00]);
        assert_eq!(bytes_of(copy(2048, 4), b""), [0x0E, 0x00, 0x08]);
        assert_eq!(bytes_of(copy(65_535, 64), b""), [0xFE, 0xFF, 0xFF]);
        assert_eq!(bytes_of(copy(1, 3), b""), [0x0A, 0x01, 0x00]);
        // A copy with a 4-byte offset.
        assert_eq!(
            bytes_of(copy(70_000, 10), b""),
            [0x27, 0x70, 0x11, 0x01, 0x00]
        );
        // Literals: length − 1 in the tag up to 60 bytes, then in 1 to 4
        // bytes after it.
        let text = vec![b'q'; 70_000];
        let tag = |len: usize| {
            let bytes = bytes_of(literal(len), &text);
            assert_eq!(&bytes[bytes.len() - len..], &text[..len]);
            bytes[..bytes.len() - len].to_vec()
        };
        assert_eq!(tag(1), [0x00]);
        assert_eq!(tag(3), [0x08]);
        assert_eq!(tag(60), [0xEC]);
        assert_eq!(tag(61), [0xF0, 0x3C]);
        assert_eq!(tag(256), [0xF0, 0xFF]);
        assert_eq!(tag(257), [0xF4, 0x00, 0x01]);
        assert_eq!(tag(65_536), [0xF4, 0xFF, 0xFF]);
        assert_eq!(tag(65_537), [0xF8, 0x00, 0x00, 0x01]);
        assert_eq!(tag(70_000), [0xF8, 0x6F, 0x11, 0x01]);
        assert_eq!(cost(literal(17), &text), 18);
        assert_eq!(cost(copy(17, 7), &text), 2);
    }

    #[test]
    fn the_decoder_reads_a_block_by_hand() {
        // The format description's example, element by element.
        let (parts, out) = decode(&[0x07, 0x08, b'x', b'a', b'b', 0x01, 0x02]).expect("valid");
        assert_eq!(out, b"xababab");
        assert_eq!(
            parts,
            [
                Part {
                    from: 0,
                    to: 1,
                    kind: Kind::Preamble,
                    len: 7,
                    offset: 0,
                    before: 0
                },
                Part {
                    from: 1,
                    to: 5,
                    kind: Kind::Literal,
                    len: 3,
                    offset: 0,
                    before: 0
                },
                Part {
                    from: 5,
                    to: 7,
                    kind: Kind::Copy1,
                    len: 4,
                    offset: 2,
                    before: 3
                },
            ]
        );
        assert!(parts[2].overlaps() && !parts[1].overlaps());
        // A block that no encoder of this file wrote: a 2-byte preamble,
        // a long literal, and a copy with each size of offset.
        let text: Vec<u8> = (0..70_000_u32)
            .map(|i| low((i * 7 % 251) as usize))
            .collect();
        let mut block = Vec::new();
        varint(70_000 + 10 + 20 + 5, &mut block);
        assert_eq!(block.len(), 3);
        element(literal(70_000), &text, &mut block);
        element(copy(70_000, 10), &text, &mut block);
        element(copy(3_000, 20), &text, &mut block);
        element(copy(1, 5), &text, &mut block);
        let (parts, out) = decode(&block).expect("valid");
        let kinds: Vec<Kind> = parts.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                Kind::Preamble,
                Kind::Literal,
                Kind::Copy4,
                Kind::Copy2,
                Kind::Copy1
            ]
        );
        assert_eq!(out.len(), 70_035);
        assert_eq!(&out[..70_000], &text[..]);
        assert_eq!(&out[70_000..70_010], &text[..10]);
        assert_eq!(&out[70_010..70_030], &out[67_010..67_030]);
        assert_eq!(&out[70_030..], &[out[70_029]; 5]);
        assert_eq!(parts.last().map(|p| p.to), Some(block.len()));
    }

    #[test]
    fn every_block_decodes_to_its_text() {
        let mut texts: Vec<Vec<u8>> = LZ_TEXTS
            .iter()
            .chain(&BLOCK_TEXTS)
            .map(|text| text.as_bytes().to_vec())
            .collect();
        // Texts over small and large alphabets, of many lengths: full of
        // repeats, and with none.
        let mut state = 0x9E37_79B9_7F4A_7C15;
        for round in 0..120_usize {
            let letters = [2, 3, 5, 26, 256][round % 5];
            let len = (next(&mut state) % 400) as usize;
            texts.push(
                (0..len)
                    .map(|_| low((next(&mut state) % letters) as usize))
                    .collect(),
            );
        }
        // Long enough for a literal over 60 bytes and for many copies.
        texts.push(
            (0..3_000_u32)
                .map(|i| low((i * i % 251) as usize))
                .collect(),
        );
        texts.push(b"Utrecht Centraal,Amsterdam Zuid,Eindhoven Centraal,".repeat(40));
        for text in &texts {
            let tokens = parse(text);
            assert_eq!(tokens.iter().map(|t| t.len()).sum::<usize>(), text.len());
            for token in &tokens {
                if let Token::Copy { offset, len } = token {
                    assert!((MIN_MATCH..=MAX_COPY).contains(len) && *offset >= 1);
                }
            }
            let block = block_of(text, &tokens);
            let (parts, out) = decode(&block).expect("our own block");
            assert_eq!(&out, text);
            // One part for the preamble and one for each token, with the
            // same lengths and offsets.
            assert_eq!(parts.len(), tokens.len() + 1);
            for (part, token) in parts[1..].iter().zip(&tokens) {
                assert_eq!(part.len, token.len());
                assert_eq!(part.overlaps(), token.overlaps());
                if let Token::Copy { offset, .. } = token {
                    assert_eq!(part.offset, *offset);
                }
            }
        }
        // Repeats shrink, and a text with none grows by a few bytes.
        let names = b"Utrecht Centraal,Amsterdam Zuid,Eindhoven Centraal,".repeat(40);
        assert!(compress(&names).len() * 10 < names.len());
        assert_eq!(compress(b"abcdefghijklmnopqrstuvwx").len(), 26);
    }

    #[test]
    fn a_broken_block_is_refused() {
        assert_eq!(decode(&[]), Err(Flaw::Truncated));
        // A literal that says 3 bytes and has 2.
        assert_eq!(decode(&[0x03, 0x08, b'a', b'b']), Err(Flaw::Truncated));
        // A copy with no offset byte.
        assert_eq!(decode(&[0x05, 0x00, b'a', 0x01]), Err(Flaw::Truncated));
        // An offset of zero.
        assert_eq!(
            decode(&[0x05, 0x00, b'a', 0x01, 0x00]),
            Err(Flaw::ZeroOffset)
        );
        // An offset of 2 when 1 byte has been written.
        assert_eq!(
            decode(&[0x05, 0x00, b'a', 0x01, 0x02]),
            Err(Flaw::BeforeStart)
        );
        // More output than the preamble says, and less.
        assert_eq!(
            decode(&[0x02, 0x00, b'a', 0x01, 0x01]),
            Err(Flaw::WrongLength)
        );
        assert_eq!(
            decode(&[0x09, 0x00, b'a', 0x01, 0x01]),
            Err(Flaw::WrongLength)
        );
        assert_eq!(
            decode(&[0x05, 0x00, b'a', 0x01, 0x01]).map(|d| d.1),
            Ok(vec![b'a'; 5])
        );
        // A preamble that never ends.
        assert_eq!(decode(&[0xFF; 6]), Err(Flaw::WrongLength));
    }

    #[test]
    fn the_encoder_figure_steps_token_by_token() {
        let mut f = Lz::new(&fig("zip-lz"));
        assert!(f.reached("len=24&tokens=2&overlap=0&out=21&done=0"));
        assert!(told(&f).contains("24 bytes, and the encoder has not started"));
        assert!(picture(&f).contains("none of them encoded yet"));
        assert_eq!(picture(&f).matches("data-hit=\"key:").count(), 6);
        f.act(&press("step"));
        assert!(told(&f).contains("written 1 of 2 tokens and passed 17 of 24 bytes"));
        let drawn = picture(&f);
        assert!(drawn.contains("literal &quot;Utrecht·Centraal·&quot;"));
        assert!(drawn.contains("a literal: no match of 4 bytes or more"));
        assert!(drawn.contains("17 of 24 bytes encoded so far"));
        f.act(&press("step"));
        assert!(f.reached("done=1"));
        let drawn = picture(&f);
        assert!(drawn.contains("copy 7 bytes from 17 back"));
        assert!(drawn.contains("upper bracket") && !drawn.contains("overlap"));
        assert!(drawn.contains("24 bytes in → 21 bytes out: 3 saved"));
        assert_eq!(
            told(&f),
            "24 bytes leave as 2 tokens (1 literal and 1 copy) in a block of 21 bytes, 3 fewer."
        );
        assert_eq!(
            f.controls()[1],
            button("step", "Encode again from the start", true)
        );
        f.act(&press("step"));
        assert!(f.reached("done=0"));
        // A text with no repeat grows by its tag and its length.
        f.act(&choose("text", 2));
        f.act(&press("step"));
        assert!(f.reached("tokens=1&out=26&done=1"));
        assert!(picture(&f).contains("2 more than the text"));
        assert!(
            told(&f).contains("1 token (1 literal and 0 copies) in a block of 26 bytes, 2 more")
        );
        // The text is full: a key adds nothing.
        f.act(&hit("key:a"));
        assert!(f.reached("len=24"));
        assert!(picture(&f).contains("the text is full"));
        // An empty text is the length alone.
        f.act(&choose("text", 3));
        assert!(f.reached("len=0&tokens=0&out=1&done=0"));
        assert!(told(&f).contains("empty"));
        assert!(picture(&f).contains("0 bytes in → 1 byte out"));
        f.act(&press("step"));
        f.act(&press("delete"));
        assert!(f.reached("len=0"));
        // Keys add bytes, and the tokens are all written at once.
        for key in [
            "key:a", "key:b", "key:a", "key:b", "key:a", "key:b", "key:z",
        ] {
            f.act(&hit(key));
        }
        assert!(f.reached("len=6&tokens=2&overlap=1&done=1"));
        assert!(picture(&f).contains("the two overlap"));
        assert!(told(&f).contains("1 copy overlaps itself"));
        f.act(&press("delete"));
        assert!(f.reached("len=5&tokens=1&overlap=0"));
        // A parameter gives any text, and at most 24 bytes of it.
        let f = Lz::new(&fig("zip-lz").set("text", "abcabcabcabc").set("done", 1));
        assert!(f.reached("len=12&tokens=2&overlap=1&done=1&out=7"));
        let long = Lz::new(&fig("zip-lz").set("text", "x".repeat(40)));
        assert!(long.reached("len=24"));
    }

    #[test]
    fn the_goal_of_six_bytes_needs_a_run() {
        let lesson = compression();
        let (mut f, goal) = goal(&lesson, "runs");
        assert!(!f.reached(&goal));
        // Two letters in turn: an overlapping copy, but 7 bytes.
        for i in 0..16 {
            f.act(&hit(if i % 2 == 0 { "key:a" } else { "key:b" }));
        }
        assert!(f.reached("len=16&out=7&overlap=1") && !f.reached(&goal));
        for _ in 0..16 {
            f.act(&press("delete"));
        }
        // One letter: 15 of them is too short, 16 is there.
        for _ in 0..15 {
            f.act(&hit("key:a"));
        }
        assert!(f.reached("out=6") && !f.reached(&goal));
        f.act(&hit("key:a"));
        assert!(f.reached(&goal), "{}", told(f.as_ref()));
        assert!(
            told(f.as_ref()).contains("in a block of 6 bytes, 10 fewer; 1 copy overlaps itself")
        );
        // The sizes the explanation gives.
        assert_eq!(cost(literal(1), b"a"), 2);
        assert_eq!(cost(copy(1, 15), b""), 3);
        assert_eq!(compress(b"abababababababab").len(), 7);
    }

    #[test]
    fn the_decoder_figure_reads_part_by_part() {
        let mut f = Unpack::new(&fig("zip-snappy"));
        assert_eq!(hex(&f.block), "07 08 78 61 62 01 02");
        assert!(f.reached("text=0&at=0&done=0&overlap=0"));
        assert!(told(&f).contains("block of 7 bytes in 3 parts; nothing is decoded yet"));
        assert!(picture(&f).contains("the output: not started"));
        f.act(&press("step"));
        assert!(f.reached("kind=preamble&out=0"));
        assert!(told(&f).contains("Part 1 of 3, the byte 07: the output will be 7 bytes"));
        let drawn = picture(&f);
        assert!(drawn.contains("the low 7 bits of the length: 7") && drawn.contains(">last<"));
        assert!(drawn.contains("0 of 7 bytes written"));
        f.act(&press("step"));
        assert!(f.reached("kind=literal&out=3&overlap=0"));
        let drawn = picture(&f);
        assert!(drawn.contains("length − 1 = 2") && drawn.contains("00: literal"));
        assert!(drawn.contains("literal of 3 bytes: &quot;xab&quot;"));
        f.act(&press("step"));
        assert!(f.reached("kind=copy1&out=7&overlap=1&done=1"));
        let drawn = picture(&f);
        assert!(drawn.contains("offset ÷ 256 = 0") && drawn.contains("length − 4 = 0"));
        assert!(drawn.contains("01: copy"));
        assert!(drawn.contains("copy 4 bytes from 2 back: it overlaps itself"));
        assert!(drawn.contains("offset = 0 × 256 + 0x02 = 2"));
        assert!(drawn.contains("lf-accent-line"));
        assert_eq!(
            told(&f),
            "Part 3 of 3, the bytes 01 02: a copy of 4 bytes from 2 back, which overlaps itself; the output is now 7 of 7 bytes."
        );
        f.act(&press("back"));
        assert!(f.reached("at=2"));
        f.act(&press("step"));
        f.act(&press("step"));
        assert!(f.reached("at=0"), "the step after the last starts again");
        f.act(&press("back"));
        assert!(f.reached("at=0"));
        // The third block: both of its copies have a 1-byte offset.
        f.act(&choose("text", 2));
        assert_eq!(f.block.len(), 30);
        for _ in 0..3 {
            f.act(&press("step"));
        }
        assert!(f.reached("kind=copy1&overlap=0&out=26"));
        assert!(picture(&f).contains("copy 8 bytes from 18 back"));
        f.act(&press("step"));
        f.act(&press("step"));
        assert!(f.reached("kind=copy1&out=35&done=1"));
        assert!(picture(&f).contains("copy 4 bytes from 10 back"));
        assert_eq!(f.out, BLOCK_TEXTS[2].as_bytes());
        // A parameter starts it part of the way through.
        let f = Unpack::new(&fig("zip-snappy").set("text", 1).set("at", 2));
        assert!(f.reached("text=1&at=2&kind=literal&out=7"));
    }

    #[test]
    fn the_goal_of_the_overlapping_copy_is_the_third_part() {
        let lesson = compression();
        let (mut f, goal) = goal(&lesson, "selfcopy");
        assert_eq!(
            told(f.as_ref()),
            "A Snappy block of 20 bytes in 5 parts; nothing is decoded yet."
        );
        let mut reached = Vec::new();
        for _ in 0..5 {
            f.act(&press("step"));
            reached.push(f.reached(&goal));
        }
        assert_eq!(reached, [false, false, true, false, false]);
        f.act(&press("back"));
        f.act(&press("back"));
        assert!(f.reached(&goal));
        let said = told(f.as_ref());
        assert!(
            said.contains("the bytes 36 07 00: a copy of 14 bytes from 7 back, which overlaps")
        );
        assert!(said.contains("21 of 32 bytes"));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("length − 1 = 13") && drawn.contains("10: copy"));
        assert!(drawn.contains("offset = 0x0007 = 7"));
        // The other block's overlapping copy is not this goal.
        f.act(&choose("text", 0));
        for _ in 0..3 {
            f.act(&press("step"));
        }
        assert!(f.reached("overlap=1") && !f.reached(&goal));
        // The bytes the explanation names.
        let block = compress(BLOCK_TEXTS[1].as_bytes());
        assert_eq!(
            hex(&block),
            "20 18 4C 65 69 64 65 6E 20 36 07 00 10 44 65 6C 66 74 09 06"
        );
        let text = words(&lesson);
        assert!(text.contains("`36 07 00`") && text.contains("`09 06`"));
        assert_eq!(long_tag(14, 0b10), 0x36);
    }

    #[test]
    fn entropy_and_huffman_are_what_the_lesson_works_out() {
        let close = |a: f64, b: f64| (a - b).abs() < 5e-4;
        assert!(close(entropy(&[7, 1, 1, 1]), 1.357));
        assert!(close(0.7 * (1.0_f64 / 0.7).log2(), 0.360) && close((1.0_f64 / 0.7).log2(), 0.515));
        assert!(close(10.0_f64.log2(), 3.322));
        assert_eq!(entropy(&[8, 4, 2, 2]), 1.75);
        assert_eq!(entropy(&[5, 5, 5, 5]), 2.0);
        assert_eq!(entropy(&[3, 0, 0, 0]), 0.0);
        assert_eq!(huffman_lengths(&[7, 1, 1, 1]), [1, 2, 3, 3]);
        assert_eq!(huffman_lengths(&[8, 4, 2, 2]), [1, 2, 3, 3]);
        assert_eq!(huffman_lengths(&[5, 5, 5, 5]), [2, 2, 2, 2]);
        assert_eq!(huffman_lengths(&[1, 1, 1, 20]), [2, 3, 3, 1]);
        assert_eq!(canonical(&[1, 2, 3, 3]), ["0", "10", "110", "111"]);
        assert_eq!(canonical(&[2, 2, 2, 2]), ["00", "01", "10", "11"]);
        assert_eq!(canonical(&[2, 3, 3, 1]), ["10", "110", "111", "0"]);
        // For every setting of the figure: the code is complete and
        // prefix-free, and its average lies from H up to under H + 1.
        for a in 1..=MAX_PARTS {
            for b in (1..=MAX_PARTS).step_by(3) {
                for c in (1..=MAX_PARTS).step_by(4) {
                    for d in [1, 2, 9, 20] {
                        let weights = [a, b, c, d];
                        let lengths = huffman_lengths(&weights);
                        let kraft: f64 = lengths.iter().map(|l| 0.5_f64.powi(*l as i32)).sum();
                        assert_eq!(kraft, 1.0, "{weights:?}");
                        let codes = canonical(&lengths);
                        for (i, one) in codes.iter().enumerate() {
                            assert_eq!(one.len(), lengths[i] as usize);
                            for (j, other) in codes.iter().enumerate() {
                                assert!(i == j || !other.starts_with(one.as_str()));
                            }
                        }
                        let total: u32 = weights.iter().sum();
                        let average =
                            f64::from(lengths.iter().zip(weights).map(|(l, w)| l * w).sum::<u32>())
                                / f64::from(total);
                        let h = entropy(&weights);
                        assert!(average >= h - 1e-12 && average < h + 1.0, "{weights:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_entropy_figure_sizes_a_million_values() {
        let mut f = Entropy::new(&fig("zip-entropy"));
        assert!(f.reached("parts=7,1,1,1&lengths=1233&h_above=1.35&h_below=1.36"));
        assert_eq!(
            told(&f),
            "With shares of 70%, 10%, 10% and 10% the entropy is 1.357 bits a value; a Huffman code with lengths 1, 2, 3, 3 spends 1.5 and a fixed width 2, so a million values take 169 597, 187 500 and 250 000 bytes."
        );
        let drawn = picture(&f);
        for word in ["adult", "student", "child", "senior", ">110<", ">111<"] {
            assert!(drawn.contains(word), "{word}");
        }
        assert!(drawn.contains("0.51 bits") && drawn.contains("3.32 bits"));
        assert!(drawn.contains("9 300 000 bytes"));
        assert!(drawn.contains("0.143 bits a value over H"));
        assert_eq!(f.controls().len(), 4);
        assert_eq!(
            f.controls()[0],
            slider("p0", "adult", (1.0, 20.0, 1.0), 7.0, "7 parts, 70%")
        );
        // Powers of a half: Huffman meets the entropy.
        f.act(&set("p0", 8.0));
        f.act(&set("p1", 4.0));
        f.act(&set("p2", 2.0));
        f.act(&set("p3", 2.0));
        assert!(told(&f).contains("entropy is 1.75 bits") && told(&f).contains("spends 1.75"));
        assert!(told(&f).contains("218 750, 218 750 and 250 000 bytes"));
        assert!(picture(&f).contains("meets the entropy"));
        // Equal shares: 2 bits whichever way.
        for id in ["p0", "p1", "p2", "p3"] {
            f.act(&set(id, 5.0));
        }
        assert!(f.reached("lengths=2222") && told(&f).contains("entropy is 2 bits"));
        f.act(&set("p0", 99.0));
        assert!(f.reached("parts=20,5,5,5"));
        f.act(&set("p3", 1.0));
        assert_eq!(
            f.controls()[3],
            slider("p3", "senior", (1.0, 20.0, 1.0), 1.0, "1 part, 3.2%")
        );
    }

    #[test]
    fn the_goal_of_one_bit_needs_a_value_that_dominates() {
        let lesson = compression();
        let (mut f, goal) = goal(&lesson, "onebit");
        assert!(!f.reached(&goal));
        f.act(&set("p0", 12.0));
        assert!(!f.reached(&goal), "12 parts: 1.039 bits");
        f.act(&set("p0", 13.0));
        assert!(f.reached(&goal));
        let said = told(f.as_ref());
        assert!(said.contains("81.3%") && said.contains("entropy is 0.993 bits"));
        assert!(said.contains("lengths 1, 2, 3, 3 spends 1.313"));
        assert!(picture(f.as_ref()).contains("H is under 1 bit"));
        f.act(&set("p0", 20.0));
        let said = told(f.as_ref());
        assert!(said.contains("entropy is 0.765 bits") && said.contains("spends 1.217"));
        // Equal shares never get there.
        for id in ["p0", "p1", "p2", "p3"] {
            f.act(&set(id, 20.0));
        }
        assert!(!f.reached(&goal));
    }

    #[test]
    fn a_scan_is_as_fast_as_its_slower_stage() {
        assert_eq!(scan_rate(100.0, 2.0, 1500.0), 200.0);
        assert_eq!(scan_rate(1000.0, 2.0, 1500.0), 1500.0);
        // The table of the lesson is the table of the figure.
        let lesson = compression();
        let text = words(&lesson);
        for codec in CODECS {
            let row = format!(
                "{:<22}{}   {:>3} MB/s   {:>4} MB/s",
                codec.row, codec.ratio, codec.compress, codec.decompress
            );
            assert!(text.contains(&row), "{row}");
        }
        let mut f = Scan::new(&fig("zip-scan"));
        assert!(f.reached("storage=100&codec=snappy&limit=storage&tie=0&faster=codec"));
        assert_eq!(
            told(&f),
            "Storage delivers 100 MB/s. Through snappy 1.2.1 (ratio 2.089, decompression 1 500 MB/s) one task scans 209 MB of table a second, held back by storage: 2.09 times as fast as with no codec."
        );
        let drawn = picture(&f);
        assert!(drawn.contains("no codec: storage, 100 MB/s"));
        assert!(drawn.contains("Snappy: storage, 100 × 2.089 = 209 MB/s · the limit"));
        assert!(drawn.contains("Snappy: a core decompresses 1 500 MB/s<"));
        assert!(drawn.contains("a 47.9 GB file, read in 479 s against 1 000 s"));
        assert_eq!(drawn.matches("lf-fill-warn").count(), 1);
        // zstd on object storage: the number the lesson asks for.
        f.act(&choose("codec", 3));
        assert!(f.reached("codec=zstd&limit=storage"));
        let (rate, tolerance) = asked(&lesson, "scanrate");
        assert!((f.rate() - rate).abs() < 1e-9 && tolerance == 1.0);
        assert!(told(&f).contains("scans 290 MB of table"));
        // An NVMe drive: every codec is the limit, and none is faster.
        f.act(&set("storage", 12.0));
        for (codec, times) in [(0, "12.82"), (1, "3.33"), (2, "1.3"), (3, "3.23")] {
            f.act(&choose("codec", codec));
            assert!(f.reached("storage=5000&limit=cpu&faster=none&tie=0"));
            assert!(told(&f).contains(&format!("with no codec it would be {times} times")));
        }
        // The slowest storage: a fraction of a MB is shown.
        f.act(&set("storage", 0.0));
        f.act(&choose("codec", 1));
        assert!(picture(&f).contains("25 × 2.089 = 52.2 MB/s"));
        // Each codec ties with no codec where storage is as fast as it
        // decompresses, and nowhere else.
        for (i, codec) in CODECS.iter().enumerate() {
            f.act(&choose("codec", i));
            let ties: Vec<u32> = (0..RATES.len())
                .filter(|stop| {
                    f.act(&set("storage", *stop as f64));
                    f.reached("tie=1")
                })
                .map(|stop| RATES[stop])
                .collect();
            assert_eq!(ties, [codec.decompress], "{}", codec.key);
        }
        let f = Scan::new(&fig("zip-scan").set("storage", 3900).set("codec", "lz4"));
        assert!(f.reached("storage=3850&codec=lz4&tie=1&limit=cpu&faster=same"));
        assert!(picture(&f).contains("exactly as fast as with no codec"));
    }

    #[test]
    fn the_goal_of_a_tie_is_at_the_decompression_speed() {
        let lesson = compression();
        let (mut f, goal) = goal(&lesson, "tie");
        assert!(!f.reached(&goal));
        let at = RATES.iter().position(|rate| *rate == 1500).expect("a stop");
        for stop in 0..RATES.len() {
            f.act(&set("storage", stop as f64));
            assert_eq!(f.reached(&goal), stop == at, "{stop}");
        }
        f.act(&set("storage", at as f64));
        assert!(told(f.as_ref()).contains("held back by the core: exactly as fast"));
        // With another codec the same storage is no tie.
        f.act(&choose("codec", 3));
        assert!(!f.reached(&goal));
        // The numbers of the explanation.
        assert_eq!(whole(1500.0 / 2.089), 718);
        assert_eq!(whole(5000.0 / 16.0), 313);
        assert!(scan_rate(5000.0, 2.101, 3850.0) < 5000.0);
    }

    #[test]
    fn the_numbers_of_the_lesson_are_computed() {
        let lesson = compression();
        let near = |key: &str, value: f64| {
            let (asked, tolerance) = asked(&lesson, key);
            assert!(
                (asked - value).abs() <= tolerance.max(1e-9),
                "{key}: {value}"
            );
        };
        // The entropy of shares 1/2, 1/4, 1/8, 1/8.
        near("entropy", entropy(&[4, 2, 1, 1]));
        // 8 000 000 values at that entropy, in bytes.
        near("dictsize", 8_000_000.0 * entropy(&[4, 2, 1, 1]) / 8.0);
        let plain: f64 = [0.5, 0.25, 0.125, 0.125]
            .iter()
            .zip(CARDS)
            .map(|(share, name)| share * (4 + name.len()) as f64)
            .sum();
        assert_eq!(plain * 8_000_000.0, 77_000_000.0);
        assert_eq!(tidy(77_000_000.0 / 2_000_000.0, 1), "38.5");
        // A terabyte through zlib at 105 MB/s, and the others.
        let [zlib, snappy, _, zstd] = CODECS;
        let seconds = |rate: u32| 1e12 / (f64::from(rate) * 1e6);
        near("cpuhours", seconds(zlib.compress) / 3600.0);
        assert_eq!(whole(seconds(zlib.compress)), 9524);
        assert_eq!(whole(seconds(zlib.compress) / 32.0 / 60.0), 5);
        assert_eq!(whole(seconds(zstd.compress)), 1961);
        assert_eq!(tidy(seconds(zstd.compress) / 3600.0, 2), "0.54");
        assert_eq!(tidy(seconds(zlib.decompress) / 3600.0, 2), "0.71");
        assert_eq!(tidy(seconds(zstd.decompress) / 3600.0, 2), "0.18");
        // The scan on object storage.
        near(
            "scanrate",
            scan_rate(100.0, zstd.ratio, f64::from(zstd.decompress)),
        );
        assert_eq!(tidy(scan_rate(100.0, snappy.ratio, 1500.0), 0), "209");
        assert_eq!(whole(f64::from(zstd.decompress) / 289.6), 5);
        // The proportions read off the table.
        let times = |a: u32, b: u32| tidy(f64::from(a) / f64::from(b), 1);
        assert_eq!(times(zstd.decompress, zstd.compress), "3");
        assert_eq!(times(snappy.decompress, snappy.compress), "2.9");
        assert_eq!(times(zlib.decompress, zlib.compress), "3.7");
        assert_eq!(times(CODECS[2].decompress, CODECS[2].compress), "5.7");
        assert_eq!(times(zstd.compress, zlib.compress), "4.9");
        assert_eq!(times(zstd.decompress, zlib.decompress), "4");
        // The gzip'd CSV: 60 GB of text through one core.
        assert_eq!(whole(60e9 / (f64::from(zlib.decompress) * 1e6)), 154);
        assert_eq!(12 * 1024 / 128, 96);
        // The sizes measured in the task, and what follows from them.
        let (csv, gzip, zstd3, zstd19) = (10_475_656.0, 1_600_568.0, 1_832_635.0, 1_211_830.0);
        assert_eq!(tidy(csv / gzip, 1), "6.5");
        assert_eq!(tidy(csv / zstd3, 1), "5.7");
        assert_eq!(tidy(csv / zstd19, 1), "8.6");
        let columns = [67_130, 110_745, 316_067, 292_443, 113_042];
        assert_eq!(columns.iter().sum::<u32>(), 899_427);
        assert_eq!(tidy(zstd3 / 899_427.0, 1), "2");
        assert_eq!(200_000 * 4 / 8, 100_000);
        assert_eq!(whole(200_000.0 * 1.357 / 8.0 / 100.0), 339);
        assert_eq!(whole(200_000.0 * entropy(&[7, 1, 1, 1]) / 8.0 / 100.0), 339);
        assert_eq!(1_832_687 - 1_832_635, 52);
        // The word question: the bytes of a copy of 9 from 3 back.
        let Answer::Word { accepted } = &question(&lesson, "tag").answer else {
            panic!("tag is not a word");
        };
        assert_eq!(accepted[0], hex(&bytes_of(copy(3, 9), b"")));
        assert_eq!(short_tag(9, 3), 0x15);
        assert_eq!(hex(&bytes_of(copy(3, 12), b"")), "2E 03 00");
        assert_eq!(long_tag(12, 0b10), 0x2E);
    }

    #[test]
    fn the_bytes_in_the_text_are_the_encoder_s() {
        let lesson = compression();
        let text = words(&lesson);
        // The worked block of "xababab", line by line.
        let block = compress(b"xababab");
        let (parts, _) = decode(&block).expect("valid");
        let lines: Vec<String> = parts
            .iter()
            .map(|part| hex(&block[part.from..part.to]))
            .collect();
        assert_eq!(lines, ["07", "08 78 61 62", "01 02"]);
        for line in lines {
            assert!(text.contains(&format!("\n{line}  ")), "{line}");
        }
        assert_eq!(long_tag(3, 0b00), 0x08);
        assert_eq!(short_tag(4, 2), 0x01);
        // The texts of the encoder's figure cost what the lesson says.
        assert_eq!(compress(LZ_TEXTS[2].as_bytes()).len(), 26);
        // The lesson has the shape the course asks for.
        assert_eq!(lesson.id, "formats.compression");
        assert_eq!(lesson.steps.len(), 24);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        assert!(!text.contains('—'));
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }
}
