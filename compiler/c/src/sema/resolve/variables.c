#include "variables.h"
#include "base/arena.h"
#include "checker.h"
#include "generics.h"
#include "sema/program/ty.h"
#include "sema/types/unify.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"

Variable *new_variable(Checker *c, const Node *n, const char *name) {
    Variable *v = NEW(c->arena, Variable, 1);
    *v = (Variable){.site = n, .name = name, .next = c->body->variables};
    c->body->variables = v;
    return v;
}

bool infer_missing(Checker *c, const Node *n, Generics args) {
    if (!c->body) {
        return complete_arguments(c, n, args);
    }
    // Variables are pushed at the head. Report free arguments in declaration order.
    for (size_t i = args.count; i-- > 0;) {
        if (args.args[i].type.kind != UNKNOWN) {
            continue;
        }
        Parameter *p = args.params[i];
        if (p->node->kind == N_VALUE_PARAM && p->invalid_bound) {
            return false;
        }
        Variable *v = new_variable(c, n, p->name);
        args.args[i] = open_parameter(c->arena, p, v);
    }
    if (open_arguments(args)) {
        Inferred *together = NEW(c->arena, Inferred, 1);
        *together = (Inferred){.args = args, .site = n, .next = c->body->inferred};
        c->body->inferred = together;
    }
    return true;
}

void cannot_infer(Checker *c, const Node *site, const char *name) {
    diagnose(c->syntax, (Problem){.span = span_of(site),
                                  .text = combine(c->arena, "nothing here states the argument of `",
                                                  name, "`: a call states it in `< >`")});
}
