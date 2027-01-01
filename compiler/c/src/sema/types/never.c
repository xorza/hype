#include "never.h"
#include "base/arena.h"
#include "manifest/manifest.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "solve.h"
#include "syntax/node.h"
#include "type.h"
#include "unify.h"
#include <stdbool.h>
#include <stddef.h>
#include <string.h>

// How many impls a bound is followed through, each asked for by the one before it: past it nothing
// is said to hold never.
enum { FOLLOWED_MAX = 16 };
// How many impls are looked into for one question, as impls that ask for each other are met again
// and again: past it nothing is said to hold never.
enum { LOOKED_MAX = 1000 };

// One question, and what is left of its limit. `by` has to know that an impl is missing, where it
// is one.
typedef struct {
    Headers *headers;
    const Package *by;
    size_t left;
} Asked;

// Whether what `other` declares may be met in `package`: it is that one, of the library, or one
// that it depends on by itself or by another.
static bool knows(bool *met, const Package *package, const Package *other) {
    if (package == other) {
        return true;
    }
    if (met[package->index]) {
        return false;
    }
    met[package->index] = true;
    if (package->library != LIBRARY_NONE) {
        return package->library == LIBRARY_STD && other->library == LIBRARY_CORE;
    }
    if (other->library != LIBRARY_NONE) {
        return true;
    }
    for (const Import *edge = package->imports; edge; edge = edge->next) {
        if (knows(met, edge->package, other)) {
            return true;
        }
    }
    return false;
}

static const Package *package_of(const Module *m) {
    return m->scope->package;
}

// Whether the trait `trait` is `other` or builds on it, by itself or by another: no trait builds on
// itself.
static bool builds_on(const Trait *trait, const Trait *other) {
    if (trait == other) {
        return true;
    }
    for (const Bound *b = trait->supers; b; b = b->next) {
        if (builds_on(b->trait, other)) {
            return true;
        }
    }
    return false;
}

// Whether no package but `package` may add an impl of `trait` for `args` of `side`, by where one
// stands: with its trait, or with a type of its arguments. One that `package` depends on knows no
// type of it, and one that depends on it may put a type of its own in place of a parameter. Of a
// trait marked `@sealed` its own package alone writes one.
static bool known_to(Headers *headers, const Package *package, const Trait *trait, Side *side,
                     Generics args) {
    if (trait->sealed) {
        return true;
    }
    bool own = package_of(trait->item->module) == package;
    for (size_t i = 0; i < args.count; ++i) {
        Side *of = side;
        Type type = args.args[i].type;
        if (args.params[i]->node->kind == N_VALUE_PARAM) {
            continue;
        }
        for (;;) {
            type = followed(headers, &of, type);
            if (!reference(type)) {
                break;
            }
            type = *element_of(type);
        }
        if (type.kind == TYPE_PARAM || type.kind == INFER_TYPE || unbound_number(type) ||
            type.kind == UNKNOWN) {
            return false;
        }
        const Record *r = record_if_any(type);
        own = own || (r && r->item && package_of(r->item->module) == package);
    }
    return own;
}

static bool never_holds(Asked *asked, const Trait *trait, Side *side, Generics args, size_t depth);

// Whether a bound of `impl`, whose header is of `side`, never holds by what is found of its
// parameters. An impl that another package than the one of `asked` may add is counted as there.
static bool never_met(Asked *asked, const Implementation *impl, Side *side, size_t depth) {
    for (size_t i = 0; i < impl->generics.count; ++i) {
        for (const Bound *b = impl->generics.params[i]->bounds; b; b = b->next) {
            if (never_holds(asked, b->trait, side, b->args, depth)) {
                return true;
            }
        }
    }
    return false;
}

