#include "formatter.h"
#include <assert.h>
#include <stdlib.h>

void fmt_file_items(Formatter *f, const Node *root) {
    const Node *docs = child(root, R_DOCS);
    const Node *when = child(root, R_WHEN);
    const Node *items = child(root, R_ITEMS);
    fmt_write_docs(f, docs);
    if (docs && (when || items)) {
        fmt_newline(f);
    }
    if (when) {
        fmt_when_marker(f, when);
        fmt_space(f);
        fmt_take(f, T_IDENT);
        if (items) {
            fmt_newline(f);
        }
    }
    for (const Node *node = items; node;) {
        if (node != items) {
            fmt_newline(f);
        }
        if (node->kind == N_USE) {
            node = fmt_imports(f, node);
        } else {
            fmt_item(f, node);
            node = node->next;
        }
    }
}
void fmt_write_docs(Formatter *f, const Node *docs) {
    for (; docs; docs = docs->next) {
        fmt_take_doc(f);
        fmt_emit(f, HARD);
    }
}
void fmt_attribute(Formatter *f, const Node *node) {
    fmt_take(f, T_AT);
    (void)fmt_value(f, required(node, R_VALUE));
}
void fmt_inline_attributes(Formatter *f, const Node *list) {
    for (; list; list = list->next) {
        fmt_attribute(f, list);
        fmt_space(f);
    }
}
void fmt_annotation(Formatter *f, const Node *ty) {
    if (ty) {
        fmt_word(f, T_COLON);
        (void)fmt_value(f, ty);
    }
}
void fmt_uses_of(Formatter *f, const Node *effects) {
    const Mark mark = fmt_begin_group(f);
    fmt_word(f, T_USES);
    fmt_indent(f, 1);
    for (const Node *effect = effects; effect; effect = effect->next) {
        if (effect != effects) {
            fmt_comma(f);
            fmt_line(f, PADDED);
        }
        fmt_eat_word(f, T_DYN);
        (void)fmt_value(f, required(effect, R_EFFECT));
    }
    fmt_dedent(f, 1);
    fmt_finish_group(f, mark, NO_TAIL);
}
static void uses_line(Formatter *f, const Node *effects) {
    if (effects) {
        fmt_trailing(f);
        const Mark mark = fmt_open_group(&f->layout, WHOLE);
        fmt_indent(f, 2);
        fmt_emit(f, HARD);
        fmt_uses_of(f, effects);
        fmt_dedent(f, 2);
        fmt_finish_group(f, mark, NO_TAIL);
    }
}
static void visibility(Formatter *f) {
    fmt_eat_word(f, T_EXPORT);
    if (fmt_accept_token(f, T_PUB)) {
        if (fmt_accept_token(f, T_LP)) {
            fmt_take(f, T_IDENT);
            fmt_take(f, T_RP);
        }
        fmt_space(f);
    }
}
static void plain_text(Formatter *f) {
    fmt_take(f, T_STR_START);
    fmt_take(f, T_STR_TEXT);
    fmt_take(f, T_STR_END);
}
static void modifiers(Formatter *f) {
    while (f->next->kind != T_FN && f->next->kind != T_LET && f->next->kind != T_MUT) {
        fmt_take_any(f);
        fmt_space(f);
        if (f->next->kind == T_STR_START) {
            plain_text(f);
            fmt_space(f);
        }
    }
}
static void generics(Formatter *f, const Node *node) {
    const Node *params = child(node, R_GENERICS);
    if (params) {
        (void)fmt_comma_list(f, T_LB, params, TIGHT, GENERIC_PARAM);
    }
}
static void type_default(Formatter *f, const Node *ty) {
    if (ty) {
        fmt_space(f);
        fmt_word(f, T_EQ);
        (void)fmt_value(f, ty);
    }
}
Mark fmt_generic_param(Formatter *f, const Node *node) {
    if (node->kind == N_TYPE_PARAM) {
        fmt_inline_attributes(f, child(node, R_ATTRIBUTES));
        fmt_take(f, T_IDENT);
        fmt_annotation(f, child(node, R_BOUND));
        type_default(f, child(node, R_DEFAULT));
    } else {
        assert(node->kind == N_VALUE_PARAM);
        fmt_word(f, T_COMPTIME);
        fmt_take(f, T_IDENT);
        fmt_annotation(f, required(node, R_TY));
    }
    return NO_TAIL;
}
Mark fmt_param(Formatter *f, const Node *node) {
    fmt_eat_word(f, T_MUT);
    fmt_take(f, T_IDENT);
    fmt_annotation(f, required(node, R_TY));
    return NO_TAIL;
}
static void parameters(Formatter *f, const Node *node) {
    const Node *params = child(node, R_PARAMS);
    fmt_take(f, T_LP);
    if (node->kind == N_FN && token_of(node, R_VARIADIC)) {
        fmt_start_list(f, TIGHT);
        for (; params; params = params->next) {
            (void)fmt_param(f, params);
            fmt_comma(f);
            fmt_between(f, TIGHT);
        }
        fmt_take(f, T_ELLIPSIS);
        fmt_skip_comma(f);
        fmt_end_list(f, TIGHT);
    } else if (params) {
        (void)fmt_comma_items(f, params, TIGHT, PARAM);
    } else {
        fmt_empty_list(f, TIGHT);
        return;
    }
    fmt_take(f, T_RP);
}
void fmt_borrowed_name(Formatter *f, const Node *node) {
    fmt_take_any(f);
    if (node->kind == N_INNER) {
        fmt_take(f, T_LP);
        fmt_take(f, T_IDENT);
        fmt_take(f, T_RP);
    }
}
void fmt_returned(Formatter *f, const Node *result, const Node *from) {
    if (result) {
        fmt_space(f);
        fmt_word(f, T_ARROW);
        (void)fmt_value(f, result);
    }
    if (from) {
        fmt_space(f);
        fmt_word(f, T_IDENT);
        if (from->next) {
            (void)fmt_comma_list(f, T_LP, from, TIGHT, BORROWED);
        } else {
            fmt_borrowed_name(f, from);
        }
    }
}
static void function(Formatter *f, const Node *node) {
    const Mark mark = fmt_begin_group(f);
    if (node->kind == N_TEST) {
        fmt_word(f, T_IDENT);
        plain_text(f);
        if (f->next->kind == T_ASYNC || f->next->kind == T_FN) {
            fmt_space(f);
            fmt_eat_word(f, T_ASYNC);
            fmt_take(f, T_FN);
            parameters(f, node);
        }
    } else {
        visibility(f);
        modifiers(f);
        fmt_word(f, T_FN);
        fmt_take(f, T_IDENT);
        generics(f, node);
        parameters(f, node);
    }
    fmt_returned(f, child(node, R_RET), child(node, R_FROM));
    fmt_finish_group(f, mark, NO_TAIL);
    uses_line(f, child(node, R_USES));
    const Node *body = child(node, R_BODY);
    if (body) {
        fmt_space(f);
        (void)fmt_block(f, body, AS_STATEMENT);
    }
}
static void item_body(Formatter *f, const Node *items) {
    fmt_space(f);
    fmt_take(f, T_LC);
    if (!items) {
        fmt_empty_list(f, LINES);
        return;
    }
    const Mark mark = fmt_open_group(&f->layout, WHOLE);
    fmt_start_list(f, LINES);
    for (const Node *item = items; item; item = item->next) {
        if (item != items) {
            fmt_newline(f);
        }
        fmt_item(f, item);
    }
    fmt_end_list(f, LINES);
    fmt_finish_group(f, mark, NO_TAIL);
    fmt_take(f, T_RC);
}
static void type_head(Formatter *f, const Node *node, Kind keyword) {
    visibility(f);
    fmt_eat_word(f, T_UNSAFE);
    fmt_word(f, keyword);
    fmt_take(f, T_IDENT);
    generics(f, node);
}
Mark fmt_member(Formatter *f, const Node *node) {
    if (node->kind != N_FIELD_DECL) {
        return fmt_expression(f, node, AS_VALUE);
    }
    fmt_write_docs(f, child(node, R_DOCS));
    fmt_inline_attributes(f, child(node, R_ATTRIBUTES));
    visibility(f);
    (void)fmt_value(f, required(node, R_NAME));
    fmt_annotation(f, required(node, R_TY));
    const Node *def = child(node, R_DEFAULT);
    if (!def) {
        return NO_TAIL;
    }
    fmt_space(f);
    return fmt_assigned(f, T_EQ, def);
}
Mark fmt_variant(Formatter *f, const Node *node) {
    fmt_write_docs(f, child(node, R_DOCS));
    fmt_inline_attributes(f, child(node, R_ATTRIBUTES));
    fmt_take(f, T_IDENT);
    if (f->next->kind == T_LP) {
        (void)fmt_comma_list(f, T_LP, child(node, R_FIELDS), TIGHT, MEMBER);
    }
    return NO_TAIL;
}
Mark fmt_assigned(Formatter *f, Kind token, const Node *node) {
    fmt_take(f, token);
    if (f->substitution) {
        fmt_space(f);
        return fmt_expression(f, node, AS_VALUE);
    }
    const Mark mark = fmt_open_group(&f->layout, HEAD);
    const bool comment = fmt_commented(f);
    fmt_indent(f, 1);
    fmt_line(f, PADDED);
    const Mark tail = fmt_expression(f, node, AS_VALUE);
    fmt_dedent(f, 1);
    fmt_finish_group(f, mark, NO_TAIL);
    if (comment) {
        f->layout.ops[mark].as.group.fit = MUST_BREAK;
    }
    return tail;
}
bool fmt_is_item(const Node *node) {
    switch (node->kind) {
    case N_FN:
    case N_TEST:
    case N_STRUCT:
    case N_ENUM:
    case N_TRAIT:
    case N_EFFECT:
    case N_IMPL:
    case N_ASSOC_TYPE:
    case N_USE:
    case N_COMPTIME_LET:
    case N_EXTERN_LET:
        return true;
    default:
        return false;
    }
}
void fmt_item(Formatter *f, const Node *node) {
    if (!fmt_is_item(node)) {
        fmt_statement(f, node, AS_STATEMENT);
        return;
    }
    fmt_write_docs(f, child(node, R_DOCS));
    fmt_attributes(f, child(node, R_ATTRIBUTES), child(node, R_WHEN));
    switch (node->kind) {
    case N_FN:
    case N_TEST:
        function(f, node);
        break;
    case N_STRUCT:
        type_head(f, node, T_STRUCT);
        fmt_space(f);
        (void)fmt_comma_list(f, T_LC, child(node, R_MEMBERS), BRACES, MEMBER);
        break;
    case N_ENUM:
        type_head(f, node, T_ENUM);
        fmt_space(f);
        (void)fmt_comma_list(f, T_LC, child(node, R_VARIANTS), BRACES, VARIANT);
        break;
    case N_TRAIT:
        type_head(f, node, T_TRAIT);
        fmt_annotation(f, child(node, R_BOUNDS));
        item_body(f, child(node, R_ITEMS));
        break;
    case N_EFFECT:
        type_head(f, node, T_EFFECT);
        item_body(f, child(node, R_ITEMS));
        break;
    case N_IMPL: {
        fmt_eat_word(f, T_UNSAFE);
        fmt_take(f, T_IMPL);
        generics(f, node);
        fmt_space(f);
        const Node *implemented = child(node, R_IMPLEMENTED);
        if (implemented) {
            (void)fmt_value(f, implemented);
            fmt_space(f);
            fmt_word(f, T_FOR);
        }
        (void)fmt_value(f, required(node, R_TY));
        uses_line(f, child(node, R_USES));
        item_body(f, child(node, R_ITEMS));
        break;
    }
    case N_ASSOC_TYPE:
        fmt_word(f, T_IDENT);
        fmt_take(f, T_IDENT);
        fmt_annotation(f, child(node, R_BOUNDS));
        type_default(f, child(node, R_TY));
        break;
    case N_USE:
        fmt_word(f, T_USE);
        (void)fmt_value(f, required(node, R_PATH));
        if (child(node, R_NAMES)) {
            fmt_take(f, T_DOT);
            (void)fmt_comma_list(f, T_LC, child(node, R_NAMES), FILLED, USED_NAME);
        }
        break;
    case N_COMPTIME_LET:
        visibility(f);
        fmt_word(f, T_COMPTIME);
        fmt_take(f, T_IDENT);
        fmt_annotation(f, child(node, R_TY));
        fmt_space(f);
        (void)fmt_assigned(f, T_EQ, required(node, R_VALUE));
        break;
    case N_EXTERN_LET:
        visibility(f);
        modifiers(f);
        fmt_take_any(f);
        fmt_space(f);
        fmt_take(f, T_IDENT);
        fmt_annotation(f, required(node, R_TY));
        break;
    default:
        abort();
    }
}
