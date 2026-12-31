#include "comptime.h"
#include "base/arena.h"
#include "expect.h"
#include "expr.h"
#include "inference.h"
#include "match.h"
#include "reflection.h"
#include "sema/drive/compute.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/reflected.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/circle.h"
#include "sema/resolve/constant.h"
#include "sema/resolve/generics.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/member_constant.h"
#include "sema/resolve/names.h"
#include "sema/resolve/path.h"
#include "sema/resolve/record.h"
#include "sema/resolve/reflection.h"
#include "sema/resolve/refusals.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/type_read.h"
#include "sema/resolve/warnings.h"
#include "sema/types/instance.h"
#include "sema/types/solve.h"
#include "sema/types/type.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "statement.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

// The constant that `n` names, also one that the module may not. Tells nothing.
static const Item *constant_item(const Checker *c, const Node *n) {
    const Item *item = read_path(c, n).item;
    return item && item->node->kind == N_COMPTIME_LET && !type_name(item) ? item : NULL;
}
void collect_defaults(Checked *checked, Record *record) {
    if (record->invalid_fields) {
        for (const Item *item = record->defaults; item; item = item->next) {
            Constant *value = item->value.constant;
            value->function->invalid = true;
            value->state = EVALUATED;
        }
        return;
    }
    for (size_t i = 0; i < record->count; i++) {
        const Member *field = &record->members[i];
        if (field->fallback) {
            collect_constant(checked, field->fallback->item);
            Function *f = field->fallback->function;
            f->generics = record->generics;
            f->owner = (Type){.kind = STRUCT_TYPE, .data.record = record, .name = record->name};
            f->result = field->type;
        }
    }
}
void note_callee(const Checked *checked, Arena *arena, Function *f) {
    Computing *computing = checked->computing;
    if (computing && computing->own_body) {
        Callee *callee = NEW(arena, Callee, 1);
        *callee = (Callee){.function = f, .next = computing->callees};
        computing->callees = callee;
    }
}
bool prepare_arguments(Checker *c, Generics g) {
    for (size_t i = 0; i < g.count; ++i) {
        read_held(c, g.args[i].type);
    }
    return !c->function->invalid && valid_instance_arguments(g);
}

