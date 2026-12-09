//! Lesson 9: containers on a cluster: Apptainer.
//!
//! Its figures: a Docker image as stacked layers with their files, and the
//! SIF built from them as one flattened tree; a process's view of user,
//! home, `/tmp`, environment, processes and network under Docker's
//! defaults, Apptainer's defaults and the Apptainer options you pick; and a
//! host driver against an image's CUDA release, by NVIDIA's compatibility
//! rules.
//!
//! Apptainer's behaviour is from the user and admin guides of Apptainer
//! 1.6 (the `1.6` branches of `apptainer-userdocs` and
//! `apptainer-admindocs`, whose `replacements.py` says 1.6.0), read on
//! 9 December 2026: `security`, `bind_paths_and_mounts`, `fakeroot`,
//! `build_a_container`, `definition_files`, `docker_and_oci`,
//! `persistent_overlays`, `gpu`, `mpi`, `singularity_compatibility`,
//! `introduction`, and the admin guide's `user_namespace` and
//! `installation`. Docker's from docs.docker.com (`engine/security`,
//! `engine/containers/run`), Podman's from its rootless tutorial, the
//! whiteout rule from the OCI image specification's `layer.md`, and CUDA's
//! rules from NVIDIA's CUDA Compatibility guide (last updated 11 November
//! 2026) and the CUDA 13.5 Update 1 release notes, all read the same day.
//! Every output shown was printed by Apptainer 1.4.5 (Ubuntu 26.04's
//! package) on the learner's laptop `laptopone`, and by Slurm 25.11.2 on
//! his cluster, on 9 December 2026; the refusal of `unshare` was printed on
//! the machine this was written on.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![apptainer()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sif-layers" => Box::new(Layers::new(spec)),
        "sif-ns" => Box::new(Views::new(spec)),
        "sif-gpu" => Box::new(Gpu::new(spec)),
        _ => return None,
    })
}

// The numbers of the text, as measured on laptopone.

/// Bytes of the SIF that `apptainer exec docker://ubuntu:26.04` made in the
/// cache.
const PLAIN_SIF: u64 = 39_374_848;
/// Bytes of `trips.sif`, the same image less `/usr/share/doc`.
const TRIPS_SIF: u64 = 38_686_720;
/// `du -sxk /` inside the plain image and inside `trips.sif`, in KiB.
const PLAIN_TREE_KIB: u64 = 111_044;
const TRIPS_TREE_KIB: u64 = 109_136;
/// `du -sk /usr/share/doc` inside the plain image.
const DOC_KIB: u64 = 1912;
/// Tasks of the nightly array that one c1 node holds (the resources
/// lesson: 16 by memory).
const TASKS_PER_NODE: u64 = 16;

/// MiB of `/tmp` that `tasks` concurrent unpacked sandboxes of `kib` KiB
/// fill.
#[allow(clippy::cast_precision_loss)]
fn sandbox_mib(tasks: u64, kib: u64) -> f64 {
    (tasks * kib) as f64 / 1024.0
}

/// MiB of `tasks` copies of a file of `bytes` bytes: the slip of counting
/// the SIF instead of the tree it unpacks to.
#[allow(clippy::cast_precision_loss)]
fn copies_mib(tasks: u64, bytes: u64) -> f64 {
    (tasks * bytes) as f64 / 1_048_576.0
}

/// The layers of the `sifsize` question.
const SIFSIZE_STACK: [usize; 4] = [0, 2, 3, 1];

