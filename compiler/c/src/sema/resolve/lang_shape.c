#include "lang_shape.h"
#include "declare.h"
#include "lang.h"
#include "on_demand.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/associated.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/method.h"
#include "sema/types/type.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

typedef enum {
    FORM_NONE,
    VOID_FORM,
    BOOL_FORM,
    CHAR_FORM,
    I64_FORM,
    U64_FORM,
    U8_FORM,
    U32_FORM,
    HEAP_FORM,
    CASES_FORM,
    CASES_REF,
    CASES_MUT,
    BENCH_FORM,
    PARTS_FORM,
    F32_FORM,
    F64_FORM,
    SIZE_FORM,
    NEVER_FORM,
    FIRST,
    SECOND,
    SELF_FORM,
    SELF_REF,
    SELF_MUT,
    OUTPUT,
    OUTPUT_REF,
    OUTPUT_MUT,
    VIEW_REF,
    VIEW_MUT,
    NEXT_ITEM,
    INTO_ITER,
    ORDERING,
    TEXT,
    STATE_PTR,
    BYTES_PTR,
    BYTES_MUT,
    WORD_MUT,
    ALLOCATION,
    VALUE_PTR,
    BOX_REF,
    BOX_MUT,
    VALUE_REF,
    VALUE_MUT,
    WRITER_MUT,
    SINK,
    JOB,
    PIECES,
    PIECE_REF,
    FILL,
    FORMAT,
    SHOWN,
    PARSED,
    NUMBER_RESULT,
    ARGUMENT_REF,
    HASHER_MUT
} Form;
typedef struct {
    const char *name;
    Form type;
} Slot;
typedef struct {
    const char *name;
    Form result;
    Slot params[4];
} Part;
typedef struct {
    const char *parameters[2];
    Part parts[11];
} LangShape;

#define BINARY(label)                                                                              \
    {                                                                                              \
        .parameters = {"Rhs"}, .parts = {{.name = "Output"},                                       \
                                         {.name = (label),                                         \
                                          .result = OUTPUT,                                        \
                                          .params = {{.name = "self", .type = SELF_FORM},          \
                                                     {.name = "rhs", .type = FIRST}}}}             \
    }
#define ASSIGNING(label)                                                                           \
    {                                                                                              \
        .parameters = {"Rhs"}, .parts = {{.name = (label),                                         \
                                          .result = VOID_FORM,                                     \
                                          .params = {{.name = "self", .type = SELF_MUT},           \
                                                     {.name = "rhs", .type = FIRST}}}}             \
    }
#define COMPARISON(label, ret)                                                                     \
    {                                                                                              \
        .name = (label), .result = (ret),                                                          \
        .params = {{.name = "self", .type = SELF_REF}, {.name = "other", .type = SELF_REF}}        \
    }
#define FORMATTED(label, form)                                                                     \
    {                                                                                              \
        .name = (label),                                                                           \
        .params = {{.name = "value", .type = (form)}, {.name = "width", .type = SIZE_FORM}}        \
    }
#define NUMBER(label, form)                                                                        \
    {                                                                                              \
        .name = (label), .params = {{.name = "value", .type = (form)},                             \
                                    {.name = "width", .type = SIZE_FORM},                          \
                                    {.name = "fill", .type = FILL}}                                \
    }
#define FUNCTION(ret, ...)                                                                         \
    {                                                                                              \
        .parts = {{.name = "", .result = (ret), .params = {__VA_ARGS__}}}                          \
    }

