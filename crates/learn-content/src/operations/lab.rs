//! The lab: from bare metal to a dashboard, on your own laptops.
//!
//! Its material is under `learn/labs/operations`: a small exporter
//! (`exporter.py`) and a scraper that computes `rate()` as Prometheus does
//! (`scrape.py`), a user service and timer, a kernel log and a sorter for
//! its GPU Xids and disk errors (`xids.py`), dnsmasq and iPXE files for
//! network boot, Ansible playbooks, and a Prometheus, Alertmanager and
//! node_exporter set-up with lab and production rules. Part one was run on
//! the course's 2-core ARM server as an ordinary user; part two on the
//! learner's laptops on 10 December 2026 (Run 37 of the laptop runs). What
//! could not be run is marked so. The tests recompute `rate()` from the
//! quoted samples, the alert's worst delay from the configuration files,
//! and every other answer.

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
    Lesson::new(
        "operations",
        "lab",
        "From bare metal to a dashboard, on your own laptops",
        90,
    )
    .lab()
    .summary("Serve metrics from a small exporter and compute rate() by hand across a restart and a missed scrape, run a scrape from a systemd timer, throttle a load inside a cgroup and read its pressure, sort GPU Xids and disk errors from a kernel log, then on your own laptops check a network-boot set-up without starting it, keep a laptop as code with Ansible's check mode, run Prometheus and Alertmanager over the cable, and break four things on purpose to watch each alert fire and resolve.")
    .text(
        r#"*Capacity, accounting and users* ended with "Put a rack's power into kWh and euros at a stated PUE and price." and "Next: the lab." Here it is: the course's machinery on machines you can reach, in two parts.

**Part one** needs one Linux machine and no root: your server. You serve metrics from a small exporter, scrape it as Prometheus would and compute `rate()` by hand, run the scrape from a systemd timer, throttle a load inside a cgroup and read its pressure, and sort a kernel log's GPU and disk errors. Every output quoted in part one came from the course's server, a 2-core ARM virtual machine (aarch64, kernel 7.0, Python 3.14.4, systemd 259), whose host name is shown as `(server)`. Nothing in part one needs sudo, installs anything or loads a kernel module; everything that listens binds 127.0.0.1.

**Part two** needs your laptops, and sudo on laptopone for two steps: Ansible's check run, which runs its modules as root but changes nothing, and the loop-file break. It checks a network-boot set-up without starting it, keeps a laptop as code with Ansible, runs Prometheus and Alertmanager over the cable between laptopone and laptoptwo, and breaks four things on purpose. Its first step says which parts were run and which were not."#,
    )
    .task(
        r##"**Get the lab, and serve some metrics.** From the root of the repository, on your server:

```bash
cp -r learn/labs/operations ~/ops-lab
```

```bash
cd ~/ops-lab
```

Read `README.md` first, then each program before you run it. The exporter listens on 127.0.0.1 only; check that its port is free (the count must be 0), start it in the background and keep its process ID:

```bash
ss -ltn | grep -c ':19464 '
```

```bash
python3 -I exporter.py 19464 &
```

```bash
EXP=$!
```

It prints `serving http://127.0.0.1:19464/metrics`. Fetch the page twice:

```bash
curl -s http://127.0.0.1:19464/metrics
```

```bash
curl -s http://127.0.0.1:19464/metrics
```

On the course's server, the second answer:

```
# HELP lab_requests_total GET requests for /metrics this process has answered.
# TYPE lab_requests_total counter
lab_requests_total 2
# HELP lab_cpu_pressure_some_ratio Share of the last 10 s in which some task waited for a CPU.
# TYPE lab_cpu_pressure_some_ratio gauge
lab_cpu_pressure_some_ratio 0.4236
# HELP lab_request_seconds Time this process took to build an answer to /metrics.
# TYPE lab_request_seconds histogram
lab_request_seconds_bucket{le="0.0005"} 1
lab_request_seconds_bucket{le="0.001"} 1
lab_request_seconds_bucket{le="0.0025"} 1
lab_request_seconds_bucket{le="0.005"} 1
lab_request_seconds_bucket{le="0.01"} 1
lab_request_seconds_bucket{le="+Inf"} 1
lab_request_seconds_sum 0.000275
lab_request_seconds_count 1
```

The text format of lesson 3: a `HELP` and a `TYPE` line per metric, then samples. The counter counts the answer it is in, so the first fetch read 1 and this one 2; the histogram holds one observation fewer, because an answer's own time is known only after it is written. Its buckets are cumulative: every `le` counts the requests at or under it. The gauge is `avg10` of the `some` line of `/proc/pressure/cpu` as a share; the server was busy with other work. The headers, and a path the exporter does not serve:

```bash
curl -sI http://127.0.0.1:19464/metrics
```

```
HTTP/1.0 200 OK
Server: BaseHTTP/0.6 Python/3.14.4
Date: Thu, 10 Dec 2026 07:58:22 GMT
Content-Type: text/plain; version=0.0.4; charset=utf-8
Content-Length: 731

```

```bash
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:19464/
```

`404`. Leave the exporter running: the next three tasks use it. If `ss` counted 1, another program holds the port: pick another port and use it everywhere below."##,
    )
    .about(
        "rate30",
        "Before the next task: `scrape.py` will fetch the page every 5 s for 60 s and nothing else will fetch it, so the counter goes up by exactly one per scrape. It then computes `rate()` over the last 30 s, evaluated half an interval after its last scrape, by the five steps of lesson 3. What rate does it print, in requests a second?",
        0.2,
        0.001,
        "a second",
        "0.2. The window (32.5, 62.5] holds the six scrapes from 35 s to 60 s: 5 increments over the 25 s between them. Each edge of the window is 2.5 s from the nearest sample, under 1.1 average intervals, so the sampled 25 s is extended to the full 30 s: the increase is 5 × 30 / 25 = 6, and the rate 6 / 30 = 0.2. That is one request every 5 s, as it should be.\n\nThe tempting answer is 5 / 30, about 0.17: the difference between the last and the first sample, divided by the window. Prometheus extrapolates to the edges because the samples never sit exactly on them; without that, every rate would read low by the share of the window outside the first and last samples.",
    )
    .choice(
        "restart",
        "Same scraper, but between its 45 s and 50 s scrapes you stop the exporter and start it again at once. The new process starts its counter at 0, and its first answer reads 1. What does the scraper print for the rate over the last 30 s?",
        &[
            "0.2 again: the drop from 16 to 1 is read as a reset, the 16 is added back, and the new process's answers count as before",
            "A negative rate: the last value is below the first",
            "About 0.1: the count before the restart is lost",
            "Nothing: a series with a reset has no rate",
        ],
        0,
        "0.2 again. Step 2 of `extrapolatedRate` adds back the value before every fall, so 14, 15, 16, 1, 2, 3 is an increase of 3 − 14 + 16 = 5 over the 25 s sampled, the same as without the restart. A counter that restarts at 0 loses nothing that `rate()` needs, as long as no increment falls between the last scrape of the old process and the end of it.\n\nWhat does lose something is a missed scrape. If the exporter is down when a scrape comes, that scrape fails, the window holds one sample fewer and one increment fewer, and the rate drops: the run below shows 0.16. Nothing negative ever comes out of `rate()`.",
    )
    .task(
        r##"**Scrape it, then restart it under the scraper.** First, a plain minute:

```bash
python3 -I scrape.py http://127.0.0.1:19464/metrics --every 5 --for 60 --window 30
```

On the course's server, 13 lines and the result (the counter had reached 28 from earlier fetches):

```
  0.00 s  lab_requests_total 29
  5.00 s  lab_requests_total 30
...
 55.00 s  lab_requests_total 40
 60.00 s  lab_requests_total 41
over (32.50, 62.50]: 6 samples, 0 resets, increase 6.0000, rate 0.2000 a second
```

Now the restart. Run the scraper in the background into a file, wait for its 45 s line (or the first after it), then stop the exporter by its process ID and start it again:

```bash
python3 -I scrape.py http://127.0.0.1:19464/metrics > scrape.log &
```

```bash
S=$!
```

```bash
until grep -q '^ 4[5-9]\.' scrape.log; do sleep 0.2; done
```

```bash
kill $EXP
```

```bash
python3 -I exporter.py 19464 &
```

```bash
EXP=$!
```

```bash
wait $S
```

```bash
cat scrape.log
```

The course's run, with an exporter started afresh just before (so its counter began low), read 7 to 16, then 1, 2, 3, and printed `over (32.50, 62.50]: 6 samples, 1 resets, increase 6.0000, rate 0.2000 a second` (that run came before a fix to the plural; yours prints `1 reset`). Do it once more with a gap: the same commands, but put `sleep 6` between `kill $EXP` and starting the exporter, so that the 50 s scrape finds nothing listening:

```bash
sleep 6
```

On the course's server:

```
...
 40.00 s  lab_requests_total 12
 45.00 s  lab_requests_total 13
 50.00 s  scrape failed: <urlopen error [Errno 111] Connection refused>
 55.00 s  lab_requests_total 1
 60.00 s  lab_requests_total 2
over (32.50, 62.50]: 5 samples, 1 reset, increase 4.8000, rate 0.1600 a second
```

Five samples, 11, 12, 13, 1, 2: an increase of 2 − 11 + 13 = 4 over 25 s, extended to 30 s, 4.8. The request that the failed scrape would have made was never made, so it is in no counter: the rate is low because the work was not done, which is right. A window of 30 s at a 5 s interval is six intervals, above the four intervals lesson 3 quotes from Grafana's advice, which is why one missed scrape still leaves a rate. If yours differs by a sample, the restart fell on the other side of a scrape: the reset is still added back."##,
    )
    .choice(
        "timer",
        "The next task starts a user timer with `OnCalendar=minutely` and `AccuracySec=1s` at 08:06:36. When does it first run the scrape?",
        &[
            "At once, when the timer is started",
            "At 08:07:00, the start of the next minute",
            "At 08:07:36, a minute after it was started",
            "Never, until the timer is enabled",
        ],
        1,
        "At 08:07:00. `OnCalendar=minutely` is a calendar event, `*-*-* *:*:00`: it names wall-clock times, not a delay from the start, so the first one is the next whole minute. `OnActiveSec=` would count from the start instead. `AccuracySec` lets systemd move a run later to batch wake-ups; its default is 1 minute, so without `AccuracySec=1s` the run could land anywhere up to a minute late.\n\nStarting is enough: enabling only adds the timer to a target for the next login or boot, which this lab never wants. And if a scrape were still running when the next minute came, systemd would not start a second one: the systemd.timer manual says a unit that is already active \"is not restarted, but simply left running\".",
    )
    .task(
        r##"**Run the scrape from a user timer, then remove it.** Read the two unit files first: `learn-scrape.service` runs `scrape.py --once` on `%h/ops-lab`, your home folder's `ops-lab`; `learn-scrape.timer` starts it every minute and has no `[Install]` section, so it cannot be enabled by accident. Copy them where your user's systemd reads unit files:

```bash
mkdir -p ~/.config/systemd/user
```

```bash
cp learn-scrape.service learn-scrape.timer ~/.config/systemd/user/
```

```bash
systemctl --user daemon-reload
```

```bash
systemctl --user start learn-scrape.timer
```

```bash
systemctl --user list-timers 'learn-*'
```

The course's run put the two files in `$XDG_RUNTIME_DIR/systemd/user/` instead, which systemd also reads and which goes at logout, with the path in `ExecStart` changed to the run's folder. It listed:

```
NEXT                        LEFT LAST PASSED UNIT               ACTIVATES
Thu 2026-12-10 08:07:00 UTC  23s -         - learn-scrape.timer learn-scrape.service
```

After two minutes, the journal:

```bash
journalctl --user -u learn-scrape.service --no-pager
```

```
Dec 10 08:07:00 (server) systemd[1436]: Starting learn-scrape.service - Scrape the lab's exporter once...
Dec 10 08:07:00 (server) python3[2487667]: 08:07:00 lab_requests_total 3
Dec 10 08:07:00 (server) systemd[1436]: Finished learn-scrape.service - Scrape the lab's exporter once.
Dec 10 08:08:00 (server) systemd[1436]: Starting learn-scrape.service - Scrape the lab's exporter once...
Dec 10 08:08:00 (server) python3[2489565]: 08:08:00 lab_requests_total 4
Dec 10 08:08:00 (server) systemd[1436]: Finished learn-scrape.service - Scrape the lab's exporter once.
```

On the minute, each time; the program's own line went to the journal because a service's standard output goes there. If `systemctl --user` says it cannot connect to the bus, you are not in a login session of your own (for example after `su`): log in over ssh as yourself. Now remove it:

```bash
systemctl --user stop learn-scrape.timer
```

```bash
rm ~/.config/systemd/user/learn-scrape.service ~/.config/systemd/user/learn-scrape.timer
```

```bash
systemctl --user daemon-reload
```

```bash
systemctl --user list-units 'learn-*' --all
```

It must end with `0 loaded units listed.` What stays: the journal's lines, until it rotates them, and `~/.config/systemd/user` if this lab made it (empty; remove it with `rmdir` if you like)."##,
    )
    .multi(
        "throttle",
        "The next task runs a busy loop in a scope with `CPUQuota=50%`, alone in its cgroup, for 20 s. About 15 s in, which of these will hold?",
        &[
            "The scope's `cpu.pressure` shows `some` well above 0",
            "The scope's `full` line reads the same as its `some` line",
            "`cpu.stat`'s `nr_throttled` grows by about one every 100 ms period",
            "The system's `/proc/pressure/cpu` shows `full` above 0",
            "The loop gets a whole CPU, since nothing else in its scope competes for one",
        ],
        &[0, 1, 2],
        "The first three. `CPUQuota=50%` becomes `cpu.max` `50000 100000`: 50 ms of CPU in every 100 ms period. The loop uses its 50 ms early in each period and is throttled for the rest, so nearly every period counts as throttled, and the time it waits shows as pressure in its own cgroup. With one task in the scope, whenever it waits every task there waits, so `full` equals `some`.\n\nThe system's `full` line for CPU stays at 0: the kernel's PSI documentation says \"CPU full is undefined at the system level, but has been reported since 5.13, so it is set to zero for backward compatibility.\" And the loop never gets more than half a CPU, though the machine may have idle ones: a quota limits the cgroup whether or not anyone else wants the CPU.",
    )
    .task(
        r##"**Throttle a load and read its pressure.** The machine's own pressure first, to compare:

```bash
cat /proc/pressure/cpu
```

A busy loop for 20 s at most, at a lower priority, in a scope of its own with half a CPU:

```bash
systemd-run --user --scope --unit=learn-load -p CPUQuota=50% nice -n 10 timeout 20 python3 -I -c 'while True: pass' &
```

```bash
L=$!
```

```bash
CG=/sys/fs/cgroup$(systemctl --user show learn-load.scope -p ControlGroup --value)
```

```bash
cat $CG/cpu.max
```

`50000 100000`. After about 15 s:

```bash
cat $CG/cpu.pressure
```

```bash
cat $CG/cpu.stat
```

On the course's server (`cpu.stat` cut at `...`):

```
some avg10=34.03 avg60=9.44 avg300=2.13 total=6949730
full avg10=34.03 avg60=9.44 avg300=2.13 total=6948973
usage_usec 7547869
...
nice_usec 7592066
...
nr_periods 151
nr_throttled 150
throttled_usec 4646749
...
```

150 of 151 periods throttled; 7.5 s of CPU in about 15 s, half a CPU; `full` equal to `some`, as predicted. `avg10` is a decaying average over 10 s, still climbing 15 s after the start. The system's `/proc/pressure/cpu` read `some avg10=67.19` before and `82.77` during, but other work was running on the server, so this run cannot say how much of that was the loop; its `full` line read 0 throughout. Then:

```bash
wait $L
```

```bash
echo $?
```

`124`: `timeout` ended it. The scope goes with it. If `systemd-run` says the cpu controller is not available, your user's systemd was not given it: `cat /sys/fs/cgroup/user.slice/user-$(id -u).slice/user@$(id -u).service/cgroup.controllers` must list `cpu`."##,
    )
    .multi(
        "xids",
        "Before the next task: which of these lines from `kernel.log` will `xids.py` count as GPU Xids?",
        &[
            "`r8169 0000:03:00.0 eth0: RTL8168h/8111h, (removed), XID 541, IRQ 57`",
            "`NVRM: loading NVIDIA UNIX Open Kernel Module for x86_64  595.112.07  Release Build`",
            "`NVRM: Xid (PCI:0000:3b:00): 13, pid 4101`",
            "`NVRM: Xid (0000:03:00): 14, Channel 00000001`",
            "`critical medium error, dev sdb, sector 81920 op 0x0:(READ) flags 0x0 phys_seg 1 prio class 0`",
        ],
        &[2, 3],
        "The two `NVRM: Xid (` lines. NVIDIA's \"Xid Errors\" pages give both forms of the bus id: the bare `NVRM: Xid (0000:03:00): 14, Channel 00000001` in \"Working with Xid Errors\" and `NVRM: Xid (PCI:0000:5a:00): 79, GPU has fallen off the bus.` in the catalogue's procedure, so a pattern for one misses the other.\n\nThe network card's `XID 541` is Realtek's chip version, nothing to do with a GPU, and the `NVRM: loading` line is the driver starting: a search for `xid` without case, or for `NVRM` alone, would count them. The medium error is a disk's, in the form `blk_print_req_error()` prints, and `xids.py` lists it with the disk's other errors.",
    )
    .task(
        r##"**Sort a kernel log, then read the clock.** The lab's log holds ten lines; read it, then:

```bash
python3 -I xids.py kernel.log
```

On the course's server:

```
line 3: Xid 13 on 0000:3b:00: ROBUST_CHANNEL_GR_EXCEPTION; now RESTART_APP, then WORKFLOW_XID_13
line 4: I/O error on sdb, sector 81920, READ
line 5: Xid 94 on 0000:3b:00: ROBUST_CHANNEL_CONTAINED_ERROR; now RESTART_APP, then IGNORE
line 6: critical medium error on sdb, sector 81920, READ
line 7: I/O error on sdb, sector 81928, READ
line 8: Xid 14 on 0000:03:00: not in the lab's table; now ?, then ?
line 9: Xid 79 on 0000:af:00: ROBUST_CHANNEL_GPU_HAS_FALLEN_OFF_THE_BUS; now CONTACT_SUPPORT, then CONTACT_SUPPORT
line 10: Xid 154 on 0000:af:00: GPU_RECOVERY_ACTION_CHANGED; now XID_154, then XID_154
2 other lines
disk sdb: 3 errors, sectors 81920, 81928
drain the node: line 9 (Xid 79, CONTACT_SUPPORT); line 10 (Xid 154: 0x2 (node Reboot Required))
```

Each Xid with its two actions from NVIDIA's catalogue (what to do now, and what to look into); 14 is not in the lab's small table, so look it up rather than guess. Xids 13 and 94 ask to restart the application: no drain. 79 and the 154 that follows it drain the node, by the lab's rule (lesson 4's, *GPU health*, not NVIDIA's). The disk's sector 81920 failed twice, once as a medium error: one bad place, worth a SMART read, not yet a dead disk. Your own kernel's log:

```bash
dmesg
```

On the course's server: `dmesg: read kernel buffer failed: Operation not permitted`, because

```bash
cat /proc/sys/kernel/dmesg_restrict
```

is `1`: only root reads the kernel log. **Not run** by the lab: `sudo dmesg | python3 -I xids.py -` on a machine where you have sudo, which sorts the live log the same way. Now the clock; the server runs chrony:

```bash
chronyc tracking
```

```
...
Stratum         : 3
...
System time     : 0.000044925 seconds slow of NTP time
Last offset     : -0.000039671 seconds
RMS offset      : 0.000034351 seconds
Frequency       : 7.043 ppm slow
...
Update interval : 1040.7 seconds
Leap status     : Normal
```

45 µs slow, slewed, not stepped. The server's `/etc/chrony/chrony.conf` holds `makestep 1 3`: chrony steps the clock only if it is more than 1 s off and only in its first three updates, so that later the clock never jumps back under running programs. **Not run**, and do not run it: `date -s` on a cluster node. A clock set by hand jumps, timestamps in logs and job records go out of order, and the next sync steps or slews it again. Where chrony is not installed (the laptops run `systemd-timesyncd`), `timedatectl show` gives `NTPSynchronized=yes` or `no`. Part one ends here: stop the exporter and remove the folder.

```bash
kill $EXP
```

```bash
ss -ltn | grep -c ':19464 '
```

`0`.

```bash
cd ~
```

```bash
rm -rf ~/ops-lab
```"##,
    )
    .text(
        r#"**Part two** runs on your laptops. On 10 December 2026 the course's author ran these parts on laptopone, laptoptwo and laptopthree as Run 37 of the laptop runs (and the corrected dnsmasq files as Run 38), and the output below is quoted from them with the laptop's name: the dnsmasq syntax checks and the cable's settings; Ansible 2.22.1 in a virtual environment on laptopone, with `site.yml` in check mode only and a small playbook that writes only into its own folder run for real; node_exporter 1.13.1 on all three, Prometheus 3.16.0 and Alertmanager 0.35.1 on laptopone over the cable; and four breaks with their repairs on laptopone and laptoptwo. laptopthree ran node_exporter and read-only commands only. Addresses on the house network and the tailnet were replaced by `(removed)` on the laptop before the output left it: do the same before you paste yours anywhere.

**Not run** in that run, and said so where each comes: a network boot in QEMU (QEMU is not installed on laptopone), a real network boot and dnsmasq serving on a real interface, `site.yml` for real, the three-laptop inventory, Grafana, Loki, NVIDIA's dcgm-exporter, a pulled cable, and setting a clock by hand.

The author's run shows that each step works on one set of machines, once. Your own run is the test: where yours differs, read why before you go on. Put the lab's folder on laptopone and laptoptwo as `~/opslab/lab`, work in `~/opslab`, and keep every run short: the laptops' Wi-Fi is weak, and everything that matters here goes over the cable."#,
    )
    .task(
        r##"**A network boot in a virtual machine (not run).** **Not run** in the lab: QEMU is not installed on laptopone, and this lab installs nothing with apt. What the lab's run did check, on laptopone:

```bash
dpkg -l 'qemu-system*' | grep -c '^ii'
```

`0`. If you have QEMU, the boot is below, from QEMU's `qemu-options.hx` (`-netdev user`) and Ubuntu's netboot files; it was not run, so no output is quoted. QEMU's user-mode network gives the guest the network 10.0.2.0/24, with the host at 10.0.2.2, a built-in DHCP server, and a built-in read-only TFTP server: `tftp=DIR` serves a folder, `bootfile=FILE` names the boot file in the DHCP answer, and `-boot n` boots from the network card. The card's ROM already is iPXE (*Booting over the network*), so the DHCP answer can name the lab's iPXE script directly; there is no iPXE binary to load first. Ubuntu 26.04's `netboot/amd64/` folder on releases.ubuntu.com holds `linux` and `initrd`, and its `pxelinux.cfg/default` gives the kernel line `root=/dev/ram0 ramdisk_size=1500000 ip=dhcp iso-url=https://releases.ubuntu.com/26.04.1/ubuntu-26.04.1-live-server-amd64.iso ---`: the installer downloads that ISO, about 2.9 GB, into the guest's memory. The lab's script has the same arguments, with the host at 10.0.2.2:

```bash
cat lab/netboot/boot.ipxe
```

**Not run**: the boot itself, with no disk attached, so the installer has nothing to erase; `-m 8192` is the lab's guess at room for the 2.9 GB ISO in memory, not a tested figure:

```bash
qemu-system-x86_64 -m 8192 -nographic -boot n -device virtio-net-pci,netdev=n0 -netdev user,id=n0,tftp=lab/netboot,bootfile=boot.ipxe
```

What you would expect, from those documents: the card's iPXE gets an address and the file name `boot.ipxe` from QEMU's DHCP server, fetches the script by TFTP from `lab/netboot` and runs it; the script's own `dhcp` gets the same answer, but the script goes on to fetch `linux` and `initrd` over HTTP from a server on the host at port 8080 (which you would start, holding the two files), so nothing loads twice; the kernel's messages follow on the serial console. Stop QEMU with Ctrl-A, then X."##,
    )
    .task(
        r##"**A real network boot: check, do not start (not run).** Before any real boot: a DHCP server answers every DISCOVER it hears, so a second full DHCP server on your house network hands out addresses beside your router's, and the devices that take them lose the internet. So the lab's full DHCP set-up is for the cable only, and on a house network you would run dnsmasq as a **proxy**, which hands out no address and answers only clients that ask to boot from the network. A laptop with Secure Boot on refuses an unsigned iPXE; iPXE v2.0.0 adds "support for UEFI Secure Boot via a dedicated iPXE shim". A real network boot runs an installer that can erase the target's disk, and it needs the target's firmware boot order changed to the network first (and Secure Boot considered): that is your own choice to make, on a laptop whose disk you can lose, and you put the boot order back in the firmware's setup screen afterwards. **Not run** in the lab: a real network boot, and dnsmasq serving on any interface. What was run, on laptoptwo: a syntax check of both files as shipped, which reads them and starts nothing (dnsmasq 2.92's manual: "Read and syntax check configuration file(s). Exit with code 0 if all is OK, or a non-zero code otherwise. Do not start up dnsmasq.").

```bash
dnsmasq --test -C lab/netboot/dnsmasq-cable.conf
```

```bash
dnsmasq --test -C lab/netboot/dnsmasq-proxy.conf
```

The cable's file printed `dnsmasq: syntax check OK.`, exit 0. The proxy file refused, exit 1:

```
dnsmasq: bad dhcp-range at line 12 of dnsmasq-proxy.conf
```

It ships with `interface=HOUSE-IF` and `dhcp-range=HOUSE.SUBNET.0,proxy`, so it loads only once you put in your house network's interface and subnet (`ip -br addr` lists both); with no `interface=` at all, dnsmasq 2.92's manual says it "listens on all available interfaces", and `enable-tftp` without an argument serves TFTP on the same interfaces as DHCP. Put your cable's interface in `interface=` of the cable's file too: it ships as `CABLE-IF`, and `--test`, which checks the syntax only, passed it although laptoptwo has no interface of that name; what a start does with a name that does not exist was not run, and the manual does not say. Read the cable's file: `port=0` turns DNS off, `interface=` with `bind-interfaces` keeps it to the cable, and two `dhcp-boot` lines send firmware to `ipxe.efi` but iPXE, which says so with option 175, to its HTTP script, so it never loads itself again. A typo is caught: with `dhcp-match=set:ipxe,option:175` in a copy of the file (still with a real interface name, in Run 37), laptopone printed `dnsmasq: bad dhcp-option at line 17 of broken.conf` and exit status 1. Before you ever start dnsmasq on the cable, check that nothing else serves DHCP there; a NetworkManager connection in `shared` mode runs a dnsmasq of its own:

```bash
nmcli -g ipv4.method connection show 'Wired connection 1'
```

laptopone printed `manual` for its cable connection (name yours as `nmcli connection show` lists it). A dnsmasq process was already running on laptopone, not started by this lab; leave such a process alone and find out what it serves before you add one."##,
    )
    .choice(
        "checkmode",
        "The next task runs `site.yml` with `--check --diff`. Its first task, `Chrony is installed`, reports `changed` in check mode and installs nothing. What does the next task, which asks systemd to start chrony and enable it, do in check mode?",
        &[
            "It fails: systemd has no chrony unit, because nothing was installed",
            "It reports `changed`, as the package task did",
            "Ansible skips it, because an earlier task would have changed something",
            "It starts systemd-timesyncd instead",
        ],
        0,
        "It fails. Check mode runs every task against the machine as it is, and each module reports what it would change; a module that needs what an earlier task would have made finds it missing. laptopone printed `Could not find the requested service chrony: host`, and without more the play stops there, which says nothing about the later tasks.\n\nAnsible's documentation gives the remedy: `ignore_errors: \"{{ ansible_check_mode }}\"` on such tasks, which ignores their errors in check mode only. `site.yml` has it on the five that depend on an earlier task (the handler among them), so the check runs to the end, and its recap counts them as `ignored`. A check-mode run that passes is a strong hint, not a proof: what it skipped is exactly what it could not test.",
    )
    .task(
        r##"**Keep a laptop as code with Ansible.** On laptopone, in `~/opslab`. ansible-core 2.22.1 needs Python 3.13 or later; it goes into a virtual environment in the lab's folder. The plain route (**not run**) installs Ubuntu's `python3-venv`, which adds a package to the laptop:

```bash
sudo apt install python3-venv
```

```bash
python3 -m venv venv
```

```bash
venv/bin/pip install ansible-core==2.22.1
```

The lab's run installed nothing, so it took a workaround: without `python3-venv`, `python3 -m venv venv` stops with `ensurepip is not available`, so it made the environment without pip and took pip from Ubuntu's `python3-pip-whl` package, downloaded and unpacked, not installed (no maintainer script runs):

```bash
apt-get download python3-pip-whl
```

```bash
dpkg-deb -x python3-pip-whl_*.deb pipwhl
```

```bash
python3 -m venv --without-pip venv
```

```bash
venv/bin/python pipwhl/usr/share/python-wheels/pip-*.whl/pip install ansible-core==2.22.1
```

The lab's run fetched the wheels on laptoptwo, whose Wi-Fi was faster, and installed them on laptopone from a folder; ansible-core's wheel matched PyPI's SHA-256. Keep Ansible's own files in the lab's folder too:

```bash
export ANSIBLE_HOME=~/opslab/ansible-home ANSIBLE_LOCAL_TEMP=~/opslab/ansible-tmp ANSIBLE_REMOTE_TEMP=~/opslab/ansible-tmp
```

```bash
cd lab/ansible
```

```bash
../../venv/bin/ansible -i local.ini all -m ansible.builtin.ping
```

`laptopone | SUCCESS` with `"ping": "pong"` (and a `CryptographyDeprecationWarning` about DSA, which you can ignore). `local.ini` talks to laptopone itself, with no ssh. Before anything installs chrony, see what installing it would do:

```bash
apt-get install --simulate chrony
```

```
...
The following packages will be REMOVED:
  systemd-timesyncd
The following NEW packages will be installed:
  chrony
...
```

Installing chrony on Ubuntu 26.04 removes systemd-timesyncd. `site.yml` would also add two groups, a user and a system user, write under `/opt`, `/usr/local/bin`, `/var/lib/node_exporter` and `/etc/systemd/system`, and enable node_exporter at boot; in this lab it runs in check mode only. Should you ever run it for real, this undoes it (**not run**): chrony out and systemd-timesyncd back, the unit stopped, disabled and removed, the files and folders removed, then the users and the groups.

```bash
sudo apt install systemd-timesyncd
```

```bash
sudo systemctl disable --now node_exporter
```

```bash
sudo rm /etc/systemd/system/node_exporter.service /usr/local/bin/node_exporter
```

```bash
sudo systemctl daemon-reload
```

```bash
sudo rm -r /opt/node_exporter-1.13.1.linux-amd64 /opt/node_exporter-1.13.1.linux-amd64.tar.gz /var/lib/node_exporter
```

```bash
sudo userdel -r labuser
```

```bash
sudo userdel node_exporter
```

```bash
sudo groupdel proj-vision
```

```bash
sudo groupdel proj-speech
```

The check below runs its modules as root through `become`, which uses sudo: if yours asks for a password, add `--ask-become-pass`.

```bash
../../venv/bin/ansible-playbook -i local.ini site.yml --check --diff
```

On laptopone (cut at `...`):

```
TASK [Chrony is installed] *****************************************************
...
The following packages will be REMOVED:
  systemd-timesyncd
...
changed: [laptopone]

TASK [Chrony runs and starts at boot] ******************************************
[ERROR]: Task failed: Module failed: Could not find the requested service chrony: host
...
...ignoring
...
TASK [Its unit] ****************************************************************
--- before
+++ after: ...
@@ -0,0 +1,13 @@
+# managed by Ansible: edits here are overwritten
...
+ExecStart=/usr/local/bin/node_exporter --web.listen-address=10.42.0.2:19100 --collector.textfile.directory=/var/lib/node_exporter
...
PLAY RECAP *********************************************************************
laptopone                  : ok=13   changed=7    unreachable=0    failed=0    skipped=0    rescued=0    ignored=5
```

Nothing changed: `getent group proj-vision proj-speech | wc -l` and `dpkg -l chrony | grep -c '^ii'` both printed `0` afterwards. Now a playbook that writes only into its own `out/` folder, so it can run for real. Run it twice:

```bash
../../venv/bin/ansible-playbook -i local.ini drift.yml
```

The first run: `changed=2` (the folder and the file); the second: `changed=0`. That is idempotence: a second run finds nothing to do.

```bash
cat out/laptopone.conf
```

```
# managed by Ansible: edits here are overwritten
NodeName=laptopone
CPUs=16
RealMemory=15313
```

Now drift: edit the file by hand, and let check mode find it.

```bash
sed -i 's/^CPUs=.*/CPUs=4/' out/laptopone.conf
```

```bash
../../venv/bin/ansible-playbook -i local.ini drift.yml --check --diff
```

```
TASK [The node's file, from its template] **************************************
--- before: .../lab/ansible/out/laptopone.conf
+++ after: .../node.conf.j2
@@ -1,4 +1,4 @@
 # managed by Ansible: edits here are overwritten
 NodeName=laptopone
-CPUs=4
+CPUs=16
 RealMemory=15313

changed: [laptopone]
```

`cat out/laptopone.conf` still shows `CPUs=4`: check mode only reported. Run the playbook without `--check` and it writes the template's version back (the lab's run stopped at the check). **Not run**: `inventory.ini`, the three laptops from laptopone; it needs ssh with keys from laptopone to the others, which this lab does not make."##,
    )
    .task(
        r##"**Monitor the laptops over the cable.** Every program here listens on 127.0.0.1 or a cable address, on a port from 19000 up; none on all interfaces. First check that the ports are free (the count must be 0):

```bash
ss -ltn | grep -cE ':(19090|19093|19095|19100)\b'
```

Fetch the releases from the Prometheus project's GitHub releases and check each against its `sha256sums.txt`. node_exporter 1.13.1, on all three laptops (laptopthree downloads its own):

```bash
curl -sSLO https://github.com/prometheus/node_exporter/releases/download/v1.13.1/node_exporter-1.13.1.linux-amd64.tar.gz
```

```bash
curl -sSL -o ne-sha256sums.txt https://github.com/prometheus/node_exporter/releases/download/v1.13.1/sha256sums.txt
```

```bash
grep linux-amd64.tar.gz ne-sha256sums.txt | sha256sum -c
```

`node_exporter-1.13.1.linux-amd64.tar.gz: OK`. On laptopone do the same for `prometheus-3.16.0.linux-amd64.tar.gz` (under `prometheus/prometheus`, tag `v3.16.0`) and `alertmanager-0.35.1.linux-amd64.tar.gz` (under `prometheus/alertmanager`, tag `v0.35.1`); the lab's run checked all three OK. Unpack each with `tar xzf`; they run by path, nothing is installed. On laptoptwo, node_exporter on its cable address:

```bash
./node_exporter-1.13.1.linux-amd64/node_exporter --web.listen-address=10.42.0.1:19100 &
```

```bash
NE=$!
```

On laptopone, check the configuration before starting anything:

```bash
prometheus-3.16.0.linux-amd64/promtool check rules lab/monitoring/rules.yml lab/monitoring/lab-rules.yml
```

```bash
prometheus-3.16.0.linux-amd64/promtool test rules lab/monitoring/rules-test.yml
```

```bash
alertmanager-0.35.1.linux-amd64/amtool check-config lab/monitoring/alertmanager.yml
```

laptopone: `SUCCESS: 8 rules found`, `SUCCESS: 7 rules found`, then `SUCCESS` for the test, and `Checking 'alertmanager.yml'  SUCCESS` (it was run from inside `lab/monitoring`) with `1 inhibit rules` and `1 receivers`. The test checks `rules.yml`'s NodeDown in virtual time, lesson 3's way: pending from 60 s, firing at 6m, held at 10m30s by `keep_firing_for: 2m` after the node came back at 8m45s, gone at 11m. Now start the webhook, node_exporter with a folder for the textfile collector, Alertmanager with its cluster port off (by default it listens on 0.0.0.0:9094 for peers), and Prometheus:

```bash
mkdir -p textfile prom-data am-data
```

```bash
python3 -I lab/monitoring/webhook.py 19095 &
```

```bash
HOOK=$!
```

```bash
node_exporter-1.13.1.linux-amd64/node_exporter --web.listen-address=10.42.0.2:19100 --collector.textfile.directory=textfile &
```

```bash
NE=$!
```

```bash
alertmanager-0.35.1.linux-amd64/alertmanager --config.file=lab/monitoring/alertmanager.yml --storage.path=am-data --web.listen-address=127.0.0.1:19093 --cluster.listen-address= &
```

```bash
AM=$!
```

```bash
prometheus-3.16.0.linux-amd64/prometheus --config.file=lab/monitoring/prometheus.yml --storage.tsdb.path=prom-data --web.listen-address=127.0.0.1:19090 &
```

```bash
PROM=$!
```

```bash
prometheus-3.16.0.linux-amd64/promtool query instant http://127.0.0.1:19090 up
```

```
up{instance="10.42.0.1:19100", job="node", node="laptoptwo"} => 1 @[1796890941.354]
up{instance="10.42.0.2:19100", job="node", node="laptopone"} => 1 @[1796890941.354]
```

Both ends of the cable, scraped every 5 s. With one laptop: run node_exporter on 127.0.0.1:19100, change both targets in `prometheus.yml` to that one, and skip the cable and, if `nvidia-smi` is absent, the GPU break. The GPU's readings come in through the textfile collector: a loop under `timeout` writes them every 5 s, for at most 600 s, into a file node_exporter reads at each scrape. Check first that no one else's program uses the GPU (the list must be empty):

```bash
nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv
```

```bash
timeout 330 sh lab/monitoring/gpu-prom.sh textfile 300 &
```

```bash
GPU=$!
```

```bash
cat textfile/gpu.prom
```

laptopone, idle (cut at `...`):

```
...
lab_gpu_temperature_celsius{gpu="0"} 41
lab_gpu_sm_clock_hertz{gpu="0"} 1485000000
lab_gpu_sm_clock_max_hertz{gpu="0"} 2100000000
lab_gpu_power_watts{gpu="0"} 14.68
lab_gpu_utilization_ratio{gpu="0"} 0
```

laptopthree has no cable, so laptopone cannot scrape it; there node_exporter listens on loopback only and you read it there, then stop it with `kill` and its PID. On laptopthree, `curl -s http://127.0.0.1:19100/metrics` held `node_timex_offset_seconds -6.403e-06`, `node_timex_sync_status 1` and `node_pressure_memory_waiting_seconds_total 0.108371`: the clock and pressure series the rules use. **Not run**: NVIDIA's dcgm-exporter, which a GPU cluster would run in place of this loop; Grafana 13.4.0, which by default sends usage counters to stats.grafana.org every 24 hours, asks grafana.com for a new Grafana at start and every 24 hours, and for plugin updates every ten minutes, and whose 496 MB tarball would not cross laptopone's Wi-Fi in the lab's two-minute runs (`lab/grafana/custom.ini` turns all of that off, listens on 127.0.0.1:19300, and `lab/grafana/prometheus.yaml` adds the lab's Prometheus as a data source); and Loki, which also reports usage to Grafana by default, with Promtail, whose page says it is end of life since 2 March 2026 in favour of Grafana Alloy.

