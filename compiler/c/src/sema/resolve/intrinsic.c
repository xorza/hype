#include "sema/drive/check.h"
#include <string.h>

typedef enum {
    FREE_FUNCTION,
    ASYNC_FUNCTION,
    POINTER_METHOD,
    MUTABLE_METHOD,
    SHARED_METHOD,
    ARRAY_METHOD,
    SEQUENCE_METHOD,
    STR_METHOD,
    SLICE_METHOD
} Owner;

typedef enum {
    VOID_RESULT,
    WORD,
    SIGNED_WORD,
    U64_ARG,
    BOOL_ARG,
    JOB,
    START_PTR,
    BYTE_PTR,
    BYTE_MUT_PTR,
    U64_PTR,
    TEXT,
    BYTES,
    TEXTS,
    NEVER_RESULT,
    FMT_ARG,
    OPTION_PTR,
    OPTION_T_PTR,
    OS_ARG,
    ARCH_ARG,
    SELF_ARG,
    SELF_REF,
    SELF_MUT,
    T_ARG,
    T_PTR,
    T_MUT_PTR,
    ARRAY_ARG,
    T_SLICE,
    T_SLICE_MUT,
    OFFSET_RESULT,
    CAST_RESULT
} Form;
typedef struct {
    const char *name;
    Form type;
} ParameterForm;
typedef struct {
    const char *name;
    Owner owner;
    unsigned generics;
    Tag safety;
    Form result;
    ParameterForm parameters[7];
} Signature;

#define SYSTEM_WORDS                                                                               \
    {                                                                                              \
        {"number", WORD}, {"a", WORD}, {"b", WORD}, {"c", WORD}, {"d", WORD}, {"e", WORD}, {       \
            "f", WORD                                                                              \
        }                                                                                          \
    }
