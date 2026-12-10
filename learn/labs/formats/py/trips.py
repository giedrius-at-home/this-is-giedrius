"""The lab's table as an Arrow table, read from trips.csv.

A CSV file has no types, so they are stated here, and an empty note is
read as a null. started_at is written as 2026-12-08T06:00:02.059487Z,
and the Z (UTC) is what lets it be read as a time with a time zone.
The other scripts import this.
"""

import pyarrow as pa
from pyarrow import csv

TYPES = {
    "trip_id": pa.int64(),
    "started_at": pa.timestamp("us", tz="UTC"),
    "station": pa.string(),
    "line": pa.string(),
    "fare_cents": pa.int32(),
    "distance_km": pa.float64(),
    "card_type": pa.string(),
    "note": pa.string(),
}


def read(path="trips.csv"):
    """The file at `path` as a pyarrow.Table with the types above."""
    options = csv.ConvertOptions(column_types=TYPES, strings_can_be_null=True)
    return csv.read_csv(path, convert_options=options)
