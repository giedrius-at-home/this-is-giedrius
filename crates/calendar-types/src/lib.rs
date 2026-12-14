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
    fn a_role_has_a_label() {
        assert_eq!(Role::Events.label(), "Events");
        assert_eq!(Role::Details.label(), "Details");
        assert_eq!(Role::NotRead.label(), "Not read");
    }
}
