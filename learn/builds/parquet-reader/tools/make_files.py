"""Writes the Parquet files the tests read, and what pyarrow reads in them.

    python3 tools/make_files.py tests/data
    python3 tools/make_files.py --bench ~/pq-data

The first form writes the small files of `tests/data`, each with a JSON
file beside it that holds what pyarrow reads back: every value of every
column, the row groups, and the metadata of every column chunk. The
tests compare the reader with those dumps. The files in the repository
were written by pyarrow 26.0.1; run the script with your own pyarrow to
check the reader against another version (see the README).

The second form writes `trips-1m.parquet`, a million trips for the
measurements, and no dump.

Every file is written with `pyarrow.parquet.write_table` and the options
listed in FILES, and nothing else: the rows come from a small fixed
generator, so that every machine writes the same values. It needs pyarrow
and the standard library, nothing more (no NumPy).
"""

import datetime
import decimal
import json
import math
import os
import struct
import sys

import pyarrow as pa
import pyarrow.parquet as pq

STATIONS = [
    "Utrecht Centraal", "Amsterdam Centraal", "Amsterdam Zuid",
    "Rotterdam Centraal", "Den Haag Centraal", "Eindhoven Centraal",
    "Leiden Centraal", "Arnhem Centraal", "Schiphol Airport",
    "Zwolle", "Groningen", "Maastricht", "Nijmegen", "Breda",
    "Tilburg", "Haarlem",
]
CARDS = ["adult"] * 7 + ["student", "child", "senior"]
NOTES = ["gate stuck", "group ticket", "checked out late"]

# Monday 7 December 2026, 06:00 UTC, in microseconds since 1970.
START_US = 1_796_623_200_000_000


class Rng:
    """A small fixed generator (a 64-bit LCG): every machine draws the same."""

    def __init__(self, seed):
        self.state = seed

    def below(self, n):
        self.state = (self.state * 6364136223846793005 + 1442695040888963407) % 2**64
        return (self.state >> 33) % n


def trips(n, seed=2026, ordered=False):
    """`n` rows of the course's `trips` table.

    `started_at` is nearly sorted: one check-in in fifty arrives up to
    twenty minutes late. With `ordered` the rows are sorted on it.
    """
    rng = Rng(seed)
    at = START_US
    rows = []
    for i in range(n):
        at += 200_000 + rng.below(800_000)
        late = rng.below(1_200_000_000) if rng.below(50) == 0 else 0
        station = min(rng.below(16), rng.below(16))
        km = 1 + min(rng.below(600), rng.below(600)) / 10
        rows.append({
            "trip_id": 7_000_000 + i,
            "started_at": at - late,
            "station": STATIONS[station],
            "line": "L%02d" % (station + rng.below(3)),
            "fare_cents": 100 + int(km * 21),
            "distance_km": km,
            "card_type": CARDS[rng.below(10)],
            "note": NOTES[rng.below(3)] if rng.below(30) == 0 else None,
        })
    if ordered:
        rows.sort(key=lambda row: row["started_at"])
    return rows


TRIPS_SCHEMA = pa.schema([
    pa.field("trip_id", pa.int64(), nullable=False),
    pa.field("started_at", pa.timestamp("us", tz="UTC")),
    pa.field("station", pa.string()),
    pa.field("line", pa.string()),
    pa.field("fare_cents", pa.int32()),
    pa.field("distance_km", pa.float64()),
    pa.field("card_type", pa.string()),
    pa.field("note", pa.string()),
])


def trips_table(rows):
    columns = {name: [row[name] for row in rows] for name in TRIPS_SCHEMA.names}
    columns["started_at"] = [
        datetime.datetime(1970, 1, 1, tzinfo=datetime.timezone.utc)
        + datetime.timedelta(microseconds=us)
        for us in columns["started_at"]
    ]
    return pa.table(columns, schema=TRIPS_SCHEMA)


