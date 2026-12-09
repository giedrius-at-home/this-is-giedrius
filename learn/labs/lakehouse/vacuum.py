"""Delete the data files that none of the newest N versions needs.

    python vacuum.py TABLE --keep N [--dry-run]

Delta's VACUUM decides by time, not by versions: it keeps the files of live
adds and of tombstones younger than the retention, and deletes other files
older than the retention. Keeping the last N versions is the same question
asked in versions. This script also deletes at once a file that no commit
names, where Delta waits until the file is older than the retention.
"""

import argparse
import json
import os
import re

COMMIT = re.compile(r"^(\d{20})\.json$")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("table")
    p.add_argument("--keep", type=int, required=True)
    p.add_argument("--dry-run", action="store_true")
    args = p.parse_args()
    log = os.path.join(args.table, "_delta_log")
    versions = sorted(int(m[1]) for n in os.listdir(log) if (m := COMMIT.match(n)))
    first = versions[-1] - args.keep + 1

    # Replay every commit; from `first` on, note each version's live files.
    live, needed = set(), set()
    for v in versions:
        with open(os.path.join(log, f"{v:020d}.json")) as f:
            for line in f:
                kind, body = next(iter(json.loads(line).items()))
                if kind == "add":
                    live.add(body["path"])
                elif kind == "remove":
                    live.discard(body["path"])
        if v >= first:
            needed |= live

    # Every data file on storage, skipping folders and files whose names start
    # with _ or . as Delta does (a Mac's .DS_Store is no data file).
    on_storage = []
    for folder, dirs, files in os.walk(args.table):
        dirs[:] = sorted(d for d in dirs if not d.startswith(("_", ".")))
        rel = os.path.relpath(folder, args.table)
        on_storage += [os.path.normpath(os.path.join(rel, n)) for n in sorted(files)
                       if not n.startswith((".", "_"))]
    gone = [f for f in on_storage if f not in needed]

    print(f"newest version {versions[-1]}; versions {first} to {versions[-1]} "
          f"need {len(needed)} of the {len(on_storage)} data files")
    for f in gone:
        print(("  would delete " if args.dry_run else "  deleted ") + f)
        if not args.dry_run:
            os.remove(os.path.join(args.table, f))
    print(f"{len(gone)} files {'to delete' if args.dry_run else 'deleted'}")


main()
