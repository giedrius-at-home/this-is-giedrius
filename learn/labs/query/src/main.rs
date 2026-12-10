//! Writes the course's three tables as CSV files into `data/`:
//!
//!     cargo run --release -- [scale] [seed]
//!
//! Scale 1 (the default) is 1 000 000 trips and 100 000 cards; 0.1 is a
//! tenth of that. `stations` always has 400 rows. The seed (42 unless
//! given) fixes every value, so the same scale and seed give the same
//! files, byte for byte, on any machine.
//!
//! Two things in the data are there on purpose:
//! - **skew**: the station of a trip follows Zipf's law. Station r gets a
//!   share proportional to 1/r, so station 1 has about 15% of all trips
//!   and station 400 about 0.04%;
//! - **correlation**: a station's city decides its province, as in life.
//!   Station s lies in city ((s − 1) mod 120) + 1, and city c in province
//!   number ((c − 1) mod 12).
//!
//! Trips are written in time order, through the year 2026, as a log of
//! check-ins would be.

use std::fs::{self, File};
use std::io::{BufWriter, Write};

const STATIONS: u64 = 400;
const CITIES: u64 = 120;
const PROVINCES: [&str; 12] = [
    "Utrecht",
    "Noord-Holland",
    "Zuid-Holland",
    "Noord-Brabant",
    "Gelderland",
    "Overijssel",
    "Limburg",
    "Groningen",
    "Friesland",
    "Drenthe",
    "Flevoland",
    "Zeeland",
];

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let scale: f64 = args.first().map_or(1.0, |a| {
        a.parse().expect("scale: a number such as 1 or 0.1")
    });
    let seed: u64 = args
        .get(1)
        .map_or(42, |a| a.parse().expect("seed: a whole number"));
    let trips = (scale * 1_000_000.0).round() as u64;
    let cards = ((scale * 100_000.0).round() as u64).max(1);
    fs::create_dir_all("data")?;

    let mut out = csv("data/stations.csv", "station_id,name,city,province")?;
    for s in 1..=STATIONS {
        let city = (s - 1) % CITIES + 1;
        let province = PROVINCES[((city - 1) % 12) as usize];
        writeln!(out, "{s},Station {s},City {city},{province}")?;
    }
    out.flush()?;

    let mut rng = Rng(seed ^ 0xCA2D);
    let mut out = csv("data/cards.csv", "card_id,card_type,issued_on")?;
    let first_day = days_from_civil(2019, 1, 1);
    let span = (days_from_civil(2027, 1, 1) - first_day) as u64;
    for c in 1..=cards {
        let card_type = match rng.below(100) {
            0..60 => "adult",
            60..80 => "student",
            80..95 => "senior",
            _ => "business",
        };
        let (y, m, d) = civil_from_days(first_day + rng.below(span) as i64);
        writeln!(out, "{c},{card_type},{y}-{m:02}-{d:02}")?;
    }
    out.flush()?;

    // Station r is drawn with weight 1/r: cumulative whole-number weights,
    // so the draw is the same on every machine.
    let mut cumulative = Vec::with_capacity(STATIONS as usize);
    let mut total = 0;
    for r in 1..=STATIONS {
        total += 1_000_000_000 / r;
        cumulative.push(total);
    }
    let mut rng = Rng(seed ^ 0x7121);
    let mut out = csv(
        "data/trips.csv",
        "trip_id,card_id,station_id,started_at,line,fare_cents,distance_km",
    )?;
    let new_year = days_from_civil(2026, 1, 1);
    for t in 0..trips {
        let card = 1 + rng.below(cards);
        let pick = rng.below(total);
        let station = 1 + cumulative.partition_point(|&c| c <= pick) as u64;
        let (y, m, d) = civil_from_days(new_year + (t * 365 / trips) as i64);
        let second = 5 * 3600 + rng.below(19 * 3600);
        let (hh, mm, ss) = (second / 3600, second / 60 % 60, second % 60);
        // Intercity trips are long, Sprinter trips short: another pair of
        // columns that are not independent.
        let (line, tenths) = if rng.below(100) < 30 {
            ("IC", 200 + rng.below(1801))
        } else {
            ("Sprinter", 10 + rng.below(391))
        };
        let fare = 100 + tenths * 18 / 10;
        writeln!(
            out,
            "{},{card},{station},{y}-{m:02}-{d:02} {hh:02}:{mm:02}:{ss:02},{line},{fare},{}.{}",
            t + 1,
            tenths / 10,
            tenths % 10
        )?;
    }
    out.flush()?;

    println!("data/stations.csv  {STATIONS} rows");
    println!("data/cards.csv     {cards} rows");
    println!("data/trips.csv     {trips} rows");
    Ok(())
}

/// A CSV file with its header line written.
fn csv(path: &str, header: &str) -> std::io::Result<BufWriter<File>> {
    let mut out = BufWriter::new(File::create(path)?);
    writeln!(out, "{header}")?;
    Ok(out)
}

/// SplitMix64: a small fixed pseudo-random generator.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in 0..n.
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Days since 1970-01-01 of a date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day number from `days_from_civil`.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_go_both_ways() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(
            days_from_civil(2027, 1, 1) - days_from_civil(2026, 1, 1),
            365
        );
        for z in days_from_civil(2019, 1, 1)..days_from_civil(2027, 1, 1) {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }

    #[test]
    fn the_generator_is_fixed() {
        // The published first output of SplitMix64 from seed 0.
        assert_eq!(Rng(0).next(), 0xE220_A839_7B1D_CDAF);
    }
}
