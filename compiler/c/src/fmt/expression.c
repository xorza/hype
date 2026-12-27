#include "formatter.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

void fmt_statement(Formatter *f, const Node *node, Place place) {
    if (fmt_is_item(node)) {
        fmt_item(f, node);
    } else if (node->kind == N_LET) {
        (void)fmt_value(f, required(node, R_PATTERN));
        fmt_annotation(f, child(node, R_TY));
        fmt_space(f);
        (void)fmt_assigned(f, T_EQ, required(node, R_VALUE));
    } else if (node->kind == N_DEFER) {
        fmt_word(f, T_DEFER);
        (void)fmt_value(f, required(node, R_VALUE));
    } else {
        (void)fmt_expression(f, node, place);
    }
}
Mark fmt_value(Formatter *f, const Node *node) {
    return fmt_expression(f, node, AS_VALUE);
}
static bool short_elements(const Node *items) {
    for (const Node *item = items; item; item = item->next) {
        const Node *part = item;
        while (part->kind == N_UNARY) {
            part = required(part, R_OPERAND);
        }
        if (part->kind != N_INT && part->kind != N_FLOAT && part->kind != N_CHAR) {
            return false;
        }
    }
    return true;
}
static void marks(Formatter *f, const Node *list) {
    for (; list; list = list->next) {
        fmt_space(f);
        fmt_word(f, T_PLUS);
        fmt_take(f, T_IDENT);
    }
}
static bool same_name(const Formatter *f, const Token *name, const Token *written) {
    const Text a = spelling(f->source, name);
    const Text b = spelling(f->source, written);
    return a.length == b.length && !memcmp(a.data, b.data, a.length) &&
           !memchr(a.data, '/', written->span.start - name->span.start);
}
static Kind own_word(const Formatter *f, const Token *name, const Node *given) {
    if (given->kind != N_NAME && given->kind != N_MUT_BIND) {
        return T_EOF;
    }
    const Token *bound = given->kind == N_NAME ? given->first : token_of(given, R_NAME);
    if (bound != name && (bound[-1].kind == T_LET || bound[-1].kind == T_MUT) &&
        same_name(f, name, bound)) {
        return bound[-1].kind;
    }
    return T_EOF;
}
static Mark named_value(Formatter *f, const Token *name, const Node *given) {
    if (given->first == name) {
        fmt_take(f, T_COLON);
    } else if ((given->kind == N_NAME || given->kind == N_MUT_BIND) &&
               same_name(f, name, given->first)) {
        fmt_take(f, T_COLON);
        fmt_advance(f);
    } else {
        return fmt_assigned(f, T_COLON, given);
    }
    return NO_TAIL;
}
Mark fmt_argument(Formatter *f, const Node *node) {
    switch (node->kind) {
    case N_LABELED: {
        fmt_binding_word(f);
        const Token *name = token_of(node, R_NAME);
        const Node *given = required(node, R_VALUE);
        const Kind prefix = own_word(f, name, given);
        if (prefix == T_EOF) {
            fmt_take(f, T_IDENT);
            return named_value(f, name, given);
        }
        fmt_comments(f);
        fmt_literal(f, prefix == T_LET ? "let" : "mut");
        fmt_space(f);
        fmt_take(f, T_IDENT);
        fmt_take(f, T_COLON);
        fmt_advance(f);
        fmt_advance(f);
        return NO_TAIL;
    }
    case N_STATED_TYPE:
        fmt_take(f, T_IDENT);
        fmt_space(f);
        fmt_word(f, T_EQ);
        return fmt_value(f, required(node, R_VALUE));
    case N_IF:
    case N_FOR:
    case N_WHILE:
    case N_LOOP:
    case N_WITH:
        (void)fmt_value(f, node);
        return NO_TAIL;
    default:
        return fmt_value(f, node);
    }
}
Mark fmt_field_value(Formatter *f, const Node *node) {
    if (node->kind != N_FIELD_VALUE) {
        return fmt_value(f, node);
    }
    const Node *name = required(node, R_NAME);
    const Node *given = required(node, R_VALUE);
    (void)fmt_value(f, name);
    if (name->kind == N_NAME) {
        return named_value(f, name->first, given);
    }
    return fmt_assigned(f, T_COLON, given);
}
static void head(Formatter *f, const Node *node) {
    if (node->kind == N_IS || node->kind == N_BINARY) {
        (void)fmt_terms(f, node, 2);
    } else {
        (void)fmt_value(f, node);
    }
}
static void beside(Formatter *f, const Node *items, Role role) {
    const size_t levels = role == R_PATTERNS ? 0 : 2;
    const Mark mark = fmt_begin_group(f);
    for (const Node *n = items; n; n = n->next) {
        if (n != items) {
            fmt_indent(f, levels);
            fmt_comma(f);
            fmt_line(f, PADDED);
        }
        if (role == R_SCRUTINEES) {
            head(f, n);
        } else if (n->kind == N_BINARY && tag_of(n, R_OP) == V_BIT_OR) {
            (void)fmt_terms(f, n, 0);
        } else {
            (void)fmt_value(f, n);
        }
        if (n != items) {
            fmt_dedent(f, levels);
        }
    }
    fmt_finish_group(f, mark, NO_TAIL);
}
Mark fmt_arm(Formatter *f, const Node *node) {
    if (node->kind != N_ARM) {
        return fmt_value(f, node);
    }
    beside(f, required(node, R_PATTERNS), R_PATTERNS);
    fmt_space(f);
    const Node *guard = child(node, R_GUARD);
    if (guard) {
        fmt_word(f, T_IF);
        head(f, guard);
        fmt_space(f);
    }
    return fmt_assigned(f, T_FAT_ARROW, required(node, R_VALUE));
}
static void statements(Formatter *f, const Node *list, Place place) {
    fmt_take(f, T_LC);
    if (!list) {
        fmt_empty_list(f, BRACES);
        return;
    }
    const bool single = !list->next && !fmt_is_item(list) && list->kind != N_LET &&
                        list->kind != N_DEFER && place == AS_VALUE;
    const Brackets brackets = single ? BRACES : LINES;
    fmt_start_list(f, brackets);
    while (list->next) {
        fmt_statement(f, list, AS_STATEMENT);
        fmt_newline(f);
        list = list->next;
    }
    const Node *last = list->kind == N_COMPTIME ? required(list, R_INNER) : list;
    const Place final = last->kind == N_IF && !child(last, R_OTHERWISE) ? AS_STATEMENT : AS_VALUE;
    fmt_statement(f, list, final);
    fmt_end_list(f, brackets);
    fmt_take(f, T_RC);
}
Mark fmt_block(Formatter *f, const Node *body, Place place) {
    assert(body->kind == N_BLOCK);
    const Mark mark = fmt_begin_group(f);
    statements(f, child(body, R_STATEMENTS), place);
    fmt_finish_group(f, mark, NO_TAIL);
    return mark;
}
static void write_body(Formatter *f, const Node *body, Place place) {
    if (body->kind == N_BLOCK) {
        statements(f, child(body, R_STATEMENTS), place);
        return;
    }
    assert(body->kind == N_MEMBERS || body->kind == N_FIELDS || body->kind == N_ARMS);
    const Brackets brackets = body->kind == N_ARMS ? LINES : BRACES;
    const Items of = body->kind == N_MEMBERS ? MEMBER : body->kind == N_FIELDS ? FIELD_VALUE : ARM;
    const Role role = body->kind == N_MEMBERS  ? R_MEMBERS
                      : body->kind == N_FIELDS ? R_FIELDS
                                               : R_ARMS;
    const Node *list = child(body, role);
    fmt_take(f, T_LC);
    if (!list) {
        fmt_empty_list(f, brackets);
        return;
    }
    (void)fmt_comma_items(f, list, brackets, of);
    fmt_take(f, T_RC);
}
static Mark conditional(Formatter *f, const Node *node, Place place) {
    const Mark mark = fmt_begin_group(f);
    while (node && node->kind == N_IF) {
        fmt_word(f, T_IF);
        head(f, required(node, R_CONDITION));
        fmt_space(f);
        write_body(f, required(node, R_THEN), place);
        node = child(node, R_OTHERWISE);
        if (node) {
            fmt_space(f);
            fmt_word(f, T_ELSE);
        }
    }
    if (node) {
        write_body(f, node, place);
    }
    fmt_finish_group(f, mark, NO_TAIL);
    return mark;
}
void fmt_closure_param(Formatter *f, const Node *node) {
    (void)fmt_value(f, required(node, R_PATTERN));
    fmt_annotation(f, child(node, R_TY));
}
static Mark string_literal(Formatter *f, const Node *pieces) {
    Mark mark = NO_TAIL;
    if (!fmt_accept_token(f, T_STR_START)) {
        fmt_take(f, T_BLOCK_START);
        mark = fmt_begin_group(f);
        fmt_emit(f, TEXT_START);
        if (pieces) {
            fmt_emit(f, TEXT_LINE);
        }
    }
    for (const Node *n = pieces; n; n = n->next) {
        if (n->kind == N_STR_TEXT) {
            fmt_take_any(f);
        } else if (n->kind == N_LINE_END) {
            fmt_emit(f, TEXT_LINE);
            fmt_advance(f);
        } else {
            assert(n->kind == N_SUBST);
            fmt_take(f, T_OPEN);
            const bool saved = f->substitution;
            f->substitution = true;
            (void)fmt_value(f, required(n, R_VALUE));
            f->substitution = saved;
            if (token_of(n, R_SPEC)) {
                fmt_take(f, T_FORMAT);
            }
            fmt_take(f, T_CLOSE);
        }
    }
    if (mark == NO_TAIL) {
        fmt_take(f, T_STR_END);
    } else {
        fmt_emit(f, TEXT_END);
        fmt_advance(f);
        fmt_finish_group(f, mark, NO_TAIL);
    }
    return mark;
}

