#pragma once

#include "syntax/node.h"

typedef struct {
    Text module;
    Text *names;
    size_t count;
} Names;

const Node *fmt_derived(const Syntax *s, const Node *attribute);
Names fmt_names_of(const Syntax *s, const Node *node);
Text fmt_path_of(Arena *arena, Text module, Text name);
int fmt_compare_text(const void *a, const void *b);
