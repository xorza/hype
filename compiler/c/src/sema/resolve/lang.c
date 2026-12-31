#include "lang.h"
#include "marker_kind.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef struct {
    const char *marker;
    const char *name;
    NodeKind kind;
} Spec;

static const Spec specs[LI_COUNT] = {
    [LI_OPTION] = {.marker = "option", .name = "Option", .kind = N_ENUM},
    [LI_RESULT] = {.marker = "result", .name = "Result", .kind = N_ENUM},
    [LI_SHARED] = {.marker = "shared", .name = "Shared", .kind = N_STRUCT},
    [LI_COPY] = {.marker = "copy", .name = "Copy", .kind = N_TRAIT},
    [LI_SEND] = {.marker = "send", .name = "Send", .kind = N_TRAIT},
    [LI_SYNC] = {.marker = "sync", .name = "Sync", .kind = N_TRAIT},
    [LI_DESTROY] = {.marker = "destroy", .name = "Destroy", .kind = N_TRAIT},
    [LI_ADD] = {.marker = "add", .name = "Add", .kind = N_TRAIT},
    [LI_SUB] = {.marker = "sub", .name = "Sub", .kind = N_TRAIT},
    [LI_MUL] = {.marker = "mul", .name = "Mul", .kind = N_TRAIT},
    [LI_DIV] = {.marker = "div", .name = "Div", .kind = N_TRAIT},
    [LI_REM] = {.marker = "rem", .name = "Rem", .kind = N_TRAIT},
    [LI_NEG] = {.marker = "neg", .name = "Neg", .kind = N_TRAIT},
    [LI_BIT_AND] = {.marker = "bit_and", .name = "BitAnd", .kind = N_TRAIT},
    [LI_BIT_OR] = {.marker = "bit_or", .name = "BitOr", .kind = N_TRAIT},
    [LI_BIT_XOR] = {.marker = "bit_xor", .name = "BitXor", .kind = N_TRAIT},
    [LI_SHL] = {.marker = "shl", .name = "Shl", .kind = N_TRAIT},
    [LI_SHR] = {.marker = "shr", .name = "Shr", .kind = N_TRAIT},
    [LI_NOT] = {.marker = "not", .name = "Not", .kind = N_TRAIT},
    [LI_ADD_ASSIGN] = {.marker = "add_assign", .name = "AddAssign", .kind = N_TRAIT},
    [LI_SUB_ASSIGN] = {.marker = "sub_assign", .name = "SubAssign", .kind = N_TRAIT},
    [LI_MUL_ASSIGN] = {.marker = "mul_assign", .name = "MulAssign", .kind = N_TRAIT},
    [LI_DIV_ASSIGN] = {.marker = "div_assign", .name = "DivAssign", .kind = N_TRAIT},
    [LI_REM_ASSIGN] = {.marker = "rem_assign", .name = "RemAssign", .kind = N_TRAIT},
    [LI_BIT_AND_ASSIGN] = {.marker = "bit_and_assign", .name = "BitAndAssign", .kind = N_TRAIT},
    [LI_BIT_OR_ASSIGN] = {.marker = "bit_or_assign", .name = "BitOrAssign", .kind = N_TRAIT},
    [LI_BIT_XOR_ASSIGN] = {.marker = "bit_xor_assign", .name = "BitXorAssign", .kind = N_TRAIT},
    [LI_SHL_ASSIGN] = {.marker = "shl_assign", .name = "ShlAssign", .kind = N_TRAIT},
    [LI_SHR_ASSIGN] = {.marker = "shr_assign", .name = "ShrAssign", .kind = N_TRAIT},
    [LI_EQ] = {.marker = "eq", .name = "Eq", .kind = N_TRAIT},
    [LI_ORD] = {.marker = "ord", .name = "Ord", .kind = N_TRAIT},
    [LI_ORDERING] = {.marker = "ordering", .name = "Ordering", .kind = N_ENUM},
    [LI_INDEX] = {.marker = "index", .name = "Index", .kind = N_TRAIT},
    [LI_INDEX_MUT] = {.marker = "index_mut", .name = "IndexMut", .kind = N_TRAIT},
    [LI_VIEW] = {.marker = "view", .name = "View", .kind = N_TRAIT},
    [LI_VIEW_MUT] = {.marker = "view_mut", .name = "ViewMut", .kind = N_TRAIT},
    [LI_FROM] = {.marker = "from", .name = "From", .kind = N_TRAIT},
    [LI_RANGE] = {.marker = "range", .name = "Range", .kind = N_STRUCT},
    [LI_RANGE_INCLUSIVE] = {.marker = "range_inclusive",
                            .name = "RangeInclusive",
                            .kind = N_STRUCT},
    [LI_RANGE_FROM] = {.marker = "range_from", .name = "RangeFrom", .kind = N_STRUCT},
    [LI_ITERATOR] = {.marker = "iterator", .name = "Iterator", .kind = N_TRAIT},
    [LI_INTO_ITERATOR] = {.marker = "into_iterator", .name = "IntoIterator", .kind = N_TRAIT},
    [LI_ARCH] = {.marker = "arch", .name = "Arch", .kind = N_ENUM},
    [LI_OS] = {.marker = "os", .name = "Os", .kind = N_ENUM},
    [LI_HEAP] = {.marker = "heap", .name = "Heap", .kind = N_STRUCT},
    [LI_RUNTIME_ALLOC] = {.marker = "runtime_alloc", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_FREE] = {.marker = "runtime_free", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_COPY] = {.marker = "runtime_copy", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_PANIC] = {.marker = "runtime_panic", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_LOCK] = {.marker = "runtime_lock", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_UNLOCK] = {.marker = "runtime_unlock", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_START_THREAD] = {.marker = "runtime_start_thread", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_THREAD] = {.marker = "runtime_thread", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_FAULT] = {.marker = "runtime_fault", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_CHILD] = {.marker = "runtime_child", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_PANIC_LOCK] = {.marker = "runtime_panic_lock", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_START] = {.marker = "runtime_start", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_RUN] = {.marker = "runtime_run", .name = NULL, .kind = N_FN},
    [LI_RUNTIME_RANDOM] = {.marker = "runtime_random", .name = NULL, .kind = N_FN},
    [LI_START_LINKED_THREAD] = {.marker = "start_linked_thread", .name = NULL, .kind = N_FN},
    [LI_WAIT_LINKED_THREAD] = {.marker = "wait_linked_thread", .name = NULL, .kind = N_FN},
    [LI_START_THREAD] = {.marker = "start_thread", .name = NULL, .kind = N_FN},
    [LI_WAIT_THREAD] = {.marker = "wait_thread", .name = NULL, .kind = N_FN},
    [LI_BOX] = {.marker = "box", .name = "Box", .kind = N_STRUCT},
    [LI_BOX_GET] = {.marker = "box_get", .name = NULL, .kind = N_FN},
    [LI_BOX_GET_MUT] = {.marker = "box_get_mut", .name = NULL, .kind = N_FN},
    [LI_SHOW] = {.marker = "show", .name = "Show", .kind = N_TRAIT},
    [LI_WRITER] = {.marker = "writer", .name = "Writer", .kind = N_STRUCT},
    [LI_FMT] = {.marker = "fmt", .name = "Fmt", .kind = N_STRUCT},
    [LI_FILL] = {.marker = "fill", .name = "Fill", .kind = N_ENUM},
    [LI_PIECE] = {.marker = "piece", .name = "Piece", .kind = N_ENUM},
    [LI_SHOW_PIECE] = {.marker = "show_piece", .name = NULL, .kind = N_FN},
    [LI_PANIC_AT] = {.marker = "panic_at", .name = NULL, .kind = N_FN},
    [LI_MAIN_FAILED] = {.marker = "main_failed", .name = NULL, .kind = N_FN},
    [LI_ASSERT_FAILED_AT] = {.marker = "assert_failed_at", .name = NULL, .kind = N_FN},
    [LI_IS_TEST] = {.marker = "is_test", .name = NULL, .kind = N_FN},
    [LI_NO_TEST] = {.marker = "no_test", .name = NULL, .kind = N_FN},
    [LI_TEST_CASES] = {.marker = "test_cases", .name = NULL, .kind = N_FN},
    [LI_NEXT_CASE] = {.marker = "next_case", .name = NULL, .kind = N_FN},
    [LI_MADE_VALUE] = {.marker = "made_value", .name = NULL, .kind = N_FN},
    [LI_BENCH_OF] = {.marker = "bench_of", .name = NULL, .kind = N_FN},
    [LI_PARSE] = {.marker = "parse", .name = "Parse", .kind = N_TRAIT},
    [LI_PARSE_ERROR] = {.marker = "parse_error", .name = "ParseError", .kind = N_ENUM},
    [LI_PARSE_NUMBER] = {.marker = "parse_number", .name = NULL, .kind = N_FN},
    [LI_HASH] = {.marker = "hash", .name = "Hash", .kind = N_TRAIT},
    [LI_HASH_NUMBER] = {.marker = "hash_number", .name = NULL, .kind = N_FN},
    [LI_SIMD] = {.marker = "simd", .name = "Simd", .kind = N_STRUCT},
};
const char *lang_label(Lang kind) {
    return specs[kind].marker;
}
Lang implicit_type(const char *name) {
    if (!strcmp(name, "Option")) {
        return LI_OPTION;
    }
    if (!strcmp(name, "Result")) {
        return LI_RESULT;
    }
    if (!strcmp(name, "Fmt")) {
        return LI_FMT;
    }
    return LI_NONE;
}
Lang implicit_variant(Text name) {
    if (equals(name, "Some") || equals(name, "None")) {
        return LI_OPTION;
    }
    if (equals(name, "Ok") || equals(name, "Err")) {
        return LI_RESULT;
    }
    return LI_NONE;
}
void malformed_lang(Syntax *s, const Node *attr) {
    diagnose(s, (Problem){.span = span_of(attr),
                          .text = "an item takes one `@lang(name)`, and an `impl` block of "
                                  "a built-in type `@lang` alone, or `@lang(integer)`"});
}
static const Node *single_name(const Node *value) {
    const Node *arg = child(value, R_ARGS);
    return arg && arg->kind == N_NAME && !arg->next ? arg : NULL;
}
ImplMark impl_mark(const Syntax *s, const Node *block, const Node **wrong) {
    const bool trait = child(block, R_IMPLEMENTED) != NULL;
    ImplMark mark = UNMARKED_IMPL;
    for (const Node *a = child(block, R_ATTRIBUTES); a; a = a->next) {
        const MarkerKind kind = marker_kind(s, a);
        // What its functions mean is not known under a marker that is not.
        if (kind == MARK_UNKNOWN) {
            return INVALID_IMPL;
        }
        if (kind != MARK_LANG) {
            continue;
        }
        const Node *value = required(a, R_VALUE);
        const Node *arg = single_name(value);
        const bool integer = arg && equals(spelling(s, arg->first), "integer");
        if (trait || mark != UNMARKED_IMPL || (value->kind != N_NAME && !integer)) {
            *wrong = a;
            return INVALID_IMPL;
        }
        mark = integer ? INTEGER_IMPL : BUILTIN_IMPL;
    }
    return mark;
}
static Lang named_item(Syntax *s, const Node *n, const Node *arg) {
    const Text name = spelling(s, arg->first);
    for (Lang i = LI_OPTION; i < LI_COUNT; ++i) {
        const Spec spec = specs[i];
        if (!equals(name, spec.marker)) {
            continue;
        }
        if (n->kind != spec.kind) {
            const char *what = spec.kind == N_ENUM     ? ")` marks an enum"
                               : spec.kind == N_STRUCT ? ")` marks a struct"
                               : spec.kind == N_FN     ? ")` marks a function"
                                                       : ")` marks a trait";
            diagnose(s, (Problem){.span = span_of(arg),
                                  .text = combine(s->arena, "`@lang(", spec.marker, what)});
            return LI_NONE;
        }
        const Token *at = token_of(n, R_NAME);
        const char *expected = spec.name ? spec.name : spec.marker;
        if (!equals(spelling(s, at), expected)) {
            const char *prefix =
                combine(s->arena, "the item `@lang(", spec.marker, ")` marks is named `");
            diagnose(s,
                     (Problem){.span = at->span, .text = combine(s->arena, prefix, expected, "`")});
            return LI_NONE;
        }
        return i;
    }
    diagnose(s, (Problem){.span = span_of(arg),
                          .text = combine(s->arena, "`", copy_text(s->arena, name),
                                          "` names no lang item")});
    return LI_NONE;
}
Lang read_lang(Syntax *s, const Node *n) {
    const size_t before = s->error_count;
    Lang found = LI_NONE;
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(s, a) != MARK_LANG) {
            continue;
        }
        const Node *arg = single_name(required(a, R_VALUE));
        if (!arg) {
            malformed_lang(s, a);
            continue;
        }
        const Lang item = named_item(s, n, arg);
        if (item != LI_NONE) {
            if (found != LI_NONE || before != s->error_count) {
                malformed_lang(s, a);
            }
            found = item;
        }
    }
    return before == s->error_count ? found : LI_NONE;
}
const Item *require_lang(Syntax *s, const LangItems *items, Lang kind, Span span, const char *use) {
    assert(kind != LI_NONE);
    const Item *item = items->items[kind];
    if (!item) {
        const char *prefix =
            combine(s->arena, use,
                    specs[kind].kind == N_TRAIT && kind != LI_SHOW ? " the trait marked `@lang("
                                                                   : " the item marked `@lang(",
                    specs[kind].marker);
        diagnose(s, (Problem){.span = span,
                              .text = combine(s->arena, prefix,
                                              ")`, which no package of the program declares", "")});
    }
    return item;
}

