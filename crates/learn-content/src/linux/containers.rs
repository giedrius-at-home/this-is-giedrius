//! Lesson 8: namespaces and cgroups: what a container is made of.
//!
//! Its figures: one process and the namespaces it may have of its own, an
//! overlay mount to read, write and delete in, a CPU quota spent by a pool
//! of threads, and a memory limit filled by anonymous memory and page
//! cache.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, bytes, counted, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![containers()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ctr-ns" => Box::new(Namespaces::new(spec)),
        "ctr-overlay" => Box::new(Overlay::new(spec)),
        "ctr-cpu" => Box::new(Throttle::new(spec)),
        "ctr-mem" => Box::new(Memory::new(spec)),
        _ => return None,
    })
}

fn containers() -> Lesson {
    Lesson::new("linux", "containers", "What a container is made of", 20)
        .summary("Take a container apart into namespaces, cgroups and a root filesystem, and explain from them why a job is throttled on a 64-core node or killed while the node has memory free.")
        .text(
            "You have typed `docker run` and got what looks like a small machine: its own files, its own process list, its own network address. It is not a machine. A **container** is an ordinary process, the thing the processes lesson took apart: it has a PID on the host, a parent, signals and an exit status. The kernel treats it differently in two ways only: it shows it a restricted view of the system, and it holds it to a budget.

Three ingredients do all of it:

- **namespaces** decide what the process can *see*: which processes, mounts, network interfaces, host name and user ids exist for it;
- **cgroups** (control groups) decide what it can *use*: how much CPU time, memory and I/O, how many processes;
- a **root filesystem** decides what its `/` is: a directory tree unpacked from an image.

The kernel has no object called a container. `docker run` is a program that sets up these three things and then calls `exec` on your command. Writing that program is this course's build.

Because it is only a process, a container runs on the **host's kernel**. An image built from Ubuntu 22.04 brings Ubuntu's files, not Ubuntu's kernel: `uname -r` prints the same inside and outside. A **virtual machine** is the other design: it boots a kernel of its own on emulated hardware, which costs seconds and memory, where starting a container costs little more than starting a process. It is also why Docker on your Mac quietly runs a Linux virtual machine: a Linux container needs a Linux kernel to be a process of.",
        )
        .text(
            "A **namespace** wraps one kind of system-wide resource, so that the processes inside it see a copy of their own. Every process is in exactly one namespace of each type, and a child starts in its parent's. Linux has eight types:

- `pid`: process numbers. Numbering starts again inside, so the first process is PID 1 and `ps -e` lists a handful of processes.
- `mnt`: the table of mounts. What is mounted inside, and so what `/` is, cannot be seen outside.
- `net`: interfaces, addresses, routes, firewall rules and ports. A new one holds a single loopback interface, down, so port 8000 inside is not port 8000 on the host.
- `uts`: the host name.
- `ipc`: System V shared memory and POSIX message queues.
- `user`: user and group ids, and capabilities. Uid 0 inside can be an ordinary uid outside.
- `cgroup`: the view of the cgroup tree. The process sees its own group as the root.
- `time`: the monotonic and boot clocks, not the wall clock.

A namespace is a kernel object with a number. A process's namespaces are links in `/proc/<pid>/ns`, and two processes share one exactly when the numbers are equal:

```bash
ls -l /proc/$$/ns
```

Each line ends in something like `pid:[4026531836]`. `lsns` turns it round and lists the namespaces, with how many processes are in each. Two of its lines:

```
        NS TYPE   NPROCS   PID USER COMMAND
4026531832 mnt        15 12107 dev  -bash
4026531836 pid        15 12107 dev  -bash
```

On a machine with no containers nearly every process shows the same eight numbers, those of the namespaces made at boot. Without `sudo`, `lsns` lists only your own processes.",
        )
        .figure(
            fig("ctr-ns"),
            "One process, started by you as uid 1000. Press a namespace to give the process its own, and read what each command now prints inside. Start with pid.",
        )
        .goal(
            "isolate",
            "Make `ps -e` inside list only the container's own processes, with the shell as PID 1, and give the container a host name of its own.",
            fig("ctr-ns"),
            "ps=own&hostname=own",
            "Three things had to happen.

First the `user` namespace. Creating any of the other seven needs the capability `CAP_SYS_ADMIN`, which root has and you do not. A user namespace is the one kind an ordinary user may create, and inside it the process is uid 0 with every capability, but only over the namespaces it goes on to create. The host still sees uid 1000: files it writes belong to you, and it can read nothing you could not. This is a **rootless** container. Docker's daemon runs as root and skips the step; Podman, Apptainer and your build start with it.

Then `pid` and `mnt` together. A new pid namespace made the shell PID 1, but `ps` does not ask the kernel for a list: it reads the directories of `/proc`, and `/proc` was still the host's mount. Only a mount namespace of its own, with a fresh `/proc` mounted in it, shows the new numbering.

Last `uts`, so that `hostname box` changes the name inside and nowhere else.

Seen from the host nothing happened: it is still PID 48210, owned by uid 1000.",
        )
        .hint("Press pid first and read the refusal. Later, compare what echo $$ prints with what ps -e lists: which namespace does /proc belong to?")
        .text(
            "Three system calls stand behind every container tool:

- `clone(flags)` creates a child process, as `fork` does, directly inside new namespaces. There is one flag per type: `CLONE_NEWUSER`, `CLONE_NEWPID`, `CLONE_NEWNS` (the mount namespace: it was the first, hence the plain name), `CLONE_NEWNET`, `CLONE_NEWUTS`, `CLONE_NEWIPC`, `CLONE_NEWCGROUP`.
- `unshare(flags)` moves the calling process itself into new namespaces. The pid namespace is the exception: the caller keeps its PID, and its *next child* becomes PID 1 of the new namespace.
- `setns(fd, type)` joins a namespace that already exists, given an open file descriptor on one of the `/proc/<pid>/ns` links. This is how `docker exec` puts a second process into a running container.

Two commands wrap them. `unshare` runs a program in new namespaces:

```bash
unshare --user --map-root-user --pid --fork --mount-proc --uts bash
```

`--map-root-user` writes the line `0 1000 1` into the new process's `/proc/<pid>/uid_map`: uid 0 inside is uid 1000 outside, for a range of one id. `--fork` is there because of the exception above. `--mount-proc` makes a mount namespace and mounts a fresh `/proc` in it. The other command, `nsenter`, runs a program inside the namespaces of a process that exists: `sudo nsenter --target 48210 --net ip addr` shows a container's interfaces with the host's `ip`, when the image has none.

> Ubuntu 24.04 and later ship an AppArmor rule that takes the capabilities away from user namespaces made by unprivileged programs. `sysctl kernel.apparmor_restrict_unprivileged_userns` prints 1 when it is on, and the `unshare` line above then fails with `write failed /proc/self/uid_map: Operation not permitted`. Switching it off takes root.

Being PID 1 of a pid namespace brings the duties of `init` from the processes lesson, and a training script is rarely written for them:

- **It must reap.** Orphans inside the namespace are handed to it as children. If it never calls `wait`, they stay as zombies.
- **A signal it has no handler for is dropped.** The kernel protects an init from signals that would kill it by default. Python installs no handler for `SIGTERM`, so `docker stop` sends `SIGTERM`, nothing happens, and 10 seconds later Docker sends `SIGKILL`, which no process can refuse: no checkpoint is saved.
- **When it exits, the namespace ends.** The kernel kills every other process in it.

`docker run --init` puts a tiny init at PID 1 that reaps and forwards signals, with your program as its child.

A process in a nested pid namespace has one PID in each namespace from the host's down to its own. The host's `/proc` lists them all, outermost first:

```bash
grep NSpid /proc/48251/status
```

```
NSpid:	48251	7
```",
        )
        .number(
            "nspid",
            "A DataLoader worker runs in a container. On the host, `/proc/48251/status` holds the line `NSpid: 48251 7`. A script inside the container wants to stop that worker with `os.kill(pid, signal.SIGTERM)`. Which `pid` must it pass?",
            7.0,
            "",
            "Inside the container the worker is PID 7: the last number of `NSpid` is the PID in the process's own namespace, and that is the only numbering a process inside can use. There, 48251 names nothing, and `os.kill` would raise `ProcessLookupError`. From the host it is the other way round: `kill 48251` reaches the worker, and `kill 7` aims at whatever the host's own PID 7 is.

Keep both numbers in mind when you debug. The kernel log and the host's `ps` name the outer PID, the application's own logs name the inner one, and they are the same process.",
        )
        .hint("The line gives one PID per namespace, the host's first and the process's own last.")
        .text(
            "The third ingredient is the directory tree the process gets as `/`. An **image** is that tree packed for transport: a **manifest**, a small JSON file that lists the image's **layers**, and a configuration (the command to run, its environment). Each layer is a tar archive of the files one build step added or changed, and it is named by the SHA-256 hash of its content, as in `sha256:9f3c…`. A name that is a hash means the same bytes are stored once and downloaded once, whoever refers to them.

The layers are not copied into one directory when a container starts. **overlayfs** stacks them: read-only **lower** directories, one writable **upper** directory that belongs to this container, and a **merged** view, which is what the container sees:

```bash
mount -t overlay overlay -o lowerdir=/layers/app:/layers/base,upperdir=/ctr/upper,workdir=/ctr/work /ctr/merged
```

In `lowerdir` the leftmost directory is the top of the stack. `workdir` is an empty directory on the same filesystem as `upperdir`, where the kernel prepares files before moving them into place. Three rules give the merged view:

- a **read** looks down the stack from the top and takes the first copy it finds;
- a **write** to a file that lives in a lower layer first copies the *whole file* into the upper directory (**copy-up**), then changes the copy;
- a **delete** of such a file cannot touch the read-only layer, so the upper directory gets a **whiteout**: a marker of that name which hides everything beneath it.",
        )
        .figure(
            fig("ctr-overlay"),
            "An image of two layers under one container's writable layer. Press a file on the right to read it and see which layer answers. Then append to /app/model.bin and watch the writable layer.",
        )
        .goal(
            "whiteout",
            "Make a file of the base layer disappear from what the container sees.",
            fig("ctr-overlay"),
            "base_gone_min=1",
            "Deleting the file wrote a whiteout into the writable layer. The base layer was not touched and still holds every byte. Three things follow:

- other containers from the same image still see the file;
- nothing was freed: `rm` inside a container never gives back the image's space;
- the same holds while an image is built. A Dockerfile step that deletes a file made by an earlier step adds a layer with a whiteout in it, and the image keeps its size. To keep a build's leftovers out of an image, remove them in the same step that made them.",
        )
        .hint("Choose a file that the base layer holds, then delete it.")
        .text(
            "Lower layers are never written, so any number of containers can share them. Ten containers from one image cost one copy of the image and ten upper directories. Two images built on the same base share the base's layers, on disk and in every pull. And because a shared file is one file to the kernel, its pages in the page cache are shared as well.

The price is that a layer is all or nothing. Bake a 4 GiB model into an image and it is a 4 GiB layer: every node downloads 4 GiB before its first container starts, and retraining the model changes the hash, so it is 4 GiB again everywhere. A changed step also rebuilds every layer after it, which is why what changes often goes last in a build. Large weights usually stay out of the image altogether.

They come in the way everything comes in that must outlive the container, since the upper directory is deleted with it. A **bind mount** puts a directory of the host at a path inside (`docker run -v /data/ckpt:/ckpt`). A **volume** is the same thing, with the directory managed by the runtime. Writes there go straight to the host's filesystem: no copy-up, and they are still there when the container is gone.

One step is left: making the merged directory the process's `/`. `pivot_root` swaps the root mount of the mount namespace for it. The runtime then unmounts the old root, and no path leads to the host's files any more. The older `chroot` only changes where one process starts resolving `/`. The host's tree stays mounted in the same namespace, where a root process can climb back out to it, and `chroot` does nothing about processes, network or users. By itself it is not isolation.",
        )
        .number(
            "disk",
            "An image has three layers: 1 GiB (the OS and Python), 5 GiB (PyTorch and its CUDA libraries) and 4 GiB (a model's weights). A node runs 8 containers from it. Each writes 0.5 GiB of logs and temporary files inside the container, and one of them also appends a line to the weights file. How many GiB of disk do the image and the 8 containers take together?",
            18.0,
            "GiB",
            "The three layers are stored once: 1 + 5 + 4 = 10 GiB. Each container adds only its writable layer: 8 × 0.5 = 4 GiB. And the container that appended one line to the weights caused a copy-up of the whole 4 GiB file into its own writable layer. 10 + 4 + 4 = 18 GiB, where eight full copies would be 84 GiB.

The copy-up is the part people miss. overlayfs copies files, not blocks, so one changed byte of a large file from the image costs the whole file, in every container that changes it. Whatever a container will modify belongs on a volume.",
        )
        .with(fig("ctr-overlay").set("containers", 8))
        .hint("The image is stored once. Then ask what each container's writable layer holds, and what an append does to a file that lives in a lower layer.")
        .text(
            "Namespaces limit what a process sees. Nothing so far stops it from using every core and all the memory of the node. That is the job of a **cgroup**: a group of processes whose use of a resource the kernel counts and limits together.

In cgroups v2, which every current distribution uses, the groups form one tree, and the tree is a filesystem at `/sys/fs/cgroup`. A directory is a group. `mkdir` makes one, writing a PID into its `cgroup.procs` moves a process in, and writing a number into a file sets a limit. Every process is in exactly one group:

```bash
cat /proc/self/cgroup
```

```
0::/user.slice/user-1000.slice/session-3.scope
```

systemd builds this tree, with a group for each service and each login session. A container runtime adds a group for each container.

**Controllers** attach the limits. Each adds files to a group:

- `cpu.max`: the CPU budget, written `quota period` in microseconds. `200000 100000` is 200 ms of CPU time in every 100 ms. `max 100000` is no limit.
- `cpu.weight`: the group's share when CPUs are fought over (100 unless set). It never slows a group on an idle machine.
- `cpu.stat`: what the group has used, and `nr_periods`, `nr_throttled` and `throttled_usec`, which come up below.
- `cpuset.cpus`: the cores the group may run on, such as `0-1`.
- `memory.max`: the hard limit in bytes. `memory.high`: a softer line, above which the group is slowed and its memory reclaimed, but nothing is killed. `memory.current`: what it uses now. `memory.events`: counters, among them `oom_kill`.
- `pids.max`: how many processes and threads may exist, which stops a fork bomb.
- `io.max`: bytes and operations per second on one block device, as in `8:0 wbps=10485760`.

A limit covers the whole subtree beneath it. `docker run --cpus=2 --memory=8g` writes `200000 100000` into `cpu.max` and `8589934592` into `memory.max`. A Kubernetes pod's `limits` do the same, and its CPU `requests` become `cpu.weight`. Inside a container the cgroup namespace makes its own group the root of the view, so there the files are simply `/sys/fs/cgroup/cpu.max` and `/sys/fs/cgroup/memory.max`.",
        )
        .word(
            "cpumax",
            r#"A pod asks for `limits: cpu: "1500m"`, which is 1.5 cores. Write the line the runtime puts into `cpu.max`, with the usual period of 100 ms."#,
            &["150000 100000"],
            "1.5 cores' worth is 1.5 × 100 ms = 150 ms of CPU time in each 100 ms period, and the file counts in microseconds: `150000 100000`.

Notice what the line does not say: it names no cores. Three threads that each run half the time fit it as well as one thread flat out beside one at half speed.",
        )
        .hint("First the quota, then the period, both in microseconds. 100 ms are 100 000 µs.")
        .text(
            "`cpu.max` is a budget of CPU **time**, not a number of cores. With `200000 100000` all the group's threads together may run for 200 ms in each 100 ms window. Two threads flat out use exactly that. When the budget is spent the kernel **throttles** the group: every one of its threads is taken off the CPU until the next period begins.

The quota hides nothing. On a 64-core node `nproc`, Python's `os.cpu_count()` and `/proc/cpuinfo` still say 64 inside the container, because no namespace covers the number of CPUs. And libraries size their thread pools from that number: OpenMP does, and with it PyTorch's intra-op pool and the BLAS under NumPy.

So a model server limited to 2 cores on that node starts 64 threads for one matrix product. All 64 run at once, since the node has the cores, and together they burn 64 ms of CPU time in every millisecond. The 200 ms budget is gone after 200 ÷ 64 ≈ 3.1 ms. For the other 96.9 ms of the period nothing in the container runs. A request that arrives in that gap waits it out, and the latency graph grows a comb of spikes of nearly 100 ms, while the CPU dashboard shows a calm 2 cores in use.

> The kernel deals the quota out to each core in slices of 5 ms, so the real pattern is more ragged than this arithmetic. The stall is the same.",
        )
        .figure(
            fig("ctr-cpu"),
            "The quota is an area: cores busy times time. Slide the threads down from 64 and watch the same area change its shape.",
        )
        .number(
            "throttled",
            "A data loader runs 16 busy threads in a container whose `cpu.max` is `400000 100000`, on a node with 32 cores. For how many milliseconds of each 100 ms period is the container throttled?",
            75.0,
            "ms",
            "The quota is 400 ms of CPU time per period: 4 cores' worth. Sixteen threads on 32 cores all run at once and use 16 ms of CPU time per millisecond, so the budget lasts 400 ÷ 16 = 25 ms, and the group is stopped for the other 75 ms.

You would see it in the group's `cpu.stat`: `nr_throttled` rises as fast as `nr_periods`, ten times a second. On a healthy group `nr_throttled` hardly moves.",
        )
        .hint("How much CPU time do 16 running threads use in one millisecond? How long does 400 ms last at that rate?")
        .goal(
            "unthrottle",
            "This is the model server from the text: a quota of 2 cores, and 64 threads on 64 cores. Without raising the quota, make the throttling go away while the container still uses all 200 ms of every period.",
            fig("ctr-cpu"),
            "throttled=0&quota=2&used=200",
            r#"Two settings work, and they are the two real fixes.

**Set the thread count from the quota.** With 2 busy threads the group uses 2 ms of CPU time per millisecond, the budget lasts the whole period and nothing is ever stopped. In practice that is `OMP_NUM_THREADS=2` in the container's environment, or in a program that runs in a container:

```python
quota, period = open("/sys/fs/cgroup/cpu.max").read().split()
if quota != "max":
    torch.set_num_threads(max(1, int(quota) // int(period)))
```

**Or shrink the cores the group may run on**, which is `cpuset.cpus` (`docker run --cpuset-cpus=0-1`). Now 64 threads take turns on 2 cores and cannot use more than 2 ms per millisecond. `nproc` and OpenMP count the cores a process is allowed on, so they say 2 without being told; `os.cpu_count()` still says 64.

Either way the container does the same 200 ms of work per period as before. What changed is that the work is spread evenly, and no request meets a 97 ms hole. In practice it also gets faster: 64 threads sharing 3 ms of running time spend much of it switching, and waiting for locks held by threads that are frozen.

Rust is one of the few that looks for itself: `std::thread::available_parallelism()` takes the cgroup quota into account, and Rayon and Tokio size their pools from it."#,
        )
        .hint("The quota allows 2 ms of CPU time per millisecond. What is the largest number of threads running at once that stays within it? There is a second way, through the cores.")
        .text(
            "`memory.max` is the other budget, and it counts more than most people expect. Three things are charged to a group:

- **anonymous memory**: heaps and stacks, so every NumPy array, every tensor on the CPU, and weights read in with `torch.load`;
- **page cache**: the pages of every file its processes read or wrote, which the kernel keeps in RAM, as the memory lesson showed. They are charged to the group that touched them first;
- **tmpfs**, which includes `/dev/shm`, and some kernel memory used on the group's behalf.

When one more page would take `memory.current` past `memory.max`, the kernel first **reclaims** inside the group. Clean cache pages are simply dropped, since the file still holds them, and dirty ones are written out first. Anonymous memory cannot be dropped, only swapped, and containers normally run without swap.

If reclaim cannot make room, the kernel's OOM killer runs **inside the group**: it picks one of the group's processes and sends it `SIGKILL`. The exit status reads 128 + 9 = **137**, Kubernetes reports `OOMKilled`, the `oom_kill` counter in `memory.events` goes up by one, and the kernel log gets a line beginning `Memory cgroup out of memory`. How much memory the node has free plays no part. Nor can the process see it coming: `free` inside the container prints the node's memory, for the same reason `nproc` prints the node's cores.",
        )
        .figure(
            fig("ctr-mem"),
            "A group limited to 8 GiB on a node with 64 GiB. Load the model, then read the 12 GiB dataset file and watch which part gives way.",
        )
        .goal(
            "oom",
            "Read a file larger than `memory.max` without the process being killed. Then find the allocation that does get it killed.",
            fig("ctr-mem"),
            "bigread=1&kills_min=1",
            "The read was safe however large the file. Cache filled the room the anonymous memory left, and after that each new page pushed out an old one. `memory.current` sat at the limit all the while, which is normal: a container whose dashboard says 99% memory may simply have read a big file. `memory.stat` splits the number into `anon` and `file`.

Each allocation then took room from the cache, and that was still free of charge. The fatal one was the first to need more anonymous memory than `memory.max` allows by itself: with the limit left at 8 GiB and a 4 GiB model, the fifth extra GiB. The kernel dropped all the cache, found that 9 GiB cannot fit in 8, and killed the process. The node's bar was never near full.

One stage before the kill is worth knowing. With anonymous memory just under the limit there is no room for cache at all, so every file read goes to the disk, and even the pages of the program's own code are dropped and read back. A job in that state crawls for minutes and then dies. Setting `memory.high` a little below `memory.max` makes it show sooner: above that line the kernel slows the group down and reclaims hard, but does not kill.",
        )
        .hint("Load the model and read the file: what happened to the cache, and to the process? Then keep allocating and watch the cache.")
        .multi(
            "survive",
            "A container has a `memory.max` of 8 GiB and no swap. Tick every case in which the process survives.",
            &[
                "It holds 5 GiB of anonymous memory and 3 GiB of page cache, then allocates and fills 2 GiB more.",
                "It holds 2 GiB of anonymous memory and runs `sha256sum` over a 20 GiB dataset file.",
                "It holds 6 GiB of anonymous memory and 2 GiB of page cache, then allocates and fills 3 GiB more.",
                "It holds 4 GiB of anonymous memory, its DataLoader workers have left 3 GiB of batches in `/dev/shm`, and it allocates and fills 2 GiB more.",
                "It holds 7 GiB of anonymous memory and memory-maps a 6 GiB weights file read-only, touching every page once.",
            ],
            &[0, 1, 4],
            "Count only what cannot be dropped, and compare that with the limit.

- 5 + 2 = 7 GiB of anonymous memory fits in 8. The cache shrinks from 3 GiB to 1 GiB to make room.
- A checksum reads the file through the page cache a piece at a time. The cache never holds more than the 6 GiB that are free, and the anonymous 2 GiB do not grow.
- 6 + 3 = 9 GiB of anonymous memory cannot fit in 8, however much cache is dropped: killed.
- Files in `/dev/shm` live in memory and nowhere else, so without swap they cannot be dropped: 4 + 3 + 2 = 9 GiB, killed. (Docker also caps `/dev/shm` itself at 64 MiB unless you pass `--shm-size`, which is why DataLoader workers die with a bus error in a default container.)
- Pages of a file mapped read-only are page cache: at most 1 GiB of them are in memory at a time, and the rest are dropped and read again when touched. It survives, slowly.

A page is charged when it is first touched, not when `malloc` returns, which is why the options say *fills*.",
        )
        .hint("Which of these kinds of memory can the kernel drop and fetch again from a disk?")
        .text(
            "A runtime does a few more things, each a line or two in your build:

- **Capabilities.** Root's power is split into about 40 separate rights: `CAP_NET_ADMIN` configures interfaces and firewalls, `CAP_SYS_ADMIN` mounts filesystems and much else. The runtime drops most of them before `exec`, so root in a container cannot reconfigure the host even where a namespace leaves a gap.
- **seccomp.** A filter the kernel runs on every system call the process makes, the boundary the system calls lesson drew. Docker's default refuses a few dozen calls that an ordinary program never needs, `reboot` and `kexec_load` among them.
- **A network.** A new net namespace has only a dead loopback. The runtime makes a **veth pair**, a virtual cable, puts one end inside as `eth0` and plugs the other into a **bridge** on the host. The next lesson builds this by hand.

The names you meet are layers of one stack:

- **runc** does the work of this lesson: given a root filesystem and a `config.json`, it calls `clone`, fills in the cgroup, pivots the root and `exec`s the command.
- **containerd** is a daemon that pulls and stores images, prepares the overlay mounts and calls runc.
- **Docker** and **Podman** are the tools you type. Docker talks to a root daemon that uses containerd; Podman has no daemon and runs containers as an ordinary user.
- **Kubernetes** decides which node runs which container, and asks that node's containerd to start it.

They work together because of the **OCI** specifications (Open Container Initiative), above all the image format (manifest, layers, configuration) and the runtime's `config.json`.

On a cluster you will meet one more. HPC sites give users no root and allow no daemon on shared nodes, so they run **Apptainer** (formerly Singularity), as Snellius, the Dutch national supercomputer, does: an image is a single read-only file, the container runs as you, and it keeps the host's network and your home directory, so MPI and the parallel filesystem work as they do outside. And a GPU is never copied into a container. It arrives as device files such as `/dev/nvidia0`, bind-mounted from the host together with the host driver's libraries, which is what `docker run --gpus all` and `apptainer run --nv` arrange. A later stage returns to both.",
        )
        .order(
            "runtime",
            "Put what a runtime does to start a container in order.",
            &[
                "Fetch the image's layers and stack them with overlayfs",
                "`clone` a child with the `CLONE_NEW…` flags; the parent writes its uid map and puts it in a cgroup",
                "In the child, `pivot_root` into the merged directory and unmount the old root",
                "Drop capabilities and load the seccomp filter",
                "`exec` the image's command",
            ],
            "Each step needs what the one before it made, or must happen before the next takes a power away.

The merged directory must exist before anything can pivot into it. `clone` makes the child and its namespaces; only then is there a PID to write into `uid_map` and `cgroup.procs`, and the limits must hold before the program's first instruction. `pivot_root` needs the mount namespace and `CAP_SYS_ADMIN`, so it comes before the capabilities are dropped. The seccomp filter goes on last, because it would refuse the very calls the set-up has just used. `exec` ends it: from here the process is the image's program, and it never ran a moment unconfined.

That list is also the plan of your build.",
        )
        .text(
            "**What you can do now**

- Say what a container is: a process in namespaces of its own, in a cgroup, with an overlay mount as its root, on the host's kernel.
- Name what each namespace isolates, find a process's namespaces under `/proc/<pid>/ns`, and make new ones with `unshare`.
- Predict what a read, a write and a delete do in an overlay mount, and what an image and its containers cost on disk.
- Read and write `cpu.max` and `memory.max`, and work out how long a group is throttled from its threads and its quota.
- Explain exit status 137 on a node with memory free, and tell page cache from the anonymous memory that kills.
- List what a runtime does, in order, from `clone` to `exec`.

Next: networking from the command line.",
        )
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(f64::from(min), f64::from(max))) as u32
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

