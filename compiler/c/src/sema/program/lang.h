#pragma once
#include "syntax/node.h"
#include "target/platform.h"

typedef enum {
    LI_NONE,
    LI_OPTION,
    LI_RESULT,
    LI_UNSAFE_CELL,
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
    LI_CORE_ALLOC,
    LI_CORE_FREE,
    LI_CORE_LOCK,
    LI_CORE_UNLOCK,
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
    LI_PANIC_AT,
    LI_MAIN_FAILED,
    LI_COMPTIME_FAILED,
    LI_TEST_FAILED,
    LI_ASSERT_FAILED_AT,
    LI_CHECK_FAILED_AT,
    LI_IS_TEST,
    LI_NO_TEST,
    LI_TEST_CASES,
    LI_NEXT_CASE,
    LI_MADE_VALUE,
    LI_BENCH_OF,
    LI_NUMBER,
    LI_INTEGER,
    LI_FLOAT,
    LI_SIMD,
    LI_GPU_ADD,
    LI_GPU_SUB,
    LI_GPU_MUL,
    LI_GPU_DIV,
    LI_GPU_NEG,
    LI_GPU_ADD_ASSIGN,
    LI_GPU_SUB_ASSIGN,
    LI_GPU_MUL_ASSIGN,
    LI_GPU_DIV_ASSIGN,
    LI_GPU_INDEX,
    LI_GPU_ADDRESS,
    LI_GPU_READ,
    LI_GPU_GROUP,
    LI_GPU_THREAD,
    LI_GPU_COMPUTE,
    LI_COUNT
} Lang;

// The method that an operator calls, and the trait it is of.
typedef struct {
    Lang lang;
    const char *name;
} Operator;

// What an `impl` block of functions is marked with. One of a group of number types names the trait
// that they alone have.
typedef struct {
    enum { UNMARKED_IMPL, BUILTIN_IMPL, NUMBERS_IMPL, INVALID_IMPL } kind;
    Lang numbers;
} ImplMark;

const char *os_variant(Os os);
const char *arch_variant(Arch arch);
Operator operator_of(Tag op);
// The same in a `gpu fn`, on a type of the program: no name where only a number has it there.
Operator gpu_operator_of(Tag op);
