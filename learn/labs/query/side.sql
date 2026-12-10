-- Three questions, timed, in either engine. The SQL is the same for both.
-- From the lab's folder, with no indexes left in SQLite:
--   sqlite3 trips.db < sql/reset.sql
--   sqlite3 trips.db < side.sql
--   python3 duck.py side.sql trips.duckdb    (or: duckdb trips.duckdb < side.sql)
-- Both engines collect their statistics first.
ANALYZE;
.timer on

-- December's fares by province: a join and an aggregate.
SELECT s.province, count(*) AS trips, sum(t.fare_cents) AS fares
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE t.started_at >= '2026-12-01'
GROUP BY s.province ORDER BY fares DESC LIMIT 3;

-- The busiest cards: 100 000 groups.
SELECT card_id, count(*) AS n FROM trips
GROUP BY card_id ORDER BY n DESC, card_id LIMIT 3;

-- Intercity trips from each station in Zeeland, as a correlated subquery.
SELECT count(*) AS stations, sum(ic) AS ic_trips FROM (
  SELECT s.station_id,
         (SELECT count(*) FROM trips t
          WHERE t.station_id = s.station_id AND t.line = 'IC') AS ic
  FROM stations s WHERE s.province = 'Zeeland');
