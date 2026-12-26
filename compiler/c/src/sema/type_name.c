#include "comptime.h"
#include <assert.h>
#include <string.h>

typedef struct {
    bool is_type;
    Constant *next;
} Head;

static Head name_head(const Item *item) {
    if (!item || !item->node) {
        return (Head){.is_type = true};
    }
    NodeKind kind = item->node->kind;
    if (kind == N_COMPTIME_LET) {
        return (Head){.next = item->value.constant};
    }
    return (Head){.is_type = kind != N_FILE && kind != N_FN};
}

static Head head(Module *module, const Node *n, const Checker *scope) {
    const Syntax *s = module->syntax;
    for (;;) {
        switch (n->kind) {
        case N_DYN:
        case N_FN_TYPE:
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
        case N_BRACKET:
            n = required(n, R_BASE);
            break;
        case N_NAME:
        case N_FIELD: {
            if (n->kind == N_FIELD && required(n, R_BASE)->kind != N_NAME) {
                return (Head){0};
            }
            const Text id = spelling(s, n->first);
            const char *name = copy_text(s->arena, id);
            if (scope) {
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
            const Item *item = item_named(module, name);
            if (n->kind == N_FIELD) {
                if (!item || !item->node || item->node->kind != N_FILE) {
                    return (Head){0};
                }
                item =
                    item_named(item->module, copy_text(s->arena, spelling(s, token_of(n, R_NAME))));
            } else if (implicit_variant(id) != LI_NONE) {
                return (Head){0};
            }
            return name_head(item);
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

Type named_type(Checker *c, const Item *item, const Node *at) {
    Constant *name = item->value.constant;
    item = name->item;
    assert(name->kind == TYPE_NAME);
    if (at->kind == N_BRACKET) {
        check_error(c, at, "this takes no generic arguments");
        return (Type){.name = "?"};
    }
    if (name->state == EVALUATING) {
        diagnose(item->module->syntax, (Problem){.span = item->at->span,
                                                 .text = combine(c->arena, "the type `", item->name,
                                                                 "` names needs itself")});
        return (Type){.name = "?"};
    }
    if (name->state == PENDING) {
        if (c->type_depth >= 256) {
            check_error(c, at, "this type names more than 256 other types in turn");
            return (Type){.name = "?"};
        }
        name->state = EVALUATING;
        Checker inner = {.checked = c->checked,
                         .arena = c->arena,
                         .module = item->module,
                         .syntax = item->module->syntax,
                         .type_depth = c->type_depth + 1,
                         .exposure = tag_of(item->node, R_VISIBILITY),
                         .kept = &name->names,
                         .reading_header = c->reading_header,
                         .indirect = true};
        name->type = type_expression(&inner, required(item->node, R_VALUE));
        // With no bound read yet, what an associated type is waits for who asks later.
        name->state = c->reading_header && name->names.associated ? PENDING : EVALUATED;
    }
    if (!taken_in_header(c, at, name->names)) {
        return (Type){.name = "?"};
    }
    Type type = name->type;
    Type element = type;
    while (element.kind == ARRAY_TYPE) {
        element = *element_of(element);
    }
    if (record_if_any(element) && named_record(element)->item && !c->indirect &&
        declared_type(c, named_record(element)->item, at).kind == UNKNOWN) {
        return (Type){.name = "?"};
    }
    return type;
}
