#include "told.h"
#include <stdio.h>

void tell(const char *path, InputError error) {
    const char *const reason = input_reason(error);
    if (reason) {
        (void)fprintf(stderr, "%s: %s\n", path, reason);
    } else {
        perror(path);
    }
}
