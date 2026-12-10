//! The lab: Slurm on your own laptops.
//!
//! Its material is under `learn/labs/schedulers`: the cluster's four
//! configuration files with every value commented (`slurm.conf`,
//! `cgroup.conf`, `gres.conf`, `slurmdbd.conf`), a script that gives every
//! machine one MUNGE key (`munge-key.sh`), three job scripts (`hello.sh`,
//! `array.sh`, `oom.sh`) and two Python programs, the standard library only,
//! that take memory and CPU inside a job and print what the cgroup allowed
//! (`hog.py`, `threads.py`).
//!
//! The course's cluster is three laptops with Ubuntu 26.04's packages:
//! Slurm 25.11.2, MUNGE 0.5.16 and MariaDB 11.8.6. It was installed before
//! this lab was written, so the install tasks (1 to 4) and the last task,
//! taking it down, were not run: they are written from Slurm's 25.11
//! documentation (the archive pages quickstart_admin, accounting, gres,
//! slurm.conf, slurmdbd.conf, cgroup.conf, sacctmgr, faq) and the MUNGE
//! 0.5.16 man pages and source, and quote the installed cluster's real
//! output, read without changing anything. Tasks 5 to 11 were run on that
//! cluster on 10 December 2026 (Run 36 of the laptop runs), with changes to
//! `slurm.conf` and `gres.conf` that were undone at the end. Where the 26.11
//! documentation the lessons cite differs, the task says so. When usage is
//! charged comes from the source at the tags `slurm-25-11-2-1` and
//! `slurm-26-11-0-1` (`acct_policy.c`, `priority_multifactor.c`). The tests
//! check the structure, recompute the quoted arithmetic, and check that no
//! identifier of the laptops is shown.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    Lesson::new("schedulers", "lab", "Slurm on your own laptops", 90)
    .lab()
    .summary("Build a Slurm cluster on three machines with MUNGE, slurmdbd and MariaDB, then run jobs across it, hold them to their cores and memory, schedule GPUs whole and as shards, find out when usage is charged and how Fair Tree ranks two accounts, watch backfill start a short job, stop a node's daemon and the accounting daemon, and take it all down.")
    .text(
        r#"*Containers on a cluster: Apptainer* ended: "Next: the lab, Slurm on your own laptops." This is that lab: the course's Slurm built on three machines of your own, then used, measured and broken, with a prediction before each task that tests one.

You need three Linux machines on one network that reach each other by name, sudo on each, and an ordinary user with the same name and uid on all three; the lab's is `learn`, uid 2000. One machine runs the controller, the accounting daemon and its database, and a node as well; the other two are nodes. If two of them have an NVIDIA GPU, task 7 uses it. Only one machine? Task 1 says how to emulate three nodes on it.

The course's cluster is laptopthree (8 CPUs, 32 GB, no GPU: the controller, slurmdbd, MariaDB, and a node), laptopone (16 CPUs, 16 GB, an RTX 3050 Ti with 4 GB) and laptoptwo (8 CPUs, 8 GB, an MX150 with 2 GB), all with Ubuntu 26.04 and its own packages: Slurm 25.11.2, MUNGE 0.5.16, MariaDB 11.8.6. The lessons cite Slurm's 26.11 documentation; where 25.11 differs, the task says so.

**Tasks 1 to 4 were not run as an installation**, and neither was task 12, taking it down. The course's cluster had been installed before this lab was written, and was not installed again for it. Those tasks are written from Slurm's 25.11 documentation and the MUNGE man pages, and quote the installed cluster's real output, read without changing anything. Your first run of them is their test. **Tasks 5 to 11 were run** on that cluster on 10 December 2026, as `learn`, from a work folder with the lab's material in it, with the configuration changes they describe made on all three machines and undone afterwards. Their output is quoted as it came, cut where you see `...`; tailnet addresses and GPU UUIDs show as `(removed)`, and one user name, an account on one of the laptops, shows as `other`. laptopthree's fan was reading 0 rpm, so the course's computing jobs name laptopone or laptoptwo with `-w`; on your cluster any node will do."#,
    )
    .task(
        r##"**Task 1, not run as an install: the plan and the packages.** Each machine must reach the others by the names you will put in `slurm.conf`, keep the same time, and know `learn` by the same uid. On each machine:

```bash
getent hosts laptopone laptoptwo laptopthree
```

You should see one address for each name, and the same three on every machine. If a name is missing, add it to `/etc/hosts` on every machine, or give each node line in `slurm.conf` a `NodeAddr=` and the controller its address in `SlurmctldHost=laptopthree(address)`. On Ubuntu, `/etc/hosts` maps the machine's own name to `127.0.1.1` (laptopthree's has `127.0.1.1 laptopthree`), which is why the course's own `slurm.conf` names each node's address, its tailnet address. The material's `slurm.conf` has those lines commented out, with placeholder addresses to replace with yours.

```bash
timedatectl show -p NTPSynchronized
```

`NTPSynchronized=yes` on each. MUNGE refuses credentials from a clock that is more than five minutes off (the next question).

```bash
id learn
```

laptopthree printed `uid=2000(learn) gid=2000(learn) groups=2000(learn)`, and so must the others: a job runs on a node as the uid the controller sends. If the uid differs, stop and make it the same before going on.

