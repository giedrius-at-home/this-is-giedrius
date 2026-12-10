#!/bin/bash
# A stand-in for a training job. It works in steps for as long as it is
# left alone. When it is asked to stop (TERM), it writes down how far it
# got and exits with status 0.
#
#   ./checkpoint.sh &
#
# Lesson: processes and signals.

step=0

save_and_exit() {
    echo "step $step" > checkpoint.txt
    echo "TERM received: checkpoint saved at step $step"
    exit 0
}

# From here on TERM runs the function, where it used to end the script.
# No such line can be written for KILL: that signal never reaches the
# process it ends.
trap save_and_exit TERM

while true; do
    step=$((step + 1))
    # bash runs a trap between two commands, so the answer to TERM comes
    # when this short sleep is over.
    sleep 0.2
done
