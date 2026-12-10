//! The records of the worked example, Drukte. Given.
//!
//! A check-in event, a forecast request and its outcome, the model of sums
//! and counts for each station and hour of the week, and the lineage that
//! says where a model came from. Each record that crosses a seam as bytes
//! has its encoding here, so that every part reads what the others write.
//! The one function that training and serving must share, the hour of the
//! week, is yours: it is in [`crate::week`].

use std::collections::BTreeMap;
use std::fmt;

use crate::error::Error;

/// Drukte's stations: ids 0 to 399.
pub const STATIONS: u16 = 400;
/// Hours in a week: hour 0 is Monday 00:00 to 01:00 in Amsterdam.
pub const HOURS_OF_WEEK: u8 = 168;
/// Seconds in an hour and in a week.
pub const HOUR_S: i64 = 3600;
pub const WEEK_S: i64 = 7 * 24 * HOUR_S;

/// Whether a card went in or out at the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    In,
    Out,
}

/// One check-in event, as a gate produces it to the topic `checkins`:
/// `{trip_id, card_id, station_id, event_time, kind}`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CheckIn {
    pub trip_id: u64,
    /// The card, or `None` where the gate could not read it.
    pub card_id: Option<u64>,
    /// 0 to [`STATIONS`] − 1.
    pub station_id: u16,
    /// When the card passed the gate: seconds since 1970-01-01 00:00 UTC,
    /// set by the gate, and possibly hours before the record arrives.
    pub event_time: i64,
    pub kind: Kind,
}

impl CheckIn {
    /// The pair that names a check-in for good: a gate that sends a
    /// check-in twice sends the same pair twice.
    pub fn key(&self) -> (u64, Kind) {
        (self.trip_id, self.kind)
    }

    /// The record's bytes on the log: one line of text,
    /// `trip_id,card_id,station_id,event_time,kind`, with an empty `card_id`
    /// for `None` and `kind` written `in` or `out`, and no line feed.
    pub fn encode(&self) -> Vec<u8> {
        let card = self.card_id.map(|c| c.to_string()).unwrap_or_default();
        let kind = match self.kind {
            Kind::In => "in",
            Kind::Out => "out",
        };
        format!(
            "{},{card},{},{},{kind}",
            self.trip_id, self.station_id, self.event_time
        )
        .into_bytes()
    }

    /// The check-in these bytes encode, or [`Error::Invalid`] saying why
    /// not: not UTF-8, not five fields, a field that does not parse, a
    /// station outside 0 to 399, or a kind other than `in` and `out`. This
    /// is the schema check of the data lesson: a record that fails it goes
    /// to quarantine, not into the table.
    pub fn decode(bytes: &[u8]) -> Result<CheckIn, Error> {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| Error::Invalid("the record is not UTF-8".to_owned()))?;
        let fields: Vec<&str> = text.split(',').collect();
        let [trip, card, station, time, kind] = fields[..] else {
            return Err(Error::Invalid(format!(
                "{} fields, not 5: {text:?}",
                fields.len()
            )));
        };
        let number = |name: &str, field: &str| {
            field
                .parse::<i64>()
                .map_err(|_| Error::Invalid(format!("{name} is not a number: {field:?}")))
        };
        let trip_id = trip
            .parse::<u64>()
            .map_err(|_| Error::Invalid(format!("trip_id is not a number: {trip:?}")))?;
        let card_id = if card.is_empty() {
            None
        } else {
            Some(
                card.parse::<u64>()
                    .map_err(|_| Error::Invalid(format!("card_id is not a number: {card:?}")))?,
            )
        };
        let station = number("station_id", station)?;
        let station_id = u16::try_from(station)
            .ok()
            .filter(|s| *s < STATIONS)
            .ok_or_else(|| Error::Invalid(format!("no station {station}")))?;
        let event_time = number("event_time", time)?;
        let kind = match kind {
            "in" => Kind::In,
            "out" => Kind::Out,
            other => return Err(Error::Invalid(format!("no kind {other:?}"))),
        };
        Ok(CheckIn {
            trip_id,
            card_id,
            station_id,
            event_time,
            kind,
        })
    }
}

/// A half-open range of event times, `from <= t < to`, in seconds since
/// 1970-01-01 00:00 UTC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeRange {
    pub from: i64,
    pub to: i64,
}

impl TimeRange {
    /// Every event time there is.
    pub const ALL: TimeRange = TimeRange {
        from: i64::MIN,
        to: i64::MAX,
    };

    pub fn new(from: i64, to: i64) -> TimeRange {
        TimeRange { from, to }
    }

    pub fn contains(&self, t: i64) -> bool {
        self.from <= t && t < self.to
    }
}

