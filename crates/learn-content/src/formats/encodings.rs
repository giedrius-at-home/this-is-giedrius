//! Lesson 2: encodings: dictionary, run-length, bit-packing, delta.
//!
//! Its figures run the encoders they show: a dictionary built over a
//! column of station names, a number as a varint (with zigzag), Parquet's
//! hybrid of run-length and bit-packed runs as parquet-java chooses them,
//! and DELTA_BINARY_PACKED over a column of timestamps. The encoders follow
//! the Parquet specification (`Encodings.md` in apache/parquet-format) and
//! are tested against its worked examples.

use learn_types::{FigureSpec, Lesson, fig};

use crate::bits::register::minus_grouped;
use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![encodings()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "enc-dict" => Box::new(Dict::new(spec)),
        "enc-varint" => Box::new(Varint::new(spec)),
        "enc-hybrid" => Box::new(Hybrid::new(spec)),
        "enc-delta" => Box::new(Stamps::new(spec)),
        _ => return None,
    })
}

fn encodings() -> Lesson {
    Lesson::new(
        "formats",
        "encodings",
        "Encodings: the same values in fewer bits",
        25,
    )
    .summary("Encode a column by hand the way Parquet does (dictionary, run-length and bit-packed runs, varints, deltas), predict the size of each, and say which encoding a column wants.")
    .text(
        "The last lesson laid each column's values side by side. This one makes them small. A file does that in two stages, and they differ in kind:

- An **encoding** uses what is known about the column: its type, how few distinct values it has, whether it rises. It works value by value, it is part of the format, and a reader can often compute on the encoded form directly.
- A **compressor** (the next lesson) knows nothing. It sees bytes and looks for repeats among them.

Parquet encodes first and compresses what is left, page by page.

The baseline is **PLAIN**, the one encoding every reader must support. It writes the values back to back:

- A number is its bytes in little-endian order, at the width of its type. `fare_cents` = 420 as an INT32 is `A4 01 00 00`.
- A string (physical type BYTE_ARRAY) is a 4-byte little-endian length, then the bytes. `Utrecht Centraal` is 16 bytes of text, so it is written as `10 00 00 00` and those 16 bytes: 20 in all.
- A boolean is one bit, eight to a byte, lowest bit first.

Nothing in PLAIN marks where the thousandth string begins: a reader gets there by hopping from length to length.",
    )
    .number(
        "plain",
        "A page holds three values of `station`, PLAIN encoded: `Utrecht Centraal`, `Amsterdam Zuid` and `Eindhoven Centraal`. Their text is 16, 14 and 18 bytes long. How many bytes do the three values take?",
        60.0,
        "bytes",
        "Each string costs its text and a 4-byte length: (4 + 16) + (4 + 14) + (4 + 18) = 60 bytes. The lengths are a fifth of it, and on short strings such as `card_type` they are most of it.

48 counts the text alone. A reader could not tell where one name ends, since PLAIN has no separator and no terminator: only the lengths.",
    )
    .text(
        "`station` has a few hundred distinct values in millions of rows, and PLAIN writes `Utrecht Centraal` in full every time it occurs. **Dictionary encoding** writes each distinct value once:

- a **dictionary page** at the head of the column chunk: the distinct values, PLAIN encoded, in the order the writer first met them;
- then the data pages, which hold for every row the **index** of its value in the dictionary.

An index is a small number. With *d* distinct values the indices run from 0 to *d* − 1, and each fits in ⌈log₂ d⌉ bits: 2 bits for the 4 values of `card_type`, 6 bits for 50 lines. A data page begins with one byte that holds this bit width, and after it come the indices, each in exactly that many bits. How they are laid into bytes is the middle of this lesson.

A file's metadata calls this encoding `RLE_DICTIONARY`, or `PLAIN_DICTIONARY`: an older name for the same bytes, which parquet-java's default writer still uses. You know the idea already as a pandas categorical, and the Arrow lesson meets it again as a dictionary array.",
    )
    .figure(
        fig("enc-dict").set("distinct", 8),
        "A column of station names, the dictionary a writer builds from it, and each row's index in bits. Slide the number of distinct stations and watch the width of an index. Then slide the rows: which of the two parts of the dictionary encoding grows, and which stays?",
    )
    .goal(
        "sixbits",
        "Find the smallest number of distinct stations for which every index needs 6 bits.",
        fig("enc-dict").set("distinct", 8),
        "distinct=33",
        "Five bits name 32 values, the indices 0 to 31. The 33rd station gets index 32, which is `100000` in binary: six bits, and every row pays the sixth, not only the rows that hold the new station. At a million rows that one extra station costs 125 000 bytes.

After that nothing changes until the 65th. The width is ⌈log₂ d⌉: it steps up just past each power of two.",
    )
    .hint("How many values can 5 bits tell apart? The next one needs a sixth.")
    .about(
        "indices",
        "`station` has 300 distinct values in a column chunk of 10 000 000 rows. Dictionary encoded, with every index packed at the smallest width that works, how many megabytes do the indices take? (1 MB = 10⁶ bytes.)",
        11.25,
        0.06,
        "MB",
        "300 lies between 2⁸ = 256 and 2⁹ = 512, so an index needs 9 bits. 10 000 000 × 9 bits = 90 000 000 bits = 11 250 000 bytes, 11.25 MB.

The dictionary page is next to nothing: with names of 14 bytes on average it is 300 × (4 + 14) = 5 400 bytes. PLAIN would be 10 000 000 × 18 = 180 MB, so the dictionary makes the column 16 times smaller before any compressor has seen it.

10 MB is what 8 bits an index would give: one bit short, because 8 bits stop at 256 values.",
    )
    .hint("Find the bit width first: the smallest n with 2ⁿ ≥ 300.")
    .text(
        "A dictionary pays when values repeat, and it **stops paying** when most are distinct. Take `trip_id`: a million rows hold a million different ids, so the dictionary is the whole column, and 20 bits of index for every row come on top.

A writer cannot know this before it has seen the data. So it starts every column chunk with a dictionary and watches it grow. parquet-java, the library Apache Spark writes its files with, applies two tests. After the first page of a chunk it compares sizes: if the dictionary and the indices together are no smaller than the same values written PLAIN, it drops the dictionary on the spot and writes none. Otherwise it goes on until the dictionary page passes `parquet.dictionary.page.size`, 1 048 576 bytes by default. Then the writer **falls back**: the pages written so far stay as they are, and the rest of the chunk is written PLAIN. pyarrow has the same limit as `dictionary_pagesize_limit` (1 MB by default in pyarrow 26), and `use_dictionary`, which takes `True` (the default), `False` or the list of columns that are to have a dictionary. pyarrow makes no first-page test: it keeps the dictionary of every column until the page reaches the limit, and its footer does not say that a chunk fell back, because it lists `PLAIN`, `RLE` and `RLE_DICTIONARY` either way.

How many values is that? The dictionary page is PLAIN, so a card number of 16 digits kept as a string costs 20 bytes: 1 048 576 ÷ 20 = 52 428 of them fit. With parquet-java a column of card numbers never gets that far: its first page already shows that nearly every value is new, and the writer drops the dictionary there. With pyarrow it does: some 53 000 card numbers go into a dictionary that saves nothing, and only then does the rest of the chunk go PLAIN. Leave such a column out of `use_dictionary` yourself. `station` never comes near the limit.

The dictionary belongs to one column chunk, so every row group starts a new one. The worst case is a column whose first page compressed well and whose distinct values keep arriving: it falls back half-way through its chunk, carries a megabyte of dictionary and is still mostly PLAIN.",
    )
    .text(
        "The indices are small numbers, and two old ideas store small numbers well.

**Run-length encoding** replaces a run of equal values by one pair: the value, and how many times. In the order the rows arrived, the indices of `card_type` read something like `0 2 0 0 1 0 3 0`: runs of one or two, and a pair for each would be larger than the values. Sort the table by `card_type` and a million values are four runs. No value changed. The order of the rows decides everything, which is why the lesson on skipping comes back to what a table is sorted by.

**Bit-packing** ignores runs and gives every value exactly *w* bits, with no padding between values: *n* values take ⌈n × w ÷ 8⌉ bytes. Parquet fills each byte from its **least significant bit** upwards. The specification packs the numbers 0 to 7 at 3 bits as its example:

```
value     0   1   2   3   4   5   6   7
bits    000 001 010 011 100 101 110 111

byte 0   10 001 000    0x88
byte 1   1 100 011 0   0xC6
byte 2   111 110 10    0xFA
```

Read each byte from the right. The lowest three bits of byte 0 are value 0, the next three are value 1, and its top two bits are the low two bits of value 2, whose third bit is the lowest bit of byte 1. Eight values of 3 bits end exactly on a byte boundary, and so do eight values of any width.",
    )
    .word(
        "pack",
        "Pack the four values 3, 2, 1, 0 at 2 bits each, the way Parquet does. What is the byte, in hex?",
        &["0x1B", "1B"],
        "The first value takes the lowest bits: 3 in bits 0 and 1, 2 in bits 2 and 3, 1 in bits 4 and 5, 0 in bits 6 and 7. As a number that is 3 + 2 × 4 + 1 × 16 + 0 × 64 = 27, or `00 01 10 11` written with the top bit first: 0x1B.

0xE4 is what you get by writing the values left to right, `11 10 01 00`. That is the other bit order, the one of Parquet's deprecated BIT_PACKED encoding. In code the right order is the easy one: `byte |= value << (2 * i)`.",
    )
    .hint("The first value goes into the two lowest bits, the last into the two highest.")
    .text(
        "Runs need counts, and a count may be 3 or 3 million. Four fixed bytes would waste most of themselves on the small ones, so Parquet's encodings, its footer and the Snappy format of the next lesson all use a **variable-length integer**, or varint, in the form called ULEB128:

- cut the number into groups of 7 bits, the lowest group first;
- write each group in one byte, and set the byte's top bit to 1 if another byte follows, to 0 on the last.

300 is `1 0010 1100` in binary. Its lowest seven bits, `010 1100`, go out with the top bit set: `1010 1100` = `AC`. What is left, `10`, is the last byte: `02`. So 300 is written `AC 02`. A number below 2⁷ = 128 takes one byte, below 2¹⁴ = 16 384 two, and so on: 7 bits of number for each byte.

That is bad for a negative number, whose high bits are all ones in two's complement (the lesson on negative numbers in How bits move): −1 as a 64-bit varint is 10 bytes. **Zigzag** first folds the signed numbers onto the unsigned ones, small magnitudes to small numbers: 0 → 0, −1 → 1, 1 → 2, −2 → 3, 2 → 4.

```rust
fn zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

fn unzigzag(z: u64) -> i64 {
    (z >> 1) as i64 ^ -((z & 1) as i64)
}
```

`n >> 63` on an `i64` copies the sign bit into every place: all zeros for n ≥ 0, all ones below. So a number that is not negative becomes 2n, and a negative one becomes −2n − 1.",
    )
    .figure(
        fig("enc-varint").set("value", 300),
        "A number, cut into groups of 7 bits, and the bytes those groups become. Press bits of the number, or step it with the buttons, and watch where a new byte appears. Then switch to signed numbers and step below zero.",
    )
    .goal(
        "three",
        "Make a number whose varint is exactly 3 bytes long.",
        fig("enc-varint").set("value", 300),
        "bytes=3",
        "Two bytes carry 14 bits, so the first number that needs a third is 2¹⁴ = 16 384, written `80 80 01`. Three bytes carry 21 bits and reach 2²¹ − 1 = 2 097 151.

So one byte counts to 127, two to 16 383, three to about 2 million. Most counts in a Parquet page (a run length, a number of values) are one or two bytes.",
    )
    .hint("Two bytes hold 14 bits of number. Turn on a bit above them: any of bits 14 to 20.")
    .word(
        "zig",
        "A delta of −150 is written as a zigzag varint. What are its bytes, in hex?",
        &["AB 02", "0xAB02", "0xAB 0x02"],
        "Zigzag first: −150 is negative, so it becomes −2 × (−150) − 1 = 299. Then the varint of 299 = `1 0010 1011`: the low seven bits `010 1011` with the top bit set are `AB`, and the `10` that is left is `02`.

Without zigzag the same number would be ten bytes of mostly ones. With it, every value from −64 to 63 is one byte, and from −8 192 to 8 191 two.",
    )
    .hint("First fold the sign in: a negative n becomes −2n − 1. Then cut that number into groups of 7 bits.")
    .text(
        "Now the encoding that holds dictionary indices, and in a later lesson the levels of nested data. Parquet calls it `RLE`, and it is a **hybrid** of the two ideas: a sequence of runs, each of them run-length or bit-packed, all at one bit width *w* that the reader knows before it starts. Every run begins with a varint whose lowest bit says which kind it is:

```
run-length    header = count << 1            lowest bit 0
              then the repeated value in ⌈w ÷ 8⌉ bytes

bit-packed    header = (groups << 1) | 1     lowest bit 1
              then groups × 8 values, bit-packed: groups × w bytes
```

A bit-packed run always holds a multiple of 8 values, so it ends on a byte boundary whatever *w* is. When the data ends in the middle of a group the writer fills the group with zeros. The reader knows from the page's header how many values there are, and stops there.

Two runs at w = 2, as bytes:

- 28 times the value 0: the header is 28 << 1 = 56 = `38`, then the value in one byte: `38 00`.
- The eight values `1 2 3 0 1 2 3 0`: the header is (1 << 1) | 1 = `03`, then two bytes of four values each, both 1 + 2 × 4 + 3 × 16 = `39`. Together `03 39 39`.

The specification fixes what a reader must accept, not which runs a writer chooses. parquet-java's writer works through the column in groups of 8. Where 8 or more equal values begin at the start of a group, it writes one run-length run for as long as the repeat lasts. Everything else goes into bit-packed groups. A repeat shorter than 8 is never a run of its own: at a small width, the two bytes of a header and a value would be more than the bits they replace.",
    )
    .figure(
        fig("enc-hybrid"),
        "64 values of `card_type` as 2-bit dictionary indices, in the order the rows arrived, and the runs and bytes parquet-java's encoder writes for them. Sort the column, shuffle it, or press a value to change it. Try columns with 2 and with 8 distinct values as well.",
    )
    .goal(
        "sorted",
        "The 64 values take 17 bytes as they arrived. Bring them down to 8 bytes or fewer.",
        fig("enc-hybrid"),
        "at_most=8",
        "Sorting gives runs of 28, 18, 12 and 6. The first three become run-length runs of 2 bytes each. The last is too short for the encoder to count it as a run, so its six values are padded to a group of 8 and bit-packed: 3 bytes, 9 in all.

To get under that, change the column until no short tail is left. Turn two of the twelve 2s into 3s, for example, and the runs are 28, 18, 10 and 8: four run-length runs, 8 bytes. Turning the six 3s into 2s leaves three runs and 6 bytes.

The lesson for a real table: sorting pays by the length of the runs it makes. A run of a thousand values costs 3 bytes, and a run of a million costs 4.",
    )
    .hint("Sort first. Then look at the run the encoder did not write as a run-length run: it is shorter than 8. Press values next to it until it is long enough, or until it is gone.")
    .number(
        "fourruns",
        "A row group holds 1 000 000 rows sorted by `card_type`, 250 000 for each of its 4 values. Suppose one data page held all the indices. How many bytes would they take in the hybrid encoding?",
        16.0,
        "bytes",
        "Four run-length runs. Each header is 250 000 << 1 = 500 000, which lies between 2¹⁴ and 2²¹ and so is a varint of 3 bytes. Each value has w = 2 and takes ⌈2 ÷ 8⌉ = 1 byte. That is 4 bytes a run and 16 bytes in all.

Unsorted, the same indices are bit-packed: 1 000 000 × 2 bits = 250 000 bytes. As PLAIN strings of, say, 9 bytes each they would be 13 MB. So the dictionary made the column 52 times smaller, and the sort made it another 15 000 times smaller.

A real writer cuts a chunk into pages (parquet-java at 20 000 rows by default, `parquet.page.row.count.limit`), so this row group has 50 pages with a run or two in each. Even so, the runs come to a few hundred bytes for a million values.",
    )
    .hint("How many runs are there? For each: how many bytes is the varint of 250 000 << 1, and how many bytes does a 2-bit value take?")
    .text(
        "A dictionary does nothing for `trip_id` or `started_at`: nearly every value is new. But they **rise**, and in small steps. **Delta encoding** keeps the first value and then only the differences, which are small numbers again. Parquet's form of it for INT32 and INT64 is `DELTA_BINARY_PACKED`:

- A header of four varints: the number of values in a block (a multiple of 128), the number of miniblocks in a block, the total number of values, and the first value (zigzag).
- Then the deltas, in **blocks**. A block starts with its **minimum delta** as a zigzag varint. The minimum is subtracted from every delta of the block, so what remains is never negative, and small.
- A block is cut into **miniblocks** (of a multiple of 32 values). Each is bit-packed at its own width, the smallest that holds its largest value, and the widths stand one byte each after the minimum delta.

The specification works one small case. Its block has 8 values in a single miniblock, too small to be valid in a file and easy to follow:

```
values             7   5   3   1   2   3   4   5
deltas                −2  −2  −2   1   1   1   1
minimum delta         −2
deltas − minimum       0   0   0   3   3   3   3     2 bits each

header   08 01 08 0E   block of 8, 1 miniblock, 8 values, first value 7
block    03 02 C0 3F   minimum −2 (zigzag 3), width 2, then 8 × 2 bits
```

Eight bytes, where PLAIN takes 32 for eight INT32 values. Notice what the minimum did: the steps were −2 and +1, and what got stored were 0 and 3. The *size* of a step is stored once a block, in the minimum, and costs next to nothing. Its *spread* within a block is what costs.

parquet-java writes blocks of 128 values in 4 miniblocks of 32. pyarrow does the same for INT32, and writes INT64 in blocks of 256 values, in 4 miniblocks of 64.",
    )
    .figure(
        fig("enc-delta").set("jitter", 15),
        "129 values of `started_at` in milliseconds: a check-in every 400 ms, plus a jitter you set. The bars are the bits each delta needs once the block's minimum is taken off, and each miniblock packs at the height of its tallest bar. Add a pause, then a late row, and compare what each does to the *other* miniblocks.",
    )
    .goal(
        "tight",
        "One row of this column arrived an hour late. Bring the column under 3 bits a value.",
        fig("enc-delta").set("jitter", 15).set("odd", "late"),
        "bits_below=3",
        "Two things were in the way.

The late row is a step of about −3 600 000 ms, and it becomes the minimum delta of the whole block. Subtracting it lifts every other delta by about 3 600 000, so all four miniblocks need 22 or 23 bits. A pause is a large step *forward*: it leaves the minimum alone and widens only its own miniblock. So a column that is nearly sorted pays for each row out of order with a block of 128 values, and sorting by `started_at` before writing removes the cost.

Then the jitter: gaps that vary by up to 15 ms need 4 bits each. With up to 1 ms they need 1 bit, and the 129 values take 33 bytes, 2.05 bits a value, against 1 032 bytes PLAIN. Delta encoding removes what is predictable, the step. What remains is the noise, and no encoding removes that.",
    )
    .hint("Look at the minimum delta while the late row is there. Then ask how many bits a miniblock needs for a jitter of up to 15 ms, and for less.")
    .about(
        "deltabits",
        "`trip_id` rises by exactly 1 from row to row. A page holds 1 000 001 of them as DELTA_BINARY_PACKED, in blocks of 128 deltas with 4 miniblocks. How many bits does a full block take for each of its values?",
        0.31,
        0.01,
        "bits",
        "Every delta is 1, so the minimum delta is 1 and every delta less the minimum is 0: all four miniblocks have width 0 and no bytes at all. A block is then its minimum delta (zigzag 2, one byte: `02`) and four width bytes (`00 00 00 00`): 5 bytes for 128 values, 40 ÷ 128 = 0.3125 bits a value.

The million deltas are 7 813 blocks, 39 065 bytes, and the header adds 7 when the first id is small: 39 072 bytes against 8 000 008 for PLAIN INT64. An id that rises by 1 is nearly free, and so is one that rises by 1 000: the step is stored once a block, as its minimum delta, and costs a byte more there.",
    )
    .hint("What is every delta less the minimum? Then count the bytes of a block: one varint and four widths.")
    .text(
        r#"Three relatives of delta encoding, each in a line:

- `DELTA_LENGTH_BYTE_ARRAY` for strings: all the lengths first, delta-packed as above, then all the text end to end. The 4-byte length of every value shrinks to a few bits.
- `DELTA_BYTE_ARRAY`, for strings in sorted order: for each one, how many bytes it shares with the start of the one before, and the rest. After `Amsterdam Amstel`, the value `Amsterdam Centraal` is the pair (10, `Centraal`).
- `BYTE_STREAM_SPLIT` for floats such as `distance_km`: it saves nothing by itself. It writes the first byte of every value, then the second byte of every value, and so on. The bytes that hold sign and exponent are alike from row to row, and side by side they compress far better in the next stage.

Encoded data is not only smaller, it can be **computed on**. Take `WHERE station = 'Utrecht Centraal'` on a dictionary-encoded chunk:

1. Look the string up in the chunk's dictionary: one pass over a few hundred values. Say it has index 3.
2. Compare the indices with 3. That is a comparison of small integers, and a run-length run of 20 000 threes is answered by one of them.
3. If the string is not in the dictionary at all, no row of this chunk can match, and the reader drops the whole row group, every column of it, unread. parquet-java does this by default (`parquet.filter.dictionary.enabled`). It can only do so for a chunk that did not fall back to PLAIN.

Which encoding for which column of `trips`:

- `trip_id`, `started_at`: delta. The first costs a third of a bit a value with parquet-java and a sixth with pyarrow's larger blocks, the second what its jitter costs, if the rows are in order.
- `station`, `line`, `card_type`: dictionary, at about 9, 6 and 2 bits, and far less where the table is sorted or clustered on them.
- `fare_cents`: dictionary as well. A fare table has few distinct prices, and a dictionary holds numbers as readily as strings.
- `distance_km`: nearly all distinct, so PLAIN, or `BYTE_STREAM_SPLIT` in front of a compressor.
- `note`: mostly null, and a null stores no value at all. That is the lesson on nested data.

What your tools do unless you say otherwise: parquet-java (and so Spark) tries a dictionary on every column except booleans (and fixed-length byte arrays) and falls back to PLAIN, because `parquet.writer.version` defaults to `PARQUET_1_0`. With `PARQUET_2_0` its fallback is `DELTA_BINARY_PACKED` for integers and `DELTA_BYTE_ARRAY` for strings. Check that every engine that reads the table accepts those pages before you switch. pyarrow lets you choose by column:

```python
pq.write_table(
    trips,
    "trips.parquet",
    use_dictionary=["station", "line", "card_type", "fare_cents"],
    column_encoding={
        "trip_id": "DELTA_BINARY_PACKED",
        "started_at": "DELTA_BINARY_PACKED",
    },
)
```

A column may have a dictionary or an entry in `column_encoding`, not both: name it in both and pyarrow raises `ValueError: To use 'column_encoding' set 'use_dictionary' to False`. Columns in neither are written PLAIN.

To see what a file used, read `pq.ParquetFile("trips.parquet").metadata.row_group(0).column(2).encodings`. A dictionary-encoded chunk from pyarrow typically names `PLAIN` (its dictionary page), `RLE` (its levels) and `RLE_DICTIONARY`; one from Spark says `PLAIN_DICTIONARY`."#,
    )
    .text(
        "**What you can do now**

- Write a value as PLAIN, and a string column's size as rows × (4 + length).
- Size a dictionary-encoded column from its distinct values and rows, at ⌈log₂ d⌉ bits an index, and say when a writer gives the dictionary up.
- Pack small values into bytes lowest bit first, and read them back.
- Write and read a varint and a zigzag varint.
- Encode a column of indices as Parquet's hybrid runs, byte for byte, and predict what sorting does to it.
- Delta-encode a rising column into a block: minimum delta, widths, miniblocks, and say what a row out of order costs.
- Choose an encoding for a column from its type, its distinct values and its order.

Next: compression, what it costs and what it saves.",
    )
}

