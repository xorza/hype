#pragma once
#include "node.h"

enum { DEPTH_MAX = 256 };
typedef struct Lost Lost;
struct Lost {
    const Token *brace;
    Lost *next;
};
typedef struct {
    Lost *lost;
    const Token *end;
} Cut;
typedef struct {
    Syntax *s;
    const Token *at, *limit, *last_error, *sure_end, *cut_at;
    Cut *cuts;
    unsigned depth;
    bool abandoned;
} Parser;
typedef struct {
    Node *head, *tail;
} List;
typedef enum { STATEMENTS, MEMBERS, FIELDS, ARMS } Body;
typedef enum { FUNCTION, FN_TYPE } Uses;
typedef enum { COMMA_LIST, BRACE_LIST } Delimiter;
typedef enum { SKIP_LINE, SKIP_STATEMENT, SKIP_COMMA, SKIP_BRACE, SKIP_SUBST } Recovery;
typedef Node *(*ParseOne)(Parser *);
#define CHILD_OF(key, n) ((Field){R_##key, CHILD, {.node = (n)}})
#define LIST_OF(key, n) ((Field){R_##key, LIST, {.node = (n)}})
#define TOKEN_OF(key, t) ((Field){R_##key, TOKEN, {.token = (t)}})
#define TAG_OF(key, v) ((Field){R_##key, TAG, {.tag = (v)}})
#define MAKE(p, start, k, ...)                                                                     \
    finish((p), (start), N_##k, (Field[]){__VA_ARGS__},                                            \
           sizeof((Field[]){__VA_ARGS__}) / sizeof(Field))
Node *finish(Parser *p, const Token *start, NodeKind kind, const Field *fields, size_t count);
Node *leaf(Parser *p, const Token *start, NodeKind kind);
bool enter(Parser *p);
void add(List *list, Node *node);
Kind nth(const Parser *p, size_t n);
Kind peek(const Parser *p);
const Token *bump(Parser *p);
bool eat(Parser *p, Kind kind);
bool expect(Parser *p, Kind kind);
void expected(Parser *p, Expected what, Kind kind);
void problem(Parser *p, const Token *at, SyntaxError error);
const Token *name(Parser *p);
bool at_word(const Parser *p, const char *word);
void newlines(Parser *p);
void recover(Parser *p, Recovery mode);
Node *error_line(Parser *p, const Token *start);
void end_line(Parser *p, const Token *before);
Node *docs(Parser *p, Kind kind);
void stray(Parser *p, const Node *doc);
bool at_entry(Parser *p);
Node *sequence(Parser *p, Delimiter mode, Kind close, ParseOne one, const Token **variadic);
Node *commas(Parser *p, Kind close, ParseOne one);
Node *braces(Parser *p, ParseOne one);
void find_unclosed(Parser *p);
bool at_item(const Parser *p);
bool at_constant(const Parser *p);
Node *item(Parser *p);
Node *param(Parser *p);
Node *member(Parser *p);
Node *borrowed(Parser *p, const Node *ret);
Node *uses(Parser *p, Uses of);
Node *marks(Parser *p);
Node *statement(Parser *p);
Node *expression(Parser *p);
Node *ty(Parser *p);
Node *postfix(Parser *p);
Node *string_literal(Parser *p);
Node *block(Parser *p);
Node *comptime(Parser *p, Body body);
Node *module_when(Parser *p);