#[allow(clippy::too_many_lines)]
fn apptainer() -> Lesson {
    let q_stack = Layers::with_stack(&SIFSIZE_STACK);
    let q_sif = q_stack.sif_mib();
    let q_image = q_stack.image_mib();
    let ram = sandbox_mib(TASKS_PER_NODE, TRIPS_TREE_KIB);
    let slip = copies_mib(TASKS_PER_NODE, TRIPS_SIF);
    Lesson::new("schedulers", "apptainer", "Containers on a cluster: Apptainer", 30)
        .summary("Build a container image as one file, run it on a cluster as yourself with the GPU and the network of the node, and predict what it can see, what it can write, and whether its CUDA runs on the node's driver.")
        .text(
            r##"
*Software stacks: modules, Spack, EasyBuild* ended on the stack in one file. A module tree is the site's stack, built for its CPUs and its network; you take what it offers. A **container** turns that round: you build the whole user space, from the C library up to your Python packages, once, on any Linux machine, and carry it to the site as a file. The site supplies the kernel, the drivers and the hardware.

The container you know is Docker's, and a shared cluster does not offer it. Apptainer 1.6's user guide gives the reason in its chapter on security: "A default Docker installation uses a root-owned daemon to start containers, and users can request that the daemon start a container on their behalf. However, coordinating a daemon with other schedulers is difficult and, since the daemon is privileged, users can ask it to carry out actions that they wouldn't normally have permission to carry out themselves." Docker's own run reference adds: "The default user within a container is `root` (uid = 0)."

Apptainer was built for the other case. The same chapter: "When a user runs a container with Apptainer, it is started as a normal process running under the user's account. Standard file permissions and other security controls based on user accounts, groups, and processes apply." No daemon, no root, and the process is a child of whatever started it: of `slurmstepd` in a job, inside the job's cgroup, as *Resources: cores, memory, GPUs, cgroups* built it.
"##,
        )
        .multi(
            "daemon",
            "A site runs Slurm with cgroups on its nodes and a parallel file system shared by every user. Tick each reason that makes Docker's root daemon a poor fit for it.",
            &[
                "A container started through the daemon runs in a cgroup Docker creates, not under the job's `slurmstepd`, so Slurm's cgroup and accounting do not hold it",
                "Anyone allowed to talk to the daemon can ask it, a root process, to do what they could not do themselves",
                "A process inside is root (uid 0) by default, and a directory of the shared file system bound into the container is written to as root, unless the file system squashes root",
                "A Docker image cannot hold CUDA libraries, so GPU jobs could not run in it",
                "The daemon needs a newer kernel than HPC nodes run",
            ],
            &[0, 1, 2],
            "The first three. The guide names two of them: coordinating a daemon with other schedulers \"is difficult\", and the privileged daemon carries out what users ask. What \"difficult\" means on a Slurm node is my reading, not the guide's words: `slurmstepd` puts your step's processes in the job's cgroup, but `docker run` only asks the daemon, which starts the container elsewhere: Docker's documentation gives its cgroup as `/sys/fs/cgroup/system.slice/docker-<longid>.scope/` under the systemd driver, outside the job's limits and its accounting (Docker was not run here). And uid 0 inside a container without user-namespace remapping is uid 0 to the files bound into it.
\nThe other two are wrong. An image can hold CUDA libraries like any others (the Apptainer guide's own GPU example pulls `tensorflow/tensorflow:latest-gpu` from Docker Hub), and nothing in the guide's objection is about kernels. The objection is to who is root, not to what is in the image.",
        )
        .text(
            r##"
**One file.** The guide: "Apptainer uses SIF as its default container format. A SIF container is a single file, which makes it easy to manage and distribute. Inside the SIF file, the container filesystem is held in a SquashFS object." SquashFS is a compressed, read-only file system image: the whole tree, every directory and file, packed into one region of the file. So the image sits on the shared file system like any other file, and "on a network filesystem, this means that reads from the container are data-only. Metadata operations happen locally, speeding up workloads that involve many small files." A conda environment of tens of thousands of small files costs the parallel file system's metadata servers a lookup each time Python imports one; the same environment inside a SIF is one open file, and the lookups happen in the node's own memory (my reading of the guide's sentence, not a measurement).

The parts of a SIF, from the image this lesson built (Apptainer 1.4.5 on `laptopone`, his laptop, 9 December 2026; the header abridged):

```
$ apptainer sif list trips.sif
------------------------------------------------------------------------------
ID   |GROUP   |LINK    |SIF POSITION (start-end)  |TYPE
------------------------------------------------------------------------------
1    |1       |NONE    |32176-32463               |Def.FILE
2    |1       |NONE    |32463-35268               |JSON.Generic
3    |1       |NONE    |35268-36037               |JSON.Generic
4    |1       |NONE    |36864-38686720            |FS (Squashfs/*System/amd64)
$ apptainer sif header trips.sif
Launch Script:        #!/usr/bin/env run-singularity
Primary Architecture: amd64
Descriptors Free:     44
Descriptors Total:    48
Data Offset:          32176
Data Size:            37 MiB
```

A header with a table of descriptors, then the data objects: the definition file it was built from, two JSON objects of metadata, and the SquashFS, 38 649 856 of the file's 38 686 720 bytes. A signature, when you sign the image, is one more object: "The signature travels as part of the SIF image itself". And the first line makes the file a program: `./trips.sif one two` ran its runscript and printed `stage features, arguments: one two`.
"##,
        )
        .text(
            r##"
**Building.** A definition file names a base and what to do to it:

```
Bootstrap: docker
From: ubuntu:26.04

%post
    echo "features image, built $(date -u +%Y-%m-%d)" > /etc/trips-image
    rm -rf /usr/share/doc

%environment
    export TRIPS_STAGE=features

%runscript
    echo "stage $TRIPS_STAGE, arguments: $*"

%labels
    Course schedulers.apptainer
```

`Bootstrap: docker` with `From:` starts from an image in a registry, here Docker Hub's `ubuntu:26.04`. `%post` runs inside the new image at build time: the guide's place to "install new software and libraries, write configuration files, create new directories". `%environment` is set "at runtime", "but not at build time". `%runscript` is what `apptainer run` and `./trips.sif` execute. `%labels` end up in `apptainer inspect`.

`apptainer build trips.sif trips.def` on `laptopone` was refused at first (why, and the fix, come later in this lesson); with a hidden option kept for testing (in 1.6 too), `--ignore-subuid`, which makes fakeroot ignore the user's `/etc/subuid` entry, it built (abridged):

```
INFO:    User not listed in /etc/subuid, trying root-mapped namespace
INFO:    The %post section will be run under the fakeroot command
INFO:    Starting build...
INFO:    Fetching OCI image...
INFO:    Extracting OCI image...
INFO:    Running post scriptlet
+ rm -rf /usr/share/doc
INFO:    Creating SIF file...
INFO:    Build complete: trips.sif
```

What "Extracting OCI image" does is the guide's description of `docker://`: Apptainer "retrieves blobs and configuration data from Docker Hub, extracts the layers that make up the Docker container, and creates a SIF file from them." A Docker image is a stack of **layers**, each a tar archive of the files one step added or changed. A file deleted by a later step is not removed from the layer that holds it: the OCI image specification marks it with a **whiteout**, "an empty file with a special filename that signifies a path should be deleted", and "Whiteout files MUST only apply to resources in lower/parent layers." Apptainer applies the layers in order into one directory tree and packs that tree. The figure does both.
"##,
        )
        .figure(
            fig("sif-layers"),
            "A model of an image's layers and the SIF built from them. The base layer holds four entries of the model's sizes, 109 MiB in all (the real `ubuntu:26.04` unpacks to about that); each layer you add holds the files its step wrote, or a whiteout for a path it deleted, which takes no room in the model. The image holds every layer, so its size is the sum of the layers. **Build the SIF** applies the layers in order into one tree and lists what is left; sizes are of the files, before SquashFS compresses them. Adding a layer after a build makes the SIF out of date until you build again.",
        )
        .number(
            "sifsize",
            "On the base layer, an image adds these layers in order: `RUN apt-get install python3`, `COPY weights.pt /opt/`, `RUN rm /opt/weights.pt`, `RUN rm -rf /var/lib/apt/lists`. With the figure's sizes, how many MiB of files does the SIF built from it hold?",
            f64::from(q_sif),
            "MiB",
            &format!(
                "{q_sif}. The SIF holds the tree that is left: the base's 109 MiB and the 60 MiB of `/usr/lib/python3`. The 500 MiB of weights and the 45 MiB of package lists were deleted by later layers, so they are not in the tree.
\nThe tempting {q_image} is the image's size: the sum of the layers, 109 + 105 + 500 with two whiteouts of nothing. That is what a registry stores and a Docker host pulls, because each deleting layer only hides a file of a layer below it. A Dockerfile that deletes in the same `RUN` as it creates avoids that; for a SIF it does not matter."
            ),
        )
        .with(fig("sif-layers"))
        .hint("Apply the layers in order and keep only what is still there at the end.")
        .goal(
            "ghost",
            "Build a SIF from an image in which some file exists in a layer but not in the SIF.",
            fig("sif-layers"),
            "ghost=1",
            "Any layer that deletes what an earlier layer added: `COPY weights.pt` then `rm /opt/weights.pt`, or `apt-get install python3` then `rm -rf /var/lib/apt/lists`, or just `rm -rf /usr/share/doc` on the base. The layer below still holds the file; the whiteout above it hides it; the SIF, built from the tree after every layer is applied, never had it.
\nThis is the first difference between the two formats: an image is a history of steps, a SIF is the state at the end (in a default build; 1.6's `build --overlay` brings layering back as an option, an image \"containing only the files added, changed, or removed relative to a base image\").",
        )
        .goal(
            "saved",
            "Make flattening save at least 500 MiB: the image's layers hold 500 MiB or more than the SIF built from them.",
            fig("sif-layers"),
            "savedmin=500",
            "Two ways, and they are the two ways a file goes missing. Delete it: `COPY weights.pt` and then `rm /opt/weights.pt` leave 500 MiB in the layers and none in the SIF. Or overwrite it: `COPY weights.pt` twice, as a retrained model copied over the old one would be, leaves both copies in the layers (1000 MiB) and one in the SIF (500).
\nThe saving is in what the nodes read. A Docker host pulls every layer, deleted files and all, and unpacks them on its own disk; a SIF is copied once to the shared file system and holds only the end state.",
        )
        .hint("Add a big file in one layer, then make it disappear or be replaced in a later one.")
        .text(&format!(
            r##"
**The real image.** `ubuntu:26.04` came from Docker Hub as two layers: one of 42 167 406 bytes compressed (113 018 880 uncompressed, in 6 657 entries) and one of 407 bytes, holding a single metadata file. The SIF that Apptainer made of it without changes is {} bytes; `du -sxk /` inside it says {} KiB. `trips.sif`, whose `%post` deleted `/usr/share/doc` ({DOC_KIB} KiB by `du`), unpacks to {} KiB, {} KiB less, and its file is {} bytes smaller, although it also gained a label, a runscript and one small file: the docs are not in the SIF at all, because `%post` ran on the unpacked tree before it was packed. (The 4 KiB between the 1 908 and `du`'s 1 912 fits the one small file it added, `/etc/trips-image`, 33 bytes in a 4 KiB block; my reading.) This build exercised no whiteout: the image's second layer holds only a metadata file. In a Docker image the same `rm -rf` in its own `RUN` would add a layer holding only a whiteout, and the image would not shrink at all (by the specification's rule; Docker was not run).

**What ran on the laptops.** Every `exec`, `run` and `shell` there began with

```
INFO:    squashfuse not found, will not be able to mount SIF or other squashfs files
INFO:    Converting SIF file to temporary sandbox...
```

and ended with `INFO:    Cleaning up image...`. The 1.6 guide expects the SquashFS to be mounted: without setuid, "it mounts the filesystem with squashfuse". Ubuntu's 1.4.5 package does not bring `squashfuse`, so each start unpacked the whole tree into `/tmp` instead (`APPTAINER_CONTAINER=/tmp/rootfs-4051223907/root` inside), and deleted it at the end. That is Ubuntu's packaging, not the release: upstream's own packages have bundled `squashfuse_ll` since 1.1 (its changelog: "a patched multithreaded version of `squashfuse_ll` is included in rpm and debian packaging"), so a cluster install normally mounts the SIF. For this small image a whole `apptainer exec trips.sif true` took 0.360 s and 0.374 s in two runs. After all the runs, one unpacked tree of 107 MiB was still in `/tmp`, left by a run that failed (which one was not traced), and was removed. On these laptops `/tmp` is a tmpfs: memory.
"##,
            grouped(u128::from(PLAIN_SIF)),
            grouped(u128::from(PLAIN_TREE_KIB)),
            grouped(u128::from(TRIPS_TREE_KIB)),
            grouped(u128::from(PLAIN_TREE_KIB - TRIPS_TREE_KIB)),
            grouped(u128::from(PLAIN_SIF - TRIPS_SIF)),
        ))
        .about(
            "sandboxram",
            "On a node whose Apptainer 1.4.5 lacks `squashfuse`, as the laptops' does, and whose `/tmp` is a tmpfs, the nightly array runs each task as `srun apptainer exec trips.sif …`. A c1 node holds 16 tasks at once (*Resources: cores, memory, GPUs, cgroups* counted them), and `trips.sif` unpacks to 109 136 KiB. About how many MiB of memory do the 16 unpacked trees take while the tasks run?",
            ram,
            3.0,
            "MiB",
            &format!(
                "About {ram:.0} MiB: each task unpacks its own tree, so 16 × 109 136 KiB = {} KiB, ÷ 1024 = {ram:.2} MiB, held for as long as the tasks run. Each tree is written by the task's own `unsquashfs`, so its pages count against that task's job memory limit (not measured here). Apptainer 1.6 avoids this by default: its changelog says \"The `APPTAINER_TMPDIR` now defaults to /var/tmp, if /tmp is on tmpfs\", so with `TMPDIR` unset it unpacks into `/var/tmp` instead.
\nThe tempting {slip:.0} MiB is 16 copies of the SIF file, 38 686 720 bytes each: the compressed image, not the tree it unpacks to. With `squashfuse` nothing is unpacked: every task reads the one SIF through its own mount. The SIF's compressed bytes are cached once for all of them, but (my reading, not measured) each mount keeps its own cache of the decompressed files. Before a site's first big array of containers, `apptainer exec` once by hand and look for the line about a temporary sandbox.",
                grouped(u128::from(TASKS_PER_NODE * TRIPS_TREE_KIB))
            ),
        )
        .hint("Each task has its own unpacked tree. Multiply, then turn KiB into MiB.")
        .text(
            r##"
**Who you are inside.** The guide's model: "Containers should be run as an unprivileged user", "All permission restrictions on the user outside of a container should apply inside the container, as well", and "Favor integration over isolation: a user is allowed to easily use host resources such as GPUs, network filesystems, and high speed interconnects. The process ID space, network, etc., are not isolated in separate namespaces by default." On `laptopone`, as user `bobby`:

```
$ id
uid=1000(bobby) gid=1000(bobby) groups=1000(bobby),27(sudo)
$ apptainer exec trips.sif id
uid=1000(ubuntu) gid=1000(ubuntu) groups=1000(ubuntu),65534(nogroup)
$ apptainer exec trips.sif cat /proc/self/uid_map
      1000       1000          1
```

The same uid, 1000, mapped to itself and to nothing else. The name differs because the image's own `/etc/passwd` already has a user 1000, `ubuntu`; inside, that line's home field reads `/home/bobby`. Names are looked up in the image, numbers are what count. The `sudo` group became `nogroup`, as the guide warns: in the unprivileged mode "Supplementary groups are not visible inside of the container", although processes "retain the access rights of the supplementary groups assigned outside".

Namespaces, from `readlink /proc/self/ns/*` inside and outside: only `mnt` and `user` were new; `pid`, `net`, `ipc`, `uts`, `cgroup` and `time` were the host's. `ls /proc` listed 301 processes inside and 299 outside: the host's own, plus the container's. The default bind mounts are the guide's list: "The user's home directory (`$HOME`)", "The current working directory", "`/dev`", "`/etc/hosts`", "`/etc/localtime`", "`/proc`", "`/sys`", "`/tmp`", "`/var/tmp`", with `/etc/passwd`, `/etc/group` and `/etc/resolv.conf` generated. The laptop's `/proc/self/mountinfo` inside showed those, and `/` itself as an `overlay`.

In *A container runtime* you made every namespace yourself to cut a process off from the host. Apptainer makes two of them, on purpose: a job wants the node's network, its GPUs and your files, and wants to stay inside Slurm's cgroup.
"##,
        )
        .figure(
            fig("sif-ns"),
            "What a process sees, as a model: rows for its user, home, `/tmp`, environment, processes, network and image files; columns for Docker's defaults (from its documentation and my reading of it; Docker was not run), Apptainer's defaults, and Apptainer with the options you switch on. Apptainer's cells follow what Apptainer 1.4.5 did on `laptopone`, run from a folder outside the home directory, and the 1.6 guide where a case was not run there (with `--fakeroot` the home directory is bound at `/root`). The bottom lines list the options and the namespaces Apptainer creates with them.",
        )
        .goal(
            "isolate",
            "Switch on options so that the container sees neither your home directory from the host nor your shell's environment variables.",
            fig("sif-ns"),
            "home=0&env=0",
            "`--containall` alone does it: 1.4.5's help for `-C` is \"contain not only file systems, but also PID, IPC, and environment\". On `laptopone` it gave an empty in-memory `$HOME` (0 entries), an empty `/tmp`, no host variables, its own PID namespace with 4 processes, and still the host's network. `--no-home` with `--cleanenv` also does it, without the new PID namespace: the home is not mounted, `/tmp` is still the host's.
\n`--cleanenv` alone keeps your home; `--no-home` alone keeps your variables. One trap the figure leaves out: 1.4.5's help for `--no-home` says it applies \"if /home is not the current working directory\", and run from a folder inside the home directory, that folder was still mounted, because the current directory is bound too.",
        )
        .hint("One option contains file systems, processes and the environment together. Two others each do one of the two things asked.")
        .text(
            r##"
**What you can write.** Inside, on `laptopone`, by default (with `MYVAR=from-host` exported in the shell first; the INFO lines left out):

```
$ apptainer exec trips.sif sh -c 'touch /opt/x; echo opt=$?; touch /tmp/sif-probe && echo tmp-ok; touch $HOME/learn-infra/schedulers.apptainer/home-probe && echo home-ok; echo MYVAR=$MYVAR'
touch: cannot touch '/opt/x': Read-only file system
opt=1
tmp-ok
home-ok
MYVAR=from-host
$ ls -l /tmp/sif-probe home-probe
-rw-r--r-- 1 bobby bobby 0 Dec  9 23:27 /tmp/sif-probe
-rw-r--r-- 1 bobby bobby 0 Dec  9 23:27 home-probe
```

The image is read-only; your home and `/tmp` are the host's, written as you. `--bind src:dst:ro` adds a directory read-only (`touch: cannot touch '/data/x': Read-only file system`), and with `--containall` your home and `/tmp` are in memory and vanish at the end. Writing into the image takes an overlay, and each kind has a catch: `--writable-tmpfs` keeps changes in memory, sized by `sessiondir max size` ("defaults to 64MiB"; `df` inside showed 65536 KiB), lost at exit; a directory given to `--overlay` keeps them (on the laptop the new file landed in `ovdir/upper/opt/note`); an ext3 image from `apptainer overlay create` was refused without root, `could not open /dev/loop0: permission denied`, since its unprivileged mount needs `fuse2fs`, which the laptops lack; and an overlay inside the SIF "cannot be used in parallel". Of the guide's own methods (a bind, `--writable-tmpfs`, a writable sandbox, an overlay partition in the SIF) "only `--writable-tmpfs` is always safe to run in parallel"; and, my own point, 365 array tasks sharing one overlay directory would be 365 writers on one tree.
"##,
        )
        .multi(
            "writable",
            "An unprivileged installation like the laptops', no options but those named. Tick each write that succeeds and is still there after the container exits.",
            &[
                "A new file in `$HOME`, which then appears in your home directory on the host",
                "A file in `/tmp`, which then appears in the node's own `/tmp`",
                "A file in `/opt`, inside the image",
                "A file in `/opt` with `--writable-tmpfs`",
                "A file in `/opt` with `--overlay mydir`, kept under `mydir/upper`",
                "A change to the host's `/etc/shadow`, as root with `--fakeroot`",
            ],
            &[0, 1, 4],
            "Three. Home and `/tmp` are the host's own directories bound in, written with your uid: the laptop's probe files appeared on the host owned by `bobby`. A directory overlay keeps the changes on the host, under `upper/`.
\n`/opt` is part of the read-only image. `--writable-tmpfs` lets the write succeed, but into memory that is gone at exit. And `--fakeroot` only looks like root: the guide says a fake root user \"can never access or modify files and directories for which they don't already have access or rights on the host filesystem\", naming `/etc/shadow`.",
        )
        .text(
            r##"
**Two ways to make a container without being root.** The guide: "Apptainer still supports running containers with a setuid starter, but by default it runs containers without setuid, using user namespaces." Packages bring the setuid part separately (`apptainer-suid`); the laptops have `APPTAINER_SUID_INSTALL=0` and only a plain `starter`. The setuid mode needs no user namespaces; the unprivileged mode needs them, and FUSE programs for its mounts. The guide has two sentences on suid mounts that disagree: "When in suid mode, Apptainer mounts the container filesystem directly using SquashFS", and "suid mode Apptainer now uses FUSE drivers for filesystem mounts by default". The second is what the source does (the 1.3.0 changelog: `allow setuid-mount squashfs` now defaults to `iflimited`, which "allows kernel squashfs mounts only if there is at least one `limit container` option set or if Execution Control Lists are activated"). The reason: the guide gives kernel developers' view that "it is inherently unsafe to allow unprivileged users to modify an underlying filesystem at will" while the kernel reads it, so even suid mode uses the kernel's drivers only "when the system administrator has strictly controlled which containers may be run". And it prefers the unprivileged mode: "Setuid-root programs are notoriously difficult to make fully secure."

Ubuntu restricts unprivileged user namespaces through AppArmor. On the machine this lesson was written on, Ubuntu 26.04 with the `apparmor` package:

```
$ cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns
1
$ unshare --user --map-root-user id
unshare: write failed /proc/self/uid_map: Operation not permitted
```

The value comes from the package's `/usr/lib/sysctl.d/10-apparmor.conf`: "Allows to restrict the use of unprivileged user namespaces to applications which have an AppArmor profile loaded which specifies the userns permission." The Apptainer 1.6 admin guide: "Ubuntu 24.04 and later disables user namespaces with apparmor by default, enabling it only with packages that are installed as root and set up with an apparmor configuration file. To allow unprivileged installations of Apptainer there that needs to be disabled for the whole system by setting `kernel.apparmor_restrict_unprivileged_userns` to zero." Where unprivileged user namespaces are enabled, the guide also recommends disabling network namespaces (`user.max_net_namespaces = 0`) when possible, as extra hardening: most recent kernel exploits through user namespaces used network namespaces too. Apptainer does not use them by default, but the setting also blocks systemd's `PrivateNetwork` and other runtimes' own networks.

Whether to lift the restriction is the administrator's decision for the whole machine, not a fix for one user. There are narrower routes: Apptainer 1.6's `INSTALL.md` says that from a GitHub release `.deb` package "an apparmor profile will be installed that permits Apptainer to create unprivileged user namespaces", and a setuid installation needs none. On a shared or production machine, leave the setting as it is and ask.

On the laptops, also Ubuntu 26.04, the same `unshare` printed `uid=0(root) gid=0(root) groups=0(root),65534(nogroup)`, and the sysctl reads 0. Nobody turned it off: `dpkg -l apparmor` says the package is not installed, so the file that sets it to 1 is not there. The AppArmor module itself is on (`/sys/module/apparmor/parameters/enabled` is `Y`). The laptops are open only because a hardening package is missing: a fact about them, not a setting to copy.
"##,
        )
        .text(
            r##"
**Fakeroot.** Building runs package managers that expect root, and the guide makes `--fakeroot` "implied when an unprivileged user invokes build on a definition file". It tries four methods in turn: "rootless mode", which maps root to you and a range of other ids from `/etc/subuid` and `/etc/subgid` (65 536 in the guide's example), and needs `newuidmap` and `newgidmap` (privileged helpers) unless Apptainer is setuid; a "root-mapped user namespace", which maps only root to you; the `fakeroot` command on top of that, which "fakes root privileges on file manipulation"; and, without user namespaces but with a setuid installation, the `fakeroot` command alone. On `laptopone`, where `bobby` has a line in `/etc/subuid` but `newuidmap` is not installed, the first method was chosen and failed, for `build`, `build --fakeroot` and `exec --fakeroot` alike:

```
FATAL:   newuidmap was not found in PATH (/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin), required with fakeroot and unprivileged installation when user is in /etc/subuid
```

As a diagnostic, the hidden testing option `--ignore-subuid` (1.6's changelog lists it among "hidden options ... for testing different fakeroot modes") skipped it to the second and third methods: `INFO:    Using fakeroot command combined with root-mapped namespace`, and `id` printed `uid=0(root) gid=0(root) groups=0(root)` with the map `0 1000 1`. Root inside, you outside; `touch /opt/x` still said `Read-only file system`. It is not the fix. The proper cure is the administrator's: Ubuntu's `uidmap` package, which holds `newuidmap`, installed by whoever runs the machine (not installed here; nothing was installed for this lesson).
"##,
        )
        .choice(
            "userns",
            "The laptops and the server are all Ubuntu 26.04. Why does `unshare --user --map-root-user id` work on the laptops and fail on the server?",
            &[
                "The laptops' kernel was built without AppArmor",
                "The server has the `apparmor` package, whose sysctl file sets `kernel.apparmor_restrict_unprivileged_userns` to 1; the laptops lack the package, so it stays 0",
                "The restriction applies to ARM machines only, and the server is ARM",
                "`unshare` needs `newuidmap`, which only the laptops have",
            ],
            1,
            "The setting is the package's, not the kernel's: `10-apparmor.conf` in `/usr/lib/sysctl.d` belongs to `apparmor` (`dpkg -S` says so on the server), and on the laptops, where `dpkg -l apparmor` shows it not installed, the value is 0 although the AppArmor module is enabled. So \"Ubuntu restricts user namespaces\" is true of a standard install and false of these laptops; read the sysctl on the machine in front of you.
\n`newuidmap` is on neither (it is what the laptops' `--fakeroot` builds missed), and `unshare --map-root-user` maps only your own id, which needs no helper. The restriction has nothing to do with the processor.",
        )
        .text(
            r##"
**GPUs.** The driver is two halves: a kernel module, which must match the host's kernel, and user-space libraries such as `libcuda.so.1`, which must match the module. Neither can come from the image. `--nv`, from the guide, will "Ensure that the `/dev/nvidiaX` device entries are available inside the container", "Locate and bind the basic CUDA libraries from the host into the container, so that they are available to the container, and match the kernel GPU driver on the host", and "Set the `LD_LIBRARY_PATH` inside the container". On `laptopone` (driver 595.112.07, an RTX 3050 Ti):

```
$ apptainer exec trips.sif nvidia-smi
FATAL:   "nvidia-smi": executable file not found in $PATH
$ apptainer exec --nv trips.sif nvidia-smi
| NVIDIA-SMI 595.112.07             Driver Version: 595.112.07     CUDA Version: 13.2     |
|   0  NVIDIA GeForce RTX 3050 ...    Off |   00000000:01:00.0 Off |                  N/A |
| N/A   38C    P8              8W /   60W |       0MiB /   4096MiB |      0%      Default |
```

(two lines of the table). `--nv` binds programs as well as libraries (`nvliblist.conf` lists `nvidia-smi`, `nvidia-debugdump`, `nvidia-persistenced` and others), which is why `nvidia-smi` existed inside. Inside, `/.singularity.d/libs` held 39 of the host's files, `libcuda.so.1` and `libnvidia-ml.so.1` among them, and `LD_LIBRARY_PATH=/.singularity.d/libs`. `--nvccli` hands the same work to NVIDIA's `nvidia-container-cli`, which the laptops do not have: `FATAL:   container creation failed: exec: "nvidia-container-cli": executable file not found in $PATH`. The guide also warns that the libraries bound in need a C library in the image not too far from the host's.

So the driver is the node's and the CUDA runtime (`libcudart`, cuDNN, PyTorch's own copies) is the image's. Whether they work together is NVIDIA's compatibility rule. A driver runs code built with any CUDA up to its own release. Below that, **minor version compatibility**: "applications compiled with a CUDA Toolkit release from within a CUDA major release family can run, with limited feature-set, on systems having at least the minimum required driver version", which is 580 for CUDA 13.x and 525 for 12.x; but "Applications that compile device code to PTX will not work on older drivers", and calls that need the newer driver return `cudaErrorCallRequiresNewerDriver`. Below the family's minimum only **forward compatibility** is left, the `cuda-compat` package, for "NVIDIA Data Center GPUs", some RTX server cards and Jetson boards: not a laptop's GeForce. The release notes give each toolkit its driver branch: 13.0 R580, 13.1 R590, 13.2 R595, 13.3 R610, 13.4 R615, 13.5 R620.
"##,
        )
        .figure(
            fig("sif-gpu"),
            "A host driver branch against an image's CUDA release, by the rules of NVIDIA's CUDA Compatibility guide and the CUDA 13.5 release notes, as a model: the image runs if the driver's branch is at least the toolkit's own (CUDA 12.0 R525, 12.2 R535, 12.4 R550, 12.6 R560, 12.8 R570, 12.9 R575; 13.0 R580 to 13.5 R620); below that, within the family's minimum (525 for 12.x, 580 for 13.x), it runs under minor version compatibility if its kernels were compiled for the GPU, and fails if they are PTX only; below the minimum it fails. Forward compatibility is left out: it is not for GeForce GPUs. The band shows every branch for the image you set; press a branch or use the slider.",
        )
        .goal(
            "oldest",
            "Find the oldest driver branch on which a CUDA 13.2 image, its kernels compiled for the GPU (not PTX), runs at all.",
            fig("sif-gpu"),
            "cuda=13.2&ptx=0&driver=580",
            "580, under minor version compatibility: the oldest driver of the 13.x family. The tempting 595 is the branch CUDA 13.2 shipped with, the oldest on which it runs with every feature. On 580 and 590 it runs, and only calls that need the newer driver fail, with `cudaErrorCallRequiresNewerDriver`; on 575 nothing of 13.x runs, and a GeForce cannot use the `cuda-compat` package.
\nSwitch the kernels to PTX and the band shrinks to 595 and newer: the driver would have to compile PTX newer than it knows. `laptopone`'s 595 runs every 13.x image up to 13.2 fully, and 13.3 to 13.5 under minor compatibility if their kernels are not PTX-only.",
        )
        .hint("Two thresholds: the toolkit's own branch, and the oldest driver of its major family. Which one is the question about?")
        .text(
            r##"
**Under Slurm**, a container is just a command of the step: `srun apptainer exec image.sif program`, one container per task. On his cluster (Slurm 25.11.2; the course pins 26.11), as user `learn` from `laptopthree`, with the image copied to `/tmp/sif-lesson` on `laptopone`:

```
$ srun -w laptopone --gres=gpu:1 apptainer exec --nv /tmp/sif-lesson/trips.sif nvidia-smi -L
GPU 0: NVIDIA GeForce RTX 3050 Ti Laptop GPU (UUID: GPU-de8cfdef-18ed-52c8-ffca-84097be1fef0)
```

Inside such a step: `uid=2000(learn)`, `CUDA_VISIBLE_DEVICES=0`, and `/proc/self/cgroup` read `0::/system.slice/laptopone_slurmstepd.scope/job_10/step_0/user/task_0`: the container is inside the job's cgroup, because it is a descendant of `slurmstepd` and no daemon started it elsewhere; and since Apptainer made no cgroup namespace, it even sees the host's full path to that cgroup. Without `--gres`, the same command printed `No devices found.`: `ConstrainDevices` fenced the GPU: the cgroup refuses the device files that `--nv` makes visible. `srun -n2` started two containers, with two different mount and user namespaces.

**MPI** in a container meets the host twice: the launcher and the interconnect. The guide's two models: the **hybrid** model, with an MPI inside the image, started by the host's launcher ("The MPI in the container must be compatible with the version of MPI available on the host"); and the **bind** model, with no MPI in the image, the host's bound in ("Container images are smaller", but "The user must know where the host MPI is installed"). With `srun` as the launcher, the MPI in the container must speak the same process-management interface, "E.g. if you are launching tasks with `srun` configured for PMIx only, then a containerized MPI supporting PMI2 only will not operate as expected". And the fast network is the host's: "High performance interconnects such as Infiniband and Omnipath require that MPI implementations are built to support them. You may need to install or bind Infiniband/Omnipath libraries into your containers". This is *Parallel programming*'s ranks again, with the libraries that move their messages on the other side of the container's wall.
"##,
        )
        .choice(
            "mpi",
            "An image holds MPICH; the host's launcher and its MPI are Open MPI. You run `mpirun -n 8 apptainer run hybrid.sif /opt/mpitest`, where the program prints its rank. By the guide's troubleshooting rule, what do you expect to see?",
            &[
                "Eight lines, each `Hello, I am rank 0/1`",
                "Eight lines, ranks 0/8 to 7/8, only slower",
                "An error from `mpirun` before anything starts",
                "One line, `Hello, I am rank 0/8`, and seven processes waiting",
            ],
            0,
            "Eight separate rank-0 programs. The guide: \"If your containers run N rank 0 processes, instead of operating correctly as an MPI application, it is likely that the MPI stack used to launch the containerized application is not compatible with, or cannot communicate with, the MPI stack in the container.\" Its own example (an Open MPI container launched by MPICH's `mpirun`, the other way round) prints `Hello, I am rank 0/1` eight times. My reading of the symptom: each process starts, finds no launcher it understands, and takes itself to be alone; nothing fails, which is why it is easy to miss in a log.
\nThe cure is the hybrid model's rule: the same MPI family and a compatible version inside and outside, or the bind model, which uses the host's MPI itself.",
        )
        .text(
            r##"
**The names and the neighbours.** Apptainer began as Singularity, "First developed at Lawrence Berkeley National Laboratory". Its community then "decided to move the project into the Linux Foundation", announced on 30 November 2021, with a new name; a `singularity` command remains as a link to `apptainer`, `SINGULARITY_` variables are still read when the `APPTAINER_` ones are not set, and SIF files did not change.

Against the other two you may meet:

- **Docker**: a root daemon starts the container, and you ask it; inside you are root (uid 0) by default; the image is layers on the host's disk, writable while it runs; it makes its own process tree and, by default, its own network. Docker also has a rootless mode, which "lets you run the Docker daemon and containers as a non-root user", with the same `/etc/subuid` and `newuidmap` needs as Podman; the containers are still started by a daemon, outside the job.
- **Podman**, rootless: no root daemon; "If your container runs with the root user, then root in the container is actually your user on the host", which needs ranges in `/etc/subuid` and `/etc/subgid` and the `newuidmap` and `newgidmap` helpers; the image is still layers.
- **Apptainer**: no daemon; you are yourself inside, same uid; the image is one read-only file on any file system; the host's network, processes, home and `/tmp` by default, with `--containall` and its friends to cut them off.

Docker and Podman isolate by default; Apptainer, in its guide's words, favours "integration over isolation", so that one person's program uses a shared machine as that person. That is why it does less than your own runtime in *A container runtime* did, and why it fits under a scheduler.
"##,
        )
        .text(
            "**What you can do now**

- Say why a shared cluster offers Apptainer and not Docker's daemon, and what a SIF holds.
- Write a definition file, build it from a Docker Hub base, and read `sif list`, `sif header` and `inspect`.
- Compute what flattening layers into a SIF keeps and drops, and how much an unpacked image costs a node without `squashfuse`.
- Predict the user, home, `/tmp`, environment, processes and network a container sees, and choose `--containall`, `--cleanenv`, `--no-home` and `--bind` to change them.
- Tell setuid from unprivileged installations, check `kernel.apparmor_restrict_unprivileged_userns`, and read a `--fakeroot` failure.
- Run a GPU job with `--nv` under `srun`, and say whether an image's CUDA runs on a node's driver.
- Choose the hybrid or the bind model for MPI, and recognise N rank-0 processes.

Next: the lab, Slurm on your own laptops.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: usize, max: usize) -> usize {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(min as f64, max as f64) as usize
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

// An image's layers and the SIF built from them.

/// What one kind of layer does.
#[derive(Clone, Copy, Debug)]
struct LayerKind {
    /// Its step, as the Dockerfile says it.
    command: &'static str,
    /// Files it writes, with their sizes in MiB.
    adds: &'static [(&'static str, u32)],
    /// Paths it deletes.
    deletes: &'static [&'static str],
}

/// The base layer's entries, with the model's sizes in MiB.
const BASE: LayerKind = LayerKind {
    command: "FROM ubuntu:26.04",
    adds: &[
        ("/usr/lib", 80),
        ("/usr/bin", 26),
        ("/usr/share/doc", 2),
        ("/etc", 1),
    ],
    deletes: &[],
};

/// The layers that may be added.
const KINDS: [LayerKind; 5] = [
    LayerKind {
        command: "apt-get install python3",
        adds: &[("/usr/lib/python3", 60), ("/var/lib/apt/lists", 45)],
        deletes: &[],
    },
    LayerKind {
        command: "rm -rf /var/lib/apt/lists",
        adds: &[],
        deletes: &["/var/lib/apt/lists"],
    },
    LayerKind {
        command: "COPY weights.pt /opt/",
        adds: &[("/opt/weights.pt", 500)],
        deletes: &[],
    },
    LayerKind {
        command: "rm /opt/weights.pt",
        adds: &[],
        deletes: &["/opt/weights.pt"],
    },
    LayerKind {
        command: "rm -rf /usr/share/doc",
        adds: &[],
        deletes: &["/usr/share/doc"],
    },
];

/// Layers that may be added on the base.
const MAX_LAYERS: usize = 5;

/// A copy of a file in the layers that the SIF does not hold.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Hidden {
    path: &'static str,
    mib: u32,
    /// Deleted by a later layer (else overwritten by a later copy).
    deleted: bool,
}

/// An image's layers, and the SIF built from them.
#[derive(Clone, Debug)]
pub struct Layers {
    /// The added layers, bottom first, as indexes into [`KINDS`].
    stack: Vec<usize>,
    choice: usize,
    built: bool,
}

impl Layers {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            stack: Vec::new(),
            choice: 0,
            built: false,
        }
    }

    /// The figure with `stack` added and built.
    fn with_stack(stack: &[usize]) -> Self {
        Self {
            stack: stack.to_vec(),
            choice: 0,
            built: true,
        }
    }

    /// Every layer, the base first.
    fn layers(&self) -> Vec<LayerKind> {
        std::iter::once(BASE)
            .chain(self.stack.iter().map(|&k| KINDS[k]))
            .collect()
    }

    /// The tree after the first `upto` layers: paths and sizes, in the
    /// order they first appeared.
    fn tree(&self, upto: usize) -> Vec<(&'static str, u32)> {
        let mut tree: Vec<(&'static str, u32)> = Vec::new();
        for layer in self.layers().into_iter().take(upto) {
            for path in layer.deletes {
                tree.retain(|(p, _)| p != path);
            }
            for &(path, mib) in layer.adds {
                if let Some(entry) = tree.iter_mut().find(|(p, _)| *p == path) {
                    entry.1 = mib;
                } else {
                    tree.push((path, mib));
                }
            }
        }
        tree
    }

    /// The tree the SIF holds.
    fn sif(&self) -> Vec<(&'static str, u32)> {
        self.tree(self.stack.len() + 1)
    }

    fn sif_mib(&self) -> u32 {
        self.sif().iter().map(|(_, m)| m).sum()
    }

    /// MiB a layer holds: its files; a whiteout holds nothing.
    fn layer_mib(layer: &LayerKind) -> u32 {
        layer.adds.iter().map(|(_, m)| m).sum()
    }

    fn image_mib(&self) -> u32 {
        self.layers().iter().map(Self::layer_mib).sum()
    }

    /// Paths layer `i` (0 the base) really deletes: those in the tree below
    /// it.
    fn whiteouts(&self, i: usize) -> Vec<&'static str> {
        let below = self.tree(i);
        self.layers()[i]
            .deletes
            .iter()
            .copied()
            .filter(|path| below.iter().any(|(p, _)| p == path))
            .collect()
    }

    /// Copies of files in the layers that the SIF does not hold.
    fn hidden(&self) -> Vec<Hidden> {
        let layers = self.layers();
        let mut out = Vec::new();
        for (i, layer) in layers.iter().enumerate() {
            for &(path, mib) in layer.adds {
                let later_copy = layers[i + 1..]
                    .iter()
                    .position(|l| l.adds.iter().any(|(p, _)| *p == path));
                let later_delete = layers[i + 1..]
                    .iter()
                    .position(|l| l.deletes.contains(&path));
                // The last copy of a path no later layer deletes is live;
                // any other copy is hidden, by the first later layer that
                // deletes or replaces it.
                let deleted = match (later_copy, later_delete) {
                    (None, None) => continue,
                    (Some(c), Some(d)) => d < c,
                    (None, Some(_)) => true,
                    (Some(_), None) => false,
                };
                out.push(Hidden { path, mib, deleted });
            }
        }
        out
    }

    fn saved(&self) -> u32 {
        self.image_mib() - self.sif_mib()
    }

    /// Paths written in some layer and missing from the SIF, in the
    /// order of the layers.
    fn ghosts(&self) -> Vec<&'static str> {
        let end = self.sif();
        let mut out: Vec<&'static str> = Vec::new();
        for (path, _) in self.layers().iter().flat_map(|l| l.adds.iter()) {
            if !end.iter().any(|(q, _)| q == path) && !out.contains(path) {
                out.push(path);
            }
        }
        out
    }

    fn ghost(&self) -> bool {
        !self.ghosts().is_empty()
    }

    /// The second line of a layer's box.
    fn layer_note(&self, i: usize) -> String {
        let layer = self.layers()[i];
        if layer.adds.is_empty() {
            let gone = self.whiteouts(i);
            if gone.is_empty() {
                "nothing to delete, +0 MiB".to_owned()
            } else {
                format!("whiteout: {}", gone.join(", "))
            }
        } else {
            format!(
                "+{} MiB: {}",
                Self::layer_mib(&layer),
                counted(layer.adds.len(), "file", "files")
            )
        }
    }
}

impl Figure for Layers {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (6.0, 13.0),
            "lf-small lf-bold",
            "Image: layers, newest on top",
        );
        let layers = self.layers();
        for (i, layer) in layers.iter().enumerate() {
            let top = 252.0 - 44.0 * i as f64;
            let class = if i == 0 { "lf-c1" } else { "lf-c2" };
            svg.rect((4.0, top, 192.0, 40.0), 3.0, class);
            svg.text((10.0, top + 15.0), "lf-small lf-mono", layer.command);
            svg.text((10.0, top + 31.0), "lf-small", &self.layer_note(i));
        }
        for i in layers.len()..=MAX_LAYERS {
            let top = 252.0 - 44.0 * i as f64;
            svg.rect((4.0, top, 192.0, 40.0), 3.0, "lf-soft");
        }
        svg.text((208.0, 13.0), "lf-small lf-bold", "SIF: one SquashFS tree");
        svg.rect((204.0, 20.0, 192.0, 272.0), 4.0, "lf-box");
        if self.built {
            let files = self.sif();
            for (n, (path, mib)) in files.iter().enumerate() {
                let y = 38.0 + 15.0 * n as f64;
                svg.text((212.0, y), "lf-small lf-mono", path);
                svg.text((388.0, y), "lf-small lf-end", &format!("{mib} MiB"));
            }
            let y = 38.0 + 15.0 * files.len() as f64 + 4.0;
            svg.line((212.0, y - 10.0), (388.0, y - 10.0), "lf-rule");
            svg.text((212.0, y + 2.0), "lf-small lf-bold", "total");
            svg.text(
                (388.0, y + 2.0),
                "lf-small lf-bold lf-end",
                &format!("{} MiB", self.sif_mib()),
            );
            let hidden = self.hidden();
            let mut y = y + 24.0;
            for deleted in [true, false] {
                let part: Vec<&Hidden> = hidden.iter().filter(|h| h.deleted == deleted).collect();
                if part.is_empty() {
                    continue;
                }
                svg.text(
                    (212.0, y),
                    "lf-small lf-warn",
                    if deleted {
                        "In layers only, deleted:"
                    } else {
                        "In layers only, overwritten:"
                    },
                );
                y += 15.0;
                for h in part {
                    svg.text((212.0, y), "lf-small lf-mono lf-muted", h.path);
                    svg.text(
                        (388.0, y),
                        "lf-small lf-muted lf-end",
                        &format!("{} MiB", h.mib),
                    );
                    y += 15.0;
                }
            }
        } else {
            svg.text(
                (212.0, 40.0),
                "lf-small lf-muted",
                "Not built yet, or out of date:",
            );
            svg.text((212.0, 55.0), "lf-small lf-muted", "press Build the SIF.");
        }
        svg.text(
            (6.0, 314.0),
            "lf-small",
            &format!(
                "The image's {} hold {} MiB.",
                counted(layers.len(), "layer", "layers"),
                self.image_mib()
            ),
        );
        svg.text(
            (6.0, 332.0),
            if self.built {
                "lf-small lf-bold"
            } else {
                "lf-small lf-muted"
            },
            &if self.built {
                format!(
                    "The SIF holds {} MiB: flattening saved {} MiB.",
                    self.sif_mib(),
                    self.saved()
                )
            } else {
                "No SIF yet.".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let options: Vec<&str> = KINDS.iter().map(|k| k.command).collect();
        vec![
            pick("layer", "Layer to add", &options, self.choice),
            button("add", "Add the layer", self.stack.len() < MAX_LAYERS),
            button("build", "Build the SIF", !self.built),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("layer")
            && k < KINDS.len()
        {
            self.choice = k;
        }
        match action.pressed() {
            Some("add") if self.stack.len() < MAX_LAYERS => {
                self.stack.push(self.choice);
                self.built = false;
            }
            Some("build") => self.built = true,
            Some("reset") => *self = Self::new(&fig("sif-layers")),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let layers = counted(self.stack.len() + 1, "layer", "layers");
        if !self.built {
            return format!(
                "The image's {layers} hold {} MiB; no SIF is built from them yet.",
                self.image_mib()
            );
        }
        let gone = self.ghosts();
        let tail = match gone.len() {
            0 => String::new(),
            1 => format!(", and {} is in a layer but not in the SIF", gone[0]),
            _ => format!(
                ", and {} are in layers but not in the SIF",
                gone.join(" and ")
            ),
        };
        format!(
            "The image's {layers} hold {} MiB; the SIF built from them holds {} MiB in {}, so flattening saved {} MiB{tail}.",
            self.image_mib(),
            self.sif_mib(),
            counted(self.sif().len(), "file", "files"),
            self.saved()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "ghost" => flag(want, self.built && self.ghost()),
            "savedmin" => want
                .parse::<u32>()
                .is_ok_and(|w| self.built && self.saved() >= w),
            "built" => flag(want, self.built),
            _ => false,
        })
    }
}

// What a process sees under Docker and Apptainer.

/// The rows of the comparison.
const ROWS: [&str; 7] = [
    "user inside",
    "home",
    "/tmp",
    "host variables",
    "processes seen",
    "network",
    "image files",
];

/// Docker's defaults, row by row.
const DOCKER: [&str; 7] = [
    "root, uid 0",
    "not mounted",
    "its own",
    "image's only",
    "its own tree",
    "its own",
    "writable layer",
];

/// Apptainer options switched on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Options {
    containall: bool,
    cleanenv: bool,
    no_home: bool,
    fakeroot: bool,
}

impl Options {
    /// The cell of each row, by the rules observed on laptopone and in
    /// the 1.6 guide.
    fn cells(self) -> [&'static str; 7] {
        [
            if self.fakeroot {
                "uid 0 = you"
            } else {
                "you, uid 1000"
            },
            if self.no_home {
                "not mounted"
            } else if self.containall {
                "empty (memory)"
            } else if self.fakeroot {
                "yours, at /root"
            } else {
                "yours, writable"
            },
            if self.containall {
                "empty (memory)"
            } else {
                "host's /tmp"
            },
            if self.containall || self.cleanenv {
                "cleaned"
            } else {
                "passed in"
            },
            if self.containall {
                "its own tree"
            } else {
                "all the host's"
            },
            "host's",
            "read-only",
        ]
    }

    /// Whether the host's home directory is visible inside.
    fn host_home(self) -> bool {
        !self.no_home && !self.containall
    }

    /// Whether the shell's variables reach the container.
    fn host_env(self) -> bool {
        !self.containall && !self.cleanenv
    }

    /// The namespaces Apptainer creates (unprivileged installation).
    fn namespaces(self) -> Vec<&'static str> {
        let mut ns = vec!["mount", "user"];
        if self.containall {
            ns.extend(["PID", "IPC"]);
        }
        ns
    }

    fn flags(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.containall {
            out.push("--containall");
        }
        if self.cleanenv {
            out.push("--cleanenv");
        }
        if self.no_home {
            out.push("--no-home");
        }
        if self.fakeroot {
            out.push("--fakeroot");
        }
        out
    }
}

/// The views of a process under Docker, Apptainer, and Apptainer with
/// options.
#[derive(Clone, Debug)]
pub struct Views {
    options: Options,
}

impl Views {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            options: Options::default(),
        }
    }
}

