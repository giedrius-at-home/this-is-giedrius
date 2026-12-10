"""Is the file the lab wrote by hand a real Parquet file? Ask two readers
that share no code with the lab, or with each other.

    python3 py/open_file.py

It reads trips.parquet from the folder you run it in.
"""

import duckdb
import pyarrow.parquet as pq

PATH = "trips.parquet"

# pyarrow: the schema it found, and the rows.
table = pq.read_table(PATH)
print(table.schema)
print(table.num_rows, "rows; the rows 8 to 11:")
for row in table.slice(8, 4).to_pylist():
    print(" ", *row.values())

# pyarrow: the footer, with nothing but the tail and the footer read.
meta = pq.read_metadata(PATH)
print()
print("footer:", meta.serialized_size, "bytes, written by", repr(meta.created_by))
print("row groups:", meta.num_row_groups, "of", [meta.row_group(g).num_rows for g in range(2)], "rows")
chunk = meta.row_group(0).column(2)
print(chunk.path_in_schema, chunk.encodings, chunk.compression)
print("  dictionary page at", chunk.dictionary_page_offset, "data page at", chunk.data_page_offset)
print("  total_compressed_size", chunk.total_compressed_size)
stats = chunk.statistics
print("  min", repr(stats.min), "max", repr(stats.max), "nulls", stats.null_count)

# DuckDB: the same rows, and one line for each column chunk.
rows = duckdb.sql(f"SELECT * FROM '{PATH}'").fetchall()
same = rows == [tuple(row.values()) for row in table.to_pylist()]
print()
print("DuckDB read", len(rows), "rows, the same as pyarrow's:", same)
duckdb.sql(
    f"""
    SELECT row_group_id AS rg, path_in_schema AS col,
           dictionary_page_offset AS dict_at, data_page_offset AS data_at,
           total_compressed_size AS bytes
    FROM parquet_metadata('{PATH}')
    """
).show()
