-- One query on one thread, then on all of them; each run twice.
--   duckdb trips.duckdb < duck/threads.sql
--   python3 duck.py duck/threads.sql trips.duckdb
.timer on
SELECT current_setting('threads') AS threads;
SET threads = 1;
SELECT c.card_type, s.province, count(*) AS trips, sum(t.fare_cents) AS fares
FROM trips t
JOIN cards c ON c.card_id = t.card_id
JOIN stations s ON s.station_id = t.station_id
GROUP BY ALL ORDER BY fares DESC LIMIT 3;
SELECT c.card_type, s.province, count(*) AS trips, sum(t.fare_cents) AS fares
FROM trips t
JOIN cards c ON c.card_id = t.card_id
JOIN stations s ON s.station_id = t.station_id
GROUP BY ALL ORDER BY fares DESC LIMIT 3;
RESET threads;
SELECT current_setting('threads') AS threads;
SELECT c.card_type, s.province, count(*) AS trips, sum(t.fare_cents) AS fares
FROM trips t
JOIN cards c ON c.card_id = t.card_id
JOIN stations s ON s.station_id = t.station_id
GROUP BY ALL ORDER BY fares DESC LIMIT 3;
SELECT c.card_type, s.province, count(*) AS trips, sum(t.fare_cents) AS fares
FROM trips t
JOIN cards c ON c.card_id = t.card_id
JOIN stations s ON s.station_id = t.station_id
GROUP BY ALL ORDER BY fares DESC LIMIT 3;
