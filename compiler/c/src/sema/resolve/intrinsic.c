#include "intrinsic.h"
#include "generics.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "shape.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <string.h>

// Where the library declares an intrinsic.
typedef enum {
    OF_MODULE,
    OF_POINTER,
    OF_MUT_POINTER,
    OF_SHARED_POINTER,
    OF_ARRAY,
    // Of `[T]` and of `Str`.
    OF_SEQUENCE,
    OF_STR,
    OF_SLICE,
    OF_INTEGER,
    OF_FLOAT,
    // Of every number, and of `char`.
    OF_NUMBER_OR_CHAR
} Place;
// How the library declares it, by `shape.h`. A `*T` of `OF_POINTER` is a pointer of the block's
// kind.
typedef struct {
    Place place;
    const char *shape;
} Supplied;
// The words in the shape of `start_data`.
enum { START_WORDS_ARE_STATED = 1 / (START_WORDS == 12) };
static const Supplied supplies[INTRINSIC_COUNT] = {
    [TARGET_OS] = {OF_MODULE, "fn target_os() -> Os"},
    [TARGET_ARCH] = {OF_MODULE, "fn target_arch() -> Arch"},
    [BUILDS_TESTS] = {OF_MODULE, "fn builds_tests() -> bool"},
    [BUILDS_BENCHES] = {OF_MODULE, "fn builds_benches() -> bool"},
    [SIZE_OF] = {OF_MODULE, "fn size_of<T>() -> usize"},
    [ALIGN_OF] = {OF_MODULE, "fn align_of<T>() -> usize"},
    [PTR_ADD] = {OF_POINTER, "unsafe fn add(self: Self, count: usize) -> *T"},
    [PTR_SUB] = {OF_POINTER, "unsafe fn sub(self: Self, count: usize) -> *T"},
    [PTR_CAST] = {OF_POINTER, "fn cast<U>(self: Self) -> *U"},
    [PTR_CAST_MUT] = {OF_SHARED_POINTER, "fn cast_mut(self: Self) -> *mut T"},
    [PTR_DISTANCE] = {OF_POINTER, "unsafe fn offset_from(self: Self, origin: Self) -> isize"},
    [PTR_ADDRESS] = {OF_POINTER, "fn address(self: Self) -> usize"},
    [PTR_READ] = {OF_POINTER, "unsafe fn read(self: Self) -> T"},
    [PTR_WRITE] = {OF_MUT_POINTER, "unsafe fn write(self: Self, value: T)"},
    [PTR_DROP] = {OF_MUT_POINTER, "unsafe fn drop_in_place(self: Self)"},
    [VALUE_SIZE] = {OF_MUT_POINTER, "unsafe fn size_of_value(self: Self) -> usize"},
    [VALUE_ALIGN] = {OF_MUT_POINTER, "unsafe fn align_of_value(self: Self) -> usize"},
    [SEQ_LEN] = {OF_SEQUENCE, "fn len(self: &Self) -> usize"},
    [SLICE_PTR] = {OF_SLICE, "fn as_ptr(self: &Self) -> *T"},
    [SLICE_MUT_PTR] = {OF_SLICE, "fn as_mut_ptr(self: &mut Self) -> *mut T"},
    [STR_BYTES] = {OF_STR, "fn as_bytes(self: &Self) -> &[u8]"},
    [STR_FROM_BYTES] = {OF_STR, "unsafe fn from_bytes_unchecked(bytes: &[u8]) -> &Str"},
    [FROM_PARTS] = {OF_MODULE, "unsafe fn from_parts<T>(pointer: *T, len: usize) -> &[T]"},
    [FROM_PARTS_MUT] = {OF_MODULE,
                        "unsafe fn from_parts_mut<T>(pointer: *mut T, len: usize) -> &mut [T]"},
    [FROM_ADDRESS] = {OF_MODULE, "fn from_address<T>(address: usize) -> Option<*mut T>"},
    [ADD_WRAPPING] = {OF_INTEGER, "fn wrapping_add(self: Self, other: T) -> T"},
    [SUB_WRAPPING] = {OF_INTEGER, "fn wrapping_sub(self: Self, other: T) -> T"},
    [MUL_WRAPPING] = {OF_INTEGER, "fn wrapping_mul(self: Self, other: T) -> T"},
    [ONES_OF] = {OF_INTEGER, "fn count_ones(self: Self) -> u32"},
    [ZEROS_BEFORE] = {OF_INTEGER, "fn leading_zeros(self: Self) -> u32"},
    [ZEROS_AFTER] = {OF_INTEGER, "fn trailing_zeros(self: Self) -> u32"},
    [ROOT_OF] = {OF_FLOAT, "fn sqrt(self: Self) -> Self"},
    [FLOOR_OF] = {OF_FLOAT, "fn floor(self: Self) -> Self"},
    [CEIL_OF] = {OF_FLOAT, "fn ceil(self: Self) -> Self"},
    [TRUNC_OF] = {OF_FLOAT, "fn trunc(self: Self) -> Self"},
    [FUSED_MUL_ADD] = {OF_FLOAT, "fn mul_add(self: Self, by: Self, plus: Self) -> Self"},
    [CONVERTED] = {OF_NUMBER_OR_CHAR, "fn from<N>(value: N) -> Self"},
    [CONVERTS] = {OF_NUMBER_OR_CHAR, "fn fits<N>(value: N) -> bool"},
    [WRAPPED] = {OF_INTEGER, "fn wrapping_from<N>(value: N) -> Self"},
    [SYSCALL] = {OF_MODULE, "unsafe fn syscall(number: usize, a: usize, b: usize, c: usize, d: "
                            "usize, e: usize, f: usize) -> isize"},
    [ATOMIC_LOAD] = {OF_MODULE, "unsafe fn atomic_load(from: *mut u64) -> u64"},
    [ATOMIC_STORE] = {OF_MODULE, "unsafe fn atomic_store(to: *mut u64, value: u64)"},
    [ATOMIC_LOAD_POINTER] =
        {OF_MODULE, "unsafe fn atomic_load_pointer(from: *mut Option<*mut u8>) -> Option<*mut u8>"},
    [ATOMIC_STORE_POINTER] =
        {OF_MODULE,
         "unsafe fn atomic_store_pointer(to: *mut Option<*mut u8>, value: Option<*mut u8>)"},
    [ATOMIC_SWAP] = {OF_MODULE, "unsafe fn atomic_swap(at: *mut u64, new: u64) -> u64"},
    [ATOMIC_COMPARE_SWAP] =
        {OF_MODULE, "unsafe fn atomic_compare_swap(at: *mut u64, expected: u64, new: u64) -> u64"},
    [LOCK] = {OF_MODULE, "unsafe fn lock(word: *mut u64)"},
    [UNLOCK] = {OF_MODULE, "unsafe fn unlock(word: *mut u64)"},
    [START_RUN] = {OF_MODULE, "unsafe fn start_run(job: &mut async fn())"},
    [RESUME] = {OF_MODULE, "unsafe fn resume(job: &mut async fn(), task: *mut u8) -> bool"},
    [CURRENT_TASK] = {OF_MODULE, "async fn current_task() -> *mut u8"},
    [END_TURN] = {OF_MODULE, "async unsafe fn end_turn()"},
    [START_THREAD] = {OF_MODULE,
                      "unsafe fn start_thread(thread: *mut u64, argument: *mut u8) -> bool"},
    [CLONE] = {OF_MODULE, "unsafe fn clone(number: usize, a: usize, b: usize, c: usize, d: usize, "
                          "e: usize, f: usize) -> isize"},
    [CLONE_CHILD] = {OF_MODULE, "unsafe fn clone_child(number: usize, a: usize, b: usize, c: "
                                "usize, d: usize, e: usize, f: usize) -> isize"},
    [THREAD_ENTRY] = {OF_MODULE, "fn thread_entry() -> usize"},
    [SIGNAL_RETURN] = {OF_MODULE, "fn signal_return() -> usize"},
    [FAULT_ENTRY] = {OF_MODULE, "fn fault_entry() -> usize"},
    [HEAP_ALLOC] = {OF_MODULE,
                    "unsafe fn heap_alloc(size: usize, align: usize) -> Option<*mut u8>"},
    [HEAP_FREE] = {OF_MODULE, "unsafe fn heap_free(pointer: *mut u8, size: usize, align: usize)"},
    [COPY_BYTES] = {OF_MODULE, "unsafe fn copy_bytes(from: *u8, to: *mut u8, size: usize)"},
    [RANDOM_WORD] = {OF_MODULE, "unsafe fn random_word() -> u64"},
    [ARRAY_FILLED] = {OF_ARRAY, "fn filled(value: T) -> Array<T, N>"},
    [FORGET] = {OF_MODULE, "fn forget<T>(value: T)"},
    [START_DATA] = {OF_MODULE, "unsafe fn start_data() -> *mut Array<usize, 12>"},
    [OUT_OF_MEMORY] = {OF_MODULE, "fn out_of_memory() -> Never"},
    [UNREACHABLE_CODE] = {OF_MODULE, "fn unreachable() -> Never"},
    [NOT_IMPLEMENTED] = {OF_MODULE, "fn not_implemented() -> Never"},
    [PANIC] = {OF_MODULE, "fn panic(message: Fmt) -> Never"},
    [ASSERT_TRUE] = {OF_MODULE, "fn assert(holds: bool)"},
    [TEST_ASSERT] = {OF_MODULE, "fn test_assert(holds: bool)"},
    [LIBRARY_FILES] = {OF_MODULE, "fn library_files() -> &[&Str]"},
    [EMBED_BYTES] = {OF_MODULE, "fn embed_bytes<PATH: &Str>() -> &[u8]"},
    [EMBED_TEXT] = {OF_MODULE, "fn embed_text<PATH: &Str>() -> &Str"},
    [PANIC_TEXT] = {OF_MODULE, "unsafe fn panic_text(text: &Str)"},
    [PANIC_END] = {OF_MODULE, "fn panic_end() -> Never"},
};
static bool stands_in(Place place, const Function *f) {
    const Type owner = f->owner;
    switch (place) {
    case OF_MODULE:
        return !owner.name;
    case OF_POINTER:
        return pointer(owner);
    case OF_MUT_POINTER:
        return owner.kind == MUT_PTR;
    case OF_SHARED_POINTER:
        return owner.kind == RAW_PTR;
    case OF_ARRAY:
        return owner.kind == ARRAY_TYPE;
    case OF_SEQUENCE:
        return owner.kind == STR_TYPE || owner.kind == SLICE_TYPE;
    case OF_STR:
        return owner.kind == STR_TYPE;
    case OF_SLICE:
        return owner.kind == SLICE_TYPE;
    case OF_INTEGER:
        return f->numbers == LI_INTEGER;
    case OF_FLOAT:
        return f->numbers == LI_FLOAT;
    case OF_NUMBER_OR_CHAR:
        return f->numbers == LI_NUMBER || owner.kind == CHARACTER;
    }
    return false;
}
static bool accepts(const Function *f, const Supplied *spec) {
    const Within within = {.shape = read_shape(f->module->syntax->arena, spec->shape),
                           .owner = f->owner,
                           .first = f->impl_count,
                           .of_each_pointer = spec->place == OF_POINTER};
    return function_fits(&within, within.shape.item, f) &&
           (spec->place != OF_ARRAY || type_parameter(*element_of(f->owner))->copyable);
}
static Intrinsic supplied(const Function *f, Text name) {
    for (Intrinsic i = TARGET_OS; i < INTRINSIC_COUNT; ++i) {
        if (stands_in(supplies[i].place, f) &&
            same_text(shape_head(supplies[i].shape).name, name)) {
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
    const Intrinsic i = supplied(f, spelling(s, at));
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
        const Supplied *spec = &supplies[i];
        if (wrong_value_type(f->generics)) {
            f->unread_signature = true;
        } else if (!accepts(f, spec)) {
            f->unread_signature = true;
            diagnose(s, (Problem){.span = at->span,
                                  .text = COMBINE(s->arena, "the compiler supplies `", name,
                                                  "` as `", spec->shape, "`")});
        } else {
            f->intrinsic = i;
        }
        return;
    }
    f->unread_signature = true;
    diagnose(s, (Problem){.span = at->span,
                          .text = COMBINE(s->arena, "the compiler supplies no function `", name,
                                          "` here: `@intrinsic` marks one it does")});
}
