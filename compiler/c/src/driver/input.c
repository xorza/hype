#include "input.h"
#include "base/arena.h"
#include "host.h"
#include "source/text.h"
#include <errno.h>
#include <stdio.h>

InputError read_stream(FILE *file, Buffer *out) {
    char block[8192] = {0};
    out->length = 0;
    for (;;) {
        const size_t n = fread(block, 1, sizeof block, file);
        if (n > UINT32_MAX - out->length) {
            return INPUT_SIZE;
        }
        append(out, (Text){.data = block, .length = n});
        if (n < sizeof block) {
            return ferror(file) ? INPUT_IO : INPUT_OK;
        }
    }
}

InputError read_bytes(const char *path, Buffer *out) {
    FILE *file = open_input(out->arena, path);
    if (!file) {
        return INPUT_IO;
    }
    const InputError result = read_stream(file, out);
    const int saved = errno;
    if (fclose(file) != 0 && result == INPUT_OK) {
        return INPUT_IO;
    }
    errno = saved;
    return result;
}

bool input_is_longer(Arena *arena, const char *path, long size) {
    FILE *file = open_input(arena, path);
    if (!file) {
        return false;
    }
    const bool is_longer = fseek(file, size, SEEK_SET) == 0 && fgetc(file) != EOF;
    (void)fclose(file);
    return is_longer;
}

const char *input_reason(InputError error) {
    switch (error) {
    case INPUT_SIZE:
        return "the file is 4 GiB or larger";
    case INPUT_UTF8:
        return "not UTF-8";
    case INPUT_OK:
    case INPUT_IO:
        break;
    }
    return NULL;
}
