-- Intercity trips from each station in Zeeland, asked three ways: a
-- correlated subquery, an outer join with an aggregate, an inner join.
--   sqlite3 trips.db < sql/subquery.sql
.read sql/reset.sql
ANALYZE;
.timer on
.echo on

EXPLAIN QUERY PLAN
SELECT s.station_id,
       (SELECT count(*) FROM trips t
        WHERE t.station_id = s.station_id AND t.line = 'IC') AS ic
FROM stations s WHERE s.province = 'Zeeland';
SELECT count(*) AS stations, sum(ic) AS ic_trips FROM (
  SELECT s.station_id,
         (SELECT count(*) FROM trips t
          WHERE t.station_id = s.station_id AND t.line = 'IC') AS ic
  FROM stations s WHERE s.province = 'Zeeland');

EXPLAIN QUERY PLAN
SELECT s.station_id, count(t.trip_id) AS ic
FROM stations s LEFT JOIN trips t ON t.station_id = s.station_id AND t.line = 'IC'
WHERE s.province = 'Zeeland'
GROUP BY s.station_id;
SELECT count(*) AS stations, sum(ic) AS ic_trips FROM (
  SELECT s.station_id, count(t.trip_id) AS ic
  FROM stations s LEFT JOIN trips t ON t.station_id = s.station_id AND t.line = 'IC'
  WHERE s.province = 'Zeeland'
  GROUP BY s.station_id);

EXPLAIN QUERY PLAN
SELECT s.station_id, count(*) AS ic
FROM trips t JOIN stations s ON s.station_id = t.station_id
WHERE s.province = 'Zeeland' AND t.line = 'IC'
GROUP BY s.station_id;
SELECT count(*) AS stations, sum(ic) AS ic_trips FROM (
  SELECT s.station_id, count(*) AS ic
  FROM trips t JOIN stations s ON s.station_id = t.station_id
  WHERE s.province = 'Zeeland' AND t.line = 'IC'
  GROUP BY s.station_id);
