#include "lang_shape.h"
#include "checker.h"
#include "declare.h"
#include "lang.h"
#include "on_demand.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/method.h"
#include "sema/types/type.h"
#include "shape.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

// Traits whose items that the compiler does not call have a default.
static bool builtin_operator(Lang which) {
    return (which >= LI_ADD && which <= LI_ORD) || which == LI_SHOW || which == LI_PARSE ||
           which == LI_HASH || which == LI_INTO_ITERATOR;
}
static const char *separator(size_t i, size_t count) {
    return i == 0 ? "" : i + 1 == count ? " and " : ", ";
}
static void write_quoted(Buffer *out, const ItemShape *shape, const Node *n) {
    write_string(out, "`");
    write_shape(out, shape, span_of(n));
    write_string(out, "`");
}
static const Token *name_in(const Node *n) {
    return n->kind == N_FIELD_DECL ? required(n, R_NAME)->first : token_of(n, R_NAME);
}
// Whether the library names the field `n` as it likes.
static bool any_name(const ItemShape *shape, const Node *n) {
    return equals(spelling(shape->syntax, name_in(n)), "any");
}
static void write_variant(Buffer *out, const ItemShape *shape, const Node *variant) {
    const Node *fields = child(variant, R_FIELDS);
    const size_t count = node_count(fields);
    write_string(out, "`");
    write_string(out, token_text(shape->syntax, name_in(variant)));
    write_string(out, count ? "`, with " : "`, with none");
    if (fields && any_name(shape, fields)) {
        assert(count == 1);
        write_string(out, "one field of type ");
        write_quoted(out, shape, required(fields, R_TY));
        return;
    }
    size_t i = 0;
    for (const Node *n = fields; n; n = n->next, ++i) {
        write_string(out, separator(i, count));
        write_quoted(out, shape, n);
    }
}
static const Node *parts_of(const ItemShape *shape) {
    const Role role = shape->item->kind == N_ENUM     ? R_VARIANTS
                      : shape->item->kind == N_STRUCT ? R_MEMBERS
                                                      : R_ITEMS;
    return child(shape->item, role);
}
static void describe(Buffer *out, const ItemShape *shape) {
    const NodeKind kind = shape->item->kind;
    write_string(out, "`");
    write_string(out, token_text(shape->syntax, name_in(shape->item)));
    if (kind == N_FN) {
        write_string(out, "` is the function ");
        write_quoted(out, shape, shape->item);
        return;
    }
    const Node *generics = child(shape->item, R_GENERICS);
    for (const Node *p = generics; p; p = p->next) {
        write_string(out, p == generics ? "<" : ", ");
        write_string(out, token_text(shape->syntax, name_in(p)));
    }
    write_string(out, generics ? ">" : "");
    write_string(out, kind == N_ENUM    ? "` has the variants "
                      : kind == N_TRAIT ? "` is a trait with "
                                        : "` is a struct with the fields ");
    const Node *parts = parts_of(shape);
    const size_t count = node_count(parts);
    if (!count) {
        write_string(out, "no item");
    }
    size_t i = 0;
    for (const Node *n = parts; n; n = n->next, ++i) {
        if (kind == N_ENUM) {
            write_string(out, !i ? "" : i + 1 == count ? ", and " : ", ");
            write_variant(out, shape, n);
            continue;
        }
        write_string(out, separator(i, count));
        if (n->kind == N_FN) {
            write_string(out, "the function `");
            write_shape(out, shape, (Span){name_in(n)->span.start, span_of(n).end});
            write_string(out, "`");
            continue;
        }
        if (n->kind == N_ASSOC_TYPE) {
            write_string(out, "the associated type `");
            write_string(out, token_text(shape->syntax, name_in(n)));
            write_string(out, "`");
            continue;
        }
        write_quoted(out, shape, n);
    }
}
// Whether `fields` are those that the list `form` has, by name and type.
static bool fields_fit(const Within *within, const Node *form, const Member *fields, size_t count) {
    const ItemShape *shape = &within->shape;
    if (count != node_count(form)) {
        return false;
    }
    for (size_t i = 0; i < count; ++i, form = form->next) {
        if ((!any_name(shape, form) &&
             !equals(spelling(shape->syntax, name_in(form)), fields[i].name)) ||
            !type_fits(within, required(form, R_TY), fields[i].type)) {
            return false;
        }
    }
    return true;
}
static bool aggregate_shape(const Record *record, const Within *within) {
    const ItemShape *shape = &within->shape;
    const Node *part = parts_of(shape);
    if (!parameters_fit(within, child(shape->item, R_GENERICS), record->generics, 0)) {
        return false;
    }
    if (shape->item->kind == N_STRUCT) {
        return fields_fit(within, part, record->members, record->count);
    }
    if (record->variant_count != node_count(part)) {
        return false;
    }
    for (size_t i = 0; i < record->variant_count; ++i, part = part->next) {
        const Variant *variant = &record->variants[i];
        if (!equals(spelling(shape->syntax, name_in(part)), variant->name) ||
            !fields_fit(within, child(part, R_FIELDS), &record->members[variant->start],
                        variant->count)) {
            return false;
        }
    }
    return true;
}
typedef enum { SHAPE_VALID, SHAPE_WRONG, SHAPE_UNREAD } ShapeCheck;
static ShapeCheck trait_shape(const Trait *trait, const Within *within) {
    const ItemShape *shape = &within->shape;
    const Node *parts = parts_of(shape);
    if (!parameters_fit(within, child(shape->item, R_GENERICS), trait->generics, 1)) {
        return SHAPE_WRONG;
    }
    for (const Node *part = parts; part; part = part->next) {
        const char *name = token_text(shape->syntax, name_in(part));
        const Node *n = trait_item(trait, name);
        if (!n || n->kind != part->kind) {
            return SHAPE_WRONG;
        }
        if (n->kind == N_ASSOC_TYPE) {
            continue;
        }
        Function *method = method_of(trait, name);
        if (!method) {
            return SHAPE_WRONG;
        }
        signature(trait->checked, method);
        if (method->unread_signature) {
            return SHAPE_UNREAD;
        }
        // The compiler calls the functions of the others itself, from no line.
        const bool indexes = trait->lang == LI_INDEX || trait->lang == LI_INDEX_MUT;
        if ((method->panics_at_caller && !indexes) || !function_fits(within, part, method)) {
            return SHAPE_WRONG;
        }
    }
    if (parts && !builtin_operator(trait->lang)) {
        return SHAPE_VALID;
    }
    const Item *item = trait->item;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if ((n->kind != N_FN && n->kind != N_ASSOC_TYPE) ||
            (parts && n->kind == N_FN && child(n, R_BODY))) {
            continue;
        }
        const Text name = spelling(item->module->syntax, token_of(n, R_NAME));
        const Node *part = parts;
        while (part && !same_text(name, spelling(shape->syntax, name_in(part)))) {
            part = part->next;
        }
        if (!part) {
            return SHAPE_WRONG;
        }
    }
    return SHAPE_VALID;
}
static ShapeCheck check_shape(Checked *checked, const Item *item, Lang which,
                              const ItemShape *shape) {
    const Within within = {.shape = *shape, .first = item->node->kind == N_TRAIT};
    if (item->node->kind == N_TRAIT) {
        return trait_shape(item->value.trait, &within);
    }
    if (item->node->kind != N_FN) {
        const Record *record = item->value.record;
        if (record->invalid_fields) {
            return SHAPE_UNREAD;
        }
        return aggregate_shape(record, &within) ? SHAPE_VALID : SHAPE_WRONG;
    }
    Function *f = item->value.function;
    read_signature(checked, f);
    if (f->unread_signature) {
        return SHAPE_UNREAD;
    }
    if (f->panics_at_caller || !function_fits(&within, shape->item, f)) {
        return SHAPE_WRONG;
    }
    if (which == LI_NEXT_CASE || which == LI_MADE_VALUE) {
        const Item *cases = checked->lang.items[LI_TEST_CASES];
        if (!cases) {
            return SHAPE_WRONG;
        }
        Function *make = cases->value.function;
        read_signature(checked, make);
        return make->unread_signature ||
                       same_type(*element_of(f->params[f->arity - 1].type), make->result)
                   ? SHAPE_VALID
                   : SHAPE_WRONG;
    }
    const Item *alloc = checked->lang.items[LI_RUNTIME_ALLOC];
    if (which == LI_RUNTIME_FREE && alloc) {
        Function *get = alloc->value.function;
        read_signature(checked, get);
        return get->invalid || (get->arity && same_type(get->params[0].type, f->params[0].type))
                   ? SHAPE_VALID
                   : SHAPE_WRONG;
    }
    const Item *hash = checked->lang.items[LI_HASH];
    if (which == LI_HASH_NUMBER && hash) {
        Function *method = method_of(hash->value.trait, "hash");
        if (method) {
            read_signature(checked, method);
            // One that takes something else is told of there.
            if (method->arity == 2 &&
                type_fits(&within, required(child(shape->item, R_PARAMS)->next, R_TY),
                          method->params[1].type) &&
                !same_type(method->params[1].type, f->params[1].type)) {
                return SHAPE_WRONG;
            }
        }
    }
    return SHAPE_VALID;
}
void check_lang_shapes(Checked *checked) {
    bool valid = true;
    for (Lang which = LI_OPTION; which < LI_COUNT; ++which) {
        const Item *item = checked->lang.items[which];
        if (!item || item->module->scope->package->role == ROLE_EMBEDDED) {
            continue;
        }
        Syntax *s = item->module->syntax;
        const ItemShape shape = read_shape(s->arena, lang_shape(which));
        const ShapeCheck found = check_shape(checked, item, which, &shape);
        valid = valid && found == SHAPE_VALID;
        if (found == SHAPE_WRONG) {
            Buffer text = {.arena = s->arena};
            write_string(&text, "`@lang(");
            write_string(&text, lang_label(which));
            write_string(&text, ")` marks an item of another shape: ");
            describe(&text, &shape);
            if (item->node->kind == N_TRAIT && builtin_operator(which)) {
                write_string(&text, ", and any other item is a function with a default");
            }
            repeat(&text, 0, 1);
            diagnose(s, (Problem){.span = item->at->span, .text = text.data});
        }
        if (which == LI_SHOW) {
            valid = require_lang(s, &checked->lang, LI_SHOW_PIECE, item->at->span,
                                 "a number is shown by") &&
                    valid;
        } else if (which == LI_PARSE) {
            valid = require_lang(s, &checked->lang, LI_PARSE_ERROR, item->at->span,
                                 "a number is read by") &&
                    valid;
            valid = require_lang(s, &checked->lang, LI_PARSE_NUMBER, item->at->span,
                                 "a number is read by") &&
                    valid;
        } else if (which == LI_HASH) {
            valid = require_lang(s, &checked->lang, LI_HASH_NUMBER, item->at->span,
                                 "a number is hashed by") &&
                    valid;
        }
    }
    checked->lang.wrong = !valid;
}
