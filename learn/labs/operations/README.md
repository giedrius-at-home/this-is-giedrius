# The operations lab: from bare metal to a dashboard

Material for the lab `operations.lab`. Read each file before you run it.
Everything that listens binds 127.0.0.1 or the cable address (10.42.0.1,
10.42.0.2), never all interfaces, on a port from 19000 up; stop each
program with `kill` and the PID that `$!` gave you.

## Part one: one Linux machine, no root

| File | What it is |
|---|---|
| `exporter.py` | A Prometheus exporter in the standard library: a counter, a gauge read from `/proc/pressure/cpu`, a histogram. `python3 -I exporter.py PORT`. |
| `scrape.py` | Scrapes an exporter on a fixed beat and computes `rate()` and `increase()` the way Prometheus 3.16.0 does (extrapolatedRate's five steps, in its docstring). `--once` prints one line for a timer. |
| `learn-scrape.service`, `learn-scrape.timer` | A user service that runs `scrape.py --once`, and a timer that starts it every minute. Copied to `~/.config/systemd/user/`, started, never enabled; the lab's last part one task removes them. |
| `kernel.log` | Ten kernel log lines: GPU Xids in both of NVIDIA's forms, block-device errors in the form of Linux 7.0's `blk_print_req_error()`, and two lines that look alike but are neither. |
| `xids.py` | Sorts such lines: each Xid with its actions from a small table copied from NVIDIA's Xid catalogue, each disk with its errors, and the lab's own drain rule. `python3 -I xids.py kernel.log`. |

## Part two: the laptops

| File | What it is |
|---|---|
| `netboot/dnsmasq-cable.conf` | dnsmasq 2.92 as a full DHCP and TFTP server on the cable only, iPXE chainloading. Put your cable's interface in `interface=` (shipped as `CABLE-IF`). Checked with `dnsmasq --test -C`; never started in the lab. |
| `netboot/dnsmasq-proxy.conf` | dnsmasq as a proxy DHCP server beside a house router, on one interface: no addresses, only boot information. Shipped with `HOUSE-IF` and `HOUSE.SUBNET.0`, so it refuses to load until you put in yours. Never started. |
| `netboot/boot.ipxe` | An iPXE script that loads Ubuntu 26.04's netboot kernel and initrd over HTTP. Not run. |
| `ansible/local.ini` | An inventory of one laptop talking to itself (`ansible_connection=local`). |
| `ansible/inventory.ini` | The three laptops; needs ssh with keys between them. Written, not run. |
| `ansible/site.yml` | Makes the laptops alike: chrony, two groups, a user, node_exporter 1.13.1 as a systemd unit. Run only with `--check --diff` in the lab. |
| `ansible/node_exporter.service.j2` | The unit site.yml writes. |
| `ansible/drift.yml`, `ansible/node.conf.j2` | A playbook that writes only into its own `out/` folder, so it can be run for real, twice, and caught after a hand edit. |
| `monitoring/prometheus.yml` | Prometheus 3.16.0 on laptopone, 127.0.0.1:19090, scraping node_exporter on both ends of the cable every 5 s. |
| `monitoring/rules.yml` | The rules with this lab's production values. Tested by `rules-test.yml`. |
| `monitoring/lab-rules.yml` | The same rules with lab values, short enough to fire within minutes; each comment gives the production value. |
| `monitoring/rules-test.yml` | `promtool test rules`: NodeDown's `for` and `keep_firing_for`, and DiskAlmostFull, in virtual time. |
| `monitoring/alertmanager.yml` | Alertmanager 0.35.1, 127.0.0.1:19093: lab timers, an inhibition by node, everything to the webhook. |
| `monitoring/webhook.py` | Prints each notification Alertmanager sends, on 127.0.0.1. |
| `monitoring/gpu-prom.sh` | Writes `nvidia-smi --query-gpu` readings as gauges for node_exporter's textfile collector, every 5 s, for at most 600 s. |
| `monitoring/memhog.py` | Takes at most 200 MB for at most 60 s; run it only inside `systemd-run --user --scope -p MemoryMax=...`. |
| `grafana/custom.ini`, `grafana/prometheus.yaml` | Grafana 13.4.0 on loopback with its reports and update checks off, and the lab's Prometheus as a data source. Not run in the lab. |

The GPU load is `learn/labs/datacentre/gpuload.py`, from the datacentre lab.

## What to fetch, and what installing would change

The lab's own run installed nothing with apt on any laptop. Prometheus,
Alertmanager and node_exporter are release tarballs from the Prometheus
project's GitHub releases, checked with `sha256sum -c` against each
release's `sha256sums.txt`, unpacked in the lab's folder and run by path.
ansible-core 2.22.1 (it needs Python 3.13 or later) goes into a virtual
environment in the lab's folder. Ubuntu 26.04 without the `python3-venv`
package cannot make one with pip inside: the lab makes it
`--without-pip` and uses pip from `python3-pip-whl`, fetched with
`apt-get download` and unpacked with `dpkg-deb -x`, which runs no
maintainer script.

If you choose to install instead, know the side effects first:

- `site.yml` for real (not in this lab) installs chrony, which on Ubuntu
  26.04 REMOVES systemd-timesyncd (`apt-get install --simulate chrony`
  shows it), adds two groups, a user and a system user, writes under
  `/opt`, `/usr/local/bin`, `/var/lib/node_exporter` and
  `/etc/systemd/system`, and enables node_exporter at boot. The lab's
  task on Ansible gives the commands that undo it (not run).
- Grafana 13.4.0, unless told not to, sends usage counters to
  stats.grafana.org every 24 hours, asks grafana.com for a new Grafana at
  start and every 24 hours, and for plugin updates every ten minutes;
  `grafana/custom.ini` turns those off. Its tarball is about 500 MB.

## Removing it

Part one: stop the timer, remove the two unit files from
`~/.config/systemd/user/`, `systemctl --user daemon-reload`, then the
lab's folder. The journal keeps the scrape lines until it rotates them.
Part two: stop every program by its PID, check that `ss -ltnp` shows none
of the lab's ports, detach the loop device by its file, and remove the
lab's folder on each laptop.
