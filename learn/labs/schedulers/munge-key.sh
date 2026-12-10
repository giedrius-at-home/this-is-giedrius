#!/bin/sh
# Give the other machines this machine's MUNGE key, so that all share one.
# Run it on the controller, as yourself, with sudo; name the other machines:
#     sh munge-key.sh laptopone laptoptwo
# Each must be reachable by ssh and let you use sudo without a password
# (ssh cannot pass a password prompt through here). It keeps each machine's
# old key as munge.key.before-lab, never deletes one, and prints a checksum
# of the key on every machine: they must all be the same. The checksum is of
# a secret: compare it, do not paste it anywhere.
set -eu
[ $# -ge 1 ] || { echo "usage: sh munge-key.sh HOST..." >&2; exit 2; }
key=/etc/munge/munge.key

# Ubuntu's munge package makes a key when it is installed. Make one only if
# there is none, as the munge user (mungekey(8): run it as munged's user).
if ! sudo test -e "$key"; then
    sudo -u munge mungekey --create --keyfile "$key"
fi
echo "here: $(sudo md5sum "$key" | cut -d' ' -f1)"

for host in "$@"; do
    # Keep the old key, write the new one owned by munge with mode 600,
    # restart munged there, and print the checksum it now has.
    sudo cat "$key" | ssh "$host" "sudo cp -p $key $key.before-lab 2>/dev/null; \
        sudo install -o munge -g munge -m 600 /dev/stdin $key && \
        sudo systemctl restart munge && \
        echo \"$host: \$(sudo md5sum $key | cut -d' ' -f1)\""
done
