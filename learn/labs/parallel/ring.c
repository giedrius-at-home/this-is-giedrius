/* Compiled with mpicc of Open MPI 5.0.10 (GCC 15.2, Ubuntu 26.04), without a warning even at -Wall -Wextra, and run on a Ryzen 7 5700U laptop. */
/* ring.c: the token ring of the lesson on message passing, with real MPI.
 * Rank 0 adds one to a token and sends it to rank 1; every other rank
 * receives it from the rank before, adds one and sends it on; the last
 * rank sends it back to rank 0. LAPS laps (3 unless given), then rank 0
 * prints the time of a hop.
 *
 *   mpicc -O2 ring.c -o ring_mpi
 *   mpirun -n 4 ./ring_mpi 1000
 */
#include <mpi.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv)
{
    MPI_Init(&argc, &argv);
    int rank, size;
    MPI_Comm_size(MPI_COMM_WORLD, &size);
    MPI_Comm_rank(MPI_COMM_WORLD, &rank);
    int laps = argc > 1 ? atoi(argv[1]) : 3;
    if (size < 2 || laps < 1) {
        if (rank == 0)
            fprintf(stderr, "usage: mpirun -n RANKS ./ring_mpi [LAPS], with 2 ranks or more\n");
        MPI_Finalize();
        return 2;
    }
    int next = (rank + 1) % size, prev = (rank + size - 1) % size;
    long token = 0;
    double start = MPI_Wtime();
    for (int lap = 1; lap <= laps; lap++) {
        if (rank == 0) {
            token += 1;
            MPI_Send(&token, 1, MPI_LONG, next, 0, MPI_COMM_WORLD);
            MPI_Recv(&token, 1, MPI_LONG, prev, 0, MPI_COMM_WORLD, MPI_STATUS_IGNORE);
            if (lap <= 3)
                printf("lap %d: token back at rank 0 from rank %d, value %ld\n", lap, prev, token);
        } else {
            MPI_Recv(&token, 1, MPI_LONG, prev, 0, MPI_COMM_WORLD, MPI_STATUS_IGNORE);
            token += 1;
            MPI_Send(&token, 1, MPI_LONG, next, 0, MPI_COMM_WORLD);
        }
    }
    if (rank == 0) {
        double us = (MPI_Wtime() - start) * 1e6;
        long hops = (long)laps * size;
        printf("%ld hops in %.0f us: about %.1f us a hop\n", hops, us, us / hops);
    }
    MPI_Finalize();
    return 0;
}
