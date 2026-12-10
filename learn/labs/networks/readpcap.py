"""Read a pcap file, Ethernet II frames, and check every IPv4 and TCP checksum.

    python3 -I readpcap.py FILE           one block per frame
    python3 -I readpcap.py FILE --brief   one line per frame

For TCP it names the flags and the options; for UDP to port 4791 (RoCEv2)
it reads the InfiniBand Base Transport Header that follows the UDP header,
and the RDMA Extended Transport Header of a write's first packet or a read
request, with the immediate data of a write with immediate. It reads
both byte orders and both timestamp units of the pcap format.
"""

import struct
import sys

FLAGS = "FIN SYN RST PSH ACK URG ECE CWR".split()
OPTIONS = {0: "EOL", 1: "NOP", 2: "MSS", 3: "WS", 4: "SACK_PERM", 5: "SACK", 8: "TS"}
# Reliable-connected opcodes of the BTH, as include/rdma/ib_pack.h names them
OPCODES = {0x00: "SEND_FIRST", 0x01: "SEND_MIDDLE", 0x02: "SEND_LAST",
           0x04: "SEND_ONLY", 0x06: "RDMA_WRITE_FIRST", 0x07: "RDMA_WRITE_MIDDLE",
           0x08: "RDMA_WRITE_LAST", 0x0A: "RDMA_WRITE_ONLY",
           0x0B: "RDMA_WRITE_ONLY_WITH_IMMEDIATE", 0x0C: "RDMA_READ_REQUEST",
           0x10: "RDMA_READ_RESPONSE_ONLY", 0x11: "ACKNOWLEDGE"}
# Opcodes whose BTH is followed by a RETH (16 bytes): a write's first or only
# packet, and a read request; 0x0B then carries 4 bytes of immediate data
RETH = (0x06, 0x0A, 0x0B, 0x0C)


def ones_sum(data):
    """RFC 1071's sum; a correct header with its checksum in it sums to ffff."""
    if len(data) % 2:
        data += b"\0"
    s = sum(int.from_bytes(data[i:i + 2], "big") for i in range(0, len(data), 2))
    while s >> 16:
        s = (s & 0xFFFF) + (s >> 16)
    return s


def verdict(s):
    return "ok" if s == 0xFFFF else f"BAD (sums to {s:04x})"


def records(path):
    data = open(path, "rb").read()
    for order in "<>":
        magic, major, minor, _, _, snaplen, link = struct.unpack(order + "IHHIIII", data[:24])
        if magic in (0xA1B2C3D4, 0xA1B23C4D):
            break
    else:
        sys.exit(f"{path}: not a pcap file (magic {data[:4].hex()})")
    unit = "us" if magic == 0xA1B2C3D4 else "ns"
    print(f"{path}: pcap {major}.{minor}, {'little' if order == '<' else 'big'}-endian,"
          f" link type {link & 0xFFFF}, snaplen {snaplen}, timestamps in {unit}")
    if link & 0xFFFF != 1:
        sys.exit("only link type 1, Ethernet, is read here")
    off = 24
    while off + 16 <= len(data):
        sec, frac, caplen, origlen = struct.unpack(order + "IIII", data[off:off + 16])
        yield sec + frac / (1e6 if unit == "us" else 1e9), data[off + 16:off + 16 + caplen], origlen
        off += 16 + caplen


