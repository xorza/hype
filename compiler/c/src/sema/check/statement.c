#include "statement.h"
#include "base/arena.h"
#include "call.h"
#include "comptime.h"
#include "construct.h"
#include "coverage.h"
#include "expect.h"
#include "expr.h"
#include "fallible.h"
#include "inference.h"
#include "loop_frame.h"
#include "match.h"
#include "names.h"
#include "pattern.h"
#include "reflection.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/marker.h"
#include "sema/resolve/path.h"
#include "sema/resolve/record.h"
#include "sema/resolve/scope.h"
#include "sema/resolve/stated_types.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/type_read.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "variant.h"
#include <assert.h>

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
                           stmt->kind != N_COMPTIME_CHECK && stmt->kind != N_DEFER;
        const Expect usage = !value                                 ? DISCARD
                             : expect == RETURNED && told_result(c) ? INVALID_RETURNED
                                                                    : expect;
        if (value && usage == RETURNED && want.kind == UNKNOWN && c->function->enclosing) {
            want = result_type(c);
        }
        const Marks marks = marks_of(c);
        Expr *e = check_tail(c, stmt, value ? want : unit_type(), usage);
        if (!value) {
            settle_statement(c, marks);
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
    c->bindings = b;
    return b;
}
Binding *bind_constant(Checker *c, const Token *at, Constant *constant) {
    Binding *b = new_binding(c, at, constant->value ? constant->type : unknown_type());
    b->constant = constant;
    return b;
}
Binding *bind_name(Checker *c, const Token *at, Type type) {
    Binding *b = new_binding(c, at, type);
    remember_binding(c, b);
    check_binding_name(c->syntax, b);
    return b;
}
Binding *bind_local(Checker *c, const Node *pat, Type type) {
    const Token *at = pat->kind == N_MUT_BIND ? token_of(pat, R_NAME) : pat->first;
    Binding *b = new_binding(c, at, type);
    remember_binding(c, b);
    b->mutable = pat->kind == N_MUT_BIND;
    b->usage = UNREAD_NAME;
    note_open(c, b);
    return b;
}
static bool unpack(Checker *c, const Node *pat) {
    return (pat->kind != N_NAME && pat->kind != N_MUT_BIND) ||
           (pat->kind == N_NAME && implicit_variant(spelling(c->syntax, pat->first)) != LI_NONE);
}
// The statement that takes `value` apart by a pattern. `otherwise` is NULL where that matches all.
static Expr *unpack_statement(Checker *c, const Node *n, const Node *pat, Expr *value, Type type,
                              Expr *otherwise) {
    if (destructures(c, pat)) {
        value = pattern_subject(c, value);
    }
    // A value of another type than the stated one is reported, and the pattern is of that one.
    Expr stated = *value;
    stated.type = type;
    const size_t variants = c->variant_patterns;
    Expr *shape = check_pattern(c, pat, type, c->bindings);
    shape->next = value;
    value->next = otherwise;
    Expr *stmt = make_expr(c, n, UNPACK, type, shape);
    stmt->value.arm->looped = c->variant_patterns != variants;
    record_match(c, stmt);
    check_parts(c, shape, &stated);
    (void)lends_part(c, shape, value);
    return stmt;
}
Expr *let_pattern(Checker *c, const Node *n, const Node *pat, Expr *value, Type type) {
    if (unpack(c, pat)) {
        return unpack_statement(c, n, pat, value, type, NULL);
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
// The `Some` or the `Ok` that is a side of the pattern, or LI_NONE.
static Lang opened_by(const Expr *pattern) {
    if (pattern->kind == DEREF) {
        return opened_by(pattern->first);
    }
    if (pattern->kind == ALTERNATIVE) {
        Lang found = LI_NONE;
        for (const Expr *side = pattern->first; side && found == LI_NONE; side = side->next) {
            found = opened_by(side);
        }
        return found;
    }
    if (pattern->kind != VARIANT || pattern->value.variant->index) {
        return LI_NONE;
    }
    return is_lang(pattern->type, LI_OPTION)   ? LI_OPTION
           : is_lang(pattern->type, LI_RESULT) ? LI_RESULT
                                               : LI_NONE;
}
// `let pat = value else { … }`, of a pattern that leaves some value out, for which the `else`
// leaves. That is checked before the pattern, as it reads none of the names that this binds.
static Expr *let_else(Checker *c, const Node *n, const Node *pat, Expr *value, Type type,
                      const Node *otherwise) {
    Binding *outer = c->bindings;
    Expr *leaves = check_as(c, otherwise, unknown_type(), GIVEN);
    c->bindings = outer;
    const Type left = resolve_type(c->arena, leaves->type);
    if (left.kind == NEVER) {
        if (otherwise->kind != N_BLOCK) {
            bare_exit(c, otherwise);
        }
    } else if (left.kind != UNKNOWN) {
        abandon_inference(left);
        check_error(c, otherwise,
                    "the `else` of a `let` leaves, as by `return` or `break`, since what the "
                    "pattern binds has no value after it");
    }
    Expr *stmt = unpack_statement(c, n, pat, value, type, leaves);
    const Lang opened = opened_by(stmt->first);
    if (opened != LI_NONE) {
        check_error(c, pat,
                    opened == LI_OPTION ? "an `else` opens an `Option` with no pattern, as `let x "
                                          "= value else { return }`"
                                        : "a `catch` opens a `Result` with no pattern, as `let x "
                                          "= value catch _ { return }`");
    }
    return stmt;
}
Expr *let_statement(Checker *c, const Node *n) {
    const Node *pat = required(n, R_PATTERN);
    const Node *annotation = child(n, R_TY);
    const Type ty = annotation ? read_type(c, annotation) : unknown_type();
    const bool misread = annotation && ty.kind == UNKNOWN;
    // What is wrong with the fields of an instance is told of where a body holds one.
    (void)incomplete_layout(ty);
    const Expect usage =
        unpack(c, pat) ? (misread ? INVALID_HINT : PLACE) : (misread ? INVALID_GIVEN : GIVEN);
    const Node *init = required(n, R_VALUE);
    const Node *otherwise = NULL;
    if (init->kind == N_ELSE && pat->kind != N_WILDCARD && unpack(c, pat)) {
        const Node *taken = required(init, R_VALUE);
        if (partial_pattern(c, pat)) {
            otherwise = required(init, R_OTHERWISE);
            init = taken;
        } else {
            const Token *at = taken->last + 1;
            while (at < init->last && at->kind != T_ELSE) {
                ++at;
            }
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = "this pattern takes every value, so the `else` is of an "
                                       "`Option`, and stands in parentheses with it: `let (a:, "
                                       "b:) = (x else { return })`"});
        }
    }
    const Marks marks = marks_of(c);
    Expr *value = check_as(c, init, ty, usage);
    settle_statement(c, marks);
    const Type type = annotation ? ty : resolve_type(c->arena, value->type);
    return otherwise ? let_else(c, n, pat, value, type, otherwise)
                     : let_pattern(c, n, pat, value, type);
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
    LoopFrame frame = {.kind = RUNS, .outer = c->frame};
    c->frame = &frame;
    Expr *body = check_as(c, required(n, R_BODY), unit_type(), DISCARD);
    c->frame = frame.outer;
    c->bindings = before;
    if (cond) {
        cond->next = body;
    }
    Expr *first = cond ? cond : body;
    return make_expr(c, n, cond ? WHILE : LOOP,
                     cond || frame.breaks ? unit_type() : primitive("Never"), first);
}
bool in_deferred(const Checker *c) {
    const LoopFrame *frame = c->frame;
    while (frame && frame->kind != DEFERRED) {
        frame = frame->outer;
    }
    return frame != NULL;
}
Expr *leave_loop(Checker *c, const Node *n) {
    LoopFrame *frame = c->frame;
    if (!frame) {
        name_error(c, n->first, "` is outside a loop");
    } else if (frame->kind == UNROLLED) {
        name_error(
            c, n->first,
            "` does not leave a `comptime for`, which is unrolled as the program is compiled");
    } else if (frame->kind == DEFERRED) {
        name_error(c, n->first, "` cannot leave a deferred call");
    } else {
        frame->breaks = frame->breaks || n->kind == N_BREAK;
    }
    return make_expr(c, n, n->kind == N_BREAK ? BREAK : CONTINUE, primitive("Never"), NULL);
}
Expr *return_expr(Checker *c, const Node *n) {
    if (in_deferred(c)) {
        diagnose(c->syntax, (Problem){.span = n->first->span,
                                      .text = "`return` cannot leave a deferred call"});
    }
    const Node *v = child(n, R_VALUE);
    if (standalone_constant(c->function)) {
        diagnose(c->syntax,
                 (Problem){.span = n->first->span, .text = "`return` is outside a function"});
        if (v) {
            check_aside(c, v, unknown_type(), INVALID_HINT);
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
            combine(c->arena,
                    combine(c->arena, "expected `", result.name, "`, found `()`: write `return "),
                    wrapper(result), "(())`"));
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
    const Node *tried = call_node->kind == N_TRY ? required(call_node, R_VALUE) : NULL;
    if (tried && (tried->kind == N_CALL || tried->kind == N_AWAIT)) {
        diagnose(c->syntax,
                 (Problem){.span = call_node->last->span,
                           .text = "`?` cannot leave a deferred call, which runs as its block "
                                   "ends: a call whose error is returned is made before"});
        check_aside(c, tried, unknown_type(), GIVEN);
        return make_expr(c, n, DEFER, unit_type(), NULL);
    }
    const bool call = call_node->kind == N_CALL || call_node->kind == N_AWAIT;
    if (!call) {
        check_error(c, call_node, "`defer` takes a call");
    }
    LoopFrame frame = {.kind = DEFERRED, .outer = c->frame};
    c->frame = &frame;
    const Expect usage = call ? DISCARD : INVALID_HINT;
    Expr *value = check_as(c, call_node, call ? unit_type() : unknown_type(), usage);
    c->frame = frame.outer;
    return make_expr(c, n, DEFER, unit_type(), value);
}
Expr *attribute_value(Checker *c, const Node *n, Type want) {
    const Node *written = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    const Node *head = written->kind == N_GENERIC ? required(written, R_BASE) : written;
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
        const ItemPath path = read_module_path(c->module, head);
        const Item *item = path.item ? item_at_path(c->module, head, path) : NULL;
        if (path.item && !item) {
            return failed_call(c, n);
        }
        if (!item && head->kind == N_FIELD && !path.module) {
            const Node *base = required(head, R_BASE);
            const Item *of = read_module_path(c->module, base).item;
            if (of || reserved_name(token_text(c->syntax, root->first))) {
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
        if (item && item->node->kind == N_STRUCT) {
            const Type owner = declared_type(c, item);
            return construct(c, n, (Constructor){.type = owner, .base = written}, want);
        }
        if (item && !type_name(item)) {
            check_error(c, written, "expected a type");
            return failed_call(c, n);
        }
    }
    return NULL;
}