Mark fmt_expression(Formatter *f, const Node *node, Place place) {
    fmt_binding_word(f);
    switch (node->kind) {
    case N_STR:
        return string_literal(f, child(node, R_PIECES));
    case N_PAREN:
        fmt_take(f, T_LP);
        (void)fmt_value(f, required(node, R_INNER));
        fmt_take(f, T_RP);
        break;
    case N_TUPLE:
        (void)fmt_comma_list(f, T_LP, child(node, R_FIELDS), TIGHT, ARGUMENT);
        break;
    case N_ARRAY: {
        const Node *items = child(node, R_ITEMS);
        const Brackets brackets = short_elements(items) ? FILLED : TIGHT;
        (void)fmt_comma_list(f, T_LB, items, brackets, ARGUMENT);
        break;
    }
    case N_BLOCK:
        return fmt_block(f, node, place);
    case N_UNSAFE:
        fmt_word(f, T_UNSAFE);
        return fmt_block(f, required(node, R_BODY), AS_VALUE);
    case N_IF:
        return conditional(f, node, place);
    case N_MATCH: {
        fmt_word(f, T_MATCH);
        beside(f, required(node, R_SCRUTINEES), R_SCRUTINEES);
        fmt_space(f);
        const WrittenList list = fmt_comma_list(f, T_LC, child(node, R_ARMS), LINES, ARM);
        return list.group;
    }
    case N_WHILE:
        fmt_word(f, T_WHILE);
        head(f, required(node, R_CONDITION));
        fmt_space(f);
        return fmt_block(f, required(node, R_BODY), AS_STATEMENT);
    case N_LOOP:
        fmt_word(f, T_LOOP);
        return fmt_block(f, required(node, R_BODY), AS_STATEMENT);
    case N_FOR: {
        fmt_word(f, T_FOR);
        (void)fmt_value(f, required(node, R_PATTERN));
        fmt_space(f);
        fmt_word(f, T_IN);
        head(f, required(node, R_ITERABLE));
        fmt_space(f);
        const Mark mark = fmt_begin_group(f);
        write_body(f, required(node, R_BODY), AS_STATEMENT);
        fmt_finish_group(f, mark, NO_TAIL);
        return mark;
    }
    case N_COMPTIME:
        fmt_word(f, T_COMPTIME);
        return fmt_expression(f, required(node, R_INNER), place);
    case N_WITH:
        fmt_word(f, T_WITH);
        (void)fmt_value(f, required(node, R_EFFECT));
        fmt_space(f);
        fmt_word(f, T_EQ);
        head(f, required(node, R_VALUE));
        fmt_space(f);
        return fmt_block(f, required(node, R_BODY), place);
    case N_CLOSURE:
        fmt_eat_word(f, T_ASYNC);
        fmt_eat_word(f, T_MOVE);
        if (!fmt_accept_token(f, T_OR)) {
            (void)fmt_comma_list(f, T_PIPE, child(node, R_PARAMS), TIGHT, CLOSURE_PARAM);
        }
        fmt_space(f);
        return fmt_value(f, required(node, R_BODY));
    case N_RETURN:
        fmt_take(f, T_RETURN);
        if (child(node, R_VALUE)) {
            fmt_space(f);
            (void)fmt_value(f, required(node, R_VALUE));
        }
        break;
    case N_FAIL:
        fmt_word(f, T_FAIL);
        (void)fmt_value(f, required(node, R_VALUE));
        break;
    case N_UNARY: {
        const Node *operand = required(node, R_OPERAND);
        if (node->first != operand->first) {
            fmt_take_any(f);
            const Tag op = tag_of(node, R_OP);
            if (op == V_REF_MUT || op == V_DEREF_MUT) {
                fmt_word(f, T_MUT);
            }
        }
        return fmt_value(f, operand);
    }
    case N_DYN:
        fmt_word(f, T_DYN);
        (void)fmt_value(f, required(node, R_TY));
        marks(f, child(node, R_MARKS));
        break;
    case N_BINARY:
        if (tag_of(node, R_OP) >= V_ASSIGN) {
            (void)fmt_value(f, required(node, R_LHS));
            fmt_space(f);
            return fmt_assigned(f, f->next->kind, required(node, R_RHS));
        }
        return fmt_terms(f, node, 1);
    case N_RANGE:
        if (child(node, R_START)) {
            (void)fmt_value(f, required(node, R_START));
        }
        fmt_take_any(f);
        if (child(node, R_END)) {
            if (f->next->kind == T_DOT) {
                fmt_space(f);
            }
            return fmt_value(f, required(node, R_END));
        }
        break;
    case N_IS:
        return fmt_terms(f, node, 1);
    case N_ELSE:
        (void)fmt_value(f, required(node, R_VALUE));
        fmt_space(f);
        return fmt_assigned(f, T_ELSE, required(node, R_OTHERWISE));
    case N_CATCH:
        (void)fmt_value(f, required(node, R_VALUE));
        fmt_space(f);
        fmt_word(f, T_CATCH);
        fmt_word(f, token_of(node, R_NAME) ? T_IDENT : T_BLANK);
        return fmt_block(f, required(node, R_HANDLER), AS_VALUE);
    case N_TRY:
    case N_AWAIT:
    case N_CALL:
    case N_BRACKET:
    case N_FIELD:
        fmt_postfix(f, node);
        break;
    case N_FN_TYPE:
    case N_EXTERN_FN_TYPE:
        if (node->kind == N_EXTERN_FN_TYPE) {
            fmt_word(f, T_EXTERN);
        } else {
            fmt_eat_word(f, T_ASYNC);
        }
        fmt_take(f, T_FN);
        (void)fmt_comma_list(f, T_LP, child(node, R_PARAMS), TIGHT, FN_PARAM);
        fmt_returned(f, child(node, R_RET), child(node, R_FROM));
        if (child(node, R_USES)) {
            fmt_space(f);
            fmt_uses_of(f, required(node, R_USES));
        }
        marks(f, child(node, R_MARKS));
        break;
    case N_COMPTIME_FN:
        (void)fmt_value(f, required(node, R_SIGNATURE));
        fmt_space(f);
        return fmt_block(f, required(node, R_BODY), AS_VALUE);
    case N_MUT_BIND:
        fmt_take(f, T_IDENT);
        break;
    case N_NAME:
    case N_INT:
    case N_FLOAT:
    case N_CHAR:
    case N_TRUE:
    case N_FALSE:
    case N_BREAK:
    case N_CONTINUE:
    case N_WILDCARD:
    case N_REST:
        fmt_take_any(f);
        break;
    case N_VARIANT_NAME:
        fmt_take(f, T_DOT);
        fmt_take_any(f);
        break;
    case N_UNIT:
        fmt_take(f, T_LP);
        fmt_take(f, T_RP);
        break;
    default:
        abort();
    }
    return NO_TAIL;
}
