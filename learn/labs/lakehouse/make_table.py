"""Write the lab's table `trips`: a `_delta_log` of twelve commits and the
data files they name, by hand, following the Delta protocol (PROTOCOL.md at
tag v4.4.1 of delta-io/delta). Every time, id and name is fixed, so a rerun
writes the same bytes.

The data files are CSV stand-ins for Parquet: a header line and one line a
row, without the partition column `dt`, which lives in the log only.

    python make_table.py [FOLDER]      (default: trips; FOLDER must not exist)
"""

import json
import os
import sys
from datetime import datetime, timezone

root = sys.argv[1] if len(sys.argv) > 1 else "trips"
os.makedirs(os.path.join(root, "_delta_log"))  # fails if the folder exists


def ms(text):
    """Milliseconds since 1970 of a UTC time written 2026-12-07T06:00."""
    t = datetime.fromisoformat(text).replace(tzinfo=timezone.utc)
    return int(t.timestamp() * 1000)


def line(action):
    return json.dumps(action, separators=(",", ":"))


COLUMNS = ["trip_id", "card_id", "station", "fare_cents"]
TYPES = {"trip_id": "long", "card_id": "string", "station": "string",
         "fare_cents": "integer", "tip_cents": "integer", "dt": "date"}


def schema(columns):
    fields = [{"name": c, "type": TYPES[c], "nullable": c != "trip_id",
               "metadata": {}} for c in columns]
    return json.dumps({"type": "struct", "fields": fields}, separators=(",", ":"))


def stats(columns, rows):
    """numRecords, and per column minValues, maxValues and nullCount. A column
    whose values are all null has a nullCount and no minimum or maximum."""
    s = {"numRecords": len(rows), "minValues": {}, "maxValues": {}, "nullCount": {}}
    for i, c in enumerate(columns):
        values = [r[i] for r in rows if r[i] is not None]
        if values:
            s["minValues"][c] = min(values)
            s["maxValues"][c] = max(values)
        s["nullCount"][c] = len(rows) - len(values)
    return json.dumps(s, separators=(",", ":"))


def data_file(name, dt, columns, rows):
    """Write one CSV data file; return its path in the table and its size."""
    path = f"dt={dt}/part-00000-{name}.csv"
    text = ",".join(columns) + "\n"
    for r in rows:
        text += ",".join("" if v is None else str(v) for v in r) + "\n"
    os.makedirs(os.path.join(root, f"dt={dt}"), exist_ok=True)
    with open(os.path.join(root, path), "x", newline="") as f:
        f.write(text)
    return path, len(text.encode())


FILES = {}  # name -> (path, dt, size, columns, rows)


def add(name, dt, rows, when, columns=COLUMNS, data_change=True):
    path, size = data_file(name, dt, columns, rows)
    FILES[name] = (path, dt, size, columns, rows)
    return {"add": {"path": path, "partitionValues": {"dt": dt}, "size": size,
                    "modificationTime": when - 30000, "dataChange": data_change,
                    "stats": stats(columns, rows)}}


def remove(name, when, data_change=True):
    path, dt, size, _, _ = FILES[name]
    return {"remove": {"path": path, "deletionTimestamp": when,
                       "dataChange": data_change, "extendedFileMetadata": True,
                       "partitionValues": {"dt": dt}, "size": size}}


def info(when, operation, parameters, read_version, blind, metrics=None,
         isolation="Serializable"):
    c = {"timestamp": when, "operation": operation,
         "operationParameters": parameters}
    if read_version is not None:
        c["readVersion"] = read_version
    c["isolationLevel"] = isolation
    c["isBlindAppend"] = blind
    if metrics:
        c["operationMetrics"] = metrics
    c["engineInfo"] = "learn-lab make_table.py"
    return {"commitInfo": c}


def txn(batch, when):
    return {"txn": {"appId": "checkins-stream", "version": batch, "lastUpdated": when}}


def metadata(columns):
    return {"metaData": {"id": "4f0c2a9e-7b1d-4c3a-8e52-9d6b1f3a2c07",
                         "format": {"provider": "parquet", "options": {}},
                         "schemaString": schema(columns),
                         "partitionColumns": ["dt"], "configuration": {},
                         "createdTime": ms("2026-12-07T06:00")}}


version = 0


def commit(*actions):
    global version
    name = os.path.join(root, "_delta_log", f"{version:020d}.json")
    with open(name, "x", newline="") as f:  # create only if absent
        f.write("".join(line(a) + "\n" for a in actions))
    version += 1


def stream(batch, name, dt, rows, when, columns=COLUMNS):
    t = ms(when)
    commit(info(t, "STREAMING UPDATE", {"outputMode": "Append", "epochId": str(batch)},
                version - 1, True, {"numAddedFiles": "1", "numOutputRows": str(len(rows))}),
           txn(batch, t), add(name, dt, rows, t, columns))


# 0: the table is created from a query, with the check-ins of 7 December.
t = ms("2026-12-07T06:00")
commit(info(t, "CREATE TABLE AS SELECT",
            {"partitionBy": '["dt"]'}, None, True,
            {"numFiles": "1", "numOutputRows": "4"}),
       {"protocol": {"minReaderVersion": 1, "minWriterVersion": 2}},
       metadata(COLUMNS + ["dt"]),
       add("a07", "2026-12-07", [(1, "c05", "Utrecht Centraal", 250),
                                 (2, "c03", "Amersfoort", 310),
                                 (3, "c05", "Utrecht Centraal", 420),
                                 (4, "c22", "Gouda", 180)], t))

