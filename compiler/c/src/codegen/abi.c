#include "abi.h"
#include "base/arena.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "target/platform.h"
#include <assert.h>

typedef struct {
    bool integer[4];
    size_t count, float_size;
} Members;

// Only the first two eightbytes matter on System V. AAPCS64 also recognizes
// up to four contiguous, equally sized floats, including in nested arrays.
static void classify(Members *members, Type type, size_t offset) {
    const size_t size = layout_of(type).size;
    if (!size) {
        return;
    }
    if (type.kind == STRUCT_TYPE) {
        const Record *r = record_of(type);
        for (size_t i = 0; i < r->count; ++i) {
            const Member *field = &r->members[i];
            classify(members, field->type, offset + field->offset);
        }
    } else if (type.kind == ARRAY_TYPE) {
        const Type elem = *element_of(type);
        const size_t stride = layout_of(elem).size;
        for (size_t i = 0; i < array_length(type); ++i) {
            classify(members, elem, offset + i * stride);
        }
    } else {
        assert(offset < 32);
        if (type.kind != FLOAT) {
            members->integer[offset / 8] = true;
            members->float_size = 0;
        } else if (!members->count) {
            members->float_size = size;
        } else if (members->float_size != size) {
            members->float_size = 0;
        }
        ++members->count;
    }
}

typedef struct {
    size_t width;
    unsigned integers, floats;
    bool float_first, by_address;
} Parts;

static Parts parts_of(Target t, Type type, size_t size) {
    if (!size) {
        return (Parts){0};
    }
    if (type.kind == FLOAT) {
        return (Parts){.width = size, .floats = 1, .float_first = true};
    }
    if (type.kind != STRUCT_TYPE) {
        return (Parts){.width = size, .integers = 1};
    }
    if (t.os == OS_WINDOWS) {
        const bool direct = size == 1 || size == 2 || size == 4 || size == 8;
        return (Parts){.width = 8, .integers = 1, .by_address = !direct};
    }
    if (t.arch == ARCH_AARCH64 && size <= 32) {
        Members m = {0};
        classify(&m, type, 0);
        if (m.float_size && m.count <= 4) {
            assert(m.count * m.float_size == size);
            return (Parts){.width = m.float_size, .floats = (unsigned)m.count, .float_first = true};
        }
    }
    if (size > 16) {
        return (Parts){.width = 8, .integers = 1, .by_address = true};
    }
    const unsigned count = size > 8 ? 2U : 1U;
    if (t.arch == ARCH_AARCH64) {
        return (Parts){.width = 8, .integers = count};
    }
    Members m = {0};
    classify(&m, type, 0);
    const unsigned words = (m.integer[0] ? 1U : 0U) + (m.integer[1] ? 1U : 0U);
    return (Parts){
        .width = 8, .integers = words, .floats = count - words, .float_first = !m.integer[0]};
}

typedef struct {
    unsigned integers, floats;
} Taken;

static void registers(CRegister *out, Parts parts, Taken *taken, size_t base) {
    for (unsigned j = 0; j < parts.integers + parts.floats; ++j) {
        const bool floating = parts.float_first ? j < parts.floats : j >= parts.integers;
        out[j] = (CRegister){.offset = base + j * parts.width,
                             .index = floating ? taken->floats++ : taken->integers++,
                             .kind = floating ? C_FLOAT : C_INTEGER,
                             .width = parts.width};
    }
}

static size_t slot(size_t *size, size_t bytes, size_t step) {
    const size_t at = align_up(*size, step);
    *size = at + align_up(bytes, step);
    return at;
}

