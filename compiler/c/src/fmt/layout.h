#pragma once
#include "source/source.h"

typedef enum {
    WORD,
    SPACE,
    SOFT,
    PADDED,
    BLANK,
    FILL,
    HARD,
    EMPTY_LINE,
    TEXT_START,
    TEXT_LINE,
    TEXT_END,
    COMMENT,
    TRAILING,
    FINAL_COMMA,
    OPEN_GROUP,
    CLOSE_GROUP,
    INDENT,
    DEDENT
} OpKind;

typedef enum { WHOLE, HEAD } GroupKind;
typedef enum { FIT_LINE, FIT_TAIL, MUST_BREAK } Fit;
typedef struct {
    // A run of imports may move. Its group offsets are relative to the opening.
    size_t length, tail, hard;
    GroupKind kind;
    Fit fit;
} Group;
typedef struct {
    OpKind kind;
    union {
        Text text;
        Group group;
        size_t levels;
    } as;
} Op;
typedef struct {
    Arena *arena;
    Op *ops;
    size_t count, capacity, hard, depth, deepest;
} Layout;
typedef size_t Mark;
#define NO_TAIL SIZE_MAX

void fmt_push_op(Layout *layout, Op op);
void fmt_truncate_ops(Layout *layout, size_t start);
Mark fmt_open_group(Layout *layout, GroupKind kind);
void fmt_close_group(Layout *layout, Mark start, Mark tail);
void fmt_print_layout(const Layout *layout, Buffer *out);
