-- Trips per card and day: nearly a million groups, under three memory limits.
-- After each run, the profile written to profile.json says how much memory
-- the query used and how many bytes it spilled to disk.
--   duckdb trips.duckdb < duck/memory.sql
--   python3 duck.py duck/memory.sql trips.duckdb
.timer on
SET threads = 2;

SET memory_limit = '1GB';
PRAGMA enable_profiling = 'json';
PRAGMA profiling_output = 'profile.json';
SELECT count(*) AS groups, max(trips) AS most
FROM (SELECT card_id, started_at::DATE AS day, count(*) AS trips, sum(fare_cents) AS fares
      FROM trips GROUP BY card_id, day);
PRAGMA disable_profiling;
RESET memory_limit;
SELECT system.peak_buffer_memory, system.total_bytes_spilled FROM read_json('profile.json');

SET memory_limit = '30MB';
PRAGMA enable_profiling = 'json';
PRAGMA profiling_output = 'profile.json';
SELECT count(*) AS groups, max(trips) AS most
FROM (SELECT card_id, started_at::DATE AS day, count(*) AS trips, sum(fare_cents) AS fares
      FROM trips GROUP BY card_id, day);
PRAGMA disable_profiling;
RESET memory_limit;
SELECT system.peak_buffer_memory, system.total_bytes_spilled FROM read_json('profile.json');

SET memory_limit = '15MB';
SELECT count(*) AS groups, max(trips) AS most
FROM (SELECT card_id, started_at::DATE AS day, count(*) AS trips, sum(fare_cents) AS fares
      FROM trips GROUP BY card_id, day);
