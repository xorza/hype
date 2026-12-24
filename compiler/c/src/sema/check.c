#include "hir.h"
#include <stdlib.h>
#include <string.h>

static const Type unit = {UNIT, 0, "()"}, never = {NEVER, 0, "Never"},
                  boolean = {BOOLEAN, 1, "bool"}, unknown = {UNKNOWN, 0, "?"};
typedef struct Use Use;
struct Use {
    const char *name;
    const Token *at;
    Package *package;
    Module *module;
    Function *function;
    Use *next;
};
typedef struct Loop Loop;
struct Loop {
    bool breaks;
};
typedef struct {
    Checked *checked;
    Arena *arena;
    Function *function;
    Syntax *syntax;
    Binding *bindings;
    Loop *loop;
    Use *uses;
    bool deferred;
} Checker;

static const char *combine(Arena *arena, const char *a, const char *b, const char *c) {
    Buffer out = {.arena = arena};
    write_string(&out, a);
    write_string(&out, b);
    write_string(&out, c);
    repeat(&out, 0, 1);
    return out.data;
}
static const char *text(Checker *c, const Token *at) {
    return copy_text(c->arena, spelling(c->syntax, at));
}
static void error(Checker *c, const Node *n, const char *message) {
    diagnose(c->syntax, (Problem){.span = span_of(n), .text = message});
}
static void named(Checker *c, const Token *at, const char *reason) {
    diagnose(c->syntax,
             (Problem){.span = at->span, .text = combine(c->arena, "`", text(c, at), reason)});
}
static void unsupported(Checker *c, const Node *n) {
    error(c, n, "the C bootstrap does not check this yet");
}
static Type primitive(const char *name) {
    if (!strcmp(name, "bool")) {
        return boolean;
    }
    if (!strcmp(name, "Never")) {
        return never;
    }
    if (name[0] != 'u' && name[0] != 'i') {
        return unknown;
    }
    const TypeKind kind = name[0] == 'u' ? UNSIGNED : SIGNED;
    if (!strcmp(name + 1, "size")) {
        return (Type){kind, 64, name};
    }
    if (name[1] < '1' || name[1] > '9') {
        return unknown;
    }
    unsigned bits = 0;
    for (size_t i = 1; name[i]; i++) {
        if (name[i] < '0' || name[i] > '9') {
            return unknown;
        }
        bits = bits * 10 + (unsigned)(name[i] - '0');
        if (bits > 64) {
            return unknown;
        }
    }
    return (Type){kind, bits, name};
}
static bool integer(Type type) {
    return type.kind == UNSIGNED || type.kind == SIGNED;
}
static Type read_type(Checker *c, const Node *n) {
    if (!n) {
        return unknown;
    }
    if (n->kind == N_UNIT) {
        return unit;
    }
    if (n->kind == N_PAREN) {
        return read_type(c, required(n, R_INNER));
    }
    if (n->kind != N_NAME) {
        unsupported(c, n);
        return unknown;
    }
    const Type type = primitive(text(c, n->first));
    if (type.kind == UNKNOWN) {
        named(c, n->first, "` is not declared");
    }
    return type;
}
static void mismatch(Checker *c, const Node *n, Type want, const char *found) {
    const char *prefix = combine(c->arena, "expected `", want.name, "`, found ");
    error(c, n, combine(c->arena, prefix, found, ""));
}
static void require_type(Checker *c, const Node *n, Type want, Type actual) {
    if (want.kind == UNKNOWN || actual.kind == UNKNOWN || actual.kind == NEVER ||
        !strcmp(want.name, actual.name)) {
        return;
    }
    if (want.kind == UNIT) {
        error(c, n, "this value is not used: `.drop()` discards it");
    } else {
        mismatch(c, n, want, combine(c->arena, "`", actual.name, "`"));
    }
}

