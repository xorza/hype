#include "inference.h"
#include "sema/drive/check.h"
#include "sema/types/callable.h"
#include "sema/types/instance.h"
#include <assert.h>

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
// Whether what a reference or a pointer leads to, which `value` is or is in, is behind a pointer.
bool behind_pointer(const Expr *value) {
    assert(behind_reference(value));
    while (value->kind != DEREF) {
        value = value->first;
    }
    return pointer(value->first->type);
}

void moved_part(Checker *c, const Node *site, Type owner) {
    if (c->function->invalid_signature || incomplete_layout(owner)) {
        return;
    }
    DestroyedMove *move = NEW(c->arena, DestroyedMove, 1);
    *move = (DestroyedMove){.at = site, .owner = owner, .next = c->function->destroyed_moves};
    c->function->destroyed_moves = move;
}
const Binding *base_binding(const Expr *place) {
    while (place->kind == PROJECT) {
        place = place->first;
    }
    return place->kind == BINDING ? place->value.binding : NULL;
}
bool cannot_take(Checker *c, const Expr *place) {
    const Expr *base = place, *destroyed = NULL;
    while (base->kind == PROJECT) {
        base = base->first;
        if (has_destructor(base->type)) {
            destroyed = base;
        }
    }
    if (destroyed) {
        moved_part(c, place->node, destroyed->type);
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
    call->lends_place = true;
    call->type = method ? method->result : unknown_type();
    return base;
}
// Whether what is wrong with an expression of the kind leaves how it is changed known: a value of
// its own is no place, whatever it is made of.
static bool changed_by_none(ExprKind kind) {
    return kind == CALL || kind == TUPLE || kind == ARRAY || kind == BORROW || kind == BINARY ||
           kind == UNARY || kind == BINDING;
}
void changeable(Checker *c, Expr *place, Change change) {
    Expr *base = place;
    bool indirect = false;
    while (base->kind == PROJECT || base->kind == DEREF || base->kind == INDEX ||
           base->kind == SLICE) {
        if (base->kind == PROJECT && !base->value.member) {
            return;
        }
        // What is no value of an array is told of, and says nothing of what it is written after.
        if ((base->kind == INDEX || base->kind == SLICE) && base->type.kind == UNKNOWN) {
            return;
        }
        if (base->kind == DEREF) {
            Expr *index = mutable_index(c, base->first);
            if (index) {
                base = index;
                if (change != RUN_CLOSURE) {
                    change = BORROW_VALUE;
                }
                indirect = false;
                continue;
            }
            if (base->first->type.kind == UNKNOWN) {
                return;
            }
            if (pointer(base->first->type)) {
                if (base->first->type.kind == RAW_PTR && base->first->kind == CALL &&
                    base->first->value.callee &&
                    base->first->value.callee->node->kind == N_EXTERN_LET) {
                    const Function *variable = base->first->value.callee;
                    diagnose(c->syntax,
                             (Problem){.span = span_of(base->node),
                                       .text = "a variable of a library that is written is "
                                               "declared `mut`, and not `let`",
                                       .note = "declared here",
                                       .note_file = &variable->module->syntax->file,
                                       .note_span = token_of(variable->node, R_NAME)->span});
                } else if (base->first->type.kind == RAW_PTR) {
                    check_error(
                        c, place->node,
                        "this is behind a `*T`, and only a `*mut T` changes what it points to");
                }
                return;
            }
            Expr *box = mutable_box(c, base->first);
            if (box) {
                base = box;
                if (change != RUN_CLOSURE) {
                    change = BORROW_VALUE;
                }
                continue;
            }
            if (base->first->type.kind == SHARED_REF) {
                check_error(
                    c, place->node,
                    change == RUN_CLOSURE
                        ? "an `async` closure runs one call at a time, so it is called by value, "
                          "through a `&mut` or in a `Box`, and never through a `&`"
                        : "this is behind a `&`, and only a `&mut` changes what it refers to");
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
    if (indirect || (base->type.kind == UNKNOWN && !changed_by_none(base->kind))) {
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
    if (!b->mutable && change != RUN_CLOSURE) {
        diagnose(c->syntax,
                 (Problem){.span = span_of(place->node),
                           .text = combine(c->arena, "`", b->name, "` is not declared `mut`"),
                           .note_file = &c->syntax->file,
                           .note_span = b->at->span,
                           .note = "declared here"});
    }
}
void dyn_value(Checker *c, const Node *at, Type object) {
    check_error(c, at,
                combine(c->arena, "`", object.name,
                        "` is reached through a reference alone, and a function that takes `self` "
                        "by value is not called through one"));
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
        // No place, so that what is around it changes nothing.
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    if (incomplete_layout(type)) {
        c->function->invalid = true;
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
    // A type nests `TYPE_DEPTH_LIMIT` deep at most.
    while (is_lang(value->type, LI_BOX)) {
        value = auto_deref(c, deref(c, value->node, value));
    }
    return value;
}
// Whether `value`, a place of the body, is of what the closure being checked captures and may not
// give away, which is told.
static bool cannot_give_captured(Checker *c, const Expr *value) {
    const Binding *held = base_binding(value);
    return held && held->function != c->function && cannot_give(c, value->node, held);
}
void lent_alone(Checker *c, const Node *n, Type type) {
    assert(type.kind == SLICE_TYPE || type.kind == STR_TYPE);
    check_error(c, n,
                type.kind == STR_TYPE
                    ? "a `Str` is reached through a reference alone, as `&text[i..j]`"
                    : "a slice is reached through a reference alone, as `&a[i..j]`");
}
Expr *given(Checker *c, Expr *value, Type want, Expect expect) {
    const Type type = resolve_type(c->arena, value->type);
    if (type.kind == MUT_REF && (is_place(value) || want.kind == SHARED_REF)) {
        Expr *place = deref(c, value->node, value);
        return borrow(c, value->node, place, want.kind == SHARED_REF ? SHARED_REF : MUT_REF);
    }
    if (!is_place(value)) {
        return value;
    }
    if (type.open && !never_copied(type)) {
        delay_use(c, expect == RETURNED ? GIVE_RESULT : GIVE_VALUE, value, want);
        return value;
    }
    if (copyable(type)) {
        return value;
    }
    if (type.kind == SLICE_TYPE || type.kind == STR_TYPE) {
        lent_alone(c, value->node, type);
    } else if (array_place(value)) {
        check_error(
            c, value->node,
            "this is a value of an array, and what is not copyable is not moved out of one");
    } else if (type.kind == DYN_TYPE) {
        dyn_value(c, value->node, type);
    } else if (behind_reference(value)) {
        check_error(
            c, value->node,
            behind_pointer(value)
                ? "this is behind a pointer, and what is not copyable is not moved out of one"
                : "this is behind a reference, and what is not copyable is not moved out of one");
    } else if (cannot_take(c, value) || cannot_give_captured(c, value)) {
        value->type = (Type){.kind = UNKNOWN, .name = "?"};
        return value;
    } else if (expect == RETURNED) {
        return make_expr(c, value->node, TAKE, type, value);
    } else if (is_closure(type)) {
        check_error(c, value->node,
                    "a closure is not copyable: `&` lends it, and `.move()` gives it away");
    } else {
        check_error(
            c, value->node,
            combine(c->arena, "`", type.name, "` is not copyable: `.move()` gives it away"));
    }
    // What it leaves open its place may have stated.
    abandon_inference(type);
    value->type = (Type){.kind = UNKNOWN, .name = "?"};
    return value;
}