CCall c_call(Arena *arena, Target target, const Function *f, const Operand *args, size_t count) {
    const bool win = target.os == OS_WINDOWS, mac = target.os == OS_MACOS;
    const bool arm = target.arch == ARCH_AARCH64;
    const unsigned words = arm ? 8U : win ? 4U : 6U;
    const unsigned floats = win ? 4U : 8U;
    Taken taken = {0};
    size_t stack = win ? 32 : 0;
    size_t scratch = 0;
    CCall call = {.count = count, .args = NEW(arena, CArgument, count)};
    CArgument *result = &call.result;
    result->size = layout_of(f->result).size;
    const Parts returned = parts_of(target, f->result, result->size);
    if (returned.by_address) {
        result->by_address = true;
        result->offset = slot(&scratch, 8, 8);
        const unsigned reg = arm ? 8U : taken.integers++;
        call.inputs[call.input_count++] = (CRegister){.index = reg, .kind = C_INTEGER, .width = 8};
        if (!arm) {
            call.outputs[call.output_count++] = (CRegister){.kind = C_INTEGER, .width = 8};
        }
    } else {
        Taken used = {0};
        registers(call.outputs, returned, &used, 0);
        call.output_count = returned.integers + returned.floats;
        scratch = align_up(result->size, 8);
    }
    if (win) {
        taken.floats = taken.integers;
    }
    for (size_t i = 0; i < count; ++i) {
        const Type type = args ? args[i].type : f->params[i].type;
        const size_t size = layout_of(type).size;
        CArgument *arg = &call.args[i];
        *arg = (CArgument){.size = size};
        if (!size) {
            continue;
        }
        const Parts parts = parts_of(target, type, size);
        // System V passes large structs in the caller's stack frame, without a pointer.
        if (parts.by_address && !arm && !win) {
            arg->offset = slot(&stack, size, 8);
            continue;
        }
        arg->by_address = parts.by_address;
        const size_t passed = parts.by_address ? 8 : size;
        const bool variadic = i >= f->arity;
        const bool room =
            taken.integers + parts.integers <= words && taken.floats + parts.floats <= floats;
        if (!room || (mac && variadic)) {
            if (arm && !room) {
                if (parts.integers) {
                    taken.integers = words;
                } else {
                    taken.floats = floats;
                }
            }
            const size_t step = mac && !variadic ? parts.width : 8;
            arg->offset = slot(&stack, passed, step);
            continue;
        }
        arg->in_registers = true;
        arg->offset = slot(&scratch, passed, 8);
        const unsigned position = taken.integers;
        assert(call.input_count + parts.integers + parts.floats <= 17);
        registers(&call.inputs[call.input_count], parts, &taken, arg->offset);
        call.input_count += parts.integers + parts.floats;
        if (win) {
            if (parts.floats && (variadic || (f->node && variadic_function(f)))) {
                call.inputs[call.input_count++] = (CRegister){
                    .offset = arg->offset, .index = position, .kind = C_INTEGER, .width = 8};
            }
            taken.integers = taken.floats = position + 1;
        }
    }
    call.floats = taken.floats;
    const size_t start = align_up(stack, 8);
    size_t frame = start + scratch;
    for (size_t i = 0; i < count; ++i) {
        CArgument *arg = &call.args[i];
        if (arg->in_registers) {
            arg->offset += start;
        }
        if (arg->by_address && args) {
            arg->copy = slot(&frame, arg->size, 16);
        }
    }
    result->offset += start;
    for (size_t i = 0; i < call.input_count; ++i) {
        call.inputs[i].offset += start;
    }
    for (size_t i = 0; i < call.output_count; ++i) {
        call.outputs[i].offset += start;
    }
    call.frame_size = align_up(frame, 16);
    return call;
}
CCall foreign_layout(Arena *arena, Target target, const Instruction *i) {
    const size_t count = i->arg_count - (i->data.call.kind == CALL_ADDRESS ? 1U : 0U);
    CCall call = c_call(arena, target, i->data.call.callee, foreign_arguments(i), count);
    if (call.result.by_address && i->dest == SIZE_MAX) {
        call.result.copy = slot(&call.frame_size, call.result.size, 16);
    }
    return call;
}
