#include "associated.h"
#include "base/arena.h"
#include "checker.h"
#include "circle.h"
#include "context.h"
#include "named_values.h"
#include "on_demand.h"
#include "requirements.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/solve.h"
#include "sema/types/stated.h"
#include "sema/types/variance.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include "type_read.h"
#include <assert.h>

Type impl_type(const Implementation *impl, Association *assoc) {
    KeptType *kept = &assoc->given;
    Checked *checked = impl->header.trait->checked;
    if (kept->running) {
        type_cycle(checked, kept->running);
        return unknown_type();
    }
    if (!kept->is_read) {
        Module *m = impl->module;
        Arena *arena = m->syntax->arena;
        arena_keep(arena);
        kept->name = assoc->name;
        kept->module = m;
        kept->at = token_of(assoc->node, R_NAME)->span;
        Function owner = {.owner = impl->header.args.args[0].type,
                          .implementation = impl,
                          .module = m,
                          .package = m->scope->package};
        const Tag outer = tag_of(impl->header.trait->item->node, R_VISIBILITY);
        Checker c = item_context(checked, m, impl->generics,
                                 (Reading){.exposure = exposure_of_args(impl->header.args, outer)});
        c.function = &owner;
        c.kept = &kept->names;
        read_kept(&c, kept, required(assoc->node, R_TY), type_expression);
    }
    return settle_kept(checked, kept);
}

bool hold_association(Checker *c, const Bound *of, Type type, const Node *decl, const Node *at) {
    const Module *m = of->trait->item->module;
    const char *name = token_text(m->syntax, token_of(decl, R_NAME));
    const Type stated = project_type(of, name, decl);
    if (unsized(type) && !type_parameter(stated)->unsized) {
        const char *start = combine(c->arena, "`", type.name, "` has no size of its own, and `");
        diagnose(c->syntax,
                 (Problem){.span = token_of(at, R_NAME)->span,
                           .note_file = &m->syntax->file,
                           .note_span = token_of(decl, R_NAME)->span,
                           .note = "declared here",
                           .text = combine(
                               c->arena, start, name,
                               "` is no such type: one that may be is declared `@unsized type`")});
    }
    bool valid = true;
    for (const Bound *b = type_parameter(stated)->bounds; b; b = b->next) {
        if (!b->inherited) {
            Bound need = asked_by(c->arena, b, (Generics){0});
            need.args.args[0].type = type;
            if (!check_requirement(c, at, &need)) {
                valid = false;
            }
        }
    }
    return valid;
}

void refuse_must_close(Checker *c, Type type, const Node *at) {
    if (must_close(type)) {
        const Token *name = token_of(at, R_NAME);
        const char *prefix = combine(c->arena, "`", token_text(c->syntax, name), "` is `");
        diagnose(c->syntax,
                 (Problem){.span = name->span,
                           .text = combine(c->arena, prefix, type.name,
                                           "`, which is must-close, and a body generic over the "
                                           "trait may drop it")});
    }
}

void check_association(Checker *c, const Implementation *impl, Association *assoc,
                       const Node *decl) {
    if (assoc->given.type.kind == UNKNOWN) {
        return;
    }
    assoc->meets_bounds = hold_association(c, &impl->header, assoc->given.type, decl, assoc->node);
    const Bound *general = impl->header.trait->generics.params[0]->bounds;
    assoc->declared_bounds = type_parameter(project_type(general, assoc->name, decl))->bounds;
}

// Whether `path`, an associated type, stands in a header or a bound, which name none.
static bool refused_in_header(Checker *c, const Node *path) {
    if (c->kept) {
        c->kept->associated = path;
    } else if (c->reading_header) {
        check_error(c, path,
                    "the header of an `impl` and a bound name no associated type, as they are "
                    "read before what gives one");
    }
    return c->reading_header;
}

Type associated_type(Checker *c, Type base, const Node *path) {
    const Token *at = token_of(path, R_NAME);
    const char *name = token_text(c->syntax, at);
    const bool self =
        required(path, R_BASE)->kind == N_NAME && equals(spelling(c->syntax, path->first), "Self");
    const Function *f = c->function;
    if (f && f->enclosing) {
        f = f->enclosing;
    }
    if (self && f && f->origin) {
        // A reflected body still names its trait's associated types through Self.
        assert(!f->origin->origin);
        Checker original = *c;
        original.function = f->origin;
        original.generics = f->origin->generics;
        const Type pattern = associated_type(&original, f->origin->owner, path);
        return substitute(c->arena, f->generics, pattern);
    }
    if (self && f && f->implementation) {
        if (refused_in_header(c, path)) {
            return unknown_type();
        }
        const Implementation *impl = f->implementation;
        Association *a = association_named(impl, name);
        if (a) {
            const Type given = impl_type(impl, a);
            see_brought(c, given);
            return given;
        }
        if (associated_declaration(impl->header.trait, name)) {
            return unknown_type();
        }
    } else if (base.kind == TYPE_PARAM) {
        if (refused_in_header(c, path)) {
            return unknown_type();
        }
        if (type_parameter(base)->invalid_bound) {
            return unknown_type();
        }
        const Bound *found = NULL;
        const Node *node = NULL;
        for (const Bound *b = bounds_of(c, base); b; b = b->next) {
            const Node *item = associated_declaration(b->trait, name);
            // One that states other types beside is no other trait.
            if (item &&
                !(found && found->trait == b->trait && same_arguments(found->args, b->args))) {
                if (found) {
                    const char *start = combine(c->arena, "two bounds of `", base.name,
                                                "` have an associated type `");
                    const char *traits = combine(c->arena, bound_name(c->arena, found), "` and `",
                                                 bound_name(c->arena, b));
                    const char *prefix = combine(c->arena, start, name, "`, `");
                    diagnose(c->syntax,
                             (Problem){.span = at->span,
                                       .text = combine(c->arena, prefix, traits,
                                                       "`, and nothing tells which is meant")});
                    return unknown_type();
                }
                found = b;
                node = item;
            }
        }
        if (found) {
            if (found->trait->lang == LI_INTO_ITERATOR &&
                select_impl(c->arena, found).kind == BUILT_IN) {
                return base;
            }
            const Type stated = stated_in(c->arena, bounds_of(c, base), found, node);
            return stated.kind == UNKNOWN ? project_type(found, name, node) : stated;
        }
    } else {
        check_error(c, path,
                    "an associated type is named after a type parameter, or after `Self` in a "
                    "trait or an impl of one: the type that this stands for is written itself");
        return unknown_type();
    }
    const char *prefix = combine(c->arena, "`", base.name, "` has no associated type `");
    diagnose(c->syntax, (Problem){.span = at->span,
                                  .text = combine(c->arena, prefix, name, "` of its bounds")});
    return unknown_type();
}
