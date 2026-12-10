-- Load the three CSV files into a DuckDB database file. From the lab's folder:
--   duckdb trips.duckdb < duck/load.sql
--   python3 duck.py duck/load.sql trips.duckdb
.timer on
CREATE TABLE stations AS FROM read_csv('data/stations.csv');
CREATE TABLE cards AS FROM read_csv('data/cards.csv');
CREATE TABLE trips AS FROM read_csv('data/trips.csv');
DESCRIBE trips;
