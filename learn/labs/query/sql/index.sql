-- One station's trips: with no index, with an index, with a covering
-- index; then one day's trips, through a function and as a range.
--   sqlite3 trips.db < sql/index.sql
.read sql/reset.sql
.timer on
.echo on

EXPLAIN QUERY PLAN SELECT count(*), sum(fare_cents) FROM trips WHERE station_id = 7;
SELECT count(*), sum(fare_cents) FROM trips WHERE station_id = 7;

CREATE INDEX trips_station ON trips(station_id);
EXPLAIN QUERY PLAN SELECT count(*), sum(fare_cents) FROM trips WHERE station_id = 7;
SELECT count(*), sum(fare_cents) FROM trips WHERE station_id = 7;
EXPLAIN QUERY PLAN SELECT count(*) FROM trips WHERE station_id = 7;

CREATE INDEX trips_station_fare ON trips(station_id, fare_cents);
EXPLAIN QUERY PLAN SELECT count(*), sum(fare_cents) FROM trips WHERE station_id = 7;
SELECT count(*), sum(fare_cents) FROM trips WHERE station_id = 7;

CREATE INDEX trips_started ON trips(started_at);
EXPLAIN QUERY PLAN SELECT count(*), sum(fare_cents) FROM trips WHERE date(started_at) = '2026-12-24';
SELECT count(*), sum(fare_cents) FROM trips WHERE date(started_at) = '2026-12-24';
EXPLAIN QUERY PLAN SELECT count(*), sum(fare_cents) FROM trips
  WHERE started_at >= '2026-12-24' AND started_at < '2026-12-25';
SELECT count(*), sum(fare_cents) FROM trips
  WHERE started_at >= '2026-12-24' AND started_at < '2026-12-25';