// Whether nothing gives `trait` to the type that is the first of `args`, whatever their parameters
// are.
static bool never_holds(Asked *asked, const Trait *trait, Side *side, Generics args, size_t depth) {
    if (depth > FOLLOWED_MAX) {
        return false;
    }
    Side *of = side;
    const Type type = followed(asked->headers, &of, args.args[0].type);
    if (type.kind == TYPE_PARAM || type.kind == INFER_TYPE || unbound_number(type) ||
        type.kind == UNKNOWN ||
        (type.kind == DYN_TYPE && builds_on(object_bound(type)->trait, trait))) {
        return false;
    }
    // What a type holds says it, where no impl does.
    if (thread_trait(trait->lang) || provided(trait->lang, type)) {
        return false;
    }
    if (trait->lang == LI_COPY && type.kind != STRUCT_TYPE && type.kind != ENUM_TYPE) {
        if (type.kind != TUPLE_TYPE && type.kind != ARRAY_TYPE) {
            return !copyable(type);
        }
        for (size_t i = 0; i < part_count(type); ++i) {
            Argument part = {.type = type_part(type, i)};
            const Generics of_part = {.count = 1, .params = args.params, .args = &part};
            if (never_holds(asked, trait, of, of_part, depth + 1)) {
                return true;
            }
        }
        return false;
    }
    if (asked->by && !known_to(asked->headers, asked->by, trait, side, args)) {
        return false;
    }
    Headers *headers = asked->headers;
    for (const Implementation *impl = trait->impls; impl; impl = impl->next) {
        if (!valid_header(impl)) {
            return false;
        }
        const Type pattern = impl->header.args.args[0].type;
        if (pattern.kind != TYPE_PARAM &&
            (pattern.kind != type.kind || differing_records(pattern, type))) {
            continue;
        }
        if (!asked->left) {
            return false;
        }
        --asked->left;
        const Assigned *mark = headers->assigned;
        Side *own = side_of(headers->arena, impl);
        const bool may_be = unify_headers(headers, own, impl->header.args, side, args) &&
                            !never_met(asked, impl, own, depth + 1);
        forget_since(headers, mark);
        if (may_be) {
            return false;
        }
    }
    return true;
}

Common common_type(Memory *memory, const Implementation *a, const Implementation *b) {
    if (!valid_header(a) || !valid_header(b)) {
        return NONE_COMMON;
    }
    Arena scratch = {.memory = memory};
    Headers headers = {.arena = &scratch};
    Side *const of_a = side_of(&scratch, a), *const of_b = side_of(&scratch, b);
    Common common = NONE_COMMON;
    if (unify_headers(&headers, of_a, a->header.args, of_b, b->header.args)) {
        // The one that depends on the other, where they are of two packages.
        const Package *of_one = package_of(a->module), *of_other = package_of(b->module);
        const size_t count = a->header.trait->checked->program->package_count;
        bool *const met = memset(NEW(&scratch, bool, count), 0, count * sizeof(bool));
        const Package *by = knows(met, of_one, of_other) ? of_one : of_other;
        Asked known = {.headers = &headers, .by = by, .left = LOOKED_MAX};
        Asked so_far = {.headers = &headers, .left = LOOKED_MAX};
        if (!never_met(&known, a, of_a, 0) && !never_met(&known, b, of_b, 0)) {
            const bool none = never_met(&so_far, a, of_a, 0) || never_met(&so_far, b, of_b, 0);
            common = none ? NONE_YET : SOME_COMMON;
        }
    }
    arena_clear(&scratch);
    return common;
}

bool never_given(Memory *memory, const Implementation *impl, Generics args) {
    Arena scratch = {.memory = memory};
    Headers headers = {.arena = &scratch};
    Side *own = side_of(&scratch, impl);
    Side of_args = {0};
    Asked asked = {.headers = &headers, .left = LOOKED_MAX};
    const bool never = !unify_headers(&headers, own, impl->header.args, &of_args, args) ||
                       never_met(&asked, impl, own, 0);
    arena_clear(&scratch);
    return never;
}
