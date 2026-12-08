/* The library of exercise 6. build.rs compiles this file and puts the
 * object into libstats.a, which Cargo links into the Rust programs. */
#include "stats.h"

int64_t stats_sum(const int32_t *xs, size_t n) {
    int64_t sum = 0;
    for (size_t i = 0; i < n; i++) {
        sum += xs[i];
    }
    return sum;
}

int stats_range(const int32_t *xs, size_t n, int32_t *lo, int32_t *hi) {
    if (n == 0) {
        return -1;
    }
    *lo = xs[0];
    *hi = xs[0];
    for (size_t i = 1; i < n; i++) {
        if (xs[i] < *lo) {
            *lo = xs[i];
        }
        if (xs[i] > *hi) {
            *hi = xs[i];
        }
    }
    return 0;
}
