#include "driver/bench_report.h"
#include "driver/cases.h"
#include "driver/testing.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void expect(Buffer *out, const char *expected) {
    if (!equals((Text){out->data, out->length}, expected)) {
        (void)fprintf(stderr, "expected [%s], got [%.*s]\n", expected, (int)out->length, out->data);
        abort();
    }
    out->length = 0;
}

static void reports(Buffer *out) {
    // For the times 1 through 10 the median is 5.5 and the larger distance is 3.5, or 63.63...%.
    const Series now = {.times_ns = {10, 1, 2, 3, 4, 5, 6, 7, 8, 9}, .calls = 10, .count = TURNS};
    Samples samples = {.now = now};
    bench_report(out, &samples);
    expect(out, "    5.50 ns \xc2\xb1"
                "64%    0 allocations\n");
    samples.against = true;
    bench_report(out, &samples);
    expect(out, "    5.50 ns \xc2\xb1"
                "64%    0 allocations     new\n");
    samples.before = now;
    bench_report(out, &samples);
    expect(out, "    5.50 ns \xc2\xb1"
                "64%    0 allocations     was  5.50 ns \xc2\xb1"
                "64%    0 allocations     no change that shows\n");
    // The median was 104.5, a reduction of 99/104.5.
    samples.before = (Series){.times_ns = {100, 101, 102, 103, 104, 105, 106, 107, 108, 109},
                              .calls = 10,
                              .count = TURNS};
    bench_report(out, &samples);
    expect(out, "    5.50 ns \xc2\xb1"
                "64%    0 allocations     was   104 ns \xc2\xb1"
                "4%     0 allocations     -94.7%\n");
    samples =
        (Samples){.now = {.times_ns = {1000, 1001, 1000, 1000, 1000, 1000, 1000, 1000, 1001, 1002},
                          .allocations = 1,
                          .calls = 10000000,
                          .count = TURNS}};
    bench_report(out, &samples);
    expect(out, "    1.00 us \xc2\xb1"
                "0.1%   <0.00001 allocations\n");
}

static void tails(Buffer *out) {
    Arena *arena = out->arena;
    Child child = {.end = {.code = 9, .killed = true},
                   .output = {.kept = {.arena = arena}},
                   .error = {.kept = {.arena = arena}}};
    capture_add(&child.output, (Text){"x\r\ny", 4});
    capture_add(&child.error, (Text){"\xff\n", 2});
    show_failure(out, &child);
    expect(out, "    x\n    y\n    \xef\xbf\xbd\n    ended by signal 9\n");
    Capture capture = {.kept = {.arena = arena}};
    char *bytes = NEW(arena, char, 65536);
    memset(bytes, 'a', 65536);
    capture_add(&capture, (Text){bytes, 65536});
    if (capture.dropped || captured(arena, &capture).length != 65536) {
        abort();
    }
    capture_add(&capture, (Text){"bc", 2});
    capture_add(&capture, (Text){bytes, 65535});
    const Text tail = captured(arena, &capture);
    if (capture.dropped != 65537 || tail.length != 65536 || tail.data[0] != 'c' ||
        memcmp(tail.data + 1, bytes, 65535) != 0) {
        abort();
    }
}

static void test_cases(void) {
    Test test = {.name = "app/main: a", .count = UINT32_MAX};
    const Listed listed = {.test = &test, .shown = "mona.workspace/app/main: a"};
    TestOptions options = {.times = 2};
    Cases cases = cases_of(&listed, &options);
    // The same seed as std.random.case_numbers, with no workspace name in the hash.
    if (cases.seed != UINT64_C(7707971745821520551) || cases.count != 2 * (uint64_t)UINT32_MAX ||
        cases.width != 16) {
        abort();
    }
    const uint64_t seed = 0;
    options.seed = &seed;
    options.jobs = 3;
    cases = cases_of(&listed, &options);
    if (cases.seed != 0 || cases.width != 3) {
        abort();
    }
    test.has_effects = true;
    test.count = 0;
    cases = cases_of(&listed, &options);
    if (cases.count != 1 || cases.width != 1) {
        abort();
    }
}

int main(void) {
    jmp_buf failure;
    if (setjmp(failure)) {
        return 1;
    }
    Arena arena = {.exhausted = &failure};
    Buffer out = {.arena = &arena};
    reports(&out);
    tails(&out);
    test_cases();
    arena_clear(&arena);
    return 0;
}
