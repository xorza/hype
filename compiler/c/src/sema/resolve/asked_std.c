#include "asked_std.h"
#include "base/arena.h"
#include "checker.h"
#include "condition.h"
#include "manifest/manifest.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "warnings.h"
#include "when.h"
#include <string.h>

// The items of `std` that a file brings in, and the first of them that it reads for more than
// tests.
typedef struct {
    Module *module;
    // That tests or benches are built.
    const BuildCondition *for_tests;
    const Item **items;
    size_t count;
    const Item *first;
} Brought;

// Whether an item is there for tests and benches alone, by what its condition says and not by how
// it is written. One that stands where none may is told of already, and counts here as written.
static bool is_for_tests(const Brought *b, const Node *item) {
    Module *m = b->module;
    const BuildCondition *known = known_at(m, item->last);
    const Node *when = child_if_any(item, R_WHEN);
    if (when) {
        const Checker of_module = {.module = m, .syntax = m->syntax, .arena = m->syntax->arena};
        known = both(m, known, condition(&of_module, required(when, R_CONDITION)).taken);
    }
    return implies(known, b->for_tests);
}

static void find_read(Brought *b, const Node *n) {
    for (size_t i = 0; i < b->count; ++i) {
        const Item *item = b->items[i];
        if ((!b->first || item->at < b->first->at) && is_read_by(b->module->syntax, item, n)) {
            b->first = item;
        }
    }
    for (size_t i = 0; i < n->count; ++i) {
        const Field field = n->fields[i];
        if (field.kind != CHILD && field.kind != LIST) {
            continue;
        }
        for (const Node *part = field.value.node; part; part = part->next) {
            const bool is_passed =
                field.role == R_ITEMS && (part->kind == N_USE || is_for_tests(b, part));
            if (!is_passed) {
                find_read(b, part);
            }
        }
    }
}

static void hold_module(const Package *std, Module *m) {
    const Scope *scope = m->scope;
    Syntax *s = m->syntax;
    Brought brought = {.module = m,
                       .for_tests =
                           either(m, test_condition(m, V_TEST), test_condition(m, V_BENCH)),
                       .items = (const Item **)NEW(s->arena, const Item *, scope->capacity)};
    for (size_t i = 0; i < scope->capacity; ++i) {
        const Item *item = &scope->slots[i];
        if (item->node && item->module != m && item->module->scope->package == std) {
            brought.items[brought.count++] = item;
        }
    }
    if (!brought.count) {
        return;
    }
    find_read(&brought, m->root);
    if (brought.first) {
        diagnose(s, (Problem){.span = brought.first->at->span,
                              .text = COMBINE(s->arena, "`", brought.first->name,
                                              "` is of `std`, which this package does not ask for: "
                                              "`dependencies: (std: Compiler)` in its manifest "
                                              "does")});
    }
}

void hold_to_asked_std(const Program *program) {
    const Package *std = program->library[LIBRARY_STD];
    for (Package *p = program->packages; p; p = p->next) {
        if (p->library != LIBRARY_NONE || p->manifest.state != MANIFEST_READ) {
            continue;
        }
        if (!p->manifest.uses_std) {
            for (Module *m = std ? p->modules : NULL; m; m = m->next) {
                hold_module(std, m);
            }
        } else if (!std) {
            diagnose(&p->manifest.syntax,
                     (Problem){.span = p->manifest.std_span,
                               .text = "the `std` of the compiler is for its own `core`, and the "
                                       "workspace has another and no `std`"});
        }
    }
}

static bool asks(const Package *p, bool *seen) {
    if (seen[p->index]) {
        return false;
    }
    seen[p->index] = true;
    if (p->library == LIBRARY_STD || p->manifest.state != MANIFEST_READ || p->manifest.uses_std) {
        return true;
    }
    for (const Import *edge = p->imports; edge; edge = edge->next) {
        if (asks(edge->package, seen)) {
            return true;
        }
    }
    return false;
}

bool holds_std(const Program *program, const Package *package) {
    if (!program->library[LIBRARY_STD]) {
        return program->library[LIBRARY_CORE]->role != ROLE_EMBEDDED;
    }
    bool *seen = NEW(program->arena, bool, program->package_count);
    memset(seen, 0, program->package_count * sizeof(*seen));
    return asks(package, seen);
}
