#include "made_functions.h"
#include "base/arena.h"
#include "checker.h"
#include "reflection.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/made_for.h"
#include "sema/program/program.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include "type_read.h"
#include <assert.h>
#include <string.h>

// What the loops of one block are read by.
typedef struct {
    Checker *c;
    Type self;
    size_t turn_count;
    Node *first, **tail;
} Reading;

bool is_made(const Node *n) {
    return n->kind == N_FN && token_of(n, R_NAME)->kind == T_MADE;
}

static const char *first_text(const Checker *c, const Node *n) {
    return token_text(c->syntax, n->first);
}

// The type at `n`, whose fields or variants are asked. One with no name for the `Self` of a trait,
// which is any, and for what the name of a loop stands for, whose fields nothing has read.
static Type type_before(const Reading *r, const MadeFor *turns, const Node *n) {
    const char *first = first_text(r->c, n);
    if (part_named(turns, first)) {
        return (Type){0};
    }
    return n->kind == N_NAME && !strcmp(first, "Self") ? r->self : type_expression(r->c, n);
}

// The list of what the loop over `iterable` goes through, the fields of a struct that writes them
// or the variants of an enum, or NULL.
static const Field *listed(const Reading *r, const Node *iterable, Type type) {
    const Record *record =
        type.kind == STRUCT_TYPE || type.kind == ENUM_TYPE ? named_record(type) : NULL;
    if (!record || !record->item) {
        return NULL;
    }
    const Node *n = record->item->node;
    const char *asked = token_text(r->c->syntax, token_of(iterable, R_NAME));
    const Role role = n->kind == N_STRUCT && !strcmp(asked, "fields")   ? R_MEMBERS
                      : n->kind == N_ENUM && !strcmp(asked, "variants") ? R_VARIANTS
                                                                        : R_NAME;
    if (role == R_NAME) {
        return NULL;
    }
    for (const Node *part = child(n, role); part; part = part->next) {
        if (part->kind == N_COMPTIME) {
            return NULL;
        }
    }
    size_t at = 0;
    while (n->fields[at].role != role) {
        ++at;
    }
    return &n->fields[at];
}

static const char *part_name(const Module *m, const Node *part) {
    const Token *at =
        part->kind == N_FIELD_DECL ? required(part, R_NAME)->first : token_of(part, R_NAME);
    return token_text(m->syntax, at);
}

// The `name` that `n` reads of what the name of a loop stands for, or NULL.
static const char *name_read(Checker *c, const MadeFor *turns, const Node *n) {
    if (!asks(c, n, "name") || required(n, R_BASE)->kind != N_NAME) {
        return NULL;
    }
    return part_named(turns, first_text(c, required(n, R_BASE)));
}

typedef enum { FAILS, HOLDS, WRONG } Answer;
// Whether `n`, a condition of names alone, holds: nothing else is known yet.
static Answer holds(Checker *c, const MadeFor *turns, const Node *n) {
    while (n->kind == N_PAREN) {
        n = required(n, R_INNER);
    }
    if (n->kind == N_BINARY) {
        const Tag op = tag_of(n, R_OP);
        const Node *lhs = required(n, R_LHS), *rhs = required(n, R_RHS);
        if (op == V_AND || op == V_OR) {
            const Answer first = holds(c, turns, lhs);
            const Answer second = first == WRONG ? WRONG : holds(c, turns, rhs);
            if (second == WRONG) {
                return WRONG;
            }
            const bool both = first == HOLDS && second == HOLDS;
            const bool either = first == HOLDS || second == HOLDS;
            return (op == V_AND ? both : either) ? HOLDS : FAILS;
        }
        const char *a = name_read(c, turns, lhs), *b = name_read(c, turns, rhs);
        if ((op == V_EQ || op == V_NE) && a && b) {
            return (!strcmp(a, b)) == (op == V_EQ) ? HOLDS : FAILS;
        }
    }
    check_error(c, n,
                "a `comptime if` of functions compares the `name`s that its loops give, as "
                "`a.name != b.name`, with `&&` and `||` between: nothing else is known before the "
                "functions are");
    return WRONG;
}

