#include "when.h"
#include "base/arena.h"
#include "checker.h"
#include "condition.h"
#include "constant.h"
#include "made_functions.h"
#include "marker_kind.h"
#include "path.h"
#include "sema/drive/compute.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "warnings.h"

struct Guard {
    Span region;
    const BuildCondition *known;
    Guard *outer;
};

const BuildCondition *known_at(const Module *m, const Token *at) {
    for (const Guard *g = m->scope->guards; g; g = g->outer) {
        if (at->span.start >= g->region.start && at->span.end <= g->region.end) {
            return g->known;
        }
    }
    return NULL;
}
static void insert(Module *m, Span span, const BuildCondition *known) {
    if (!known) {
        return;
    }
    Guard *g = NEW(m->syntax->arena, Guard, 1);
    *g = (Guard){.region = span, .known = known, .outer = m->scope->guards};
    m->scope->guards = g;
}
void assume(Module *m, const Node *body, const BuildCondition *known) {
    if (known && known != known_at(m, body->first)) {
        insert(m, span_of(body), known);
    }
}

void check_available(Module *from, const Token *at, const Module *owner, const Node *item) {
    if (!item || item->kind == N_FILE) {
        return;
    }
    const Token *name = token_of(item, R_NAME);
    if (!name) {
        return;
    }
    note_use(from, at, owner, name, token_text(owner->syntax, name));
    const BuildCondition *needed = known_at(owner, name);
    if (!needed || implies(known_at(from, at), needed)) {
        return;
    }
    Syntax *s = from->syntax;
    for (size_t i = s->problems.count; i; --i) {
        const Problem *prior = &s->problems.items[i - 1];
        if (prior->unavailable && prior->span.start == at->span.start &&
            prior->notes[0].file == &owner->syntax->file &&
            prior->notes[0].span.start == name->span.start) {
            return;
        }
    }
    diagnose(s, with_note(s->arena,
                          (Problem){.span = at->span,
                                    .text = COMBINE(s->arena, "`", token_text(owner->syntax, name),
                                                    "` is there only where `",
                                                    condition_text(s->arena, needed),
                                                    "` holds, which is not known here"),
                                    .unavailable = true},
                          note_at(owner->syntax, name->span, "declared here")));
}

bool require_unconditional(Module *m, const Token *at) {
    if (!known_at(m, at)) {
        return true;
    }
    Syntax *s = m->syntax;
    diagnose(s, (Problem){.span = at->span,
                          .text = COMBINE(s->arena, "`", token_text(s, at),
                                          "` is there in every build, as the language names "
                                          "it, and takes no condition")});
    return false;
}
static void forbidden(Module *m, const Node *when) {
    diagnose(m->syntax,
             (Problem){.span = span_of(when),
                       .text = "an impl of a trait is there where the trait and the type are, and "
                               "an item of a trait where the trait is: none takes a condition"});
}
static void annotated(Module *m, const Node *n) {
    const Node *when = child_if_any(n, R_WHEN);
    const BuildCondition *outer = known_at(m, n->first);
    const BuildCondition *needs = outer;
    if (when) {
        const Checker of_module = {.module = m, .syntax = m->syntax, .arena = m->syntax->arena};
        needs = both(m, outer, condition(&of_module, required(when, R_CONDITION)).taken);
    }
    if (n->kind == N_TEST) {
        needs = both(m, needs, test_condition(m, tag_of(n, R_KIND)));
    }
    if (needs != outer) {
        Span span = span_of(n);
        if (when) {
            span.start = span_of(when).end;
        }
        insert(m, span, needs);
    }
}