def types_table():
    """One column of each physical type, with nulls, edges and odd values."""
    n = 40
    rng = Rng(7)
    flags = [None if i % 7 == 3 else rng.below(3) == 0 for i in range(n)]
    small = [None if i % 11 == 5 else rng.below(256) - 128 for i in range(n)]
    small[0], small[1] = -128, 127
    unsigned = [rng.below(65536) for i in range(n)]
    unsigned[0], unsigned[1] = 0, 65535
    big = [rng.below(2**40) - 2**39 for i in range(n)]
    big[0], big[1] = -(2**63), 2**63 - 1
    floats = [(rng.below(2000) - 1000) / 8 for i in range(n)]
    floats[0], floats[1], floats[2], floats[3] = -0.0, float("inf"), float("-inf"), float("nan")
    floats[4] = None
    doubles = [(rng.below(2**30) - 2**29) / 1024 for i in range(n)]
    doubles[0], doubles[1] = 5e-324, -1.7976931348623157e308
    days = [None if i % 9 == 0 else 20_000 + rng.below(800) for i in range(n)]
    millis = [1_796_623_200_000 + rng.below(10**9) for i in range(n)]
    nanos = [START_US * 1000 + rng.below(10**12) for i in range(n)]
    prices = [None if i % 13 == 6 else decimal.Decimal(rng.below(2_000_000) - 1_000_000).scaleb(-2)
              for i in range(n)]
    prices[0] = decimal.Decimal("-99999.99")
    codes = [bytes([65 + rng.below(26) for _ in range(3)]) for i in range(n)]
    raw = [bytes(rng.below(256) for _ in range(rng.below(6))) for i in range(n)]
    raw[0], raw[1] = b"", b"\xff\x00\xfe"
    texts = ["" if i % 5 == 0 else None if i % 5 == 1 else "Köln Hbf" if i % 5 == 2 else "Ede" * (i % 4)
             for i in range(n)]
    empty = [None] * n
    return pa.table({
        "flag": pa.array(flags, pa.bool_()),
        "small": pa.array(small, pa.int8()),
        "unsigned": pa.array(unsigned, pa.uint16()),
        "big": pa.array(big, pa.int64()),
        "ratio": pa.array(floats, pa.float32()),
        "amount": pa.array(doubles, pa.float64()),
        "day": pa.array(days, pa.date32()),
        "at_ms": pa.array(millis, pa.timestamp("ms")),
        "at_ns": pa.array(nanos, pa.timestamp("ns", tz="UTC")),
        "price": pa.array(prices, pa.decimal128(7, 2)),
        "code": pa.array(codes, pa.binary(3)),
        "raw": pa.array(raw, pa.binary()),
        "text": pa.array(texts, pa.string()),
        "empty": pa.array(empty, pa.string()),
    })


# The test files: a name, the table, and the options of `pq.write_table`.
# `store_schema=False` leaves out pyarrow's own copy of the schema, a few
# hundred bytes of base64 in every footer; one file keeps it.
FILES = [
    ("plain", lambda: trips_table(trips(300)), dict(
        compression="none", use_dictionary=False, row_group_size=200,
        data_page_version="1.0", store_schema=False)),
    ("dict", lambda: trips_table(trips(300)), dict(
        compression="none", use_dictionary=True, row_group_size=200,
        max_rows_per_page=64, data_page_version="1.0", store_schema=False)),
    ("snappy", lambda: trips_table(trips(600, seed=11)), dict(
        compression="snappy", use_dictionary=["station", "line", "card_type", "note"],
        row_group_size=250, max_rows_per_page=100, data_page_version="1.0")),
    ("types", types_table, dict(
        compression="none", use_dictionary=False, data_page_version="1.0",
        store_schema=False)),
    ("types_dict", types_table, dict(
        compression="snappy", use_dictionary=True, data_page_version="1.0",
        store_schema=False)),
    ("sorted", lambda: trips_table(trips(800, seed=5, ordered=True)), dict(
        compression="snappy", use_dictionary=["station", "line", "card_type", "note"],
        row_group_size=100, data_page_version="1.0", store_schema=False)),
    ("v2", lambda: trips_table(trips(400, seed=3)), dict(
        compression="snappy", data_page_version="2.0", row_group_size=200,
        max_rows_per_page=128,
        use_dictionary=["station", "line", "card_type", "note"],
        column_encoding={"trip_id": "DELTA_BINARY_PACKED",
                         "started_at": "DELTA_BINARY_PACKED",
                         "fare_cents": "DELTA_BINARY_PACKED"},
        store_schema=False)),
    ("v2_plain", lambda: trips_table(trips(400, seed=3)), dict(
        compression="none", data_page_version="2.0", row_group_size=400,
        use_dictionary=False,
        column_encoding={"trip_id": "DELTA_BINARY_PACKED",
                         "started_at": "DELTA_BINARY_PACKED",
                         "fare_cents": "DELTA_BINARY_PACKED"},
        store_schema=False)),
]


