#include "bench_report.h"
#include <assert.h>
#include <float.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

static int by_time(const void *a, const void *b) {
    const double x = *(const double *)a, y = *(const double *)b;
    return (x > y) - (x < y);
}

// Count the two tails of the Mann-Whitney statistic. A tie contributes half a pair.
static bool changed(const Series *before, const Series *now) {
    enum { PAIRS = TURNS * TURNS };
    size_t lower = 0;
    for (size_t i = 0; i < TURNS; ++i) {
        for (size_t j = 0; j < TURNS; ++j) {
            const double old = before->times_ns[i], next = now->times_ns[j];
            lower += (size_t)(old < next) + (size_t)(old <= next);
        }
    }
    const size_t upper = 2 * (size_t)PAIRS - lower;
    const size_t limit = ((lower < upper ? lower : upper) + 1) / 2;
    uint64_t ways[TURNS + 1][PAIRS + 1] = {0};
    for (size_t n = 0; n <= TURNS; ++n) {
        ways[n][0] = 1;
    }
    for (size_t i = 0; i < TURNS; ++i) {
        for (size_t n = 0; n <= TURNS; ++n) {
            for (size_t j = PAIRS + 1; j; --j) {
                const size_t p = j - 1;
                ways[n][p] = (p >= n ? ways[n][p - n] : 0) + (n ? ways[n - 1][p] : 0);
            }
        }
    }
    uint64_t few = 0, all = 0;
    for (size_t i = 0; i <= PAIRS; ++i) {
        all += ways[TURNS][i];
        if (i <= limit) {
            few += ways[TURNS][i];
        }
    }
    return 2 * few * 1000 <= all;
}

static void fixed(Buffer *out, double value, int digits) {
    char text[DBL_MAX_10_EXP + 16];
    const int count = snprintf(text, sizeof text, "%.*f", digits, value);
    if (count < 0 || (size_t)count >= sizeof text) {
        abort();
    }
    append(out, (Text){text, (size_t)count});
}

static void telling(Buffer *out, double value) {
    double least = 0.05;
    int digits = 1;
    while (value < least && digits < 5) {
        least /= 10;
        ++digits;
    }
    if (value < least) {
        write_string(out, "<");
        value = 2 * least;
    }
    fixed(out, value, digits);
}

static void align_to(Buffer *out, size_t count, size_t width) {
    if (count < width) {
        repeat(out, ' ', width - count);
    }
}

static double figures(Buffer *out, const Series *series) {
    assert(series->count == TURNS);
    Series ordered = *series;
    qsort(ordered.times_ns, TURNS, sizeof(double), by_time);
    const double *times = ordered.times_ns;
    const double median = (times[TURNS / 2 - 1] + times[TURNS / 2]) / 2;
    const double above = times[TURNS - 2] - median, below = median - times[1];
    const double spread = above > below ? above : below;
    const char *units[] = {" ns", " us", " ms", " s"};
    double scale = 1;
    size_t unit = 0;
    while (unit < 3 && median / scale >= 999.5) {
        scale *= 1000;
        ++unit;
    }
    const double value = median / scale;
    const int places = value >= 99.95                  ? 0
                       : value >= 9.995                ? 1
                       : value >= 0.9995 || value == 0 ? 2
                       : value >= 0.09995              ? 3
                       : value >= 0.009995             ? 4
                                                       : 5;
    Buffer duration = {.arena = out->arena};
    fixed(&duration, value, places);
    write_string(&duration, units[unit]);
    align_to(out, duration.length, 8);
    append(out, (Text){duration.data, duration.length});
    write_string(out, " \xc2\xb1");
    const size_t start = out->length;
    const double percent = spread == 0 ? 0 : 100 * spread / median;
    const double tenths = ceil(10 * percent);
    if (tenths > 0 && tenths < 10) {
        write_string(out, "0.");
        fixed(out, tenths, 0);
    } else {
        fixed(out, ceil(percent), 0);
    }
    write_string(out, "%");
    align_to(out, out->length - start + 1, 5);
    write_string(out, "   ");
    const size_t at = out->length;
    if (series->allocations % series->calls) {
        telling(out, (double)series->allocations / (double)series->calls);
        write_string(out, " allocations");
    } else {
        const uint64_t each = series->allocations / series->calls;
        decimal(out, each);
        write_string(out, each == 1 ? " allocation" : " allocations");
    }
    align_to(out, out->length - at, 15);
    return median;
}

void bench_report(Buffer *out, const Samples *samples) {
    write_string(out, "   ");
    const double now = figures(out, &samples->now);
    if (samples->before.count) {
        write_string(out, "   was ");
        const double before = figures(out, &samples->before);
        write_string(out, "   ");
        if (now != before && changed(&samples->before, &samples->now)) {
            write_string(out, now < before ? "-" : "+");
            telling(out, 100 * fabs(now - before) / before);
            write_string(out, "%");
        } else {
            write_string(out, "no change that shows");
        }
    } else if (samples->against) {
        write_string(out, "   new");
    }
    while (out->length && out->data[out->length - 1] == ' ') {
        --out->length;
    }
    write_string(out, "\n");
}
