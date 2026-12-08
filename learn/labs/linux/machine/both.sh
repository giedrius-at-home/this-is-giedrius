#!/bin/sh
# Writes one line to each of its two output streams.
#
# Lesson: the shell.

# File descriptor 1, standard output: what the program is for.
echo "result: 42"

# File descriptor 2, standard error: what it has to say about the work.
echo "warning: the disk is nearly full" >&2