impl Figure for Views {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let cols = [
            ("Docker", "defaults", 96.0),
            ("Apptainer", "defaults", 197.0),
            ("Apptainer", "your options", 298.0),
        ];
        for (title, sub, x) in cols {
            svg.text((x + 49.0, 14.0), "lf-mid lf-small lf-bold", title);
            svg.text((x + 49.0, 28.0), "lf-mid lf-small lf-muted", sub);
        }
        let plain = Options::default().cells();
        let mine = self.options.cells();
        for (r, row) in ROWS.iter().enumerate() {
            let y = 38.0 + 34.0 * r as f64;
            svg.text((4.0, y + 19.0), "lf-small lf-bold", row);
            for (c, (_, _, x)) in cols.iter().enumerate() {
                let (text, class) = match c {
                    0 => (DOCKER[r], "lf-soft"),
                    1 => (plain[r], "lf-box"),
                    _ => (
                        mine[r],
                        if mine[r] == plain[r] {
                            "lf-box"
                        } else {
                            "lf-c2 lf-flash"
                        },
                    ),
                };
                svg.rect((*x, y, 98.0, 30.0), 3.0, class);
                svg.text((x + 49.0, y + 19.0), "lf-mid lf-small", text);
            }
        }
        let flags = self.options.flags();
        svg.text(
            (4.0, 300.0),
            "lf-small lf-mono",
            &if flags.is_empty() {
                "options: none".to_owned()
            } else {
                format!("options: {}", flags.join(" "))
            },
        );
        svg.text(
            (4.0, 320.0),
            "lf-small",
            &format!(
                "Apptainer's new namespaces: {}.",
                self.options.namespaces().join(", ")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("containall", "--containall", self.options.containall),
            toggle("cleanenv", "--cleanenv", self.options.cleanenv),
            toggle("nohome", "--no-home", self.options.no_home),
            toggle("fakeroot", "--fakeroot", self.options.fakeroot),
        ]
    }

