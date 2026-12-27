#include "input.h"
#include "host.h"
#include <errno.h>
#include <stdio.h>

static InputError read_stream(FILE *file, Buffer *out) {
    InputError result = INPUT_OK;
    char block[8192];
    out->length = 0;
    for (;;) {
        const size_t n = fread(block, 1, sizeof block, file);
        if (n > UINT32_MAX - out->length) {
            result = INPUT_SIZE;
            break;
        }
        append(out, (Text){block, n});
        if (n < sizeof block) {
            if (ferror(file)) {
                result = INPUT_IO;
            }
            break;
        }
    }
    if (result == INPUT_OK && !utf8_valid((Text){out->data, out->length})) {
        return INPUT_UTF8;
    }
    return result;
}

InputError read_standard_input(Buffer *out) {
    return read_stream(stdin, out);
}

InputError read_text(const char *path, Buffer *out) {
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
