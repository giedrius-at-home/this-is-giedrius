CREATE TABLE calendars (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    is_primary INTEGER NOT NULL,
    owned INTEGER NOT NULL,
    role TEXT NOT NULL
);
CREATE TABLE entries (
    id INTEGER PRIMARY KEY,
    calendar_id TEXT NOT NULL,
    google_id TEXT,
    title TEXT NOT NULL,
    location TEXT NOT NULL DEFAULT '',
    all_day INTEGER NOT NULL,
    first_day TEXT NOT NULL,
    last_day TEXT NOT NULL,
    starts_at TEXT,
    ends_at TEXT,
    repeating INTEGER NOT NULL DEFAULT 0,
    origin TEXT NOT NULL,
    plain INTEGER NOT NULL DEFAULT 0,
    removed INTEGER NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX entries_by_google ON entries(calendar_id, google_id);
CREATE INDEX entries_by_day ON entries(first_day, last_day);
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
