"""Part two: a table written by a real Delta writer, delta-rs (the Python
package deltalake 1.7.0, with pyarrow 26.0.1), in the folder rs-trips.
Written from deltalake 1.7.0's source and docstrings; NOT RUN where the lab
was written, because deltalake could not be installed there.

    python rs.py create | append a | append b | overwrite | delete | history
    python rs.py read VERSION | restore VERSION | compact | vacuum [--delete]
"""

import sys

import pyarrow as pa
import pyarrow.dataset as ds
from deltalake import DeltaTable, write_deltalake

TABLE = "rs-trips"
DAYS = {
    "2026-12-07": [(1, "c05", "Utrecht Centraal", 250), (2, "c03", "Amersfoort", 310),
                   (3, "c05", "Utrecht Centraal", 420), (4, "c22", "Gouda", 180)],
    "2026-12-08": [(5, "c03", "Gouda", 250), (6, "c22", "Utrecht Centraal", 310),
                   (7, "c22", "Utrecht Centraal", 310)],
}
BATCHES = {"a": [(10, "c22", "Gouda", 250), (11, "c41", "Delft", 560)],
           "b": [(13, "c17", "Delft", 640), (14, "c22", "Utrecht Centraal", 180)]}
CORRECTED = [(5, "c03", "Gouda", 250), (6, "c22", "Utrecht Centraal", 310)]


def rows(day, trips):
    """A pyarrow table of `trips` on `day`; dt is a string column here."""
    return pa.table({
        "trip_id": pa.array([t[0] for t in trips], pa.int64()),
        "card_id": pa.array([t[1] for t in trips], pa.string()),
        "station": pa.array([t[2] for t in trips], pa.string()),
        "fare_cents": pa.array([t[3] for t in trips], pa.int32()),
        "dt": pa.array([day] * len(trips), pa.string()),
    })


def show(table):
    """The version, and the rows of the files the log names, read by pyarrow."""
    files = table.file_uris()
    n = ds.dataset(files, format="parquet").count_rows() if files else 0
    print(f"version {table.version()}: {len(files)} files, {n} rows")


what = sys.argv[1]
if what == "create":
    both = pa.concat_tables([rows(day, trips) for day, trips in DAYS.items()])
    write_deltalake(TABLE, both, partition_by=["dt"])
elif what == "append":
    write_deltalake(TABLE, rows("2026-12-09", BATCHES[sys.argv[2]]), mode="append")
elif what == "overwrite":
    write_deltalake(TABLE, rows("2026-12-08", CORRECTED), mode="overwrite",
                    predicate="dt = '2026-12-08'")
elif what == "delete":
    print(DeltaTable(TABLE).delete("card_id = 'c05'"))
elif what == "history":
    for h in DeltaTable(TABLE).history():
        print(h["version"], h.get("operation"), h.get("operationParameters"))
elif what == "read":
    t = DeltaTable(TABLE)
    t.load_as_version(int(sys.argv[2]))
    show(t)
    sys.exit()
elif what == "restore":
    print(DeltaTable(TABLE).restore(int(sys.argv[2])))
elif what == "compact":
    print(DeltaTable(TABLE).optimize.compact())
elif what == "vacuum":
    delete = "--delete" in sys.argv
    files = DeltaTable(TABLE).vacuum(retention_hours=0, dry_run=not delete,
                                     enforce_retention_duration=False)
    print(("deleted" if delete else "would delete"), len(files), "files")
    for f in sorted(files):
        print(" ", f)
show(DeltaTable(TABLE))
