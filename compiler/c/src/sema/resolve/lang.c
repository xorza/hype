#include "marker_kind.h"
#include <assert.h>
#include <string.h>

typedef struct {
    const char *marker;
    const char *name;
    NodeKind kind;
} Spec;

static const Spec specs[LI_COUNT] = {
    [LI_OPTION] = {"option", "Option", N_ENUM},
    [LI_RESULT] = {"result", "Result", N_ENUM},
    [LI_SHARED] = {"shared", "Shared", N_STRUCT},
    [LI_COPY] = {"copy", "Copy", N_TRAIT},
    [LI_SEND] = {"send", "Send", N_TRAIT},
    [LI_SYNC] = {"sync", "Sync", N_TRAIT},
    [LI_DESTROY] = {"destroy", "Destroy", N_TRAIT},
    [LI_ADD] = {"add", "Add", N_TRAIT},
    [LI_SUB] = {"sub", "Sub", N_TRAIT},
    [LI_MUL] = {"mul", "Mul", N_TRAIT},
    [LI_DIV] = {"div", "Div", N_TRAIT},
    [LI_REM] = {"rem", "Rem", N_TRAIT},
    [LI_NEG] = {"neg", "Neg", N_TRAIT},
    [LI_BIT_AND] = {"bit_and", "BitAnd", N_TRAIT},
    [LI_BIT_OR] = {"bit_or", "BitOr", N_TRAIT},
    [LI_BIT_XOR] = {"bit_xor", "BitXor", N_TRAIT},
    [LI_SHL] = {"shl", "Shl", N_TRAIT},
    [LI_SHR] = {"shr", "Shr", N_TRAIT},
    [LI_NOT] = {"not", "Not", N_TRAIT},
    [LI_ADD_ASSIGN] = {"add_assign", "AddAssign", N_TRAIT},
    [LI_SUB_ASSIGN] = {"sub_assign", "SubAssign", N_TRAIT},
    [LI_MUL_ASSIGN] = {"mul_assign", "MulAssign", N_TRAIT},
    [LI_DIV_ASSIGN] = {"div_assign", "DivAssign", N_TRAIT},
    [LI_REM_ASSIGN] = {"rem_assign", "RemAssign", N_TRAIT},
    [LI_BIT_AND_ASSIGN] = {"bit_and_assign", "BitAndAssign", N_TRAIT},
    [LI_BIT_OR_ASSIGN] = {"bit_or_assign", "BitOrAssign", N_TRAIT},
    [LI_BIT_XOR_ASSIGN] = {"bit_xor_assign", "BitXorAssign", N_TRAIT},
    [LI_SHL_ASSIGN] = {"shl_assign", "ShlAssign", N_TRAIT},
    [LI_SHR_ASSIGN] = {"shr_assign", "ShrAssign", N_TRAIT},
    [LI_EQ] = {"eq", "Eq", N_TRAIT},
    [LI_ORD] = {"ord", "Ord", N_TRAIT},
    [LI_ORDERING] = {"ordering", "Ordering", N_ENUM},
    [LI_INDEX] = {"index", "Index", N_TRAIT},
    [LI_INDEX_MUT] = {"index_mut", "IndexMut", N_TRAIT},
    [LI_FROM] = {"from", "From", N_TRAIT},
    [LI_RANGE] = {"range", "Range", N_STRUCT},
    [LI_RANGE_INCLUSIVE] = {"range_inclusive", "RangeInclusive", N_STRUCT},
    [LI_RANGE_FROM] = {"range_from", "RangeFrom", N_STRUCT},
    [LI_ITERATOR] = {"iterator", "Iterator", N_TRAIT},
    [LI_INTO_ITERATOR] = {"into_iterator", "IntoIterator", N_TRAIT},
    [LI_ARCH] = {"arch", "Arch", N_ENUM},
    [LI_OS] = {"os", "Os", N_ENUM},
    [LI_HEAP] = {"heap", "Heap", N_STRUCT},
    [LI_RUNTIME_ALLOC] = {"runtime_alloc", NULL, N_FN},
    [LI_RUNTIME_FREE] = {"runtime_free", NULL, N_FN},
    [LI_RUNTIME_COPY] = {"runtime_copy", NULL, N_FN},
    [LI_RUNTIME_PANIC] = {"runtime_panic", NULL, N_FN},
    [LI_RUNTIME_LOCK] = {"runtime_lock", NULL, N_FN},
    [LI_RUNTIME_UNLOCK] = {"runtime_unlock", NULL, N_FN},
    [LI_RUNTIME_START_THREAD] = {"runtime_start_thread", NULL, N_FN},
    [LI_RUNTIME_THREAD] = {"runtime_thread", NULL, N_FN},
    [LI_RUNTIME_FAULT] = {"runtime_fault", NULL, N_FN},
    [LI_RUNTIME_CHILD] = {"runtime_child", NULL, N_FN},
    [LI_RUNTIME_PANIC_LOCK] = {"runtime_panic_lock", NULL, N_FN},
    [LI_RUNTIME_START] = {"runtime_start", NULL, N_FN},
    [LI_RUNTIME_RUN] = {"runtime_run", NULL, N_FN},
    [LI_RUNTIME_RANDOM] = {"runtime_random", NULL, N_FN},
    [LI_START_LINKED_THREAD] = {"start_linked_thread", NULL, N_FN},
    [LI_WAIT_LINKED_THREAD] = {"wait_linked_thread", NULL, N_FN},
    [LI_START_THREAD] = {"start_thread", NULL, N_FN},
    [LI_WAIT_THREAD] = {"wait_thread", NULL, N_FN},
    [LI_BOX] = {"box", "Box", N_STRUCT},
    [LI_BOX_GET] = {"box_get", NULL, N_FN},
    [LI_BOX_GET_MUT] = {"box_get_mut", NULL, N_FN},
    [LI_SHOW] = {"show", "Show", N_TRAIT},
    [LI_WRITER] = {"writer", "Writer", N_STRUCT},
    [LI_FMT] = {"fmt", "Fmt", N_STRUCT},
    [LI_FILL] = {"fill", "Fill", N_ENUM},
    [LI_PIECE] = {"piece", "Piece", N_ENUM},
    [LI_SHOW_PIECE] = {"show_piece", NULL, N_FN},
    [LI_PANIC_AT] = {"panic_at", NULL, N_FN},
    [LI_MAIN_FAILED] = {"main_failed", NULL, N_FN},
    [LI_ASSERT_FAILED_AT] = {"assert_failed_at", NULL, N_FN},
    [LI_IS_TEST] = {"is_test", NULL, N_FN},
    [LI_NO_TEST] = {"no_test", NULL, N_FN},
    [LI_TEST_CASES] = {"test_cases", NULL, N_FN},
    [LI_NEXT_CASE] = {"next_case", NULL, N_FN},
    [LI_MADE_VALUE] = {"made_value", NULL, N_FN},
    [LI_BENCH_OF] = {"bench_of", NULL, N_FN},
    [LI_PARSE] = {"parse", "Parse", N_TRAIT},
    [LI_PARSE_ERROR] = {"parse_error", "ParseError", N_ENUM},
    [LI_PARSE_NUMBER] = {"parse_number", NULL, N_FN},
    [LI_HASH] = {"hash", "Hash", N_TRAIT},
    [LI_HASH_NUMBER] = {"hash_number", NULL, N_FN},
    [LI_SIMD] = {"simd", "Simd", N_STRUCT},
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
    [V_ADD] = {LI_ADD, "add"},
    [V_SUB] = {LI_SUB, "sub"},
    [V_MUL] = {LI_MUL, "mul"},
    [V_DIV] = {LI_DIV, "div"},
    [V_REM] = {LI_REM, "rem"},
    [V_NEG] = {LI_NEG, "neg"},
    [V_BIT_AND] = {LI_BIT_AND, "bit_and"},
    [V_BIT_OR] = {LI_BIT_OR, "bit_or"},
    [V_BIT_XOR] = {LI_BIT_XOR, "bit_xor"},
    [V_SHL] = {LI_SHL, "shl"},
    [V_SHR] = {LI_SHR, "shr"},
    [V_NOT] = {LI_NOT, "not"},
    [V_BIT_AND_ASSIGN] = {LI_BIT_AND_ASSIGN, "bit_and_assign"},
    [V_BIT_OR_ASSIGN] = {LI_BIT_OR_ASSIGN, "bit_or_assign"},
    [V_BIT_XOR_ASSIGN] = {LI_BIT_XOR_ASSIGN, "bit_xor_assign"},
    [V_SHL_ASSIGN] = {LI_SHL_ASSIGN, "shl_assign"},
    [V_SHR_ASSIGN] = {LI_SHR_ASSIGN, "shr_assign"},
    [V_ADD_ASSIGN] = {LI_ADD_ASSIGN, "add_assign"},
    [V_SUB_ASSIGN] = {LI_SUB_ASSIGN, "sub_assign"},
    [V_MUL_ASSIGN] = {LI_MUL_ASSIGN, "mul_assign"},
    [V_DIV_ASSIGN] = {LI_DIV_ASSIGN, "div_assign"},
    [V_REM_ASSIGN] = {LI_REM_ASSIGN, "rem_assign"},
    [V_EQ] = {LI_EQ, "eq"},
    [V_NE] = {LI_EQ, "ne"},
    [V_LT] = {LI_ORD, "lt"},
    [V_GT] = {LI_ORD, "gt"},
    [V_LE] = {LI_ORD, "le"},
    [V_GE] = {LI_ORD, "ge"}};
Operator operator_of(Tag op) {
    return operators[op];
}
