#pragma once
#include "format.h"
#include "layout.h"

typedef struct {
    uint32_t at, end;
    size_t lines;
} Gap;
typedef struct {
    const Syntax *source;
    const Token *next;
    uint32_t end;
    Gap gap;
    Layout layout;
    bool substitution;
    const Node **links;
    size_t count, capacity;
} Formatter;

typedef enum { AS_STATEMENT, AS_VALUE } Place;
typedef enum { TIGHT, FILLED, BRACES, LINES } Brackets;
typedef enum {
    ARGUMENT,
    ARM,
    BORROWED,
    CLOSURE_PARAM,
    FIELD_VALUE,
    FN_PARAM,
    GENERIC_PARAM,
    MEMBER,
    PARAM,
    USED_NAME,
    VARIANT
} Items;
typedef struct {
    Mark group, tail;
} WrittenList;

FormatResult fmt_verify_format(const Syntax *source, const Node *root, Text formatted);
void fmt_reach(Formatter *f, const Token *at);
Text fmt_trim_right(Text text);
bool fmt_after_comment(const Syntax *syntax, const Token *token);
bool fmt_commented(const Formatter *f);
bool fmt_blank_next(const Formatter *f);
Text fmt_take_comment(Formatter *f);
void fmt_emit(Formatter *f, OpKind kind);
void fmt_literal(Formatter *f, const char *text);
void fmt_piece(Formatter *f, OpKind kind, Text text);
void fmt_indent(Formatter *f, size_t levels);
void fmt_dedent(Formatter *f, size_t levels);
void fmt_space(Formatter *f);
void fmt_trailing(Formatter *f);
void fmt_comments(Formatter *f);
void fmt_last_comments(Formatter *f);
void fmt_newline(Formatter *f);
void fmt_line(Formatter *f, OpKind kind);
void fmt_advance(Formatter *f);
void fmt_take_any(Formatter *f);
void fmt_take_doc(Formatter *f);
void fmt_take(Formatter *f, Kind kind);
void fmt_word(Formatter *f, Kind kind);
bool fmt_accept_token(Formatter *f, Kind kind);
void fmt_eat_word(Formatter *f, Kind kind);
void fmt_binding_word(Formatter *f);
void fmt_comma(Formatter *f);
void fmt_skip_comma(Formatter *f);
Mark fmt_begin_group(Formatter *f);
void fmt_finish_group(Formatter *f, Mark mark, Mark tail);

WrittenList fmt_comma_list(Formatter *f, Kind open, const Node *items, Brackets brackets, Items of);
Mark fmt_comma_items(Formatter *f, const Node *items, Brackets brackets, Items of);
void fmt_start_list(Formatter *f, Brackets brackets);
void fmt_between(Formatter *f, Brackets brackets);
void fmt_end_list(Formatter *f, Brackets brackets);
void fmt_empty_list(Formatter *f, Brackets brackets);

const Node *fmt_imports(Formatter *f, const Node *first);
void fmt_attributes(Formatter *f, const Node *list, const Node *when);
void fmt_when_marker(Formatter *f, const Node *when);
void fmt_annotation(Formatter *f, const Node *ty);
void fmt_returned(Formatter *f, const Node *result, const Node *from);
void fmt_uses_of(Formatter *f, const Node *effects);
Mark fmt_block(Formatter *f, const Node *body, Place place);
void fmt_statement(Formatter *f, const Node *node, Place place);
void fmt_file_items(Formatter *f, const Node *root);
void fmt_item(Formatter *f, const Node *node);
bool fmt_is_item(const Node *node);
void fmt_write_docs(Formatter *f, const Node *docs);
void fmt_inline_attributes(Formatter *f, const Node *list);
void fmt_attribute(Formatter *f, const Node *node);
void fmt_borrowed_name(Formatter *f, const Node *node);
Mark fmt_generic_param(Formatter *f, const Node *node);
Mark fmt_member(Formatter *f, const Node *node);
Mark fmt_param(Formatter *f, const Node *node);
Mark fmt_variant(Formatter *f, const Node *node);
Mark fmt_assigned(Formatter *f, Kind token, const Node *node);

Mark fmt_terms(Formatter *f, const Node *node, size_t levels);
void fmt_postfix(Formatter *f, const Node *node);
Mark fmt_expression(Formatter *f, const Node *node, Place place);
Mark fmt_value(Formatter *f, const Node *node);
Mark fmt_argument(Formatter *f, const Node *node);
Mark fmt_arm(Formatter *f, const Node *node);
Mark fmt_field_value(Formatter *f, const Node *node);
void fmt_closure_param(Formatter *f, const Node *node);