static const BuildCondition *header(Module *m, const Node *n) {
    if (!n) {
        return NULL;
    }
    const ItemPath path = read_module_path(m, n);
    if (path.kind == PATH_MODULE) {
        // It is no trait and no type, which the check of the block tells.
        return NULL;
    }
    if (path.item) {
        const Token *at = token_of(path.item->node, R_NAME);
        return at ? known_at(path.item->module, at) : NULL;
    }
    const BuildCondition *needs = NULL;
    for (size_t i = 0; i < n->count; ++i) {
        const Field *field = &n->fields[i];
        if (field->kind == CHILD || field->kind == LIST) {
            for (const Node *part = field->value.node; part; part = part->next) {
                needs = both(m, needs, header(m, part));
            }
        }
    }
    return needs;
}
static void block(Module *m, const Node *n) {
    const Node *trait = child(n, R_IMPLEMENTED);
    const BuildCondition *owner = header(m, required(n, R_TY));
    const BuildCondition *needs = both(m, owner, header(m, trait));
    const BuildCondition *outer = known_at(m, n->first);
    needs = both(m, outer, needs);
    assume(m, n, needs);
    const Node *when = child(n, R_WHEN);
    if (when && trait) {
        forbidden(m, when);
    } else if (when) {
        annotated(m, n);
    }
}
// A type derives each trait where the type is and all that the trait names.
static void derived(Module *m, const Node *n) {
    if (n->kind != N_STRUCT && n->kind != N_ENUM) {
        return;
    }
    const BuildCondition *type = known_at(m, token_of(n, R_NAME));
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(m->syntax, a) != MARK_DERIVE) {
            continue;
        }
        for (const Node *trait = child(required(a, R_VALUE), R_ARGS); trait; trait = trait->next) {
            assume(m, trait, both(m, type, header(m, trait)));
        }
    }
}
static void member(Module *m, const Node *of, const Node *n) {
    const Node *when = child_if_any(n, R_WHEN);
    if (when && (of->kind != N_IMPL || child(of, R_IMPLEMENTED))) {
        forbidden(m, when);
    } else {
        annotated(m, n);
    }
}
void read_conditions(Checked *checked) {
    Arena *arena = checked->program->arena;
    for (Package *p = checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            annotated(m, m->root);
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind != N_IMPL && n->kind != N_USE) {
                    annotated(m, n);
                }
            }
        }
    }
    for (Package *p = checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind == N_IMPL) {
                    block(m, n);
                }
                derived(m, n);
                for (const Node *method = child_if_any(n, R_ITEMS); method; method = method->next) {
                    member(m, n, method);
                    const Written *w = takes_loops(n) ? written_in_loops(arena, method) : NULL;
                    for (; w; w = w->next) {
                        member(m, n, w->node);
                    }
                }
            }
        }
    }
    for (Lang kind = LI_OPTION; kind < LI_COUNT; ++kind) {
        const Item *item = checked->lang.items[kind];
        if (item) {
            (void)require_unconditional(item->module, item->at);
        }
    }
}

typedef struct Absent Absent;
struct Absent {
    const Node *node;
    const Absent *next;
};

bool test_present(const Function *test) {
    for (const Absent *a = test->module->scope->absent; a; a = a->next) {
        if (a->node == test->node || a->node == test->module->root) {
            return false;
        }
    }
    return true;
}

static void compute(Checker *c, const Node *n) {
    const Node *when = child_if_any(n, R_WHEN);
    if (when) {
        const Node *expr = required(when, R_CONDITION);
        Constant *value = constant_definition(c, when, expr->first, "when");
        compute_item(c, value->item, expr);
        if ((n->kind == N_TEST || n->kind == N_FILE) && value->value && !value->value->value.bits) {
            Absent *a = NEW(c->arena, Absent, 1);
            *a = (Absent){.node = n, .next = c->module->scope->absent};
            c->module->scope->absent = a;
        }
    }
}
void compute_conditions(Checker *c) {
    // File conditions belong to modules in load order. Blocks and definitions were
    // collected with dependencies first.
    for (Package *p = c->checked->program->packages; p; p = p->next) {
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = m->syntax;
            compute(c, m->root);
        }
    }
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = m->syntax;
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind == N_IMPL && !child(n, R_IMPLEMENTED)) {
                    compute(c, n);
                }
            }
        }
    }
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = m->syntax;
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind != N_IMPL) {
                    compute(c, n);
                } else if (!child(n, R_IMPLEMENTED)) {
                    for (const Node *method = child(n, R_ITEMS); method; method = method->next) {
                        if (!is_made(method)) {
                            compute(c, method);
                        }
                    }
                }
            }
        }
    }
    // Those of what a loop makes are once each, whatever it makes of them.
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = m->syntax;
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind == N_IMPL && takes_loops(n)) {
                    for (const Node *loop = child(n, R_ITEMS); loop; loop = loop->next) {
                        const Written *w = written_in_loops(c->arena, loop);
                        for (; w; w = w->next) {
                            compute(c, w->node);
                        }
                    }
                }
            }
        }
    }
}
