#include "input.h"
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
    if (result == INPUT_OK && !utf8_valid((Text){.data = out->data, .length = out->length})) {
        return INPUT_UTF8;
    }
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
