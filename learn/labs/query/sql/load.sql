-- Load the three CSV files into SQLite, with the types of the course and
-- no keys or indexes: the tables as a CSV file lands.
-- Run from the lab's folder: sqlite3 trips.db < sql/load.sql
.bail on
CREATE TABLE stations(station_id INTEGER, name TEXT, city TEXT, province TEXT);
CREATE TABLE cards(card_id INTEGER, card_type TEXT, issued_on TEXT);
CREATE TABLE trips(
  trip_id     INTEGER,
  card_id     INTEGER,
  station_id  INTEGER,
  started_at  TEXT,
  line        TEXT,
  fare_cents  INTEGER,
  distance_km REAL
);
.import --csv --skip 1 data/stations.csv stations
.import --csv --skip 1 data/cards.csv cards
.import --csv --skip 1 data/trips.csv trips
SELECT 'stations', count(*) FROM stations
UNION ALL SELECT 'cards', count(*) FROM cards
UNION ALL SELECT 'trips', count(*) FROM trips;
