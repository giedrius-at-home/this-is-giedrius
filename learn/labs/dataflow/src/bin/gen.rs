//! Writes `data/stations.csv` and `data/trips.csv`:
//!
//!     cargo run --release --bin gen -- [scale] [seed] [skew]
//!
//! Scale 1 (the default) is 1 000 000 trips on 100 000 cards; 0.1 is a
//! tenth. `stations` always has 400 rows. The seed (42 unless given) fixes
//! every value. The skew (1 unless given) is the exponent s of Zipf's law:
//! the station of rank r gets a share of the trips in proportion to 1/rˢ,
//! so 0 spreads them evenly and 1 gives station 1 about 15% of them.
//! Station 1 plays Utrecht Centraal and station 2 Amsterdam Centraal.

use std::fs::{self, File};
use std::io::{BufWriter, Write};

const STATIONS: u64 = 400;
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
    let arg = |i: usize, default: f64| -> f64 {
        args.get(i)
            .map_or(default, |a| a.parse().expect("a number"))
    };
    let (scale, seed, skew) = (arg(0, 1.0), arg(1, 42.0) as u64, arg(2, 1.0));
    let trips = (scale * 1_000_000.0).round() as u64;
    let cards = ((scale * 100_000.0).round() as u64).max(1);
    fs::create_dir_all("data")?;

    let mut out = BufWriter::new(File::create("data/stations.csv")?);
    writeln!(out, "station_id,name,city,province")?;
    for s in 1..=STATIONS {
        let name = match s {
            1 => "Utrecht Centraal".to_owned(),
            2 => "Amsterdam Centraal".to_owned(),
            _ => format!("Station {s}"),
        };
        let city = (s - 1) % 120 + 1;
        writeln!(
            out,
            "{s},{name},City {city},{}",
            PROVINCES[((city - 1) % 12) as usize]
        )?;
    }
    out.flush()?;

    // Whole-number weights, so that a draw is the same on every machine.
    let mut cumulative = Vec::new();
    let mut total = 0;
    for r in 1..=STATIONS {
        total += (1e9 * (r as f64).powf(-skew)).round() as u64;
        cumulative.push(total);
    }
    let mut rng = Rng(seed ^ 0x7121);
    let mut out = BufWriter::new(File::create("data/trips.csv")?);
    writeln!(
        out,
        "trip_id,card_id,station_id,started_at,line,fare_cents,distance_km"
    )?;
    for t in 0..trips {
        let card = 1 + rng.below(cards);
        let pick = rng.below(total);
        let station = 1 + cumulative.partition_point(|&c| c <= pick);
        // Through 2026 in time order, as a log of check-ins is written.
        let (m, d) = month_day(t * 365 / trips);
        let second = 5 * 3600 + rng.below(19 * 3600);
        let (hh, mm, ss) = (second / 3600, second / 60 % 60, second % 60);
        let (line, tenths) = if rng.below(100) < 30 {
            ("IC", 200 + rng.below(1801))
        } else {
            ("Sprinter", 10 + rng.below(391))
        };
        writeln!(
            out,
            "{},{card},{station},2026-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02},{line},{},{}.{}",
            t + 1,
            100 + tenths * 18 / 10,
            tenths / 10,
            tenths % 10
        )?;
    }
    out.flush()?;

    println!("data/stations.csv  {STATIONS} rows");
    println!("data/trips.csv     {trips} rows, skew {skew}");
    println!("schema of trips: {}", dataflow_lab::SCHEMA);
    Ok(())
}

/// Month and day of day `n` (0 is 1 January) of 2026, not a leap year.
fn month_day(mut n: u64) -> (u64, u64) {
    let lengths = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 1;
    for length in lengths {
        if n < length {
            break;
        }
        n -= length;
        month += 1;
    }
    (month, n + 1)
}

/// SplitMix64: a small fixed pseudo-random generator.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) % n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_year_has_its_days() {
        assert_eq!(month_day(0), (1, 1));
        assert_eq!(month_day(58), (2, 28));
        assert_eq!(month_day(59), (3, 1));
        assert_eq!(month_day(364), (12, 31));
    }
}
