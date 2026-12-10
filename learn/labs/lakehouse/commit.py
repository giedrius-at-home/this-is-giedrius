"""Append one small data file to the table as the next commit, the way a Delta
writer does: read the newest version, write the data file, then create the
commit file only if no commit of that name exists.

    python commit.py TABLE --writer A [--wait] [--read-version N --retry]

--wait stops before the create until you press Enter, so that two writers can
read the same version. --retry: when the name is taken, read the commits
missed, check them, and try again after the last of them.
"""

import argparse
import json
import os
import re
import sys

COMMIT = re.compile(r"^(\d{20})\.json$")
COLUMNS = ["trip_id", "card_id", "station", "fare_cents", "tip_cents"]


def commits(log):
    return sorted(int(m[1]) for n in os.listdir(log) if (m := COMMIT.match(n)))


def actions(log, version):
    with open(os.path.join(log, f"{version:020d}.json")) as f:
        return [json.loads(line) for line in f if line.strip()]


def stats(rows):
    s = {"numRecords": len(rows), "minValues": {}, "maxValues": {}, "nullCount": {}}
    for i, c in enumerate(COLUMNS):
        s["minValues"][c] = min(r[i] for r in rows)
        s["maxValues"][c] = max(r[i] for r in rows)
        s["nullCount"][c] = 0
    return json.dumps(s, separators=(",", ":"))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("table")
    p.add_argument("--writer", required=True)
    p.add_argument("--wait", action="store_true")
    p.add_argument("--read-version", type=int)
    p.add_argument("--retry", action="store_true")
    args = p.parse_args()
    log, w = os.path.join(args.table, "_delta_log"), args.writer

    read = args.read_version if args.read_version is not None else commits(log)[-1]
    # The schema at the version read: refuse rows that do not fit it.
    schema = None
    for v in range(read + 1):
        for a in actions(log, v):
            if "metaData" in a:
                schema = json.loads(a["metaData"]["schemaString"])
    names = [f["name"] for f in schema["fields"] if f["name"] != "dt"]
    if names != COLUMNS:
        sys.exit(f"{w}: the table's columns are {names}; this writer's rows do not fit")

    # The data file: two check-ins, under a name no other writer uses.
    k = 100 * (ord(w[0].upper()) - ord("A") + 1)
    rows = [(k + 1, "c22", "Delft", 250, 0), (k + 2, "c41", "Gouda", 310, 20)]
    path = f"dt=2026-12-11/part-00000-{w}.csv"
    text = ",".join(COLUMNS) + "\n" + "".join(",".join(map(str, r)) + "\n" for r in rows)
    os.makedirs(os.path.join(args.table, "dt=2026-12-11"), exist_ok=True)
    try:
        with open(os.path.join(args.table, path), "x", newline="") as f:
            f.write(text)
        print(f"{w} read version {read} and wrote {path} ({len(rows)} rows)")
    except FileExistsError:
        if args.read_version is None:
            sys.exit(f"{w}: {path} exists, and a data file is never overwritten")
        print(f"{w} read version {read}; its data file {path} is already written")

    version = read + 1
    while True:
        name = os.path.join(log, f"{version:020d}.json")
        if args.wait:
            input(f"{w} will create {version:020d}.json; press Enter to commit ")
        when = actions(log, version - 1)[0]["commitInfo"]["timestamp"] + 60000
        commit = [
            {"commitInfo": {"timestamp": when, "operation": "WRITE",
                            "operationParameters": {"mode": "Append", "partitionBy": "[]"},
                            "readVersion": read, "isolationLevel": "Serializable",
                            "isBlindAppend": True, "engineInfo": "learn-lab commit.py"}},
            {"add": {"path": path, "partitionValues": {"dt": "2026-12-11"},
                     "size": len(text.encode()), "modificationTime": when - 30000,
                     "dataChange": True, "stats": stats(rows)}},
        ]
        try:
            with open(name, "x", newline="") as f:  # create only if absent
                f.write("".join(json.dumps(a, separators=(",", ":")) + "\n" for a in commit))
            print(f"{w} committed version {version}")
            return
        except FileExistsError:
            if not args.retry:
                sys.exit(f"{w} lost: {version:020d}.json exists (FileExistsError); "
                         f"{path} is on storage, in no commit")
        # Read every commit after the version read, and check each one.
        missed = [v for v in commits(log) if v > read]
        for v in missed:
            kinds = [next(iter(a)) for a in actions(log, v)]
            changed = [k for k in kinds if k in ("metaData", "protocol")]
            if changed:
                sys.exit(f"{w}: version {v} changed the {changed[0]}; start again")
            print(f"{w}: version {v} holds {kinds.count('add')} add and "
                  f"{kinds.count('remove')} remove; {w} read no file, so they change nothing it read")
        version = missed[-1] + 1


main()
