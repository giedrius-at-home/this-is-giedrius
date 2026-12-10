"""Take memory step by step and hold it, for the lab's memory-pressure test.

    python3 -I memhog.py MB SECONDS

Takes MB megabytes (at most 200) in steps of 10 MB, writing every page
so that each is really in use, holds them, and reads them again in a loop
until SECONDS (at most 60) have passed, printing how much it holds. Run
it only inside a limit you set first, for example
systemd-run --user --scope -p MemoryMax=100M ... It writes no file.
"""
import sys
import time

STEP = 10 * 1024 * 1024


def main():
    if len(sys.argv) != 3 or not all(a.isdigit() for a in sys.argv[1:]):
        sys.exit("usage: python3 -I memhog.py MB SECONDS")
    mb, seconds = int(sys.argv[1]), int(sys.argv[2])
    if not (10 <= mb <= 200 and 1 <= seconds <= 60):
        sys.exit("MB from 10 to 200, SECONDS from 1 to 60")
    start = time.monotonic()
    held = []
    while len(held) * 10 < mb:
        held.append(bytearray(b"\x01") * STEP)
        print(f"{time.monotonic() - start:5.1f} s  holding {len(held) * 10} MB", flush=True)
    passes = 0
    while time.monotonic() - start < seconds:
        for block in held:
            block[::4096] = b"\x02" * len(range(0, STEP, 4096))
        passes += 1
    print(f"{time.monotonic() - start:5.1f} s  {passes} passes over {len(held) * 10} MB, done", flush=True)


if __name__ == "__main__":
    main()