static Function *find(const Checked *checked, const Package *package, const char *module,
                      const char *name) {
    for (Function *f = checked->functions; f; f = f->next) {
        if (f->package == package && !strcmp(module, f->module->name) && !strcmp(name, f->name)) {
            return f;
        }
    }
    return NULL;
}
static const char *path_text(Checker *c, const Node *path) {
    if (path->kind == N_NAME) {
        return text(c, path->first);
    }
    const char *base = path_text(c, required(path, R_BASE));
    return combine(c->arena, base, "/", text(c, token_of(path, R_NAME)));
}
static const char *last_part(const char *path) {
    const char *last = strrchr(path, '/');
    return last ? last + 1 : path;
}
static Module *module_at(Package *package, const char *path) {
    for (Module *m = package->modules; m; m = m->next) {
        if (!strcmp(path, m->name)) {
            return m;
        }
    }
    return NULL;
}
static void visible(Checker *c, const Package *from, const Module *here, const Token *at,
                    const Function *target) {
    const Tag tag = tag_of(target->node, R_VISIBILITY);
    if (tag == V_EXPORTED || target->module == here) {
        return;
    }
    const char *reason = "` is private to its package";
    if (from == target->package) {
        if (tag == V_PACKAGE) {
            return;
        }
        reason = "` is private to its module";
        if (tag == V_PARENT) {
            const char *name = target->module->name;
            const size_t len = (size_t)(last_part(name) - name);
            if (len) {
                if (!strncmp(name, here->name, len - 1) &&
                    (!here->name[len - 1] || here->name[len - 1] == '/')) {
                    return;
                }
            }
            reason = "` is private to its parent";
        }
    }
    diagnose(c->syntax, (Problem){.span = at->span,
                                  .text = combine(c->arena, "`", target->name, reason),
                                  .note_file = &target->module->syntax.file,
                                  .note_span = token_of(target->node, R_NAME)->span,
                                  .note = "declared here"});
}
static const Use *used(const Checker *c, const char *name) {
    for (const Use *u = c->uses; u; u = u->next) {
        if (!strcmp(name, u->name)) {
            return u;
        }
    }
    return NULL;
}
static void use_name(Checker *c, Package *from, Module *here, Use value) {
    Function *own = find(c->checked, from, here->name, value.name);
    const Use *prev = used(c, value.name);
    if (own || prev) {
        const Token *at = own ? token_of(own->node, R_NAME) : prev->at;
        diagnose(c->syntax,
                 (Problem){.span = value.at->span,
                           .text = combine(c->arena, "`", value.name, "` is already declared"),
                           .note_file = &here->syntax.file,
                           .note_span = at->span,
                           .note = "declared here"});
        return;
    }
    if (value.function) {
        visible(c, from, here, value.at, value.function);
    }
    Use *u = NEW(c->arena, Use, 1);
    *u = value;
    u->next = c->uses;
    c->uses = u;
}
static void resolve_use(Checker *c, Package *from, Module *here, const Node *u) {
    const Node *node = required(u, R_PATH);
    const Node *names = child(u, R_NAMES);
    const char *path = path_text(c, node);
    Package *package = from;
    const char *slash = strchr(path, '/');
    if (slash) {
        const Text first = {path, (size_t)(slash - path)};
        if (equals(first, "core")) {
            package = c->checked->program->core;
        }
        for (const Import *d = from->imports; d; d = d->next) {
            if (equals(first, d->name)) {
                package = d->package;
            }
        }
        if (package != from) {
            path = slash + 1;
        }
    }
    Module *module = module_at(package, path);
    const char *last = last_part(path);
    if (module && !names) {
        use_name(c, from, here,
                 (Use){.name = last, .at = node->last, .package = package, .module = module});
        return;
    }
    if (!names && last != path) {
        path = copy_text(c->arena, (Text){path, (size_t)(last - path) - 1});
        module = module_at(package, path);
    }
    if (!module) {
        error(c, node, "no module or item is at this path");
        return;
    }
    do {
        const Token *at = names ? names->first : node->last;
        const char *name = text(c, at);
        Function *fn = find(c->checked, package, path, name);
        if (!fn) {
            named(c, at, "` is not declared");
        } else {
            use_name(
                c, from, here,
                (Use){
                    .name = name, .at = at, .package = package, .module = module, .function = fn});
        }
        if (!names) {
            break;
        }
        names = names->next;
    } while (names);
}
static Function *lookup_call(Checker *c, const Node *callee) {
    const Token *at = callee->kind == N_FIELD ? token_of(callee, R_NAME) : callee->first;
    const char *name = text(c, at);
    Function *f = c->function;
    if (callee->kind == N_NAME) {
        Function *local = find(c->checked, f->package, f->module->name, name);
        if (local) {
            return local;
        }
        const Use *u = used(c, name);
        if (u && u->function) {
            return u->function;
        }
    } else if (callee->kind == N_FIELD && required(callee, R_BASE)->kind == N_NAME) {
        const Use *u = used(c, text(c, callee->first));
        if (u && !u->function) {
            Function *target = find(c->checked, u->package, u->module->name, name);
            if (target) {
                visible(c, f->package, f->module, at, target);
                return target;
            }
        }
    } else {
        error(c, callee, "expected a function");
        return NULL;
    }
    named(c, at, "` is not declared");
    return NULL;
}

