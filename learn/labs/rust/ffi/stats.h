/* A small C library for exercise 6: Rust calls these two functions. */
#ifndef STATS_H
#define STATS_H

#include <stddef.h>
#include <stdint.h>

/* The sum of the n values at xs. */
int64_t stats_sum(const int32_t *xs, size_t n);

/* Writes the smallest and the largest of the n values at xs to *lo and *hi
 * and returns 0. With n == 0 there is no answer: it writes nothing and
 * returns -1. */
int stats_range(const int32_t *xs, size_t n, int32_t *lo, int32_t *hi);

#endif