**What installing does, before you do it.** `munge` makes a key in `/etc/munge/munge.key` if there is none, and starts `munged`: every machine then has a key of its own, different from the others', until task 2. `slurm-wlm` depends on `slurmd`, `slurmctld` and `slurm-client`, so every machine gets all three daemons, and their units are enabled (`enabled; preset: enabled` on the course's machines). `slurmctld.service` has `ConditionPathExists=/etc/slurm/slurm.conf`, so it does not start until a `slurm.conf` exists; `slurmd.service` has that line commented out (`#ConditionPathExists=/etc/slurm/slurm.conf`), so slurmd starts at once and fails for want of a configuration, which does no harm (both lines read in the units' files on the course's machines; not in its run record). `mariadb-server` starts MariaDB, listening only on `127.0.0.1` (Ubuntu's packaging puts `bind-address = 127.0.0.1` in `50-server.cnf`; from the packaging, not in the course's run record). The packages also make the system users `slurm` and `munge`, and the directories `/etc/munge`, `/var/lib/munge`, `/var/log/munge`, `/var/log/slurm` and `/var/lib/slurm`. From then on slurmd starts at every boot, and slurmctld too once a `slurm.conf` exists, listening on all interfaces, slurmctld on port 6817 and slurmd on 6818: a laptop that leaves your network takes them with it (the users, directories and ports are from the packaging and the documentation, not checked on the course's machines). The packages pull in many plugins; one of them is AMD's GPU library, which explains a line you will see below. Task 12 undoes all of this.

**Before installing, record what is there and what apt would do.** On every machine, the packages of these names you have now:

```bash
dpkg -l | grep -E 'slurm|munge|mariadb|mysql' > ~/before-lab-packages.txt
```

Keep the file until task 12: it is how you will know which packages the lab added and may remove. An empty file means none were there. Then ask apt what the install would do, without doing it:

```bash
sudo apt-get install --simulate slurm-wlm munge
```

On the controller, `sudo apt-get install --simulate slurm-wlm slurmdbd munge mariadb-server`. `Inst` lines are what it would add; if it would remove or replace any package (a `Remv` line), stop and find out why before going on. The course did not run the record or the simulation: its packages were installed before the lab. On laptopone and laptoptwo:

```bash
sudo apt install slurm-wlm munge
```

On laptopthree, the controller:

```bash
sudo apt install slurm-wlm slurmdbd munge mariadb-server
```

Then ask each machine what it has:

```bash
slurmd -C
```

laptopthree printed:

```
Exception caught: rsmi_init.
NodeName=laptopthree CPUs=8 Boards=1 SocketsPerBoard=1 CoresPerSocket=4 ThreadsPerCore=2 RealMemory=31749
UpTime=0-10:53:41
```

The first line comes from that AMD library on a machine with no AMD GPU, and nothing failed after it. The second is the node line `slurm.conf` wants. `RealMemory` is in MB; the course's `slurm.conf` gives laptopthree 28000 of its 31749, laptopone 14000 of 15313 and laptoptwo 6500 of 7784, to leave room for the system (and on laptopthree the database). Set it too high and the node is drained: `gres.html`, "Nodes which are found to have fewer resources than configured will be placed in a DRAIN state."

**Only one machine.** Slurm can emulate several nodes on one host. The FAQ ("Can Slurm emulate a larger cluster?") gives two ways and calls one `slurmd` per emulated node "the best method for most conditions"; this lab chooses it, not containers. It needs Slurm built with `--enable-multiple-slurmd`, and Ubuntu's package is: the course's `scontrol show config` prints `MULTIPLE_SLURMD = yes`. In `slurm.conf`, name the nodes and give each its own port: `NodeName=node[1-3] NodeHostname=yourhost NodeAddr=127.0.0.1 Port=[6001-6003] CPUs=2 RealMemory=2000`, with `%n` in `SlurmdLogFile`, `SlurmdPidFile` and `SlurmdSpoolDir` (each "replaced with the Slurm node name"): `SlurmdPidFile=/run/slurm/slurmd-%n.pid`, after `sudo install -d -m 755 /run/slurm`, made again after each reboot because `/run` is in memory. Stop the packaged slurmd first, `sudo systemctl disable --now slurmd`: it would run as the machine's own name, which is no node of this cluster. Then start each with its name, `sudo slurmd -N node1`. MUNGE then has one key on one clock, so task 2's test is trivial, and what one machine cannot show is a node that really disappears: stopping one slurmd in task 11 still works, but the network, the clocks and the GPUs are shared. The "nodes" share the machine's CPUs and memory, so the timings the course quotes mean nothing there. Tasks 2, 6, 7 and 11 say what changes, under **One machine (not run).** None of this was run."##,
    )
    .choice(
        "munge",
        "MUNGE's credentials carry the time they were made, and live 300 s (the TTL). `unmunge` checks the decoding machine's clock against them; `munged` allows a clock skew equal to the TTL by default. laptoptwo's clock runs 10 minutes fast. A credential made on laptoptwo is decoded at once on laptopthree. What does `unmunge` print as its status?",
        &[
            "Rewound credential (16)",
            "Expired credential (15)",
            "Invalid credential (14)",
            "Success (0): 600 s is within the TTL plus the skew",
        ],
        0,
        "MUNGE 0.5.16's `dec.c` sets `skew = (conf->got_clock_skew) ? m->ttl : 1`, then `tmin = m->time0 - skew` and `tmax = m->time0 + m->ttl`: a decode time before `tmin` is `EMUNGE_CRED_REWOUND`, after `tmax` is `EMUNGE_CRED_EXPIRED`. The credential says T + 600 and laptopthree reads T, which is before T + 600 − 300: rewound, a credential from the future. The other way round, made on laptopthree and decoded on laptoptwo, the decode time T + 600 is after T + 300: expired. Invalid is a different key: the credential's MAC does not check.\n\nSlurm signs every message with MUNGE (`AuthType=auth/munge`), so a node whose clock or key is wrong cannot talk to the controller at all, whatever its slurmd says in its log.",
    )
    .task(
        r##"**Task 2, not run as an install: one MUNGE key everywhere.** Every machine must hold the same key, owned by `munge`, readable by no one else. laptopthree's:

```
-rw------- 1 munge munge 128 Dec  9 22:27 /etc/munge/munge.key
```

After installing, compare them. On each:

```bash
sudo md5sum /etc/munge/munge.key
```

You should see three different sums: each package made its own key. The sum is of a secret: compare it, and paste it nowhere.

**Before you run `munge-key.sh`.** It runs on the controller and copies the controller's key to the machines you name over ssh, so each must let you in by key and run `sudo` without a password. It keeps each machine's first key as `munge.key.before-lab` and never overwrites that copy: a second run leaves it alone, and a machine where the copy cannot be made gets no new key. It then installs the new key with owner `munge` and mode 600, and restarts `munged`. If a machine already runs jobs, they lose MUNGE until its key matches again.

If `sudo` asks you for a password on a node, give yourself a rule for the time of the script, in a file of its own, on that node:

```bash
sudo visudo -f /etc/sudoers.d/lab-munge-key
```

with the one line `yourname ALL=(ALL) NOPASSWD: ALL`, your user name in place of `yourname`; `visudo` checks the line before it saves it. The course's machines did not need it, and this was not run. On laptopthree:

```bash
sh munge-key.sh laptopone laptoptwo
```

You should see `here:` and one line per machine, all with the same sum. Then make a credential on the controller and decode it on a node:

```bash
munge -n | ssh laptopone unmunge
```

`STATUS: Success (0)`. laptopthree decoding its own:

```
STATUS:          Success (0)
ENCODE_HOST:     laptopthree (127.0.1.1)
ENCODE_TIME:     2026-12-10 08:53:47 +0100 (1796889227)
DECODE_TIME:     2026-12-10 08:53:47 +0100 (1796889227)
TTL:             300
CIPHER:          aes128 (4)
MAC:             sha256 (5)
...
```

If a node prints `Invalid credential (14)`, its key differs: run the script again for it. `Expired` or `Rewound` is its clock: fix NTP, do not raise the TTL. When every node decodes, remove the rule on each node you gave one:

```bash
sudo rm /etc/sudoers.d/lab-munge-key
```

**One machine (not run).** Skip `munge-key.sh`: there is one key already. Test with `munge -n | unmunge`.

**Break it safely (not run).** A credential is good for one decode within its TTL. Make one and keep it:

```bash
munge -n > cred.txt
```

Decode it twice, at once:

```bash
unmunge < cred.txt; unmunge < cred.txt
```

The first should succeed and the second print `Replayed credential (17)`. Wait six minutes and decode it again: `Expired credential (15)`, the question's clock skew without touching a clock. Then `rm cred.txt`. The course did not run this, because the cluster's MUNGE was not the lab's to change; changing a key or a clock on a running cluster stops every message to and from that machine."##,
    )
    .task(
        r##"**Task 3, not run as an install: the configuration and the database.** The material holds the course's four files, every line commented. Replace the node lines of `slurm.conf` with your `slurmd -C` lines, lower `RealMemory`, and keep the file the same on every machine. Two directories the files name are not made by the packages: on the course's cluster, `/var/log/slurm` belongs to the packages and `/var/spool/slurmctld` to none (`dpkg -S` found no package for it, a reading on the course's machine that is not in its run record). On laptopthree:

```bash
sudo install -d -o slurm -g slurm -m 755 /var/spool/slurmctld
```

On every machine:

```bash
sudo install -b -m 644 slurm.conf cgroup.conf /etc/slurm/
```

`-b` keeps a file already there as `slurm.conf~` (and `cgroup.conf~`), so a configuration of yours is not lost; `sudo mv` puts it back. Checked with Ubuntu 26.04's `install` on the course's build server, not on the laptops.

On the two GPU machines only:

```bash
sudo install -b -m 644 gres.conf /etc/slurm/
```

```bash
md5sum /etc/slurm/slurm.conf
```

The same sum on all three. The course's cluster: `6d41a780bec4c29c80f9c9295f2206bc` on each. A node whose file differs logs a mismatch and may disagree with the controller about what it has.

**The database.** `accounting.html` (25.11) gives the grant. Choose a password without `#`: slurmdbd.conf(5), under `StoragePass`, "The '#' character is not permitted in a password." Type it at MariaDB's prompt, not on a command line, where your shell's history would keep it:

```bash
sudo mariadb
```

and at the prompt, with your password in place of `CHANGE-ME`, then `exit`:

```
create user 'slurm'@'localhost' identified by 'CHANGE-ME';
grant all on slurm_acct_db.* TO 'slurm'@'localhost';
```

The 26.11 page adds a setting the 25.11 page does not have: with MariaDB 11.6.2 and later `innodb_snapshot_isolation` is `ON` by default, and "If it is ON, a locking read or a write to a row fails with the ER_CHECKREAD error when a different transaction changes that row. MariaDB then rolls back the whole transaction. The slurmdbd cannot recover from this failure and stops." Its fix is `innodb_snapshot_isolation=OFF` under `[mariadbd]` in a file of `/etc/mysql/mariadb.conf.d/`, then `sudo systemctl restart mariadb`. By that page the course's MariaDB 11.8.6 has it `ON` (from the documentation; the course's own reading of it is not in its run record), and it was not changed for this lab; on yours, set it.

```bash
sudo install -b -o slurm -g slurm -m 600 slurmdbd.conf /etc/slurm/
```

Now put the password into the installed copy, which only `slurm` and root can read, and not into the work folder's, which anyone can:

```bash
sudo -e /etc/slurm/slurmdbd.conf
```

```bash
sudo systemctl restart slurmdbd
```

```bash
sudo tail -n 3 /var/log/slurm/slurmdbd.log
```

The course's, after a restart in task 11:

```
[2026-12-10T09:25:16.847] accounting_storage/as_mysql: _check_mysql_concat_is_sane: MySQL server version is: 11.8.6-MariaDB-5ubuntu0.1 from Ubuntu
[2026-12-10T09:25:16.848] error: Database settings not recommended values: innodb_buffer_pool_size innodb_lock_wait_timeout
[2026-12-10T09:25:16.888] slurmdbd version 25.11.2 started
```

