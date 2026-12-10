#!/bin/bash
# watch.sh SAMPLES COMMAND...: nvidia-smi dmon (power and temperature, utilisation,
# clocks) every 5 s, SAMPLES times, while COMMAND runs; started 2 s before it.
nvidia-smi dmon -s puc -d 5 -c "$1" & d=$!
shift
sleep 2
"$@"
wait $d