static size_t count(const Node *nodes) {
    size_t total = 0;
    for (const Node *n = nodes; n; n = n->next) {
        total++;
    }
    return total;
}
static Expr *make(Checker *c, const Node *n, ExprKind kind, Type type, Expr *first) {
    Expr *e = NEW(c->arena, Expr, 1);
    *e = (Expr){.kind = kind, .type = type, .node = n, .first = first};
    return e;
}
static Binding *lookup(const Checker *c, const char *name) {
    for (Binding *b = c->bindings; b; b = b->outer) {
        if (!strcmp(name, b->name)) {
            return b;
        }
    }
    return NULL;
}
static Expr *check_expr(Checker *c, const Node *n, Type want);

static unsigned digit_value(char ch) {
    if (ch >= '0' && ch <= '9') {
        return (unsigned)(ch - '0');
    }
    if (ch >= 'a' && ch <= 'f') {
        return (unsigned)(ch - 'a') + 10;
    }
    if (ch >= 'A' && ch <= 'F') {
        return (unsigned)(ch - 'A') + 10;
    }
    return 16;
}
typedef enum { POSITIVE, NEGATIVE } Sign;
typedef struct {
    Type suffix;
    uint64_t magnitude;
    bool overflow, unsupported;
} Number;
static Number number(Checker *c, const Node *n) {
    const char *s = text(c, n->first);
    unsigned radix = 10;
    if (s[0] == '0') {
        if (s[1] == 'x') {
            radix = 16;
        } else if (s[1] == 'o') {
            radix = 8;
        } else if (s[1] == 'b') {
            radix = 2;
        }
    }
    if (radix != 10) {
        s += 2;
    }
    Number value = {.suffix = unknown};
    while (*s) {
        if (*s == '_') {
            s++;
            continue;
        }
        const unsigned digit = digit_value(*s);
        if (digit >= radix) {
            value.suffix = primitive(s);
            if (value.suffix.kind == UNKNOWN) {
                value.unsupported = true;
            }
            break;
        }
        if (value.magnitude > (UINT64_MAX - digit) / radix) {
            value.overflow = true;
        }
        value.magnitude = value.magnitude * radix + digit;
        ++s;
    }
    return value;
}
static Expr *literal(Checker *c, const Node *n, Type want, Sign sign) {
    const Number number_value = number(c, sign == NEGATIVE ? required(n, R_OPERAND) : n);
    if (number_value.unsupported) {
        unsupported(c, n);
        return make(c, n, LITERAL, unknown, NULL);
    }
    const Type type = number_value.suffix.kind == UNKNOWN ? want : number_value.suffix;
    if (!integer(type)) {
        if (type.kind == UNKNOWN) {
            error(c, n,
                  "a number needs a type here: a suffix, as `5_i32`, or a place that states one");
        } else {
            mismatch(c, n, type, "an integer");
        }
        return make(c, n, LITERAL, unknown, NULL);
    }
    const uint64_t mask = mask_of(type);
    const uint64_t limit = type.kind == SIGNED ? (mask >> 1U) + (sign == NEGATIVE ? 1U : 0U) : mask;
    if (number_value.overflow || number_value.magnitude > limit ||
        (type.kind == UNSIGNED && sign == NEGATIVE)) {
        error(c, n, combine(c->arena, "this number does not fit `", type.name, "`"));
    }
    Expr *e = make(c, n, LITERAL, type, NULL);
    e->value.integer =
        sign == NEGATIVE ? (0 - number_value.magnitude) & mask : number_value.magnitude;
    return e;
}
static Expr *call(Checker *c, const Node *n) {
    const Node *callee = required(n, R_CALLEE);
    while (callee->kind == N_PAREN) {
        callee = required(callee, R_INNER);
    }
    const Node *args = child(n, R_ARGS);
    const bool drop =
        callee->kind == N_FIELD && equals(spelling(c->syntax, token_of(callee, R_NAME)), "drop");
    Function *f = drop ? NULL : lookup_call(c, callee);
    if (!drop && !f) {
        return make(c, n, CALL, unknown, NULL);
    }
    const size_t arity = f ? f->arity : 0;
    if (count(args) != arity) {
        Buffer msg = {.arena = c->arena};
        write_string(&msg, "expected ");
        decimal(&msg, arity);
        write_string(&msg, arity == 1 ? " argument, found " : " arguments, found ");
        decimal(&msg, count(args));
        repeat(&msg, 0, 1);
        error(c, n, msg.data);
        return make(c, n, CALL, unknown, NULL);
    }
    if (drop) {
        Expr *value = check_expr(c, required(callee, R_BASE), unknown);
        return make(c, n, DROP, unit, value);
    }
    if (!f) {
        abort();
    }
    Expr *e = make(c, n, CALL, f->result, NULL);
    e->value.callee = f;
    Expr **tail = &e->first;
    size_t index = 0;
    for (const Node *a = args; a; a = a->next) {
        const Node *arg = a;
        if (a->kind == N_LABELED) {
            error(c, a, "a call does not name its arguments");
            arg = required(a, R_VALUE);
        }
        *tail = check_expr(c, arg, f->params[index++].type);
        tail = &(*tail)->next;
    }
    return e;
}

