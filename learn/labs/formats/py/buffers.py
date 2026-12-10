"""The 16 rows of the lab's own file as Arrow arrays: their buffers, and
a slice that copies nothing.

    python3 py/buffers.py

It reads trips.parquet from the folder you run it in.
"""

import pyarrow.parquet as pq

table = pq.read_table("trips.parquet")
# A column of a table is a list of chunks, one for each row group here.
# Make each one array.
fare = table.column("fare_cents").combine_chunks()
note = table.column("note").combine_chunks()


def show(name, array):
    """Prints an array's type, its counts and every one of its buffers."""
    print(f"{name}: {array.type}, {len(array)} values, {array.null_count} nulls, nbytes {array.nbytes}")
    for buffer in array.buffers():
        if buffer is None:
            print("  no buffer")
        else:
            raw = buffer.to_pybytes()
            print(f"  a buffer of {buffer.size} bytes")
            for at in range(0, len(raw), 16):
                print("   ", raw[at : at + 16].hex(" "))


show("fare_cents", fare)
show("note", note)

# A slice is the same buffers with an offset and a length.
part = fare.slice(4, 8)
print(f"slice: offset {part.offset}, {len(part)} values, nbytes {part.nbytes}")
print(f"  buffers it keeps alive: {part.get_total_buffer_size()} bytes")
same = part.buffers()[1].address == fare.buffers()[1].address
print("  the slice points at the buffer of the whole column:", same)
