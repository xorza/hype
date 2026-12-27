#include "process.h"
#include <unistd.h>

size_t host_parallelism(void) {
    const long count = sysconf(_SC_NPROCESSORS_ONLN);
    return count > 0 ? (size_t)count : 1;
}