// The pieces every encoding here is made of.

/// `bytes` as hex pairs with spaces between: "AC 02".
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A slider's value as a whole stop from 0 to `max`.
fn stop(value: f64, max: usize) -> usize {
    if value.is_nan() {
        return 0;
    }
    value.round().clamp(0.0, max as f64) as usize
}

/// The next number of a small fixed generator, so that a column looks
/// random and is the same every time.
fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state >> 33
}

/// `value` as a ULEB128 varint: seven bits a byte, the lowest first, the
/// top bit of a byte set when another follows.
pub fn uleb(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

/// A signed number folded onto the unsigned ones: 0, −1, 1, −2 become
/// 0, 1, 2, 3.
pub fn zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

/// The number [`zigzag`] folded.
pub fn unzigzag(z: u64) -> i64 {
    (z >> 1) as i64 ^ -((z & 1) as i64)
}

/// The bits it takes to write `max`: 0 for 0, 9 for 299.
pub fn width_of(max: u64) -> u32 {
    64 - max.leading_zeros()
}

/// `values` at `width` bits each with nothing between them, each byte
/// filled from its least significant bit: Parquet's bit-packing.
pub fn pack(values: &[u64], width: u32) -> Vec<u8> {
    let width = width as usize;
    let mut out = vec![0_u8; (values.len() * width).div_ceil(8)];
    for (i, value) in values.iter().enumerate() {
        for k in 0..width {
            if value >> k & 1 == 1 {
                let bit = i * width + k;
                out[bit / 8] |= 1 << (bit % 8);
            }
        }
    }
    out
}

/// The bytes of PLAIN strings: a 4-byte length and the text of each.
pub fn plain_bytes(values: &[&str]) -> u64 {
    values.iter().map(|v| 4 + v.len() as u64).sum()
}

/// `column` dictionary encoded: its distinct values in the order they
/// first appear, and the index of each row's value among them.
pub fn dictionary<'a>(column: &[&'a str]) -> (Vec<&'a str>, Vec<u64>) {
    let mut values: Vec<&str> = Vec::new();
    let mut indices = Vec::with_capacity(column.len());
    for value in column {
        let at = values.iter().position(|v| v == value).unwrap_or_else(|| {
            values.push(value);
            values.len() - 1
        });
        indices.push(at as u64);
    }
    (values, indices)
}