def physical_values(table, schema, i):
    """Column `i` as the values the file stores: what the reader returns."""
    column = schema.column(i)
    field = table.schema.field(column.name)
    kind = field.type
    physical = column.physical_type
    if pa.types.is_timestamp(kind) or pa.types.is_date(kind):
        width = pa.int32() if pa.types.is_date32(kind) else pa.int64()
        return table.column(column.name).cast(width).to_pylist()
    values = table.column(column.name).to_pylist()
    if pa.types.is_decimal(kind):
        return [None if v is None else int(v.scaleb(kind.scale)).to_bytes(
            column.length, "big", signed=True).hex() for v in values]
    if physical in ("BYTE_ARRAY", "FIXED_LEN_BYTE_ARRAY") and not pa.types.is_string(kind):
        return [None if v is None else v.hex() for v in values]
    if physical in ("FLOAT", "DOUBLE"):
        return [v if v is None or math.isfinite(v) else repr(v) for v in values]
    return values


def raw_bytes(stats, raw):
    """A bound as the bytes the footer holds, in hex: PLAIN, little-endian."""
    kind = stats.physical_type
    if kind == "BOOLEAN":
        return bytes([raw]).hex()
    if kind in ("INT32", "INT64"):
        return raw.to_bytes(4 if kind == "INT32" else 8, "little", signed=True).hex()
    if kind in ("FLOAT", "DOUBLE"):
        return struct.pack("<f" if kind == "FLOAT" else "<d", raw).hex()
    return bytes(raw).hex()


def dump(path):
    """What pyarrow reads in the file at `path`, as plain data."""
    meta = pq.read_metadata(path)
    table = pq.read_table(path)
    columns = []
    for i in range(meta.num_columns):
        column = meta.schema.column(i)
        columns.append({
            "name": column.path,
            "physical": column.physical_type,
            "string": pa.types.is_string(table.schema.field(column.name).type),
            "values": physical_values(table, meta.schema, i),
        })
    groups = []
    for g in range(meta.num_row_groups):
        group = meta.row_group(g)
        chunks = []
        for i in range(group.num_columns):
            chunk = group.column(i)
            stats = chunk.statistics
            chunks.append({
                "column": chunk.path_in_schema,
                "codec": chunk.compression,
                "encodings": list(chunk.encodings),
                "num_values": chunk.num_values,
                "dictionary_page_offset": chunk.dictionary_page_offset,
                "data_page_offset": chunk.data_page_offset,
                "total_compressed_size": chunk.total_compressed_size,
                "total_uncompressed_size": chunk.total_uncompressed_size,
                "null_count": stats.null_count if stats is not None and stats.has_null_count else None,
                "min": raw_bytes(stats, stats.min_raw) if stats is not None and stats.has_min_max else None,
                "max": raw_bytes(stats, stats.max_raw) if stats is not None and stats.has_min_max else None,
            })
        groups.append({"num_rows": group.num_rows, "chunks": chunks})
    return {
        "created_by": meta.created_by,
        "num_rows": meta.num_rows,
        "size": os.path.getsize(path),
        "row_groups": groups,
        "columns": columns,
    }


def as_json(data):
    """The dump as JSON, with a line for each row group and each column."""
    def one(value):
        return json.dumps(value, separators=(",", ":"), ensure_ascii=False, allow_nan=False)
    lines = []
    for key, value in data.items():
        if isinstance(value, list):
            items = ",\n  ".join(one(item) for item in value)
            lines.append(f"{one(key)}: [\n  {items}\n ]")
        else:
            lines.append(f"{one(key)}: {one(value)}")
    return "{\n " + ",\n ".join(lines) + "\n}\n"


def write_tests(folder):
    os.makedirs(folder, exist_ok=True)
    for name, make, options in FILES:
        path = os.path.join(folder, name + ".parquet")
        pq.write_table(make(), path, **options)
        with open(os.path.join(folder, name + ".json"), "w") as out:
            out.write(as_json(dump(path)))
        print(f"{path}: {os.path.getsize(path)} bytes")


def write_bench(folder):
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, "trips-1m.parquet")
    pq.write_table(trips_table(trips(1_000_000, seed=1, ordered=True)), path,
                   compression="snappy", row_group_size=125_000,
                   data_page_version="1.0",
                   use_dictionary=["station", "line", "card_type", "note"])
    print(f"{path}: {os.path.getsize(path)} bytes")


def main(args):
    if len(args) == 2 and args[0] == "--bench":
        write_bench(os.path.expanduser(args[1]))
    elif len(args) == 1 and not args[0].startswith("-"):
        write_tests(os.path.expanduser(args[0]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