static const Signature signatures[INTRINSIC_COUNT] = {
    [TARGET_OS] = {"target_os", FREE_FUNCTION, 0, V_SAFE, OS_ARG, {{0}}},
    [TARGET_ARCH] = {"target_arch", FREE_FUNCTION, 0, V_SAFE, ARCH_ARG, {{0}}},
    [SIZE_OF] = {"size_of", FREE_FUNCTION, 1, V_SAFE, WORD, {{0}}},
    [ALIGN_OF] = {"align_of", FREE_FUNCTION, 1, V_SAFE, WORD, {{0}}},
    [PTR_ADD] =
        {"add", POINTER_METHOD, 0, V_UNSAFE, OFFSET_RESULT, {{"self", SELF_ARG}, {"count", WORD}}},
    [PTR_SUB] =
        {"sub", POINTER_METHOD, 0, V_UNSAFE, OFFSET_RESULT, {{"self", SELF_ARG}, {"count", WORD}}},
    [PTR_CAST] = {"cast", POINTER_METHOD, 1, V_SAFE, CAST_RESULT, {{"self", SELF_ARG}}},
    [PTR_CAST_MUT] = {"cast_mut", SHARED_METHOD, 0, V_SAFE, T_MUT_PTR, {{"self", SELF_ARG}}},
    [PTR_DISTANCE] = {"offset_from",
                      POINTER_METHOD,
                      0,
                      V_UNSAFE,
                      SIGNED_WORD,
                      {{"self", SELF_ARG}, {"origin", SELF_ARG}}},
    [PTR_ADDRESS] = {"address", POINTER_METHOD, 0, V_SAFE, WORD, {{"self", SELF_ARG}}},
    [PTR_READ] = {"read", POINTER_METHOD, 0, V_UNSAFE, T_ARG, {{"self", SELF_ARG}}},
    [PTR_WRITE] =
        {"write", MUTABLE_METHOD, 0, V_UNSAFE, VOID_RESULT, {{"self", SELF_ARG}, {"value", T_ARG}}},
    [PTR_DROP] = {"drop_in_place", MUTABLE_METHOD, 0, V_UNSAFE, VOID_RESULT, {{"self", SELF_ARG}}},
    [VALUE_SIZE] = {"size_of_value", MUTABLE_METHOD, 0, V_UNSAFE, WORD, {{"self", SELF_ARG}}},
    [VALUE_ALIGN] = {"align_of_value", MUTABLE_METHOD, 0, V_UNSAFE, WORD, {{"self", SELF_ARG}}},
    [SEQ_LEN] = {"len", SEQUENCE_METHOD, 0, V_SAFE, WORD, {{"self", SELF_REF}}},
    [SLICE_PTR] = {"as_ptr", SLICE_METHOD, 0, V_SAFE, T_PTR, {{"self", SELF_REF}}},
    [SLICE_MUT_PTR] = {"as_mut_ptr", SLICE_METHOD, 0, V_SAFE, T_MUT_PTR, {{"self", SELF_MUT}}},
    [STR_BYTES] = {"as_bytes", STR_METHOD, 0, V_SAFE, BYTES, {{"self", SELF_REF}}},
    [STR_FROM_BYTES] = {"from_bytes_unchecked", STR_METHOD, 0, V_UNSAFE, TEXT, {{"bytes", BYTES}}},
    [FROM_PARTS] =
        {"from_parts", FREE_FUNCTION, 1, V_UNSAFE, T_SLICE, {{"pointer", T_PTR}, {"len", WORD}}},
    [FROM_PARTS_MUT] = {"from_parts_mut",
                        FREE_FUNCTION,
                        1,
                        V_UNSAFE,
                        T_SLICE_MUT,
                        {{"pointer", T_MUT_PTR}, {"len", WORD}}},
    [FROM_ADDRESS] = {"from_address", FREE_FUNCTION, 1, V_SAFE, OPTION_T_PTR, {{"address", WORD}}},
    [SYSCALL] = {"syscall", FREE_FUNCTION, 0, V_UNSAFE, SIGNED_WORD, SYSTEM_WORDS},
    [ATOMIC_LOAD] = {"atomic_load", FREE_FUNCTION, 0, V_UNSAFE, U64_ARG, {{"from", U64_PTR}}},
    [ATOMIC_STORE] = {"atomic_store",
                      FREE_FUNCTION,
                      0,
                      V_UNSAFE,
                      VOID_RESULT,
                      {{"to", U64_PTR}, {"value", U64_ARG}}},
    [ATOMIC_SWAP] =
        {"atomic_swap", FREE_FUNCTION, 0, V_UNSAFE, U64_ARG, {{"at", U64_PTR}, {"new", U64_ARG}}},
    [ATOMIC_COMPARE_SWAP] = {"atomic_compare_swap",
                             FREE_FUNCTION,
                             0,
                             V_UNSAFE,
                             U64_ARG,
                             {{"at", U64_PTR}, {"expected", U64_ARG}, {"new", U64_ARG}}},
    [LOCK] = {"lock", FREE_FUNCTION, 0, V_UNSAFE, VOID_RESULT, {{"word", U64_PTR}}},
    [UNLOCK] = {"unlock", FREE_FUNCTION, 0, V_UNSAFE, VOID_RESULT, {{"word", U64_PTR}}},
    [START_RUN] = {"start_run", FREE_FUNCTION, 0, V_UNSAFE, VOID_RESULT, {{"job", JOB}}},
    [RESUME] =
        {"resume", FREE_FUNCTION, 0, V_UNSAFE, BOOL_ARG, {{"job", JOB}, {"task", BYTE_MUT_PTR}}},
    [CURRENT_TASK] = {"current_task", ASYNC_FUNCTION, 0, V_SAFE, BYTE_MUT_PTR, {{0}}},
    [END_TURN] = {"end_turn", ASYNC_FUNCTION, 0, V_UNSAFE, VOID_RESULT, {{0}}},
    [START_THREAD] = {"start_thread",
                      FREE_FUNCTION,
                      0,
                      V_UNSAFE,
                      BOOL_ARG,
                      {{"thread", U64_PTR}, {"argument", BYTE_MUT_PTR}}},
    [CLONE] = {"clone", FREE_FUNCTION, 0, V_UNSAFE, SIGNED_WORD, SYSTEM_WORDS},
    [CLONE_CHILD] = {"clone_child", FREE_FUNCTION, 0, V_UNSAFE, SIGNED_WORD, SYSTEM_WORDS},
    [THREAD_ENTRY] = {"thread_entry", FREE_FUNCTION, 0, V_SAFE, WORD, {{0}}},
    [SIGNAL_RETURN] = {"signal_return", FREE_FUNCTION, 0, V_SAFE, WORD, {{0}}},
    [FAULT_ENTRY] = {"fault_entry", FREE_FUNCTION, 0, V_SAFE, WORD, {{0}}},
    [HEAP_ALLOC] =
        {"heap_alloc", FREE_FUNCTION, 0, V_UNSAFE, OPTION_PTR, {{"size", WORD}, {"align", WORD}}},
    [HEAP_FREE] = {"heap_free",
                   FREE_FUNCTION,
                   0,
                   V_UNSAFE,
                   VOID_RESULT,
                   {{"pointer", BYTE_MUT_PTR}, {"size", WORD}, {"align", WORD}}},
    [COPY_BYTES] = {"copy_bytes",
                    FREE_FUNCTION,
                    0,
                    V_UNSAFE,
                    VOID_RESULT,
                    {{"from", BYTE_PTR}, {"to", BYTE_MUT_PTR}, {"size", WORD}}},
    [RANDOM_WORD] = {"random_word", FREE_FUNCTION, 0, V_UNSAFE, U64_ARG, {{0}}},
    [ARRAY_FILLED] = {"filled", ARRAY_METHOD, 0, V_SAFE, ARRAY_ARG, {{"value", T_ARG}}},
    [FORGET] = {"forget", FREE_FUNCTION, 1, V_SAFE, VOID_RESULT, {{"value", T_ARG}}},
    [START_DATA] = {"start_data", FREE_FUNCTION, 0, V_UNSAFE, START_PTR, {{0}}},
    [OUT_OF_MEMORY] = {"out_of_memory", FREE_FUNCTION, 0, V_SAFE, NEVER_RESULT, {{0}}},
    [UNREACHABLE_CODE] = {"unreachable", FREE_FUNCTION, 0, V_SAFE, NEVER_RESULT, {{0}}},
    [NOT_IMPLEMENTED] = {"not_implemented", FREE_FUNCTION, 0, V_SAFE, NEVER_RESULT, {{0}}},
    [PANIC] = {"panic", FREE_FUNCTION, 0, V_SAFE, NEVER_RESULT, {{"message", FMT_ARG}}},
    [ASSERT_TRUE] = {"assert", FREE_FUNCTION, 0, V_SAFE, VOID_RESULT, {{"holds", BOOL_ARG}}},
    [CORE_FILES] = {"core_files", FREE_FUNCTION, 0, V_SAFE, TEXTS, {{0}}},
    [PANIC_TEXT] = {"panic_text", FREE_FUNCTION, 0, V_UNSAFE, VOID_RESULT, {{"text", TEXT}}},
    [PANIC_END] = {"panic_end", FREE_FUNCTION, 0, V_SAFE, NEVER_RESULT, {{0}}},
};
#undef SYSTEM_WORDS

