#include "type_read.h"
#include "associated.h"
#include "base/arena.h"
#include "checker.h"
#include "declare.h"
#include "dynamic.h"
#include "effects.h"
#include "generics.h"
#include "lang.h"
#include "path.h"
#include "record.h"
#include "reflection.h"
#include "refusals.h"
#include "scope.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/types/callable.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "sources.h"
#include "stated_types.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include "tuple.h"
#include "type_name.h"
#include <assert.h>
#include <string.h>

static Type any_size_behind(Checker *c, const Node *n, TypeKind outer);
static Type type_path(Checker *c, Type root, const Node *path) {
    if (path->kind == N_NAME) {
        return root;
    }
    const Type left = type_path(c, root, required(path, R_BASE));
    return left.kind == UNKNOWN ? unknown_type() : associated_type(c, left, path);
}
// One past the limit is unknown_type() from here on, so no walk of a type meets one.
static Type behind(Checker *c, const Node *n, TypeKind outer) {
    // A name for a type and a default lead on to what they stand for, with no end that is written.
    if (c->type_depth > TYPE_READ_DEPTH_MAX) {
        check_error(c, n,
                    "more than 768 types, names for types and defaults lead to this type, each to "
                    "the next");
        return unknown_type();
    }
    ++c->type_depth;
    const Type type = any_size_behind(c, n, outer);
    --c->type_depth;
    if (oversized(type.nested)) {
        check_error(c, n, "this type is " OVERSIZED);
        return unknown_type();
    }
    return type;
}

