#include "mir.h"
#include "base/arena.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>
#include <string.h>

size_t successor_count(const Instruction *end) {
    return end->kind == SWITCH ? end->data.branch.count + 1 : end->target ? 1 : 0;
}
BasicBlock *successor(const Instruction *end, size_t nth) {
    assert(nth < successor_count(end));
    if (end->kind != SWITCH) {
        return end->target;
    }
    const Switch *branch = &end->data.branch;
    return nth < branch->count ? branch->cases[nth].target : branch->other;
}
Operand number_operand(Type type, uint64_t value) {
    return (Operand){.type = type, .slot = SIZE_MAX, .value = value};
}
Operand pointed_to(Arena *arena, Operand base) {
    assert(element_if_any(base.type));
    Projection *path = NEW(arena, Projection, 1);
    *path = (Projection){.kind = DEREF_PATH, .parent = base.field, .container = base.type};
    base.type = *element_of(base.type);
    base.field = path;
    base.moving = false;
    return base;
}

Operand project(Arena *arena, Operand base, const Member *field) {
    Projection *path = NEW(arena, Projection, 1);
    *path = (Projection){
        .kind = FIELD_PATH, .step.member = field, .container = base.type, .parent = base.field};
    base.type = field->type;
    base.field = path;
    base.moving = !copyable(field->type);
    return base;
}
size_t add_local(Arena *arena, Mir *m, Type type, const char *name) {
    Local *l = NEW(arena, Local, 1);
    *l = (Local){.type = type, .name = name, .slot = m->count++, .next = NULL};
    if (m->last) {
        m->last->next = l;
    } else {
        m->locals = l;
    }
    m->last = l;
    return l->slot;
}
void append_block(Mir *mir, BasicBlock *block) {
    block->id = mir->block_count++;
    block->next = NULL;
    if (mir->end) {
        mir->end->next = block;
    } else {
        mir->blocks = block;
    }
    mir->end = block;
}
void append_instruction(BasicBlock *block, Instruction *i) {
    i->next = NULL;
    if (block->last) {
        block->last->next = i;
    } else {
        block->first = i;
    }
    block->last = i;
}
// Whether a write to the place reads what a local holds: a part of the local itself is written with
// nothing of it read.
bool through_reference(const Projection *field) {
    for (; field; field = field->parent) {
        if (field->kind == DEREF_PATH) {
            return true;
        }
    }
    return false;
}
size_t stride_of(const Projection *field) {
    const Type sequence = field->container;
    return sequence.kind == STR_TYPE ? 1 : layout_of(*element_of(sequence)).size;
}
size_t field_start(const Expr *e) {
    return e->kind == VARIANT ? e->value.variant->start : 0;
}
size_t field_count(const Expr *e) {
    if (e->kind == VARIANT) {
        return e->value.variant->count;
    }
    const Type type = e->type;
    if (type.kind == UNIT) {
        return 0;
    }
    if (type.kind == ARRAY_TYPE) {
        return array_length(type);
    }
    if (type.kind == NEVER) {
        size_t count = 0;
        for (const Expr *field = e->first; field; field = field->next) {
            ++count;
        }
        return count;
    }
    assert(record_if_any(type));
    return record_of(type)->count;
}
size_t field_offset(Type type, size_t index) {
    return type.kind == ARRAY_TYPE ? index * layout_of(*element_of(type)).size
                                   : record_of(type)->members[index].offset;
}
// Of an instruction that states no count, by its kind and its operator.
static size_t made_of(const Instruction *i) {
    switch (i->kind) {
    case INTRINSIC:
        return 1 + method_arity(i->data.builtin.op);
    case OFFSET:
    case MAKE_SLICE:
        return 2;
    case CALCULATE:
        return i->data.op == V_NEG || i->data.op == V_NOT ? 1 : 2;
    case COPY:
    case REPEAT_VALUE:
    case DISCRIMINANT:
    case DYNAMIC_LAYOUT:
    case ADDRESS:
    case CAST:
    case LENGTH:
    case TO_SLICE:
    case UPCAST_TYPE:
    case ERASE_TYPE:
    case SWITCH:
        return 1;
    case ASSERT_VALUE:
    case ASSEMBLE:
    case INVOKE:
        return i->arg_count;
    case FUNCTION_REF:
    case SHADER_REF:
    case QUERY_LAYOUT:
    case LIVE:
    case DEAD:
    case DEINIT:
    case DESTROY:
    case GOTO:
    case RET:
        return 0;
    }
    return 0;
}
Type written_type(const Instruction *i) {
    switch (i->kind) {
    case INVOKE:
        return i->data.call.callee->result;
    case DISCRIMINANT:
        return tag_type(record_if_any(i->args[0].type));
    case LENGTH:
    case DYNAMIC_LAYOUT:
    case QUERY_LAYOUT:
        return primitive("usize");
    case CALCULATE:
        return i->data.op >= V_EQ && i->data.op <= V_GE ? primitive("bool") : i->args[0].type;
    case COPY:
        return i->args[0].type;
    default:
        return i->type;
    }
}
Type converted_to(const Instruction *i) {
    return i->data.builtin.op == FITS ? *i->data.builtin.target : i->type;
}
size_t first_member(const Instruction *i) {
    return i->data.variant ? i->data.variant->start : 0;
}
Instruction *make_instruction(Arena *arena, BasicBlock *block, Instruction value) {
    Instruction *i = NEW(arena, Instruction, 1);
    *i = value;
    i->arg_count = made_of(i);
    if (i->type.kind == UNKNOWN) {
        i->type = written_type(i);
    }
    // Constructors and calls assemble their variable-length argument lists in the arena.
    if (i->arg_count && i->kind != ASSEMBLE && i->kind != INVOKE) {
        i->args = NEW(arena, Operand, i->arg_count);
        memcpy(i->args, value.args, i->arg_count * sizeof(Operand));
    }
    append_instruction(block, i);
    return i;
}
void make_switch(Arena *arena, BasicBlock *block, Operand key, const SwitchCase *cases,
                 size_t count, BasicBlock *other) {
    assert(count);
    SwitchCase *kept = NEW(arena, SwitchCase, count);
    memcpy(kept, cases, count * sizeof(SwitchCase));
    make_instruction(arena, block,
                     (Instruction){.kind = SWITCH,
                                   .args = &key,
                                   .data.branch = {.cases = kept, .count = count, .other = other}});
}

