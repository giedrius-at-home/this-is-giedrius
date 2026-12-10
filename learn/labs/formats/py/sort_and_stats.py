"""Write the table twice, in the order the rows arrived and sorted by
station, and print what the statistics of every row group then say.

    .venv/bin/python py/sort_and_stats.py

It reads trips.csv and writes arrival.parquet and sorted.parquet, both
in row groups of 10 000 rows.
"""

import os

import pyarrow.parquet as pq

import trips

STATION = "Leiden Centraal"
COLUMN = 2  # station is the third column of the schema

table = trips.read()
pq.write_table(table, "arrival.parquet", row_group_size=10_000)
pq.write_table(table.sort_by("station"), "sorted.parquet", row_group_size=10_000)

for path in ["arrival.parquet", "sorted.parquet"]:
    meta = pq.read_metadata(path)
    print()
    print(f"{path}: {os.path.getsize(path):,} bytes, {meta.num_row_groups} row groups")
    may_match = 0
    for g in range(meta.num_row_groups):
        chunk = meta.row_group(g).column(COLUMN)
        low, high = chunk.statistics.min, chunk.statistics.max
        # A group can hold the station only if it lies between the two.
        hit = low <= STATION <= high
        may_match += hit
        mark = "   may match" if hit else ""
        size = chunk.total_compressed_size
        print(f"  row group {g:>2} {size:>9,} bytes of station, {low!r} to {high!r}{mark}")
    print(f"  {STATION}: {may_match} of {meta.num_row_groups} row groups may match")
