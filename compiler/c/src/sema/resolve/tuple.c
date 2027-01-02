#include "tuple.h"
#include "base/arena.h"
#include "branches.h"
#include "checker.h"
#include "reflection.h"
#include "refusals.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type_read.h"
#include <stdlib.h>
#include <string.h>

void rest_outside_pattern(Checker *c, const Node *n) {
    check_error(c, n, "`..` stands for the fields a pattern leaves out, and this is none");
}

const char *field_name(Checker *c, const Node *n) {
    if (n->kind == N_FIELD_VALUE) {
        const Node *id = required(n, R_NAME);
        if (id->kind == N_NAME) {
            return token_text(c->syntax, id->first);
        }
        if (id->kind == N_MADE_NAME) {
            return made_name(c, id);
        }
        const Reflected info = read_reflected(c, id);
        if (info.kind == REFLECT_TEXT) {
            return info.part.text;
        }
        if (info.kind != INVALID_REFLECTION) {
            no_field_name(c, id);
        }
        return NULL;
    }
    if (n->kind == N_REST) {
        rest_outside_pattern(c, n);
        return NULL;
    }
    if (n->kind != N_LABELED) {
        check_error(c, n,
                    "each field is written with its name, as `x: 0`, and `x:` is short for `x: x`");
        return NULL;
    }
    return token_text(c->syntax, token_of(n, R_NAME));
}

void duplicate_field(Checker *c, Span at, const char *name) {
    diagnose(c->syntax,
             (Problem){.span = at,
                       .text = COMBINE(c->arena, "the field `", name, "` is written twice")});
}

static int member_order(const void *a, const void *b) {
    const Member *left = a, *right = b;
    const int order = strcmp(left->name, right->name);
    if (order) {
        return order;
    }
    return (left->index > right->index) - (left->index < right->index);
}

// Puts `items` in the order of their names. Whether each is written once.
bool sort_fields(Checker *c, Member *items, size_t length) {
    qsort(items, length, sizeof(Member), member_order);
    bool is_right = true;
    for (size_t i = 1; i < length; i++) {
        if (!strcmp(items[i - 1].name, items[i].name)) {
            duplicate_field(c, items[i].at->span, items[i].name);
            is_right = false;
        }
    }
    return is_right;
}

// The type of a tuple of `items`: none where that of one is not known.
Type tuple_of(Arena *arena, Member *items, size_t length) {
    for (size_t i = 0; i < length; i++) {
        if (items[i].type.kind == UNKNOWN) {
            return unknown_type();
        }
    }
    return tuple_type(arena, items, length);
}

Type tuple_type_name(Checker *c, const Node *n) {
    const Node *fields = child(n, R_FIELDS);
    Member *items = NEW(c->arena, Member, node_count(fields));
    size_t length = 0;
    bool is_right = true;
    for (const Node *field = fields; field; field = field->next) {
        const char *name = field_name(c, field);
        if (name) {
            items[length] = (Member){.name = name,
                                     .at = field->first,
                                     .index = length,
                                     .type = read_type(c, required(field, R_VALUE))};
            ++length;
        } else {
            is_right = false;
            if (field->kind == N_COMPTIME) {
                (void)expand_list(c, field, R_FIELDS);
            }
        }
    }
    is_right = sort_fields(c, items, length) && is_right;
    return is_right ? tuple_of(c->arena, items, length) : unknown_type();
}