    fn act(&mut self, action: &Action) {
        let o = &mut self.options;
        match action.pressed() {
            Some("containall") => o.containall = !o.containall,
            Some("cleanenv") => o.cleanenv = !o.cleanenv,
            Some("nohome") => o.no_home = !o.no_home,
            Some("fakeroot") => o.fakeroot = !o.fakeroot,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let o = self.options;
        let flags = o.flags();
        let with = if flags.is_empty() {
            "With no options".to_owned()
        } else {
            format!("With {}", flags.join(" "))
        };
        let user = if o.fakeroot {
            "as root, uid 0, which is you outside"
        } else {
            "as you, uid 1000"
        };
        let home = if o.no_home {
            "no home directory mounted"
        } else if o.containall {
            "an empty home in memory"
        } else if o.fakeroot {
            "your home directory at /root"
        } else {
            "your home directory, writable"
        };
        let tmp = if o.containall {
            "an empty /tmp in memory"
        } else {
            "the host's /tmp"
        };
        let env = if o.host_env() {
            "your shell's variables"
        } else {
            "a cleaned environment"
        };
        let pids = if o.containall {
            "its own process tree"
        } else {
            "every process of the host"
        };
        format!(
            "{with}, Apptainer runs you {user}, with {home}, {tmp}, {env}, {pids} and the host's network, in {} new namespaces ({}); Docker by default runs root, with none of the host's directories and its own /tmp, processes and network.",
            o.namespaces().len(),
            o.namespaces().join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let o = self.options;
        all_wanted(goal, |key, want| match key {
            "home" => flag(want, o.host_home()),
            "env" => flag(want, o.host_env()),
            "pid" => flag(want, o.containall),
            "root" => flag(want, o.fakeroot),
            _ => false,
        })
    }
}

// A host driver against an image's CUDA.

/// Driver branches on the slider.
const DRIVERS: [u32; 12] = [525, 535, 550, 560, 570, 575, 580, 590, 595, 610, 615, 620];

/// CUDA releases on the slider: major, minor, and the driver branch it
/// shipped with.
const CUDAS: [(u32, u32, u32); 12] = [
    (12, 0, 525),
    (12, 2, 535),
    (12, 4, 550),
    (12, 6, 560),
    (12, 8, 570),
    (12, 9, 575),
    (13, 0, 580),
    (13, 1, 590),
    (13, 2, 595),
    (13, 3, 610),
    (13, 4, 615),
    (13, 5, 620),
];

/// laptopone's driver branch (595.112.07).
const LAPTOP_DRIVER: u32 = 595;

/// The oldest driver of a CUDA major family under minor version
/// compatibility.
fn family_min(major: u32) -> u32 {
    if major >= 13 { 580 } else { 525 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Runs,
    Minor,
    /// PTX newer than the driver.
    FailsPtx,
    /// The driver is older than the family's minimum.
    FailsOld,
}

impl Outcome {
    fn word(self) -> &'static str {
        match self {
            Self::Runs => "runs",
            Self::Minor => "minor",
            Self::FailsPtx | Self::FailsOld => "fails",
        }
    }
}

/// Whether an image of CUDA release `cuda` (an index of [`CUDAS`]) runs on
/// driver branch `driver`.
fn outcome(driver: u32, cuda: usize, ptx: bool) -> Outcome {
    let (major, _, branch) = CUDAS[cuda];
    if driver >= branch {
        Outcome::Runs
    } else if driver >= family_min(major) {
        if ptx {
            Outcome::FailsPtx
        } else {
            Outcome::Minor
        }
    } else {
        Outcome::FailsOld
    }
}

/// A host's driver and an image's CUDA.
#[derive(Clone, Debug)]
pub struct Gpu {
    driver: usize,
    cuda: usize,
    ptx: bool,
}

impl Gpu {
    /// Starts at laptopone's 595 and a CUDA 13.4 image with compiled
    /// kernels.
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            driver: 8,
            cuda: 10,
            ptx: false,
        }
    }

