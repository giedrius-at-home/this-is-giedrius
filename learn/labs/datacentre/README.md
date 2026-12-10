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
| `temps.py` | Prints the hottest temperature of each hwmon device (what `sensors` reads), any fan, and with `--gpu` the GPU's temperature, power and clock-event reasons from `nvidia-smi`, every few seconds for at most 600 s. With `--limit C --stop PID` it sends SIGTERM to the load PID when any hwmon reading reaches C degrees (the GPU's temperature is not part of that check). Read only. | Linux only (`/sys/class/hwmon`) |
| `gpuload.py` | Loads an Nvidia GPU for at most 60 s through the driver's own `libcuda.so.1` with `ctypes`: a kernel written in PTX, each thread a chain of single-precision multiply-adds, launched again and again. Each chain depends on itself, so its GFLOP/s is a sign that the GPU worked, not its peak. | no (no Nvidia driver on a Mac) |
| `checklist.md` | What to have settled before you open a laptop, and after. It does not replace the maker's manual for your model. | text |

The tree follows the schemas, with these choices of the lab's own: the
fans' and supplies' values, the `Message` texts and `Severity` of the log
entries, and `"RedfishVersion": "1.25.0"`, the specification the course
read. A `LogEntry` of type SEL keeps the record's event data in
`MessageId` in the form `0xNNaabbcc` that the LogEntry schema describes
(the event direction and type byte, then event data 1 to 3).

Part two of the lab runs as root on your own Linux laptops. The packages it
uses, from Ubuntu 26.04's archive:

```bash
sudo apt install lm-sensors lshw usbutils pciutils smartmontools nvme-cli stress-ng memtester fio ipmitool openipmi python3-venv
```

Installing `ipmitool` also installs its `ipmievd` service, and `openipmi`
an init script that loads the kernel's IPMI drivers: on a laptop with no
BMC neither has anything to do. If you would rather install nothing, `apt
download` the package and unpack it into a folder of your own with
`dpkg-deb -x`, as the lab's own runs did; libraries a program needs then go
on `LD_LIBRARY_PATH`.

Nothing here writes outside the folder you run it in. `rfserve.py` runs
until you stop it; every other program ends by itself.