static const char *const spellings[] = {[VOID_RESULT] = "()",
                                        [WORD] = "usize",
                                        [SIGNED_WORD] = "isize",
                                        [U64_ARG] = "u64",
                                        [BOOL_ARG] = "bool",
                                        [JOB] = "&mut async fn()",
                                        [BYTE_PTR] = "*u8",
                                        [BYTE_MUT_PTR] = "*mut u8",
                                        [U64_PTR] = "*mut u64",
                                        [TEXT] = "&Str",
                                        [BYTES] = "&[u8]",
                                        [TEXTS] = "&[&Str]",
                                        [NEVER_RESULT] = "Never",
                                        [FMT_ARG] = "Fmt",
                                        [OPTION_PTR] = "Option[*mut u8]",
                                        [OPTION_T_PTR] = "Option[*mut T]",
                                        [OS_ARG] = "Os",
                                        [ARCH_ARG] = "Arch",
                                        [SELF_ARG] = "Self",
                                        [SELF_REF] = "&Self",
                                        [SELF_MUT] = "&mut Self",
                                        [T_ARG] = "T",
                                        [T_PTR] = "*T",
                                        [T_MUT_PTR] = "*mut T",
                                        [ARRAY_ARG] = "Array[T, N]",
                                        [T_SLICE] = "&[T]",
                                        [T_SLICE_MUT] = "&mut [T]",
                                        [OFFSET_RESULT] = "*T",
                                        [CAST_RESULT] = "*U"};
