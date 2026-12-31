#include "variant.h"
#include "call.h"
#include "construct.h"
#include "expr.h"
#include "methods.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/resolve/lang.h"
#include "sema/resolve/path.h"
#include "sema/resolve/record.h"
#include "sema/resolve/type_name.h"
#include "sema/resolve/warnings.h"
#include "sema/types/instance.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <string.h>

static Type owner_of(Checker *c, const Node *base) {
    const Node *id = base->kind == N_GENERIC ? required(base, R_BASE) : base;
    const char *name = token_text(c->syntax, id->first);
    if (id->kind == N_NAME && !strcmp(name, "Self") && c->function) {
        return c->function->owner;
    }
    const ItemPath path = read_path(c, id);
    if (!path.item || (path.item->node->kind != N_ENUM && !type_name(path.item))) {
        return unknown_type();
    }
    const Item *item = item_at_path(c->module, id, path);
    if (!item) {
        return unknown_type();
    }
    return type_name(item) ? named_type(c, item, base) : declared_type(c, item);
}
bool names_variant(Checker *c, const Node *id) {
    if (id->kind == N_NAME) {
        return implicit_variant(spelling(c->syntax, id->first)) != LI_NONE;
    }
    if (id->kind != N_FIELD) {
        return false;
    }
    const Type owner = owner_of(c, required(id, R_BASE));
    return owner.kind == ENUM_TYPE &&
           variant_named(record_of(owner), token_text(c->syntax, token_of(id, R_NAME)));
}
Constructor constructor(Checker *c, const Node *n, Type want, Construction use) {
    const Node *id = n->kind == N_CALL ? required(n, R_CALLEE) : n;
    if (use != PATTERN_CONSTRUCTOR && id->kind == N_FIELD && token_of(id, R_NAME)->kind == T_MOVE) {
        return (Constructor){0};
    }
    const Node *base = id->kind == N_FIELD ? required(id, R_BASE) : id;
    Type type = want;
    if (id->kind == N_NAME) {
        const Lang lang = implicit_variant(spelling(c->syntax, id->first));
        if (lang == LI_NONE) {
            return (Constructor){0};
        }
        const Item *item =
            require_lang(c->syntax, &c->checked->lang, lang, id->first->span, "this names");
        if (!item) {
            return (Constructor){.type = unknown_type(), .base = base};
        }
        type = declared_type(c, item);
    } else if (id->kind == N_FIELD) {
        type = owner_of(c, base);
    } else if (id->kind != N_VARIANT_NAME) {
        return (Constructor){0};
    } else if (use != PATTERN_CONSTRUCTOR && type.kind == ENUM_TYPE) {
        type = declared_type(c, record_of(type)->item);
    }
    const Token *token = id->kind == N_NAME ? id->first : token_of(id, R_NAME);
    const char *name = token_text(c->syntax, token);
    if (type.kind != ENUM_TYPE) {
        return (Constructor){0};
    }
    const Record *record = record_of(type);
    const Variant *variant = record->invalid_fields ? NULL : variant_named(record, name);
    if (!variant) {
        if (use != PATTERN_CONSTRUCTOR && id->kind == N_FIELD) {
            // A function is no value by its name alone.
            const Function *own = associated_item(c->checked, type, name);
            if ((n->kind == N_CALL && use != MARKER_CONSTRUCTOR) ||
                (own && own->node->kind == N_COMPTIME_LET)) {
                return (Constructor){0};
            }
        }
        if (record->invalid_fields) {
            return (Constructor){.type = unknown_type(), .base = base};
        }
        const char *start = combine(c->arena, "`", record->item->name, "` has no variant `");
        diagnose(c->syntax,
                 (Problem){.span = token->span, .text = combine(c->arena, start, name, "`")});
        return (Constructor){.type = unknown_type(), .base = base};
    }
    note_use(c->module, token, record->item->module, variant->at, variant->name);
    if (use != MARKER_CONSTRUCTOR && (variant->count != 0) != (n->kind == N_CALL)) {
        const char *full = combine(c->arena, record->item->name, ".", variant->name);
        check_error(c, n,
                    combine(c->arena, "`", full,
                            variant->count ? "` has fields, which a value of it sets, as a struct's"
                                           : "` has no fields, and is written with no `()`"));
        return (Constructor){.type = unknown_type(), .base = base};
    }
    if (use == PATTERN_CONSTRUCTOR && variant->count == 1 && !arguments(c, n, 1)) {
        return (Constructor){.type = unknown_type(), .base = base};
    }
    return (Constructor){.type = type, .variant = variant, .base = base};
}
void rest_outside_pattern(Checker *c, const Node *n) {
    check_error(c, n, "`..` stands for the fields a pattern leaves out, and this is none");
}
NamedField named_field(Checker *c, Constructor ctor, const Node *arg) {
    const Type type = ctor.type;
    const Variant *variant = ctor.variant;
    if (arg->kind == N_REST) {
        rest_outside_pattern(c, arg);
        return (NamedField){0};
    }
    if (ctor.fields == DECLARED_FIELDS && variant && variant->count == 1) {
        if (arg->kind == N_LABELED) {
            diagnose(
                c->syntax,
                (Problem){.span = token_of(arg, R_NAME)->span,
                          .text =
                              "a variant of one field is written without its name, as `Some(x)`"});
            return (NamedField){0};
        }
        return (NamedField){.field = &record_of(type)->members[variant->start], .is_seen = true};
    }
    const char *name = field_name(c, arg);
    if (!name) {
        return (NamedField){0};
    }
    if (!variant) {
        if (arg->kind == N_FIELD_VALUE) {
            const Member *m = member_of(type, name);
            if (m) {
                const bool is_seen =
                    !m->declaration ||
                    check_field_visibility(c, type, m, span_of(required(arg, R_NAME)),
                                           IMPLICIT_FIELD);
                return (NamedField){.field = m, .is_seen = is_seen, .named = true};
            }
            const char *start = combine(c->arena, "`", declared_name(type), "` has no field `");
            check_error(c, required(arg, R_NAME), combine(c->arena, start, name, "`"));
            return (NamedField){.named = true};
        }
        const FoundMember found = find_member(c, type, token_of(arg, R_NAME));
        return (NamedField){.field = found.member, .is_seen = found.is_seen, .named = true};
    }
    const Token *label = arg->kind == N_LABELED ? token_of(arg, R_NAME) : arg->first;
    const Member *member = variant_field(record_if_any(type), variant, name);
    if (member) {
        note_use(c->module, label, named_record(type)->item->module, member->at, member->name);
    } else {
        const char *owner = combine(c->arena, declared_name(type), ".", variant->name);
        const char *prefix = combine(c->arena, "`", owner, "` has no field `");
        diagnose(c->syntax,
                 (Problem){.span = label->span, .text = combine(c->arena, prefix, name, "`")});
    }
    return (NamedField){.field = member, .is_seen = member != NULL, .named = true};
}
