"""Times pyarrow reading one column of a Parquet file, to set beside the
reader's `parquet-reader bench FILE COLUMN`.

    python3 tools/time_pyarrow.py ~/pq-data/trips-1m.parquet trip_id

It reads the column with `pyarrow.parquet.read_table(columns=[COLUMN])`,
the best of 5 runs, once on one thread and once on all of them, and
prints rows a second for each. The file is read into memory first, as the
bench command does, so that neither times the disk.
"""

import io
import sys
import time

import pyarrow.parquet as pq


def best(data, column, threads, runs=5):
    fastest = float("inf")
    rows = 0
    for _ in range(runs):
        start = time.perf_counter()
        table = pq.read_table(io.BytesIO(data), columns=[column], use_threads=threads)
        fastest = min(fastest, time.perf_counter() - start)
        rows = table.num_rows
    return rows, fastest


def main(args):
    if len(args) != 2:
        sys.exit(__doc__)
    path, column = args
    with open(path, "rb") as f:
        data = f.read()
    for threads in (False, True):
        rows, seconds = best(data, column, threads)
        label = "all threads" if threads else "one thread"
        print(
            f"{column}, {label}: {rows:,} rows in {seconds * 1e3:.1f} ms, "
            f"{rows / seconds / 1e6:.1f} million rows a second"
        )


if __name__ == "__main__":
    main(sys.argv[1:])
