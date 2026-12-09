-- The plan of December's fares by province, then the same query run.
--   duckdb trips.duckdb < duck/plan.sql
--   python3 duck.py duck/plan.sql trips.duckdb
EXPLAIN
SELECT s.province, count(*) AS trips, sum(t.fare_cents) AS fares
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE t.started_at >= '2026-12-01'
GROUP BY s.province;
EXPLAIN ANALYZE
SELECT s.province, count(*) AS trips, sum(t.fare_cents) AS fares
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE t.started_at >= '2026-12-01'
GROUP BY s.province;
-- The correlated subquery that SQLite ran once for each station.
EXPLAIN
SELECT s.station_id,
       (SELECT count(*) FROM trips t
        WHERE t.station_id = s.station_id AND t.line = 'IC') AS ic
FROM stations s WHERE s.province = 'Zeeland';
