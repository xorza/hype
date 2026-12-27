#pragma once
#include "base/arena.h"
#include <stdbool.h>
#include <stdint.h>

typedef struct {
    const char *data;
    size_t length;
} Text;

typedef struct {
    char *data;
    size_t length, capacity;
    Arena *arena;
} Buffer;

const char *combine(Arena *arena, const char *a, const char *b, const char *c);
// The path of `part` in the folder `base`.
char *copy_text(Arena *arena, Text text);
bool equals(Text text, const char *string);
bool utf8_valid(Text text);
void append_readable(Buffer *out, Text text);
uint32_t scalar(const char *input, size_t *offset);
bool white_space(uint32_t ch);
bool hidden(uint32_t code);
bool direction(uint32_t code);
void write_scalar(Buffer *out, uint32_t code);
void append(Buffer *out, Text text);
void write_string(Buffer *out, const char *string);
// Appends the texts in their order, each by its bytes.
void append_sorted(Buffer *out, Buffer *texts, size_t count);
void repeat(Buffer *out, int byte, size_t count);
bool decimal_value(const char *word, uint64_t *result);
void decimal(Buffer *out, size_t value);
const char *numeral(Arena *arena, size_t value);
// In four digits, or as many as it takes.
void hex_code(Buffer *out, uint32_t code);
// Appends a text that others wrote, each hidden character by its number, so that none drives the
// terminal, and `tab` for a tab, which is by its number too where that is null. A name of a file
// may be no UTF-8: each byte that is none is U+FFFD.
void append_visible(Buffer *out, Text text, const char *tab);
