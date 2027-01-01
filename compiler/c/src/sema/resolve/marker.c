#include "marker.h"
#include "base/arena.h"
#include "checker.h"
#include "constant.h"
#include "marker_kind.h"
#include "sema/drive/compute.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "started.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <string.h>

typedef struct Marker Marker;
struct Marker {
    const Token *owner;
    bool of_function;
    Constant *value;
    Marker *next;
};

void attach_marker(Module *m, const Node *declaration, const Node *attribute) {
    const Token *id = marker_name(attribute);
    const Token *owner = declaration->kind == N_FIELD_DECL ? required(declaration, R_NAME)->first
                                                           : token_of(declaration, R_NAME);
    Checker c = {.module = m, .syntax = m->syntax, .arena = m->syntax->arena};
    Marker *entry = NEW(c.arena, Marker, 1);
    *entry = (Marker){.owner = owner,
                      .of_function = declaration->kind == N_FN,
                      .value = constant_definition(&c, attribute, id,
                                                   copy_text(c.arena, spelling(c.syntax, id)))};
    // A type is laid out before one that holds it, and its markers are attached then.
    Marker **place = &m->scope->markers;
    while (*place && (*place)->value->item->at->span.start < id->span.start) {
        place = &(*place)->next;
    }
    entry->next = *place;
    *place = entry;
}

static void collect_type_markers(Checked *checked) {
    for (const Package *p = checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            for (const Marker *a = m->scope->markers; a; a = a->next) {
                if (!a->of_function) {
                    collect_constant(checked, a->value->item);
                }
            }
        }
    }
}
typedef enum { OF_TRAIT, OF_TRAIT_IMPL, OF_NO_TRAIT } Holder;
static Holder holder_of(const Function *f) {
    return f->implementation ? OF_TRAIT_IMPL : f->trait ? OF_TRAIT : OF_NO_TRAIT;
}
// A marker is named beside the function it is of: that of `Own.of` is `Own.Arg`.
static void collect_function_markers(Checked *checked, Holder holder) {
    Arena *arena = checked->program->arena;
    for (const Function *f = checked->functions; f; f = f->next) {
        if (f->node->kind != N_FN || !child(f->node, R_ATTRIBUTES) || holder_of(f) != holder) {
            continue;
        }
        const Token *owner = token_of(f->node, R_NAME);
        const char *dot = strrchr(f->name, '.');
        const Text block = {.data = f->name, .length = dot ? (size_t)(dot - f->name) + 1 : 0};
        for (const Marker *a = f->module->scope->markers; a; a = a->next) {
            if (a->owner != owner) {
                continue;
            }
            const Item *item = a->value->item;
            collect_constant(checked, item);
            a->value->function->qualified = qualified_name(
                arena, checked, f->module, COMBINE(arena, copy_text(arena, block), item->name));
        }
    }
}

// In the order the compiler in Hype declares them: with the types, and then with the signatures,
// those of traits first and those of their impls next.
void collect_markers(Checked *checked) {
    collect_type_markers(checked);
    collect_function_markers(checked, OF_TRAIT);
    collect_function_markers(checked, OF_TRAIT_IMPL);
    collect_function_markers(checked, OF_NO_TRAIT);
}

void marker_form(Checker *c, const Node *value) {
    check_error(c, value, "a marker is a value of a struct: `@Range(min: 0, max: 100)`");
}
static Function *function_at(const Checked *checked, const Token *name) {
    Function *f = checked->functions;
    while (f && (f->origin || f->node->kind != N_FN || token_of(f->node, R_NAME) != name)) {
        f = f->next;
    }
    return f;
}
void validate_markers(Checker *c) {
    for (const Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->module = m;
            c->syntax = m->syntax;
            for (const Marker *a = m->scope->markers; a; a = a->next) {
                const Item *item = a->value->item;
                const Node *value = required(item->node, R_VALUE);
                const Type type = a->value->type;
                // What is wrong with its value is told of.
                if (type.kind == UNKNOWN || !a->value->value) {
                    continue;
                }
                if (type.kind != STRUCT_TYPE) {
                    marker_form(c, value);
                    continue;
                }
                const Token *first = NULL;
                bool after_wrong = false;
                for (const Marker *b = m->scope->markers; b != a && !first; b = b->next) {
                    if (b->owner != a->owner) {
                        continue;
                    }
                    if (!b->value->value) {
                        after_wrong = true;
                    } else if (same_type(type, b->value->type)) {
                        first = b->value->item->at;
                    }
                }
                if (first) {
                    diagnose(
                        c->syntax,
                        with_note(c->syntax->arena,
                                  (Problem){.span = item->at->span,
                                            .text = COMBINE(c->arena, "two markers of the type `",
                                                            type.name, "`")},
                                  note_at(m->syntax, first->span, "the first is here")));
                } else if (is_lang(type, LI_GPU_COMPUTE) && !after_wrong) {
                    hold_started(c, a->of_function ? function_at(c->checked, a->owner) : NULL,
                                 a->value);
                }
            }
        }
    }
}

bool starts(Checker *c, const Function *f, const Node *at, bool *unread) {
    if (f->node->kind != N_FN) {
        return false;
    }
    if (f->unread_signature) {
        *unread = true;
        return false;
    }
    const Token *name = token_of(f->node, R_NAME);
    for (const Marker *m = f->module->scope->markers; m; m = m->next) {
        if (m->owner == name) {
            compute_item(c, m->value->item, at);
            if (!m->value->value) {
                *unread = true;
                return false;
            }
            if (is_lang(m->value->type, LI_GPU_COMPUTE)) {
                return true;
            }
        }
    }
    return false;
}

// The marker of the type `wanted`, or NULL. One of its place that is wrong may be of it, and says
// so in `unread`.
Constant *attached(Checker *c, Reflected target, Type wanted, const Node *at, bool *unread) {
    if (!record_if_any(target.owner) || !named_record(target.owner)->item) {
        return NULL;
    }
    const Item *item = named_record(target.owner)->item;
    const Token *name = item->at;
    if (target.kind == REFLECT_FIELD) {
        name = target.part.field->at;
    } else if (target.kind == REFLECT_VARIANT && target.part.variant) {
        name = target.part.variant->at;
    }
    for (const Marker *m = item->module->scope->markers; m; m = m->next) {
        if (m->owner == name) {
            compute_item(c, m->value->item, at);
            if (!m->value->value) {
                *unread = true;
                return NULL;
            }
            if (same_type(m->value->type, wanted)) {
                return m->value;
            }
        }
    }
    return NULL;
}
