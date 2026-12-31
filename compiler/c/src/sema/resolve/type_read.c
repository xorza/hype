#include "type_read.h"
#include "checker.h"
#include "generics.h"
#include "lang.h"
#include "path.h"
#include "record.h"
#include "scope.h"
#include "sema/check/array.h"
#include "sema/check/construct.h"
#include "sema/check/expr.h"
#include "sema/check/reflection.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/callable.h"
#include "sema/types/dynamic.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "stated_types.h"
#include "syntax/node.h"
#include "syntax/token.h"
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
                check_error(c, n, of == n ? "expected a type" : "this takes no generic arguments");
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
                check_error(c, n, "expected a type");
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
        check_error(c, n, "expected a type");
        return unknown_type();
    }
    const Node *base = n->kind == N_GENERIC ? required(n, R_BASE) : n;
    if (base->kind != N_NAME && base->kind != N_FIELD) {
        check_error(c, base, "expected a type");
        return unknown_type();
    }
    if (n->kind == N_GENERIC && base->kind == N_NAME) {
        const char *name = token_text(c->syntax, base->first);
        if (!strcmp(name, "Self") && (!c->function || !c->function->owner.name)) {
            return type_expression(c, base);
        }
        if (primitive(name).kind != UNKNOWN || !strcmp(name, "Self") ||
            parameter_named(c->generics, name)) {
            check_error(c, n, "this takes no generic arguments");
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
                check_error(c, root, "expected a type");
                return unknown_type();
            }
            if (read_path(c, root).kind == PATH_BODY) {
                no_module(c->syntax, required(base, R_BASE));
                return unknown_type();
            }
        }
    }
    if (base->kind == N_NAME && implicit_variant(spelling(c->syntax, base->first)) != LI_NONE) {
        check_error(c, n,
                    n->kind == N_GENERIC ? "this takes no generic arguments" : "expected a type");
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
    check_error(c, n, n->kind == N_GENERIC ? "this takes no generic arguments" : "expected a type");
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
