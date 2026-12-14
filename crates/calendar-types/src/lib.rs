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
