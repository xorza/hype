#include "source.h"
#include <assert.h>

Source source_make(Arena *arena, const char *path, Text text) {
    assert(text.length <= UINT32_MAX);
    size_t count = 1;
    for (size_t i = 0; i < text.length; i++) {
        if (text.data[i] == '\n') {
            count++;
        }
    }
    Source file = {path, text, NEW(arena, uint32_t, count), 1};
    file.lines[0] = 0;
    for (size_t i = 0; i < text.length; i++) {
        if (text.data[i] == '\n') {
            file.lines[file.count++] = (uint32_t)(i + 1);
        }
    }
    return file;
}

size_t cells(uint32_t code) {
    static const struct {
        uint32_t lo, hi, width;
    } widths[] = {
#include "width.inc"
    };
    if (code == '\t') {
        return 4;
    }
    if (hidden(code)) {
        return 8;
    }
    if (code < widths[0].lo) {
        return 1;
    }
    size_t lo = 0, hi = sizeof widths / sizeof *widths;
    while (lo < hi) {
        const size_t mid = lo + (hi - lo) / 2;
        if (code < widths[mid].lo) {
            hi = mid;
        } else if (code > widths[mid].hi) {
            lo = mid + 1;
        } else {
            return widths[mid].width;
        }
    }
    return 1;
}

static size_t group(const char *data, size_t *i, size_t end) {
    const size_t width = cells(scalar(data, i));
    while (*i < end) {
        size_t next = *i;
        if (cells(scalar(data, &next))) {
            break;
        }
        *i = next;
    }
    return width;
}

static void excerpt(const char *data, Span line, Span span, Buffer *out) {
    enum { MAX_CELLS = 140, PART = MAX_CELLS - 6 };
    size_t total = 0, before = 0, marked = 0;
    for (size_t i = line.start; i < line.end;) {
        const size_t start = i;
        const size_t w = group(data, &i, line.end);
        total += w;
        if (i <= span.start) {
            before += w;
        } else if (start < span.end) {
            marked += w;
        }
    }
    size_t left = 0, right = total;
    if (total > MAX_CELLS) {
        const size_t shown = marked > PART ? PART : (marked ? marked : 1);
        const size_t gap = (PART - shown) / 2;
        left = before > gap ? before - gap : 0;
        if (left > total - PART) {
            left = total - PART;
        }
        right = left + PART;
    }
    if (left) {
        write_string(out, "...");
    }
    size_t first = 0, last = 0, at = 0;
    for (size_t i = line.start; i < line.end;) {
        const size_t start = i;
        const size_t width = group(data, &i, line.end);
        if (at >= left && at + width <= right) {
            if (!last) {
                first = at;
            }
            last = at + width;
            size_t pos = start;
            const uint32_t c = scalar(data, &pos);
            if (c == '\t') {
                repeat(out, ' ', 4);
            } else if (hidden(c)) {
                write_string(out, "\\u{");
                hex_code(out, c);
                write_string(out, "}");
            } else {
                pos = start;
            }
            append(out, (Text){data + pos, i - pos});
        }
        at += width;
    }
    if (right < total) {
        write_string(out, "...");
    }
    write_string(out, "\n");
    repeat(out, ' ', (left ? 3U : 0U) + before - first);
    if (marked > last - before) {
        marked = last - before;
    }
    repeat(out, '^', marked ? marked : 1);
    write_string(out, "\n");
}

void render(const Source *source, Span span, const char *label, Text message, Buffer *out) {
    size_t lo = 0, hi = source->count;
    while (hi - lo > 1) {
        const size_t mid = lo + (hi - lo) / 2;
        if (source->lines[mid] <= span.start) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    const char *const data = source->text.data;
    Span line = {source->lines[lo],
                 hi == source->count ? (uint32_t)source->text.length : source->lines[hi] - 1};
    if (line.end > line.start && data[line.end - 1] == '\r' && hi != source->count) {
        --line.end;
    }
    size_t col = 1;
    for (size_t i = line.start; i < span.start; i++) {
        if (((unsigned char)data[i] & 192U) != 128) {
            ++col;
        }
    }
    write_string(out, source->path);
    write_string(out, ":");
    decimal(out, lo + 1);
    write_string(out, ":");
    decimal(out, col);
    write_string(out, ": ");
    write_string(out, label);
    write_string(out, ": ");
    append(out, message);
    write_string(out, "\n");
    excerpt(data, line, span, out);
}
