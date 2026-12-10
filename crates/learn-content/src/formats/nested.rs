//! Lesson 5: nested data: repetition and definition levels.
//!
//! Its figures run on one small model of the Dremel encoding: a schema of
//! required, optional and repeated fields, a shredder that takes a record
//! apart into leaf columns of (repetition level, definition level, value),
//! an assembler that puts the records back, and the run-length and
//! bit-packing hybrid that a Parquet page stores the levels in. The tests
//! check the shredder against the worked example of the Dremel paper.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![nested()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "lvl-flat" => Box::new(Flat::new(spec)),
        "lvl-shred" => Box::new(Shred::new(spec)),
        "lvl-assemble" => Box::new(Assemble::new(spec)),
        "lvl-list" => Box::new(Lists::new(spec)),
        _ => return None,
    })
}

fn nested() -> Lesson {
    Lesson::new(
        "formats",
        "nested",
        "Nested data: repetition and definition levels",
        22,
    )
    .summary("Take a record with optional fields and lists apart into leaf columns with their repetition and definition levels, put it back together, and say what a nested path costs to store and to read.")
    .text(
        "A column file stores **leaves**: runs of values of one simple type. Your tables are not that flat. A column may be null in some rows, a `card` may be a struct with fields of its own, a trip may carry a list of legs. Parquet still stores nothing but leaf columns. What lets a reader put the records back is two small numbers kept beside the values: a **definition level** and a **repetition level**. The Parquet lesson showed where they sit in a data page: repetition levels, definition levels, then values. This lesson is about what they say.

Start with the case you meet every day, a flat column that may be null. In `trips` that is `note`:

```
optional binary note (STRING);
```

For an optional column a page keeps two streams:

- one **definition level** for every row: 1 when the row has a value, 0 when it is null;
- the **values**, only for the rows that have one. A null takes no place among them.

The levels are small numbers with long runs, so they go through the hybrid of run-length encoding and bit-packing from the encodings lesson, here 1 bit wide. In a version 1 data page a 4-byte length is written before them.",
    )
    .figure(
        fig("lvl-flat"),
        "Sixteen rows of `note`. Press a row to make it null or to give its note back. The writer follows parquet-java's rule: it takes the levels eight at a time, writes a level that repeats eight or more times from the start of a group as a run, and bit-packs anything else as a group of eight. Find a pattern whose levels cost 4 bytes.",
    )
    .goal(
        "twobytes",
        "These sixteen rows hold three notes, and their definition levels take 3 bytes. Change the rows so that the levels take 2 bytes.",
        fig("lvl-flat"),
        "level_bytes=2",
        "Two bytes are one run: a header and the level. So all sixteen levels must be equal. Make the three notes null and the levels are `20 00`: the header 0x20 is 16 << 1, whose low bit 0 says \"a run\", and then the level 0. Nothing at all is left among the values. Filling the thirteen nulls works as well: `20 01`, with sixteen values.

The mix you started from costs 3 bytes: the header `05`, which is (2 groups << 1) | 1, and two bytes of sixteen bits, row 0 in the lowest bit of the first. Sixteen rows cost the most, 4 bytes, when the writer finds a run of eight beside something else: eight nulls and then eight notes are two runs, `10 00 10 01`, because a run of eight costs 2 bytes where bit-packing the same eight costs 1. Run-length encoding pays on long runs, and a column that is mostly null is made of them.",
    )
    .hint("Two bytes are a header and one level. What must the sixteen levels look like for one run to say them all?")
    .text(
        "So a null costs one level and no value. The Parquet specification gives the extreme case itself: a column with 1 000 nulls \"would be encoded with run-length encoding (0, 1000 times) for the definition levels and nothing else\". In bytes that is the header, the varint of 1000 << 1 = 2000, `D0 0F`, and the level `00`: 3 bytes for a thousand rows.

Take `note` in a row group of 1 000 000 rows, 97% of them null. The chunk stores 1 000 000 definition levels and 30 000 values. Bit-packed, the levels would be 1 000 000 bits, 125 000 bytes; where the nulls come eight or more in a row, which is most of the column, they are runs and take far less.

Two rules to keep:

- A stream of levels whose largest possible level is m takes ⌈log₂(m + 1)⌉ bits a level before run-length encoding.
- When m is 0 the stream is not written. A **required** column has no definition levels: there is nothing to say.

Spark and pandas make nearly every column nullable, so nearly every column you write is `optional` and has levels. For a column without a single null they are one run of 1s on each page.",
    )
    .number(
        "millionnulls",
        "A page holds 1 000 000 rows of `note`, every one null. Its definition levels are one run: a header, which is the varint of the count << 1, and one byte for the level. How many bytes is that run?",
        4.0,
        "bytes",
        "The header is the varint of 2 000 000. A varint byte carries 7 bits, and 2 000 000 lies between 2²⁰ = 1 048 576 and 2²¹ = 2 097 152, so it needs 21 bits: exactly 3 bytes, `80 89 7A`. With the level `00` the run is 4 bytes, and there are no values. As PLAIN `int64` values a million rows would be 8 MB.

A real writer cuts a chunk into many pages, each with its own header and its own run, so count a few tens of bytes for each page. It is still nothing: adding an empty optional column to a table costs its line in the footer and little else.",
    )
    .hint("1000 << 1 = 2000 took two varint bytes, because 2000 needs 11 bits and a byte carries 7. How many bits does 2 000 000 need?")
    .text(
        "Now the general case. Give a trip a card and a list of legs, each leg with the stops it passed:

```
message Trip {
  required int64 trip_id;
  optional group card {
    required binary type (STRING);
    optional binary discount (STRING);
  }
  repeated group leg {
    required binary line (STRING);
    repeated binary stop (STRING);
  }
}
```

`required`, `optional` and `repeated` are the three **repetitions** a field can have, and a `group` is a struct. The file has five leaf columns, each named by its **path** from the root: `trip_id`, `card.type`, `card.discount`, `leg.line` and `leg.stop`. Nothing else is stored. `card` and `leg` have no bytes of their own.

So when a trip has no value for `card.discount`, that column alone must say why: is there no card, or a card without a discount? The general definition level answers it:

> The definition level of an entry is the number of optional and repeated fields on its path that are present.

Required fields do not count, because they cannot be missing. A column's **maximum definition level** is the number of optional and repeated fields on its path, and an entry holds a value exactly when its level is the maximum. For `card.discount`, with two optional fields on the path:

- d = 0: the trip has no card;
- d = 1: it has a card, and the card has no discount;
- d = 2: the discount is there, and its value is stored.

`card.type` is required, and still has levels: its maximum is 1, from `card`, and d = 0 says the card is missing. A repeated field counts like an optional one, because a list may have no items.",
    )
    .number(
        "maxd",
        "A schema holds this group:

```
optional group contact {
  repeated group phone {
    required group number {
      optional binary extension (STRING);
    }
  }
}
```

What is the maximum definition level of the column `contact.phone.number.extension`?",
        3.0,
        "",
        "Three fields on the path can be missing: `contact` (optional), `phone` (repeated: the list may be empty) and `extension` (optional). `number` is required, so it adds nothing. The levels read: 0, no contact; 1, a contact without a phone; 2, a phone whose number has no extension; 3, an extension, stored.

Four is the count of the fields on the path, and it is the tempting answer. The level counts only the fields that can be absent.",
    )
    .hint("Count the fields on the path that may be missing. Can a required field be missing?")
    .text(
        "A list puts several entries of one record into a column, one after the other, so the column must also say where each entry belongs. That is the **repetition level**:

> The repetition level of an entry says at which repeated field of its path the entry starts a new item, counted from the root. 0 means it starts a new record.

`leg.stop` has two repeated fields on its path, so its entries carry 0, 1 or 2: r = 0 is the first entry of a new trip, r = 1 starts a new `leg` in the same trip, and r = 2 is one more `stop` in the same leg. A column's **maximum repetition level** is the number of repeated fields on its path, and a column whose maximum is 0 stores no repetition levels.

Here is trip 7: a card without a discount, a leg on an Intercity past two stops, and a leg on a Sprinter whose stops were not recorded. (The stops are station codes: Ehv is Eindhoven Centraal, Ht is 's-Hertogenbosch.)

```
trip_id: 7
card:
  type: personal
leg:
  line: IC
  stop: Ehv
  stop: Ht
leg:
  line: SPR
```

Taken apart into its five columns, which is called **shredding**:

```
column          r  d  value
trip_id         -  -  7
card.type       -  1  personal
card.discount   -  1  (none)
leg.line        0  1  IC
leg.line        1  1  SPR
leg.stop        0  2  Ehv
leg.stop        2  2  Ht
leg.stop        1  1  (none)
```

Two entries hold no value and exist only to carry a level. The one in `card.discount` says d = 1: there is a card. The last one in `leg.stop` says r = 1, a second leg starts, and d = 1, the leg is there and a stop is not. Without it a reader of this column would find one leg where there are two.",
    )
    .figure(
        fig("lvl-shred"),
        "Trip 7 again, and three of its columns as a working shredder writes them. Press `card`, `discount`, a `leg` or a `stop` to remove it or to put it back. Watch which entries appear, which vanish and which only lose their value.",
    )
    .choice(
        "nolegs",
        "Suppose trip 7 had no leg at all. What would the column `leg.stop` hold for it?",
        &[
            "Nothing: with no stop there is nothing to write",
            "One entry: r = 0, d = 0, no value",
            "One entry: r = 0, d = 1, no value",
            "Two entries without a value, one for the missing leg and one for the missing stop",
        ],
        1,
        "Every record leaves at least one entry in every column. If trip 7 left nothing in `leg.stop`, the entries of trip 8 would be taken for trip 7's, and every later trip would be off by one. So there is one entry: r = 0, a new record begins, and d = 0, none of the fields on the path is present.

d = 1 would say that a leg is there and has no stop, which is another trip. Remove the three legs in the figure, then put one back with its stops removed, and compare.",
    )
    .with(fig("lvl-shred"))
    .goal(
        "levels",
        "Every leg and every stop of this trip is switched on. Change it so that `leg.stop` reads r = 0 2 1 1 and d = 2 2 1 2.",
        fig("lvl-shred").set("legs", "111-111-111"),
        "stop_r=0211&stop_d=2212",
        "Read the four entries as pairs. (0, 2) and (2, 2): the trip begins, and its first leg has two stops. (1, 1): a second leg begins and holds no stop. (1, 2): a third leg begins with one stop, and nothing follows in it.

So the first leg loses one stop, the second loses all three and stays, and the third keeps one. Removing the second leg itself is the tempting move, and it gives r = 0 2 1 and d = 2 2 2: the entry that said \"a leg with no stops\" is gone, and the trip has two legs.",
    )
    .hint("Each entry with r = 1 starts a leg. The one with d = 1 is a leg that is there and has no stop.")
    .text(
        "**Assembly** is the way back, and it works on each column alone. A reader walks the entries of one column in order:

1. r says where the entry goes: 0 opens a new record, 1 a new leg in the record being built, 2 a new stop in the leg being built.
2. d says how deep it goes. At the maximum, the next value is taken from the values. Below it the path ends early: d = 1 leaves a leg with an empty list of stops, d = 0 a trip with no legs.

Two things follow. The rows of a column chunk are its entries with r = 0, and they are fewer than its entries: `num_values` in a page header counts entries, nulls included, and the version 2 header adds `num_rows` and `num_nulls` beside it. And no column needs another: `leg.stop` alone gives the legs and stops of every trip, which is why a query can read one leaf and leave the rest of the record on disk.

The Dremel paper assembles whole records with a small state machine that moves from one column's reader to the next by the repetition level that comes next. Engines that read into Arrow build no records: they turn the levels of each column into the offsets and validity bits of an Arrow array. The Arrow lesson has that layout.",
    )
    .figure(
        fig("lvl-assemble"),
        "The column `leg.stop` of a few trips, and a reader. Before you start it, press the entry where you think the second trip begins. Then press Read and watch what each entry builds.",
    )
    .goal(
        "second",
        "Another page of `leg.stop`. Mark the entry at which the second record begins, before the reader gets there.",
        fig("lvl-assemble").set("page", 1),
        "called=1",
        "The second record begins at the fifth entry: the second one with r = 0. Nothing else marks it.

The second entry is the trap. It has no value, and it is still part of the first record: r = 1 starts a new leg, and d = 1 says the leg has no stop. The last entry does begin a record, the third: r = 0 and d = 1, a trip whose only leg has no stop.",
    )
    .hint("Only one of the two levels says where a record begins, and only one value of it.")
    .number(
        "legs",
        "A page of `leg.stop` holds eleven entries:

```
r  0 2 1 2 2 0 0 1 1 0 2
d  2 2 2 2 2 0 1 2 1 2 2
```

How many legs do its trips have in all?",
        6.0,
        "legs",
        "A leg begins at every entry with r = 0 or r = 1, unless its d is 0, which says the trip has no leg. Seven entries have r below 2, one of them has d = 0: 6 legs.

By record: (0,2)(2,2)(1,2)(2,2)(2,2) is a trip of two legs with two and three stops; (0,0) a trip without legs; (0,1)(1,2)(1,1) a trip of three legs, the first and last without stops; (0,2)(2,2) a trip of one leg. That is 4 trips, the four zeros in r, and 8 stops, the eight entries with d = 2.",
    )
    .hint("Which values of r start a leg? And which value of d says that no leg is there?")
    .text(
        "The bare `repeated` fields above are the Dremel model as it came, and files written from Protocol Buffers look like that. The specification reads such a field as a required list of required elements: it cannot be null and it cannot hold a null. SQL needs more. An `ARRAY<INT>` column can be null, or empty, or hold a null. So Spark and pyarrow write every list in the specification's **three-level LIST** form:

```
optional group zones (LIST) {
  repeated group list {
    optional int32 element;
  }
}
```

The outer group says whether the list is there, the middle one repeats once for each element, and the element may itself be null. Each of the three adds a definition level, so the one leaf column, `zones.list.element`, has a maximum definition level of 3 and a maximum repetition level of 1:

- d = 0: the list is null;
- d = 1: the list is there and empty;
- d = 2: an element is there, and it is null;
- d = 3: an element with a value.

Declare the list or its elements not nullable and the matching field becomes `required` and gives up its level: a list that is never null of integers that are never null has a maximum of 1.

Old files also hold two-level forms, such as a `repeated int32 element` directly inside the LIST group, which cannot hold a null element. The specification gives readers rules to recognise them, and tells them not to rely on the names `list` and `element`: pyarrow writes `item` for the element when its `use_compliant_nested_type` is off (it is on by default in version 26).",
    )
    .figure(
        fig("lvl-list"),
        "A `zones` column of four rows in the three-level form. Set each row to null, to an empty list, to a list holding one null or to a list of two numbers, with the controls or by pressing the row. Below are the two streams of levels and their bytes as they go into the page.",
    )
    .goal(
        "fourlevels",
        "All four rows hold two zones, so every definition level is 3. Set the rows so that the definition levels of the column read 0 1 2 3 3, in this order.",
        fig("lvl-list").set("rows", "3333"),
        "d=01233",
        "Row 1 null (d = 0), row 2 an empty list (d = 1), row 3 a list holding one null (d = 2), row 4 a list of two numbers (d = 3 twice). The repetition levels are 0 0 0 0 1: four rows begin, and only the last entry continues a list. Two values are stored for five entries.

Each of the first three rows is a different statement, and a file must keep them apart: `zones IS NULL` is true for row 1 only, `size(zones) = 0` for row 2 only, and row 3 has one element. With one level fewer, as in the old two-level form, row 3 cannot be written.",
    )
    .hint("One row for each level from 0 to 3. Which row can give two entries?")
    .text(
        "A **map** is a list of key and value pairs, written the same way:

```
optional group fares (MAP) {
  repeated group key_value {
    required binary key (STRING);
    optional int32 value;
  }
}
```

It has two leaf columns, `fares.key_value.key` with a maximum definition level of 2 and `fares.key_value.value` with 3, both with a maximum repetition level of 1. There is no index in it: `fares['peak']` reads both columns and compares every key.

A **struct** is a group. It stores nothing of its own and, when it is optional, adds one definition level to each of its leaves.

**What this buys.** Each leaf is a column chunk with its own pages, encodings and statistics, so `SELECT card.type FROM trips` fetches the chunk of `card.type` and nothing else of the record. The arithmetic of the first lesson holds inside structs and lists. Spark prunes nested fields this way by default since version 3.0 (`spark.sql.optimizer.nestedSchemaPruning.enabled`): look for `ReadSchema: struct<card:struct<type:string>>` in the plan. In pyarrow, name the leaf by its path:

```python
import pyarrow.parquet as pq

types = pq.read_table(\"trips.parquet\", columns=[\"card.type\"])  # one column, named type

metadata = pq.read_metadata(\"trips.parquet\")
for i in range(metadata.num_columns):
    column = metadata.schema.column(i)
    print(column.path, column.max_repetition_level, column.max_definition_level)
```

For a file with a `trip_id` that is not nullable, a nullable `card` struct and the `zones` list above, the loop prints one line for each leaf:

```
trip_id 0 0
card.type 0 1
card.discount 0 2
zones.list.element 1 3
```

**What it costs.** Every entry of a column carries its levels: ⌈log₂(max d + 1)⌉ bits and ⌈log₂(max r + 1)⌉ bits before run-length encoding. An empty or missing list still leaves an entry. And the reader must decode two more streams and rebuild the structure from them, work that a flat required column does not have.",
    )
    .number(
        "levelbits",
        "The column `zones.list.element` of one row group holds 8 000 000 entries. Suppose its levels have no runs worth run-length encoding, so all of them are bit-packed. How many megabytes do the repetition and definition levels take together? (1 MB = 10⁶ bytes. Leave out the run headers.)",
        3.0,
        "MB",
        "The maximum definition level is 3, which needs 2 bits. The maximum repetition level is 1, which needs 1 bit. That is 3 bits for each entry: 8 000 000 × 3 = 24 000 000 bits = 3 000 000 bytes, 3 MB.

The values, as PLAIN `int32`, are at most 4 bytes × 8 000 000 = 32 MB, so the levels add under a tenth here, and less on real data, where lists of the same shape follow each other and whole pages have no null. Levels grow dear on deep paths with small values: a path with a maximum of 7 on both sides carries 6 bits beside a value that may itself be dictionary-encoded in 4.",
    )
    .hint("Bits for a level up to 3, plus bits for a level up to 1, for each entry. Eight bits make a byte.")
    .text(
        "Where this meets your work.

**`explode` multiplies rows.** It returns one row for each element of an array, with every other column copied beside it. This is the example of the PySpark documentation (read at version 4.3):

```python
from pyspark.sql import functions as sf

df = spark.sql(
    'SELECT * FROM VALUES (1,ARRAY(1,2,3,NULL)), (2,ARRAY()), (3,NULL) AS t(i,a)'
)
df.select('*', sf.explode('a')).show()
```

```
+---+---------------+----+
|  i|              a| col|
+---+---------------+----+
|  1|[1, 2, 3, NULL]|   1|
|  1|[1, 2, 3, NULL]|   2|
|  1|[1, 2, 3, NULL]|   3|
|  1|[1, 2, 3, NULL]|NULL|
+---+---------------+----+
```

Three rows became four: one for each element, the null element included, and none for the empty list or the null one. `explode_outer` keeps those two as a row each with a NULL, six rows in all. In the levels of the three-level form, `explode` returns the entries with d of 2 or more.

**A struct is cheap. A JSON string is not.** `card.type` inside a struct is a column like any other: dictionary-encoded, with statistics, read alone. The same card kept as a JSON string is one opaque leaf of byte arrays, and `get_json_object(card_json, '$.type')` reads every whole string and parses it, row by row, to find one field. Parse once, when the data arrives (`from_json` with a schema), and store the struct.

**Schema inference guesses.** `spark.read.json(path)` without a schema goes through the whole input once just to infer one. Where a field is a number in some lines and a string in others, Spark falls back to the one type that holds both: string. The same happens to a field that is a struct in some lines and a string in others. One odd record decides the type of a column for the whole table, so pass a schema.",
    )
    .number(
        "explode",
        "A table holds 1 000 000 trips with an array column `leg`. The arrays hold 2 400 000 legs in all, 50 000 of them are empty and none is null. How many rows does this return?

```python
df.select('trip_id', sf.explode('leg'))
```",
        2_400_000.0,
        "rows",
        "One row for each element: 2 400 000. The 50 000 trips with an empty array return no row, so they are gone from the result. With `explode_outer` each of them returns one row with a NULL: 2 450 000.

The file says the same. The leaves of `leg`'s own fields, those with no list inside them, hold 2 450 000 entries each: 2 400 000 that reach an element, and 50 000 with d = 1 for the empty lists (the list is nullable, so its outer group adds a level). And `trip_id`, 8 bytes that were stored a million times, is now carried 2.4 million times through everything downstream.",
    )
    .hint("`explode` returns a row for each element. What does an empty array contribute?")
    .text(
        "**What you can do now**

- Say what an optional column stores: a definition level for every row, a value only where there is one, and a few bytes for a run of nulls.
- Work out the maximum definition and repetition level of any path, and the bits its levels take.
- Shred a record with groups and lists into (r, d, value) entries, including the entries that carry only a level, and read the records back from one column.
- Read the three-level LIST form, and tell a null list from an empty one from a list holding a null by its level.
- Predict what a nested query reads, and what `explode`, a JSON string column and schema inference cost you.

Next: statistics, and skipping the data you do not need.",
    )
}

// The model: levels in a page, a schema, the shredder and the assembler.

/// The bits a level up to `max` takes: none when it is always 0.
fn bit_width(max: u8) -> u32 {
    u8::BITS - max.leading_zeros()
}

/// `value` as a ULEB128 varint: 7 bits a byte, the lowest first, and the
/// high bit set on every byte but the last.
fn varint(mut value: u64) -> Vec<u8> {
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

/// Bytes as a hex dump reads: "05 DB 3F".
fn hex(bytes: &[u8]) -> String {
    let pairs: Vec<String> = bytes.iter().map(|b| format!("{b:02X}")).collect();
    pairs.join(" ")
}

/// Levels with a space between them: "0 2 1".
fn spaced(levels: impl Iterator<Item = u8>) -> String {
    let digits: Vec<String> = levels.map(|l| l.to_string()).collect();
    digits.join(" ")
}

/// Levels run together, as a goal names them: "021".
fn digits(levels: impl Iterator<Item = u8>) -> String {
    levels.map(|l| l.to_string()).collect()
}

/// One run of Parquet's hybrid of run-length encoding and bit-packing.
#[derive(Clone, Debug, PartialEq)]
enum Run {
    /// One level, `count` times.
    Repeat { level: u8, count: usize },
    /// Levels packed in groups of eight: `levels` is padded with zeros to
    /// a whole group, and `real` of them were given.
    Packed { levels: Vec<u8>, real: usize },
}

impl Run {
    /// The number its header is the varint of: the low bit says which
    /// kind of run this is.
    fn header(&self) -> u64 {
        match self {
            Self::Repeat { count, .. } => (*count as u64) << 1,
            Self::Packed { levels, .. } => ((levels.len() / 8) as u64) << 1 | 1,
        }
    }

    /// The run in a page, for levels `width` bits wide (8 at most, so a
    /// repeated level takes ⌈width ÷ 8⌉ = 1 byte).
    fn bytes(&self, width: u32) -> Vec<u8> {
        let mut out = varint(self.header());
        match self {
            Self::Repeat { level, .. } => out.push(*level),
            Self::Packed { levels, .. } => {
                // The lowest bit of each byte is filled first.
                let width = width as usize;
                let mut packed = vec![0_u8; (levels.len() * width).div_ceil(8)];
                for (i, level) in levels.iter().enumerate() {
                    for bit in 0..width {
                        if level >> bit & 1 == 1 {
                            let at = i * width + bit;
                            packed[at / 8] |= 1 << (at % 8);
                        }
                    }
                }
                out.extend(packed);
            }
        }
        out
    }
}

/// The hybrid encoder as parquet-java writes it
/// (`RunLengthBitPackingHybridEncoder`): levels are buffered eight at a
/// time; a level that repeats eight or more times from the start of a
/// group becomes a run, and a full buffer of anything else is bit-packed
/// as one more group (which starts the count of repeats again).
#[derive(Debug, Default)]
struct Hybrid {
    runs: Vec<Run>,
    previous: u8,
    repeats: usize,
    buffered: Vec<u8>,
    /// The last run is a bit-packed one that may still take a group.
    open: bool,
}

impl Hybrid {
    /// The most groups one bit-packed run holds: its header is one byte.
    const GROUPS: usize = 63;

    fn push(&mut self, level: u8) {
        if level == self.previous {
            self.repeats += 1;
            if self.repeats >= 8 {
                // Certainly a run: keep counting.
                return;
            }
        } else {
            if self.repeats >= 8 {
                self.repeat_run();
            }
            self.repeats = 1;
            self.previous = level;
        }
        self.buffered.push(level);
        if self.buffered.len() == 8 {
            self.pack();
        }
    }

    fn pack(&mut self) {
        let full = matches!(
            self.runs.last(),
            Some(Run::Packed { levels, .. }) if levels.len() >= 8 * Self::GROUPS
        );
        if !self.open || full {
            self.runs.push(Run::Packed {
                levels: Vec::new(),
                real: 0,
            });
            self.open = true;
        }
        if let Some(Run::Packed { levels, real }) = self.runs.last_mut() {
            *real += self.buffered.len();
            levels.append(&mut self.buffered);
            levels.resize(levels.len().next_multiple_of(8), 0);
        }
        self.repeats = 0;
    }

    fn repeat_run(&mut self) {
        self.open = false;
        self.runs.push(Run::Repeat {
            level: self.previous,
            count: self.repeats,
        });
        self.repeats = 0;
        // The buffered levels were the first of these repeats.
        self.buffered.clear();
    }

    fn finish(mut self) -> Vec<Run> {
        if self.repeats >= 8 {
            self.repeat_run();
        } else if !self.buffered.is_empty() {
            self.pack();
        }
        self.runs
    }
}

/// The runs the hybrid encoder writes for `levels`.
fn hybrid(levels: &[u8]) -> Vec<Run> {
    let mut encoder = Hybrid::default();
    for level in levels {
        encoder.push(*level);
    }
    encoder.finish()
}

/// The bytes of `levels` in a page, when the largest possible level is
/// `max`: nothing when it is 0.
fn level_bytes(levels: &[u8], max: u8) -> Vec<u8> {
    let width = bit_width(max);
    if width == 0 {
        return Vec::new();
    }
    hybrid(levels).iter().flat_map(|r| r.bytes(width)).collect()
}

/// How often a field may occur in its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rep {
    Required,
    Optional,
    Repeated,
}

/// A field of a schema: a leaf when it has no children, a group when it
/// has.
#[derive(Clone, Debug)]
struct Field {
    name: &'static str,
    rep: Rep,
    children: Vec<Field>,
}

fn leaf(name: &'static str, rep: Rep) -> Field {
    Field {
        name,
        rep,
        children: Vec::new(),
    }
}

fn group(name: &'static str, rep: Rep, children: Vec<Field>) -> Field {
    Field {
        name,
        rep,
        children,
    }
}

impl Field {
    /// The leaf columns under this field.
    fn leaves(&self) -> usize {
        if self.children.is_empty() {
            1
        } else {
            self.children.iter().map(Self::leaves).sum()
        }
    }
}

/// A value of a record. A group names every field of its schema, in
/// order: a missing optional one is `Null`, and a repeated one is a
/// `List`, empty when it has no items.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Null,
    Leaf(String),
    Group(Vec<(&'static str, Value)>),
    List(Vec<Value>),
}

/// One entry of a leaf column.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    r: u8,
    d: u8,
    /// There when `d` is the column's maximum.
    value: Option<String>,
}

/// A leaf column: its path, its maximum levels and its entries.
#[derive(Clone, Debug, PartialEq)]
struct Column {
    path: String,
    max_r: u8,
    max_d: u8,
    entries: Vec<Entry>,
}

impl Column {
    fn r(&self) -> impl Iterator<Item = u8> + '_ {
        self.entries.iter().map(|e| e.r)
    }

    fn d(&self) -> impl Iterator<Item = u8> + '_ {
        self.entries.iter().map(|e| e.d)
    }

    /// The entries that hold a value.
    fn values(&self) -> usize {
        self.entries.iter().filter(|e| e.value.is_some()).count()
    }
}

