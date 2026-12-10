//! Milestone 2: the functions every driver and worker of this crate
//! know, and the registry that names them.
//!
//! Word count is the first job of the MapReduce paper: `words` emits
//! `(word, "1")` for each word of a line, and `sum` adds the counts of a
//! word. `sum` is also the combiner that makes the job cheap: added up on
//! the map side, a word that a map task saw a thousand times crosses the
//! shuffle once. The join functions of milestone 7 are in
//! [`crate::skew`].
//!
//! Counts are written as decimal text (`"1"`, `"42"`), so that an output
//! can be read as it is.

use crate::job::{Context, Registry};
use crate::record::Record;
use crate::skew;

/// The map function of word count.
///
/// A word is a run of ASCII letters and digits; every other byte, a
/// space, a comma or a byte of a multi-byte UTF-8 character, ends one.
/// Each word is emitted in lower case (ASCII only), with the value `"1"`,
/// in the order it comes in the record's value. The key of the input
/// record is not read. Never fails.
pub fn words(
    _context: &Context,
    input: &Record,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    for word in input.value.split(|byte| !byte.is_ascii_alphanumeric()) {
        if !word.is_empty() {
            emit(Record::new(word.to_ascii_lowercase(), "1"));
        }
    }
    Ok(())
}

/// The reduce function of word count, and its combiner: emits one
/// record, the key with the sum of its values, in decimal.
///
/// # Errors
///
/// When a value is not a whole number in decimal (a text that
/// `u64::from_str` reads), with the value in the text, quoted as `{:?}`
/// quotes it (for example `"x"`), and when the sum
/// does not fit a `u64`, with the word `overflow`.
pub fn sum(
    _context: &Context,
    key: &[u8],
    values: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let mut total = 0_u64;
    for value in values {
        let n: u64 = std::str::from_utf8(&value)
            .ok()
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| {
                format!(
                    "sum: {:?} is not a whole number",
                    String::from_utf8_lossy(&value)
                )
            })?;
        total = total
            .checked_add(n)
            .ok_or_else(|| format!("sum: overflow at key {:?}", String::from_utf8_lossy(key)))?;
    }
    emit(Record::new(key, total.to_string()));
    Ok(())
}

/// The reduce function that changes nothing: emits each value with its
/// key, in order.
pub fn identity(
    _context: &Context,
    key: &[u8],
    values: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    for value in values {
        emit(Record::new(key, value));
    }
    Ok(())
}

/// The registry that the program `mini-mapreduce` gives its driver and
/// its workers. It holds:
///
/// - the map function `words`, and the reduce functions `sum` and
///   `identity`, of this module;
/// - the map functions `trips`, `stations`, `trips-broadcast`,
///   `trips-salted` and `stations-salted`, and the reduce function `join`,
///   of [`crate::skew`].
pub fn standard() -> Registry {
    let mut registry = Registry::new();
    registry.add_map("words", words);
    registry.add_reduce("sum", sum);
    registry.add_reduce("identity", identity);
    registry.add_map("trips", skew::trips);
    registry.add_map("stations", skew::stations);
    registry.add_map("trips-broadcast", skew::trips_broadcast);
    registry.add_map("trips-salted", skew::trips_salted);
    registry.add_map("stations-salted", skew::stations_salted);
    registry.add_reduce("join", skew::join);
    registry
}
