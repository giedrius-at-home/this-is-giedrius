# The learner's machines, as they are (checked 9 December 2026)

This file overrides every assignments file where they differ: older text
calls the machines `tp`, `acer5`, `acer7` or "the ThinkPad and two Acers"
and assumes an Nvidia GPU on each. That is wrong.

| Name | CPU | Memory | Disk | GPU | Wired |
|---|---|---|---|---|---|
| `laptopone` | AMD Ryzen 7 5700U, 8 cores, 16 threads | 16 GB (Slurm: 14 000 MB) | 512 GB NVMe | Nvidia RTX 3050 Ti, 4 GB | 10.42.0.2 |
| `laptoptwo` | Intel i5-8265U, 4 cores, 8 threads | 8 GB (6 500 MB) | 256 GB SATA SSD | Nvidia MX150, 2 GB | 10.42.0.1 |
| `laptopthree` | Intel i7-10510U, 4 cores, 8 threads | 32 GB (28 000 MB) | 512 GB NVMe | none | not plugged in |

- All three: x86_64, Ubuntu 26.04.1 LTS, kernel 7.0.0-48, on one Wi-Fi
  network (weak: keep runs short). `laptopone` and `laptoptwo` are also
  joined by one Ethernet cable (10.42.0.0/24); use that pair for
  anything that needs a steady link, such as soft RoCE.
- Installed from Ubuntu's packages: Slurm 25.11.2 (the lessons are
  written against 26.11: say which version an output is from), MUNGE
  0.5.16, Open MPI 5.0.10, Apptainer 1.4.5, rdma-core 61.0, perftest,
  hwloc, numactl; MariaDB and slurmdbd on `laptopthree` only.
- The Slurm cluster `homelab`: controller and slurmdbd on `laptopthree`;
  all three are nodes in partition `lab`; `Gres=gpu:1` on the first two;
  `SlurmdTimeout=300`, `MessageTimeout=10`, `ReturnToService=1`;
  account `lab`; a shared user `learn` (uid 2000) exists on all three.
- So a lab may ask for at most 2 GPUs in total, of 4 GB and 2 GB; a
  GPU-memory exercise must fit in 2 GB or name `laptopone`. A lab step
  that needs a GPU on every node, more than 4 GB, real InfiniBand, a
  BMC or a rack stays written and flagged NOT RUN.
- Real output from runs on these machines is collected for writers in
  the session's brief folder (`laptop-runs.md`); quote it with the
  machine and the date.
