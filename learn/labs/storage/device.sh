#!/bin/sh
# What the block device under a folder says about itself. Reads only.
#
#     sh device.sh [folder]        (default: the current folder)
#
# Finds the filesystem the folder is on, the partition it sits on and the
# disk under that, then prints lsblk's view, the disk's queue/ files
# (Documentation/ABI/stable/sysfs-block), its hardware queues and the mount.
set -eu
dir=${1:-.}
part=$(findmnt -no SOURCE -T "$dir")
disk=$(lsblk -no PKNAME "$part" | head -n 1)
[ -n "$disk" ] || disk=$(basename "$part")
echo "folder $dir is on $part, on disk $disk"
lsblk -d -o NAME,ROTA,SCHED,DISC-GRAN,LOG-SEC,PHY-SEC,SIZE "/dev/$disk"
q=/sys/block/$disk/queue
for f in logical_block_size physical_block_size rotational write_cache fua \
         discard_granularity scheduler nr_requests read_ahead_kb max_sectors_kb; do
    echo "$f: $(cat "$q/$f")"
done
for m in /sys/block/"$disk"/mq/*; do
    [ -d "$m" ] && echo "hardware queue $(basename "$m"): cpus $(cat "$m/cpu_list"), tags $(cat "$m/nr_tags")"
done
findmnt -no SOURCE,FSTYPE,OPTIONS -T "$dir"