bool standalone_constant(const Function *f) {
    return f->constant && !f->arity;
}
// Whether the library tells of an `error` that the function of a `comptime` value returns, which
// stands at `ret`.
static bool error_is_shown(Checker *c, const Node *ret, Type error) {
    static const char returns[] = "the error a `comptime` value's function returns is printed";
    const char *why = COMBINE(c->arena, returns, " by");
    const Span at = span_of(ret);
    const Item *show = require_lang(c->syntax, &c->checked->lang, LI_SHOW, at, why);
    if (!show || !require_lang(c->syntax, &c->checked->lang, LI_COMPTIME_FAILED, at, why)) {
        return false;
    }
    const Bound goal = goal_for(c->arena, show->value.trait, error);
    if (error.kind != UNKNOWN && select_impl(c->arena, &goal).kind == MISSING) {
        check_error(c, ret,
                    COMBINE(c->arena, returns, ", and `", error.name, "` has no impl of `Show`"));
        return false;
    }
    return true;
}
static bool heap_function(Checker *c, const Node *fn, const Node *stated) {
    const Node *shape = required(fn, R_SIGNATURE);
    const Node *param = child(shape, R_PARAMS);
    const Node *more = param ? param->next : NULL;
    if (!more) {
        more = child(shape, R_FROM);
    }
    if (!more) {
        more = child(shape, R_EFFECTS);
    }
    if (!more) {
        more = child(shape, R_MARKS);
    }
    if (!more) {
        more = stated;
    }
    if (!more && tag_of(shape, R_ASYNCNESS) == V_ASYNC) {
        more = shape;
    }
    if (!more && (!param || param->kind != N_PARAM)) {
        more = param ? param : shape;
    }
    Type heap = unknown_type();
    if (!more) {
        heap = read_type(c, required(param, R_TY));
        if (heap.kind != UNKNOWN && !is_lang(heap, LI_HEAP)) {
            more = param;
        }
    }
    if (more) {
        check_error(
            c, more,
            "the function of a `comptime` value is `fn(heap: Heap) -> T { }`, with nothing else");
        return false;
    }
    Function *f = c->function;
    f->params = bind_name(c, token_of(param, R_NAME), heap);
    f->params->slot = 1;
    f->params->mutable = tag_of(param, R_MUTABILITY) == V_MUTABLE;
    f->arity = 1;
    const Node *ret = child(shape, R_RET);
    f->result = ret ? read_type(c, ret) : unit_type();
    return !is_fallible(f) || error_is_shown(c, ret, record_of(f->result)->members[1].type);
}
// The condition `n` of a `comptime if`, as the body of the constant being checked: whether it
// holds, or what it finds for the name that the constant is of.
static Expr *condition_body(Checker *c, const Node *n) {
    Constant *constant = c->function->constant;
    Binding *outer = c->bindings;
    Expr *holds = check_condition(c, n, true);
    Binding *found = c->bindings;
    c->bindings = outer;
    for (Binding *b = found; b != outer; b = b->outer) {
        // It is read in the branch, as a constant.
        b->usage = READ_NAME;
        if (b->payload) {
            // It is no value.
            unread_name(c, b);
        }
    }
    if (!constant->finds) {
        constant->found = found == outer ? NULL : found;
        return holds;
    }
    Binding *b = found;
    while (b->at != constant->finds) {
        b = b->outer;
        assert(b != outer);
    }
    Expr *read = make_expr(c, n, BINDING, b->type, NULL);
    read->value.binding = b;
    holds->next = copyable(b->type) ? read : make_expr(c, n, TAKE, b->type, read);
    // It holds, or nothing would ask for the name.
    Expr *nothing = make_expr(c, n, BLOCK, unit_type(), NULL);
    holds->next->next = make_expr(c, n, LOOP, primitive("Never"), nothing);
    return make_expr(c, n, IF, b->type, holds);
}
void check_value(Checker *c) {
    BodyCheck state = {0};
    c->body = &state;
    Function *f = c->function;
    Constant *constant = f->constant;
    const Node *n = f->node->kind == N_COMPTIME ? required(f->node, R_INNER) : f->node;
    const size_t before = c->syntax->problems.error_count;
    const Node *value = n;
    if (n->kind == N_FIELD_DECL) {
        value = required(n, R_DEFAULT);
    } else if (n->kind == N_IF || n->kind == N_WHEN) {
        value = required(n, R_CONDITION);
        if (!constant->finds) {
            f->result = primitive("bool");
        }
    } else if (n->kind == N_MATCH) {
        c->picking = n;
        f->result = primitive("usize");
    } else {
        value = required(n, R_VALUE);
        const Node *type = child_if_any(n, R_TY);
        if (value->kind == N_COMPTIME_FN) {
            c->exposure = exposed_by(c->module, n, exposure_of_member(f));
            if (!heap_function(c, value, type)) {
                f->invalid = true;
                return;
            }
            c->exposure = V_PRIVATE;
            value = required(value, R_BODY);
        } else if (type) {
            c->exposure = exposed_by(c->module, n, exposure_of_member(f));
            f->result = read_type(c, type);
            c->exposure = V_PRIVATE;
        } else if (n->kind == N_COMPTIME_CHECK) {
            f->result = unit_type();
        }
    }
    if (f->generics.count && !f->origin && reflects(c, value)) {
        f->reflecting = true;
        if (f->result.kind == UNKNOWN) {
            diagnose(c->syntax,
                     (Problem){.span = constant->item->at->span,
                               .text = "this asks what a parameter of its `impl` block is, so it "
                                       "states its type: `comptime NAME: usize = …`"});
            f->invalid = true;
        }
        return;
    }
    Expect expect = expects(f->result, standalone_constant(f)   ? GIVEN
                                       : f->result.kind == UNIT ? DISCARD
                                                                : RETURNED);
    if ((before != c->syntax->problems.error_count && holds_error(f->result, 0)) ||
        (n->kind == N_FIELD_DECL && f->result.kind == UNKNOWN)) {
        expect.use = PLACE;
        expect.state = MISPLACED;
    }
    f->body = n->kind == N_IF ? condition_body(c, value) : check_as(c, value, expect);
    bool is_whole = settle_body(c);
    if (constant->setting) {
        const OptionSetting *setting = constant->setting;
        BodyCheck own = {0};
        Checker from = *c;
        from.body = &own;
        from.syntax = setting->syntax;
        const size_t errors = from.syntax->problems.error_count;
        const Type declared = f->body->type;
        const bool is_known = is_whole && before == c->syntax->problems.error_count;
        const Expect stated = {.want = declared,
                               .use = is_known ? GIVEN : PLACE,
                               .state = is_known ? SOUND : MISPLACED};
        Expr *set = check_as(&from, required(setting->field, R_VALUE), stated);
        is_whole = settle_body(&from) && is_whole;
        if (errors != from.syntax->problems.error_count || set->kind != LITERAL) {
            f->invalid = true;
        } else {
            set->node = value;
            f->body = set;
        }
    }
    if (f->result.kind == UNKNOWN) {
        // One that states a type which is wrong has none.
        if (n->kind == N_FIELD_DECL || child_if_any(n, R_TY)) {
            f->invalid = true;
        } else {
            f->result = f->body->type;
        }
    }
    f->invalid = f->invalid || !is_whole;
    finish_body(c->checked, f);
    if (before != c->syntax->problems.error_count || f->result.kind == UNKNOWN || f->invalid) {
        f->invalid = true;
        return;
    }
    constant->type = constant_type(f);
    if (!constant->finds) {
        // The condition's own body tells of the same.
        warn_unread_results(c);
    }
}