const char *trap_message(Trap trap) {
    static const char *const messages[] = {[INDEX_BOUNDS] = "index out of bounds",
                                           [ALLOC_FAILED] = "memory allocation failed",
                                           [UNIMPLEMENTED] = "not implemented",
                                           [REACHED_UNREACHABLE] = "reached unreachable code",
                                           [ASSERT_FAILED] = "assertion failed",
                                           [FINISH_PANIC] = "",
                                           [SLICE_BOUNDS] = "slice bounds out of range",
                                           [CHAR_EDGE] = "not at a character's edge",
                                           [OVERFLOW] = "integer overflow",
                                           [ZERO_DIVISION] = "division by zero",
                                           [NOT_CHAR] = "number is not a character",
                                           [STACK_FULL] = "the interpreter's stack is full: 8 MiB"};
    return messages[trap];
}

bool of_caller(Trap trap) {
    switch (trap) {
    case NOT_CHAR:
    case INDEX_BOUNDS:
    case SLICE_BOUNDS:
    case CHAR_EDGE:
    case REACHED_UNREACHABLE:
    case UNIMPLEMENTED:
    case ASSERT_FAILED:
        return true;
    case OVERFLOW:
    case ZERO_DIVISION:
    case STACK_FULL:
    case ALLOC_FAILED:
    case FINISH_PANIC:
        return false;
    }
    return false;
}

void write_location(Buffer *out, const Function *f, Span at) {
    const Source *file = &f->module->syntax->file;
    const size_t offset = at.start;
    size_t line = 0;
    while (line + 1 < file->count && file->lines[line + 1] <= offset) {
        line++;
    }
    size_t col = 1;
    for (size_t i = file->lines[line]; i < offset; col++) {
        (void)scalar(file->text.data, &i);
    }
    if (f->package->role != ROLE_BUILT || f->module->scope->checked->built != 1) {
        write_string(out, f->package->manifest.name);
        write_string(out, "/");
    }
    write_string(out, "src/");
    write_string(out, f->module->name);
    write_string(out, ".hype:");
    decimal(out, line + 1);
    write_string(out, ":");
    decimal(out, col);
}
void trap_text(Buffer *out, const Function *f, const Expr *at, Trap trap) {
    if (trap == FINISH_PANIC) {
        write_string(out, "\n");
        return;
    }
    write_location(out, f, at->node->first->span);
    write_string(out, trap == STACK_FULL ? ": error: " : ": panic: ");
    write_string(out, trap_message(trap));
    write_string(out, "\n");
}

void measure_pointee(Instruction *i) {
    assert(element_if_any(i->args[0].type));
    const Type *pointee = element_of(i->args[0].type);
    if (unsized(*pointee)) {
        i->kind = DYNAMIC_LAYOUT;
    } else {
        i->kind = QUERY_LAYOUT;
        i->args = NULL;
        i->arg_count = 0;
        i->data.measured.of = pointee;
    }
}

LayoutQuery value_layout(const Instruction *i) {
    const Type arg = i->args[0].type;
    const Type value = arg.kind == FUNCTION_TYPE ? arg : *element_of(arg);
    if (value.kind == DYN_TYPE || value.kind == FUNCTION_TYPE) {
        return (LayoutQuery){.kind = TABLE_LAYOUT};
    }
    const bool size = i->data.measured.word == TABLE_SIZE;
    const Layout layout = layout_of(value.kind == SLICE_TYPE ? *element_of(value) : value);
    if (size && (value.kind == STR_TYPE || value.kind == SLICE_TYPE)) {
        return (LayoutQuery){.kind = SLICE_SIZE, .bytes = value.kind == STR_TYPE ? 1 : layout.size};
    }
    return (LayoutQuery){.kind = FIXED_LAYOUT, .bytes = size ? layout.size : layout.alignment};
}

size_t layout_value(const Instruction *i) {
    const Layout layout = layout_of(*i->data.measured.of);
    return i->data.measured.word == TABLE_SIZE ? layout.size : layout.alignment;
}
