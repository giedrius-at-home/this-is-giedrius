//! Milestone 7: a join with a skewed key, and two ways to make it
//! finish.
//!
//! The tables are the course's: `trips` and `stations`, as lines of
//! comma-separated text in the values of the input records (their keys
//! are not read):
//!
//! - a trip is `trip_id,station_id,fare_cents`, for example `17,3,250`;
//! - a station is `station_id,name`, for example `3,Utrecht Centraal`
//!   (the name is everything after the first comma).
//!
//! The join gives one row for each trip whose station is in `stations`,
//! once for each station row with that id: the key is the trip's id and
//! the value `station_id,fare_cents,name`, so `17` → `3,250,Utrecht
//! Centraal`. A trip whose station is missing gives nothing (an inner
//! join).
//!
//! # Three ways to run it
//!
//! 1. **On the reduce side**: `trips` and `stations` both shuffled on the
//!    station, and the reduce function [`join`] holds the rows of one
//!    station and pairs them. When one station has most of the trips, one
//!    reduce task holds most of the table, and with a budget it fails.
//! 2. **Broadcast**: `stations` is small, so it is shipped with every task
//!    as the job's side table, and [`trips_broadcast`] looks each trip's
//!    station up in it on the map side. Nothing is grouped by station, so
//!    nothing is skewed. Its reduce function is
//!    [`crate::jobs::identity`].
//! 3. **Salted**: each trip's key gets a salt, a number below the job's
//!    argument `salts`, so that one station's trips spread over that many
//!    keys and partitions, and each station row is emitted once for each
//!    salt so that every salted key finds it. The salt is a hash of the
//!    trip's id, never a random number: a map task that runs again must
//!    send every row where it went the first time (the lesson *Fault
//!    tolerance by lineage*).
//!
//! All three give the same rows.

use crate::job::{Context, hash};
use crate::record::Record;

impl Context {
    /// The rows of the side table whose key is `key`, in the order the job
    /// gave them; none when there is no such row.
    pub fn side(&self, key: &[u8]) -> &[Record] {
        let start = self.side.partition_point(|r| r.key.as_slice() < key);
        let end = self.side.partition_point(|r| r.key.as_slice() <= key);
        &self.side[start..end]
    }
}

/// The fields of a line, split at commas: exactly `n` of them, the last
/// taking the rest of the line.
fn fields<'a>(table: &str, line: &'a [u8], n: usize) -> Result<Vec<&'a [u8]>, String> {
    let fields: Vec<&[u8]> = line.splitn(n, |&b| b == b',').collect();
    if fields.len() != n || (n == 3 && fields[2].contains(&b',')) {
        return Err(format!(
            "{table}: {:?} does not have {n} fields",
            String::from_utf8_lossy(line)
        ));
    }
    Ok(fields)
}

/// The map function of `trips` for the join on the reduce side: emits the
/// station's id as the key and `T,trip_id,fare_cents` as the value.
///
/// # Errors
///
/// When the value does not have exactly three fields, with `trips` in the
/// text.
pub fn trips(
    _context: &Context,
    input: &Record,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let f = fields("trips", &input.value, 3)?;
    emit(Record::new(f[1], [b"T,", f[0], b",", f[2]].concat()));
    Ok(())
}

/// The map function of `stations` for the join on the reduce side: emits
/// the station's id as the key and `S,name` as the value.
///
/// # Errors
///
/// When the value has no comma, with `stations` in the text.
pub fn stations(
    _context: &Context,
    input: &Record,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let f = fields("stations", &input.value, 2)?;
    emit(Record::new(f[0], [b"S,", f[1]].concat()));
    Ok(())
}

/// The reduce function of the join: the values of one station are the
/// `T,…` rows of its trips and the `S,…` rows of its station, in any
/// mix. It keeps them all, then emits, for each trip in the order its
/// row came and for each station row in the order it came, the joined
/// row. The station's id is the key up to its first `#`, so that a salted
/// key `3#5` joins as station `3`.
///
/// It counts the bytes of the values it keeps, and fails as soon as they
/// are over the task's budget, as a task fails that runs out of memory.
///
/// # Errors
///
/// When the values it keeps are over [`Context::budget`], with the key
/// the word `budget` and the budget in bytes in the text; and when a
/// value begins with
/// neither `T,` nor `S,`.
pub fn join(
    context: &Context,
    key: &[u8],
    values: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let station = key.split(|&b| b == b'#').next().unwrap_or_default();
    let mut trips = Vec::new();
    let mut names = Vec::new();
    let mut held = 0_u64;
    for value in values {
        held += value.len() as u64;
        if held > context.budget() {
            return Err(format!(
                "join: the rows of key {:?} are over the budget of {} bytes",
                String::from_utf8_lossy(key),
                context.budget()
            ));
        }
        match value.split_first_chunk::<2>() {
            Some((b"T,", rest)) => trips.push(
                fields("join", rest, 2)?
                    .iter()
                    .map(|f| f.to_vec())
                    .collect::<Vec<_>>(),
            ),
            Some((b"S,", rest)) => names.push(rest.to_vec()),
            _ => {
                return Err(format!(
                    "join: {:?} is neither a trip nor a station",
                    String::from_utf8_lossy(&value)
                ));
            }
        }
    }
    for trip in &trips {
        for name in &names {
            emit(Record::new(
                trip[0].clone(),
                [station, b",", &trip[1], b",", name].concat(),
            ));
        }
    }
    Ok(())
}

/// The map function of `trips` for the broadcast join: looks the trip's
/// station up in the side table, whose rows are stations with the id as
/// the key and the name as the value, and emits the joined row for each
/// that matches.
///
/// # Errors
///
/// As [`trips`].
pub fn trips_broadcast(
    context: &Context,
    input: &Record,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let f = fields("trips", &input.value, 3)?;
    for station in context.side(f[1]) {
        emit(Record::new(
            f[0],
            [f[1], b",", f[2], b",", &station.value].concat(),
        ));
    }
    Ok(())
}

/// The number of salts, from the job's argument `salts`.
///
/// # Errors
///
/// When the argument is missing, is not a whole number, or is 0, with
/// `salts` in the text.
pub fn salts(context: &Context) -> Result<u32, String> {
    context
        .arg("salts")
        .and_then(|text| text.parse().ok())
        .filter(|&n: &u32| n > 0)
        .ok_or_else(|| "the job needs an argument salts of at least 1".to_owned())
}

/// The map function of `trips` for the salted join: as [`trips`], with the
/// key `station_id#salt`, where the salt is `hash(trip_id) % salts`, in
/// decimal.
///
/// # Errors
///
/// As [`trips`] and [`salts`].
pub fn trips_salted(
    context: &Context,
    input: &Record,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let n = salts(context)?;
    let f = fields("trips", &input.value, 3)?;
    let salt = hash(f[0]) % u64::from(n);
    let key = [f[1], format!("#{salt}").as_bytes()].concat();
    emit(Record::new(key, [b"T,", f[0], b",", f[2]].concat()));
    Ok(())
}

/// The map function of `stations` for the salted join: as [`stations`],
/// once for each salt from 0 to `salts` − 1, in that order, with the key
/// `station_id#salt`.
///
/// # Errors
///
/// As [`stations`] and [`salts`].
pub fn stations_salted(
    context: &Context,
    input: &Record,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let n = salts(context)?;
    let f = fields("stations", &input.value, 2)?;
    for salt in 0..n {
        let key = [f[0], format!("#{salt}").as_bytes()].concat();
        emit(Record::new(key, [b"S,", f[1]].concat()));
    }
    Ok(())
}
