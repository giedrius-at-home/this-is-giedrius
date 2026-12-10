"""Replay a Delta table's log to one version: the live files, the rows and the
schema, by the protocol's rules (PROTOCOL.md, "Action Reconciliation").

    python replay.py TABLE [--version N] [--where "COLUMN OP VALUE"]

With --where it keeps or skips each live file by the `stats` of its `add`,
as a reader does before it opens a data file. OP is = != < <= > >=.
"""

import argparse
import csv
import json
import os
import re
import sys
from datetime import datetime, timezone
from urllib.parse import unquote

COMMIT = re.compile(r"^(\d{20})\.json$")
CHECKPOINT = re.compile(r"^(\d{20})\.checkpoint\.json$")


def actions(path):
    with open(path) as f:
        return [json.loads(line) for line in f if line.strip()]


def load(table, version=None):
    """Replay to `version` (default: the newest). Returns the state and the
    names of the log files read."""
    log = os.path.join(table, "_delta_log")
    names = sorted(os.listdir(log))
    commits = [int(m[1]) for n in names if (m := COMMIT.match(n))]
    if version is None:
        version = commits[-1]
    if version not in commits:
        sys.exit(f"replay.py: no commit for version {version}; the log has {commits[0]} to {commits[-1]}")
    # Start from the newest checkpoint at or below the version, if any: the
    # lab's checkpoints are JSON (`checkpoint.py`); real ones are Parquet.
    start, read = -1, []
    state = {"protocol": None, "metaData": None, "txn": {}, "add": {}, "remove": {}}
    if os.path.exists(os.path.join(log, "_last_checkpoint")):
        read.append("_last_checkpoint")
        points = [int(m[1]) for n in names if (m := CHECKPOINT.match(n))]
        points = [p for p in points if p <= version]
        if points:
            start = points[-1]
            name = f"{start:020d}.checkpoint.json"
            read.append(name)
            for a in actions(os.path.join(log, name)):
                apply(state, a)
    for v in commits:
        if start < v <= version:
            name = f"{v:020d}.json"
            read.append(name)
            for a in actions(os.path.join(log, name)):
                apply(state, a)
                if "commitInfo" in a and v == version:
                    state["commitInfo"] = a["commitInfo"]
    return version, state, read


def apply(state, action):
    """One action: the newest protocol, metaData and txn per appId win; for
    each path the newest add or remove wins (no deletion vectors here)."""
    kind, body = next(iter(action.items()))
    if kind in ("protocol", "metaData"):
        state[kind] = body
    elif kind == "txn":
        state["txn"][body["appId"]] = body["version"]
    elif kind in ("add", "remove"):
        path = unquote(body["path"])
        other = "remove" if kind == "add" else "add"
        state[other].pop(path, None)
        state[kind][path] = body


def rows(table, path, add):
    """Count a data file's rows: the lab's CSV files are read; for any other
    file (Parquet) the count comes from `numRecords`."""
    full = os.path.join(table, path)
    if not os.path.exists(full):
        sys.exit(f"replay.py: the version names {path}, which is not on storage")
    if not path.endswith(".csv"):
        return json.loads(add.get("stats") or "{}").get("numRecords", 0)
    with open(full, newline="") as f:
        return sum(1 for _ in csv.reader(f)) - 1


def value(text):
    text = text.strip()
    return text.strip("'") if text.startswith("'") else float(text)


def keeps(add, column, op, v):
    """Can this file hold a row with `column OP v`? Only stats can say no."""
    if "stats" not in add:
        return True, "no stats"
    s = json.loads(add["stats"])
    nulls = s.get("nullCount", {}).get(column)
    if nulls is not None and nulls == s["numRecords"]:
        return False, f"all {nulls} values null"
    lo, hi = s.get("minValues", {}).get(column), s.get("maxValues", {}).get(column)
    if lo is None or hi is None:
        return True, f"no stats for {column}"
    if isinstance(v, float):
        lo, hi = float(lo), float(hi)
    test = {"=": lo <= v <= hi, "!=": not (lo == hi == v), "<": lo < v,
            "<=": lo <= v, ">": hi > v, ">=": hi >= v}[op]
    show = lambda x: f"{x:g}" if isinstance(x, float) else x
    return test, f"{show(lo)} to {show(hi)}"


def main():
    p = argparse.ArgumentParser()
    p.add_argument("table")
    p.add_argument("--version", type=int)
    p.add_argument("--where")
    args = p.parse_args()
    version, state, read = load(args.table, args.version)

    commits = [n for n in read if COMMIT.match(n)]
    shown = [n for n in read if not COMMIT.match(n)]
    if commits:
        shown.append(commits[0] if len(commits) == 1 else
                     f"{len(commits)} commits, {commits[0]} to {commits[-1]}")
    print("read", ", ".join(shown))
    info = state.get("commitInfo")
    if info:
        when = datetime.fromtimestamp(info["timestamp"] / 1000, timezone.utc)
        print(f"version {version}: {info['operation']}, {when:%Y-%m-%d %H:%M} UTC")
    else:
        print(f"version {version}, from the checkpoint (which keeps no commitInfo)")
    proto, meta = state["protocol"], state["metaData"]
    fields = json.loads(meta["schemaString"])["fields"]
    print(f"protocol ({proto['minReaderVersion']}, {proto['minWriterVersion']}), "
          f"partitioned by {', '.join(meta['partitionColumns']) or 'nothing'}")
    print("schema:", ", ".join(f"{f['name']} {f['type']}" for f in fields))
    for app, v in sorted(state["txn"].items()):
        print(f"txn: {app} at {v}")

    live = sorted(state["add"].items())
    if args.where:
        column, op, v = re.match(r"\s*(\w+)\s*(<=|>=|!=|=|<|>)\s*(.+)", args.where).groups()
        print(f"{args.where}, from the stats in the log:")
        kept = []
        for path, add in live:
            keep, why = keeps(add, column, op, value(v))
            print(f"  {'keep' if keep else 'skip'}  {path:36} {why}")
            if keep:
                kept.append((path, add))
        n = sum(rows(args.table, path, add) for path, add in kept)
        print(f"kept {len(kept)} of {len(live)} files, {n} rows to read")
        return
    total = 0
    for path, add in live:
        n = rows(args.table, path, add)
        total += n
        how = "" if path.endswith(".csv") else ", from numRecords"
        print(f"  {path:36} {n:3} rows{how}")
    print(f"{len(live)} files, {total} rows")
    print(f"tombstones: {len(state['remove'])}")


main()
