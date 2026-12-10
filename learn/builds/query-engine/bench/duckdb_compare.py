"""The build's two measured queries in DuckDB, on the files `qe gen` wrote.

    python3 bench/duckdb_compare.py ~/qe-data
    python3 bench/duckdb_compare.py ~/qe-data shuffled

DuckDB first reads trips.csv into a table in memory, with the same types
as the build's schema, in the file's order or, with `shuffled`, in a
random one; only the queries are timed, the best of three, on one thread
and then on all. It needs DuckDB's Python module (`pip install duckdb`)
and nothing else.
"""

import os
import sys
import time

import duckdb

DECEMBER, NEXT_YEAR = 1_796_083_200, 1_798_761_600

QUERIES = {
    "December's fares": f"""
        SELECT sum(fare_cents) FROM trips
        WHERE started_at >= {DECEMBER} AND started_at < {NEXT_YEAR}""",
    "December by station": f"""
        SELECT station_id, count(*), sum(fare_cents), avg(distance_km) FROM trips
        WHERE started_at >= {DECEMBER} AND started_at < {NEXT_YEAR}
        GROUP BY station_id""",
}


def best_of_three(con, sql):
    best, result = float("inf"), None
    for _ in range(3):
        started = time.perf_counter()
        result = con.sql(sql).fetchall()
        best = min(best, time.perf_counter() - started)
    return best, result


def main():
    folder = os.path.expanduser(sys.argv[1] if len(sys.argv) > 1 else "~/qe-data")
    order = " ORDER BY random()" if sys.argv[2:] == ["shuffled"] else ""
    con = duckdb.connect()
    con.sql(f"""
        CREATE TABLE trips AS SELECT * FROM read_csv('{folder}/trips.csv', header = true,
            columns = {{'trip_id': 'BIGINT', 'card_id': 'BIGINT', 'station_id': 'BIGINT',
                        'started_at': 'BIGINT', 'line': 'VARCHAR', 'fare_cents': 'BIGINT',
                        'distance_km': 'DOUBLE'}}){order}""")
    rows = con.sql("SELECT count(*) FROM trips").fetchall()[0][0]
    cores = con.sql("SELECT current_setting('threads')").fetchall()[0][0]
    print(f"DuckDB {duckdb.__version__}, {rows} trips{', shuffled' if order else ''}")
    for threads in [1, cores]:
        con.sql(f"SET threads = {threads}")
        for name, sql in QUERIES.items():
            seconds, result = best_of_three(con, sql)
            print(
                f"{name:<20} {threads} threads {seconds * 1e9 / rows:7.1f} ns a row "
                f"{rows / seconds / 1e6:8.1f} M rows/s  ({len(result)} rows)"
            )
            if len(result) == 1:
                print(f"{'':>20} {result[0]}")


if __name__ == "__main__":
    main()