static Type function_type(Checker *c, const Node *n) {
    const Node *params = child(n, R_PARAMS);
    Function *f = NEW(c->arena, Function, 1);
    *f = (Function){.name = "this `fn`",
                    .module = c->module,
                    .node = n,
                    .waits = n->kind == N_FN_TYPE && tag_of(n, R_ASYNCNESS) == V_ASYNC,
                    .arity = node_count(params),
                    .result = child(n, R_RET) ? read_type(c, required(n, R_RET)) : unit_type()};
    f->params =
        NEW(c->arena, Binding, f->arity + effects_named(c->module, child_if_any(n, R_EFFECTS)));
    bool valid = f->result.kind != UNKNOWN;
    if (n->kind == N_EXTERN_FN_TYPE && f->result.kind != UNIT && f->result.kind != NEVER) {
        valid = external_type(c, required(n, R_RET), f->result);
    }
    for (size_t i = 0; params; i++, params = params->next) {
        const bool named = params->kind == N_PARAM;
        const Token *at = named ? token_of(params, R_NAME) : params->first;
        const char *name = NULL;
        if (named) {
            name = token_text(c->syntax, at);
        } else {
            Buffer id = {.arena = c->arena};
            write_label(&id, i);
            repeat(&id, 0, 1);
            name = id.data;
        }
        Type type = read_type(c, named ? required(params, R_TY) : params);
        if (n->kind == N_EXTERN_FN_TYPE && !external_type(c, params, type)) {
            valid = false;
        }
        f->params[i] =
            (Binding){.at = at, .name = name, .type = type, .function = f, .slot = i + 1};
        if (type.kind == UNKNOWN) {
            valid = false;
        }
    }
    if (n->kind == N_EXTERN_FN_TYPE) {
        return valid ? signature_type(c->arena, f, NULL) : unknown_type();
    }
    read_effects(c, f);
    effect_parameters(c, f);
    ThreadMarks marks = LOCAL_ONLY;
    if (!thread_marks(c, n, &marks) || f->unread_signature || !named_sources(c, f)) {
        return unknown_type();
    }
    if (has_read(c->checked, REFERENCES_READ)) {
        valid = held_sources(c, f) && valid;
    } else {
        leave_open(&c->checked->open_fns, f);
    }
    if (!valid || f->unread_signature) {
        return unknown_type();
    }
    return thread_type(c->arena, signature_type(c->arena, f, NULL), marks);
}
static void no_type_named(Checker *c, const Node *n) {
    if (n->kind == N_GENERIC) {
        takes_no_arguments(c, n);
    } else {
        not_a_type(c, n);
    }
}
static Type any_size_behind(Checker *c, const Node *n, TypeKind outer) {
    if (!n) {
        return unknown_type();
    }
    if (c->turn) {
        const Node *of = n->kind == N_GENERIC ? required(n, R_BASE) : n;
        const Node *root = of;
        while (root->kind == N_FIELD) {
            root = required(root, R_BASE);
        }
        if (turn_named(c, root)) {
            const Reflected found = read_reflected(c, of);
            if (found.kind == REFLECT_TYPE && of == n) {
                return found.owner;
            }
            if (found.kind != INVALID_REFLECTION) {
                no_type_named(c, n);
            }
            return unknown_type();
        }
    }
    if (n->kind == N_FN_TYPE || n->kind == N_EXTERN_FN_TYPE) {
        return function_type(c, n);
    }
    if (n->kind == N_DYN) {
        return dynamic_type(c, n, outer);
    }
    if (n->kind == N_TUPLE) {
        return tuple_type_name(c, n);
    }
    if (n->kind == N_UNIT) {
        return unit_type();
    }
    if (n->kind == N_ARRAY ||
        ((n->kind == N_NAME || (n->kind == N_GENERIC && required(n, R_BASE)->kind == N_NAME)) &&
         equals(spelling(c->syntax, n->first), "Array"))) {
        return read_array(c, n);
    }
    if (n->kind == N_PAREN) {
        return behind(c, required(n, R_INNER), outer);
    }
    if (n->kind == N_UNARY) {
        const Tag op = tag_of(n, R_OP);
        if (op == V_REF || op == V_REF_MUT || op == V_DEREF || op == V_DEREF_MUT) {
            const TypeKind kind = op == V_REF       ? SHARED_REF
                                  : op == V_REF_MUT ? MUT_REF
                                  : op == V_DEREF   ? RAW_PTR
                                                    : MUT_PTR;
            const Type target = behind(c, required(n, R_OPERAND), kind);
            return reference_to(c->arena, kind, target);
        }
    }
    if (n->kind == N_NAME) {
        const char *name = token_text(c->syntax, n->first);
        if (!strcmp(name, "Self")) {
            if (c->function && c->function->effect_owner) {
                check_error(c, n,
                            "an `impl` block of an effect has no `Self`: a function that takes one "
                            "is an operation, which the effect declares");
                return unknown_type();
            }
            if (c->function && c->function->owner.name) {
                return c->function->owner;
            }
            if (c->generics.count && c->generics.params[0]->node->kind == N_TRAIT) {
                return c->generics.args[0].type;
            }
            if (c->impl_unread) {
                return unknown_type();
            }
            const Function *within = c->function;
            while (within && within->enclosing) {
                within = within->enclosing;
            }
            check_error(c, n,
                        within && within->node && within->node->kind == N_ATTRIBUTE
                            ? "a marker is a value of its module, which has no `Self`: the type is "
                              "written itself"
                            : "`Self` is the type of an `impl` block, and this is in none");
            return unknown_type();
        }
        const Parameter *param = parameter_named(c->generics, name);
        if (param) {
            if (param->node->kind != N_TYPE_PARAM) {
                not_a_type(c, n);
                return unknown_type();
            }
            return c->generics.args[param->index].type;
        }
        const Type type = primitive(name);
        if (type.kind != UNKNOWN && !item_named(c->module, name)) {
            return type;
        }
    } else if (n->kind == N_STATED_TYPE) {
        stated_elsewhere(c, n);
        return unknown_type();
    } else if (n->kind != N_FIELD && n->kind != N_GENERIC) {
        not_a_type(c, n);
        return unknown_type();
    }
    const Node *base = n->kind == N_GENERIC ? required(n, R_BASE) : n;
    if (base->kind != N_NAME && base->kind != N_FIELD) {
        not_a_type(c, base);
        return unknown_type();
    }
    if (n->kind == N_GENERIC && base->kind == N_NAME) {
        const char *name = token_text(c->syntax, base->first);
        if (!strcmp(name, "Self") && (!c->function || !c->function->owner.name)) {
            return type_expression(c, base);
        }
        if (primitive(name).kind != UNKNOWN || !strcmp(name, "Self") ||
            parameter_named(c->generics, name)) {
            takes_no_arguments(c, n);
            return unknown_type();
        }
    }
    if (base->kind == N_FIELD) {
        const Node *root = base;
        while (root->kind == N_FIELD) {
            root = required(root, R_BASE);
        }
        if (root->kind == N_NAME) {
            const char *id = token_text(c->syntax, root->first);
            if (!strcmp(id, "Self")) {
                const Type owner = type_expression(c, root);
                return owner.kind == UNKNOWN ? unknown_type() : type_path(c, owner, base);
            }
            const Parameter *param = parameter_named(c->generics, id);
            if (param && param->node->kind == N_TYPE_PARAM) {
                Type formal = {.kind = TYPE_PARAM, .data.parameter = param, .name = param->name};
                Type selected = type_path(c, formal, base);
                Type actual = c->generics.args[param->index].type;
                return same_type(formal, actual) ? selected
                                                 : substitute(c->arena, c->generics, selected);
            }
            if (param) {
                not_a_type(c, root);
                return unknown_type();
            }
            if (read_path(c, root).kind == PATH_BODY) {
                no_module(c->syntax, required(base, R_BASE));
                return unknown_type();
            }
        }
    }
    if (base->kind == N_NAME && implicit_variant(spelling(c->syntax, base->first)) != LI_NONE) {
        no_type_named(c, n);
        return unknown_type();
    }
    const Item *item = item_at_path(c->module, base, read_module_path(c->module, base));
    if (!item) {
        return unknown_type();
    }
    if (type_name(item)) {
        check_exposure(c->module, base->last, c->exposure, item);
        return named_type(c, item, n);
    }
    if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
        check_exposure(c->module, base->last, c->exposure, item);
        return read_instance(c, item, n);
    }
    no_type_named(c, n);
    return unknown_type();
}
Type type_expression(Checker *c, const Node *n) {
    const bool indirect = c->indirect;
    c->indirect = true;
    const Type type = behind(c, n, UNKNOWN);
    c->indirect = indirect;
    if (!indirect) {
        read_held(c, type);
    }
    return type;
}
Type read_type(Checker *c, const Node *n) {
    const Type type = type_expression(c, n);
    if (unsized(type) && type.kind != FUNCTION_TYPE) {
        refuse_unsized(c, n, type);
        return unknown_type();
    }
    return type;
}