    fn driver(&self) -> u32 {
        DRIVERS[self.driver]
    }

    fn cuda_name(&self) -> String {
        let (major, minor, _) = CUDAS[self.cuda];
        format!("{major}.{minor}")
    }

    fn now(&self) -> Outcome {
        outcome(self.driver(), self.cuda, self.ptx)
    }

    /// The outcome in two short lines.
    fn said(&self) -> (String, String) {
        let (major, _, branch) = CUDAS[self.cuda];
        match self.now() {
            Outcome::Runs => (
                format!(
                    "Runs: driver {} is at least {branch}, CUDA {}'s own branch.",
                    self.driver(),
                    self.cuda_name()
                ),
                "Every feature of the image's CUDA is there.".to_owned(),
            ),
            Outcome::Minor => (
                "Runs under minor version compatibility, but".to_owned(),
                format!("calls that need driver {branch} fail."),
            ),
            Outcome::FailsPtx => (
                format!(
                    "Fails: PTX from CUDA {} needs driver {branch};",
                    self.cuda_name()
                ),
                "minor version compatibility does not cover PTX.".to_owned(),
            ),
            Outcome::FailsOld => (
                format!(
                    "Fails: CUDA {major}.x needs driver {} or newer;",
                    family_min(major)
                ),
                "forward compatibility is not for GeForce GPUs.".to_owned(),
            ),
        }
    }

