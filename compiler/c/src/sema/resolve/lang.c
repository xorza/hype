#include "lang.h"
#include "marker_kind.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "shape.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <string.h>

// What the library declares for the compiler: the name by which `@lang` marks it, and its shape.
typedef struct {
    const char *marker, *shape;
} Spec;
#define BINARY(trait, stage, function)                                                             \
    "trait " trait "<Rhs> {\n"                                                                     \
    "type Output\n" stage "fn " function "(self: Self, rhs: Rhs) -> Self.Output\n"                 \
    "}"
#define ASSIGNING(trait, stage, function)                                                          \
    "trait " trait "<Rhs> {\n" stage "fn " function "(self: &mut Self, rhs: Rhs)\n"                \
    "}"
static const Spec specs[LI_COUNT] = {
    [LI_OPTION] = {"option", "enum Option<T> { Some(any: T), None }"},
    [LI_RESULT] = {"result", "enum Result<T, E> { Ok(any: T), Err(any: E) }"},
    [LI_UNSAFE_CELL] = {"unsafe_cell", "struct UnsafeCell<T> { value: T }"},
    [LI_COPY] = {"copy", "trait Copy { }"},
    [LI_SEND] = {"send", "trait Send { }"},
    [LI_SYNC] = {"sync", "trait Sync { }"},
    [LI_DESTROY] = {"destroy", "trait Destroy {\n"
                               "fn destroy(self: &mut Self)\n"
                               "}"},
    [LI_ADD] = {"add", BINARY("Add", "", "add")},
    [LI_SUB] = {"sub", BINARY("Sub", "", "sub")},
    [LI_MUL] = {"mul", BINARY("Mul", "", "mul")},
    [LI_DIV] = {"div", BINARY("Div", "", "div")},
    [LI_REM] = {"rem", BINARY("Rem", "", "rem")},
    [LI_NEG] = {"neg", "trait Neg {\n"
                       "type Output\n"
                       "fn neg(self: Self) -> Self.Output\n"
                       "}"},
    [LI_BIT_AND] = {"bit_and", BINARY("BitAnd", "", "bit_and")},
    [LI_BIT_OR] = {"bit_or", BINARY("BitOr", "", "bit_or")},
    [LI_BIT_XOR] = {"bit_xor", BINARY("BitXor", "", "bit_xor")},
    [LI_SHL] = {"shl", BINARY("Shl", "", "shl")},
    [LI_SHR] = {"shr", BINARY("Shr", "", "shr")},
    [LI_NOT] = {"not", "trait Not {\n"
                       "type Output\n"
                       "fn not(self: Self) -> Self.Output\n"
                       "}"},
    [LI_ADD_ASSIGN] = {"add_assign", ASSIGNING("AddAssign", "", "add_assign")},
    [LI_SUB_ASSIGN] = {"sub_assign", ASSIGNING("SubAssign", "", "sub_assign")},
    [LI_MUL_ASSIGN] = {"mul_assign", ASSIGNING("MulAssign", "", "mul_assign")},
    [LI_DIV_ASSIGN] = {"div_assign", ASSIGNING("DivAssign", "", "div_assign")},
    [LI_REM_ASSIGN] = {"rem_assign", ASSIGNING("RemAssign", "", "rem_assign")},
    [LI_BIT_AND_ASSIGN] = {"bit_and_assign", ASSIGNING("BitAndAssign", "", "bit_and_assign")},
    [LI_BIT_OR_ASSIGN] = {"bit_or_assign", ASSIGNING("BitOrAssign", "", "bit_or_assign")},
    [LI_BIT_XOR_ASSIGN] = {"bit_xor_assign", ASSIGNING("BitXorAssign", "", "bit_xor_assign")},
    [LI_SHL_ASSIGN] = {"shl_assign", ASSIGNING("ShlAssign", "", "shl_assign")},
    [LI_SHR_ASSIGN] = {"shr_assign", ASSIGNING("ShrAssign", "", "shr_assign")},
    [LI_EQ] = {"eq", "trait Eq {\n"
                     "fn eq(self: &Self, other: &Self) -> bool\n"
                     "fn ne(self: &Self, other: &Self) -> bool\n"
                     "}"},
    [LI_ORD] = {"ord", "trait Ord {\n"
                       "fn cmp(self: &Self, other: &Self) -> Ordering\n"
                       "fn lt(self: &Self, other: &Self) -> bool\n"
                       "fn le(self: &Self, other: &Self) -> bool\n"
                       "fn gt(self: &Self, other: &Self) -> bool\n"
                       "fn ge(self: &Self, other: &Self) -> bool\n"
                       "}"},
    [LI_ORDERING] = {"ordering", "enum Ordering { Less, Equal, Greater }"},
    [LI_INDEX] = {"index", "trait Index<Idx> {\n"
                           "type Output\n"
                           "fn index(self: &Self, index: Idx) -> &Self.Output\n"
                           "}"},
    [LI_INDEX_MUT] = {"index_mut", "trait IndexMut<Idx> {\n"
                                   "fn index_mut(self: &mut Self, index: Idx) -> &mut Self.Output\n"
                                   "}"},
    [LI_VIEW] = {"view", "trait View {\n"
                         "type Of\n"
                         "fn view(self: &Self) -> &Self.Of\n"
                         "}"},
    [LI_VIEW_MUT] = {"view_mut", "trait ViewMut {\n"
                                 "fn view_mut(self: &mut Self) -> &mut Self.Of\n"
                                 "}"},
    [LI_FROM] = {"from", "trait From<T> {\n"
                         "fn from(value: T) -> Self\n"
                         "}"},
    [LI_RANGE] = {"range", "struct Range<T> { start: T, end: T }"},
    [LI_RANGE_INCLUSIVE] = {"range_inclusive", "struct RangeInclusive<T> { start: T, end: T }"},
    [LI_RANGE_FROM] = {"range_from", "struct RangeFrom<T> { start: T }"},
    [LI_ITERATOR] = {"iterator", "trait Iterator {\n"
                                 "type Item\n"
                                 "fn next(self: &mut Self) -> Option<Self.Item>\n"
                                 "}"},
    [LI_INTO_ITERATOR] = {"into_iterator", "trait IntoIterator {\n"
                                           "type IntoIter\n"
                                           "fn into_iter(self: Self) -> Self.IntoIter\n"
                                           "}"},
    [LI_ARCH] = {"arch", "enum Arch { Aarch64, X86_64 }"},
    [LI_OS] = {"os", "enum Os { Linux, Macos, Windows }"},
    [LI_HEAP] = {"heap", "struct Heap { private: () }"},
    [LI_RUNTIME_ALLOC] =
        {"runtime_alloc",
         "fn runtime_alloc(state: *mut S, size: usize, align: usize) -> Option<*mut u8>"},
    [LI_RUNTIME_FREE] =
        {"runtime_free",
         "fn runtime_free(state: *mut S, pointer: *mut u8, size: usize, align: usize)"},
    [LI_RUNTIME_COPY] = {"runtime_copy", "fn runtime_copy(from: *u8, to: *mut u8, size: usize)"},
    [LI_RUNTIME_PANIC] = {"runtime_panic", "fn runtime_panic(text: &Str)"},
    [LI_RUNTIME_LOCK] = {"runtime_lock", "fn runtime_lock(word: *mut u64)"},
    [LI_RUNTIME_UNLOCK] = {"runtime_unlock", "fn runtime_unlock(word: *mut u64)"},
    [LI_CORE_ALLOC] =
        {"core_alloc",
         "fn core_alloc(state: *mut u8, size: usize, align: usize) -> Option<*mut u8>"},
    [LI_CORE_FREE] = {"core_free",
                      "fn core_free(state: *mut u8, pointer: *mut u8, size: usize, align: usize)"},
    [LI_CORE_LOCK] = {"core_lock", "fn core_lock(word: *mut u64)"},
    [LI_CORE_UNLOCK] = {"core_unlock", "fn core_unlock(word: *mut u64)"},
    [LI_RUNTIME_START_THREAD] =
        {"runtime_start_thread",
         "fn runtime_start_thread(thread: *mut u64, argument: *mut u8) -> bool"},
    [LI_RUNTIME_THREAD] = {"runtime_thread", "fn runtime_thread(argument: *mut u8)"},
    [LI_RUNTIME_FAULT] = {"runtime_fault", "fn runtime_fault(info: *mut u8, context: *mut u8)"},
    [LI_RUNTIME_CHILD] = {"runtime_child", "fn runtime_child(argument: *mut u8)"},
    [LI_RUNTIME_PANIC_LOCK] = {"runtime_panic_lock", "fn runtime_panic_lock()"},
    [LI_RUNTIME_START] = {"runtime_start", "fn runtime_start()"},
    [LI_RUNTIME_RUN] = {"runtime_run", "fn runtime_run(job: &mut async fn())"},
    [LI_RUNTIME_RANDOM] = {"runtime_random", "fn runtime_random() -> u64"},
    [LI_START_LINKED_THREAD] =
        {"start_linked_thread",
         "fn start_linked_thread(thread: *mut u64, argument: *mut u8) -> bool"},
    [LI_WAIT_LINKED_THREAD] = {"wait_linked_thread", "fn wait_linked_thread(thread: *mut u64)"},
    [LI_START_THREAD] = {"start_thread",
                         "fn start_thread(thread: *mut u64, argument: *mut u8) -> bool"},
    [LI_WAIT_THREAD] = {"wait_thread", "fn wait_thread(thread: *mut u64)"},
    [LI_BOX] = {"box", "struct Box<T, A> { pointer: *mut T, alloc: A }"},
    [LI_BOX_GET] = {"box_get", "fn box_get<@unsized T, A>(of: &Box<T, A>) -> &T"},
    [LI_BOX_GET_MUT] = {"box_get_mut",
                        "fn box_get_mut<@unsized T, A>(of: &mut Box<T, A>) -> &mut T"},
    [LI_SHOW] = {"show", "trait Show {\n"
                         "fn show(self: &Self, out: &mut Writer)\n"
                         "}"},
    [LI_WRITER] = {"writer", "struct Writer { sink: &mut fn(&Str), is_inside: bool }"},
    [LI_FMT] = {"fmt", "struct Fmt { pieces: &[Piece] }"},
    [LI_FILL] = {"fill", "enum Fill { Spaces, Zeros }"},
    [LI_PIECE] = {"piece", "enum Piece {\n"
                           "Text(value: &Str, width: usize),\n"
                           "Signed(value: i64, width: usize, fill: Fill),\n"
                           "Unsigned(value: u64, width: usize, fill: Fill),\n"
                           "Hex(value: u64, width: usize, fill: Fill),\n"
                           "F16(value: f32, width: usize, fill: Fill),\n"
                           "F32(value: f32, width: usize, fill: Fill),\n"
                           "F64(value: f64, width: usize, fill: Fill),\n"
                           "Fixed(value: f64, width: usize, fill: Fill, precision: usize),\n"
                           "Bool(value: bool, width: usize),\n"
                           "Char(value: char, width: usize),\n"
                           "Value(value: &dyn Show),\n"
                           "}"},
    [LI_PANIC_AT] = {"panic_at", "fn panic_at(place: &Str, message: Fmt) -> Never"},
    [LI_MAIN_FAILED] = {"main_failed", "fn main_failed(error: &dyn Show)"},
    [LI_COMPTIME_FAILED] = {"comptime_failed", "fn comptime_failed(error: &dyn Show) -> Never"},
    [LI_TEST_FAILED] = {"test_failed", "fn test_failed(place: &Str, error: &dyn Show)"},
    [LI_ASSERT_FAILED_AT] = {"assert_failed_at",
                             "fn assert_failed_at(place: &Str, comparison: &Str, left: &dyn Show, "
                             "right: &dyn Show) -> Never"},
    [LI_CHECK_FAILED_AT] = {"check_failed_at",
                            "fn check_failed_at(place: &Str, what: &Str) -> Never"},
    [LI_IS_TEST] = {"is_test", "fn is_test(name: &Str) -> bool"},
    [LI_NO_TEST] = {"no_test", "fn no_test() -> u8"},
    [LI_TEST_CASES] = {"test_cases", "fn test_cases(heap: Heap, name: &Str, count: u32) -> Cases"},
    [LI_NEXT_CASE] = {"next_case", "fn next_case(cases: &mut Cases) -> bool"},
    [LI_MADE_VALUE] = {"made_value",
                       "fn made_value<T: Made + Show>(heap: Heap, name: &Str, cases: &Cases) -> T"},
    [LI_BENCH_OF] = {"bench_of", "fn bench_of(heap: Heap) -> Bench"},
    [LI_NUMBER] = {"number", "trait Number { }"},
    [LI_INTEGER] = {"integer", "trait Integer { }"},
    [LI_FLOAT] = {"float", "trait Float { }"},
    [LI_SIMD] = {"simd", "struct Simd<T, N: usize> { parts: Array<T, N> }"},
    [LI_GPU_ADD] = {"gpu_add", BINARY("GpuAdd", "gpu ", "add")},
    [LI_GPU_SUB] = {"gpu_sub", BINARY("GpuSub", "gpu ", "sub")},
    [LI_GPU_MUL] = {"gpu_mul", BINARY("GpuMul", "gpu ", "mul")},
    [LI_GPU_DIV] = {"gpu_div", BINARY("GpuDiv", "gpu ", "div")},
    [LI_GPU_NEG] = {"gpu_neg", "trait GpuNeg {\n"
                               "type Output\n"
                               "gpu fn neg(self: Self) -> Self.Output\n"
                               "}"},
    [LI_GPU_ADD_ASSIGN] = {"gpu_add_assign", ASSIGNING("GpuAddAssign", "gpu ", "add_assign")},
    [LI_GPU_SUB_ASSIGN] = {"gpu_sub_assign", ASSIGNING("GpuSubAssign", "gpu ", "sub_assign")},
    [LI_GPU_MUL_ASSIGN] = {"gpu_mul_assign", ASSIGNING("GpuMulAssign", "gpu ", "mul_assign")},
    [LI_GPU_DIV_ASSIGN] = {"gpu_div_assign", ASSIGNING("GpuDivAssign", "gpu ", "div_assign")},
    [LI_GPU_INDEX] = {"gpu_index", "trait GpuIndex {\n"
                                   "type Pointer\n"
                                   "gpu fn place(self: Self, index: u32) -> Self.Pointer\n"
                                   "}"},
    [LI_GPU_ADDRESS] = {"gpu_address", "struct Address<T> { number: u64 }"},
    [LI_GPU_READ] = {"gpu_read", "struct Read<T> { number: u64 }"},
    [LI_GPU_GROUP] = {"gpu_group", "struct Group<T, N: usize> { private: () }"},
    [LI_GPU_RAY_QUERY] = {"gpu_ray_query", "struct RayQuery { private: () }"},
    [LI_GPU_THREAD] = {"gpu_thread", "struct Thread { at: Array<u32, 3>, group: Array<u32, 3>, "
                                     "in_group: Array<u32, 3>, nth_in_group: u32 }"},
    [LI_GPU_SUBGROUP] = {"gpu_subgroup", "struct Subgroup { size: u32, nth: u32 }"},
    [LI_GPU_FIXED] = {"gpu_fixed", "struct Fixed<C> { value: C }"},
    [LI_GPU_COMPUTE] = {"gpu_compute", "struct Compute { group: Array<u32, 3> }"},
    [LI_GPU_VERTEX_STAGE] = {"gpu_vertex_stage", "struct VertexStage { }"},
    [LI_GPU_FRAGMENT_STAGE] = {"gpu_fragment_stage", "struct FragmentStage { }"},
    [LI_GPU_MESH_STAGE] = {"gpu_mesh_stage", "struct MeshStage { group: Array<u32, 3>, corners: "
                                             "u32, triangles: u32 }"},
    [LI_GPU_TASK_STAGE] = {"gpu_task_stage", "struct TaskStage { group: Array<u32, 3> }"},
    [LI_GPU_FLAT] = {"gpu_flat", "struct Flat { }"},
    [LI_GPU_NO_PERSPECTIVE] = {"gpu_no_perspective", "struct NoPerspective { }"},
    [LI_GPU_VERTEX] = {"gpu_vertex", "struct Vertex { index: u32, instance: u32, draw: u32 }"},
    [LI_GPU_PIXEL] = {"gpu_pixel", "struct Pixel { place: Vec4<f32>, is_front: bool }"},
    [LI_GPU_CORNER] = {"gpu_corner", "struct Corner<V> { place: Vec4<f32>, given: V }"},
    [LI_GPU_MESH] = {"gpu_mesh", "struct Mesh<V> { private: () }"},
    [LI_GPU_SHADER_FORMS] = {"gpu_shader_forms", "struct ShaderForms { spirv: &[u32], metal: &Str, "
                                                 "group: Array<u32, 3>, checks: &[&Str], "
                                                 "item_size_max: u32 }"},
    [LI_GPU_COMPUTE_SHADER] =
        {"gpu_compute_shader",
         "struct ComputeShader<R, F> { forms: &ShaderForms, fixed: Array<u32, 16> }"},
    [LI_GPU_VERTEX_SHADER] =
        {"gpu_vertex_shader",
         "struct VertexShader<R, V, F> { forms: &ShaderForms, fixed: Array<u32, 16> }"},
    [LI_GPU_FRAGMENT_SHADER] =
        {"gpu_fragment_shader",
         "struct FragmentShader<R, V, C, F> { forms: &ShaderForms, fixed: Array<u32, 16> }"},
    [LI_GPU_MESH_SHADER] =
        {"gpu_mesh_shader",
         "struct MeshShader<R, P, V, F> { forms: &ShaderForms, fixed: Array<u32, 16> }"},
    [LI_GPU_TASK_SHADER] =
        {"gpu_task_shader",
         "struct TaskShader<R, P, F> { forms: &ShaderForms, fixed: Array<u32, 16> }"},
    [LI_GPU_CHECK] = {"gpu_check", "gpu fn gpu_check(checks: &mut GpuChecks, shader: u32, check: "
                                   "u32, holds: bool, a: u32, b: u32)"},
    [LI_GPU_CHECK_ADDRESS] =
        {"gpu_check_address",
         "gpu fn gpu_check_address(checks: &mut GpuChecks, shader: u32, check: u32, gone: u32, "
         "start: u64, index: u32, size: u32) -> u64"},
    [LI_GPU_CHECK_TEXTURE] =
        {"gpu_check_texture",
         "gpu fn gpu_check_texture(checks: &mut GpuChecks, shader: u32, check: u32, table: u32, "
         "number: u32) -> bool"},
};
const char *lang_label(Lang kind) {
    return specs[kind].marker;
}
const char *lang_shape(Lang kind) {
    return specs[kind].shape;
}
Lang lang_named(Text name) {
    for (Lang i = LI_OPTION; i < LI_COUNT; ++i) {
        if (same_text(shape_head(specs[i].shape).name, name)) {
            return i;
        }
    }
    return LI_NONE;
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
                                  "a built-in type `@lang` alone, or `@lang(number)`, "
                                  "`@lang(integer)` or `@lang(float)`"});
}
static const Node *single_name(const Node *value) {
    const Node *arg = child_if_any(value, R_ARGS);
    return arg && arg->kind == N_NAME && !arg->next ? arg : NULL;
}
// The trait of the group of number types that `@lang(name)` marks a block of.
static Lang numbers_named(Text name) {
    return equals(name, "number")    ? LI_NUMBER
           : equals(name, "integer") ? LI_INTEGER
           : equals(name, "float")   ? LI_FLOAT
                                     : LI_NONE;
}
ImplMark impl_mark(const Syntax *s, const Node *block, const Node **wrong) {
    const bool trait = child(block, R_IMPLEMENTED) != NULL;
    ImplMark mark = {.kind = UNMARKED_IMPL};
    for (const Node *a = child(block, R_ATTRIBUTES); a; a = a->next) {
        const MarkerKind kind = marker_kind(s, a);
        // What its functions mean is not known under a marker that is not.
        if (kind == MARK_UNKNOWN) {
            return (ImplMark){.kind = INVALID_IMPL};
        }
        if (kind != MARK_LANG) {
            continue;
        }
        const Node *value = required(a, R_VALUE);
        const Node *arg = single_name(value);
        const Lang numbers = arg ? numbers_named(spelling(s, arg->first)) : LI_NONE;
        if (trait || mark.kind != UNMARKED_IMPL || (value->kind != N_NAME && numbers == LI_NONE)) {
            *wrong = a;
            return (ImplMark){.kind = INVALID_IMPL};
        }
        mark = (ImplMark){.kind = numbers == LI_NONE ? BUILTIN_IMPL : NUMBERS_IMPL,
                          .numbers = numbers};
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
        const ShapeHead head = shape_head(spec.shape);
        // One that a library of C has is none that this package defines.
        const bool elsewhere =
            n->kind == N_FN && tag_of(n, R_LINKAGE) == V_EXTERN && !child(n, R_BODY);
        if (n->kind != head.kind || elsewhere) {
            const char *what = head.kind == N_ENUM     ? ")` marks an enum"
                               : head.kind == N_STRUCT ? ")` marks a struct"
                               : head.kind == N_FN     ? ")` marks a function"
                                                       : ")` marks a trait";
            diagnose(s, (Problem){.span = span_of(arg),
                                  .text = COMBINE(s->arena, "`@lang(", spec.marker, what)});
            return LI_NONE;
        }
        const Token *at = token_of(n, R_NAME);
        if (!same_text(spelling(s, at), head.name)) {
            diagnose(s, (Problem){.span = at->span,
                                  .text = COMBINE(s->arena, "the item `@lang(", spec.marker,
                                                  ")` marks is named `",
                                                  copy_text(s->arena, head.name), "`")});
            return LI_NONE;
        }
        return i;
    }
    diagnose(s, (Problem){.span = span_of(arg),
                          .text = COMBINE(s->arena, "`", copy_text(s->arena, name),
                                          "` names no lang item")});
    return LI_NONE;
}
Lang read_lang(Syntax *s, const Node *n) {
    const size_t before = s->problems.error_count;
    Lang found = LI_NONE;
    for (const Node *a = child_if_any(n, R_ATTRIBUTES); a; a = a->next) {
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
            if (found != LI_NONE || before != s->problems.error_count) {
                malformed_lang(s, a);
            }
            found = item;
        }
    }
    return before == s->problems.error_count ? found : LI_NONE;
}
const Item *require_lang(Syntax *s, const LangItems *items, Lang kind, Span span, const char *use) {
    assert(kind != LI_NONE);
    const Item *item = items->items[kind];
    if (!item) {
        diagnose(s, (Problem){.span = span,
                              .text = COMBINE(s->arena, use,
                                              shape_head(specs[kind].shape).kind == N_TRAIT &&
                                                      kind != LI_SHOW
                                                  ? " the trait marked `@lang("
                                                  : " the item marked `@lang(",
                                              specs[kind].marker,
                                              ")`, which no package of the program declares")});
    }
    return item;
}
