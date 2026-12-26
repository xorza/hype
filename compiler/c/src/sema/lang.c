#include "scope.h"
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
    [LI_PARSE] = {"parse", "Parse", N_TRAIT},
    [LI_PARSE_ERROR] = {"parse_error", "ParseError", N_ENUM},
    [LI_PARSE_NUMBER] = {"parse_number", NULL, N_FN},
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
bool mark_named(const Syntax *s, const Node *attr, const char *name) {
    const Node *value = required(attr, R_VALUE);
    return value->kind == N_NAME && equals(spelling(s, value->first), name);
}
void refuse_marker(Syntax *s, const Node *attr) {
    const char *message = mark_named(s, attr, "exact")
                              ? "`@exact` stands on a type parameter of a struct or an enum"
                              : "no such marker stands here: a program's own is of a field, a "
                                "variant, a type or a function";
    diagnose(s, (Problem){.span = span_of(attr), .text = message});
}
void unknown_marker(Syntax *s, const Node *attr) {
    if (mark_named(s, attr, "exact")) {
        refuse_marker(s, attr);
        return;
    }
    const Span span = span_of(attr);
    const char *name = copy_text(s->arena, span_text(s, span));
    diagnose(s, (Problem){
                    .span = span,
                    .text = combine(
                        s->arena, "the compiler has no marker `", name,
                        "` here, and one of the program's own is a struct, named with a capital")});
}
bool speed_hint(const Syntax *s, const Node *a) {
    const Node *value = required(a, R_VALUE);
    if (value->kind != N_NAME) {
        return false;
    }
    Text name = spelling(s, value->first);
    return equals(name, "cold") || equals(name, "inline");
}
void check_hints(Syntax *s, const Node *n) {
    const Node *cold = NULL, *inlined = NULL;
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        if (n->kind == N_TEST || !speed_hint(s, a)) {
            continue;
        }
        const bool is_cold = equals(spelling(s, required(a, R_VALUE)->first), "cold");
        const Node **first = is_cold ? &cold : &inlined;
        const char *name = is_cold ? "@cold" : "@inline";
        if (n->kind != N_FN || !child(n, R_BODY)) {
            diagnose(
                s,
                (Problem){
                    .span = span_of(a),
                    .text = combine(
                        s->arena, "`", name,
                        "` hints how fast a function should be, and stands on one with a body")});
        } else if (*first) {
            diagnose(s, (Problem){.span = span_of(a),
                                  .text = combine(s->arena, "`", name, "` is written twice"),
                                  .note_file = &s->file,
                                  .note_span = span_of(*first),
                                  .note = "the first is here"});
        } else {
            *first = a;
        }
    }
}
bool marker_of(const Syntax *s, const Node *attr, const char *name) {
    const Node *v = required(attr, R_VALUE);
    const Node *callee = v->kind == N_CALL ? required(v, R_CALLEE) : v;
    return callee->kind == N_NAME && equals(spelling(s, callee->first), name);
}
bool lang_marker(const Syntax *s, const Node *attr) {
    return marker_of(s, attr, "lang");
}
static void malformed(Syntax *s, const Node *attr) {
    diagnose(s, (Problem){.span = span_of(attr),
                          .text = "an item takes one `@lang(name)`, and an `impl` block of "
                                  "a built-in type `@lang` alone, or `@lang(integer)`"});
}
static const Node *single_name(const Node *value) {
    const Node *arg = child(value, R_ARGS);
    return arg && arg->kind == N_NAME && !arg->next ? arg : NULL;
}
ImplMark impl_mark(Syntax *s, const Node *block) {
    const Node *first = child(block, R_ATTRIBUTES);
    if (!first) {
        return UNMARKED_IMPL;
    }
    ImplMark mark = UNMARKED_IMPL;
    for (const Node *a = first; a; a = a->next) {
        if (!lang_marker(s, a)) {
            continue;
        }
        const Node *value = required(a, R_VALUE);
        const Node *arg = single_name(value);
        if (value->kind == N_NAME) {
            mark = BUILTIN_IMPL;
        } else if (arg && equals(spelling(s, arg->first), "integer")) {
            mark = INTEGER_IMPL;
        } else {
            malformed(s, a);
            return INVALID_IMPL;
        }
    }
    const bool trait = child(block, R_IMPLEMENTED) != NULL;
    if (first->next || (mark == UNMARKED_IMPL && !(trait && mark_named(s, first, "default")))) {
        if (!speed_hint(s, first) && !deprecated_marker(s, first)) {
            refuse_marker(s, first);
        }
        return INVALID_IMPL;
    }
    if (trait && mark != UNMARKED_IMPL) {
        malformed(s, first);
        return INVALID_IMPL;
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
        if (!lang_marker(s, a)) {
            continue;
        }
        const Node *arg = single_name(required(a, R_VALUE));
        if (!arg) {
            malformed(s, a);
            continue;
        }
        const Lang item = named_item(s, n, arg);
        if (item != LI_NONE) {
            if (found != LI_NONE || before != s->error_count) {
                malformed(s, a);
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
