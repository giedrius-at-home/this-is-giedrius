/* counter.c: OpenMP threads each add one to a shared int a million times,
 * in one of three ways: plain (a data race), atomic, or a reduction.
 *
 *   gcc -O0 -fopenmp counter.c -o counter
 *   OMP_NUM_THREADS=2 ./counter plain
 */
#include <omp.h>
#include <stdio.h>
#include <string.h>

#define N 1000000

int main(int argc, char **argv)
{
    const char *way = argc > 1 ? argv[1] : "plain";
    int count = 0;

    if (strcmp(way, "plain") == 0) {
        #pragma omp parallel
        for (int i = 0; i < N; i++)
            count++;                    /* load, add, store: unprotected */
    } else if (strcmp(way, "atomic") == 0) {
        #pragma omp parallel
        for (int i = 0; i < N; i++) {
            #pragma omp atomic
            count++;                    /* one indivisible update */
        }
    } else if (strcmp(way, "reduction") == 0) {
        #pragma omp parallel reduction(+:count)
        for (int i = 0; i < N; i++)
            count++;                    /* a private copy, added at the end */
    } else {
        fprintf(stderr, "usage: counter plain|atomic|reduction\n");
        return 2;
    }
    printf("%-9s count = %d of %d\n", way, count, N * omp_get_max_threads());
    return 0;
}
