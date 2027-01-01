//! The weather now, from Open-Meteo (no key; <https://open-meteo.com>). It is
//! told a town's name and then that town's position, nothing else.

use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use calendar_types::{Sky, Weather};
use serde::Deserialize;

const TOWNS: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";
const TIMEOUT: Duration = Duration::from_secs(5);
/// How long an answer is given again without asking.
const KEEP: Duration = Duration::from_secs(900);
/// The longest name of a place, in characters.
const MAX_PLACE: usize = 80;
/// Snow on the ground from this depth on, in metres.
const LIES: f64 = 0.02;

/// The last answer, and what it was asked for.
static LAST: LazyLock<Mutex<Option<(Ask, Instant, Weather)>>> = LazyLock::new(Mutex::default);

/// The town to look for, and the time zone it must be in when the zone is
/// all that is known.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ask {
    town: String,
    zone: Option<String>,
}

/// `place` as the owner wrote it, or else the town a time zone is named
/// after: `Europe/Amsterdam` is Amsterdam.
fn ask(place: &str, zone: &str) -> Result<Ask, String> {
    let place = place.trim();
    if place.chars().count() > MAX_PLACE || zone.len() > MAX_PLACE {
        return Err("That is too long for the name of a place.".to_owned());
    }
    if !place.is_empty() {
        return Ok(Ask {
            town: place.to_owned(),
            zone: None,
        });
    }
    match zone.rsplit_once('/') {
        Some((area, town)) if area != "Etc" && !town.is_empty() => Ok(Ask {
            town: town.replace('_', " "),
            zone: Some(zone.to_owned()),
        }),
        _ => Err("The time zone names no town.".to_owned()),
    }
}

#[derive(Deserialize)]
struct Towns {
    #[serde(default)]
    results: Vec<Town>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Town {
    name: String,
    latitude: f64,
    longitude: f64,
    #[serde(default)]
    timezone: String,
}

/// The first town found, in the zone asked for when there is one.
fn pick(towns: Towns, ask: &Ask) -> Result<Town, String> {
    let found = towns
        .results
        .into_iter()
        .find(|t| ask.zone.as_ref().is_none_or(|zone| t.timezone == *zone));
    found.ok_or_else(|| format!("No place called {} was found.", ask.town))
}

#[derive(Deserialize)]
struct Forecast {
    current: Current,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f64,
    weather_code: u8,
    wind_speed_10m: f64,
    #[serde(default)]
    snow_depth: Option<f64>,
}

/// What a WMO weather code looks like.
fn sky(code: u8) -> Sky {
    match code {
        0..=1 => Sky::Clear,
        45..=48 => Sky::Fog,
        51..=67 | 80..=82 | 95..=99 => Sky::Rain,
        71..=77 | 85..=86 => Sky::Snow,
        _ => Sky::Cloudy,
    }
}

fn read(place: String, forecast: &Forecast) -> Weather {
    let now = &forecast.current;
    Weather {
        place,
        sky: sky(now.weather_code),
        celsius: now.temperature_2m,
        wind_kmh: now.wind_speed_10m,
        snow_lies: now.snow_depth.is_some_and(|m| m >= LIES),
    }
}

fn get<T: serde::de::DeserializeOwned>(
    http: &reqwest::blocking::Client,
    address: &str,
    query: &[(&str, &str)],
) -> Result<T, String> {
    let address = reqwest::Url::parse_with_params(address, query).map_err(|e| e.to_string())?;
    let answer = http
        .get(address)
        .send()
        .map_err(|_| "The weather service did not answer.".to_owned())?;
    if !answer.status().is_success() {
        return Err(format!("The weather service said {}.", answer.status()));
    }
    answer
        .json()
        .map_err(|_| "The weather service's answer could not be read.".to_owned())
}

/// The weather at `place`, or without one where `zone` (an IANA time zone,
/// the device's own) is.
pub fn now(place: &str, zone: &str) -> Result<Weather, String> {
    let ask = ask(place, zone)?;
    let last = || LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((asked, at, weather)) = &*last()
        && *asked == ask
        && at.elapsed() < KEEP
    {
        return Ok(weather.clone());
    }
    let http = reqwest::blocking::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let town = pick(
        get(&http, TOWNS, &[("name", &ask.town), ("count", "10")])?,
        &ask,
    )?;
    let forecast = get(
        &http,
        FORECAST,
        &[
            ("latitude", &format!("{:.2}", town.latitude)),
            ("longitude", &format!("{:.2}", town.longitude)),
            (
                "current",
                "temperature_2m,weather_code,wind_speed_10m,snow_depth",
            ),
        ],
    )?;
    let weather = read(town.name, &forecast);
    *last() = Some((ask, Instant::now(), weather.clone()));
    Ok(weather)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_names_its_town_and_a_place_goes_before_it() {
        let zone = ask(" ", "America/New_York").unwrap();
        assert_eq!(zone.town, "New York");
        assert_eq!(zone.zone.as_deref(), Some("America/New_York"));
        let place = ask(" Oslo ", "America/New_York").unwrap();
        assert_eq!((place.town.as_str(), place.zone), ("Oslo", None));
        assert!(ask("", "UTC").is_err());
        assert!(ask("", "Etc/GMT+1").is_err());
        assert!(ask(&"x".repeat(81), "").is_err());
    }

    #[test]
    fn the_town_is_the_one_in_the_zone() {
        let towns = || -> Towns {
            serde_json::from_str(
                r#"{"results":[
                    {"name":"Oslo","latitude":48.2,"longitude":-97.1,"timezone":"America/Chicago"},
                    {"name":"Oslo","latitude":59.9,"longitude":10.7,"timezone":"Europe/Oslo"}]}"#,
            )
            .unwrap()
        };
        let by_zone = pick(towns(), &ask("", "Europe/Oslo").unwrap()).unwrap();
        assert!((by_zone.latitude - 59.9).abs() < 1e-9);
        let by_name = pick(towns(), &ask("Oslo", "").unwrap()).unwrap();
        assert!((by_name.latitude - 48.2).abs() < 1e-9);
        // Open-Meteo leaves `results` out when it finds none.
        let none: Towns = serde_json::from_str(r#"{"generationtime_ms":0.5}"#).unwrap();
        assert!(pick(none, &ask("Nowhere", "").unwrap()).is_err());
    }

    #[test]
    fn a_forecast_is_read() {
        let forecast: Forecast = serde_json::from_str(
            r#"{"latitude":59.9,"current_units":{"snow_depth":"m"},"current":{"time":"2026-12-20T09:00",
                "interval":900,"temperature_2m":-3.4,"weather_code":73,"wind_speed_10m":14.8,"snow_depth":0.21}}"#,
        )
        .unwrap();
        let weather = read("Oslo".to_owned(), &forecast);
        assert_eq!(weather.sky, Sky::Snow);
        assert!(weather.snow_lies);
        assert!((weather.celsius + 3.4).abs() < 1e-9);
    }

    #[test]
    fn a_code_is_a_sky() {
        for (code, want) in [
            (0, Sky::Clear),
            (2, Sky::Cloudy),
            (3, Sky::Cloudy),
            (48, Sky::Fog),
            (61, Sky::Rain),
            (67, Sky::Rain),
            (75, Sky::Snow),
            (81, Sky::Rain),
            (86, Sky::Snow),
            (95, Sky::Rain),
        ] {
            assert_eq!(sky(code), want, "{code}");
        }
    }
}
