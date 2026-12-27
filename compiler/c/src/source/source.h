#pragma once
#include "text.h"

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
size_t character_cells(uint32_t code);
size_t cells(uint32_t code);
Source source_make(Arena *arena, const char *path, Text text);
void render(const Source *source, Span span, const char *label, Text message, Buffer *out);