The `error` is advice (the page suggests a larger buffer pool and `innodb_lock_wait_timeout=900`), and slurmdbd runs. Just before it, the course's log also had ``error: Unable to open pidfile `/run/slurmdbd.pid': Permission denied``: the unit runs slurmdbd as `slurm` and makes `/run/slurmdbd` for it, so the material's `slurmdbd.conf` puts the file there. If you see `Access denied for user 'slurm'@'localhost'`, the two passwords differ."##,
    )
    .task(
        r##"**Task 4, not run as an install: the daemons and the accounts.** Order matters: slurmdbd first (task 3), then the controller, then the nodes. On laptopthree:

```bash
sudo systemctl restart slurmctld
```

On every machine:

```bash
sudo systemctl restart slurmd
```

On laptopone and laptoptwo, the controller's unit came with the package and is enabled; now that `slurm.conf` exists it would start at the next boot. It has no business there:

```bash
sudo systemctl disable slurmctld
```

```bash
systemctl status --no-pager -n 3 slurmctld slurmdbd
```

The course's laptopthree, from a status of all five of its units, cut:

```
● slurmctld.service - Slurm controller daemon
     Loaded: loaded (/usr/lib/systemd/system/slurmctld.service; enabled; preset: enabled)
     Active: active (running) since Wed 2026-12-09 22:44:37 CET; 10h ago
...
● slurmdbd.service - Slurm DBD accounting daemon
     Loaded: loaded (/usr/lib/systemd/system/slurmdbd.service; enabled; preset: enabled)
     Active: active (running) since Wed 2026-12-09 22:44:30 CET; 10h ago
...
```

```bash
sinfo -N -o "%N %c %m %G %T %E"
```

```
NODELIST CPUS MEMORY GRES STATE REASON
laptopone 16 14000 gpu:1 idle none
laptopthree 8 28000 (null) idle none
laptoptwo 8 6500 gpu:1 idle none
```

A node `down` or `drained` gives its reason in the last column: a memory or CPU count above what slurmd found, a GPU the node did not report, or a node that never answered (its slurmd, its key or the firewall: slurmctld listens on 6817, slurmd on 6818, slurmdbd on 6819).

**The accounts.** slurmctld registers the cluster with slurmdbd under `ClusterName`; check it is there, and add it if not (`accounting.html`: "If the cluster isn't there, add it", with `sacctmgr add cluster`):

```bash
sacctmgr show cluster format=Cluster,ControlPort
```

Then one account and its users. `-i` answers sacctmgr's question for you:

```bash
sudo sacctmgr -i add account lab Description=lab Organization=home
```

```bash
sudo sacctmgr -i add user learn account=lab
```

```bash
sacctmgr show assoc format=Cluster,Account,User,Partition,Share,QOS,ID
```

The course's:

```
   Cluster    Account       User  Partition     Share                  QOS     ID
---------- ---------- ---------- ---------- --------- -------------------- ------
   homelab       root                               1               normal      1
   homelab       root       root                    1               normal      2
   homelab        lab                               1               normal      3
   homelab        lab      learn                    1               normal      5
   homelab        lab      other                    1               normal      4
```

Each line is an **association**: a user in an account on a cluster, the thing shares, usage and limits hang on. `root` is made by slurmdbd."##,
    )
    .number(
        "cpus",
        "`hello.sh` asks for three nodes, one task on each and nothing else: `--ntasks-per-node=1`, one CPU per task by default. The nodes have two hardware threads per core, and `SelectTypeParameters=CR_Core_Memory`. How many CPUs does the job get in all?",
        6.0,
        "CPUs",
        "6. With `CR_Core_Memory` the core is the smallest thing a job is given, and Slurm counts each hardware thread as a CPU, so one task's one CPU takes a whole core, two CPUs: `ReqTRES=cpu=3` became `AllocTRES=cpu=6`. The batch step and a one-task step run on one node with that node's two, and `SLURM_CPUS_ON_NODE` says 2. With `CR_CPU_Memory` (or `CR_Core_Memory` on nodes without hyperthreads) it would be 3.",
    )
    .task(
        r##"**Task 5: three nodes, an array, dependencies.** The rest of the lab runs as `learn`, from a folder with the lab's material in it that exists at the same path on every machine, here `~/learn-infra/schlab`. There is no shared filesystem: each job's output lands in that folder on the node where its batch script ran.

```bash
sbatch hello.sh
```

`Submitted batch job 24`. Read what it was given, with your job's number:

```bash
scontrol show job 24
```

```
JobId=24 JobName=hello
...
   NodeList=laptopone,laptopthree,laptoptwo
   BatchHost=laptopone
   NumNodes=3 NumCPUs=6 NumTasks=3 CPUs/Task=1 ReqB:S:C:T=0:0:*:*
   ReqTRES=cpu=3,mem=300M,node=3,billing=3
   AllocTRES=cpu=6,mem=300M,node=3,billing=6
...
```

The batch script ran on laptopone, so its output is there. On laptopone:

```bash
cat hello-24.out
```

```
batch script on laptopone, job 24, nodes laptopone,laptopthree,laptoptwo
laptoptwo
laptopone
laptopthree
step 1 on laptopone, 2 CPUs
```

`srun hostname` ran one task on each node, in whatever order they answered; the second `srun` was step 1, on one node. Each step is a line in accounting:

```bash
sacct -j 24 -o JobID,JobName,State,ExitCode,AllocCPUS,NodeList%30
```

```
JobID           JobName      State ExitCode  AllocCPUS                       NodeList
------------ ---------- ---------- -------- ---------- ------------------------------
24                hello  COMPLETED      0:0          6 laptopone,laptopthree,laptopt+
24.batch          batch  COMPLETED      0:0          2                      laptopone
24.0           hostname  COMPLETED      0:0          6 laptopone,laptopthree,laptopt+
24.1               bash  COMPLETED      0:0          2                      laptopone
```

Now an array of six 20-second tasks, two at a time, a job that waits for all of it, a job that fails, and a job that waits for the failure. The course ran them within a few seconds, from one script; `--parsable` prints the job id alone:

```bash
A=$(sbatch --parsable array.sh)
```

```bash
sbatch --dependency=afterok:$A --mem=50M --time=00:01:00 --output=after-%j.out --wrap 'echo after the array'
```

```bash
F=$(sbatch --parsable --mem=50M --time=00:01:00 --output=fails-%j.out --wrap 'exit 3')
```

```bash
sbatch --dependency=afterok:$F --mem=50M --time=00:01:00 --output=never-%j.out --wrap 'echo never'
```

```bash
squeue -u learn
```

```
             JOBID PARTITION     NAME     USER ST       TIME  NODES NODELIST(REASON)
                30       lab     wrap    learn PD       0:00      1 (DependencyNeverSatisfied)
        25_[3-6%2]       lab     days    learn PD       0:00      1 (JobArrayTaskLimit)
                26       lab     wrap    learn PD       0:00      1 (Dependency)
              25_1       lab     days    learn  R       0:06      1 laptopthree
              25_2       lab     days    learn  R       0:06      1 laptopthree
```

The reasons are *A job, a queue, a partition*'s: the throttle `%2` holds tasks 3 to 6 as one line; 26 waits for the array; 30's job 27 ended `FAILED 3:0`, so `afterok` can never be met, and 30 waits for ever. A minute later all six tasks and 26 had run, and 30 was still there:

```bash
scancel 30
```

The array's task outputs, on laptopthree, show how tasks are numbered:

```
task 1 of array 25, job 28, on laptopthree
...
task 5 of array 25, job 33, on laptopthree
task 6 of array 25, job 25, on laptopthree
```

Each task is a job with an id of its own, and the last one takes the array's. If a job of yours stays `PD` with `(Resources)` when nodes are idle, compare what it asked for with `sinfo`'s columns."##,
    )
    .choice(
        "swap",
        "As the course ran it, on its laptopone: `oom.sh` asks for 50 MB and runs `hog.py 200`, which takes 200 MiB and touches every page. The node's `cgroup.conf` has `ConstrainRAMSpace=yes` and no `ConstrainSwapSpace` line (unlike the material's), and the node has a 4 GB swap file (`swapon --show` lists it). What happens?",
        &[
            "The job runs to the end: about 50 MiB stays in RAM and the rest goes to swap",
            "The kernel kills Python at 50 MiB and the job ends OUT_OF_MEMORY",
            "Slurm cancels the job when its MaxRSS passes 50 MB",
            "Python gets a MemoryError at 50 MiB and exits with an error",
        ],
        0,
        "`ConstrainRAMSpace` sets `memory.max`, a limit on RAM. `ConstrainSwapSpace` is off by default, so `memory.swap.max` is left at `max`, and when the group reaches its RAM limit the kernel reclaims by swapping its pages out. Nothing is killed; the job only slows. With `ConstrainSwapSpace=yes` and `AllowedSwapSpace=0`, as in the material's `cgroup.conf`, `memory.swap.max` is 0, the group may not swap either, reclaim fails, and the OOM killer kills the largest process: `memory.events` shows `oom_kill 1` and `sacct` `OUT_OF_MEMORY`. A node with no swap device ends the same way. Python never sees an error: its allocations succeed, and the limit acts later, when the kernel must find pages. Slurm's accounting only samples (`JobAcctGatherFrequency=10`) and enforces nothing here.",
    )
    .task(
        r##"**Task 6: what a job may use, memory and cores.** The course's laptopone had an older `cgroup.conf` without the two swap lines, the node of the question; laptopthree's had them. With the material's file, which you installed everywhere, this job is killed: `memory.events` shows `oom_kill 1` and `sacct` `OUT_OF_MEMORY` (from the source, where `memory.swap.max` is set to 0, and from the earlier run quoted below; not run with `oom.sh`). To see the swap case, remove the two swap lines on one node that has swap (`swapon --show`), `sudo systemctl restart slurmd` there, run the job there with `-w`, and put them back. `scontrol show config` will not tell you which a node has: its cgroup section is the controller's reading of its own `cgroup.conf`; read `/etc/slurm/cgroup.conf` on the node. The course's laptopone, without the lines:

```bash
sbatch -w laptopone oom.sh
```

On laptopone, `cat oom-34.out`:

```
on laptopone
my cgroup: /sys/fs/cgroup/system.slice/laptopone_slurmstepd.scope/job_34/step_batch/user/task_0
job's memory.max: 52428800
holding 10 MiB
...
holding 200 MiB
job's memory.events: low 0 high 0 max 805 oom 0 oom_kill 0 oom_group_kill 0 sock_throttled 0
job's memory.peak: 52428800
job's memory.swap.current: 166084608
job's memory.swap.peak: 166084608
hog.py ended with status 0
```

`memory.max` is exactly 50 MiB, and the group never held more (`memory.peak`). `max 805` counts the times it hit the limit and reclaimed; 166 084 608 bytes, 158.4 MiB, went to swap; `oom_kill 0`, status 0, and `sacct` says `COMPLETED 0:0`. In an earlier run of the course, a job with `--mem=200M` that took 400 MiB on laptopthree, after its two swap lines were added, ended `srun: error: laptopthree: task 0: Out Of Memory` and `8 OUT_OF_MEMORY 0:125`. If a job of yours runs slowly and `memory.events` shows a large `max`, it is being held at its limit, not killed.

The path is 25.11's: job directories are named `job_34`. *Resources* says that since 26.05 they are named by the job's SLUID, and 26.11's `cgroup.conf` has `CgroupJobIdPaths=yes` to keep the old names. The `laptopone_` prefix is there because Ubuntu builds Slurm with multiple-slurmd support (task 1), which puts the node's name in the scope's.

Now cores. `threads.py 8 4` starts 8 busy processes for 4 seconds and says where they ran:

```bash
timeout 30 srun -w laptopone -c 2 --mem=200M -t 1 python3 -I threads.py 8 4
```

```
allowed CPUs: [0, 1]
process 0: 0.99 s of CPU, ran on [1]
process 1: 0.99 s of CPU, ran on [0]
...
process 7: 1.00 s of CPU, ran on [1]
8 processes, 4.0 s of wall-clock time, 7.9 s of CPU in all: 1.98 CPUs busy on average, CPUs seen [0, 1]
```

```bash
timeout 30 srun -w laptopone -c 8 --mem=200M -t 1 python3 -I threads.py 8 4
```

```
srun: job 36 queued and waiting for resources
srun: job 36 has been allocated resources
allowed CPUs: [0, 1, 2, 3, 4, 5, 6, 7]
process 0: 3.94 s of CPU, ran on [7]
...
8 processes, 4.0 s of wall-clock time, 31.8 s of CPU in all: 7.95 CPUs busy on average, CPUs seen [0, 1, 2, 3, 4, 5, 6, 7]
```

With two CPUs, eight processes shared CPUs 0 and 1, about a second each in 4 s; nothing else on the 16-CPU machine helped. With two threads per core, two CPUs are one core (the question before task 5). The program sees its fence too:

```bash
timeout 10 srun -w laptopone -c 2 --mem=50M -t 1 grep -E 'Cpus_allowed_list' /proc/self/status
```

`Cpus_allowed_list:	0-1`. The `queued and waiting` lines are not about CPUs (14 of 16 were free): a job that names its node with `-w` waits while a job on that node is still completing. `sacct` shows the previous job ending at 09:04:44 and job 36 starting at 09:04:45.

**One machine (not run).** Run `oom.sh` with `-w node1`. `-c 8` does not fit an emulated node of 2 CPUs: run `threads.py` with `-w node1 -c 2` only."##,
    )
    .choice(
        "shard",
        "laptoptwo's one GPU is configured as `gpu:mx150:1` and `shard:2`. Two jobs each asked for `--gres=shard:1` and both run. A third job asks for `--gres=gpu:1` on laptoptwo. What happens to it?",
        &[
            "It waits, with the reason Resources, until both shard jobs have ended",
            "It starts at once, because shards do not fence the GPU",
            "It starts when one shard job ends",
            "It is refused at submission, because the GPU is configured as shards",
        ],
        0,
        "`gres.html`: \"the same GPU can be allocated either as a GPU type of GRES or as a shard type of GRES, but not both … once a GPU has been allocated as a gres/shard resource it will not be available as a gres/gpu.\" While any shard of it is held, the GPU is not free as a GPU; the job is valid, so it waits, and starts when the last shard is released. Shards do not fence anything on the GPU, but the scheduler still counts them.",
    )
    .task(
        r##"**Task 7: GPUs, whole and in shards.** As the cluster starts, `gres.conf` has one untyped line per GPU laptop and `slurm.conf` says `Gres=gpu:1`. On laptoptwo with a GPU and without:

```bash
timeout 20 srun -w laptoptwo --gpus=1 --mem=100M -t 1 bash -c 'echo CUDA_VISIBLE_DEVICES=$CUDA_VISIBLE_DEVICES; nvidia-smi -L'
```

```
CUDA_VISIBLE_DEVICES=0
GPU 0: NVIDIA GeForce MX150 (UUID: (removed))
```

```bash
timeout 20 srun -w laptoptwo --mem=100M -t 1 bash -c 'echo CUDA_VISIBLE_DEVICES=$CUDA_VISIBLE_DEVICES; nvidia-smi -L'
```

```
CUDA_VISIBLE_DEVICES=
No devices found.
```

`ConstrainDevices=yes` hides the GPU from a job that did not ask for it. Two GPU jobs on one GPU: the second (`gpuB`) waited `(Resources)` and started at 09:05:29, the moment `gpuA` ended.

**Types and shards** (changed on all three machines; keep copies first, `sudo cp -p /etc/slurm/slurm.conf /etc/slurm/slurm.conf.before-lab`, and the same for `gres.conf`). In `slurm.conf`, `GresTypes=gpu,shard` and the node lines `Gres=gpu:rtx3050ti:1,shard:2` and `Gres=gpu:mx150:1,shard:2`; in `gres.conf`, the material's four commented lines in place of the two untyped ones (a type, and `Name=shard Count=2 File=/dev/nvidia0`). A change to `Gres` needs the daemons restarted, in this order: stop slurmd on every node, `sudo systemctl stop slurmd`, then on the controller

```bash
sudo systemctl restart slurmctld
```

then `sudo systemctl start slurmd` on each node. The course did not stop them first: it restarted the controller, then each slurmd, laptoptwo's last, and found:

```
laptoptwo 8 6500 gpu:mx150:1,shard:mx150:2 drained gres/gpu type ((null)) reported but not configured
```

Its old slurmd, with the old untyped `gres.conf`, had registered with the new controller before its own restart, and the controller drained it. The new slurmd reported the right GPU, but a drain stays until you lift it:

```bash
sudo scontrol update nodename=laptoptwo state=resume
```

`idle`. At its restore the course stopped the nodes' slurmd first, and no node was drained.

**One machine (not run).** Give the GPU to one emulated node only: in `gres.conf` `NodeName=node1 Name=gpu File=/dev/nvidia0`, and in `slurm.conf` a node line of node1's own with `Gres=gpu:1`. Two emulated nodes naming the same device would both hand it out.

```bash
timeout 20 srun --gres=gpu:mx150:1 --mem=100M -t 1 bash -c 'echo $(hostname) CUDA_VISIBLE_DEVICES=$CUDA_VISIBLE_DEVICES'
```

`laptoptwo CUDA_VISIBLE_DEVICES=0`: the type chose the node. Now two jobs that hold a shard for 20 s, and one that wants the whole GPU:

```bash
sbatch -w laptoptwo --gres=shard:1 --mem=100M -t 1 -J shardA -o shard-%j.out --wrap 'echo CUDA_VISIBLE_DEVICES=$CUDA_VISIBLE_DEVICES SLURM_SHARDS_ON_NODE=$SLURM_SHARDS_ON_NODE; nvidia-smi -L; sleep 20'
```

```bash
sbatch -w laptoptwo --gres=shard:1 --mem=100M -t 1 -J shardB -o shard-%j.out --wrap 'echo CUDA_VISIBLE_DEVICES=$CUDA_VISIBLE_DEVICES SLURM_SHARDS_ON_NODE=$SLURM_SHARDS_ON_NODE; sleep 20'
```

```bash
sbatch -w laptoptwo --gres=gpu:1 --mem=100M -t 1 -J wholeC -o /dev/null --wrap 'sleep 5'
```

```bash
squeue -u learn -o "%.6i %.7j %.2t %.8M %.12R %b"
```

```
 JOBID    NAME ST     TIME NODELIST(REASON) TRES_PER_NODE
    45  wholeC PD     0:00  (Resources) gres/gpu:1
    43  shardA  R     0:04    laptoptwo gres/shard:1
    44  shardB  R     0:04    laptoptwo gres/shard:1
```

```bash
sinfo -N -n laptoptwo -O NodeList,Gres:40,GresUsed:60
```

```
NODELIST            GRES                                    GRES_USED
laptoptwo           gpu:mx150:1,shard:mx150:2               gpu:mx150:0(IDX:N/A),shard:mx150:2(2/2)
```

Both shard jobs printed `CUDA_VISIBLE_DEVICES=0 SLURM_SHARDS_ON_NODE=1` and saw the same GPU; `wholeC` started at 09:07:28, four seconds after both ended. The shards took their type from the GPU, as `gres.html` says. Asking for more than there is was refused at once: `--gres=shard:3` gave `srun: error: Unable to allocate resources: Requested node configuration is not available`.

`sacct` recorded `gres/gpu=1` for `wholeC` but nothing for the shard jobs (`billing=2,cpu=2,mem=100M,node=1`): "If you want the shards to be tracked in accounting then shard also needs to be added to AccountingStorageTRES". 26.11's `gres.html` adds what 25.11's lacks: an opt-in limit on each shard's device memory, and shards given per GPU type without `File=`. MPS, the other way to share, needs a prolog that starts NVIDIA's MPS daemon; it was not set up, and the page does not say whether shards and MPS may share a node."##,
    )
    .choice(
        "charged",
        "Every job so far ran, yet `sshare` still showed a `RawUsage` of 0 for `learn`. The cluster has `AccountingStorageEnforce=none`, and `PriorityCalcPeriod` set to 1 minute for this task. A 20-second job of 2 CPUs starts and ends between two calculation passes. What does it add to its association's RawUsage?",
        &[
            "Nothing",
            "40 CPU-seconds, at its end",
            "40 CPU-seconds, at the next pass",
            "Nothing now, and 40 when sacct's record reaches slurmdbd",
        ],
        0,
        "Usage is charged by the controller, not by accounting. Each pass of the priority thread charges every running job for the time since the last pass (`decay_apply_new_usage` skips jobs that are not running). The rest of a job, from its last pass to its end, is charged by `priority_g_job_end()`, which `acct_policy.c` calls from `_adjust_limit_usage()` only `if (accounting_enforce & ACCOUNTING_ENFORCE_LIMITS)`. With `none`, a job that never meets a pass is never charged, and the tail of every other job is lost. Hence the zeros: with the default 5-minute period, the lab's short jobs fell between passes. slurmdbd's job records are a separate count: the usage fair share uses is the controller's, kept in its state directory (`assoc_usage`).",
    )
    .task(
        r##"**Task 8: when usage is charged.** Before this lab the cluster had run 23 jobs, and after the first 18 of the lab `sshare` still showed 0 everywhere, with every priority weight 0 as well; the weights do not matter here, usage is charged whatever they are. With `PriorityCalcPeriod=1` (changed with the GPU change, on all three), the controller writes the time of its last pass into its state directory. On laptopthree:

```bash
sudo stat -c %y /var/spool/slurmctld/priority_last_decay_ran
```

The passes fell at 17 s past each minute. Jobs `shardA` and `shardB`, 2 CPUs each, ran from 09:06:59 to 09:07:24, across the pass of 09:07:17:

```bash
sshare -a -o Account,User,RawShares,RawUsage,EffectvUsage
```

```
Account                    User  RawShares    RawUsage  EffectvUsage
-------------------- ---------- ---------- ----------- -------------
root                                                71      1.000000
 root                      root          1           0      0.000000
 lab                                     1          71      1.000000
  lab                     learn          1          71      1.000000
  lab                     other          1           0      0.000000
```

18 s × 2 CPUs × 2 jobs is 72, the 18 s up to the pass: a hair under 72 after the 7-day decay, which `sshare` prints as 71. Their last 7 s each were never charged. Then a 20-second job between passes, on laptopthree because it only sleeps:

```bash
sbatch -w laptopthree -c 2 --mem=50M -t 1 -J short -o /dev/null --wrap 'sleep 20'
```

It ran from 09:08:21 to 09:08:41, and after the pass of 09:09:17 `RawUsage` was still 71. Now make the controller charge each job's end: `AccountingStorageEnforce=associations,limits` in `slurm.conf` on all three (slurm.conf(5): `limits` "Implies associations"; the change also makes every job need a valid association and enforces any limits you set on one), then:

```bash
sudo scontrol reconfigure
```

`reconfigure` restarts slurmctld in place: scontrol(1), "Starting in 23.11, this command operates by creating new processes for the daemons". The same job again ran from 09:10:59 to 09:11:20, with no pass between (09:10:56 and 09:11:56), and `RawUsage` went from 71 to 113: 21 s × 2 CPUs = 42, charged at its end. That is the cause of the zeros, from the source at `slurm-25-11-2-1`, and 26.11 (`slurm-26-11-0-1`) has the same test. If your `sshare` stays at 0, look at `AccountingStorageEnforce` first."##,
    )
    .number(
        "fairtree",
        "Two accounts, `mobility` and `vision`, 50 shares each, with `learn` in both; `lab` has 1 share with `learn` and `other`; `root` has the user `root`. That is five user associations. `vision` has just used the whole cluster for 30 s, `mobility` much less, `other` and `root` nothing. Fair Tree ranks the users root/root, mobility/learn, vision/learn, lab/other, lab/learn. With `PriorityWeightFairshare=1000`, what fair-share priority does a job of `mobility`'s `learn` get?",
        800.0,
        "",
        "800. Fair Tree's page: \"The FairShare value is the user's rank divided by the total number of user associations. The highest ranked user receives a 1.0 fairshare value.\" Ranks count down from 5: root 5/5, mobility's learn 4/5 = 0.8, vision's 0.6, other 0.4, lab's learn 0.2; times the weight, 800. The order comes from each level's Level FS, shares over usage among siblings: `mobility`'s is higher than `vision`'s because it used less of the same share, so every user under it ranks above every user under `vision`. How much less does not matter, only the order.",
    )
    .task(
        r##"**Task 9: two accounts and Fair Tree.** For a fair share that moves within minutes, four more lines in `slurm.conf` on all three: `PriorityDecayHalfLife=10` and `PriorityMaxAge=10` (minutes), `PriorityWeightAge=100` and `PriorityWeightFairshare=1000`; then `sudo scontrol reconfigure`. Fair Tree is the default (`PriorityFlags` is empty). Two accounts with `learn` in each:

```bash
sudo sacctmgr -i create account name=mobility fairshare=50
```

```bash
sudo sacctmgr -i create account name=vision fairshare=50
```

```bash
sudo sacctmgr -i add user learn account=mobility
```

```bash
sudo sacctmgr -i add user learn account=vision
```

`vision` takes the whole cluster for 30 s (sleep only):

```bash
sbatch -A vision -N3 --exclusive --mem=100M -t 2 -J burst -o /dev/null --wrap 'sleep 30'
```

Then fill the cluster with a 90-second job of `lab`'s, and queue one job of each account behind it, `vision` first:

```bash
sbatch -A lab -N3 --exclusive --mem=100M -t 2 -J block -o /dev/null --wrap 'sleep 90'
```

```bash
sbatch -A vision -N3 --exclusive --mem=100M -t 1 -J visjob -o /dev/null --wrap 'sleep 5'
```

```bash
sbatch -A mobility -N3 --exclusive --mem=100M -t 1 -J mobjob -o /dev/null --wrap 'sleep 5'
```

```bash
sprio -l
```

The course's, a minute later, after a pass (columns cut):

```
          JOBID PARTITION     USER  ACCOUNT   PRIORITY       SITE        AGE      ASSOC  FAIRSHARE ...
             54 lab          learn   vision        607          0          7          0        600 ...
             55 lab          learn mobility        807          0          7          0        800 ...
```

Right after submission the `AGE` column read 0: a job's age factor waits for the next pass. (In a first try, a minute after the two accounts were made, `FAIRSHARE` read 0 too until a pass had computed the new associations.) The age factor is 7: `PriorityMaxAge` is 10 minutes, so 44 s of waiting earns 100 × 44 ⁄ 600. When `block` ended at 09:15:53, `mobjob` started at 09:15:54 and `visjob`, submitted first, at 09:16:07.

```bash
sshare -a -o Account,User,RawShares,RawUsage,LevelFS,FairShare
```

```
Account                    User  RawShares    RawUsage    LevelFS  FairShare
-------------------- ---------- ---------- ----------- ---------- ----------
root                                              3881
 root                      root          1           0        inf   1.000000
 lab                                     1        2720   0.013987
  lab                     learn          1        2720   0.500000   0.200000
  lab                     other          1           0        inf   0.400000
 mobility                               50         193   9.837838
  mobility                learn          1         193   1.000000   0.800000
 vision                                 50         967   1.966838
  vision                  learn          1         967   1.000000   0.600000
```

`vision`'s Level FS is its normalized shares, 50 of the 102 shares at its level (0.490), over its part of the usage, 967 of 3881 (0.249). With the 10-minute half-life, `vision`'s 967 at the pass of 09:15:08 had become 608 at the pass of 09:24:36, including `visjob`'s 192 CPU-seconds: 967 × 0.5^(568 ⁄ 600) + 192 × 0.5^(503 ⁄ 600) is about 609. With the default 7 days, the same burst would weigh on `vision` for weeks. The 10-minute half-life is for the lab only: task 12 puts the default back. If two accounts' jobs come out in submission order, look at `sprio`: a factor of 0 means no pass has computed it yet, or its weight is 0."##,
    )
    .choice(
        "backfill",
        "laptopone and laptoptwo run jobs with time limits ending at 09:19:13 and 09:18:14; laptopthree is idle. At the head of the queue waits `wide`, which needs all three nodes and so is expected to start at 09:19:13. Behind it, two jobs ask for laptopthree alone: `fits` with a 1-minute limit and `toolong` with a 4-minute limit. It is 09:16:17. Which start now?",
        &[
            "Only fits",
            "Both",
            "Neither: nothing may pass the job at the head of the queue",
            "Only toolong, because it is the larger job",
        ],
        0,
        "Backfill starts a lower-priority job early only if it does not delay the start the scheduler planned for the jobs ahead of it, judged by time limits, not by how long jobs really run. `wide` holds laptopthree from 09:19:13. `fits` would end by 09:17:17 at the latest, before that: it starts. `toolong` could run to 09:20:17 and would push `wide` back: it waits. This is *Priority, fair share and backfill*'s rule, and why an honest time limit starts sooner.",
    )
    .task(
        r##"**Task 10: backfill, and what the scheduler says about it.** All sleep jobs. `bf_interval=5` (in `SchedulerParameters`, set with the GPU change) runs a backfill pass every 5 s instead of 30. Two jobs fill laptopone and laptoptwo:

```bash
sbatch -A lab -w laptopone --exclusive --mem=100M -t 3 -J R1 -o /dev/null --wrap 'sleep 150'
```

```bash
sbatch -A lab -w laptoptwo --exclusive --mem=100M -t 2 -J R2 -o /dev/null --wrap 'sleep 60'
```

Then the wide job, and the two candidates:

```bash
sbatch -A lab -N3 --exclusive --mem=100M -t 1 -J wide -o /dev/null --wrap 'sleep 5'
```

```bash
sbatch -A lab -w laptopthree --exclusive --mem=100M -t 1 -J fits -o /dev/null --wrap 'sleep 30'
```

```bash
sbatch -A lab -w laptopthree --exclusive --mem=100M -t 4 -J toolong -o /dev/null --wrap 'sleep 30'
```

```bash
squeue -u learn --start
```

```
             JOBID PARTITION     NAME     USER ST          START_TIME  NODES SCHEDNODES           NODELIST(REASON)
                58       lab     wide    learn PD 2026-12-10T09:19:13      3 laptopone,laptopthre (Resources)
                60       lab  toolong    learn PD 2026-12-10T09:21:00      1 laptopthree          (Priority)
```

`fits` was not in the list because it was already running. Which scheduler started it:

```bash
scontrol show job 59
```

```
...
   JobState=RUNNING Reason=None Dependency=(null)
...
   StartTime=2026-12-10T09:16:17 EndTime=2026-12-10T09:17:17 Deadline=N/A
   SuspendTime=None SecsPreSuspend=0 LastSchedEval=2026-12-10T09:16:17 Scheduler=Backfill
...
```

`Scheduler=Backfill`; `wide` and `toolong` read `Scheduler=Backfill:*`: last evaluated by the backfill scheduler, in its latest pass. `wide`'s expected start, 09:19:13, is R1's time limit, not R1's real end: R1 slept 150 s of its 3 minutes and ended at 09:18:45, and `wide` ran at 09:18:46. `toolong` ran at 09:18:57, after `wide`. The scheduler's own counters:

```bash
sdiag
```

```
...
Backfilling stats
	Total backfilled jobs (since last slurm start): 3
	Total backfilled jobs (since last stats cycle start): 3
	Total backfilled heterogeneous job components: 0
	Total cycles: 34
	Last cycle when: Thu Dec 10 09:16:17 2026 (1796890577)
	Last cycle: 888
	Max cycle:  1371
	Mean cycle: 347
	Last depth cycle: 3
...
```

Cycle times are in microseconds: a pass over three jobs on three nodes took under 1.4 ms. On a big cluster `Last cycle` near `bf_max_time` and a growing `Last queue length` mean backfill no longer reaches the whole queue. If a short job does not backfill, look at its time limit before anything else."##,
    )
    .multi(
        "down",
        "`SlurmdTimeout=60`, `ReturnToService=0`, and a sleep batch job running on laptoptwo. You stop laptoptwo's slurmd with `systemctl`, wait, and start it again. Which of these hold?",
        &[
            "The job's processes go on running on laptoptwo while slurmd is stopped",
            "laptoptwo is marked DOWN exactly 60 s after slurmd stopped",
            "When it is marked DOWN, the job is requeued, and does not start again for about two minutes",
            "When slurmd starts again, laptoptwo returns to idle by itself",
            "When slurmd starts again, the controller kills the job's old copy on laptoptwo",
        ],
        &[0, 2, 4],
        "The tasks belong to slurmstepd, which does not need slurmd: they run on. *Slurm from the inside* gave the rule: ping passes every `SlurmdTimeout / 3`, here 20 s, and a pass marks the node DOWN when its last answer is older than the previous pass minus the timeout, so DOWN comes between 60 and 100 s after the node fell silent, not at 60. A batch job on a node marked DOWN is requeued (`JobRequeue=1`) and may start again after `requeue_delay`, which defaults to `cred_expire`, 120 s. With `ReturnToService=0` the node stays DOWN until you resume it. And the job's old copy, still running, is an orphan: when slurmd registers again, the controller finds a step it no longer has on that node, and kills it.",
    )
    .task(
        r##"**Task 11: a node that stops answering, and accounting without its database.** On all three, `SlurmdTimeout=60` and `ReturnToService=0` in `slurm.conf`, then `sudo scontrol reconfigure`. A sleep job on laptoptwo:

```bash
sbatch -A lab -w laptoptwo --mem=100M -t 5 -J victim -o /dev/null --wrap 'sleep 280'
```

On laptopthree, a loop that prints laptoptwo's state and the job's whenever they change (the course ran the same loop from a script under `timeout 240`; stop it with Ctrl-C):

```bash
while sleep 1; do s="$(sinfo -h -n laptoptwo -o '%T|%E') ; job: $(squeue -h -n victim -o '%i|%T|%r|%N' | tr '\n' ' ')"; [ "$s" != "$p" ] && echo "$(date +%T) $s"; p=$s; done
```

On laptoptwo, at 09:20:46:

```bash
sudo systemctl stop slurmd
```

`pgrep -a slurmstepd` there still listed `slurmstepd: [61.batch]`. The course's loop:

```
09:20:44 allocated|none ; job: 61|RUNNING|None|laptoptwo
09:21:30 allocated*|none ; job: 61|RUNNING|None|laptoptwo
09:22:19 down*|Not responding ; job: 61|PENDING|BeginTime|
09:22:33 down|Not responding ; job: 61|PENDING|BeginTime|
```

The `*` (not responding) at 09:21:30, DOWN at 09:22:19, 93 s after the stop, inside the 60 to 100 s the rule allows. The controller's log on laptopthree:

```
[2026-12-10T09:22:19.001] requeue job JobId=61 due to failure of node laptoptwo
[2026-12-10T09:22:19.001] Requeuing JobId=61
[2026-12-10T09:22:19.002] error: Nodes laptoptwo not responding, setting DOWN
[2026-12-10T09:22:32.693] error: find_job: could not find JobId=61 SLUID=s6KNM9FGMMEA00 by SLUID but could by job_id
[2026-12-10T09:22:32.693] error: Orphan JobId=61 SLUID=s6KNM9FGMMEA00 StepId=61.batch reported on node laptoptwo
[2026-12-10T09:22:32.694] Node laptoptwo now responding
```

The last three lines came when slurmd was started again at 09:22:30 (`sudo systemctl start slurmd`): it reported the old `61.batch`, the controller called it an orphan, and by 09:22:56 laptoptwo had no `61.batch` left. The node stayed `down` (`ReturnToService=0`), and the job waited:

```bash
sacct -D -j 61 -o JobID,JobName,State,Start,End,NodeList
```

```
JobID           JobName      State               Start                 End        NodeList
------------ ---------- ---------- ------------------- ------------------- ---------------
61               victim  NODE_FAIL 2026-12-10T09:20:42 2026-12-10T09:22:19       laptoptwo
61.batch          batch  CANCELLED 2026-12-10T09:20:42 2026-12-10T09:22:19       laptoptwo
61               victim    PENDING             Unknown             Unknown   None assigned
```

`scontrol show job 61` said `Requeue=1 Restarts=1` and `StartTime=2026-12-10T09:24:20`, 121 s after the requeue: `requeue_delay`, by default the credential lifetime of 120 s, plus one second. Put the node back:

```bash
sudo scontrol update nodename=laptoptwo state=resume
```

`idle`; the job ran again on laptoptwo at 09:24:23, and the course cancelled it (`scancel 61`). The job's first 97 s were lost: a requeued job starts from the beginning.

**Without slurmdbd.** On laptopthree:

```bash
sudo systemctl stop slurmdbd
```

A 10-second job on laptopthree still started and ran (`R` in `squeue`); the controller keeps what it must send. `sdiag` after the job had ended, slurmdbd still stopped:

```
DBD Agent queue size: 5
```

and `sacct`, in a second short stop, could not answer:

```
sacct: error: _open_persist_conn: failed to open persistent connection to host:laptopthree:6819: Connection refused
sacct: error: Sending PersistInit msg: Connection refused
sacct: error: Problem talking to the database: Connection refused
```

```bash
sudo systemctl start slurmdbd
```

Within half a minute of the start the queue was back to `DBD Agent queue size: 0`, and `sacct -X -j 62` showed the job that ran meanwhile, `COMPLETED 2026-12-10T09:24:45 2026-12-10T09:24:55`. Nothing was lost, because the controller held the records (*Slurm from the inside* computes how long it can). Put `SlurmdTimeout` and `ReturnToService` back afterwards.

**One machine (not run).** Stop one emulated node's slurmd by its pid file, `sudo kill $(cat /run/slurm/slurmd-node2.pid)`, never with `pkill slurmd`, which stops every node; start it again with `sudo slurmd -N node2`."##,
    )
    .task(
        r##"**Task 12, not run: taking it down, and what the course's run left.** If you keep the cluster, put back what the lab changed. Task 7's copies hold `slurm.conf` and `gres.conf` as they were before it, without `PriorityCalcPeriod=1`, the 10-minute half-life, `AccountingStorageEnforce`, `bf_interval=5`, the changed timeouts and the typed GPUs. The short half-life was for the lab only: on a cluster you use, it forgets a week's usage in an hour. On every machine:

```bash
sudo cp -p /etc/slurm/slurm.conf.before-lab /etc/slurm/slurm.conf
```

and on the two GPU machines the same for `gres.conf`. Compare each with its copy; `cmp` prints nothing when they are the same:

```bash
sudo cmp /etc/slurm/slurm.conf /etc/slurm/slurm.conf.before-lab
```

Then restart in task 7's order: slurmd stopped on every node, the controller restarted, slurmd started. The course did this, with copies of another name: `slurm.conf` back to md5 `6d41a780bec4c29c80f9c9295f2206bc` on all three, slurmd stopped on the nodes, the controller restarted, slurmd started, three nodes `idle` in `lab`, `squeue` empty, then the copies removed. It restored its cluster rather than removing it. Removing accounts that have run jobs does not erase them; the course took `learn` out of both accounts, then the accounts:

```bash
sudo sacctmgr -i delete user name=learn account=mobility
```

```bash
sudo sacctmgr -i delete user name=learn account=vision
```

```bash
sudo sacctmgr -i delete account name=mobility
```

```bash
sudo sacctmgr -i delete account name=vision
```

```bash
sacctmgr -n -P show assoc WithDeleted format=id,account,user,share
```

```
1|root||1
2|root|root|1
3|lab||1
5|lab|learn|1
4|lab|other|1
6|mobility||1
8|mobility|learn|1
7|vision||1
9|vision|learn|1
```

Without `WithDeleted` the last four lines are gone; with it they remain, marked deleted, because jobs in the database refer to them. `learn`'s usage in `lab` stays too, and decays with the half-life.

To remove Slurm from your machines instead (not run): stop and disable the daemons, slurmd on every machine:

```bash
sudo systemctl disable --now slurmd
```

and on the controller:

```bash
sudo systemctl disable --now slurmctld slurmdbd
```

The database and its user, if nothing else uses them:

```bash
sudo mariadb -e "drop database slurm_acct_db; drop user 'slurm'@'localhost';"
```

**Before purging the packages**, copy anything you want from `/etc/slurm` and `/etc/munge`. Purging `slurm-wlm-basic-plugins` (which `apt autoremove --purge` does) removes `/etc/slurm` entirely, whoever wrote the files in it, and purging `munge` removes `/etc/munge/munge.key`, `/var/lib/munge`, `/var/log/munge` and the `munge` user. That is from Debian's packaging scripts (their `postrm`); Ubuntu's own were not read for this lab.

Then purge only what the lab added: the packages not in `~/before-lab-packages.txt`, the record of task 1. On each machine, this prints for each package whether it was there before:

```bash
for p in slurm-wlm slurmd slurmctld slurm-client slurmdbd munge mariadb-server; do if awk -v p="$p" '$2 == p || index($2, p ":") == 1 {f = 1} END {exit !f}' ~/before-lab-packages.txt; then echo "keep $p"; else echo "purge $p"; fi; done
```

(checked on the course's build server against a made-up record, not on the laptops). Purge each `purge` package on its own, munge and mariadb-server included, for example:

```bash
sudo apt purge munge
```

A package that was never installed on that machine (`slurmdbd` on a node) makes apt say so and do nothing. Read apt's summary before you answer yes: `quickstart_admin.html`, on upgrades, in 25.11 and 26.11 alike, warns that "apt is willing to automatically remove Slurm packages due to dependency conflicts after the transaction. Always read through the transaction summary before instructing it to continue.", and the same reading keeps a purge to what you meant. The course ran neither this purge nor task 1's record and simulation. Then see what is left:

```bash
ls -la /etc/slurm /etc/munge /var/spool/slurmctld /var/spool/slurmd /var/log/slurm
```

Remove what is still there by its full name, after reading the list. Then the work folder, `rm -r ~/learn-infra/schlab`, and the record, `rm ~/before-lab-packages.txt`."##,
    )
    .text(
        "**What you can do now**

- Plan a Slurm cluster on machines you own: names, clocks, one uid, one MUNGE key, and the node lines `slurmd -C` gives.
- Say what installing Ubuntu's Slurm packages starts, enables and creates, and what you must create yourself.
- Read MUNGE's errors and say which is a key and which a clock.
- Read why a node is drained, and lift it when the cause is gone.
- Predict the CPUs a job is given with `CR_Core_Memory`, and what a job past its `--mem` does with swap constrained or not.
- Configure typed GPUs and shards, and say why a whole-GPU job waits behind shards.
- Say when fair-share usage is charged, and why `sshare` can stay at 0.
- Rank users under Fair Tree, and read `sprio` and `sshare`.
- Say which jobs backfill starts, and read it in `squeue --start`, `scontrol show job` and `sdiag`.
- Predict when a silent node is marked DOWN and what happens to its batch job, and run a cluster through a stopped slurmdbd.

Next: the build.",
    )
}

