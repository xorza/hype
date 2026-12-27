#include "driver/process.h"
#include <sched.h>

int main(void) {
    cpu_set_t have;
    if (sched_getaffinity(0, sizeof have, &have)) {
        return 1;
    }
    cpu_set_t chosen;
    CPU_ZERO(&chosen);
    size_t count = 0;
    for (size_t i = 0; i < CPU_SETSIZE && count < 2; ++i) {
        if (CPU_ISSET(i, &have)) {
            CPU_SET(i, &chosen);
            count++;
            if (sched_setaffinity(0, sizeof chosen, &chosen) || host_parallelism() != count) {
                return 1;
            }
        }
    }
    return count == 0;
}