static bool owner_matches(Owner owner, Type type) {
    switch (owner) {
    case FREE_FUNCTION:
    case ASYNC_FUNCTION:
        return !type.name;
    case POINTER_METHOD:
        return pointer(type);
    case MUTABLE_METHOD:
        return type.kind == MUT_PTR;
    case SHARED_METHOD:
        return type.kind == RAW_PTR;
    case ARRAY_METHOD:
        return type.kind == ARRAY_TYPE;
    case SEQUENCE_METHOD:
        return type.kind == STR_TYPE || type.kind == SLICE_TYPE;
    case STR_METHOD:
        return type.kind == STR_TYPE;
    case SLICE_METHOD:
        return type.kind == SLICE_TYPE;
    }
    return false;
}
static bool matches(const Function *f, Form form, Type actual) {
    switch (form) {
    case JOB:
        return run_job(actual);
    case SELF_ARG:
    case OFFSET_RESULT:
    case ARRAY_ARG:
        return same_type(f->owner, actual);
    case SELF_REF:
    case SELF_MUT:
        return actual.kind == (form == SELF_REF ? SHARED_REF : MUT_REF) &&
               same_type(f->owner, *element_of(actual));
    case T_PTR:
    case T_MUT_PTR:
        return actual.kind == (form == T_PTR ? RAW_PTR : MUT_PTR) &&
               matches(f, T_ARG, *element_of(actual));
    case T_ARG:
        return actual.kind == TYPE_PARAM && f->generics.count &&
               parameter_if_any(actual) == f->generics.params[0];
    case CAST_RESULT:
        return f->generics.count == 2 && actual.kind == f->owner.kind &&
               element_of(actual)->kind == TYPE_PARAM &&
               parameter_if_any(*element_of(actual)) == f->generics.params[1];
    case T_SLICE:
    case T_SLICE_MUT:
        return actual.kind == (form == T_SLICE ? SHARED_REF : MUT_REF) &&
               element_of(actual)->kind == SLICE_TYPE &&
               matches(f, T_ARG, *element_of(*element_of(actual)));
    case ARCH_ARG:
        return is_lang(actual, LI_ARCH);
    case OS_ARG:
        return is_lang(actual, LI_OS);
    case FMT_ARG:
        return is_lang(actual, LI_FMT);
    case OPTION_PTR:
    case OPTION_T_PTR:
        return is_lang(actual, LI_OPTION) && named_record(actual)->generics.count == 1 &&
               matches(f, form == OPTION_PTR ? BYTE_MUT_PTR : T_MUT_PTR,
                       named_record(actual)->generics.args[0].type);
    case WORD:
    case SIGNED_WORD:
    case U64_ARG:
    case BOOL_ARG:
    case NEVER_RESULT:
        return same_type(actual, primitive(spellings[form]));
    case START_PTR:
        return actual.kind == MUT_PTR && element_of(actual)->kind == ARRAY_TYPE &&
               !parameter_if_any(*element_of(actual)) &&
               array_length(*element_of(actual)) == START_WORDS &&
               matches(f, WORD, *element_of(*element_of(actual)));
    case BYTE_MUT_PTR:
    case BYTE_PTR:
    case U64_PTR:
        return actual.kind == (form == BYTE_PTR ? RAW_PTR : MUT_PTR) &&
               same_type(*element_of(actual), primitive(form == U64_PTR ? "u64" : "u8"));
    case VOID_RESULT:
        return actual.kind == UNIT;
    case TEXT:
        return actual.kind == SHARED_REF && element_of(actual)->kind == STR_TYPE;
    case BYTES:
    case TEXTS:
        return actual.kind == SHARED_REF && element_of(actual)->kind == SLICE_TYPE &&
               (form == BYTES ? same_type(*element_of(*element_of(actual)), primitive("u8"))
                              : matches(f, TEXT, *element_of(*element_of(actual))));
    }
    return false;
}
static size_t arity(const Signature *spec) {
    size_t count = 0;
    while (count < 7 && spec->parameters[count].name) {
        ++count;
    }
    return count;
}
static bool accepts(const Function *f, const Signature *spec) {
    const bool receiver = spec->parameters[0].name && !strcmp(spec->parameters[0].name, "self");
    if (f->waits != (spec->owner == ASYNC_FUNCTION) || tag_of(f->node, R_SAFETY) != spec->safety ||
        f->arity != arity(spec) || has_receiver(f) != receiver ||
        f->generics.count != f->impl_count + spec->generics ||
        !matches(f, spec->result, f->result)) {
        return false;
    }
    if (spec->generics && f->generics.params[f->impl_count]->node->kind != N_TYPE_PARAM) {
        return false;
    }
    if (spec->owner == ARRAY_METHOD && !type_parameter(*element_of(f->owner))->copyable) {
        return false;
    }
    for (size_t i = 0; i < f->arity; i++) {
        if (!matches(f, spec->parameters[i].type, f->params[i].type)) {
            return false;
        }
    }
    return true;
}
static const char *expected(Arena *arena, const Signature *spec) {
    Buffer b = {.arena = arena};
    if (spec->owner == ASYNC_FUNCTION) {
        write_string(&b, "async ");
    }
    write_string(&b, spec->safety == V_UNSAFE ? "unsafe fn " : "fn ");
    write_string(&b, spec->name);
    if (spec->generics) {
        write_string(&b, spec->owner == POINTER_METHOD ? "[U]" : "[T]");
    }
    write_string(&b, "(");
    const size_t count = arity(spec);
    for (size_t i = 0; i < count; ++i) {
        if (i) {
            write_string(&b, ", ");
        }
        write_string(&b, spec->parameters[i].name);
        write_string(&b, ": ");
        write_string(&b, spellings[spec->parameters[i].type]);
    }
    write_string(&b, ")");
    if (spec->result != VOID_RESULT) {
        write_string(&b, " -> ");
        if (spec->result == START_PTR) {
            write_string(&b, "*mut Array[usize, ");
            decimal(&b, START_WORDS);
            write_string(&b, "]");
        } else {
            write_string(&b, spellings[spec->result]);
        }
    }
    repeat(&b, 0, 1);
    return b.data;
}
static Intrinsic supplied(Type owner, const char *name) {
    for (Intrinsic i = TARGET_OS; i < INTRINSIC_COUNT; ++i) {
        const Signature *spec = &signatures[i];
        if (owner_matches(spec->owner, owner) && !strcmp(spec->name, name)) {
            return i;
        }
    }
    return NO_INTRINSIC;
}
void check_intrinsic(Function *f, const Package *core) {
    Syntax *s = f->module->syntax;
    const Token *at = token_of(f->node, R_NAME);
    const char *name = token_text(s, at);
    const Node *body = child(f->node, R_BODY);
    const Intrinsic i = supplied(f->owner, name);
    if (body && i == NO_INTRINSIC && !f->owner.name && f->package == core) {
        return;
    }
    if (body) {
        diagnose(
            s, (Problem){
                   .span = span_of(body),
                   .text = "a function marked `@intrinsic` has no body: the compiler supplies it"});
    }
    if (i != NO_INTRINSIC) {
        const Signature *spec = &signatures[i];
        if (wrong_value_type(f->generics)) {
            f->unread_signature = true;
        } else if (!accepts(f, spec)) {
            f->unread_signature = true;
            const char *prefix = combine(s->arena, "the compiler supplies `", name, "` as `");
            diagnose(s,
                     (Problem){.span = at->span,
                               .text = combine(s->arena, prefix, expected(s->arena, spec), "`")});
        } else {
            f->intrinsic = i;
        }
        return;
    }
    f->unread_signature = true;
    diagnose(s, (Problem){.span = at->span,
                          .text = combine(s->arena, "the compiler supplies no function `", name,
                                          "` here: `@intrinsic` marks one it does")});
}