static const LangShape shapes[LI_COUNT] = {
    [LI_OPTION] = {.parameters = {"T"},
                   .parts = {{.name = "Some", .params = {{.name = "", .type = FIRST}}},
                             {.name = "None"}}},
    [LI_RESULT] = {.parameters = {"T", "E"},
                   .parts = {{.name = "Ok", .params = {{.name = "", .type = FIRST}}},
                             {.name = "Err", .params = {{.name = "", .type = SECOND}}}}},
    [LI_SHARED] = {.parameters = {"T"}, .parts = {{.name = "value", .result = FIRST}}},
    [LI_DESTROY] = {.parts = {{.name = "destroy",
                               .result = VOID_FORM,
                               .params = {{.name = "self", .type = SELF_MUT}}}}},
    [LI_ADD] = BINARY("add"),
    [LI_SUB] = BINARY("sub"),
    [LI_MUL] = BINARY("mul"),
    [LI_DIV] = BINARY("div"),
    [LI_REM] = BINARY("rem"),
    [LI_NEG] = {.parts = {{.name = "Output"},
                          {.name = "neg",
                           .result = OUTPUT,
                           .params = {{.name = "self", .type = SELF_FORM}}}}},
    [LI_BIT_AND] = BINARY("bit_and"),
    [LI_BIT_OR] = BINARY("bit_or"),
    [LI_BIT_XOR] = BINARY("bit_xor"),
    [LI_SHL] = BINARY("shl"),
    [LI_SHR] = BINARY("shr"),
    [LI_NOT] = {.parts = {{.name = "Output"},
                          {.name = "not",
                           .result = OUTPUT,
                           .params = {{.name = "self", .type = SELF_FORM}}}}},
    [LI_BIT_AND_ASSIGN] = ASSIGNING("bit_and_assign"),
    [LI_BIT_OR_ASSIGN] = ASSIGNING("bit_or_assign"),
    [LI_BIT_XOR_ASSIGN] = ASSIGNING("bit_xor_assign"),
    [LI_SHL_ASSIGN] = ASSIGNING("shl_assign"),
    [LI_SHR_ASSIGN] = ASSIGNING("shr_assign"),
    [LI_ADD_ASSIGN] = ASSIGNING("add_assign"),
    [LI_SUB_ASSIGN] = ASSIGNING("sub_assign"),
    [LI_MUL_ASSIGN] = ASSIGNING("mul_assign"),
    [LI_DIV_ASSIGN] = ASSIGNING("div_assign"),
    [LI_REM_ASSIGN] = ASSIGNING("rem_assign"),
    [LI_EQ] = {.parts = {COMPARISON("eq", BOOL_FORM), COMPARISON("ne", BOOL_FORM)}},
    [LI_ORD] = {.parts = {COMPARISON("cmp", ORDERING), COMPARISON("lt", BOOL_FORM),
                          COMPARISON("le", BOOL_FORM), COMPARISON("gt", BOOL_FORM),
                          COMPARISON("ge", BOOL_FORM)}},
    [LI_ORDERING] = {.parts = {{.name = "Less"}, {.name = "Equal"}, {.name = "Greater"}}},
    [LI_INDEX] = {.parameters = {"Idx"},
                  .parts = {{.name = "Output"},
                            {.name = "index",
                             .result = OUTPUT_REF,
                             .params = {{.name = "self", .type = SELF_REF},
                                        {.name = "index", .type = FIRST}}}}},
    [LI_INDEX_MUT] = {.parameters = {"Idx"},
                      .parts = {{.name = "index_mut",
                                 .result = OUTPUT_MUT,
                                 .params = {{.name = "self", .type = SELF_MUT},
                                            {.name = "index", .type = FIRST}}}}},
    [LI_VIEW] = {.parts = {{.name = "Of"},
                           {.name = "view",
                            .result = VIEW_REF,
                            .params = {{.name = "self", .type = SELF_REF}}}}},
    [LI_VIEW_MUT] = {.parts = {{.name = "view_mut",
                                .result = VIEW_MUT,
                                .params = {{.name = "self", .type = SELF_MUT}}}}},
    [LI_FROM] = {.parameters = {"T"},
                 .parts = {{.name = "from",
                            .result = SELF_FORM,
                            .params = {{.name = "value", .type = FIRST}}}}},
    [LI_RANGE] = {.parameters = {"T"},
                  .parts = {{.name = "start", .result = FIRST}, {.name = "end", .result = FIRST}}},
    [LI_RANGE_INCLUSIVE] = {.parameters = {"T"},
                            .parts = {{.name = "start", .result = FIRST},
                                      {.name = "end", .result = FIRST}}},
    [LI_RANGE_FROM] = {.parameters = {"T"}, .parts = {{.name = "start", .result = FIRST}}},
    [LI_ITERATOR] = {.parts = {{.name = "Item"},
                               {.name = "next",
                                .result = NEXT_ITEM,
                                .params = {{.name = "self", .type = SELF_MUT}}}}},
    [LI_INTO_ITERATOR] = {.parts = {{.name = "IntoIter"},
                                    {.name = "into_iter",
                                     .result = INTO_ITER,
                                     .params = {{.name = "self", .type = SELF_FORM}}}}},
    [LI_ARCH] = {.parts = {{.name = "Aarch64"}, {.name = "X86_64"}}},
    [LI_OS] = {.parts = {{.name = "Linux"}, {.name = "Macos"}, {.name = "Windows"}}},
    [LI_HEAP] = {.parts = {{.name = "private", .result = VOID_FORM}}},
    [LI_RUNTIME_ALLOC] =
        FUNCTION(ALLOCATION, {.name = "state", .type = STATE_PTR},
                 {.name = "size", .type = SIZE_FORM}, {.name = "align", .type = SIZE_FORM}),
    [LI_RUNTIME_FREE] = FUNCTION(
        VOID_FORM, {.name = "state", .type = STATE_PTR}, {.name = "pointer", .type = BYTES_MUT},
        {.name = "size", .type = SIZE_FORM}, {.name = "align", .type = SIZE_FORM}),
    [LI_RUNTIME_COPY] =
        FUNCTION(VOID_FORM, {.name = "from", .type = BYTES_PTR}, {.name = "to", .type = BYTES_MUT},
                 {.name = "size", .type = SIZE_FORM}),
    [LI_RUNTIME_PANIC] = FUNCTION(VOID_FORM, {.name = "text", .type = TEXT}),
    [LI_RUNTIME_LOCK] = FUNCTION(VOID_FORM, {.name = "word", .type = WORD_MUT}),
    [LI_RUNTIME_UNLOCK] = FUNCTION(VOID_FORM, {.name = "word", .type = WORD_MUT}),
    [LI_RUNTIME_START_THREAD] = FUNCTION(BOOL_FORM, {.name = "thread", .type = WORD_MUT},
                                         {.name = "argument", .type = BYTES_MUT}),
    [LI_RUNTIME_THREAD] = FUNCTION(VOID_FORM, {.name = "argument", .type = BYTES_MUT}),
    [LI_RUNTIME_FAULT] = FUNCTION(VOID_FORM, {.name = "info", .type = BYTES_MUT},
                                  {.name = "context", .type = BYTES_MUT}),
    [LI_RUNTIME_CHILD] = FUNCTION(VOID_FORM, {.name = "argument", .type = BYTES_MUT}),
    [LI_RUNTIME_PANIC_LOCK] = {.parts = {{.name = "", .result = VOID_FORM}}},
    [LI_RUNTIME_START] = {.parts = {{.name = "", .result = VOID_FORM}}},
    [LI_RUNTIME_RUN] = FUNCTION(VOID_FORM, {.name = "job", .type = JOB}),
    [LI_RUNTIME_RANDOM] = {.parts = {{.name = "", .result = U64_FORM}}},
    [LI_START_LINKED_THREAD] = FUNCTION(BOOL_FORM, {.name = "thread", .type = WORD_MUT},
                                        {.name = "argument", .type = BYTES_MUT}),
    [LI_WAIT_LINKED_THREAD] = FUNCTION(VOID_FORM, {.name = "thread", .type = WORD_MUT}),
    [LI_START_THREAD] = FUNCTION(BOOL_FORM, {.name = "thread", .type = WORD_MUT},
                                 {.name = "argument", .type = BYTES_MUT}),
    [LI_WAIT_THREAD] = FUNCTION(VOID_FORM, {.name = "thread", .type = WORD_MUT}),
    [LI_BOX] = {.parameters = {"T", "A"},
                .parts = {{.name = "pointer", .result = VALUE_PTR},
                          {.name = "alloc", .result = SECOND}}},
    [LI_BOX_GET] =
        {.parameters = {"T", "A"},
         .parts = {{.name = "", .result = VALUE_REF, .params = {{.name = "of", .type = BOX_REF}}}}},
    [LI_BOX_GET_MUT] =
        {.parameters = {"T", "A"},
         .parts = {{.name = "", .result = VALUE_MUT, .params = {{.name = "of", .type = BOX_MUT}}}}},
    [LI_SHOW] = {.parts = {{.name = "show",
                            .result = VOID_FORM,
                            .params = {{.name = "self", .type = SELF_REF},
                                       {.name = "out", .type = WRITER_MUT}}}}},
    [LI_WRITER] = {.parts = {{.name = "sink", .result = SINK},
                             {.name = "is_inside", .result = BOOL_FORM}}},
    [LI_FMT] = {.parts = {{.name = "pieces", .result = PIECES}}},
    [LI_FILL] = {.parts = {{.name = "Spaces"}, {.name = "Zeros"}}},
    [LI_PIECE] = {.parts = {FORMATTED("Text", TEXT),
                            NUMBER("Signed", I64_FORM),
                            NUMBER("Unsigned", U64_FORM),
                            NUMBER("Hex", U64_FORM),
                            NUMBER("F16", F32_FORM),
                            NUMBER("F32", F32_FORM),
                            NUMBER("F64", F64_FORM),
                            {.name = "Fixed",
                             .params = {{.name = "value", .type = F64_FORM},
                                        {.name = "width", .type = SIZE_FORM},
                                        {.name = "fill", .type = FILL},
                                        {.name = "precision", .type = SIZE_FORM}}},
                            FORMATTED("Bool", BOOL_FORM),
                            FORMATTED("Char", CHAR_FORM),
                            {.name = "Value", .params = {{.name = "value", .type = SHOWN}}}}},
    [LI_SHOW_PIECE] = FUNCTION(VOID_FORM, {.name = "piece", .type = PIECE_REF},
                               {.name = "out", .type = WRITER_MUT}),
    [LI_PANIC_AT] =
        FUNCTION(NEVER_FORM, {.name = "place", .type = TEXT}, {.name = "message", .type = FORMAT}),
    [LI_MAIN_FAILED] = FUNCTION(VOID_FORM, {.name = "error", .type = SHOWN}),
    [LI_ASSERT_FAILED_AT] =
        FUNCTION(NEVER_FORM, {.name = "place", .type = TEXT}, {.name = "comparison", .type = TEXT},
                 {.name = "left", .type = SHOWN}, {.name = "right", .type = SHOWN}),
    [LI_IS_TEST] = FUNCTION(BOOL_FORM, {.name = "name", .type = TEXT}),
    [LI_NO_TEST] = {.parts = {{.name = "", .result = U8_FORM}}},
    [LI_TEST_CASES] = FUNCTION(CASES_FORM, {.name = "heap", .type = HEAP_FORM},
                               {.name = "name", .type = TEXT}, {.name = "count", .type = U32_FORM}),
    [LI_NEXT_CASE] = FUNCTION(BOOL_FORM, {.name = "cases", .type = CASES_MUT}),
    [LI_MADE_VALUE] = {.parameters = {"T"},
                       .parts = {{.name = "",
                                  .result = FIRST,
                                  .params = {{.name = "heap", .type = HEAP_FORM},
                                             {.name = "name", .type = TEXT},
                                             {.name = "cases", .type = CASES_REF}}}}},
    [LI_BENCH_OF] = FUNCTION(BENCH_FORM, {.name = "heap", .type = HEAP_FORM}),
    [LI_PARSE] = {.parts = {{.name = "Error"},
                            {.name = "parse",
                             .result = PARSED,
                             .params = {{.name = "text", .type = TEXT}}}}},
    [LI_PARSE_ERROR] = {.parts = {{.name = "Empty"},
                                  {.name = "NotANumber",
                                   .params = {{.name = "at", .type = SIZE_FORM}}},
                                  {.name = "OutOfRange"}}},
    [LI_PARSE_NUMBER] = {.parameters = {"T"},
                         .parts = {{.name = "",
                                    .result = NUMBER_RESULT,
                                    .params = {{.name = "text", .type = TEXT}}}}},
    [LI_HASH] = {.parts = {{.name = "hash",
                            .result = VOID_FORM,
                            .params = {{.name = "self", .type = SELF_REF},
                                       {.name = "into", .type = HASHER_MUT}}}}},
    [LI_HASH_NUMBER] = {.parameters = {"T"},
                        .parts = {{.name = "",
                                   .result = VOID_FORM,
                                   .params = {{.name = "value", .type = ARGUMENT_REF},
                                              {.name = "into", .type = HASHER_MUT}}}}},
    [LI_SIMD] = {.parameters = {"T", "N"}, .parts = {{.name = "parts", .result = PARTS_FORM}}}};