// One process and its namespaces.

/// A type of namespace the figure lets the process have of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ns {
    User,
    Pid,
    Mnt,
    Net,
    Uts,
}

impl Ns {
    const ALL: [Self; 5] = [Self::User, Self::Pid, Self::Mnt, Self::Net, Self::Uts];

    fn key(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Pid => "pid",
            Self::Mnt => "mnt",
            Self::Net => "net",
            Self::Uts => "uts",
        }
    }

    fn at(self) -> usize {
        Self::ALL.iter().position(|n| *n == self).unwrap_or(0)
    }
}

/// The process as the host knows it, whatever it sees inside.
const HOST_PID: u32 = 48_210;
const HOST_UID: u32 = 1000;
/// How many processes the host runs, and its name.
const HOST_PROCESSES: usize = 212;
const HOST_NAME: &str = "node07";
/// The name the process gives its own UTS namespace.
const OWN_NAME: &str = "box";

/// One process started by an ordinary user, and the namespaces it has of
/// its own: what a few commands print inside follows from them.
#[derive(Clone, Debug)]
pub struct Namespaces {
    /// Whether the process has its own namespace of each type of
    /// [`Ns::ALL`].
    own: [bool; 5],
    /// The namespace the kernel just refused to create.
    refused: Option<Ns>,
    /// Leaving the user namespace took the others with it.
    dropped: bool,
}