static Type hint(Checker *c, const Node *n) {
    if (n->kind == N_NAME) {
        const Binding *b = lookup(c, text(c, n->first));
        if (b) {
            return b->type;
        }
    }
    if (n->kind == N_INT) {
        return number(c, n).suffix;
    }
    if (n->kind == N_TRUE || n->kind == N_FALSE) {
        return boolean;
    }
    if (n->kind == N_CALL && required(n, R_CALLEE)->kind == N_NAME) {
        const Function *f =
            find(c->checked, c->function->package, c->function->module->name, text(c, n->first));
        if (f) {
            return f->result;
        }
    }
    return unknown;
}
static Expr *binary_expr(Checker *c, const Node *n, Type want) {
    const Tag op = tag_of(n, R_OP);
    const Node *left = required(n, R_LHS), *right = required(n, R_RHS);
    const bool compare = op >= V_EQ && op <= V_GE;
    const bool logic = op == V_AND || op == V_OR;
    const bool assign = op >= V_ASSIGN;
    Type expected = logic ? boolean : !compare && !assign && integer(want) ? want : unknown;
    if (expected.kind == UNKNOWN && left->kind == N_INT) {
        expected = hint(c, right);
    }
    Expr *lhs = check_expr(c, left, expected);
    Expr *rhs = check_expr(c, right, lhs->type);
    lhs->next = rhs;
    if (assign) {
        if (lhs->kind != BINDING) {
            error(c, left, "expected a place");
        } else if (lhs->value.binding && !lhs->value.binding->mutable) {
            Binding *b = lhs->value.binding;
            diagnose(c->syntax,
                     (Problem){.span = span_of(left),
                               .text = combine(c->arena, "`", b->name, "` is not declared `mut`"),
                               .note_file = &c->syntax->file,
                               .note_span = b->at->span,
                               .note = "declared here"});
        }
    }
    if (!logic && op != V_ASSIGN && lhs->type.kind != UNKNOWN && !integer(lhs->type) &&
        !((op == V_EQ || op == V_NE) && lhs->type.kind == BOOLEAN)) {
        unsupported(c, n);
    }
    Expr *expr = make(c, n, BINARY, assign ? unit : compare || logic ? boolean : lhs->type, lhs);
    expr->value.op = op;
    return expr;
}
static Expr *check_block(Checker *c, const Node *n, Type want) {
    Binding *outer = c->bindings;
    Expr *block = make(c, n, BLOCK, unit, NULL);
    Expr **tail = &block->first;
    bool has_value = false;
    for (const Node *stmt = child(n, R_STATEMENTS); stmt; stmt = stmt->next) {
        const bool value = !stmt->next && stmt->kind != N_LET && stmt->kind != N_DEFER;
        has_value = value;
        Expr *e = check_expr(c, stmt, value ? want : unit);
        *tail = e;
        tail = &e->next;
        if (value || e->type.kind == NEVER) {
            block->type = e->type;
        }
    }
    c->bindings = outer;
    if (block->type.kind == UNIT && want.kind != UNIT && !has_value) {
        require_type(c, n, want, unit);
    }
    return block;
}
static Expr *check_inner(Checker *c, const Node *n, Type want) {
    switch (n->kind) {
    case N_BLOCK:
        return check_block(c, n, want);
    case N_LET: {
        const Node *pat = required(n, R_PATTERN);
        if (pat->kind != N_NAME && pat->kind != N_MUT_BIND) {
            break;
        }
        const Token *at = pat->kind == N_NAME ? pat->first : token_of(pat, R_NAME);
        const Type ty = read_type(c, child(n, R_TY));
        Expr *value = check_expr(c, required(n, R_VALUE), ty);
        Binding *b = NEW(c->arena, Binding, 1);
        *b = (Binding){.name = text(c, at),
                       .at = at,
                       .type = ty.kind == UNKNOWN ? value->type : ty,
                       .mutable = pat->kind == N_MUT_BIND,
                       .outer = c->bindings};
        c->bindings = b;
        Expr *e = make(c, n, LET, unit, value);
        e->value.binding = b;
        return e;
    }
    case N_NAME: {
        Binding *b = lookup(c, text(c, n->first));
        if (!b) {
            named(c, n->first, "` is not declared");
        }
        Expr *e = make(c, n, BINDING, b ? b->type : unknown, NULL);
        e->value.binding = b;
        return e;
    }
    case N_PAREN:
        return check_inner(c, required(n, R_INNER), want);
    case N_UNIT:
        return make(c, n, LITERAL, unit, NULL);
    case N_INT:
        return literal(c, n, want, POSITIVE);
    case N_FLOAT:
        if (integer(want)) {
            mismatch(c, n, want, "a float");
            return make(c, n, LITERAL, unknown, NULL);
        }
        break;
    case N_TRUE:
    case N_FALSE: {
        Expr *e = make(c, n, LITERAL, boolean, NULL);
        e->value.integer = n->kind == N_TRUE;
        return e;
    }
    case N_CALL:
        return call(c, n);
    case N_UNARY: {
        const Tag op = tag_of(n, R_OP);
        const Node *operand = required(n, R_OPERAND);
        if (op == V_NEG && operand->kind == N_INT) {
            return literal(c, n, want, NEGATIVE);
        }
        if (op != V_NEG && op != V_NOT) {
            break;
        }
        Expr *arg = check_expr(c, operand, want);
        if (op == V_NEG && arg->type.kind != SIGNED) {
            break;
        }
        if (op == V_NOT && !integer(arg->type) && arg->type.kind != BOOLEAN) {
            break;
        }
        Expr *e = make(c, n, UNARY, arg->type, arg);
        e->value.op = op;
        return e;
    }
    case N_BINARY:
        return binary_expr(c, n, want);
    case N_IF: {
        Expr *cond = check_expr(c, required(n, R_CONDITION), boolean);
        const Node *other = child(n, R_OTHERWISE);
        Expr *then = check_expr(c, required(n, R_THEN), other ? want : unit);
        cond->next = then;
        Type result = unit;
        if (other) {
            const Type expected =
                want.kind != UNKNOWN || then->type.kind == NEVER ? want : then->type;
            Expr *alt = check_expr(c, other, expected);
            then->next = alt;
            result = then->type.kind == NEVER ? alt->type : then->type;
        }
        return make(c, n, IF, result, cond);
    }
    case N_WHILE:
    case N_LOOP: {
        Expr *cond = n->kind == N_WHILE ? check_expr(c, required(n, R_CONDITION), boolean) : NULL;
        Loop *outer = c->loop;
        Loop loop = {0};
        c->loop = &loop;
        Expr *body = check_expr(c, required(n, R_BODY), unit);
        c->loop = outer;
        if (cond) {
            cond->next = body;
        }
        return make(c, n, cond ? WHILE : LOOP, cond || loop.breaks ? unit : never,
                    cond ? cond : body);
    }
    case N_BREAK:
    case N_CONTINUE:
        if (!c->loop && c->deferred) {
            named(c, n->first, "` cannot leave a deferred call");
            return make(c, n, BREAK, never, NULL);
        }
        if (!c->loop) {
            error(c, n,
                  n->kind == N_BREAK ? "`break` is outside a loop"
                                     : "`continue` is outside a loop");
            return make(c, n, BREAK, never, NULL);
        }
        if (n->kind == N_BREAK) {
            c->loop->breaks = true;
        }
        return make(c, n, n->kind == N_BREAK ? BREAK : CONTINUE, never, NULL);
    case N_RETURN: {
        if (c->deferred) {
            diagnose(c->syntax, (Problem){.span = n->first->span,
                                          .text = "`return` cannot leave a deferred call"});
            return make(c, n, RETURN, never, NULL);
        }
        const Node *v = child(n, R_VALUE);
        if (!v) {
            require_type(c, n, c->function->result, unit);
        }
        Expr *value = v ? check_expr(c, v, c->function->result) : NULL;
        return make(c, n, RETURN, never, value);
    }
    case N_DEFER: {
        const Node *call_node = required(n, R_VALUE);
        if (call_node->kind != N_CALL) {
            error(c, call_node, "`defer` takes a call");
            return make(c, n, DEFER, unit, NULL);
        }
        Loop *outer = c->loop;
        const bool deferred = c->deferred;
        c->loop = NULL;
        c->deferred = true;
        Expr *value = check_expr(c, call_node, unit);
        c->deferred = deferred;
        c->loop = outer;
        return make(c, n, DEFER, unit, value);
    }
    default:
        break;
    }
    unsupported(c, n);
    return make(c, n, LITERAL, unknown, NULL);
}

