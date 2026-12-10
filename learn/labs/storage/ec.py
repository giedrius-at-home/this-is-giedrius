"""A 4 + 2 Reed-Solomon code over GF(2^8), on a file, as lesson 3 built it.

    python3 -I ec.py encode FILE          FILE.ec0 to FILE.ec5, and FILE.ec
    python3 -I ec.py decode FILE OUT      OUT rebuilt from any 4 chunks

The field is lesson 3's (polynomial 0x11d, Linux's and Plank's), and so is
the coding matrix: Vandermonde rows, then column operations until the top
four rows are the identity (Plank and Ding's correction). Chunks 0 to 3
are the data cut in four (the last padded with zeros), 4 and 5 the
parities C0 and C1. FILE.ec holds the length and the SHA-256 of FILE.
"""

import hashlib
import os
import sys

K, M = 4, 2
POLY = 0x11D
EXP, LOG = [0] * 255, [0] * 256
b = 1
for i in range(255):
    EXP[i], LOG[b] = b, i
    b <<= 1
    if b & 0x100:
        b ^= POLY


def mul(a, c):
    return 0 if a == 0 or c == 0 else EXP[(LOG[a] + LOG[c]) % 255]


def inv(a):
    return EXP[(255 - LOG[a]) % 255]


def coding_matrix(k, m):
    V = [[1 if j == 0 else (0 if i == 0 else EXP[LOG[i] * j % 255]) for j in range(k)]
         for i in range(k + m)]
    for r in range(k):
        if V[r][r] == 0:
            c = next(c for c in range(r + 1, k) if V[r][c])
            for row in V:
                row[r], row[c] = row[c], row[r]
        f = inv(V[r][r])
        for row in V:
            row[r] = mul(row[r], f)
        for c in range(k):
            if c != r and V[r][c]:
                f = V[r][c]
                for row in V:
                    row[c] ^= mul(f, row[r])
    return V


def invert(A):
    """Gauss-Jordan in GF(2^8); A is k x k and invertible."""
    n = len(A)
    A = [row[:] + [int(i == j) for j in range(n)] for i, row in enumerate(A)]
    for c in range(n):
        p = next(r for r in range(c, n) if A[r][c])
        A[c], A[p] = A[p], A[c]
        f = inv(A[c][c])
        A[c] = [mul(x, f) for x in A[c]]
        for r in range(n):
            if r != c and A[r][c]:
                f = A[r][c]
                A[r] = [x ^ mul(f, y) for x, y in zip(A[r], A[c])]
    return [row[n:] for row in A]


TABLES = [bytes(mul(c, x) for x in range(256)) for c in range(256)]


def combine(row, chunks):
    """The sum over j of row[j] times chunk j, byte by byte."""
    acc = 0
    for c, chunk in zip(row, chunks):
        if c:
            acc ^= int.from_bytes(chunk.translate(TABLES[c]), "big")
    return acc.to_bytes(len(chunks[0]), "big")


def encode(path):
    data = open(path, "rb").read()
    size = -(-len(data) // K)
    data_chunks = [data[i * size:(i + 1) * size].ljust(size, b"\0") for i in range(K)]
    G = coding_matrix(K, M)
    print("coding rows:", [" ".join(f"{x:02x}" for x in row) for row in G[K:]])
    for i, row in enumerate(G):
        chunk = data_chunks[i] if i < K else combine(row, data_chunks)
        open(f"{path}.ec{i}", "wb").write(chunk)
    open(f"{path}.ec", "w").write(f"{len(data)} {hashlib.sha256(data).hexdigest()}\n")
    print(f"{len(data)} bytes in {K + M} chunks of {size}: {path}.ec0 to {path}.ec{K + M - 1}")


def decode(path, out):
    length, digest = open(f"{path}.ec").read().split()
    have = [i for i in range(K + M) if os.path.exists(f"{path}.ec{i}")][:K]
    if len(have) < K:
        sys.exit(f"only {len(have)} chunks left: {K} are needed")
    G = coding_matrix(K, M)
    chunks = [open(f"{path}.ec{i}", "rb").read() for i in have]
    D = invert([G[i] for i in have])
    data = b"".join(combine(row, chunks) for row in D)[: int(length)]
    open(out, "wb").write(data)
    ok = hashlib.sha256(data).hexdigest() == digest
    print(f"rebuilt from chunks {have}, {sum(map(len, chunks))} bytes read")
    print(f"{out}: {len(data)} bytes, SHA-256 {'matches' if ok else 'DIFFERS'}")
    if not ok:
        sys.exit(1)


if len(sys.argv) == 3 and sys.argv[1] == "encode":
    encode(sys.argv[2])
elif len(sys.argv) == 4 and sys.argv[1] == "decode":
    decode(sys.argv[2], sys.argv[3])
else:
    sys.exit(__doc__)