impl Namespaces {
    /// `user`, `pid`, `mnt`, `net` and `uts` start the process with that
    /// namespace of its own; the last four count only beside `user`.
    pub fn new(spec: &FigureSpec) -> Self {
        let user = spec.flag("user");
        let mut own = [false; 5];
        for ns in Ns::ALL {
            own[ns.at()] = user && spec.flag(ns.key());
        }
        Self {
            own,
            refused: None,
            dropped: false,
        }
    }

    fn has(&self, ns: Ns) -> bool {
        self.own[ns.at()]
    }

    /// The uid the process sees itself run as.
    fn uid_inside(&self) -> u32 {
        if self.has(Ns::User) { 0 } else { HOST_UID }
    }

    /// The PID the process sees itself as.
    fn pid_inside(&self) -> u32 {
        if self.has(Ns::Pid) { 1 } else { HOST_PID }
    }

    /// Whether `ps` inside lists only the namespace's own processes: it
    /// reads `/proc`, so the numbering shows only in a `/proc` mounted
    /// inside a mount namespace of its own.
    fn ps_own(&self) -> bool {
        self.has(Ns::Pid) && self.has(Ns::Mnt)
    }

    /// What `ps -e` lists inside, in words.
    fn ps_text(&self) -> String {
        if self.ps_own() {
            "bash as PID 1, and ps".to_owned()
        } else if self.has(Ns::Pid) {
            format!("{HOST_PROCESSES}: /proc is still the host's")
        } else {
            format!("{HOST_PROCESSES} processes: the host's")
        }
    }

    fn hostname(&self) -> &'static str {
        if self.has(Ns::Uts) {
            OWN_NAME
        } else {
            HOST_NAME
        }
    }

    /// The commands that show a namespace, and what each prints inside.
    fn prints(&self, ns: Ns) -> Vec<(&'static str, String)> {
        let own = self.has(ns);
        match ns {
            Ns::User => vec![(
                "id -u",
                if own {
                    format!("0, and {HOST_UID} on the host")
                } else {
                    HOST_UID.to_string()
                },
            )],
            Ns::Pid => vec![
                ("echo $$", self.pid_inside().to_string()),
                ("ps -e", self.ps_text()),
            ],
            Ns::Mnt => vec![(
                "ls /",
                if own {
                    "bin etc lib proc usr: the image's"
                } else {
                    "bin boot home proc …: the host's"
                }
                .to_owned(),
            )],
            Ns::Net => vec![(
                "ip addr",
                if own {
                    "lo only, and it is DOWN"
                } else {
                    "lo, and enp0s6 with 10.0.0.20"
                }
                .to_owned(),
            )],
            Ns::Uts => vec![("hostname", self.hostname().to_owned())],
        }
    }

    /// Asks for a namespace of its own, or gives one back.
    fn press(&mut self, ns: Ns) {
        self.refused = None;
        self.dropped = false;
        let at = ns.at();
        if ns == Ns::User {
            if self.own[0] {
                // The others were made with the capabilities it gave.
                self.dropped = self.own[1..].iter().any(|o| *o);
                self.own = [false; 5];
            } else {
                self.own[0] = true;
            }
        } else if self.own[at] {
            self.own[at] = false;
        } else if self.own[0] {
            self.own[at] = true;
        } else {
            // An ordinary user holds CAP_SYS_ADMIN only inside a user
            // namespace of its own.
            self.refused = Some(ns);
        }
    }

    fn names(&self, own: bool) -> Vec<&'static str> {
        Ns::ALL
            .into_iter()
            .filter(|ns| self.has(*ns) == own)
            .map(Ns::key)
            .collect()
    }
}

/// "a", "a and b", "a, b and c".
fn listed(items: &[&str]) -> String {
    match items {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

impl Figure for Namespaces {
    fn size(&self) -> (u32, u32) {
        (400, 332)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((48.0, 14.0), "lf-mid lf-small lf-muted", "namespace");
        svg.text((100.0, 14.0), "lf-small lf-muted", "typed inside");
        svg.text((186.0, 14.0), "lf-small lf-muted", "prints");
        for (i, ns) in Ns::ALL.into_iter().enumerate() {
            let y = 22.0 + 50.0 * i as f64;
            let own = self.own[i];
            let state = if own { "its own" } else { "the host's" };
            let label = format!(
                "{} namespace: {state}. Press to {}.",
                ns.key(),
                if own {
                    "go back to the host's"
                } else {
                    "give the process its own"
                }
            );
            if i > 0 {
                svg.line((6.0, y - 3.0), (394.0, y - 3.0), "lf-rule");
            }
            svg.hit(&format!("ns:{}", ns.key()), &label, |s| {
                s.rect(
                    (6.0, y, 84.0, 44.0),
                    6.0,
                    if own { "lf-bit lf-on" } else { "lf-bit" },
                );
                s.text(
                    (48.0, y + 19.0),
                    if own {
                        "lf-mid lf-mono lf-bold lf-on-ink"
                    } else {
                        "lf-mid lf-mono lf-bold"
                    },
                    ns.key(),
                );
                s.text(
                    (48.0, y + 35.0),
                    if own {
                        "lf-mid lf-small lf-on-ink"
                    } else {
                        "lf-mid lf-small lf-muted"
                    },
                    state,
                );
            });
            let lines = self.prints(ns);
            let first = if lines.len() == 1 { y + 26.0 } else { y + 17.0 };
            for (k, (command, output)) in lines.iter().enumerate() {
                let base = first + 18.0 * k as f64;
                svg.text(
                    (100.0, base),
                    "lf-small lf-mono lf-muted",
                    &format!("$ {command}"),
                );
                // `ps` still showing the host is the thing to notice.
                let stale = *command == "ps -e" && self.has(Ns::Pid) && !self.ps_own();
                let class = match (stale, own) {
                    (true, _) => "lf-small lf-warn",
                    (false, true) => "lf-small lf-bold",
                    (false, false) => "lf-small",
                };
                svg.text((186.0, base), class, output);
            }
        }
        svg.line((6.0, 269.0), (394.0, 269.0), "lf-rule");
        svg.text(
            (200.0, 286.0),
            "lf-mid lf-small",
            &format!("The host sees the same process as before: PID {HOST_PID}, uid {HOST_UID}."),
        );
        if let Some(ns) = self.refused {
            svg.text(
                (200.0, 306.0),
                "lf-mid lf-small lf-mono lf-bad",
                "unshare: unshare failed: Operation not permitted",
            );
            svg.text(
                (200.0, 323.0),
                "lf-mid lf-small",
                &format!(
                    "A {} namespace needs CAP_SYS_ADMIN: make a user namespace first.",
                    ns.key()
                ),
            );
        } else if self.dropped {
            svg.text(
                (200.0, 306.0),
                "lf-mid lf-small",
                "Its other namespaces were made as root of the user namespace:",
            );
            svg.text((200.0, 323.0), "lf-mid lf-small", "they went with it.");
        } else {
            svg.text(
                (200.0, 306.0),
                "lf-mid lf-small lf-muted",
                &match self.names(true).len() {
                    0 => "It shares every namespace with the host.".to_owned(),
                    1 => "1 of these 5 namespaces is its own.".to_owned(),
                    n => format!("{n} of these 5 namespaces are its own."),
                },
            );
        }
        svg.done()
    }

    fn act(&mut self, action: &Action) {
        if let Some(key) = action.hit("ns:")
            && let Some(ns) = Ns::ALL.into_iter().find(|ns| ns.key() == key)
        {
            self.press(ns);
        }
    }

    fn readout(&self) -> String {
        let refused = self.refused.map_or_else(String::new, |ns| {
            format!(
                "Refused: a new {} namespace needs CAP_SYS_ADMIN, which an ordinary user holds only inside a user namespace of its own. ",
                ns.key()
            )
        });
        let (own, shared) = (self.names(true), self.names(false));
        let which = match (own.is_empty(), shared.is_empty()) {
            (true, _) => "The process shares every namespace with the host".to_owned(),
            (false, true) => format!("The process has its own {} namespaces", listed(&own)),
            (false, false) => format!(
                "The process has its own {} {} and the host's {}",
                listed(&own),
                if own.len() == 1 {
                    "namespace"
                } else {
                    "namespaces"
                },
                listed(&shared)
            ),
        };
        let ps = if self.ps_own() {
            "only bash as PID 1 and ps itself".to_owned()
        } else if self.has(Ns::Pid) {
            format!(
                "the host's {HOST_PROCESSES} processes, because /proc is still the host's mount"
            )
        } else {
            format!("the host's {HOST_PROCESSES} processes")
        };
        format!(
            "{refused}{which}: inside, id -u prints {}, echo $$ prints {}, ps -e lists {ps}, and hostname prints {}; the host sees PID {HOST_PID} run by uid {HOST_UID}.",
            self.uid_inside(),
            self.pid_inside(),
            self.hostname()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |on: bool, want: &str| (want == "1") == on;
        let whose = |own: bool, want: &str| want == if own { "own" } else { "host" };
        all_wanted(goal, |key, want| match key {
            "user" => flag(self.has(Ns::User), want),
            "pid" => flag(self.has(Ns::Pid), want),
            "mnt" => flag(self.has(Ns::Mnt), want),
            "net" => flag(self.has(Ns::Net), want),
            "uts" => flag(self.has(Ns::Uts), want),
            "refused" => flag(self.refused.is_some(), want),
            "uid" => want.parse() == Ok(self.uid_inside()),
            "self" => want.parse() == Ok(self.pid_inside()),
            "ps" => whose(self.ps_own(), want),
            "hostname" => whose(self.has(Ns::Uts), want),
            _ => false,
        })
    }
}

// An overlay mount.

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const GIB: u64 = 1024 * MIB;

/// Every path the figure knows, in the order the container lists them.
const PATHS: [&str; 6] = [
    "/bin/sh",
    "/lib/libc.so.6",
    "/etc/passwd",
    "/app/serve.py",
    "/app/model.bin",
    "/tmp/run.log",
];
/// The two read-only layers: a path (its place in [`PATHS`]) and its size.
/// The app layer has its own `/etc/passwd`, above the base layer's.
const BASE: [(usize, u64); 3] = [(0, 128 * KIB), (1, 2 * MIB), (2, KIB)];
const APP: [(usize, u64); 3] = [(2, 2 * KIB), (3, 4 * KIB), (4, 4 * GIB)];
/// The file the container can create, and what an append adds.
const LOG: usize = 5;
const LOG_SIZE: u64 = MIB;
const APPEND: u64 = KIB;

/// What the writable layer holds under a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Top {
    File(u64),
    Whiteout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Upper,
    App,
    Base,
}

impl Layer {
    fn name(self) -> &'static str {
        match self {
            Self::Upper => "writable layer",
            Self::App => "app layer",
            Self::Base => "base layer",
        }
    }
}

/// What the last press did to the mount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Did {
    Nothing,
    Read(usize),
    /// A file of this size was copied up, then appended to.
    CopiedUp(usize, u64),
    InPlace(usize),
    /// A whiteout hides this path; the lower layers still hold this much.
    Hidden(usize, u64),
    Removed(usize),
    Created(usize),
}