// The hybrid of run-length and bit-packed runs.

/// The two kinds of run in Parquet's hybrid encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    /// One value and how many times it repeats.
    Repeat,
    /// Groups of eight values, bit-packed.
    Packed,
}

/// One run of the hybrid encoding, with the bytes it is written as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub kind: RunKind,
    /// The first value of the column it covers.
    pub start: usize,
    /// How many of the column's values it covers.
    pub covers: usize,
    /// How many values it says it holds: more than it covers when its
    /// last group was filled up with zeros.
    pub holds: usize,
    /// The value a run-length run repeats.
    pub value: u64,
    /// The varint it begins with.
    pub header: Vec<u8>,
    /// What follows the header.
    pub body: Vec<u8>,
}

impl Run {
    /// The bytes of the run.
    pub fn size(&self) -> usize {
        self.header.len() + self.body.len()
    }
}

/// parquet-java ends a bit-packed run at this many groups, so that its
/// header stays one byte.
const MOST_GROUPS: usize = 63;

fn repeated(start: usize, count: usize, value: u64, width: u32) -> Run {
    let bytes = (width as usize).div_ceil(8);
    Run {
        kind: RunKind::Repeat,
        start,
        covers: count,
        holds: count,
        value,
        header: uleb((count as u64) << 1),
        body: value.to_le_bytes()[..bytes].to_vec(),
    }
}

/// Packs one group of eight, into the last run when that is a bit-packed
/// run with room, into a new one otherwise. `real` of the eight are the
/// column's values; the rest is padding.
fn add_group(
    runs: &mut Vec<Run>,
    open: &mut bool,
    start: usize,
    group: &[u64],
    real: usize,
    width: u32,
) {
    let full = runs.last().is_some_and(|r| r.holds >= 8 * MOST_GROUPS);
    if !*open || full {
        runs.push(Run {
            kind: RunKind::Packed,
            start,
            covers: 0,
            holds: 0,
            value: 0,
            header: Vec::new(),
            body: Vec::new(),
        });
        *open = true;
    }
    if let Some(run) = runs.last_mut() {
        run.covers += real;
        run.holds += 8;
        run.body.extend(pack(group, width));
        run.header = uleb(((run.holds / 8) as u64) << 1 | 1);
    }
}

/// `values` in Parquet's hybrid of run-length and bit-packed runs at
/// `width` bits, with the runs chosen as parquet-java's
/// `RunLengthBitPackingHybridEncoder` chooses them: values are taken in
/// groups of eight, and eight or more equal values that begin where a
/// group begins are one run-length run.
pub fn hybrid(values: &[u64], width: u32) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    // Whether the last run is a bit-packed one that may take more groups.
    let mut open = false;
    let mut buffered: Vec<u64> = Vec::with_capacity(8);
    let mut previous = None;
    let mut repeat = 0;
    for (at, value) in values.iter().copied().enumerate() {
        if previous == Some(value) {
            repeat += 1;
            if repeat >= 8 {
                // Certainly a run-length run: only count from here on.
                continue;
            }
        } else {
            if repeat >= 8 {
                runs.push(repeated(at - repeat, repeat, previous.unwrap_or(0), width));
                open = false;
                buffered.clear();
            }
            repeat = 1;
            previous = Some(value);
        }
        buffered.push(value);
        if buffered.len() == 8 {
            add_group(&mut runs, &mut open, at + 1 - 8, &buffered, 8, width);
            buffered.clear();
            // Some repeats may have gone into the group just packed.
            repeat = 0;
        }
    }
    let end = values.len();
    if repeat >= 8 {
        runs.push(repeated(end - repeat, repeat, previous.unwrap_or(0), width));
    } else if !buffered.is_empty() {
        let real = buffered.len();
        buffered.resize(8, 0);
        add_group(&mut runs, &mut open, end - real, &buffered, real, width);
    }
    runs
}

// DELTA_BINARY_PACKED.

/// One block of deltas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub min_delta: i64,
    /// The bit width of each miniblock of the block.
    pub widths: Vec<u32>,
    /// The block's deltas less the minimum.
    pub relative: Vec<u64>,
    /// The minimum delta as a zigzag varint.
    pub min_bytes: Vec<u8>,
    /// The bit-packed miniblocks, end to end.
    pub packed: Vec<u8>,
}

impl Block {
    /// The bytes of the block.
    pub fn size(&self) -> usize {
        self.min_bytes.len() + self.widths.len() + self.packed.len()
    }
}

/// A column as DELTA_BINARY_PACKED.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delta {
    /// Block size, miniblocks in a block, number of values, first value.
    pub header: Vec<u8>,
    pub blocks: Vec<Block>,
}

impl Delta {
    /// The bytes of the header and of every block.
    pub fn size(&self) -> usize {
        self.header.len() + self.blocks.iter().map(Block::size).sum::<usize>()
    }
}

/// `values` as DELTA_BINARY_PACKED with `block` deltas to a block, in
/// `minis` miniblocks. Differences wrap, as the specification asks.
pub fn delta_packed(values: &[i64], block: usize, minis: usize) -> Delta {
    let mut header = uleb(block as u64);
    header.extend(uleb(minis as u64));
    header.extend(uleb(values.len() as u64));
    header.extend(uleb(zigzag(values.first().copied().unwrap_or(0))));
    let deltas: Vec<i64> = values.windows(2).map(|w| w[1].wrapping_sub(w[0])).collect();
    let per_mini = block / minis;
    let blocks = deltas
        .chunks(block)
        .map(|chunk| {
            let min_delta = chunk.iter().copied().min().unwrap_or(0);
            let relative: Vec<u64> = chunk
                .iter()
                .map(|d| d.wrapping_sub(min_delta) as u64)
                .collect();
            // A miniblock the last block does not need keeps width 0
            // and has no bytes.
            let mut widths = vec![0; minis];
            let mut packed = Vec::new();
            for (mini, part) in relative.chunks(per_mini).enumerate() {
                widths[mini] = width_of(part.iter().copied().max().unwrap_or(0));
                // A miniblock is always written whole.
                let mut whole = part.to_vec();
                whole.resize(per_mini, 0);
                packed.extend(pack(&whole, widths[mini]));
            }
            Block {
                min_delta,
                widths,
                relative,
                min_bytes: uleb(zigzag(min_delta)),
                packed,
            }
        })
        .collect();
    Delta { header, blocks }
}

// A column of station names and its dictionary.

/// Railway stations of the Netherlands, larger ones first.
const STATIONS: [&str; 64] = [
    "Utrecht Centraal",
    "Amsterdam Centraal",
    "Rotterdam Centraal",
    "Den Haag Centraal",
    "Schiphol Airport",
    "Leiden Centraal",
    "Eindhoven Centraal",
    "Amsterdam Zuid",
    "Arnhem Centraal",
    "Amersfoort Centraal",
    "Zwolle",
    "Groningen",
    "Nijmegen",
    "Haarlem",
    "Breda",
    "Tilburg",
    "'s-Hertogenbosch",
    "Delft",
    "Dordrecht",
    "Maastricht",
    "Amsterdam Sloterdijk",
    "Amsterdam Amstel",
    "Den Haag HS",
    "Almere Centrum",
    "Hilversum",
    "Gouda",
    "Zaandam",
    "Alkmaar",
    "Leeuwarden",
    "Enschede",
    "Deventer",
    "Apeldoorn",
    "Venlo",
    "Roermond",
    "Sittard",
    "Heerlen",
    "Hengelo",
    "Assen",
    "Lelystad Centrum",
    "Hoorn",
    "Den Helder",
    "Vlissingen",
    "Middelburg",
    "Roosendaal",
    "Bergen op Zoom",
    "Zutphen",
    "Ede-Wageningen",
    "Woerden",
    "Alphen aan den Rijn",
    "Weesp",
    "Duivendrecht",
    "Rotterdam Blaak",
    "Schiedam Centrum",
    "Driebergen-Zeist",
    "Oss",
    "Helmond",
    "Weert",
    "Zandvoort aan Zee",
    "Castricum",
    "Heerhugowaard",
    "Enkhuizen",
    "Kampen",
    "Meppel",
    "Hoogeveen",
];

/// The rows the dictionary figure generates; a longer column is these
/// repeated.
const SAMPLE: usize = 1000;
/// The numbers of rows its slider stops at.
const ROWS: [u64; 6] = [1_000, 10_000, 100_000, 1_000_000, 10_000_000, 100_000_000];

/// The first [`SAMPLE`] rows of a column that holds the first `distinct`
/// stations, each as likely as another.
fn station_column(distinct: usize) -> Vec<&'static str> {
    let mut state = 0x2545_F491_4F6C_DD1D;
    (0..SAMPLE)
        .map(|_| STATIONS[(next(&mut state) % distinct as u64) as usize])
        .collect()
}

/// A column of station names, dictionary encoded.
#[derive(Clone, Debug)]
pub struct Dict {
    distinct: usize,
    /// Which of [`ROWS`].
    rows: usize,
}

/// What the dictionary encoder made of the column.
struct Encoded {
    column: Vec<&'static str>,
    values: Vec<&'static str>,
    indices: Vec<u64>,
    width: u32,
    /// Bytes of the whole column as PLAIN.
    plain: u64,
    /// Bytes of the dictionary page.
    page: u64,
    /// Bytes of the indices, bit-packed.
    packed: u64,
}

impl Dict {
    /// `distinct` stations (1 to 64) and `rows` (the nearest stop).
    pub fn new(spec: &FigureSpec) -> Self {
        let rows = u64::try_from(spec.whole("rows", 1_000_000)).unwrap_or(0);
        Self {
            distinct: usize::try_from(spec.whole("distinct", 8).clamp(1, 64)).unwrap_or(8),
            rows: (0..ROWS.len())
                .min_by_key(|i| ROWS[*i].abs_diff(rows))
                .unwrap_or(3),
        }
    }

    fn rows(&self) -> u64 {
        ROWS[self.rows]
    }

    fn encoded(&self) -> Encoded {
        let column = station_column(self.distinct);
        let (values, indices) = dictionary(&column);
        let width = width_of(values.len() as u64 - 1);
        let repeats = self.rows() / SAMPLE as u64;
        Encoded {
            plain: plain_bytes(&column) * repeats,
            page: plain_bytes(&values),
            packed: (self.rows() * u64::from(width)).div_ceil(8),
            column,
            values,
            indices,
            width,
        }
    }
}

/// How many times smaller `small` is than `large`, as it is said.
fn times(large: u64, small: u64) -> String {
    let ratio = large as f64 / small.max(1) as f64;
    tidy(ratio, if ratio < 10.0 { 1 } else { 0 })
}

