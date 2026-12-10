//! One table, three layouts: text row by row, binary row by row, and
//! binary column by column.
//!
//! The two binary layouts write every value the same way, as Parquet's
//! PLAIN encoding does: a number as its bytes in little-endian order, a
//! string as a 4-byte length and its text. A note is one byte, 1 or 0,
//! that says whether there is one, and the string only if there is. So
//! the two files hold the same bytes, in another order.

use super::table::{COLUMNS, Trip, stamp};

/// A string as PLAIN writes it.
fn text(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
}

/// CSV: a line with the names, then a line of text for each row.
pub fn csv(trips: &[Trip]) -> Vec<u8> {
    let mut out = format!("{}\n", COLUMNS.join(","));
    for t in trips {
        out.push_str(&format!(
            "{},{},{},{},{},{:.1},{},{}\n",
            t.trip_id,
            stamp(t.started_at),
            t.station,
            t.line,
            t.fare_cents,
            t.distance_km,
            t.card_type,
            t.note.unwrap_or("")
        ));
    }
    out.into_bytes()
}

/// Binary, row by row: the eight values of the first journey, then the
/// eight of the second.
pub fn rows(trips: &[Trip]) -> Vec<u8> {
    let mut out = Vec::new();
    for t in trips {
        out.extend_from_slice(&t.trip_id.to_le_bytes());
        out.extend_from_slice(&t.started_at.to_le_bytes());
        text(&mut out, t.station);
        text(&mut out, &t.line);
        out.extend_from_slice(&t.fare_cents.to_le_bytes());
        out.extend_from_slice(&t.distance_km.to_le_bytes());
        text(&mut out, t.card_type);
        out.push(u8::from(t.note.is_some()));
        if let Some(note) = t.note {
            text(&mut out, note);
        }
    }
    out
}

/// Binary, column by column: every `trip_id`, then every `started_at`,
/// and so on. Each column comes back by itself, so that its size can be
/// printed; the file is the eight of them end to end.
pub fn columns(trips: &[Trip]) -> Vec<(&'static str, Vec<u8>)> {
    let mut out: Vec<Vec<u8>> = vec![Vec::new(); COLUMNS.len()];
    for t in trips {
        out[0].extend_from_slice(&t.trip_id.to_le_bytes());
        out[1].extend_from_slice(&t.started_at.to_le_bytes());
        text(&mut out[2], t.station);
        text(&mut out[3], &t.line);
        out[4].extend_from_slice(&t.fare_cents.to_le_bytes());
        out[5].extend_from_slice(&t.distance_km.to_le_bytes());
        text(&mut out[6], t.card_type);
        // First a byte for every row; the notes themselves follow below.
        out[7].push(u8::from(t.note.is_some()));
    }
    for note in trips.iter().filter_map(|t| t.note) {
        text(&mut out[7], note);
    }
    COLUMNS.into_iter().zip(out).collect()
}