/// The leaf columns of `schema`, empty, in the order of the schema.
fn columns(schema: &[Field]) -> Vec<Column> {
    fn walk(field: &Field, path: &str, r: u8, d: u8, out: &mut Vec<Column>) {
        let path = if path.is_empty() {
            field.name.to_owned()
        } else {
            format!("{path}.{}", field.name)
        };
        let r = r + u8::from(field.rep == Rep::Repeated);
        let d = d + u8::from(field.rep != Rep::Required);
        if field.children.is_empty() {
            out.push(Column {
                path,
                max_r: r,
                max_d: d,
                entries: Vec::new(),
            });
        } else {
            for child in &field.children {
                walk(child, &path, r, d, out);
            }
        }
    }
    let mut out = Vec::new();
    for field in schema {
        walk(field, "", 0, 0, &mut out);
    }
    out
}

/// Where the shredder stands: the levels an entry written here gets, and
/// the repeated fields above it.
#[derive(Clone, Copy, Debug)]
struct At {
    r: u8,
    d: u8,
    depth: u8,
}

/// Writes `record` into `columns`, which are those of `schema`.
fn shred(schema: &[Field], record: &Value, columns: &mut [Column]) {
    let top = At {
        r: 0,
        d: 0,
        depth: 0,
    };
    shred_group(schema, Some(record), top, columns);
}