#[cfg(test)]
mod tests {
    use learn_types::{Given, LessonKind, Step};

    use super::*;

    const MATERIAL: [&str; 11] = [
        include_str!("../../../../learn/labs/schedulers/README.md"),
        include_str!("../../../../learn/labs/schedulers/slurm.conf"),
        include_str!("../../../../learn/labs/schedulers/cgroup.conf"),
        include_str!("../../../../learn/labs/schedulers/gres.conf"),
        include_str!("../../../../learn/labs/schedulers/slurmdbd.conf"),
        include_str!("../../../../learn/labs/schedulers/munge-key.sh"),
        include_str!("../../../../learn/labs/schedulers/hello.sh"),
        include_str!("../../../../learn/labs/schedulers/array.sh"),
        include_str!("../../../../learn/labs/schedulers/oom.sh"),
        include_str!("../../../../learn/labs/schedulers/hog.py"),
        include_str!("../../../../learn/labs/schedulers/threads.py"),
    ];

    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn everything() -> String {
        let mut all: Vec<String> = lab()
            .steps
            .iter()
            .map(|s| match s {
                Step::Do { body } | Step::Text { body } => body.clone(),
                Step::Question(q) => format!("{q:?}"),
                Step::Figure { .. } => String::new(),
            })
            .collect();
        all.push(lab().summary);
        all.join("\n")
    }