static Expr *check_expr(Checker *c, const Node *n, Type want) {
    Expr *e = check_inner(c, n, want);
    if (e->kind != BLOCK && !(e->kind == IF && e->first->next->next)) {
        require_type(c, n, want, e->type);
    }
    return e;
}

static void declare(Checker *c, Function *f, size_t built) {
    const Node *n = f->node;
    const Token *at = token_of(n, R_NAME);
    f->name = text(c, at);
    const char *name = combine(c->arena, f->module->name, ".", f->name);
    char *qualified = copy_text(c->arena, (Text){name, strlen(name)});
    for (char *s = qualified; *s; s++) {
        if (*s == '/') {
            *s = '.';
        }
    }
    f->qualified = built == 1 && f->package->built
                       ? qualified
                       : combine(c->arena, f->package->manifest.name, "/", qualified);
    if (find(c->checked, f->package, f->module->name, f->name)) {
        named(c, at, "` is already declared");
    }
    if (token_of(n, R_VARIADIC) || child(n, R_FROM) || child(n, R_GENERICS) || child(n, R_USES) ||
        child(n, R_WHEN) || child(n, R_ATTRIBUTES) || tag_of(n, R_LINKAGE) == V_EXTERN ||
        tag_of(n, R_SAFETY) == V_UNSAFE || !child(n, R_BODY)) {
        unsupported(c, n);
        return;
    }
    f->result = child(n, R_RET) ? read_type(c, child(n, R_RET)) : unit;
    const Node *params = child(n, R_PARAMS);
    f->arity = count(params);
    f->params = NEW(c->arena, Binding, f->arity);
    for (size_t i = 0; i < f->arity; i++, params = params->next) {
        const Token *token = token_of(params, R_NAME);
        Binding *b = &f->params[i];
        *b = (Binding){.name = text(c, token),
                       .at = token,
                       .type = read_type(c, required(params, R_TY)),
                       .mutable = tag_of(params, R_MUTABILITY) == V_MUTABLE,
                       .outer = i ? &f->params[i - 1] : NULL,
                       .slot = i + 1};
        for (Binding *other = b->outer; other; other = other->outer) {
            if (!strcmp(b->name, other->name)) {
                named(c, token, "` is already declared");
                break;
            }
        }
    }
    if (!strcmp(f->name, "main") && !strcmp(f->module->name, "main")) {
        if (f->arity || (f->result.kind != UNIT && strcmp(f->result.name, "u8") != 0)) {
            diagnose(c->syntax,
                     (Problem){.span = at->span,
                               .text = "`main` takes the heap, `heap: Heap`, or nothing, and "
                                       "returns nothing, a `u8` or a `Result` of either"});
        }
        if (f->package->built) {
            c->checked->entry = f;
        }
    }
}

