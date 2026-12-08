#!/bin/sh
# One check of the lab's web server, for a timer to run every minute.
#
#     tick.sh [port]
#
# It asks the server for its greeting. What it prints goes to the journal
# when systemd runs it, and its exit status tells systemd whether the run
# succeeded: 0 when the server answered, 1 when it did not.

url="http://127.0.0.1:${1:-28080}/"

if answer=$(curl --silent --show-error --max-time 5 "$url"); then
    echo "tick: $answer"
else
    echo "tick: no answer from $url" >&2
    exit 1
fi
