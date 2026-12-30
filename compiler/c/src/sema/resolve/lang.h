#pragma once
#include "sema/types/type.h"

typedef enum {
    LI_NONE,
    LI_OPTION,
    LI_RESULT,
    LI_SHARED,
    LI_COPY,
    LI_SEND,
    LI_SYNC,
    LI_DESTROY,
    LI_ADD,
    LI_SUB,
    LI_MUL,
    LI_DIV,
    LI_REM,
    LI_NEG,
    LI_BIT_AND,
    LI_BIT_OR,
    LI_BIT_XOR,
    LI_SHL,
    LI_SHR,
    LI_NOT,
    LI_ADD_ASSIGN,
    LI_SUB_ASSIGN,
    LI_MUL_ASSIGN,
    LI_DIV_ASSIGN,
    LI_REM_ASSIGN,
    LI_BIT_AND_ASSIGN,
    LI_BIT_OR_ASSIGN,
    LI_BIT_XOR_ASSIGN,
    LI_SHL_ASSIGN,
    LI_SHR_ASSIGN,
    LI_EQ,
    LI_ORD,
    LI_ORDERING,
    LI_INDEX,
    LI_INDEX_MUT,
    LI_VIEW,
    LI_VIEW_MUT,
    LI_FROM,
    LI_RANGE,
    LI_RANGE_INCLUSIVE,
    LI_RANGE_FROM,
    LI_ITERATOR,
    LI_INTO_ITERATOR,
    LI_ARCH,
    LI_OS,
    LI_HEAP,
    LI_RUNTIME_ALLOC,
    LI_RUNTIME_FREE,
    LI_RUNTIME_COPY,
    LI_RUNTIME_PANIC,
    LI_RUNTIME_LOCK,
    LI_RUNTIME_UNLOCK,
    LI_RUNTIME_START_THREAD,
    LI_RUNTIME_THREAD,
    LI_RUNTIME_FAULT,
    LI_RUNTIME_CHILD,
    LI_RUNTIME_PANIC_LOCK,
    LI_RUNTIME_START,
    LI_RUNTIME_RUN,
    LI_RUNTIME_RANDOM,
    LI_START_LINKED_THREAD,
    LI_WAIT_LINKED_THREAD,
    LI_START_THREAD,
    LI_WAIT_THREAD,
    LI_BOX,
    LI_BOX_GET,
    LI_BOX_GET_MUT,
    LI_SHOW,
    LI_WRITER,
    LI_FMT,
    LI_FILL,
    LI_PIECE,
    LI_SHOW_PIECE,
    LI_PANIC_AT,
    LI_MAIN_FAILED,
    LI_ASSERT_FAILED_AT,
    LI_IS_TEST,
    LI_NO_TEST,
    LI_TEST_CASES,
    LI_NEXT_CASE,
    LI_MADE_VALUE,
    LI_BENCH_OF,
    LI_PARSE,
    LI_PARSE_ERROR,
    LI_PARSE_NUMBER,
    LI_HASH,
    LI_HASH_NUMBER,
    LI_SIMD,
    LI_COUNT
} Lang;

// An item of `core` that a file sees with no `use`.
typedef struct PreludeItem PreludeItem;
struct PreludeItem {
    const Item *item;
    const PreludeItem *next;
};
typedef struct {
    const Item *items[LI_COUNT];
    const PreludeItem *prelude;
    // Whether one is told to be of another shape. A body is built by them, so none is checked then,
    // that of a value among them.
    bool wrong;
} LangItems;

typedef enum { UNMARKED_IMPL, BUILTIN_IMPL, INTEGER_IMPL, INVALID_IMPL } ImplMark;
// How an `impl` block is marked, with the `@lang` that is wrong of one that is not valid by it.
ImplMark impl_mark(const Syntax *s, const Node *block, const Node **wrong);
// Tells of a `@lang` that states nothing.
void malformed_lang(Syntax *s, const Node *attr);
Lang read_lang(Syntax *s, const Node *n);
const char *lang_label(Lang kind);
Lang implicit_type(const char *name);
Lang implicit_variant(Text name);
const Item *require_lang(Syntax *s, const LangItems *items, Lang kind, Span span, const char *use);
bool is_lang(Type type, Lang kind);

// The method that an operator calls, and the trait it is of.
typedef struct {
    Lang lang;
    const char *name;
} Operator;
Operator operator_of(Tag op);