/// The size of `path` in a read-only layer, when the layer has it.
fn held(layer: &[(usize, u64)], path: usize) -> Option<u64> {
    layer
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, size)| *size)
}

fn total(layer: &[(usize, u64)]) -> u64 {
    layer.iter().map(|(_, size)| size).sum()
}

/// One row of a layer's listing.
struct Row {
    path: usize,
    /// Its size, or "whiteout".
    what: String,
    tag: &'static str,
    /// This copy answers a read of the chosen file.
    lit: bool,
}

/// Two read-only layers under one writable layer, and the merged view a
/// container sees.
#[derive(Clone, Debug)]
pub struct Overlay {
    /// The writable layer, by place in [`PATHS`].
    upper: [Option<Top>; 6],
    chosen: Option<usize>,
    /// How many containers run from the image, each having done the same.
    containers: u32,
    did: Did,
}

impl Overlay {
    /// `containers` (1 to 10) and `chosen` (a place in the list of files,
    /// or −1 for none) set how it starts.
    pub fn new(spec: &FigureSpec) -> Self {
        let chosen = usize::try_from(spec.whole("chosen", 2))
            .ok()
            .filter(|c| *c < LOG);
        Self {
            upper: [None; 6],
            chosen,
            containers: whole(spec, "containers", 1, (1, 10)),
            did: Did::Nothing,
        }
    }

    /// The copy a read of `path` finds: the topmost one.
    fn found(&self, path: usize) -> Option<(Layer, u64)> {
        match self.upper.get(path).copied().flatten() {
            Some(Top::File(size)) => Some((Layer::Upper, size)),
            Some(Top::Whiteout) => None,
            None => held(&APP, path)
                .map(|size| (Layer::App, size))
                .or_else(|| held(&BASE, path).map(|size| (Layer::Base, size))),
        }
    }

    /// The bytes of `path` that the read-only layers hold, every copy.
    fn below(path: usize) -> u64 {
        held(&APP, path).unwrap_or(0) + held(&BASE, path).unwrap_or(0)
    }

    fn in_lower(path: usize) -> bool {
        held(&APP, path).is_some() || held(&BASE, path).is_some()
    }

    fn visible(&self) -> Vec<usize> {
        (0..PATHS.len())
            .filter(|p| self.found(*p).is_some())
            .collect()
    }

    fn upper_bytes(&self) -> u64 {
        self.upper
            .iter()
            .map(|top| match top {
                Some(Top::File(size)) => *size,
                _ => 0,
            })
            .sum()
    }

    fn whiteouts(&self) -> usize {
        self.upper
            .iter()
            .filter(|top| **top == Some(Top::Whiteout))
            .count()
    }

    /// The base layer's paths the container no longer sees.
    fn base_gone(&self) -> usize {
        BASE.iter()
            .filter(|(path, _)| self.found(*path).is_none())
            .count()
    }

    /// The disk taken by the image and `containers` writable layers like
    /// this one.
    pub fn disk(&self) -> u64 {
        total(&BASE) + total(&APP) + u64::from(self.containers) * self.upper_bytes()
    }

    /// Appends to the chosen file, copying it up first when it lives in a
    /// lower layer.
    fn write(&mut self) {
        let Some(path) = self.chosen else { return };
        match self.found(path) {
            Some((Layer::Upper, size)) => {
                self.upper[path] = Some(Top::File(size + APPEND));
                self.did = Did::InPlace(path);
            }
            Some((_, size)) => {
                self.upper[path] = Some(Top::File(size + APPEND));
                self.did = Did::CopiedUp(path, size);
            }
            None => {}
        }
    }

    /// Deletes the chosen file: a whiteout when a lower layer has it.
    fn delete(&mut self) {
        let Some(path) = self.chosen else { return };
        if self.found(path).is_none() {
            return;
        }
        if Self::in_lower(path) {
            self.upper[path] = Some(Top::Whiteout);
            self.did = Did::Hidden(path, Self::below(path));
        } else {
            self.upper[path] = None;
            self.did = Did::Removed(path);
        }
        self.chosen = None;
    }

    fn create(&mut self) {
        if self.found(LOG).is_none() {
            self.upper[LOG] = Some(Top::File(LOG_SIZE));
            self.chosen = Some(LOG);
            self.did = Did::Created(LOG);
        }
    }

    fn rows(&self, layer: Layer) -> Vec<Row> {
        let answers =
            |path: usize| self.chosen == Some(path) && self.found(path).map(|f| f.0) == Some(layer);
        match layer {
            Layer::Upper => (0..PATHS.len())
                .filter_map(|path| {
                    let row = match self.upper[path]? {
                        Top::File(size) => Row {
                            path,
                            what: bytes(size as f64),
                            tag: if Self::in_lower(path) { "copy" } else { "new" },
                            lit: answers(path),
                        },
                        Top::Whiteout => Row {
                            path,
                            what: "whiteout".to_owned(),
                            tag: "",
                            lit: false,
                        },
                    };
                    Some(row)
                })
                .collect(),
            Layer::App | Layer::Base => {
                let files: &[(usize, u64)] = if layer == Layer::App { &APP } else { &BASE };
                files
                    .iter()
                    .map(|(path, size)| {
                        let above = self.upper[*path].is_some()
                            || (layer == Layer::Base && held(&APP, *path).is_some());
                        Row {
                            path: *path,
                            what: bytes(*size as f64),
                            tag: if above {
                                "hidden"
                            } else if answers(*path) {
                                "read"
                            } else {
                                ""
                            },
                            lit: answers(*path),
                        }
                    })
                    .collect()
            }
        }
    }

    fn layer_bytes(&self, layer: Layer) -> u64 {
        match layer {
            Layer::Upper => self.upper_bytes(),
            Layer::App => total(&APP),
            Layer::Base => total(&BASE),
        }
    }

    /// What the last press did, in two short lines.
    fn told(&self) -> (String, String) {
        match self.did {
            Did::Nothing => (
                "Press a file on the right. A read looks down the stack from the top".to_owned(),
                "and takes the first copy it finds.".to_owned(),
            ),
            Did::Read(path) => {
                let Some((layer, _)) = self.found(path) else {
                    return (String::new(), String::new());
                };
                let beneath = match layer {
                    Layer::Upper if Self::in_lower(path) => {
                        "The copy in the image is hidden beneath it."
                    }
                    Layer::App if held(&BASE, path).is_some() => {
                        "The base layer's copy is hidden beneath it."
                    }
                    _ => "No other layer has that name.",
                };
                (
                    format!(
                        "A read of {} finds the copy in the {}.",
                        PATHS[path],
                        layer.name()
                    ),
                    beneath.to_owned(),
                )
            }
            Did::CopiedUp(_, size) => (
                format!(
                    "Copy-up: the whole file, {}, was copied to the writable layer.",
                    bytes(size as f64)
                ),
                "Then 1 KiB was appended to the copy. No lower layer changed.".to_owned(),
            ),
            Did::InPlace(path) => (
                format!("{} is already in the writable layer:", PATHS[path]),
                "1 KiB was appended in place, and nothing was copied.".to_owned(),
            ),
            Did::Hidden(path, below) => (
                format!("Whiteout: the writable layer now hides {}.", PATHS[path]),
                format!(
                    "The read-only layers still hold its {}. Nothing was freed.",
                    bytes(below as f64)
                ),
            ),
            Did::Removed(path) => (
                format!("{} was only in the writable layer:", PATHS[path]),
                "it is removed, and no whiteout is needed.".to_owned(),
            ),
            Did::Created(path) => (
                format!("{} was created in the writable layer.", PATHS[path]),
                "A new file never touches the image.".to_owned(),
            ),
        }
    }

    fn draw_layer(&self, svg: &mut Svg, top: f64, room: usize, layer: Layer) {
        let height = 22.0 + 14.0 * room as f64;
        svg.rect(
            (4.0, top, 222.0, height),
            5.0,
            if layer == Layer::Upper {
                "lf-c2"
            } else {
                "lf-box"
            },
        );
        let title = match layer {
            Layer::Upper => "writable layer (upper)",
            Layer::App => "app layer, read-only",
            Layer::Base => "base layer, read-only",
        };
        svg.text((10.0, top + 13.0), "lf-small lf-bold", title);
        svg.text(
            (220.0, top + 13.0),
            "lf-end lf-small lf-muted",
            &bytes(self.layer_bytes(layer) as f64),
        );
        let rows = self.rows(layer);
        if rows.is_empty() {
            svg.text((10.0, top + 31.0), "lf-small lf-muted", "empty");
        }
        for (i, row) in rows.iter().enumerate() {
            let y = top + 18.0 + 14.0 * i as f64;
            if row.lit {
                svg.rect((6.0, y, 218.0, 14.0), 3.0, "lf-soft lf-chosen");
            }
            let faint = row.tag == "hidden";
            svg.text(
                (10.0, y + 11.0),
                if faint {
                    "lf-small lf-mono lf-muted"
                } else {
                    "lf-small lf-mono"
                },
                PATHS[row.path],
            );
            svg.text(
                (176.0, y + 11.0),
                if faint {
                    "lf-end lf-small lf-muted"
                } else {
                    "lf-end lf-small"
                },
                &row.what,
            );
            if !row.tag.is_empty() {
                svg.text((220.0, y + 11.0), "lf-end lf-tiny lf-muted", row.tag);
            }
        }
    }
}

