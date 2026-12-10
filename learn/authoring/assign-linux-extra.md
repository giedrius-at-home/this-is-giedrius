# Assignments: the labs and the build of "Fluent Linux" (course id `linux`)

The course's ten lessons, in order: 1 the shell, 2 files and inodes,
3 processes and signals, 4 system calls, 5 virtual memory and the page
cache, [lab A], 6 ssh and tmux, 7 systemd and logs, 8 namespaces and
cgroups, 9 networking, 10 /proc and /sys, [lab B], then the build.
They are being written by other agents at this moment; you cannot read
them, so rely on the topic names. Your prompt names YOUR section.

## What this server allows (checked on 2026-12-08)

His server is this machine: Ubuntu 26.04 on ARM, 2 cores. You run as
an ordinary user, as he may.

- `systemctl --user`, `systemd-run --user` and `journalctl --user`
  work. `systemd-run --user --scope -p MemoryMax=64M …` puts a command
  in a cgroup of its own with that limit (controllers `cpu memory
  pids` are delegated to the user). Lingering is off.
- **Unprivileged user namespaces are refused**:
  `unshare --user --map-root-user true` fails with "write failed
  /proc/self/uid_map: Operation not permitted", because
  `kernel.apparmor_restrict_unprivileged_userns` is 1 (Ubuntu's
  default since 23.10). So every step that creates a namespace needs
  root on this machine. You have no `sudo`: you cannot run those
  steps. Do NOT look for a way round the restriction; it is a security
  control.
- Not installed: `strace`, `docker`, `podman`, `bwrap`, `tmux`,
  manual pages, `numactl`, the `sysstat` tools. Installed: `perf`,
  `gcc`, `make`, Rust, `python3` (check), `curl` (check), `ip`, `ss`.
- The owner's live application runs here. Keep to the limits in
  `brief-lesson.md`. One addition for the labs: you MAY provoke a
  cgroup's own out-of-memory kill, but only inside
  `systemd-run --user --scope -p MemoryMax=64M -p MemorySwapMax=0`,
  with a program that stops by itself at 200 MB.

Whatever you cannot run, write with extra care from what you are sure
of, mark in your report as NOT RUN with the reason, and tell the
learner in the step that it needs root.

## Lab A. lab_machine.rs · `linux.lab-machine` · "A live machine, read closely"

(`Lesson::new("linux", "lab-machine", ...)`; follow `brief-lab.md`.)
Material: `learn/labs/linux/machine/`. It exercises lessons 1 to 5 on
his server (most of it also works on macOS: say where not). Each
experiment is predicted first. Ideas, to shape as you see fit:
1. a pipeline over a log the material generates (a script making a
   few hundred thousand lines from a fixed seed): the top talkers
   with `cut | sort | uniq -c | sort -rn | head`, and the same in one
   `awk`; `set -o pipefail` and the exit status of a pipeline whose
   first stage fails;
2. `cmd >out 2>&1` against `cmd 2>&1 >out`, with a command that
   writes to both streams;
3. quoting: a file with a space in its name, `$var` against `"$var"`,
   `find -print0 | xargs -0`;
4. names and inodes: `ls -li`, a hard link, a symbolic link, the link
   count, removing the original; a file deleted while a process holds
   it open, found again under `/proc/<pid>/fd` and its space freed
   when the process ends;
5. permissions: a directory he can traverse but not list; `umask`
   and the mode a new file gets;
6. a zombie made on purpose (a tiny program in the material whose
   parent does not wait), seen as `Z` in `ps`, and reaped when the
   parent exits; an orphan adopted;
7. signals: a script with a `trap` on TERM that "saves a checkpoint"
   and exits 0; `kill -TERM`, `kill -KILL` and the two exit statuses
   (143 against 137) seen from the parent shell with `wait`;
8. what a system call costs, without `strace`:
   `dd if=/dev/zero of=/dev/null bs=1 count=1000000` against the same
   megabyte with `bs=1M`, and the cost per call he derives from the
   two times; then `strace -c` on `cat` as an optional step where
   `strace` is installed;
9. reserved against resident memory: a small program that allocates
   200 MB and touches a quarter of it, watched in `/proc/<pid>/status`
   (`VmSize`, `VmRSS`) and by its minor page faults;
10. the page cache: a 200 MB file read twice with `dd`, the two
    times, and `free -h` before and after (`Cached` grows; no root
    needed to see it, and no dropping of caches).
End with what he can do now and "next: ssh and tmux".

## Lab B. lab_container.rs · `linux.lab-container` · "A service, a network and a container by hand"

(`Lesson::new("linux", "lab-container", ...)`; follow `brief-lab.md`.)
Material: `learn/labs/linux/container/`. It exercises lessons 6 to 10
on his server, reached from his Mac. Three parts:
1. **A service**: a small HTTP server of his own (for example
   `python3 -m http.server` bound to 127.0.0.1, or a few lines in the
   material) run as a user unit he writes in
   `~/.config/systemd/user/`; `systemctl --user start`, `status`,
   `journalctl --user -u … -f`; kill it and watch `Restart=on-failure`
   bring it back, then crash it in a loop and meet the start limit;
   a timer that runs a script every minute; clean everything up at
   the end (stop, disable, remove the files, `daemon-reload`).