fn shred_group(fields: &[Field], value: Option<&Value>, at: At, columns: &mut [Column]) {
    let mut first = 0;
    for field in fields {
        let inner = match value {
            Some(Value::Group(named)) => named
                .iter()
                .find(|(name, _)| *name == field.name)
                .map(|(_, value)| value),
            _ => None,
        };
        let leaves = field.leaves();
        shred_field(field, inner, at, &mut columns[first..first + leaves]);
        first += leaves;
    }
}

/// One field, with `value` when it is there. A field that is missing
/// still writes an entry to every leaf under it, with the levels reached.
fn shred_field(field: &Field, value: Option<&Value>, at: At, columns: &mut [Column]) {
    let present = value.filter(|v| **v != Value::Null);
    match (field.rep, present) {
        (Rep::Required, _) => shred_content(field, present, at, columns),
        (Rep::Optional, Some(_)) => {
            let at = At { d: at.d + 1, ..at };
            shred_content(field, present, at, columns);
        }
        (Rep::Repeated, Some(Value::List(items))) if !items.is_empty() => {
            for (i, item) in items.iter().enumerate() {
                let inside = At {
                    // The first item continues what was open; each later
                    // one repeats at this field.
                    r: if i == 0 { at.r } else { at.depth + 1 },
                    d: at.d + 1,
                    depth: at.depth + 1,
                };
                shred_content(field, Some(item), inside, columns);
            }
        }
        _ => shred_content(field, None, at, columns),
    }
}

fn shred_content(field: &Field, value: Option<&Value>, at: At, columns: &mut [Column]) {
    if field.children.is_empty() {
        let value = match value {
            Some(Value::Leaf(text)) => Some(text.clone()),
            _ => None,
        };
        columns[0].entries.push(Entry {
            r: at.r,
            d: at.d,
            value,
        });
    } else {
        shred_group(&field.children, value, at, columns);
    }
}

/// The columns of `schema` after `records` are written to them.
fn shredded(schema: &[Field], records: &[Value]) -> Vec<Column> {
    let mut out = columns(schema);
    for record in records {
        shred(schema, record, &mut out);
    }
    out
}

/// `entries` cut where a new item of the repeated field at `level`
/// begins (level 0: where a new record begins).
fn items(entries: &[Entry], level: u8) -> Vec<&[Entry]> {
    let mut out = Vec::new();
    let mut from = 0;
    for at in 1..=entries.len() {
        if at == entries.len() || entries[at].r <= level {
            out.push(&entries[from..at]);
            from = at;
        }
    }
    out
}

/// The records that `columns` of `schema` hold.
fn assemble(schema: &[Field], columns: &[Column]) -> Vec<Value> {
    let split: Vec<Vec<&[Entry]>> = columns.iter().map(|c| items(&c.entries, 0)).collect();
    let records = split.first().map_or(0, Vec::len);
    (0..records)
        .map(|k| {
            let record: Vec<&[Entry]> = split.iter().map(|s| s[k]).collect();
            build_group(schema, &record, 0, 0)
        })
        .collect()
}

/// A group, from the entries each of its leaf columns holds for it.
/// `depth` counts the repeated fields above, and `d` the definition
/// level reached.
fn build_group(fields: &[Field], slices: &[&[Entry]], depth: u8, d: u8) -> Value {
    let mut first = 0;
    let mut out = Vec::new();
    for field in fields {
        let leaves = field.leaves();
        let value = build_field(field, &slices[first..first + leaves], depth, d);
        out.push((field.name, value));
        first += leaves;
    }
    Value::Group(out)
}

fn build_field(field: &Field, slices: &[&[Entry]], depth: u8, d: u8) -> Value {
    // Every leaf under a field agrees on whether the field is there, so
    // the first entry of the first one decides.
    let there = slices[0][0].d > d;
    match (field.rep, there) {
        (Rep::Required, _) => build_content(field, slices, depth, d),
        (Rep::Optional, true) => build_content(field, slices, depth, d + 1),
        (Rep::Optional, false) => Value::Null,
        (Rep::Repeated, false) => Value::List(Vec::new()),
        (Rep::Repeated, true) => {
            let split: Vec<Vec<&[Entry]>> = slices.iter().map(|s| items(s, depth + 1)).collect();
            let list = (0..split[0].len())
                .map(|k| {
                    let item: Vec<&[Entry]> = split.iter().map(|s| s[k]).collect();
                    build_content(field, &item, depth + 1, d + 1)
                })
                .collect();
            Value::List(list)
        }
    }
}

fn build_content(field: &Field, slices: &[&[Entry]], depth: u8, d: u8) -> Value {
    if field.children.is_empty() {
        slices[0][0].value.clone().map_or(Value::Null, Value::Leaf)
    } else {
        build_group(&field.children, slices, depth, d)
    }
}

fn text(value: &str) -> Value {
    Value::Leaf(value.to_owned())
}

/// The lesson's schema: a trip with a card and a list of legs.
fn trip_schema() -> Vec<Field> {
    vec![
        leaf("trip_id", Rep::Required),
        group(
            "card",
            Rep::Optional,
            vec![leaf("type", Rep::Required), leaf("discount", Rep::Optional)],
        ),
        group(
            "leg",
            Rep::Repeated,
            vec![leaf("line", Rep::Required), leaf("stop", Rep::Repeated)],
        ),
    ]
}

/// Only the path `leg.stop` of a trip.
fn stops_schema() -> Vec<Field> {
    vec![group(
        "leg",
        Rep::Repeated,
        vec![leaf("stop", Rep::Repeated)],
    )]
}

/// A nullable list of nullable integers in the three-level LIST form.
fn zones_schema() -> Vec<Field> {
    vec![group(
        "zones",
        Rep::Optional,
        vec![group(
            "list",
            Rep::Repeated,
            vec![leaf("element", Rep::Optional)],
        )],
    )]
}

// An optional flat column.

/// The notes of the sixteen rows, where a row has one.
const NOTES: [&str; 16] = [
    "late", "bike", "dog", "group", "refund", "staff", "test", "bike", "late", "dog", "group",
    "late", "bike", "refund", "late", "dog",
];

/// Sixteen rows of an optional column: which are null, the values the
/// page stores and the bytes of its definition levels.
#[derive(Clone, Debug)]
pub struct Flat {
    present: [bool; 16],
}

impl Flat {
    /// `rows`: sixteen characters, `1` for a row with a note and `0` for
    /// a null.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut present = [false; 16];
        let rows = spec.text("rows", "0010000001000100");
        for (slot, c) in present.iter_mut().zip(rows.chars()) {
            *slot = c == '1';
        }
        Self { present }
    }

    fn levels(&self) -> Vec<u8> {
        self.present.iter().map(|p| u8::from(*p)).collect()
    }

    fn values(&self) -> usize {
        self.present.iter().filter(|p| **p).count()
    }

    /// The values as PLAIN byte arrays: a 4-byte length and the text.
    fn value_bytes(&self) -> usize {
        self.present
            .iter()
            .zip(NOTES)
            .filter(|(present, _)| **present)
            .map(|(_, note)| 4 + note.len())
            .sum()
    }

    fn runs(&self) -> Vec<Run> {
        hybrid(&self.levels())
    }

    fn bytes(&self) -> Vec<u8> {
        level_bytes(&self.levels(), 1)
    }
}

/// What a run is, in a few words, and how its bytes come about.
fn run_words(run: &Run) -> (String, String) {
    let header = run.header();
    match run {
        Run::Repeat { level, count } => (
            format!("a run: {count} × level {level}"),
            format!("{header:02X} = {count} << 1, then the level"),
        ),
        Run::Packed { levels, real } => {
            let groups = levels.len() / 8;
            (
                format!("bit-packed: {real} levels"),
                format!(
                    "{header:02X} = ({groups} << 1) | 1, then {}",
                    counted(groups, "byte", "bytes")
                ),
            )
        }
    }
}