    fn right(key: &str, given: &Given) -> bool {
        let id = format!("schedulers.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .check(given)
            == Ok(true)
    }

    fn near(value: f64, want: f64, tol: f64) {
        assert!((value - want).abs() <= tol, "{value} is not {want}");
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "schedulers.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(!lab.summary.contains('`') && !lab.summary.contains("**"));
        assert!(!lab.title.contains('`') && !lab.title.contains("**"));
        let mut count = 0;
        // Each question comes before the task that shows its answer.
        let mut asked = false;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    asked = false;
                    assert!(body.starts_with("**Task "), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => {
                    assert!(q.figure.is_none());
                    assert!(!asked, "two questions before one task");
                    asked = true;
                }
            }
        }
        assert!((8..=12).contains(&count));
        let Some(Step::Text { body: first }) = lab.steps.first() else {
            panic!("the lab opens with a text");
        };
        assert!(first.contains("\"Next: the lab, Slurm on your own laptops.\""));
        let Some(Step::Text { body: last }) = lab.steps.last() else {
            panic!("the lab ends with a text");
        };
        assert!(last.starts_with("**What you can do now**"));
        assert!(last.ends_with("Next: the build."));
        // One command in each bash block; every program of the material is
        // run; loads run under timeout and name a laptop other than
        // laptopthree.
        let all = tasks();
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
            if block.contains("srun") && !block.contains("sleep") {
                assert!(block.starts_with("timeout "), "{block}");
                assert!(
                    block.contains("-w laptopone")
                        || block.contains("-w laptoptwo")
                        || block.contains("--gres=gpu:mx150"),
                    "{block}"
                );
            }
            if block.contains("-w laptopthree") {
                assert!(block.contains("--wrap 'sleep "), "{block}");
            }
        }
        for run in [
            "sbatch hello.sh",
            "A=$(sbatch --parsable array.sh)",
            "sbatch -w laptopone oom.sh",
            "python3 -I threads.py 8 4",
            "sh munge-key.sh laptopone laptoptwo",
        ] {
            assert!(all.contains(run), "{run} is never run");
        }
        // The install tasks and the last say they were not run.
        for name in [
            "**Task 1, not run as an install:",
            "**Task 2, not run as an install:",
            "**Task 3, not run as an install:",
            "**Task 4, not run as an install:",
            "**Task 12, not run:",
        ] {
            assert!(all.contains(name), "{name}");
        }
        assert!(first.contains("Your first run of them is their test."));
        // What an install does is said before the install.
        let says = all
            .find("**What installing does, before you do it.**")
            .unwrap();
        assert!(says < all.find("sudo apt install").unwrap());
        // The MUNGE script's effects are said before it runs.
        let before = all.find("**Before you run `munge-key.sh`.**").unwrap();
        assert!(before < all.find("sh munge-key.sh laptopone").unwrap());
        // Purging is preceded by a look at what was there.
        assert!(all.find("dpkg -l | grep").unwrap() < all.find("sudo apt purge").unwrap());
        assert!(!everything().contains('\u{2014}'));
        assert!(!all.contains("/tmp"));
    }

    #[test]
    fn the_quoted_numbers_agree() {
        let all = tasks();
        // One CPU per task is one core, two threads.
        assert!(all.contains("ReqTRES=cpu=3,mem=300M,node=3,billing=3"));
        assert!(all.contains("AllocTRES=cpu=6,mem=300M,node=3,billing=6"));
        assert_eq!(3 * 2, 6);
        // memory.max is 50 MiB; the swap held 158.4 MiB.
        assert_eq!(50 * 1024 * 1024, 52_428_800);
        assert!(all.contains("job's memory.max: 52428800"));
        near(166_084_608.0 / 1_048_576.0, 158.4, 0.05);
        assert!(all.contains("166 084 608 bytes, 158.4 MiB"));
        assert!(all.contains("job's memory.swap.current: 166084608"));
        // Eight processes on two CPUs, then on eight.
        near(7.9 / 4.0, 1.98, 0.03);
        near(31.8 / 4.0, 7.95, 0.001);
        // Usage: 18 s of two jobs of 2 CPUs up to the pass, 21 s at the end.
        let pass = 17;
        let start = 59 - 60; // 09:06:59, in seconds after 09:07:00
        assert_eq!((pass - start) * 2 * 2, 72);
        assert_eq!(24 - pass, 7);
        assert!(all.contains("a hair under 72 after the 7-day decay, which `sshare` prints as 71"));
        // The requeued job's start: requeue_delay, 120 s, plus one second.
        assert!(all.contains("121 s after the requeue: `requeue_delay`"));
        assert_eq!((20 - 59 + 60) * 2, 42); // 09:10:59 to 09:11:20
        assert_eq!(71 + 42, 113);
        assert!(all.contains("from 71 to 113: 21 s × 2 CPUs = 42"));
        // Fair Tree: rank over five, times the weight.
        assert!(right("fairtree", &Given::Text(format!("{}", 1000 * 4 / 5))));
        for (rank, fs) in [
            (5, "1.000000"),
            (4, "0.800000"),
            (3, "0.600000"),
            (2, "0.400000"),
            (1, "0.200000"),
        ] {
            assert_eq!(format!("{:.6}", f64::from(rank) / 5.0), fs);
            assert!(all.contains(fs));
        }
        // Level FS: shares over usage among siblings.
        let level = |shares: f64, used: f64| (shares / 102.0) / (used / 3881.0);
        near(level(50.0, 967.0), 1.966_838, 0.002);
        near(level(50.0, 193.0), 9.837_838, 0.03);
        near(level(1.0, 2720.0), 0.013_987, 0.000_01);
        near(50.0 / 102.0, 0.490, 0.0005);
        near(967.0 / 3881.0, 0.249, 0.0005);
        // The age factor and the decay.
        near(100.0 * 44.0 / 600.0, 7.0, 0.5);
        let decayed = 967.0 * 0.5_f64.powf(568.0 / 600.0) + 192.0 * 0.5_f64.powf(503.0 / 600.0);
        near(decayed, 609.1, 0.05);
        assert_eq!(32 * 6, 192);
        assert!(all.contains("about 609") && all.contains("had become 608"));
        // DOWN 93 s after the stop, within 60 to 100 s; requeue delay.
        let down = (22 * 60 + 19) - (20 * 60 + 46);
        assert_eq!(down, 93);
        assert!((60..=100).contains(&down));
        assert_eq!(60 / 3, 20);
        assert_eq!((24 * 60 + 20) - (22 * 60 + 19), 121);
        assert_eq!((22 * 60 + 19) - (20 * 60 + 42), 97);
        // Backfill: fits ends before wide's planned start, toolong after.
        let wide = 19 * 60 + 13;
        assert!(16 * 60 + 17 + 60 < wide);
        assert!(16 * 60 + 17 + 4 * 60 > wide);
        assert_eq!((18 * 60 + 45) - (16 * 60 + 13), 152);
        // MUNGE: decode time T against T + 600 with a skew of 300.
        let (t, made, ttl) = (0_i64, 600_i64, 300_i64);
        assert!(t < made - ttl);
        assert!(made > t + ttl);
    }

    #[test]
    fn the_answers_are_right() {
        assert!(right("munge", &Given::Choice(0)));
        assert!(right("cpus", &Given::Text("6".to_owned())));
        for key in ["swap", "shard", "charged", "backfill"] {
            assert!(right(key, &Given::Choice(0)), "{key}");
        }
        assert!(right("fairtree", &Given::Text("800".to_owned())));
        assert!(right("down", &Given::Multi(vec![0, 2, 4])));
        assert!(!right("down", &Given::Multi(vec![0, 2])));
        // The run that answers each.
        let all = tasks();
        assert!(all.contains("    45  wholeC PD     0:00  (Resources) gres/gpu:1"));
        assert!(all.contains("hog.py ended with status 0"));
        assert!(all.contains("Scheduler=Backfill\n"));
        assert!(all.contains("Orphan JobId=61"));
        assert!(all.contains("Requeue=1 Restarts=1"));
    }

    fn task(n: u32) -> String {
        let name = format!("**Task {n}");
        lab()
            .steps
            .iter()
            .find_map(|s| match s {
                Step::Do { body }
                    if body.starts_with(&name) && body[name.len()..].starts_with([':', ',']) =>
                {
                    Some(body.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no task {n}"))
    }

    #[test]
    fn a_learners_machine_is_kept_safe() {
        let all = tasks();
        // What is installed before the lab is recorded, and apt's plan
        // read, before the first install; the take-down purges by that record.
        let record = all
            .find("dpkg -l | grep -E 'slurm|munge|mariadb|mysql' > ~/before-lab-packages.txt")
            .unwrap();
        let simulate = all
            .find("sudo apt-get install --simulate slurm-wlm munge")
            .unwrap();
        let install = all.find("sudo apt install").unwrap();
        assert!(record < simulate && simulate < install);
        let down = task(12);
        assert!(down.contains("~/before-lab-packages.txt"));
        assert!(
            down.find("before-lab-packages.txt").unwrap() < down.find("sudo apt purge").unwrap()
        );
        assert!(down.contains("removes `/etc/slurm` entirely"));
        assert!(!down.contains("sudo apt purge slurm-wlm"));
        // The copies of task 7 are put back and compared.
        assert!(down.contains("sudo cp -p /etc/slurm/slurm.conf.before-lab /etc/slurm/slurm.conf"));
        assert!(down.contains("sudo cmp /etc/slurm/slurm.conf /etc/slurm/slurm.conf.before-lab"));
        // Both accounts are deleted before the deleted lines are shown.
        for account in ["mobility", "vision"] {
            let user = format!("sudo sacctmgr -i delete user name=learn account={account}");
            let gone = format!("sudo sacctmgr -i delete account name={account}");
            assert!(down.find(&user).unwrap() < down.find("WithDeleted format").unwrap());
            assert!(down.find(&gone).unwrap() < down.find("WithDeleted format").unwrap());
        }
        // Installing keeps what was there as name~.
        for line in [
            "sudo install -b -m 644 slurm.conf cgroup.conf /etc/slurm/",
            "sudo install -b -m 644 gres.conf /etc/slurm/",
            "sudo install -b -o slurm -g slurm -m 600 slurmdbd.conf /etc/slurm/",
        ] {
            assert!(all.contains(line), "{line}");
        }
        assert!(!all.contains("sudo install -m 644") && !all.contains("sudo install -o slurm"));
        // The MUNGE script never overwrites its copy, nor goes on without one.
        let script = MATERIAL[5];
        assert!(
            script.contains("[ -e $key.before-lab ] || sudo cp -p $key $key.before-lab || exit 1;")
        );
        assert!(!script.contains("2>/dev/null;"));
        // Secrets: the sudo rule goes, the password stays off command lines
        // and out of the work folder, and has no '#'.
        let two = task(2);
        assert!(
            two.find("sudo visudo -f /etc/sudoers.d/lab-munge-key")
                .unwrap()
                < two.find("sudo rm /etc/sudoers.d/lab-munge-key").unwrap()
        );
        let three = task(3);
        assert!(!three.contains("mariadb -e"));
        assert!(three.contains("The '#' character is not permitted in a password."));
        assert!(
            three.find("slurmdbd.conf /etc/slurm/").unwrap()
                < three.find("sudo -e /etc/slurm/slurmdbd.conf").unwrap()
        );
        // slurmctld runs as slurm: its pid file is in its own directory.
        let conf = MATERIAL[1];
        assert!(conf.contains("SlurmctldPidFile=/run/slurmctld/slurmctld.pid"));
        assert!(!conf.contains("SlurmctldPidFile=/run/slurmctld.pid"));
        assert!(conf.contains("SlurmdPidFile=/run/slurmd.pid"));
        assert!(conf.contains("#NodeName=laptopone NodeAddr="));
        assert!(MATERIAL[2].contains("ConstrainSwapSpace=yes"));
    }

    #[test]
    fn the_swap_story_and_one_machine_hold_together() {
        // The course's laptopone had no swap lines; the material's file has
        // them, and the task names both outcomes.
        let six = task(6);
        assert!(six.contains("hog.py ended with status 0"));
        assert!(six.contains("oom_kill 1") && six.contains("OUT_OF_MEMORY"));
        assert!(six.contains("swapon --show"));
        let question = format!(
            "{:?}",
            lab()
                .questions()
                .find(|q| q.id == "schedulers.lab.swap")
                .unwrap()
        );
        assert!(question.contains("As the course ran it") && question.contains("oom_kill 1"));
        // The one-machine way is carried through.
        assert!(task(1).contains("**Only one machine.**"));
        assert!(task(1).contains("sudo systemctl disable --now slurmd"));
        for n in [2, 6, 7, 11] {
            assert!(task(n).contains("**One machine (not run).**"), "task {n}");
        }
        assert!(task(11).contains("sudo kill $(cat /run/slurm/slurmd-node2.pid)"));
        // Task 7 says the safe order before what the course's order did.
        let seven = task(7);
        assert!(
            seven.find("stop slurmd on every node").unwrap()
                < seven.find("drained gres/gpu").unwrap()
        );
        // The user name of a laptop shows as `other`.
        let all = tasks();
        for line in [
            "   homelab        lab      other                    1               normal      4",
            "  lab                     other          1           0      0.000000",
            "  lab                     other          1           0        inf   0.400000",
            "4|lab|other|1",
        ] {
            assert!(all.contains(line), "{line}");
        }
    }

    #[test]
    fn no_identifier_of_the_laptops_is_shown() {
        let mut texts = vec![everything()];
        texts.extend(MATERIAL.iter().map(|m| (*m).to_owned()));
        for text in &texts {
            for word in text.split(|c: char| c.is_whitespace() || "()[]`'\",;|".contains(c)) {
                let hex =
                    |s: &str, n: usize| s.len() == n && s.chars().all(|c| c.is_ascii_hexdigit());
                let dashed: Vec<&str> = word.split('-').collect();
                assert!(
                    !(dashed.len() == 5
                        && [8, 4, 4, 4, 12]
                            .iter()
                            .zip(&dashed)
                            .all(|(n, p)| hex(p, *n))),
                    "a UUID: {word}"
                );
                assert!(!word.starts_with("GPU-"), "a GPU UUID: {word}");
                let coloned: Vec<&str> = word.split(':').collect();
                assert!(
                    !(coloned.len() == 6 && coloned.iter().all(|p| hex(p, 2))),
                    "a MAC: {word}"
                );
                let dotted: Vec<&str> = word.split('.').collect();
                assert!(
                    !(dotted.len() == 4
                        && dotted[0] == "100"
                        && dotted
                            .iter()
                            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))),
                    "a tailnet address: {word}"
                );
            }
        }
        assert!(everything().contains("GPU 0: NVIDIA GeForce MX150 (UUID: (removed))"));
    }
}