impl Figure for Overlay {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (115.0, 12.0),
            "lf-mid lf-small lf-muted",
            "three directories on the host",
        );
        svg.text(
            (316.0, 12.0),
            "lf-mid lf-small lf-muted",
            "the container sees, as /",
        );
        self.draw_layer(&mut svg, 18.0, 6, Layer::Upper);
        self.draw_layer(&mut svg, 130.0, 3, Layer::App);
        self.draw_layer(&mut svg, 200.0, 3, Layer::Base);
        for (k, path) in self.visible().into_iter().enumerate() {
            let Some((layer, size)) = self.found(path) else {
                continue;
            };
            let y = 18.0 + 37.0 * k as f64;
            let chosen = self.chosen == Some(path);
            let label = format!(
                "{}, {}, from the {}. Press to read it.",
                PATHS[path],
                bytes(size as f64),
                layer.name()
            );
            svg.hit(&format!("file:{path}"), &label, |s| {
                s.rect(
                    (236.0, y, 160.0, 33.0),
                    5.0,
                    if chosen { "lf-bit lf-on" } else { "lf-bit" },
                );
                s.text(
                    (244.0, y + 14.0),
                    if chosen {
                        "lf-small lf-mono lf-on-ink"
                    } else {
                        "lf-small lf-mono"
                    },
                    PATHS[path],
                );
                s.text(
                    (244.0, y + 27.0),
                    if chosen {
                        "lf-tiny lf-on-ink"
                    } else {
                        "lf-tiny lf-muted"
                    },
                    &format!("{} · {}", bytes(size as f64), layer.name()),
                );
            });
        }
        let (first, second) = self.told();
        svg.text((200.0, 282.0), "lf-mid lf-small", &first);
        svg.text((200.0, 297.0), "lf-mid lf-small", &second);
        svg.text(
            (200.0, 320.0),
            "lf-mid lf-bold",
            &format!(
                "{} from this image: {} on disk",
                counted(self.containers as usize, "container", "containers"),
                bytes(self.disk() as f64)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let live = self.chosen.is_some_and(|path| self.found(path).is_some());
        vec![
            button("write", "Append 1 KiB to it", live),
            button("delete", "Delete it", live),
            button("create", "Create /tmp/run.log", self.found(LOG).is_none()),
            slider(
                "containers",
                "Containers from this image",
                (1.0, 10.0, 1.0),
                f64::from(self.containers),
                counted(self.containers as usize, "container", "containers"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(path) = action.hit("file:").and_then(|p| p.parse::<usize>().ok())
            && self.found(path).is_some()
        {
            self.chosen = Some(path);
            self.did = Did::Read(path);
        }
        match action.pressed() {
            Some("write") => self.write(),
            Some("delete") => self.delete(),
            Some("create") => self.create(),
            _ => {}
        }
        if let Some(containers) = action.set("containers") {
            self.containers = stop(containers, 1, 10);
        }
    }

    fn readout(&self) -> String {
        let seen = self.visible().len();
        let read = self
            .chosen
            .and_then(|path| self.found(path).map(|(layer, _)| (path, layer)))
            .map_or_else(String::new, |(path, layer)| {
                format!(
                    " A read of {} finds the copy in the {}.",
                    PATHS[path],
                    layer.name()
                )
            });
        let whiteouts = match self.whiteouts() {
            0 => String::new(),
            n => format!(" and {}", counted(n, "whiteout", "whiteouts")),
        };
        format!(
            "The container sees {}.{read} The base layer holds {}, the app layer {} and the writable layer {}{whiteouts}, so the image and {} take {} on disk.",
            counted(seen, "file", "files"),
            bytes(total(&BASE) as f64),
            bytes(total(&APP) as f64),
            bytes(self.upper_bytes() as f64),
            counted(self.containers as usize, "container", "containers"),
            bytes(self.disk() as f64)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "base_gone_min" => want.parse().is_ok_and(|n: usize| self.base_gone() >= n),
            "whiteouts_min" => want.parse().is_ok_and(|n: usize| self.whiteouts() >= n),
            "upper_min" => want.parse().is_ok_and(|n: u64| self.upper_bytes() >= n),
            "seen" => want.parse() == Ok(self.visible().len()),
            "containers" => want.parse() == Ok(self.containers),
            _ => false,
        })
    }
}

// A CPU quota and a pool of threads.

/// The period of a quota, as every runtime sets it.
const PERIOD_MS: f64 = 100.0;
const PERIOD_US: u32 = 100_000;

/// How a group spends one period of its quota.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spent {
    /// The threads that run at the same moment.
    pub parallel: f64,
    /// CPU time used in the period, in ms.
    pub used_ms: f64,
    /// Wall time before the quota is gone, and the rest of the period.
    pub run_ms: f64,
    pub throttled_ms: f64,
}

/// One period of a group with a quota of `quota` cores' worth, whose
/// `threads` are all busy on a machine that lets it use `cores`.
pub fn spend(quota: f64, threads: u32, cores: u32) -> Spent {
    let parallel = f64::from(threads.min(cores));
    if parallel > quota {
        let run_ms = PERIOD_MS * quota / parallel;
        Spent {
            parallel,
            used_ms: quota * PERIOD_MS,
            run_ms,
            throttled_ms: PERIOD_MS - run_ms,
        }
    } else {
        Spent {
            parallel,
            used_ms: parallel * PERIOD_MS,
            run_ms: PERIOD_MS,
            throttled_ms: 0.0,
        }
    }
}

/// The line in `cpu.max` for a quota of `quota` cores' worth.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn cpu_max(quota: f64) -> String {
    let micros = (quota * f64::from(PERIOD_US)).round().max(0.0) as u64;
    format!("{micros} {PERIOD_US}")
}

/// "1 core", "1.5 cores".
fn cores_text(cores: f64) -> String {
    if (cores - 1.0).abs() < 1e-9 {
        "1 core".to_owned()
    } else {
        format!("{} cores", tidy(cores, 1))
    }
}

/// A quota, a number of busy threads and the cores they may run on: when
/// the group runs and when it is throttled.
#[derive(Clone, Debug)]
pub struct Throttle {
    /// The quota, in half cores.
    halves: u32,
    threads: u32,
    cores: u32,
}

impl Throttle {
    /// `quota` (cores' worth, 0.5 to 8), `threads` and `cores` (1 to 64)
    /// set how it starts.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            halves: stop(spec.number("quota", 2.0) * 2.0, 1, 16),
            threads: whole(spec, "threads", 64, (1, 64)),
            cores: whole(spec, "cores", 64, (1, 64)),
        }
    }

    fn quota(&self) -> f64 {
        f64::from(self.halves) / 2.0
    }

    fn spent(&self) -> Spent {
        spend(self.quota(), self.threads, self.cores)
    }

    /// "64 threads on 64 cores, 64 running at once".
    fn who(&self) -> String {
        format!(
            "{} on {}, {} running at once",
            counted(self.threads as usize, "thread", "threads"),
            counted(self.cores as usize, "core", "cores"),
            tidy(self.spent().parallel, 0)
        )
    }
}

impl Figure for Throttle {
    fn size(&self) -> (u32, u32) {
        (400, 286)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let quota = self.quota();
        let spent = self.spent();
        let (left, right, top, bottom) = (40.0, 392.0, 40.0, 170.0);
        let period = (right - left) / 2.0;
        let per_ms = period / PERIOD_MS;
        let most = spent.parallel.max(quota).max(4.0).ceil();
        let y_of = |cores: f64| bottom - cores / most * (bottom - top);
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-mono",
            &format!("cpu.max = {}", cpu_max(quota)),
        );
        svg.text((left, 33.0), "lf-small lf-muted", "cores busy");
        svg.text(
            (left - 5.0, top + 4.0),
            "lf-end lf-small lf-muted",
            &tidy(most, 0),
        );
        svg.text((left - 5.0, bottom), "lf-end lf-small lf-muted", "0");
        for k in 0..2 {
            let x0 = left + f64::from(k) * period;
            // A sliver stays wide enough to see.
            let run = (spent.run_ms * per_ms).max(2.5);
            let height = bottom - y_of(spent.parallel);
            svg.rect((x0, bottom - height, run, height), 0.0, "lf-fill-good");
            svg.rect((x0, 176.0, run, 18.0), 0.0, "lf-fill-good");
            if run >= 70.0 {
                svg.text(
                    (x0 + run / 2.0, 189.0),
                    "lf-mid lf-small",
                    &format!("runs {} ms", tidy(spent.run_ms, 1)),
                );
            }
            if spent.throttled_ms > 0.0 {
                let rest = period - run;
                svg.rect((x0 + run, 176.0, rest, 18.0), 0.0, "lf-fill-bad");
                if rest >= 104.0 {
                    svg.text(
                        (x0 + run + rest / 2.0, 189.0),
                        "lf-mid lf-small",
                        &format!("throttled {} ms", tidy(spent.throttled_ms, 1)),
                    );
                }
            }
        }
        svg.line((left, top), (left, bottom), "lf-line");
        svg.line((left, bottom), (right, bottom), "lf-line");
        for k in 1..3 {
            let x = left + f64::from(k) * period;
            svg.line((x, top), (x, 198.0), "lf-rule");
        }
        let y = y_of(quota);
        svg.line((left, y), (right, y), "lf-accent-line lf-dash");
        svg.text(
            (right, y - 4.0),
            "lf-end lf-small lf-accent",
            &format!("the quota spread evenly: {}", cores_text(quota)),
        );
        svg.text((left, 210.0), "lf-small lf-muted", "0");
        svg.text((left + period, 210.0), "lf-mid lf-small lf-muted", "100 ms");
        svg.text((right, 210.0), "lf-end lf-small lf-muted", "200 ms");
        let (verdict, class) = if spent.throttled_ms > 0.0 {
            (
                format!(
                    "throttled {} ms in every 100 ms",
                    tidy(spent.throttled_ms, 1)
                ),
                "lf-mid lf-big lf-bad",
            )
        } else {
            ("never throttled".to_owned(), "lf-mid lf-big lf-good")
        };
        svg.text((200.0, 236.0), class, &verdict);
        let budget = tidy(quota * PERIOD_MS, 0);
        let detail = if spent.throttled_ms > 0.0 {
            format!(
                "{}: {budget} ms lasts {} ms",
                self.who(),
                tidy(spent.run_ms, 1)
            )
        } else {
            format!(
                "{}: {} of the {budget} ms used",
                self.who(),
                tidy(spent.used_ms, 0)
            )
        };
        svg.text((200.0, 257.0), "lf-mid lf-small", &detail);
        svg.text(
            (200.0, 276.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "CPU time used: {} ms per period, the work of {}",
                tidy(spent.used_ms, 0),
                cores_text(spent.used_ms / PERIOD_MS)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "quota",
                "Quota (cpu.max)",
                (0.5, 8.0, 0.5),
                self.quota(),
                cores_text(self.quota()),
            ),
            slider(
                "threads",
                "Busy threads",
                (1.0, 64.0, 1.0),
                f64::from(self.threads),
                self.threads.to_string(),
            ),
            slider(
                "cores",
                "Cores it may run on",
                (1.0, 64.0, 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(quota) = action.set("quota") {
            self.halves = stop(quota * 2.0, 1, 16);
        }
        if let Some(threads) = action.set("threads") {
            self.threads = stop(threads, 1, 64);
        }
        if let Some(cores) = action.set("cores") {
            self.cores = stop(cores, 1, 64);
        }
    }

    fn readout(&self) -> String {
        let quota = self.quota();
        let spent = self.spent();
        let budget = tidy(quota * PERIOD_MS, 0);
        let what = if spent.throttled_ms > 0.0 {
            format!(
                "spend it in {} ms and are throttled for the other {} ms of every period",
                tidy(spent.run_ms, 1),
                tidy(spent.throttled_ms, 1)
            )
        } else {
            format!(
                "use {} ms of it and are never throttled",
                tidy(spent.used_ms, 0)
            )
        };
        format!(
            "A quota of {} is cpu.max {}: {budget} ms of CPU time in every 100 ms. {} {what}; the work done is that of {}.",
            cores_text(quota),
            cpu_max(quota),
            self.who(),
            cores_text(spent.used_ms / PERIOD_MS)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let spent = self.spent();
        let near =
            |want: &str, value: f64| want.parse::<f64>().is_ok_and(|w| (w - value).abs() < 0.05);
        all_wanted(goal, |key, want| match key {
            "throttled" => near(want, spent.throttled_ms),
            "throttled_min" => want.parse::<f64>().is_ok_and(|w| spent.throttled_ms >= w),
            "used" => near(want, spent.used_ms),
            "quota" => near(want, self.quota()),
            "threads" => want.parse() == Ok(self.threads),
            "cores" => want.parse() == Ok(self.cores),
            _ => false,
        })
    }
}

// A memory limit.

/// The node the container runs on, and what its other processes use, in
/// GiB.
const NODE_GIB: u32 = 64;
const OTHERS_GIB: u32 = 24;

/// What the last press did to the group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Nothing,
    Started,
    /// Anonymous memory grew by `added`; `reclaimed` of cache made room.
    Grew {
        added: u32,
        reclaimed: u32,
        model: bool,
    },
    /// A file was read; `dropped` of cache did not fit.
    Read {
        dropped: u32,
    },
    /// The process needed `wanted` of anonymous memory.
    Killed {
        wanted: u32,
    },
    Limit {
        reclaimed: u32,
    },
}

/// Whether a group survives: only what cannot be dropped counts against
/// `memory.max`.
pub fn fits(max: u32, cannot_drop: u32) -> bool {
    cannot_drop <= max
}

/// A cgroup with a `memory.max`, holding one process's anonymous memory
/// and the page cache of the files it read. Sizes are in GiB.
#[derive(Clone, Debug)]
pub struct Memory {
    max: u32,
    /// The sizes of the model and of the dataset file.
    model: u32,
    file: u32,
    anon: u32,
    cache: u32,
    alive: bool,
    loaded: bool,
    kills: u32,
    /// A file larger than the limit was read, and the process lived.
    bigread: bool,
    last: Event,
}

impl Memory {
    /// `max` (the limit, 4 to 16), `model` and `file` (sizes) set how it
    /// starts; `loaded` starts with the model in memory.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            max: whole(spec, "max", 8, (4, 16)),
            model: whole(spec, "model", 4, (1, 8)),
            file: whole(spec, "file", 12, (1, 32)),
            anon: 0,
            cache: 0,
            alive: true,
            loaded: false,
            kills: 0,
            bigread: false,
            last: Event::Nothing,
        };
        if spec.flag("loaded") {
            me.load();
            me.last = Event::Nothing;
        }
        me
    }