/// A key of the model: a station and an hour of the week.
pub type Key = (u16, u8);

/// Drukte's first model: for each station and hour of the week, the
/// check-ins counted, and for each hour of the week, the hours of the
/// training range that fell on it. The forecast is their quotient. Both
/// are whole numbers, so models fitted in any order of parts are equal to
/// the last bit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// Check-ins of kind `in`, by station and hour of the week. A key that
    /// is missing counted none.
    pub checkins: BTreeMap<Key, u64>,
    /// For each hour of the week, 0 to 167, the hours of the range that
    /// fell on it: 168 numbers.
    pub hours: Vec<u64>,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            checkins: BTreeMap::new(),
            hours: vec![0; usize::from(HOURS_OF_WEEK)],
        }
    }
}

impl Model {
    /// The forecast for `station` at hour of the week `hour`: check-ins
    /// over hours, and 0 where no hour was counted.
    pub fn forecast(&self, station: u16, hour: u8) -> f64 {
        let hours = self.hours.get(usize::from(hour)).copied().unwrap_or(0);
        if hours == 0 {
            return 0.0;
        }
        let count = self.checkins.get(&(station, hour)).copied().unwrap_or(0);
        count as f64 / hours as f64
    }

    /// The model as bytes: a line `hours` and the 168 counts, then one line
    /// `station hour checkins` for each key, in key order.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = String::from("hours");
        for h in &self.hours {
            out.push_str(&format!(" {h}"));
        }
        out.push('\n');
        for ((station, hour), count) in &self.checkins {
            out.push_str(&format!("{station} {hour} {count}\n"));
        }
        out.into_bytes()
    }

    /// The model these bytes encode, or [`Error::Corrupt`].
    pub fn decode(bytes: &[u8]) -> Result<Model, Error> {
        let bad = |why: &str| Error::Corrupt(format!("model: {why}"));
        let text = std::str::from_utf8(bytes).map_err(|_| bad("not UTF-8"))?;
        let mut lines = text.lines();
        let first = lines.next().ok_or_else(|| bad("empty"))?;
        let mut words = first.split(' ');
        if words.next() != Some("hours") {
            return Err(bad("no line of hours"));
        }
        let hours = words
            .map(|w| w.parse::<u64>().map_err(|_| bad("an hour count")))
            .collect::<Result<Vec<_>, _>>()?;
        if hours.len() != usize::from(HOURS_OF_WEEK) {
            return Err(bad("not 168 hour counts"));
        }
        let mut checkins = BTreeMap::new();
        for line in lines {
            let parts: Vec<&str> = line.split(' ').collect();
            let [s, h, c] = parts[..] else {
                return Err(bad("a line of a key"));
            };
            let s = s.parse::<u16>().map_err(|_| bad("a station"))?;
            let h = h.parse::<u8>().map_err(|_| bad("an hour"))?;
            let c = c.parse::<u64>().map_err(|_| bad("a count"))?;
            if s >= STATIONS || h >= HOURS_OF_WEEK {
                return Err(bad("a key out of range"));
            }
            checkins.insert((s, h), c);
        }
        Ok(Model { checkins, hours })
    }
}

/// What a training run records beside its model, so that it can be
/// repeated and trusted (the training lesson's record). The first ten
/// fields decide the model; the three errors say whether it is good.
#[derive(Clone, Debug, PartialEq)]
pub struct Lineage {
    /// The table read: `trips_events`.
    pub table: String,
    /// The version of the table read.
    pub version: u64,
    /// When that version was committed, in milliseconds since 1970.
    pub snapshot_ms: i64,
    /// The event-time range counted, in seconds since 1970.
    pub from: i64,
    pub to: i64,
    /// The snapshot's files read, and the rows of the range in them.
    pub files: u64,
    pub rows: u64,
    /// The commit of the code, the configuration and the seed.
    pub code: String,
    pub config: String,
    pub seed: u64,
    /// The mean absolute errors on the held-out week, when the gate has
    /// computed them: the new model, the model in service, the baseline.
    pub mae: Option<f64>,
    pub in_service_mae: Option<f64>,
    pub baseline_mae: Option<f64>,
}

impl Lineage {
    /// The lineage as bytes: one `name=value` line for each field, in the
    /// order of the struct, with `-` for a missing error.
    pub fn encode(&self) -> Vec<u8> {
        let opt = |v: Option<f64>| v.map_or_else(|| "-".to_owned(), |v| v.to_string());
        format!(
            "table={}\nversion={}\nsnapshot_ms={}\nfrom={}\nto={}\nfiles={}\nrows={}\ncode={}\nconfig={}\nseed={}\nmae={}\nin_service_mae={}\nbaseline_mae={}\n",
            self.table,
            self.version,
            self.snapshot_ms,
            self.from,
            self.to,
            self.files,
            self.rows,
            self.code,
            self.config,
            self.seed,
            opt(self.mae),
            opt(self.in_service_mae),
            opt(self.baseline_mae),
        )
        .into_bytes()
    }

