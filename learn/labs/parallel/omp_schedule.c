/* omp_schedule.c: which thread runs which iteration under three schedules.
 * Iteration i sleeps i + 1 ms, a triangular load: the late ones cost more.
 *
 *   gcc -O2 -fopenmp omp_schedule.c -o omp_schedule
 *   OMP_NUM_THREADS=2 ./omp_schedule 1
 */
#include <omp.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#define ITERS 12
#define MAX_THREADS 16

static int who[ITERS];               /* the thread that ran iteration i */
static double done[MAX_THREADS];     /* when each thread finished, in ms */

static void work(int i, double start)
{
    struct timespec t = { 0, (i + 1) * 1000000L };
    nanosleep(&t, NULL);
    int me = omp_get_thread_num();
    who[i] = me;
    done[me] = (omp_get_wtime() - start) * 1e3;
}

static void show(const char *name, int threads)
{
    printf("%-12s", name);
    for (int i = 0; i < ITERS; i++)
        printf(" %d", who[i]);
    printf("   done at");
    for (int t = 0; t < threads; t++)
        printf(" %5.1f", done[t]);
    printf(" ms\n");
}

int main(int argc, char **argv)
{
    int chunk = argc > 1 ? atoi(argv[1]) : 1;
    int threads = omp_get_max_threads();
    if (chunk < 1 || threads > MAX_THREADS) {
        fprintf(stderr, "usage: omp_schedule CHUNK (at least 1), at most %d threads\n",
                MAX_THREADS);
        return 2;
    }
    printf("%d threads, %d iterations, iteration i takes i + 1 ms\n", threads, ITERS);
    char name[32];
    double start;

    start = omp_get_wtime();
    #pragma omp parallel for schedule(static)
    for (int i = 0; i < ITERS; i++)
        work(i, start);
    show("static", threads);

    start = omp_get_wtime();
    #pragma omp parallel for schedule(static, chunk)
    for (int i = 0; i < ITERS; i++)
        work(i, start);
    snprintf(name, sizeof name, "static, %d", chunk);
    show(name, threads);

    start = omp_get_wtime();
    #pragma omp parallel for schedule(dynamic, chunk)
    for (int i = 0; i < ITERS; i++)
        work(i, start);
    snprintf(name, sizeof name, "dynamic, %d", chunk);
    show(name, threads);
    return 0;
}