    fn current(&self) -> u32 {
        self.anon + self.cache
    }

    fn node_free(&self) -> u32 {
        NODE_GIB - OTHERS_GIB - self.current()
    }

    /// The kernel finds nothing more to drop: it kills the process, and
    /// its anonymous memory is freed.
    fn kill(&mut self, wanted: u32) {
        self.cache = 0;
        self.anon = 0;
        self.alive = false;
        self.loaded = false;
        self.kills += 1;
        self.last = Event::Killed { wanted };
    }

    /// The process fills `added` more of anonymous memory. Cache is
    /// dropped to make room; when that is not enough, it is killed.
    fn grow(&mut self, added: u32, model: bool) -> bool {
        let wanted = self.anon + added;
        if !fits(self.max, wanted) {
            self.kill(wanted);
            return false;
        }
        let reclaimed = self.cache.saturating_sub(self.max - wanted);
        self.cache -= reclaimed;
        self.anon = wanted;
        self.last = Event::Grew {
            added,
            reclaimed,
            model,
        };
        true
    }

    /// Starts the process again when it is dead, or reads the model in.
    fn load(&mut self) {
        if !self.alive {
            self.alive = true;
            self.last = Event::Started;
        } else if !self.loaded && self.grow(self.model, true) {
            self.loaded = true;
        }
    }

    /// Reads the dataset file: its pages go to the cache, which keeps
    /// only what fits beside the anonymous memory.
    fn read(&mut self) {
        if !self.alive {
            return;
        }
        let all = self.cache + self.file;
        let kept = all.min(self.max - self.anon);
        self.cache = kept;
        self.bigread |= self.file > self.max;
        self.last = Event::Read {
            dropped: all - kept,
        };
    }

    /// A new `memory.max`: the kernel reclaims down to it, and kills when
    /// it cannot.
    fn limit(&mut self, max: u32) {
        self.max = max;
        if !fits(self.max, self.anon) {
            self.kill(self.anon);
            return;
        }
        let reclaimed = self.cache.saturating_sub(self.max - self.anon);
        self.cache -= reclaimed;
        self.last = Event::Limit { reclaimed };
    }

    /// What the last press did, in two short lines.
    fn told(&self) -> (String, String) {
        let made_room = |reclaimed: u32, otherwise: &str| {
            if reclaimed > 0 {
                format!("{reclaimed} GiB of page cache was dropped to make room.")
            } else {
                otherwise.to_owned()
            }
        };
        match self.last {
            Event::Nothing => (
                "The limit counts anonymous memory and page cache together.".to_owned(),
                "The node's other processes are not this group's business.".to_owned(),
            ),
            Event::Started => (
                "A new process starts in the same group.".to_owned(),
                "The group's oom_kill counter keeps its count.".to_owned(),
            ),
            Event::Grew {
                added,
                reclaimed,
                model: true,
            } => (
                format!("The model is read into anonymous memory: {added} GiB."),
                made_room(reclaimed, "It can be swapped, but never dropped."),
            ),
            Event::Grew {
                added, reclaimed, ..
            } => (
                format!("{added} GiB more of anonymous memory is allocated and filled."),
                made_room(reclaimed, "There was free room under the limit."),
            ),
            Event::Read { dropped } => (
                format!(
                    "Read a {} GiB file: the cache keeps what fits under the limit.",
                    self.file
                ),
                if dropped > 0 {
                    format!("{dropped} GiB of older cache pages were dropped. Nothing was killed.")
                } else {
                    "All of it fits. Nothing was dropped.".to_owned()
                },
            ),
            Event::Killed { wanted } => (
                format!(
                    "It needed {wanted} GiB of anonymous memory under a limit of {} GiB.",
                    self.max
                ),
                "Dropping all the cache was not enough: the kernel killed it.".to_owned(),
            ),
            Event::Limit { reclaimed } => (
                format!("memory.max is now {} GiB.", self.max),
                made_room(reclaimed, "Everything still fits under it."),
            ),
        }
    }
}

