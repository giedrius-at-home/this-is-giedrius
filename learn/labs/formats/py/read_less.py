"""Read two columns of the journeys of one station, from the file in
arrival order and from the sorted one, and see what the reader was
spared.

    python3 py/read_less.py

It reads arrival.parquet and sorted.parquet, which sort_and_stats.py
writes.
"""

import duckdb
import pyarrow.dataset as ds
import pyarrow.parquet as pq

STATION = "Leiden Centraal"
TWO = ["station", "fare_cents"]
ONE = [("station", "=", STATION)]

for path in ["arrival.parquet", "sorted.parquet"]:
    print(path)
    reads = {
        "everything": pq.read_table(path),
        "two columns": pq.read_table(path, columns=TWO),
        "two columns, one station": pq.read_table(path, columns=TWO, filters=ONE),
    }
    for what, table in reads.items():
        print(f"  {what:26}{table.num_rows:>9,} rows {table.nbytes:>12,} bytes in memory")

    # The row groups whose statistics do not rule the station out.
    fragment = next(ds.dataset(path).get_fragments())
    kept = fragment.split_by_row_group(ds.field("station") == STATION)
    groups = pq.read_metadata(path).num_row_groups
    print(f"  row groups that may hold {STATION}: {len(kept)} of {groups}")

    # DuckDB runs the query and prints its plan with what each step did.
    query = f"SELECT sum(fare_cents) FROM '{path}' WHERE station = '{STATION}'"
    print(duckdb.sql("EXPLAIN ANALYZE " + query).fetchall()[0][-1])
