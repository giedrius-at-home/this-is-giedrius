-- Fares by province for the stations of City 7: a join of trips and
-- stations, planned with no statistics, then again after ANALYZE.
--   sqlite3 trips.db < sql/join.sql
.read sql/reset.sql
.timer on
.echo on

EXPLAIN QUERY PLAN
SELECT s.province, count(*), sum(t.fare_cents)
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE s.city = 'City 7'
GROUP BY s.province;
SELECT s.province, count(*), sum(t.fare_cents)
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE s.city = 'City 7'
GROUP BY s.province;

ANALYZE;
SELECT * FROM sqlite_stat1;

EXPLAIN QUERY PLAN
SELECT s.province, count(*), sum(t.fare_cents)
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE s.city = 'City 7'
GROUP BY s.province;
SELECT s.province, count(*), sum(t.fare_cents)
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE s.city = 'City 7'
GROUP BY s.province;
