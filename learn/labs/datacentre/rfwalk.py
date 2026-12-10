"""Walk a Redfish service from /redfish/v1/ and list what is not OK.

Standard library only. Follows every "@odata.id" it finds, anywhere in a
resource, and nothing else: no URI is guessed. Each URI is fetched once.
Prints every resource whose Status has a Health or HealthRollup other than
OK, then every log entry whose Severity is not OK, then the count of GETs.

    python3 -I rfwalk.py http://127.0.0.1:PORT [--user NAME:PASSWORD] [--list]

--list also prints every resource with its @odata.type.
"""
import argparse
import base64
import json
import sys
import urllib.error
import urllib.request
from collections import deque

ROOT = "/redfish/v1/"


def links(value, found):
    """Every @odata.id below `value`, in document order."""
    if isinstance(value, dict):
        for key, item in value.items():
            if key == "@odata.id" and isinstance(item, str):
                found.append(item)
            else:
                links(item, found)
    elif isinstance(value, list):
        for item in value:
            links(item, found)
    return found


def key(uri):
    """A URI without its fragment and trailing slash (the root keeps it)."""
    uri = uri.split("#")[0].rstrip("/")
    return ROOT if uri == ROOT.rstrip("/") else uri


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("base", help="for example http://127.0.0.1:8000")
    ap.add_argument("--user", help="NAME:PASSWORD for HTTP Basic authentication")
    ap.add_argument("--list", action="store_true", help="print every resource and its type")
    args = ap.parse_args()
    headers = {"Accept": "application/json"}
    if args.user:
        headers["Authorization"] = "Basic " + base64.b64encode(args.user.encode()).decode()

    queue, seen = deque([ROOT]), {key(ROOT)}
    gets, errors, bad, entries = 0, [], [], []
    while queue:
        uri = queue.popleft()
        gets += 1
        req = urllib.request.Request(args.base.rstrip("/") + uri, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=5) as r:
                body = json.load(r)
        except urllib.error.HTTPError as e:
            errors.append(f"{e.code} {uri}")
            continue
        except (urllib.error.URLError, ValueError, OSError) as e:
            errors.append(f"--- {uri}: {e}")
            continue
        kind = body.get("@odata.type", "?").lstrip("#")
        if args.list:
            print(f"{uri}  {kind}")
        status = body.get("Status") or {}
        health = {k: status[k] for k in ("Health", "HealthRollup") if status.get(k)}
        if any(v != "OK" for v in health.values()):
            bad.append((uri, kind, ", ".join(f"{k} {v}" for k, v in health.items())))
        if kind.startswith("LogEntry.") and body.get("Severity") not in (None, "OK"):
            entries.append((uri, body["Severity"], body.get("Created", "?"), body.get("Message", "")))
        own = key(body.get("@odata.id", uri))
        for link in links(body, []):
            k = key(link)
            if k != own and k.startswith("/redfish/v1") and k not in seen:
                seen.add(k)
                queue.append(link.split("#")[0])

    read = gets - len(errors)
    plural = lambda n, word: f"{n} {word}" + ("" if n == 1 else "s")  # noqa: E731
    print("not OK:" if bad else f"no Status other than OK in the {plural(read, 'resource')} read")
    for uri, kind, health in bad:
        print(f"  {uri}\n      {kind}: {health}")
    if entries:
        print("log entries not OK:")
        for uri, sev, created, msg in entries:
            print(f"  {uri}\n      {sev} {created} {msg}")
    for e in errors:
        print("error:", e)
    print(f"{plural(gets, 'GET')}, {plural(read, 'resource')} read, {plural(len(errors), 'error')}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
