#pragma once
#include "base/arena.h"
#include "source/text.h"

typedef struct {
    uint32_t start, end;
} Span;
typedef struct {
    const char *path;
    Text text;
    uint32_t *lines;
    size_t count;
} Source;
// A tab as it is printed in a line of a file and in what is told of one.
#define TAB "    "
void write_path(Buffer *out, const char *path);
// `path:line:column` of a place, both counted from 1.
void write_position(Buffer *out, const Source *source, uint32_t at);
size_t cells(uint32_t code);
Source source_make(Arena *arena, const char *path, Text text);
void render(const Source *source, Span span, const char *label, Text message, Buffer *out);