static const Operator operators[V_SHR_ASSIGN + 1] = {
    [V_ADD] = {.lang = LI_ADD, .name = "add"},
    [V_SUB] = {.lang = LI_SUB, .name = "sub"},
    [V_MUL] = {.lang = LI_MUL, .name = "mul"},
    [V_DIV] = {.lang = LI_DIV, .name = "div"},
    [V_REM] = {.lang = LI_REM, .name = "rem"},
    [V_NEG] = {.lang = LI_NEG, .name = "neg"},
    [V_BIT_AND] = {.lang = LI_BIT_AND, .name = "bit_and"},
    [V_BIT_OR] = {.lang = LI_BIT_OR, .name = "bit_or"},
    [V_BIT_XOR] = {.lang = LI_BIT_XOR, .name = "bit_xor"},
    [V_SHL] = {.lang = LI_SHL, .name = "shl"},
    [V_SHR] = {.lang = LI_SHR, .name = "shr"},
    [V_NOT] = {.lang = LI_NOT, .name = "not"},
    [V_BIT_AND_ASSIGN] = {.lang = LI_BIT_AND_ASSIGN, .name = "bit_and_assign"},
    [V_BIT_OR_ASSIGN] = {.lang = LI_BIT_OR_ASSIGN, .name = "bit_or_assign"},
    [V_BIT_XOR_ASSIGN] = {.lang = LI_BIT_XOR_ASSIGN, .name = "bit_xor_assign"},
    [V_SHL_ASSIGN] = {.lang = LI_SHL_ASSIGN, .name = "shl_assign"},
    [V_SHR_ASSIGN] = {.lang = LI_SHR_ASSIGN, .name = "shr_assign"},
    [V_ADD_ASSIGN] = {.lang = LI_ADD_ASSIGN, .name = "add_assign"},
    [V_SUB_ASSIGN] = {.lang = LI_SUB_ASSIGN, .name = "sub_assign"},
    [V_MUL_ASSIGN] = {.lang = LI_MUL_ASSIGN, .name = "mul_assign"},
    [V_DIV_ASSIGN] = {.lang = LI_DIV_ASSIGN, .name = "div_assign"},
    [V_REM_ASSIGN] = {.lang = LI_REM_ASSIGN, .name = "rem_assign"},
    [V_EQ] = {.lang = LI_EQ, .name = "eq"},
    [V_NE] = {.lang = LI_EQ, .name = "ne"},
    [V_LT] = {.lang = LI_ORD, .name = "lt"},
    [V_GT] = {.lang = LI_ORD, .name = "gt"},
    [V_LE] = {.lang = LI_ORD, .name = "le"},
    [V_GE] = {.lang = LI_ORD, .name = "ge"}};
Operator operator_of(Tag op) {
    return operators[op];
}