def tcp(seg, src, dst, brief):
    sport, dport, seq, ack, off, flags, win, csum = struct.unpack("!HHIIBBHH", seg[:18])
    hlen = (off >> 4) * 4
    names = "|".join(f for i, f in enumerate(FLAGS) if flags >> i & 1)
    pseudo = src + dst + struct.pack("!BBH", 0, 6, len(seg))
    check = verdict(ones_sum(pseudo + seg))
    data = len(seg) - hlen
    if brief:
        return f"TCP {sport} > {dport} [{names}] seq {seq} len {data} csum {check}"
    opts, i, raw = [], 20, seg
    while i < hlen:
        kind = raw[i]
        if kind in (0, 1):
            opts.append(OPTIONS[kind])
            i += 1
            continue
        length = raw[i + 1] if i + 1 < hlen else 0
        if length < 2:  # a malformed option would loop for ever
            opts.append(f"(option {kind} with length {length}: not read further)")
            break
        body = raw[i + 2:i + length]
        value = int.from_bytes(body, "big") if kind in (2, 3) else body.hex()
        if kind == 8:
            value = "%d,%d" % struct.unpack("!II", body)
        opts.append(f"{OPTIONS.get(kind, kind)}" + (f"={value}" if body else ""))
        i += length
    return (f"  TCP  {sport} > {dport}, header {hlen} bytes, flags {names}\n"
            f"       seq {seq}, ack {ack}, window {win}, {data} bytes of data\n"
            f"       options {' '.join(opts) or 'none'}\n"
            f"       checksum 0x{csum:04x}: {check}")


def roce(payload, brief):
    """The BTH: opcode, flags, partition key, destination QP, PSN (12 bytes)."""
    op, flags, pkey, dqpn, psn = struct.unpack("!BBHI I", payload[:12])
    name = OPCODES.get(op, f"opcode 0x{op:02x}")
    line = f"BTH {name} dest QP 0x{dqpn & 0xFFFFFF:06x} PSN {psn & 0xFFFFFF}"
    if op in RETH:
        va, rkey, length = struct.unpack("!QII", payload[12:28])
        line += f"\n       RETH va 0x{va:x} rkey 0x{rkey:x} length {length}"
    if op == 0x0B:
        line += f"\n       ImmDt 0x{payload[28:32].hex()}"
    if brief:
        return line.split("\n")[0]
    return (f"       {line}\n       ackreq {psn >> 31}, pkey 0x{pkey:04x},"
            f" {len(payload) - 12 - 4} bytes after the BTH, then 4 of ICRC")


def frame(n, t, fr, origlen, brief):
    dst, src, etype = fr[0:6], fr[6:12], int.from_bytes(fr[12:14], "big")
    out = [f"frame {n}: {len(fr)} bytes (of {origlen}), at {t:.6f}"]
    if etype != 0x0800:
        return out[0] + f", EtherType 0x{etype:04x}: not IPv4, not read"
    out.append(f"  Ethernet {src.hex(':')} > {dst.hex(':')}, type 0x0800 IPv4")
    ip = fr[14:]
    ihl, total, ttl, proto = (ip[0] & 0x0F) * 4, int.from_bytes(ip[2:4], "big"), ip[8], ip[9]
    saddr, daddr = ip[12:16], ip[16:20]
    ipcheck = verdict(ones_sum(ip[:ihl]))
    a, b = ".".join(map(str, saddr)), ".".join(map(str, daddr))
    out.append(f"  IPv4 {a} > {b}, header {ihl}, total {total}, ttl {ttl},"
               f" protocol {proto}, checksum 0x{ip[10:12].hex()}: {ipcheck}")
    seg = ip[ihl:total]
    if proto == 6:
        t_line = tcp(seg, saddr, daddr, brief)
    elif proto == 17:
        sport, dport, ulen, ucsum = struct.unpack("!HHHH", seg[:8])
        t_line = f"  UDP  {sport} > {dport}, length {ulen}, checksum 0x{ucsum:04x}"
        if dport == 4791:
            t_line += ("; " if brief else "\n") + roce(seg[8:ulen], brief)
    else:
        t_line = f"  protocol {proto}: not read"
    if brief:
        return f"{n:>4} {a} > {b} ip {ipcheck} {t_line.strip()}"
    return "\n".join(out + [t_line])


def main(argv):
    if not argv:
        sys.exit(__doc__)
    brief = "--brief" in argv
    for n, (t, fr, origlen) in enumerate(records(argv[0]), 1):
        print(frame(n, t, fr, origlen, brief))


main(sys.argv[1:])
