#include "condition.h"
#include "marker_kind.h"
#include "sema/check/circle.h"
#include "sema/check/comptime.h"
#include "sema/check/inference.h"
#include "sema/check/reflection.h"
#include "sema/mir/lower.h"
#include "sema/types/instance.h"
#include "sema/types/named_values.h"
#include "stated_types.h"
#include "traits.h"
#include <assert.h>
#include <string.h>

const Parameter *parameter_named(Generics g, const char *name) {
    // One written with a name of the language's is refused, and the name stays what it is.
    if (reserved_name(name)) {
        return NULL;
    }
    for (size_t i = 0; i < g.count; ++i) {
        if (!strcmp(g.params[i]->name, name)) {
            return g.params[i];
        }
    }
    return NULL;
}
bool check_impl_parameters(Checker *c, Generics used) {
    bool whole = true;
    for (size_t i = 0; i < used.count; ++i) {
        if (used.args[i].type.kind != UNKNOWN) {
            continue;
        }
        const Node *param = used.params[i]->node;
        const char *declaration = copy_text(c->arena, span_text(c->syntax, span_of(param)));
        check_error(c, param,
                    combine(c->arena, "`", declaration,
                            "` is a parameter of the impl that its header does not name"));
        whole = false;
    }
    return whole;
}
static size_t count(const Node *list) {
    size_t total = 0;
    for (const Node *p = list; p; p = p->next) {
        ++total;
    }
    return total;
}
static bool is_text(Type type) {
    return type.kind == SHARED_REF && element_of(type)->kind == STR_TYPE;
}
// The type of a value parameter of `owner`, written at `n`, or the unknown one, which is told of.
static Type value_type(Checker *c, const Node *n, const Node *owner) {
    const Node *of = n->kind == N_UNARY && tag_of(n, R_OP) == V_REF ? required(n, R_OPERAND) : NULL;
    if (of && of->kind == N_NAME && !strcmp(token_text(c->syntax, of->first), "Str")) {
        if (owner->kind == N_FN) {
            return reference_to(c->arena, SHARED_REF, primitive("Str"));
        }
        check_error(c, n, "a `&Str` is a value parameter of a function alone, and none of a type");
        return unknown_type();
    }
    Type type = n->kind == N_NAME ? primitive(token_text(c->syntax, n->first)) : unknown_type();
    if (type.kind == SIGNED || type.kind == UNSIGNED) {
        return type;
    }
    check_error(c, n, "a value parameter is of an integer type, or a `&Str` of a function");
    return unknown_type();
}
typedef struct {
    const Expr *literal;
    size_t at;
} TextArgument;
static uint64_t text_hash(Text text) {
    uint64_t hash = text.length;
    for (size_t i = 0; i < text.length; ++i) {
        hash = hashed(hash, (unsigned char)text.data[i]);
    }
    return hash;
}
static bool has_text(const void *known, const void *text) {
    return same_text(((const TextArgument *)known)->literal->value.text, *(const Text *)text);
}
Argument literal_argument(Checker *c, const Expr *e) {
    if (!is_text(e->type)) {
        return (Argument){.type = e->type, .bits = e->value.bits};
    }
    Checked *checked = c->checked;
    const Text text = e->value.text;
    const uint64_t hash = text_hash(text);
    const TextArgument *known = interned(&checked->texts, hash, has_text, &text);
    if (!known) {
        Arena *arena = checked->program->arena;
        Expr *literal = NEW(arena, Expr, 1);
        *literal = *e;
        TextArgument *made = NEW(arena, TextArgument, 1);
        *made = (TextArgument){.literal = literal, .at = promote(checked, literal)};
        intern(arena, &checked->texts, hash, made);
        known = made;
    }
    return (Argument){.type = e->type, .bits = known->at, .text = known->literal};
}
const char *expected_value(Arena *arena, Type type) {
    return combine(arena, combine(arena, "expected a `", type.name, "`: "),
                   is_text(type) ? "a text" : "an integer literal",
                   ", a value parameter of the type, or a comptime value of it");
}
Generics parameters(Checker *c, Generics outer, const Node *owner) {
    const Node *list = child(owner, R_GENERICS);
    if (!list) {
        return outer;
    }
    const size_t total = outer.count + count(list);
    Generics g = {.params = (Parameter **)NEW(c->arena, Parameter *, total),
                  .args = NEW(c->arena, Argument, total),
                  .count = outer.count};
    for (size_t i = 0; i < outer.count; i++) {
        g.params[i] = outer.params[i];
        g.args[i] = outer.args[i];
    }
    const Node *first_default = NULL;
    for (const Node *n = list; n; n = n->next) {
        const Token *at = token_of(n, R_NAME);
        const char *name = token_text(c->syntax, at);
        const bool declares = check_name(c->syntax, at, name);
        if (declares) {
            const Parameter *old = parameter_named(g, name);
            if (old) {
                redeclared(c->syntax, at, name, token_of(old->node, R_NAME));
            }
        }
        Parameter *p = NEW(c->arena, Parameter, 1);
        // Every use of a name of the language's is that, so what one refused stands for is not
        // known.
        *p = (Parameter){.name = name,
                         .node = n,
                         .index = g.count,
                         .by_value = owner->kind != N_STRUCT && owner->kind != N_ENUM,
                         .unread_bound = !declares && owner->kind == N_FN};
        const Node *def = child(n, R_DEFAULT);
        if (def && owner->kind != N_STRUCT && owner->kind != N_ENUM) {
            check_error(c, def,
                        "only a struct's or an enum's type parameter takes a default: a function's "
                        "argument left out is inferred");
        } else if (def && !first_default) {
            first_default = n;
        } else if (!def && first_default) {
            diagnose(c->syntax,
                     (Problem){.span = span_of(n),
                               .text = "a parameter after one with a default has one too",
                               .note_file = &c->syntax->file,
                               .note_span = span_of(first_default),
                               .note = "a default is given here"});
        }
        Argument arg = {.type = {.kind = TYPE_PARAM, .name = name, .data.parameter = p}};
        if (n->kind == N_VALUE_PARAM) {
            Type type = value_type(c, required(n, R_TY), owner);
            if (type.kind == UNKNOWN) {
                p->invalid_bound = true;
                type = primitive("usize");
            }
            p->value_type = type;
            arg = (Argument){.symbol = p, .type = type};
        } else {
            for (const Node *attr = child(n, R_ATTRIBUTES); attr; attr = attr->next) {
                const MarkerKind kind = marker_kind(c->syntax, attr);
                if (kind == MARK_UNSIZED) {
                    p->unsized = true;
                } else if (kind == MARK_MUST_CLOSE) {
                    p->must_close = true;
                } else if (kind == MARK_EXACT && !p->exact && takes_marker(kind, n, owner)) {
                    p->exact = attr;
                }
            }
        }
        g.params[g.count] = p;
        g.args[g.count++] = arg;
    }
    return g;
}
bool wrong_value_type(Generics g) {
    for (size_t i = 0; i < g.count; ++i) {
        const Parameter *p = g.params[i];
        if (p->node && p->node->kind == N_VALUE_PARAM && p->invalid_bound) {
            return true;
        }
    }
    return false;
}
static bool is_declared(const Checker *c, const char *name) {
    return local_binding(c, name) || parameter_named(c->generics, name) || reserved_name(name) ||
           item_named(c->module, name);
}
static bool value_taken(Checker *c, const Node *at) {
    if (c->kept) {
        c->kept->value = true;
        return true;
    }
    if (c->reading_header) {
        check_error(c, at,
                    "the header of an `impl` and a bound name no comptime value, as they are read "
                    "before one is computed: write the number");
        return false;
    }
    return true;
}
// Whether `type`, which is kept and names `names`, is one that may be written at `at`. In another
// that is kept it is that one that names them, and in a header or a bound it is no such type. What
// is wrong with it is told of where it is declared, and what an associated type leaves unknown is
// not wrong.
bool taken_in_header(Checker *c, const Node *at, Type type, KeptNames names) {
    if (type.kind == UNKNOWN && !names.associated && !names.member && !names.wrong_value) {
        return false;
    }
    if (c->kept && names.member) {
        c->kept->member = at;
    }
    if (names.associated) {
        if (c->kept) {
            c->kept->associated = at;
        } else if (c->reading_header) {
            check_error(c, at,
                        "this type leaves out an argument that is an associated type by its "
                        "default, and the header of an `impl` and a bound name none: write the "
                        "argument");
        }
        if (c->reading_header) {
            return false;
        }
    }
    return !names.value || value_taken(c, at);
}
// Whether `base`, a declared name before a dot, may name a module, a type or an effect, whose value
// stands after it.
static bool may_own(const Checker *c, const Node *base) {
    const char *name = token_text(c->syntax, base->first);
    if (parameter_named(c->generics, name)) {
        return false;
    }
    const Item *item = item_named(c->module, name);
    if (!item || !item->node) {
        const Binding *local = local_binding(c, name);
        return !local || local->constant;
    }
    return type_name(item) || (item->node->kind != N_FN && item->node->kind != N_TRAIT &&
                               item->node->kind != N_COMPTIME_LET);
}
// Whether `site`, where the struct or enum `item` is named as a type, writes as many arguments as
// it takes.
static bool all_stated(Checker *c, const Item *item, const Node *site) {
    const Node *n = site->kind == N_CALL ? required(site, R_CALLEE) : site;
    const Generics g = item->value.record->generics;
    const size_t written = n->kind == N_GENERIC ? count(child(n, R_ARGS)) : 0;
    size_t min = g.count;
    while (min && child(g.params[min - 1]->node, R_DEFAULT)) {
        --min;
    }
    if (written >= min && written <= g.count) {
        return true;
    }
    wrong_generic_count(c, site, item->name, min, g.count, written);
    if (written < min) {
        Generics given = fresh_arguments(c->arena, g);
        (void)read_arguments(c, n, item->name, given, 0, g.count);
    }
    return false;
}
static bool text_argument(Checker *c, const Node *n, Type type, Argument *out) {
    for (const Node *p = child(n, R_PIECES); p; p = p->next) {
        if (p->kind == N_SUBST) {
            check_error(c, n, expected_value(c->arena, type));
            return false;
        }
    }
    const Expr *e = check_string(c, n, type);
    if (e->type.kind == UNKNOWN) {
        return false;
    }
    *out = literal_argument(c, e);
    return true;
}
// What is read of a type at `n`: the name of a field, or the index of a variant.
static bool reflected_argument(Checker *c, const Node *n, Reflected read, Type type,
                               Argument *out) {
    if (read.kind == REFLECT_TEXT || read.kind == REFLECT_INDEX) {
        const Expr *e = reflected_value(c, n);
        if (same_type(e->type, type)) {
            *out = literal_argument(c, e);
            return true;
        }
    }
    check_error(c, n, expected_value(c->arena, type));
    return false;
}
bool read_generic_value(Checker *c, const Node *n, Type type, Argument *out) {
    if (n->kind == N_STATED_TYPE) {
        stated_elsewhere(c, n);
        return false;
    }
    if (n->kind == N_STR && is_text(type)) {
        return text_argument(c, n, type, out);
    }
    const Reflected read = read_reflected(c, n);
    if (read.kind == INVALID_REFLECTION) {
        return false;
    }
    if (read.kind != NOT_REFLECTED && (n->kind == N_FIELD || read.kind != REFLECT_TYPE)) {
        return reflected_argument(c, n, read, type, out);
    }
    Constant *constant = NULL;
    const Item *value = NULL;
    if (n->kind == N_NAME) {
        const char *name = token_text(c->syntax, n->first);
        const Binding *binding = local_binding(c, name);
        const Parameter *param = parameter_named(c->generics, name);
        if (binding) {
            if (!binding->constant) {
                check_error(
                    c, n,
                    combine(c->arena, "`", name,
                            "` is no comptime value: it is known only as the program runs"));
                return false;
            }
            constant = binding->constant;
        } else if (param) {
            if (same_type(param->value_type, type)) {
                *out = c->generics.args[param->index];
                return true;
            }
        } else if (!strcmp(name, "Self")) {
            if (type_expression(c, n).kind == UNKNOWN) {
                return false;
            }
        } else if (!reserved_name(name)) {
            value = lookup_item(c->module, n);
            if (!value || !value->node) {
                return false;
            }
        }
    } else if (n->kind == N_FIELD && required(n, R_BASE)->kind == N_NAME) {
        const char *name = token_text(c->syntax, n->first);
        const Item *base = item_named(c->module, name);
        if (base) {
            if (!base->node) {
                return false;
            }
            if (base->node->kind == N_FILE) {
                value = lookup_item(c->module, n);
                if (!value || !value->node) {
                    return false;
                }
            }
        }
    }
    if (constant || (value && value->node->kind == N_COMPTIME_LET)) {
        // One is meant, whatever is wrong with what is named.
        *out =
            is_text(type)
                ? literal_argument(
                      c, &(Expr){.kind = LITERAL, .node = n, .type = type, .value.text.data = ""})
                : (Argument){.type = type};
    }
    if (value && type_name(value)) {
        // What it names is nothing to where it stands, which takes no type.
        KeptNames names = {0}, *outer = c->kept;
        c->kept = &names;
        const bool wrong = named_type(c, value, n).kind == UNKNOWN;
        c->kept = outer;
        if (wrong) {
            return false;
        }
        if (c->checked->named.collecting && value->value.constant->references) {
            // Whether it is wrong itself hangs on the values it names.
            *out = value_parameter(c, value->value.constant, n, type);
            return c->collect != NULL;
        }
    } else if (value && value->node->kind == N_COMPTIME_LET) {
        constant = value->value.constant;
    }
    if (constant || n->kind == N_FIELD) {
        const Node *base = n->kind == N_FIELD ? required(n, R_BASE) : n;
        if (base->kind == N_NAME && equals(spelling(c->syntax, base->first), "Self") &&
            type_expression(c, base).kind == UNKNOWN) {
            return false;
        }
        if (base->kind == N_NAME && !is_declared(c, token_text(c->syntax, base->first))) {
            (void)lookup_item(c->module, base);
            return false;
        }
        if (n->kind == N_FIELD && base->kind == N_NAME && !may_own(c, base)) {
            no_module(c->syntax, base);
            return false;
        }
        if (!value_taken(c, n)) {
            return false;
        }
        const Node *head = base->kind == N_GENERIC ? required(base, R_BASE) : base;
        const Item *owner = constant ? NULL : path_item(c->module, head);
        if (owner && owner->node &&
            (owner->node->kind == N_STRUCT || owner->node->kind == N_ENUM) &&
            !all_stated(c, owner, base)) {
            return false;
        }
        if (base->kind == N_GENERIC && head->kind == N_NAME) {
            const char *name = token_text(c->syntax, head->first);
            if ((primitive(name).kind != UNKNOWN || !strcmp(name, "Self") || type_name(owner)) &&
                type_expression(c, base).kind == UNKNOWN) {
                return false;
            }
        }
    }
    if (c->collect && constant) {
        *out = value_parameter(c, constant, n, type);
        return true;
    }
    if (!constant && n->kind == N_FIELD && c->kept) {
        c->kept->member = n;
        if (c->reading_header) {
            // The blocks that may declare it are not read yet.
            return false;
        }
    }
    Expr *e = constant             ? computed(c, constant, n)
              : n->kind == N_FIELD ? associated_value(c, n, AS_TYPE_ARGUMENT)
                                   : NULL;
    if (!e && n->kind == N_FIELD) {
        const Node *base = required(n, R_BASE);
        const Node *head = base->kind == N_GENERIC ? required(base, R_BASE) : base;
        const char *name = head->kind == N_NAME ? token_text(c->syntax, head->first) : "";
        if (primitive(name).kind != UNKNOWN || !strcmp(name, "Array") ||
            (base->kind == N_NAME && type_name(item_named(c->module, name)))) {
            const Type owner = read_type(c, base);
            if (owner.kind != UNKNOWN) {
                no_member_constant(c, n, owner.name);
            }
            return false;
        }
        const char *root = token_text(c->syntax, n->first);
        if (parameter_named(c->generics, root) ||
            (local_binding(c, root) && !item_named(c->module, root))) {
            no_module(c->syntax, base);
            return false;
        }
        if (!lookup_item(c->module, n)) {
            return false;
        }
    }
    if (e) {
        if (out->type.kind == UNKNOWN) {
            out->type = type;
        }
        if (c->function && (e->kind != LITERAL || !same_type(e->type, type))) {
            c->function->invalid_value = true;
        }
        if (e->type.kind == UNKNOWN) {
            return false;
        }
        if (e->kind == LITERAL && same_type(e->type, type)) {
            *out = literal_argument(c, e);
            return true;
        }
    }
    uint64_t bits = 0;
    if (!is_text(type) && read_integer(c, n, type, &bits)) {
        *out = (Argument){.type = type, .bits = bits};
        return true;
    }
    if (e && c->kept) {
        c->kept->wrong_value = true;
    }
    check_error(c, n, expected_value(c->arena, type));
    return false;
}
void wrong_generic_count(Checker *c, const Node *at, const char *name, size_t min, size_t max,
                         size_t written) {
    Buffer message = {.arena = c->arena};
    write_string(&message, "`");
    write_string(&message, name);
    write_string(&message, "` takes ");
    if (min < max) {
        decimal(&message, min);
        write_string(&message, " to ");
    }
    decimal(&message, max);
    write_string(&message,
                 max == 1 && min == max ? " generic argument, and " : " generic arguments, and ");
    decimal(&message, written);
    write_string(&message, written == 1 ? " is written" : " are written");
    repeat(&message, 0, 1);
    check_error(c, at, message.data);
}
typedef enum { USED_AS_ARGUMENT, USED_AS_ELEMENT, USED_AS_VALUE, USED_AS_GENERIC } TypeUse;
typedef struct ArgumentUse ArgumentUse;
struct ArgumentUse {
    TypeUse use;
    const Node *at;
    Module *module;
    const char *name;
    const Parameter *param;
    Type type;
    ValueRef *references;
    ArgumentUse *next;
};
static void defer_argument(Checker *c, TypeUse as, const Node *at, const char *name,
                           const Parameter *param, Type type) {
    ArgumentUse *use = NEW(c->arena, ArgumentUse, 1);
    *use = (ArgumentUse){.use = as,
                         .at = at,
                         .module = c->module,
                         .name = name,
                         .param = param,
                         .type = type,
                         .references = c->collect ? c->collect->first : NULL,
                         .next = c->checked->arguments};
    c->checked->arguments = use;
}
void refuse_unsized(Checker *c, const Node *at, Type type) {
    if (c->collect && c->collect->first) {
        defer_argument(c, USED_AS_VALUE, at, NULL, NULL, type);
        return;
    }
    check_error(c, at,
                combine(c->arena, "`", type.name,
                        "` has no size of its own, so it is held behind a reference or a pointer"));
}
void refuse_generic(Checker *c, const Node *at, Type type) {
    // A wrong length may yet be why the name is no struct's.
    if (c->collect && c->collect->first) {
        defer_argument(c, USED_AS_GENERIC, at, NULL, NULL, type);
        return;
    }
    check_error(c, at, "this takes no generic arguments");
}
bool accepts_argument(Checker *c, const Node *at, const char *name, const Parameter *p, Type type) {
    const bool too_large = unsized(type) && !p->unsized;
    if (!too_large && !p->must_close && !c->checked->holdings_ready) {
        defer_argument(c, USED_AS_ARGUMENT, at, name, p, type);
        return true;
    }
    if (!too_large && (p->must_close || !must_close(type))) {
        return true;
    }
    if (c->collect && c->collect->first) {
        defer_argument(c, USED_AS_ARGUMENT, at, name, p, type);
        return true;
    }
    const char *prefix =
        combine(c->arena, "`", type.name,
                too_large ? "` has no size of its own, and `" : "` is must-close, and `");
    const char *subject = combine(c->arena, prefix, p->name, "` of `");
    check_error(c, at,
                combine(c->arena, subject, name,
                        too_large
                            ? "` takes no such type: a parameter marked `@unsized` does"
                            : "` takes no must-close type: a parameter marked `@must_close` does"));
    return false;
}
// Holds what an array or a slice holds to what its values are.
void check_element(Checker *c, const Node *at, Type type) {
    if (type.kind == UNKNOWN) {
        return;
    }
    const bool sized = !unsized(type);
    if ((c->collect && c->collect->first) || (sized && !c->checked->holdings_ready)) {
        defer_argument(c, USED_AS_ELEMENT, at, NULL, NULL, type);
        return;
    }
    if (!sized) {
        check_error(c, at,
                    combine(c->arena, "`", type.name,
                            "` has no size of its own, and an array's values each have one: it "
                            "holds references to such values"));
    } else if (must_close(type)) {
        check_error(c, at,
                    combine(c->arena, "`", type.name,
                            "` is must-close, and an array holds no must-close values: no pattern "
                            "takes one apart"));
    }
}
bool accepts_arguments(Checker *c, const Node *at, Type type) {
    const Generics g = named_record(type)->generics;
    bool valid = require_bounds(c, at, g);
    for (size_t i = 0; i < g.count; i++) {
        valid =
            accepts_argument(c, at, named_record(type)->item->name, g.params[i], g.args[i].type) &&
            valid;
    }
    return valid;
}
static void check_argument_use(Checker *c, const ArgumentUse *a) {
    Checker use = {
        .arena = c->arena, .checked = c->checked, .module = a->module, .syntax = a->module->syntax};
    const Type type = right_whole(with_values(&use, a->references, a->type));
    if (type.kind == UNKNOWN) {
        return;
    }
    switch (a->use) {
    case USED_AS_ARGUMENT:
        (void)accepts_argument(&use, a->at, a->name, a->param, type);
        break;
    case USED_AS_ELEMENT:
        check_element(&use, a->at, type);
        break;
    case USED_AS_VALUE:
        refuse_unsized(&use, a->at, type);
        break;
    case USED_AS_GENERIC:
        refuse_generic(&use, a->at, type);
        break;
    }
}
void check_argument_uses(Checker *c) {
    c->checked->holdings_ready = true;
    ArgumentUse *next = NULL;
    ArgumentUse *with_names = NULL;
    for (ArgumentUse *a = c->checked->arguments; a; a = next) {
        next = a->next;
        if (a->references) {
            a->next = with_names;
            with_names = a;
        } else {
            check_argument_use(c, a);
        }
    }
    c->checked->arguments = with_names;
}
void settle_argument_uses(Checker *c) {
    assert(!c->checked->named.collecting);
    for (const ArgumentUse *a = c->checked->arguments; a; a = a->next) {
        check_argument_use(c, a);
    }
    c->checked->arguments = NULL;
}
bool read_argument(Checker *c, const Node *n, const char *name, const Parameter *p, Argument *out) {
    if (p->node->kind == N_VALUE_PARAM) {
        return read_generic_value(c, n, p->value_type, out);
    }
    const bool outer = c->indirect;
    c->indirect = outer || p->unsized || !p->by_value;
    const Type ty = type_expression(c, n);
    c->indirect = outer;
    *out = (Argument){.type = ty};
    if (ty.kind == UNKNOWN) {
        return false;
    }
    (void)accepts_argument(c, n, name, p, ty);
    return true;
}
bool read_arguments(Checker *c, const Node *at, const char *name, Generics args, size_t first,
                    size_t total) {
    const Node *callee = at->kind == N_CALL ? required(at, R_CALLEE) : at;
    const Node *owner = callee->kind == N_FIELD ? required(callee, R_BASE) : callee;
    const Node *list = owner->kind == N_GENERIC ? child(owner, R_ARGS) : NULL;
    const size_t written = count(list);
    if (written > total) {
        wrong_generic_count(c, owner, name, total, total, written);
        return false;
    }
    size_t i = first;
    bool valid = true;
    for (const Node *n = list; n; n = n->next, ++i) {
        valid = read_argument(c, n, name, args.params[i], &args.args[i]) && valid;
    }
    return valid;
}
void settle_default(Checker *c, Parameter *p) {
    if (p->default_state != DEFAULT_READ || !p->default_references) {
        return;
    }
    Checker inner = {.checked = c->checked, .arena = c->arena, .kept = &p->default_names};
    p->fallback = with_values(&inner, p->default_references, p->fallback);
    p->default_references = NULL;
}
bool unread(const Checker *c, size_t errors_before) {
    if (!c->reading_header) {
        return false;
    }
    if (c->syntax->error_count != errors_before) {
        c->kept->member = NULL;
    }
    return c->kept->associated || c->kept->member;
}
static Type read_fallback(Checker *c, const Item *item, Parameter *p) {
    Checker inner = {.checked = c->checked,
                     .arena = c->arena,
                     .module = item->module,
                     .syntax = item->module->syntax,
                     .generics = item->value.record->generics,
                     .indirect = true,
                     .kept = &p->default_names,
                     .reading_header = c->reading_header,
                     .type_depth = c->type_depth};
    // A default names the parameters before its own.
    inner.generics.count = p->index;
    const Node *def = required(p->node, R_DEFAULT);
    if (p->default_running) {
        type_cycle(c->checked, p->default_running);
        return unknown_type();
    }
    RunningType running = {.module = item->module, .at = span_of(def)};
    begin_type(c->checked, &running);
    p->default_running = &running;
    NamesInType found = {0};
    const size_t before = inner.syntax->error_count;
    const Type type = right_whole(declared_as(&inner, def, read_type, &found));
    p->default_running = NULL;
    end_type(c->checked, &running);
    p->default_references = found.first;
    if (unread(&inner, before)) {
        p->default_state = DEFAULT_PENDING;
    } else {
        p->default_state = DEFAULT_READ;
        p->fallback = type;
    }
    return type;
}
static Type fallback_of(Checker *c, const Item *item, Parameter *p) {
    const Type type = p->default_state == DEFAULT_READ ? p->fallback : read_fallback(c, item, p);
    if (!p->default_references || type.kind == UNKNOWN) {
        return type;
    }
    if (c->collect) {
        see_default(c);
    }
    if (c->checked->named.collecting) {
        return type;
    }
    settle_default(c, p);
    return p->fallback;
}
Type default_type(Checker *c, const Item *item, Parameter *p) {
    const Type type = fallback_of(c, item, p);
    if (!c->indirect && p->by_value) {
        read_held(c, type);
    }
    return type;
}
static bool gives_parameter(Type type) {
    if (element_if_any(type)) {
        return gives_parameter(*element_of(type));
    }
    if (has_signature(type)) {
        return depends_on_arguments(type);
    }
    if (type.kind == TUPLE_TYPE) {
        for (size_t i = 0; i < named_record(type)->count; ++i) {
            if (gives_parameter(named_record(type)->members[i].type)) {
                return true;
            }
        }
        return false;
    }
    const Generics g = bound_if_any(type)    ? trait_arguments(object_bound(type))
                       : record_if_any(type) ? named_record(type)->generics
                                             : (Generics){0};
    for (size_t i = 0; i < g.count; ++i) {
        if (gives_parameter(g.args[i].type)) {
            return true;
        }
    }
    return false;
}
Type infer_instance(Checker *c, const Node *base, Record *master) {
    Generics g = fresh_arguments(c->arena, master->generics);
    if (!read_arguments(c, base, master->item->name, g, 0, g.count) || !infer_missing(c, base, g)) {
        return unknown_type();
    }
    return record_instance(c->arena, master, g);
}

