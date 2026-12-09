"""Run a file of SQL in DuckDB from Python, as the duckdb program would.

    python3 duck.py duck/plan.sql trips.duckdb

Each statement ends with a semicolon at the end of a line, and runs
once. A line that starts with a dot is a command of the duckdb program;
this script knows one of them, `.timer on`, and from there prints the
wall-clock time of each statement, measured here in Python. A plan from
EXPLAIN or EXPLAIN ANALYZE is printed as the tree DuckDB draws; any other
result as plain columns, where the duckdb program draws a box round them.
"""

import sys
import time

import duckdb


def statements(path):
    """The file's statements and dot-commands, in order."""
    lines = []
    for line in open(path, encoding="utf-8"):
        stripped = line.strip()
        if not stripped or stripped.startswith("--"):
            continue
        if stripped.startswith(".") and not lines:
            yield stripped
            continue
        lines.append(line.rstrip())
        if stripped.endswith(";"):
            yield "\n".join(lines)
            lines = []


def table(names, rows):
    """Columns padded to their widest value."""
    cells = [names] + [["NULL" if v is None else str(v) for v in row] for row in rows]
    widths = [max(len(row[i]) for row in cells) for i in range(len(names))]
    for row in cells:
        print("  ".join(v.ljust(w) for v, w in zip(row, widths)).rstrip())


def main():
    path = sys.argv[1]
    database = sys.argv[2] if len(sys.argv) > 2 else ":memory:"
    # Nothing in this lab needs an extension: never fetch one.
    con = duckdb.connect(database, config={"autoinstall_known_extensions": False})
    timer = False
    for statement in statements(path):
        if statement.startswith("."):
            if statement.split()[0] == ".timer":
                timer = statement.split()[1:2] == ["on"]
            continue
        print(statement)
        start = time.perf_counter()
        try:
            con.execute(statement)
            names = [d[0] for d in con.description or []]
            rows = con.fetchall() if names else []
            if names[:1] == ["explain_key"]:
                print(rows[0][1])
            elif names and names != ["Success"]:
                table(names, rows)
        except duckdb.Error as error:
            # As the duckdb program does: say what went wrong, and go on.
            print(str(error).splitlines()[0])
        if timer:
            print(f"time: {time.perf_counter() - start:.3f} s")
        print()


if __name__ == "__main__":
    main()
