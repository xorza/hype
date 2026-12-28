#include "comptime.h"
#include "inference.h"
#include "names.h"
#include "sema/check/reflection.h"
#include "sema/resolve/condition.h"
#include "sema/resolve/stated_types.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

Expr *check_block(Checker *c, const Node *n, Type want, Expect expect) {
    const Turn *saved_turn = c->turn;
    Binding *outer = c->bindings;
    Expr *block = make_expr(c, n, BLOCK, unit_type(), NULL);
    Expr **tail = &block->first;
    const Node *statements = child(n, R_STATEMENTS);
    BlockNames names = {0};
    start_names(c, &names, statements);
    for (const Node *stmt = statements; stmt; stmt = stmt->next) {
        const bool value = !stmt->next && stmt->kind != N_LET && stmt->kind != N_COMPTIME_LET &&
                           stmt->kind != N_DEFER;
        const Expect usage = !value                                 ? DISCARD
                             : expect == RETURNED && told_result(c) ? INVALID_RETURNED
                                                                    : expect;
        if (value && usage == RETURNED && want.kind == UNKNOWN && c->function->enclosing) {
            want = result_type(c);
        }
        const Function *owner = c->function->enclosing ? c->function->enclosing : c->function;
        const Variable *mark = owner->variables;
        Expr *e = check_tail(c, stmt, value ? want : unit_type(), usage);
        if (!value && owner->variables != mark) {
            settle_numbers(c, mark);
        }
        *tail = e;
        tail = &e->next;
        if (value) {
            block->type = e->kind == UNPACK ? unit_type() : e->type;
        }
        index_names(c, &names);
    }
    end_names(c, &names);
    c->bindings = outer;
    c->turn = saved_turn;
    return block;
}
static Binding *new_binding(Checker *c, const Token *at, Type type) {
    Binding *b = NEW(c->arena, Binding, 1);
    *b = (Binding){.function = c->function,
                   .name = token_text(c->syntax, at),
                   .at = at,
                   .type = type,
                   .outer = c->bindings};
    remember_binding(c, b);
    c->bindings = b;
    return b;
}
Binding *bind_name(Checker *c, const Token *at, Type type) {
    Binding *b = new_binding(c, at, type);
    check_binding_name(c->syntax, b);
    return b;
}
Binding *bind_local(Checker *c, const Node *pat, Type type) {
    const Token *at = pat->kind == N_MUT_BIND ? token_of(pat, R_NAME) : pat->first;
    Binding *b = new_binding(c, at, type);
    b->mutable = pat->kind == N_MUT_BIND;
    b->usage = UNREAD_NAME;
    return b;
}
static bool variant_pattern(Checker *c, const Node *pat) {
    while (pat->kind == N_BINARY && tag_of(pat, R_OP) == V_BIT_OR) {
        pat = required(pat, R_LHS);
    }
    if (pat->kind == N_CALL) {
        pat = required(pat, R_CALLEE);
    }
    if (pat->kind == N_FIELD) {
        const Node *base = required(pat, R_BASE);
        const Item *item =
            base->kind == N_NAME ? item_named(c->module, token_text(c->syntax, base->first)) : NULL;
        return !item || !item->node || item->node->kind != N_FILE;
    }
    return pat->kind == N_VARIANT_NAME ||
           (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE);
}
static bool unpack(Checker *c, const Node *pat) {
    return (pat->kind != N_NAME && pat->kind != N_MUT_BIND) ||
           (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE);
}
Expr *let_pattern(Checker *c, const Node *n, const Node *pat, Expr *value, Type type) {
    if (unpack(c, pat)) {
        const size_t before = c->syntax->error_count;
        if (destructures(c, pat)) {
            value = pattern_subject(c, value);
        }
        // A value of another type than the stated one is reported, and the pattern is of that one.
        Expr stated = *value;
        stated.type = type;
        Expr *shape = check_pattern(c, pat, &stated, c->bindings);
        shape->next = value;
        Expr *stmt = make_expr(c, n, UNPACK, type, shape);
        if (shape->type.kind != UNKNOWN && before == c->syntax->error_count) {
            record_match(c, stmt);
        }
        check_parts(c, shape, &stated);
        return stmt;
    }
    Binding *b = NULL;
    if (n->kind == N_FOR) {
        b = pattern_binding(c, pat, type);
        if (!b) {
            Expr *shape = make_expr(c, pat, WILD, unknown_type(), NULL);
            shape->next = value;
            return make_expr(c, n, UNPACK, type, shape);
        }
    } else {
        b = bind_local(c, pat, type);
        check_binding_name(c->syntax, b);
    }
    Expr *e = make_expr(c, n, LET, unit_type(), value);
    e->value.binding = b;
    return e;
}
Expr *no_value(Checker *c, const Node *n) {
    if (n->kind == N_STATED_TYPE) {
        stated_elsewhere(c, n);
    } else {
        check_error(c, n, "expected a value");
    }
    return make_expr(c, n, LITERAL, unknown_type(), NULL);
}
Expr *let_statement(Checker *c, const Node *n) {
    const Node *pat = required(n, R_PATTERN);
    const Node *annotation = child(n, R_TY);
    const Type ty = annotation ? read_type(c, annotation) : unknown_type();
    const bool misread = annotation && ty.kind == UNKNOWN;
    const Expect usage =
        unpack(c, pat) ? (misread ? INVALID_HINT : PLACE) : (misread ? INVALID_GIVEN : GIVEN);
    const Node *init = required(n, R_VALUE);
    if (init->kind == N_ELSE && variant_pattern(c, pat)) {
        const Node *taken = required(init, R_VALUE);
        const Token *at = taken->last + 1;
        while (at < init->last && at->kind != T_ELSE) {
            ++at;
        }
        diagnose(c->syntax,
                 (Problem){.span = at->span,
                           .text = "this `else` is for the `None` of an `Option`, as `(x else "
                                   "y)`, and not for what the pattern does not match, which an "
                                   "`if … is` or a `match` tests for"});
        (void)check_as(c, taken, unknown_type(), PLACE);
        (void)check_as(c, required(init, R_OTHERWISE), unknown_type(), INVALID_HINT);
        return let_pattern(c, n, pat, make_expr(c, init, LITERAL, unknown_type(), NULL),
                           unknown_type());
    }
    Expr *value = check_as(c, init, ty, usage);
    const Type type = annotation ? ty : value->type;
    return let_pattern(c, n, pat, value, type);
}
Expr *if_expr(Checker *c, const Node *n, Type want, Expect expect) {
    Binding *outer = c->bindings;
    Expr *cond = check_condition(c, required(n, R_CONDITION), true);
    const Node *other = child(n, R_OTHERWISE);
    const Expect usage = other ? expect : DISCARD;
    Expr *then = check_as(c, required(n, R_THEN), other ? want : unit_type(), usage);
    c->bindings = outer;
    cond->next = then;
    Type result = unit_type();
    if (other) {
        BranchType given = {.type = primitive("Never"), .want = want};
        take_branch(c, &given, then);
        Expr *alt = check_as(c, other, given.want, expect);
        take_branch(c, &given, alt);
        then->next = alt;
        result = given.type;
    }
    return make_expr(c, n, IF, result, cond);
}
Expr *while_loop(Checker *c, const Node *n) {
    Binding *before = c->bindings;
    Expr *cond = n->kind == N_WHILE ? check_condition(c, required(n, R_CONDITION), true) : NULL;
    Loop *outer = c->loop;
    Loop loop = {0};
    c->loop = &loop;
    Expr *body = check_as(c, required(n, R_BODY), unit_type(), DISCARD);
    c->loop = outer;
    c->bindings = before;
    if (cond) {
        cond->next = body;
    }
    Expr *first = cond ? cond : body;
    return make_expr(c, n, cond ? WHILE : LOOP,
                     cond || loop.breaks ? unit_type() : primitive("Never"), first);
}
Expr *leave_loop(Checker *c, const Node *n) {
    if (!c->loop && c->turn) {
        name_error(
            c, n->first,
            "` does not leave a `comptime for`, which is unrolled as the program is compiled");
        return make_expr(c, n, BREAK, primitive("Never"), NULL);
    }
    if (!c->loop && c->deferred) {
        name_error(c, n->first, "` cannot leave a deferred call");
        return make_expr(c, n, BREAK, primitive("Never"), NULL);
    }
    if (!c->loop) {
        check_error(c, n,
                    n->kind == N_BREAK ? "`break` is outside a loop"
                                       : "`continue` is outside a loop");
        return make_expr(c, n, BREAK, primitive("Never"), NULL);
    }
    if (n->kind == N_BREAK) {
        c->loop->breaks = true;
    }
    return make_expr(c, n, n->kind == N_BREAK ? BREAK : CONTINUE, primitive("Never"), NULL);
}
Expr *return_expr(Checker *c, const Node *n) {
    if (c->deferred) {
        diagnose(c->syntax, (Problem){.span = n->first->span,
                                      .text = "`return` cannot leave a deferred call"});
    }
    const Node *v = child(n, R_VALUE);
    if (standalone_constant(c->function)) {
        diagnose(c->syntax,
                 (Problem){.span = n->first->span, .text = "`return` is outside a function"});
        if (v) {
            (void)check_as(c, v, unknown_type(), INVALID_HINT);
        }
        return make_expr(c, n, LITERAL, unknown_type(), NULL);
    }
    const Type result = result_type(c);
    Expr *value = NULL;
    if (v) {
        const Expect usage = result.kind == UNKNOWN && (!c->function->enclosing || told_result(c))
                                 ? INVALID_RETURNED
                                 : RETURNED;
        value = check_as(c, v, result, usage);
    } else if (result.kind != UNIT && success_type(result).kind == UNIT) {
        check_error(
            c, n,
            combine(c->arena, "expected `", result.name, "`, found `()`: `return ()` gives one"));
    } else {
        require_type(c, n, result, unit_type());
    }
    if (c->function->enclosing && c->function->result.kind == UNKNOWN && !told_result(c)) {
        c->function->result = value ? value->type : unit_type();
        c->function->misread_result = c->function->result.kind == UNKNOWN;
    }
    return make_expr(c, n, RETURN, primitive("Never"), value);
}
Expr *defer_call(Checker *c, const Node *n) {
    const Node *call_node = required(n, R_VALUE);
    if (call_node->kind == N_TRY && required(call_node, R_VALUE)->kind == N_CALL) {
        diagnose(c->syntax,
                 (Problem){.span = call_node->last->span,
                           .text = "`?` cannot leave a deferred call, which runs as its block "
                                   "ends: a call whose error is returned is made before"});
        (void)check_expr(c, required(call_node, R_VALUE), unknown_type());
        return make_expr(c, n, DEFER, unit_type(), NULL);
    }
    const bool call = call_node->kind == N_CALL || call_node->kind == N_AWAIT;
    if (!call) {
        check_error(c, call_node, "`defer` takes a call");
    }
    Loop *outer = c->loop;
    const bool deferred = c->deferred;
    c->loop = NULL;
    c->deferred = true;
    const Expect usage = call ? DISCARD : INVALID_HINT;
    Expr *value = check_as(c, call_node, call ? unit_type() : unknown_type(), usage);
    c->deferred = deferred;
    c->loop = outer;
    return make_expr(c, n, DEFER, unit_type(), value);
}
Expr *attribute_value(Checker *c, const Node *n, Type want) {
    const Node *written = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    const Node *head = written->kind == N_BRACKET ? required(written, R_BASE) : written;
    const Node *root = head;
    while (root->kind == N_FIELD) {
        root = required(root, R_BASE);
    }
    if (root->kind == N_NAME ? primitive(token_text(c->syntax, root->first)).kind != UNKNOWN ||
                                   equals(spelling(c->syntax, root->first), "Array")
                             : root != head) {
        check_error(c, root, "expected a type");
        return failed_call(c, n);
    }
    if (head->kind == N_NAME || head->kind == N_FIELD) {
        const Constructor ctor = constructor(c, n, unknown_type(), MARKER_CONSTRUCTOR);
        if (ctor.variant) {
            marker_form(c, n);
        }
        if (ctor.base) {
            return make_expr(c, n, LITERAL, unknown_type(), NULL);
        }
        const Item *item = path_item(c->module, head);
        if (!item && head->kind == N_FIELD) {
            const char *name = token_text(c->syntax, root->first);
            const Item *of = item_named(c->module, name);
            if (of ? of->node && of->node->kind != N_FILE : reserved_name(name)) {
                const Node *base = required(head, R_BASE);
                if (!type_name(of) || named_owner(c, of, base).kind != UNKNOWN) {
                    check_error(c, base, "expected a type");
                }
                return failed_call(c, n);
            }
        }
        if (type_name(item)) {
            const Type owner = named_owner(c, item, written);
            if (owner.kind != STRUCT_TYPE) {
                if (owner.kind != UNKNOWN) {
                    check_error(c, written, "expected a type");
                }
                return failed_call(c, n);
            }
        }
        if (item && item->node && item->node->kind == N_STRUCT) {
            const Type owner = declared_type(c, item);
            return construct(c, n, (Constructor){.type = owner, .base = written}, want);
        }
        if (item && item->node && !type_name(item)) {
            check_error(c, written, "expected a type");
            return failed_call(c, n);
        }
    }
    return NULL;
}
