#pragma once
#include "syntax/node.h"

typedef struct {
    enum { FORMATTED, FORMAT_ERRORS, FORMAT_TREE, FORMAT_COMMENTS } kind;
    uint32_t at;
} FormatResult;
FormatResult format_source(const Syntax *syntax, const Node *root, Buffer *out);
