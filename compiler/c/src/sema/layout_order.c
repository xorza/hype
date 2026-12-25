#include "layout_order.h"
#include "comptime.h"
#include <assert.h>

struct LayoutNeed {
    const Item *item;
    const Node *arguments;
    LayoutNeed *next;
};

static LayoutNeed **require_layout(const Item *owner, const Node *n, LayoutNeed **tail);

static LayoutNeed **argument_layouts(const Item *owner, Generics g, const Node *arg,
                                     LayoutNeed **tail) {
    for (size_t i = 0; arg && i < g.count; ++i, arg = arg->next) {
        if (g.params[i]->node->kind == N_TYPE_PARAM && !g.params[i]->indirect) {
            tail = require_layout(owner, arg, tail);
        }
    }
    return tail;
}

// Only order declarations here. Reading the field checks the path, its visibility and its
// arguments.
static const Item *field_item(const Item *owner, const Node *base) {
    if (base->kind != N_NAME && (base->kind != N_FIELD || required(base, R_BASE)->kind != N_NAME)) {
        return NULL;
    }
    Syntax *s = &owner->module->syntax;
    const ArenaMark mark = arena_mark(s->arena);
    const char *name = copy_text(s->arena, spelling(s, base->first));
    Record *record = owner->node->kind == N_COMPTIME_LET ? NULL : owner->value.record;
    const Parameter *param = record ? parameter_named(record->generics, name) : NULL;
    if (param && record->state == ORDERING_LAYOUT && base->kind == N_NAME) {
        record->generics.params[param->index]->indirect = false;
    }
    const Item *item = param ? NULL : item_named(owner->module, name);
    if (base->kind == N_FIELD) {
        if (item && item->node && item->node->kind == N_FILE) {
            const char *member = copy_text(s->arena, spelling(s, token_of(base, R_NAME)));
            item = item_named(item->module, member);
        } else {
            item = NULL;
        }
    }
    arena_rewind(s->arena, mark);
    return item && item->node ? item : NULL;
}
static LayoutNeed **require_layout(const Item *owner, const Node *n, LayoutNeed **tail) {
    while (n->kind == N_PAREN) {
        n = required(n, R_INNER);
    }
    if (n->kind == N_TUPLE) {
        for (const Node *field = child(n, R_FIELDS); field; field = field->next) {
            if (field->kind == N_LABELED) {
                tail = require_layout(owner, required(field, R_VALUE), tail);
            }
        }
        return tail;
    }
    const Node *base = n->kind == N_BRACKET ? required(n, R_BASE) : n;
    const Node *args = n->kind == N_BRACKET ? child(n, R_ARGS) : NULL;
    Syntax *s = &owner->module->syntax;
    if (args && base->kind == N_NAME && equals(spelling(s, base->first), "Array")) {
        return require_layout(owner, args, tail);
    }
    const Item *item = field_item(owner, base);
    if (!item) {
        return tail;
    }
    if (item->node->kind == N_STRUCT || item->node->kind == N_ENUM) {
        Record *record = item->value.record;
        if (record->state == READING) {
            return tail;
        }
        if (record->state == COMPLETE || record->state == LAYOUT_ORDERED) {
            return argument_layouts(owner, record->generics, args, tail);
        }
    } else if (!type_name(item) || item->value.constant->layout_ordered ||
               (owner->node->kind != N_COMPTIME_LET &&
                owner->value.record->state != ORDERING_LAYOUT)) {
        return tail;
    }
    LayoutNeed *need = NEW(s->arena, LayoutNeed, 1);
    *need = (LayoutNeed){.item = item, .arguments = args};
    *tail = need;
    return &need->next;
}
static void follow_arguments(const Item *owner, LayoutNeed **next) {
    LayoutNeed *need = *next;
    const Generics g = need->item->value.record->generics;
    LayoutNeed **tail = argument_layouts(owner, g, need->arguments, next);
    *tail = need->next;
}