2. **A network**: `ss -tlnp` finds his listener; `curl -v` to
   127.0.0.1 and to the machine's own address, with the bind address
   changed between them (refused against accepted); from his Mac, an
   `ssh -L` forward to the loopback-only service (you cannot run
   this: write it carefully and mark it NOT RUN); a name looked up
   with `getent hosts`; a transfer timed and compared with the link's
   arithmetic.
3. **A container by hand**: first what needs no root: a memory limit
   with `systemd-run --user --scope -p MemoryMax=64M` around the
   material's allocating program, ending in the cgroup's own
   out-of-memory kill and exit status 137, with `memory.events`
   read before it ends; a CPU quota with `-p CPUQuota=50%` around a
   busy loop, seen in `top` and in the scope's `cpu.stat`
   (`nr_throttled`). Then what needs root on his server (say why:
   the AppArmor restriction above, and that on a machine without it
   `unshare --user --map-root-user` does the same unprivileged):
   `sudo unshare --pid --fork --mount-proc --uts --net bash`, then
   inside it `ps -e`, `hostname box`, `ip link`, and from a second
   terminal `lsns` and `sudo nsenter -t <pid> -a`; a root filesystem:
   an overlay mount of two directories and a look at the copy-up and
   the whiteout. Keep the root part short, exact and clearly
   separated, since you cannot run it; give for each command what he
   should see, from what you are sure of. If he has no `sudo` there,
   tell him the build's README lists ways to get a Linux machine
   where he is root (a virtual machine on his Mac).
End with what he can do now and "next: the build, a container
runtime".

## Build. build.rs · "A container runtime"

(Follow `brief-build.md`.) Starter `learn/builds/container-runtime/`,
reference `learn/builds/.reference/container-runtime/`, build id
`container`. He writes, in Rust, a small runtime that runs a command
isolated as Docker's `runc` isolates it: its own PID, mount, UTS, IPC
and network namespaces, a root filesystem of its own, a cgroup with
limits, and an init that reaps. One dependency is allowed and needed:
`libc` (version 0.2.191 is in the local registry cache; use
`cargo … --offline`), for `clone`/`unshare`, `mount`, `pivot_root`,
`sethostname`, `prctl`, `waitpid`. `unsafe` is confined to one small
module of thin, documented wrappers.

The hard constraint: on this machine neither you nor CI can create a
namespace (see above). So design the crate in two layers and be
strict about it:

- **Everything that can be pure is pure and fully tested here**: the
  command line (`run --rootfs DIR --hostname H --memory 256M
  --cpus 1.5 --pids 100 -- CMD ARGS…`) parsed into a spec; sizes and
  CPU counts turned into the exact text of `memory.max`, `cpu.max`
  and `pids.max`; the uid/gid map lines; the plan of mounts for the
  root filesystem (what is mounted where with which flags, in order,
  including `/proc`, a minimal `/dev`, and the overlay's `lowerdir`,
  `upperdir`, `workdir` option string); an image layer reader: a tar
  archive (ustar, written and read by hand: 512-byte headers, octal
  sizes, checksums) unpacked into a directory, with later layers'
  whiteout files (`.wh.name`, `.wh..wh..opq`) applied as the OCI
  image specification says; the exit status a runtime reports for a
  child that exited or was killed by a signal (128 + n).
- **What needs the kernel is small and tested where the kernel
  allows**: the cgroup (create, write limits, add a process, read
  `memory.events`, remove) is tested against a real delegated cgroup
  when the test runs inside `systemd-run --user --scope` and against
  a plain temporary directory otherwise; the init duties (reap every
  child, forward TERM and INT, exit with the main child's status) are
  tested unprivileged with `PR_SET_CHILD_SUBREAPER`; the namespaces,
  `pivot_root` and the mounts are tested only where the test finds it
  may create them (it is root, or unprivileged user namespaces work):
  otherwise each such test prints one line, "skipped: needs root or
  unprivileged user namespaces (see README)", and passes.

Milestones, about seven: the spec and its parsing; cgroup limits; the
tar reader and layers with whiteouts; the mount plan; init duties;
namespaces and hostname (privileged); the root filesystem and the
whole `run` (privileged), ending with
`sudo ./target/debug/box run --rootfs … -- /bin/sh` giving a shell
that is PID 1, sees only its own processes, has its own hostname and
no network, and is killed with 137 when it exceeds its memory. For a
root filesystem without downloads, the README shows how to make one
from the host (a directory with bind mounts of `/usr`, `/bin`,
`/lib`, read-only), and how to export one from an image where Docker
is at hand.

The README must be honest about where the privileged milestones can
be run: a machine where he is root (his server through `sudo`, if he
has it), or a Linux virtual machine on his Mac (name the common free
options you are sure exist, without instructions you cannot check);
and it says that macOS itself cannot run this, since the kernel
features are Linux's.

In your report, list precisely which tests of the reference ran here
and which were skipped, and treat the skipped paths as unverified:
write that code with particular care, in the order the `runc`-style
sequence requires (unshare or clone, write the maps, fork so that the
child is PID 1, mount `/proc`, make mounts private, bind the new
root, `pivot_root`, unmount the old root, set the hostname, exec),
and say exactly what you would like checked on a machine with root.
Measures (he predicts first): the time to start a container
(`box run … /bin/true`) against starting the same command directly;
the memory at which his limit kills an allocating program against the
limit he set; the share of a core a busy loop gets under
`--cpus 0.5`.
