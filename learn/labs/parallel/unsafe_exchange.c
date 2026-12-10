/* Compiled with mpicc of Open MPI 5.0.10 (GCC 15.2, Ubuntu 26.04), without a warning even at -Wall -Wextra, and run on a Ryzen 7 5700U laptop. */
/* unsafe_exchange.c: two ranks each MPI_Send BYTES bytes to the other and
 * only then MPI_Recv: the exchange the standard calls unsafe (section 4.5
 * of MPI 4.1). It completes only while the library buffers the message,
 * that is below the eager limit of the transport in use. With "sendrecv"
 * after BYTES, one MPI_Sendrecv does the exchange instead: safe at every
 * size.
 *
 * Its own time limit: each rank sets alarm(10) before the exchange. If the
 * exchange has not finished 10 s later, the signal handler writes one line
 * and ends the process, and mpirun then ends the other rank.
 *
 *   mpicc -O2 unsafe_exchange.c -o unsafe_exchange
 *   mpirun -n 2 ./unsafe_exchange 1024
 */
#include <mpi.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define LIMIT 10

static void too_long(int sig)
{
    static const char msg[] = "unsafe_exchange: still in the exchange after 10 s: hung\n";
    (void)sig;
    if (write(STDERR_FILENO, msg, sizeof msg - 1) < 0) { /* nothing more to do */ }
    _exit(3);
}

int main(int argc, char **argv)
{
    MPI_Init(&argc, &argv);
    int rank, size;
    MPI_Comm_rank(MPI_COMM_WORLD, &rank);
    MPI_Comm_size(MPI_COMM_WORLD, &size);
    long n = argc > 1 ? atol(argv[1]) : 0;
    int safe = argc > 2 && strcmp(argv[2], "sendrecv") == 0;
    if (size != 2 || n < 1 || n > (1L << 30)) {
        if (rank == 0)
            fprintf(stderr, "usage: mpirun -n 2 ./unsafe_exchange BYTES [sendrecv]\n");
        MPI_Finalize();
        return 2;
    }
    int other = 1 - rank;
    char *out = malloc(n), *in = malloc(n);
    if (out == NULL || in == NULL)
        MPI_Abort(MPI_COMM_WORLD, 1);
    memset(out, 'A' + rank, n);

    signal(SIGALRM, too_long);
    alarm(LIMIT);
    double start = MPI_Wtime();
    if (safe) {
        MPI_Sendrecv(out, (int)n, MPI_BYTE, other, 0, in, (int)n, MPI_BYTE, other, 0,
                     MPI_COMM_WORLD, MPI_STATUS_IGNORE);
    } else {
        MPI_Send(out, (int)n, MPI_BYTE, other, 0, MPI_COMM_WORLD);
        MPI_Recv(in, (int)n, MPI_BYTE, other, 0, MPI_COMM_WORLD, MPI_STATUS_IGNORE);
    }
    double ms = (MPI_Wtime() - start) * 1e3;
    alarm(0);

    if (in[0] != 'A' + other || in[n - 1] != 'A' + other)
        fprintf(stderr, "rank %d: the bytes received are not the other rank's\n", rank);
    if (rank == 0)
        printf("%ld bytes each way, %s: done in %.3f ms\n", n,
               safe ? "MPI_Sendrecv" : "both MPI_Send first", ms);
    free(out);
    free(in);
    MPI_Finalize();
    return 0;
}