impl Figure for Dict {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        const SHOWN: usize = 6;
        let mut svg = Svg::new();
        let e = self.encoded();
        let width = e.width as usize;
        svg.text((6.0, 13.0), "lf-small lf-muted", "the column");
        svg.text(
            (204.0, 13.0),
            "lf-end lf-small lf-muted",
            &format!("its index, in {}", counted(width, "bit", "bits")),
        );
        svg.text(
            (214.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "dictionary page: {}",
                counted(e.values.len(), "value", "values")
            ),
        );
        svg.rect((2.0, 20.0, 204.0, 110.0), 4.0, "lf-box");
        svg.rect((212.0, 20.0, 186.0, 110.0), 4.0, "lf-box");
        for row in 0..SHOWN {
            let y = 37.0 + 17.0 * row as f64;
            let index = e.indices[row];
            svg.text((8.0, y), "lf-small", e.column[row]);
            svg.text((152.0, y), "lf-end lf-mono lf-small", &index.to_string());
            if width == 0 {
                svg.text((160.0, y), "lf-small lf-muted", "no bits");
            } else {
                svg.text(
                    (160.0, y),
                    "lf-mono lf-small lf-accent",
                    &format!("{index:0width$b}"),
                );
            }
        }
        let listed = if e.values.len() > SHOWN {
            SHOWN - 1
        } else {
            e.values.len()
        };
        for (at, value) in e.values.iter().take(listed).enumerate() {
            let y = 37.0 + 17.0 * at as f64;
            svg.text((232.0, y), "lf-end lf-mono lf-small", &at.to_string());
            svg.text((240.0, y), "lf-small", value);
        }
        if e.values.len() > listed {
            svg.text(
                (240.0, 37.0 + 17.0 * listed as f64),
                "lf-small lf-muted",
                &format!("… and {} more", e.values.len() - listed),
            );
        }
        // The two sizes, to one scale.
        let total = e.page + e.packed;
        let scale = 388.0 / e.plain.max(total) as f64;
        svg.text(
            (6.0, 149.0),
            "lf-small",
            &format!("PLAIN, {} rows", grouped(u128::from(self.rows()))),
        );
        svg.text(
            (394.0, 149.0),
            "lf-end lf-small lf-bold",
            &bytes(e.plain as f64),
        );
        svg.rect(
            (6.0, 154.0, (e.plain as f64 * scale).max(2.0), 12.0),
            2.0,
            "lf-c1",
        );
        svg.text((6.0, 185.0), "lf-small", "dictionary page + indices");
        svg.text(
            (394.0, 185.0),
            "lf-end lf-small lf-bold",
            &format!("{} + {}", bytes(e.page as f64), bytes(e.packed as f64)),
        );
        let page = (e.page as f64 * scale).max(2.0);
        svg.rect((6.0, 190.0, page, 12.0), 2.0, "lf-c2");
        if e.packed > 0 {
            svg.rect(
                (6.0 + page, 190.0, (e.packed as f64 * scale).max(2.0), 12.0),
                2.0,
                "lf-c3",
            );
        }
        let verdict = if total < e.plain {
            format!("{} times smaller", times(e.plain, total))
        } else {
            "no smaller than PLAIN".to_owned()
        };
        svg.text(
            (200.0, 232.0),
            "lf-mid lf-big",
            &format!("{} an index · {verdict}", counted(width, "bit", "bits")),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "distinct",
                "Distinct stations",
                (1.0, 64.0, 1.0),
                self.distinct as f64,
                self.distinct.to_string(),
            ),
            slider(
                "rows",
                "Rows",
                (0.0, (ROWS.len() - 1) as f64, 1.0),
                self.rows as f64,
                grouped(u128::from(self.rows())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("distinct") {
            self.distinct = stop(value, 64).max(1);
        }
        if let Some(value) = action.set("rows") {
            self.rows = stop(value, ROWS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let e = self.encoded();
        let total = e.page + e.packed;
        let indices = if e.width == 0 {
            "the indices need no bits at all".to_owned()
        } else {
            format!(
                "the indices, {} each, take {}",
                counted(e.width as usize, "bit", "bits"),
                bytes(e.packed as f64)
            )
        };
        format!(
            "{} in {} rows: PLAIN takes {}; the dictionary page takes {} and {indices}, {} times smaller in all.",
            counted(e.values.len(), "distinct station", "distinct stations"),
            grouped(u128::from(self.rows())),
            bytes(e.plain as f64),
            bytes(e.page as f64),
            times(e.plain, total),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "distinct" => want.parse() == Ok(self.distinct),
            "width" => want.parse() == Ok(self.encoded().width),
            "rows" => want.parse() == Ok(self.rows()),
            _ => false,
        })
    }
}

// A number as a varint.

/// The bits of number the varint figure shows: four groups of seven.
const VARINT_BITS: u32 = 28;
const VARINT_MOST: u64 = (1 << VARINT_BITS) - 1;

/// A number, its groups of seven bits and the bytes of its varint, with
/// zigzag in front for a signed one.
#[derive(Clone, Debug)]
pub struct Varint {
    /// What the varint holds: the number, or its zigzag when signed.
    stored: u64,
    signed: bool,
}

impl Varint {
    /// `value` to start from, and `signed` to fold it with zigzag first.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            stored: 0,
            signed: spec.flag("signed"),
        };
        me.put(spec.whole("value", 300));
        me
    }

    /// The number as it is read.
    fn number(&self) -> i64 {
        if self.signed {
            unzigzag(self.stored)
        } else {
            self.stored as i64
        }
    }

    /// The smallest and the largest number the figure's bits hold.
    fn range(&self) -> (i64, i64) {
        if self.signed {
            (unzigzag(VARINT_MOST), unzigzag(VARINT_MOST - 1))
        } else {
            (0, VARINT_MOST as i64)
        }
    }

    fn put(&mut self, number: i64) {
        let (min, max) = self.range();
        let number = number.clamp(min, max);
        self.stored = if self.signed {
            zigzag(number)
        } else {
            number as u64
        };
    }

    fn bytes(&self) -> Vec<u8> {
        uleb(self.stored)
    }
}

impl Figure for Varint {
    fn size(&self) -> (u32, u32) {
        (400, 224)
    }

