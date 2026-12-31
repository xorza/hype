#include "variance.h"
#include "associated.h"
#include "instance.h"
#include "regions.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "source/diagnostic.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type.h"

typedef struct {
    bool used, lent, invariant, by_value;
} Held;

static bool add_fact(bool *fact, bool value) {
    if (*fact || !value) {
        return false;
    }
    *fact = true;
    return true;
}

static size_t held_parameters(Generics owner, Type type, Held path);
static size_t held_arguments(Generics owner, Generics args, Held path) {
    size_t added = 0;
    for (size_t j = 0; j < args.count; ++j) {
        added += held_parameters(owner, args.args[j].type, path);
    }
    return added;
}
static size_t held_parameters(Generics owner, Type type, Held path) {
    while (element_if_any(type)) {
        path.lent = path.lent || reference(type);
        path.by_value = path.by_value && !reference(type) && !pointer(type);
        path.invariant = path.invariant || type.kind == MUT_REF || type.kind == MUT_PTR;
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM) {
        const Parameter *p = type_parameter(type);
        if (p->projection) {
            // What an impl makes of an argument of its trait is not known here.
            path.by_value = false;
            path.invariant = true;
            return held_arguments(owner, projection_goal(p)->args, path);
        }
        if (p->reflected) {
            p = p->reflected->owner;
        }
        if (!p || p->index >= owner.count || owner.params[p->index] != p) {
            return 0;
        }
        Parameter *declared = owner.params[p->index];
        size_t added = add_fact(&declared->used, path.used);
        added += add_fact(&declared->lent, path.lent);
        added += add_fact(&declared->by_value, path.by_value);
        added += add_fact(&declared->invariant, path.invariant);
        return added;
    }
    size_t added = 0;
    if (has_signature(type)) {
        path.by_value = false;
        const Function *f = signature_of(type);
        added += held_parameters(owner, f->result, path);
        path.invariant = true;
        for (size_t j = 0; j < f->arity; ++j) {
            added += held_parameters(owner, f->params[j].type, path);
        }
    } else if (type.kind == DYN_TYPE) {
        path.by_value = false;
        path.invariant = true;
        added += held_arguments(owner, trait_arguments(object_bound(type)), path);
    } else if (type.kind == TUPLE_TYPE) {
        for (size_t j = 0; j < named_record(type)->count; ++j) {
            added += held_parameters(owner, named_record(type)->members[j].type, path);
        }
    } else if (record_if_any(type)) {
        const Generics args = named_record(type)->generics;
        for (size_t j = 0; j < args.count; ++j) {
            const Parameter *p = args.params[j];
            const Held through = {.used = path.used && p->used,
                                  .by_value = path.by_value && p->by_value,
                                  .lent = path.lent || p->lent,
                                  .invariant = path.invariant || p->invariant};
            added += held_parameters(owner, args.args[j].type, through);
        }
    }
    return added;
}

