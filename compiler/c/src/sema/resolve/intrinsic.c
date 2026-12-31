#include "intrinsic.h"
#include "base/arena.h"
#include "generics.h"
#include "scope.h"
#include "sema/check/methods.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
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

#define WORDS(...) {__VA_ARGS__}
#define SYSTEM_WORDS                                                                               \
    WORDS({.name = "number", .type = WORD}, {.name = "a", .type = WORD},                           \
          {.name = "b", .type = WORD}, {.name = "c", .type = WORD}, {.name = "d", .type = WORD},   \
          {.name = "e", .type = WORD}, {.name = "f", .type = WORD})
static const Signature signatures[INTRINSIC_COUNT] = {
    [TARGET_OS] = {.name = "target_os", .owner = FREE_FUNCTION, .safety = V_SAFE, .result = OS_ARG},
    [TARGET_ARCH] = {.name = "target_arch",
                     .owner = FREE_FUNCTION,
                     .safety = V_SAFE,
                     .result = ARCH_ARG},
    [SIZE_OF] = {.name = "size_of",
                 .owner = FREE_FUNCTION,
                 .generics = 1,
                 .safety = V_SAFE,
                 .result = WORD},
    [ALIGN_OF] = {.name = "align_of",
                  .owner = FREE_FUNCTION,
                  .generics = 1,
                  .safety = V_SAFE,
                  .result = WORD},
    [PTR_ADD] = {.name = "add",
                 .owner = POINTER_METHOD,
                 .safety = V_UNSAFE,
                 .result = OFFSET_RESULT,
                 .parameters = {{.name = "self", .type = SELF_ARG},
                                {.name = "count", .type = WORD}}},
    [PTR_SUB] = {.name = "sub",
                 .owner = POINTER_METHOD,
                 .safety = V_UNSAFE,
                 .result = OFFSET_RESULT,
                 .parameters = {{.name = "self", .type = SELF_ARG},
                                {.name = "count", .type = WORD}}},
    [PTR_CAST] = {.name = "cast",
                  .owner = POINTER_METHOD,
                  .generics = 1,
                  .safety = V_SAFE,
                  .result = CAST_RESULT,
                  .parameters = {{.name = "self", .type = SELF_ARG}}},
    [PTR_CAST_MUT] = {.name = "cast_mut",
                      .owner = SHARED_METHOD,
                      .safety = V_SAFE,
                      .result = T_MUT_PTR,
                      .parameters = {{.name = "self", .type = SELF_ARG}}},
    [PTR_DISTANCE] = {.name = "offset_from",
                      .owner = POINTER_METHOD,
                      .safety = V_UNSAFE,
                      .result = SIGNED_WORD,
                      .parameters = {{.name = "self", .type = SELF_ARG},
                                     {.name = "origin", .type = SELF_ARG}}},
    [PTR_ADDRESS] = {.name = "address",
                     .owner = POINTER_METHOD,
                     .safety = V_SAFE,
                     .result = WORD,
                     .parameters = {{.name = "self", .type = SELF_ARG}}},
    [PTR_READ] = {.name = "read",
                  .owner = POINTER_METHOD,
                  .safety = V_UNSAFE,
                  .result = T_ARG,
                  .parameters = {{.name = "self", .type = SELF_ARG}}},
    [PTR_WRITE] = {.name = "write",
                   .owner = MUTABLE_METHOD,
                   .safety = V_UNSAFE,
                   .result = VOID_RESULT,
                   .parameters = {{.name = "self", .type = SELF_ARG},
                                  {.name = "value", .type = T_ARG}}},
    [PTR_DROP] = {.name = "drop_in_place",
                  .owner = MUTABLE_METHOD,
                  .safety = V_UNSAFE,
                  .result = VOID_RESULT,
                  .parameters = {{.name = "self", .type = SELF_ARG}}},
    [VALUE_SIZE] = {.name = "size_of_value",
                    .owner = MUTABLE_METHOD,
                    .safety = V_UNSAFE,
                    .result = WORD,
                    .parameters = {{.name = "self", .type = SELF_ARG}}},
    [VALUE_ALIGN] = {.name = "align_of_value",
                     .owner = MUTABLE_METHOD,
                     .safety = V_UNSAFE,
                     .result = WORD,
                     .parameters = {{.name = "self", .type = SELF_ARG}}},
    [SEQ_LEN] = {.name = "len",
                 .owner = SEQUENCE_METHOD,
                 .safety = V_SAFE,
                 .result = WORD,
                 .parameters = {{.name = "self", .type = SELF_REF}}},
    [SLICE_PTR] = {.name = "as_ptr",
                   .owner = SLICE_METHOD,
                   .safety = V_SAFE,
                   .result = T_PTR,
                   .parameters = {{.name = "self", .type = SELF_REF}}},
    [SLICE_MUT_PTR] = {.name = "as_mut_ptr",
                       .owner = SLICE_METHOD,
                       .safety = V_SAFE,
                       .result = T_MUT_PTR,
                       .parameters = {{.name = "self", .type = SELF_MUT}}},
    [STR_BYTES] = {.name = "as_bytes",
                   .owner = STR_METHOD,
                   .safety = V_SAFE,
                   .result = BYTES,
                   .parameters = {{.name = "self", .type = SELF_REF}}},
    [STR_FROM_BYTES] = {.name = "from_bytes_unchecked",
                        .owner = STR_METHOD,
                        .safety = V_UNSAFE,
                        .result = TEXT,
                        .parameters = {{.name = "bytes", .type = BYTES}}},
    [FROM_PARTS] = {.name = "from_parts",
                    .owner = FREE_FUNCTION,
                    .generics = 1,
                    .safety = V_UNSAFE,
                    .result = T_SLICE,
                    .parameters = {{.name = "pointer", .type = T_PTR},
                                   {.name = "len", .type = WORD}}},
    [FROM_PARTS_MUT] = {.name = "from_parts_mut",
                        .owner = FREE_FUNCTION,
                        .generics = 1,
                        .safety = V_UNSAFE,
                        .result = T_SLICE_MUT,
                        .parameters = {{.name = "pointer", .type = T_MUT_PTR},
                                       {.name = "len", .type = WORD}}},
    [FROM_ADDRESS] = {.name = "from_address",
                      .owner = FREE_FUNCTION,
                      .generics = 1,
                      .safety = V_SAFE,
                      .result = OPTION_T_PTR,
                      .parameters = {{.name = "address", .type = WORD}}},
    [SYSCALL] = {.name = "syscall",
                 .owner = FREE_FUNCTION,
                 .safety = V_UNSAFE,
                 .result = SIGNED_WORD,
                 .parameters = SYSTEM_WORDS},
    [ATOMIC_LOAD] = {.name = "atomic_load",
                     .owner = FREE_FUNCTION,
                     .safety = V_UNSAFE,
                     .result = U64_ARG,
                     .parameters = {{.name = "from", .type = U64_PTR}}},
    [ATOMIC_STORE] = {.name = "atomic_store",
                      .owner = FREE_FUNCTION,
                      .safety = V_UNSAFE,
                      .result = VOID_RESULT,
                      .parameters = {{.name = "to", .type = U64_PTR},
                                     {.name = "value", .type = U64_ARG}}},
    [ATOMIC_SWAP] = {.name = "atomic_swap",
                     .owner = FREE_FUNCTION,
                     .safety = V_UNSAFE,
                     .result = U64_ARG,
                     .parameters = {{.name = "at", .type = U64_PTR},
                                    {.name = "new", .type = U64_ARG}}},
    [ATOMIC_COMPARE_SWAP] = {.name = "atomic_compare_swap",
                             .owner = FREE_FUNCTION,
                             .safety = V_UNSAFE,
                             .result = U64_ARG,
                             .parameters = {{.name = "at", .type = U64_PTR},
                                            {.name = "expected", .type = U64_ARG},
                                            {.name = "new", .type = U64_ARG}}},
    [LOCK] = {.name = "lock",
              .owner = FREE_FUNCTION,
              .safety = V_UNSAFE,
              .result = VOID_RESULT,
              .parameters = {{.name = "word", .type = U64_PTR}}},
    [UNLOCK] = {.name = "unlock",
                .owner = FREE_FUNCTION,
                .safety = V_UNSAFE,
                .result = VOID_RESULT,
                .parameters = {{.name = "word", .type = U64_PTR}}},
    [START_RUN] = {.name = "start_run",
                   .owner = FREE_FUNCTION,
                   .safety = V_UNSAFE,
                   .result = VOID_RESULT,
                   .parameters = {{.name = "job", .type = JOB}}},
    [RESUME] = {.name = "resume",
                .owner = FREE_FUNCTION,
                .safety = V_UNSAFE,
                .result = BOOL_ARG,
                .parameters = {{.name = "job", .type = JOB},
                               {.name = "task", .type = BYTE_MUT_PTR}}},
    [CURRENT_TASK] = {.name = "current_task",
                      .owner = ASYNC_FUNCTION,
                      .safety = V_SAFE,
                      .result = BYTE_MUT_PTR},
    [END_TURN] = {.name = "end_turn",
                  .owner = ASYNC_FUNCTION,
                  .safety = V_UNSAFE,
                  .result = VOID_RESULT},
    [START_THREAD] = {.name = "start_thread",
                      .owner = FREE_FUNCTION,
                      .safety = V_UNSAFE,
                      .result = BOOL_ARG,
                      .parameters = {{.name = "thread", .type = U64_PTR},
                                     {.name = "argument", .type = BYTE_MUT_PTR}}},
    [CLONE] = {.name = "clone",
               .owner = FREE_FUNCTION,
               .safety = V_UNSAFE,
               .result = SIGNED_WORD,
               .parameters = SYSTEM_WORDS},
    [CLONE_CHILD] = {.name = "clone_child",
                     .owner = FREE_FUNCTION,
                     .safety = V_UNSAFE,
                     .result = SIGNED_WORD,
                     .parameters = SYSTEM_WORDS},
    [THREAD_ENTRY] = {.name = "thread_entry",
                      .owner = FREE_FUNCTION,
                      .safety = V_SAFE,
                      .result = WORD},
    [SIGNAL_RETURN] = {.name = "signal_return",
                       .owner = FREE_FUNCTION,
                       .safety = V_SAFE,
                       .result = WORD},
    [FAULT_ENTRY] = {.name = "fault_entry",
                     .owner = FREE_FUNCTION,
                     .safety = V_SAFE,
                     .result = WORD},
    [HEAP_ALLOC] = {.name = "heap_alloc",
                    .owner = FREE_FUNCTION,
                    .safety = V_UNSAFE,
                    .result = OPTION_PTR,
                    .parameters = {{.name = "size", .type = WORD},
                                   {.name = "align", .type = WORD}}},
    [HEAP_FREE] = {.name = "heap_free",
                   .owner = FREE_FUNCTION,
                   .safety = V_UNSAFE,
                   .result = VOID_RESULT,
                   .parameters = {{.name = "pointer", .type = BYTE_MUT_PTR},
                                  {.name = "size", .type = WORD},
                                  {.name = "align", .type = WORD}}},
    [COPY_BYTES] = {.name = "copy_bytes",
                    .owner = FREE_FUNCTION,
                    .safety = V_UNSAFE,
                    .result = VOID_RESULT,
                    .parameters = {{.name = "from", .type = BYTE_PTR},
                                   {.name = "to", .type = BYTE_MUT_PTR},
                                   {.name = "size", .type = WORD}}},
    [RANDOM_WORD] = {.name = "random_word",
                     .owner = FREE_FUNCTION,
                     .safety = V_UNSAFE,
                     .result = U64_ARG},
    [ARRAY_FILLED] = {.name = "filled",
                      .owner = ARRAY_METHOD,
                      .safety = V_SAFE,
                      .result = ARRAY_ARG,
                      .parameters = {{.name = "value", .type = T_ARG}}},
    [FORGET] = {.name = "forget",
                .owner = FREE_FUNCTION,
                .generics = 1,
                .safety = V_SAFE,
                .result = VOID_RESULT,
                .parameters = {{.name = "value", .type = T_ARG}}},
    [START_DATA] = {.name = "start_data",
                    .owner = FREE_FUNCTION,
                    .safety = V_UNSAFE,
                    .result = START_PTR},
    [OUT_OF_MEMORY] = {.name = "out_of_memory",
                       .owner = FREE_FUNCTION,
                       .safety = V_SAFE,
                       .result = NEVER_RESULT},
    [UNREACHABLE_CODE] = {.name = "unreachable",
                          .owner = FREE_FUNCTION,
                          .safety = V_SAFE,
                          .result = NEVER_RESULT},
    [NOT_IMPLEMENTED] = {.name = "not_implemented",
                         .owner = FREE_FUNCTION,
                         .safety = V_SAFE,
                         .result = NEVER_RESULT},
    [PANIC] = {.name = "panic",
               .owner = FREE_FUNCTION,
               .safety = V_SAFE,
               .result = NEVER_RESULT,
               .parameters = {{.name = "message", .type = FMT_ARG}}},
    [ASSERT_TRUE] = {.name = "assert",
                     .owner = FREE_FUNCTION,
                     .safety = V_SAFE,
                     .result = VOID_RESULT,
                     .parameters = {{.name = "holds", .type = BOOL_ARG}}},
    [LIBRARY_FILES] = {.name = "library_files",
                       .owner = FREE_FUNCTION,
                       .safety = V_SAFE,
                       .result = TEXTS},
    [PANIC_TEXT] = {.name = "panic_text",
                    .owner = FREE_FUNCTION,
                    .safety = V_UNSAFE,
                    .result = VOID_RESULT,
                    .parameters = {{.name = "text", .type = TEXT}}},
    [PANIC_END] = {.name = "panic_end",
                   .owner = FREE_FUNCTION,
                   .safety = V_SAFE,
                   .result = NEVER_RESULT},
};
#undef SYSTEM_WORDS
#undef WORDS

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
                                        [OPTION_PTR] = "Option<*mut u8>",
                                        [OPTION_T_PTR] = "Option<*mut T>",
                                        [OS_ARG] = "Os",
                                        [ARCH_ARG] = "Arch",
                                        [SELF_ARG] = "Self",
                                        [SELF_REF] = "&Self",
                                        [SELF_MUT] = "&mut Self",
                                        [T_ARG] = "T",
                                        [T_PTR] = "*T",
                                        [T_MUT_PTR] = "*mut T",
                                        [ARRAY_ARG] = "Array<T, N>",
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
        write_string(&b, spec->owner == POINTER_METHOD ? "<U>" : "<T>");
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
            write_string(&b, "*mut Array<usize, ");
            decimal(&b, START_WORDS);
            write_string(&b, ">");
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