Type read_instance(Checker *c, const Item *item, const Node *site) {
    const Node *n = site->kind == N_CALL ? required(site, R_CALLEE) : site;
    Record *master = item->value.record;
    const Generics g = master->generics;
    if (!all_stated(c, item, site)) {
        return unknown_type();
    }
    const size_t written = n->kind == N_GENERIC ? count(child(n, R_ARGS)) : 0;
    Generics args = fresh_arguments(c->arena, g);
    if (!read_arguments(c, n, item->name, args, 0, g.count)) {
        return unknown_type();
    }
    for (size_t i = written; i < g.count; i++) {
        const Type ty = default_type(c, item, g.params[i]);
        if (!taken_in_header(c, n, ty, g.params[i]->default_names) || ty.kind == UNKNOWN) {
            return unknown_type();
        }
        if (c->field && gives_parameter(ty)) {
            const char *name = copy_text(c->arena, span_text(c->syntax, span_of(n)));
            check_error(c, n,
                        combine(c->arena, "a default of `", name,
                                "` is a `fn` that gives or takes a parameter of the type, and a "
                                "field's type writes such an argument out"));
            return unknown_type();
        }
        args.args[i].type = substitute(c->arena, args, ty);
    }
    (void)require_bounds(c, site, args);
    return record_instance(c->arena, master, args);
}
bool complete_arguments(Checker *c, const Node *n, Generics args) {
    bool complete = true;
    for (size_t i = 0; i < args.count; i++) {
        if (args.args[i].type.kind == UNKNOWN) {
            cannot_infer(c, n, args.params[i]->name);
            complete = false;
        }
    }
    return complete;
}
