//! Lesson 7: Arrow, a layout made for the CPU.
//!
//! Its figures: a nullable `int32` array as a validity bitmap and a data
//! buffer, a string array as offsets and bytes, a list column as Arrow's
//! buffers beside Parquet's levels, and what an operation on a column
//! shares and what it copies.
//!
//! Every layout is the one of the Arrow columnar format, version 1.5
//! (<https://arrow.apache.org/docs/format/Columnar.html>); its worked
//! examples are the unit tests of the buffer builders here.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![arrow()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "arw-array" => Box::new(Slots::new(spec)),
        "arw-string" => Box::new(Strings::new(spec)),
        "arw-nested" => Box::new(Nested::new(spec)),
        "arw-share" => Box::new(Share::new(spec)),
        _ => return None,
    })
}

fn arrow() -> Lesson {
    Lesson::new("formats", "arrow", "Arrow: a layout made for the CPU", 24)
        .summary("Lay a column out as Arrow buffers, find any value or null in them by arithmetic, and say which conversions between your tools share those buffers and which copy them.")
        .text(
            "A Parquet file is made to be small and to be read in order. Its pages are dictionary-encoded, bit-packed and compressed, so value number 700 000 of a column cannot be fetched by itself: the reader decompresses a page and decodes its way to the value. That suits storage. It does not suit computing, where a join or a sort wants any value of a column at once.

**Arrow** is the same table laid out for the processor. It is a specification of *memory*, not a library: the Arrow columnar format (version 1.5 as this is written) says which **buffers**, contiguous runs of bytes, a column of each type has, and what every bit in them means. Any value is reached in constant time with no decoding. And because the layout is a standard, two libraries in one process can work on the same buffers.

Start with `fare_cents`, an `int32` column that may hold nulls. Arrow calls it a **primitive array**, and it has two buffers:

- the **data buffer**: a 4-byte little-endian value for every slot, null or not;
- the **validity bitmap**: a bit for every slot, 1 for a value and 0 for a null.

The bit of slot j is bit j mod 8 of byte j ÷ 8 (rounded down), counted from the least significant bit:

```rust
fn is_valid(bitmap: &[u8], j: usize) -> bool {
    bitmap[j / 8] & (1 << (j % 8)) != 0
}
```

The specification's own example is the array `[1, null, 2, 4, 8]`. Slots 0, 2, 3 and 4 hold a value, so its bitmap is the one byte `00011101`, 0x1D. Written as a binary number, a byte shows slot 7 on the left and slot 0 on the right.

A null keeps its 4 bytes in the data buffer. The specification leaves their content open, and no reader may use it. An array without nulls may leave the bitmap out altogether.",
        )
        .figure(
            fig("arw-array"),
            "Twelve fares. Press a slot to choose it. Press a bit of the bitmap to make its slot null, or to bring it back. Slide the chosen slot's value. Watch which byte of the bitmap changes, and what happens to the data bytes of a slot once it is null.",
        )
        .choice(
            "slot10",
            "Slot 10 of this array becomes null. Which bit of the bitmap is cleared?",
            &[
                "Byte 1, bit 2",
                "Byte 1, bit 5",
                "Byte 0, bit 10",
                "Byte 2, bit 2",
            ],
            0,
            "10 ÷ 8 = 1 with remainder 2: byte 1, bit 2, the bit worth 4. \"Byte 1, bit 5\" is what counting from the left of the written byte gives; Arrow counts from the least significant end, so that `1 << (j % 8)` is the mask. Bytes are numbered from 0, so there is no \"byte 2\" in a bitmap of 12 slots, and a byte has no bit 10.",
        )
        .with(fig("arw-array").set("slot", 3))
        .hint("Divide the slot's number by 8. The quotient is the byte and the remainder is the bit.")
        .goal(
            "bitmap",
            "Make slots null until the two bytes of the bitmap read `0x5F 0x0A`.",
            fig("arw-array"),
            "bitmap=5F0A",
            "0x5F is `0101 1111`: bits 5 and 7 are clear, so slots 5 and 7 are null. 0x0A is `0000 1010`. Byte 1 describes slots 8 to 11 in its bits 0 to 3: bits 1 and 3 are set, so slots 9 and 11 hold values, and slots 8 and 10 are null. Bits 4 to 7 of byte 1 belong to no slot. They are padding and stay 0.

Four nulls, and the data buffer is still 48 bytes: a null gives nothing back.",
        )
        .hint("Write each byte in binary. A 0 at bit b of byte k is a null in slot 8 × k + b.")
        .text(
            "**What it costs.** A column of n `int32` values is 4n bytes of data, and ⌈n ÷ 8⌉ bytes of bitmap if it has nulls: one bit a value, 3% on top of an `int32`. NumPy has no such bit. That is why pandas, for most of its life, turned an integer column with one missing value into `float64` with NaN in the hole. In Arrow a column of any type can hold a null and keep its type.

A boolean column is packed like the bitmap: its data buffer holds one bit a value. A million booleans with nulls are two buffers of 125 000 bytes each.

**Alignment and padding.** The specification recommends that every buffer starts at an address that is a multiple of 8 or of 64 bytes, and is padded to a length that is a multiple of 8 or of 64, and it prefers 64. You have met both reasons. 64 bytes is a cache line (the caches lesson of the first course), so a buffer that starts on a boundary and is padded to one shares no line with its neighbour. And 64 bytes is the widest SIMD register in common use, the 512 bits of AVX-512 (the SIMD lesson of the performance course). A loop can load whole registers right to the end of a buffer with no scalar loop for the tail, because the padding is there to be read.

So the 2-byte bitmap and the 48-byte data buffer of the figure take 64 bytes each when they are allocated. In a column of millions the padding is nothing.",
        )
        .number(
            "bytes_null",
            "`fare_cents` for 10 000 000 trips is one Arrow `int32` array, and some fares are null. How many bytes do its two buffers hold, before padding?",
            41_250_000.0,
            "bytes",
            "Data: 10 000 000 × 4 = 40 000 000 bytes, with a slot for every null. Bitmap: 10 000 000 ÷ 8 = 1 250 000 bytes. Together 41 250 000. Without nulls the bitmap may be left out, and the array is 40 000 000 bytes.

Notice what did not enter the sum: how many of the fares are null. In Parquet a null costs a definition level and no value, so a column that is mostly null shrinks to almost nothing. In Arrow every slot is paid for. That is the price of finding slot j by arithmetic.",
        )
        .hint("Four bytes for every slot, and one bit for every slot.")
        .text(
            "A string has no fixed width, so a **string array** needs one more buffer. It has three:

- the validity bitmap, as before;
- the **offsets**: n + 1 signed 32-bit integers;
- the **data**: the UTF-8 bytes of all the strings end to end, with nothing between them.

Value i is the bytes from `offsets[i]` up to, and not including, `offsets[i + 1]`:

```rust
fn value<'a>(offsets: &[i32], data: &'a [u8], i: usize) -> &'a [u8] {
    &data[offsets[i] as usize..offsets[i + 1] as usize]
}
```

The specification's example is `['joe', null, null, 'mark']`. Its data buffer is the 7 bytes `joemark`, and its offsets are 0, 3, 3, 3, 7. The first offset is 0 and each of the others is where a value ends, which is why there are n + 1 of them. A value's length in bytes is the difference of two neighbouring offsets, known without touching the string.

This is the flat buffer with offsets that the lesson on cache-friendly data recommended in place of a `Vec<String>`, which keeps a pointer and a block on the heap for every value.",
        )
        .figure(
            fig("arw-string"),
            "Five station names in three buffers. Press a slot: its two offsets and its bytes light up. Then give the slot another value and watch every offset after it move. Try `Köln`, and count its bytes.",
        )
        .word(
            "slice",
            "A string array has the offsets `0, 16, 30, 30, 48, 64`. Which bytes of the data buffer are value 3? Answer as Rust writes the range: `start..end`.",
            &["30..48", "data[30..48]", "[30..48]", "30..=47"],
            "`offsets[3]` is 30 and `offsets[4]` is 48: bytes 30 up to, and not including, 48. That is 18 bytes, the length of `Eindhoven Centraal`.

Value 2 is `30..30`, no bytes at all. It is an empty string or a null, and the offsets cannot say which. Only the validity bitmap can.",
        )
        .hint("Value i runs from offsets[i] to offsets[i + 1]. Count the offsets from 0.")
        .goal(
            "emptynull",
            "Give the slots new values until the offsets read `0, 3, 3, 3, 9, 14` and the validity bitmap is `0x1B`.",
            fig("arw-string").set("values", "25340"),
            "offsets=0,3,3,3,9,14&bitmap=1B",
            "The differences of the offsets are the lengths in bytes: 3, 0, 0, 6 and 5. So slot 0 is `Ede`, slot 3 is `Zwolle` and slot 4 is `Köln`, whose ö is two bytes in UTF-8 (C3 B6): offsets count bytes, not characters.

Slots 1 and 2 both have length 0, and the bitmap tells them apart. 0x1B is `0001 1011`: bit 1 is set, so slot 1 is an empty string; bit 2 is clear, so slot 2 is null. SQL keeps `''` and `NULL` apart, and so does Arrow.",
        )
        .hint("The difference of two neighbouring offsets is a length in bytes. Then write 0x1B in binary and read it from the right.")
        .about(
            "strbytes",
            "`station` for 10 000 000 trips has no nulls, and its names are 14 bytes long on average. About how many megabytes do the offsets and the data take together? (1 MB = 10⁶ bytes.)",
            180.0,
            0.5,
            "MB",
            "Offsets: 10 000 001 × 4 bytes, about 40 MB. Data: 10 000 000 × 14 = 140 MB. Together about 180 MB. For short strings the offsets are a good part of the bill.

The same names as Python objects cost far more. On this course's server, with CPython 3.14, `sys.getsizeof(\"Amsterdam Zuid\")` is 55 bytes, and a list or a pandas `object` column adds an 8-byte pointer for each row.",
        )
        .hint("n + 1 offsets of 4 bytes, and n times the mean length.")
        .about(
            "maxstr",
            "The offsets are signed 32-bit integers. About how many million values of 16 bytes can one string array hold before its last offset no longer fits?",
            134.0,
            1.0,
            "million",
            "The largest offset is 2³¹ − 1 = 2 147 483 647, so the data buffer of one array stops just under 2 GiB. 2 147 483 647 ÷ 16 is 134 217 727 values: about 134 million. A table of a few hundred million trips passes that.

There are two ways on. `large_string` is the same layout with 64-bit offsets, at 8 bytes an offset. Or the column is kept as several arrays, each below the limit. The second is what a table does anyway, as you will see below.",
        )
        .hint("The data buffer can be at most 2³¹ − 1 bytes long.")
        .task(
            r#"
**Build one yourself.** Save this as `strings.rs`. It builds the three buffers of a string array and reads a value back out of them.

```rust
/// The three buffers of an Arrow string array.
struct StringArray {
    validity: Vec<u8>,
    offsets: Vec<i32>,
    data: Vec<u8>,
}

fn build(values: &[Option<&str>]) -> StringArray {
    let mut validity = vec![0u8; values.len().div_ceil(8)];
    let mut offsets = vec![0i32];
    let mut data = Vec::new();
    for (i, value) in values.iter().enumerate() {
        if let Some(text) = value {
            validity[i / 8] |= 1 << (i % 8);
            data.extend_from_slice(text.as_bytes());
        }
        offsets.push(data.len() as i32);
    }
    StringArray { validity, offsets, data }
}

impl StringArray {
    fn get(&self, i: usize) -> Option<&str> {
        if self.validity[i / 8] & (1 << (i % 8)) == 0 {
            return None;
        }
        let (from, to) = (self.offsets[i] as usize, self.offsets[i + 1] as usize);
        std::str::from_utf8(&self.data[from..to]).ok()
    }
}

fn main() {
    let stations = [
        Some("Utrecht Centraal"),
        None,
        Some(""),
        Some("Köln Hbf"),
        Some("Ede-Wageningen"),
    ];
    let array = build(&stations);
    println!("validity {:08b}", array.validity[0]);
    println!("offsets  {:?}", array.offsets);
    let raw: Vec<u8> = array.offsets.iter().flat_map(|o| o.to_le_bytes()).collect();
    println!("as bytes {raw:02x?}");
    println!("data     {} bytes, 16..25 = {:02x?}", array.data.len(), &array.data[16..25]);
    for i in 0..stations.len() {
        println!("{i}: {:?}", array.get(i));
    }
}
```

```bash
rustc -O strings.rs && ./strings
```

On the server it prints:

```
validity 00011101
offsets  [0, 16, 16, 16, 25, 39]
as bytes [00, 00, 00, 00, 10, 00, 00, 00, 10, 00, 00, 00, 10, 00, 00, 00, 19, 00, 00, 00, 27, 00, 00, 00]
data     39 bytes, 16..25 = [4b, c3, b6, 6c, 6e, 20, 48, 62, 66]
0: Some("Utrecht Centraal")
1: None
2: Some("")
3: Some("Köln Hbf")
4: Some("Ede-Wageningen")
```

Read it against the rules. The bitmap `00011101` has bit 1 clear: slot 1 is the null. The offsets as bytes are little-endian `int32` values: `10 00 00 00` is 16. Slots 1 and 2 are both `16..16`, and `get` tells the null from the empty string by the bitmap alone. `Köln Hbf` is 8 characters in 9 bytes, 16 to 24, because ö is `c3 b6`.
"#,
        )
        .text(
            "The other types are built from the same parts.

- A **list** array, `list<int32>`, has a validity bitmap, n + 1 offsets and a **child array**: an `int32` array of all the elements end to end, with a validity bitmap of its own. Row i is the child's slots `offsets[i]` up to `offsets[i + 1]`. A string array is a list of bytes with the child written in place.
- A **struct** array has a child array for each field, each as long as the struct, and a bitmap of its own. A field of a row is there when its own bit and the struct's bit are both set.
- A **dictionary** array is an array of integer indices and a **dictionary**, an array of the distinct values. A pandas categorical is one. A Parquet dictionary page is followed by bit-packed runs of indices; here the indices are whole integers of 8 to 64 bits, so index j is again one load.

`large_string` and `large_list` are the same layouts with 64-bit offsets.

Compare this with the lesson on nested data. Parquet flattens a list column to its leaf values and writes a repetition level and a definition level beside each entry, and a reader finds row i by walking the levels from the start of a page, counting the entries whose r is 0. Arrow keeps the shape in the offsets: row i is two loads away. The price is the one you have just worked out. Arrow's form is larger, and nothing in it is compressed.",
        )
        .figure(
            fig("arw-nested"),
            "Four rows of a `list<int32>` column. Above, Arrow's buffers; below, the levels Parquet writes for the same rows. Press a row and give it another value. Compare what each format stores for a null list, an empty list and a list that holds a null.",
        )
        .goal(
            "levels",
            "The definition levels of a `list<int32>` column of four rows read `3 3 0 1 2` in Parquet. Build those rows here, and read off what Arrow stores for them.",
            fig("arw-nested").set("rows", "0000"),
            "d=3,3,0,1,2",
            "Four rows wrote five entries, so one row wrote two of them: the two with d = 3 are the two values of `[7, 8]`, and the second has r = 1. d = 0 is a null list, d = 1 an empty list, and d = 2 a list whose one element is null. Five entries, and two values.

Arrow says the same with three small buffers and a child. The list's validity is `0x0D`, `1101` read from the right: row 1 is null. The offsets are 0, 2, 2, 2, 3. The child has three slots, 7, 8 and a null, and its own bitmap is `0x03`. The null list and the empty list take no slot of the child, and the validity bit tells them apart, as it did for the null and the empty string.",
        )
        .hint("d = 3 is a value, d = 2 a null element, d = 1 an empty list and d = 0 a null list. Two values in a row belong to one list.")
        .text(
            "**Batches and tables.** A **record batch** is a schema and one array for each field, all of the same length: a horizontal cut of a table. A pyarrow `Table` is the same cut many times over. Each of its columns is a **chunked array**, a list of arrays. A Parquet reader fills a chunk or more from each row group, nothing forces 40 GB of a column into one allocation, and each chunk of strings stays under its 2 GiB.

**Slicing** copies nothing. An array is a length, an **offset** and pointers to its buffers, so `column.slice(1000, 500)` makes a new small header with offset 1000 and length 500 over the same buffers. Arrow data is immutable, which is what makes the sharing safe. It has one consequence to remember: `nbytes` counts what the slice uses, and `get_total_buffer_size()` counts the whole buffers it keeps alive. A slice of 10 rows can pin a gigabyte.

**Kernels.** The functions that compute on arrays are loops over these buffers, and the layout is what lets a compiler vectorise them, as the SIMD lesson showed: values of one width, side by side, with no pointer to follow. Nulls put no branch into the loop. To add two `int32` columns, a kernel adds every slot, the null ones included, since they have bytes. Separately it ANDs the two bitmaps, 64 slots to a `u64`:

```rust
fn add(a: &[i32], b: &[i32], out: &mut [i32]) {
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x.wrapping_add(*y);
    }
}

fn both_valid(a: &[u64], b: &[u64], out: &mut [u64]) {
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x & y;
    }
}
```

This is why a null keeps its slot. The positions of the two columns stay in step, and validity is settled a word at a time, not a value at a time.",
        )
        .text(
            r#"
**Between processes: IPC.** Arrow's interprocess format sends a table as a stream of **messages**: the schema first, then dictionaries and record batches. A message is a small header, written with Flatbuffers, and a **body**. The body of a record batch is its buffers themselves, one after another, each padded to a multiple of 8 bytes, and the header gives the offset and length of each. Nothing is encoded, so reading a batch is reading its header and pointing into its body.

The **IPC file format** wraps such a stream: the magic bytes `ARROW1`, the stream, a footer with the schema and the place of every batch, the footer's length, and `ARROW1` again. Like a Parquet file it is opened from its end. Feather version 2 is exactly this format.

Now recall the page cache from the Linux course. Map such a file with `mmap` and the pages of the file *are* the buffers. pyarrow's documentation writes 10 million `int32` values to `bigfile.arrow` and reads them back like this:

```python
with pa.memory_map('bigfile.arrow', 'rb') as source:
    loaded_array = pa.ipc.open_file(source).read_all()
print("LEN:", len(loaded_array))
print("RSS: {}MB".format(pa.total_allocated_bytes() >> 20))
```

```
LEN: 10000000
RSS: 0MB
```

Read through `pa.OSFile` instead, the same file gives `RSS: 38MB` there. With the map the table is usable at once, its pages are loaded as your code touches them, and two processes that map the file share one copy.

One trap: `feather.write_feather` compresses the bodies with LZ4 by default (where pyarrow was built with it, which is the usual case), and a compressed body has to be decompressed into new memory. For a file that is meant to be mapped, pass `compression="uncompressed"`. `pa.ipc.new_file` does not compress unless you ask.

**Within a process: the C data interface.** Two small C structs: `ArrowSchema` (the type as a format string, a name, the children) and `ArrowArray` (length, null count, offset, pointers to the buffers and to the children, and a `release` callback that the receiver calls when it is done). A library that fills them in hands its buffers to another library in the same process, with no copy and without either being built against the other. This is how `pa.table(df)` takes a Polars frame (Polars 1.3 and pyarrow 15, or later), and how DuckDB runs SQL over a pyarrow table that it finds by its variable name.
"#,
        )
        .figure(
            fig("arw-share"),
            "One column of `trips` as an Arrow array, and six things to do with it. Choose the column, the number of rows and the operation, switch the nulls on and off, and read which buffers the result shares with the array and which bytes are new. `ticket` is a made-up column of codes that are all different; every string here is 16 bytes long.",
        )
        .goal(
            "free",
            "With pandas before 3.0, `station.to_pandas()` on 10 000 000 rows with nulls builds an array of pointers to Python objects. Keep the operation, and find a column that NumPy can use without one byte being copied.",
            fig("arw-share")
                .set("op", "numpy")
                .set("column", "station")
                .set("nulls", 1)
                .set("rows", 7),
            "op=numpy&copied=0",
            "Two things had to go. A string has no layout that NumPy shares, so the column must be `fare_cents` or `distance_km`. And NumPy's `int32` and `float64` arrays have no validity bitmap, so the nulls must go as well.

What is left is a NumPy array already: the data buffer is n little-endian values side by side, and `to_numpy()` returns a view of it. The view is read-only, because Arrow data is immutable.

pyarrow's `Array.to_numpy()` has `zero_copy_only=True` by default: it raises where it would have to copy. That is a good default. You learn about the copy when you write the line, not when the job runs out of memory.

That holds for an `Array`. A column taken from a table is a `ChunkedArray`, whose `to_numpy()` has `zero_copy_only=False` and copies without a word. Take `column.chunk(0)` when you want the check.",
        )
        .hint("NumPy needs values of one fixed width, side by side, and has nowhere to keep a null.")
        .text(
            r#"
Where copies still happen in your tools:

- **Parquet to Arrow is a decode.** Decompress the page, look the indices up in the dictionary, unpack the runs, turn definition levels into a validity bitmap and lengths into offsets. Every byte of the result is new. The other way is an encode.
- **Arrow to NumPy** is free for a numeric column with no nulls, in one chunk. With nulls, integers become `float64` with NaN, a new array of 8 bytes a value. With several chunks the values are copied into one contiguous array, because NumPy has no chunks.
- **Arrow to a pandas `object` column** (what a string column became before pandas 3.0) is the dear one: an array of 8-byte pointers, and Python `str` objects for them to point at. By default pyarrow makes one object for each *distinct* string (`deduplicate_objects=True`), so `station` becomes 10 million pointers to a few hundred objects, and a column of distinct values gets an object for every row. Every `.str` method afterwards chases those pointers.
- **pandas 3.0** (January 2026) changed the default. A column of strings has the dtype `str`, which is backed by PyArrow when PyArrow is installed, so the bytes stay in Arrow buffers. Before 3.0 you asked for it: `dtype="string[pyarrow]"`, or `dtype_backend="pyarrow"` in a reader such as `pd.read_parquet`, which keeps every column in Arrow and skips the conversion.
- **Polars** keeps its columns in Arrow's layout, in an implementation of its own in Rust, and exchanges them with pyarrow through the C data interface. Its `to_numpy` is zero-copy on the same three conditions: a numeric type, no nulls, one chunk. Its `to_arrow()` hands strings out as `large_string` by default.
- **Spark** runs your Python code in worker processes beside the JVM. A plain Python UDF used to receive its rows as pickled Python objects. A pandas UDF, `mapInPandas` and `toPandas()` move them as Arrow record batches of at most `spark.sql.execution.arrow.maxRecordsPerBatch` rows, 10 000 by default. The bytes still cross a socket and are copied, but as whole buffers and not as objects. From Spark 4.2, plain Python UDFs go the same way by default. For `toPandas()` the switch is `spark.sql.execution.arrow.pyspark.enabled`: the documentation of Spark 3.5 says it is off by default and that of 4.3 says it is on, so ask your Databricks runtime with `spark.conf.get`. The dataflow course returns to this.

Two newer layouts, in a line each. A **string view** array holds a 16-byte view for each string: its length, and then the bytes themselves if there are at most 12, or else a 4-byte prefix and the place of the bytes in a data buffer. The specification adapted it from Umbra, a database built at the Technical University of Munich, and Polars keeps its strings this way. A **run-end encoded** array stores the value of each run once, with the index at which the run ends, for columns that are sorted or nearly constant.
"#,
        )
        .number(
            "copied",
            "`fare_cents` again: 10 000 000 `int32` values, some of them null, in one Arrow array. You call `to_numpy(zero_copy_only=False)`. How many megabytes does the new NumPy array take? (1 MB = 10⁶ bytes.)",
            80.0,
            "MB",
            "NumPy cannot mark an `int32` as missing, so the result is `float64` with NaN for each null: 10 000 000 × 8 = 80 MB. That is twice the 40 MB data buffer it was made from, and both exist at once.

40 MB is the size of the buffer, but a column without nulls would not be copied at all. And the copy changed the type: comparisons and joins on the result now compare floats, and for an `int64` column the same conversion loses digits above 2⁵³. Keeping the column in Arrow (`int32[pyarrow]` in pandas) or in a masked dtype (`Int32`) avoids both.",
        )
        .with(fig("arw-share").set("op", "numpy").set("column", "fare").set("rows", 6))
        .hint("An integer array in NumPy has no place for a null. Which type does?")
        .text(
            "**What you can do now**

- Lay a nullable numeric column out as a validity bitmap and a data buffer, and find the byte and the bit of any slot.
- Read a string or a list out of its offsets, and tell a null from an empty value.
- Work out the bytes of an Arrow column from its length, its type and the mean length of its strings, and say when 32-bit offsets run out.
- Say why a slice is free, why kernels on these buffers vectorise, and why an uncompressed IPC file can be mapped and used at once.
- Predict which conversions between Parquet, Arrow, NumPy, pandas, Polars and Spark share buffers, which allocate, and how much.

Next: files on object storage, where ranges, sizes and small files decide what a read costs.",
        )
}

