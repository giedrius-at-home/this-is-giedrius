"""Decode IPMI SEL records, 16 bytes each, as the bmc lesson laid them out.

Standard library only. For each standard record (type 02h) it prints the
fields, then the line `ipmitool sel elist` would print for it in the C
locale with the time zone UTC. The sensor names and the inlet sensor's
conversion factors are the model's SDR repository from the bmc lesson, not
read from any machine.

    python3 -I sel.py FILE [--elist]

--elist prints the lines only.
"""
import sys
import time

# The model's SDR repository: (generator, sensor type, number) -> name, and
# for a threshold sensor its linear factors M, B, Bexp, Rexp and its unit.
SDR = {
    (0x0020, 0x01, 0x30): ("Inlet Temp", (5, -200, -1, -1, "degrees C")),
    (0x0020, 0x08, 0x53): ("PSU3 Status", None),
}
SENSOR_TYPES = {0x01: "Temperature", 0x02: "Voltage", 0x04: "Fan", 0x08: "Power Supply",
                0x0C: "Memory"}
THRESHOLD = ["Lower Non-critical going low", "Lower Non-critical going high",
             "Lower Critical going low", "Lower Critical going high",
             "Lower Non-recoverable going low", "Lower Non-recoverable going high",
             "Upper Non-critical going low", "Upper Non-critical going high",
             "Upper Critical going low", "Upper Critical going high",
             "Upper Non-recoverable going low", "Upper Non-recoverable going high"]
SPECIFIC = {(0x0C, 0): "Correctable ECC", (0x0C, 1): "Uncorrectable ECC",
            (0x08, 0): "Presence detected", (0x08, 1): "Failure detected",
            (0x08, 3): "Power Supply AC lost"}


def le(b):
    return int.from_bytes(b, "little")


def value(factors, x):
    """ipmitool's linear conversion: (M x + B 10^Bexp) 10^Rexp."""
    m, b, bexp, rexp, _ = factors
    v = (m * x + b * 10.0 ** bexp) * 10.0 ** rexp
    return f"{v:.0f}" if abs(v - round(v)) < 1e-9 else f"{v:.2f}"


def decode(rec):
    rid, rtype, stamp, gen = le(rec[0:2]), rec[2], le(rec[3:7]), le(rec[7:9])
    stype, num, dirtype, data = rec[10], rec[11], rec[12], rec[13:16]
    etype, offset = dirtype & 0x7F, data[0] & 0x0F
    name, factors = SDR.get((gen, stype, num), (None, None))
    utc = time.gmtime(stamp)
    # Below 20000000h a timestamp counts seconds since the BMC started, not
    # since 1970; ipmitool then prints Pre-Init and the count.
    early = stamp < 0x20000000
    fields = [
        ("record id", f"{rid:04X}h ({rid})"),
        ("record type", f"{rtype:02X}h" + ("  standard, with a timestamp" if rtype == 2 else "")),
        ("timestamp", f"{stamp:08X}h = {stamp} s" + (" since the BMC started" if early else
                      f" = {time.strftime('%Y-%m-%d %H:%M:%S', utc)} UTC")),
        ("generator id", f"{gen:04X}h"),
        ("evm revision", f"{rec[9]:02X}h"),
        ("sensor type", f"{stype:02X}h  {SENSOR_TYPES.get(stype, 'Unknown')}"),
        ("sensor number", f"{num:02X}h" + (f"  {name} (the model's SDR)" if name else "")),
        ("event dir/type", f"{dirtype:02X}h  {'deasserted' if dirtype & 0x80 else 'asserted'}, "
                           f"{'threshold' if etype == 1 else 'sensor-specific' if etype == 0x6F else 'other'}"),
        ("event data", " ".join(f"{d:02X}h" for d in data) + f"  (offset {offset})"),
    ]
    sensor = SENSOR_TYPES.get(stype, "Unknown") + (f" {name}" if name else "" if num == 0 else f" #0x{num:02x}")
    if etype == 1:
        desc = THRESHOLD[offset] if offset < len(THRESHOLD) else "Unknown"
    else:
        desc = SPECIFIC.get((stype, offset), "Unknown")
    parts = [f"{rid:4x}", time.strftime("%m/%d/%y", utc), time.strftime("%H:%M:%S", utc) + " UTC",
             sensor, desc, "Deasserted" if dirtype & 0x80 else "Asserted"]
    if etype == 1 and factors and data[0] >> 4 == 0x5:
        parts.append(f"Reading {value(factors, data[1])} {'>' if offset % 2 else '<'} "
                     f"Threshold {value(factors, data[2])} {factors[4]}")
    elif etype == 0x6F and stype == 0x0C and num == 0 and data[0] & 0x30 == 0x20:
        parts.append(f"CPU {data[2] & 0x0F} DIMM {data[2] >> 4}")
    if early:
        return fields, f"{rid:4x} |  Pre-Init  |{stamp:010d}| " + " | ".join(parts[3:])
    return fields, " | ".join(parts)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    raw = open(sys.argv[1], "rb").read()
    brief = "--elist" in sys.argv[2:]
    if not brief:
        print(f"{sys.argv[1]}: {len(raw)} bytes, {len(raw) // 16} records of 16")
    for i in range(0, len(raw) - len(raw) % 16, 16):
        rec = raw[i:i + 16]
        if rec[2] != 0x02:
            print(f"record at byte {i}: type {rec[2]:02X}h, not a standard record; skipped")
            continue
        fields, line = decode(rec)
        if not brief:
            print(f"record {i // 16 + 1}, bytes {i} to {i + 15}:")
            for k, v in fields:
                print(f"  {k:<15}{v}")
            print("  elist:")
        print(("    " if not brief else "") + line)
    if len(raw) % 16:
        print(f"{len(raw) % 16} bytes left over: not a whole record")


if __name__ == "__main__":
    main()
