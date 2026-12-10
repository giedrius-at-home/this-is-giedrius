# Assignments: "Operating a cluster" (course id `operations`)

> **Machines:** read `learn/authoring/laptops.md` first. It gives the learner's three machines as they are (`laptopone`, `laptoptwo`, `laptopthree`; two small GPUs, not three) and overrides any older names or GPU assumptions below.

Eight lessons, a lab and a build. Your prompt names YOUR section; the others
are here so that you know what your neighbours cover and do not repeat it.
The outlines are a guide, not a source: check every fact, flag, default and
number yourself against a primary source of ONE named release, the one
pinned here (each checked to exist on 9 December 2026 on its release page or
through the GitHub API):

- **Prometheus 3.16.0** (5 November 2026,
  https://github.com/prometheus/prometheus/releases/tag/v3.16.0). Read
  `docs/` in the repository at the tag, not the website's "latest", and the
  source at the tag where a lesson says so: `promql/functions.go`
  (`extrapolatedRate`, about lines 628 to 800), `promql/quantile.go`
  (`BucketQuantile`, from line 105), `tsdb/chunkenc/xor.go`. 3.17.0 is at
  rc.1: if it is final when you write, keep 3.16.0 and say so. 3.13 is the
  long-term-support line, supported to 31 July 2027
  (https://prometheus.io/docs/introduction/release-cycle/).
- **Alertmanager 0.35.1** (24 November 2026; `docs/configuration.md` at the
  tag: `group_wait` 30s, `group_interval` 5m, `repeat_interval` 4h,
  `resolve_timeout` 5m, inhibition with `equal`). **node_exporter 1.13.1**
  (19 November 2026; its README lists the `pressure`, `hwmon`, `edac`,
  `timex`, `filesystem`, `systemd` and `textfile` collectors, the last
  needing `--collector.textfile.directory`). **Grafana 13.4.0** (8 December
  2026). **Loki 3.7.11** (27 November 2026; 4.0.0 is at release candidates:
  do not use it).
- **dcgm-exporter 4.10.0** (30 November 2026, built on DCGM 4.8.0,
  https://github.com/NVIDIA/dcgm-exporter/releases/tag/4.10.0). Its
  `etc/default-counters.csv` at the tag names fields with units
  (`DCGM_FI_DEV_GPU_TEMP_CELSIUS`, `DCGM_FI_DEV_BOARD_POWER_WATTS`,
  `DCGM_FI_DEV_XID_ERROR`, and commented out
  `DCGM_FI_DEV_GPU_THERMAL_THROTTLE_SECONDS_TOTAL`,
  `DCGM_EXP_XID_ERRORS_TOTAL`): older names in blog posts differ; use the
  tag's file. GitHub's DCGM tags stop at v4.7.0: **writer must verify DCGM
  4.8.0** in NVIDIA's release notes. DCGM supports "All NVIDIA Maxwell and
  newer non-datacenter (e.g. GeForce or Quadro) GPUs" with "limited DCGM
  functionality" (no policy notification, diagnostics at level 1 only);
  whether the exporter's defaults work on his laptop GPUs: writer must
  verify; the lab has a fallback.
- **NVIDIA "Xid Errors"** (Docs Hub, updated 4 December 2026,
  https://docs.nvidia.com/deploy/xid-errors/ and its
  `analyzing-xid-catalog.html`): each Xid with a mnemonic, the products it
  applies to, an immediate and an investigatory action from a fixed list
  (`RESTART_APP`, `RESET_GPU`, `RESET_GPU_DEFERRED`, `RESTART_BM`, `IGNORE`,
  `CONTACT_SUPPORT`, `REPORT_ISSUE`, `WORKFLOW_…`, `XID_154`).
- **ansible-core 2.22.1** (30 November 2026, Python 3.13 or later on the
  controller; https://pypi.org/project/ansible-core/) and the community
  package **Ansible 15.1.0** (1 December 2026). Documentation at
  https://docs.ansible.com/ (writer must verify the 2.22 addresses).
- **iPXE v2.0.0** (6 March 2026,
  https://github.com/ipxe/ipxe/releases/tag/v2.0.0: Secure Boot through a
  dedicated iPXE shim; prebuilt ISO, USB and network-boot binaries for
  x86-64 and AArch64); docs https://ipxe.org/docs. **dnsmasq 2.92** as
  Ubuntu 26.04 packages it (`2.92-1ubuntu0.5`,
  https://launchpad.net/ubuntu/+source/dnsmasq); the online man page is for
  the newest dnsmasq: check options against 2.92's changelog.
- **What real sites provision with**, each checked alive: **Warewulf
  v4.7.2** (4 November 2026; docs https://warewulf.org/docs/v4.7.x/, `wwctl
  image`, `node`, `overlay`, `configure`; pages "The Provisioning Process",
  "Bootloaders", "Using dnsmasq"); **OpenCHAMI** (Linux Foundation, since
  2023, https://github.com/OpenCHAMI: `bss`, `boot-service`, `magellan`,
  `coresmd` updated December 2026; no project-wide version, name
  repositories); **xCAT** (https://github.com/xcat2/xcat-core: "no longer
  sunsetted", kept "while there is community and user demand", Confluent
  recommended as successor; writer must verify its newest release).
- **Slurm 26.11** and **Kubernetes 1.37** as the schedulers outline pinned
  them (`/home/dev/.cache/learn-briefs/assign-schedulers.md`). Read for this
  outline: `upgrades.html` (order slurmdbd, slurmctld, slurmd, then login
  nodes and clients; "compatible with the three previous major releases",
  26.05, 25.11, 25.05; "Upgrades will not interrupt running jobs as long as
  SlurmdTimeout is not reached"; slurmd "in any number of groups");
  `scontrol reboot [ASAP] [nextstate={RESUME|DOWN}] [reason=…]`;
  `pam_slurm_adopt.html` (needs `PrologFlags=contain`; the session is
  adopted into the job's "external" step; `action_no_jobs` defaults to deny;
  `pam_systemd` conflicts); per-job `/tmp` in 26.11 is
  `NamespaceType=namespace/linux` (`namespace.html`; not the older
  `job_container/tmpfs`). Kubernetes'
  https://kubernetes.io/releases/version-skew-policy/: branches for 1.37,
  1.36, 1.35; HA API servers within one minor; kubelet never newer than the
  API server and up to three minors older; controller manager and scheduler
  up to one older; kubectl one either side; order API server, controllers,
  then kubelets after a drain.

Where an outline and a source disagree, the source wins; say so in your
report. "Writer must verify" marks what could not be confirmed here.

This is the fourth course of the stage "Infrastructure": the part of the job
that starts before the first job and never ends. Lean by title on
"Schedulers: Slurm and Kubernetes" ("Slurm from the inside: daemons and
their state" taught the daemons, MUNGE, `SlurmdTimeout` and the upgrade
ORDER as facts: here they become operations; never repeat it), "Networks and
interconnects", "Storage systems" (being outlined: teach no checkpoint I/O,
that is its "Checkpoints and burst buffers"), *Fluent Linux* ("Names, inodes
and permissions", "Services that stay up", "Asking the kernel what is going
on", "Working on a machine far away") and *Inference serving* (its
percentiles and queueing: use them, do not re-derive them). The next course,
"Datacentre and hardware", owns the BMC and the decoding of hardware error
records ("Reading hardware errors: memory, disks, GPUs"): say where the line
falls. After this course he can say what happens between power-on and a
running kernel, keep a fleet identical with code, write an alert that pages
only when it should, decide what to do with a node from a GPU error, compute
how often N nodes lose a job, plan a rolling upgrade inside the version
rules, find the holes in a shared login node and read a cluster's
accounting; and he has written a monitoring system that finds injected
faults.

What is and is not on this machine (Ubuntu 26.04.1, kernel 7.0, AArch64, 2
cores; checked 9 December 2026): no root, nothing may be installed. Absent:
dnsmasq, DHCP or TFTP servers, QEMU, Ansible, Prometheus, Grafana, any
exporter, `nvidia-smi`, `smartctl`, `sensors` (`/sys/class/hwmon` is empty;
`/sys/class/thermal` has cooling devices and no thermal zone). Refused:
`dmesg` ("read kernel buffer failed: Operation not permitted";
`kernel.dmesg_restrict` is 1) and the system journal ("You are currently not
seeing messages from other users and the system"). Usable unprivileged, may
be run for real, small: `systemctl --user` (the user manager is `running`)
and user timers; `journalctl --user`; `/proc/pressure/{cpu,memory,io}`;
`/proc/stat`, `meminfo`, `diskstats`, `loadavg`, `uptime`;
`/sys/devices/system/edac` (present, no memory controller); `chronyc
tracking` and `timedatectl show` (NTP-synchronised; mask the server name);
`fs.protected_symlinks` and `protected_hardlinks` are 1 but
`protected_regular` and `protected_fifos` are 0 here (re-read them; do not
assume Ubuntu's usual defaults); `/tmp` is 1777 on tmpfs; `curl`, `ss`,
`openssl`, OpenSSH 10.2p1 (`ssh-keygen` signs certificates offline); Python
3.14's standard library (`http.server` on 127.0.0.1 can serve the text
exposition format, `urllib` can scrape it); Rust. Every command for PXE,
dnsmasq, iPXE, Warewulf, Ansible, Prometheus, Alertmanager, Grafana, Loki,
DCGM, `nvidia-smi`, Slurm or Kubernetes is written from the named release's
documentation, marked **not run** where shown, listed in your report, and
shown with no output you did not see (describe it in words, or show the
documentation's example as such). Figures run documented rules (Prometheus's
from its source at v3.16.0) and say in their captions that they are models.

Files are `crates/learn-content/src/operations/<file>.rs`; lesson ids
`operations.<name>`. Prefixes `pxe-`, `iac-`, `prom-`, `gpuh-`, `fail-`,
`upg-`, `sec-`, `cap-` were checked unused (grep over
`crates/learn-content/src` and every outline in this folder).

The running example is the cluster of the schedulers lab, now his to
operate: three laptops on his home network, `tp` (the ThinkPad: Slurm
controller, `slurmdbd`, a compute node), `acer5` and `acer7` (compute nodes,
one Nvidia GPU each), partitions `debug` and `gpu`, accounts `mobility` and
`vision` (if `schedulers/lab.rs`, once written, names the hosts otherwise,
use its names). Where a number needs scale, the second example is a site of
**1 000 GPU nodes of 4 GPUs** under Slurm running the schedulers outline's
workloads: the model's, not a real site; say so. LUMI, Snellius and JUPITER
appear only with a page that says what is quoted. Rates and runtimes in
figures are the model's.

## 1. netboot.rs · `operations.netboot` · prefix `pxe-` · "Booting over the network"

Cover: power-on to running kernel as messages: firmware network boot (BIOS
PXE, UEFI PXE), DHCP (RFC 2131: DISCOVER, OFFER, REQUEST, ACK) in which the
client says it is a PXE client (option 60 "PXEClient") and its architecture
(option 93, RFC 4578, so BIOS and UEFI machines get different files), the
answer with `siaddr` or option 66 and the boot file (67); TFTP (RFC 1350:
512-byte blocks, lock-step; RFC 2348's `blksize`) for a small boot program
that fetches kernel and initramfs; Intel's PXE Specification 2.1 (1999:
writer must verify a public copy) and proxy DHCP as it defines it, a second
server that answers only PXE clients and gives NO address (dnsmasq's man
page: "another DHCP server on the network is responsible for allocating IP
addresses, and dnsmasq simply provides the information given in --pxe-prompt
and --pxe-service"); UEFI HTTP Boot (writer must verify the section in UEFI
2.11); iPXE v2.0.0 as what sites chain-load: scripts (`#!ipxe`, `dhcp`,
`kernel`, `initrd`, `boot`, `chain`), HTTP, the endless chain-load avoided
by matching option 175 (dnsmasq's `--dhcp-match`), Secure Boot through its
shim; the initramfs and its job of finding root (NFS, disk, or an image in
memory: next lesson); what goes wrong: two DHCP servers on one segment (a
client takes the first acceptable OFFER, so a stray server misconfigures
every device, phones included), TFTP blocked, a file for the wrong
architecture, a stale image; what sites run, a sentence each: Warewulf's
provisioning process (its steps, iPXE or GRUB), OpenCHAMI's boot script
service, xCAT; the safe order of the lab: a VM first (QEMU's user-mode
network has its own TFTP server: no root, nothing on the house network;
writer must verify the options for a named QEMU release), then an isolated
cable, then proxy mode.
Figures: `pxe-dora` (a message chart of client, home router, `tp` running
dnsmasq and a phone, stepped packet by packet with `op`, `yiaddr`, `siaddr`
and options 53, 60, 66, 67, 93 shown; toggles: dnsmasq full or proxy, client
BIOS or UEFI, the router's OFFER early or late; goals: the phone taking its
address from the laptop, and why the house would notice; proxy mode booting
the client with the phone untouched; a UEFI client handed a BIOS file);
`pxe-tftp` (a boot file of a size and block size he sets, lock-step over a
stated RTT and loss: blocks, retransmissions, seconds; beside it HTTP over
TCP under the networks course's model; goals: the block size that loads a 1
MiB iPXE in under a second at 1 ms RTT; a 100 MB kernel plus initramfs that
takes TFTP minutes and HTTP seconds); `pxe-chain` (firmware, PXE ROM, iPXE,
script, kernel, initramfs, root as a state machine driven by the DHCP
answers he picks; goals: the endless chain-load and its one-line fix; a boot
that reaches the initramfs and cannot find root); `pxe-scale` (N nodes
powered on at once against one server of stated bandwidth, with a stagger;
goal: the stagger that boots 1 000 nodes in ten minutes).
Calculations: TFTP blocks and round trips (1 MiB at 512 bytes is 2 048
blocks); minutes to boot N nodes; the fields a proxy sets and leaves zero;
option 93's value for x86-64 UEFI (RFC 4578 and IANA's registry: writer must
verify whether firmware sends 7 or 9 in practice).
Run here: nothing of DHCP, TFTP or iPXE (no listener on ports 67 or 69, no
root). Packets follow RFC 2131's layout in the model, asserted in tests; an
RFC 1350 read request may be shown as bytes the model built.
Next: what the node boots into.

## 2. config.rs · `operations.config` · prefix `iac-` · "Images and configuration as code"

Cover: after a year no two nodes are the same (a package updated by hand, a
file edited in an incident), and a job that runs on one fails on another;
two answers, used together: the stateless image, every node booting the same
read-only image into memory so a reboot restores it (Warewulf v4.7.2: an
image from a container image, `wwctl image import`/`build`, profiles,
overlays rendered per node: its "system" and "runtime" overlays and when
each applies, from its "Overlays" page), and its costs (RAM, a reboot per
change, logs that must leave the node); configuration management, a
description of the wanted state applied and re-applied to running machines:
Ansible (ansible-core 2.22.1): inventory and groups, plays, tasks, modules,
`become`, facts, handlers that run once when notified, Jinja2 templates,
roles; the property that makes it work, idempotence (the glossary: "An
operation is idempotent if the result of performing it once is exactly the
same as the result of performing it repeatedly without any intervening
actions"), so a second run changes nothing; modules idempotent by design
(`package`, `copy`, `template`, `lineinfile`, `systemd_service`: names
checked against 2.22) against `command` and `shell`, which are not unless
told (`creates`, `removes`, `changed_when`); `--check --diff` to see drift,
and drift as a scheduled check whose "changed" count is a metric (lesson 3);
push against pull (`ansible-pull`, agents in a sentence); secrets (Vault;
never in the image); what belongs where: kernel, drivers and libraries in
the image, identity and site settings in overlays or a playbook, and the GPU
driver with the kernel (DKMS rebuilds per kernel); everything in git: a
change to 1 000 nodes is a pull request; GitOps as the schedulers course's
control loop applied to configuration, in two sentences.
Figures: `iac-drift` (`tp`, `acer5`, `acer7` as rows of packages, a config
file's lines and a service's state; he edits one node by hand, then runs a
five-task playbook whose modules follow their documented idempotence;
per-host `ok`, `changed`, `failed`, `skipped` and the end state; a second
run; goals: `changed=0` everywhere on the second run; a `shell` task that
reports `changed` every time, and the `creates` fix; a handler that restarts
a service once though three tasks notified it); `iac-check` (the playbook in
check mode on a drifted node, with the diff; goal: find the hand edit from
the report alone); `iac-image` (a node as image plus overlays: he changes a
package, a site setting, a host name; which needs an image rebuild and
reboot, an overlay, or nothing; RAM taken by an image of the size he sets;
goals: the change that reboots every node; the image size that leaves jobs
under 90% of memory); `iac-roll` (a change to 1 000 nodes in batches,
`serial` and `max_fail_percentage` stopping it at a per-node failure rate of
the model's; goal: the batch size that never breaks more than 1%).
Calculations: tasks changed on a second run; RAM left with an in-memory
image; minutes for N hosts at `forks` (default 5: verify).
Run here: nothing; YAML from the 2.22 module pages, never output.
Next: watching what the nodes do.

## 3. metrics.rs · `operations.metrics` · prefix `prom-` · "Metrics, logs and alerts"

Cover: metrics, logs, traces in a sentence each; the SRE book's four golden
signals ("Monitoring Distributed Systems": latency, traffic, errors,
saturation) and Gregg's USE method; the SRE book and workbook are CC
BY-NC-ND 4.0 (their footers): short attributed quotes only, no adapted
figures or tables; Prometheus 3.16.0's model: series are a name and labels,
samples a millisecond time and a float; pull every `scrape_interval`
(default 1m; `scrape_timeout` 10s; `evaluation_interval` 1m) and `up` per
scrape; the text format (`text/plain; version=0.0.4`, `# HELP`, `# TYPE`,
escaped label values, a histogram as `_bucket{le=…}`, `_sum`, `_count` with
`+Inf` equal to `_count`; since 3.0 a scrape fails on a missing or
unsupported Content-Type), OpenMetrics 1.0 in a sentence; counter, gauge,
histogram, summary, and resets on restart; cardinality (a job id or user
name as a label is how a Prometheus runs out of memory); PromQL as alerts
need it: selectors, the 5-minute lookback (`--query.lookback-delta`) and
staleness markers; `rate` and `increase` exactly as `extrapolatedRate`'s
default path at v3.16.0: first and last sample, resets added back,
extrapolation to an edge when the edge sample is within 1.1 average
intervals, else by half an interval, the zero clamp (quote the source's
comments; say that 3.16's `anchored` and `smoothed` modifiers and start
timestamps take other paths); why a `rate` window needs several scrape
intervals (writer must find the documentation's own advice); `sum by`,
`avg_over_time`, `histogram_quantile` as `BucketQuantile` (linear within a
bucket, the second-highest bound when the rank falls in `+Inf`, NaN under
two buckets) and the error bucket bounds cause; native histograms in a
paragraph with their 3.16 status (`scrape_native_histograms` defaults to
false: writer must verify whether a feature flag remains); storage in a
paragraph (Gorilla's "average of 1.37 bytes per point, a 12x reduction";
3.16's `xor2` chunks named); alert rules: `expr`, `for` (pending, then
firing), `keep_firing_for`, the `ALERTS` series; Alertmanager 0.35.1:
routing, `group_by`, the three intervals, inhibition, silences; a good page
is a symptom and actionable; burn rates from the workbook's "Alerting on
SLOs": burn rate is the error rate over (1 − SLO), and for 99.9% over 30
days: page at 14.4 over 1 h with a 5 min short window (2% of budget), page
at 6 over 6 h with 30 min (5%), ticket at 1 over 3 days with 6 h (10%);
logs: journald, shipped to Loki 3.7.11 (labels, not full-text indexes), and
a counted log line as the best alert; node_exporter's collectors above.
Figures: `prom-rate` (a counter's samples at an interval he sets, with a
restart and a missed scrape he places; a window he drags and resizes; the
v3.16.0 default path drawn: samples used, extrapolated edges, result, beside
the naive difference over the window; goals: a window where extrapolation
adds over 20%; a reset that turns the naive answer negative; a two-interval
window that returns nothing); `prom-for` (a flapping temperature against a
threshold, a rule with `for:` and `keep_firing_for:` he sets, evaluated per
`evaluation_interval`; inactive, pending, firing over time and the
notifications after `group_wait` and `repeat_interval`; goals: the shortest
`for:` silent on the healthy flapping trace yet firing within ten minutes on
the fault; a `keep_firing_for` that turns three pages into one); `prom-burn`
(30 days of error rate with an incident he draws; budget left and the
workbook's alerts firing or not; goals: an incident that burns 5% and pages;
a slow leak only the ticket catches; an incident ended an hour ago that the
short window stops paging for); `prom-quantile` (a latency histogram whose
bounds he moves, data from a stated distribution, `histogram_quantile(0.99,
…)` against the true p99; goal: bounds within 5% of the truth, and bounds
50% off on the same data).
Calculations: `rate` from samples (worked for the test: samples at 5, 20,
35, 50 s of 100, 115, 130, 145, evaluated at 60 s over `[1m]`: 5 s and 10 s
to the edges, both under 16.5 s, so the increase 45 is scaled by 60 ÷ 45 to
60, a rate of 1.0 a second; with 100, 115, 5, 20 the increase is 35 after
the reset is added back); `histogram_quantile` by hand; burn rate and budget
spent (99.9% over 30 days is 43.2 minutes of full outage); series from
cardinalities; bytes a day at 1.37 a sample.
Run here: yes, small. A standard-library exporter on 127.0.0.1 serving
`/proc/pressure` and `/proc/loadavg` in the text format, scraped twice with
`curl`, `rate` worked by hand; `journalctl --user`; the `dmesg` refusal
(real). Prometheus, Alertmanager, Grafana, Loki: not run.
Next: the part that fails most in an ML cluster.

## 4. gpuhealth.rs · `operations.gpuhealth` · prefix `gpuh-` · "GPU health: errors, temperatures, throttling"

Cover: where a GPU reports: the driver's kernel log (`NVRM: Xid …`, shown
only as NVIDIA's documentation shows it: writer must find an example line),
`nvidia-smi` (`-q`; `--query-gpu=` fields such as `temperature.gpu`,
`clocks.sm`, `power.draw`, the clock-event or throttle reasons, whose field
names changed between drivers: writer must verify), and DCGM 4.8 (field
watches, `dcgmi health`, `dcgmi diag -r` levels; beyond level 1 not on
GeForce); Xids from the catalogue of 4 December 2026, by kind and action:
the application's own (13 graphics engine exception, 31 memory page fault:
`RESTART_APP`; 43 "GPU stopped processing": `IGNORE`); memory (48 double-bit
ECC; 63 row remapping event, `RESET_GPU_DEFERRED`; 64 remapping failure,
`RESET_GPU` then `CONTACT_SUPPORT`; 92 high single-bit rate; 94 contained,
`RESTART_APP`, against 95 uncontained, `RESET_GPU`: what containment means);
the GPU lost (79 "fallen off the bus", `CONTACT_SUPPORT`); firmware (119 GSP
RPC timeout, 120 GSP error, `RESET_GPU`); NVLink (74, A100 and H-class
only); Xid 154 stating the recovery needed ("Drain P2P", "Drain and Reset",
"GPU Reset Required", "node Reboot Required") and overriding the others in a
burst; row remapping against page retirement (which GPUs have which: writer
must verify in NVIDIA's documentation); heat: the GPU lowers its clocks at
the slowdown temperature and stops at shutdown (DCGM fields
`…_TEMP_SLOWDOWN_CELSIUS`, `…_TEMP_SHUTDOWN_CELSIUS`), and the power limit
caps it the same way; throttle reasons as counters of seconds (thermal,
power, sync boost, board limit, reliability); why throttling is training's
silent failure: a synchronous step waits for the slowest GPU (the tie to
"Measuring a network"), so alert on a node's clocks against its peers', not
on temperature alone; the site's decision table (per Xid and counter: drain,
reset, reboot, return the part) and Slurm's hook for it
(`HealthCheckProgram`, `HealthCheckInterval`; LBNL's Node Health Check
named, writer must verify its repository) that drains a sick node before the
next job; his GeForce cards have no ECC, remapping or NVLink, so the lab
watches temperature, clocks, power and Xids; this lesson decides what to DO
with a node, "Reading hardware errors" decodes the records.
Figures: `gpuh-heat` (a GPU as a stated thermal model: heat in from power,
out through a fan of a speed he sets, a thermal mass, and clocks stepped
down at the slowdown threshold; temperature, clock and throughput over time;
a fan he can fail; goals: the fan speed under which the clock falls below
base; a fan failure the temperature alert misses for ten minutes and the
clock-against-peers alert catches in one); `gpuh-xid` (fifteen log lines of
the catalogue's kinds with bus and process ids; he classifies each by
immediate action and the figure tallies what the node needs, ending in an
Xid 154 burst; goals: all fifteen classified; the line after which the node
must be drained); `gpuh-step` (64 GPUs in a synchronous step, one throttled
to a clock share he sets: step time and GPU-hours lost a day; goal: the
share at which the job loses a tenth of its speed); `gpuh-policy` (a
decision table he fills, run against a scripted week on 16 nodes: drained
nodes, killed jobs, faults let through; goal: no uncontained error let
through and no node drained for an application's own fault).
Calculations: step time with one slow GPU of N; GPU-hours lost a day;
seconds throttled from a counter's `rate`; the action for an Xid.
Run here: nothing of a GPU; log lines parsed as text by the model, in
NVIDIA's documented shapes; the GPU tools not run.
Next: failure as a rate.

## 5. failure.rs · `operations.failure` · prefix `fail-` · "Failure: what breaks, how often, how to tell"

Cover: the arithmetic first: independent nodes failing at rate λ give N
nodes the rate Nλ, so P(no failure in t) = e^(−Nt/MTBF); worked: a node MTBF
of 5 years (43 800 h, the model's) gives 1 000 nodes 43.8 hours, and a
64-node 24-hour job a 3.4% chance of meeting a failure; the field studies,
each with venue and real numbers: Schroeder and Gibson, "A large-scale study
of failures in high-performance computing systems" (DSN 2006; LANL's public
data, about 23 000 failures on more than 20 systems over 9 years; rates
"ranging from 20–1000 failures per year"; times between failures Weibull
with decreasing hazard, shape about 0.7 to 0.8; repair times lognormal;
hardware the largest root cause, "30% to more than 60%"); Schroeder and
Gibson, "Disk failures in the real world: What does an MTTF of 1,000,000
hours mean to you?" (FAST 2007: datasheets imply at most 0.88% a year, field
rates "typically exceed 1%, with 2-4% common and up to 13%"); Schroeder,
Pinheiro and Weber, "DRAM Errors in the Wild" (SIGMETRICS 2009: 25 000 to 70
000 errors per billion device hours per Mbit, more than 8% of DIMMs a year,
hard errors dominate); Meza and others at Facebook on DRAM (DSN 2015) and
flash (SIGMETRICS 2015), Schroeder and others at Google on flash (FAST
2016): writer must take one finding with its number from each; GPUs:
Ostrouchov and others, "GPU Lifetimes on Titan Supercomputer" (SC20:
failures from resistor corrosion, hazard higher with heat and distance from
cool air) and Tiwari and others (HPCA 2015) on Titan's GPU errors: writer
must verify every number; training: "The Llama 3 Herd of Models" (arXiv
2407.21783): 466 interruptions in a 54-day snapshot on 16 384 H100s, 47
planned, 419 unexpected, about 78% of those hardware or suspected hardware,
GPU issues the largest category at 58.7% (one every 3.1 hours; take the
per-cause split from the paper's table, not the press); the bathtub curve
and burn-in (the next course's "Firmware and burn-in"); correlated failures
(a power supply, switch or driver release takes many nodes: independence is
the model's, not the world's); what a job does: Young's interval √(2δM)
(CACM 1974) and Daly's higher-order estimate (FGCS 2006), worked for δ = 5
min and M = 43.8 h: about 162 and 159 minutes (I/O of checkpoints is the
storage course's); how to TELL: heartbeats and timeouts, probes, down
against slow (gray failure: Huang and others, HotOS 2017); availability MTBF
÷ (MTBF + MTTR).
Figures: `fail-mtbf` (node MTBF, node count, job length: system MTBF, chance
of a failure, expected work lost with and without checkpoints at Young's
interval; goals: the node count at which a 24-hour job fails more often than
not; the interval that halves expected loss); `fail-bathtub` (infant, random
and wear-out hazards he weights, and a burn-in time; goal: the burn-in that
removes 90% of infant failures); `fail-weibull` (times between failures from
an exponential and from a Weibull of the same mean and a shape he sets: the
chance of a second failure within an hour of the first; goal: show at shape
0.7 why a node that just failed should be drained, not trusted); `fail-gray`
(eight nodes, one degrading slowly and one dying cleanly, watched by a
heartbeat, a latency probe and a comparison with peers; goal: a detector set
that catches the gray failure within an hour with no alarm on the healthy
seven).
Calculations: system MTBF; survival of a job; Young's and Daly's interval;
annual rate from an MTTF (8 760 ÷ 1 000 000 = 0.876%); availability; the
Llama 3 interval (54 × 24 ÷ 419 ≈ 3.09 h).
Run here: the models only; study numbers cited to table or page.
Next: changing a cluster while it works.

## 6. upgrades.rs · `operations.upgrades` · prefix `upg-` · "Upgrades without stopping the cluster"

Cover: upgrades never stop (kernel CVEs, drivers, the scheduler, firmware);
a maintenance window (machine idle, queue drained first: the schedulers
course's maintenance reservation) against a rolling upgrade (versions mixed
for a while); the rules that make mixing safe: Slurm 26.11's (above; back up
`StateSaveLocation` and the database first, and the database conversion that
can take long and cannot be undone, from `upgrades.html`); draining:
`scontrol update nodename=… state=drain reason=…` (running jobs finish,
nothing new starts) and `scontrol reboot ASAP nextstate=RESUME reason=…`
(drain, reboot when idle, return by itself), and the states `sinfo` then
shows (writer must verify the names in 26.11); the rolling upgrade as a
budget: at most k nodes out, each out from the start of its drain to its
return, drain time set by the running jobs' time limits (the tie to honest
limits); Kubernetes 1.37's skew rules (above), `kubectl cordon` and `drain`
evicting through the Eviction API, PodDisruptionBudgets (`minAvailable`,
`maxUnavailable`) that block an eviction which would break them, `kubeadm
upgrade` in a sentence; the GPU driver as the hard case (it must match the
kernel, and containers' CUDA needs a minimum driver: the rule of the
Apptainer lesson, by name), so driver and kernel move together in the image;
kernel live patching (`Documentation/livepatch/livepatch.rst` at v7.0: what
it cannot patch; Canonical's Livepatch named) defers a reboot, never avoids
it; canaries: one node, the site's test jobs and lesson 3's metrics before
the next batch; rollback: a reboot into the previous image when stateless,
hard with packages and schema changes; why a site runs a long-term line such
as Prometheus 3.13.
Figures: `upg-skew` (components as version chips, Slurm's slurmdbd,
slurmctld, three slurmd and clients, or Kubernetes' API servers, controller
manager, scheduler, kubelets and kubectl; he raises one at a time and every
pair is checked against the documented rule, a broken pair marked with its
words; goals: Slurm 25.05 to 26.11 in the fewest legal steps; Kubernetes
1.34 to 1.37 where a kubelet must move before the control plane can);
`upg-roll` (16 nodes with jobs whose remaining times follow a stated
distribution, a budget k and a policy (drain and wait, or `reboot ASAP`):
nodes draining, rebooting, back; node-hours lost and the finish time; goals:
done within a day losing under 10%; the budget past which the queue's wide
job cannot start until the end); `upg-pdb` (a node drain against three
Deployments with budgets he sets, evictions allowed or refused one by one;
goal: a budget that blocks the drain for ever, and the change that lets it
finish without losing availability); `upg-canary` (waves after a canary
against a defect that hits 30% of nodes; goal: sizes that keep harm under
2%).
Calculations: which versions may talk; node-hours lost at a budget; drain
time from time limits; evictions a budget allows.
Run here: nothing of Slurm or Kubernetes; `/sys/kernel/livepatch` (present,
empty) may be shown.
Next: the people on the machine.

## 7. security.rs · `operations.security` · prefix `sec-` · "Security on a shared machine"

Cover: hundreds of users who are not admins share login nodes, file systems
and compute nodes; the file system as first boundary: users, groups, modes,
and a project directory with the setgid bit so files keep the group (go
further than "Names, inodes and permissions": ACLs with `setfacl` in a
paragraph, not installed here; a home directory at 755 leaks everything);
`/tmp` on a login node: 1777 and the sticky bit, and the race it still
allows (a predictable name created first by another user, as a symlink to a
victim's file or a file the attacker owns); `fs.protected_symlinks`,
`protected_hardlinks`, `protected_regular`, `protected_fifos` (kernel
`Documentation/admin-guide/sysctl/fs.rst` at v7.0: what each refuses) and
this server's real values; the fixes: `mkstemp`/`mktemp`, a private `/tmp`
per job (`NamespaceType=namespace/linux`) or per login (`pam_namespace`;
`PrivateTmp=` for services); `ps` showing other users' command lines with
secrets in them (`hidepid` on `/proc`: writer must verify its values at
v7.0); compute nodes only for users with a job there (`pam_slurm_adopt`,
above); the cluster's own key (MUNGE's, or `slurm.key` for `auth/slurm`, as
the schedulers outline pinned them): whoever reads it can act as anyone, so
its mode is the cluster's security; SSH certificates (`ssh-keygen -s` with
`-I`, `-n` principals and `-V` validity; `TrustedUserCAKeys` in
`sshd_config`; OpenSSH 10.2's man pages) so access expires by itself;
multi-factor on login nodes (writer must find a European site's public page
that requires it); unprivileged user namespaces as attack surface, which is
why Ubuntu restricts them (the schedulers course showed the refusal); CVE
triage (the kernel is its own CVE authority since 2024: writer must verify
date and volume on kernel.org); the May 2020 intrusions from EGI CSIRT's own
report "Attacks on multiple HPC sites"
(https://csirt.egi.eu/academic-data-centers-abused-for-crypto-currency-mining/,
last updated 18 May 2020): incidents #EGI20200421 and #EGI2020512, entry
with stolen SSH credentials used to hop between sites, some victims finding
compromised SSH binaries, Monero miners run at night from cron, SOCKS
proxies and tunnels, the Diamorphine rootkit, a set-user-id binary for
privilege escalation and a log cleaner; ARCHER returning with a
passphrase-protected key plus a password (writer must find EPCC's own
statement); the lessons: credentials are the perimeter, a key without a
passphrase on a shared file system is one, a miner shows in metrics as CPU
at night with no job, and auth logs leave the node because a rootkit cleans
the node's own.
Figures: `sec-modes` (a project tree with owners, groups, modes and the
setgid and sticky bits he toggles; four users (owner, member, other project,
outsider) try read, write, delete, rename, and the kernel's check is played;
goals: members edit each other's files and outsiders read nothing; the one
bit that lets a member delete a colleague's file, and the bit that stops
it); `sec-tmp` (a victim's script writing `/tmp/out.txt` and an attacker who
creates names first, under each `protected_*` setting, with `mkstemp` or a
private `/tmp`; goals: the settings, this server's among them, under which
the attacker still reads the output; the one change in the victim's code
that ends it); `sec-cert` (a certificate as fields: key, principals,
validity, serial, options; servers trusting a CA; he signs, waits, revokes;
goal: access to compute nodes for one working day and nowhere else);
`sec-spread` (the 2020 intrusion as a graph of sites, accounts and keys; he
sets which keys are reused and which have passphrases and steps the
attacker; goal: the fewest changes that stop the spread at the first site).
Calculations: the octal mode for a policy; who may delete with and without
the sticky bit; a certificate's validity in seconds from `-V`.
Run here: yes, small. `stat` on `/tmp` and the four
`/proc/sys/fs/protected_*` values; `umask` and modes in a scratch directory;
`ssh-keygen` making a throwaway CA, signing a throwaway key and printing it
with `ssh-keygen -L -f` (real output; no `sshd`). Slurm, PAM modules and
Apptainer from documentation, not run.
Next: counting what was used.

## 8. capacity.rs · `operations.capacity` · prefix `cap-` · "Capacity, accounting and users"

Cover: utilisation as allocated over available node-hours, and why 100% is
not the goal: wait grows without bound towards full (*Inference serving*'s
queueing by name; for c nodes the Erlang C formula gives the chance a job
waits and the mean wait: state it and its source, with the caveat that jobs
are neither exponential nor one node wide, so it is a model); Slurm 26.11's
accounting: `sacct` (`Elapsed`, `AllocTRES`, `TRESUsageInTot`, `MaxRSS`,
`State`; `--format`, `--starttime`), `sreport` (`cluster utilization`,
`cluster AccountUtilizationByUser`, `user topusage`, `-t` for units: names
from its page), `AccountingStorageTRES` to count GPUs, `sshare` by name;
efficiency (four GPUs asked, one used); real budgets: LUMI
(https://docs.lumi-supercomputer.eu/runjobs/lumi_env/billing/:
CPU-core-hours and GPU-hours, `standard` billed 128 core-hours a node an
hour whatever is used, `small` and `debug` by core or 2 GB memory slice,
storage in TB-hours with flash at ten times the rate, `lumi-allocations`;
re-read each rule) and Snellius's SBUs as the schedulers outline pinned them
(writer must verify every Snellius number on SURF's current pages); users:
associations and limits in `sacctmgr` (`GrpTRESMins`, `MaxJobs`, `MaxWall`
from `resource_limits.html`: writer must verify), offboarding (an account
outliving its owner is a credential: lesson 7); energy: PUE (facility over
IT power) and what sites publish (CSC reports for LUMI's Kajaani centre a
PUE of about 1.04 without heat reuse and 1.24 with it, its waste heat going
to Kajaani's district heating: writer must take the numbers and date from
CSC's own page), power per GPU rack against an air-cooled rack (one sourced
number; "Cooling: air, liquid, and what limits density" of the next course
by name), energy per job from GPU power counters and Slurm's
`AcctGatherEnergyType` (`acct_gather.conf.html`); forecasting demand from
the queue's history, in a paragraph.
Figures: `cap-queue` (c nodes, an arrival rate he sets, a stated mean job
length: utilisation, share of jobs that wait and mean wait by Erlang C
beside a seeded simulation of the queue; goals: the utilisation at which 1
000 nodes with 4-hour jobs pass an hour's mean wait; the same target met at
higher utilisation by a larger machine, and why pooling helps); `cap-report`
(a month of `sacct`-like rows for the two accounts; he picks a report
(utilisation, by account, by user, efficiency) and a billing rule, LUMI-like
or SBU-like; goals: the user billed three times the GPU-hours he used; the
account over its fair share though under its budget); `cap-budget` (a
project's GPU-hours for a year and a planned burn of fine-tunes, sweeps and
nightly builds; goal: the plan that lasts the year with a 10% margin);
`cap-energy` (a rack's IT power at a utilisation he sets, a PUE and an
electricity price as stated inputs: kWh and euros a month, and one training
job's energy; goal: the PUE change worth as much as switching off a stated
share of idle nodes).
Calculations: utilisation from node-hours; Erlang C for c = 2 by hand; a
job's billed units under LUMI's rules; months a budget lasts; kWh and euros
at a stated PUE and price (the price is the model's).
Run here: nothing of Slurm; records use `sacct`'s field names.
Next: the lab.

## Lab. lab.rs · `operations.lab` · "From bare metal to a dashboard, on your own laptops"

(Follow `brief-lab-data.md`.) Material: `learn/labs/operations/` (the
part-one scripts, a commented dnsmasq configuration, an iPXE script, an
Ansible inventory and playbook, Prometheus, Alertmanager and Grafana files,
a `README.md`). The map's project title "Provision, monitor, break, repair"
names lab and build together: the lab has the title above, the build keeps
the map's.

Part one, on the server, run here by you: (1) `exporter.py` (standard
library) serves a counter, a gauge from `/proc/pressure/cpu` and a histogram
on 127.0.0.1, read with `curl -s` and `curl -sI`; (2) `scrape.py` scrapes
every 5 s for a minute; he predicts the counter's `rate` over the last 30 s
by lesson 3's rule before the script prints it, then predicts what an
exporter restart does; (3) a `systemd --user` service and timer from the
material run the scrape every minute, read with `journalctl --user -u`; (4)
a short load in `systemd-run --user --scope -p CPUQuota=50%` with
`/proc/pressure/cpu` before and after (questions on direction, not his
numbers); (5) `dmesg` refused, and why; a material file of Xid and
disk-error lines shaped as the documentation shows them, classified by
`xids.py`; (6) `chronyc tracking` and `timedatectl show`, and the `timex`
metric a drift alert would use.

Part two, on his laptops with root: every task **NOT RUN**, from the named
releases' documentation, expected output in words, never an invented
transcript; the first text step says his run is the test of this lab and
asks him to note what differs. (7) The safe start: a QEMU VM on `tp`
network-booted through QEMU's own TFTP into iPXE v2.0.0's prebuilt binary
and a script that loads Ubuntu 26.04's netboot kernel and initramfs over
HTTP from `tp` (writer must verify the image addresses and QEMU options); no
root, nothing leaves the laptop. (8) A text step before any real boot: a
second full DHCP server on the house network answers every device's
DISCOVER, so phones and the television may take an address, gateway or DNS
from the laptop and lose the internet; proxy mode
(`dhcp-range=<subnet>,proxy`) answers only PXE clients with no address, so
the router stays in charge; safest, a cable or switch between `tp` and the
target alone, with full DHCP on that interface only (`interface=`,
`bind-interfaces`). (9) The real boot of `acer5` from `tp`: dnsmasq 2.92
with `enable-tftp`, `tftp-root`, `dhcp-match=set:ipxe,175`, `pxe-service`
lines for x86-64 UEFI, iPXE's `ipxe.efi` or its shim, and the firmware
settings (network boot, order, Secure Boot); a laptop without Ethernet needs
a USB adapter whose PXE support depends on the firmware: if `acer5` will not
boot, step 7 is the lab's path. (10) Ansible against the three laptops:
inventory, `ansible all -m ansible.builtin.ping`, a playbook installing
chrony, the two project groups, a user, and node_exporter 1.13.1 from its
tarball as a systemd unit; run twice (`changed=0`); a hand edit on `acer7`
found by `--check --diff`. (11) Prometheus 3.16.0 and Alertmanager 0.35.1 on
`tp` as units, scraping all three; dcgm-exporter 4.10.0 on the Acers (writer
must verify which documented path runs without Kubernetes) or, if GeForce
support leaves fields empty, a timer writing `nvidia-smi
--query-gpu=temperature.gpu,clocks.sm,power.draw
--format=csv,noheader,nounits` into a `.prom` file for the textfile
collector (fields checked with `--help-query-gpu`); Grafana 13.4.0 with one
golden-signals dashboard; logs in Loki 3.7.11 with its documented agent
(Promtail's status in 3.7: writer must verify) or `journalctl` over SSH.
(12) Lesson 3's rules (node down, disk filling by `predict_linear`, memory
pressure from PSI, GPU temperature and clocks, clock offset), `promtool
check rules`, Alertmanager to a local webhook script. (13) Break and repair,
each predicted first and inside a limit he sets: a small loop-mounted file
system filled (never `/`), a memory hog under `systemd-run --scope -p
MemoryMax=`, node_exporter stopped on `acer7`, the cable pulled, a GPU load
while he watches the clocks, a clock moved with `date -s` then `chronyc
makestep`: which alert fires, after how long and why (`for:`, `group_wait`),
then each resolves. (14) Take it all down, dnsmasq first, as a checklist.
One-laptop fallback for 10 to 13: QEMU or LXD guests (writer names one
release); no real boot, GPU per node, pulled cable or fan.
Next: the build.

## Build. build.rs · "Provision, monitor, break, repair"

(Follow `brief-build-data.md`.) Starter `learn/builds/cluster-watch/`,
reference `learn/builds/.reference/cluster-watch/`, build id `watch` (unused
in `learn/builds/` and every outline). Standard library only, no `unsafe`,
no threads needed. A small monitoring system in the manner of Prometheus and
Alertmanager, graded entirely by tests on any machine: network boot and
configuration as code cannot be graded without root and three machines, so
they are the lab. About 1 200 lines for him (600 to 1 500). Time is virtual
(integer milliseconds); only milestone 8's binary reads a clock.

The starter GIVES, complete, tested and marked as given (as `table-log` gave
its JSON module): (a) a parser for the PromQL subset evaluated here, to a
documented AST (selectors with `=`, `!=`, and `=~` limited to literal
alternation; ranges; `offset`; the functions below;
`sum`/`avg`/`max`/`min`/`count` with `by`/`without`; arithmetic and
comparisons with `bool`; one-to-one matching with `on`/`ignoring`), and a
reader for the small rules format of milestone 7; (b) a **simulated
cluster**: seeded, in virtual time, 16 nodes with CPU, memory, disk, network
error counters, a clock offset, one GPU each (temperature, SM clock, power,
throttle seconds, Xid counts by code) and a small Slurm-like queue (running,
pending, drained), each node serving a text-format page, healthy with daily
cycles, bursts, noisy temperatures and an occasional missed scrape, so naive
thresholds misfire; and a **fault injector** that starts, at a seeded time,
a disk filling, a memory leak, a fan failure with throttling, a flapping
link, an ECC storm (Xid 48, then 63, then 94), a drifting clock or a silent
node. The README states the model as the model's choices.

Milestones:
1. the exposition format: parse a page (`HELP`, `TYPE`, escaped labels,
   `NaN`, `+Inf`, timestamps, histogram families) with typed errors, never a
   panic, refusing what the format forbids (two `TYPE` lines, a histogram
   without `+Inf`); write it back; round trips and a corpus of malformed
   pages;
2. the store: series by sorted labels, an inverted index whose postings are
   intersected for a selector; chunks of up to 120 samples encoded as
   Prometheus's float chunk at v3.16.0 (`tsdb/chunkenc/xor.go`: millisecond
   times, delta-of-delta in classes of 14, 17, 20 and 64 bits, XORed values
   with leading-zero and length fields as in Gorilla, Pelkonen and others,
   VLDB 2015, whose classes were 7, 9, 12 and 32 bits on second timestamps:
   the README sets the two side by side); every chunk decodes to exactly
   what was written, NaN payloads and the stale marker included (`StaleNaN`
   in `model/value`: writer must verify the constant), bytes asserted for
   hand-worked sequences; no byte compatibility with Prometheus is claimed
   (none could be checked on the server);
3. selection and staleness: instant selectors with the 5-minute lookback and
   stale markers, left-open range windows, `offset`; `up` and
   `scrape_duration_seconds` written per scrape, stale markers for vanished
   series and failed targets (tests from 3.16.0's "Staleness");
4. functions: `rate`, `increase`, `delta` as `extrapolatedRate`'s default
   path (resets, the 1.1 threshold, half an interval, the zero clamp,
   nothing under two samples), `avg_over_time`, `max_over_time`, `deriv` and
   `predict_linear` (least squares, same file), `histogram_quantile` as
   `BucketQuantile` with its monotonicity fix
   (`ensureMonotonicAndIgnoreSmallDeltas`: writer must read it); every
   expected value worked by hand in the test's comment, the lesson's 1.0 a
   second and 35 among them;
5. aggregation and operators: `sum by` and friends, arithmetic, comparisons
   as filters and with `bool`, one-to-one matching, the error for
   many-to-one without a modifier; recording rules;
6. alerting: `for` and `keep_firing_for`, inactive, pending and firing per
   label set, the `ALERTS` series, each transition's tick asserted; an
   Alertmanager subset: a routing tree with matchers and `continue`,
   `group_by`, the three intervals with 0.35.1's defaults, inhibition with
   `equal` (a node-down alert mutes the rest of that node) and silences;
   output is a log of notifications in virtual time, tested exactly;
7. the drill: his rules for the simulated cluster; tests run 20 seeded
   healthy days with no alert allowed, and each fault on several seeds,
   where the right alert must fire for the right node within the README's
   deadline (set so a good rule meets it with a sensible `for:`), with one
   notification left for a silent node after inhibition; a test refuses
   rules that read the injector's own state: only signals the nodes expose;
8. the real thing: `watch scrape <url>` and `watch run --config <file>` over
   HTTP/1.1 with `std::net::TcpStream` (GET, `Content-Length` or chunked, a
   timeout); one test serves a page from a thread on 127.0.0.1 and skips
   with one clear line if it cannot bind; an optional part, NOT test-graded
   and NOT RUN by the writer, points it at the lab's exporters and compares
   its `rate` with Prometheus's (why they may differ, in the README:
   unaligned scrapes, start timestamps).

Tests are deterministic apart from milestone 8's loopback test; the
reference suite runs in well under a minute on two shared cores. Measures
(he predicts first): bytes a sample on the simulated and on a constant
series, beside Gorilla's 1.37 and a raw pair's 16; samples appended and
queries a second for `sum by (node) (rate(x[5m]))` over 1 000 series and 6
hours; detection time per fault against its `for:`; false alarms on 100
healthy seeded days, his rules against a naive threshold set.

The map's description promises what only the lab can do; change it in
`map.rs` to: "Your own monitoring system, with a compressed time-series
store, PromQL's rate and quantiles and Alertmanager's grouping, that must
find faults injected into a simulated cluster from its signals alone; then,
on your own laptops, network boot, Ansible and a real Prometheus." The title
stays "Provision, monitor, break, repair": the lab is where the provisioning
of the title happens, as the schedulers lab carries its build's cluster.