// The buffers of the format, as the specification lays them out.

/// The validity bitmap of an array whose slot j holds a value when
/// `valid[j]`: bit j mod 8 of byte j ÷ 8, least significant bit first.
/// The bits past the last slot are padding and stay 0.
pub fn validity(valid: &[bool]) -> Vec<u8> {
    let mut bitmap = vec![0_u8; valid.len().div_ceil(8)];
    for (j, _) in valid.iter().enumerate().filter(|(_, v)| **v) {
        bitmap[j / 8] |= 1 << (j % 8);
    }
    bitmap
}

/// Whether slot `j` holds a value, as the specification writes the test.
pub fn is_valid(bitmap: &[u8], j: usize) -> bool {
    bitmap[j / 8] & (1 << (j % 8)) != 0
}

/// `len` rounded up to a multiple of `to`: a buffer's allocated length.
pub fn padded(len: u64, to: u64) -> u64 {
    len.div_ceil(to) * to
}

/// The three buffers of a string array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringBuffers {
    pub validity: Vec<u8>,
    /// One more than the slots: where each value ends, after a first 0.
    pub offsets: Vec<i32>,
    /// The UTF-8 bytes of every value, end to end.
    pub data: Vec<u8>,
}

/// A string array of `values`. A null adds no bytes, so its two offsets
/// are equal, as an empty string's are.
pub fn string_buffers(values: &[Option<&str>]) -> StringBuffers {
    let mut offsets = vec![0];
    let mut data = Vec::new();
    for value in values {
        data.extend_from_slice(value.unwrap_or("").as_bytes());
        offsets.push(i32::try_from(data.len()).unwrap_or(i32::MAX));
    }
    let valid: Vec<bool> = values.iter().map(Option::is_some).collect();
    StringBuffers {
        validity: validity(&valid),
        offsets,
        data,
    }
}

