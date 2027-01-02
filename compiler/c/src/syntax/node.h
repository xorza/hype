#pragma once
#include "base/arena.h"
#include "source/source.h"
#include "syntax/token.h"

typedef enum {
    N_FILE,
    N_DOC,
    N_HON,
    N_ATTRIBUTE,
    N_WHEN,
    N_FN,
    N_EXTERN_LET,
    N_TEST,
    N_INNER,
    N_STATIC,
    N_USED_EFFECT,
    N_PARAM,
    N_TYPE_PARAM,
    N_VALUE_PARAM,
    N_STRUCT,
    N_FIELD_DECL,
    N_MEMBERS,
    N_ITEMS,
    N_ENUM,
    N_VARIANT,
    N_TRAIT,
    N_ASSOC_TYPE,
    N_EFFECT,
    N_EFFECT_SET,
    N_IMPL,
    N_USE,
    N_LET,
    N_COMPTIME_LET,
    N_COMPTIME_CHECK,
    N_DEFER,
    N_NAME,
    N_MADE_NAME,
    N_NAME_TEXT,
    N_INT,
    N_FLOAT,
    N_CHAR,
    N_TRUE,
    N_FALSE,
    N_STR,
    N_STR_TEXT,
    N_LINE_END,
    N_SUBST,
    N_UNIT,
    N_PAREN,
    N_TUPLE,
    N_LABELED,
    N_STATED_TYPE,
    N_REST,
    N_FIELDS,
    N_FIELD_VALUE,
    N_ARMS,
    N_ARRAY,
    N_BLOCK,
    N_UNSAFE,
    N_IF,
    N_IS,
    N_MATCH,
    N_ARM,
    N_VARIANT_NAME,
    N_WHILE,
    N_LOOP,
    N_FOR,
    N_COMPTIME,
    N_WITH,
    N_CLOSURE,
    N_CLOSURE_PARAM,
    N_RETURN,
    N_BREAK,
    N_CONTINUE,
    N_FAIL,
    N_AWAIT,
    N_UNARY,
    N_DYN,
    N_BINARY,
    N_RANGE,
    N_ELSE,
    N_CATCH,
    N_TRY,
    N_CALL,
    N_INDEX,
    N_GENERIC,
    N_FIELD,
    N_MADE_FIELD,
    N_FN_TYPE,
    N_EXTERN_FN_TYPE,
    N_MUT_BIND,
    N_WILDCARD,
    N_ERROR
} NodeKind;
typedef enum {
    R_DOCS,
    R_WHEN,
    R_ITEMS,
    R_VALUE,
    R_CONDITION,
    R_ATTRIBUTES,
    R_VISIBILITY,
    R_KIND,
    R_STAGE,
    R_ASYNCNESS,
    R_SAFETY,
    R_LINKAGE,
    R_LIBRARY,
    R_NAME,
    R_MADE_NAME,
    R_GENERICS,
    R_PARAMS,
    R_VARIADIC,
    R_RET,
    R_FROM,
    R_EFFECTS,
    R_BODY,
    R_PARAM,
    R_FORM,
    R_EFFECT,
    R_MUTABILITY,
    R_TY,
    R_BOUND,
    R_DEFAULT,
    R_MEMBERS,
    R_VARIANTS,
    R_FIELDS,
    R_BOUNDS,
    R_IMPLEMENTED,
    R_PATH,
    R_NAMES,
    R_PATTERN,
    R_PIECES,
    R_SPEC,
    R_INNER,
    R_STATEMENTS,
    R_THEN,
    R_OTHERWISE,
    R_SCRUTINEES,
    R_ARMS,
    R_PATTERNS,
    R_GUARD,
    R_ITERABLE,
    R_CAPTURE,
    R_OP,
    R_OPERAND,
    R_MARKS,
    R_LHS,
    R_RHS,
    R_START,
    R_END,
    R_LIMITS,
    R_HANDLER,
    R_CALLEE,
    R_ARGS,
    R_BASE,
    R_INDEX
} Role;
typedef enum {
    V_PRIVATE,
    V_PARENT,
    V_PACKAGE,
    V_EXPORTED,
    V_TEST,
    V_BENCH,
    V_ANY,
    V_COMPTIME,
    V_GPU,
    V_PLAIN,
    V_ASYNC,
    V_SAFE,
    V_UNSAFE,
    V_OWN,
    V_EXTERN,
    V_DYN,
    V_SHARED,
    V_MUTABLE,
    V_BY_REF,
    V_BY_VALUE,
    V_NEG,
    V_NOT,
    V_DEREF,
    V_DEREF_MUT,
    V_REF,
    V_REF_MUT,
    V_HALF_OPEN,
    V_CLOSED,
    V_MUL,
    V_DIV,
    V_REM,
    V_ADD,
    V_SUB,
    V_SHL,
    V_SHR,
    V_BIT_AND,
    V_BIT_XOR,
    V_BIT_OR,
    V_EQ,
    V_NE,
    V_LT,
    V_LE,
    V_GT,
    V_GE,
    V_AND,
    V_OR,
    V_ASSIGN,
    V_ADD_ASSIGN,
    V_SUB_ASSIGN,
    V_MUL_ASSIGN,
    V_DIV_ASSIGN,
    V_REM_ASSIGN,
    V_BIT_AND_ASSIGN,
    V_BIT_OR_ASSIGN,
    V_BIT_XOR_ASSIGN,
    V_SHL_ASSIGN,
    V_SHR_ASSIGN
} Tag;
typedef struct Node Node;
typedef enum { END_FIELDS, CHILD, LIST, TOKEN, TAG } FieldKind;
typedef struct {
    Role role;
    FieldKind kind;
    union {
        Node *node;
        const Token *token;
        Tag tag;
    } value;
} Field;

// How many levels a tree has at most, each link of a chain one of them. What walks a tree calls
// itself for each, on a stack made for that many.
enum { HEIGHT_MAX = 16384 };

struct Node {
    NodeKind kind;
    uint16_t height;
    // How many levels nest in it, the links of a chain one level together.
    uint8_t nested;
    uint8_t count;
    const Token *first, *last;
    Node *next;
    Field fields[];
};

typedef enum { MODULE, HON } Grammar;
const Token *token_of(const Node *node, Role role);
Tag tag_of(const Node *node, Role role);
Span span_of(const Node *node);
// What `node` is written as, without parentheses around it.
const char *node_text(Arena *arena, const Syntax *s, const Node *node);
// What a node holds as `role`, which nodes of its kind have. NULL where it is left out.
const Node *child(const Node *node, Role role);
// The same of a node of any kind.
const Node *child_if_any(const Node *node, Role role);
// What is listed in the parentheses at `n` where nothing there has a name, as no tuple is written:
// the sizes of an array, or the indices of a value. NULL where it is no such list.
const Node *unnamed_list(const Node *n);
// The first of what `arg`, in the brackets of an index, lists, an array of several values among
// them.
const Node *index_list(const Node *arg);
const Node *required(const Node *node, Role role);
// The expression that is all a block holds, or NULL.
const Node *only_expression(const Node *n);
