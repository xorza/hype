#pragma once
#include "text.h"

typedef struct {
    size_t start, end;
} Span;
typedef struct {
    const char *path;
    Text text;
    size_t *lines;
    size_t count;
} Source;
size_t cells(uint32_t code);
Source source_make(Arena *arena, const char *path, Text text);
void render(const Source *source, Span span, const char *label, Text message, Buffer *out);