/// One row of a `list<int32>` column: no list, or its elements.
pub type Row = Option<Vec<Option<i32>>>;

/// The buffers of a `list<int32>` array: its own validity and offsets,
/// and the child array of all the elements.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListBuffers {
    pub validity: Vec<u8>,
    pub offsets: Vec<i32>,
    /// The child's slots; `None` is a null element.
    pub child: Vec<Option<i32>>,
}

impl ListBuffers {
    /// The child array's own validity bitmap.
    pub fn child_validity(&self) -> Vec<u8> {
        let valid: Vec<bool> = self.child.iter().map(Option::is_some).collect();
        validity(&valid)
    }
}

/// A list array of `rows`. A null list takes no slot of the child here
/// (the specification allows it one, but asks for none).
pub fn list_buffers(rows: &[Row]) -> ListBuffers {
    let mut offsets = vec![0];
    let mut child = Vec::new();
    for row in rows {
        child.extend(row.iter().flatten().copied());
        offsets.push(i32::try_from(child.len()).unwrap_or(i32::MAX));
    }
    let valid: Vec<bool> = rows.iter().map(Option::is_some).collect();
    ListBuffers {
        validity: validity(&valid),
        offsets,
        child,
    }
}

/// One entry of the leaf column Parquet writes for a list column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// The row the entry belongs to.
    pub row: usize,
    /// Repetition level: 0 starts a row, 1 goes on with its list.
    pub r: u8,
    /// Definition level: 0 a null list, 1 an empty list, 2 a null
    /// element, 3 a value.
    pub d: u8,
    pub value: Option<i32>,
}

/// The levels of `rows` in Parquet's three-level form, with the list and
/// its element both optional:
///
/// ```text
/// optional group xs (LIST) { repeated group list { optional int32 element; } }
/// ```
pub fn list_levels(rows: &[Row]) -> Vec<Level> {
    let mut levels = Vec::new();
    for (row, list) in rows.iter().enumerate() {
        let gap = |d| Level {
            row,
            r: 0,
            d,
            value: None,
        };
        match list {
            None => levels.push(gap(0)),
            Some(items) if items.is_empty() => levels.push(gap(1)),
            Some(items) => {
                for (at, item) in items.iter().enumerate() {
                    levels.push(Level {
                        row,
                        r: u8::from(at > 0),
                        d: if item.is_some() { 3 } else { 2 },
                        value: *item,
                    });
                }
            }
        }
    }
    levels
}

// Small pieces the figures share.

/// Bytes as they are written in the lesson: "0x5F 0x0A".
fn hex(bytes: &[u8]) -> String {
    let parts: Vec<String> = bytes.iter().map(|b| format!("0x{b:02X}")).collect();
    parts.join(" ")
}

/// Bytes as a dump shows them: "FA 05 00 00".
fn dump(bytes: &[u8]) -> String {
    let parts: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    parts.join(" ")
}

/// Whether a goal's hex ("5F0A", "0x5F 0x0A") names exactly `bytes`.
fn hex_is(want: &str, bytes: &[u8]) -> bool {
    let want: String = want
        .to_uppercase()
        .replace("0X", "")
        .chars()
        .filter(char::is_ascii_hexdigit)
        .collect();
    let have: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
    want == have
}

/// Whether a goal's list ("0,3,3,7") is exactly `have`.
fn list_is(want: &str, have: impl IntoIterator<Item = i64>) -> bool {
    let want: Option<Vec<i64>> = want.split(',').map(|n| n.trim().parse().ok()).collect();
    want.is_some_and(|want| want == have.into_iter().collect::<Vec<_>>())
}

/// Numbers as a list is read: "0, 3, 3, 7".
fn listed<T: ToString>(numbers: &[T]) -> String {
    let parts: Vec<String> = numbers.iter().map(ToString::to_string).collect();
    parts.join(", ")
}

/// The digits of a parameter, each below `kinds`, for at most `N` places;
/// the places it does not name keep `default`.
fn places<const N: usize>(text: &str, kinds: usize, default: [usize; N]) -> [usize; N] {
    let mut out = default;
    for (place, c) in out.iter_mut().zip(text.chars()) {
        if let Some(kind) = c.to_digit(10).map(|d| d as usize).filter(|d| *d < kinds) {
            *place = kind;
        }
    }
    out
}

/// A parameter as a place below `count`.
fn place(spec: &FigureSpec, name: &str, count: usize) -> usize {
    usize::try_from(spec.whole(name, 0))
        .unwrap_or(0)
        .min(count - 1)
}

/// A byte count in decimal units, as the lesson's sums are: "41.25 MB".
fn size(bytes: u64) -> String {
    const UNITS: [(&str, f64); 3] = [("GB", 1e9), ("MB", 1e6), ("kB", 1e3)];
    for (unit, scale) in UNITS {
        if bytes as f64 >= scale {
            let text = format!("{:.3}", bytes as f64 / scale);
            let text = text.trim_end_matches('0').trim_end_matches('.');
            return format!("{text} {unit}");
        }
    }
    format!("{bytes} B")
}

// A nullable int32 array: its validity bitmap and its data buffer.

/// The slots of the array in the figure.
const SLOTS: usize = 12;
/// The fares it starts with, in cents.
const FARES: [i32; SLOTS] = [250, 410, 250, 1290, 320, 180, 250, 870, 410, 250, 1530, 320];
/// The largest fare the slider reaches.
const TOP_FARE: i32 = 2000;

/// A nullable `int32` array of twelve slots, drawn as the array, its
/// validity bitmap and its data buffer.
#[derive(Clone, Debug)]
pub struct Slots {
    values: [i32; SLOTS],
    valid: [bool; SLOTS],
    /// The slot whose bit and bytes are spelled out.
    picked: usize,
}

impl Slots {
    /// `nulls`: the slots that start null, as "5,7"; `slot`: the one that
    /// starts chosen.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut valid = [true; SLOTS];
        for slot in spec
            .text("nulls", "")
            .split(',')
            .filter_map(|n| n.trim().parse::<usize>().ok())
            .filter(|n| *n < SLOTS)
        {
            valid[slot] = false;
        }
        Self {
            values: FARES,
            valid,
            picked: place(spec, "slot", SLOTS),
        }
    }

    fn bitmap(&self) -> Vec<u8> {
        validity(&self.valid)
    }

    /// The data buffer: every slot's four bytes, little-endian.
    fn data(&self) -> Vec<u8> {
        self.values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn nulls(&self) -> usize {
        self.valid.iter().filter(|v| !**v).count()
    }

    /// The chosen slot's four bytes in the data buffer.
    fn picked_bytes(&self) -> String {
        dump(&self.values[self.picked].to_le_bytes())
    }
}

impl Figure for Slots {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 2.0;
        const CELL: f64 = 33.0;
        let mut svg = Svg::new();
        let bitmap = self.bitmap();
        svg.text(
            (LEFT, 11.0),
            "lf-small lf-muted",
            "the array as a program reads it: 12 slots of int32",
        );
        for i in 0..SLOTS {
            let x = LEFT + CELL * i as f64;
            let valid = self.valid[i];
            let shown = if valid {
                self.values[i].to_string()
            } else {
                "null".to_owned()
            };
            let class = if i == self.picked {
                "lf-bit lf-chosen"
            } else {
                "lf-bit"
            };
            svg.hit(&format!("slot:{i}"), &format!("Slot {i}: {shown}"), |s| {
                s.rect((x + 1.0, 16.0, CELL - 2.0, 34.0), 4.0, class);
                s.text(
                    (x + CELL / 2.0, 27.0),
                    "lf-mid lf-tiny lf-muted",
                    &i.to_string(),
                );
                s.text(
                    (x + CELL / 2.0, 43.0),
                    if valid {
                        "lf-mid lf-small lf-mono"
                    } else {
                        "lf-mid lf-small lf-muted"
                    },
                    &shown,
                );
            });
        }
        svg.text(
            (LEFT, 66.0),
            "lf-small",
            "validity bitmap: 2 bytes, one bit for every slot",
        );
        for (k, byte) in bitmap.iter().enumerate() {
            let x0 = LEFT + 202.0 * k as f64;
            svg.rect((x0, 72.0, 194.0, 58.0), 4.0, "lf-box");
            svg.text(
                (x0 + 97.0, 85.0),
                "lf-mid lf-small",
                &format!("byte {k} = 0x{byte:02X}"),
            );
            for pos in 0..8 {
                let bit = 7 - pos;
                let slot = 8 * k + bit;
                let x = x0 + 1.0 + 24.0 * pos as f64;
                if slot >= SLOTS {
                    svg.rect((x + 1.0, 90.0, 22.0, 24.0), 3.0, "lf-soft");
                    svg.text((x + 12.0, 109.0), "lf-mid lf-digit lf-muted", "0");
                    continue;
                }
                let on = self.valid[slot];
                let mut class = if on { "lf-bit lf-on" } else { "lf-bit" }.to_owned();
                if slot == self.picked {
                    class.push_str(" lf-chosen");
                }
                let label = format!(
                    "Bit {bit} of byte {k}, slot {slot}: {}",
                    if on { "1, a value" } else { "0, null" }
                );
                svg.hit(&format!("bit:{slot}"), &label, |s| {
                    s.rect((x + 1.0, 90.0, 22.0, 24.0), 3.0, &class);
                    s.text(
                        (x + 12.0, 109.0),
                        if on {
                            "lf-mid lf-digit lf-on-ink"
                        } else {
                            "lf-mid lf-digit"
                        },
                        if on { "1" } else { "0" },
                    );
                });
                svg.text(
                    (x + 12.0, 125.0),
                    "lf-mid lf-tiny lf-muted",
                    &slot.to_string(),
                );
            }
            if 8 * k + 7 >= SLOTS {
                svg.text(
                    (x0 + 49.0, 125.0),
                    "lf-mid lf-tiny lf-muted",
                    "padding, no slot",
                );
            }
        }
        svg.text(
            (LEFT, 144.0),
            "lf-small lf-muted",
            "under each bit, its slot: bit j mod 8 of byte j ÷ 8",
        );
        svg.text(
            (LEFT, 162.0),
            "lf-small",
            "data buffer: 48 bytes; the small numbers are byte offsets",
        );
        for i in 0..SLOTS {
            let x = LEFT + CELL * i as f64;
            let valid = self.valid[i];
            let mut class = if valid { "lf-box" } else { "lf-soft" }.to_owned();
            if i == self.picked {
                class.push_str(" lf-chosen");
            }
            svg.rect((x + 1.0, 168.0, CELL - 2.0, 34.0), 4.0, &class);
            svg.text(
                (x + CELL / 2.0, 179.0),
                "lf-mid lf-tiny lf-muted",
                &(4 * i).to_string(),
            );
            svg.text(
                (x + CELL / 2.0, 195.0),
                if valid {
                    "lf-mid lf-small lf-mono"
                } else {
                    "lf-mid lf-small lf-mono lf-muted"
                },
                &self.values[i].to_string(),
            );
        }
        let at = self.picked;
        svg.text(
            (LEFT, 222.0),
            "lf-small",
            &format!(
                "slot {at}: bit {} of byte {} · data bytes {} to {}",
                at % 8,
                at / 8,
                4 * at,
                4 * at + 3
            ),
        );
        svg.text(
            (LEFT, 238.0),
            "lf-small lf-mono",
            &if self.valid[at] {
                format!(
                    "{} = {}, little-endian",
                    self.picked_bytes(),
                    self.values[at]
                )
            } else {
                format!("{}: still there, and not to be read", self.picked_bytes())
            },
        );
        let nulls = self.nulls();
        svg.text(
            (200.0, 264.0),
            "lf-mid lf-big",
            &format!(
                "bitmap {} · {}",
                hex(&bitmap),
                if nulls == 0 {
                    "no nulls".to_owned()
                } else {
                    counted(nulls, "null", "nulls")
                }
            ),
        );
        let (bits, data) = (bitmap.len() as u64, self.data().len() as u64);
        svg.text(
            (200.0, 283.0),
            "lf-mid lf-small",
            &if nulls == 0 {
                format!("with no nulls the bitmap may be left out: {data} bytes")
            } else {
                format!(
                    "{bits} + {data} = {} bytes · padded to 64 each: {} + {} = {}",
                    bits + data,
                    padded(bits, 64),
                    padded(data, 64),
                    padded(bits, 64) + padded(data, 64)
                )
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let at = self.picked;
        vec![
            button(
                "null",
                &if self.valid[at] {
                    format!("Make slot {at} null")
                } else {
                    format!("Give slot {at} its value back")
                },
                true,
            ),
            slider(
                "value",
                &format!("Value in slot {at}"),
                (0.0, f64::from(TOP_FARE), 10.0),
                f64::from(self.values[at]),
                format!("{} cents", self.values[at]),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let slot = |text: &str| text.parse::<usize>().ok().filter(|i| *i < SLOTS);
        if let Some(i) = action.hit("slot:").and_then(slot) {
            self.picked = i;
        }
        if let Some(i) = action.hit("bit:").and_then(slot) {
            self.picked = i;
            self.valid[i] = !self.valid[i];
        }
        if action.pressed() == Some("null") {
            self.valid[self.picked] = !self.valid[self.picked];
        }
        if let Some(value) = action.set("value")
            && value.is_finite()
        {
            #[allow(clippy::cast_possible_truncation)]
            let value = value.round().clamp(0.0, f64::from(TOP_FARE)) as i32;
            self.values[self.picked] = value;
        }
    }

    fn readout(&self) -> String {
        let at = self.picked;
        let bitmap = self.bitmap();
        let (bit, byte) = (at % 8, at / 8);
        let (first, last) = (4 * at, 4 * at + 3);
        let slot = if self.valid[at] {
            format!(
                "Slot {at} holds {}: its validity bit is bit {bit} of byte {byte}, and its value is data bytes {first} to {last}, {}.",
                self.values[at],
                self.picked_bytes()
            )
        } else {
            format!(
                "Slot {at} is null: bit {bit} of byte {byte} is 0, and data bytes {first} to {last} still hold {}, which no reader may use.",
                self.picked_bytes()
            )
        };
        let nulls = self.nulls();
        let (bits, data) = (bitmap.len(), self.data().len());
        format!(
            "{slot} The bitmap is {} with {} in {SLOTS} slots, and the two buffers hold {bits} + {data} = {} bytes.",
            hex(&bitmap),
            if nulls == 0 {
                "no nulls".to_owned()
            } else {
                counted(nulls, "null", "nulls")
            },
            bits + data
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "bitmap" => hex_is(want, &self.bitmap()),
            "nulls" => want.parse() == Ok(self.nulls()),
            "slot" => want.parse() == Ok(self.picked),
            "value" => want.parse() == Ok(self.values[self.picked]),
            _ => false,
        })
    }
}

// A string array: validity, offsets and bytes.

/// What a slot of the string figure can hold: a null, the empty string,
/// or a name. `Köln` is 4 characters in 5 bytes.
const WORDS: [Option<&str>; 6] = [
    None,
    Some(""),
    Some("Ede"),
    Some("Köln"),
    Some("Zwolle"),
    Some("Den Haag"),
];
/// The same, as the control names them.
const WORD_NAMES: [&str; 6] = ["null", "\"\"", "Ede", "Köln", "Zwolle", "Den Haag"];
/// The slots of the string array.
const NAMES: usize = 5;

/// A string array of five slots, drawn as its three buffers.
#[derive(Clone, Debug)]
pub struct Strings {
    /// Which of [`WORDS`] each slot holds.
    holds: [usize; NAMES],
    picked: usize,
}

impl Strings {
    /// `values`: a digit for each slot, naming one of the six things a
    /// slot can hold (0 null, 1 empty, 2 Ede, 3 Köln, 4 Zwolle, 5 Den
    /// Haag); `slot`: the one that starts chosen.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            holds: places(spec.text("values", ""), WORDS.len(), [2, 4, 0, 5, 3]),
            picked: place(spec, "slot", NAMES),
        }
    }

