# The datacentre lab

The material of the lab "Your own machines: inventory, power, burn-in and a
BMC on loopback" in the course "Datacentre and hardware". Python's standard
library only; read each file before you run it, and run each with
`python3 -I`, which keeps the current directory and your environment's
packages out of Python's path. They were run with Python 3.14.4 on an ARM
server (aarch64, Ubuntu, kernel 7.0) and on x86-64 laptops (Ubuntu 26.04,
kernel 7.0.0-48).

| File | What it is | macOS (expected, not tried) |
| --- | --- | --- |
| `tree.json` | Node 7 of *Remote management: BMC, IPMI, Redfish* as 29 Redfish resources, keyed by their `@odata.id`: the service root, the system, the chassis with its `ThermalSubsystem` (six fans, Fan4 failed) and `PowerSubsystem` (four supplies, PSU3 without input), the BMC with its IPMI SEL as three `LogEntry` resources (the records of `sel.bin`), and the session service. Every `@odata.type` is the newest version in DMTF's schema bundle 2026.2. | data |
| `rfserve.py` | Serves `tree.json` on 127.0.0.1 over plain HTTP, read only (GET and HEAD). `/redfish` and the service root answer without a password; everything else wants HTTP Basic authentication as `learner` with the password `not-a-real-password` (fake). It is not a BMC, has no sessions, no `$metadata` and no HTTPS. Port 0 lets the kernel pick a free port; the first line printed names it. | runs |
| `rfwalk.py` | Walks a Redfish service from `/redfish/v1/` by following every `@odata.id` it finds, each once; prints every resource whose `Status` has a `Health` or `HealthRollup` other than OK, every log entry whose `Severity` is not OK, and the number of GETs. `--user NAME:PASSWORD` for Basic authentication, `--list` to print every resource with its `@odata.type`. | runs |
| `sel.bin` | Three 16-byte IPMI SEL records, the model's, the same bytes as the lesson's `bmc-sel` figure: the inlet temperature passing its upper critical threshold, a correctable memory error, and PSU3 losing its input. | data |
| `sel.py` | Decodes `sel.bin` field by field, little-endian, and prints the line `ipmitool sel elist` would print for each record in the C locale with the time zone UTC. The sensor names and conversion factors are the model's SDR repository from the lesson. | runs |
| `temps.py` | Prints the hottest temperature of each hwmon device (what `sensors` reads), any fan, and with `--gpu` the GPU's temperature, power and clock-event reasons from `nvidia-smi`, every few seconds for at most 600 s. Each sensor gets its own limit, printed at the start: its `crit` minus a margin (5 C by default), or its `max` (what `sensors` prints as `high`) if lower; `--limit NAME=C` gives one to a device that states none (`k10temp=90`), and where the device states one too, the lower is used. A `crit` or `max` outside 20 to 150 C is printed as implausible and ignored, and `--limit` takes only 20 to 150. With `--stop PID` (above 1) it sends SIGTERM to that load when any sensor reaches its limit; if it may not signal that process, it says so and you stop the load yourself. A sensor that stops reading is named on each line. The GPU's temperature is shown, not checked. Read only. The per-device limits were tested on a fake hwmon tree, not yet on a laptop. | Linux only (`/sys/class/hwmon`) |
| `gpuload.py` | Loads an Nvidia GPU for at most 60 s through the driver's own `libcuda.so.1` with `ctypes`: a kernel written in PTX, each thread a chain of single-precision multiply-adds, launched again and again. Each chain depends on itself, so its GFLOP/s is a sign that the GPU worked, not its peak. | no (no Nvidia driver on a Mac) |
| `checklist.md` | What to have settled before you open a laptop, and after. It does not replace the maker's manual for your model. | text |

The tree follows the schemas, with these choices of the lab's own: the
fans' and supplies' values, the `Message` texts and `Severity` of the log
entries, and `"RedfishVersion": "1.25.0"`, the specification the course
read. A `LogEntry` of type SEL keeps the record's event data in
`MessageId` in the form `0xNNaabbcc` that the LogEntry schema describes
(the event direction and type byte, then event data 1 to 3).

Part two of the lab runs as root on your own Linux laptops. The packages it
uses, from Ubuntu 26.04's archive (turbostat is in `linux-tools-common`
with the tools for your running kernel, `linux-tools-$(uname -r)`; fwupd
only if you choose the firmware step):

```
lm-sensors lshw usbutils pciutils smartmontools nvme-cli stress-ng memtester
fio ipmitool openipmi python3-venv linux-tools-common linux-tools-$(uname -r) fwupd
```

Before you install any of them, note which you already have, so that you
remove only what you added:

```bash
dpkg -l lm-sensors lshw usbutils pciutils smartmontools nvme-cli stress-ng memtester fio ipmitool openipmi python3-venv linux-tools-common linux-tools-$(uname -r) fwupd 2>/dev/null | grep ^ii
```

Three of them change what runs on your machine. Read from Ubuntu's own
packages (openipmi 2.0.37-1build1, fwupd 2.1.6-3ubuntu4~26.04.1, ipmitool
1.8.19-10ubuntu1), unpacked with `dpkg-deb`, not installed:

- `openipmi`'s install script registers its boot script (`update-rc.d
  openipmi defaults`), and its defaults file, `/etc/default/openipmi`
  (`IPMI_SI=yes`, `DEV_IPMI=yes`), makes that script load the kernel's IPMI
  drivers at every start. On a laptop with no BMC they have nothing to talk
  to. After installing it, `sudo systemctl disable openipmi`, or remove the
  package when you are done.
- `fwupd` enables `fwupd-refresh.timer`, which downloads the firmware
  catalogue about once an hour, and its install script starts
  `fwupd-refresh.service` at once (`deb-systemd-invoke $_dh_action
  'fwupd-refresh.service' 'fwupd-refresh.timer' 'fwupd.service'`, the
  action `start` on a first install): installing
  it downloads the catalogue, the `refresh` the lab otherwise leaves to you.
  It also installs `/usr/lib/modules-load.d/fwupd-i2c.conf`,
  which loads `i2c_dev` at every start.
- `ipmitool` registers its `ipmievd` service as disabled.

The way that changes nothing at boot is not to install them: download a
package and unpack it into a folder of your own, as the lab's own runs did:

```bash
apt-get download openipmi
```

```bash
dpkg-deb -x openipmi_*.deb ~/datacentre-lab/root
```

Then run the program from `~/datacentre-lab/root/usr/bin` with
`LD_LIBRARY_PATH=~/datacentre-lab/root/usr/lib/x86_64-linux-gnu`; a library
it needs that you do not have is downloaded and unpacked the same way.
When you are done, remove only what you installed for this lab, the
packages missing from the list you noted (the names here are an example):

```bash
sudo apt purge openipmi fwupd
```

Do not run `sensors-detect` for this lab: it probes the machine's buses and
chips to find sensors, and its manual says two of its steps "can cause
trouble on some systems"; `sensors` reads what the kernel has already
loaded.

Nothing here writes outside the folder you run it in. `rfserve.py` runs
until you stop it; every other program ends by itself.
