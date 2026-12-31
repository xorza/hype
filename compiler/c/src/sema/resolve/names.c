#include "names.h"
#include "base/arena.h"
#include "checker.h"
#include "reflection.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

struct NameLink {
    Binding *binding;
    NameLink *next;
};

typedef enum { VISIBLE, HISTORY } Chain;

static Binding *next_binding(Binding *b, Chain chain) {
    return chain == VISIBLE ? b->outer : b->previous;
}

static NameList frame(BlockNames *block, Binding *base) {
    NameLink **buckets = (NameLink **)NEW(&block->scratch, NameLink *, block->capacity);
    memset((void *)buckets, 0, block->capacity * sizeof(*buckets));
    return (NameList){.base = base, .first = base, .buckets = buckets};
}

void start_names(Checker *c, BlockNames *block, const Node *statements) {
    // Most blocks have only a few statements. Keep those on the binding chains alone.
    const size_t count = node_count(statements);
    if (count < 16) {
        return;
    }
    block->scratch.memory = c->arena->memory;
    block->capacity = count;
    block->outer = c->names;
    block->visible = frame(block, c->bindings);
    block->history = frame(block, c->history);
    c->names = block;
}

// Only completed statements have stable bindings. An alternative pattern or a
// nested block can put back a previous head while a statement is being checked.
static void add_names(BlockNames *block, NameList *list, Binding *first, Chain chain) {
    NameLink *links = NULL;
    for (Binding *b = first; b != list->first; b = next_binding(b, chain)) {
        assert(b);
        NameLink *item = NEW(&block->scratch, NameLink, 1);
        *item = (NameLink){.binding = b, .next = links};
        links = item;
    }
    while (links) {
        NameLink *link = links;
        links = link->next;
        NameLink **bucket = &list->buckets[name_hash(link->binding->name) % block->capacity];
        link->next = *bucket;
        *bucket = link;
    }
    list->first = first;
}

void index_names(const Checker *c, BlockNames *block) {
    if (block->capacity) {
        add_names(block, &block->visible, c->bindings, VISIBLE);
        add_names(block, &block->history, c->history, HISTORY);
    }
}

void end_names(Checker *c, BlockNames *block) {
    if (block->capacity) {
        c->names = block->outer;
        arena_clear(&block->scratch);
    }
}

void check_binding_name(Syntax *syntax, Binding *binding) {
    binding->invalid_name = !check_name(syntax, binding->at, binding->name);
}

static bool matches(const Binding *b, Chain chain, const char *name, const Token *except) {
    if (chain == VISIBLE) {
        if (b->effect || b->invalid_name || (except && b->at == except)) {
            return false;
        }
    } else if (b->payload && !b->payload->first) {
        return false;
    }
    return !strcmp(name, b->name);
}

static Binding *lookup(const Checker *c, Chain chain, Binding *b, const char *name,
                       const Token *except) {
    const size_t hash = c->names ? name_hash(name) : 0;
    for (const BlockNames *block = c->names; block && b; block = block->outer) {
        const NameList *list = chain == VISIBLE ? &block->visible : &block->history;
        for (; b && b != list->first; b = next_binding(b, chain)) {
            if (matches(b, chain, name, except)) {
                return b;
            }
        }
        if (!b) {
            return NULL;
        }
        for (const NameLink *item = list->buckets[hash % block->capacity]; item;
             item = item->next) {
            if (matches(item->binding, chain, name, except)) {
                return item->binding;
            }
        }
        b = list->base;
    }
    for (; b; b = next_binding(b, chain)) {
        if (matches(b, chain, name, except)) {
            return b;
        }
    }
    return NULL;
}

Binding *local_binding(const Checker *c, const char *name) {
    return turn_of_name(c, name) ? NULL : lookup(c, VISIBLE, c->bindings, name, NULL);
}

const Binding *shadowed_binding(const Checker *c, const Token *at) {
    const char *name = token_text(c->syntax, at);
    return turn_of_name(c, name) ? NULL : lookup(c, VISIBLE, c->bindings, name, at);
}

void remember_binding(Checker *c, Binding *binding) {
    const Binding *older = lookup(c, HISTORY, c->history, binding->name, NULL);
    if (older) {
        binding->occurrence = older->occurrence + 1;
    }
    binding->previous = c->history;
    c->history = binding;
}

void unread_name(Checker *c, const Binding *b) {
    diagnose(c->syntax,
             (Problem){.span = b->at->span,
                       .text = combine(c->arena, "nothing can read `", b->name,
                                       "` here: what `is` binds holds after `&&`, and in the code "
                                       "that an `if` or a `while` guards")});
}

Binding *new_binding(Checker *c, const Token *at, Type type) {
    Binding *b = NEW(c->arena, Binding, 1);
    *b = (Binding){.function = c->function,
                   .name = token_text(c->syntax, at),
                   .at = at,
                   .type = type,
                   .outer = c->bindings};
    c->bindings = b;
    return b;
}

Binding *bind_constant(Checker *c, const Token *at, Constant *constant) {
    Binding *b = new_binding(c, at, constant->value ? constant->type : unknown_type());
    b->constant = constant;
    return b;
}