    /// The branches on which the image runs fully, and at all.
    fn thresholds(&self) -> (u32, Option<u32>) {
        let full = CUDAS[self.cuda].2;
        let any = DRIVERS.iter().copied().find(|&d| {
            matches!(
                outcome(d, self.cuda, self.ptx),
                Outcome::Runs | Outcome::Minor
            )
        });
        (full, any)
    }
}

impl Figure for Gpu {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.rect((4.0, 6.0, 192.0, 74.0), 4.0, "lf-c1");
        svg.text((12.0, 22.0), "lf-small lf-bold", "Host: the node");
        svg.text(
            (12.0, 40.0),
            "lf-small",
            &format!("driver branch {}", self.driver()),
        );
        svg.text((12.0, 56.0), "lf-small", "kernel module, libcuda.so.1");
        svg.text((12.0, 72.0), "lf-small lf-muted", "bound in by --nv");
        svg.rect((204.0, 6.0, 192.0, 74.0), 4.0, "lf-c2");
        svg.text((212.0, 22.0), "lf-small lf-bold", "Image: the SIF");
        svg.text(
            (212.0, 40.0),
            "lf-small",
            &format!("CUDA {} runtime", self.cuda_name()),
        );
        svg.text(
            (212.0, 56.0),
            "lf-small",
            if self.ptx {
                "kernels as PTX only"
            } else {
                "kernels compiled for the GPU"
            },
        );
        svg.text((212.0, 72.0), "lf-small lf-muted", "libcudart and up");
        let (full, any) = self.thresholds();
        let legend = match any {
            Some(a) if a < full => {
                format!("Below {a}: fails. From {a}: minor compatibility. From {full}: full.")
            }
            Some(_) => format!("Below {full}: fails. From {full}: full."),
            None => "This image runs on none of these branches.".to_owned(),
        };
        svg.text((6.0, 102.0), "lf-small", &legend);
        let step = 32.0;
        for (i, &d) in DRIVERS.iter().enumerate() {
            let x = 8.0 + step * i as f64;
            let class = match outcome(d, self.cuda, self.ptx) {
                Outcome::Runs => "lf-fill-good",
                Outcome::Minor => "lf-fill-warn",
                _ => "lf-fill-bad",
            };
            let chosen = i == self.driver;
            let cell = if chosen {
                format!("{class} lf-chosen")
            } else {
                class.to_owned()
            };
            svg.hit(&format!("drv:{i}"), &format!("Driver branch {d}"), |s| {
                s.rect((x, 112.0, step - 2.0, 30.0), 2.0, &cell);
                s.text(
                    (x + (step - 2.0) / 2.0, 160.0),
                    if chosen {
                        "lf-mid lf-small lf-bold"
                    } else {
                        "lf-mid lf-small"
                    },
                    &d.to_string(),
                );
            });
            if d == LAPTOP_DRIVER {
                svg.text(
                    (x + (step - 2.0) / 2.0, 178.0),
                    "lf-mid lf-tiny lf-muted",
                    "laptopone",
                );
            }
        }
        let cx = 8.0 + step * self.driver as f64 + (step - 2.0) / 2.0;
        svg.arrow((cx, 200.0), (cx, 186.0), "lf-accent-line");
        svg.text((6.0, 220.0), "lf-small lf-muted", "driver branch");
        let (one, two) = self.said();
        let class = match self.now() {
            Outcome::Runs => "lf-small lf-bold lf-good",
            Outcome::Minor => "lf-small lf-bold lf-warn",
            _ => "lf-small lf-bold lf-bad",
        };
        svg.text((6.0, 252.0), class, &one);
        svg.text((6.0, 270.0), "lf-small", &two);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "driver",
                "Host driver branch",
                (0.0, (DRIVERS.len() - 1) as f64, 1.0),
                self.driver as f64,
                self.driver().to_string(),
            ),
            slider(
                "cuda",
                "Image's CUDA",
                (0.0, (CUDAS.len() - 1) as f64, 1.0),
                self.cuda as f64,
                self.cuda_name(),
            ),
            toggle("ptx", "Kernels as PTX only", self.ptx),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("driver") {
            self.driver = stop(v, 0, DRIVERS.len() - 1);
        }
        if let Some(v) = action.set("cuda") {
            self.cuda = stop(v, 0, CUDAS.len() - 1);
        }
        if let Some(i) = action.hit("drv:").and_then(|i| i.parse::<usize>().ok())
            && i < DRIVERS.len()
        {
            self.driver = i;
        }
        if action.pressed() == Some("ptx") {
            self.ptx = !self.ptx;
        }
    }

    fn readout(&self) -> String {
        let (one, two) = self.said();
        format!(
            "A CUDA {} image with {} on driver branch {}: {} {}",
            self.cuda_name(),
            if self.ptx {
                "PTX-only kernels"
            } else {
                "kernels compiled for the GPU"
            },
            self.driver(),
            one,
            two
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "driver" => want.parse::<u32>().is_ok_and(|d| d == self.driver()),
            "cuda" => want == self.cuda_name(),
            "ptx" => flag(want, self.ptx),
            "outcome" => want == self.now().word(),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn add(f: &mut Layers, kind: usize) {
        f.act(&Action::Pick("layer".to_owned(), kind));
        f.act(&press("add"));
    }

    #[test]
    fn the_numbers_of_the_text() {
        // The SIF's parts: the SquashFS object's bytes.
        assert_eq!(38_686_720 - 36_864, 38_649_856);
        // The real image: the docs' removal.
        assert_eq!(PLAIN_TREE_KIB - TRIPS_TREE_KIB, 1908);
        assert_eq!(PLAIN_SIF - TRIPS_SIF, 688_128);
        const { assert!(DOC_KIB >= PLAIN_TREE_KIB - TRIPS_TREE_KIB) };
        // The unpacked trees of 16 tasks, and the slip of counting SIFs.
        assert_eq!(TASKS_PER_NODE * TRIPS_TREE_KIB, 1_746_176);
        assert!((sandbox_mib(16, TRIPS_TREE_KIB) - 1705.25).abs() < 1e-9);
        assert!((copies_mib(16, TRIPS_SIF) - 590.3).abs() < 0.05);
        // The failed run's 107M is about one tree.
        assert_eq!(TRIPS_TREE_KIB / 1024, 106);
    }

    #[test]
    fn the_lesson_holds_its_shape() {
        let lesson = apptainer();
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
        assert_eq!(lesson.questions().count(), 10);
        let mut run = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            match step {
                learn_types::Step::Figure { .. } => {
                    run = 0;
                    assert!(matches!(
                        lesson.steps.get(i + 1),
                        Some(learn_types::Step::Question(_))
                    ));
                }
                learn_types::Step::Question(_) => run = 0,
                _ => {
                    run += 1;
                    assert!(run <= 2, "three text steps at {i}");
                }
            }
        }
    }

    #[test]
    fn layers_flatten_by_the_whiteout_rule() {
        let mut f = Layers::new(&fig("sif-layers"));
        assert_eq!(f.image_mib(), 109);
        assert_eq!(f.sif_mib(), 109);
        assert!(!f.reached("ghost=1") && !f.reached("savedmin=500"));
        // The sifsize question's stack.
        let q = Layers::with_stack(&SIFSIZE_STACK);
        assert_eq!(q.image_mib(), 714);
        assert_eq!(q.sif_mib(), 169);
        assert_eq!(q.saved(), 545);
        assert_eq!(q.sif().len(), 5);
        assert!(q.reached("ghost=1&savedmin=500"));
        let hidden = q.hidden();
        assert_eq!(hidden.len(), 2);
        assert!(hidden.iter().all(|h| h.deleted));
        assert!(q.readout().contains("holds 169 MiB in 5 files"));
        assert!(
            q.readout()
                .contains("/var/lib/apt/lists and /opt/weights.pt")
        );
        assert!(q.draw().contains("In layers only, deleted:"));
        // Built by hand through the controls, the same.
        for k in SIFSIZE_STACK {
            add(&mut f, k);
        }
        assert!(!f.reached("ghost=1"), "not built yet");
        assert!(f.draw().contains("press Build the SIF"));
        f.act(&press("build"));
        assert_eq!(f.sif_mib(), 169);
        assert!(f.reached("ghost=1&savedmin=500&built=1"));
        // Adding a layer makes the SIF out of date.
        add(&mut f, 4);
        assert!(!f.reached("built=1"));
    }

    #[test]
    fn a_deletion_on_the_base_is_a_ghost_and_saves_its_size() {
        let mut f = Layers::new(&fig("sif-layers"));
        add(&mut f, 4);
        f.act(&press("build"));
        assert!(f.reached("ghost=1"));
        assert_eq!(f.saved(), 2);
        assert!(!f.reached("savedmin=500"));
        assert_eq!(f.layer_note(1), "whiteout: /usr/share/doc");
        // Deleting what is not there writes nothing.
        let mut g = Layers::new(&fig("sif-layers"));
        add(&mut g, 3);
        assert_eq!(g.layer_note(1), "nothing to delete, +0 MiB");
        g.act(&press("build"));
        assert!(!g.reached("ghost=1"));
        assert_eq!(g.saved(), 0);
    }

    #[test]
    fn an_overwrite_saves_without_a_ghost() {
        let mut f = Layers::new(&fig("sif-layers"));
        add(&mut f, 2);
        add(&mut f, 2);
        f.act(&press("build"));
        assert_eq!(f.image_mib(), 1109);
        assert_eq!(f.sif_mib(), 609);
        assert!(f.reached("savedmin=500"));
        assert!(!f.reached("ghost=1"));
        assert_eq!(
            f.hidden(),
            vec![Hidden {
                path: "/opt/weights.pt",
                mib: 500,
                deleted: false
            }]
        );
        assert!(f.draw().contains("In layers only, overwritten:"));
        // COPY, rm, COPY: the first copy was deleted, the second is live.
        let mut g = Layers::new(&fig("sif-layers"));
        for k in [2, 3, 2] {
            add(&mut g, k);
        }
        g.act(&press("build"));
        assert_eq!(g.sif_mib(), 609);
        assert_eq!(g.saved(), 500);
        assert!(!g.ghost());
        assert_eq!(g.hidden().len(), 1);
        assert!(g.hidden()[0].deleted);
    }

    #[test]
    fn the_layer_stack_has_a_ceiling() {
        let mut f = Layers::new(&fig("sif-layers"));
        for _ in 0..7 {
            add(&mut f, 0);
        }
        assert_eq!(f.stack.len(), MAX_LAYERS);
        assert!(f.controls().iter().any(|c| matches!(
            c,
            Control::Button {
                id: "add",
                enabled: false,
                ..
            }
        )));
        // Installing twice: the second copy overwrites both files.
        f.act(&press("build"));
        assert_eq!(f.sif_mib(), 109 + 105);
        assert_eq!(f.hidden().len(), 8);
        f.act(&press("reset"));
        assert!(f.stack.is_empty() && !f.built);
    }

    #[test]
    fn views_follow_the_laptop_runs() {
        let mut f = Views::new(&fig("sif-ns"));
        assert!(!f.reached("home=0&env=0"));
        assert!(f.reached("home=1&env=1&pid=0&root=0"));
        let c = Options::default().cells();
        assert_eq!(c[0], "you, uid 1000");
        assert_eq!(c[4], "all the host's");
        assert_eq!(Options::default().namespaces(), vec!["mount", "user"]);
        // --containall alone.
        f.act(&press("containall"));
        assert!(f.reached("home=0&env=0&pid=1"));
        let c = f.options.cells();
        assert_eq!(c[1], "empty (memory)");
        assert_eq!(c[2], "empty (memory)");
        assert_eq!(c[5], "host's");
        assert!(
            f.readout()
                .contains("4 new namespaces (mount, user, PID, IPC)")
        );
        // --no-home with --cleanenv, without --containall.
        f.act(&press("containall"));
        f.act(&press("cleanenv"));
        assert!(!f.reached("home=0&env=0"), "--cleanenv keeps the home");
        f.act(&press("nohome"));
        assert!(f.reached("home=0&env=0&pid=0"));
        assert_eq!(f.options.cells()[2], "host's /tmp");
        // --no-home alone keeps the variables.
        f.act(&press("cleanenv"));
        assert!(f.reached("home=0&env=1"));
        // --fakeroot: root inside, home at /root, files still read-only.
        f.act(&press("nohome"));
        f.act(&press("fakeroot"));
        let c = f.options.cells();
        assert_eq!(c[0], "uid 0 = you");
        assert_eq!(c[1], "yours, at /root");
        assert_eq!(c[6], "read-only");
        assert!(f.reached("root=1&home=1"));
        assert!(f.draw().contains("options: --fakeroot"));
        // Every cell fits its box: at most 15 characters.
        for o in [Options::default(), f.options] {
            assert!(o.cells().iter().all(|t| t.chars().count() <= 15));
        }
        assert!(DOCKER.iter().all(|t| t.chars().count() <= 15));
    }

    #[test]
    fn cuda_follows_nvidias_rules() {
        let i = |name: &str| {
            CUDAS
                .iter()
                .position(|&(a, b, _)| format!("{a}.{b}") == name)
                .unwrap()
        };
        // 13.2 compiled: fails below 580, minor at 580 and 590, runs from 595.
        assert_eq!(outcome(575, i("13.2"), false), Outcome::FailsOld);
        assert_eq!(outcome(580, i("13.2"), false), Outcome::Minor);
        assert_eq!(outcome(590, i("13.2"), false), Outcome::Minor);
        assert_eq!(outcome(595, i("13.2"), false), Outcome::Runs);
        // As PTX, nothing below its own branch.
        assert_eq!(outcome(590, i("13.2"), true), Outcome::FailsPtx);
        assert_eq!(outcome(595, i("13.2"), true), Outcome::Runs);
        // laptopone's 595: 13.0 to 13.2 fully, 13.3 to 13.5 under minor.
        for name in ["13.0", "13.1", "13.2"] {
            assert_eq!(outcome(LAPTOP_DRIVER, i(name), false), Outcome::Runs);
        }
        for name in ["13.3", "13.4", "13.5"] {
            assert_eq!(outcome(LAPTOP_DRIVER, i(name), false), Outcome::Minor);
        }
        // Every 12.x runs on a 13.x driver; 12.8 on 550 is minor.
        assert!(
            CUDAS
                .iter()
                .enumerate()
                .filter(|(_, c)| c.0 == 12)
                .all(|(n, _)| outcome(580, n, true) == Outcome::Runs)
        );
        assert_eq!(outcome(550, i("12.8"), false), Outcome::Minor);
    }

    #[test]
    fn the_oldest_driver_goal() {
        let mut f = Gpu::new(&fig("sif-gpu"));
        assert_eq!(f.driver(), 595);
        assert_eq!(f.cuda_name(), "13.4");
        assert_eq!(f.now(), Outcome::Minor);
        let goal = "cuda=13.2&ptx=0&driver=580";
        assert!(!f.reached(goal));
        f.act(&Action::Set("cuda".to_owned(), 8.0));
        assert_eq!(f.thresholds(), (595, Some(580)));
        assert!(
            f.draw()
                .contains("Below 580: fails. From 580: minor compatibility. From 595: full.")
        );
        f.act(&Action::Hit("drv:6".to_owned()));
        assert!(f.reached(goal));
        assert!(f.reached("outcome=minor"));
        assert!(
            f.readout()
                .contains("Runs under minor version compatibility")
        );
        // One branch older fails.
        f.act(&Action::Set("driver".to_owned(), 5.0));
        assert!(f.reached("outcome=fails"));
        assert!(f.readout().contains("CUDA 13.x needs driver 580 or newer"));
        // PTX: only from 595.
        f.act(&press("ptx"));
        assert_eq!(f.thresholds(), (595, Some(595)));
        f.act(&Action::Set("driver".to_owned(), 7.0));
        assert!(f.readout().contains("PTX from CUDA 13.2 needs driver 595"));
        assert!(f.draw().contains("laptopone"));
    }
}
