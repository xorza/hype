#include "process.h"
#include <string.h>

void write_end(Buffer *out, Ended end) {
    write_string(out, end.killed ? "signal " : "status ");
    decimal(out, end.code);
}

enum { KEPT_MAX = 65536 };

void capture_add(Capture *capture, Text bytes) {
    Buffer *kept = &capture->kept;
    const size_t space = KEPT_MAX - kept->length;
    const size_t add = bytes.length < space ? bytes.length : space;
    if (add) {
        append(kept, (Text){bytes.data, add});
    }
    for (size_t i = add; i < bytes.length;) {
        const size_t start = capture->dropped % KEPT_MAX;
        const size_t room = KEPT_MAX - start;
        const size_t count = bytes.length - i < room ? bytes.length - i : room;
        memcpy(kept->data + start, bytes.data + i, count);
        capture->dropped += count;
        i += count;
    }
}

Text captured(Arena *arena, const Capture *capture) {
    const Buffer *kept = &capture->kept;
    const size_t start = capture->dropped % KEPT_MAX;
    if (!start) {
        return (Text){kept->data ? kept->data : "", kept->length};
    }
    char *text = NEW(arena, char, KEPT_MAX);
    memcpy(text, kept->data + start, KEPT_MAX - start);
    memcpy(text + KEPT_MAX - start, kept->data, start);
    return (Text){text, KEPT_MAX};
}