```bash
cat lab/grafana/custom.ini
```"##,
    )
    .number(
        "alertdelay",
        "Before the next task: laptoptwo's node_exporter stops. Prometheus scrapes and evaluates every 5 s (`prometheus.yml`), `lab-rules.yml` gives NodeDown `for: 30s`, and `alertmanager.yml` has `group_wait: 10s`. At the latest, how many seconds after it stops does the webhook print NodeDown? Leave out the time a notification takes to send.",
        50.0,
        "s",
        "50 s. The next scrape fails up to 5 s later and writes `up` 0; the next evaluation up to 5 s after that finds the rule true and makes the alert pending; it fires at the first evaluation 30 s later; Prometheus sends it at once, and Alertmanager holds the new group for `group_wait`, 10 s: 5 + 5 + 30 + 10 = 50. The run below took 44 s.\n\nThe tempting answers leave out a step: 30 s is `for` alone, 40 s forgets `group_wait`. With this lab's production values (`rules.yml`'s `for: 5m`, Alertmanager's default `group_wait` of 30 s, and lesson 3's 15 s scrape and evaluation) the same sum is 15 + 15 + 300 + 30 = 360 s, six minutes: the price of not paging for a node that is only rebooting.",
    )
    .choice(
        "swap",
        "In the same task, `memhog.py` takes 200 MB inside `systemd-run --user --scope -p MemoryMax=100M` on laptopone, which has 4 GB of swap; nothing limits the scope's swap. What happens?",
        &[
            "The kernel's OOM killer ends it as soon as it passes 100 MB",
            "It runs to the end: its cgroup is held at about 100 MB, the rest of its pages go to swap, and it waits for memory, which shows as pressure",
            "`systemd-run` refuses: a user scope may not set `MemoryMax`",
            "It runs at full speed: `MemoryMax` counts only the file cache",
        ],
        1,
        "It runs to the end, slowly. `memory.max` is a hard limit, but the kernel's cgroup documentation says the OOM killer is invoked only when usage \"reaches this limit and can't be reduced\". Anonymous memory can be reduced by swapping it out, and `memory.swap.max` read `max`, so the kernel kept the scope at about 100 MB and pushed the rest out to swap, page by page, every time the program came back to it. Each of those waits is memory pressure.\n\nOn a machine without swap, or with `MemorySwapMax=0`, the first answer would be right: nothing could be reduced, and the OOM killer would end the program inside its scope, leaving the rest of the machine alone. That is why the hog runs only inside a limit you set first.",
    )
    .task(
        r##"**Break four things, and watch each alert fire and resolve.** For each break, write down what you expect first. Keep the webhook's output in view: `webhook.py` was started with its output in your terminal (or send it to a file and `tail -f` it). To see a rule's state without a browser:

```bash
prometheus-3.16.0.linux-amd64/promtool query instant http://127.0.0.1:19090 ALERTS
```

`lab-rules.yml` has short lab values; each comment gives the production value from `rules.yml`. **One: a node stops answering.** On laptoptwo:

```bash
kill $NE
```

laptoptwo stopped it at 08:23:05. On laptopone, NodeDown was `pending` from 08:23:12 to 08:23:38, `firing` from 08:23:43, and the webhook printed:

```
08:23:49 UTC  firing  group {alertname=NodeDown, node=laptoptwo}
    firing   NodeDown on laptoptwo since 08:23:39
```

44 s, inside the 50 s worked out. The inhibition in `alertmanager.yml` would have muted laptoptwo's other alerts while it was down, but none was firing, so this run did not test it. Start node_exporter on laptoptwo again (the same two commands as before); the webhook printed `08:24:50 UTC  resolved  group {alertname=NodeDown, node=laptoptwo}`. **Not run**: pulling the cable. Expect both targets to go down, since the cable addresses usually leave with the link. Which alerts fire depends on that.

**Two: a GPU under load.** Check again that the GPU runs nothing of anyone else's (`nvidia-smi --query-compute-apps=pid,process_name,used_memory --format=csv` lists no process), then 30 s of load with the datacentre lab's program, bounded by `timeout`:

```bash
timeout 40 python3 -I ../datacentre-lab/gpuload.py 30
```

(Use the path where you keep `learn/labs/datacentre/gpuload.py`; the lab's run copied it into `lab/`.) laptopone printed `NVIDIA GeForce RTX 3050 Ti Laptop GPU: 1024 blocks of 256 threads, 20000 multiply-adds each, for 30 s` and `13545 launches in 30.0 s, longest 2.5 ms, about 4734 GFLOP/s`. The textfile showed, 10 s into the load and at its hottest:

```
08:26:00 lab_gpu_temperature_celsius{gpu="0"} 60 lab_gpu_sm_clock_hertz{gpu="0"} 1680000000 lab_gpu_sm_clock_max_hertz{gpu="0"} 2100000000 lab_gpu_power_watts{gpu="0"} 59.98 lab_gpu_utilization_ratio{gpu="0"} 1 | alertname="GpuClockLow", alertstate="pending"
...
08:26:20 lab_gpu_temperature_celsius{gpu="0"} 67 lab_gpu_sm_clock_hertz{gpu="0"} 1657000000 lab_gpu_sm_clock_max_hertz{gpu="0"} 2100000000 lab_gpu_power_watts{gpu="0"} 59.94 lab_gpu_utilization_ratio{gpu="0"} 1 | alertname="GpuHot", alertstate="pending" alertname="GpuClockLow", alertstate="firing"
```

GpuClockLow fired: the clock stayed near 1.66 to 1.70 GHz, under 90% of 2.1 GHz, with the GPU fully busy, while the power held at about 60 W from the first reading on and the temperature never passed 67 C. That points to a power limit, not heat; `nvidia-smi -q -d PERFORMANCE` would name the reason (not run). A laptop GPU that never reaches its highest clock under load is normal: the rule's threshold must suit the hardware it watches. GpuHot (lab threshold 60 C) reached `firing` once, at 08:26:25, after the load had ended, and resolved at the next evaluation; the webhook printed nothing for it, while GpuClockLow came and went: `08:26:23 UTC  firing` and `08:26:53 UTC  resolved`. An alert resolved before its group's first `group_wait` is over is never sent: Alertmanager's documentation says so, to reduce the noise of flapping alerts.

**Three: a file system fills.** A 64 MiB file in the lab's folder, made into ext4 and mounted on a loop device. The loop device's name is read back from `losetup` into a file, and every later command uses that name, never one typed by hand: another program (snaps, for instance) may hold `/dev/loop0`.

```bash
truncate -s 64M disk.img
```

```bash
mkfs.ext4 -q -L opslab disk.img
```

```bash
mkdir -p mnt
```

`losetup -j disk.img` must print nothing: the file is not attached yet.

```bash
losetup -j disk.img
```

```bash
sudo losetup --find --show disk.img > loop.txt
```

```bash
LOOP=$(cat loop.txt)
```

```bash
echo "${LOOP:?}"
```

Look at the name before you go on: it must be the one `losetup -j disk.img` shows for this file.

```bash
sudo mount "${LOOP:?}" mnt
```

```bash
sudo chown "$(id -u):$(id -g)" mnt
```

Then fill it at 1 MiB a second, at most 90 times, under `timeout`:

```bash
timeout 100 sh -c 'for i in $(seq 90); do dd if=/dev/zero of=mnt/fill bs=1M count=1 oflag=append conv=notrunc status=none || exit 1; sync; sleep 1; done' &
```

The file system had 51.3 MiB free. DiskFillingFast (`predict_linear` over the last minute, 5 minutes ahead) went `pending` at 08:27:20 and `firing` at 08:27:36, about 20 s in: a minute's trend is enough to see a disk that will be full within minutes. DiskAlmostFull went `pending` at 08:28:11 and `firing` at 08:28:26, when under 5% was left; `dd` stopped with `dd: IO error: No space left on device`. The webhook printed `08:27:44 UTC  firing  group {alertname=DiskFillingFast, node=laptopone}` and `08:28:34 UTC  firing  group {alertname=DiskAlmostFull, node=laptopone}`. Repair:

```bash
rm mnt/fill
```

`08:29:05 UTC  resolved  group {alertname=DiskAlmostFull, node=laptopone}` came first, then `08:29:14 UTC  resolved  group {alertname=DiskFillingFast, node=laptopone}`: the trend over a minute still held the falling part for a while. Then undo the mount, and detach the loop device by its file:

```bash
sudo umount mnt
```

```bash
for l in $(losetup -n -O NAME -j disk.img); do sudo losetup -d "$l"; done
```

```bash
losetup -j disk.img
```

Nothing: the file is attached to no loop device.

```bash
rm disk.img loop.txt
```

**Four: memory runs short.** As predicted, inside a limit set first:

```bash
systemd-run --user --scope --unit=learn-hog -p MemoryMax=100M nice -n 10 timeout 45 python3 -I lab/monitoring/memhog.py 200 40 &
```

```bash
H=$!
```

```bash
CG=/sys/fs/cgroup$(systemctl --user show learn-hog.scope -p ControlGroup --value)
```

```bash
cat $CG/memory.max $CG/memory.swap.max
```

`104857600` and `max`. Read `$CG/memory.current`, `$CG/memory.swap.current` and the first line of `$CG/memory.pressure` a few times. On laptopone: about 104 MB in memory and 214 MB of swap charged to the scope throughout; the two overlap, because a page read back from swap can keep its swap slot; the scope's `some avg10` rising from 7.02 to 21.91, and the system's rate of `node_pressure_memory_waiting_seconds_total` over 30 s up to 0.18, above the lab's 0.05: MemoryPressure went `pending` at 08:30:13 and `firing` at 08:30:28; the webhook printed `08:30:34 UTC  firing  group {alertname=MemoryPressure, node=laptopone}`.

```bash
wait $H
```

`memhog.py` printed `40.4 s  30 passes over 200 MB, done`, and the scope was gone. The lab's run took the stack down before MemoryPressure resolved; yours resolves once the 30 s rate falls back under 0.05 and stays there."##,
    )
    .task(
        r##"**Take it all down.** On laptopone, stop each program by the process ID you kept (the GPU loop has stopped by itself if 300 s have passed):

```bash
kill $PROM $AM $NE $HOOK
```

```bash
kill $GPU
```

On laptoptwo:

```bash
kill $NE
```

Then on each laptop, nothing of the lab's may still listen, no loop device may hold the lab's file, and no `learn-` unit may be left:

```bash
ss -ltnp | grep -E ':(19090|19093|19095|19100)\b'
```

```bash
systemctl --user list-units 'learn-*' --all
```

Nothing from `ss`, and `0 loaded units listed.` on each. On laptopone the lab's run also checked every process ID it had started (none left), `losetup -a | grep -c opslab` and `findmnt -rn | grep -c opslab` (both `0`) and that the GPU ran nothing. Then the lab's folder, on laptopone and laptoptwo (and on laptopthree, where you fetched node_exporter):

```bash
rm -rf ~/opslab
```"##,
    )
    .text(
        "**What you can do now**

- Serve metrics in Prometheus's text format and say why a counter's answer counts itself and a histogram lags by one.
- Compute `rate()` by hand from samples, across a restart and a missed scrape, and say why the window needs four intervals or more.
- Run a program from a user timer on the minute, and remove it with nothing left running.
- Throttle a load inside a cgroup and read its pressure and its throttled periods.
- Tell a GPU Xid from a look-alike line, and say which Xids drain a node.
- Check a network-boot set-up without starting it, and keep a second DHCP server off a house network.
- Keep a laptop as code with Ansible, read a check-mode run and its limits, and catch a hand edit.
- Run Prometheus and Alertmanager on a cable, test rules in virtual time, and predict how long an alert takes to arrive.
- Break a node, a GPU, a disk and memory on purpose, inside limits you set, and watch each alert fire and resolve.

Next: the build.",
    )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    const EXPORTER_PY: &str = include_str!("../../../../learn/labs/operations/exporter.py");
    const SCRAPE_PY: &str = include_str!("../../../../learn/labs/operations/scrape.py");
    const XIDS_PY: &str = include_str!("../../../../learn/labs/operations/xids.py");
    const KERNEL_LOG: &str = include_str!("../../../../learn/labs/operations/kernel.log");
    const TIMER: &str = include_str!("../../../../learn/labs/operations/learn-scrape.timer");
    const SERVICE: &str = include_str!("../../../../learn/labs/operations/learn-scrape.service");
    const PROMETHEUS_YML: &str =
        include_str!("../../../../learn/labs/operations/monitoring/prometheus.yml");
    const LAB_RULES: &str =
        include_str!("../../../../learn/labs/operations/monitoring/lab-rules.yml");
    const RULES: &str = include_str!("../../../../learn/labs/operations/monitoring/rules.yml");
    const ALERTMANAGER_YML: &str =
        include_str!("../../../../learn/labs/operations/monitoring/alertmanager.yml");
    const WEBHOOK_PY: &str =
        include_str!("../../../../learn/labs/operations/monitoring/webhook.py");
    const MEMHOG_PY: &str = include_str!("../../../../learn/labs/operations/monitoring/memhog.py");
    const GPU_PROM: &str = include_str!("../../../../learn/labs/operations/monitoring/gpu-prom.sh");
    const INVENTORY: &str = include_str!("../../../../learn/labs/operations/ansible/inventory.ini");
    const SITE_YML: &str = include_str!("../../../../learn/labs/operations/ansible/site.yml");
    const CABLE_CONF: &str =
        include_str!("../../../../learn/labs/operations/netboot/dnsmasq-cable.conf");
    const PROXY_CONF: &str =
        include_str!("../../../../learn/labs/operations/netboot/dnsmasq-proxy.conf");
    const RULES_TEST: &str =
        include_str!("../../../../learn/labs/operations/monitoring/rules-test.yml");
    const BOOT_IPXE: &str = include_str!("../../../../learn/labs/operations/netboot/boot.ipxe");
    const GRAFANA_INI: &str = include_str!("../../../../learn/labs/operations/grafana/custom.ini");
    // Everything but site.yml, whose node_exporter checksum is a long hex run
    // on purpose.
    const MATERIAL: [&str; 20] = [
        EXPORTER_PY,
        SCRAPE_PY,
        XIDS_PY,
        KERNEL_LOG,
        TIMER,
        SERVICE,
        PROMETHEUS_YML,
        LAB_RULES,
        RULES,
        ALERTMANAGER_YML,
        WEBHOOK_PY,
        MEMHOG_PY,
        GPU_PROM,
        INVENTORY,
        CABLE_CONF,
        GRAFANA_INI,
        include_str!("../../../../learn/labs/operations/README.md"),
        RULES_TEST,
        PROXY_CONF,
        include_str!("../../../../learn/labs/operations/ansible/drift.yml"),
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

    /// Every command of the tasks, one per bash block.
    fn commands() -> Vec<String> {
        tasks()
            .split("```bash\n")
            .skip(1)
            .map(|b| b.split("```").next().unwrap().trim_end().to_owned())
            .collect()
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

    fn answer(key: &str) -> Answer {
        let id = format!("operations.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// `value` within `tol` of `want`.
    fn near(value: f64, want: f64, tol: f64) {
        assert!((value - want).abs() <= tol, "{value} is not {want}");
    }

    /// Seconds in a Prometheus duration such as `5s`, `30s` or `5m`.
    fn seconds(d: &str) -> f64 {
        let d = d.trim().trim_matches('"');
        let (n, unit) = d.split_at(d.len() - 1);
        let n: f64 = n.parse().unwrap();
        match unit {
            "s" => n,
            "m" => n * 60.0,
            "h" => n * 3_600.0,
            _ => panic!("{d}"),
        }
    }

    /// The value after `key:` on the first line of `text` that has it.
    fn value<'a>(text: &'a str, key: &str) -> &'a str {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .unwrap_or_else(|| panic!("no {key}"))
            .split('#')
            .next()
            .unwrap()
            .trim()
    }

    /// Prometheus 3.16.0's extrapolatedRate for a counter, as scrape.py
    /// does it: (time, value) samples inside (start, end].
    fn rate(samples: &[(f64, f64)], start: f64, end: f64) -> f64 {
        let (t0, v0) = samples[0];
        let (tn, vn) = samples[samples.len() - 1];
        let mut increase = vn - v0;
        for w in samples.windows(2) {
            if w[1].1 < w[0].1 {
                increase += w[0].1;
            }
        }
        let sampled = tn - t0;
        let average = sampled / (samples.len() - 1) as f64;
        let mut to_start = t0 - start;
        let mut to_end = end - tn;
        if to_start >= average * 1.1 {
            to_start = average / 2.0;
        }
        if to_end >= average * 1.1 {
            to_end = average / 2.0;
        }
        if increase > 0.0 && v0 >= 0.0 {
            to_start = to_start.min(sampled * (v0 / increase));
        }
        increase * (sampled + to_start + to_end) / sampled / (end - start)
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "operations.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        // It opens where the capacity lesson left off and ends as asked.
        let Some(Step::Text { body }) = lab.steps.first() else {
            panic!("the lab opens with text")
        };
        assert!(
            body.contains("\"Put a rack's power into kWh and euros at a stated PUE and price.\"")
        );
        let Some(Step::Text { body }) = lab.steps.last() else {
            unreachable!()
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the build."));
        // Part two says what was run and that the learner's run is the test.
        let part_two = lab
            .steps
            .iter()
            .find_map(|s| match s {
                Step::Text { body } if body.starts_with("**Part two**") => Some(body),
                _ => None,
            })
            .unwrap();
        assert!(part_two.contains("Run 37"));
        assert!(part_two.contains("Your own run is the test"));
        // Each prediction comes before the task that shows it.
        let at = |needle: &str| -> usize {
            lab.steps
                .iter()
                .position(|s| match s {
                    Step::Do { body } | Step::Text { body } => body.contains(needle),
                    Step::Question(q) => q.id.ends_with(needle),
                    Step::Figure { .. } => false,
                })
                .unwrap_or_else(|| panic!("{needle}"))
        };
        assert!(at(".rate30") < at("**Scrape it"));
        assert!(at(".restart") < at("**Scrape it"));
        assert!(at(".timer") < at("**Run the scrape from a user timer"));
        assert!(at(".throttle") < at("**Throttle a load"));
        assert!(at(".xids") < at("**Sort a kernel log"));
        assert!(at(".checkmode") < at("**Keep a laptop as code"));
        assert!(at(".alertdelay") < at("**Break four things"));
        assert!(at(".swap") < at("**Break four things"));
        let all = tasks();
        for run in [
            "python3 -I exporter.py 19464 &",
            "python3 -I scrape.py http://127.0.0.1:19464/metrics",
            "python3 -I xids.py kernel.log",
            "dnsmasq --test -C lab/netboot/dnsmasq-cable.conf",
            "promtool test rules",
            "amtool check-config",
            "sh lab/monitoring/gpu-prom.sh",
            "memhog.py 200 40",
        ] {
            assert!(all.contains(run), "{run} is never run");
        }
        // What was not run says so; no em dash.
        assert!(all.matches("**Not run**").count() + all.matches("(not run)").count() >= 6);
        assert!(!everything().contains('\u{2014}'));
    }

    #[test]
    fn every_command_is_safe() {
        let cmds = commands();
        assert!(cmds.len() > 60, "{}", cmds.len());
        for c in &cmds {
            assert_eq!(c.lines().count(), 1, "{c}");
            assert!(!c.contains("/tmp"), "{c}");
            // Nothing written to a device, no module, nothing installed or
            // enabled, no clock set, nothing on all interfaces.
            assert!(!c.contains("of=/dev"), "{c}");
            assert!(!c.contains("modprobe"), "{c}");
            // The only installs are the two the learner may choose, both
            // marked not run.
            if c.contains("apt install") {
                assert!(
                    c == "sudo apt install python3-venv"
                        || c == "sudo apt install systemd-timesyncd",
                    "{c}"
                );
            }
            assert!(!c.contains("systemctl --user enable"), "{c}");
            assert!(!c.contains("date -s"), "{c}");
            assert!(!c.contains("0.0.0.0"), "{c}");
            // Every load is bounded.
            for load in [
                "while True",
                "gpuload.py",
                "memhog.py",
                "dd if=",
                "gpu-prom.sh",
            ] {
                if c.contains(load) {
                    assert!(c.contains("timeout "), "{c}");
                }
            }
            // The memory hog runs only inside a limit.
            if c.contains("memhog.py") {
                assert!(c.starts_with("systemd-run --user --scope"), "{c}");
                assert!(c.contains("-p MemoryMax=100M"), "{c}");
            }
            // A loop device is named only by the variable read from losetup
            // or by its file.
            if c.contains("mount") || c.contains("losetup -d") {
                assert!(
                    c.contains("${LOOP:?}") || c.contains("-j disk.img") || c == "sudo umount mnt",
                    "{c}"
                );
            }
            assert!(!c.contains("/dev/loop"), "{c}");
            // Everything that listens says where, and it is loopback or a
            // cable address.
            if c.contains("--web.listen-address=") {
                let addr = c.split("--web.listen-address=").nth(1).unwrap();
                assert!(
                    addr.starts_with("127.0.0.1:")
                        || addr.starts_with("10.42.0.1:")
                        || addr.starts_with("10.42.0.2:"),
                    "{c}"
                );
            }
            // Only the lab's install is simulated.
            if c.contains("apt-get") {
                assert!(
                    c == "apt-get install --simulate chrony"
                        || c == "apt-get download python3-pip-whl",
                    "{c}"
                );
            }
        }
        // The loop's name is read back into a file, and echoed before use.
        let l = cmds
            .iter()
            .position(|c| c == "sudo losetup --find --show disk.img > loop.txt")
            .unwrap();
        assert_eq!(cmds[l - 1], "losetup -j disk.img");
        assert_eq!(cmds[l + 1], "LOOP=$(cat loop.txt)");
        assert_eq!(cmds[l + 2], "echo \"${LOOP:?}\"");
        // Background programs are stopped by the PID kept at once.
        for (pid, start) in [
            ("EXP", "exporter.py"),
            ("S", "scrape.py"),
            ("L", "CPUQuota"),
            ("HOOK", "webhook.py"),
            ("AM", "alertmanager --config.file"),
            ("PROM", "prometheus --config.file"),
            ("GPU", "gpu-prom.sh"),
            ("H", "memhog.py"),
        ] {
            let i = cmds
                .iter()
                .position(|c| c.contains(start) && c.ends_with(" &"))
                .unwrap_or_else(|| panic!("{start}"));
            assert_eq!(cmds[i + 1], format!("{pid}=$!"), "{start}");
        }
        for c in [
            "kill $EXP",
            "wait $S",
            "wait $L",
            "kill $PROM $AM $NE $HOOK",
            "kill $GPU",
            "wait $H",
        ] {
            assert!(cmds.iter().any(|x| x == c), "{c}");
        }
        // The timer is started and stopped, never enabled, and its files
        // removed; part one's folder goes, and the last command removes
        // part two's.
        let all = tasks();
        assert!(
            all.find("systemctl --user start learn-scrape.timer")
                .unwrap()
                < all
                    .find("systemctl --user stop learn-scrape.timer")
                    .unwrap()
        );
        assert!(
            cmds.iter()
                .any(|c| c.starts_with("rm ~/.config/systemd/user/learn-scrape.service"))
        );
        assert!(cmds.iter().any(|c| c == "rm -rf ~/ops-lab"));
        assert_eq!(cmds.last().unwrap(), "rm -rf ~/opslab");
        // chrony's side effect is stated before anything could install it.
        assert!(
            all.find("removes systemd-timesyncd").unwrap()
                < all.find("site.yml --check --diff").unwrap()
        );
        // A foreign GPU process is looked for before the GPU is loaded.
        assert!(all.find("--query-compute-apps").unwrap() < all.find("gpuload.py 30").unwrap());
    }

    #[test]
    fn the_rates_are_the_quoted_ones() {
        // The plain minute: one request every 5 s, window (32.5, 62.5].
        let plain: Vec<(f64, f64)> = (7_i32..=12)
            .map(|i| (f64::from(i) * 5.0, f64::from(29 + i)))
            .collect();
        assert_eq!(plain[0], (35.0, 36.0));
        near(rate(&plain, 32.5, 62.5), 0.2, 1e-9);
        assert!(right("rate30", "0.2"));
        assert!(!right("rate30", "0.17"));
        // 5 / 30, the tempting answer.
        near(5.0 / 30.0, 0.1667, 0.0001);
        // A restart after 45 s: 14, 15, 16, then 1, 2, 3.
        let restart = [
            (35.0, 14.0),
            (40.0, 15.0),
            (45.0, 16.0),
            (50.0, 1.0),
            (55.0, 2.0),
            (60.0, 3.0),
        ];
        near(rate(&restart, 32.5, 62.5), 0.2, 1e-9);
        assert_eq!(answer("restart").check(&Given::Choice(0)), Ok(true));
        // A missed scrape at 50 s: 11, 12, 13, then 1, 2.
        let missed = [
            (35.0, 11.0),
            (40.0, 12.0),
            (45.0, 13.0),
            (55.0, 1.0),
            (60.0, 2.0),
        ];
        near(rate(&missed, 32.5, 62.5) * 30.0, 4.8, 1e-9);
        near(rate(&missed, 32.5, 62.5), 0.16, 1e-9);
        let all = tasks();
        assert!(all.contains(
            "over (32.50, 62.50]: 6 samples, 0 resets, increase 6.0000, rate 0.2000 a second"
        ));
        assert!(all.contains(
            "over (32.50, 62.50]: 5 samples, 1 reset, increase 4.8000, rate 0.1600 a second"
        ));
        // scrape.py does what the test does: the 1.1 threshold, half an
        // interval, the zero point, and the end half an interval on.
        for s in ["1.1", "average / 2", "samples[-1][0] + a.every / 2"] {
            assert!(SCRAPE_PY.contains(s), "{s}");
        }
    }

    #[test]
    fn the_alert_delay_follows_from_the_files() {
        let scrape = seconds(value(PROMETHEUS_YML, "scrape_interval:"));
        let eval = seconds(value(PROMETHEUS_YML, "evaluation_interval:"));
        let node_down = LAB_RULES.split("alert: NodeDown").nth(1).unwrap();
        let hold = seconds(value(node_down, "for:"));
        let wait = seconds(value(ALERTMANAGER_YML, "group_wait:"));
        near(scrape + eval + hold + wait, 50.0, 1e-9);
        assert!(right("alertdelay", "50"));
        assert!(!right("alertdelay", "40"));
        // At production values: rules.yml's 5m, Alertmanager's default 30s,
        // lesson 3's 15 s scrape and evaluation.
        let prod = RULES.split("alert: NodeDown").nth(1).unwrap();
        assert_eq!(seconds(value(prod, "for:")), 300.0);
        assert_eq!(value(prod, "keep_firing_for:"), "2m");
        assert!(ALERTMANAGER_YML.contains("group_wait: 10s # default 30s"));
        near(15.0 + 15.0 + 300.0 + 30.0, 360.0, 1e-9);
        // The run's 44 s: stopped at 08:23:05, printed at 08:23:49.
        assert_eq!((23 * 60 + 49) - (23 * 60 + 5), 44);
        assert!(
            tasks().contains("08:23:49 UTC  firing  group {alertname=NodeDown, node=laptoptwo}")
        );
        // The inhibition is by node, and the timers are lesson 3's defaults
        // in the comments.
        assert!(ALERTMANAGER_YML.contains("equal: [node]"));
        // NodeDown does not mute itself.
        assert!(ALERTMANAGER_YML.contains("alertname!=\"NodeDown\""));
        // 31 samples at 15 s from 60 s end at 8m30s.
        assert_eq!(60 + 30 * 15, 8 * 60 + 30);
        assert!(RULES_TEST.contains("down for 31 (60 s to 8m30s)"));
        assert!(tasks().contains("`Checking 'alertmanager.yml'  SUCCESS`"));
        assert!(ALERTMANAGER_YML.contains("group_interval: 30s # default 5m"));
        assert!(ALERTMANAGER_YML.contains("repeat_interval: 1h # default 4h"));
        // Every lab rule's for: gives its production value beside it, except
        // where the comment above the expression does.
        for rule in LAB_RULES.split("- alert: ").skip(1) {
            assert!(rule.contains("production"), "{rule}");
        }
        // The lab's windows hold at least four scrapes.
        assert!(LAB_RULES.contains("[30s]") && LAB_RULES.contains("[1m]"));
        assert!(30.0 / scrape >= 4.0);
    }

    #[test]
    fn the_other_answers_follow() {
        // CPUQuota=50%: 50 ms of every 100 ms.
        assert!(tasks().contains("`50000 100000`"));
        assert!(tasks().contains("nr_throttled 150"));
        assert_eq!(
            answer("throttle").check(&Given::Multi(vec![0, 1, 2])),
            Ok(true)
        );
        // 7.5 s of CPU in about 15 s is half a CPU.
        near(7_547_869.0 / 15_000_000.0, 0.5, 0.01);
        // xids.py counts only the NVRM: Xid lines, in both forms.
        assert!(XIDS_PY.contains("(?:PCI:)?"));
        let xids: Vec<&str> = KERNEL_LOG
            .lines()
            .filter(|l| l.contains("NVRM: Xid ("))
            .collect();
        assert_eq!(xids.len(), 5);
        assert!(xids.iter().any(|l| l.contains("Xid (0000:03:00)")));
        assert!(KERNEL_LOG.lines().next().unwrap().contains("XID 541"));
        assert_eq!(answer("xids").check(&Given::Multi(vec![2, 3])), Ok(true));
        assert_eq!(answer("timer").check(&Given::Choice(1)), Ok(true));
        assert!(TIMER.contains("OnCalendar=minutely") && TIMER.contains("AccuracySec=1s"));
        assert!(!TIMER.contains("[Install]") && !SERVICE.contains("[Install]"));
        assert_eq!(answer("checkmode").check(&Given::Choice(0)), Ok(true));
        assert_eq!(
            SITE_YML
                .matches("ignore_errors: \"{{ ansible_check_mode }}\"")
                .count(),
            5
        );
        assert!(tasks().contains(
            "ok=13   changed=7    unreachable=0    failed=0    skipped=0    rescued=0    ignored=5"
        ));
        assert_eq!(answer("swap").check(&Given::Choice(1)), Ok(true));
        // 100M is 104857600 bytes, and memhog refuses more than 200 MB or 60 s.
        assert_eq!(100 * 1024 * 1024, 104_857_600);
        assert!(MEMHOG_PY.contains("10 <= mb <= 200 and 1 <= seconds <= 60"));
        assert!(GPU_PROM.contains("-le 600"));
        // 90 % of 2.1 GHz is 1.89 GHz; the loaded clock stayed below it.
        near(0.9 * 2_100_000_000.0, 1_890_000_000.0, 1.0);
        assert!(tasks().contains("lab_gpu_sm_clock_hertz{gpu=\"0\"} 1680000000"));
    }

    #[test]
    fn everything_listens_where_it_should() {
        // Neither netboot file names a home network or a real interface;
        // the proxy is bound to one interface, which the learner must name.
        for conf in [CABLE_CONF, PROXY_CONF] {
            assert!(!conf.contains("192.168."));
            for word in conf.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
                for real in ["enp", "eno", "ens", "eth", "wlp", "wlan"] {
                    assert!(!word.starts_with(real), "{word}");
                }
            }
        }
        assert!(CABLE_CONF.contains("\ninterface=CABLE-IF\n"));
        assert!(PROXY_CONF.contains("\ninterface=HOUSE-IF\n"));
        assert!(PROXY_CONF.contains("\nbind-interfaces\n"));
        assert!(PROXY_CONF.contains("\ndhcp-range=HOUSE.SUBNET.0,proxy\n"));
        let all = tasks();
        assert!(all.contains("dnsmasq: bad dhcp-range at line 12 of dnsmasq-proxy.conf"));
        // The QEMU boot names the script directly and attaches no disk.
        let qemu = commands()
            .into_iter()
            .find(|c| c.starts_with("qemu-system-x86_64"))
            .unwrap();
        assert!(qemu.contains("tftp=lab/netboot,bootfile=boot.ipxe"));
        assert!(!qemu.contains("-hda") && !qemu.contains("-drive"));
        // boot.ipxe has the arguments of Ubuntu's pxelinux.cfg/default.
        assert!(BOOT_IPXE.contains("root=/dev/ram0 ramdisk_size=1500000 ip=dhcp iso-url=https://releases.ubuntu.com/26.04.1/ubuntu-26.04.1-live-server-amd64.iso"));
        // The one-laptop fallback.
        assert!(all.contains("With one laptop: run node_exporter on 127.0.0.1:19100"));
        // Grafana's checks as its source has them.
        assert!(!everything().contains("checks GitHub"));
        assert!(GRAFANA_INI.contains("at start and every 24 h"));
        assert!(EXPORTER_PY.contains("\"127.0.0.1\""));
        assert!(WEBHOOK_PY.contains("\"127.0.0.1\""));
        assert!(PROMETHEUS_YML.contains("\"127.0.0.1:19093\""));
        assert!(ALERTMANAGER_YML.contains("http://127.0.0.1:19095/"));
        assert!(GRAFANA_INI.contains("http_addr = 127.0.0.1"));
        for key in [
            "reporting_enabled = false",
            "check_for_updates = false",
            "check_for_plugin_updates = false",
            "news_feed_enabled = false",
            "disable_gravatar = true",
        ] {
            assert!(GRAFANA_INI.contains(key), "{key}");
        }
        assert!(CABLE_CONF.contains("port=0") && CABLE_CONF.contains("bind-interfaces"));
        for m in MATERIAL {
            assert!(!m.contains("listen-address=0.0.0.0"));
        }
        for line in INVENTORY
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains("listen="))
        {
            let addr = line.split("listen=").nth(1).unwrap();
            assert!(
                addr.starts_with("127.0.0.1:") || addr.starts_with("10.42.0."),
                "{line}"
            );
        }
    }

    #[test]
    fn the_undo_names_all_site_yml_makes() {
        let version = value(SITE_YML, "ne_version:").trim_matches('"').to_owned();
        let cmds = commands();
        let undo: Vec<&String> = cmds
            .iter()
            .filter(|c| {
                c.starts_with("sudo rm")
                    || c.starts_with("sudo userdel")
                    || c.starts_with("sudo groupdel")
                    || c.starts_with("sudo systemctl disable")
                    || c.starts_with("sudo apt install systemd-timesyncd")
            })
            .collect();
        let has = |what: &str| undo.iter().any(|c| c.split(' ').any(|w| w == what));
        // Every path site.yml writes.
        for line in SITE_YML.lines() {
            let line = line.trim();
            for key in ["dest: ", "path: "] {
                if let Some(v) = line.strip_prefix(key) {
                    let v = v.trim_matches('"').replace("{{ ne_version }}", &version);
                    if v == "/opt" {
                        continue;
                    }
                    assert!(has(&v), "{v}");
                }
            }
        }
        // The unpacked folder.
        assert!(has(&format!("/opt/node_exporter-{version}.linux-amd64")));
        // Its users, groups and unit, and chrony's removal undone.
        for name in ["labuser", "node_exporter", "proj-vision", "proj-speech"] {
            assert!(SITE_YML.contains(name), "{name}");
            assert!(has(name), "{name}");
        }
        assert!(cmds.iter().any(|c| c == "sudo userdel -r labuser"));
        assert!(
            cmds.iter()
                .any(|c| c == "sudo systemctl disable --now node_exporter")
        );
        assert!(SITE_YML.contains("name: chrony"));
        assert!(has("systemd-timesyncd"));
        // Marked not run, and the export keeps Ansible's files in the folder.
        assert!(tasks().contains("this undoes it (**not run**)"));
        assert!(
            cmds.iter()
                .any(|c| c.contains("ANSIBLE_REMOTE_TEMP=~/opslab/ansible-tmp"))
        );
    }

    #[test]
    fn nothing_identifying_is_shown() {
        let mut texts = vec![everything()];
        texts.extend(MATERIAL.iter().map(|m| (*m).to_owned()));
        for text in &texts {
            assert!(!text.contains("instance-2026"), "the server's host name");
            for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
                // No UUID-shaped token: 8-4-4-4-12 hex digits.
                let parts: Vec<&str> = word.split('-').collect();
                let uuid = parts.len() == 5
                    && parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
                    && parts
                        .iter()
                        .all(|p| p.chars().all(|c| c.is_ascii_hexdigit()));
                assert!(!uuid, "{word}");
                // No long run of hex digits (device IDs, fingerprints).
                let hex = word.len() >= 16 && word.chars().all(|c| c.is_ascii_hexdigit());
                assert!(!hex, "{word}");
            }
            // No address in 100.64.0.0/10, where a tailnet's live.
            for t in text.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
                let o: Vec<u32> = t.split('.').filter_map(|x| x.parse().ok()).collect();
                assert!(
                    !(o.len() == 4 && o[0] == 100 && (64..128).contains(&o[1])),
                    "{t}"
                );
            }
            // No MAC-shaped token.
            for t in text.split(|c: char| !(c.is_ascii_hexdigit() || c == ':')) {
                let parts: Vec<&str> = t.trim_matches(':').split(':').collect();
                assert!(
                    !(parts.len() == 6 && parts.iter().all(|p| p.len() == 2)),
                    "{t}"
                );
            }
        }
    }
}
