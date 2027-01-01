#include "before_dot.h"
#include "call.h"
#include "construct.h"
#include "reflection.h"
#include "sema/program/checked.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/member_constant.h"
#include "sema/resolve/names.h"
#include "sema/resolve/path.h"
#include "sema/resolve/record.h"
#include "sema/resolve/reflection.h"
#include "sema/resolve/refusals.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/type_read.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

bool refuse_arguments(Checker *c, const Node *n) {
    if (required(n, R_CALLEE)->kind != N_GENERIC) {
        return false;
    }
    takes_no_arguments(c, required(n, R_CALLEE));
    return true;
}
static void names_nothing(Checker *c, const Node *base) {
    const char *written = copy_text(c->arena, span_text(c->syntax, span_of(base)));
    check_error(c, base,
                COMBINE(c->arena, "`", written,
                        "` has nothing that is named after it, as a module, a struct, an enum, a "
                        "trait or an effect has"));
}
static BeforeDot of_type(Type type) {
    return (BeforeDot){.kind = type.kind == UNKNOWN ? WRONG_BEFORE : TYPE_BEFORE, .type = type};
}
// Whether the type `owner` has a function or a constant `member` of its own that may be meant here,
// whose arguments the call then states. Where not, a trait may give one.
static bool means_own(const Checker *c, Type owner, const char *member) {
    const Function *own = associated_item(c->checked, owner, member);
    return own && visible_from(c->module, own->module, own->node) && suits(c, own);
}
static BeforeDot of_record(Checker *c, const Node *n, const Node *base, const Item *item,
                           const char *member) {
    const Type owner = declared_type(c, item);
    if (owner.kind == ENUM_TYPE && variant_named(record_of(owner), member) &&
        refuse_arguments(c, n)) {
        return (BeforeDot){.kind = WRONG_BEFORE};
    }
    if (owner.kind != UNKNOWN && !means_own(c, owner, member)) {
        return of_type(infer_instance(c, base, item->value.record));
    }
    return of_type(owner);
}
static BeforeDot of_item(Checker *c, const Node *n, const Node *base, const Item *item,
                         const char *member) {
    switch (item->node->kind) {
    case N_FN:
        return (BeforeDot){.kind = VALUE_BEFORE};
    case N_EFFECT_SET:
        names_nothing(c, base);
        return (BeforeDot){.kind = WRONG_BEFORE};
    case N_EFFECT:
        if (base->kind == N_GENERIC) {
            takes_no_arguments(c, n);
            return (BeforeDot){.kind = WRONG_BEFORE};
        }
        return (BeforeDot){.kind = EFFECT_BEFORE, .item = item};
    case N_TRAIT:
        return (BeforeDot){.kind = TRAIT_BEFORE, .item = item};
    case N_STRUCT:
    case N_ENUM:
        return of_record(c, n, base, item, member);
    default:
        return type_name(item) ? of_type(named_owner(c, item, base))
                               : (BeforeDot){.kind = VALUE_BEFORE};
    }
}
// Of `Array`, whose arguments the call states where a function of its own is named after it.
static BeforeDot of_array(Checker *c, const Node *base, const char *member) {
    const Type open = {.kind = ARRAY_TYPE, .name = "Array"};
    const bool is_own = base->kind != N_GENERIC && means_own(c, open, member);
    return of_type(is_own ? open : read_array(c, base));
}
static BeforeDot of_self(Checker *c, const Node *base) {
    const Type owner = c->function->owner;
    if (!owner.name) {
        (void)type_expression(c, base);
        return (BeforeDot){.kind = WRONG_BEFORE};
    }
    if (!record_if_any(owner) && !c->function->trait && !c->function->implementation) {
        self_is_no_struct(c, base, owner);
        return (BeforeDot){.kind = WRONG_BEFORE};
    }
    return of_type(owner);
}
BeforeDot before_dot(Checker *c, const Node *n, const Node *callee) {
    const Node *base = required(callee, R_BASE);
    const char *member = token_text(c->syntax, token_of(callee, R_NAME));
    const Node *root = base->kind == N_GENERIC ? required(base, R_BASE) : base;
    const ItemPath path = read_path(c, root);
    if ((path.item || path.module) && !item_at_path(c->module, root, path)) {
        return (BeforeDot){.kind = WRONG_BEFORE};
    }
    const Turn *turn = turn_named(c, base);
    if (turn && turn->value.kind == INVALID_REFLECTION) {
        return (BeforeDot){.kind = WRONG_BEFORE};
    }
    if (turn) {
        const Type type = reflected_type(c, base);
        if (type.kind != UNKNOWN) {
            return of_type(type);
        }
    }
    if (path.kind == PATH_MODULE && root == base) {
        return (BeforeDot){.kind = MODULE_BEFORE};
    }
    if (path.item) {
        return of_item(c, n, base, path.item, member);
    }
    if (root->kind != N_NAME) {
        return (BeforeDot){.kind = VALUE_BEFORE};
    }
    const char *name = token_text(c->syntax, root->first);
    if (!strcmp(name, "Array")) {
        return of_array(c, base, member);
    }
    const bool is_declared = path.kind == PATH_BODY;
    if (!is_declared && !strcmp(name, "Never") && root == base) {
        names_nothing(c, base);
        return (BeforeDot){.kind = WRONG_BEFORE};
    }
    const Type built_in = is_declared ? unknown_type() : primitive(name);
    if (built_in.kind != UNKNOWN && root != base) {
        takes_no_arguments(c, base);
        return (BeforeDot){.kind = WRONG_BEFORE};
    }
    if (built_in.kind != UNKNOWN) {
        return of_type(built_in);
    }
    if (root != base || local_binding(c, name)) {
        return (BeforeDot){.kind = VALUE_BEFORE};
    }
    if (!strcmp(name, "Self")) {
        return of_self(c, base);
    }
    const Parameter *p = parameter_named(c->generics, name);
    return p && p->node->kind == N_TYPE_PARAM ? of_type(c->generics.args[p->index].type)
                                              : (BeforeDot){.kind = VALUE_BEFORE};
}
