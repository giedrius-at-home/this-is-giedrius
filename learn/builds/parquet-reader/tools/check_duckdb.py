"""Checks the dumps that make_files.py wrote against DuckDB's reading.

    python3 tools/check_duckdb.py tests/data

For every `X.parquet` with an `X.json` beside it, DuckDB reads the file,
and every value of every column, every row group's row count and the
metadata of every column chunk must be what the dump says pyarrow read.
So two readers that share no code agree on the files the tests use. It
needs the `duckdb` Python module and nothing else, and it prints one line
a file. It is not needed to run the tests.
"""

import json
import math
import os
import sys

import duckdb


def expression(name, kind, logical):
    """A SQL expression that gives the column's stored (physical) values."""
    quoted = '"' + name + '"'
    kind = kind.upper()
    if kind.startswith("TIMESTAMP"):
        # Nanoseconds since 1970 in UTC, then the file's own unit.
        per = 1_000_000 if "MILLIS=MILLI" in logical else 1_000 if "MICROS=MICRO" in logical else 1
        return f"epoch_ns(CAST({quoted} AS TIMESTAMP_NS)) // {per}"
    if kind == "DATE":
        return f"({quoted} - DATE '1970-01-01')"
    if kind.startswith("DECIMAL"):
        scale = int(kind.split(",")[1].rstrip(")"))
        return f"CAST({quoted} * {10 ** scale} AS BIGINT)"
    return quoted


def physical(value, column, kind, width):
    if value is None:
        return None
    if kind.upper().startswith("DECIMAL"):
        return value.to_bytes(int(width), "big", signed=True).hex()
    if isinstance(value, float):
        return value if math.isfinite(value) else repr(value)
    if isinstance(value, (bytes, bytearray)):
        return bytes(value).hex()
    return value


def check(path, expected):
    con = duckdb.connect()
    # A time zone in the timestamps is UTC: compare them in UTC.
    con.execute("SET TimeZone = 'UTC'")
    kinds = dict(con.execute(
        "SELECT column_name, column_type FROM (DESCRIBE SELECT * FROM read_parquet(?))",
        [path]).fetchall())
    schema = con.execute(
        "SELECT name, type_length, CAST(logical_type AS VARCHAR) FROM parquet_schema(?)",
        [path]).fetchall()
    widths = {row[0]: row[1] for row in schema}
    logicals = {row[0]: str(row[2]).upper() for row in schema}
    problems = []
    for column in expected["columns"]:
        name = column["name"]
        sql = f"SELECT {expression(name, kinds[name], logicals[name])} FROM read_parquet(?)"
        got = [physical(row[0], column, kinds[name], widths.get(name))
               for row in con.execute(sql, [path]).fetchall()]
        if got != column["values"]:
            first = next(i for i, (a, b) in enumerate(zip(got, column["values"])) if a != b) \
                if len(got) == len(column["values"]) else "the length"
            problems.append(f"column {name} differs at {first}")
    rows = con.execute(
        "SELECT row_group_id, path_in_schema, row_group_num_rows, num_values, compression, "
        "dictionary_page_offset, data_page_offset, total_compressed_size, "
        "total_uncompressed_size, stats_null_count "
        "FROM parquet_metadata(?) ORDER BY row_group_id, column_id", [path]).fetchall()
    chunks = [(g, chunk) for g, group in enumerate(expected["row_groups"])
              for chunk in group["chunks"]]
    if len(rows) != len(chunks):
        problems.append(f"{len(rows)} column chunks, not {len(chunks)}")
    for row, (g, chunk) in zip(rows, chunks):
        want = (g, chunk["column"], expected["row_groups"][g]["num_rows"], chunk["num_values"],
                chunk["codec"], chunk["dictionary_page_offset"], chunk["data_page_offset"],
                chunk["total_compressed_size"], chunk["total_uncompressed_size"],
                chunk["null_count"])
        if tuple(row) != want:
            problems.append(f"chunk {chunk['column']} of row group {g}: {row} against {want}")
    return problems


def main(folder):
    failed = False
    for name in sorted(os.listdir(folder)):
        if not name.endswith(".parquet"):
            continue
        path = os.path.join(folder, name)
        dump = path[: -len(".parquet")] + ".json"
        if not os.path.exists(dump):
            continue
        with open(dump) as f:
            problems = check(path, json.load(f))
        print(f"{path}: {'agrees' if not problems else '; '.join(problems)}")
        failed = failed or bool(problems)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