    fn values(&self) -> Vec<Option<&'static str>> {
        self.holds.iter().map(|kind| WORDS[*kind]).collect()
    }

    fn buffers(&self) -> StringBuffers {
        string_buffers(&self.values())
    }

    /// The chosen slot's range of the data buffer.
    fn range(&self) -> (usize, usize) {
        let offsets = self.buffers().offsets;
        let at = |i: usize| usize::try_from(offsets[i]).unwrap_or(0);
        (at(self.picked), at(self.picked + 1))
    }

    fn count(&self, kind: usize) -> usize {
        self.holds.iter().filter(|k| **k == kind).count()
    }
}

impl Figure for Strings {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 2.0;
        const CELL: f64 = 79.2;
        const BYTE: f64 = 19.8;
        let mut svg = Svg::new();
        let buffers = self.buffers();
        let values = self.values();
        let (from, to) = self.range();
        svg.text(
            (LEFT, 11.0),
            "lf-small lf-muted",
            "the array as a program reads it: 5 strings",
        );
        for (i, value) in values.iter().enumerate() {
            let x = LEFT + CELL * i as f64;
            let shown = value.map_or("null".to_owned(), |text| format!("\"{text}\""));
            let class = if i == self.picked {
                "lf-bit lf-chosen"
            } else {
                "lf-bit"
            };
            svg.hit(&format!("slot:{i}"), &format!("Slot {i}: {shown}"), |s| {
                s.rect((x + 1.0, 16.0, CELL - 2.0, 34.0), 4.0, class);
                s.text(
                    (x + CELL / 2.0, 27.0),
                    "lf-mid lf-tiny lf-muted",
                    &i.to_string(),
                );
                s.text(
                    (x + CELL / 2.0, 43.0),
                    if value.is_some() {
                        "lf-mid lf-small"
                    } else {
                        "lf-mid lf-small lf-muted"
                    },
                    &shown,
                );
            });
        }
        // The validity bitmap: one byte, drawn as it is written.
        svg.text((LEFT, 70.0), "lf-small", "validity bitmap: 1 byte,");
        svg.text(
            (LEFT, 85.0),
            "lf-small",
            &format!("0x{:02X}, slot 0 on the right", buffers.validity[0]),
        );
        for pos in 0..8 {
            let bit = 7 - pos;
            let x = 238.0 + 20.0 * pos as f64;
            if bit >= NAMES {
                svg.rect((x + 1.0, 58.0, 18.0, 22.0), 3.0, "lf-soft");
                svg.text((x + 10.0, 75.0), "lf-mid lf-digit lf-muted", "0");
                continue;
            }
            let on = is_valid(&buffers.validity, bit);
            let mut class = if on { "lf-bit lf-on" } else { "lf-bit" }.to_owned();
            if bit == self.picked {
                class.push_str(" lf-chosen");
            }
            svg.rect((x + 1.0, 58.0, 18.0, 22.0), 3.0, &class);
            svg.text(
                (x + 10.0, 75.0),
                if on {
                    "lf-mid lf-digit lf-on-ink"
                } else {
                    "lf-mid lf-digit"
                },
                if on { "1" } else { "0" },
            );
            svg.text(
                (x + 10.0, 91.0),
                "lf-mid lf-tiny lf-muted",
                &bit.to_string(),
            );
        }
        svg.text((268.0, 91.0), "lf-mid lf-tiny lf-muted", "padding");
        // The offsets.
        svg.text(
            (LEFT, 108.0),
            "lf-small",
            "offsets: 6 × int32 = 24 bytes, one more than the slots",
        );
        for (k, offset) in buffers.offsets.iter().enumerate() {
            let x = 20.0 + 60.0 * k as f64;
            let lit = k == self.picked || k == self.picked + 1;
            svg.rect(
                (x + 1.0, 114.0, 58.0, 24.0),
                3.0,
                if lit { "lf-fill-accent" } else { "lf-box" },
            );
            svg.text(
                (x + 30.0, 131.0),
                "lf-mid lf-mono lf-bold",
                &offset.to_string(),
            );
            svg.text(
                (x + 30.0, 149.0),
                "lf-mid lf-tiny lf-muted",
                &format!("offsets[{k}]"),
            );
        }
        // The data: every byte in a cell, twenty to a row.
        svg.text(
            (LEFT, 166.0),
            "lf-small",
            &format!(
                "data: {}, the UTF-8 of every string end to end",
                counted(buffers.data.len(), "byte", "bytes")
            ),
        );
        if buffers.data.is_empty() {
            svg.text(
                (200.0, 200.0),
                "lf-mid lf-small lf-muted",
                "no bytes: every slot is null or empty",
            );
        }
        for (at, byte) in buffers.data.iter().enumerate() {
            let x = LEFT + BYTE * (at % 20) as f64;
            let y = 172.0 + 36.0 * (at / 20) as f64;
            let lit = (from..to).contains(&at);
            svg.rect(
                (x + 1.0, y, BYTE - 2.0, 20.0),
                2.0,
                if lit { "lf-fill-accent" } else { "lf-box" },
            );
            let (class, text) = match *byte {
                b' ' => ("lf-mid lf-tiny lf-muted", "sp".to_owned()),
                b if b.is_ascii_graphic() => ("lf-mid lf-small lf-mono", char::from(b).to_string()),
                b => ("lf-mid lf-tiny lf-mono", format!("{b:02X}")),
            };
            svg.text((x + BYTE / 2.0, y + 14.0), class, &text);
            svg.text(
                (x + BYTE / 2.0, y + 30.0),
                "lf-mid lf-tiny lf-muted",
                &at.to_string(),
            );
        }
        let at = self.picked;
        svg.text(
            (200.0, 262.0),
            "lf-mid lf-bold",
            &match values[at] {
                None => format!("slot {at} is null: data[{from}..{to}], validity bit 0"),
                Some("") => format!("slot {at} is \"\": data[{from}..{to}], validity bit 1"),
                Some(text) => format!("slot {at} = data[{from}..{to}] = \"{text}\""),
            },
        );
        let (bits, offsets, data) = (
            buffers.validity.len(),
            4 * buffers.offsets.len(),
            buffers.data.len(),
        );
        svg.text(
            (200.0, 282.0),
            "lf-mid lf-small",
            &format!(
                "{bits} + {offsets} + {data} = {} bytes in three buffers",
                bits + offsets + data
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![pick(
            "holds",
            &format!("Slot {} holds", self.picked),
            &WORD_NAMES,
            self.holds[self.picked],
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action
            .hit("slot:")
            .and_then(|i| i.parse::<usize>().ok())
            .filter(|i| *i < NAMES)
        {
            self.picked = i;
        }
        if let Some(kind) = action.picked("holds") {
            self.holds[self.picked] = kind.min(WORDS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let at = self.picked;
        let buffers = self.buffers();
        let (from, to) = self.range();
        let slot = match self.values()[at] {
            None => format!(
                "Slot {at} is null: offsets[{at}] and offsets[{}] are both {from}, and bit {at} of the validity bitmap is 0.",
                at + 1
            ),
            Some("") => format!(
                "Slot {at} holds the empty string: offsets[{at}] and offsets[{}] are both {from}, and bit {at} of the validity bitmap is 1.",
                at + 1
            ),
            Some(text) => format!(
                "Slot {at} holds \"{text}\": offsets[{at}] = {from} and offsets[{}] = {to}, so it is the {} from {from} up to {to} of the data.",
                at + 1,
                counted(to - from, "byte", "bytes")
            ),
        };
        let (bits, offsets, data) = (
            buffers.validity.len(),
            4 * buffers.offsets.len(),
            buffers.data.len(),
        );
        format!(
            "{slot} The offsets are {} and the validity bitmap is {}; the three buffers hold {bits} + {offsets} + {data} = {} bytes.",
            listed(&buffers.offsets),
            hex(&buffers.validity),
            bits + offsets + data
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let buffers = self.buffers();
        all_wanted(goal, |key, want| match key {
            "offsets" => list_is(want, buffers.offsets.iter().map(|o| i64::from(*o))),
            "bitmap" => hex_is(want, &buffers.validity),
            "slot" => want.parse() == Ok(self.picked),
            "bytes" => want.parse() == Ok(buffers.data.len()),
            "nulls" => want.parse() == Ok(self.count(0)),
            "empties" => want.parse() == Ok(self.count(1)),
            _ => false,
        })
    }
}

// A list column: Arrow's buffers beside Parquet's levels.

/// What a row of the list figure can hold, as the control names them.
const LIST_NAMES: [&str; 5] = ["null", "[]", "[null]", "[7, 8]", "[4, 5, 6]"];
/// The rows of the list column.
const LISTS: usize = 4;

/// The row a kind of [`LIST_NAMES`] stands for.
fn list_of(kind: usize) -> Row {
    match kind {
        0 => None,
        1 => Some(Vec::new()),
        2 => Some(vec![None]),
        3 => Some(vec![Some(7), Some(8)]),
        _ => Some(vec![Some(4), Some(5), Some(6)]),
    }
}

/// A `list<int32>` column of four rows, as Arrow's buffers and as
/// Parquet's levels.
#[derive(Clone, Debug)]
pub struct Nested {
    /// Which of [`LIST_NAMES`] each row holds.
    rows: [usize; LISTS],
    picked: usize,
}

impl Nested {
    /// `rows`: a digit for each row (0 null, 1 empty, 2 a list of one
    /// null, 3 [7, 8], 4 [4, 5, 6]); `row`: the one that starts chosen.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rows: places(spec.text("rows", ""), LIST_NAMES.len(), [3, 0, 1, 4]),
            picked: place(spec, "row", LISTS),
        }
    }

    fn lists(&self) -> Vec<Row> {
        self.rows.iter().map(|kind| list_of(*kind)).collect()
    }

    fn arrow(&self) -> ListBuffers {
        list_buffers(&self.lists())
    }

    fn levels(&self) -> Vec<Level> {
        list_levels(&self.lists())
    }

    /// The values Parquet stores: the entries at the highest level.
    fn stored(&self) -> usize {
        self.levels().iter().filter(|l| l.value.is_some()).count()
    }
}

impl Figure for Nested {
    fn size(&self) -> (u32, u32) {
        (400, 308)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 2.0;
        const CELL: f64 = 99.0;
        /// Where the cells of a buffer start, after its name.
        const START: f64 = 150.0;
        const STEP: f64 = 20.5;
        let mut svg = Svg::new();
        let arrow = self.arrow();
        let levels = self.levels();
        let at = self.picked;
        svg.text(
            (LEFT, 11.0),
            "lf-small lf-muted",
            "the column as a program reads it: 4 rows of list<int32>",
        );
        for (i, kind) in self.rows.iter().enumerate() {
            let x = LEFT + CELL * i as f64;
            let class = if i == at {
                "lf-bit lf-chosen"
            } else {
                "lf-bit"
            };
            let shown = LIST_NAMES[*kind];
            svg.hit(&format!("row:{i}"), &format!("Row {i}: {shown}"), |s| {
                s.rect((x + 1.0, 16.0, CELL - 2.0, 30.0), 4.0, class);
                s.text((x + 12.0, 35.0), "lf-mid lf-tiny lf-muted", &i.to_string());
                s.text(
                    (x + CELL / 2.0 + 6.0, 36.0),
                    if *kind == 0 {
                        "lf-mid lf-small lf-muted"
                    } else {
                        "lf-mid lf-small lf-mono"
                    },
                    shown,
                );
            });
        }
        // Arrow.
        svg.text(
            (LEFT, 64.0),
            "lf-small lf-bold",
            "Arrow: validity, offsets and a child array",
        );
        svg.text((LEFT, 82.0), "lf-small", "list validity, 1 byte");
        svg.text(
            (START, 82.0),
            "lf-small lf-mono",
            &format!(
                "0x{0:02X} = {1:04b} {2:04b}, row 0 on the right",
                arrow.validity[0],
                arrow.validity[0] >> 4,
                arrow.validity[0] & 0xF
            ),
        );
        svg.text((LEFT, 104.0), "lf-small", "offsets, 5 × int32");
        for (k, offset) in arrow.offsets.iter().enumerate() {
            let x = START + 36.0 * k as f64;
            let lit = k == at || k == at + 1;
            svg.rect(
                (x + 1.0, 90.0, 34.0, 20.0),
                3.0,
                if lit { "lf-fill-accent" } else { "lf-box" },
            );
            svg.text(
                (x + 18.0, 104.0),
                "lf-mid lf-small lf-mono",
                &offset.to_string(),
            );
        }
        svg.text((LEFT, 128.0), "lf-small", "child validity");
        svg.text(
            (START, 128.0),
            "lf-small lf-mono",
            &if arrow.child.is_empty() {
                "no slots, no bytes".to_owned()
            } else {
                format!(
                    "{} for {}",
                    hex(&arrow.child_validity()),
                    counted(arrow.child.len(), "slot", "slots")
                )
            },
        );
        svg.text((LEFT, 150.0), "lf-small", "child values, – null");
        let (from, to) = (
            usize::try_from(arrow.offsets[at]).unwrap_or(0),
            usize::try_from(arrow.offsets[at + 1]).unwrap_or(0),
        );
        for (c, item) in arrow.child.iter().enumerate() {
            let x = START + STEP * c as f64;
            let class = match (item.is_some(), (from..to).contains(&c)) {
                (_, true) => "lf-fill-accent",
                (true, false) => "lf-box",
                (false, false) => "lf-soft",
            };
            svg.rect((x + 1.0, 136.0, STEP - 2.0, 20.0), 3.0, class);
            svg.text(
                (x + STEP / 2.0, 150.0),
                "lf-mid lf-small lf-mono",
                &item.map_or("–".to_owned(), |v| v.to_string()),
            );
            svg.text(
                (x + STEP / 2.0, 167.0),
                "lf-mid lf-tiny lf-muted",
                &c.to_string(),
            );
        }
        if arrow.child.is_empty() {
            svg.text((START, 150.0), "lf-small lf-muted", "none");
        }
        // Parquet.
        svg.text(
            (LEFT, 190.0),
            "lf-small lf-bold",
            "Parquet: an entry of levels for each value or gap",
        );
        let lines = [
            ("repetition level r", 196.0),
            ("definition level d", 218.0),
            ("value stored", 240.0),
        ];
        for (name, top) in lines {
            svg.text((LEFT, top + 14.0), "lf-small", name);
        }
        for (e, level) in levels.iter().enumerate() {
            let x = START + STEP * e as f64;
            let class = if level.row == at {
                "lf-fill-accent"
            } else {
                "lf-box"
            };
            let texts = [
                level.r.to_string(),
                level.d.to_string(),
                level.value.map_or(String::new(), |v| v.to_string()),
            ];
            for ((_, top), text) in lines.iter().zip(texts) {
                let empty = text.is_empty();
                svg.rect(
                    (x + 1.0, *top, STEP - 2.0, 20.0),
                    3.0,
                    if empty { "lf-soft" } else { class },
                );
                svg.text(
                    (x + STEP / 2.0, top + 14.0),
                    "lf-mid lf-small lf-mono",
                    &text,
                );
            }
        }
        svg.text(
            (200.0, 282.0),
            "lf-mid lf-small lf-bold",
            &format!(
                "Arrow: a child of {} · Parquet: {}, {}",
                counted(arrow.child.len(), "slot", "slots"),
                counted(levels.len(), "entry", "entries"),
                counted(self.stored(), "value", "values")
            ),
        );
        let mine: Vec<&Level> = levels.iter().filter(|l| l.row == at).collect();
        let d: Vec<u8> = mine.iter().map(|l| l.d).collect();
        svg.text(
            (200.0, 300.0),
            "lf-mid lf-small",
            &format!(
                "row {at}: validity bit {}, child[{from}..{to}] · Parquet d = {}",
                u8::from(is_valid(&arrow.validity, at)),
                listed(&d)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![pick(
            "holds",
            &format!("Row {} holds", self.picked),
            &LIST_NAMES,
            self.rows[self.picked],
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action
            .hit("row:")
            .and_then(|i| i.parse::<usize>().ok())
            .filter(|i| *i < LISTS)
        {
            self.picked = i;
        }
        if let Some(kind) = action.picked("holds") {
            self.rows[self.picked] = kind.min(LIST_NAMES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let at = self.picked;
        let arrow = self.arrow();
        let levels = self.levels();
        let (from, to) = (arrow.offsets[at], arrow.offsets[at + 1]);
        let mine: Vec<&Level> = levels.iter().filter(|l| l.row == at).collect();
        let d: Vec<u8> = mine.iter().map(|l| l.d).collect();
        let row = match self.rows[at] {
            0 => format!(
                "Row {at} is a null list: Arrow clears bit {at} of the list's validity and repeats the offset {from}, and Parquet writes one entry with d = 0 and no value."
            ),
            1 => format!(
                "Row {at} is an empty list: Arrow sets bit {at} of the list's validity and repeats the offset {from}, and Parquet writes one entry with d = 1 and no value."
            ),
            _ => format!(
                "Row {at} is {}: Arrow keeps it in slots {from} up to {to} of the child, and Parquet writes {} with d = {}.",
                LIST_NAMES[self.rows[at]],
                counted(mine.len(), "entry", "entries"),
                listed(&d)
            ),
        };
        format!(
            "{row} In all, the offsets are {}, the child has {}, and Parquet writes {} of which {} a value.",
            listed(&arrow.offsets),
            counted(arrow.child.len(), "slot", "slots"),
            counted(levels.len(), "entry", "entries"),
            match self.stored() {
                1 => "1 carries".to_owned(),
                n => format!("{n} carry"),
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let arrow = self.arrow();
        let levels = self.levels();
        all_wanted(goal, |key, want| match key {
            "d" => list_is(want, levels.iter().map(|l| i64::from(l.d))),
            "r" => list_is(want, levels.iter().map(|l| i64::from(l.r))),
            "offsets" => list_is(want, arrow.offsets.iter().map(|o| i64::from(*o))),
            "bitmap" => hex_is(want, &arrow.validity),
            "child" => want.parse() == Ok(arrow.child.len()),
            "entries" => want.parse() == Ok(levels.len()),
            "row" => want.parse() == Ok(self.picked),
            _ => false,
        })
    }
}

// What an operation on a column shares, and what it copies.

/// The columns of the figure: the name in goals, the column and its type.
const COLUMNS: [(&str, &str, &str); 4] = [
    ("fare", "fare_cents", "int32"),
    ("distance", "distance_km", "float64"),
    ("station", "station", "string, 300 distinct"),
    ("ticket", "ticket", "string, all distinct"),
];
/// The operations: the name in goals, and on the control.
const OPS: [(&str, &str); 6] = [
    ("slice", "slice"),
    ("filter", "filter"),
    ("numpy", "to NumPy / pandas"),
    ("parquet", "write Parquet"),
    ("ipc", "write IPC file"),
    ("mmap", "map IPC file"),
];
/// With nulls switched on, one slot in this many is null.
const NULL_ONE_IN: u64 = 10;
/// The length of every string of the figure, in bytes.
const STRING_BYTES: u64 = 16;
/// The distinct names of `station`.
const DISTINCT: u64 = 300;
/// The block CPython's allocator hands out for a `str` of 16 ASCII
/// characters: `sys.getsizeof` gives 41 + 16 = 57 bytes (CPython 3.14, on
/// the server), and blocks come in steps of 16.
const STR_BLOCK: u64 = (41 + STRING_BYTES).div_ceil(16) * 16;
/// A pointer, and so one slot of an array of Python objects.
const POINTER: u64 = 8;

/// The bytes of a column's buffers, before padding. A buffer the column
/// does not have is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffers {
    pub validity: u64,
    pub offsets: u64,
    pub data: u64,
}

impl Buffers {
    pub fn total(self) -> u64 {
        self.validity + self.offsets + self.data
    }

    /// The buffers the column has, by name.
    fn named(self) -> Vec<(&'static str, u64)> {
        [
            ("validity", self.validity),
            ("offsets", self.offsets),
            ("data", self.data),
        ]
        .into_iter()
        .filter(|(_, bytes)| *bytes > 0)
        .collect()
    }
}

/// How many of `rows` slots are null.
fn missing(rows: u64, nulls: bool) -> u64 {
    if nulls { rows / NULL_ONE_IN } else { 0 }
}

/// The buffers of column `column` of [`COLUMNS`] with `rows` slots.
pub fn column_buffers(column: usize, rows: u64, nulls: bool) -> Buffers {
    let validity = if nulls { rows.div_ceil(8) } else { 0 };
    match column {
        0 => Buffers {
            validity,
            offsets: 0,
            data: 4 * rows,
        },
        1 => Buffers {
            validity,
            offsets: 0,
            data: 8 * rows,
        },
        _ => Buffers {
            validity,
            offsets: 4 * (rows + 1),
            data: STRING_BYTES * (rows - missing(rows, nulls)),
        },
    }
}

/// One buffer of an operation's result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    name: String,
    bytes: u64,
    /// It is memory of the array itself, not new memory.
    shared: bool,
    /// What happened to it, in two or three words.
    tag: &'static str,
}

/// What an operation does to a column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The call, as it is typed.
    call: String,
    /// What it does, in a line.
    says: &'static str,
    parts: Vec<Part>,
    /// Bytes written anew: allocated, encoded or sent to a file.
    pub copied: u64,
    /// Bytes of the result that are the array's own buffers.
    pub shared: u64,
}

/// What operation `op` of [`OPS`] does to column `column` of [`COLUMNS`].
pub fn outcome(op: usize, column: usize, rows: u64, nulls: bool) -> Outcome {
    let buffers = column_buffers(column, rows, nulls);
    let numeric = column < 2;
    let part = |name: &str, bytes, shared, tag| Part {
        name: name.to_owned(),
        bytes,
        shared,
        tag,
    };
    let all = |shared, tag, pad: u64| -> Vec<Part> {
        buffers
            .named()
            .into_iter()
            .map(|(name, bytes)| part(name, padded(bytes, pad), shared, tag))
            .collect()
    };
    let (call, says, parts) = match OPS[op].0 {
        "slice" => (
            format!("col.slice({}, {})", rows / 4, rows / 4),
            "a new offset and length over the same buffers",
            all(true, "same memory", 1),
        ),
        "filter" => {
            let kept = column_buffers(column, rows / 2, nulls);
            (
                "col.filter(mask)".to_owned(),
                "the mask keeps every second row; they are written anew",
                kept.named()
                    .into_iter()
                    .map(|(name, bytes)| part(name, bytes, false, "new memory"))
                    .collect(),
            )
        }
        "numpy" if numeric && !nulls => (
            "col.to_numpy()".to_owned(),
            "the NumPy array is a read-only view of the data buffer",
            vec![part(
                "NumPy view of data",
                buffers.data,
                true,
                "same memory",
            )],
        ),
        "numpy" if numeric => (
            "col.to_numpy(zero_copy_only=False)".to_owned(),
            "NumPy has no validity bitmap: float64, with NaN for a null",
            vec![part("float64 array", 8 * rows, false, "new memory")],
        ),
        "numpy" => {
            let valid = rows - missing(rows, nulls);
            let objects = if column == 2 {
                DISTINCT.min(valid)
            } else {
                valid
            };
            (
                "col.to_pandas()".to_owned(),
                "an object column: pointers to Python str objects",
                vec![
                    part("8-byte pointers", POINTER * rows, false, "new memory"),
                    part("str objects", STR_BLOCK * objects, false, "new memory"),
                ],
            )
        }
        "parquet" => (
            "pq.write_table(table, \"trips.parquet\")".to_owned(),
            "every value is read and encoded again into pages",
            vec![part(
                "Parquet pages",
                buffers.total(),
                false,
                "encoded again",
            )],
        ),
        "ipc" => (
            "pa.ipc.new_file(sink, schema).write(batch)".to_owned(),
            "the buffers go into the file as they are, padded to 8 bytes",
            all(false, "written as it is", 8),
        ),
        _ => (
            "pa.ipc.open_file(pa.memory_map(path)).read_all()".to_owned(),
            "the file's pages in the page cache are the buffers",
            all(true, "page cache", 1),
        ),
    };
    let sum = |shared| -> u64 {
        parts
            .iter()
            .filter(|p| p.shared == shared)
            .map(|p| p.bytes)
            .sum()
    };
    Outcome {
        call,
        says,
        copied: sum(false),
        shared: sum(true),
        parts,
    }
}

/// A column of `trips` as an Arrow array, and an operation on it: which
/// buffers of the result are the array's, and how many bytes are new.
#[derive(Clone, Debug)]
pub struct Share {
    /// The rows are 10 to this power.
    power: u32,
    /// Which of [`COLUMNS`].
    column: usize,
    nulls: bool,
    /// Which of [`OPS`].
    op: usize,
}

/// The slider goes from 10 to this power to [`MOST`].
const LEAST: u32 = 3;
const MOST: u32 = 8;

impl Share {
    /// `op` and `column` by their names in [`OPS`] and [`COLUMNS`];
    /// `rows`: the power of ten; `nulls`: start with one slot in ten null.
    pub fn new(spec: &FigureSpec) -> Self {
        let named = |names: Vec<&str>, want: &str| names.iter().position(|n| *n == want);
        Self {
            power: u32::try_from(spec.whole("rows", 7))
                .unwrap_or(7)
                .clamp(LEAST, MOST),
            column: named(
                COLUMNS.iter().map(|c| c.0).collect(),
                spec.text("column", "fare"),
            )
            .unwrap_or(0),
            nulls: spec.flag("nulls"),
            op: named(OPS.iter().map(|o| o.0).collect(), spec.text("op", "slice")).unwrap_or(0),
        }
    }

    fn rows(&self) -> u64 {
        10_u64.pow(self.power)
    }

    fn buffers(&self) -> Buffers {
        column_buffers(self.column, self.rows(), self.nulls)
    }

    fn outcome(&self) -> Outcome {
        outcome(self.op, self.column, self.rows(), self.nulls)
    }

    /// The column in words: "fare_cents: int32, 10 000 000 rows, no nulls".
    fn described(&self) -> String {
        let (_, name, kind) = COLUMNS[self.column];
        format!(
            "{name}: {kind}, {} rows, {}",
            grouped(u128::from(self.rows())),
            if self.nulls {
                "one in ten null"
            } else {
                "no nulls"
            }
        )
    }
}

impl Figure for Share {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    fn draw(&self) -> String {
        /// The boxes of a row share the width, with a gap between them.
        fn spans(count: usize) -> Vec<(f64, f64)> {
            let count = count.max(1);
            let width = (396.0 - 6.0 * (count - 1) as f64) / count as f64;
            (0..count)
                .map(|i| (2.0 + (width + 6.0) * i as f64, width))
                .collect()
        }
        let mut svg = Svg::new();
        let outcome = self.outcome();
        let mapped = OPS[self.op].0 == "mmap";
        let (_, name, kind) = COLUMNS[self.column];
        svg.text(
            (2.0, 12.0),
            "lf-small lf-muted",
            &format!("the column {name}: {kind}"),
        );
        svg.text(
            (2.0, 29.0),
            "lf-small lf-bold",
            &format!(
                "{}: {} rows, {}",
                if mapped {
                    "as an IPC file, mapped"
                } else {
                    "as an Arrow array"
                },
                grouped(u128::from(self.rows())),
                if self.nulls {
                    "1 in 10 null"
                } else {
                    "no nulls"
                }
            ),
        );
        let source = self.buffers().named();
        for ((x, width), (name, bytes)) in spans(source.len()).into_iter().zip(&source) {
            svg.rect((x, 35.0, width, 40.0), 4.0, "lf-box");
            svg.text((x + width / 2.0, 52.0), "lf-mid lf-small lf-bold", name);
            svg.text((x + width / 2.0, 68.0), "lf-mid lf-small", &size(*bytes));
        }
        svg.text((200.0, 96.0), "lf-mid lf-small lf-mono", &outcome.call);
        svg.text((200.0, 112.0), "lf-mid lf-small lf-muted", outcome.says);
        svg.text((2.0, 134.0), "lf-small lf-bold", "the result:");
        for ((x, width), part) in spans(outcome.parts.len()).into_iter().zip(&outcome.parts) {
            svg.rect(
                (x, 140.0, width, 54.0),
                4.0,
                if part.shared {
                    "lf-fill-good"
                } else {
                    "lf-fill-warn"
                },
            );
            svg.text(
                (x + width / 2.0, 156.0),
                "lf-mid lf-small lf-bold",
                &part.name,
            );
            svg.text(
                (x + width / 2.0, 171.0),
                "lf-mid lf-small",
                &size(part.bytes),
            );
            svg.text((x + width / 2.0, 186.0), "lf-mid lf-small", part.tag);
        }
        let new = match OPS[self.op].0 {
            "parquet" => "encoded again",
            "ipc" => "written",
            _ => "copied",
        };
        svg.text(
            (200.0, 222.0),
            "lf-mid lf-big",
            &format!(
                "{new} {} · shared {}",
                size(outcome.copied),
                size(outcome.shared)
            ),
        );
        svg.text(
            (200.0, 242.0),
            "lf-mid lf-small",
            &format!(
                "the array itself is {} in {}",
                size(self.buffers().total()),
                counted(source.len(), "buffer", "buffers")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = COLUMNS.iter().map(|c| c.1).collect();
        let ops: Vec<&str> = OPS.iter().map(|o| o.1).collect();
        vec![
            pick("column", "Column", &names, self.column),
            slider(
                "rows",
                "Rows",
                (f64::from(LEAST), f64::from(MOST), 1.0),
                f64::from(self.power),
                grouped(u128::from(self.rows())),
            ),
            toggle("nulls", "One slot in ten is null", self.nulls),
            pick("op", "Operation", &ops, self.op),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(column) = action.picked("column") {
            self.column = column.min(COLUMNS.len() - 1);
        }
        if let Some(op) = action.picked("op") {
            self.op = op.min(OPS.len() - 1);
        }
        if let Some(power) = action.set("rows")
            && power.is_finite()
        {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let power = power.round().clamp(f64::from(LEAST), f64::from(MOST)) as u32;
            self.power = power;
        }
        if action.pressed() == Some("nulls") {
            self.nulls = !self.nulls;
        }
    }

    fn readout(&self) -> String {
        let outcome = self.outcome();
        let rows = self.rows();
        let whole = size(self.buffers().total());
        let (copied, shared) = (size(outcome.copied), size(outcome.shared));
        let count = |n: u64| grouped(u128::from(n));
        let numeric = self.column < 2;
        let what = match OPS[self.op].0 {
            "slice" => format!(
                "A slice of rows {} up to {} is a new offset and length over the same buffers: {copied} copied, and all {shared} of the array stay shared and stay alive.",
                count(rows / 4),
                count(rows / 2)
            ),
            "filter" => format!(
                "A filter that keeps every second row writes a new array of {} rows: {copied} copied and nothing shared.",
                count(rows / 2)
            ),
            "numpy" if numeric && !self.nulls => format!(
                "to_numpy() returns a read-only view of the data buffer: {copied} copied and {shared} shared."
            ),
            "numpy" if numeric => format!(
                "NumPy has no validity bitmap, so the values go into a new float64 array with NaN for each null: {copied} copied and nothing shared. to_numpy() raises here unless it is given zero_copy_only=False."
            ),
            "numpy" => {
                let objects = outcome.parts[1].bytes / STR_BLOCK;
                format!(
                    "NumPy has no string layout to share, so pandas before 3.0 gets an object column: {} pointers of {POINTER} bytes and {} Python str {} of about {STR_BLOCK} bytes, {copied} copied and nothing shared.",
                    count(rows),
                    count(objects),
                    if objects == 1 { "object" } else { "objects" }
                )
            }
            "parquet" => format!(
                "Writing Parquet shares nothing: all {copied} are read and encoded again into pages, and the size of the file depends on the values, the encodings and the codec."
            ),
            "ipc" => format!(
                "An IPC file holds the buffers as they are, each padded to 8 bytes: {copied} written once, with nothing encoded."
            ),
            _ => format!(
                "A mapped IPC file is not read into new memory: its pages in the page cache are the buffers, {copied} copied and {shared} shared, loaded as they are touched."
            ),
        };
        format!("{}. {what} The array itself is {whole}.", self.described())
    }

    fn reached(&self, goal: &str) -> bool {
        let outcome = self.outcome();
        all_wanted(goal, |key, want| match key {
            "op" => want == OPS[self.op].0,
            "column" => want == COLUMNS[self.column].0,
            "kind" => want == if self.column < 2 { "numeric" } else { "string" },
            "nulls" => (want == "1") == self.nulls,
            "rows" => want.parse() == Ok(self.power),
            "copied" => want.parse() == Ok(outcome.copied),
            "shared" => want.parse() == Ok(outcome.shared),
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
        let id = format!("formats.arrow.{key}");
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

    const MILLION: u64 = 1_000_000;

    #[test]
    fn the_bitmaps_of_the_specification() {
        // "Validity bitmaps": [0, 1, null, 2, null, 3] is 00101011.
        let six = [true, true, false, true, false, true];
        assert_eq!(validity(&six), [0b0010_1011]);
        // "Fixed-size Primitive Layout": [1, null, 2, 4, 8] is 00011101,
        // and [1, 2, 3, 4, 8] is 00011111.
        assert_eq!(validity(&[true, false, true, true, true]), [0b0001_1101]);
        assert_eq!(validity(&[true; 5]), [0b0001_1111]);
        for (j, valid) in six.iter().enumerate() {
            assert_eq!(is_valid(&validity(&six), j), *valid);
        }
        // Nine slots need two bytes, and slot 8 is bit 0 of byte 1.
        let mut nine = [false; 9];
        nine[8] = true;
        assert_eq!(validity(&nine), [0, 1]);
        assert!(validity(&[]).is_empty());
        // Padding as the specification recommends: to 8 or to 64 bytes.
        assert_eq!(
            (padded(2, 64), padded(48, 64), padded(65, 64)),
            (64, 64, 128)
        );
        assert_eq!((padded(1, 8), padded(16, 8), padded(0, 8)), (8, 16, 0));
    }

    #[test]
    fn the_string_array_of_the_specification() {
        // "Variable-size Binary Layout": ['joe', null, null, 'mark'].
        let joe = string_buffers(&[Some("joe"), None, None, Some("mark")]);
        assert_eq!(joe.validity, [0b0000_1001]);
        assert_eq!(joe.offsets, [0, 3, 3, 3, 7]);
        assert_eq!(joe.data, b"joemark");
        // The array of the lesson's program, which was run on the server.
        let stations = string_buffers(&[
            Some("Utrecht Centraal"),
            None,
            Some(""),
            Some("Köln Hbf"),
            Some("Ede-Wageningen"),
        ]);
        assert_eq!(stations.validity, [0b0001_1101]);
        assert_eq!(stations.offsets, [0, 16, 16, 16, 25, 39]);
        assert_eq!(
            stations.data[16..25],
            [0x4b, 0xc3, 0xb6, 0x6c, 0x6e, 0x20, 0x48, 0x62, 0x66]
        );
        // The offsets of the question about value 3.
        let asked = string_buffers(&[
            Some("Utrecht Centraal"),
            Some("Amsterdam Zuid"),
            Some(""),
            Some("Eindhoven Centraal"),
            Some("Utrecht Centraal"),
        ]);
        assert_eq!(asked.offsets, [0, 16, 30, 30, 48, 64]);
        assert_eq!(&asked.data[30..48], b"Eindhoven Centraal");
    }

    #[test]
    fn the_list_array_of_the_specification() {
        // "Variable-size List Layout": List<Int8> of
        // [[12, -7, 25], null, [0, -127, 127, 50], []].
        let rows = [
            Some(vec![Some(12), Some(-7), Some(25)]),
            None,
            Some(vec![Some(0), Some(-127), Some(127), Some(50)]),
            Some(vec![]),
        ];
        let lists = list_buffers(&rows);
        assert_eq!(lists.validity, [0b0000_1101]);
        assert_eq!(lists.offsets, [0, 3, 3, 7, 7]);
        assert_eq!(lists.child.len(), 7);
        assert_eq!(lists.child[3..], [Some(0), Some(-127), Some(127), Some(50)]);
        assert_eq!(lists.child_validity(), [0b0111_1111]);
        // The same rows in Parquet: seven values at d = 3, a null list at
        // d = 0 and an empty one at d = 1; r is 0 where a row starts.
        let levels = list_levels(&rows);
        let d: Vec<u8> = levels.iter().map(|l| l.d).collect();
        let r: Vec<u8> = levels.iter().map(|l| l.r).collect();
        assert_eq!(d, [3, 3, 3, 0, 3, 3, 3, 3, 1]);
        assert_eq!(r, [0, 1, 1, 0, 0, 1, 1, 1, 0]);
        assert_eq!(levels.iter().filter(|l| l.value.is_some()).count(), 7);
        // A list holding a null: d = 2, a slot of the child, no value.
        let one = [Some(vec![None])];
        assert_eq!(list_levels(&one)[0].d, 2);
        assert_eq!(list_buffers(&one).child, [None]);
        assert_eq!(list_buffers(&one).child_validity(), [0]);
    }

    #[test]
    fn the_array_figure_keeps_a_slot_for_a_null() {
        let mut f = Slots::new(&fig("arw-array"));
        assert_eq!(f.size().0, 400);
        assert!(f.reached("bitmap=FF0F&nulls=0&slot=0&value=250"));
        assert!(told(&f).contains("0xFF 0x0F with no nulls"));
        assert!(picture(&f).contains("the bitmap may be left out: 48 bytes"));
        // Slot 10: byte 1, bit 2, and bytes 40 to 43 of the data.
        f.act(&hit("slot:10"));
        assert!(f.reached("slot=10&value=1530&nulls=0"));
        assert!(picture(&f).contains("slot 10: bit 2 of byte 1 · data bytes 40 to 43"));
        // 1530 is 0x05FA, least significant byte first.
        assert!(picture(&f).contains("FA 05 00 00 = 1530, little-endian"));
        f.act(&press("null"));
        assert!(f.reached("bitmap=FF0B&nulls=1"));
        assert!(told(&f).contains("Slot 10 is null: bit 2 of byte 1 is 0"));
        assert!(told(&f).contains("data bytes 40 to 43 still hold FA 05 00 00"));
        assert!(told(&f).contains("0xFF 0x0B with 1 null in 12 slots"));
        assert!(told(&f).contains("2 + 48 = 50 bytes"));
        assert!(picture(&f).contains("2 + 48 = 50 bytes · padded to 64 each: 64 + 64 = 128"));
        // A null slot's bytes can still be changed; it stays null.
        f.act(&set("value", 300.0));
        assert!(f.reached("value=300&nulls=1"));
        assert!(told(&f).contains("still hold 2C 01 00 00"));
        assert_eq!(f.data().len(), 48);
        assert_eq!(f.data()[40..44], [0x2C, 0x01, 0x00, 0x00]);
        // Pressing a bit flips its slot and chooses it.
        f.act(&hit("bit:10"));
        f.act(&hit("bit:0"));
        assert!(f.reached("bitmap=FE0F&slot=0&nulls=1"));
        // Hits outside the array change nothing.
        f.act(&hit("bit:12"));
        f.act(&hit("slot:99"));
        assert!(f.reached("bitmap=FE0F&slot=0"));
        // Twelve slots and twelve bits can be pressed; four bits are padding.
        let drawn = picture(&f);
        assert_eq!(drawn.matches("data-hit=\"slot:").count(), 12);
        assert_eq!(drawn.matches("data-hit=\"bit:").count(), 12);
        assert!(drawn.contains("padding, no slot"));
        assert!(drawn.contains("byte 0 = 0xFE") && drawn.contains("byte 1 = 0x0F"));
        // Parameters.
        let f = Slots::new(&fig("arw-array").set("nulls", "5,7,8,10,40").set("slot", 3));
        assert!(f.reached("bitmap=0x5F 0x0A&nulls=4&slot=3"));
    }

    #[test]
    fn the_bitmap_goal_is_four_presses() {
        let lesson = arrow();
        let (mut f, goal) = goal(&lesson, "bitmap");
        assert!(!f.reached(&goal));
        for slot in [5, 7, 8] {
            f.act(&hit(&format!("bit:{slot}")));
            assert!(!f.reached(&goal));
        }
        // The last one by choosing the slot and using the button.
        f.act(&hit("slot:10"));
        f.act(&press("null"));
        assert!(f.reached(&goal));
        assert!(told(f.as_ref()).contains("0x5F 0x0A with 4 nulls"));
        // The choice before it: slot 10 is byte 1, bit 2.
        assert_eq!((10 / 8, 10 % 8), (1, 2));
        let Answer::Choice { options, correct } = &question(&lesson, "slot10").answer else {
            panic!("slot10 is a choice");
        };
        assert_eq!(options[*correct], "Byte 1, bit 2");
    }

    #[test]
    fn the_string_figure_moves_the_offsets() {
        let mut f = Strings::new(&fig("arw-string"));
        // Ede, Zwolle, null, Den Haag, Köln.
        assert!(f.reached("offsets=0,3,9,9,17,22&bitmap=1B&bytes=22&nulls=1&empties=0"));
        assert!(told(&f).contains("Slot 0 holds \"Ede\": offsets[0] = 0 and offsets[1] = 3"));
        assert!(told(&f).contains("1 + 24 + 22 = 47 bytes"));
        f.act(&hit("slot:3"));
        assert!(picture(&f).contains("slot 3 = data[9..17] = &quot;Den Haag&quot;"));
        assert!(told(&f).contains("the 8 bytes from 9 up to 17"));
        // Eight bytes of the data and two offsets are lit.
        assert_eq!(picture(&f).matches("lf-fill-accent").count(), 8 + 2);
        // The space of "Den Haag" is drawn as "sp", not as nothing.
        assert!(picture(&f).contains(">sp<"));
        // A longer value in slot 0 moves every offset after it.
        f.act(&hit("slot:0"));
        f.act(&choose("holds", 4));
        assert!(f.reached("offsets=0,6,12,12,20,25&bytes=25"));
        // Köln is five bytes: its ö is drawn as two bytes in hex.
        f.act(&choose("holds", 3));
        assert!(f.reached("offsets=0,5,11,11,19,24"));
        let drawn = picture(&f);
        assert!(drawn.contains(">C3<") && drawn.contains(">B6<"));
        assert!(drawn.contains("slot 0 = data[0..5] = &quot;Köln&quot;"));
        // A null and an empty string have the same offsets.
        f.act(&hit("slot:2"));
        assert!(picture(&f).contains("slot 2 is null: data[11..11], validity bit 0"));
        f.act(&choose("holds", 1));
        assert!(f.reached("offsets=0,5,11,11,19,24&bitmap=1F&nulls=0&empties=1"));
        assert!(picture(&f).contains("slot 2 is &quot;&quot;: data[11..11], validity bit 1"));
        assert!(told(&f).contains("Slot 2 holds the empty string"));
        // No bytes at all.
        for slot in 0..NAMES {
            f.act(&hit(&format!("slot:{slot}")));
            f.act(&choose("holds", 0));
        }
        assert!(f.reached("offsets=0,0,0,0,0,0&bitmap=00&bytes=0&nulls=5"));
        assert!(picture(&f).contains("no bytes"));
        assert!(told(&f).contains("1 + 24 + 0 = 25 bytes"));
        // The longest array still fits two rows of twenty bytes.
        let f = Strings::new(&fig("arw-string").set("values", "55555"));
        assert!(f.reached("bytes=40"));
        assert_eq!(picture(&f).matches(">sp<").count(), 5);
    }

    #[test]
    fn the_empty_and_null_goal_is_reached() {
        let lesson = arrow();
        let (mut f, goal) = goal(&lesson, "emptynull");
        assert!(!f.reached(&goal));
        // Ede, "", null, Zwolle, Köln.
        for (slot, kind) in [(1, 1), (2, 0), (3, 4)] {
            f.act(&hit(&format!("slot:{slot}")));
            f.act(&choose("holds", kind));
            assert!(!f.reached(&goal));
        }
        f.act(&hit("slot:4"));
        f.act(&choose("holds", 3));
        assert!(f.reached(&goal));
        // Null and empty the other way round give the same offsets and
        // another bitmap.
        f.act(&hit("slot:1"));
        f.act(&choose("holds", 0));
        f.act(&hit("slot:2"));
        f.act(&choose("holds", 1));
        assert!(f.reached("offsets=0,3,3,3,9,14&bitmap=1D"));
        assert!(!f.reached(&goal));
    }

    #[test]
    fn the_nested_figure_shows_both_formats() {
        let mut f = Nested::new(&fig("arw-nested"));
        // [7, 8], null, [], [4, 5, 6].
        assert!(f.reached("offsets=0,2,2,2,5&bitmap=0D&child=5&entries=7"));
        assert!(f.reached("d=3,3,0,1,3,3,3&r=0,1,0,0,0,1,1"));
        let drawn = picture(&f);
        assert!(drawn.contains("0x0D = 0000 1101"));
        assert!(drawn.contains("0x1F for 5 slots"));
        assert!(drawn.contains("Arrow: a child of 5 slots · Parquet: 7 entries, 5 values"));
        assert!(drawn.contains("row 0: validity bit 1, child[0..2] · Parquet d = 3, 3"));
        assert!(told(&f).contains("Row 0 is [7, 8]: Arrow keeps it in slots 0 up to 2"));
        assert!(told(&f).contains("Parquet writes 7 entries of which 5 carry a value"));
        // Row 0 lights two offsets, two child slots and two entries of
        // three cells each.
        assert_eq!(drawn.matches("lf-fill-accent").count(), 2 + 2 + 6);
        f.act(&hit("row:1"));
        assert!(told(&f).contains("Row 1 is a null list: Arrow clears bit 1"));
        f.act(&hit("row:2"));
        assert!(told(&f).contains("Row 2 is an empty list: Arrow sets bit 2"));
        // A list of one null: a child slot with a cleared bit, and d = 2.
        f.act(&choose("holds", 2));
        assert!(f.reached("offsets=0,2,2,3,6&child=6&entries=7&d=3,3,0,2,3,3,3"));
        assert!(picture(&f).contains("0x3B for 6 slots"));
        assert!(told(&f).contains("Parquet writes 1 entry with d = 2"));
        // Every row at its longest still fits the drawing: 12 slots.
        let f = Nested::new(&fig("arw-nested").set("rows", "4444").set("row", 3));
        assert!(f.reached("child=12&entries=12&row=3&offsets=0,3,6,9,12"));
        assert!(picture(&f).contains("0xFF 0x0F for 12 slots"));
        // Nothing but nulls.
        let f = Nested::new(&fig("arw-nested").set("rows", "0000"));
        assert!(f.reached("child=0&entries=4&bitmap=00&d=0,0,0,0"));
        assert!(picture(&f).contains("no slots, no bytes"));
        assert!(told(&f).contains("of which 0 carry a value"));
    }

    #[test]
    fn the_levels_goal_is_reached() {
        let lesson = arrow();
        let (mut f, goal) = goal(&lesson, "levels");
        assert!(!f.reached(&goal));
        // [7, 8], null, [], [null]: row 1 is null already.
        for (row, kind) in [(0, 3), (2, 1), (3, 2)] {
            f.act(&hit(&format!("row:{row}")));
            f.act(&choose("holds", kind));
        }
        assert!(f.reached(&goal));
        // What the explanation says Arrow stores for them.
        assert!(f.reached("bitmap=0D&offsets=0,2,2,2,3&child=3&entries=5"));
        assert!(picture(f.as_ref()).contains("0x03 for 3 slots"));
        assert!(told(f.as_ref()).contains("of which 2 carry a value"));
    }

    #[test]
    fn a_column_is_as_large_as_its_buffers() {
        // 10 million int32 with nulls: 4 bytes and 1 bit a slot.
        let fare = column_buffers(0, 10 * MILLION, true);
        assert_eq!((fare.validity, fare.data), (1_250_000, 40_000_000));
        assert_eq!(fare.total(), 41_250_000);
        assert_eq!(column_buffers(0, 10 * MILLION, false).total(), 40_000_000);
        assert_eq!(column_buffers(1, 10 * MILLION, false).total(), 80_000_000);
        // Strings of 16 bytes: n + 1 offsets, and bytes for the valid ones.
        let station = column_buffers(2, 10 * MILLION, true);
        assert_eq!(station.offsets, 40_000_004);
        assert_eq!(station.data, 16 * 9 * MILLION);
        assert_eq!(column_buffers(3, 1000, false).named().len(), 2);
        assert_eq!(fare.named().len(), 2);
        // The str object of the model: 57 bytes in a block of 64.
        assert_eq!(STR_BLOCK, 64);
        assert_eq!(size(41_250_000), "41.25 MB");
        assert_eq!(size(40_000_004), "40 MB");
        assert_eq!(size(125), "125 B");
        assert_eq!(size(4_004), "4.004 kB");
        assert_eq!(size(1_600_000_000), "1.6 GB");
    }

    #[test]
    fn an_operation_shares_or_copies() {
        let ten = 10 * MILLION;
        let op = |name: &str| OPS.iter().position(|o| o.0 == name).expect("an operation");
        // A slice shares every buffer.
        let slice = outcome(op("slice"), 0, ten, true);
        assert_eq!((slice.copied, slice.shared), (0, 41_250_000));
        assert_eq!(slice.call, "col.slice(2500000, 2500000)");
        // A filter writes the rows it keeps: half of them.
        let filter = outcome(op("filter"), 0, ten, true);
        assert_eq!((filter.copied, filter.shared), (20_625_000, 0));
        // To NumPy: a view without nulls, float64 with them.
        let view = outcome(op("numpy"), 0, ten, false);
        assert_eq!((view.copied, view.shared), (0, 40_000_000));
        assert_eq!(view.call, "col.to_numpy()");
        let nan = outcome(op("numpy"), 0, ten, true);
        assert_eq!((nan.copied, nan.shared), (80_000_000, 0));
        assert_eq!(outcome(op("numpy"), 1, ten, true).copied, 80_000_000);
        assert_eq!(outcome(op("numpy"), 1, ten, false).shared, 80_000_000);
        // Strings: a pointer a row, and an object for each distinct value.
        let station = outcome(op("numpy"), 2, ten, true);
        assert_eq!(station.copied, 8 * ten + 300 * 64);
        let ticket = outcome(op("numpy"), 3, ten, true);
        assert_eq!(ticket.copied, 8 * ten + 9 * MILLION * 64);
        assert_eq!(outcome(op("numpy"), 3, ten, false).shared, 0);
        // Fewer rows than distinct names: an object for each row.
        assert_eq!(outcome(op("numpy"), 2, 100, false).copied, 800 + 100 * 64);
        // Parquet encodes everything again; IPC writes padded buffers.
        let parquet = outcome(op("parquet"), 2, ten, false);
        assert_eq!((parquet.copied, parquet.shared), (200_000_004, 0));
        let ipc = outcome(op("ipc"), 2, ten, false);
        assert_eq!(ipc.copied, 40_000_008 + 160_000_000);
        // A mapped file shares everything.
        let mapped = outcome(op("mmap"), 2, ten, true);
        assert_eq!((mapped.copied, mapped.shared), (0, station_total(ten)));
    }

    /// The buffers of `station` with nulls, by hand.
    fn station_total(rows: u64) -> u64 {
        rows.div_ceil(8) + 4 * (rows + 1) + 16 * (rows - rows / 10)
    }

    #[test]
    fn the_share_figure_counts_and_draws() {
        let mut f = Share::new(&fig("arw-share"));
        assert!(f.reached("op=slice&column=fare&kind=numeric&nulls=0&rows=7"));
        assert!(f.reached("copied=0&shared=40000000"));
        assert!(told(&f).starts_with("fare_cents: int32, 10 000 000 rows, no nulls."));
        assert!(told(&f).contains("A slice of rows 2 500 000 up to 5 000 000"));
        let drawn = picture(&f);
        assert!(drawn.contains("copied 0 B · shared 40 MB"));
        assert!(drawn.contains("the array itself is 40 MB in 1 buffer"));
        assert!(drawn.contains("lf-fill-good") && !drawn.contains("lf-fill-warn"));
        // Nulls add a bitmap; a filter copies half of both.
        f.act(&press("nulls"));
        f.act(&choose("op", 1));
        assert!(f.reached("op=filter&nulls=1&copied=20625000&shared=0"));
        assert!(picture(&f).contains("copied 20.625 MB · shared 0 B"));
        assert!(picture(&f).contains("the array itself is 41.25 MB in 2 buffers"));
        assert!(told(&f).contains("a new array of 5 000 000 rows"));
        // To NumPy with nulls: float64.
        f.act(&choose("op", 2));
        assert!(f.reached("op=numpy&copied=80000000"));
        assert!(picture(&f).contains("col.to_numpy(zero_copy_only=False)"));
        assert!(told(&f).contains("new float64 array with NaN for each null: 80 MB copied"));
        // Strings.
        f.act(&choose("column", 2));
        assert!(f.reached("column=station&kind=string&copied=80019200"));
        assert!(told(&f).contains("10 000 000 pointers of 8 bytes and 300 Python str objects"));
        f.act(&choose("column", 3));
        assert!(told(&f).contains("9 000 000 Python str objects of about 64 bytes"));
        assert!(picture(&f).contains("copied 656 MB · shared 0 B"));
        // Fewer rows.
        f.act(&set("rows", 3.0));
        assert!(f.reached("rows=3&copied=65600"));
        assert!(told(&f).starts_with("ticket: string, all distinct, 1 000 rows"));
        // The files.
        f.act(&choose("op", 3));
        assert!(picture(&f).contains("encoded again 18.529 kB"));
        f.act(&choose("op", 4));
        assert!(picture(&f).contains("written 18.536 kB · shared 0 B"));
        f.act(&choose("op", 5));
        assert!(f.reached("op=mmap&copied=0"));
        assert!(picture(&f).contains("as an IPC file, mapped: 1 000 rows, 1 in 10 null"));
        assert!(picture(&f).contains("the column ticket: string, all distinct"));
        assert!(told(&f).contains("its pages in the page cache are the buffers"));
        // Parameters by name; a name it does not know is the first.
        let f = Share::new(
            &fig("arw-share")
                .set("op", "numpy")
                .set("column", "distance")
                .set("rows", 99)
                .set("nulls", 1),
        );
        assert!(f.reached("op=numpy&column=distance&rows=8&nulls=1&copied=800000000"));
        let f = Share::new(&fig("arw-share").set("op", "?").set("column", "?"));
        assert!(f.reached("op=slice&column=fare"));
    }

    #[test]
    fn the_free_conversion_is_found_in_two_moves() {
        let lesson = arrow();
        let (mut f, goal) = goal(&lesson, "free");
        assert!(!f.reached(&goal));
        assert!(told(f.as_ref()).contains("300 Python str objects"));
        // A numeric column with nulls is still copied.
        f.act(&choose("column", 0));
        assert!(!f.reached(&goal));
        assert!(f.reached("copied=80000000"));
        f.act(&press("nulls"));
        assert!(f.reached(&goal));
        assert!(told(f.as_ref()).contains("0 B copied and 40 MB shared"));
        // The other numeric column does as well; a slice is free too, but
        // it is not the conversion the goal names.
        f.act(&choose("column", 1));
        assert!(f.reached(&goal));
        f.act(&choose("op", 0));
        assert!(f.reached("copied=0") && !f.reached(&goal));
    }

    #[test]
    fn the_numbers_of_the_lesson_are_computed() {
        let lesson = arrow();
        let ten = 10 * MILLION;
        // The two buffers of a nullable int32 column.
        assert_eq!(
            asked(&lesson, "bytes_null"),
            column_buffers(0, ten, true).total() as f64
        );
        // Offsets and data of 10 million names of 14 bytes.
        let strings = 4 * (ten + 1) + 14 * ten;
        assert_eq!(strings, 180_000_004);
        assert!((asked(&lesson, "strbytes") - strings as f64 / 1e6).abs() < 0.01);
        // The most 16-byte values under a signed 32-bit last offset.
        let most = u64::try_from(i32::MAX).expect("positive") / 16;
        assert_eq!(most, 134_217_727);
        assert!((asked(&lesson, "maxstr") - most as f64 / 1e6).abs() < 0.3);
        // The float64 array that nulls force.
        let op = OPS.iter().position(|o| o.0 == "numpy").expect("numpy");
        assert_eq!(
            asked(&lesson, "copied"),
            outcome(op, 0, ten, true).copied as f64 / 1e6
        );
        // The slice of value 3.
        let Answer::Word { accepted } = &question(&lesson, "slice").answer else {
            panic!("slice is a word");
        };
        assert_eq!(accepted[0], "30..48");
        // One bit a value on top of an int32 is 3%.
        assert_eq!(100.0 / 32.0, 3.125);
        // The str object the text quotes: 41 + 14 bytes.
        assert_eq!(41 + "Amsterdam Zuid".len(), 55);
    }

    #[test]
    fn the_lesson_has_the_shape_the_readme_asks_for() {
        let lesson = arrow();
        assert_eq!(lesson.id, "formats.arrow");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        // Four figures, each with the lesson's prefix, each followed by a
        // question; never more than two texts in a row.
        let mut figures = std::collections::BTreeSet::new();
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { .. } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                }
                Step::Figure { figure, .. } => {
                    texts = 0;
                    assert!(figure.id.starts_with("arw-"));
                    figures.insert(figure.id.clone());
                    assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
                }
                _ => texts = 0,
            }
        }
        assert_eq!(figures.len(), 4);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: files on object storage"));
        // No em dash anywhere in it.
        let all = format!("{lesson:?}");
        assert!(!all.contains('\u{2014}'));
    }

    /// The numbers written as `name="…"` in a drawing.
    fn numbers(drawing: &str, name: &str) -> Vec<f64> {
        drawing
            .split(&format!(" {name}=\""))
            .skip(1)
            .filter_map(|rest| rest.split('"').next()?.parse().ok())
            .collect()
    }

    #[test]
    fn every_state_draws_inside_its_frame() {
        let mut specs = vec![
            fig("arw-array"),
            fig("arw-array")
                .set("nulls", "0,1,2,3,4,5,6,7,8,9,10,11")
                .set("slot", 11),
            fig("arw-string").set("values", "55555").set("slot", 4),
            fig("arw-string").set("values", "00000"),
            fig("arw-nested").set("rows", "4444").set("row", 3),
            fig("arw-nested").set("rows", "0000"),
        ];
        for op in OPS {
            for column in COLUMNS {
                for nulls in [0, 1] {
                    specs.push(
                        fig("arw-share")
                            .set("op", op.0)
                            .set("column", column.0)
                            .set("nulls", nulls)
                            .set("rows", 8),
                    );
                }
            }
        }
        for spec in specs {
            let f = figure(&spec).expect("a figure");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{spec:?}");
            let (width, height) = (f64::from(width), f64::from(height));
            let drawing = f.draw();
            // A box is drawn as x, y, width, height, in that order.
            let (xs, ys) = (numbers(&drawing, "x"), numbers(&drawing, "y"));
            let (widths, heights) = (numbers(&drawing, "width"), numbers(&drawing, "height"));
            assert_eq!(xs.len(), ys.len());
            assert!(xs.iter().all(|x| (0.0..=width).contains(x)), "{spec:?}");
            assert!(ys.iter().all(|y| (0.0..=height).contains(y)), "{spec:?}");
            let boxes = drawing.split("<rect ").skip(1);
            for (rect, (w, h)) in boxes.zip(widths.iter().zip(&heights)) {
                let x = numbers(&format!(" {rect}"), "x")[0];
                let y = numbers(&format!(" {rect}"), "y")[0];
                assert!(x + w <= width && y + h <= height, "{spec:?}: {rect}");
            }
            assert!(!f.readout().is_empty() && f.readout().ends_with('.'));
        }
    }

    #[test]
    fn hex_and_lists_in_goals_are_read() {
        assert!(hex_is("5F0A", &[0x5F, 0x0A]));
        assert!(hex_is("0x5f 0x0a", &[0x5F, 0x0A]));
        assert!(!hex_is("5F", &[0x5F, 0x0A]));
        assert!(list_is("0, 3,3", [0, 3, 3]));
        assert!(!list_is("0,3", [0, 3, 3]));
        assert!(!list_is("0,x", [0, 3]));
        assert_eq!(hex(&[0x5F, 0x0A]), "0x5F 0x0A");
        assert_eq!(dump(&1530_i32.to_le_bytes()), "FA 05 00 00");
        assert_eq!(listed(&[0, 3, 7]), "0, 3, 7");
        assert_eq!(places("93", 5, [1, 1, 1]), [1, 3, 1]);
    }
}
