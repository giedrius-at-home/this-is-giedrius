-- What the statistics say about city and province, against the truth.
--   sqlite3 trips.db < sql/estimate.sql
.read sql/reset.sql
.echo on

CREATE INDEX stations_city ON stations(city);
CREATE INDEX stations_province ON stations(province);
ANALYZE;
SELECT * FROM sqlite_stat1 WHERE tbl = 'stations';

SELECT count(*) FROM stations WHERE city = 'City 7';
SELECT count(*) FROM stations WHERE province = 'Limburg';
SELECT count(*) FROM stations WHERE city = 'City 7' AND province = 'Limburg';
SELECT count(*) FROM stations WHERE city = 'City 7' AND province = 'Utrecht';
EXPLAIN QUERY PLAN
SELECT * FROM stations WHERE city = 'City 7' AND province = 'Limburg';

CREATE INDEX stations_city_province ON stations(city, province);
ANALYZE;
SELECT * FROM sqlite_stat1 WHERE tbl = 'stations';
