# The schedulers lab

The material of the lab "Slurm on your own laptops" in the course
"Schedulers: Slurm and Kubernetes". Read each file before you use it.

The configuration files are those of the course's own three-laptop cluster
(Slurm 25.11.2 from Ubuntu 26.04's packages), with every value commented.
Replace the node lines with what `slurmd -C` prints on your machines. The
job scripts and programs were run on that cluster on 10 December 2026, as
the ordinary user `learn`, which exists with the same uid on all three.

| File | What it is |
| --- | --- |
| `slurm.conf` | The cluster: controller, nodes, one partition `lab`, cgroups, backfill, multifactor priority, accounting through slurmdbd. The same file on every machine. |
| `cgroup.conf` | What slurmd constrains: cores, memory, devices, and swap (none allowed). The same file on every node. |
| `gres.conf` | Which device file is each laptop's GPU; commented lines give the typed GPUs and shards of the GPU task. On the two GPU laptops only. |
| `slurmdbd.conf` | The accounting daemon, on the controller only. Install it as it is, owned by `slurm`, mode 600, then put your own database password into the installed copy, not this one (task 3); no `#` in it. |
| `munge-key.sh` | Copies the controller's MUNGE key to the machines you name, keeping each one's first key as `munge.key.before-lab` and never overwriting that copy (it stops for a machine where the copy cannot be made), and prints a checksum from each so that you can see they are the same. Needs ssh and sudo without a password on the others: remove that sudo rule afterwards (task 2). Not run by the course: its cluster's key was set up by hand. |
| `hello.sh` | A batch job on three nodes: one `srun` step on all of them, one on the first. |
| `array.sh` | A job array of six tasks, two at a time, each sleeping 20 s. |
| `oom.sh` | A batch job that asks for 50 MB and runs `hog.py 200`. |
| `hog.py` | Takes memory 10 MiB at a time up to 200 MiB at most, touching every page, then prints the job cgroup's `memory.max`, `memory.events`, `memory.peak` and swap counters. Python 3 standard library. |
| `threads.py` | Starts up to 16 busy processes for up to 10 s, then prints the CPUs the job allowed, the CPUs each process ran on, and the CPU time they got. Python 3 standard library. |

Every job here names a short time limit and a small memory request. Put the
scripts in a folder that exists, with the same path, on every node (a batch
job's output file is written on the job's first node).