bool check(Checked *checked) {
    Program *program = checked->program;
    Checker state = {.checked = checked, .arena = program->arena};
    Checker *c = &state;
    size_t built = 0;
    for (Package *p = program->packages; p; p = p->next) {
        if (p->built) {
            ++built;
        }
    }
    Function **tail = &checked->functions;
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->syntax = &m->syntax;
            if (child(m->root, R_WHEN)) {
                unsupported(c, m->root);
            }
            for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
                if (n->kind == N_USE) {
                    continue;
                }
                if (n->kind != N_FN) {
                    unsupported(c, n);
                    continue;
                }
                Function *fn = NEW(c->arena, Function, 1);
                *fn = (Function){.node = n, .package = p, .module = m};
                fn->index = checked->count++;
                declare(c, fn, built);
                *tail = fn;
                tail = &fn->next;
            }
        }
    }
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            if (m->syntax.problem_count) {
                return false;
            }
        }
    }
    Function *f = checked->functions;
    for (Package *p = program->first; p; p = p->following) {
        for (Module *m = p->modules; m; m = m->next) {
            c->syntax = &m->syntax;
            c->uses = NULL;
            for (const Node *item = child(m->root, R_ITEMS); item; item = item->next) {
                if (item->kind == N_USE) {
                    resolve_use(c, p, m, item);
                }
            }
            while (f && f->module == m) {
                c->function = f;
                c->bindings = f->arity ? &f->params[f->arity - 1] : NULL;
                f->body = check_expr(c, required(f->node, R_BODY), f->result);
                f = f->next;
            }
        }
    }
    return true;
}