// Adds the function `n` with the name that it has in `turns`.
static void make(Reading *r, const MadeFor *turns, const Node *n) {
    Checker *c = r->c;
    const Token *written = token_of(n, R_NAME);
    const Node *pieces = child(n, R_MADE_NAME);
    const char *text = pieces ? made_name(c, pieces, turns) : token_text(c->syntax, written);
    if (!text || extern_function(n) || (!pieces && !check_name(c->syntax, written, text))) {
        return;
    }
    MadeToken *name = NEW(c->arena, MadeToken, 1);
    *name = (MadeToken){.token = {.kind = T_MADE, .span = pieces ? span_of(pieces) : written->span},
                        .text = text,
                        .written = written,
                        .turns = turns};
    const size_t size = sizeof(Node) + n->count * sizeof(Field);
    Node *copy = arena_take(c->arena, 1, size);
    memcpy(copy, n, size);
    copy->next = NULL;
    for (size_t i = 0; i < copy->count; ++i) {
        if (copy->fields[i].role == R_NAME) {
            copy->fields[i].value.token = &name->token;
        }
    }
    *r->tail = copy;
    r->tail = &copy->next;
}

static void read(Reading *r, const MadeFor *turns, const Node *n);

static void unroll(Reading *r, const MadeFor *turns, const Node *loop) {
    Checker *c = r->c;
    const Node *iterable = required(loop, R_ITERABLE), *pattern = required(loop, R_PATTERN);
    const Type type =
        iterable->kind == N_FIELD ? type_before(r, turns, required(iterable, R_BASE)) : (Type){0};
    if (type.name && type.kind == UNKNOWN) {
        return;
    }
    const Field *list = type.name ? listed(r, iterable, type) : NULL;
    if (!list) {
        check_error(c, iterable,
                    "a `comptime for` of functions goes through the `fields` of a struct that "
                    "writes them out or the `variants` of an enum, as which functions there are is "
                    "known before any type is");
        return;
    }
    if (pattern->kind != N_NAME) {
        check_error(c, pattern, "expected a name");
        return;
    }
    const char *name = first_text(c, pattern);
    if (!check_name(c->syntax, pattern->first, name)) {
        return;
    }
    const size_t count = node_count(list->value.node);
    r->turn_count += count;
    if (r->turn_count > TURNS_MAX) {
        too_many_turns(c, iterable);
        return;
    }
    const Module *m = named_record(type)->item->module;
    size_t nth = 0;
    for (const Node *part = list->value.node; part; part = part->next) {
        MadeFor *turn = NEW(c->arena, MadeFor, 1);
        *turn = (MadeFor){
            .outer = turns, .loop = loop, .name = name, .nth = nth, .part = part_name(m, part)};
        read(r, turn, required(loop, R_BODY));
        ++nth;
    }
}

static void read(Reading *r, const MadeFor *turns, const Node *n) {
    switch (n->kind) {
    case N_COMPTIME:
        read(r, turns, required(n, R_INNER));
        break;
    case N_ITEMS:
        for (const Node *item = child(n, R_ITEMS); item; item = item->next) {
            if (item->kind == N_COMPTIME) {
                read(r, turns, item);
            } else if (item->kind == N_FN) {
                make(r, turns, item);
            }
        }
        break;
    case N_IF: {
        const Answer answer = holds(r->c, turns, required(n, R_CONDITION));
        const Node *chosen = answer == HOLDS   ? required(n, R_THEN)
                             : answer == FAILS ? child(n, R_OTHERWISE)
                                               : NULL;
        if (chosen) {
            read(r, turns, chosen);
        }
        break;
    }
    default:
        assert(n->kind == N_FOR);
        unroll(r, turns, n);
        break;
    }
}

bool takes_loops(const Node *block) {
    return block->kind == N_TRAIT || (block->kind == N_IMPL && !child(block, R_IMPLEMENTED));
}