static size_t parts(const LangShape *shape) {
    size_t count = 0;
    while (count < sizeof(shape->parts) / sizeof(*shape->parts) && shape->parts[count].name) {
        ++count;
    }
    return count;
}
static size_t slots(const Part *part) {
    size_t count = 0;
    while (count < sizeof(part->params) / sizeof(*part->params) && part->params[count].name) {
        ++count;
    }
    return count;
}
static size_t parameters_of(const LangShape *shape) {
    return shape->parameters[1] ? 2U : shape->parameters[0] ? 1U : 0U;
}
static bool builtin_operator(Lang which) {
    return (which >= LI_ADD && which <= LI_ORD) || which == LI_SHOW || which == LI_PARSE ||
           which == LI_HASH || which == LI_INTO_ITERATOR;
}
static const char *form_name(const LangShape *shape, Form form) {
    static const char *const labels[] = {[VOID_FORM] = "()",
                                         [BOOL_FORM] = "bool",
                                         [CHAR_FORM] = "char",
                                         [I64_FORM] = "i64",
                                         [U64_FORM] = "u64",
                                         [U8_FORM] = "u8",
                                         [U32_FORM] = "u32",
                                         [HEAP_FORM] = "Heap",
                                         [CASES_FORM] = "Cases",
                                         [CASES_REF] = "&Cases",
                                         [CASES_MUT] = "&mut Cases",
                                         [BENCH_FORM] = "Bench",
                                         [PARTS_FORM] = "Array<T, N>",
                                         [F32_FORM] = "f32",
                                         [F64_FORM] = "f64",
                                         [SIZE_FORM] = "usize",
                                         [NEVER_FORM] = "Never",
                                         [SELF_FORM] = "Self",
                                         [SELF_REF] = "&Self",
                                         [SELF_MUT] = "&mut Self",
                                         [OUTPUT] = "Self.Output",
                                         [OUTPUT_REF] = "&Self.Output",
                                         [OUTPUT_MUT] = "&mut Self.Output",
                                         [VIEW_REF] = "&Self.Of",
                                         [VIEW_MUT] = "&mut Self.Of",
                                         [NEXT_ITEM] = "Option<Self.Item>",
                                         [INTO_ITER] = "Self.IntoIter",
                                         [ORDERING] = "Ordering",
                                         [TEXT] = "&Str",
                                         [STATE_PTR] = "*mut S",
                                         [BYTES_PTR] = "*u8",
                                         [BYTES_MUT] = "*mut u8",
                                         [WORD_MUT] = "*mut u64",
                                         [ALLOCATION] = "Option<*mut u8>",
                                         [VALUE_PTR] = "*mut T",
                                         [BOX_REF] = "&Box<T, A>",
                                         [BOX_MUT] = "&mut Box<T, A>",
                                         [VALUE_REF] = "&T",
                                         [VALUE_MUT] = "&mut T",
                                         [WRITER_MUT] = "&mut Writer",
                                         [SINK] = "&mut fn(&Str)",
                                         [JOB] = "&mut async fn()",
                                         [PIECES] = "&[Piece]",
                                         [PIECE_REF] = "&Piece",
                                         [FILL] = "Fill",
                                         [FORMAT] = "Fmt",
                                         [SHOWN] = "&dyn Show",
                                         [PARSED] = "Result<Self, Self.Error>",
                                         [NUMBER_RESULT] = "Result<T, ParseError>",
                                         [ARGUMENT_REF] = "&T",
                                         [HASHER_MUT] = "&mut Hasher"};
    if (form == FIRST || form == SECOND) {
        return shape->parameters[form == FIRST ? 0 : 1];
    }
    assert(form != FORM_NONE);
    return labels[form];
}
static void write_parameters(Buffer *out, Lang which) {
    const LangShape *shape = &shapes[which];
    const size_t count = parameters_of(shape);
    if (which == LI_MADE_VALUE) {
        write_string(out, "<T: Made + Show>");
    } else if (count) {
        write_string(out, which == LI_BOX_GET || which == LI_BOX_GET_MUT ? "<@unsized " : "<");
        for (size_t i = 0; i < count; ++i) {
            if (i) {
                write_string(out, ", ");
            }
            write_string(out, shape->parameters[i]);
        }
        write_string(out, ">");
    }
}
static void write_slot(Buffer *out, const LangShape *shape, Slot slot) {
    write_string(out, slot.name);
    write_string(out, ": ");
    write_string(out, form_name(shape, slot.type));
}
static const char *separator(size_t i, size_t count) {
    return i == 0 ? "" : i + 1 == count ? " and " : ", ";
}
static void write_signature(Buffer *out, const LangShape *shape, const Part *part) {
    write_string(out, "(");
    const size_t arity = slots(part);
    for (size_t i = 0; i < arity; ++i) {
        if (i) {
            write_string(out, ", ");
        }
        write_slot(out, shape, part->params[i]);
    }
    write_string(out, ")");
    if (part->result != VOID_FORM) {
        write_string(out, " -> ");
        write_string(out, form_name(shape, part->result));
    }
    write_string(out, "`");
}
static void write_variant(Buffer *out, const LangShape *shape, const Part *part) {
    write_string(out, "`");
    write_string(out, part->name);
    write_string(out, "`, with ");
    const size_t count = slots(part);
    if (!count) {
        write_string(out, "none");
    } else if (count == 1 && !*part->params[0].name) {
        write_string(out, "one field of type `");
        write_string(out, form_name(shape, part->params[0].type));
        write_string(out, "`");
    } else {
        for (size_t i = 0; i < count; ++i) {
            write_string(out, separator(i, count));
            write_string(out, "`");
            write_slot(out, shape, part->params[i]);
            write_string(out, "`");
        }
    }
}
static void describe(Buffer *out, Lang which, const Item *item) {
    const NodeKind kind = item->node->kind;
    const LangShape *shape = &shapes[which];
    write_string(out, "`");
    write_string(out, item->name);
    if (kind == N_FN) {
        write_string(out, "` is the function `fn ");
        write_string(out, item->name);
        write_parameters(out, which);
        write_signature(out, shape, &shape->parts[0]);
        return;
    }
    write_parameters(out, which);
    write_string(out, kind == N_ENUM    ? "` has the variants "
                      : kind == N_TRAIT ? "` is a trait with "
                                        : "` is a struct with the fields ");
    const size_t count = parts(shape);
    if (!count) {
        write_string(out, "no item");
        return;
    }
    for (size_t i = 0; i < count; ++i) {
        const Part *part = &shape->parts[i];
        if (kind == N_ENUM) {
            write_string(out, !i ? "" : i + 1 == count ? ", and " : ", ");
            write_variant(out, shape, part);
            continue;
        }
        write_string(out, separator(i, count));
        if (kind == N_STRUCT) {
            write_string(out, "`");
            write_slot(out, shape, (Slot){.name = part->name, .type = part->result});
            write_string(out, "`");
        } else if (part->result == FORM_NONE) {
            write_string(out, "the associated type `");
            write_string(out, part->name);
            write_string(out, "`");
        } else {
            write_string(out, "the function `");
            write_string(out, part->name);
            write_signature(out, shape, part);
        }
    }
    if (builtin_operator(which)) {
        write_string(out, ", and any other item is a function with a default");
    }
}
static bool parameter(Type type, size_t index) {
    return type.kind == TYPE_PARAM && type_parameter(type)->index == index;
}
static bool projection(Type type, const char *name) {
    return type.kind == TYPE_PARAM && type_parameter(type)->projection &&
           parameter(projection_owner(parameter_if_any(type)), 0) &&
           !strcmp(projection_name(parameter_if_any(type)), name);
}
static bool is_item_type(Type type, Lang item, size_t arguments) {
    return is_lang(type, item) && named_record(type)->generics.count == arguments;
}
static bool matches(Form form, Type type, size_t first) {
    if (type.kind == UNKNOWN) {
        return false;
    }
    switch (form) {
    case FIRST:
        return parameter(type, first);
    case SECOND:
        return parameter(type, first + 1);
    case SELF_FORM:
        return parameter(type, 0);
    case SELF_REF:
    case SELF_MUT:
        return type.kind == (form == SELF_REF ? SHARED_REF : MUT_REF) &&
               parameter(*element_of(type), 0);
    case OUTPUT:
        return projection(type, "Output");
    case OUTPUT_REF:
    case OUTPUT_MUT:
        return type.kind == (form == OUTPUT_REF ? SHARED_REF : MUT_REF) &&
               projection(*element_of(type), "Output");
    case VIEW_REF:
    case VIEW_MUT:
        return type.kind == (form == VIEW_REF ? SHARED_REF : MUT_REF) &&
               projection(*element_of(type), "Of");
    case NEXT_ITEM:
        return is_item_type(type, LI_OPTION, 1) &&
               projection(named_record(type)->generics.args[0].type, "Item");
    case INTO_ITER:
        return projection(type, "IntoIter");
    case ORDERING:
        return is_item_type(type, LI_ORDERING, 0);
    case HEAP_FORM:
        return is_item_type(type, LI_HEAP, 0);
    case CASES_FORM:
    case BENCH_FORM:
        return true;
    case CASES_REF:
    case CASES_MUT:
        return type.kind == (form == CASES_REF ? SHARED_REF : MUT_REF);
    case TEXT:
        return type.kind == SHARED_REF && element_of(type)->kind == STR_TYPE;
    case STATE_PTR:
        return type.kind == MUT_PTR && element_of(type)->kind == STRUCT_TYPE &&
               named_record(*element_of(type))->item &&
               !named_record(*element_of(type))->generics.count;
    case BYTES_PTR:
    case BYTES_MUT:
        return type.kind == (form == BYTES_PTR ? RAW_PTR : MUT_PTR) &&
               same_type(*element_of(type), primitive("u8"));
    case WORD_MUT:
        return type.kind == MUT_PTR && same_type(*element_of(type), primitive("u64"));
    case ALLOCATION:
        return is_item_type(type, LI_OPTION, 1) &&
               matches(BYTES_MUT, named_record(type)->generics.args[0].type, first);
    case VALUE_PTR:
        return type.kind == MUT_PTR && parameter(*element_of(type), 0);
    case BOX_REF:
    case BOX_MUT:
        return type.kind == (form == BOX_REF ? SHARED_REF : MUT_REF) &&
               is_item_type(*element_of(type), LI_BOX, 2) &&
               parameter(named_record(*element_of(type))->generics.args[0].type, 0) &&
               parameter(named_record(*element_of(type))->generics.args[1].type, 1);
    case VALUE_REF:
    case VALUE_MUT:
        return type.kind == (form == VALUE_REF ? SHARED_REF : MUT_REF) &&
               parameter(*element_of(type), 0) && unsized(*element_of(type));
    case WRITER_MUT:
        return type.kind == MUT_REF && is_item_type(*element_of(type), LI_WRITER, 0);
    case JOB:
        return run_job(type);
    case SINK:
        return type.kind == MUT_REF && element_of(type)->kind == FUNCTION_TYPE &&
               !signature_of(*element_of(type))->waits &&
               signature_of(*element_of(type))->arity == 1 &&
               signature_of(*element_of(type))->result.kind == UNIT &&
               matches(TEXT, signature_of(*element_of(type))->params[0].type, first);
    case PIECES:
        return type.kind == SHARED_REF && element_of(type)->kind == SLICE_TYPE &&
               is_item_type(*element_of(*element_of(type)), LI_PIECE, 0);
    case PIECE_REF:
        return type.kind == SHARED_REF && is_item_type(*element_of(type), LI_PIECE, 0);
    case FILL:
        return is_item_type(type, LI_FILL, 0);
    case FORMAT:
        return is_item_type(type, LI_FMT, 0);
    case SHOWN:
        return type.kind == SHARED_REF && element_of(type)->kind == DYN_TYPE &&
               object_bound(*element_of(type))->trait->lang == LI_SHOW &&
               !trait_arguments(object_bound(*element_of(type))).count;
    case PARSED:
        return is_item_type(type, LI_RESULT, 2) &&
               parameter(named_record(type)->generics.args[0].type, 0) &&
               projection(named_record(type)->generics.args[1].type, "Error");
    case NUMBER_RESULT:
        return is_item_type(type, LI_RESULT, 2) &&
               parameter(named_record(type)->generics.args[0].type, 0) &&
               is_item_type(named_record(type)->generics.args[1].type, LI_PARSE_ERROR, 0);
    case ARGUMENT_REF:
        return type.kind == SHARED_REF && parameter(*element_of(type), 0);
    case HASHER_MUT:
        // The library's own, whatever it holds.
        return type.kind == MUT_REF && element_of(type)->kind == STRUCT_TYPE &&
               named_record(*element_of(type))->item &&
               strcmp(named_record(*element_of(type))->item->name, "Hasher") == 0 &&
               !named_record(*element_of(type))->generics.count;
    case VOID_FORM:
        return type.kind == UNIT;
    case NEVER_FORM:
        return type.kind == NEVER;
    case BOOL_FORM:
        return type.kind == BOOLEAN;
    case CHAR_FORM:
        return type.kind == CHARACTER;
    case PARTS_FORM:
        return type.kind == ARRAY_TYPE && parameter_if_any(type) &&
               type_parameter(type)->index == 1 && parameter(*element_of(type), 0);
    case U32_FORM:
    case U8_FORM:
    case I64_FORM:
    case U64_FORM:
    case F32_FORM:
    case F64_FORM:
    case SIZE_FORM:
        return same_type(type, primitive(form_name(NULL, form)));
    case FORM_NONE:
        break;
    }
    assert(false);
    return false;
}
static bool aggregate_shape(const Record *record, const LangShape *shape) {
    const Generics g = record->generics;
    if (g.count != parameters_of(shape)) {
        return false;
    }
    for (size_t i = 0; i < g.count; ++i) {
        const bool value = shape == &shapes[LI_SIMD] && i == 1;
        if ((g.params[i]->node->kind == N_VALUE_PARAM) != value) {
            return false;
        }
    }
    const size_t count = parts(shape);
    if (record->item->node->kind == N_STRUCT) {
        if (record->count != count) {
            return false;
        }
        for (size_t i = 0; i < count; ++i) {
            const Part *part = &shape->parts[i];
            const Member *field = &record->members[i];
            if (strcmp(field->name, part->name) != 0 || !matches(part->result, field->type, 0)) {
                return false;
            }
        }
        return true;
    }
    if (record->variant_count != count) {
        return false;
    }
    for (size_t i = 0; i < count; ++i) {
        const Part *part = &shape->parts[i];
        const Variant *variant = &record->variants[i];
        if (strcmp(variant->name, part->name) != 0 || variant->count != slots(part)) {
            return false;
        }
        for (size_t j = 0; j < variant->count; ++j) {
            const Member *field = &record->members[variant->start + j];
            const Slot slot = part->params[j];
            if ((*slot.name && strcmp(field->name, slot.name) != 0) ||
                !matches(slot.type, field->type, 0)) {
                return false;
            }
        }
    }
    return true;
}
/* Where the compiler calls a function, `unsafe` could stand at no call. */
static bool function_shape(const Function *f, const Part *part, size_t first) {
    const bool receiver = slots(part) && !strcmp(part->params[0].name, "self");
    if (f->waits || tag_of(f->node, R_SAFETY) == V_UNSAFE || f->arity != slots(part) ||
        has_receiver(f) != receiver || !matches(part->result, f->result, first)) {
        return false;
    }
    for (size_t i = 0; i < f->arity; ++i) {
        if (!matches(part->params[i].type, f->params[i].type, first)) {
            return false;
        }
    }
    return true;
}
typedef enum { SHAPE_VALID, SHAPE_WRONG, SHAPE_UNREAD } ShapeCheck;
static ShapeCheck trait_shape(const Trait *trait, const LangShape *shape) {
    const size_t count = parts(shape);
    if (trait->generics.count != 1 + parameters_of(shape)) {
        return SHAPE_WRONG;
    }
    for (size_t i = 0; i < count; ++i) {
        const Part *part = &shape->parts[i];
        const Node *n = trait_item(trait, part->name);
        if (!n) {
            return SHAPE_WRONG;
        }
        if (part->result == FORM_NONE) {
            if (n->kind != N_ASSOC_TYPE) {
                return SHAPE_WRONG;
            }
            continue;
        }
        if (n->kind != N_FN || child(n, R_GENERICS)) {
            return SHAPE_WRONG;
        }
        Function *method = method_of(trait, part->name);
        if (!method) {
            return SHAPE_WRONG;
        }
        signature(trait->checked, method);
        if (method->unread_signature) {
            return SHAPE_UNREAD;
        }
        if (!function_shape(method, part, 1)) {
            return SHAPE_WRONG;
        }
    }
    if (count && !builtin_operator(trait->lang)) {
        return SHAPE_VALID;
    }
    const Item *item = trait->item;
    for (const Node *n = child(item->node, R_ITEMS); n; n = n->next) {
        if (n->kind != N_FN && n->kind != N_ASSOC_TYPE) {
            continue;
        }
        if (count && n->kind == N_FN && child(n, R_BODY)) {
            continue;
        }
        const Text name = spelling(item->module->syntax, token_of(n, R_NAME));
        size_t i = 0;
        while (i < count && !equals(name, shape->parts[i].name)) {
            ++i;
        }
        if (i == count) {
            return SHAPE_WRONG;
        }
    }
    return SHAPE_VALID;
}
static ShapeCheck check_shape(Checked *checked, const Item *item, Lang which) {
    const LangShape *shape = &shapes[which];
    if (item->node->kind == N_TRAIT) {
        return trait_shape(item->value.trait, shape);
    }
    if (item->node->kind != N_FN) {
        const Record *record = item->value.record;
        if (record->invalid_fields) {
            return SHAPE_UNREAD;
        }
        return aggregate_shape(record, shape) ? SHAPE_VALID : SHAPE_WRONG;
    }
    Function *f = item->value.function;
    read_signature(checked, f);
    if (f->unread_signature) {
        return SHAPE_UNREAD;
    }
    if (f->generics.count != parameters_of(shape) || !function_shape(f, shape->parts, 0)) {
        return SHAPE_WRONG;
    }
    if (which == LI_NEXT_CASE || which == LI_MADE_VALUE) {
        const Item *cases = checked->lang.items[LI_TEST_CASES];
        if (!cases) {
            return SHAPE_WRONG;
        }
        Function *make = cases->value.function;
        read_signature(checked, make);
        return make->unread_signature ||
                       same_type(*element_of(f->params[f->arity - 1].type), make->result)
                   ? SHAPE_VALID
                   : SHAPE_WRONG;
    }
    const Item *alloc = checked->lang.items[LI_RUNTIME_ALLOC];
    if (which == LI_RUNTIME_FREE && alloc) {
        Function *get = alloc->value.function;
        read_signature(checked, get);
        return get->invalid || (get->arity && same_type(get->params[0].type, f->params[0].type))
                   ? SHAPE_VALID
                   : SHAPE_WRONG;
    }
    const Item *hash = checked->lang.items[LI_HASH];
    if (which == LI_HASH_NUMBER && hash) {
        Function *method = method_of(hash->value.trait, "hash");
        if (method) {
            read_signature(checked, method);
            // One that takes something else is told of there.
            if (method->arity == 2 && matches(HASHER_MUT, method->params[1].type, 0) &&
                !same_type(method->params[1].type, f->params[1].type)) {
                return SHAPE_WRONG;
            }
        }
    }
    return SHAPE_VALID;
}
void check_lang_shapes(Checked *checked) {
    bool valid = true;
    for (Lang which = LI_OPTION; which < LI_COUNT; ++which) {
        const Item *item = checked->lang.items[which];
        if (!item || item->module->scope->package->role == ROLE_EMBEDDED) {
            continue;
        }
        Syntax *s = item->module->syntax;
        const ShapeCheck shape = check_shape(checked, item, which);
        valid = valid && shape == SHAPE_VALID;
        if (shape == SHAPE_WRONG) {
            Buffer text = {.arena = s->arena};
            write_string(&text, "`@lang(");
            write_string(&text, lang_label(which));
            write_string(&text, ")` marks an item of another shape: ");
            describe(&text, which, item);
            repeat(&text, 0, 1);
            diagnose(s, (Problem){.span = item->at->span, .text = text.data});
        }
        if (which == LI_SHOW) {
            valid = require_lang(s, &checked->lang, LI_SHOW_PIECE, item->at->span,
                                 "a number is shown by") &&
                    valid;
        } else if (which == LI_PARSE) {
            valid = require_lang(s, &checked->lang, LI_PARSE_ERROR, item->at->span,
                                 "a number is read by") &&
                    valid;
            valid = require_lang(s, &checked->lang, LI_PARSE_NUMBER, item->at->span,
                                 "a number is read by") &&
                    valid;
        } else if (which == LI_HASH) {
            valid = require_lang(s, &checked->lang, LI_HASH_NUMBER, item->at->span,
                                 "a number is hashed by") &&
                    valid;
        }
    }
    checked->lang.wrong = !valid;
}
