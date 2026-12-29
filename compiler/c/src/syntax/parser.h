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
// What stands where a name is read, by which a `<` after it is known: in a type it opens a list of
// types, and elsewhere what follows says so.
// READS_TYPE_GIVEN is the type that a function type gives, whose `+` is the function's.
typedef enum { READS_VALUE, READS_TYPE, READS_TYPE_GIVEN } Reads;
typedef struct TypeLists TypeLists;
typedef enum { PLAIN_PATTERN, EACH_WORD, COVERED_LET, COVERED_MUT } Naming;
typedef struct {
    Syntax *s;
    Naming naming;
    Reads reads;
    TypeLists *lists;
    const Token *block_end;
    const Token *at, *limit, *last_error, *sure_end, *cut_at;
    Cut *cuts;
    // `links` is how many `else if` are being read, one after another.
    unsigned depth, links;
    bool abandoned;
} Parser;
typedef struct {
    Node *head, *tail;
} List;
typedef enum { STATEMENTS, MEMBERS, FIELDS, ARMS } Body;
typedef enum { COMMA_LIST, BRACE_LIST } Delimiter;
typedef enum { SKIP_LINE, SKIP_STATEMENT, SKIP_COMMA, SKIP_BRACE } Recovery;
typedef Node *(*ParseOne)(Parser *);
// TinyCC 0.9.27 cannot infer the bound of a compound array of fields.
enum { FIELD_LIMIT = 16 };
#define CHILD_OF(key, n) {.role = R_##key, .kind = CHILD, .value.node = (n)}
#define LIST_OF(key, n) {.role = R_##key, .kind = LIST, .value.node = (n)}
#define TOKEN_OF(key, t) {.role = R_##key, .kind = TOKEN, .value.token = (t)}
#define TAG_OF(key, v) {.role = R_##key, .kind = TAG, .value.tag = (v)}
#define MAKE(p, start, k, ...) finish((p), (start), N_##k, (const Field[FIELD_LIMIT]){__VA_ARGS__})
Node *finish(Parser *p, const Token *start, NodeKind kind, const Field *fields);
Node *leaf(Parser *p, const Token *start, NodeKind kind);
bool enter(Parser *p);
bool enter_link(Parser *p);
bool same_power(Tag a, Tag b);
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
// Whether the tokens `n` and `n + 1` after the next one have nothing between them.
bool touches_next(const Parser *p, size_t n);
// Whether the `<` that is next, after a name, opens a list of types.
bool at_type_list(Parser *p);
void recover(Parser *p, Recovery mode, Kind close);
Node *error_line(Parser *p, const Token *start);
void end_line(Parser *p, const Token *before);
Node *docs(Parser *p, Kind kind);
void stray(Parser *p, const Node *doc);
bool at_entry(Parser *p);
// How the items of a list are read, and where the `...` among them goes, if one may stand there.
typedef struct {
    Reads reads;
    const Token **variadic;
} Items;
Node *sequence(Parser *p, Delimiter mode, Kind close, ParseOne one, Items of);
Node *commas(Parser *p, Kind close, ParseOne one);
Node *type_list(Parser *p, ParseOne one);
Node *braces(Parser *p, ParseOne one);
void find_unclosed(Parser *p);
bool at_item(const Parser *p);
bool at_constant(const Parser *p);
Node *item(Parser *p);
Node *parse_local_constant(Parser *p);
Node *param(Parser *p);
Node *member(Parser *p);
Node *borrowed(Parser *p, const Node *ret);
// `{Fs, dyn Net}` before the parameters of a function, or nothing.
bool at_effects(const Parser *p);
Node *effects(Parser *p);
Node *marks(Parser *p);
Node *statement(Parser *p);
Node *expression(Parser *p);
Node *ty(Parser *p);
void refuse_unit(Parser *p, const Node *ret);
Node *postfix(Parser *p);
Node *string_literal(Parser *p);
Node *block(Parser *p);
Node *comptime(Parser *p, Body body);
Node *module_when(Parser *p);
