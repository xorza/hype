#include "process.h"
#include <sched.h>

// As in std/platform/linux, a bit for each of the 8192 CPUs a kernel may be built for.
size_t host_parallelism(void) {
    cpu_set_t bits[1024 / sizeof(cpu_set_t)] = {0};
    if (sched_getaffinity(0, sizeof bits, bits) != 0) {
        return 1;
    }
    const int count = CPU_COUNT_S(sizeof bits, bits);
    return count > 0 ? (size_t)count : 1;
}
