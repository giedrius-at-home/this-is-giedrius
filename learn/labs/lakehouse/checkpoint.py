"""Write a checkpoint of the newest version, and point _last_checkpoint at it.

    python checkpoint.py TABLE

A real checkpoint is Parquet, 00000000000000000010.checkpoint.parquet, one
action a row. This one is the same actions as JSON lines, named
.checkpoint.json so that no Delta reader mistakes it for a real one.
"""

import json
import os
import re
import sys

COMMIT = re.compile(r"^(\d{20})\.json$")


def main():
    log = os.path.join(sys.argv[1], "_delta_log")
    versions = sorted(int(m[1]) for n in os.listdir(log) if (m := COMMIT.match(n)))
    version = versions[-1]

    # Replay every commit by the protocol's rules; commitInfo is not kept.
    protocol = metadata = None
    txn, files = {}, {}
    for v in versions:
        with open(os.path.join(log, f"{v:020d}.json")) as f:
            for line in f:
                kind, body = next(iter(json.loads(line).items()))
                if kind == "protocol":
                    protocol = body
                elif kind == "metaData":
                    metadata = body
                elif kind == "txn":
                    txn[body["appId"]] = body
                elif kind in ("add", "remove"):
                    files[body["path"]] = (kind, body)

    # A tombstone stays until it expires; here, until VACUUM deleted its file.
    adds = [{"add": b} for k, b in files.values() if k == "add"]
    tombs = [{"remove": b} for p, (k, b) in files.items()
             if k == "remove" and os.path.exists(os.path.join(sys.argv[1], p))]
    out = [{"protocol": protocol}, {"metaData": metadata}]
    out += [{"txn": t} for t in txn.values()] + adds + tombs
    text = "".join(json.dumps(a, separators=(",", ":")) + "\n" for a in out)

    name = f"{version:020d}.checkpoint.json"
    with open(os.path.join(log, name), "x", newline="") as f:
        f.write(text)
    last = {"version": version, "size": len(out), "sizeInBytes": len(text.encode()),
            "numOfAddFiles": len(adds)}
    with open(os.path.join(log, "_last_checkpoint"), "w", newline="") as f:
        f.write(json.dumps(last, separators=(",", ":")) + "\n")
    print(f"{name}: {len(out)} actions ({len(adds)} add, {len(tombs)} remove), "
          f"{len(text.encode())} bytes")
    print("_last_checkpoint:", json.dumps(last, separators=(",", ":")))


main()
