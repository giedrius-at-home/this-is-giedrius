"""One table, six Parquet files: what compression, the dictionary and the
size of a row group each do to the size of the file.

    .venv/bin/python py/write_settings.py

It reads trips.csv and writes plain.parquet, dictionary.parquet,
snappy.parquet, zstd.parquet, snappy_plain.parquet and
small_groups.parquet beside it.
"""

import os

import pyarrow.parquet as pq

import trips

table = trips.read()
print(table.schema)
print(f"{table.num_rows:,} rows, {os.path.getsize('trips.csv'):,} bytes as CSV")

# What each file is written with. An empty entry is pyarrow's own
# choice: a dictionary for every column, then Snappy.
SETTINGS = {
    "plain": {"compression": "none", "use_dictionary": False},
    "dictionary": {"compression": "none"},
    "snappy": {},
    "zstd": {"compression": "zstd"},
    "snappy_plain": {"use_dictionary": False},
    "small_groups": {"row_group_size": 10_000},
}

files = {}
for name, options in SETTINGS.items():
    path = f"{name}.parquet"
    pq.write_table(table, path, **options)
    meta = pq.read_metadata(path)
    # The bytes of each column in the file, added up over the row groups.
    by_column = [0] * meta.num_columns
    for g in range(meta.num_row_groups):
        for c in range(meta.num_columns):
            by_column[c] += meta.row_group(g).column(c).total_compressed_size
    files[name] = (os.path.getsize(path), meta.num_row_groups, meta.serialized_size, by_column)

print()
print(f"{'file':22}{'bytes':>12}{'row groups':>12}{'footer':>9}")
for name, (size, groups, footer, _) in files.items():
    print(f"{name + '.parquet':22}{size:>12,}{groups:>12}{footer:>9,}")

print()
print(f"{'bytes of each column':22}" + "".join(f"{name:>14}" for name in files))
for c, column in enumerate(table.schema.names):
    print(f"{column:22}" + "".join(f"{f[3][c]:>14,}" for f in files.values()))
