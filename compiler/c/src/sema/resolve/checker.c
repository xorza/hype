#include "checker.h"
#include "sema/hir/hir.h"
#include "sema/program/ty.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

void check_error(Checker *c, const Node *n, const char *message) {
    diagnose(c->syntax, (Problem){.span = span_of(n), .text = message});
}

void name_error(Checker *c, const Token *at, const char *reason) {
    diagnose(c->syntax,
             (Problem){.span = at->span,
                       .text = combine(c->arena, "`", token_text(c->syntax, at), reason)});
}

size_t node_count(const Node *nodes) {
    size_t total = 0;
    for (const Node *n = nodes; n; n = n->next) {
        total++;
    }
    return total;
}

Expr *make_expr(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first) {
    return new_expr(c->arena, n, kind, type, first);
}
