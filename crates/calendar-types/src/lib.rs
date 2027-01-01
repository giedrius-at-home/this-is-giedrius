//! Calendar: what the backend keeps of the owner's calendars. Plain data.
//! Days are `YYYY-MM-DD` text; times are RFC 3339 with an offset. Only a
//! title, times and a location are kept, never a description or guests.

use serde::{Deserialize, Serialize};

/// Where an entry came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Google,
    App,
}

/// What is done with a calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Its entries are read as events.
    Events,
    /// Its entries are read with their details.
    Details,
    /// Not read at all.
    NotRead,
}

impl Role {
    /// Every role, in the order a choice lists them.
    pub const ALL: [Self; 3] = [Self::Events, Self::Details, Self::NotRead];

    /// What the settings call it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Events => "Events",
            Self::Details => "Details",
            Self::NotRead => "Not read",
        }
    }
}

/// One entry of a calendar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// The backend's own, stable across syncs.
    pub id: String,
    /// Google's calendar id; empty for an app entry with no calendar.
    pub calendar_id: String,
    pub google_id: Option<String>,
    /// "(No title)" when Google sends none.
    pub title: String,
    /// Empty when there is none.
    pub location: String,
    pub all_day: bool,
    pub first_day: String,
    /// Inclusive.
    pub last_day: String,
    /// None when all day.
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub repeating: bool,
    pub origin: Origin,
    pub plain: bool,
    pub removed: bool,
}

/// A calendar and what is done with it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalendarInfo {
    pub id: String,
    pub name: String,
    pub primary: bool,
    pub owned: bool,
    pub role: Role,
}

/// What one read of one calendar returned, before it has ids of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Read {
    pub google_id: String,
    pub title: String,
    pub location: String,
    pub all_day: bool,
    pub first_day: String,
    pub last_day: String,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub repeating: bool,
}

/// What the Calendar settings show: the Google client and connection,
/// the last sync and the calendars, with what comes up next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// A client id and secret are saved; never the values themselves.
    pub client_saved: bool,
    /// A refresh token is saved.
    pub connected: bool,
    /// The app's address Google sends the owner back to.
    pub address: String,
    /// RFC 3339; None before the first sync that went well.
    pub last_sync: Option<String>,
    /// Empty when the last sync went well; "Sign in again" when Google no
    /// longer accepts the sign-in.
    pub error: String,
    pub calendars: Vec<CalendarInfo>,
    /// The next ten entries from today, not removed.
    pub coming_up: Vec<Entry>,
}

/// What the owner can and cannot do for now, in their own words: one note
/// for every app, true until they change it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralNote {
    pub can: String,
    pub cannot: String,
    /// The day it was last saved, `YYYY-MM-DD`; empty before the first.
    pub updated_on: String,
}

impl GeneralNote {
    /// The longest either side may be, in characters.
    pub const MAX: usize = 600;

    pub fn is_empty(&self) -> bool {
        self.can.trim().is_empty() && self.cannot.trim().is_empty()
    }

    /// The note as a model is told it, on one line; empty without one.
    pub fn told(&self) -> String {
        let quoted = |text: &str| {
            let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
            line.replace('"', "'")
        };
        [("Can do", &self.can), ("Cannot do", &self.cannot)]
            .into_iter()
            .map(|(what, text)| (what, quoted(text)))
            .filter(|(_, text)| !text.is_empty())
            .map(|(what, text)| format!("{what}: \"{text}\"."))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// What the sky does, as far as it changes how a day looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sky {
    #[default]
    Clear,
    Cloudy,
    Fog,
    Rain,
    Snow,
}

impl Sky {
    pub fn word(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Cloudy => "cloudy",
            Self::Fog => "fog",
            Self::Rain => "rain",
            Self::Snow => "snow",
        }
    }
}

/// The weather now, at one place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    /// The town it is for.
    pub place: String,
    pub sky: Sky,
    /// Degrees Celsius.
    pub celsius: f64,
    pub wind_kmh: f64,
    /// Snow lies on the ground, whatever falls now.
    #[serde(default)]
    pub snow_lies: bool,
}

/// The Google OAuth client the owner saves, and the app's address. Its
/// `Debug` leaves the secret out.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct ClientDraft {
    pub client_id: String,
    pub client_secret: String,
    pub address: String,
}

impl std::fmt::Debug for ClientDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientDraft")
            .field("client_id", &self.client_id)
            .field("client_secret", &"<redacted>")
            .field("address", &self.address)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_told_on_one_line() {
        let note = GeneralNote {
            can: "Long walks,\nswimming".into(),
            cannot: "Anything \"heavy\"".into(),
            updated_on: "2026-12-20".into(),
        };
        assert_eq!(
            note.told(),
            "Can do: \"Long walks, swimming\". Cannot do: \"Anything 'heavy'\"."
        );
        let one_side = GeneralNote {
            cannot: "Run".into(),
            ..GeneralNote::default()
        };
        assert_eq!(one_side.told(), "Cannot do: \"Run\".");
        assert!(!one_side.is_empty());
        assert_eq!(GeneralNote::default().told(), "");
    }

    #[test]
    fn a_role_has_a_label() {
        assert_eq!(Role::Events.label(), "Events");
        assert_eq!(Role::Details.label(), "Details");
        assert_eq!(Role::NotRead.label(), "Not read");
    }
}
