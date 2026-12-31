#include "source.h"
#include "base/arena.h"
#include "text.h"
#include <assert.h>
#include <string.h>

void write_path(Buffer *out, const char *path) {
    append_visible(out, (Text){.data = path, .length = strlen(path)}, NULL);
}
Source source_make(Arena *arena, const char *path, Text text) {
    assert(text.length <= UINT32_MAX);
    size_t count = 1;
    for (size_t i = 0; i < text.length; i++) {
        if (text.data[i] == '\n') {
            count++;
        }
    }
    Source file = {.path = path, .text = text, .lines = NEW(arena, uint32_t, count), .count = 1};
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

// What is drawn in one place: a character and those after it that have no cell.
typedef struct {
    size_t start, end, cells;
} Group;

// The group that starts at `at`, which is before the end of the line.
static Group group_after(const char *data, Span line, size_t at) {
    Group group = {.start = at};
    group.cells = cells(scalar(data, &at));
    group.end = at;
    while (at < line.end && !cells(scalar(data, &at))) {
        group.end = at;
    }
    return group;
}

// The group that ends at `at`, which is after the start of the line.
static Group group_before(const char *data, Span line, size_t at) {
    Group group = {.start = at, .end = at};
    do {
        do {
            --group.start;
        } while (((unsigned char)data[group.start] & 192U) == 128);
        size_t next = group.start;
        group.cells = cells(scalar(data, &next));
    } while (!group.cells && group.start > line.start);
    return group;
}

// Shows a line with a caret below each cell of what is marked, or of a long one the part that has
// it. What is read of the line is no more than prints, as one may have an error in each word.
static void excerpt(const char *data, Span line, Span marked, Buffer *out) {
    static const char cut[] = "...";
    enum { COLUMNS = 140, CUT = sizeof cut - 1, PART = COLUMNS - 2 * CUT };
    size_t start = marked.start < line.end ? marked.start : line.end;
    if (start < line.end) {
        // From within a group, its start.
        scalar(data, &start);
        start = group_before(data, line, start).start;
    }
    size_t before = 0, after = 0, carets = 0;
    for (size_t at = start; at > line.start && before <= COLUMNS;) {
        const Group group = group_before(data, line, at);
        before += group.cells;
        at = group.start;
    }
    for (size_t at = start; at < line.end && after <= COLUMNS;) {
        const Group group = group_after(data, line, at);
        carets += group.start < marked.end ? group.cells : 0;
        after += group.cells;
        at = group.end;
    }
    // How many cells print on each side of the start of what is marked.
    size_t left = before, right = after;
    if (before + after > COLUMNS) {
        const size_t most = carets < PART ? carets : PART;
        const size_t gap = (PART - (most ? most : 1)) / 2;
        const size_t least = after < PART ? PART - after : 0;
        left = before < gap ? before : gap;
        left = left > least ? left : least;
        right = PART - left;
    }
    // A character that the part cuts in two is left out.
    size_t first = start, last = start, lead = 0, shown = 0;
    while (first > line.start) {
        const Group group = group_before(data, line, first);
        if (lead + group.cells > left) {
            break;
        }
        lead += group.cells;
        first = group.start;
    }
    while (last < line.end) {
        const Group group = group_after(data, line, last);
        if (shown + group.cells > right) {
            break;
        }
        shown += group.cells;
        last = group.end;
    }
    if (before > left) {
        write_string(out, cut);
        lead += CUT;
    }
    append_visible(out, (Text){.data = data + first, .length = last - first}, TAB);
    if (after > right) {
        write_string(out, cut);
    }
    write_string(out, "\n");
    repeat(out, ' ', lead);
    carets = carets < shown ? carets : shown;
    repeat(out, '^', carets ? carets : 1);
    write_string(out, "\n");
}

// The line of `at`, counted from 0.
static size_t line_of(const Source *source, uint32_t at) {
    size_t lo = 0, hi = source->count;
    while (hi - lo > 1) {
        const size_t mid = lo + (hi - lo) / 2;
        if (source->lines[mid] <= at) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    return lo;
}
void write_position(Buffer *out, const Source *source, uint32_t at) {
    const size_t line = line_of(source, at);
    size_t col = 1;
    for (size_t i = source->lines[line]; i < at; i++) {
        if (((unsigned char)source->text.data[i] & 192U) != 128) {
            ++col;
        }
    }
    write_path(out, source->path);
    write_string(out, ":");
    decimal(out, line + 1);
    write_string(out, ":");
    decimal(out, col);
}

void render(const Source *source, Span span, const char *label, Text message, Buffer *out) {
    const size_t nth = line_of(source, span.start);
    const char *const data = source->text.data;
    Span line = {.start = source->lines[nth],
                 .end = nth + 1 == source->count ? (uint32_t)source->text.length
                                                 : source->lines[nth + 1] - 1};
    if (line.end > line.start && data[line.end - 1] == '\r') {
        --line.end;
    }
    write_position(out, source, span.start);
    write_string(out, ": ");
    write_string(out, label);
    write_string(out, ": ");
    append_visible(out, message, TAB);
    write_string(out, "\n");
    excerpt(data, line, span, out);
}