Type read_array(Checker *c, const Node *n) {
    if (n->kind == N_ARRAY) {
        const Node *element = child(n, R_ITEMS);
        if (!element || element->next) {
            not_a_type(c, n);
            return unknown_type();
        }
        const Type item = read_type(c, element);
        check_element(c, n, item);
        return slice_of(c->arena, item);
    }
    const Node *element = child_if_any(n, R_ARGS);
    if (!element || !element->next || element->next->next) {
        const size_t count = node_count(element);
        check_error(c, n,
                    COMBINE(c->arena,
                            "`Array` takes the type of its values and their number, as "
                            "`Array<u8, 64>`, and ",
                            numeral(c->arena, count), count == 1 ? " is written" : " are written"));
        return unknown_type();
    }
    // What it needs of its values is known with their number.
    const bool indirect = c->indirect;
    c->indirect = true;
    const Type item = read_type(c, element);
    c->indirect = indirect;
    check_element(c, element, item);
    const Node *sizes = unnamed_list(element->next);
    const size_t rank = sizes ? node_count(sizes) : 1;
    Argument *lengths = NEW(c->arena, Argument, rank);
    bool is_right = true, holds = true;
    const Node *size = sizes ? sizes : element->next;
    for (size_t i = 0; i < rank; ++i, size = size->next) {
        lengths[i] = (Argument){0};
        if (!read_generic_value(c, size, primitive("usize"), &lengths[i])) {
            is_right = false;
            holds = holds && lengths[i].type.kind != UNKNOWN;
        }
    }
    if (!is_right) {
        Type wrong = unknown_type();
        if (holds) {
            // However many it has, it holds values of its element.
            Type *held = NEW(c->arena, Type, 1);
            *held = item;
            wrong.data.element = held;
        }
        return wrong;
    }
    if (!c->collect && item.kind == UNKNOWN) {
        return item;
    }
    // The first is the outermost's.
    Type array = item;
    for (size_t i = rank; i--;) {
        array = array_of(c->arena, array, lengths[i]);
    }
    if (!indirect) {
        read_held(c, array);
    }
    return array;
}
