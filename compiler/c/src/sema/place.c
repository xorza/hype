#include "callable.h"
#include "check.h"
#include "inference.h"
#include "instance.h"

bool array_place(const Expr *value) {
    while (value->kind == PROJECT) {
        value = value->first;
    }
    return value->kind == INDEX || value->kind == SLICE;
}
bool behind_reference(const Expr *value) {
    while (value->kind == PROJECT || value->kind == INDEX || value->kind == SLICE) {
        value = value->first;
    }
    return value->kind == DEREF;
}

void moved_part(Checker *c, const Node *site, Type owner) {
    if (c->function->invalid_signature || incomplete_layout(owner)) {
        return;
    }
    check_error(
        c, site,
        combine(
            c->arena, "`", owner.name,
            "` has a destructor, which runs on the whole value, so no part of it is moved out"));
}
static const Binding *base_binding(const Expr *place) {
    while (place->kind == PROJECT) {
        place = place->first;
    }
    return place->kind == BINDING ? place->value.binding : NULL;
}
bool cannot_take(Checker *c, const Expr *place) {
    const Expr *base = place;
    while (base->kind == PROJECT) {
        base = base->first;
        if (has_destructor(base->type)) {
            moved_part(c, place->node, base->type);
            return true;
        }
    }
    if (base->kind != BINDING || !base->value.binding->guarded) {
        return false;
    }
    check_error(c, place->node,
                combine(c->arena, "a guard reads what its arm binds, and `",
                        base->value.binding->name,
                        "` is taken here: it is the arm's once the guard holds"));
    return true;
}
static Function *box_access(Checker *c, const Item *access, Expr *lent) {
    Function *f = access->value.function;
    signature(c->checked, f);
    if (f->arity != 1 || f->invalid_signature) {
        return NULL;
    }
    Generics args = fresh_arguments(c->arena, f->generics);
    infer(args, f->params[0].type, lent->type);
    if (!inferred(args)) {
        return NULL;
    }
    return function_instance(c->arena, f, args);
}
static Expr *mutable_box(Checker *c, Expr *call) {
    const Item *get = c->checked->lang.items[LI_BOX_GET];
    if (!get || call->kind != CALL || !call->value.callee ||
        call->value.callee->origin != get->value.function || !call->first ||
        call->first->kind != BORROW) {
        return NULL;
    }
    Expr *lent = call->first;
    Expr *base = lent->first;
    const Item *access = require_lang(c->syntax, &c->checked->lang, LI_BOX_GET_MUT,
                                      span_of(base->node), "the value of a `Box` is changed by");
    lent->type = reference_to(c->arena, MUT_REF, base->type);
    lent->value.reserved = true;
    Function *method = access ? box_access(c, access, lent) : NULL;
    call->value.callee = method;
    call->type = method ? method->result : (Type){.name = "?"};
    return base;
}
void changeable(Checker *c, Expr *place, Change change) {
    Expr *base = place;
    bool indirect = false;
    while (base->kind == PROJECT || base->kind == DEREF || base->kind == INDEX ||
           base->kind == SLICE) {
        if ((base->kind == PROJECT && !base->value.member) ||
            (base->kind == DEREF && base->first->type.kind == UNKNOWN)) {
            return;
        }
        if (base->kind == DEREF) {
            if (pointer(base->first->type)) {
                if (base->first->type.kind == RAW_PTR) {
                    check_error(
                        c, place->node,
                        "this is behind a `*T`, and only a `*mut T` changes what it points to");
                }
                return;
            }
            Expr *box = mutable_box(c, base->first);
            if (box) {
                base = box;
                change = BORROW_VALUE;
                continue;
            }
            Expr *index = mutable_index(c, base->first);
            if (index) {
                base = index;
                change = BORROW_VALUE;
                indirect = false;
                continue;
            }
            if (base->first->type.kind == SHARED_REF) {
                check_error(c, place->node,
                            "this is behind a `&`, and only a `&mut` changes what it refers to");
                return;
            }
            indirect = true;
        }
        base = base->first;
    }
    if (base->kind == BINDING && base->value.binding->guarded) {
        check_error(c, place->node,
                    combine(c->arena, "a guard reads what its arm binds, and `",
                            base->value.binding->name, "` is changed here"));
        return;
    }
    if (indirect || (base->type.kind == UNKNOWN && base->kind != CALL && base->kind != TUPLE &&
                     base->kind != BINDING && base->kind != BINARY)) {
        return;
    }
    if (base->named || base->kind == PARAM_VALUE) {
        const char *name = copy_text(c->arena, span_text(c->syntax, span_of(base->node)));
        const char *first = combine(c->arena, "`", name,
                                    "` is known at compile time and never changes: `mut copy = ");
        check_error(c, base->node, combine(c->arena, first, name, "` makes a value that does"));
        return;
    }
    if (base->kind != BINDING) {
        if (change == ASSIGN_VALUE) {
            check_error(c, place->node, "this cannot be assigned to");
        }
        return;
    }
    const Binding *b = base->value.binding;
    if (!b->mutable) {
        diagnose(c->syntax,
                 (Problem){.span = span_of(place->node),
                           .text = combine(c->arena, "`", b->name, "` is not declared `mut`"),
                           .note_file = &c->syntax->file,
                           .note_span = b->at->span,
                           .note = "declared here"});
    }
}
Expr *borrow(Checker *c, const Node *n, Expr *place, TypeKind kind) {
    if (kind == MUT_REF) {
        changeable(c, place, BORROW_VALUE);
    }
    return make_expr(c, n, BORROW, reference_to(c->arena, kind, place->type), place);
}
Expr *box_get(Checker *c, const Node *n, Expr *box) {
    const Item *get = c->checked->lang.items[LI_BOX_GET];
    if (!get) {
        return NULL;
    }
    Expr *lent = borrow(c, box->node, box, SHARED_REF);
    Function *method = box_access(c, get, lent);
    if (!method || !reference(method->result)) {
        return NULL;
    }
    Expr *value = make_expr(c, n, CALL, method->result, lent);
    value->value.callee = method;
    return value;
}
Expr *deref(Checker *c, const Node *n, Expr *value) {
    if (is_lang(value->type, LI_BOX)) {
        Expr *call = box_get(c, n, value);
        if (call) {
            value = call;
        }
    }
    Type type = value->type;
    if (pointer(type)) {
        if (!c->in_unsafe) {
            diagnose(
                c->syntax,
                (Problem){.span = n->first->span,
                          .text =
                              "what a pointer points to is read and written in an `unsafe` block"});
        }
        type = *element_of(type);
    } else if (reference(type)) {
        type = *element_of(type);
    } else if (type.kind != UNKNOWN) {
        check_error(
            c, value->node,
            combine(c->arena, "this operator does not take ", type_phrase(c->arena, type), ""));
        type = (Type){.kind = UNKNOWN, .name = "?"};
    }
    return make_expr(c, n, DEREF, type, value);
}
Expr *auto_deref(Checker *c, Expr *value) {
    while (reference(value->type)) {
        value = deref(c, value->node, value);
    }
    return value;
}
Expr *through_boxes(Checker *c, Expr *value) {
    value = auto_deref(c, value);
    for (size_t depth = 0; is_lang(value->type, LI_BOX); depth++) {
        if (depth == 256) {
            check_error(c, value->node, "more than 256 nested boxes");
            return make_expr(c, value->node, DEREF, (Type){.name = "?"}, value);
        }
        value = auto_deref(c, deref(c, value->node, value));
    }
    return value;
}
Expr *given(Checker *c, Expr *value, Type want, Expect expect) {
    const Type type = value->type;
    if (type.kind == MUT_REF && (is_place(value) || want.kind == SHARED_REF)) {
        Expr *place = deref(c, value->node, value);
        return borrow(c, value->node, place, want.kind == SHARED_REF ? SHARED_REF : MUT_REF);
    }
    if (!is_place(value)) {
        return value;
    }
    if (type.variable) {
        delay_use(c, expect == RETURNED ? GIVE_RESULT : GIVE_VALUE, value, want);
        return value;
    }
    if (copyable(type)) {
        return value;
    }
    if (type.kind == SLICE_TYPE) {
        check_error(c, value->node, "a slice is reached through a reference alone, as `&a[i..j]`");
    } else if (array_place(value)) {
        check_error(
            c, value->node,
            "this is a value of an array, and what is not copyable is not moved out of one");
    } else if (type.kind == STR_TYPE) {
        check_error(c, value->node,
                    "a `Str` is reached through a reference alone, as `&text[i..j]`");
    } else if (behind_reference(value)) {
        const Expr *base = value;
        while (base->kind == PROJECT) {
            base = base->first;
        }
        check_error(
            c, value->node,
            pointer(base->first->type)
                ? "this is behind a pointer, and what is not copyable is not moved out of one"
                : "this is behind a reference, and what is not copyable is not moved out of one");
    } else if (cannot_take(c, value)) {
        value->type = (Type){.kind = UNKNOWN, .name = "?"};
        return value;
    } else if (expect == RETURNED) {
        const Binding *held = base_binding(value);
        if (!held || held->function == c->function || by_value(c->function)) {
            return make_expr(c, value->node, TAKE, type, value);
        }
        moved_capture(c, value->node, held);
    } else if (is_closure(type)) {
        check_error(c, value->node,
                    "a closure is not copyable: `&` lends it, and `.move()` gives it away");
    } else {
        check_error(
            c, value->node,
            combine(c->arena, "`", type.name, "` is not copyable: `.move()` gives it away"));
    }
    value->type = (Type){.kind = UNKNOWN, .name = "?"};
    return value;
}
