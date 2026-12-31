#include "type_name.h"
#include "checker.h"
#include "context.h"
#include "generics.h"
#include "lang.h"
#include "path.h"
#include "record.h"
#include "sema/check/circle.h"
#include "sema/check/expr.h"
#include "sema/check/reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/named_values.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "type_read.h"
#include <assert.h>
#include <string.h>

typedef struct {
    bool is_type;
    Constant *next;
} Head;

static Head name_head(const Item *item) {
    if (!item) {
        return (Head){.is_type = true};
    }
    NodeKind kind = item->node->kind;
    if (kind == N_COMPTIME_LET) {
        return (Head){.next = item->value.constant};
    }
    return (Head){.is_type = kind != N_FILE && kind != N_FN && kind != N_EXTERN_LET};
}

static Head head(Module *module, const Node *n, const Checker *scope) {
    const Syntax *s = module->syntax;
    for (;;) {
        switch (n->kind) {
        case N_DYN:
        case N_FN_TYPE:
        case N_EXTERN_FN_TYPE:
            return (Head){.is_type = true};
        case N_PAREN:
            n = required(n, R_INNER);
            break;
        case N_UNARY: {
            Tag tag = tag_of(n, R_OP);
            if (tag == V_NEG || tag == V_NOT) {
                return (Head){0};
            }
            n = required(n, R_OPERAND);
            break;
        }
        case N_ARRAY:
            n = child(n, R_ITEMS);
            if (!n || n->next) {
                return (Head){0};
            }
            break;
        case N_TUPLE:
            n = child(n, R_FIELDS);
            if (!n || n->kind != N_LABELED) {
                return (Head){0};
            }
            n = required(n, R_VALUE);
            break;
        case N_GENERIC:
            n = required(n, R_BASE);
            break;
        case N_NAME:
        case N_FIELD: {
            if (n->kind == N_FIELD && required(n, R_BASE)->kind != N_NAME) {
                return (Head){0};
            }
            if (scope) {
                const char *name = token_text(s, n->first);
                const Turn *turn = turn_named(scope, n);
                if (turn) {
                    return (Head){.is_type = turn->value.kind == REFLECT_TYPE ||
                                             turn->value.kind == INVALID_REFLECTION};
                }
                for (Binding *b = scope->bindings; b; b = b->outer) {
                    if (!strcmp(name, b->name)) {
                        return (Head){0};
                    }
                }
                const Parameter *p = parameter_named(scope->generics, name);
                if (p) {
                    return (Head){.is_type = p->node->kind == N_TYPE_PARAM && n->kind == N_NAME};
                }
            }
            const ItemPath path = read_module_path(module, n);
            if (n->kind == N_FIELD ? !path.module
                                   : implicit_variant(spelling(s, n->first)) != LI_NONE) {
                return (Head){0};
            }
            return name_head(path.item);
        }
        default:
            return (Head){0};
        }
    }
}

static bool classify(Head first) {
    Constant *path = NULL;
    Head at = first;
    while (at.next && at.next->kind == UNCLASSIFIED) {
        Constant *one = at.next;
        const Item *item = one->item;
        one->kind = CLASSIFYING;
        one->previous = path;
        path = one;
        at = child(item->node, R_TY) ? (Head){0}
                                     : head(item->module, required(item->node, R_VALUE), NULL);
    }
    const bool result = at.next ? at.next->kind == TYPE_NAME : at.is_type;
    while (path) {
        path->kind = result ? TYPE_NAME : CONSTANT_VALUE;
        Constant *prev = path->previous;
        path->previous = NULL;
        path = prev;
    }
    return result;
}
bool type_name(const Item *item) {
    return item && item->node && item->node->kind == N_COMPTIME_LET && classify(name_head(item));
}
bool starts_type(Checker *c, const Node *n) {
    return classify(head(c->module, n, c));
}

bool declared_before(const Item *a, const Item *b) {
    return a->module == b->module ? a->at < b->at : a->module->index < b->module->index;
}
Type named_type(Checker *c, const Item *item, const Node *at) {
    Constant *name = item->value.constant;
    item = name->item;
    assert(name->kind == TYPE_NAME);
    if (at->kind == N_GENERIC) {
        // What it leaves out or names is nothing to what is wrong with how it is written.
        KeptNames names = {0}, *outer = c->kept;
        c->kept = &names;
        const Type type = named_type(c, name->item, required(at, R_BASE));
        c->kept = outer;
        if (type.kind != UNKNOWN || (names.associated && c->reading_header)) {
            refuse_generic(c, at, type);
        }
        return unknown_type();
    }
    KeptType *kept = &name->stands_for;
    if (kept->running) {
        see_name(c, kept);
        type_cycle(c->checked, kept->running);
        return unknown_type();
    }
    if (!kept->is_read) {
        kept->name = item->name;
        kept->module = item->module;
        kept->at = item->at->span;
        Checker inner = item_context(c->checked, item->module, (Generics){0},
                                     (Reading){.exposure = tag_of(item->node, R_VISIBILITY),
                                               .is_header = c->reading_header,
                                               .indirect = true});
        inner.type_depth = c->type_depth;
        inner.layout = c->layout;
        inner.kept = &kept->names;
        read_kept(&inner, kept, required(item->node, R_VALUE), type_expression);
    }
    see_name(c, kept);
    const Type type = settle_kept(c->checked, kept);
    if (!taken_in_header(c, at, type, kept->names)) {
        // An array of a wrong length holds its values all the same.
        return type.kind == UNKNOWN ? type : unknown_type();
    }
    if (!c->indirect) {
        read_held(c, type);
    }
    return type;
}
Type named_owner(Checker *c, const Item *item, const Node *at) {
    assert(item);
    const Type type = named_type(c, item, at);
    if (type.kind == STRUCT_TYPE || type.kind == ENUM_TYPE || type.kind == UNKNOWN ||
        type.kind == ARRAY_TYPE || type.kind == BOOLEAN || type.kind == CHARACTER ||
        type.kind == STR_TYPE || numeric(type)) {
        return type;
    }
    const char *prefix = combine(c->arena, "`", item->name, "` names `");
    check_error(c, at,
                combine(c->arena, prefix, type.name,
                        "`, which is no struct and no enum: a value of it is written with no name, "
                        "and it has no functions"));
    return unknown_type();
}