impl Figure for Flat {
    fn size(&self) -> (u32, u32) {
        (400, 240)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 4.0;
        const CELL: f64 = 49.0;
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "the column note, an optional string: 16 rows",
        );
        for (i, present) in self.present.iter().copied().enumerate() {
            let x = LEFT + CELL * (i % 8) as f64;
            let top = 22.0 + 56.0 * (i / 8) as f64;
            let label = if present {
                format!("Row {i} has the note {}. Press to make it null.", NOTES[i])
            } else {
                format!("Row {i} is null. Press to give it its note.")
            };
            svg.hit(&format!("row:{i}"), &label, |s| {
                s.rect(
                    (x + 1.5, top, CELL - 3.0, 50.0),
                    5.0,
                    if present { "lf-c2" } else { "lf-box lf-dash" },
                );
                s.text(
                    (x + CELL / 2.0, top + 12.0),
                    "lf-mid lf-small lf-muted",
                    &format!("row {i}"),
                );
                s.text(
                    (x + CELL / 2.0, top + 28.0),
                    if present {
                        "lf-mid lf-small"
                    } else {
                        "lf-mid lf-small lf-muted"
                    },
                    if present { NOTES[i] } else { "null" },
                );
                s.text(
                    (x + CELL / 2.0, top + 43.0),
                    "lf-mid lf-small lf-mono lf-bold",
                    &format!("d {}", u8::from(present)),
                );
            });
        }
        svg.text(
            (200.0, 146.0),
            "lf-mid lf-small lf-muted",
            "the 16 definition levels as the page holds them, 1 bit wide",
        );
        let runs = self.runs();
        let wide = (392.0 - 6.0 * (runs.len() as f64 - 1.0)) / runs.len().max(1) as f64;
        for (k, run) in runs.iter().enumerate() {
            let x = LEFT + (wide + 6.0) * k as f64;
            let (title, how) = run_words(run);
            svg.rect((x, 154.0, wide, 52.0), 5.0, "lf-box");
            svg.text((x + 8.0, 169.0), "lf-small lf-bold", &title);
            svg.text((x + 8.0, 185.0), "lf-mono", &hex(&run.bytes(1)));
            svg.text((x + 8.0, 199.0), "lf-small lf-muted", &how);
        }
        svg.text(
            (200.0, 230.0),
            "lf-mid lf-big",
            &format!(
                "{} stored, {} of levels",
                counted(self.values(), "value", "values"),
                counted(self.bytes().len(), "byte", "bytes")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("swap", "Swap nulls and notes", true)]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("row:").and_then(|i| i.parse::<usize>().ok())
            && i < self.present.len()
        {
            self.present[i] = !self.present[i];
        }
        if action.pressed() == Some("swap") {
            for present in &mut self.present {
                *present = !*present;
            }
        }
    }

    fn readout(&self) -> String {
        let runs = self.runs();
        let kinds: Vec<&str> = runs
            .iter()
            .map(|r| match r {
                Run::Repeat { .. } => "a run",
                Run::Packed { .. } => "a bit-packed run",
            })
            .collect();
        let kinds = if kinds == ["a run", "a run"] {
            "two runs".to_owned()
        } else {
            kinds.join(" and ")
        };
        let bytes = self.bytes();
        format!(
            "{} of the 16 rows {} a note, so the page stores {} ({} as PLAIN byte arrays) and 16 definition levels, which the hybrid writes as {} in {}: {}.",
            self.values(),
            if self.values() == 1 { "has" } else { "have" },
            counted(self.values(), "value", "values"),
            counted(self.value_bytes(), "byte", "bytes"),
            kinds,
            counted(bytes.len(), "byte", "bytes"),
            hex(&bytes)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "level_bytes" => want.parse() == Ok(self.bytes().len()),
            "values" => want.parse() == Ok(self.values()),
            "runs" => want.parse() == Ok(self.runs().len()),
            _ => false,
        })
    }
}

// A record shredded as it is edited.

/// The line of each leg of the trip.
const LINES: [&str; 3] = ["IC", "SPR", "M52"];
/// The stops of each leg.
const STOPS: [[&str; 3]; 3] = [
    ["Ehv", "Ht", "Ut"],
    ["Asd", "Shl", "Ledn"],
    ["Zuid", "Rokin", "Noord"],
];
/// The columns the figure shows.
const SHOWN: [&str; 3] = ["card.discount", "leg.line", "leg.stop"];

/// One trip whose parts can be removed, and the columns a working
/// shredder writes for it.
#[derive(Clone, Debug)]
pub struct Shred {
    card: bool,
    discount: bool,
    legs: [bool; 3],
    /// The stops of each leg, kept while the leg is away.
    stops: [[bool; 3]; 3],
}

impl Shred {
    /// `card` and `discount` (1 or 0), and `legs`: one part for each leg,
    /// joined by `-`: `x` for no leg, or three characters, `1` for a stop
    /// that is there ("110-000-x").
    pub fn new(spec: &FigureSpec) -> Self {
        let on = |name: &str, default: bool| {
            if spec.params.contains_key(name) {
                spec.flag(name)
            } else {
                default
            }
        };
        let mut me = Self {
            card: on("card", true),
            discount: on("discount", false),
            legs: [false; 3],
            stops: [[false; 3]; 3],
        };
        for (k, part) in spec
            .text("legs", "110-000-x")
            .split('-')
            .take(3)
            .enumerate()
        {
            me.legs[k] = !part.starts_with('x');
            for (slot, c) in me.stops[k].iter_mut().zip(part.chars()) {
                *slot = c == '1';
            }
        }
        me
    }

    /// The trip as a record of [`trip_schema`].
    fn record(&self) -> Value {
        let card = if self.card {
            let discount = if self.discount {
                text("40%")
            } else {
                Value::Null
            };
            Value::Group(vec![("type", text("personal")), ("discount", discount)])
        } else {
            Value::Null
        };
        let legs = (0..3)
            .filter(|k| self.legs[*k])
            .map(|k| {
                let stops = (0..3)
                    .filter(|j| self.stops[k][*j])
                    .map(|j| text(STOPS[k][j]))
                    .collect();
                Value::Group(vec![("line", text(LINES[k])), ("stop", Value::List(stops))])
            })
            .collect();
        Value::Group(vec![
            ("trip_id", text("7")),
            ("card", card),
            ("leg", Value::List(legs)),
        ])
    }

    /// The column at `path`, as the shredder writes it for this trip.
    fn column(&self, path: &str) -> Column {
        let schema = trip_schema();
        shredded(&schema, &[self.record()])
            .into_iter()
            .find(|c| c.path == path)
            .unwrap_or_else(|| Column {
                path: path.to_owned(),
                max_r: 0,
                max_d: 0,
                entries: Vec::new(),
            })
    }

    fn leg_count(&self) -> usize {
        self.legs.iter().filter(|l| **l).count()
    }
}

/// A part of the record that is not pressed: a box with its words.
fn fixed(svg: &mut Svg, (x, top, wide): (f64, f64, f64), words: &str, there: bool) {
    svg.rect(
        (x, top, wide, 26.0),
        5.0,
        if there { "lf-box" } else { "lf-box lf-dash" },
    );
    svg.text(
        (x + wide / 2.0, top + 17.0),
        if there {
            "lf-mid lf-small lf-mono"
        } else {
            "lf-mid lf-small lf-mono lf-muted"
        },
        words,
    );
}

/// A part of the record that is removed or put back by a press.
fn part(svg: &mut Svg, id: &str, place: (f64, f64, f64), words: &str, there: Option<&str>) {
    let (x, top, wide) = place;
    let label = if there.is_some() {
        format!("{words}: there. Press to remove it.")
    } else {
        format!("{words}: removed. Press to put it back.")
    };
    svg.hit(id, &label, |s| {
        s.rect((x, top, wide, 26.0), 5.0, there.unwrap_or("lf-box lf-dash"));
        s.text(
            (x + wide / 2.0, top + 17.0),
            if there.is_some() {
                "lf-mid lf-small lf-mono"
            } else {
                "lf-mid lf-small lf-mono lf-muted"
            },
            words,
        );
    });
}

/// A column as a small table of r, d and value, in a box `wide` across.
fn column_table(svg: &mut Svg, column: &Column, (x, top, wide, high): (f64, f64, f64, f64)) {
    svg.rect((x, top, wide, high), 5.0, "lf-box");
    svg.text(
        (x + 8.0, top + 15.0),
        "lf-small lf-mono lf-bold",
        &column.path,
    );
    svg.text(
        (x + 8.0, top + 28.0),
        "lf-small lf-muted",
        &format!("max r {} · max d {}", column.max_r, column.max_d),
    );
    svg.text((x + 14.0, top + 43.0), "lf-mid lf-small lf-muted", "r");
    svg.text((x + 36.0, top + 43.0), "lf-mid lf-small lf-muted", "d");
    svg.text((x + 52.0, top + 43.0), "lf-small lf-muted", "value");
    svg.line(
        (x + 5.0, top + 47.0),
        (x + wide - 5.0, top + 47.0),
        "lf-rule",
    );
    for (i, entry) in column.entries.iter().enumerate() {
        let y = top + 60.0 + 13.0 * i as f64;
        if entry.value.is_none() {
            svg.rect((x + 4.0, y - 10.0, wide - 8.0, 13.0), 2.0, "lf-soft");
        }
        if column.max_r == 0 {
            svg.text((x + 14.0, y), "lf-mid lf-small lf-muted", "–");
        } else {
            svg.text(
                (x + 14.0, y),
                "lf-mid lf-small lf-mono",
                &entry.r.to_string(),
            );
        }
        svg.text(
            (x + 36.0, y),
            "lf-mid lf-small lf-mono",
            &entry.d.to_string(),
        );
        match &entry.value {
            Some(value) => svg.text((x + 52.0, y), "lf-small lf-mono", value),
            None => svg.text((x + 52.0, y), "lf-small lf-warn", "no value"),
        };
    }
}