static bool gives_among(Checker *c, const Expr *items, const Record *record);
static bool gives_one(Checker *c, const Expr *e, const Record *record) {
    // A field is read of what a reference lends too, whose value stands elsewhere.
    const Type type = e->kind == PROJECT ? without_reference(e->first->type) : e->type;
    if ((e->kind != DEREF && holds_by_value(c->arena, type, record)) ||
        ((e->kind == LET || e->kind == BOUND) && e->value.binding &&
         holds_by_value(c->arena, e->value.binding->type, record))) {
        return true;
    }
    return gives_among(c, e->first, record);
}
static bool gives_among(Checker *c, const Expr *items, const Record *record) {
    for (const Expr *item = items; item; item = item->next) {
        if (gives_one(c, item, record)) {
            return true;
        }
    }
    return false;
}
// Whether the body holds a value of `record`, or of what holds one: its
// fields say how it ends.
bool body_holds(Checker *c, const Record *record) {
    if (holds_by_value(c->arena, c->function->result, record) ||
        (c->function->body && gives_one(c, c->function->body, record)) ||
        gives_among(c, c->function->aside, record)) {
        return true;
    }
    for (const Function *f = c->function->first_closure; f; f = f->next_closure) {
        for (size_t i = 0; i < f->arity; ++i) {
            if (holds_by_value(c->arena, f->params[i].type, record)) {
                return true;
            }
        }
        if ((f->body && gives_one(c, f->body, record)) || gives_among(c, f->aside, record)) {
            return true;
        }
    }
    return false;
}
void declare_defaults(Checker *c, Record *record) {
    if (record->state == COMPLETE) {
        collect_defaults(c->checked, record);
        return;
    }
    const Node *members = child(record->item->node, R_MEMBERS);
    for (const Node *d = members; d; d = d->next) {
        if (d->kind == N_COMPTIME) {
            return;
        }
    }
    Item **tail = &record->defaults;
    for (const Node *d = members; d; d = d->next) {
        if (d->kind != N_FIELD_DECL || !child(d, R_DEFAULT)) {
            continue;
        }
        const Node *id = required(d, R_NAME);
        if (id->kind != N_NAME) {
            continue;
        }
        const char *name = token_text(c->syntax, id->first);
        const Node *prior = members;
        for (; prior != d; prior = prior->next) {
            const Node *other = required(prior, R_NAME);
            if (other->kind == N_NAME && equals(spelling(c->syntax, other->first), name)) {
                break;
            }
        }
        if (prior != d) {
            continue;
        }
        const char *field = COMBINE(c->arena, record->item->name, ".", name);
        *tail = constant_decl(c, d, id->first, field);
        collect_constant(c->checked, *tail);
        tail = &(*tail)->next;
    }
}
Expr *local_constant(Checker *c, const Node *n) {
    const Token *id = token_of(n, R_NAME);
    const Node *expr = required(n, R_VALUE);
    const bool infer = !child(n, R_TY);
    Reflected info = infer ? read_reflected(c, expr) : (Reflected){0};
    if (info.kind == REFLECT_TYPE || info.kind == REFLECT_FIELD || info.kind == REFLECT_VARIANT ||
        info.kind == REFLECT_FIELDS || info.kind == REFLECT_VARIANTS ||
        info.kind == INVALID_REFLECTION ||
        (infer && info.kind == NOT_REFLECTED && starts_type(c, expr))) {
        if (info.kind == NOT_REFLECTED) {
            info.kind = INVALID_REFLECTION;
            type_named_in_body(c, span_of(expr));
        }
        const char *name = token_text(c->syntax, id);
        if (!check_name(c->syntax, id, name)) {
            return make_expr(c, n, LITERAL, unit_type(), NULL);
        }
        Turn *alias = NEW(c->arena, Turn, 1);
        *alias = (Turn){.name = name, .outer = c->turn, .bindings = c->bindings, .value = info};
        c->turn = alias;
    } else {
        check_binding_name(c->syntax, bind_constant(c, id, local_value(c, n, id)));
    }
    return make_expr(c, n, LITERAL, unit_type(), NULL);
}
Expr *local_check(Checker *c, const Node *n) {
    (void)local_value(c, n, token_of(n, R_NAME));
    return make_expr(c, n, LITERAL, unit_type(), NULL);
}
static Expr *member_value(Checker *c, const Node *n, Function *f, Type owner) {
    if (!member_owner(c, n, f, &owner)) {
        return wrong_expr(c, n, NULL);
    }
    Generics g = fresh_arguments(c->arena, f->generics);
    infer(g, f->owner, owner);
    if (!complete_arguments(c, required(n, R_BASE), g)) {
        if (f->constant->state == PENDING) {
            compute_item(c, f->constant->item, n);
        }
        const Type held = constant_type(f);
        const Type result = held.name && !depends_on_arguments(held) ? held : unknown_type();
        return make_expr(c, n, LITERAL, result, NULL);
    }
    if (!accepts_owner(c, token_of(n, R_NAME), f, owner, g)) {
        return wrong_expr(c, n, NULL);
    }
    return constant_instance(c, n, f, g);
}
Expr *constant_instance(Checker *c, const Node *n, Function *f, Generics g) {
    if (!g.count) {
        return computed(c, f->constant, n);
    }
    if (f->constant->state == EVALUATING && f->result.kind == UNKNOWN) {
        value_cycle(c, f->constant->item, n);
        return wrong_expr(c, n, NULL);
    }
    if (f->constant->state == PENDING) {
        compute_item(c, f->constant->item, n);
    }
    if (f->result.kind == UNKNOWN) {
        // Its type may have stated them.
        abandon_arguments(g);
        return wrong_expr(c, n, NULL);
    }
    if (oversized_list(argument_types(g))) {
        check_error(c, n, COMBINE(c->arena, "`", f->name, "` is asked here of a type " OVERSIZED));
        return wrong_expr(c, n, NULL);
    }
    Function *instance = function_instance(c->arena, f, g);
    if (instance->constant == f->constant) {
        Item *item = NEW(c->arena, Item, 1);
        *item = *f->constant->item;
        instance->constant = NEW(c->arena, Constant, 1);
        *instance->constant =
            (Constant){.item = item, .function = instance, .kind = CONSTANT_VALUE};
        item->value.constant = instance->constant;
    }
    if (abstract_arguments(g)) {
        Expr *e = make_expr(c, n, GLOBAL, constant_type(instance), NULL);
        e->named = instance->constant;
        return e;
    }
    instance->qualified = f->qualified;
    Expr *e = computed(c, instance->constant, n);
    if (e->type.kind == UNKNOWN) {
        // Its type is known whatever is wrong with its value, as what a function gives is.
        e->type = constant_type(instance);
        c->function->invalid = true;
    }
    return e;
}
const Item *qualified_constant(Checker *c, const Node *n) {
    const Item *item = constant_item(c, n);
    if (item) {
        return item;
    }
    const MemberConstant found = member_constant(c, n);
    return found.member && found.member->constant ? found.member->constant->item : NULL;
}
Expr *associated_value(Checker *c, const Node *n) {
    const MemberConstant found = member_constant(c, n);
    if (found.member && found.member->constant) {
        return member_value(c, n, found.member, found.owner);
    }
    return refuse_member(c, n, &found) ? wrong_expr(c, n, NULL) : NULL;
}
