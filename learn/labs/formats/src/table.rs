//! The course's table `trips`, made by a fixed generator: the same rows
//! and the same seed give the same table on every machine.

/// One journey: a row of `trips`.
#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    /// Rises by one with each journey.
    pub trip_id: i64,
    /// Microseconds since 1970, UTC. Nearly sorted.
    pub started_at: i64,
    pub station: &'static str,
    pub line: String,
    pub fare_cents: i32,
    pub distance_km: f64,
    pub card_type: &'static str,
    /// Mostly missing.
    pub note: Option<&'static str>,
}

/// The names of the columns, in the order of the fields of [`Trip`].
pub const COLUMNS: [&str; 8] = [
    "trip_id",
    "started_at",
    "station",
    "line",
    "fare_cents",
    "distance_km",
    "card_type",
    "note",
];

/// 64 railway stations of the Netherlands, larger ones first.
pub const STATIONS: [&str; 64] = [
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

/// The four kinds of card, the commonest first.
pub const CARDS: [&str; 4] = ["personal", "anonymous", "business", "bank card"];

/// What a note can say.
pub const NOTES: [&str; 3] = ["gate stuck", "group ticket", "checked out late"];

/// The id of the first journey.
pub const FIRST_ID: i64 = 48_001;

/// 8 December 2026, 06:00:00 UTC (07:00 in the Netherlands), in
/// microseconds since 1970: when the first journey starts.
pub const SIX: i64 = 1_796_709_600_000_000;

/// A fixed pseudo-random generator (SplitMix64).
#[derive(Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 up to, but not including, `limit`.
    pub fn below(&mut self, limit: u64) -> u64 {
        (self.next_u64() >> 11) % limit
    }

    /// The smaller of two draws below `limit`: low numbers come up more
    /// often, as a few large stations see most of the journeys.
    pub fn low(&mut self, limit: u64) -> u64 {
        self.below(limit).min(self.below(limit))
    }
}

/// `rows` journeys. A check-in every quarter of a second on average, each
/// up to 3 seconds late, so `started_at` is nearly sorted and not quite.
pub fn trips(rows: usize, seed: u64) -> Vec<Trip> {
    let mut rng = Rng::new(seed);
    (0..rows as i64)
        .map(|i| {
            let station = rng.low(64) as usize;
            let tenths = 10 + rng.low(600) as i32;
            Trip {
                trip_id: FIRST_ID + i,
                started_at: SIX + i * 250_000 + rng.below(3_000_000) as i64,
                station: STATIONS[station],
                line: format!("L{:02}", station / 2 + rng.below(3) as usize),
                fare_cents: 120 + tenths * 21 / 10,
                distance_km: f64::from(tenths) / 10.0,
                card_type: CARDS[rng.low(4) as usize],
                note: (rng.below(50) == 0).then(|| NOTES[rng.below(3) as usize]),
            }
        })
        .collect()
}

/// Microseconds since 1970 as `2026-12-08T06:00:00.000000Z`: ISO 8601,
/// in UTC, which the `Z` says.
pub fn stamp(micros: i64) -> String {
    let (seconds, fraction) = (micros.div_euclid(1_000_000), micros.rem_euclid(1_000_000));
    let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days since 1970 to a date, in the proleptic Gregorian calendar
    // (Howard Hinnant's `civil_from_days`).
    let shifted = days + 719_468;
    let (era, day_of_era) = (shifted.div_euclid(146_097), shifted.rem_euclid(146_097));
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{fraction:06}Z",
        of_day / 3_600,
        of_day / 60 % 60,
        of_day % 60
    )
}