    /// The lineage these bytes encode, or [`Error::Corrupt`].
    pub fn decode(bytes: &[u8]) -> Result<Lineage, Error> {
        let bad = |why: String| Error::Corrupt(format!("lineage: {why}"));
        let text = std::str::from_utf8(bytes).map_err(|_| bad("not UTF-8".to_owned()))?;
        let mut fields = BTreeMap::new();
        for line in text.lines() {
            let (name, value) = line
                .split_once('=')
                .ok_or_else(|| bad(format!("a line without '=': {line:?}")))?;
            fields.insert(name, value);
        }
        let text = |name: &str| {
            fields
                .get(name)
                .map(|v| (*v).to_owned())
                .ok_or_else(|| bad(format!("no {name}")))
        };
        fn parse<T: std::str::FromStr>(name: &str, value: String) -> Result<T, Error> {
            value
                .parse()
                .map_err(|_| Error::Corrupt(format!("lineage: {name} is {value:?}")))
        }
        let opt = |name: &str| -> Result<Option<f64>, Error> {
            let value = text(name)?;
            if value == "-" {
                Ok(None)
            } else {
                parse(name, value).map(Some)
            }
        };
        Ok(Lineage {
            table: text("table")?,
            version: parse("version", text("version")?)?,
            snapshot_ms: parse("snapshot_ms", text("snapshot_ms")?)?,
            from: parse("from", text("from")?)?,
            to: parse("to", text("to")?)?,
            files: parse("files", text("files")?)?,
            rows: parse("rows", text("rows")?)?,
            code: text("code")?,
            config: text("config")?,
            seed: parse("seed", text("seed")?)?,
            mae: opt("mae")?,
            in_service_mae: opt("in_service_mae")?,
            baseline_mae: opt("baseline_mae")?,
        })
    }
}

/// A model in the registry: its version, the SHA-256 of its bytes, the
/// model and its lineage.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    pub version: u32,
    /// [`crate::checksum::sha256_hex`] of [`Model::encode`].
    pub checksum: String,
    pub model: Model,
    pub lineage: Lineage,
}

/// "How busy will station s be at hour h": `GET /forecast?station=…&hour=…`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The caller's id for the request, returned with its outcome.
    pub id: u64,
    pub station: u16,
    /// The hour asked about, as an instant: seconds since 1970-01-01 UTC.
    pub hour: i64,
    /// The time after which an answer is no use, in milliseconds since
    /// 1970 on the server's clock.
    pub deadline_ms: i64,
}

/// A forecast, with the model that gave it.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub id: u64,
    pub station: u16,
    pub hour_of_week: u8,
    pub checkins: f64,
    /// The model's version, and the table version it was trained on.
    pub model: u32,
    pub snapshot: u64,
    /// True when the model is older than the server allows (no new model
    /// came by the deadline): the answer is still given, and says so.
    pub stale: bool,
}

/// Why a request was refused at once, without being queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// No model loaded yet: a forecast from no model is worse than a
    /// refusal.
    NotReady,
    /// The queue is full: 503 with `Retry-After`, in seconds.
    Overloaded { retry_after_s: u32 },
}

/// What became of a request. Every request has exactly one.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Answered, 200.
    Answered(Answer),
    /// Refused at once, 503.
    Refused { id: u64, refusal: Refusal },
    /// Its deadline passed while it waited, and it was dropped without its
    /// work; counted as 504, the build's choice.
    TimedOut { id: u64 },
    /// A request that breaks the contract, such as a station that does not
    /// exist, 400.
    Invalid { id: u64, reason: String },
}

impl Outcome {
    /// The request's id.
    pub fn id(&self) -> u64 {
        match self {
            Outcome::Answered(a) => a.id,
            Outcome::Refused { id, .. }
            | Outcome::TimedOut { id }
            | Outcome::Invalid { id, .. } => *id,
        }
    }

    /// The HTTP status code the outcome is counted under.
    pub fn code(&self) -> u16 {
        match self {
            Outcome::Answered(_) => 200,
            Outcome::Refused { .. } => 503,
            Outcome::TimedOut { .. } => 504,
            Outcome::Invalid { .. } => 400,
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::In => "in",
            Kind::Out => "out",
        })
    }
}