    fn draw(&self) -> String {
        const PITCH: f64 = 98.0;
        let mut svg = Svg::new();
        let out = self.bytes();
        svg.text(
            (200.0, 18.0),
            "lf-mid lf-big",
            &minus_grouped(self.number()),
        );
        let how = if self.signed {
            format!(
                "zigzag: (n << 1) ^ (n >> 63) = {}, in binary:",
                grouped(u128::from(self.stored))
            )
        } else {
            "an unsigned number, in binary:".to_owned()
        };
        svg.text((200.0, 35.0), "lf-mid lf-small lf-muted", &how);
        // The number's bits, the highest group on the left.
        for group in 0..4_u32 {
            let left = 6.0 + f64::from(3 - group) * PITCH;
            let tint = format!("lf-c{}", group + 1);
            svg.rect((left, 42.0, 94.0, 30.0), 4.0, &tint);
            for place in 0..7_u32 {
                let bit = group * 7 + 6 - place;
                let on = self.stored >> bit & 1 == 1;
                let x = left + 1.5 + 13.0 * f64::from(place);
                let label = format!(
                    "Bit {bit}, worth {}: {}",
                    grouped(1 << bit),
                    if on { "on" } else { "off" }
                );
                svg.hit(&format!("bit:{bit}"), &label, |s| {
                    s.rect(
                        (x + 0.5, 45.0, 12.0, 24.0),
                        2.0,
                        if on { "lf-bit lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (x + 6.5, 61.0),
                        if on {
                            "lf-mid lf-mono lf-small lf-on-ink"
                        } else {
                            "lf-mid lf-mono lf-small"
                        },
                        if on { "1" } else { "0" },
                    );
                });
            }
            svg.text(
                (left + 47.0, 86.0),
                "lf-mid lf-small lf-muted",
                &format!("bits {}–{}", group * 7, group * 7 + 6),
            );
        }
        svg.text(
            (200.0, 106.0),
            "lf-mid lf-small",
            "each group becomes a byte, the lowest group first:",
        );
        // The bytes, in the order they are written.
        for at in 0..4_usize {
            let left = 6.0 + at as f64 * PITCH;
            let Some(byte) = out.get(at) else {
                svg.rect((left, 114.0, 94.0, 30.0), 4.0, "lf-soft");
                svg.text(
                    (left + 47.0, 133.0),
                    "lf-mid lf-small lf-muted",
                    "not written",
                );
                continue;
            };
            svg.rect((left, 114.0, 94.0, 30.0), 4.0, &format!("lf-c{}", at + 1));
            for place in 0..8_u32 {
                let on = byte >> (7 - place) & 1 == 1;
                let x = left + 1.0 + 11.5 * f64::from(place);
                let class = match (place, on) {
                    (0, true) => "lf-fill-accent",
                    _ => "lf-box",
                };
                svg.rect((x + 0.5, 117.0, 10.5, 24.0), 2.0, class);
                svg.text(
                    (x + 5.75, 133.0),
                    if place == 0 {
                        "lf-mid lf-mono lf-small lf-bold"
                    } else {
                        "lf-mid lf-mono lf-small"
                    },
                    if on { "1" } else { "0" },
                );
            }
            svg.text(
                (left + 47.0, 166.0),
                "lf-mid lf-digit",
                &format!("{byte:02X}"),
            );
            svg.text(
                (left + 47.0, 182.0),
                "lf-mid lf-small lf-muted",
                if byte & 0x80 == 0 {
                    "top bit 0: last"
                } else {
                    "top bit 1: more"
                },
            );
        }
        svg.text(
            (200.0, 212.0),
            "lf-mid lf-big",
            &format!(
                "written as {} · {}",
                hex(&out),
                counted(out.len(), "byte", "bytes")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (min, max) = self.range();
        vec![
            toggle("signed", "Signed number: zigzag first", self.signed),
            button("dec", "− 1", self.number() > min),
            button("inc", "+ 1", self.number() < max),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bit) = action.hit("bit:").and_then(|b| b.parse::<u32>().ok())
            && bit < VARINT_BITS
        {
            self.stored ^= 1 << bit;
        }
        match action.pressed() {
            Some("signed") => {
                let number = self.number();
                self.signed = !self.signed;
                self.put(number);
            }
            Some("dec") => self.put(self.number() - 1),
            Some("inc") => self.put(self.number() + 1),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let out = self.bytes();
        let number = minus_grouped(self.number());
        let size = counted(out.len(), "byte", "bytes");
        if self.signed {
            format!(
                "{number} becomes {} by zigzag, and that is written as the {size} {}: seven bits of it in each byte, the lowest first.",
                grouped(u128::from(self.stored)),
                hex(&out),
            )
        } else {
            format!(
                "{number} is written as the {size} {}: seven bits of it in each byte, the lowest first, and a top bit that says whether another byte follows.",
                hex(&out),
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "bytes" => want.parse() == Ok(self.bytes().len()),
            "value" => want.parse() == Ok(self.number()),
            "signed" => (want == "1") == self.signed,
            "ones" => want.parse() == Ok(self.stored.count_ones()),
            "hex" => want.eq_ignore_ascii_case(&hex(&self.bytes()).replace(' ', "")),
            _ => false,
        })
    }
}

// A short column through the hybrid encoder.

/// The values of the hybrid figure's column.
const CELLS: usize = 64;
/// For each choice of distinct values: how often each occurs.
const SHARES: [&[usize]; 3] = [&[40, 24], &[28, 18, 12, 6], &[16, 12, 10, 8, 7, 5, 4, 2]];

/// How the column of the hybrid figure is ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Shuffled,
    Sorted,
    Edited,
}

/// A column of small numbers, and the runs and bytes the hybrid encoder
/// writes for it.
#[derive(Clone, Debug)]
pub struct Hybrid {
    values: Vec<u64>,
    /// Which of [`SHARES`].
    kinds: usize,
    order: Order,
    /// Where the generator stands, so that each shuffle is a new one.
    seed: u64,
}

impl Hybrid {
    /// `distinct` values (2, 4 or 8), and `sorted` to start in order.
    pub fn new(spec: &FigureSpec) -> Self {
        let kinds = match spec.whole("distinct", 4) {
            ..=2 => 0,
            3..=5 => 1,
            _ => 2,
        };
        let mut me = Self {
            values: Vec::new(),
            kinds,
            order: Order::Sorted,
            seed: 0x9E37_79B9_7F4A_7C15,
        };
        me.sort();
        if !spec.flag("sorted") {
            me.shuffle();
        }
        me
    }

    fn distinct(&self) -> usize {
        SHARES[self.kinds].len()
    }

    fn width(&self) -> u32 {
        width_of(self.distinct() as u64 - 1)
    }

    /// The column in order, with each value as often as its share.
    fn sort(&mut self) {
        self.values = SHARES[self.kinds]
            .iter()
            .enumerate()
            .flat_map(|(value, count)| std::iter::repeat_n(value as u64, *count))
            .collect();
        self.order = Order::Sorted;
    }

    fn shuffle(&mut self) {
        self.sort();
        for i in (1..self.values.len()).rev() {
            let j = (next(&mut self.seed) % (i as u64 + 1)) as usize;
            self.values.swap(i, j);
        }
        self.order = Order::Shuffled;
    }

    fn runs(&self) -> Vec<Run> {
        hybrid(&self.values, self.width())
    }

    fn size_in_bytes(&self) -> usize {
        self.runs().iter().map(Run::size).sum()
    }

    fn bits_a_value(&self) -> f64 {
        8.0 * self.size_in_bytes() as f64 / CELLS as f64
    }
}

/// What a run is and what it is written as, in a line.
fn run_line(run: &Run) -> String {
    match run.kind {
        RunKind::Repeat => format!(
            "run-length · {} × the value {} · header {}, value {}",
            run.covers,
            run.value,
            hex(&run.header),
            hex(&run.body)
        ),
        RunKind::Packed => {
            let what = if run.holds > run.covers {
                format!(
                    "{} values + {} of padding",
                    run.covers,
                    run.holds - run.covers
                )
            } else {
                format!(
                    "{} values in {}",
                    run.covers,
                    counted(run.holds / 8, "group", "groups")
                )
            };
            format!(
                "bit-packed · {what} · header {}, then {}",
                hex(&run.header),
                counted(run.body.len(), "byte", "bytes")
            )
        }
    }
}

impl Figure for Hybrid {
    fn size(&self) -> (u32, u32) {
        (400, 328)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const CELL: f64 = 24.0;
        const PER_ROW: usize = 16;
        let mut svg = Svg::new();
        let runs = self.runs();
        let place = |i: usize| {
            (
                LEFT + (i % PER_ROW) as f64 * CELL,
                20.0 + (i / PER_ROW) as f64 * 29.0,
            )
        };
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "64 values of {} each, read row by row; press one to change it",
                counted(self.width() as usize, "bit", "bits")
            ),
        );
        for (i, value) in self.values.iter().enumerate() {
            let (x, y) = place(i);
            let repeated = runs
                .iter()
                .any(|r| r.kind == RunKind::Repeat && (r.start..r.start + r.covers).contains(&i));
            let to = (value + 1) % self.distinct() as u64;
            let label = format!("Value {}: {value}. Press to make it {to}.", i + 1);
            svg.hit(&format!("cell:{i}"), &label, |s| {
                s.rect(
                    (x + 1.0, y, CELL - 2.0, 21.0),
                    3.0,
                    if repeated { "lf-fill-good" } else { "lf-bit" },
                );
                s.text(
                    (x + CELL / 2.0, y + 15.0),
                    "lf-mid lf-mono",
                    &value.to_string(),
                );
            });
        }
        // One underline for each run, broken where the rows wrap.
        for run in &runs {
            let class = match run.kind {
                RunKind::Repeat => "lf-good-line",
                RunKind::Packed => "lf-line",
            };
            for row in 0..CELLS / PER_ROW {
                let from = run.start.max(row * PER_ROW);
                let to = (run.start + run.covers).min((row + 1) * PER_ROW);
                if from < to {
                    let (x, y) = place(from);
                    let wide = (to - from) as f64 * CELL;
                    svg.line((x + 4.0, y + 25.0), (x + wide - 4.0, y + 25.0), class);
                }
            }
        }
        svg.text(
            (200.0, 147.0),
            "lf-mid lf-small lf-muted",
            "each underline is one run; tinted values are in a run-length run",
        );
        for (at, run) in runs.iter().enumerate() {
            svg.text(
                (LEFT, 164.0 + 14.0 * at as f64),
                "lf-small",
                &format!("{}. {}", at + 1, run_line(run)),
            );
        }
        // Every byte, with the headers picked out.
        svg.text((LEFT, 282.0), "lf-small lf-muted", "bytes");
        let mut at = 0;
        for run in &runs {
            for (k, byte) in run.header.iter().chain(&run.body).enumerate() {
                let x = 52.0 + (at % 13) as f64 * 26.0;
                let y = 282.0 + (at / 13) as f64 * 14.0;
                svg.text(
                    (x, y),
                    if k < run.header.len() {
                        "lf-mono lf-small lf-bold lf-accent"
                    } else {
                        "lf-mono lf-small"
                    },
                    &format!("{byte:02X}"),
                );
                at += 1;
            }
        }
        svg.text(
            (200.0, 318.0),
            "lf-mid lf-big",
            &format!(
                "{} · {} bits a value",
                counted(self.size_in_bytes(), "byte", "bytes"),
                tidy(self.bits_a_value(), 3)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("sort", "Sort the column", self.order != Order::Sorted),
            button("shuffle", "Shuffle it", true),
            pick(
                "distinct",
                "Distinct values",
                &["2 · 1 bit", "4 · 2 bits", "8 · 3 bits"],
                self.kinds,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("cell:").and_then(|i| i.parse::<usize>().ok())
            && i < self.values.len()
        {
            self.values[i] = (self.values[i] + 1) % self.distinct() as u64;
            self.order = Order::Edited;
        }
        match action.pressed() {
            Some("sort") => self.sort(),
            Some("shuffle") => self.shuffle(),
            _ => {}
        }
        if let Some(kinds) = action.picked("distinct") {
            self.kinds = kinds.min(SHARES.len() - 1);
            if self.order == Order::Sorted {
                self.sort();
            } else {
                self.shuffle();
            }
        }
    }

    fn readout(&self) -> String {
        let runs = self.runs();
        let repeats = runs.iter().filter(|r| r.kind == RunKind::Repeat).count();
        let order = match self.order {
            Order::Shuffled => "in the order they arrived",
            Order::Sorted => "sorted",
            Order::Edited => "as you changed them",
        };
        format!(
            "The 64 values, {order}, leave the encoder as {} and {}: {}, {} bits a value, where bit-packing alone would take {}.",
            counted(repeats, "run-length run", "run-length runs"),
            counted(runs.len() - repeats, "bit-packed run", "bit-packed runs"),
            counted(self.size_in_bytes(), "byte", "bytes"),
            tidy(self.bits_a_value(), 3),
            counted(self.width() as usize, "bit", "bits"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let runs = self.runs();
        let count = |kind| runs.iter().filter(|r| r.kind == kind).count();
        all_wanted(goal, |key, want| match key {
            "at_most" => want.parse().is_ok_and(|w: usize| self.size_in_bytes() <= w),
            "bytes" => want.parse() == Ok(self.size_in_bytes()),
            "repeats" => want.parse() == Ok(count(RunKind::Repeat)),
            "packed" => want.parse() == Ok(count(RunKind::Packed)),
            "distinct" => want.parse() == Ok(self.distinct()),
            _ => false,
        })
    }
}

// A column of timestamps as DELTA_BINARY_PACKED.

/// 8 December 2026, 08:00 in Amsterdam, in milliseconds since 1970.
const START: i64 = 1_796_713_200_000;
/// The time from one check-in to the next, before the jitter.
const GAP: i64 = 400;
/// The most jitter its slider stops at, in milliseconds.
const JITTER: [u64; 8] = [0, 1, 3, 7, 15, 63, 255, 1023];
/// A pause in the check-ins, and how late the late row is.
const PAUSE: i64 = 7_200_000;
const LATE: i64 = 3_600_000;
/// The value the pause comes before, or that is late.
const ODD_AT: usize = 72;
/// A block and its miniblocks, as parquet-java writes them.
const BLOCK: usize = 128;
const MINIS: usize = 4;

/// What is unusual about one row of the column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Odd {
    Nothing,
    Pause,
    Late,
}

/// 129 timestamps and what DELTA_BINARY_PACKED writes for them.
#[derive(Clone, Debug)]
pub struct Stamps {
    /// Which of [`JITTER`].
    jitter: usize,
    odd: Odd,
}

impl Stamps {
    /// `jitter` in milliseconds (the nearest stop) and `odd`: "pause" or
    /// "late".
    pub fn new(spec: &FigureSpec) -> Self {
        let jitter = u64::try_from(spec.whole("jitter", 15)).unwrap_or(0);
        Self {
            jitter: (0..JITTER.len())
                .min_by_key(|i| JITTER[*i].abs_diff(jitter))
                .unwrap_or(0),
            odd: match spec.text("odd", "") {
                "pause" => Odd::Pause,
                "late" => Odd::Late,
                _ => Odd::Nothing,
            },
        }
    }

    fn values(&self) -> Vec<i64> {
        let mut state = 0x0DDB_1A5E_5BAD_5EED;
        let mut at = START;
        let mut out = vec![at];
        for i in 1..=BLOCK {
            at += GAP + (next(&mut state) % (JITTER[self.jitter] + 1)) as i64;
            if i == ODD_AT && self.odd == Odd::Pause {
                at += PAUSE;
            }
            out.push(at);
        }
        if self.odd == Odd::Late {
            out[ODD_AT] -= LATE;
        }
        out
    }

    fn encoded(&self) -> Delta {
        delta_packed(&self.values(), BLOCK, MINIS)
    }

    /// The column's bytes as PLAIN INT64.
    fn plain(&self) -> usize {
        8 * (BLOCK + 1)
    }

    fn bits_a_value(&self) -> f64 {
        8.0 * self.encoded().size() as f64 / (BLOCK + 1) as f64
    }
}

impl Figure for Stamps {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 8.0;
        const BAR: f64 = 3.0;
        const BASE: f64 = 112.0;
        let mut svg = Svg::new();
        let delta = self.encoded();
        let Some(block) = delta.blocks.first() else {
            return svg.done();
        };
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "129 timestamps, {} bytes as PLAIN: a first value, then 128 deltas",
                grouped(self.plain() as u128)
            ),
        );
        svg.text(
            (200.0, 28.0),
            "lf-mid lf-small",
            &format!(
                "bits each delta needs once the minimum, {} ms, is taken off",
                minus_grouped(block.min_delta)
            ),
        );
        let per_mini = BLOCK / MINIS;
        // The bars share one scale, as tall as the widest miniblock allows.
        let widest = block.widths.iter().copied().max().unwrap_or(1).max(1);
        let per_bit = (72.0 / f64::from(widest)).min(8.0);
        svg.line((LEFT, BASE), (LEFT + BAR * BLOCK as f64, BASE), "lf-rule");
        for (i, relative) in block.relative.iter().enumerate() {
            let high = per_bit * f64::from(width_of(*relative));
            if high > 0.0 {
                svg.rect(
                    (LEFT + BAR * i as f64 + 0.3, BASE - high, BAR - 0.6, high),
                    0.0,
                    "lf-dot",
                );
            }
        }
        for (mini, width) in block.widths.iter().enumerate() {
            let left = LEFT + BAR * (mini * per_mini) as f64;
            let wide = BAR * per_mini as f64;
            if mini > 0 {
                svg.line((left, 34.0), (left, BASE + 34.0), "lf-rule");
            }
            let top = BASE - per_bit * f64::from(*width);
            svg.line(
                (left + 2.0, top),
                (left + wide - 2.0, top),
                "lf-accent-line lf-thin lf-dash",
            );
            svg.text(
                (left + wide / 2.0, BASE + 14.0),
                "lf-mid lf-small lf-muted",
                &format!("miniblock {}", mini + 1),
            );
            svg.text(
                (left + wide / 2.0, BASE + 29.0),
                "lf-mid lf-small lf-bold",
                &counted(*width as usize, "bit", "bits"),
            );
        }
        // The parts of what is written, and their sizes.
        let parts = [
            ("header", delta.header.len()),
            ("minimum delta", block.min_bytes.len()),
            ("4 bit widths", block.widths.len()),
            ("4 miniblocks", block.packed.len()),
        ];
        for (at, (name, size)) in parts.iter().enumerate() {
            let left = 4.0 + 98.0 * at as f64;
            svg.rect((left, 152.0, 94.0, 36.0), 4.0, &format!("lf-c{}", at + 1));
            svg.text((left + 47.0, 167.0), "lf-mid lf-small", name);
            svg.text(
                (left + 47.0, 181.0),
                "lf-mid lf-small lf-bold",
                &counted(*size, "byte", "bytes"),
            );
        }
        svg.text((LEFT, 206.0), "lf-small lf-muted", "header");
        svg.text((58.0, 206.0), "lf-mono lf-small", &hex(&delta.header));
        svg.text((LEFT, 222.0), "lf-small lf-muted", "block");
        let widths: Vec<u8> = block.widths.iter().map(|w| *w as u8).collect();
        let rest = if block.packed.is_empty() {
            "and no packed bytes".to_owned()
        } else {
            format!("then {} packed bytes", block.packed.len())
        };
        svg.text(
            (58.0, 222.0),
            "lf-mono lf-small",
            &format!("{} · {} · {rest}", hex(&block.min_bytes), hex(&widths)),
        );
        svg.text(
            (200.0, 250.0),
            "lf-mid lf-big",
            &format!(
                "{} bytes · {} bits a value",
                delta.size(),
                tidy(self.bits_a_value(), 2)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "jitter",
                "Jitter of the gaps",
                (0.0, (JITTER.len() - 1) as f64, 1.0),
                self.jitter as f64,
                format!("up to {} ms", grouped(u128::from(JITTER[self.jitter]))),
            ),
            pick(
                "odd",
                "One odd row",
                &["none", "a pause of 2 h", "a row 1 h late"],
                match self.odd {
                    Odd::Nothing => 0,
                    Odd::Pause => 1,
                    Odd::Late => 2,
                },
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("jitter") {
            self.jitter = stop(value, JITTER.len() - 1);
        }
        if let Some(odd) = action.picked("odd") {
            self.odd = match odd {
                0 => Odd::Nothing,
                1 => Odd::Pause,
                _ => Odd::Late,
            };
        }
    }

    fn readout(&self) -> String {
        let delta = self.encoded();
        let Some(block) = delta.blocks.first() else {
            return String::new();
        };
        let odd = match self.odd {
            Odd::Nothing => "",
            Odd::Pause => ", with one pause of 2 hours",
            Odd::Late => ", with one row an hour late",
        };
        let w = &block.widths;
        format!(
            "Gaps of {GAP} ms plus up to {} ms{odd}: once the minimum delta of {} ms is taken off, the four miniblocks pack at {}, {}, {} and {} bits, and the 129 timestamps take {} bytes against {} as PLAIN, {} bits a value.",
            grouped(u128::from(JITTER[self.jitter])),
            minus_grouped(block.min_delta),
            w[0],
            w[1],
            w[2],
            w[3],
            delta.size(),
            grouped(self.plain() as u128),
            tidy(self.bits_a_value(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let delta = self.encoded();
        let widths = delta.blocks.first().map(|b| b.widths.clone());
        let widths = widths.unwrap_or_default();
        let least = widths.iter().copied().min().unwrap_or(0);
        all_wanted(goal, |key, want| match key {
            "bits_below" => want.parse().is_ok_and(|w: f64| self.bits_a_value() < w),
            "bytes" => want.parse() == Ok(delta.size()),
            "jitter" => want.parse() == Ok(JITTER[self.jitter]),
            "odd" => {
                want == match self.odd {
                    Odd::Nothing => "none",
                    Odd::Pause => "pause",
                    Odd::Late => "late",
                }
            }
            // The miniblocks wider than the narrowest.
            "wider" => want.parse() == Ok(widths.iter().filter(|w| **w > least).count()),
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
        let id = format!("formats.encodings.{key}");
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

    /// The first answer a word question accepts.
    fn word(lesson: &Lesson, key: &str) -> String {
        match &question(lesson, key).answer {
            Answer::Word { accepted } => accepted[0].clone(),
            other => panic!("{key} is not a word: {other:?}"),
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

    /// Everything the lesson says: its text, prompts and explanations.
    fn said(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|step| match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{}\n{}\n{}", q.prompt, q.hint, q.explain),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    // Readers, to check that what the encoders write can be read back.

    /// The bytes of `runs`, end to end.
    fn run_bytes(runs: &[Run]) -> Vec<u8> {
        runs.iter()
            .flat_map(|r| r.header.iter().chain(&r.body).copied())
            .collect()
    }

    /// The bytes of a delta-encoded column: its header, then each block's
    /// minimum delta, bit widths and miniblocks.
    fn delta_bytes(delta: &Delta) -> Vec<u8> {
        let mut out = delta.header.clone();
        for block in &delta.blocks {
            out.extend(&block.min_bytes);
            out.extend(block.widths.iter().map(|w| *w as u8));
            out.extend(&block.packed);
        }
        out
    }

    fn read_uleb(bytes: &[u8]) -> (u64, usize) {
        let mut value = 0;
        for (at, byte) in bytes.iter().enumerate() {
            value |= u64::from(byte & 0x7F) << (7 * at);
            if byte & 0x80 == 0 {
                return (value, at + 1);
            }
        }
        panic!("a varint that does not end");
    }

    fn unpack(bytes: &[u8], width: u32, count: usize) -> Vec<u64> {
        let width = width as usize;
        (0..count)
            .map(|i| {
                (0..width).fold(0, |value, k| {
                    let bit = i * width + k;
                    value | u64::from(bytes[bit / 8] >> (bit % 8) & 1) << k
                })
            })
            .collect()
    }

    /// Reads `count` values of the hybrid encoding, as the specification's
    /// grammar says.
    fn read_hybrid(bytes: &[u8], width: u32, count: usize) -> Vec<u64> {
        let mut out = Vec::new();
        let mut at = 0;
        while out.len() < count {
            let (header, used) = read_uleb(&bytes[at..]);
            at += used;
            if header & 1 == 1 {
                let groups = (header >> 1) as usize;
                let len = groups * width as usize;
                out.extend(unpack(&bytes[at..at + len], width, groups * 8));
                at += len;
            } else {
                let len = (width as usize).div_ceil(8);
                let value = bytes[at..at + len]
                    .iter()
                    .enumerate()
                    .fold(0, |value, (k, byte)| value | u64::from(*byte) << (8 * k));
                at += len;
                out.extend(std::iter::repeat_n(value, (header >> 1) as usize));
            }
        }
        assert_eq!(at, bytes.len(), "bytes are left over");
        out.truncate(count);
        out
    }

    /// Reads DELTA_BINARY_PACKED as the specification lays it out.
    fn read_delta(bytes: &[u8]) -> Vec<i64> {
        let mut at = 0;
        let varint = |at: &mut usize| {
            let (value, used) = read_uleb(&bytes[*at..]);
            *at += used;
            value
        };
        let block = varint(&mut at) as usize;
        let minis = varint(&mut at) as usize;
        let total = varint(&mut at) as usize;
        let first = unzigzag(varint(&mut at));
        let per_mini = block / minis;
        assert!(block.is_multiple_of(8) && block.is_multiple_of(minis));
        let mut out = vec![first];
        while out.len() < total {
            let min = unzigzag(varint(&mut at));
            let widths = bytes[at..at + minis].to_vec();
            at += minis;
            for width in widths {
                if out.len() >= total {
                    break;
                }
                let len = per_mini * usize::from(width) / 8;
                for relative in unpack(&bytes[at..at + len], u32::from(width), per_mini) {
                    if out.len() < total {
                        let last = out[out.len() - 1];
                        out.push(last.wrapping_add(min).wrapping_add(relative as i64));
                    }
                }
                at += len;
            }
        }
        assert_eq!(at, bytes.len(), "bytes are left over");
        out.truncate(total);
        out
    }

    #[test]
    fn varints_and_zigzag_are_the_known_bytes() {
        assert_eq!(uleb(0), [0x00]);
        assert_eq!(uleb(127), [0x7F]);
        assert_eq!(uleb(128), [0x80, 0x01]);
        assert_eq!(uleb(300), [0xAC, 0x02]);
        assert_eq!(uleb(16_383), [0xFF, 0x7F]);
        assert_eq!(uleb(16_384), [0x80, 0x80, 0x01]);
        assert_eq!(uleb(2_097_151).len(), 3);
        assert_eq!(uleb(2_097_152).len(), 4);
        assert_eq!(uleb(u64::MAX).len(), 10);
        // Two's complement without zigzag: ten bytes for −1.
        assert_eq!(uleb(-1_i64 as u64).len(), 10);
        for (n, z) in [(0, 0), (-1, 1), (1, 2), (-2, 3), (2, 4), (-150, 299)] {
            assert_eq!(zigzag(n), z);
            assert_eq!(unzigzag(z), n);
        }
        assert_eq!(zigzag(i64::MIN), u64::MAX);
        assert_eq!(zigzag(i64::MAX), u64::MAX - 1);
        assert_eq!(unzigzag(u64::MAX), i64::MIN);
        // One byte within ±64, two within ±8 192.
        assert_eq!(uleb(zigzag(-64)).len(), 1);
        assert_eq!(uleb(zigzag(63)).len(), 1);
        assert_eq!(uleb(zigzag(64)).len(), 2);
        assert_eq!(uleb(zigzag(-65)).len(), 2);
        assert_eq!(uleb(zigzag(-8192)).len(), 2);
        assert_eq!(uleb(zigzag(8192)).len(), 3);
        assert_eq!(hex(&uleb(zigzag(-150))), "AB 02");
        for value in [0, 1, 127, 128, 300, 1 << 35, u64::MAX] {
            let bytes = uleb(value);
            assert_eq!(read_uleb(&bytes), (value, bytes.len()));
        }
        assert_eq!(width_of(0), 0);
        assert_eq!(width_of(1), 1);
        assert_eq!(width_of(3), 2);
        assert_eq!(width_of(31), 5);
        assert_eq!(width_of(32), 6);
        assert_eq!(width_of(299), 9);
    }

    #[test]
    fn bit_packing_is_the_specifications_example() {
        // Encodings.md: the numbers 0 to 7 at 3 bits are
        // 10001000 11000110 11111010.
        let values: Vec<u64> = (0..8).collect();
        assert_eq!(pack(&values, 3), [0b1000_1000, 0b1100_0110, 0b1111_1010]);
        assert_eq!(hex(&pack(&values, 3)), "88 C6 FA");
        assert_eq!(unpack(&pack(&values, 3), 3, 8), values);
        assert_eq!(pack(&[3, 2, 1, 0], 2), [0x1B]);
        assert_eq!(pack(&[1, 2, 3, 0], 2), [0x39]);
        assert_eq!(pack(&[1; 5], 1), [0b0001_1111]);
        assert!(pack(&[0; 8], 0).is_empty());
        // n values of w bits take ⌈n × w ÷ 8⌉ bytes.
        assert_eq!(pack(&[5; 1000], 3).len(), 375);
        assert_eq!(pack(&[1; 3], 9).len(), 4);
        let wide = [u64::MAX, 0, 1 << 63, 12345];
        assert_eq!(unpack(&pack(&wide, 64), 64, 4), wide);
    }

    #[test]
    fn plain_and_dictionary_count_as_the_lesson_says() {
        let lesson = encodings();
        let three = ["Utrecht Centraal", "Amsterdam Zuid", "Eindhoven Centraal"];
        assert_eq!(three.map(str::len), [16, 14, 18]);
        assert_eq!(plain_bytes(&three) as f64, asked(&lesson, "plain"));
        assert_eq!(hex(&420_i32.to_le_bytes()), "A4 01 00 00");
        assert_eq!(hex(&16_u32.to_le_bytes()), "10 00 00 00");
        assert!(said(&lesson).contains("`A4 01 00 00`"));
        assert!(said(&lesson).contains("`10 00 00 00`"));
        let column = ["b", "a", "b", "c", "a", "b"];
        let (values, indices) = dictionary(&column);
        assert_eq!(values, ["b", "a", "c"]);
        assert_eq!(indices, [0, 1, 0, 2, 1, 0]);
        // 300 stations in 10 million rows.
        let width = width_of(299);
        assert_eq!(width, 9);
        let indices = 10_000_000 * u64::from(width) / 8;
        assert_eq!(indices as f64 / 1e6, asked(&lesson, "indices"));
        assert_eq!(300 * (4 + 14), 5_400);
        assert_eq!(10_000_000 * 18 / indices, 16);
        // What fits in a dictionary page of parquet-java's default size.
        assert_eq!(1_048_576 / (4 + 16), 52_428);
        assert!(said(&lesson).contains("52 428"));
        // One more bit on a million rows.
        assert_eq!(1_000_000 / 8, 125_000);
        // A million distinct ids need 20 bits of index.
        assert_eq!(width_of(999_999), 20);
        assert_eq!(width_of(49), 6);
    }

    #[test]
    fn the_hybrid_encoder_chooses_runs_as_parquet_java_does() {
        let lesson = encodings();
        let bytes = |values: &[u64], width| hex(&run_bytes(&hybrid(values, width)));
        // The two runs the lesson writes out.
        assert_eq!(bytes(&[0; 28], 2), "38 00");
        assert_eq!(bytes(&[1, 2, 3, 0, 1, 2, 3, 0], 2), "03 39 39");
        assert!(said(&lesson).contains("`38 00`") && said(&lesson).contains("`03 39 39`"));
        // The specification's eight values as one bit-packed run.
        let eight: Vec<u64> = (0..8).collect();
        assert_eq!(bytes(&eight, 3), "03 88 C6 FA");
        // Seven equal values are not yet a run; eight are.
        assert_eq!(hybrid(&[1; 7], 2)[0].kind, RunKind::Packed);
        assert_eq!(bytes(&[1; 7], 2), "03 55 15");
        assert_eq!(bytes(&[1; 8], 2), "10 01");
        // A repeat that begins inside a group is packed until the group
        // is full, and only then counted.
        let mut column = vec![3];
        column.extend([2; 20]);
        let runs = hybrid(&column, 2);
        assert_eq!(runs.len(), 2);
        assert_eq!(
            (runs[0].kind, runs[0].start, runs[0].covers),
            (RunKind::Packed, 0, 8)
        );
        assert_eq!(
            (runs[1].kind, runs[1].start, runs[1].covers),
            (RunKind::Repeat, 8, 13)
        );
        // A short tail is padded to a whole group.
        let mut column = vec![0; 12];
        column.extend([1, 2, 3]);
        let runs = hybrid(&column, 2);
        assert_eq!(runs[0].header, [24]);
        assert_eq!((runs[1].covers, runs[1].holds), (3, 8));
        assert_eq!(runs[1].body, pack(&[1, 2, 3, 0, 0, 0, 0, 0], 2));
        // A value wider than a byte is written in two, lowest first.
        assert_eq!(bytes(&[300; 10], 9), "14 2C 01");
        // No bit-packed run is longer than 63 groups.
        let mut state = 7;
        let noise: Vec<u64> = (0..1000).map(|_| next(&mut state) % 8).collect();
        let runs = hybrid(&noise, 3);
        assert_eq!(runs[0].header, [0x7F]);
        assert_eq!(runs[0].holds, 504);
        assert_eq!(runs[0].size(), 1 + 63 * 3);
        assert_eq!(runs.len(), 2);
        // The sorted million of the lesson.
        let million: Vec<u64> = (0..4)
            .flat_map(|v| std::iter::repeat_n(v, 250_000))
            .collect();
        let runs = hybrid(&million, 2);
        assert_eq!(runs.len(), 4);
        assert!(
            runs.iter()
                .all(|r| r.kind == RunKind::Repeat && r.size() == 4)
        );
        assert_eq!(hex(&runs[0].header), "A0 C2 1E");
        assert_eq!(run_bytes(&runs).len() as f64, asked(&lesson, "fourruns"));
        assert_eq!(pack(&million, 2).len(), 250_000);
        assert_eq!(uleb(20_000 << 1).len(), 3);
        assert_eq!((13_000_000 / 250_000, 250_000 / 16), (52, 15_625));
        // A run of a thousand is 3 bytes, of a million 4.
        assert_eq!(hybrid(&[1; 1000], 2)[0].size(), 3);
        assert_eq!(hybrid(&vec![1; 1_000_000], 2)[0].size(), 4);
        // Whatever it writes reads back by the grammar.
        let mut state = 11;
        for width in 1..=9 {
            for len in [0, 1, 7, 8, 9, 63, 64, 65, 200, 1100] {
                let mut column = Vec::new();
                while column.len() < len {
                    let value = next(&mut state) % (1 << width);
                    let times = 1 + next(&mut state) % 20;
                    column.extend(std::iter::repeat_n(value, times as usize));
                }
                column.truncate(len);
                let runs = hybrid(&column, width);
                assert_eq!(runs.iter().map(|r| r.covers).sum::<usize>(), len);
                assert_eq!(read_hybrid(&run_bytes(&runs), width, len), column);
            }
        }
    }

    #[test]
    fn delta_is_the_specifications_examples() {
        let lesson = encodings();
        // Encodings.md, example 1: 1 to 5. Header 8, 1, 5, 1; minimum
        // delta 1; bit width 0; no data.
        let one = delta_packed(&[1, 2, 3, 4, 5], 8, 1);
        assert_eq!(one.header, [8, 1, 5, zigzag(1) as u8]);
        assert_eq!(one.blocks.len(), 1);
        assert_eq!(one.blocks[0].min_delta, 1);
        assert_eq!(one.blocks[0].widths, [0]);
        assert_eq!(one.blocks[0].relative, [0, 0, 0, 0]);
        assert!(one.blocks[0].packed.is_empty());
        assert_eq!(hex(&delta_bytes(&one)), "08 01 05 02 02 00");
        // Example 2: header 8, 1, 8, 7; deltas −2 −2 −2 1 1 1 1; minimum
        // −2; relative 0 0 0 3 3 3 3; 2 bits.
        let values = [7, 5, 3, 1, 2, 3, 4, 5];
        let two = delta_packed(&values, 8, 1);
        assert_eq!(two.header, [8, 1, 8, zigzag(7) as u8]);
        assert_eq!(two.blocks[0].min_delta, -2);
        assert_eq!(two.blocks[0].relative, [0, 0, 0, 3, 3, 3, 3]);
        assert_eq!(two.blocks[0].widths, [2]);
        assert_eq!(hex(&two.header), "08 01 08 0E");
        assert_eq!(hex(&delta_bytes(&two)[4..]), "03 02 C0 3F");
        assert!(said(&lesson).contains("08 01 08 0E") && said(&lesson).contains("03 02 C0 3F"));
        assert_eq!(two.size(), 8);
        assert_eq!(read_delta(&delta_bytes(&two)), values);
        // An id that rises by one: 5 bytes a block.
        let ids: Vec<i64> = (0..=1_000_000).collect();
        let delta = delta_packed(&ids, 128, 4);
        assert_eq!(delta.header.len(), 7);
        assert_eq!(delta.blocks.len(), 7813);
        assert_eq!(hex(&delta_bytes(&delta)[7..12]), "02 00 00 00 00");
        assert!(delta.blocks.iter().all(|b| b.size() == 5));
        assert_eq!(delta.size(), 39_072);
        assert!((40.0 / 128.0 - asked(&lesson, "deltabits")).abs() < 0.01);
        assert_eq!(8 * ids.len(), 8_000_008);
        assert_eq!(read_delta(&delta_bytes(&delta)), ids);
        // A step of a thousand costs the same.
        let far: Vec<i64> = (0..=1000).map(|i| 1000 * i).collect();
        assert!(
            delta_packed(&far, 128, 4)
                .blocks
                .iter()
                .all(|b| b.packed.is_empty())
        );
        // A short last block: the widths of the miniblocks it does not
        // need are zero and they have no bytes.
        let mut state = 5;
        let some: Vec<i64> = (0..40).map(|_| (next(&mut state) % 1000) as i64).collect();
        let delta = delta_packed(&some, 128, 4);
        let block = &delta.blocks[0];
        assert_eq!(block.relative.len(), 39);
        assert!(block.widths[0] > 0 && block.widths[1] > 0);
        assert_eq!(block.widths[2..], [0, 0]);
        let whole = 32 * (block.widths[0] + block.widths[1]) as usize / 8;
        assert_eq!(block.packed.len(), whole);
        assert_eq!(read_delta(&delta_bytes(&delta)), some);
        // Differences wrap.
        let wild = [i64::MIN, i64::MAX, 0, -1, i64::MAX, i64::MIN, 17];
        assert_eq!(read_delta(&delta_bytes(&delta_packed(&wild, 128, 4))), wild);
        for len in [1, 2, 129, 130, 300, 1000] {
            let column: Vec<i64> = (0..len)
                .map(|_| (next(&mut state) % 100_000) as i64 - 50_000)
                .collect();
            let delta = delta_packed(&column, 128, 4);
            assert_eq!(delta_bytes(&delta).len(), delta.size());
            assert_eq!(read_delta(&delta_bytes(&delta)), column, "{len}");
        }
    }

    #[test]
    fn the_dictionary_figure_builds_and_sizes() {
        // Every station is a different one, and fits its place.
        let mut names = STATIONS.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 64);
        assert!(STATIONS.iter().all(|s| s.is_ascii() && s.len() <= 20));
        // Every station it may hold does occur in the generated rows.
        for distinct in 1..=64 {
            let (values, indices) = dictionary(&station_column(distinct));
            assert_eq!(values.len(), distinct);
            assert_eq!(indices.len(), SAMPLE);
        }
        let mut f = Dict::new(&fig("enc-dict").set("distinct", 8));
        assert!(f.reached("distinct=8&width=3&rows=1000000"));
        let e = f.encoded();
        assert_eq!(e.packed, 375_000);
        assert_eq!(e.page, plain_bytes(&STATIONS[..8]));
        assert_eq!(e.plain, 1000 * plain_bytes(&e.column));
        let drawn = picture(&f);
        assert!(drawn.contains("its index, in 3 bits"));
        assert!(drawn.contains("dictionary page: 8 values"));
        assert!(drawn.contains("… and 3 more"));
        assert!(drawn.contains("PLAIN, 1 000 000 rows"));
        assert!(drawn.contains(e.column[0]) && drawn.contains("3 bits an index"));
        // The index of a row is where its value stands in the dictionary.
        for row in 0..6 {
            assert_eq!(e.values[e.indices[row] as usize], e.column[row]);
        }
        assert_eq!(e.indices[0], 0);
        assert!(told(&f).contains("8 distinct stations in 1 000 000 rows"));
        assert!(told(&f).contains("3 bits each, take 366.2 KiB"));
        // A bit more at each power of two.
        for (distinct, width) in [
            (1, 0),
            (2, 1),
            (3, 2),
            (4, 2),
            (5, 3),
            (32, 5),
            (33, 6),
            (64, 6),
        ] {
            f.act(&set("distinct", f64::from(distinct)));
            assert!(f.reached(&format!("distinct={distinct}&width={width}")));
        }
        f.act(&set("distinct", 1.0));
        assert!(picture(&f).contains("no bits") && told(&f).contains("need no bits at all"));
        assert!(picture(&f).contains("dictionary page: 1 value<"));
        // Rows grow the indices and PLAIN, never the dictionary page.
        f.act(&set("distinct", 33.0));
        let small = f.encoded();
        f.act(&set("rows", 5.0));
        let large = f.encoded();
        assert!(f.reached("rows=100000000"));
        assert_eq!(small.page, large.page);
        assert_eq!(large.packed, 75_000_000);
        assert_eq!(large.plain, 100 * small.plain);
        f.act(&set("rows", 0.0));
        assert!(f.reached("rows=1000"));
        let e = f.encoded();
        assert!(e.page + e.packed < e.plain);
        assert!(picture(&f).contains("times smaller"));
    }

    #[test]
    fn the_goal_of_six_bits_is_one_slide() {
        let lesson = encodings();
        let (mut f, goal) = goal(&lesson, "sixbits");
        assert!(!f.reached(&goal));
        f.act(&set("distinct", 32.0));
        assert!(!f.reached(&goal) && f.reached("width=5"));
        f.act(&set("distinct", 34.0));
        assert!(!f.reached(&goal) && f.reached("width=6"));
        f.act(&set("distinct", 33.0));
        assert!(f.reached(&goal) && f.reached("width=6"));
    }

    #[test]
    fn the_varint_figure_writes_and_reads() {
        let mut f = Varint::new(&fig("enc-varint"));
        assert!(f.reached("value=300&bytes=2&hex=AC02&signed=0"));
        assert!(told(&f).contains("300 is written as the 2 bytes AC 02"));
        let drawn = picture(&f);
        assert!(drawn.contains("written as AC 02 · 2 bytes"));
        assert_eq!(drawn.matches("not written").count(), 2);
        assert!(drawn.contains("top bit 1: more") && drawn.contains("top bit 0: last"));
        assert!(drawn.contains("bits 0–6") && drawn.contains("bits 21–27"));
        assert_eq!(drawn.matches("data-hit=\"bit:").count(), 28);
        // A bit above the fourteenth is a third byte.
        f.act(&hit("bit:14"));
        assert!(f.reached("value=16684&bytes=3"));
        f.act(&hit("bit:14"));
        f.act(&hit("bit:27"));
        assert!(f.reached("bytes=4"));
        assert_eq!(picture(&f).matches("not written").count(), 0);
        f.act(&hit("bit:99"));
        // One byte up to 127.
        let mut f = Varint::new(&fig("enc-varint").set("value", 127));
        assert!(f.reached("bytes=1&hex=7F"));
        f.act(&press("inc"));
        assert!(f.reached("value=128&bytes=2&hex=8001"));
        f.act(&press("dec"));
        assert!(f.reached("value=127"));
        // It stops at its ends.
        let mut f = Varint::new(&fig("enc-varint").set("value", 0));
        assert!(f.reached("value=0&bytes=1&hex=00"));
        f.act(&press("dec"));
        assert!(f.reached("value=0"));
        assert!(matches!(
            &f.controls()[1],
            Control::Button { enabled: false, .. }
        ));
        // Signed: the number is kept, and folded.
        let mut f = Varint::new(&fig("enc-varint").set("value", 1));
        f.act(&press("signed"));
        assert!(f.reached("signed=1&value=1&hex=02"));
        f.act(&press("dec"));
        f.act(&press("dec"));
        assert!(f.reached("value=-1&hex=01&bytes=1"));
        assert!(told(&f).contains("−1 becomes 1 by zigzag"));
        assert!(picture(&f).contains("(n &lt;&lt; 1) ^ (n &gt;&gt; 63) = 1,"));
        let f = Varint::new(&fig("enc-varint").set("signed", 1).set("value", -150));
        assert!(f.reached("value=-150&hex=AB02&bytes=2"));
        assert!(told(&f).contains("−150 becomes 299"));
        let mut f = Varint::new(&fig("enc-varint").set("signed", 1).set("value", -64));
        assert!(f.reached("bytes=1&hex=7F"));
        f.act(&press("dec"));
        assert!(f.reached("value=-65&bytes=2"));
        // Back to unsigned: a negative number cannot stay.
        f.act(&press("signed"));
        assert!(f.reached("signed=0&value=0"));
        // The ends of the signed range.
        let f = Varint::new(&fig("enc-varint").set("signed", 1).set("value", i64::MIN));
        assert_eq!(f.number(), -(1 << 27));
        assert_eq!(f.stored, VARINT_MOST);
        assert!(matches!(
            &f.controls()[1],
            Control::Button { enabled: false, .. }
        ));
    }

    #[test]
    fn the_goal_of_three_bytes_is_one_bit() {
        let lesson = encodings();
        let (mut f, goal) = goal(&lesson, "three");
        assert!(!f.reached(&goal));
        f.act(&hit("bit:13"));
        assert!(!f.reached(&goal), "14 bits are still two bytes");
        f.act(&hit("bit:20"));
        assert!(f.reached(&goal));
        f.act(&hit("bit:21"));
        assert!(!f.reached(&goal), "22 bits are four");
        assert_eq!(hex(&uleb(16_384)), "80 80 01");
        assert_eq!(word(&lesson, "zig"), hex(&uleb(zigzag(-150))));
        assert_eq!(
            word(&lesson, "pack"),
            format!("0x{}", hex(&pack(&[3, 2, 1, 0], 2)))
        );
        assert_eq!(hex(&pack(&[0, 1, 2, 3], 2)), "E4");
        assert!(said(&lesson).contains("`AC 02`"));
    }

    #[test]
    fn the_hybrid_figure_shows_its_runs() {
        let mut f = Hybrid::new(&fig("enc-hybrid"));
        assert_eq!(f.values.len(), CELLS);
        // As they arrived: nothing to count, one bit-packed run.
        assert!(f.reached("bytes=17&repeats=0&packed=1&distinct=4"));
        let drawn = picture(&f);
        assert!(drawn.contains("1. bit-packed · 64 values in 8 groups · header 11, then 16 bytes"));
        assert!(drawn.contains("17 bytes · 2.125 bits a value"));
        assert_eq!(drawn.matches("data-hit=\"cell:").count(), 64);
        assert_eq!(drawn.matches("lf-bold lf-accent").count(), 1);
        assert!(told(&f).contains("in the order they arrived"));
        assert!(told(&f).contains("0 run-length runs and 1 bit-packed run: 17 bytes"));
        // Sorted: three runs and a padded tail.
        f.act(&press("sort"));
        assert!(f.reached("bytes=9&repeats=3&packed=1"));
        let drawn = picture(&f);
        assert!(drawn.contains("1. run-length · 28 × the value 0 · header 38, value 00"));
        assert!(drawn.contains("2. run-length · 18 × the value 1 · header 24, value 01"));
        assert!(drawn.contains("3. run-length · 12 × the value 2 · header 18, value 02"));
        assert!(
            drawn.contains("4. bit-packed · 6 values + 2 of padding · header 03, then 2 bytes")
        );
        assert_eq!(drawn.matches("lf-fill-good").count(), 28 + 18 + 12);
        assert_eq!(hex(&run_bytes(&f.runs())), "38 00 24 01 18 02 03 FF 0F");
        assert!(matches!(
            &f.controls()[0],
            Control::Button { enabled: false, .. }
        ));
        // The columns of 2 and of 8 values.
        f.act(&choose("distinct", 0));
        assert!(f.reached("distinct=2&bytes=4&repeats=2&packed=0"));
        f.act(&choose("distinct", 2));
        assert!(f.reached("distinct=8&bytes=18&repeats=4&packed=1"));
        assert!(
            picture(&f)
                .contains("5. bit-packed · 18 values + 6 of padding · header 07, then 9 bytes")
        );
        f.act(&press("shuffle"));
        assert!(f.reached("bytes=25&repeats=0&packed=1"));
        assert!(told(&f).contains("where bit-packing alone would take 3 bits"));
        // Each shuffle is another one, of the same values.
        let before = f.values.clone();
        f.act(&press("shuffle"));
        assert_ne!(before, f.values);
        let mut sorted = f.values.clone();
        sorted.sort_unstable();
        f.act(&press("sort"));
        assert_eq!(sorted, f.values);
        // A press changes one value and goes round.
        let mut f = Hybrid::new(&fig("enc-hybrid").set("sorted", 1));
        assert!(f.reached("bytes=9"));
        f.act(&hit("cell:63"));
        assert_eq!(f.values[63], 0);
        assert!(told(&f).contains("as you changed them"));
        f.act(&hit("cell:640"));
        assert_eq!(
            Hybrid::new(&fig("enc-hybrid").set("distinct", 8)).distinct(),
            8
        );
        assert_eq!(
            Hybrid::new(&fig("enc-hybrid").set("distinct", 2)).width(),
            1
        );
    }

    #[test]
    fn the_goal_of_eight_bytes_needs_a_sort_and_a_fix() {
        let lesson = encodings();
        let (mut f, goal) = goal(&lesson, "sorted");
        assert!(!f.reached(&goal) && f.reached("bytes=17"));
        f.act(&press("sort"));
        assert!(!f.reached(&goal) && f.reached("bytes=9"));
        // Two of the twelve 2s become 3s: runs of 28, 18, 10 and 8.
        f.act(&hit("cell:56"));
        assert!(!f.reached(&goal));
        f.act(&hit("cell:57"));
        assert!(f.reached(&goal) && f.reached("bytes=8&repeats=4&packed=0"));
        // Or the six 3s become 2s (3 goes round to 0, 1, 2): three runs.
        let (mut f, goal) = self::goal(&lesson, "sorted");
        f.act(&press("sort"));
        for cell in 58..64 {
            for _ in 0..3 {
                f.act(&hit(&format!("cell:{cell}")));
            }
        }
        assert!(f.reached(&goal) && f.reached("bytes=6&repeats=3&packed=0"));
    }

    #[test]
    fn the_delta_figure_packs_its_block() {
        let mut f = Stamps::new(&fig("enc-delta").set("jitter", 15));
        assert_eq!(f.values().len(), 129);
        assert_eq!(f.values()[0], START);
        assert_eq!(f.plain(), 1032);
        assert_eq!(read_delta(&delta_bytes(&f.encoded())), f.values());
        // Gaps of 400 to 415 ms: four bits in every miniblock.
        let delta = f.encoded();
        assert_eq!(hex(&delta.header), "80 01 04 81 01 80 E6 9D C7 CA 68");
        assert_eq!(delta.blocks.len(), 1);
        assert_eq!(delta.blocks[0].widths, [4, 4, 4, 4]);
        assert_eq!(delta.blocks[0].min_delta, 400);
        assert_eq!(delta.size(), 11 + 2 + 4 + 64);
        assert!(f.reached("bytes=81&odd=none&jitter=15&wider=0"));
        let drawn = picture(&f);
        assert!(drawn.contains("once the minimum, 400 ms, is taken off"));
        assert_eq!(drawn.matches(">4 bits<").count(), 4);
        assert!(drawn.contains("miniblock 1") && drawn.contains("miniblock 4"));
        assert!(drawn.contains("80 01 04 81 01 80 E6 9D C7 CA 68"));
        assert!(drawn.contains("A0 06 · 04 04 04 04 · then 64 packed bytes"));
        assert!(drawn.contains("129 timestamps, 1 032 bytes as PLAIN"));
        assert!(drawn.contains("81 bytes · 5.02 bits a value"));
        assert!(drawn.contains(">11 bytes<") && drawn.contains(">64 bytes<"));
        assert!(told(&f).contains("pack at 4, 4, 4 and 4 bits"));
        assert!(told(&f).contains("81 bytes against 1 032 as PLAIN, 5.02 bits a value"));
        // No jitter: nothing to pack.
        f.act(&set("jitter", 0.0));
        assert!(f.reached("bytes=17&jitter=0"));
        assert!(picture(&f).contains("and no packed bytes"));
        assert_eq!(picture(&f).matches("lf-dot").count(), 0);
        // One bit of jitter: 33 bytes.
        f.act(&set("jitter", 1.0));
        assert!(f.reached("bytes=33&bits_below=3") && !f.reached("bits_below=2"));
        assert_eq!(tidy(f.bits_a_value(), 2), "2.05");
        f.act(&set("jitter", 2.0));
        assert!(f.reached("bytes=49") && !f.reached("bits_below=3"));
        // A pause widens its own miniblock and no other.
        f.act(&set("jitter", 4.0));
        f.act(&choose("odd", 1));
        let block = &f.encoded().blocks[0];
        assert_eq!(block.widths, [4, 4, 23, 4]);
        assert_eq!(block.min_delta, 400);
        assert!(f.reached("odd=pause&wider=1"));
        assert!(told(&f).contains("with one pause of 2 hours"));
        // A late row becomes the minimum and widens them all.
        f.act(&choose("odd", 2));
        let block = &f.encoded().blocks[0];
        assert!(block.min_delta < -3_599_000 && block.min_delta > -3_600_000);
        assert_eq!(block.widths, [22, 22, 23, 22]);
        assert_eq!(block.min_bytes.len(), 4);
        assert_eq!(f.encoded().size(), 11 + 4 + 4 + 4 * (22 * 3 + 23));
        assert!(told(&f).contains("with one row an hour late"));
        assert!(told(&f).contains("minimum delta of −3 599"));
        assert_eq!(read_delta(&delta_bytes(&f.encoded())), f.values());
        // The nearest stop of a parameter.
        let f = Stamps::new(&fig("enc-delta").set("jitter", 200).set("odd", "pause"));
        assert!(f.reached("jitter=255&odd=pause"));
    }

    #[test]
    fn the_goal_of_three_bits_takes_both_moves() {
        let lesson = encodings();
        let (mut f, goal) = goal(&lesson, "tight");
        assert!(!f.reached(&goal));
        // The jitter alone does not do it, nor does the late row alone.
        for jitter in 0..JITTER.len() {
            f.act(&set("jitter", jitter as f64));
            assert!(!f.reached(&goal), "{jitter}");
        }
        f.act(&set("jitter", 4.0));
        f.act(&choose("odd", 0));
        assert!(!f.reached(&goal) && f.reached("bytes=81"));
        f.act(&set("jitter", 1.0));
        assert!(f.reached(&goal) && f.reached("bytes=33"));
        f.act(&choose("odd", 1));
        assert!(!f.reached(&goal));
    }

    #[test]
    fn the_lesson_is_whole() {
        let lesson = encodings();
        assert_eq!(lesson.id, "formats.encodings");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert!((8..=10).contains(&lesson.questions().count()));
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        // Never more than two texts in a row, and a figure is followed
        // by a question.
        for pair in lesson.steps.windows(3) {
            assert!(!pair.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let all = said(&lesson);
        assert!(!all.contains('—'), "an em dash");
        for spec in ["enc-dict", "enc-varint", "enc-hybrid", "enc-delta"] {
            assert!(figure(&fig(spec)).is_some());
        }
        assert!(figure(&fig("enc-other")).is_none());
        // The bytes of the specification's bit-packing example.
        for byte in pack(&(0..8).collect::<Vec<u64>>(), 3) {
            assert!(all.contains(&format!("0x{byte:02X}")));
        }
    }
}
