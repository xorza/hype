#include "type_lists.h"
#include "base/arena.h"
#include "lexer.h"
#include "parser.h"
#include "token.h"
#include <string.h>

// Each `<` after a name that a look ahead passes is told by it to open a list of types or to be
// "less than". What closes one says so, and one look finds it for all that stand in each other, so
// no token is passed twice, however deep they nest.
typedef struct {
    const Token *at;
    bool is_list;
} Mark;
struct TypeLists {
    Arena *arena;
    // The tokens that the last look passed.
    const Token *start, *end;
    // Each `<` after a name among them, in the order of the text.
    Mark *marks;
    size_t mark_count, mark_capacity;
    // What is open where the look is, the innermost last: the place of a `<` among the marks, or
    // GROUP for a bracket or a text, in which anything may stand.
    size_t *open;
    size_t count, capacity;
};
#define GROUP SIZE_MAX

static void *grown(Arena *arena, const void *old, size_t *capacity, size_t size) {
    const size_t before = *capacity;
    *capacity = before ? before * 2 : 16;
    void *made = arena_take(arena, *capacity, size);
    if (before) {
        memcpy(made, old, before * size);
    }
    return made;
}
static void push(TypeLists *l, size_t open) {
    if (l->count == l->capacity) {
        l->open = grown(l->arena, l->open, &l->capacity, sizeof(*l->open));
    }
    l->open[l->count++] = open;
}
static void push_mark(TypeLists *l, const Token *at) {
    if (l->mark_count == l->mark_capacity) {
        l->marks = grown(l->arena, l->marks, &l->mark_capacity, sizeof(*l->marks));
    }
    push(l, l->mark_count);
    l->marks[l->mark_count++] = (Mark){.at = at};
}

// Has each `<` since the last bracket be "less than".
static void drop_types(TypeLists *l) {
    while (l->count && l->open[l->count - 1] != GROUP) {
        --l->count;
    }
}
// Closes `count` lists by as many `>` with nothing between them, where so many are open.
static bool close_types(TypeLists *l, size_t count) {
    for (size_t n = 1; n <= count; n++) {
        if (n > l->count || l->open[l->count - n] == GROUP) {
            return false;
        }
    }
    for (size_t n = 0; n < count; n++) {
        l->marks[l->open[--l->count]].is_list = true;
    }
    return true;
}
// Whether `kind` starts what a comparison may have to its right. One with an `if` or a closure
// there takes parentheses, a `(` after a list is a call, and a `{` a block.
static bool starts_operand(Kind kind) {
    switch (kind) {
    case T_IDENT:
    case T_BLANK:
    case T_INT:
    case T_FLOAT:
    case T_CHAR:
    case T_STR_START:
    case T_BLOCK_START:
    case T_TRUE:
    case T_FALSE:
    case T_LB:
    case T_MINUS:
    case T_BANG:
    case T_STAR:
    case T_AMP:
        return true;
    default:
        return false;
    }
}
// Whether a list of types may have `kind` after `before`, outside every bracket.
static bool in_types(Kind kind, Kind before) {
    switch (kind) {
    case T_IDENT:
    case T_BLANK:
    case T_INT:
    case T_CHAR:
    case T_TRUE:
    case T_FALSE:
    case T_DOT:
    case T_COMMA:
    case T_EQ:
    case T_ARROW:
    case T_PLUS:
    case T_MINUS:
    case T_STAR:
    case T_SLASH:
    case T_PERCENT:
    case T_MUT:
    case T_DYN:
    case T_FN:
    case T_ASYNC:
    case T_EXTERN:
    case T_UNSAFE:
    case T_STATIC:
        return true;
    // Before a type, and no operator between two: that is written in parentheses there.
    case T_AMP:
    case T_AND:
        return !ends_statement(before);
    default:
        return false;
    }
}
// Passes the tokens from the next one on, up to what closes it, or to the first that no list of
// types holds.
static void look(TypeLists *l, const Parser *p) {
    Kind before = T_IDENT;
    l->count = 0;
    l->mark_count = 0;
    l->start = p->at;
    for (size_t at = 0;;) {
        const Kind kind = nth(p, at);
        size_t passed = 1;
        switch (kind) {
        case T_LT:
            if (before == T_IDENT) {
                push_mark(l, p->at + at);
            } else {
                drop_types(l);
            }
            break;
        case T_GT: {
            while (nth(p, at + passed) == T_GT && touches_next(p, at + passed - 1)) {
                ++passed;
            }
            const Kind next = nth(p, at + passed);
            const bool goes_on =
                (next == T_EQ || next == T_EQ_EQ) && touches_next(p, at + passed - 1);
            if (goes_on || starts_operand(next) || !close_types(l, passed)) {
                drop_types(l);
            }
            break;
        }
        case T_LP:
        case T_LB:
        case T_STR_START:
        case T_BLOCK_START:
        case T_OPEN:
        case T_NAME_OPEN:
            push(l, GROUP);
            break;
        case T_LC:
            // The effects of a function's type are of the list.
            if (before != T_FN) {
                drop_types(l);
            }
            if (l->count) {
                push(l, GROUP);
            }
            break;
        case T_RP:
        case T_RB:
        case T_RC:
        case T_STR_END:
        case T_BLOCK_END:
        case T_CLOSE:
            drop_types(l);
            if (l->count) {
                --l->count;
            }
            break;
        case T_EOF:
            l->count = 0;
            break;
        default:
            if (!in_types(kind, before)) {
                drop_types(l);
            }
        }
        if (!l->count) {
            l->end = p->at + at + 1;
            return;
        }
        before = kind;
        at += passed;
    }
}
bool at_type_list(Parser *p) {
    if (p->reads != READS_VALUE) {
        return true;
    }
    TypeLists *l = p->lists;
    if (!l) {
        l = NEW(p->s->arena, TypeLists, 1);
        *l = (TypeLists){.arena = p->s->arena};
        p->lists = l;
    }
    if (p->at < l->start || p->at >= l->end) {
        look(l, p);
    }
    size_t low = 0;
    for (size_t high = l->mark_count; low < high;) {
        const size_t middle = low + (high - low) / 2;
        if (l->marks[middle].at < p->at) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    return low < l->mark_count && l->marks[low].at == p->at && l->marks[low].is_list;
}