impl Figure for Shred {
    fn size(&self) -> (u32, u32) {
        (400, 328)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "one trip: press a part to remove it or to put it back",
        );
        fixed(&mut svg, (4.0, 20.0, 92.0), "trip_id: 7", true);
        part(
            &mut svg,
            "card",
            (102.0, 20.0, 56.0),
            "card",
            self.card.then_some("lf-c1"),
        );
        fixed(&mut svg, (162.0, 20.0, 110.0), "type: personal", self.card);
        if self.card {
            part(
                &mut svg,
                "discount",
                (276.0, 20.0, 120.0),
                "discount: 40%",
                self.discount.then_some("lf-c2"),
            );
        } else {
            fixed(&mut svg, (276.0, 20.0, 120.0), "discount: 40%", false);
        }
        for k in 0..3 {
            let top = 50.0 + 30.0 * k as f64;
            let there = self.legs[k];
            part(
                &mut svg,
                &format!("leg:{k}"),
                (4.0, top, 52.0),
                "leg",
                there.then_some("lf-c3"),
            );
            fixed(
                &mut svg,
                (60.0, top, 78.0),
                &format!("line: {}", LINES[k]),
                there,
            );
            for (j, stop) in STOPS[k].iter().enumerate() {
                let place = (142.0 + 86.0 * j as f64, top, 82.0);
                let words = format!("stop: {stop}");
                if there {
                    part(
                        &mut svg,
                        &format!("stop:{k}:{j}"),
                        place,
                        &words,
                        self.stops[k][j].then_some("lf-c4"),
                    );
                } else {
                    fixed(&mut svg, place, &words, false);
                }
            }
        }
        for (t, path) in SHOWN.iter().enumerate() {
            let x = 4.0 + 132.0 * t as f64;
            column_table(&mut svg, &self.column(path), (x, 148.0, 128.0, 176.0));
        }
        svg.done()
    }

    fn act(&mut self, action: &Action) {
        let Action::Hit(id) = action else {
            return;
        };
        let mut parts = id.split(':');
        let index = |part: Option<&str>| {
            part.and_then(|p| p.parse::<usize>().ok())
                .filter(|i| *i < 3)
        };
        match parts.next() {
            Some("card") => self.card = !self.card,
            Some("discount") if self.card => self.discount = !self.discount,
            Some("leg") => {
                if let Some(k) = index(parts.next()) {
                    self.legs[k] = !self.legs[k];
                }
            }
            Some("stop") => {
                if let (Some(k), Some(j)) = (index(parts.next()), index(parts.next()))
                    && self.legs[k]
                {
                    self.stops[k][j] = !self.stops[k][j];
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let card = match (self.card, self.discount) {
            (false, _) => "no card",
            (true, false) => "a card without a discount",
            (true, true) => "a card with a discount",
        };
        let (discount, line, stop) = (
            self.column(SHOWN[0]),
            self.column(SHOWN[1]),
            self.column(SHOWN[2]),
        );
        format!(
            "This trip has {card} and {}. Shredded, card.discount holds d = {}; leg.line holds r = {} and d = {}; leg.stop holds r = {} and d = {}, which is {}, {} with a value.",
            counted(self.leg_count(), "leg", "legs"),
            spaced(discount.d()),
            spaced(line.r()),
            spaced(line.d()),
            spaced(stop.r()),
            spaced(stop.d()),
            counted(stop.entries.len(), "entry", "entries"),
            stop.values()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (discount, line, stop) = (
            self.column(SHOWN[0]),
            self.column(SHOWN[1]),
            self.column(SHOWN[2]),
        );
        all_wanted(goal, |key, want| match key {
            "discount_d" => want == digits(discount.d()),
            "line_r" => want == digits(line.r()),
            "line_d" => want == digits(line.d()),
            "stop_r" => want == digits(stop.r()),
            "stop_d" => want == digits(stop.d()),
            "stop_entries" => want.parse() == Ok(stop.entries.len()),
            "stop_values" => want.parse() == Ok(stop.values()),
            "legs" => want.parse() == Ok(self.leg_count()),
            _ => false,
        })
    }
}

// A column read back, one entry at a time.

/// The pages of `leg.stop` the reader is shown: the trips of each, as
/// legs of stops.
const PAGES: [&[&[&[&str]]]; 2] = [
    &[&[&["Ehv", "Ht"], &["Ut"]], &[], &[&[], &["Asd", "Shl"]]],
    &[&[&["Zuid"], &[], &["Rokin", "Noord"]], &[&["Ledn"]], &[&[]]],
];

/// A record of [`stops_schema`] from its legs.
fn trip_of(legs: &[&[&str]]) -> Value {
    let legs = legs
        .iter()
        .map(|stops| {
            let stops = stops.iter().map(|s| text(s)).collect();
            Value::Group(vec![("stop", Value::List(stops))])
        })
        .collect();
    Value::Group(vec![("leg", Value::List(legs))])
}

/// The legs of a record of [`stops_schema`], each as its stops.
fn legs_of(record: &Value) -> Vec<Vec<String>> {
    let Value::Group(fields) = record else {
        return Vec::new();
    };
    let Some((_, Value::List(legs))) = fields.first() else {
        return Vec::new();
    };
    legs.iter()
        .map(|leg| {
            let Value::Group(fields) = leg else {
                return Vec::new();
            };
            let Some((_, Value::List(stops))) = fields.first() else {
                return Vec::new();
            };
            stops
                .iter()
                .filter_map(|stop| match stop {
                    Value::Leaf(name) => Some(name.clone()),
                    _ => None,
                })
                .collect()
        })
        .collect()
}

/// The column `leg.stop` of a page, read back into trips one entry at a
/// time.
#[derive(Clone, Debug)]
pub struct Assemble {
    entries: Vec<Entry>,
    /// The entries the reader has taken.
    read: usize,
    /// The entry marked as the start of the second record.
    mark: Option<usize>,
    /// The mark was put on the right entry before the reader took it.
    called: bool,
}

impl Assemble {
    /// `page`: which of [`PAGES`].
    pub fn new(spec: &FigureSpec) -> Self {
        let page = usize::try_from(spec.whole("page", 0))
            .unwrap_or(0)
            .min(PAGES.len() - 1);
        let records: Vec<Value> = PAGES[page].iter().map(|legs| trip_of(legs)).collect();
        let entries = shredded(&stops_schema(), &records)
            .pop()
            .map(|c| c.entries)
            .unwrap_or_default();
        Self {
            entries,
            read: 0,
            mark: None,
            called: false,
        }
    }

    /// The trips the reader has built from the entries it has taken.
    fn built(&self) -> Vec<Vec<Vec<String>>> {
        let column = Column {
            path: "leg.stop".to_owned(),
            max_r: 2,
            max_d: 2,
            entries: self.entries[..self.read].to_vec(),
        };
        assemble(&stops_schema(), &[column])
            .iter()
            .map(legs_of)
            .collect()
    }

    /// Where the second record begins.
    fn second(&self) -> Option<usize> {
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.r == 0)
            .map(|(i, _)| i)
            .nth(1)
    }

    /// What the last entry taken told the reader: of its r, and of its d.
    fn said(&self) -> Option<(String, String)> {
        let entry = self.entries.get(self.read.checked_sub(1)?)?;
        let place = match entry.r {
            0 => "r = 0: a new record begins.",
            1 => "r = 1: a new leg of the same record.",
            _ => "r = 2: one more stop of the same leg.",
        };
        let depth = match (entry.d, &entry.value) {
            (0, _) => "d = 0: this record has no leg. No value is read.".to_owned(),
            (1, _) => "d = 1: the leg is there, a stop is not. No value is read.".to_owned(),
            (_, value) => format!(
                "d = 2: a stop is there. The next value is read: {}.",
                value.as_deref().unwrap_or("")
            ),
        };
        Some((place.to_owned(), depth))
    }

    /// What the mark is on, in a sentence.
    fn marked(&self) -> Option<String> {
        let at = self.mark?;
        let entry = self.entries.get(at)?;
        let n = at + 1;
        Some(if Some(at) == self.second() {
            format!(
                "Your mark is on entry {n}, where r = 0 for the second time: record 2 begins there."
            )
        } else if at == 0 {
            "Your mark is on entry 1, where record 1 begins.".to_owned()
        } else if entry.r == 0 {
            format!("Your mark is on entry {n}, where a later record begins, not the second.")
        } else {
            format!(
                "Your mark is on entry {n}, where r = {}: that is {}, not a new record.",
                entry.r,
                if entry.r == 1 {
                    "a new leg"
                } else {
                    "one more stop"
                }
            )
        })
    }
}

impl Figure for Assemble {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-mono lf-bold", "leg.stop");
        svg.text((8.0, 27.0), "lf-small lf-muted", "max r 2 · max d 2");
        svg.text((20.0, 42.0), "lf-mid lf-small lf-muted", "r");
        svg.text((44.0, 42.0), "lf-mid lf-small lf-muted", "d");
        svg.text((62.0, 42.0), "lf-small lf-muted", "value");
        for (i, entry) in self.entries.iter().enumerate() {
            let top = 48.0 + 20.0 * i as f64;
            let state = match i {
                i if i < self.read => "read",
                i if i == self.read => "next to be read",
                _ => "not read yet",
            };
            let label = format!(
                "Entry {}: r {}, d {}, {}; {state}. Press to mark it as the start of record 2.",
                i + 1,
                entry.r,
                entry.d,
                entry.value.as_deref().unwrap_or("no value")
            );
            svg.hit(&format!("entry:{i}"), &label, |s| {
                let class = match i {
                    i if i < self.read => "lf-soft",
                    i if i == self.read => "lf-bit lf-chosen",
                    _ => "lf-bit",
                };
                s.rect((4.0, top, 146.0, 18.0), 3.0, class);
                s.text(
                    (20.0, top + 13.0),
                    "lf-mid lf-small lf-mono",
                    &entry.r.to_string(),
                );
                s.text(
                    (44.0, top + 13.0),
                    "lf-mid lf-small lf-mono",
                    &entry.d.to_string(),
                );
                match &entry.value {
                    Some(value) => s.text((62.0, top + 13.0), "lf-small lf-mono", value),
                    None => s.text((62.0, top + 13.0), "lf-small lf-muted", "no value"),
                };
                if self.mark == Some(i) {
                    s.text(
                        (146.0, top + 13.0),
                        "lf-end lf-small lf-accent lf-bold",
                        "mark",
                    );
                }
            });
        }
        svg.text(
            (160.0, 14.0),
            "lf-small lf-muted",
            "what the reader has built",
        );
        // Each record is a heading and a line for each of its legs.
        let mut y = 22.0;
        for (k, legs) in self.built().iter().enumerate() {
            svg.text(
                (160.0, y + 11.0),
                "lf-small lf-muted",
                &format!("record {}", k + 1),
            );
            y += 15.0;
            if legs.is_empty() {
                svg.rect((168.0, y, 228.0, 16.0), 3.0, "lf-box lf-dash");
                svg.text((174.0, y + 12.0), "lf-small lf-muted", "no legs");
                y += 19.0;
            }
            for stops in legs {
                svg.rect((168.0, y, 228.0, 16.0), 3.0, "lf-c3");
                if stops.is_empty() {
                    svg.text((174.0, y + 12.0), "lf-small lf-muted", "leg, no stops");
                } else {
                    svg.text((174.0, y + 12.0), "lf-small lf-muted", "leg, stops:");
                }
                for (j, stop) in stops.iter().enumerate() {
                    svg.text(
                        (244.0 + 44.0 * j as f64, y + 12.0),
                        "lf-small lf-mono",
                        stop,
                    );
                }
                y += 19.0;
            }
            y += 3.0;
        }
        let (first, second) = self.said().unwrap_or_else(|| {
            (
                "The reader takes the entries from the top.".to_owned(),
                "Press an entry to mark where you think record 2 begins.".to_owned(),
            )
        });
        svg.text((200.0, 208.0), "lf-mid lf-small", &first);
        svg.text((200.0, 224.0), "lf-mid lf-small", &second);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button(
                "read",
                "Read the next entry",
                self.read < self.entries.len(),
            ),
            button("reset", "Start again", self.read > 0 || self.mark.is_some()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("entry:").and_then(|i| i.parse::<usize>().ok())
            && i < self.entries.len()
        {
            self.mark = Some(i);
            self.called = Some(i) == self.second() && self.read <= i;
        }
        match action.pressed() {
            Some("read") if self.read < self.entries.len() => self.read += 1,
            Some("reset") => {
                self.read = 0;
                self.mark = None;
                self.called = false;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let built = self.built();
        let legs: usize = built.iter().map(Vec::len).sum();
        let stops: usize = built.iter().flatten().map(Vec::len).sum();
        let mut out = format!(
            "The reader has taken {} of the {} entries of leg.stop and built {} with {} and {}.",
            self.read,
            self.entries.len(),
            counted(built.len(), "record", "records"),
            counted(legs, "leg", "legs"),
            counted(stops, "stop", "stops")
        );
        if let Some((place, depth)) = self.said() {
            out.push_str(&format!(" The last entry said: {place} {depth}"));
        }
        if let Some(marked) = self.marked() {
            out.push(' ');
            out.push_str(&marked);
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "called" => (want == "1") == self.called,
            "read" => want.parse() == Ok(self.read),
            "records" => want.parse() == Ok(self.built().len()),
            "done" => (want == "1") == (self.read == self.entries.len()),
            _ => false,
        })
    }
}

// A list column in the three-level form.

/// The two zones of each row, when the row holds a list of numbers.
const ZONES: [[u8; 2]; 4] = [[7, 8], [5, 6], [3, 4], [1, 2]];
/// What a row can be: null, an empty list, a list of one null, a list of
/// two numbers.
const KINDS: usize = 4;

/// Four rows of a nullable list of nullable integers, and the levels of
/// its one leaf column.
#[derive(Clone, Debug)]
pub struct Lists {
    /// What each row is, as an index below [`KINDS`].
    rows: [usize; 4],
}

impl Lists {
    /// `rows`: four digits, one for each row: 0 null, 1 an empty list,
    /// 2 a list of one null, 3 a list of two numbers.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut rows = [3, 1, 3, 1];
        for (slot, c) in rows.iter_mut().zip(spec.text("rows", "3131").chars()) {
            *slot = (c.to_digit(10).unwrap_or(0) as usize).min(KINDS - 1);
        }
        Self { rows }
    }

    /// A row as it is written in SQL or Python.
    fn shown(&self, row: usize) -> String {
        Self::kind_text(row, self.rows[row])
    }

    fn kind_text(row: usize, kind: usize) -> String {
        match kind {
            0 => "null".to_owned(),
            1 => "[ ]".to_owned(),
            2 => "[null]".to_owned(),
            _ => format!("[{}, {}]", ZONES[row][0], ZONES[row][1]),
        }
    }

    /// A row as a record of [`zones_schema`].
    fn record(&self, row: usize) -> Value {
        let element = |zone: Option<u8>| {
            let value = zone.map_or(Value::Null, |z| text(&z.to_string()));
            Value::Group(vec![("element", value)])
        };
        let list = |elements: Vec<Value>| Value::Group(vec![("list", Value::List(elements))]);
        let zones = match self.rows[row] {
            0 => Value::Null,
            1 => list(Vec::new()),
            2 => list(vec![element(None)]),
            _ => list(ZONES[row].iter().map(|z| element(Some(*z))).collect()),
        };
        Value::Group(vec![("zones", zones)])
    }

    /// The entries one row leaves in the column.
    fn entries(&self, row: usize) -> Vec<Entry> {
        shredded(&zones_schema(), &[self.record(row)])
            .pop()
            .map(|c| c.entries)
            .unwrap_or_default()
    }

    /// The whole column `zones.list.element`.
    fn column(&self) -> Column {
        let records: Vec<Value> = (0..4).map(|row| self.record(row)).collect();
        shredded(&zones_schema(), &records)
            .pop()
            .unwrap_or_else(|| Column {
                path: String::new(),
                max_r: 0,
                max_d: 0,
                entries: Vec::new(),
            })
    }
}

impl Figure for Lists {
    fn size(&self) -> (u32, u32) {
        (400, 308)
    }

    fn draw(&self) -> String {
        const SCHEMA: [(&str, &str); 5] = [
            (
                "optional group zones (LIST) {",
                "d ≥ 1: the list is not null",
            ),
            ("  repeated group list {", "d ≥ 2: it has an element"),
            (
                "    optional int32 element;",
                "d = 3: the element has a value",
            ),
            ("  }", ""),
            ("}", ""),
        ];
        let mut svg = Svg::new();
        for (k, (line, says)) in SCHEMA.iter().enumerate() {
            let y = 16.0 + 14.0 * k as f64;
            // The indent is drawn, not typed: SVG folds leading spaces.
            let indent = line.len() - line.trim_start().len();
            svg.text(
                (8.0 + 6.6 * indent as f64, y),
                "lf-small lf-mono",
                line.trim_start(),
            );
            if !says.is_empty() {
                svg.text((214.0, y), "lf-small lf-muted", says);
            }
        }
        for row in 0..4 {
            let top = 84.0 + 32.0 * row as f64;
            svg.text((4.0, top + 18.0), "lf-small", &format!("row {}", row + 1));
            let shown = self.shown(row);
            svg.hit(
                &format!("row:{row}"),
                &format!("Row {} is {shown}. Press to change it.", row + 1),
                |s| {
                    s.rect((40.0, top, 84.0, 28.0), 5.0, "lf-bit");
                    s.text((82.0, top + 18.0), "lf-mid lf-small lf-mono", &shown);
                },
            );
            for (j, entry) in self.entries(row).iter().enumerate() {
                let x = 132.0 + 134.0 * j as f64;
                svg.rect(
                    (x, top, 130.0, 28.0),
                    5.0,
                    if entry.value.is_some() {
                        "lf-c2"
                    } else {
                        "lf-box lf-dash"
                    },
                );
                svg.text(
                    (x + 8.0, top + 18.0),
                    "lf-small lf-mono",
                    &format!("r {} d {}", entry.r, entry.d),
                );
                match &entry.value {
                    Some(value) => svg.text((x + 66.0, top + 18.0), "lf-small lf-mono", value),
                    None => svg.text((x + 66.0, top + 18.0), "lf-small lf-muted", "no value"),
                };
            }
        }
        let column = self.column();
        let r: Vec<u8> = column.r().collect();
        let d: Vec<u8> = column.d().collect();
        let streams = [
            ("repetition levels, 1 bit each", &r, column.max_r, 226.0),
            ("definition levels, 2 bits each", &d, column.max_d, 262.0),
        ];
        for (name, levels, max, y) in streams {
            svg.text((4.0, y), "lf-small lf-muted", name);
            svg.text((396.0, y), "lf-end lf-small lf-muted", "bytes in the page");
            svg.text((4.0, y + 15.0), "lf-mono", &spaced(levels.iter().copied()));
            svg.text(
                (396.0, y + 15.0),
                "lf-end lf-mono",
                &hex(&level_bytes(levels, max)),
            );
        }
        let values: Vec<&str> = column
            .entries
            .iter()
            .filter_map(|e| e.value.as_deref())
            .collect();
        let stored = if values.is_empty() {
            "no value stored".to_owned()
        } else {
            format!(
                "{} stored: {}",
                counted(values.len(), "value", "values"),
                values.join(" ")
            )
        };
        svg.text((4.0, 298.0), "lf-small", &stored);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        const IDS: [&str; 4] = ["row0", "row1", "row2", "row3"];
        (0..4)
            .map(|row| {
                let options: Vec<String> = (0..KINDS).map(|k| Self::kind_text(row, k)).collect();
                let options: Vec<&str> = options.iter().map(String::as_str).collect();
                pick(
                    IDS[row],
                    &format!("Row {}", row + 1),
                    &options,
                    self.rows[row],
                )
            })
            .collect()
    }

    fn act(&mut self, action: &Action) {
        if let Some(row) = action.hit("row:").and_then(|r| r.parse::<usize>().ok())
            && row < 4
        {
            self.rows[row] = (self.rows[row] + 1) % KINDS;
        }
        for (row, id) in ["row0", "row1", "row2", "row3"].iter().enumerate() {
            if let Some(kind) = action.picked(id) {
                self.rows[row] = kind.min(KINDS - 1);
            }
        }
    }

    fn readout(&self) -> String {
        let column = self.column();
        let rows: Vec<String> = (0..4).map(|row| self.shown(row)).collect();
        let r: Vec<u8> = column.r().collect();
        let d: Vec<u8> = column.d().collect();
        format!(
            "The four rows are {}. The column zones.list.element holds {} with r = {} and d = {}, and {}; the levels take {} and {} in the page.",
            rows.join(", "),
            counted(column.entries.len(), "entry", "entries"),
            spaced(column.r()),
            spaced(column.d()),
            counted(column.values(), "value", "values"),
            counted(level_bytes(&r, column.max_r).len(), "byte", "bytes"),
            counted(level_bytes(&d, column.max_d).len(), "byte", "bytes")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let column = self.column();
        all_wanted(goal, |key, want| match key {
            "d" => want == digits(column.d()),
            "r" => want == digits(column.r()),
            "values" => want.parse() == Ok(column.values()),
            "entries" => want.parse() == Ok(column.entries.len()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("formats.nested.{key}");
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

    /// Every word of the lesson that he reads: text, prompts and
    /// explanations.
    fn words(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|step| match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{}\n{}\n{}", q.prompt, q.explain, q.hint),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The entries of a column as (value, r, d), the order of the Dremel
    /// paper's Figure 3.
    fn listed(column: &Column) -> Vec<(Option<&str>, u8, u8)> {
        column
            .entries
            .iter()
            .map(|e| (e.value.as_deref(), e.r, e.d))
            .collect()
    }

    /// Hybrid bytes read back into `count` levels of `width` bits.
    fn decoded(bytes: &[u8], width: u32, count: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let mut header = 0_u64;
            let mut shift = 0;
            loop {
                let byte = bytes[at];
                at += 1;
                header |= u64::from(byte & 0x7F) << shift;
                shift += 7;
                if byte & 0x80 == 0 {
                    break;
                }
            }
            if header & 1 == 0 {
                out.extend(std::iter::repeat_n(bytes[at], (header >> 1) as usize));
                at += 1;
            } else {
                let values = (header >> 1) as usize * 8;
                for i in 0..values {
                    let mut level = 0_u8;
                    for bit in 0..width as usize {
                        let place = i * width as usize + bit;
                        level |= (bytes[at + place / 8] >> (place % 8) & 1) << bit;
                    }
                    out.push(level);
                }
                at += (values * width as usize).div_ceil(8);
            }
        }
        out.truncate(count);
        out
    }

    #[test]
    fn levels_are_packed_as_the_specification_says() {
        // Encodings.md: the numbers 0 to 7 at 3 bits are 88 C6 FA.
        let run = Run::Packed {
            levels: (0..8).collect(),
            real: 8,
        };
        assert_eq!(run.bytes(3), [0x03, 0x88, 0xC6, 0xFA]);
        assert_eq!(varint(300), [0xAC, 0x02]);
        assert_eq!(
            [0, 1, 2, 3, 4, 7, 255].map(bit_width),
            [0, 1, 2, 2, 3, 3, 8]
        );
        // The specification's column of 1000 nulls, and the lesson's
        // million.
        assert_eq!(hex(&level_bytes(&[0; 1000], 1)), "D0 0F 00");
        let million = level_bytes(&vec![0; 1_000_000], 1);
        assert_eq!(hex(&million), "80 89 7A 00");
        let lesson = nested();
        assert_eq!(asked(&lesson, "millionnulls"), million.len() as f64);
        assert!(words(&lesson).contains("`80 89 7A`") && words(&lesson).contains("`D0 0F`"));
        assert_eq!(u64::BITS - 2_000_000_u64.leading_zeros(), 21);
        assert_eq!(varint(2_000_000).len(), 21_usize.div_ceil(7));
        // A required column writes no levels.
        assert!(level_bytes(&[0; 16], 0).is_empty());
    }

    #[test]
    fn the_hybrid_follows_parquet_java_and_reads_back() {
        // Sixteen equal levels are one run; eight and eight are two; a
        // mix is two bit-packed groups.
        assert_eq!(
            hybrid(&[1; 16]),
            [Run::Repeat {
                level: 1,
                count: 16
            }]
        );
        let halves: Vec<u8> = (0..16).map(|i| u8::from(i >= 8)).collect();
        assert_eq!(hex(&level_bytes(&halves, 1)), "10 00 10 01");
        // Three mixed levels and thirteen equal ones: the first eight are
        // packed, and only the last eight make a run.
        let mut tail = vec![0, 1, 0];
        tail.extend([1; 13]);
        assert_eq!(hex(&level_bytes(&tail, 1)), "03 FA 10 01");
        // Fewer than eight at the end are padded with zeros.
        assert_eq!(hex(&level_bytes(&[1, 1, 1], 1)), "03 07");
        assert_eq!(hex(&level_bytes(&[0, 1, 2, 3, 3], 2)), "03 E4 03");
        // Every pattern of sixteen one-bit levels reads back, in 2 to 4
        // bytes.
        for pattern in 0..=u16::MAX {
            let levels: Vec<u8> = (0..16).map(|i| (pattern >> i & 1) as u8).collect();
            let bytes = level_bytes(&levels, 1);
            assert_eq!(decoded(&bytes, 1, 16), levels, "{pattern:016b}");
            assert!((2..=4).contains(&bytes.len()), "{pattern:016b}");
        }
        // Longer streams of wider levels read back too, across the limit
        // of 63 groups in one bit-packed run.
        let mut state = 7_u32;
        let mut long = Vec::new();
        for i in 0..5000 {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let level = (state >> 16) as u8 & 3;
            // Some long runs among the noise.
            long.push(if (i / 100) % 3 == 0 { 2 } else { level });
        }
        assert_eq!(decoded(&level_bytes(&long, 3), 2, long.len()), long);
        let noise: Vec<u8> = (0..1000_u32).map(|i| (i % 4) as u8).collect();
        let runs = hybrid(&noise);
        assert!(runs.len() >= 2, "a bit-packed run holds 63 groups at most");
        assert_eq!(decoded(&level_bytes(&noise, 3), 2, noise.len()), noise);
    }

    /// The schema of the Dremel paper's Figure 2.
    fn document() -> Vec<Field> {
        vec![
            leaf("DocId", Rep::Required),
            group(
                "Links",
                Rep::Optional,
                vec![
                    leaf("Backward", Rep::Repeated),
                    leaf("Forward", Rep::Repeated),
                ],
            ),
            group(
                "Name",
                Rep::Repeated,
                vec![
                    group(
                        "Language",
                        Rep::Repeated,
                        vec![leaf("Code", Rep::Required), leaf("Country", Rep::Optional)],
                    ),
                    leaf("Url", Rep::Optional),
                ],
            ),
        ]
    }

    fn strings(values: &[&str]) -> Value {
        Value::List(values.iter().map(|v| text(v)).collect())
    }

    /// A `Name` of the paper's records.
    fn name(languages: &[(&str, Option<&str>)], url: Option<&str>) -> Value {
        let languages = languages
            .iter()
            .map(|(code, country)| {
                Value::Group(vec![
                    ("Code", text(code)),
                    ("Country", country.map_or(Value::Null, text)),
                ])
            })
            .collect();
        Value::Group(vec![
            ("Language", Value::List(languages)),
            ("Url", url.map_or(Value::Null, text)),
        ])
    }

    /// The records r1 and r2 of the paper's Figure 2.
    fn documents() -> Vec<Value> {
        let r1 = Value::Group(vec![
            ("DocId", text("10")),
            (
                "Links",
                Value::Group(vec![
                    ("Backward", strings(&[])),
                    ("Forward", strings(&["20", "40", "60"])),
                ]),
            ),
            (
                "Name",
                Value::List(vec![
                    name(&[("en-us", Some("us")), ("en", None)], Some("http://A")),
                    name(&[], Some("http://B")),
                    name(&[("en-gb", Some("gb"))], None),
                ]),
            ),
        ]);
        let r2 = Value::Group(vec![
            ("DocId", text("20")),
            (
                "Links",
                Value::Group(vec![
                    ("Backward", strings(&["10", "30"])),
                    ("Forward", strings(&["80"])),
                ]),
            ),
            ("Name", Value::List(vec![name(&[], Some("http://C"))])),
        ]);
        vec![r1, r2]
    }

    #[test]
    fn the_shredder_gives_the_columns_of_the_dremel_paper() {
        let schema = document();
        let records = documents();
        let columns = shredded(&schema, &records);
        let column = |path: &str| {
            columns
                .iter()
                .find(|c| c.path == path)
                .unwrap_or_else(|| panic!("no column {path}"))
        };
        let maxima: Vec<(&str, u8, u8)> = columns
            .iter()
            .map(|c| (c.path.as_str(), c.max_r, c.max_d))
            .collect();
        assert_eq!(
            maxima,
            [
                ("DocId", 0, 0),
                ("Links.Backward", 1, 2),
                ("Links.Forward", 1, 2),
                ("Name.Language.Code", 2, 2),
                ("Name.Language.Country", 2, 3),
                ("Name.Url", 1, 2),
            ]
        );
        // Figure 3 of the paper, column by column: value, r, d.
        assert_eq!(
            listed(column("DocId")),
            [(Some("10"), 0, 0), (Some("20"), 0, 0)]
        );
        assert_eq!(
            listed(column("Name.Url")),
            [
                (Some("http://A"), 0, 2),
                (Some("http://B"), 1, 2),
                (None, 1, 1),
                (Some("http://C"), 0, 2),
            ]
        );
        assert_eq!(
            listed(column("Links.Forward")),
            [
                (Some("20"), 0, 2),
                (Some("40"), 1, 2),
                (Some("60"), 1, 2),
                (Some("80"), 0, 2),
            ]
        );
        assert_eq!(
            listed(column("Links.Backward")),
            [(None, 0, 1), (Some("10"), 0, 2), (Some("30"), 1, 2)]
        );
        assert_eq!(
            listed(column("Name.Language.Code")),
            [
                (Some("en-us"), 0, 2),
                (Some("en"), 2, 2),
                (None, 1, 1),
                (Some("en-gb"), 1, 2),
                (None, 0, 1),
            ]
        );
        assert_eq!(
            listed(column("Name.Language.Country")),
            [
                (Some("us"), 0, 3),
                (None, 2, 2),
                (None, 1, 1),
                (Some("gb"), 1, 3),
                (None, 0, 1),
            ]
        );
        // And the columns give the records back.
        assert_eq!(assemble(&schema, &columns), records);
        // A record without Links at all: d = 0 in both of its columns.
        let bare = Value::Group(vec![
            ("DocId", text("30")),
            ("Links", Value::Null),
            ("Name", Value::List(Vec::new())),
        ]);
        let columns = shredded(&schema, std::slice::from_ref(&bare));
        assert!(
            columns
                .iter()
                .all(|c| c.entries.len() == 1 && c.entries[0].r == 0 && c.entries[0].d == 0)
        );
        assert_eq!(assemble(&schema, &columns), [bare]);
    }

    #[test]
    fn lists_and_maps_have_the_levels_of_the_specification() {
        // LogicalTypes.md, the three-level LIST: a nullable list of
        // nullable elements tells four cases apart.
        let schema = zones_schema();
        let maxima: Vec<(String, u8, u8)> = columns(&schema)
            .into_iter()
            .map(|c| (c.path, c.max_r, c.max_d))
            .collect();
        assert_eq!(maxima, [("zones.list.element".to_owned(), 1, 3)]);
        let lists = Lists::new(&fig("lvl-list").set("rows", "0123"));
        let column = lists.column();
        assert_eq!(digits(column.d()), "01233");
        assert_eq!(digits(column.r()), "00001");
        assert_eq!(column.values(), 2);
        let records: Vec<Value> = (0..4).map(|row| lists.record(row)).collect();
        assert_eq!(
            assemble(&schema, std::slice::from_ref(&column)),
            records,
            "null, empty and a null element each come back as they were"
        );
        // A list that is never null of elements that are never null.
        let strict = vec![group(
            "zones",
            Rep::Required,
            vec![group(
                "list",
                Rep::Repeated,
                vec![leaf("element", Rep::Required)],
            )],
        )];
        assert_eq!(columns(&strict)[0].max_d, 1);
        // The MAP of the lesson.
        let map = vec![group(
            "fares",
            Rep::Optional,
            vec![group(
                "key_value",
                Rep::Repeated,
                vec![leaf("key", Rep::Required), leaf("value", Rep::Optional)],
            )],
        )];
        let maxima: Vec<(String, u8, u8)> = columns(&map)
            .into_iter()
            .map(|c| (c.path, c.max_r, c.max_d))
            .collect();
        assert_eq!(
            maxima,
            [
                ("fares.key_value.key".to_owned(), 1, 2),
                ("fares.key_value.value".to_owned(), 1, 3),
            ]
        );
        // The path of the question on maximum levels.
        let contact = vec![group(
            "contact",
            Rep::Optional,
            vec![group(
                "phone",
                Rep::Repeated,
                vec![group(
                    "number",
                    Rep::Required,
                    vec![leaf("extension", Rep::Optional)],
                )],
            )],
        )];
        let column = &columns(&contact)[0];
        assert_eq!(column.path, "contact.phone.number.extension");
        let lesson = nested();
        assert_eq!(asked(&lesson, "maxd"), f64::from(column.max_d));
        assert_eq!(column.max_r, 1);
        // The bits of the question on what levels cost.
        let zones = &columns(&schema)[0];
        let bits = bit_width(zones.max_d) + bit_width(zones.max_r);
        assert_eq!(bits, 3);
        let megabytes = 8_000_000.0 * f64::from(bits) / 8.0 / 1e6;
        assert_eq!(asked(&lesson, "levelbits"), megabytes);
        assert_eq!(bit_width(7) * 2, 6);
    }

    #[test]
    fn the_worked_trip_is_what_the_shredder_writes() {
        let lesson = nested();
        let said = words(&lesson);
        let schema = trip_schema();
        let maxima: Vec<(String, u8, u8)> = columns(&schema)
            .into_iter()
            .map(|c| (c.path, c.max_r, c.max_d))
            .collect();
        assert_eq!(
            maxima,
            [
                ("trip_id".to_owned(), 0, 0),
                ("card.type".to_owned(), 0, 1),
                ("card.discount".to_owned(), 0, 2),
                ("leg.line".to_owned(), 1, 1),
                ("leg.stop".to_owned(), 2, 2),
            ]
        );
        // The figure starts on the trip of the text.
        let trip = Shred::new(&fig("lvl-shred"));
        let columns = shredded(&schema, &[trip.record()]);
        let mut table = vec!["column          r  d  value".to_owned()];
        for column in &columns {
            for entry in &column.entries {
                let level = |max: u8, level: u8| {
                    if max == 0 {
                        "-".to_owned()
                    } else {
                        level.to_string()
                    }
                };
                table.push(format!(
                    "{:<16}{}  {}  {}",
                    column.path,
                    level(column.max_r, entry.r),
                    level(column.max_d, entry.d),
                    entry.value.as_deref().unwrap_or("(none)")
                ));
            }
        }
        assert_eq!(table.len(), 9);
        assert!(said.contains(&table.join("\n")), "{}", table.join("\n"));
        assert_eq!(assemble(&schema, &columns), [trip.record()]);
        // What pyarrow would print for the file of the text: a trip_id
        // that is not nullable, a nullable card, the list of zones.
        let mut file = trip_schema();
        file.truncate(2);
        file.extend(zones_schema());
        let printed: Vec<String> = super::columns(&file)
            .iter()
            .map(|c| format!("{} {} {}", c.path, c.max_r, c.max_d))
            .collect();
        assert!(said.contains(&printed.join("\n")), "{}", printed.join("\n"));
    }

    #[test]
    fn every_trip_of_the_figure_comes_back_from_its_columns() {
        let schema = trip_schema();
        for state in 0_u32..1 << 14 {
            let on = |bit: u32| state >> bit & 1 == 1;
            let mut trip = Shred::new(&fig("lvl-shred"));
            trip.card = on(0);
            trip.discount = on(1);
            for k in 0..3 {
                trip.legs[k] = on(2 + k as u32);
                for j in 0..3 {
                    trip.stops[k][j] = on(5 + 3 * k as u32 + j as u32);
                }
            }
            let record = trip.record();
            let columns = shredded(&schema, std::slice::from_ref(&record));
            assert_eq!(assemble(&schema, &columns), [record], "{state:014b}");
            // Every column holds at least one entry, and its first begins
            // the record.
            for column in &columns {
                assert_eq!(column.entries[0].r, 0, "{}", column.path);
                assert!(
                    column
                        .entries
                        .iter()
                        .all(|e| e.value.is_some() == (e.d == column.max_d))
                );
            }
            // In the three columns of legs the entries without a value
            // are the missing things: no leg, or a leg without stops.
            let stop = trip.column("leg.stop");
            let stops: usize = (0..3)
                .filter(|k| trip.legs[*k])
                .map(|k| trip.stops[k].iter().filter(|s| **s).count())
                .sum();
            assert_eq!(stop.values(), stops);
            assert_eq!(
                stop.r().filter(|r| *r <= 1).count(),
                trip.leg_count().max(1)
            );
        }
    }

    #[test]
    fn the_flat_column_counts_values_and_level_bytes() {
        let mut f = Flat::new(&fig("lvl-flat"));
        assert!(f.reached("values=3&level_bytes=3&runs=1"));
        assert_eq!(hex(&f.bytes()), "05 04 22");
        let told = f.readout();
        assert!(told.contains("3 of the 16 rows") && told.contains("3 values"));
        // dog, dog and refund: three lengths of 4 bytes and 12 letters.
        assert_eq!(f.value_bytes(), 3 * 4 + 3 + 3 + 6);
        assert!(told.contains("24 bytes as PLAIN") && told.contains("3 bytes: 05 04 22"));
        let drawn = f.draw();
        assert_eq!(drawn.matches("data-hit=\"row:").count(), 16);
        assert_eq!(drawn.matches(">null<").count(), 13);
        assert!(
            drawn.contains("bit-packed: 16 levels") && drawn.contains("05 = (2 &lt;&lt; 1) | 1")
        );
        assert!(drawn.contains("3 values stored, 3 bytes of levels"));
        // The goal: null the three notes, and one run says it all.
        let lesson = nested();
        let (mut g, goal) = goal(&lesson, "twobytes");
        assert!(!g.reached(&goal));
        for row in [2, 9] {
            g.act(&hit(&format!("row:{row}")));
            assert!(!g.reached(&goal));
        }
        g.act(&hit("row:13"));
        assert!(g.reached(&goal));
        assert!(g.readout().contains("a run in 2 bytes: 20 00"));
        assert!(g.draw().contains("a run: 16 × level 0"));
        // Or fill every row.
        g.act(&press("swap"));
        assert!(g.reached(&goal) && g.reached("values=16"));
        assert!(g.readout().contains("20 01"));
        // Eight and eight: two runs, 4 bytes, the dearest sixteen rows.
        f.act(&hit("row:2"));
        for row in 8..16 {
            if !f.present[row] {
                f.act(&hit(&format!("row:{row}")));
            }
        }
        assert!(f.reached("level_bytes=4&runs=2&values=8"));
        assert!(f.readout().contains("two runs in 4 bytes: 10 00 10 01"));
        assert!(f.draw().contains("10 = 8 &lt;&lt; 1, then the level"));
        // A row outside the column changes nothing.
        f.act(&hit("row:16"));
        assert!(f.reached("values=8"));
        // The numbers of the text.
        let said = words(&lesson);
        assert!(said.contains("`20 00`") && said.contains("`20 01`") && said.contains("`05`"));
        assert!(said.contains("30 000 values") && said.contains("125 000 bytes"));
        assert_eq!(1_000_000 * 3 / 100, 30_000);
        assert_eq!(1_000_000 / 8, 125_000);
    }

    #[test]
    fn the_shredder_figure_edits_and_reaches_its_goal() {
        let mut f = Shred::new(&fig("lvl-shred"));
        assert!(f.reached(
            "discount_d=1&line_r=01&line_d=11&stop_r=021&stop_d=221&stop_entries=3&stop_values=2&legs=2"
        ));
        let told = f.readout();
        assert!(told.contains("a card without a discount and 2 legs"));
        assert!(told.contains(
            "leg.stop holds r = 0 2 1 and d = 2 2 1, which is 3 entries, 2 with a value"
        ));
        let drawn = f.draw();
        for id in ["card", "discount", "leg:0", "leg:2", "stop:0:2", "stop:1:0"] {
            assert!(drawn.contains(&format!("data-hit=\"{id}\"")), "{id}");
        }
        // The third leg is away, so its stops cannot be pressed.
        assert!(!drawn.contains("data-hit=\"stop:2:0\""));
        assert_eq!(drawn.matches("no value").count(), 2);
        for path in SHOWN {
            assert!(drawn.contains(path));
        }
        f.act(&hit("stop:2:0"));
        assert!(
            f.reached("stop_r=021"),
            "a stop of a missing leg is not there"
        );
        // No card: the discount's column says d = 0, and it cannot be
        // pressed.
        f.act(&hit("card"));
        assert!(f.reached("discount_d=0"));
        f.act(&hit("discount"));
        f.act(&hit("card"));
        assert!(f.reached("discount_d=1"));
        f.act(&hit("discount"));
        assert!(f.reached("discount_d=2"));
        assert!(f.readout().contains("a card with a discount"));
        // No legs at all: one entry without a value in both columns.
        f.act(&hit("leg:0"));
        f.act(&hit("leg:1"));
        assert!(f.reached("legs=0&line_r=0&line_d=0&stop_r=0&stop_d=0&stop_values=0"));
        assert!(f.readout().contains("0 legs"));
        // One leg back with its stops removed: d = 1.
        f.act(&hit("leg:1"));
        assert!(f.reached("stop_r=0&stop_d=1&line_d=1"));
        // The goal, from a trip with everything switched on.
        let lesson = nested();
        let (mut g, goal) = goal(&lesson, "levels");
        assert!(g.reached("stop_r=022122122&stop_d=222222222"));
        assert!(!g.reached(&goal));
        // The tempting move: remove the second leg.
        g.act(&hit("stop:0:2"));
        g.act(&hit("leg:1"));
        g.act(&hit("stop:2:1"));
        g.act(&hit("stop:2:2"));
        assert!(g.reached("stop_r=021&stop_d=222"));
        assert!(!g.reached(&goal));
        g.act(&hit("leg:1"));
        for stop in ["stop:1:0", "stop:1:1", "stop:1:2"] {
            assert!(!g.reached(&goal));
            g.act(&hit(stop));
        }
        assert!(g.reached(&goal), "{}", g.readout());
        // The choice before it: no leg leaves one entry, r 0 and d 0.
        let Answer::Choice { options, correct } = &question(&lesson, "nolegs").answer else {
            panic!("nolegs is a choice");
        };
        assert!(options[*correct].contains("r = 0, d = 0"));
    }

    #[test]
    fn the_reader_builds_records_and_takes_a_call() {
        let mut f = Assemble::new(&fig("lvl-assemble"));
        assert_eq!(digits(f.entries.iter().map(|e| e.r)), "0210012");
        assert_eq!(digits(f.entries.iter().map(|e| e.d)), "2220122");
        assert!(f.draw().contains("Press an entry to mark"));
        assert!(f.reached("read=0&records=0&called=0&done=0"));
        f.act(&press("read"));
        f.act(&press("read"));
        assert!(
            f.readout()
                .contains("built 1 record with 1 leg and 2 stops")
        );
        assert!(
            f.readout()
                .contains("r = 2: one more stop of the same leg.")
        );
        assert!(f.draw().contains("The next value is read: Ht."));
        f.act(&press("read"));
        f.act(&press("read"));
        assert!(f.reached("records=2"));
        assert!(f.draw().contains("no legs") && f.readout().contains("d = 0"));
        while f
            .controls()
            .iter()
            .any(|c| matches!(c, Control::Button { id: "read", enabled, .. } if *enabled))
        {
            f.act(&press("read"));
        }
        assert!(f.reached("done=1&records=3&read=7"));
        assert_eq!(f.built(), {
            let page: Vec<Vec<Vec<String>>> = PAGES[0]
                .iter()
                .map(|legs| {
                    legs.iter()
                        .map(|stops| stops.iter().map(|s| (*s).to_owned()).collect())
                        .collect()
                })
                .collect();
            page
        });
        assert!(f.draw().contains("no stops") && f.draw().contains("record 3"));
        // Marking after the fact is not a call.
        f.act(&hit("entry:3"));
        assert!(f.reached("called=0"));
        f.act(&press("reset"));
        assert!(f.reached("read=0&records=0"));
        f.act(&hit("entry:3"));
        assert!(f.reached("called=1"));
        // The goal's page: the second record begins at the fifth entry.
        let lesson = nested();
        let (mut g, goal) = goal(&lesson, "second");
        assert!(!g.reached(&goal));
        g.act(&hit("entry:1"));
        assert!(!g.reached(&goal));
        assert!(
            g.readout()
                .contains("entry 2, where r = 1: that is a new leg")
        );
        g.act(&hit("entry:5"));
        assert!(!g.reached(&goal));
        assert!(g.readout().contains("a later record begins"));
        g.act(&hit("entry:0"));
        assert!(g.readout().contains("where record 1 begins"));
        g.act(&press("read"));
        g.act(&hit("entry:4"));
        assert!(g.reached(&goal));
        assert!(g.readout().contains("entry 5") && g.draw().contains(">mark<"));
        assert!(question(&lesson, "second").explain.contains("fifth entry"));
        // Read past it: the call stands, and the page ends in a third
        // record whose one leg has no stop.
        for _ in 0..6 {
            g.act(&press("read"));
        }
        assert!(g.reached("called=1&done=1&records=3"));
        assert_eq!(
            digits(
                Assemble::new(&fig("lvl-assemble").set("page", 1))
                    .entries
                    .iter()
                    .map(|e| e.r)
            ),
            "011200"
        );
        // A page that does not exist is the last one.
        let far = Assemble::new(&fig("lvl-assemble").set("page", 9));
        assert_eq!(far.entries.len(), 6);
    }

    #[test]
    fn the_page_of_the_legs_question_holds_six_legs() {
        let trips: [&[&[&str]]; 4] = [
            &[&["a", "b"], &["c", "d", "e"]],
            &[],
            &[&[], &["f"], &[]],
            &[&["g", "h"]],
        ];
        let records: Vec<Value> = trips.iter().map(|legs| trip_of(legs)).collect();
        let columns = shredded(&stops_schema(), &records);
        let column = &columns[0];
        let lesson = nested();
        let prompt = &question(&lesson, "legs").prompt;
        assert!(
            prompt.contains(&format!("r  {}", spaced(column.r()))),
            "{}",
            spaced(column.r())
        );
        assert!(
            prompt.contains(&format!("d  {}", spaced(column.d()))),
            "{}",
            spaced(column.d())
        );
        assert_eq!(column.entries.len(), 11);
        let legs: usize = assemble(&stops_schema(), &columns)
            .iter()
            .map(|r| legs_of(r).len())
            .sum();
        assert_eq!(asked(&lesson, "legs"), legs as f64);
        // The rule of the explanation.
        let starts = column.entries.iter().filter(|e| e.r <= 1).count();
        let none = column.entries.iter().filter(|e| e.d == 0).count();
        assert_eq!((starts, none, starts - none), (7, 1, 6));
        assert_eq!(column.r().filter(|r| *r == 0).count(), 4);
        assert_eq!(column.values(), 8);
    }

    #[test]
    fn the_list_figure_shows_levels_and_reaches_its_goal() {
        let mut f = Lists::new(&fig("lvl-list"));
        assert!(f.reached("d=331331&r=010010&values=4&entries=6"));
        let told = f.readout();
        assert!(told.contains("[7, 8], [ ], [3, 4], [ ]"));
        assert!(told.contains("6 entries with r = 0 1 0 0 1 0 and d = 3 3 1 3 3 1, and 4 values"));
        let drawn = f.draw();
        assert!(drawn.contains("optional group zones (LIST) {"));
        assert!(drawn.contains("4 values stored: 7 8 3 4"));
        assert_eq!(drawn.matches("data-hit=\"row:").count(), 4);
        assert_eq!(drawn.matches("no value").count(), 2);
        // The bytes drawn are the hybrid's.
        assert!(drawn.contains(&hex(&level_bytes(&[0, 1, 0, 0, 1, 0], 1))));
        assert!(drawn.contains(&hex(&level_bytes(&[3, 3, 1, 3, 3, 1], 3))));
        // A press steps a row through its four kinds.
        f.act(&hit("row:1"));
        assert_eq!(f.shown(1), "[null]");
        f.act(&hit("row:1"));
        assert_eq!(f.shown(1), "[5, 6]");
        f.act(&hit("row:1"));
        assert_eq!(f.shown(1), "null");
        assert_eq!(f.controls().len(), 4);
        // The goal, with the controls.
        let lesson = nested();
        let (mut g, goal) = goal(&lesson, "fourlevels");
        assert!(g.reached("d=33333333&r=01010101&values=8"));
        assert!(!g.reached(&goal));
        for (row, kind) in [("row0", 0), ("row1", 1), ("row2", 2)] {
            assert!(!g.reached(&goal));
            g.act(&Action::Pick(row.to_owned(), kind));
        }
        assert!(g.reached(&goal) && g.reached("r=00001&values=2&entries=5"));
        assert!(g.draw().contains("2 values stored: 1 2"));
        assert!(g.draw().contains("03 E4 03"));
        // Four nulls: no value, and the levels still say four rows.
        for row in 0..4 {
            g.act(&Action::Pick(format!("row{row}"), 0));
        }
        assert!(g.reached("d=0000&r=0000&values=0"));
        assert!(g.draw().contains("no value stored"));
    }

    /// Every figure of the lesson in the states worth looking at.
    fn states() -> Vec<(String, Box<dyn Figure>)> {
        let mut all: Vec<(String, Box<dyn Figure>)> = Vec::new();
        for rows in [
            "0010000001000100",
            "0000000000000000",
            "1111111111111111",
            "0000000011111111",
            "0101111111111111",
            "1000000000000000",
        ] {
            let flat = Flat::new(&fig("lvl-flat").set("rows", rows));
            all.push((format!("flat {rows}"), Box::new(flat)));
        }
        for legs in [
            "110-000-x",
            "111-111-111",
            "x-x-x",
            "000-000-000",
            "101-x-010",
        ] {
            for (card, discount) in [(1, 1), (1, 0), (0, 0)] {
                let spec = fig("lvl-shred")
                    .set("legs", legs)
                    .set("card", card)
                    .set("discount", discount);
                all.push((
                    format!("shred {legs} {card} {discount}"),
                    Box::new(Shred::new(&spec)),
                ));
            }
        }
        for page in 0..PAGES.len() {
            let mut reader = Assemble::new(&fig("lvl-assemble").set("page", page));
            for read in 0..=reader.entries.len() {
                for mark in 0..reader.entries.len() {
                    let mut marked = reader.clone();
                    marked.act(&hit(&format!("entry:{mark}")));
                    all.push((format!("assemble {page} {read} {mark}"), Box::new(marked)));
                }
                reader.act(&press("read"));
            }
        }
        for state in 0..KINDS.pow(4) {
            let rows: String = (0..4_u32)
                .map(|row| (state / KINDS.pow(row) % KINDS).to_string())
                .collect();
            let lists = Lists::new(&fig("lvl-list").set("rows", &rows));
            all.push((format!("list {rows}"), Box::new(lists)));
        }
        all
    }

    /// A value of `name="…"` in a tag.
    fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let rest = tag.split_once(&format!("{name}=\""))?.1;
        rest.split_once('"').map(|(value, _)| value)
    }

    /// The texts of a drawing: where each starts and ends by a generous
    /// guess at the widths of its glyphs, its baseline, its size and its
    /// words.
    fn texts(drawing: &str) -> Vec<(f64, f64, f64, f64, String)> {
        drawing
            .split("<text ")
            .skip(1)
            .filter_map(|rest| {
                let (tag, rest) = rest.split_once('>')?;
                let body = rest
                    .split_once("</text>")?
                    .0
                    .replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"");
                let x: f64 = attribute(tag, "x")?.parse().ok()?;
                let y: f64 = attribute(tag, "y")?.parse().ok()?;
                let class = attribute(tag, "class")?;
                let size = if class.contains("lf-small") {
                    11.0
                } else if class.contains("lf-big") {
                    17.0
                } else {
                    13.0
                };
                let glyph = if class.contains("lf-mono") {
                    0.6
                } else if class.contains("lf-big") || class.contains("lf-bold") {
                    0.56
                } else {
                    0.52
                };
                let width = body.chars().count() as f64 * size * glyph;
                let (left, right) = if class.contains("lf-mid") {
                    (x - width / 2.0, x + width / 2.0)
                } else if class.contains("lf-end") {
                    (x - width, x)
                } else {
                    (x, x + width)
                };
                Some((left, right, y, size, body))
            })
            .collect()
    }

    /// The boxes of a drawing: left, top, width, height.
    fn boxes(drawing: &str) -> Vec<(f64, f64, f64, f64)> {
        drawing
            .split("<rect ")
            .skip(1)
            .filter_map(|rest| {
                let tag = rest.split_once("/>")?.0;
                let number = |name| attribute(tag, name)?.parse::<f64>().ok();
                Some((
                    number("x")?,
                    number("y")?,
                    number("width")?,
                    number("height")?,
                ))
            })
            .collect()
    }

    /// What the tests can see of a drawing's looks: no text leaves the
    /// figure, runs out of the box it is in or lies over another, in any
    /// state, and nothing is smaller than `lf-small`.
    #[test]
    fn no_text_leaves_its_place() {
        let mut wrong = std::collections::BTreeSet::new();
        for (name, figure) in states() {
            let (width, height) = figure.size();
            assert!(width <= 400 && height <= 340, "{name}");
            let drawing = figure.draw();
            assert!(!drawing.contains("lf-tiny"), "{name}");
            assert!(figure.readout().ends_with('.'), "{name}");
            let texts = texts(&drawing);
            let boxes = boxes(&drawing);
            for (at, (left, right, y, size, body)) in texts.iter().enumerate() {
                if *left < 0.0 || *right > f64::from(width) || *y > f64::from(height) - 4.0 {
                    wrong.insert(format!(
                        "{body:?} leaves the figure ({left:.0}..{right:.0}, y {y}) [{name}]"
                    ));
                }
                let middle = (left + right) / 2.0;
                for (x, top, wide, high) in &boxes {
                    let inside = (*top..=top + high).contains(&(y - size * 0.3))
                        && (*x..=x + wide).contains(&middle);
                    if inside && (*left < *x || *right > x + wide) {
                        wrong.insert(format!(
                            "{body:?} runs out of its box ({left:.0}..{right:.0} in {x:.0}..{:.0}) [{name}]",
                            x + wide
                        ));
                    }
                }
                for (other_left, other_right, other_y, _, other) in &texts[at + 1..] {
                    if (y - other_y).abs() < 10.0 && *right > *other_left && *other_right > *left {
                        wrong.insert(format!("{body:?} lies over {other:?} [{name}]"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = nested();
        assert_eq!(lesson.id, "formats.nested");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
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
        // Never more than two texts in a row, and a figure is followed by
        // a question.
        for pair in lesson.steps.windows(3) {
            assert!(!pair.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: statistics, and skipping the data you do not need."));
        // Each of the four figures is used.
        let used: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(used, ["lvl-flat", "lvl-shred", "lvl-assemble", "lvl-list"]);
        // explode: a row for each element, none for an empty array.
        let (legs, empty) = (2_400_000_u32, 50_000_u32);
        assert_eq!(asked(&lesson, "explode"), f64::from(legs));
        let said = words(&lesson);
        assert!(said.contains("2 450 000"));
        assert_eq!(legs + empty, 2_450_000);
        // No em dash anywhere.
        assert!(!said.contains('\u{2014}'));
    }
}
