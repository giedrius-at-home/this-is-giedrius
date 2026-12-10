//! GIVEN: rows, and the layout of a data file. You do not write this
//! module.
//!
//! The log never opens a data file: it knows a file by its path, size,
//! partition values and statistics. So the format of the data files is
//! beside the point of the build, and a real table's Parquet would need a
//! dependency. This table's data files are **JSON lines**: one row a
//! line, each row a JSON object, each line ending in `\n`, named
//! `….jsonl`. A file holds no partition column: those values are in the
//! file's `add` action, as Delta keeps them (see
//! [`crate::Table::read_file`]).
//!
//! A row maps column names to values. A cell is [`Value::Int`] for a
//! column of type `long`, [`Value::Str`] for one of type `string`, or
//! [`Value::Null`]; a column the row does not name is null. Because a
//! [`Row`] is a `BTreeMap`, its columns are written in the order of their
//! names, so the same rows always make the same bytes.

use std::collections::BTreeMap;

use crate::json::{self, Value};

/// A row: column name to value.
pub type Row = BTreeMap<String, Value>;

/// A row of the given cells.
///
/// ```
/// use table_log::rows::row;
///
/// let r = row([("trip_id", 7.into()), ("card", "c17".into())]);
/// assert_eq!(r["card"], "c17".into());
/// ```
pub fn row<K: Into<String>>(cells: impl IntoIterator<Item = (K, Value)>) -> Row {
    cells.into_iter().map(|(k, v)| (k.into(), v)).collect()
}

/// The bytes of a data file holding `rows`, in order.
pub fn encode_rows(rows: &[Row]) -> Vec<u8> {
    let mut out = String::new();
    for row in rows {
        json::object(row.iter().map(|(k, v)| (k.as_str(), v.clone()))).write(&mut out);
        out.push('\n');
    }
    out.into_bytes()
}

/// The rows of a data file's bytes.
///
/// # Errors
///
/// The line (from 1) of the first line that is not a JSON object of
/// cells, and why.
pub fn decode_rows(bytes: &[u8]) -> Result<Vec<Row>, (usize, String)> {
    let text = std::str::from_utf8(bytes).map_err(|_| (1, "not UTF-8".to_owned()))?;
    let mut rows = Vec::new();
    for (i, line) in text.split_terminator('\n').enumerate() {
        let value = json::parse(line).map_err(|e| (i + 1, e.to_string()))?;
        let Value::Object(members) = value else {
            return Err((i + 1, "a row that is not an object".to_owned()));
        };
        let mut row = Row::new();
        for (key, cell) in members {
            if !matches!(cell, Value::Int(_) | Value::Str(_) | Value::Null) {
                return Err((
                    i + 1,
                    format!("the cell {key:?} is not a number, a string or null"),
                ));
            }
            row.insert(key, cell);
        }
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_round_trip_in_column_order() {
        let rows = vec![
            row([("z", Value::Int(1)), ("a", Value::from("x\ny"))]),
            row([("a", Value::Null)]),
        ];
        let bytes = encode_rows(&rows);
        assert_eq!(bytes, b"{\"a\":\"x\\ny\",\"z\":1}\n{\"a\":null}\n");
        assert_eq!(decode_rows(&bytes).unwrap(), rows);
        assert_eq!(decode_rows(b"").unwrap(), Vec::<Row>::new());
    }

    #[test]
    fn a_bad_line_is_named() {
        assert_eq!(decode_rows(b"{\"a\":1}\n[1]\n").unwrap_err().0, 2);
        assert_eq!(decode_rows(b"{\"a\":1}\n{\"a\":[]}\n").unwrap_err().0, 2);
        assert_eq!(decode_rows(b"{\"a\":1}\n{\"a\":").unwrap_err().0, 2);
        assert_eq!(decode_rows(&[0xff]).unwrap_err().0, 1);
    }
}
