# The networks lab

The material of the lab "From a handshake to soft RoCE" in the course
"Networks and interconnects". Six short Python programs, standard library
only. Read each before you run it, and run each with `python3 -I`, which
keeps the current directory and your environment's packages out of
Python's path. They were run with Python 3.14.4 on an ARM server
(aarch64, Ubuntu, kernel 7.0) and on three x86-64 laptops (Ubuntu 26.04,
kernel 7.0.0-48).

| File | What it does | macOS (expected, not tried) |
| --- | --- | --- |
| `frame.py` | Builds, field by field, the SYN a Linux laptop sends to an `iperf3` server and the first data segment after it (Ethernet II, IPv4, TCP with MSS, SACK-permitted, timestamps and window scale), computes the IPv4 and TCP checksums, prints the bytes as `xxd` does, and with `--pcap FILE` writes them as a pcap file. `--flip ttl` or `--flip data` damages one bit after the checksums are computed. | runs |
| `readpcap.py` | Reads a pcap file (either byte order, microsecond or nanosecond timestamps, link type 1), prints each frame's Ethernet, IPv4 and TCP or UDP header, checks the IPv4 and TCP checksums, and for UDP to port 4791 (RoCEv2) reads the BTH, and the RETH of a write's first or only packet (with the immediate data of a write with immediate) or of a read request. `--brief` prints one line a frame. | runs |
| `transfer.py` | A TCP transfer, over loopback (`loop`) or between two machines (`serve` and `send`), that prints the sending socket's `rto`, `rtt`, `cwnd`, `ssthresh`, `bytes_acked` and retransmissions from `ss -tni` twice a second, and how `/proc/net/snmp` moved. `--cc reno` sets this socket's congestion control. | Linux only (`ss`, `/proc`, `TCP_CONGESTION`) |
| `writes.py` | Sends 64 MiB over loopback in writes of the size you give, and counts the `send` and `recv` calls and the data segments. | runs; prints `-` for the segments |
| `rtt.py` | Lesson 7's round-trip script, unchanged: 1 000 timed round trips of 64 bytes, with percentiles. `loop` serves itself on 127.0.0.1. | runs |
| `load.py` | Keeps one core busy for the seconds you give (at most 60), then stops by itself. | runs (there is no `taskset`) |

The pcap layout `frame.py` writes and `readpcap.py` reads is
draft-ietf-opsawg-pcap-09 (19 September 2026), still an Internet-Draft,
intended as Historic: a 24-byte file header (magic `a1b2c3d4`, version 2.4,
two reserved words, the snapshot length, the link type), then for each
frame a 16-byte record header (seconds, microseconds, captured length,
original length) and the frame, unpadded, all in the writer's byte order.
Link type 1 is Ethernet (draft-ietf-opsawg-pcaplinktype-18). Like a
capture on Linux, the frames hold no FCS.

Part two of the lab needs two Linux machines joined by a cable and root on
both (`tcpdump`, `tc`, `ethtool -K`, soft RoCE). On Ubuntu 26.04:

```bash
sudo apt install tcpdump iperf3 ethtool rdma-core ibverbs-utils rdmacm-utils perftest
```

Nothing here writes outside the folder you run it in, and every program
ends by itself (`transfer.py serve` ends with Ctrl-C).