typedef struct LayoutVisit LayoutVisit;
struct LayoutVisit {
    LayoutVisit *parent;
    const Item *item;
    LayoutNeed *fields;
};
static LayoutNeed **held_fields(const Item *owner, const Node *fields, LayoutNeed **tail) {
    for (const Node *f = fields; f; f = f->next) {
        if (f->kind == N_FIELD_DECL) {
            tail = require_layout(owner, required(f, R_TY), tail);
        }
    }
    return tail;
}
static LayoutVisit *visit_layout(Arena *arena, const Item *item, LayoutVisit *parent) {
    LayoutVisit *visit = NEW(arena, LayoutVisit, 1);
    *visit = (LayoutVisit){.parent = parent, .item = item};
    const Node *n = item->node;
    if (n->kind == N_COMPTIME_LET) {
        item->value.constant->layout_ordered = true;
        (void)require_layout(item, required(n, R_VALUE), &visit->fields);
        return visit;
    }
    Record *record = item->value.record;
    record->state = ORDERING_LAYOUT;
    const Generics g = record->generics;
    for (size_t i = 0; i < g.count; ++i) {
        g.params[i]->indirect = true;
    }
    if (n->kind == N_ENUM) {
        LayoutNeed **tail = &visit->fields;
        for (const Node *v = child(n, R_VARIANTS); v; v = v->next) {
            tail = held_fields(item, child(v, R_FIELDS), tail);
        }
    } else {
        (void)held_fields(item, child(n, R_MEMBERS), &visit->fields);
    }
    return visit;
}
typedef struct {
    Record **records;
    size_t count, capacity;
} LayoutOrder;
static void ordered(LayoutOrder *order, Record *record) {
    assert(order->count < order->capacity);
    record->state = LAYOUT_ORDERED;
    order->records[order->count++] = record;
}
static void order_layout(Arena *arena, const Item *root, LayoutOrder *order) {
    LayoutVisit *top = visit_layout(arena, root, NULL);
    while (top) {
        const Item *owner = top->item;
        LayoutNeed *need = top->fields;
        if (!need) {
            if (owner->node->kind != N_COMPTIME_LET &&
                owner->value.record->state == ORDERING_LAYOUT) {
                ordered(order, owner->value.record);
            }
            top = top->parent;
        } else if (need->item->node->kind == N_COMPTIME_LET) {
            top->fields = need->next;
            if (!need->item->value.constant->layout_ordered) {
                top = visit_layout(arena, need->item, top);
            }
        } else if (need->item->value.record->state == UNREAD) {
            top = visit_layout(arena, need->item, top);
        } else {
            // Start a cycle at its original declaration so the last edge is diagnosed.
            if (need->item->value.record->state == ORDERING_LAYOUT) {
                ordered(order, need->item->value.record);
            }
            follow_arguments(owner, &top->fields);
        }
    }
}
// As in the reference's nest, each concrete layout follows those held by value.
// A generic's own field constants wait until the first instance needs them.
void concrete_layouts(Checker *c, size_t records) {
    LayoutOrder order = {.records = (Record **)NEW(c->arena, Record *, records),
                         .capacity = records};
    const ArenaMark mark = arena_mark(c->arena);
    for (Package *p = c->checked->program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            for (Item *item = m->scope->first; item; item = item->next) {
                if ((item->node->kind == N_STRUCT || item->node->kind == N_ENUM) &&
                    item->value.record->state == UNREAD) {
                    order_layout(c->arena, item, &order);
                }
            }
        }
    }
    arena_rewind(c->arena, mark);
    for (size_t i = 0; i < order.count; ++i) {
        Record *r = order.records[i];
        r->state = UNREAD;
        for (size_t j = 0; j < r->generics.count; ++j) {
            r->generics.params[j]->indirect = false;
        }
    }
    for (size_t i = 0; i < order.count; ++i) {
        const Record *r = order.records[i];
        if (!r->generics.count) {
            (void)declared_type(c, r->item, r->item->node);
        }
    }
}

static void settle_argument(Checker *c, const Node *arg) {
    if (arg->kind != N_NAME && arg->kind != N_FIELD) {
        return;
    }
    const Item *item = field_item(c->layout->item, arg);
    if (!item && arg->kind == N_FIELD) {
        const Node *base = required(arg, R_BASE);
        const Item *owner = field_item(c->layout->item, base);
        if (owner && (owner->node->kind == N_STRUCT || owner->node->kind == N_ENUM)) {
            item = qualified_constant(c, arg);
        }
    }
    if (item && item->node->kind == N_COMPTIME_LET && !type_name(item)) {
        const Constant *value = item->value.constant;
        if (value->state == PENDING && (!value->function || !value->function->generics.count)) {
            compute_item(c, item, arg);
        }
    }
}
// A field's own value arguments precede any constants the generic layout needs.
static void field_values(Checker *c, const Node *n) {
    if (n->kind == N_NAME || n->kind == N_FIELD) {
        const Item *alias = field_item(c->layout->item, n);
        if (type_name(alias) && alias->value.constant->state == PENDING) {
            Checker inner = *c;
            inner.indirect = true;
            (void)named_type(&inner, alias, n);
        }
        return;
    }
    if (n->kind == N_BRACKET) {
        const Node *base = required(n, R_BASE);
        const Node *arg = child(n, R_ARGS);
        if (base->kind == N_NAME && equals(spelling(c->syntax, base->first), "Array")) {
            if (arg && arg->next && !arg->next->next) {
                field_values(c, arg);
                settle_argument(c, arg->next);
            }
            return;
        }
        const Item *item = field_item(c->layout->item, base);
        if (item && (item->node->kind == N_STRUCT || item->node->kind == N_ENUM)) {
            const Generics g = item->value.record->generics;
            for (size_t i = 0; arg && i < g.count; arg = arg->next, ++i) {
                if (g.params[i]->node->kind == N_TYPE_PARAM) {
                    field_values(c, arg);
                } else {
                    settle_argument(c, arg);
                }
            }
        }
        return;
    }
    for (size_t i = 0; i < n->count; ++i) {
        const Field *field = &n->fields[i];
        if (field->kind == CHILD || field->kind == LIST) {
            for (const Node *part = field->value.node; part; part = part->next) {
                field_values(c, part);
            }
        }
    }
}
LayoutNeed *field_layouts(Checker *c) {
    LayoutNeed *first = NULL;
    (void)require_layout(c->layout->item, c->field, &first);
    if (first) {
        field_values(c, c->field);
    }
    return first;
}
Record *next_layout(const Record *owner, LayoutNeed **next) {
    while (*next) {
        Record *record = (*next)->item->value.record;
        if (record->state == UNREAD) {
            return record;
        }
        // Only the fields of the generic declaration say which arguments it holds by value.
        follow_arguments(owner->item, next);
    }
    return NULL;
}
