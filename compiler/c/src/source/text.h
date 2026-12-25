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
char *copy_text(Arena *arena, Text text);
bool equals(Text text, const char *string);
bool utf8_valid(Text text);
uint32_t scalar(const char *input, size_t *offset);
bool white_space(uint32_t ch);
bool hidden(uint32_t code);
bool direction(uint32_t code);
void write_scalar(Buffer *out, uint32_t code);
void append(Buffer *out, Text text);
void write_string(Buffer *out, const char *string);
void repeat(Buffer *out, int byte, size_t count);
void decimal(Buffer *out, size_t value);
void hex_code(Buffer *out, uint32_t code);