impl Figure for Memory {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The group, on a scale of 16 GiB across.
        let gib = 380.0 / 16.0;
        let limit = 10.0 + f64::from(self.max) * gib;
        svg.text((10.0, 14.0), "lf-small lf-bold", "the container's cgroup");
        svg.rect((10.0, 38.0, limit - 10.0, 34.0), 3.0, "lf-box");
        let anon = f64::from(self.anon) * gib;
        let cache = f64::from(self.cache) * gib;
        if self.anon > 0 {
            svg.rect((10.0, 38.0, anon, 34.0), 3.0, "lf-c1");
            if anon >= 62.0 {
                svg.text((10.0 + anon / 2.0, 59.0), "lf-mid lf-small", "anonymous");
            }
        }
        if self.cache > 0 {
            svg.rect((10.0 + anon, 38.0, cache, 34.0), 3.0, "lf-c3");
            if cache >= 62.0 {
                svg.text(
                    (10.0 + anon + cache / 2.0, 59.0),
                    "lf-mid lf-small",
                    "page cache",
                );
            }
        }
        svg.line((limit, 22.0), (limit, 78.0), "lf-bad-line");
        let name = format!("memory.max {} GiB", self.max);
        if limit >= 200.0 {
            svg.text((limit - 4.0, 32.0), "lf-end lf-small lf-mono lf-bad", &name);
        } else {
            svg.text((limit + 4.0, 32.0), "lf-small lf-mono lf-bad", &name);
        }
        svg.rect((10.0, 82.0, 10.0, 10.0), 2.0, "lf-c1");
        svg.text(
            (25.0, 91.0),
            "lf-small",
            &format!("anonymous {} GiB", self.anon),
        );
        svg.rect((150.0, 82.0, 10.0, 10.0), 2.0, "lf-c3");
        svg.text(
            (165.0, 91.0),
            "lf-small",
            &format!("page cache {} GiB", self.cache),
        );
        svg.text(
            (10.0, 112.0),
            "lf-small lf-mono",
            &format!(
                "memory.current {} GiB    memory.events: oom_kill {}",
                self.current(),
                self.kills
            ),
        );
        if self.alive {
            svg.text((200.0, 134.0), "lf-mid lf-bold", "the process is running");
        } else {
            svg.text(
                (200.0, 134.0),
                "lf-mid lf-bold lf-bad",
                "killed by the kernel: SIGKILL, exit status 137",
            );
        }
        // The node, on a scale of its own.
        let node = 380.0 / f64::from(NODE_GIB);
        svg.text(
            (10.0, 160.0),
            "lf-small lf-bold",
            &format!("the node: {NODE_GIB} GiB"),
        );
        svg.text(
            (390.0, 160.0),
            "lf-end lf-small",
            &format!("{} GiB free", self.node_free()),
        );
        svg.rect((10.0, 168.0, 380.0, 26.0), 3.0, "lf-box");
        let others = f64::from(OTHERS_GIB) * node;
        svg.rect((10.0, 168.0, others, 26.0), 3.0, "lf-soft");
        svg.text(
            (10.0 + others / 2.0, 185.0),
            "lf-mid lf-small",
            &format!("other processes {OTHERS_GIB} GiB"),
        );
        let mine = 10.0 + others;
        if self.anon > 0 {
            svg.rect(
                (mine, 168.0, f64::from(self.anon) * node, 26.0),
                0.0,
                "lf-c1",
            );
        }
        if self.cache > 0 {
            svg.rect(
                (
                    mine + f64::from(self.anon) * node,
                    168.0,
                    f64::from(self.cache) * node,
                    26.0,
                ),
                0.0,
                "lf-c3",
            );
        }
        let used = mine + f64::from(self.current()) * node;
        svg.text(
            ((used + 390.0) / 2.0, 185.0),
            "lf-mid lf-small lf-muted",
            "free",
        );
        let (first, second) = self.told();
        svg.text((200.0, 222.0), "lf-mid lf-small", &first);
        svg.text((200.0, 238.0), "lf-mid lf-small", &second);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (load, can_load) = if !self.alive {
            ("Start it again".to_owned(), true)
        } else if self.loaded {
            ("The model is loaded".to_owned(), false)
        } else {
            (format!("Load the {} GiB model", self.model), true)
        };
        vec![
            slider(
                "max",
                "memory.max",
                (4.0, 16.0, 1.0),
                f64::from(self.max),
                format!("{} GiB", self.max),
            ),
            button("load", &load, can_load),
            button(
                "read",
                &format!("Read a {} GiB file", self.file),
                self.alive,
            ),
            button("alloc", "Allocate 1 GiB more", self.alive),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(max) = action.set("max") {
            let max = stop(max, 4, 16);
            if max != self.max {
                self.limit(max);
            }
        }
        match action.pressed() {
            Some("load") => self.load(),
            Some("read") => self.read(),
            Some("alloc") if self.alive => {
                self.grow(1, false);
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let process = if self.alive {
            "The process is running".to_owned()
        } else {
            "The process was killed with exit status 137".to_owned()
        };
        format!(
            "memory.max is {} GiB and memory.current {} GiB: {} GiB of anonymous memory and {} GiB of page cache. {process}, oom_kill is {}, and the node has {} of its {NODE_GIB} GiB free.",
            self.max,
            self.current(),
            self.anon,
            self.cache,
            self.kills,
            self.node_free()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |on: bool, want: &str| (want == "1") == on;
        all_wanted(goal, |key, want| match key {
            "bigread" => flag(self.bigread, want),
            "alive" => flag(self.alive, want),
            "loaded" => flag(self.loaded, want),
            "kills" => want.parse() == Ok(self.kills),
            "kills_min" => want.parse().is_ok_and(|n: u32| self.kills >= n),
            "anon" => want.parse() == Ok(self.anon),
            "cache" => want.parse() == Ok(self.cache),
            "max" => want.parse() == Ok(self.max),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    /// The answer a question of the lesson wants.
    fn answer(lesson: &Lesson, key: &str) -> Answer {
        let id = format!("linux.containers.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .map(|q| q.answer.clone())
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match answer(lesson, key) {
            Answer::Number { value, .. } => value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.containers.{key}");
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"));
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Where each text of a drawing lies, by a rough measure of each
    /// font: what it says, its left and right ends, its baseline and its
    /// size.
    fn texts(drawing: &str) -> Vec<(String, f64, f64, f64, f64)> {
        let mut found = Vec::new();
        for piece in drawing.split("<text x=\"").skip(1) {
            let (x, rest) = piece.split_once('"').expect("an x");
            let (_, rest) = rest.split_once("y=\"").expect("a y");
            let (y, rest) = rest.split_once('"').expect("the y ends");
            let (_, rest) = rest.split_once("class=\"").expect("a class");
            let (class, rest) = rest.split_once("\">").expect("the class ends");
            let (text, _) = rest.split_once("</text>").expect("the text ends");
            let text = text
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"");
            let size = if class.contains("lf-big") {
                17.0
            } else if class.contains("lf-small") {
                11.0
            } else if class.contains("lf-tiny") {
                9.5
            } else {
                13.0
            };
            let wide = if class.contains("lf-mono") {
                0.6
            } else if class.contains("lf-big") || class.contains("lf-bold") {
                0.56
            } else {
                0.52
            };
            let width = text.chars().count() as f64 * size * wide;
            let x: f64 = x.parse().expect("a number");
            let y: f64 = y.parse().expect("a number");
            let (from, to) = if class.contains("lf-mid") {
                (x - width / 2.0, x + width / 2.0)
            } else if class.contains("lf-end") {
                (x - width, x)
            } else {
                (x, x + width)
            };
            found.push((text, from, to, y, size));
        }
        found
    }

    /// The texts of a drawing that run off its sides or into each other:
    /// a guard against a label growing too long.
    fn crowded(drawing: &str) -> Vec<String> {
        let texts = texts(drawing);
        let mut bad = Vec::new();
        for (i, (text, from, to, y, size)) in texts.iter().enumerate() {
            if *from < -1.0 || *to > 401.0 {
                bad.push(format!("{text} runs off ({from:.0} to {to:.0})"));
            }
            for (other, from2, to2, y2, size2) in &texts[i + 1..] {
                let across = to.min(*to2) - from.max(*from2);
                let apart = (y - y2).abs();
                if across > 1.0 && apart < 0.8 * size.min(*size2) {
                    bad.push(format!("{text} is on top of {other}"));
                }
            }
        }
        bad
    }

    fn fits_its_frame(figure: &dyn Figure) {
        let drawing = figure.draw();
        let bad = crowded(&drawing);
        assert!(bad.is_empty(), "{bad:?}");
        assert!(!drawing.contains("NaN") && !drawing.contains("inf"));
        assert!(figure.readout().ends_with('.'), "{}", figure.readout());
        assert!(!figure.readout().contains("  "), "{}", figure.readout());
    }

    #[test]
    fn an_ordinary_user_starts_with_the_user_namespace() {
        let mut ns = Namespaces::new(&fig("ctr-ns"));
        assert_eq!(ns.names(true), Vec::<&str>::new());
        assert_eq!((ns.uid_inside(), ns.pid_inside()), (1000, 48_210));
        assert!(
            ns.readout()
                .starts_with("The process shares every namespace")
        );
        // Without a user namespace the kernel refuses the others.
        for key in ["pid", "mnt", "net", "uts"] {
            ns.act(&hit(&format!("ns:{key}")));
            assert!(ns.reached(&format!("{key}=0&refused=1")), "{key}");
            assert!(ns.draw().contains("Operation not permitted"));
            assert!(ns.readout().starts_with("Refused"));
            fits_its_frame(&ns);
        }
        ns.act(&hit("ns:user"));
        assert!(ns.reached("user=1&uid=0&refused=0&self=48210"));
        assert!(ns.draw().contains("0, and 1000 on the host"));
        // The host's view is the same whatever is pressed.
        assert!(ns.draw().contains("PID 48210, uid 1000"));
        ns.act(&hit("ns:pid"));
        assert!(ns.reached("pid=1&self=1&ps=host"), "{}", ns.readout());
        assert!(ns.draw().contains("/proc is still the host's"));
        assert!(
            ns.readout()
                .contains("because /proc is still the host's mount")
        );
        ns.act(&hit("ns:mnt"));
        assert!(ns.reached("ps=own&hostname=host"));
        assert!(ns.draw().contains("bash as PID 1, and ps"));
        ns.act(&hit("ns:net"));
        assert!(ns.draw().contains("lo only, and it is DOWN"));
        ns.act(&hit("ns:uts"));
        assert!(ns.reached("ps=own&hostname=own&net=1"));
        assert!(
            ns.readout()
                .contains("own user, pid, mnt, net and uts namespaces")
        );
        fits_its_frame(&ns);
        // One can be given back by itself; the user namespace takes all.
        ns.act(&hit("ns:net"));
        assert!(ns.reached("net=0&pid=1"));
        assert!(
            ns.readout()
                .contains("its own user, pid, mnt and uts namespaces and the host's net")
        );
        ns.act(&hit("ns:user"));
        assert!(ns.reached("user=0&pid=0&mnt=0&uts=0&uid=1000&ps=host"));
        assert!(ns.draw().contains("they went with it"));
        fits_its_frame(&ns);
        ns.act(&hit("ns:nothing"));
        assert!(ns.reached("user=0"));
    }

    #[test]
    fn the_namespace_figure_starts_as_its_spec_says() {
        let ns = Namespaces::new(&fig("ctr-ns").set("user", 1).set("pid", 1));
        assert!(ns.reached("user=1&pid=1&mnt=0&self=1&ps=host"));
        // Not without the user namespace.
        let ns = Namespaces::new(&fig("ctr-ns").set("pid", 1));
        assert!(ns.reached("user=0&pid=0"));
        let drawing = ns.draw();
        for key in ["user", "pid", "mnt", "net", "uts"] {
            assert!(drawing.contains(&format!(r#"data-hit="ns:{key}""#)));
        }
        for command in [
            "$ id -u",
            "$ echo $$",
            "$ ps -e",
            "$ ls /",
            "$ ip addr",
            "$ hostname",
        ] {
            assert!(drawing.contains(command), "{command}");
        }
        assert!(ns.controls().is_empty());
        fits_its_frame(&ns);
        assert_eq!(listed(&["a"]), "a");
        assert_eq!(listed(&["a", "b"]), "a and b");
        assert_eq!(listed(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn a_read_takes_the_topmost_copy() {
        let overlay = Overlay::new(&fig("ctr-overlay"));
        // /etc/passwd is in both read-only layers: the app layer's wins.
        assert_eq!(overlay.found(2), Some((Layer::App, 2 * KIB)));
        assert_eq!(overlay.found(0), Some((Layer::Base, 128 * KIB)));
        assert_eq!(overlay.found(4), Some((Layer::App, 4 * GIB)));
        assert_eq!(overlay.found(LOG), None);
        assert_eq!(overlay.visible().len(), 5);
        assert_eq!(overlay.upper_bytes(), 0);
        assert_eq!(overlay.disk(), total(&BASE) + total(&APP));
        let drawing = overlay.draw();
        assert!(drawing.contains("writable layer (upper)") && drawing.contains("empty"));
        assert!(drawing.contains("hidden") && drawing.contains("read"));
        assert!(
            overlay
                .readout()
                .contains("finds the copy in the app layer")
        );
        fits_its_frame(&overlay);
    }

    #[test]
    fn a_write_copies_the_whole_file_up_once() {
        let mut overlay = Overlay::new(&fig("ctr-overlay").set("containers", 3));
        overlay.act(&hit("file:4"));
        assert!(overlay.draw().contains("No other layer has that name."));
        overlay.act(&press("write"));
        assert_eq!(overlay.found(4), Some((Layer::Upper, 4 * GIB + KIB)));
        assert_eq!(overlay.upper_bytes(), 4 * GIB + KIB);
        assert!(overlay.draw().contains("Copy-up: the whole file, 4 GiB"));
        assert!(overlay.reached(&format!("upper_min={}", 4 * GIB)));
        // Three containers that each did it hold three copies.
        assert_eq!(
            overlay.disk(),
            total(&BASE) + total(&APP) + 3 * (4 * GIB + KIB)
        );
        fits_its_frame(&overlay);
        // The second write is in place.
        overlay.act(&press("write"));
        assert_eq!(overlay.upper_bytes(), 4 * GIB + 2 * KIB);
        assert!(overlay.draw().contains("appended in place"));
        // The lower layers never change.
        assert_eq!(total(&APP), 4 * GIB + 6 * KIB);
        fits_its_frame(&overlay);
        overlay.act(&set("containers", 10.0));
        assert!(overlay.reached("containers=10"));
        assert!(overlay.draw().contains("10 containers from this image"));
        fits_its_frame(&overlay);
    }

    #[test]
    fn a_delete_leaves_a_whiteout_and_frees_nothing() {
        let mut overlay = Overlay::new(&fig("ctr-overlay"));
        // A file the app layer alone has: hidden, but not a base file.
        overlay.act(&hit("file:3"));
        overlay.act(&press("delete"));
        assert_eq!(overlay.found(3), None);
        assert_eq!((overlay.whiteouts(), overlay.base_gone()), (1, 0));
        assert!(!overlay.reached("base_gone_min=1"));
        assert_eq!(overlay.upper_bytes(), 0);
        // Nothing is chosen now, so the two buttons are off.
        let live: Vec<bool> = overlay
            .controls()
            .iter()
            .filter_map(|c| match c {
                Control::Button { enabled, .. } => Some(*enabled),
                _ => None,
            })
            .collect();
        assert_eq!(live, [false, false, true]);
        overlay.act(&press("delete"));
        overlay.act(&press("write"));
        assert_eq!(overlay.whiteouts(), 1);
        // /etc/passwd: one whiteout hides both copies.
        overlay.act(&hit("file:2"));
        overlay.act(&press("delete"));
        assert_eq!((overlay.whiteouts(), overlay.base_gone()), (2, 1));
        assert!(overlay.draw().contains("still hold its 3 KiB"));
        assert!(overlay.draw().contains("whiteout"));
        assert!(overlay.reached("base_gone_min=1&whiteouts_min=2&seen=3"));
        assert_eq!(overlay.disk(), total(&BASE) + total(&APP));
        assert!(overlay.readout().contains("and 2 whiteouts"));
        // A hidden file cannot be pressed.
        overlay.act(&hit("file:2"));
        assert_eq!(overlay.chosen, None);
        fits_its_frame(&overlay);
        // A file made in the writable layer goes without a whiteout.
        overlay.act(&press("create"));
        assert_eq!(overlay.found(LOG), Some((Layer::Upper, MIB)));
        assert!(overlay.draw().contains("new"));
        overlay.act(&press("create"));
        assert_eq!(overlay.upper_bytes(), MIB);
        overlay.act(&press("write"));
        assert_eq!(overlay.upper_bytes(), MIB + KIB);
        overlay.act(&press("delete"));
        assert_eq!((overlay.whiteouts(), overlay.upper_bytes()), (2, 0));
        assert!(overlay.draw().contains("no whiteout is needed"));
        fits_its_frame(&overlay);
        // A copy that is deleted becomes a whiteout too.
        overlay.act(&hit("file:0"));
        overlay.act(&press("write"));
        overlay.act(&press("delete"));
        assert_eq!((overlay.found(0), overlay.upper_bytes()), (None, 0));
        assert_eq!(overlay.base_gone(), 2);
        fits_its_frame(&overlay);
    }

    #[test]
    fn a_quota_is_time_and_threads_spend_it() {
        // The text's server: 64 threads spend 200 ms in 3.125 ms.
        let spent = spend(2.0, 64, 64);
        assert_eq!(
            (
                spent.parallel,
                spent.used_ms,
                spent.run_ms,
                spent.throttled_ms
            ),
            (64.0, 200.0, 3.125, 96.875)
        );
        // Within the quota nothing is throttled.
        let spent = spend(2.0, 2, 64);
        assert_eq!((spent.used_ms, spent.throttled_ms), (200.0, 0.0));
        let spent = spend(2.0, 1, 64);
        assert_eq!((spent.used_ms, spent.throttled_ms), (100.0, 0.0));
        // Few cores cap what many threads can use: a cpuset.
        let spent = spend(2.0, 64, 2);
        assert_eq!(
            (spent.parallel, spent.used_ms, spent.throttled_ms),
            (2.0, 200.0, 0.0)
        );
        let spent = spend(1.5, 3, 8);
        assert_eq!((spent.run_ms, spent.throttled_ms), (50.0, 50.0));
        assert_eq!(cpu_max(2.0), "200000 100000");
        assert_eq!(cpu_max(1.5), "150000 100000");
        assert_eq!(cpu_max(0.5), "50000 100000");
        assert_eq!(cores_text(1.0), "1 core");
        assert_eq!(cores_text(1.5), "1.5 cores");
    }

    #[test]
    fn the_cpu_figure_follows_its_sliders() {
        let mut cpu = Throttle::new(&fig("ctr-cpu"));
        assert!(cpu.reached("quota=2&threads=64&cores=64&throttled=96.9&used=200"));
        let drawing = cpu.draw();
        assert!(drawing.contains("cpu.max = 200000 100000"));
        assert!(drawing.contains("throttled 96.9 ms in every 100 ms"));
        assert!(drawing.contains("200 ms lasts 3.1 ms"));
        assert!(cpu.readout().contains("spend it in 3.1 ms"));
        fits_its_frame(&cpu);
        cpu.act(&set("threads", 4.0));
        assert!(cpu.reached("throttled=50&throttled_min=50"));
        assert!(cpu.draw().contains("throttled 50 ms"));
        fits_its_frame(&cpu);
        cpu.act(&set("threads", 2.0));
        assert!(cpu.reached("throttled=0&used=200"));
        assert!(cpu.draw().contains("never throttled"));
        assert!(cpu.draw().contains("runs 100 ms"));
        assert!(cpu.readout().contains("never throttled"));
        fits_its_frame(&cpu);
        cpu.act(&set("threads", 1.0));
        assert!(cpu.reached("throttled=0&used=100"));
        assert!(
            cpu.readout()
                .contains("1 thread on 64 cores, 1 running at once")
        );
        assert!(cpu.readout().ends_with("that of 1 core."));
        // Every corner of the sliders draws within the frame.
        for quota in [0.5, 1.0, 1.5, 8.0] {
            for threads in [1.0, 3.0, 64.0] {
                for cores in [1.0, 7.0, 64.0] {
                    cpu.act(&set("quota", quota));
                    cpu.act(&set("threads", threads));
                    cpu.act(&set("cores", cores));
                    fits_its_frame(&cpu);
                }
            }
        }
        cpu.act(&set("quota", 99.0));
        assert!(cpu.reached("quota=8"));
        let preset = Throttle::new(
            &fig("ctr-cpu")
                .set("quota", 4)
                .set("threads", 16)
                .set("cores", 32),
        );
        assert!(preset.reached("quota=4&threads=16&cores=32&throttled=75"));
    }

    #[test]
    fn cache_gives_way_and_anonymous_memory_kills() {
        let mut mem = Memory::new(&fig("ctr-mem"));
        assert!(mem.reached("max=8&anon=0&cache=0&alive=1&loaded=0&kills=0&bigread=0"));
        fits_its_frame(&mem);
        mem.act(&press("load"));
        assert!(mem.reached("anon=4&cache=0&loaded=1"));
        // Pressing again loads nothing more.
        mem.act(&press("load"));
        assert!(mem.reached("anon=4"));
        // A 12 GiB file in an 8 GiB group: the cache keeps 4.
        mem.act(&press("read"));
        assert!(mem.reached("anon=4&cache=4&alive=1&bigread=1&kills=0"));
        assert!(
            mem.draw()
                .contains("8 GiB of older cache pages were dropped")
        );
        assert_eq!(mem.current(), 8);
        assert_eq!(mem.node_free(), 32);
        fits_its_frame(&mem);
        // Four more GiB only take room from the cache.
        for left in (0..4).rev() {
            mem.act(&press("alloc"));
            assert!(mem.reached(&format!("alive=1&cache={left}")), "{left}");
            fits_its_frame(&mem);
        }
        assert!(mem.reached("anon=8&cache=0"));
        // The fifth cannot fit: 9 GiB under a limit of 8.
        mem.act(&press("alloc"));
        assert!(mem.reached("alive=0&kills=1&anon=0&cache=0&loaded=0"));
        let drawing = mem.draw();
        assert!(drawing.contains("exit status 137") && drawing.contains("oom_kill 1"));
        assert!(drawing.contains("It needed 9 GiB of anonymous memory under a limit of 8 GiB."));
        assert!(mem.readout().contains("killed with exit status 137"));
        // The node was never short.
        assert!(drawing.contains("40 GiB free"));
        fits_its_frame(&mem);
        // Dead, it reads and allocates nothing.
        mem.act(&press("read"));
        mem.act(&press("alloc"));
        assert!(mem.reached("anon=0&cache=0&kills=1"));
        mem.act(&press("load"));
        assert!(mem.reached("alive=1&loaded=0&kills=1"));
        mem.act(&press("load"));
        assert!(mem.reached("anon=4&loaded=1"));
        fits_its_frame(&mem);
    }

    #[test]
    fn the_limit_can_move_under_the_process() {
        let mut mem = Memory::new(&fig("ctr-mem").set("loaded", 1));
        assert!(mem.reached("anon=4&loaded=1"));
        mem.act(&press("read"));
        // Raising the limit drops nothing; lowering it reclaims cache.
        mem.act(&set("max", 16.0));
        assert!(mem.reached("max=16&cache=4"));
        mem.act(&press("read"));
        assert!(mem.reached("cache=12&anon=4"));
        fits_its_frame(&mem);
        mem.act(&set("max", 6.0));
        assert!(mem.reached("cache=2&anon=4&alive=1"));
        assert!(mem.draw().contains("10 GiB of page cache was dropped"));
        fits_its_frame(&mem);
        mem.act(&set("max", 4.0));
        assert!(mem.reached("cache=0&anon=4&alive=1"));
        fits_its_frame(&mem);
        // A read with no room for cache keeps none, and kills nobody.
        mem.act(&press("read"));
        assert!(mem.reached("cache=0&alive=1&kills=0"));
        // A model larger than the limit kills at once.
        let mut small = Memory::new(&fig("ctr-mem").set("max", 4));
        small.act(&press("load"));
        small.act(&press("alloc"));
        assert!(small.reached("alive=0&kills=1"));
        // A 12 GiB file under a 16 GiB limit is no feat.
        let mut roomy = Memory::new(&fig("ctr-mem").set("max", 16));
        roomy.act(&press("read"));
        assert!(roomy.reached("cache=12&bigread=0"));
        assert!(roomy.draw().contains("All of it fits"));
        fits_its_frame(&roomy);
        // Lowering the limit under the anonymous memory kills.
        let mut squeezed = Memory::new(&fig("ctr-mem").set("max", 8).set("loaded", 1));
        for _ in 0..3 {
            squeezed.act(&press("alloc"));
        }
        squeezed.act(&set("max", 6.0));
        assert!(squeezed.reached("alive=0&kills=1&max=6"));
        fits_its_frame(&squeezed);
    }

    #[test]
    fn every_goal_of_the_lesson_can_be_reached() {
        let lesson = containers();
        let goals: Vec<&str> = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .filter_map(|q| q.id.rsplit('.').next())
            .collect();
        assert_eq!(goals, ["isolate", "whiteout", "unthrottle", "oom"]);

        // The pid namespace alone is refused, and with the user
        // namespace it is still not enough for ps.
        let (mut isolate, want) = goal(&lesson, "isolate");
        isolate.act(&hit("ns:pid"));
        isolate.act(&hit("ns:uts"));
        assert!(!isolate.reached(&want));
        isolate.act(&hit("ns:user"));
        isolate.act(&hit("ns:pid"));
        isolate.act(&hit("ns:uts"));
        assert!(!isolate.reached(&want), "{}", isolate.readout());
        isolate.act(&hit("ns:mnt"));
        assert!(isolate.reached(&want), "{}", isolate.readout());

        // Deleting a file of the app layer alone is not it.
        let (mut whiteout, want) = goal(&lesson, "whiteout");
        whiteout.act(&hit("file:4"));
        whiteout.act(&press("delete"));
        assert!(!whiteout.reached(&want));
        whiteout.act(&hit("file:0"));
        whiteout.act(&press("write"));
        assert!(!whiteout.reached(&want));
        whiteout.act(&press("delete"));
        assert!(whiteout.reached(&want), "{}", whiteout.readout());

        // Fewer threads, or fewer cores; not a larger quota, and not
        // one idle thread.
        let (mut threads, want) = goal(&lesson, "unthrottle");
        threads.act(&set("quota", 8.0));
        threads.act(&set("threads", 8.0));
        assert!(threads.reached("throttled=0") && !threads.reached(&want));
        threads.act(&set("quota", 2.0));
        threads.act(&set("threads", 1.0));
        assert!(!threads.reached(&want));
        threads.act(&set("threads", 2.0));
        assert!(threads.reached(&want), "{}", threads.readout());
        let (mut cores, want) = goal(&lesson, "unthrottle");
        cores.act(&set("cores", 2.0));
        assert!(cores.reached(&want), "{}", cores.readout());

        // The big read alone is half of it; so is a kill alone.
        let (mut oom, want) = goal(&lesson, "oom");
        oom.act(&press("load"));
        oom.act(&press("read"));
        assert!(oom.reached("bigread=1&kills=0") && !oom.reached(&want));
        for _ in 0..4 {
            oom.act(&press("alloc"));
            assert!(!oom.reached(&want));
        }
        oom.act(&press("alloc"));
        assert!(oom.reached(&want), "{}", oom.readout());
        let (mut only_killed, want) = goal(&lesson, "oom");
        for _ in 0..9 {
            only_killed.act(&press("alloc"));
        }
        assert!(only_killed.reached("kills=1") && !only_killed.reached(&want));
    }

    #[test]
    fn the_lesson_keeps_the_rules_and_its_numbers() {
        let lesson = containers();
        assert_eq!(lesson.id, "linux.containers");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let calculations = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(calculations >= 3);
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        // Never more than two texts running, and a figure is followed by
        // a question.
        for run in lesson.steps.windows(3) {
            assert!(!run.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let mut figures = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            let (spec, texts): (Option<&FigureSpec>, Vec<&str>) = match step {
                Step::Text { body } | Step::Do { body } => (None, vec![body]),
                Step::Figure { figure, caption } => {
                    // A caption is shown as it is written.
                    assert!(!caption.contains('`') && !caption.contains('*'));
                    (Some(figure), vec![caption])
                }
                Step::Question(q) => {
                    assert!(!q.hint.contains('`') && !q.hint.contains("**"));
                    (q.figure.as_ref(), vec![&q.prompt, &q.explain, &q.hint])
                }
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("ctr-"), "{}", spec.id);
                let drawn = figure(spec).expect("the figure exists");
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340, "{}", spec.id);
                assert!(drawn.controls().len() <= 4, "{}", spec.id);
                fits_its_frame(drawn.as_ref());
                figures.insert(spec.id.clone());
            }
            for text in texts {
                assert!(!text.contains('—'), "an em dash in: {text}");
                assert_eq!(text.matches("```").count() % 2, 0, "an open fence");
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(figure(&fig("ctr-nothing")).is_none());

        // The numbers asked for, worked out here.
        assert_eq!(asked(&lesson, "nspid"), 7.0);
        let layers = [1.0, 5.0, 4.0];
        let image: f64 = layers.iter().sum();
        let (containers, written, copied_up) = (8.0, 0.5, layers[2]);
        assert_eq!(
            asked(&lesson, "disk"),
            image + containers * written + copied_up
        );
        assert_eq!(containers * (image + written), 84.0);
        assert_eq!(asked(&lesson, "throttled"), spend(4.0, 16, 32).throttled_ms);
        assert_eq!(spend(4.0, 16, 32).run_ms, 25.0);
        match answer(&lesson, "cpumax") {
            Answer::Word { accepted } => assert_eq!(accepted, [cpu_max(1.5)]),
            other => panic!("{other:?}"),
        }
        // Which cases survive 8 GiB: only what cannot be dropped counts.
        let cannot_drop = [5 + 2, 2, 6 + 3, 4 + 3 + 2, 7];
        let survive: Vec<usize> = (0..cannot_drop.len())
            .filter(|case| fits(8, cannot_drop[*case]))
            .collect();
        match answer(&lesson, "survive") {
            Answer::Multi { options, correct } => {
                assert_eq!(options.len(), cannot_drop.len());
                assert_eq!(correct, survive);
            }
            other => panic!("{other:?}"),
        }
        match answer(&lesson, "runtime") {
            Answer::Order { items, .. } => assert_eq!(items.len(), 5),
            other => panic!("{other:?}"),
        }
        // And the ones the text states.
        let server = spend(2.0, 64, 64);
        assert_eq!(tidy(server.run_ms, 1), "3.1");
        assert_eq!(tidy(server.throttled_ms, 1), "96.9");
        assert_eq!(cpu_max(2.0), "200000 100000");
        assert_eq!(8 * GIB, 8_589_934_592);
        assert_eq!(10 * MIB, 10_485_760);
        assert_eq!(128 + 9, 137);
    }
}