static Written **add_written(Arena *arena, const Node *n, Written **tail) {
    if (n->kind != N_COMPTIME && n->kind != N_IF && n->kind != N_FOR && n->kind != N_ITEMS) {
        *tail = NEW(arena, Written, 1);
        **tail = (Written){.node = n};
        return &(*tail)->next;
    }
    for (size_t i = 0; i < n->count; ++i) {
        const Role role = n->fields[i].role;
        if (role != R_INNER && role != R_THEN && role != R_OTHERWISE && role != R_BODY &&
            role != R_ITEMS) {
            continue;
        }
        for (const Node *part = n->fields[i].value.node; part; part = part->next) {
            tail = add_written(arena, part, tail);
        }
    }
    return tail;
}

const Written *written_in_loops(Arena *arena, const Node *n) {
    Written *first = NULL;
    if (n->kind == N_COMPTIME) {
        (void)add_written(arena, n, &first);
    }
    return first;
}

// Tells of what is in the loops `n` of a block and is no function.
static void hold_to_functions(Checker *c, const Node *n) {
    for (const Written *w = written_in_loops(c->arena, n); w; w = w->next) {
        if (w->node->kind == N_TEST) {
            nested_test(c, w->node);
        } else if (w->node->kind != N_FN) {
            check_error(c, w->node,
                        "a `comptime for` or a `comptime if` of an `impl` or a `trait` holds "
                        "functions alone");
        } else if (extern_function(w->node)) {
            (void)check_member(c->syntax, w->node,
                               token_text(c->syntax, token_of(w->node, R_NAME)));
        }
    }
}

void make_functions(Checker *c, const Node *block, Type self) {
    const bool reading_header = c->reading_header;
    c->reading_header = true;
    Reading r = {.c = c, .self = self};
    r.tail = &r.first;
    Node *last = NULL;
    for (size_t i = 0; i < block->count; ++i) {
        if (block->fields[i].role != R_ITEMS) {
            continue;
        }
        for (Node *n = block->fields[i].value.node; n; n = n->next) {
            if (n->kind == N_COMPTIME) {
                hold_to_functions(c, n);
                r.turn_count = 0;
                read(&r, NULL, n);
            }
            last = n;
        }
    }
    if (last) {
        last->next = r.first;
    }
    c->reading_header = reading_header;
}

static const Turn *turn_of(Checker *c, const Function *f, const MadeFor *made) {
    if (!made) {
        return NULL;
    }
    const Node *iterable = required(made->loop, R_ITERABLE);
    const Node *base = required(iterable, R_BASE);
    const bool is_self = base->kind == N_NAME && equals(spelling(c->syntax, base->first), "Self");
    const Type type = is_self ? f->owner : type_expression(c, base);
    Turn *turn = NEW(c->arena, Turn, 1);
    *turn = (Turn){.loop = made->loop,
                   .outer = turn_of(c, f, made->outer),
                   .name = made->name,
                   .value = {.kind = INVALID_REFLECTION, .owner = type}};
    const Record *record = whole_record(type);
    if (!record || record->invalid_fields) {
        return turn;
    }
    // An instance has no fields yet as the bounds of a function are read, which name none.
    if (type.kind == ENUM_TYPE && record->variants) {
        turn->value.kind = REFLECT_VARIANT;
        turn->value.part.variant = &record->variants[made->nth];
    } else if (type.kind != ENUM_TYPE && record->members) {
        turn->value.kind = REFLECT_FIELD;
        turn->value.part.field = &record->members[made->nth];
    }
    return turn;
}

static const MadeFor *made_of(const Function *f) {
    return f->node && f->node->kind == N_FN ? made_for(token_of(f->node, R_NAME)) : NULL;
}

const Turn *made_turns(Checker *c, const Function *f) {
    return turn_of(c, f, made_of(f));
}

bool names_made_turn(const Checker *c, const Function *f, const Node *n) {
    return n->kind == N_NAME && part_named(made_of(f), token_text(c->syntax, n->first));
}
