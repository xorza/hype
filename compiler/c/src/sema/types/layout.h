#pragma once
#include "sema/program/ty.h"

Layout layout_of(Type type);
bool unsized(Type type);
size_t align_up(size_t size, size_t alignment);
bool incomplete_layout(Type type);
LayoutState layout_fields(Record *record);
// Whether a type that is too large is so by a struct or an enum that is told of where it is
// declared, as one is with no arguments.
bool told_too_large(Type type);
bool tag_bits(const Record *record, size_t variant, uint64_t *out);
size_t variant_index(const Record *record, const unsigned char *bytes);
