-- The five dearest trips, with and without an index on the fare; then
-- trips counted by station (400 groups, skewed) and by card (100 000
-- groups, even), with and without an index on the station.
--   sqlite3 trips.db < sql/order.sql
.read sql/reset.sql
.timer on
.echo on

EXPLAIN QUERY PLAN
SELECT trip_id, fare_cents FROM trips ORDER BY fare_cents DESC, trip_id LIMIT 5;
SELECT trip_id, fare_cents FROM trips ORDER BY fare_cents DESC, trip_id LIMIT 5;
-- The same sort with no LIMIT; .once sends the million rows to nowhere.
.once /dev/null
SELECT trip_id, fare_cents FROM trips ORDER BY fare_cents DESC, trip_id;

CREATE INDEX trips_fare ON trips(fare_cents);
EXPLAIN QUERY PLAN
SELECT trip_id, fare_cents FROM trips ORDER BY fare_cents DESC, trip_id LIMIT 5;
SELECT trip_id, fare_cents FROM trips ORDER BY fare_cents DESC, trip_id LIMIT 5;

EXPLAIN QUERY PLAN
SELECT station_id, count(*) AS n FROM trips GROUP BY station_id ORDER BY n DESC LIMIT 3;
SELECT station_id, count(*) AS n FROM trips GROUP BY station_id ORDER BY n DESC LIMIT 3;
SELECT card_id, count(*) AS n FROM trips GROUP BY card_id ORDER BY n DESC, card_id LIMIT 3;

CREATE INDEX trips_station ON trips(station_id);
EXPLAIN QUERY PLAN
SELECT station_id, count(*) AS n FROM trips GROUP BY station_id ORDER BY n DESC LIMIT 3;
SELECT station_id, count(*) AS n FROM trips GROUP BY station_id ORDER BY n DESC LIMIT 3;
