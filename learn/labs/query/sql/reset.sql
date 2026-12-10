-- Back to the tables as they were loaded: no index, no statistics.
-- Every other file in sql/ starts by reading this one, so each can be run
-- again, in any order.
DROP INDEX IF EXISTS trips_station;
DROP INDEX IF EXISTS trips_station_fare;
DROP INDEX IF EXISTS trips_started;
DROP INDEX IF EXISTS trips_fare;
DROP INDEX IF EXISTS stations_city;
DROP INDEX IF EXISTS stations_province;
DROP INDEX IF EXISTS stations_city_province;
DROP TABLE IF EXISTS sqlite_stat1;
DROP TABLE IF EXISTS sqlite_stat4;

-- Open the file again: SQLite keeps statistics it has read in memory
-- until the database is opened anew.
.open trips.db
