"""Replace a file the safe way, printing every system call as it is made.

    python3 -I replace.py FILE TEXT

Lesson 2's recipe: write a temporary file beside FILE, fsync it, close it,
rename it over FILE, then fsync the directory. Each call is printed with
its result, and FILE's inode number before and after. If FILE does not
exist yet, it is first created holding "old".
"""

import os
import sys


def call(text, fn, *args):
    result = fn(*args)
    print(f"{text} = {0 if result is None else result}")
    return result


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    path, text = sys.argv[1], sys.argv[2].encode() + b"\n"
    if not os.path.exists(path):
        with open(path, "wb") as f:
            f.write(b"old\n")
    folder = os.path.dirname(path) or "."
    tmp = path + ".tmp"
    print(f"{path}: inode {os.stat(path).st_ino}, holds {open(path, 'rb').read()!r}")
    flags = os.O_WRONLY | os.O_CREAT | os.O_TRUNC
    fd = call(f'open("{tmp}", O_WRONLY|O_CREAT|O_TRUNC, 0o644)', os.open, tmp, flags, 0o644)
    n = call(f"write({fd}, {len(text)} bytes)", os.write, fd, text)
    assert n == len(text), "a real program loops until all is written"
    call(f"fsync({fd})", os.fsync, fd)
    call(f"close({fd})", os.close, fd)
    call(f'rename("{tmp}", "{path}")', os.rename, tmp, path)
    dfd = call(f'open("{folder}", O_RDONLY)', os.open, folder, os.O_RDONLY)
    call(f"fsync({dfd})", os.fsync, dfd)
    call(f"close({dfd})", os.close, dfd)
    print(f"{path}: inode {os.stat(path).st_ino}, holds {open(path, 'rb').read()!r}")


main()