typedef enum { IGNORE_PARAMETERS, WITH_ARGUMENTS } Parameters;
static bool destroys_with(Type type, Parameters params) {
    while (type.kind == ARRAY_TYPE || type.kind == SLICE_TYPE) {
        type = *element_of(type);
    }
    if (type.kind == TYPE_PARAM) {
        return type_parameter(type)->projection || params == WITH_ARGUMENTS;
    }
    if (type.kind == FUNCTION_TYPE || type.kind == DYN_TYPE) {
        return true;
    }
    const Record *r = record_if_any(type);
    if (!r) {
        return false;
    }
    if (type.kind == TUPLE_TYPE || r->closure) {
        for (size_t i = 0; i < r->count; ++i) {
            if (destroys_with(r->members[i].type, params)) {
                return true;
            }
        }
        return false;
    }
    const Record *definition = r->item->value.record;
    if (definition->has_destructor || definition->holds_destructor) {
        return true;
    }
    for (size_t i = 0; i < r->generics.count; ++i) {
        if (r->generics.params[i]->by_value && destroys_with(r->generics.args[i].type, params)) {
            return true;
        }
    }
    return false;
}
bool may_destroy(Type type) {
    return destroys_with(type, WITH_ARGUMENTS);
}
static bool closes(Type type, Parameters params) {
    if (type.kind == TYPE_PARAM) {
        return params == WITH_ARGUMENTS && type_parameter(type)->must_close;
    }
    // An array of must-close values is refused where it is written, and no closure captures one.
    const Record *r = record_if_any(type);
    if (!r || r->closure) {
        return false;
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < r->count; ++i) {
            if (closes(r->members[i].type, params)) {
                return true;
            }
        }
        return false;
    }
    const Record *definition = r->item->value.record;
    if (definition->must_close || definition->holds_open) {
        return true;
    }
    for (size_t i = 0; i < r->generics.count; ++i) {
        if (r->generics.params[i]->by_value && closes(r->generics.args[i].type, params)) {
            return true;
        }
    }
    return false;
}
bool must_close(Type type) {
    return closes(type, WITH_ARGUMENTS);
}
static size_t inspect_record(Record *r) {
    const Member *fields = r->derived ? r->derived->members : r->members;
    const size_t count = r->derived ? r->derived->count : r->count;
    size_t added = add_fact(&r->in_doubt, r->invalid_fields);
    for (size_t i = 0; i < count; ++i) {
        const Type type = fields[i].type;
        added += add_fact(&r->in_doubt, in_doubt(type));
        if (r->generics.count) {
            added += held_parameters(r->generics, type, (Held){.used = true, .by_value = true});
        }
        added += add_fact(&r->holds_destructor, destroys_with(type, IGNORE_PARAMETERS));
        added += add_fact(&r->holds_open, closes(type, IGNORE_PARAMETERS));
        const size_t regions = region_count(type);
        added += add_fact(&r->holds_ref, regions != 0);
        for (size_t j = 0; j < regions && !(r->invariant && r->hides); ++j) {
            const RegionInfo info = region_info(type, j);
            added += add_fact(&r->invariant, info.invariant);
            added += add_fact(&r->hides, info.hides);
        }
    }
    return added;
}

// A value keeps the lifetimes it was made with, for which the bound was met, wherever it is moved.
static size_t bounded_parameters(Generics owner, const Parameter *param) {
    size_t added = 0;
    for (const Bound *bound = param->bounds; bound; bound = bound->next) {
        added += held_arguments(owner, bound->args, (Held){.invariant = true});
        added += held_arguments(owner, bound->stated, (Held){.invariant = true});
    }
    return added;
}

typedef enum { PROPAGATE, UNMARKED, MARKED } Round;
static size_t visit_records(Program *program, Round round) {
    size_t added = 0;
    for (const Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            for (const Item *item = m->scope->first; item; item = item->next) {
                if (item->node->kind != N_STRUCT && item->node->kind != N_ENUM) {
                    continue;
                }
                Record *r = item->value.record;
                if (r->state != DECLARED && r->state != COMPLETE) {
                    continue;
                }
                if (round == PROPAGATE) {
                    added += inspect_record(r);
                    continue;
                }
                for (size_t i = 0; i < r->generics.count; ++i) {
                    Parameter *param = r->generics.params[i];
                    if (round == UNMARKED) {
                        added += add_fact(&param->invariant, !param->used);
                        added += bounded_parameters(r->generics, param);
                    } else if (param->exact) {
                        if (param->invariant && !r->invalid_fields) {
                            diagnose(
                                m->syntax,
                                (Problem){.span = span_of(param->exact),
                                          .text =
                                              "the parameter is exact with no `@exact`: a field "
                                              "has it behind a `&mut` or a `*mut`, in a `fn` that "
                                              "takes it or in a `dyn`, a bound names it, or no "
                                              "field uses it"});
                        }
                        added += add_fact(&param->invariant, true);
                    }
                }
            }
        }
    }
    return added;
}

static void propagate(Program *program) {
    // Each pass sets a previously unset flag on a declaration or its parameter.
    while (visit_records(program, PROPAGATE)) {
    }
}

void analyze_regions(Program *program) {
    propagate(program);
    // A cycle through another type cannot supply evidence for its own marker.
    if (visit_records(program, UNMARKED)) {
        propagate(program);
    }
    if (visit_records(program, MARKED)) {
        propagate(program);
    }
}