# 1, 2: the stream appends 8 December; batch 0 has trip 6 twice (as 7).
stream(0, "s1", "2026-12-08", [(5, "c03", "Gouda", 250),
                               (6, "c22", "Utrecht Centraal", 310),
                               (7, "c22", "Utrecht Centraal", 310)], "2026-12-08T06:01")
stream(1, "s2", "2026-12-08", [(8, "c41", "Amersfoort", 420),
                               (9, "c17", "Amersfoort", 180)], "2026-12-08T06:02")

# 3: the nightly correction overwrites 8 December without the duplicate.
t = ms("2026-12-09T02:00")
commit(info(t, "WRITE", {"mode": "Overwrite", "partitionBy": "[]",
                         "predicate": "dt = '2026-12-08'"}, 2, False,
            {"numFiles": "1", "numRemovedFiles": "2", "numOutputRows": "4"}),
       remove("s1", t), remove("s2", t),
       add("c08", "2026-12-08", [(5, "c03", "Gouda", 250),
                                 (6, "c22", "Utrecht Centraal", 310),
                                 (8, "c41", "Amersfoort", 420),
                                 (9, "c17", "Amersfoort", 180)], t))

# 4, 5: the stream appends 9 December.
stream(2, "s3", "2026-12-09", [(10, "c22", "Gouda", 250),
                               (11, "c41", "Delft", 560),
                               (12, "c03", "Amersfoort", 310)], "2026-12-09T06:01")
stream(3, "s4", "2026-12-09", [(13, "c17", "Delft", 640),
                               (14, "c22", "Utrecht Centraal", 180)], "2026-12-09T06:02")

# 6: card c05 is forgotten: the one file holding it is rewritten without it.
t = ms("2026-12-09T09:00")
commit(info(t, "DELETE", {"predicate": "[\"(card_id = 'c05')\"]"}, 5, False,
            {"numRemovedFiles": "1", "numAddedFiles": "1", "numDeletedRows": "2",
             "numCopiedRows": "2"}),
       remove("a07", t),
       add("d07", "2026-12-07", [(2, "c03", "Amersfoort", 310),
                                 (4, "c22", "Gouda", 180)], t))

# 7: the stream again.
stream(4, "s5", "2026-12-09", [(15, "c41", "Gouda", 250),
                               (16, "c03", "Delft", 420)], "2026-12-09T09:01")

# A job that failed leaves a file that no commit names.
data_file("dead", "2026-12-09", COLUMNS, [(90, "c99", "Gouda", 999),
                                          (91, "c99", "Gouda", 999)])

# 8: OPTIMIZE packs the three files of 9 December into one; no row is new.
t = ms("2026-12-10T01:00")
o09 = [r for n in ("s3", "s4", "s5") for r in FILES[n][4]]
commit(info(t, "OPTIMIZE", {"predicate": "[\"(dt = '2026-12-09')\"]", "zOrderBy": "[]",
                            "clusterBy": "[]", "auto": False}, 7, False,
            {"numRemovedFiles": "3", "numAddedFiles": "1"},
            isolation="SnapshotIsolation"),
       remove("s3", t, False), remove("s4", t, False), remove("s5", t, False),
       add("o09", "2026-12-09", o09, t, data_change=False))

# 9: ALTER TABLE trips ADD COLUMNS (tip_cents INT): a new metaData, no file.
t = ms("2026-12-10T01:30")
WIDE = COLUMNS + ["tip_cents"]
commit(info(t, "ADD COLUMNS",
            {"columns": '[{"column":{"name":"tip_cents","type":"integer",'
                        '"nullable":true,"metadata":{}}}]'}, 8, False),
       metadata(COLUMNS + ["dt", "tip_cents"]))

# 10: the stream writes 10 December, with tips.
stream(5, "s6", "2026-12-10", [(17, "c17", "Utrecht Centraal", 250, 20),
                               (18, "c22", "Gouda", 310, 0),
                               (19, "c41", "Delft", 700, 50)], "2026-12-10T06:01", WIDE)

# 11: the nightly MERGE corrects trip 11 and inserts a late trip 20.
t = ms("2026-12-11T02:00")
m09 = [(r[0], r[1], r[2], 520 if r[0] == 11 else r[3], None) for r in o09]
m09.append((20, "c03", "Gouda", 180, None))
commit(info(t, "MERGE", {"predicate": "[\"((t.trip_id = s.trip_id) AND (t.dt = '2026-12-09'))\"]",
                         "matchedPredicates": '[{"actionType":"update"}]',
                         "notMatchedPredicates": '[{"actionType":"insert"}]',
                         "notMatchedBySourcePredicates": "[]"}, 10, False,
            {"numTargetRowsUpdated": "1", "numTargetRowsInserted": "1",
             "numTargetFilesRemoved": "1", "numTargetFilesAdded": "1"}),
       remove("o09", t),
       add("m09", "2026-12-09", m09, t, WIDE))

print(f"{root}: {version} commits, {len(FILES) + 1} data files")
